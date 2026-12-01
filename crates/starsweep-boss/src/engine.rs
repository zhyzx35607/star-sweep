//! Fixed-size, deterministic Boss encounter runtime.

use crate::script::{
    boss_script, BossAbility, BossEncounterScript, BossPhaseScript, PartEffect, PartMount,
    PatternSpec,
};
use starsweep_combat::Element;
use starsweep_content::{BossId, FormationId};
use starsweep_math::{Vec2, ARENA_W};

pub const BOSS_PHASE_INVULNERABLE_TICKS: u16 = 48;
pub const BOSS_PART_WEAKNESS_DAMAGE_PERMILLE: u16 = 1_500;
pub const BOSS_PART_STAGGER_PERMILLE: u16 = 500;
pub const MAX_BOSS_TICK_EVENTS: usize = 8;
const PATTERN_COUNT: usize = 2;
const PATTERN_MASK: u8 = (1 << PATTERN_COUNT) - 1;

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum BossPhase {
    #[default]
    Intro,
    PhaseOne,
    PhaseTwo,
    PhaseThree,
    Finisher,
    Finished,
}

impl BossPhase {
    const fn index(self) -> Option<u8> {
        match self {
            Self::PhaseOne => Some(0),
            Self::PhaseTwo => Some(1),
            Self::PhaseThree => Some(2),
            Self::Intro | Self::Finisher | Self::Finished => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BossFrame {
    pub tick: u64,
    pub position: Vec2,
    pub target: Vec2,
    pub hp_permille: u16,
    pub alive: bool,
    pub allowed_patterns: u8,
    pub externally_staggered: bool,
}

impl Default for BossFrame {
    fn default() -> Self {
        Self {
            tick: 0,
            position: Vec2::ZERO,
            target: Vec2::ZERO,
            hp_permille: 1_000,
            alive: true,
            allowed_patterns: PATTERN_MASK,
            externally_staggered: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartHit {
    pub id: u8,
    pub damage: f32,
    pub element: Option<Element>,
}

impl PartHit {
    #[must_use]
    pub const fn new(id: u8, damage: f32, element: Option<Element>) -> Self {
        Self {
            id,
            damage,
            element,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BossCommand {
    HitPart(PartHit),
    /// Commits an attack selected by the core's shared skill scheduler. The
    /// pattern cooldown is charged only after this command passes validation.
    SchedulePattern {
        index: u8,
        tick: u64,
        seed: u32,
    },
    /// Requests immediate cancellation of this Boss's active attacks.
    CancelPatterns,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BossEvent {
    IntroStarted {
        formation: FormationId,
        ticks: u16,
        hint: Option<&'static str>,
    },
    PhaseChanged {
        phase: BossPhase,
        invulnerable_ticks: u16,
    },
    PatternScheduled {
        index: u8,
        spec: PatternSpec,
        seed: u32,
    },
    AbilityStarted {
        index: u8,
        ability: BossAbility,
    },
    PartDamaged {
        id: u8,
        applied_damage: f32,
        stagger_budget: f32,
    },
    PartBroken {
        id: u8,
        applied_damage: f32,
        stagger_budget: f32,
        effect: PartEffect,
    },
    WeakPointOpened {
        ticks: u16,
    },
    PatternsCancelled {
        tick: u64,
    },
    FinisherStarted {
        ticks: u16,
    },
    FinisherCompleted,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BossTickEvents {
    pub events: [Option<BossEvent>; MAX_BOSS_TICK_EVENTS],
    pub len: u8,
}

impl BossTickEvents {
    fn push(&mut self, event: BossEvent) {
        if usize::from(self.len) < MAX_BOSS_TICK_EVENTS {
            self.events[usize::from(self.len)] = Some(event);
            self.len += 1;
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[must_use]
    pub fn len(&self) -> usize {
        usize::from(self.len).min(MAX_BOSS_TICK_EVENTS)
    }

    #[must_use]
    pub fn get(&self, index: usize) -> Option<&BossEvent> {
        (index < self.len())
            .then(|| self.events[index].as_ref())
            .flatten()
    }

    pub fn iter(&self) -> impl Iterator<Item = &BossEvent> {
        self.events[..self.len()].iter().flatten()
    }

    #[must_use]
    pub fn part_hit(&self) -> Option<PartHitResult> {
        self.iter().find_map(|event| match *event {
            BossEvent::PartDamaged {
                id,
                applied_damage,
                stagger_budget,
            } => Some(PartHitResult {
                id,
                applied_damage,
                stagger_budget,
                broken: false,
                effect: None,
            }),
            BossEvent::PartBroken {
                id,
                applied_damage,
                stagger_budget,
                effect,
            } => Some(PartHitResult {
                id,
                applied_damage,
                stagger_budget,
                broken: true,
                effect: Some(effect),
            }),
            _ => None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartHitResult {
    pub id: u8,
    pub applied_damage: f32,
    /// Half of the actual part HP lost, after weakness and overkill clamping.
    /// The core decides how this budget contributes to its shared stagger bar.
    pub stagger_budget: f32,
    pub broken: bool,
    pub effect: Option<PartEffect>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct PartState {
    health: f32,
}

/// Deterministic three-stage Boss state; active pattern instances remain
/// owned by the core and are never stored in this runtime.
#[derive(Clone, Debug, PartialEq)]
pub struct BossRuntime {
    boss: BossId,
    script: &'static BossEncounterScript,
    phase: BossPhase,
    intro_started_at: Option<u64>,
    transition_until: Option<u64>,
    weak_point_until: Option<u64>,
    finisher_until: Option<u64>,
    last_tick: Option<u64>,
    next_pattern_at: [u64; PATTERN_COUNT],
    allowed_patterns: u8,
    disabled_patterns: u8,
    externally_staggered: bool,
    parts: [PartState; 4],
}

impl BossRuntime {
    #[must_use]
    pub fn new(boss: BossId) -> Option<Self> {
        let script = boss_script(boss)?;
        let mut parts = [PartState::default(); 4];
        for (state, spec) in parts
            .iter_mut()
            .zip(script.parts[..usize::from(script.part_count)].iter())
        {
            state.health = spec.hit_points;
        }

        Some(Self {
            boss,
            script,
            phase: BossPhase::Intro,
            intro_started_at: None,
            transition_until: None,
            weak_point_until: None,
            finisher_until: None,
            last_tick: None,
            next_pattern_at: [0; PATTERN_COUNT],
            allowed_patterns: PATTERN_MASK,
            disabled_patterns: 0,
            externally_staggered: false,
            parts,
        })
    }

    #[must_use]
    pub const fn boss(&self) -> BossId {
        self.boss
    }

    #[must_use]
    pub const fn phase(&self) -> BossPhase {
        self.phase
    }

    #[must_use]
    pub const fn phase_index(&self) -> Option<u8> {
        self.phase.index()
    }

    #[must_use]
    pub const fn script(&self) -> &'static BossEncounterScript {
        self.script
    }

    #[must_use]
    pub fn part_health(&self, id: u8) -> Option<f32> {
        self.script.parts[..usize::from(self.script.part_count)]
            .iter()
            .position(|part| part.id == id)
            .map(|index| self.parts[index].health)
    }

    #[must_use]
    pub fn part_mount(&self, id: u8) -> Option<PartMount> {
        self.script.parts[..usize::from(self.script.part_count)]
            .iter()
            .find(|part| part.id == id)
            .map(|part| part.mount)
    }

    /// Projects an authored mount around a Boss position. `distance` is the
    /// caller-selected offset from the Boss body, commonly its radius plus a
    /// small gap. Invalid coordinates or distances safely return `None`.
    #[must_use]
    pub fn part_position(&self, id: u8, boss_position: Vec2, distance: f32) -> Option<Vec2> {
        if !boss_position.is_finite() || !distance.is_finite() || distance < 0.0 {
            return None;
        }
        let position = boss_position + self.part_mount(id)?.offset(distance);
        position.is_finite().then_some(position)
    }

    /// Returns this Boss's incoming damage multiplier at its latest tick.
    #[must_use]
    pub fn damage_multiplier(&self) -> f32 {
        self.last_tick
            .map_or(1.0, |tick| self.damage_multiplier_at(tick))
    }

    #[must_use]
    pub fn damage_multiplier_at(&self, tick: u64) -> f32 {
        if matches!(
            self.phase,
            BossPhase::PhaseOne | BossPhase::PhaseTwo | BossPhase::PhaseThree
        ) && self
            .weak_point_until
            .is_some_and(|weak_point_until| tick < weak_point_until)
        {
            f32::from(BOSS_PART_WEAKNESS_DAMAGE_PERMILLE) / 1_000.0
        } else {
            1.0
        }
    }

    /// Movement scale combines the phase's movement with every broken speed
    /// reducer. This does not alter the authored attack projectile speeds.
    #[must_use]
    pub fn speed_multiplier(&self) -> f32 {
        let Some(phase) = self.current_phase_script() else {
            return 1.0;
        };
        let reduction = self.active_part_scale(|effect| match effect {
            PartEffect::ReduceSpeed { permille } => Some(permille),
            _ => None,
        });
        f32::from(phase.speed_permille) / 1_000.0 * reduction
    }

    /// Combined radius scale applied to attacks after all radius-reducing
    /// parts break. Values compound so each break has a real, deterministic
    /// effect on the next emission.
    #[must_use]
    pub fn hazard_radius_multiplier(&self) -> f32 {
        self.active_part_scale(|effect| match effect {
            PartEffect::ReduceHazardRadius { permille } => Some(permille),
            _ => None,
        })
    }

    #[must_use]
    pub fn healing_disabled(&self) -> bool {
        self.has_active_effect(|effect| matches!(effect, PartEffect::DisableHealing))
    }

    #[must_use]
    pub fn summons_disabled(&self) -> bool {
        self.has_active_effect(|effect| matches!(effect, PartEffect::DisableSummons))
    }

    #[must_use]
    pub fn remaining_ticks(&self, tick: u64) -> u16 {
        let deadline = match self.phase {
            BossPhase::Intro => self.intro_deadline(),
            BossPhase::PhaseOne | BossPhase::PhaseTwo | BossPhase::PhaseThree => {
                self.transition_until
            }
            BossPhase::Finisher => self.finisher_until,
            BossPhase::Finished => return 0,
        };
        deadline.map_or(0, |deadline| {
            deadline.saturating_sub(tick).min(u64::from(u16::MAX)) as u16
        })
    }

    #[must_use]
    pub fn is_invulnerable(&self, tick: u64) -> bool {
        match self.phase {
            BossPhase::Intro => self.intro_deadline().is_none_or(|deadline| tick < deadline),
            BossPhase::PhaseOne | BossPhase::PhaseTwo | BossPhase::PhaseThree => self
                .transition_until
                .is_some_and(|deadline| tick < deadline),
            BossPhase::Finisher | BossPhase::Finished => true,
        }
    }

    /// Peeks an attack candidate without spending its cooldown. The core first
    /// passes allowed candidates to the shared boss skill scheduler, then
    /// commits its chosen candidate with `BossCommand::SchedulePattern`.
    #[must_use]
    pub fn ready_pattern(&self, index: u8, tick: u64) -> Option<PatternSpec> {
        let phase_index = self.phase.index()?;
        let pattern_index = usize::from(index);
        if pattern_index >= PATTERN_COUNT
            || self.last_tick.is_none()
            || self.last_tick.is_some_and(|last_tick| tick < last_tick)
            || self.phase_at(tick) != self.phase
            || tick < self.next_pattern_at[pattern_index]
            || self.externally_staggered
            || self.allowed_patterns & !self.disabled_patterns & (1 << index) == 0
        {
            return None;
        }

        let phase = self.script.phase(phase_index)?;
        if pattern_index == 1 && phase.secondary.is_none() {
            return None;
        }
        let mut spec = self.phase_pattern(phase, index)?;
        let radius_multiplier = self.hazard_radius_multiplier();
        spec.radius *= radius_multiplier;
        spec.damage *= f32::from(phase.damage_permille) / 1_000.0;
        spec.is_valid(ARENA_W, 8.0).then_some(spec)
    }

    pub fn apply_command(&mut self, command: BossCommand) -> BossTickEvents {
        let mut events = BossTickEvents::default();
        match command {
            BossCommand::HitPart(hit) => self.apply_part_hit(hit, &mut events),
            BossCommand::SchedulePattern { index, tick, seed } => {
                self.schedule_pattern(index, tick, seed, &mut events);
            }
            BossCommand::CancelPatterns => {
                if let Some(tick) = self.last_tick {
                    events.push(BossEvent::PatternsCancelled { tick });
                }
            }
        }
        events
    }

    pub fn tick(&mut self, frame: BossFrame) -> BossTickEvents {
        let mut events = BossTickEvents::default();
        if self
            .last_tick
            .is_some_and(|last_tick| frame.tick < last_tick)
        {
            return events;
        }
        self.last_tick = Some(frame.tick);
        self.allowed_patterns = frame.allowed_patterns & PATTERN_MASK;

        let was_staggered = self.externally_staggered;
        self.externally_staggered = frame.externally_staggered;
        if !was_staggered && self.externally_staggered && self.phase.index().is_some() {
            events.push(BossEvent::PatternsCancelled { tick: frame.tick });
        }

        if !frame.alive && !matches!(self.phase, BossPhase::Finisher | BossPhase::Finished) {
            self.start_finisher(frame.tick, &mut events);
            return events;
        }
        if matches!(self.phase, BossPhase::Finisher | BossPhase::Finished) {
            if self.phase == BossPhase::Finisher
                && self
                    .finisher_until
                    .is_some_and(|deadline| frame.tick >= deadline)
            {
                self.phase = BossPhase::Finished;
                events.push(BossEvent::FinisherCompleted);
            }
            return events;
        }

        if self.phase == BossPhase::Intro {
            if self.intro_started_at.is_none() {
                self.intro_started_at = Some(frame.tick);
                events.push(BossEvent::IntroStarted {
                    formation: self.script.intro_formation,
                    ticks: self.script.intro_ticks,
                    hint: crate::script::intro_hint(self.boss),
                });
            }
            if self
                .intro_deadline()
                .is_some_and(|deadline| frame.tick >= deadline)
            {
                self.phase = BossPhase::PhaseOne;
                self.next_pattern_at = [frame.tick; PATTERN_COUNT];
                events.push(BossEvent::PhaseChanged {
                    phase: self.phase,
                    invulnerable_ticks: 0,
                });
            }
            return events;
        }

        if self
            .transition_until
            .is_some_and(|deadline| frame.tick < deadline)
        {
            return events;
        }
        self.transition_until = None;

        if let Some(next_phase) = next_phase(self.phase, frame.hp_permille.min(1_000)) {
            self.phase = next_phase;
            let invulnerable_until = frame
                .tick
                .saturating_add(u64::from(BOSS_PHASE_INVULNERABLE_TICKS));
            self.transition_until = Some(invulnerable_until);
            self.next_pattern_at = [invulnerable_until; PATTERN_COUNT];
            events.push(BossEvent::PatternsCancelled { tick: frame.tick });
            events.push(BossEvent::PhaseChanged {
                phase: next_phase,
                invulnerable_ticks: BOSS_PHASE_INVULNERABLE_TICKS,
            });
        }
        events
    }

    /// Writes every mutable deterministic runtime value as a stable sequence
    /// of words suitable for the core's replay state hash.
    pub fn write_state(&self, mut write: impl FnMut(u64)) {
        write(u64::from(self.boss as u8));
        write(u64::from(self.phase as u8));
        write_option_tick(self.intro_started_at, &mut write);
        write_option_tick(self.transition_until, &mut write);
        write_option_tick(self.weak_point_until, &mut write);
        write_option_tick(self.finisher_until, &mut write);
        write_option_tick(self.last_tick, &mut write);
        for ready_at in self.next_pattern_at {
            write(ready_at);
        }
        write(u64::from(self.allowed_patterns));
        write(u64::from(self.disabled_patterns));
        write(u64::from(self.externally_staggered));
        write(u64::from(self.script.part_count));
        for (index, part) in self.parts.iter().enumerate() {
            write(u64::from(part.health.to_bits()));
            write(u64::from(self.script.parts[index].mount as u8));
        }
    }

    fn apply_part_hit(&mut self, hit: PartHit, events: &mut BossTickEvents) {
        let Some(tick) = self.last_tick else {
            return;
        };
        if self.phase.index().is_none()
            || self.is_invulnerable(tick)
            || !hit.damage.is_finite()
            || hit.damage <= 0.0
        {
            return;
        }

        let Some(index) = self.script.parts[..usize::from(self.script.part_count)]
            .iter()
            .position(|part| part.id == hit.id)
        else {
            return;
        };
        let remaining = self.parts[index].health;
        if remaining <= 0.0 {
            return;
        }

        let spec = self.script.parts[index];
        let weakness_bonus = if spec.weakness.is_some() && spec.weakness == hit.element {
            f64::from(BOSS_PART_WEAKNESS_DAMAGE_PERMILLE) / 1_000.0
        } else {
            1.0
        };
        let applied_damage =
            (f64::from(hit.damage) * weakness_bonus).min(f64::from(remaining)) as f32;
        if !applied_damage.is_finite() || applied_damage <= 0.0 {
            return;
        }

        self.parts[index].health = (remaining - applied_damage).max(0.0);
        let stagger_budget = applied_damage * f32::from(BOSS_PART_STAGGER_PERMILLE) / 1_000.0;
        if self.parts[index].health == 0.0 {
            self.apply_part_effect(index, spec.effect, tick);
            events.push(BossEvent::PartBroken {
                id: hit.id,
                applied_damage,
                stagger_budget,
                effect: spec.effect,
            });
            if let PartEffect::OpenWeakPoint { ticks } = spec.effect {
                events.push(BossEvent::WeakPointOpened { ticks });
            }
        } else {
            events.push(BossEvent::PartDamaged {
                id: hit.id,
                applied_damage,
                stagger_budget,
            });
        }
    }

    fn apply_part_effect(&mut self, index: usize, effect: PartEffect, tick: u64) {
        if let PartEffect::OpenWeakPoint { ticks } = effect {
            let next_deadline = tick.saturating_add(u64::from(ticks));
            self.weak_point_until = Some(
                self.weak_point_until
                    .map_or(next_deadline, |deadline| deadline.max(next_deadline)),
            );
        }
        if matches!(effect, PartEffect::DisablePattern { .. }) {
            self.disabled_patterns |= pattern_effect_mask(effect);
        }
        self.parts[index].health = 0.0;
    }

    fn schedule_pattern(&mut self, index: u8, tick: u64, seed: u32, events: &mut BossTickEvents) {
        if self.last_tick != Some(tick) {
            return;
        }
        let Some(spec) = self.ready_pattern(index, tick) else {
            return;
        };
        let phase_index = self
            .phase
            .index()
            .expect("ready patterns belong to a phase");
        let phase = self
            .script
            .phase(phase_index)
            .expect("phase index is in range");
        let pattern_index = usize::from(index);
        let base_spec = self
            .phase_pattern(phase, index)
            .expect("ready pattern has a spec");
        let cooldown = u64::from(base_spec.cooldown_ticks);
        self.next_pattern_at[pattern_index] = tick.saturating_add(cooldown);

        events.push(BossEvent::PatternScheduled { index, spec, seed });
        if index == 0
            && !matches!(phase.ability, BossAbility::None)
            && !self.ability_disabled(phase.ability)
        {
            events.push(BossEvent::AbilityStarted {
                index,
                ability: phase.ability,
            });
        }
    }

    fn start_finisher(&mut self, tick: u64, events: &mut BossTickEvents) {
        self.phase = BossPhase::Finisher;
        self.intro_started_at = None;
        self.transition_until = None;
        self.finisher_until = Some(tick.saturating_add(u64::from(self.script.finisher_ticks)));
        events.push(BossEvent::PatternsCancelled { tick });
        events.push(BossEvent::FinisherStarted {
            ticks: self.script.finisher_ticks,
        });
    }

    fn current_phase_script(&self) -> Option<BossPhaseScript> {
        self.phase
            .index()
            .and_then(|index| self.script.phase(index))
    }

    fn phase_pattern(&self, phase: BossPhaseScript, index: u8) -> Option<PatternSpec> {
        match index {
            0 => Some(phase.primary),
            1 => phase.secondary,
            _ => None,
        }
    }

    fn phase_at(&self, tick: u64) -> BossPhase {
        if self.phase == BossPhase::Intro
            && self
                .intro_deadline()
                .is_some_and(|deadline| tick >= deadline)
        {
            BossPhase::PhaseOne
        } else {
            self.phase
        }
    }

    fn intro_deadline(&self) -> Option<u64> {
        self.intro_started_at
            .map(|start| start.saturating_add(u64::from(self.script.intro_ticks)))
    }

    fn ability_disabled(&self, ability: BossAbility) -> bool {
        match ability {
            BossAbility::Heal { .. } => self.healing_disabled(),
            BossAbility::Summon { .. } => self.summons_disabled(),
            _ => false,
        }
    }

    fn has_active_effect(&self, matches: impl Fn(PartEffect) -> bool) -> bool {
        self.script.parts[..usize::from(self.script.part_count)]
            .iter()
            .zip(self.parts.iter())
            .any(|(spec, state)| state.health == 0.0 && matches(spec.effect))
    }

    fn active_part_scale(&self, get_scale: impl Fn(PartEffect) -> Option<u16>) -> f32 {
        self.script.parts[..usize::from(self.script.part_count)]
            .iter()
            .zip(self.parts.iter())
            .filter(|(_, state)| state.health == 0.0)
            .filter_map(|(spec, _)| get_scale(spec.effect))
            .fold(1.0, |scale, permille| scale * f32::from(permille) / 1_000.0)
    }
}

fn next_phase(current: BossPhase, hp_permille: u16) -> Option<BossPhase> {
    match current {
        BossPhase::PhaseOne if hp_permille <= 650 => Some(BossPhase::PhaseTwo),
        BossPhase::PhaseTwo if hp_permille <= 300 => Some(BossPhase::PhaseThree),
        _ => None,
    }
}

fn pattern_effect_mask(effect: PartEffect) -> u8 {
    match effect {
        PartEffect::DisablePattern { index } if index < PATTERN_COUNT as u8 => 1 << index,
        _ => 0,
    }
}

fn write_option_tick(value: Option<u64>, write: &mut impl FnMut(u64)) {
    write(u64::from(value.is_some()));
    write(value.unwrap_or_default());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patterns::{EmissionError, PatternEmitter};
    use crate::script::{PatternKind, ALL_BOSS_SCRIPTS};
    use starsweep_math::{Vec2, ARENA_W};

    fn frame(tick: u64) -> BossFrame {
        BossFrame {
            tick,
            position: Vec2::new(225.0, 120.0),
            target: Vec2::new(240.0, 600.0),
            ..BossFrame::default()
        }
    }

    fn enter_phase_one(runtime: &mut BossRuntime, start: u64) {
        runtime.tick(frame(start));
        runtime.tick(frame(start + 72));
        assert_eq!(runtime.phase(), BossPhase::PhaseOne);
    }

    fn enter_phase(runtime: &mut BossRuntime, start: u64, index: u8) {
        enter_phase_one(runtime, start);
        if index >= 1 {
            runtime.tick(BossFrame {
                hp_permille: 650,
                ..frame(start + 73)
            });
            assert_eq!(runtime.phase(), BossPhase::PhaseTwo);
            runtime.tick(frame(start + 73 + u64::from(BOSS_PHASE_INVULNERABLE_TICKS)));
        }
        if index >= 2 {
            runtime.tick(BossFrame {
                hp_permille: 300,
                ..frame(start + 73 + 2 * u64::from(BOSS_PHASE_INVULNERABLE_TICKS))
            });
            assert_eq!(runtime.phase(), BossPhase::PhaseThree);
            runtime.tick(frame(
                start + 73 + 3 * u64::from(BOSS_PHASE_INVULNERABLE_TICKS),
            ));
        }
    }

    fn schedule(runtime: &mut BossRuntime, index: u8, tick: u64, seed: u32) -> BossTickEvents {
        runtime.apply_command(BossCommand::SchedulePattern { index, tick, seed })
    }

    fn event(events: &BossTickEvents, index: usize) -> BossEvent {
        *events.get(index).expect("expected an event")
    }

    #[test]
    fn every_catalog_boss_has_a_runtime_and_its_original_script() {
        assert_eq!(ALL_BOSS_SCRIPTS.len(), 20);
        for script in ALL_BOSS_SCRIPTS {
            let runtime = BossRuntime::new(script.boss).expect("every encounter is registered");
            assert_eq!(runtime.boss(), script.boss);
            assert_eq!(runtime.script(), &script);
            assert_eq!(runtime.phase(), BossPhase::Intro);
        }
    }

    #[test]
    fn all_sixty_authored_phases_are_reachable_and_return_their_own_script() {
        for script in ALL_BOSS_SCRIPTS {
            for phase_index in 0..3 {
                let mut runtime = BossRuntime::new(script.boss).unwrap();
                enter_phase(&mut runtime, 100, phase_index);
                assert_eq!(
                    runtime.phase(),
                    [
                        BossPhase::PhaseOne,
                        BossPhase::PhaseTwo,
                        BossPhase::PhaseThree,
                    ][usize::from(phase_index)]
                );
                assert_eq!(runtime.current_phase_script(), script.phase(phase_index));
            }
        }
    }

    #[test]
    fn every_authored_phase_uses_a_different_primary_and_secondary_kind() {
        for script in ALL_BOSS_SCRIPTS {
            let phases = [script.phase_one, script.phase_two, script.phase_three];
            for (index, phase) in phases.into_iter().enumerate() {
                let expected_index = [0_u8, 1, 2][index];
                let mut runtime = BossRuntime::new(script.boss).unwrap();
                enter_phase(&mut runtime, 10, expected_index);
                let primary = runtime
                    .ready_pattern(0, runtime.last_tick.unwrap())
                    .unwrap();
                assert_eq!(primary.kind, phase.primary.kind);
                if let Some(secondary) = phase.secondary {
                    let candidate = runtime
                        .ready_pattern(1, runtime.last_tick.unwrap())
                        .unwrap();
                    assert_eq!(candidate.kind, secondary.kind);
                } else {
                    assert!(runtime
                        .ready_pattern(1, runtime.last_tick.unwrap())
                        .is_none());
                }
                assert!(phase.primary.is_valid(ARENA_W, 8.0));
            }
            assert_ne!(
                phases[0].primary.kind, phases[1].primary.kind,
                "{:?}",
                script.boss
            );
            assert_ne!(
                phases[1].primary.kind, phases[2].primary.kind,
                "{:?}",
                script.boss
            );
            assert_ne!(
                phases[0].primary.kind, phases[2].primary.kind,
                "{:?}",
                script.boss
            );
        }
    }

    #[test]
    fn every_authored_phase_pattern_emits_valid_deterministic_geometry() {
        for script in ALL_BOSS_SCRIPTS {
            let phases = [script.phase_one, script.phase_two, script.phase_three];
            for (index, phase) in phases.into_iter().enumerate() {
                let phase_index = [0_u8, 1, 2][index];
                let mut runtime = BossRuntime::new(script.boss).unwrap();
                enter_phase(&mut runtime, 100, phase_index);
                let tick = runtime.last_tick.unwrap();
                let candidates = [Some(phase.primary), phase.secondary];
                for (pattern_index, expected) in candidates.into_iter().enumerate() {
                    let Some(expected) = expected else { continue };
                    let output = schedule(&mut runtime, pattern_index as u8, tick, 7);
                    let BossEvent::PatternScheduled { spec, seed, .. } = event(&output, 0) else {
                        panic!(
                            "missing pattern event for {:?} P{}",
                            script.boss,
                            phase_index + 1
                        );
                    };
                    assert_eq!(spec.kind, expected.kind);
                    let emitted = PatternEmitter::emit(
                        spec,
                        Vec2::new(225.0, 120.0),
                        Vec2::new(240.0, 600.0),
                        seed,
                    );
                    let emission = match emitted {
                        Ok(emission) => emission,
                        Err(error) => panic!(
                            "{:?} P{} index {}: {error:?}",
                            script.boss,
                            phase_index + 1,
                            pattern_index
                        ),
                    };
                    assert!((1..=64).contains(&emission.len));
                    assert!(emission.instances[..usize::from(emission.len)].iter().all(
                        |instance| instance.position.is_finite()
                            && instance.velocity.is_finite()
                            && instance.radius.is_finite()
                            && instance.damage.is_finite()
                    ));
                }
            }
        }
    }

    #[test]
    fn hp_651_does_not_transition_but_hp_650_enters_only_phase_two() {
        let mut runtime = BossRuntime::new(BossId::Apex01).unwrap();
        enter_phase_one(&mut runtime, 0);
        assert!(runtime
            .tick(BossFrame {
                hp_permille: 651,
                ..frame(73)
            })
            .is_empty());
        let events = runtime.tick(BossFrame {
            hp_permille: 650,
            ..frame(74)
        });
        assert_eq!(runtime.phase(), BossPhase::PhaseTwo);
        assert!(events.iter().any(|event| matches!(
            event,
            BossEvent::PhaseChanged {
                phase: BossPhase::PhaseTwo,
                ..
            }
        )));
    }

    #[test]
    fn hp_301_does_not_transition_but_hp_300_enters_only_phase_three() {
        let mut runtime = BossRuntime::new(BossId::Apex01).unwrap();
        enter_phase(&mut runtime, 0, 1);
        let transition_end = 73 + u64::from(BOSS_PHASE_INVULNERABLE_TICKS);
        assert!(runtime
            .tick(BossFrame {
                hp_permille: 300,
                ..frame(transition_end - 1)
            })
            .is_empty());
        assert_eq!(runtime.phase(), BossPhase::PhaseTwo);
        let events = runtime.tick(BossFrame {
            hp_permille: 300,
            ..frame(transition_end)
        });
        assert_eq!(runtime.phase(), BossPhase::PhaseThree);
        assert!(events.iter().any(|event| matches!(
            event,
            BossEvent::PhaseChanged {
                phase: BossPhase::PhaseThree,
                ..
            }
        )));
    }

    #[test]
    fn health_zero_cannot_skip_phase_two_during_or_after_the_transition_call() {
        let mut runtime = BossRuntime::new(BossId::Apex01).unwrap();
        enter_phase_one(&mut runtime, 10);
        runtime.tick(BossFrame {
            hp_permille: 0,
            ..frame(83)
        });
        for tick in 84..=150 {
            runtime.tick(BossFrame {
                hp_permille: 0,
                ..frame(tick)
            });
            assert!(matches!(
                runtime.phase(),
                BossPhase::PhaseTwo | BossPhase::PhaseThree
            ));
        }
        assert_eq!(runtime.phase(), BossPhase::PhaseThree);
    }

    #[test]
    fn every_hp_value_respects_both_inclusive_thresholds_and_no_threshold_above_them() {
        for hp in 0..=1_000 {
            let mut phase_one = BossRuntime::new(BossId::Titan02).unwrap();
            enter_phase_one(&mut phase_one, 0);
            phase_one.tick(BossFrame {
                hp_permille: hp,
                ..frame(73)
            });
            assert_eq!(
                phase_one.phase(),
                if hp <= 650 {
                    BossPhase::PhaseTwo
                } else {
                    BossPhase::PhaseOne
                },
                "phase one HP {hp}"
            );

            let mut phase_two = BossRuntime::new(BossId::Titan02).unwrap();
            enter_phase(&mut phase_two, 0, 1);
            let tick = 73 + u64::from(BOSS_PHASE_INVULNERABLE_TICKS);
            phase_two.tick(BossFrame {
                hp_permille: hp,
                ..frame(tick)
            });
            assert_eq!(
                phase_two.phase(),
                if hp <= 300 {
                    BossPhase::PhaseThree
                } else {
                    BossPhase::PhaseTwo
                },
                "phase two HP {hp}"
            );
        }
    }

    #[test]
    fn intro_lasts_exactly_seventy_two_ticks_and_is_invulnerable_until_its_boundary() {
        let mut runtime = BossRuntime::new(BossId::Chrono03).unwrap();
        assert_eq!(runtime.remaining_ticks(0), 0);
        let events = runtime.tick(frame(500));
        assert_eq!(runtime.phase(), BossPhase::Intro);
        assert_eq!(runtime.remaining_ticks(500), 72);
        assert!(runtime.is_invulnerable(571));
        assert!(!runtime.is_invulnerable(572));
        assert_eq!(
            event(&events, 0),
            BossEvent::IntroStarted {
                formation: runtime.script().intro_formation,
                ticks: 72,
                hint: Some(crate::encounters::act_01_05::INTRO_HINTS[2]),
            }
        );
        assert!(runtime.tick(frame(571)).is_empty());
        let events = runtime.tick(frame(572));
        assert_eq!(runtime.phase(), BossPhase::PhaseOne);
        assert_eq!(runtime.remaining_ticks(572), 0);
        assert!(events.iter().any(|event| matches!(
            event,
            BossEvent::PhaseChanged {
                phase: BossPhase::PhaseOne,
                invulnerable_ticks: 0
            }
        )));
        assert!(runtime.ready_pattern(0, 572).is_some());
    }

    #[test]
    fn phase_change_has_exactly_forty_eight_invulnerable_and_attackless_ticks() {
        let mut runtime = BossRuntime::new(BossId::Chrono03).unwrap();
        enter_phase_one(&mut runtime, 20);
        let changed = 92;
        runtime.tick(BossFrame {
            hp_permille: 650,
            ..frame(changed)
        });
        assert_eq!(runtime.remaining_ticks(changed), 48);
        assert!(runtime.is_invulnerable(changed));
        for tick in changed..changed + 48 {
            assert!(runtime.is_invulnerable(tick));
            assert!(runtime.ready_pattern(0, tick).is_none());
        }
        assert!(!runtime.is_invulnerable(changed + 48));
        assert!(runtime.ready_pattern(0, changed + 48).is_some());
    }

    #[test]
    fn missing_or_unknown_parts_never_report_health_or_damage() {
        let runtime = BossRuntime::new(BossId::Titan02).unwrap();
        assert!(runtime.part_health(u8::MAX).is_none());
        assert!(runtime.part_health(2).is_none());
        assert!(runtime.part_mount(u8::MAX).is_none());
        assert!(runtime.part_position(u8::MAX, Vec2::ZERO, 12.0).is_none());
    }

    #[test]
    fn authored_part_mounts_project_each_of_the_four_diagonal_offsets() {
        let runtime = BossRuntime::new(BossId::Nexus20).unwrap();
        let origin = Vec2::new(200.0, 300.0);
        let diagonal = 20.0 * core::f32::consts::FRAC_1_SQRT_2;
        let mounts = [
            (PartMount::UpperLeft, Vec2::new(-diagonal, -diagonal)),
            (PartMount::UpperRight, Vec2::new(diagonal, -diagonal)),
            (PartMount::LowerLeft, Vec2::new(-diagonal, diagonal)),
            (PartMount::LowerRight, Vec2::new(diagonal, diagonal)),
        ];
        for (index, (mount, offset)) in mounts.into_iter().enumerate() {
            let id = runtime.script().parts[index].id;
            assert_eq!(runtime.part_mount(id), Some(mount));
            let position = runtime.part_position(id, origin, 20.0).unwrap();
            assert!((position.x - origin.x - offset.x).abs() < 1.0e-4);
            assert!((position.y - origin.y - offset.y).abs() < 1.0e-4);
        }
    }

    #[test]
    fn part_position_rejects_nonfinite_or_negative_offsets_and_centers() {
        let runtime = BossRuntime::new(BossId::Nexus20).unwrap();
        for (position, distance) in [
            (Vec2::new(f32::NAN, 0.0), 10.0),
            (Vec2::new(0.0, f32::INFINITY), 10.0),
            (Vec2::ZERO, f32::NAN),
            (Vec2::ZERO, f32::INFINITY),
            (Vec2::ZERO, -1.0),
        ] {
            assert!(runtime.part_position(0, position, distance).is_none());
        }
        assert_eq!(runtime.part_position(0, Vec2::ZERO, 0.0), Some(Vec2::ZERO));
    }

    #[test]
    fn runtime_hash_contains_every_authored_part_mount() {
        let runtime = BossRuntime::new(BossId::Nexus20).unwrap();
        let words = state_words(&runtime);
        for (index, part) in runtime.script().parts.iter().enumerate() {
            assert_eq!(words[19 + index * 2], u64::from(part.mount as u8));
        }
    }

    #[test]
    fn primary_and_secondary_pattern_cooldowns_are_independent_and_half_open() {
        let mut runtime = BossRuntime::new(BossId::Apex01).unwrap();
        enter_phase_one(&mut runtime, 50);
        let first_tick = 122;
        let primary = runtime.ready_pattern(0, first_tick).unwrap();
        let secondary = runtime.ready_pattern(1, first_tick).unwrap();
        let primary_ready = first_tick + u64::from(primary.cooldown_ticks);
        let secondary_ready = first_tick + u64::from(secondary.cooldown_ticks);
        schedule(&mut runtime, 0, first_tick, 1);
        schedule(&mut runtime, 1, first_tick, 2);
        assert!(runtime.ready_pattern(0, first_tick).is_none());
        assert!(runtime.ready_pattern(1, first_tick).is_none());
        runtime.tick(frame(first_tick + 1));
        assert!(runtime.ready_pattern(0, primary_ready - 1).is_none());
        assert!(runtime.ready_pattern(1, secondary_ready - 1).is_none());
        assert!(runtime.ready_pattern(0, primary_ready).is_some());
        assert!(runtime.ready_pattern(1, secondary_ready).is_some());
    }

    #[test]
    fn blocked_pattern_slots_do_not_consume_cooldown_or_emit_abilities() {
        let mut runtime = BossRuntime::new(BossId::Titan02).unwrap();
        enter_phase_one(&mut runtime, 0);
        let tick = 72;
        runtime.tick(BossFrame {
            allowed_patterns: 0b10,
            ..frame(tick)
        });
        assert!(runtime.ready_pattern(0, tick).is_none());
        let secondary = runtime.ready_pattern(1, tick).unwrap();
        let events = schedule(&mut runtime, 1, tick, 8);
        assert_eq!(
            secondary.kind,
            runtime.script().phase_one.secondary.unwrap().kind
        );
        assert!(!events
            .iter()
            .any(|event| matches!(event, BossEvent::AbilityStarted { .. })));
        assert!(runtime.ready_pattern(0, tick).is_none());
        runtime.tick(BossFrame {
            allowed_patterns: 0b11,
            ..frame(tick + 1)
        });
        assert!(runtime.ready_pattern(0, tick + 1).is_some());
    }

    #[test]
    fn disallowed_secondary_does_not_charge_its_cooldown() {
        let mut runtime = BossRuntime::new(BossId::Apex01).unwrap();
        enter_phase_one(&mut runtime, 0);
        runtime.tick(BossFrame {
            allowed_patterns: 1,
            ..frame(72)
        });
        assert!(runtime.ready_pattern(1, 72).is_none());
        runtime.tick(BossFrame {
            allowed_patterns: 3,
            ..frame(73)
        });
        assert!(runtime.ready_pattern(1, 73).is_some());
    }

    #[test]
    fn phase_ability_and_seed_are_emitted_only_after_scheduler_accepts_primary() {
        let mut runtime = BossRuntime::new(BossId::Titan02).unwrap();
        enter_phase_one(&mut runtime, 0);
        let peek = runtime.ready_pattern(0, 72).unwrap();
        assert!(runtime.ready_pattern(0, 72).is_some());
        let events = schedule(&mut runtime, 0, 72, 0x1234_5678);
        assert_eq!(
            event(&events, 0),
            BossEvent::PatternScheduled {
                index: 0,
                spec: peek,
                seed: 0x1234_5678
            }
        );
        assert_eq!(events.len(), 1);
        assert!(!events
            .iter()
            .any(|event| matches!(event, BossEvent::AbilityStarted { .. })));
        assert_eq!(
            runtime.next_pattern_at[0],
            72 + u64::from(peek.cooldown_ticks)
        );
    }

    #[test]
    fn scheduled_ability_matches_the_authored_phase_and_fires_once() {
        for script in ALL_BOSS_SCRIPTS {
            let mut runtime = BossRuntime::new(script.boss).unwrap();
            enter_phase_one(&mut runtime, 0);
            let events = schedule(&mut runtime, 0, 72, 99);
            assert_eq!(events.iter().any(|event| matches!(event, BossEvent::AbilityStarted { ability, .. } if *ability == script.phase_one.ability)), !matches!(script.phase_one.ability, BossAbility::None), "{:?}", script.boss);
            assert!(schedule(&mut runtime, 0, 72, 99).is_empty());
        }
    }

    #[test]
    fn invalid_indices_stale_ticks_and_unstarted_commands_are_inert() {
        let mut runtime = BossRuntime::new(BossId::Apex01).unwrap();
        assert!(runtime.ready_pattern(0, 0).is_none());
        assert!(runtime
            .apply_command(BossCommand::SchedulePattern {
                index: 0,
                tick: 0,
                seed: 1
            })
            .is_empty());
        enter_phase_one(&mut runtime, 0);
        assert!(runtime.ready_pattern(2, 72).is_none());
        assert!(runtime
            .apply_command(BossCommand::SchedulePattern {
                index: 2,
                tick: 72,
                seed: 1
            })
            .is_empty());
        assert!(runtime
            .apply_command(BossCommand::SchedulePattern {
                index: 0,
                tick: 73,
                seed: 1
            })
            .is_empty());
        assert!(runtime.tick(frame(71)).is_empty());
        assert_eq!(runtime.phase(), BossPhase::PhaseOne);
    }

    #[test]
    fn disabled_pattern_parts_gate_their_slot_without_consuming_its_cooldown() {
        let mut runtime = BossRuntime::new(BossId::Cyclone05).unwrap();
        enter_phase_one(&mut runtime, 0);
        let part = runtime.script().parts[..usize::from(runtime.script().part_count)]
            .iter()
            .find(|part| part.effect == (PartEffect::DisablePattern { index: 1 }))
            .unwrap();
        let hit =
            runtime.apply_command(BossCommand::HitPart(PartHit::new(part.id, f32::MAX, None)));
        assert!(hit.part_hit().unwrap().broken);
        assert!(runtime.ready_pattern(1, 72).is_none());
        assert!(runtime.ready_pattern(0, 72).is_some());
    }

    #[test]
    fn boss_frame_external_mask_is_applied_before_emission_and_core_ability() {
        let mut runtime = BossRuntime::new(BossId::Brood04).unwrap();
        enter_phase_one(&mut runtime, 0);
        let summon_part = runtime.script().parts[0];
        runtime.apply_command(BossCommand::HitPart(PartHit::new(
            summon_part.id,
            f32::MAX,
            None,
        )));
        assert!(runtime.summons_disabled());
        runtime.tick(BossFrame {
            allowed_patterns: 0,
            ..frame(72)
        });
        assert!(runtime.ready_pattern(0, 72).is_none());
        assert!(runtime
            .apply_command(BossCommand::SchedulePattern {
                index: 0,
                tick: 72,
                seed: 4
            })
            .is_empty());
        runtime.tick(BossFrame {
            allowed_patterns: 3,
            ..frame(73)
        });
        let events = schedule(&mut runtime, 0, 73, 4);
        assert!(events
            .iter()
            .any(|event| matches!(event, BossEvent::PatternScheduled { .. })));
        assert!(!events
            .iter()
            .any(|event| matches!(event, BossEvent::AbilityStarted { .. })));
    }

    #[test]
    fn destroy_every_seraph_healing_part_to_disable_heal_abilities() {
        let mut runtime = BossRuntime::new(BossId::Seraph18).unwrap();
        enter_phase_one(&mut runtime, 0);
        let parts = runtime.script().parts;
        let part_count = usize::from(runtime.script().part_count);
        for part in parts[..part_count].iter().copied() {
            runtime.apply_command(BossCommand::HitPart(PartHit::new(
                part.id,
                f32::MAX,
                Some(Element::Corrosive),
            )));
        }
        assert!(runtime.healing_disabled());
        let events = schedule(&mut runtime, 0, 72, 7);
        assert!(events
            .iter()
            .any(|event| matches!(event, BossEvent::PatternScheduled { .. })));
        assert!(!events.iter().any(|event| matches!(
            event,
            BossEvent::AbilityStarted {
                ability: BossAbility::Heal { .. },
                ..
            }
        )));
    }

    #[test]
    fn part_speed_reduction_is_reported_and_applied_to_phase_movement() {
        let mut runtime = BossRuntime::new(BossId::Apex01).unwrap();
        enter_phase_one(&mut runtime, 0);
        assert_eq!(runtime.speed_multiplier(), 1.0);
        let parts = runtime.script().parts;
        let part_count = usize::from(runtime.script().part_count);
        for part in parts[..part_count].iter().copied() {
            runtime.apply_command(BossCommand::HitPart(PartHit::new(
                part.id,
                f32::MAX,
                Some(Element::Volt),
            )));
        }
        assert!((runtime.speed_multiplier() - 0.7 * 0.7).abs() < 1.0e-6);
    }

    #[test]
    fn phase_speed_modifiers_remain_live_when_a_boss_moves_between_stages() {
        let mut runtime = BossRuntime::new(BossId::Apex01).unwrap();
        enter_phase(&mut runtime, 0, 2);
        assert!((runtime.speed_multiplier() - 1.5).abs() < 1.0e-6);
    }

    #[test]
    fn breakable_radius_reductions_change_emitted_area_and_stack_deterministically() {
        let mut runtime = BossRuntime::new(BossId::Titan02).unwrap();
        enter_phase_one(&mut runtime, 0);
        let initial = runtime.ready_pattern(0, 72).unwrap().radius;
        let parts = runtime.script().parts;
        let part_count = usize::from(runtime.script().part_count);
        for part in parts[..part_count].iter().copied() {
            runtime.apply_command(BossCommand::HitPart(PartHit::new(
                part.id,
                f32::MAX,
                Some(Element::Corrosive),
            )));
        }
        assert!((runtime.hazard_radius_multiplier() - 0.65 * 0.65).abs() < 1.0e-6);
        let reduced = runtime.ready_pattern(0, 72).unwrap().radius;
        assert!((reduced - initial * 0.65 * 0.65).abs() < 1.0e-5);
    }

    #[test]
    fn exact_weakness_adds_fifty_percent_damage_without_weakness_overflow() {
        let mut runtime = BossRuntime::new(BossId::Apex01).unwrap();
        enter_phase_one(&mut runtime, 0);
        let part = runtime.script().parts[0];
        let initial = runtime.part_health(part.id).unwrap();
        let hit = runtime.apply_command(BossCommand::HitPart(PartHit::new(
            part.id,
            100.0,
            part.weakness,
        )));
        let result = hit.part_hit().unwrap();
        assert!(!result.broken);
        assert_eq!(result.applied_damage, 150.0);
        assert_eq!(result.stagger_budget, 75.0);
        assert_eq!(runtime.part_health(part.id), Some(initial - 150.0));
        assert_eq!(hit.len(), 1);
        assert_eq!(
            event(&hit, 0),
            BossEvent::PartDamaged {
                id: part.id,
                applied_damage: 150.0,
                stagger_budget: 75.0
            }
        );
    }

    #[test]
    fn wrong_or_missing_weakness_does_not_get_bonus_damage() {
        let mut runtime = BossRuntime::new(BossId::Apex01).unwrap();
        enter_phase_one(&mut runtime, 0);
        let part = runtime.script().parts[0];
        let other = [
            Element::Thermal,
            Element::Cryo,
            Element::Corrosive,
            Element::Gravity,
            Element::Radiant,
        ]
        .into_iter()
        .find(|element| Some(*element) != part.weakness)
        .unwrap();
        let result = runtime
            .apply_command(BossCommand::HitPart(PartHit::new(
                part.id,
                100.0,
                Some(other),
            )))
            .part_hit()
            .unwrap();
        assert_eq!(result.applied_damage, 100.0);
    }

    #[test]
    fn weakness_window_has_exact_tick_duration_and_boss_damage_multiplier() {
        let mut runtime = BossRuntime::new(BossId::Fury08).unwrap();
        enter_phase_one(&mut runtime, 0);
        let part = runtime.script().parts[0];
        let first_hit = runtime.apply_command(BossCommand::HitPart(PartHit::new(
            part.id,
            100.0,
            part.weakness,
        )));
        assert_eq!(first_hit.part_hit().unwrap().applied_damage, 150.0);
        assert!(runtime.part_health(part.id).unwrap() > 0.0);
        let result = runtime.apply_command(BossCommand::HitPart(PartHit::new(
            part.id,
            100.0,
            part.weakness,
        )));
        assert!(result.part_hit().unwrap().broken);
        assert_eq!(runtime.damage_multiplier(), 1.5);
        assert_eq!(runtime.damage_multiplier_at(281), 1.5);
        assert_eq!(runtime.damage_multiplier_at(282), 1.0);
        runtime.tick(frame(72));
        assert_eq!(runtime.damage_multiplier(), 1.5);
        runtime.tick(frame(282));
        assert_eq!(runtime.damage_multiplier(), 1.0);
        assert!(result
            .iter()
            .any(|event| matches!(event, BossEvent::WeakPointOpened { ticks: 210 })));
    }

    #[test]
    fn boss_part_effect_is_reported_only_when_part_health_reaches_zero() {
        let mut runtime = BossRuntime::new(BossId::Seraph18).unwrap();
        enter_phase_one(&mut runtime, 0);
        let spec = runtime.script().parts[0];
        let first = runtime.apply_command(BossCommand::HitPart(PartHit::new(spec.id, 1.0, None)));
        assert!(!first.part_hit().unwrap().broken);
        assert!(!runtime.healing_disabled());
        let last =
            runtime.apply_command(BossCommand::HitPart(PartHit::new(spec.id, f32::MAX, None)));
        assert_eq!(last.part_hit().unwrap().effect, Some(spec.effect));
        assert!(runtime.healing_disabled());
        assert!(
            matches!(event(&last, 0), BossEvent::PartBroken { id, effect: PartEffect::DisableHealing, .. } if id == spec.id)
        );
    }

    #[test]
    fn core_can_take_part_hit_stagger_budget_directly_from_the_returned_events() {
        let mut runtime = BossRuntime::new(BossId::Apex01).unwrap();
        enter_phase_one(&mut runtime, 0);
        let part = runtime.script().parts[0];
        let events = runtime.apply_command(BossCommand::HitPart(PartHit::new(
            part.id,
            10.0,
            Some(Element::Volt),
        )));
        let result = events.part_hit().unwrap();
        assert_eq!(result.id, part.id);
        assert_eq!(result.stagger_budget, 7.5);
        assert!(!result.broken);
        assert_eq!(result.effect, None);
    }

    #[test]
    fn max_finite_part_damage_is_capped_to_part_health_and_remains_finite() {
        let mut runtime = BossRuntime::new(BossId::Apex01).unwrap();
        enter_phase_one(&mut runtime, 0);
        let part = runtime.script().parts[0];
        let maximum = runtime.part_health(part.id).unwrap();
        let result = runtime
            .apply_command(BossCommand::HitPart(PartHit::new(
                part.id,
                f32::MAX,
                Some(Element::Volt),
            )))
            .part_hit()
            .unwrap();
        assert!(result.broken);
        assert_eq!(result.applied_damage, maximum);
        assert_eq!(result.stagger_budget, maximum * 0.5);
        assert_eq!(runtime.part_health(part.id), Some(0.0));
        assert!(result.applied_damage.is_finite());
        assert!(runtime
            .apply_command(BossCommand::HitPart(PartHit::new(
                part.id,
                f32::MAX,
                Some(Element::Volt)
            )))
            .is_empty());
    }

    #[test]
    fn all_aoe_and_movement_part_effects_reach_their_runtime_queries() {
        let mut speed = BossRuntime::new(BossId::Apex01).unwrap();
        enter_phase_one(&mut speed, 0);
        let parts = speed.script().parts;
        let part_count = usize::from(speed.script().part_count);
        for part in parts[..part_count].iter().copied() {
            speed.apply_command(BossCommand::HitPart(PartHit::new(
                part.id,
                f32::MAX,
                part.weakness,
            )));
        }
        assert!(speed.speed_multiplier() < 1.0);

        let mut radius = BossRuntime::new(BossId::Titan02).unwrap();
        enter_phase_one(&mut radius, 0);
        let parts = radius.script().parts;
        let part_count = usize::from(radius.script().part_count);
        for part in parts[..part_count].iter().copied() {
            radius.apply_command(BossCommand::HitPart(PartHit::new(
                part.id,
                f32::MAX,
                part.weakness,
            )));
        }
        assert!(radius.hazard_radius_multiplier() < 1.0);
    }

    #[test]
    fn disabled_pattern_effects_only_mask_the_authored_slot() {
        let mut runtime = BossRuntime::new(BossId::Cyclone05).unwrap();
        enter_phase_one(&mut runtime, 0);
        let part = runtime.script().parts[..usize::from(runtime.script().part_count)]
            .iter()
            .find(|part| part.effect == (PartEffect::DisablePattern { index: 1 }))
            .unwrap();
        runtime.apply_command(BossCommand::HitPart(PartHit::new(
            part.id,
            f32::MAX,
            part.weakness,
        )));
        assert!(runtime.ready_pattern(0, 72).is_some());
        assert!(runtime.ready_pattern(1, 72).is_none());
    }

    #[test]
    fn externally_staggered_transition_cancels_once_and_preserves_attack_cooldown() {
        let mut runtime = BossRuntime::new(BossId::Apex01).unwrap();
        enter_phase_one(&mut runtime, 0);
        let scheduled = runtime.ready_pattern(0, 72).unwrap();
        schedule(&mut runtime, 0, 72, 5);
        runtime.tick(BossFrame {
            externally_staggered: true,
            ..frame(73)
        });
        assert!(runtime.ready_pattern(0, 73).is_none());
        let events = runtime.tick(BossFrame {
            externally_staggered: true,
            ..frame(74)
        });
        assert!(events.is_empty());
        runtime.tick(frame(75));
        assert!(runtime
            .ready_pattern(0, 72 + u64::from(scheduled.cooldown_ticks) - 1)
            .is_none());
        assert!(runtime
            .ready_pattern(0, 72 + u64::from(scheduled.cooldown_ticks))
            .is_some());
    }

    #[test]
    fn explicit_stagger_cancellation_event_does_not_reset_the_cooldown() {
        let mut runtime = BossRuntime::new(BossId::Apex01).unwrap();
        enter_phase_one(&mut runtime, 0);
        let spec = runtime.ready_pattern(0, 72).unwrap();
        schedule(&mut runtime, 0, 72, 11);
        let cancelled = runtime.apply_command(BossCommand::CancelPatterns);
        assert_eq!(
            event(&cancelled, 0),
            BossEvent::PatternsCancelled { tick: 72 }
        );
        assert_eq!(
            runtime.next_pattern_at[0],
            72 + u64::from(spec.cooldown_ticks)
        );
    }

    #[test]
    fn external_pattern_mask_ignores_unknown_bits_and_reopens_without_cooldown_spend() {
        let mut runtime = BossRuntime::new(BossId::Apex01).unwrap();
        enter_phase_one(&mut runtime, 0);
        runtime.tick(BossFrame {
            allowed_patterns: 0xFC,
            ..frame(72)
        });
        assert!(runtime.ready_pattern(0, 72).is_none());
        assert_eq!(runtime.allowed_patterns, 0);
        runtime.tick(frame(73));
        assert!(runtime.ready_pattern(0, 73).is_some());
    }

    #[test]
    fn finisher_starts_on_death_runs_thirty_nine_ticks_then_finishes_once() {
        let mut runtime = BossRuntime::new(BossId::Nexus20).unwrap();
        enter_phase_one(&mut runtime, 20);
        let start = 92;
        let events = runtime.tick(BossFrame {
            alive: false,
            ..frame(start)
        });
        assert_eq!(runtime.phase(), BossPhase::Finisher);
        assert_eq!(runtime.remaining_ticks(start), 39);
        assert!(runtime.is_invulnerable(start));
        assert_eq!(
            event(&events, 0),
            BossEvent::PatternsCancelled { tick: start }
        );
        assert_eq!(event(&events, 1), BossEvent::FinisherStarted { ticks: 39 });
        runtime.tick(BossFrame {
            alive: true,
            ..frame(start + 38)
        });
        assert_eq!(runtime.phase(), BossPhase::Finisher);
        assert_eq!(runtime.remaining_ticks(start + 38), 1);
        let finished = runtime.tick(BossFrame {
            alive: false,
            ..frame(start + 39)
        });
        assert_eq!(runtime.phase(), BossPhase::Finished);
        assert_eq!(runtime.remaining_ticks(start + 39), 0);
        assert_eq!(event(&finished, 0), BossEvent::FinisherCompleted);
        assert!(runtime.tick(frame(start + 40)).is_empty());
        assert_eq!(runtime.phase(), BossPhase::Finished);
        assert!(runtime.is_invulnerable(start + 40));
    }

    #[test]
    fn death_on_the_first_frame_skips_unseen_intro_and_starts_the_finisher() {
        let mut runtime = BossRuntime::new(BossId::Maw17).unwrap();
        let events = runtime.tick(BossFrame {
            alive: false,
            ..frame(700)
        });
        assert_eq!(runtime.phase(), BossPhase::Finisher);
        assert_eq!(events.len(), 2);
        assert!(!events
            .iter()
            .any(|event| matches!(event, BossEvent::IntroStarted { .. })));
        assert!(matches!(
            event(&events, 1),
            BossEvent::FinisherStarted { ticks: 39 }
        ));
    }

    #[test]
    fn dead_boss_rejects_hits_schedules_cancellations_and_phase_changes() {
        let mut runtime = BossRuntime::new(BossId::Apex01).unwrap();
        enter_phase_one(&mut runtime, 0);
        runtime.tick(BossFrame {
            alive: false,
            ..frame(72)
        });
        let health = runtime.part_health(0).unwrap();
        assert!(runtime
            .apply_command(BossCommand::HitPart(PartHit::new(
                0,
                100.0,
                Some(Element::Volt)
            )))
            .is_empty());
        assert_eq!(runtime.part_health(0), Some(health));
        assert!(runtime
            .apply_command(BossCommand::SchedulePattern {
                index: 0,
                tick: 72,
                seed: 1
            })
            .is_empty());
        assert!(runtime
            .tick(BossFrame {
                hp_permille: 0,
                ..frame(73)
            })
            .is_empty());
        assert_eq!(runtime.phase(), BossPhase::Finisher);
    }

    #[test]
    fn invalid_part_commands_are_rejected_without_mutating_part_or_hash_state() {
        let mut runtime = BossRuntime::new(BossId::Apex01).unwrap();
        enter_phase_one(&mut runtime, 0);
        let before = state_words(&runtime);
        for hit in [
            PartHit::new(255, 10.0, None),
            PartHit::new(0, 0.0, None),
            PartHit::new(0, -1.0, None),
            PartHit::new(0, f32::NAN, None),
            PartHit::new(0, f32::INFINITY, Some(Element::Volt)),
        ] {
            assert!(runtime.apply_command(BossCommand::HitPart(hit)).is_empty());
        }
        assert_eq!(state_words(&runtime), before);
    }

    #[test]
    fn invalid_part_hits_are_rejected_during_the_intro_and_phase_transition() {
        let mut runtime = BossRuntime::new(BossId::Apex01).unwrap();
        runtime.tick(frame(0));
        assert!(runtime
            .apply_command(BossCommand::HitPart(PartHit::new(
                0,
                10.0,
                Some(Element::Volt)
            )))
            .is_empty());
        enter_phase_one(&mut runtime, 0);
        runtime.tick(BossFrame {
            hp_permille: 650,
            ..frame(72)
        });
        assert!(runtime.is_invulnerable(72));
        assert!(runtime
            .apply_command(BossCommand::HitPart(PartHit::new(
                0,
                10.0,
                Some(Element::Volt)
            )))
            .is_empty());
    }

    #[test]
    fn no_part_fixture_or_inactive_part_slot_can_be_damaged() {
        let mut runtime = BossRuntime::new(BossId::Apex01).unwrap();
        enter_phase_one(&mut runtime, 0);
        assert_eq!(runtime.part_health(u8::MAX), None);
        assert!(runtime
            .apply_command(BossCommand::HitPart(PartHit::new(u8::MAX, 10.0, None)))
            .is_empty());
    }

    #[test]
    fn state_hash_covers_every_timer_cooldown_part_and_external_gate() {
        let mut original = BossRuntime::new(BossId::Apex01).unwrap();
        let mut same = BossRuntime::new(BossId::Apex01).unwrap();
        enter_phase_one(&mut original, 0);
        enter_phase_one(&mut same, 0);
        let original_events = schedule(&mut original, 0, 72, 12);
        let same_events = schedule(&mut same, 0, 72, 12);
        assert_eq!(original_events, same_events);
        assert_eq!(state_words(&original), state_words(&same));

        let mut changed_cooldown = same.clone();
        changed_cooldown.next_pattern_at[1] += 1;
        assert_ne!(state_words(&original), state_words(&changed_cooldown));
        let mut changed_part = same.clone();
        changed_part.parts[0].health -= 1.0;
        assert_ne!(state_words(&original), state_words(&changed_part));
        let mut changed_mask = same.clone();
        changed_mask.allowed_patterns = 0;
        assert_ne!(state_words(&original), state_words(&changed_mask));
        let mut changed_phase = same.clone();
        changed_phase.transition_until = Some(120);
        assert_ne!(state_words(&original), state_words(&changed_phase));
        let mut changed_weakpoint = same.clone();
        changed_weakpoint.weak_point_until = Some(120);
        assert_ne!(state_words(&original), state_words(&changed_weakpoint));
        let mut changed_finisher = same.clone();
        changed_finisher.finisher_until = Some(120);
        assert_ne!(state_words(&original), state_words(&changed_finisher));
    }

    #[test]
    fn state_hash_records_stagger_edges_and_replay_seed_in_emitted_events() {
        let mut runtime = BossRuntime::new(BossId::Apex01).unwrap();
        enter_phase_one(&mut runtime, 0);
        let unstaggered = state_words(&runtime);
        runtime.tick(BossFrame {
            externally_staggered: true,
            ..frame(73)
        });
        assert_ne!(state_words(&runtime), unstaggered);
        assert!(schedule(&mut runtime, 0, 73, 1).is_empty());
        runtime.tick(frame(74));
        let first_seed = schedule(&mut runtime, 0, 74, 1);
        let mut replay = BossRuntime::new(BossId::Apex01).unwrap();
        enter_phase_one(&mut replay, 0);
        replay.tick(BossFrame {
            externally_staggered: true,
            ..frame(73)
        });
        replay.tick(frame(74));
        assert_eq!(first_seed, schedule(&mut replay, 0, 74, 1));
    }

    #[test]
    fn part_state_hash_stays_the_same_for_rejected_commands() {
        let mut runtime = BossRuntime::new(BossId::Apex01).unwrap();
        let before = state_words(&runtime);
        assert!(runtime
            .apply_command(BossCommand::HitPart(PartHit::new(
                0,
                f32::MAX,
                Some(Element::Volt)
            )))
            .is_empty());
        assert!(runtime
            .apply_command(BossCommand::CancelPatterns)
            .is_empty());
        assert_eq!(state_words(&runtime), before);
    }

    #[test]
    fn runtime_replay_matches_events_hashes_and_health_for_identical_inputs() {
        let mut first = BossRuntime::new(BossId::Nexus20).unwrap();
        let mut second = BossRuntime::new(BossId::Nexus20).unwrap();
        for tick in 0..500 {
            let mut first_frame = frame(tick);
            let mut second_frame = frame(tick);
            if tick == 100 || tick == 300 {
                first_frame.hp_permille = 650;
                second_frame.hp_permille = 650;
            }
            if tick == 400 {
                first_frame.hp_permille = 300;
                second_frame.hp_permille = 300;
            }
            let first_events = first.tick(first_frame);
            let second_events = second.tick(second_frame);
            assert_eq!(first_events, second_events);
            assert_eq!(first.phase(), second.phase());
            assert_eq!(state_words(&first), state_words(&second));
        }
    }

    #[test]
    fn ability_and_part_effects_are_not_mixed_into_the_large_pattern_emission() {
        let mut runtime = BossRuntime::new(BossId::Apex01).unwrap();
        enter_phase_one(&mut runtime, 0);
        let events = schedule(&mut runtime, 0, 72, 53);
        assert!(events.iter().any(|event| matches!(event, BossEvent::PatternScheduled { spec, seed: 53, .. } if spec.kind == PatternKind::AimedFan)));
        assert!(
            core::mem::size_of::<BossEvent>()
                < core::mem::size_of::<crate::patterns::PatternEmission>()
        );
        assert!(
            core::mem::size_of::<BossTickEvents>()
                < core::mem::size_of::<crate::patterns::PatternEmission>() * 2
        );
    }

    fn state_words(runtime: &BossRuntime) -> Vec<u64> {
        let mut words = Vec::new();
        runtime.write_state(|word| words.push(word));
        words
    }

    #[test]
    fn every_catalog_stage_cooldown_survives_a_shared_allowed_mask() {
        for script in ALL_BOSS_SCRIPTS {
            for phase_index in 0..3 {
                let mut runtime = BossRuntime::new(script.boss).unwrap();
                enter_phase(&mut runtime, 0, phase_index);
                let tick = runtime.last_tick.unwrap();
                let spec = runtime.ready_pattern(0, tick).unwrap();
                assert_eq!(
                    spec.cooldown_ticks,
                    script.phase(phase_index).unwrap().primary.cooldown_ticks
                );
                runtime.tick(BossFrame {
                    allowed_patterns: 2,
                    ..frame(tick)
                });
                assert!(runtime.ready_pattern(0, tick).is_none());
            }
        }
    }

    #[test]
    fn successful_phase_emission_scales_scripted_damage_without_invalidating_specs() {
        for script in ALL_BOSS_SCRIPTS {
            for (index, phase) in [script.phase_one, script.phase_two, script.phase_three]
                .into_iter()
                .enumerate()
            {
                let mut runtime = BossRuntime::new(script.boss).unwrap();
                enter_phase(&mut runtime, 0, [0, 1, 2][index]);
                let tick = runtime.last_tick.unwrap();
                let emitted = schedule(&mut runtime, 0, tick, 17);
                let BossEvent::PatternScheduled { spec, .. } = event(&emitted, 0) else {
                    panic!()
                };
                assert!(
                    (spec.damage
                        - phase.primary.damage * f32::from(phase.damage_permille) / 1_000.0)
                        .abs()
                        < 1.0e-4
                );
                assert_eq!(spec.speed, phase.primary.speed);
                assert_eq!(
                    runtime.speed_multiplier(),
                    f32::from(phase.speed_permille) / 1_000.0
                );
                assert!(
                    spec.is_valid(ARENA_W, 8.0),
                    "{:?} P{}",
                    script.boss,
                    index + 1
                );
            }
        }
    }

    #[test]
    fn failed_emission_validation_cannot_spend_a_pattern_cooldown() {
        let mut runtime = BossRuntime::new(BossId::Titan02).unwrap();
        enter_phase_one(&mut runtime, 0);
        runtime.allowed_patterns = 0;
        assert!(runtime
            .apply_command(BossCommand::SchedulePattern {
                index: 0,
                tick: 72,
                seed: 1
            })
            .is_empty());
        assert_eq!(runtime.next_pattern_at[0], 72);
        runtime.allowed_patterns = PATTERN_MASK;
        assert!(runtime.ready_pattern(0, 72).is_some());
    }

    #[test]
    fn weakpoint_extensions_keep_the_longest_active_expiry() {
        let mut runtime = BossRuntime::new(BossId::Hunter14).unwrap();
        enter_phase_one(&mut runtime, 0);
        for tick in [72, 73] {
            runtime.last_tick = Some(tick);
            let effect = PartEffect::OpenWeakPoint { ticks: 144 };
            runtime.apply_part_effect(3, effect, tick);
        }
        assert_eq!(runtime.weak_point_until, Some(217));
    }

    #[test]
    fn pattern_effect_bitmask_rejects_out_of_range_and_preserves_other_slot() {
        assert_eq!(
            pattern_effect_mask(PartEffect::DisablePattern { index: 0 }),
            1
        );
        assert_eq!(
            pattern_effect_mask(PartEffect::DisablePattern { index: 1 }),
            2
        );
        assert_eq!(
            pattern_effect_mask(PartEffect::DisablePattern { index: 2 }),
            0
        );
        assert_eq!(pattern_effect_mask(PartEffect::DisableHealing), 0);
    }

    #[test]
    fn no_invalid_pattern_emission_error_is_possible_for_any_scripted_candidate() {
        for script in ALL_BOSS_SCRIPTS {
            for phase in [script.phase_one, script.phase_two, script.phase_three] {
                for spec in [Some(phase.primary), phase.secondary].into_iter().flatten() {
                    assert!(PatternEmitter::emit(
                        spec,
                        Vec2::new(225.0, 120.0),
                        Vec2::new(225.0, 600.0),
                        0
                    )
                    .is_ok());
                }
            }
        }
    }

    #[test]
    fn invalid_emission_geometry_errors_are_owned_by_emitter_not_runtime_events() {
        let script = ALL_BOSS_SCRIPTS[0];
        let error = PatternEmitter::emit(
            script.phase_one.primary,
            Vec2::new(-1.0, 0.0),
            Vec2::ZERO,
            0,
        );
        assert_eq!(error, Err(EmissionError::InvalidGeometry));
    }
}
