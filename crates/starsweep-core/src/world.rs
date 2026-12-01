use starsweep_boss::patterns::PatternEmitter;
use starsweep_boss::scheduler::{
    BossInstance, CancellationReason, SkillCandidate, SkillClass, MAX_ACTIVE_BOSSES,
    MAX_SKILL_CANDIDATES,
};
use starsweep_boss::{
    BossAbility, BossCommand, BossEvent, BossFrame, BossPhase, BossRuntime, BossSummonRank,
    PatternKind,
};
use starsweep_combat::{
    DamageKind, DamagePacket, Element, GrazeContact, GrazeRing, MainRateMilestone, ReactionKind,
    ShipCombat, StatusApplication,
};
use starsweep_director::{
    DirectorEvent, DirectorFrame, DirectorState, RunMode, SpawnDirector, SpawnKind, SpawnRequest,
    TickEvents,
};
use starsweep_grid::{SpatialHashGrid, CELL_SIZE, GRID_COLS, GRID_ROWS};
use starsweep_math::GameRng;

use crate::collision::{circle_contact_time, swept_bounds};
use crate::entities::{ShipPool, ShipSpec, VirusPool, VirusSpec, MAX_SHIPS, MAX_VIRUSES};
use crate::events::{FxBuffer, FxEvent, FxKind};
use crate::hash::StateHasher;
use crate::ordnance::{EnemyOrbPool, EnemyOrbSpec, ProjectilePool, ProjectileSpec};
use crate::virus_behavior::{
    profile_for, species_index, step_ability, AbilityKind, AbilityPhaseState, ProjectilePattern,
    VirusAbilityInput, VirusAbilityOutput, VirusAbilityProfile,
};
use crate::{
    EnemyRank, EntityId, FrameInput, SpawnError, Vec2, VirusView, ARENA_H, ARENA_W, DT,
    MAX_ENEMY_ORBS,
};
use starsweep_content::{boss_spec, virus_spec, BossId, FormationId, VirusId, VirusRole};

#[path = "boss_encounter.rs"]
pub(crate) mod boss_encounter;
use boss_encounter::BossEncounters;

fn virus_element(species: VirusId) -> Option<Element> {
    match species {
        VirusId::Spore | VirusId::Berserk | VirusId::Explode => Some(Element::Thermal),
        VirusId::Slow | VirusId::Frost => Some(Element::Cryo),
        VirusId::Vampire => Some(Element::Corrosive),
        VirusId::Magnet | VirusId::Summoner => Some(Element::Volt),
        VirusId::Ghost | VirusId::Shield => Some(Element::Radiant),
        _ => None,
    }
}

fn director_threat_weight(role: VirusRole) -> u8 {
    match role {
        VirusRole::Baseline => 1,
        VirusRole::Assault => 2,
        VirusRole::Control
        | VirusRole::Breeder
        | VirusRole::Hazard
        | VirusRole::Support
        | VirusRole::Phase => 3,
    }
}

fn boss_spec_for_virus(species: VirusId) -> Option<BossId> {
    starsweep_content::BOSS_SPECS
        .iter()
        .find(|spec| spec.virus == species)
        .map(|spec| spec.id)
}

fn boss_instance_owner(instance: BossInstance) -> EntityId {
    EntityId {
        index: instance.instance_id as u16,
        generation: (instance.instance_id >> 16) as u16,
    }
}

fn effect_variant(effect: starsweep_boss::PartEffect) -> u8 {
    match effect {
        starsweep_boss::PartEffect::ReduceSpeed { .. } => 0,
        starsweep_boss::PartEffect::DisablePattern { .. } => 1,
        starsweep_boss::PartEffect::DisableHealing => 2,
        starsweep_boss::PartEffect::DisableSummons => 3,
        starsweep_boss::PartEffect::OpenWeakPoint { .. } => 4,
        starsweep_boss::PartEffect::ReduceHazardRadius { .. } => 5,
    }
}

const HIT_COOLDOWN_TICKS: u32 = 6;
const SHIP_INVINCIBLE_TICKS: u16 = 90;
const MAX_DEATH_SPELLS: usize = 128;
const MAX_SPORE_CLOUDS: usize = 48;
const RESONANCE_CELLS: usize = GRID_COLS * GRID_ROWS;
const SHIELD_ARC_DIRECTIONS: [Vec2; 16] = [
    Vec2::new(1.0, 0.0),
    Vec2::new(0.923_879_5, 0.382_683_43),
    Vec2::new(0.707_106_77, 0.707_106_77),
    Vec2::new(0.382_683_43, 0.923_879_5),
    Vec2::new(0.0, 1.0),
    Vec2::new(-0.382_683_43, 0.923_879_5),
    Vec2::new(-0.707_106_77, 0.707_106_77),
    Vec2::new(-0.923_879_5, 0.382_683_43),
    Vec2::new(-1.0, 0.0),
    Vec2::new(-0.923_879_5, -0.382_683_43),
    Vec2::new(-0.707_106_77, -0.707_106_77),
    Vec2::new(-0.382_683_43, -0.923_879_5),
    Vec2::new(0.0, -1.0),
    Vec2::new(0.382_683_43, -0.923_879_5),
    Vec2::new(0.707_106_77, -0.707_106_77),
    Vec2::new(0.923_879_5, -0.382_683_43),
];

#[derive(Clone, Copy, Debug)]
enum ProjectileTarget {
    Body(EntityId),
    BossPart { boss: EntityId, part: u8 },
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DeathSpellKind {
    Explosion,
    Infection,
    Implosion,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct DeathSpell {
    kind: DeathSpellKind,
    position: Vec2,
    ticks_left: u16,
    radius: f32,
    damage: f64,
    split_level: u8,
    offspring_count: u8,
    owner_slot: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SporeCloudView {
    pub position: Vec2,
    pub radius: f32,
    pub expires_at_tick: u64,
    pub owner: EntityId,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct SporeCloud {
    view: SporeCloudView,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TickResult {
    pub tick: u64,
    pub simulated: bool,
    pub defeated: bool,
    pub living_ships: usize,
    pub living_viruses: usize,
    pub live_projectiles: usize,
    pub live_enemy_orbs: usize,
}

pub struct SimWorld {
    tick: u64,
    seed: u32,
    game_rng: GameRng,
    ships: ShipPool,
    viruses: VirusPool,
    projectiles: ProjectilePool,
    enemy_orbs: EnemyOrbPool,
    virus_grid: SpatialHashGrid<MAX_VIRUSES>,
    max_virus_radius: f32,
    fx: FxBuffer,
    ship_combat: Box<[ShipCombat]>,
    graze_counts: Box<[u64]>,
    eliminations: u64,
    shots_fired: u64,
    death_spells: Box<[Option<DeathSpell>; MAX_DEATH_SPELLS]>,
    resonance_ready_at: Box<[u64; RESONANCE_CELLS]>,
    spore_clouds: Box<[Option<SporeCloud>; MAX_SPORE_CLOUDS]>,
    active_spore_clouds: usize,
    director: Option<SpawnDirector>,
    run_mode: Option<RunMode>,
    director_events: Option<TickEvents>,
    bosses: BossEncounters,
}

impl SimWorld {
    pub fn new(seed: u32) -> Self {
        Self::with_fx(seed, true)
    }

    pub fn with_fx(seed: u32, fx_enabled: bool) -> Self {
        Self {
            tick: 0,
            seed,
            game_rng: GameRng::new(seed),
            ships: ShipPool::new(),
            viruses: VirusPool::new(),
            projectiles: ProjectilePool::new(),
            enemy_orbs: EnemyOrbPool::new(),
            virus_grid: SpatialHashGrid::new(),
            max_virus_radius: 0.0,
            fx: FxBuffer::new(fx_enabled),
            ship_combat: vec![ShipCombat::default(); MAX_SHIPS].into_boxed_slice(),
            graze_counts: vec![0; MAX_SHIPS].into_boxed_slice(),
            eliminations: 0,
            shots_fired: 0,
            death_spells: Box::new([None; MAX_DEATH_SPELLS]),
            resonance_ready_at: Box::new([0; RESONANCE_CELLS]),
            spore_clouds: Box::new([None; MAX_SPORE_CLOUDS]),
            active_spore_clouds: 0,
            director: None,
            run_mode: None,
            director_events: None,
            bosses: BossEncounters::new(),
        }
    }

    /// Creates a campaign/endless/director-backed world while keeping the same simulation core.
    #[must_use]
    pub fn with_run_mode(seed: u32, mode: RunMode) -> Option<Self> {
        if !mode.is_valid() {
            return None;
        }
        let level = match mode {
            RunMode::Campaign { level } => u16::try_from(level).ok()?,
            RunMode::Endless { tier, .. } => {
                let level = 301_u32.checked_add(tier.saturating_sub(1).checked_mul(25)?)?;
                u16::try_from(level).ok()?
            }
            RunMode::DailyChallenge { date_seed } => (date_seed % 300 + 1) as u16,
            RunMode::BossRush { .. } => 300,
        };
        let run_seed = match mode {
            RunMode::DailyChallenge { date_seed } => (u64::from(seed) ^ date_seed) as u32,
            RunMode::BossRush { difficulty } => seed ^ u32::from(difficulty).rotate_left(19),
            _ => seed,
        };
        let mut world = Self::new(run_seed);
        let director_seed = match mode {
            RunMode::DailyChallenge { date_seed } => date_seed,
            _ => u64::from(run_seed),
        };
        world.director = Some(SpawnDirector::with_seed(level, director_seed));
        world.run_mode = Some(mode);
        Some(world)
    }

    #[must_use]
    pub const fn run_mode(&self) -> Option<RunMode> {
        self.run_mode
    }

    #[must_use]
    pub fn director_state(&self) -> Option<DirectorState> {
        self.director.as_ref().map(SpawnDirector::snapshot)
    }

    #[must_use]
    pub fn director_events(&self) -> Option<&TickEvents> {
        self.director_events.as_ref()
    }

    pub const fn tick(&self) -> u64 {
        self.tick
    }

    pub fn seed(&self) -> u32 {
        self.seed
    }

    pub fn spawn_ship(&mut self, spec: ShipSpec) -> Result<EntityId, SpawnError> {
        let id = self.ships.spawn(spec)?;
        self.ship_combat[id.index()] = ShipCombat::default();
        self.graze_counts[id.index()] = 0;
        Ok(id)
    }

    pub fn spawn_virus(&mut self, spec: VirusSpec) -> Result<EntityId, SpawnError> {
        self.spawn_virus_with_script(spec, None)
    }

    fn spawn_boss(&mut self, boss: BossId, mut spec: VirusSpec) -> Result<EntityId, SpawnError> {
        let Some(definition) = boss_spec(boss) else {
            return Err(SpawnError::Invalid);
        };
        if definition.virus != spec.kind {
            return Err(SpawnError::Invalid);
        }
        spec.rank = EnemyRank::Boss;
        self.spawn_virus_with_script(spec, Some(boss))
    }

    fn spawn_virus_with_script(
        &mut self,
        spec: VirusSpec,
        boss: Option<BossId>,
    ) -> Result<EntityId, SpawnError> {
        if boss.is_some_and(|_| spec.rank != EnemyRank::Boss) {
            return Err(SpawnError::Invalid);
        }
        let id = self.viruses.spawn(spec)?;
        if let Some(duration) = spec.lifespan_ticks {
            self.viruses.expires_at[id.index()] =
                Some(self.tick.saturating_add(u64::from(duration)));
        }
        if let Some(boss) = boss {
            if !self.bosses.register(id, boss) {
                self.viruses.slots.remove(id);
                return Err(SpawnError::Capacity);
            }
        }
        Ok(id)
    }

    fn retire_scripted_boss(&mut self, id: EntityId) {
        self.bosses.retire(id);
    }

    /// Boss HP reaching zero starts the authored finisher; the SoA row remains
    /// alive until the cinematic clock reaches its deterministic terminal tick.
    fn defer_boss_finisher(&mut self, id: EntityId, source_ship: u8) -> bool {
        if !self.viruses.slots.contains(id)
            || self.viruses.rank[id.index()] != EnemyRank::Boss
            || !self.bosses.has_index(id.index())
        {
            return false;
        }
        let in_finisher = self.bosses.runtime(id.index()).is_some_and(|runtime| {
            matches!(
                runtime.phase(),
                starsweep_boss::BossPhase::Finisher | starsweep_boss::BossPhase::Finished
            )
        });
        if in_finisher {
            return false;
        }
        self.viruses.hit_points[id.index()] = 0.0;
        self.bosses.set_finisher_owner(id, source_ship);
        true
    }

    fn spawn_virus_child(
        &mut self,
        spec: VirusSpec,
        parent: EntityId,
    ) -> Result<EntityId, SpawnError> {
        let id = self.viruses.spawn_with_parent(spec, Some(parent))?;
        let lifetime = self.viruses.expires_at[id.index()];
        self.viruses.expires_at[id.index()] =
            lifetime.map(|duration| self.tick.saturating_add(duration));
        if self.viruses.summon_gate[id.index()] {
            self.viruses.summon_armed_at[id.index()] = Some(self.tick.saturating_add(48));
        }
        self.viruses.ability[parent.index()].offspring_count = self.viruses.ability[parent.index()]
            .offspring_count
            .saturating_add(1);
        Ok(id)
    }

    fn remove_virus(&mut self, id: EntityId) -> bool {
        if !self.viruses.slots.contains(id) {
            return false;
        }
        if self.viruses.rank[id.index()] == EnemyRank::Boss {
            self.retire_scripted_boss(id);
        }
        if self.viruses.kind[id.index()] == Some(VirusId::Normal) {
            for &slot in self.viruses.slots.indices() {
                let target = usize::from(slot);
                if self.viruses.ability[target].resonance_source == Some(id) {
                    self.viruses.ability[target].resonance_source = None;
                    self.viruses.ability[target].enraged_until_tick = 0;
                    self.viruses.ability[target].target_position = Vec2::ZERO;
                    self.viruses.damage_multiplier[target] = 1.0;
                    self.viruses.velocity[target] = self.viruses.base_velocity[target];
                }
            }
        }
        let parent = self.viruses.summon_parent[id.index()];
        if !self.viruses.slots.remove(id) {
            return false;
        }
        if let Some(parent) = parent.filter(|parent| self.viruses.slots.contains(*parent)) {
            let child_count = &mut self.viruses.ability[parent.index()].offspring_count;
            *child_count = child_count.saturating_sub(1);
        }
        true
    }

    pub fn spawn_projectile(&mut self, spec: ProjectileSpec) -> Result<EntityId, SpawnError> {
        self.projectiles.spawn(spec, self.tick)
    }

    pub fn spawn_enemy_orb(&mut self, spec: EnemyOrbSpec) -> Result<EntityId, SpawnError> {
        self.enemy_orbs.spawn(spec, self.tick)
    }

    pub fn ship(&self, id: EntityId) -> Option<crate::Ship> {
        self.ships.ship(id)
    }

    pub fn virus(&self, id: EntityId) -> Option<VirusView> {
        self.viruses.view(id)
    }

    /// Returns the live cinematic HUD snapshot for a registered Boss entity.
    #[must_use]
    pub fn boss_hud(&self, id: EntityId) -> Option<boss_encounter::BossHud> {
        if !self.bosses.has_index(id.index()) || self.bosses.owner(id.index()) != Some(id) {
            return None;
        }
        self.bosses.hud(
            id.index(),
            self.viruses.current[id.index()],
            self.viruses.radius[id.index()],
        )
    }

    /// Returns deterministic telegraph/active geometry for HUD and WebGL2 views.
    pub fn boss_attacks(&self) -> impl Iterator<Item = crate::BossAttackView> + '_ {
        self.bosses.attack_pool().views(self.tick)
    }

    pub fn fx_events(&self) -> &[FxEvent] {
        self.fx.as_slice()
    }

    pub fn spore_clouds(&self) -> impl Iterator<Item = SporeCloudView> + '_ {
        self.spore_clouds.iter().flatten().map(|cloud| cloud.view)
    }

    pub fn overdrive_charge(&self, ship: EntityId) -> Option<f64> {
        self.ships.slots.contains(ship).then(|| {
            f64::from(
                self.ship_combat[ship.index()]
                    .overdrive()
                    .charge_basis_points(),
            ) / 10_000.0
        })
    }

    pub fn grazes(&self, ship: EntityId) -> Option<u64> {
        self.ships
            .slots
            .contains(ship)
            .then(|| self.graze_counts[ship.index()])
    }

    pub const fn eliminations(&self) -> u64 {
        self.eliminations
    }

    pub const fn shots_fired(&self) -> u64 {
        self.shots_fired
    }

    pub fn step(&mut self, input: FrameInput) -> TickResult {
        if input.paused {
            return self.result(false);
        }

        self.fx.clear();
        self.activate_overdrives(&input);
        self.ships.move_all(&input);
        self.enemy_orbs.step();
        self.enemy_orbs.step_boss(
            self.nearest_ship_position(Vec2::new(ARENA_W * 0.5, ARENA_H * 0.5)),
            self.tick,
        );
        self.resolve_orb_interactions(&input);
        self.step_director();
        self.advance_formation_entries();
        self.step_virus_abilities();
        self.expire_spore_clouds();
        self.viruses.move_all();
        self.resolve_virus_boundaries();
        self.step_boss_encounters();
        self.resolve_death_spells();
        self.emit_main_fire(&input);
        self.projectiles.step();
        self.rebuild_virus_grid();
        self.tick_actor_statuses();
        self.resolve_projectile_hits();
        self.tick = self.tick.saturating_add(1);

        self.result(true)
    }

    fn step_director(&mut self) {
        let Some(level) = self.director.as_ref().map(SpawnDirector::level) else {
            return;
        };
        let frame = self.director_frame();
        let events = self
            .director
            .as_mut()
            .expect("director level was checked")
            .advance(frame);

        for index in 0..events.len() {
            match events.get(index).expect("event index is bounded") {
                DirectorEvent::BossWarning { boss, reason } => {
                    let variant = match reason {
                        starsweep_director::BossEntryReason::LeadingWaveCleared => 0,
                        starsweep_director::BossEntryReason::Deadline => 1,
                        starsweep_director::BossEntryReason::Immediate => 2,
                    };
                    let boss_index = starsweep_content::BOSS_SPECS
                        .iter()
                        .position(|spec| spec.id == boss)
                        .unwrap_or_default();
                    let x = 40.0 + (boss_index as f32 / 19.0) * (ARENA_W - 80.0);
                    self.fx.push(
                        FxKind::VirusWarning,
                        Vec2::new(x, ARENA_H * 0.20),
                        1.2,
                        variant,
                    );
                    self.fx.push(
                        FxKind::BossIntro,
                        Vec2::new(ARENA_W * 0.5, ARENA_H * 0.18),
                        1.2,
                        boss as u8,
                    );
                }
                DirectorEvent::DebutHint {
                    virus,
                    duration_ticks,
                } => self.fx.push(
                    FxKind::VirusWarning,
                    Vec2::new(ARENA_W * 0.5, ARENA_H * 0.34),
                    f32::from(duration_ticks) / 60.0,
                    species_index(virus) as u8,
                ),
                DirectorEvent::Spawn { ticket, request } => {
                    let spawned = self.spawn_directed_virus(level, ticket, request);
                    let _ = self
                        .director
                        .as_mut()
                        .expect("director remains attached during a tick")
                        .report_spawn_result(ticket, spawned);
                }
                DirectorEvent::BossActStarted { act, .. } => self.fx.push(
                    FxKind::BossSynergy,
                    Vec2::new(ARENA_W * 0.5, ARENA_H * 0.16),
                    f32::from(act),
                    255,
                ),
                DirectorEvent::BeatChanged { .. }
                | DirectorEvent::EmptyScreenFallback { .. }
                | DirectorEvent::BossPressureWave { .. } => {}
            }
        }
        self.director_events = Some(events);
    }

    fn step_boss_encounters(&mut self) {
        let mut boss_ids = [None; MAX_ACTIVE_BOSSES];
        let mut boss_count = 0;
        for boss in self.bosses.active_bosses().iter().flatten().copied() {
            let owner = boss_instance_owner(boss);
            let index = owner.index();
            if self.viruses.rank[index] != EnemyRank::Boss
                || self.viruses.slots.id_at(index) != Some(owner)
            {
                continue;
            }
            boss_ids[boss_count] = Some(boss);
            boss_count += 1;

            let hp = self.viruses.hit_points[index].max(0.0);
            let max_hp = self.viruses.max_hit_points[index].max(1.0);
            let hp_permille = ((hp / max_hp) * 1_000.0).clamp(0.0, 1_000.0) as u16;
            let target = self.nearest_ship_position(self.viruses.current[index]);
            let mut events = self
                .bosses
                .runtime_mut(index)
                .expect("registered Boss has a mutable runtime")
                .tick(BossFrame {
                    tick: self.tick,
                    position: self.viruses.current[index],
                    target,
                    hp_permille,
                    alive: hp > 0.0,
                    allowed_patterns: u8::from(self.viruses.break_ticks[index] == 0) * 0b11,
                    externally_staggered: self.viruses.break_ticks[index] > 0,
                });
            self.emit_boss_runtime_events(owner, &mut events);
            if self.bosses.owner(index) != Some(owner) {
                continue;
            }
            if let Some(velocity) = self.bosses.advance_dash(owner, self.tick.saturating_add(1)) {
                self.viruses.velocity[index] = velocity;
            }

            let speed = self
                .bosses
                .runtime(index)
                .expect("registered Boss has a runtime")
                .speed_multiplier();
            if !self
                .bosses
                .skill_scheduler()
                .active_skill(SkillClass::CinematicHeavy)
                .is_some_and(|running| {
                    running.boss.instance_id
                        == ((u32::from(owner.generation) << 16) | u32::from(owner.index))
                })
            {
                self.viruses.velocity[index] = self.viruses.base_velocity[index] * speed;
            }
        }

        let mut candidates = [None; MAX_SKILL_CANDIDATES];
        let mut candidate_count = 0;
        let mut projected_attack_slots = self.bosses.attack_pool().free_slots();
        let mut common_lane_left = 0.0_f32;
        let mut common_lane_right = ARENA_W;
        for attack in self.bosses.attack_pool().views(self.tick) {
            common_lane_left = common_lane_left.max(attack.lane.center_x - attack.lane.half_width);
            common_lane_right =
                common_lane_right.min(attack.lane.center_x + attack.lane.half_width);
        }
        self.enemy_orbs
            .intersect_boss_lanes(&mut common_lane_left, &mut common_lane_right);
        for boss in boss_ids[..boss_count].iter().flatten().copied() {
            let index = (boss.instance_id & 0xffff) as usize;
            let Some(runtime) = self.bosses.runtime(index) else {
                continue;
            };
            for (pattern_index, class) in [SkillClass::CinematicHeavy, SkillClass::Light]
                .into_iter()
                .enumerate()
            {
                let Some(spec) = runtime.ready_pattern(pattern_index as u8, self.tick) else {
                    continue;
                };
                let records = usize::from(spec.projectile_count)
                    + usize::from(spec.kind == PatternKind::SafeCorridor);
                if records > projected_attack_slots {
                    continue;
                }
                let lane_left = spec
                    .telegraph_geometry(Vec2::ZERO, ARENA_W)
                    .safe_lane_center_x
                    - ARENA_W * f32::from(spec.safe_lane_width_permille) / 2_000.0;
                let lane_right = spec
                    .telegraph_geometry(Vec2::ZERO, ARENA_W)
                    .safe_lane_center_x
                    + ARENA_W * f32::from(spec.safe_lane_width_permille) / 2_000.0;
                let next_lane_left = common_lane_left.max(lane_left);
                let next_lane_right = common_lane_right.min(lane_right);
                if next_lane_right - next_lane_left < 2.8 * 8.0 {
                    continue;
                }
                if candidate_count < candidates.len() {
                    candidates[candidate_count] = Some(SkillCandidate::new(
                        boss,
                        class,
                        spec.telegraph_ticks
                            .saturating_add(spec.active_ticks)
                            .saturating_add(spec.active_ticks / 2),
                        spec.cooldown_ticks,
                    ));
                    candidate_count += 1;
                    projected_attack_slots -= records;
                    common_lane_left = next_lane_left;
                    common_lane_right = next_lane_right;
                }
            }
        }

        let output = self
            .bosses
            .skill_scheduler_mut()
            .tick(self.tick, &boss_ids, &candidates);
        for cancellation in output.cancelled.iter().flatten() {
            let owner = boss_instance_owner(cancellation.boss);
            if self.viruses.slots.contains(owner) {
                let index = owner.index();
                self.viruses.velocity[index] = self.viruses.base_velocity[index];
            }
            if cancellation.reason == CancellationReason::BossDespawned {
                self.enemy_orbs.cancel_boss(owner);
                self.bosses.attack_pool_mut().cancel(owner);
            }
        }

        for decision in output.scheduled.iter().flatten() {
            let owner = boss_instance_owner(decision.boss);
            let index = owner.index();
            if !self.viruses.slots.contains(owner) || self.bosses.owner(index) != Some(owner) {
                continue;
            }
            let pattern_index = match decision.class {
                SkillClass::CinematicHeavy => 0,
                SkillClass::Light => 1,
            };
            let Some(spec) = self
                .bosses
                .runtime(index)
                .and_then(|runtime| runtime.ready_pattern(pattern_index, self.tick))
            else {
                continue;
            };
            let origin = self.viruses.current[index];
            let target = self.nearest_ship_position(origin);
            let seed = self.game_rng.next_u32();
            let Ok(emission) = PatternEmitter::emit(spec, origin, target, seed) else {
                continue;
            };
            if !self
                .bosses
                .attack_pool_mut()
                .schedule(owner, self.tick, &emission)
            {
                continue;
            }
            let mut events = self
                .bosses
                .runtime_mut(index)
                .expect("registered Boss has a runtime")
                .apply_command(BossCommand::SchedulePattern {
                    index: pattern_index,
                    tick: self.tick,
                    seed,
                });
            self.emit_boss_runtime_events(owner, &mut events);
        }

        for synergy in output.synergies.iter().flatten() {
            if self.tick % 180 == 0 {
                self.fx.push(
                    FxKind::BossSynergy,
                    Vec2::new(ARENA_W * 0.5, ARENA_H * 0.18),
                    1.0,
                    synergy.tag as u8,
                );
            }
        }

        self.advance_boss_projectiles();
        self.resolve_boss_attack_hits();
    }

    fn emit_boss_runtime_events(
        &mut self,
        owner: EntityId,
        events: &mut starsweep_boss::BossTickEvents,
    ) {
        for event in events.iter().copied() {
            match event {
                BossEvent::IntroStarted { ticks, .. } => {
                    self.fx.push(
                        FxKind::BossIntro,
                        self.viruses.current[owner.index()],
                        f32::from(ticks) / 60.0,
                        self.viruses.kind[owner.index()].map_or(0, |kind| kind as u8),
                    );
                }
                BossEvent::PhaseChanged { phase, .. } => {
                    if matches!(phase, BossPhase::PhaseTwo | BossPhase::PhaseThree) {
                        self.bosses.attack_pool_mut().clear();
                    } else {
                        self.bosses.attack_pool_mut().cancel(owner);
                    }
                    self.enemy_orbs.cancel_boss(owner);
                    let mut converted = 0;
                    if matches!(phase, BossPhase::PhaseTwo | BossPhase::PhaseThree) {
                        converted = self.enemy_orbs.clear_all();
                        let charge = converted.saturating_mul(100).min(3_000) as u16;
                        if charge > 0 {
                            for &ship in self.ships.slots.indices() {
                                self.ship_combat[usize::from(ship)]
                                    .overdrive_mut()
                                    .charge(charge);
                            }
                            self.fx.push(
                                FxKind::BossOrbConverted,
                                self.viruses.current[owner.index()],
                                converted as f32,
                                0,
                            );
                        }
                    }
                    self.fx.push(
                        FxKind::BossPhaseChanged,
                        self.viruses.current[owner.index()],
                        phase as u8 as f32 + converted as f32 / 1_000.0,
                        phase as u8,
                    );
                }
                BossEvent::PatternsCancelled { .. } => {
                    if let Some(runtime) = self.bosses.runtime(owner.index()) {
                        let instance = BossInstance::new(
                            runtime.boss(),
                            (u32::from(owner.generation) << 16) | u32::from(owner.index),
                        );
                        self.bosses.skill_scheduler_mut().cancel_boss(instance);
                    }
                    self.bosses.attack_pool_mut().cancel(owner);
                    self.enemy_orbs.cancel_boss(owner);
                }
                BossEvent::FinisherStarted { ticks } => {
                    self.bosses.attack_pool_mut().clear();
                    let converted = self.enemy_orbs.clear_all();
                    let charge = converted.saturating_mul(100).min(3_000) as u16;
                    if charge > 0 {
                        for &ship in self.ships.slots.indices() {
                            self.ship_combat[usize::from(ship)]
                                .overdrive_mut()
                                .charge(charge);
                        }
                    }
                    self.fx.push(
                        FxKind::BossFinisher,
                        self.viruses.current[owner.index()],
                        f32::from(ticks) / 60.0,
                        charge.min(255) as u8,
                    );
                }
                BossEvent::FinisherCompleted => {
                    self.fx.push(
                        FxKind::BossFinisher,
                        self.viruses.current[owner.index()],
                        0.0,
                        1,
                    );
                    if self.viruses.slots.contains(owner) {
                        let source = self.bosses.finisher_owner(owner).unwrap_or(u8::MAX);
                        let _ = self.remove_virus(owner);
                        self.eliminations = self.eliminations.saturating_add(1);
                        if usize::from(source) < MAX_SHIPS
                            && self.ships.slots.indices().contains(&(source as u16))
                        {
                            self.ship_combat[usize::from(source)].record_kill(self.tick);
                        }
                        self.fx.push(
                            FxKind::Destruction,
                            self.viruses.current[owner.index()],
                            self.viruses.radius[owner.index()],
                            0,
                        );
                    }
                }
                BossEvent::PartBroken { id, effect, .. } => {
                    self.fx.push(
                        FxKind::BossPartBroken,
                        self.viruses.current[owner.index()],
                        f32::from(id),
                        effect_variant(effect),
                    );
                }
                BossEvent::WeakPointOpened { ticks } => self.fx.push(
                    FxKind::Vulnerability,
                    self.viruses.current[owner.index()],
                    f32::from(ticks) / 60.0,
                    20,
                ),
                BossEvent::PatternScheduled { spec, .. } => {
                    self.fx.push(
                        FxKind::BossCast,
                        self.viruses.current[owner.index()],
                        f32::from(spec.telegraph_ticks) / 60.0,
                        spec.kind as u8,
                    );
                }
                BossEvent::AbilityStarted { ability, .. } => {
                    self.activate_boss_ability(owner, ability);
                }
                BossEvent::PartDamaged { .. } => {}
            }
        }
    }

    fn activate_boss_ability(&mut self, owner: EntityId, ability: BossAbility) {
        if !self.viruses.slots.contains(owner) {
            return;
        }
        let index = owner.index();
        match ability {
            BossAbility::None | BossAbility::BreakableNetwork { .. } => {}
            BossAbility::Dash { count, speed } => {
                let target = self.nearest_ship_position(self.viruses.current[index]);
                let direction = (target - self.viruses.current[index]).normalized();
                if let Some(velocity) = self.bosses.start_dash(
                    owner,
                    self.viruses.base_velocity[index],
                    direction,
                    speed,
                    count,
                    self.tick,
                ) {
                    self.viruses.velocity[index] = velocity;
                }
                self.fx.push(
                    FxKind::BossTelegraph,
                    self.viruses.current[index],
                    speed.min(900.0),
                    0,
                );
            }
            BossAbility::Charge { speed, bounces } => {
                let target = self.nearest_ship_position(self.viruses.current[index]);
                let direction = (target - self.viruses.current[index]).normalized();
                if let Some(velocity) = self.bosses.start_dash(
                    owner,
                    self.viruses.base_velocity[index],
                    direction,
                    speed,
                    bounces.saturating_add(1),
                    self.tick,
                ) {
                    self.viruses.velocity[index] = velocity;
                }
                self.fx.push(
                    FxKind::BossTelegraph,
                    self.viruses.current[index],
                    speed.min(900.0),
                    1,
                );
            }
            BossAbility::Summon { count, rank } => {
                self.spawn_boss_guards(owner, count, rank);
            }
            BossAbility::Heal { amount } => {
                if !self
                    .bosses
                    .runtime(index)
                    .is_some_and(BossRuntime::healing_disabled)
                {
                    self.viruses.hit_points[index] = (self.viruses.hit_points[index]
                        + f64::from(amount))
                    .min(self.viruses.max_hit_points[index]);
                    self.fx
                        .push(FxKind::BossCast, self.viruses.current[index], amount, 1);
                }
            }
            BossAbility::PhaseShift { ticks } => {
                self.bosses
                    .set_ability_invulnerability(index, self.tick.saturating_add(u64::from(ticks)));
            }
            BossAbility::Devour { radius, max_growth } => {
                self.viruses.radius[index] =
                    (self.viruses.radius[index] + max_growth.min(radius)).min(132.0);
            }
            BossAbility::Polarity { radius, .. } => {
                self.apply_boss_polarity(owner, radius);
            }
        }
    }

    fn spawn_boss_guards(&mut self, owner: EntityId, count: u8, rank: BossSummonRank) {
        let parent = owner.index();
        if self
            .bosses
            .runtime(parent)
            .is_some_and(BossRuntime::summons_disabled)
        {
            return;
        }
        for slot in 0..count.min(8) {
            let angle_slot = (i32::from(slot) - i32::from(count.min(8) / 2)) as f32;
            let x =
                (self.viruses.current[parent].x + angle_slot * 28.0).clamp(22.0, ARENA_W - 22.0);
            let y = (self.viruses.current[parent].y + 48.0).clamp(36.0, ARENA_H * 0.40);
            let mut spec = VirusSpec::normal(VirusId::Fast, Vec2::new(x, y));
            spec.rank = match rank {
                BossSummonRank::Normal => EnemyRank::Normal,
                BossSummonRank::Elite => EnemyRank::Elite,
                BossSummonRank::MiniBoss => EnemyRank::MiniBoss,
            };
            spec.radius = match spec.rank {
                EnemyRank::Normal => 12.0,
                EnemyRank::Elite => 18.0,
                EnemyRank::MiniBoss => 28.0,
                EnemyRank::Boss => 0.0,
            };
            spec.hit_points = match spec.rank {
                EnemyRank::Normal => 24.0,
                EnemyRank::Elite => 90.0,
                EnemyRank::MiniBoss => 480.0,
                EnemyRank::Boss => 0.0,
            };
            spec.velocity = Vec2::new(angle_slot * 12.0, 42.0);
            let _ = self.spawn_virus_child(spec, owner);
        }
    }

    fn apply_boss_polarity(&mut self, owner: EntityId, radius: f32) {
        let boss = self.viruses.current[owner.index()];
        let safe_distance = self.viruses.radius[owner.index()] + 8.0 + 14.0;
        for &ship_slot in self.ships.slots.indices() {
            let index = usize::from(ship_slot);
            let delta = self.ships.current[index] - boss;
            let distance = delta.length();
            if distance <= radius && distance > 0.001 {
                let safe = delta.normalized() * safe_distance;
                let boundary = self.ships.current[index] + delta.normalized() * 8.0;
                self.ships.current[index] = if distance < safe_distance {
                    boss + safe
                } else {
                    boundary
                };
                self.ships.current[index].x = self.ships.current[index]
                    .x
                    .clamp(self.ships.radius[index], ARENA_W - self.ships.radius[index]);
                self.ships.current[index].y = self.ships.current[index]
                    .y
                    .clamp(ARENA_H * 0.45, ARENA_H - self.ships.radius[index]);
            }
        }
    }

    fn advance_boss_projectiles(&mut self) {
        let tick = self.tick;
        let (bosses, enemy_orbs) = (&mut self.bosses, &mut self.enemy_orbs);
        bosses.attack_pool_mut().advance(tick, |view| {
            if view.shape != starsweep_boss::patterns::AttackShape::Projectile {
                return;
            }
            let remaining =
                u32::from(view.active_ticks.saturating_sub(view.stage_tick as u16)).max(1);
            let _ = enemy_orbs.spawn_boss(
                EnemyOrbSpec {
                    position: view.position,
                    velocity: view.velocity,
                    radius: view.radius.min(24.0),
                    lifespan: Some(remaining),
                    damage: f64::from(view.damage),
                },
                view.boss,
                view.kind,
                view.lane,
                tick,
            );
        });
    }

    fn resolve_boss_attack_hits(&mut self) {
        let attacks: [Option<crate::BossAttackView>; 128] = {
            let mut attacks = [None; 128];
            for (index, attack) in self.bosses.attack_pool().views(self.tick).enumerate() {
                if index == attacks.len() {
                    break;
                }
                attacks[index] = Some(attack);
            }
            attacks
        };
        for attack in attacks.iter().flatten().copied() {
            if attack.damage <= 0.0
                || attack.shape == starsweep_boss::patterns::AttackShape::Projectile
                || attack.shape == starsweep_boss::patterns::AttackShape::SafeCorridor
            {
                continue;
            }
            for ordinal in 0..self.ships.slots.len() {
                let slot = usize::from(self.ships.slots.indices()[ordinal]);
                if self.ships.invincible_ticks[slot] > 0
                    || !attack.contacts(self.ships.current[slot], self.ships.radius[slot])
                {
                    continue;
                }
                let damage = f64::from(attack.damage);
                let outcome = self.ships.apply_hit(
                    slot,
                    DamagePacket::new(damage, DamageKind::Kinetic),
                    self.tick,
                );
                self.ships.invincible_ticks[slot] = SHIP_INVINCIBLE_TICKS;
                self.emit_damage_events(self.ships.current[slot], outcome);
                self.fx.push(
                    FxKind::ShipHit,
                    self.ships.current[slot],
                    damage as f32,
                    slot as u8,
                );
            }
        }
    }

    fn director_frame(&self) -> DirectorFrame {
        let mut alive_non_bosses = 0_u16;
        let mut alive_bosses = 0_u8;
        let mut live_non_boss_threat = 0_u16;
        let mut leading_hp = 0.0_f64;
        let mut leading_max_hp = 0.0_f64;
        let mut boss_hp_permille = None;
        for &slot in self.viruses.slots.indices() {
            let index = usize::from(slot);
            if self.viruses.rank[index] == EnemyRank::Boss {
                alive_bosses = alive_bosses.saturating_add(1);
                if boss_hp_permille.is_none() {
                    let max_hp = self.viruses.max_hit_points[index].max(1.0);
                    boss_hp_permille = Some(
                        ((self.viruses.hit_points[index] / max_hp) * 1_000.0).clamp(0.0, 1_000.0)
                            as u16,
                    );
                }
            } else {
                alive_non_bosses = alive_non_bosses.saturating_add(1);
                let role = self.viruses.kind[index]
                    .and_then(virus_spec)
                    .map_or(VirusRole::Baseline, |spec| spec.role);
                live_non_boss_threat =
                    live_non_boss_threat.saturating_add(u16::from(director_threat_weight(role)));
                leading_hp += self.viruses.hit_points[index].max(0.0);
                leading_max_hp += self.viruses.max_hit_points[index].max(0.0);
            }
        }
        let leading_wave_ehp_permille = if leading_max_hp > 0.0 {
            ((leading_hp / leading_max_hp) * 1_000.0).clamp(0.0, 1_000.0) as u16
        } else {
            0
        };
        DirectorFrame {
            alive_non_bosses,
            alive_bosses,
            live_non_boss_threat,
            leading_wave_ehp_permille,
            boss_hp_permille,
            enemy_projectiles: self.enemy_orbs.slots.len().min(usize::from(u16::MAX)) as u16,
            downed_allies: 0,
        }
    }

    fn spawn_directed_virus(&mut self, level: u16, ticket: u32, request: SpawnRequest) -> bool {
        use starsweep_director::formation_geometry;

        let formation_id = request.formation.unwrap_or_else(|| {
            request
                .boss
                .and_then(starsweep_boss::boss_script)
                .map_or_else(
                    || FormationId::ALL[ticket as usize % FormationId::ALL.len()],
                    |script| script.intro_formation,
                )
        });
        let formation = formation_geometry(formation_id)
            .map(|_| starsweep_director::FormationGroup::new(formation_id));
        let position = formation.map_or(Vec2::new(ARENA_W * 0.5, ARENA_H * 0.25), |group| {
            group.spawn_points()[usize::from(request.formation_slot.min(5))]
        });
        let mut spec = VirusSpec::normal(request.virus, position);
        spec.rank = match request.kind {
            SpawnKind::Elite => EnemyRank::Elite,
            SpawnKind::Boss => EnemyRank::Boss,
            SpawnKind::Regular | SpawnKind::Tutorial | SpawnKind::Debut => EnemyRank::Normal,
        };
        spec.radius = match request.kind {
            SpawnKind::Boss => 42.0,
            SpawnKind::Elite => 22.0,
            SpawnKind::Regular | SpawnKind::Tutorial | SpawnKind::Debut => 16.0,
        };
        let base_hp = match request.kind {
            SpawnKind::Boss => 4_000.0 + f64::from(level) * 25.0,
            SpawnKind::Elite => 90.0,
            SpawnKind::Regular | SpawnKind::Tutorial | SpawnKind::Debut => 30.0,
        };
        spec.hit_points = base_hp * f64::from(request.health_scale_permille) / 1_000.0;
        if request.kind == SpawnKind::Boss {
            spec.shield = 1_000.0 + f64::from(level) * 5.0;
            spec.max_stagger = spec.hit_points * 0.35;
            spec.armor = 0.15;
        }
        if matches!(request.kind, SpawnKind::Tutorial | SpawnKind::Debut) {
            // Tutorial previews and first showcases never fan into additional units.
            spec.split_level = 4;
        }
        let horizontal_slot = (ticket % 5) as f32 - 2.0;
        spec.velocity = Vec2::new(horizontal_slot * 8.0, 20.0 + (level % 31) as f32);
        let scripted_boss = if request.kind == SpawnKind::Boss {
            request.boss.or_else(|| boss_spec_for_virus(request.virus))
        } else {
            None
        };
        let spawn = match scripted_boss {
            Some(boss) => self.spawn_boss(boss, spec),
            None => self.spawn_virus(spec),
        };
        let Ok(id) = spawn else {
            return false;
        };
        if let Some(formation) = request
            .formation
            .filter(|_| formation_geometry(formation_id).is_some())
        {
            let index = id.index();
            let group_started_at = self
                .viruses
                .slots
                .indices()
                .iter()
                .copied()
                .map(usize::from)
                .find(|other| {
                    *other != index
                        && self.viruses.formation[*other] == Some(formation)
                        && self.viruses.formation_group[*other] == request.formation_group
                })
                .map_or(self.tick, |other| self.viruses.formation_started_at[other]);
            self.viruses.formation[index] = Some(formation);
            self.viruses.formation_group[index] = request.formation_group;
            self.viruses.formation_slot[index] = request.formation_slot.min(5);
            self.viruses.formation_started_at[index] = group_started_at;
        }
        true
    }

    fn advance_formation_entries(&mut self) {
        for &slot in self.viruses.slots.indices() {
            let index = usize::from(slot);
            let Some(formation) = self.viruses.formation[index] else {
                continue;
            };
            let elapsed = self
                .tick
                .saturating_sub(self.viruses.formation_started_at[index]);
            if elapsed >= u64::from(starsweep_director::FORMATION_LOCK_TICKS) {
                self.viruses.formation[index] = None;
                self.viruses.velocity[index] = self.viruses.base_velocity[index];
                continue;
            }
            let group = starsweep_director::FormationGroup::new(formation);
            let progress = elapsed as f32 / f32::from(starsweep_director::FORMATION_LOCK_TICKS);
            let target = group
                .sample_member(usize::from(self.viruses.formation_slot[index]), progress)
                .unwrap_or(self.viruses.current[index]);
            self.viruses.previous[index] = self.viruses.current[index];
            self.viruses.velocity[index] = (target - self.viruses.current[index]) / DT;
            self.viruses.current[index] = target;
        }
    }

    pub fn state_hash(&self) -> u64 {
        let mut hash = StateHasher::new();
        hash.word(u64::from(self.seed));
        hash.word(self.tick);
        hash.word(u64::from(self.game_rng.state()));
        hash.word(self.eliminations);
        hash.word(self.shots_fired);
        match self.run_mode {
            None => hash.bytes(&[0]),
            Some(RunMode::Campaign { level }) => {
                hash.bytes(&[1]);
                hash.word(u64::from(level));
            }
            Some(RunMode::Endless { tier, ascension }) => {
                hash.bytes(&[2, ascension]);
                hash.word(u64::from(tier));
            }
            Some(RunMode::DailyChallenge { date_seed }) => {
                hash.bytes(&[3]);
                hash.word(date_seed);
            }
            Some(RunMode::BossRush { difficulty }) => hash.bytes(&[4, difficulty]),
        }
        if let Some(director) = &self.director {
            hash.bytes(&[1]);
            hash.word(director.state_fingerprint());
        } else {
            hash.bytes(&[0]);
        }
        hash.word(self.active_spore_clouds as u64);
        for ready_at in self.resonance_ready_at.iter() {
            hash.word(*ready_at);
        }
        for cloud in self.spore_clouds.iter() {
            if let Some(cloud) = cloud {
                hash.bytes(&[1]);
                hash.point(cloud.view.position);
                hash.scalar(cloud.view.radius);
                hash.word(cloud.view.expires_at_tick);
                hash.word(
                    (u64::from(cloud.view.owner.generation) << 16)
                        | u64::from(cloud.view.owner.index),
                );
            } else {
                hash.bytes(&[0]);
            }
        }
        for spell in self.death_spells.iter() {
            if let Some(spell) = spell {
                hash.bytes(&[1, spell.kind as u8]);
                hash.point(spell.position);
                hash.bytes(&spell.ticks_left.to_le_bytes());
                hash.scalar(spell.radius);
                hash.real(spell.damage);
                hash.bytes(&[spell.split_level, spell.offspring_count, spell.owner_slot]);
            } else {
                hash.bytes(&[0]);
            }
        }
        for cloud in self.spore_clouds.iter() {
            if let Some(cloud) = cloud {
                hash.bytes(&[1]);
                hash.point(cloud.view.position);
                hash.scalar(cloud.view.radius);
                hash.word(cloud.view.expires_at_tick);
                hash.word(
                    (u64::from(cloud.view.owner.generation) << 16)
                        | u64::from(cloud.view.owner.index),
                );
            } else {
                hash.bytes(&[0]);
            }
        }
        for ready_at in self.resonance_ready_at.iter() {
            hash.word(*ready_at);
        }
        self.ships.write_state(&mut hash);
        self.viruses.write_state(&mut hash);
        for &slot in self.viruses.slots.indices() {
            let index = usize::from(slot);
            self.viruses.ability[index].hash_into(|word| hash.word(word));
            hash.bytes(&[
                self.viruses.split_level[index],
                u8::from(self.viruses.infected[index]),
            ]);
            hash.word(self.viruses.expires_at[index].unwrap_or(u64::MAX));
            hash.real(self.viruses.over_shield[index]);
            hash.scalar(self.viruses.damage_multiplier[index]);
            hash.bytes(&self.viruses.slow_ticks[index].to_le_bytes());
            hash.bytes(&self.viruses.frozen_ticks[index].to_le_bytes());
        }
        self.projectiles.write_state(&mut hash);
        self.enemy_orbs.write_state(&mut hash);
        self.bosses.write_state(&mut hash);
        for &slot in self.ships.slots.indices() {
            let index = usize::from(slot);
            self.ship_combat[index].hash_into(|word| hash.word(word));
            hash.word(self.graze_counts[index]);
        }
        hash.finish()
    }

    fn step_virus_abilities(&mut self) {
        let mut player_positions = [Vec2::ZERO; MAX_SHIPS];
        let mut living_players = 0_u8;
        for &slot in self.ships.slots.indices() {
            let index = usize::from(slot);
            player_positions[usize::from(living_players)] = self.ships.current[index];
            living_players += 1;
        }

        let mut ordinal = 0;
        while ordinal < self.viruses.slots.len() {
            let index = usize::from(self.viruses.slots.indices()[ordinal]);
            if self.viruses.expires_at[index].is_some_and(|expires| self.tick >= expires) {
                let id = self.viruses.slots.id_at(index).expect("live timed virus");
                self.remove_virus(id);
                continue;
            }
            if self.viruses.summon_gate[index] {
                if self.viruses.summon_armed_at[index].is_some_and(|armed| self.tick >= armed) {
                    self.viruses.summon_armed_at[index] = None;
                    self.spawn_portal_guard(index);
                }
                ordinal += 1;
                continue;
            }
            if self.viruses.rank[index] == EnemyRank::Boss && self.bosses.has_index(index) {
                ordinal += 1;
                continue;
            }
            let species = self.viruses.kind[index].expect("live virus has a species");
            if self.viruses.formation[index].is_some()
                && self
                    .tick
                    .saturating_sub(self.viruses.formation_started_at[index])
                    < u64::from(starsweep_director::FORMATION_LOCK_TICKS)
            {
                ordinal += 1;
                continue;
            }
            if self.tick >= self.viruses.ability[index].enraged_until_tick {
                self.viruses.damage_multiplier[index] = 1.0;
                if self.viruses.ability[index].resonance_source.is_some() {
                    self.viruses.ability[index].resonance_source = None;
                    self.viruses.ability[index].target_position = Vec2::ZERO;
                    self.viruses.velocity[index] = self.viruses.base_velocity[index];
                }
            }
            if self.viruses.over_shield[index] > 0.0 {
                self.viruses.over_shield[index] = (self.viruses.over_shield[index]
                    - self.viruses.max_hit_points[index] * 0.000_2)
                    .max(0.0);
            }
            let mut profile = *profile_for(species);
            if species == VirusId::Tadpole && self.viruses.summon_parent[index].is_some() {
                profile.trigger = crate::virus_behavior::AbilityTrigger::Never;
            }
            if species == VirusId::Tadpole {
                let target = self.nearest_ship_position(self.viruses.current[index]);
                let desired =
                    (target - self.viruses.current[index]).normalized() * profile.projectile_speed;
                self.viruses.velocity[index] =
                    (self.viruses.velocity[index] * 0.90 + desired * 0.10).clamp_length(210.0);
            }
            let prior_phase = self.viruses.ability[index].phase;
            let health_fraction = (self.viruses.hit_points[index]
                / self.viruses.max_hit_points[index].max(1.0))
                as f32;
            let input = VirusAbilityInput {
                tick: self.tick,
                position: self.viruses.current[index],
                health_fraction,
                player_positions,
                living_players,
            };
            let output = step_ability(&profile, &mut self.viruses.ability[index], input);

            if prior_phase == AbilityPhaseState::Idle
                && output.phase == AbilityPhaseState::Telegraph as u8
            {
                let warning_position = if species == VirusId::Ghost {
                    Vec2::new(
                        output.target_position.x.clamp(
                            self.viruses.radius[index],
                            ARENA_W - self.viruses.radius[index],
                        ),
                        (self.viruses.current[index].y - 50.0)
                            .clamp(self.viruses.radius[index], ARENA_H * 0.45),
                    )
                } else {
                    self.viruses.current[index]
                };
                self.fx.push(
                    FxKind::VirusWarning,
                    warning_position,
                    profile.telegraph_ticks as f32 / 60.0,
                    crate::virus_behavior::species_index(species) as u8,
                );
            }
            if output.teleport {
                let landing = Vec2::new(
                    output.target_position.x.clamp(
                        self.viruses.radius[index],
                        ARENA_W - self.viruses.radius[index],
                    ),
                    (self.viruses.current[index].y - 50.0)
                        .clamp(self.viruses.radius[index], ARENA_H * 0.45),
                );
                self.viruses.current[index] = landing;
                self.viruses.previous[index] = landing;
                self.viruses.ability[index].vulnerable_until_tick = self.tick.saturating_add(60);
                self.fx.push(
                    FxKind::VirusTeleport,
                    landing,
                    profile.radius,
                    species_index(species) as u8,
                );
            }

            if output.start_active {
                self.activate_virus_ability(index, profile, output);
                if profile.kind == AbilityKind::SporeCloud {
                    self.spawn_spore_clouds(index, profile);
                }
            }
            if prior_phase == AbilityPhaseState::Active
                || self.viruses.ability[index].phase == AbilityPhaseState::Active
            {
                self.advance_virus_ability(index, profile, output);
            } else if matches!(
                profile.kind,
                AbilityKind::TailwindDash
                    | AbilityKind::LaneCharge
                    | AbilityKind::QuantumShift
                    | AbilityKind::BerserkCharge
            ) {
                self.viruses.velocity[index] = self.viruses.base_velocity[index];
            } else {
                self.viruses.velocity[index] = self.viruses.velocity[index].clamp_length(420.0);
            }
            if self.viruses.ability[index].phase == AbilityPhaseState::Recovery
                && matches!(
                    profile.kind,
                    AbilityKind::TailwindDash
                        | AbilityKind::LaneCharge
                        | AbilityKind::QuantumShift
                        | AbilityKind::BerserkCharge
                )
            {
                self.viruses.velocity[index] = self.viruses.base_velocity[index];
            }
            if output.finish_cycle {
                self.fx.push(
                    FxKind::VirusAbility,
                    self.viruses.current[index],
                    profile.strength,
                    species_index(species) as u8,
                );
            }
            ordinal += 1;
        }
    }

    fn resolve_virus_boundaries(&mut self) {
        for &slot in self.viruses.slots.indices() {
            let index = usize::from(slot);
            let radius = self.viruses.radius[index];
            let mut position = self.viruses.current[index];
            let mut velocity = self.viruses.velocity[index];
            let mut hit_wall = false;
            let boss_stage = self.viruses.rank[index] == EnemyRank::Boss
                && self.bosses.has_index(index)
                && self.viruses.formation[index].is_none();
            let top = if boss_stage { ARENA_H * 0.16 } else { radius };
            let bottom = if boss_stage {
                ARENA_H * 0.36
            } else {
                ARENA_H - radius
            };
            if position.x < radius {
                position.x = radius;
                velocity.x = velocity.x.abs();
                hit_wall = true;
            } else if position.x > ARENA_W - radius {
                position.x = ARENA_W - radius;
                velocity.x = -velocity.x.abs();
                hit_wall = true;
            }
            if position.y < top {
                position.y = top;
                velocity.y = velocity.y.abs();
                hit_wall = true;
            } else if position.y > bottom {
                position.y = bottom;
                velocity.y = -velocity.y.abs();
                hit_wall = true;
            }

            if hit_wall
                && self.viruses.kind[index] == Some(VirusId::Charger)
                && self.viruses.ability[index].phase == AbilityPhaseState::Active
            {
                let profile = profile_for(VirusId::Charger);
                self.viruses.ability[index].phase = AbilityPhaseState::Recovery;
                self.viruses.ability[index].timer_ticks = profile.recovery_ticks;
                self.viruses.ability[index].vulnerable_until_tick = self.tick.saturating_add(36);
                self.viruses.velocity[index] = Vec2::ZERO;
                self.fx
                    .push(FxKind::Vulnerability, position, profile.radius, 10);
            } else {
                self.viruses.velocity[index] = velocity.clamp_length(1_500.0);
            }
            self.viruses.current[index] = position;
        }
    }

    fn expire_spore_clouds(&mut self) {
        for cloud in self.spore_clouds.iter_mut() {
            if cloud.is_some_and(|cloud| self.tick >= cloud.view.expires_at_tick) {
                *cloud = None;
                self.active_spore_clouds = self.active_spore_clouds.saturating_sub(1);
            }
        }
    }

    fn spawn_spore_clouds(&mut self, index: usize, profile: VirusAbilityProfile) {
        let Some(owner) = self.viruses.slots.id_at(index) else {
            return;
        };
        let center = self.viruses.current[index];
        let count = profile.projectile_count.min(3);
        for cloud_index in 0..count {
            let slot = self.spore_clouds.iter().position(Option::is_none);
            let Some(slot) = slot else { break };
            let offset = f32::from(cloud_index) - f32::from(count.saturating_sub(1)) * 0.5;
            let position = Vec2::new(
                (center.x + offset * 52.0).clamp(profile.radius, ARENA_W - profile.radius),
                center.y.clamp(profile.radius, ARENA_H * 0.45),
            );
            let view = SporeCloudView {
                position,
                radius: profile.radius,
                expires_at_tick: self.tick.saturating_add(u64::from(profile.active_ticks)),
                owner,
            };
            self.spore_clouds[slot] = Some(SporeCloud { view });
            self.active_spore_clouds += 1;
            self.fx
                .push(FxKind::VirusAbility, position, profile.radius, 6);
        }
    }

    fn burn_spore_cloud(&mut self, cloud_slot: usize, element: Element, owner: u8) {
        if !matches!(
            element,
            Element::Thermal | Element::Corrosive | Element::Volt | Element::Radiant
        ) {
            return;
        }
        let Some(mut cloud) = self.spore_clouds[cloud_slot].take() else {
            return;
        };
        cloud.view.radius *= 0.65;
        if cloud.view.radius <= 20.0 {
            self.active_spore_clouds = self.active_spore_clouds.saturating_sub(1);
        } else {
            self.spore_clouds[cloud_slot] = Some(cloud);
        }
        let radius_squared = f64::from(cloud.view.radius).powi(2);
        let status_element = match element {
            Element::Thermal => Element::Thermal,
            Element::Corrosive => Element::Corrosive,
            Element::Volt => Element::Volt,
            Element::Radiant => Element::Radiant,
            Element::Cryo | Element::Gravity => unreachable!("filtered special burn element"),
        };
        let hit = DamagePacket::new(12.0, DamageKind::MainWeapon)
            .with_stagger(12.0)
            .with_status(StatusApplication::default_for(status_element));
        let mut ordinal = 0;
        while ordinal < self.viruses.slots.len() {
            let index = usize::from(self.viruses.slots.indices()[ordinal]);
            let delta = self.viruses.current[index] - cloud.view.position;
            if f64::from(delta.x).powi(2) + f64::from(delta.y).powi(2) > radius_squared {
                ordinal += 1;
                continue;
            }
            let outcome = self.viruses.apply_hit(index, hit, self.tick);
            self.emit_damage_events(self.viruses.current[index], outcome);
            if outcome.killed {
                let id = self.viruses.slots.id_at(index).expect("live burn target");
                let position = self.viruses.current[index];
                if self.defer_boss_finisher(id, owner) {
                    ordinal += 1;
                } else {
                    self.queue_virus_death_effect(index, owner);
                    self.remove_virus(id);
                    self.eliminations = self.eliminations.saturating_add(1);
                    if usize::from(owner) < MAX_SHIPS
                        && self.ships.slots.id_at(usize::from(owner)).is_some()
                    {
                        self.ship_combat[usize::from(owner)].record_kill(self.tick);
                    }
                    self.fx.push(FxKind::Destruction, position, 12.0, 6);
                }
            } else {
                ordinal += 1;
            }
        }
        self.fx.push(
            FxKind::Destruction,
            cloud.view.position,
            cloud.view.radius,
            6,
        );
    }

    fn activate_virus_ability(
        &mut self,
        index: usize,
        profile: VirusAbilityProfile,
        output: VirusAbilityOutput,
    ) {
        let species = profile.species;
        match profile.kind {
            AbilityKind::BerserkCharge => {
                let state = &mut self.viruses.ability[index];
                state.enraged_until_tick =
                    self.tick.saturating_add(u64::from(profile.active_ticks));
                state.vulnerable_until_tick = state.enraged_until_tick;
                self.viruses.velocity[index] = output.dash_velocity.clamp_length(220.0);
            }
            AbilityKind::TailwindDash | AbilityKind::LaneCharge => {
                self.viruses.velocity[index] =
                    output.dash_velocity.clamp_length(profile.projectile_speed);
                self.fx.push(
                    FxKind::VirusDash,
                    self.viruses.current[index],
                    profile.radius,
                    species_index(species) as u8,
                );
            }
            AbilityKind::QuantumShift => {
                self.viruses.velocity[index] =
                    output.dash_velocity.clamp_length(profile.projectile_speed);
            }
            _ => {}
        }
    }

    fn advance_virus_ability(
        &mut self,
        index: usize,
        profile: VirusAbilityProfile,
        output: VirusAbilityOutput,
    ) {
        let species = profile.species;
        match profile.kind {
            AbilityKind::TailwindDash | AbilityKind::LaneCharge | AbilityKind::QuantumShift => {
                if output.finish_active {
                    if profile.kind == AbilityKind::QuantumShift {
                        self.viruses.ability[index].vulnerable_until_tick =
                            self.tick.saturating_add(60);
                        self.fx.push(
                            FxKind::Vulnerability,
                            self.viruses.current[index],
                            1.0,
                            species_index(profile.species) as u8,
                        );
                    }
                    self.viruses.velocity[index] = self.viruses.base_velocity[index];
                } else {
                    self.viruses.velocity[index] = self.viruses.ability[index]
                        .dash_velocity
                        .clamp_length(profile.projectile_speed);
                }
            }
            AbilityKind::BerserkCharge => {
                self.viruses.velocity[index] = if output.finish_active {
                    self.viruses.base_velocity[index]
                } else {
                    self.viruses.ability[index]
                        .dash_velocity
                        .clamp_length(220.0)
                };
            }
            _ => {}
        }

        if profile.kind == AbilityKind::GravityWell || profile.kind == AbilityKind::SporeCloud {
            let center = self.viruses.current[index];
            let radius_squared = f64::from(profile.radius).powi(2);
            for &ship_slot in self.ships.slots.indices() {
                let ship_index = usize::from(ship_slot);
                let delta = self.ships.current[ship_index] - center;
                if f64::from(delta.x).powi(2) + f64::from(delta.y).powi(2) <= radius_squared {
                    self.ships.slow_ticks[ship_index] = self.ships.slow_ticks[ship_index].max(2);
                }
            }
        }

        if !output.apply_effect {
            if profile.kind == AbilityKind::GravityWell || profile.kind == AbilityKind::SporeCloud {
                for &slot in self.enemy_orbs.slots.indices() {
                    let orb_index = usize::from(slot);
                    let delta = self.enemy_orbs.current[orb_index] - self.viruses.current[index];
                    if delta.length_squared() <= profile.radius * profile.radius {
                        self.enemy_orbs.slow_ticks[orb_index] =
                            self.enemy_orbs.slow_ticks[orb_index].max(2);
                    }
                }
                if profile.kind == AbilityKind::SporeCloud {
                    for &slot in self.projectiles.slots.indices() {
                        let bullet = usize::from(slot);
                        if (self.projectiles.current[bullet] - self.viruses.current[index])
                            .length_squared()
                            <= profile.radius * profile.radius
                        {
                            self.projectiles.shots[bullet].expires_at = Some(self.tick);
                        }
                    }
                }
            }
            return;
        }

        self.fx.push(
            FxKind::VirusAbility,
            self.viruses.current[index],
            profile.strength,
            species_index(species) as u8,
        );
        match profile.kind {
            AbilityKind::ClusterResonance => self.apply_cluster_resonance(index, profile),
            AbilityKind::Shockwave => self.apply_shockwave(index, profile),
            AbilityKind::GravityWell | AbilityKind::SporeCloud => {
                self.apply_control_field(index, profile)
            }
            AbilityKind::LarvaHatch | AbilityKind::SummonGate => self.spawn_guards(index, profile),
            AbilityKind::BloodSiphon => self.apply_siphon(index, profile),
            AbilityKind::MagnetPulse => self.apply_magnet(index, profile),
            AbilityKind::FrostPulse => self.apply_frost(index, profile),
            AbilityKind::DevourerBite => self.apply_devourer(index, profile),
            AbilityKind::NaniteRepair => self.apply_repair(index, profile),
            AbilityKind::DeathInfection => self.apply_infection(index, profile),
            AbilityKind::TwinArc
            | AbilityKind::TailwindDash
            | AbilityKind::BerserkCharge
            | AbilityKind::NovaCountdown
            | AbilityKind::LaneCharge
            | AbilityKind::PrismGuard
            | AbilityKind::PredictiveVolley
            | AbilityKind::PhaseShield
            | AbilityKind::QuantumShift => {}
        }

        if output.fire_projectiles {
            self.fire_virus_pattern(index, profile);
        }
    }

    fn apply_cluster_resonance(&mut self, index: usize, profile: VirusAbilityProfile) {
        let Some(source) = self.viruses.slots.id_at(index) else {
            return;
        };
        let center = self.viruses.current[index];
        let radius_squared = profile.radius * profile.radius;
        let expires = self.tick.saturating_add(u64::from(profile.active_ticks));
        let column = (center.x.max(0.0) / CELL_SIZE) as usize;
        let row = (center.y.max(0.0) / CELL_SIZE) as usize;
        let cell = row.min(GRID_ROWS - 1) * GRID_COLS + column.min(GRID_COLS - 1);
        if self.tick < self.resonance_ready_at[cell] {
            return;
        }
        self.resonance_ready_at[cell] = self
            .tick
            .saturating_add(u64::from(profile.pulse_interval_ticks));
        let mut affected = [u16::MAX; MAX_VIRUSES];
        let mut affected_count = 0;
        self.virus_grid
            .query_radius(center, profile.radius, |slot| {
                if affected_count < affected.len() {
                    affected[affected_count] = slot as u16;
                    affected_count += 1;
                }
            });
        for slot in affected.into_iter().take(affected_count) {
            let target = usize::from(slot);
            if self.viruses.slots.id_at(target).is_some()
                && self.viruses.kind[target] == Some(profile.species)
                && (self.viruses.current[target] - center).length_squared() <= radius_squared
            {
                self.viruses.damage_multiplier[target] = profile.strength;
                self.viruses.velocity[target] =
                    (self.viruses.base_velocity[target] * profile.strength).clamp_length(420.0);
                self.viruses.ability[target].enraged_until_tick = expires;
                self.viruses.ability[target].resonance_source = Some(source);
                self.viruses.ability[target].target_position = center;
            }
        }
    }

    fn apply_shockwave(&mut self, index: usize, profile: VirusAbilityProfile) {
        let center = self.viruses.current[index];
        let radius_squared = profile.radius * profile.radius;
        let mut candidates = [u16::MAX; MAX_VIRUSES];
        let mut candidate_count = 0;
        self.virus_grid
            .query_radius(center, profile.radius, |slot| {
                if candidate_count < candidates.len() {
                    candidates[candidate_count] = slot as u16;
                    candidate_count += 1;
                }
            });
        for slot in candidates.into_iter().take(candidate_count) {
            let target = usize::from(slot);
            if target == index {
                continue;
            }
            let delta = self.viruses.current[target] - center;
            if delta.length_squared() <= radius_squared {
                self.viruses.velocity[target] = (self.viruses.velocity[target]
                    + delta.normalized() * profile.projectile_speed)
                    .clamp_length(420.0);
            }
        }
        let mut ships = [u16::MAX; MAX_SHIPS];
        let mut ship_count = 0;
        for &slot in self.ships.slots.indices() {
            ships[ship_count] = slot;
            ship_count += 1;
        }
        for slot in ships.into_iter().take(ship_count) {
            let target = usize::from(slot);
            let delta = self.ships.current[target] - center;
            if delta.length_squared() <= radius_squared {
                self.ships.current[target] = (self.ships.current[target]
                    + delta.normalized() * (profile.projectile_speed * DT))
                    .clamp_length(ARENA_W.max(ARENA_H));
            }
        }
    }

    fn apply_control_field(&mut self, index: usize, profile: VirusAbilityProfile) {
        let center = self.viruses.current[index];
        let radius_squared = profile.radius * profile.radius;
        let slow_ticks = profile.active_ticks;
        let mut candidates = [u16::MAX; MAX_VIRUSES];
        let mut candidate_count = 0;
        self.virus_grid
            .query_radius(center, profile.radius, |slot| {
                if candidate_count < candidates.len() {
                    candidates[candidate_count] = slot as u16;
                    candidate_count += 1;
                }
            });
        for slot in candidates.into_iter().take(candidate_count) {
            let target = usize::from(slot);
            if target != index
                && (self.viruses.current[target] - center).length_squared() <= radius_squared
            {
                self.viruses.slow_ticks[target] = self.viruses.slow_ticks[target].max(slow_ticks);
            }
        }
        let mut ships = [u16::MAX; MAX_SHIPS];
        let mut ship_count = 0;
        for &slot in self.ships.slots.indices() {
            ships[ship_count] = slot;
            ship_count += 1;
        }
        for slot in ships.into_iter().take(ship_count) {
            let ship = usize::from(slot);
            if (self.ships.current[ship] - center).length_squared() <= radius_squared {
                self.ships.slow_ticks[ship] = self.ships.slow_ticks[ship].max(slow_ticks);
            }
        }
        let mut orbs = [u16::MAX; MAX_ENEMY_ORBS];
        let mut orb_count = 0;
        for &slot in self.enemy_orbs.slots.indices() {
            orbs[orb_count] = slot;
            orb_count += 1;
        }
        for slot in orbs.into_iter().take(orb_count) {
            let orb = usize::from(slot);
            if (self.enemy_orbs.current[orb] - center).length_squared() <= radius_squared {
                self.enemy_orbs.slow_ticks[orb] = self.enemy_orbs.slow_ticks[orb].max(slow_ticks);
            }
        }
    }

    fn apply_siphon(&mut self, index: usize, profile: VirusAbilityProfile) {
        if self.viruses.statuses[index].is_active(Element::Thermal, self.tick)
            || self.viruses.statuses[index].is_active(Element::Corrosive, self.tick)
        {
            self.viruses.ability[index].vulnerable_until_tick = self.tick.saturating_add(48);
            self.fx.push(
                FxKind::Vulnerability,
                self.viruses.current[index],
                profile.radius,
                7,
            );
            return;
        }
        let center = self.viruses.current[index];
        let mut selected = None;
        let mut lowest_fraction = f64::INFINITY;
        for &slot in self.viruses.slots.indices() {
            let target = usize::from(slot);
            if target == index
                || (self.viruses.current[target] - center).length_squared()
                    > profile.radius * profile.radius
            {
                continue;
            }
            let fraction =
                self.viruses.hit_points[target] / self.viruses.max_hit_points[target].max(1.0);
            if fraction < lowest_fraction {
                lowest_fraction = fraction;
                selected = Some(target);
            }
        }
        let Some(target) = selected else { return };
        self.viruses.ability[index].target_position = self.viruses.current[target];
        let siphon = profile.damage.min(self.viruses.hit_points[target]);
        self.viruses.hit_points[target] -= siphon;
        if let Some(element) = self.viruses.kind[target].and_then(virus_element) {
            let snapshot = self.viruses.statuses[target].snapshot();
            self.viruses.statuses[index].inherit_statuses(snapshot, self.tick);
            let _ = self.viruses.apply_hit(
                index,
                DamagePacket::new(0.0, DamageKind::Kinetic)
                    .with_status(StatusApplication::default_for(element)),
                self.tick,
            );
        }
        let healed = (self.viruses.max_hit_points[index] - self.viruses.hit_points[index]).max(0.0);
        self.viruses.hit_points[index] += healed.min(siphon);
        let overflow = (siphon - healed).max(0.0);
        let cap = self.viruses.max_hit_points[index] * f64::from(profile.strength);
        self.viruses.over_shield[index] = (self.viruses.over_shield[index] + overflow).min(cap);
        if self.viruses.hit_points[target] <= 0.0 {
            if let Some(id) = self.viruses.slots.id_at(target) {
                if !self.defer_boss_finisher(id, u8::MAX) {
                    self.queue_virus_death_effect(target, u8::MAX);
                    self.remove_virus(id);
                    self.eliminations = self.eliminations.saturating_add(1);
                }
            }
        }
    }

    fn apply_magnet(&mut self, index: usize, profile: VirusAbilityProfile) {
        let origin = self.viruses.current[index];
        for &slot in self.ships.slots.indices() {
            let ship = usize::from(slot);
            let delta = origin - self.ships.current[ship];
            let distance = delta.length();
            if distance <= 0.0 || distance > profile.radius {
                continue;
            }
            let safe_distance =
                self.viruses.radius[index] + self.ships.radius[ship] + profile.strength;
            let step = profile.projectile_speed * DT;
            let new_distance = (distance - step).max(safe_distance);
            self.ships.current[ship] = origin - delta.normalized() * new_distance;
        }
        self.fx.push(
            FxKind::VirusAbility,
            origin,
            profile.radius,
            species_index(profile.species) as u8,
        );
    }

    fn apply_frost(&mut self, index: usize, profile: VirusAbilityProfile) {
        let center = self.viruses.current[index];
        let radius_squared = profile.radius * profile.radius;
        let freeze_now = self.viruses.ability[index].charges > 0;
        if freeze_now {
            self.viruses.ability[index].charges = 0;
        } else {
            self.viruses.ability[index].charges = 1;
        }
        for &slot in self.ships.slots.indices() {
            let ship = usize::from(slot);
            if (self.ships.current[ship] - center).length_squared() <= radius_squared {
                if freeze_now {
                    self.ships.frozen_ticks[ship] = 66;
                } else {
                    self.ships.slow_ticks[ship] = 90;
                }
            }
        }
    }

    fn apply_devourer(&mut self, index: usize, profile: VirusAbilityProfile) {
        let center = self.viruses.current[index];
        let source_rank = self.viruses.rank[index] as u8;
        let source_level = self.viruses.split_level[index];
        let radius_squared = profile.radius * profile.radius;
        let mut target = None;
        let mut weakest_hp = f64::INFINITY;
        for &slot in self.viruses.slots.indices() {
            let candidate = usize::from(slot);
            if candidate == index {
                continue;
            }
            let candidate_rank = self.viruses.rank[candidate] as u8;
            if source_rank == EnemyRank::Normal as u8 {
                if self.viruses.split_level[candidate] >= source_level {
                    continue;
                }
            } else if candidate_rank.saturating_add(1) != source_rank {
                continue;
            }
            if (self.viruses.current[candidate] - center).length_squared() <= radius_squared
                && self.viruses.hit_points[candidate] < weakest_hp
            {
                target = Some(candidate);
                weakest_hp = self.viruses.hit_points[candidate];
            }
        }
        if let Some(target) = target {
            let id = self
                .viruses
                .slots
                .id_at(target)
                .expect("devourable virus is alive");
            let position = self.viruses.current[target];
            let growth = (self.viruses.max_hit_points[index] * 0.12).min(weakest_hp);
            self.viruses.max_hit_points[index] += growth;
            self.viruses.hit_points[index] += growth;
            self.viruses.radius[index] = (self.viruses.radius[index] + 6.0).min(132.0);
            self.remove_virus(id);
            self.eliminations = self.eliminations.saturating_add(1);
            self.fx
                .push(FxKind::Destruction, position, growth as f32, 17);
        }
    }

    fn shorten_gravity_well(&mut self, index: usize, profile: VirusAbilityProfile) {
        let center = self.viruses.current[index];
        let radius_squared = profile.radius * profile.radius;
        let remaining_slow = 18;
        self.viruses.ability[index].phase = AbilityPhaseState::Recovery;
        self.viruses.ability[index].timer_ticks = profile.recovery_ticks;
        for &slot in self.viruses.slots.indices() {
            let target = usize::from(slot);
            if target != index
                && (self.viruses.current[target] - center).length_squared() <= radius_squared
            {
                self.viruses.slow_ticks[target] =
                    self.viruses.slow_ticks[target].min(remaining_slow);
            }
        }
        for &slot in self.ships.slots.indices() {
            let target = usize::from(slot);
            if (self.ships.current[target] - center).length_squared() <= radius_squared {
                self.ships.slow_ticks[target] = self.ships.slow_ticks[target].min(remaining_slow);
            }
        }
        for &slot in self.enemy_orbs.slots.indices() {
            let target = usize::from(slot);
            if (self.enemy_orbs.current[target] - center).length_squared() <= radius_squared {
                self.enemy_orbs.slow_ticks[target] =
                    self.enemy_orbs.slow_ticks[target].min(remaining_slow);
            }
        }
        self.fx
            .push(FxKind::Vulnerability, center, profile.radius, 3);
    }

    fn apply_repair(&mut self, index: usize, profile: VirusAbilityProfile) {
        let center = self.viruses.current[index];
        let radius_squared = profile.radius * profile.radius;
        for &slot in self.viruses.slots.indices() {
            let target = usize::from(slot);
            if target == index
                || (self.viruses.current[target] - center).length_squared() > radius_squared
            {
                continue;
            }
            let efficiency = self.viruses.statuses[target].healing_multiplier(self.tick);
            let anti_heal = self.viruses.statuses[target].is_active(Element::Corrosive, self.tick);
            let efficiency = if anti_heal {
                efficiency * 0.30
            } else {
                efficiency
            };
            self.viruses.hit_points[target] = (self.viruses.hit_points[target]
                + profile.damage * efficiency)
                .min(self.viruses.max_hit_points[target]);
            self.viruses.shield[target] = (self.viruses.shield[target]
                + profile.damage * efficiency * 0.25)
                .min(self.viruses.max_shield[target]);
        }
    }

    fn apply_infection(&mut self, index: usize, profile: VirusAbilityProfile) {
        self.viruses.ability[index].death_armed = true;
        let center = self.viruses.current[index];
        let radius_squared = profile.radius * profile.radius;
        let mut marked = 0;
        let mut ordinal = 0;
        while ordinal < self.viruses.slots.len() && marked < profile.summon_cap {
            let target = usize::from(self.viruses.slots.indices()[ordinal]);
            if target == index {
                ordinal += 1;
                continue;
            }
            if (self.viruses.current[target] - center).length_squared() <= radius_squared
                && !self.viruses.infected[target]
            {
                self.viruses.infected[target] = true;
                marked += 1;
                self.fx.push(
                    FxKind::VirusWarning,
                    self.viruses.current[target],
                    profile.radius,
                    19,
                );
            }
            ordinal += 1;
        }
    }

    fn spawn_guards(&mut self, index: usize, profile: VirusAbilityProfile) {
        let state = &mut self.viruses.ability[index];
        if state.offspring_count >= profile.summon_cap {
            return;
        }
        let remaining = profile.summon_cap - state.offspring_count;
        let count = profile.projectile_count.min(remaining);
        for guard in 0..count {
            let offset = f32::from(guard) * 18.0 - f32::from(count.saturating_sub(1)) * 9.0;
            let mut spec = VirusSpec::normal(
                if profile.kind == AbilityKind::SummonGate {
                    VirusId::Summoner
                } else {
                    VirusId::Tadpole
                },
                Vec2::new(
                    self.viruses.current[index].x + offset,
                    self.viruses.current[index].y + 20.0,
                ),
            );
            spec.rank = EnemyRank::Normal;
            spec.summon_gate = profile.kind == AbilityKind::SummonGate;
            spec.radius = if spec.summon_gate { 14.0 } else { 7.0 };
            spec.position.y = spec.position.y.clamp(spec.radius, ARENA_H * 0.45);
            spec.hit_points = if spec.summon_gate { 45.0 } else { 8.0 };
            spec.shield = 0.0;
            spec.velocity = Vec2::new(offset * 0.5, profile.projectile_speed);
            spec.split_level = self.viruses.split_level[index];
            spec.lifespan_ticks = if profile.kind == AbilityKind::LarvaHatch {
                Some(360)
            } else {
                Some(900)
            };
            let Some(parent) = self.viruses.slots.id_at(index) else {
                break;
            };
            let _ = self.spawn_virus_child(spec, parent);
        }
    }

    fn spawn_portal_guard(&mut self, portal_index: usize) {
        let Some(parent) = self.viruses.summon_parent[portal_index]
            .filter(|parent| self.viruses.slots.contains(*parent))
        else {
            return;
        };
        let parent_rank = self.viruses.rank[parent.index()];
        let position = self.viruses.current[portal_index];
        let mut guard = VirusSpec::normal(VirusId::Fast, position);
        guard.rank = if parent_rank == EnemyRank::Boss {
            EnemyRank::MiniBoss
        } else {
            EnemyRank::Elite
        };
        guard.radius = 18.0;
        guard.hit_points = if guard.rank == EnemyRank::MiniBoss {
            75.0
        } else {
            35.0
        };
        guard.velocity = Vec2::new(0.0, 180.0);
        guard.lifespan_ticks = Some(900);
        let _ = self.spawn_virus_child(guard, self.viruses.slots.id_at(portal_index).unwrap());
        self.fx.push(FxKind::VirusAbility, position, 48.0, 20);
    }

    fn nearest_ship_position(&self, origin: Vec2) -> Vec2 {
        let mut target = Vec2::new(ARENA_W * 0.5, ARENA_H * 0.8);
        let mut distance = f32::INFINITY;
        for &slot in self.ships.slots.indices() {
            let ship = self.ships.current[usize::from(slot)];
            let candidate = (ship - origin).length_squared();
            if candidate < distance {
                distance = candidate;
                target = ship;
            }
        }
        target
    }

    fn nearest_ship_velocity(&self, origin: Vec2) -> Vec2 {
        let mut target = Vec2::ZERO;
        let mut distance = f32::INFINITY;
        for &slot in self.ships.slots.indices() {
            let index = usize::from(slot);
            let candidate = (self.ships.current[index] - origin).length_squared();
            if candidate < distance {
                distance = candidate;
                target = self.ships.velocity[index];
            }
        }
        target
    }

    fn fire_virus_pattern(&mut self, index: usize, profile: VirusAbilityProfile) {
        const RADIAL: [Vec2; 8] = [
            Vec2::new(1.0, 0.0),
            Vec2::new(0.707_106_77, 0.707_106_77),
            Vec2::new(0.0, 1.0),
            Vec2::new(-0.707_106_77, 0.707_106_77),
            Vec2::new(-1.0, 0.0),
            Vec2::new(-0.707_106_77, -0.707_106_77),
            Vec2::new(0.0, -1.0),
            Vec2::new(0.707_106_77, -0.707_106_77),
        ];
        let position = self.viruses.current[index];
        let target = self.nearest_ship_position(position);
        let mut aimed = (target - position).normalized();
        let ability = self.viruses.ability[index];
        let active_elapsed = profile.active_ticks.saturating_sub(ability.timer_ticks);
        let reverse_arc = profile.kind == AbilityKind::TwinArc
            && (active_elapsed / profile.pulse_interval_ticks.max(1)) % 2 == 1;
        if profile.kind == AbilityKind::PredictiveVolley {
            aimed =
                ((target + self.nearest_ship_velocity(position) * 0.45) - position).normalized();
        }
        let count = if profile.kind == AbilityKind::TwinArc {
            profile.projectile_count.min(4)
        } else {
            profile.projectile_count.min(16)
        };
        for projectile_index in 0..count {
            let direction = match profile.pattern {
                ProjectilePattern::Aimed | ProjectilePattern::Beam => aimed,
                ProjectilePattern::Fan | ProjectilePattern::DelayedArc => {
                    let spread = f32::from(projectile_index) - f32::from(count - 1) * 0.5;
                    let handedness = if reverse_arc { -1.0 } else { 1.0 };
                    (aimed + Vec2::new(-aimed.y, aimed.x) * (spread * 0.22 * handedness))
                        .normalized()
                }
                ProjectilePattern::Radial | ProjectilePattern::Spiral => {
                    let shift = if profile.pattern == ProjectilePattern::Spiral {
                        (self.viruses.ability[index].cycles as usize
                            + usize::from(projectile_index))
                            % RADIAL.len()
                    } else {
                        (self.game_rng.next_u32() as usize + usize::from(projectile_index))
                            % RADIAL.len()
                    };
                    RADIAL[shift]
                }
                ProjectilePattern::Cross => match projectile_index % 4 {
                    0 => Vec2::new(1.0, 0.0),
                    1 => Vec2::new(0.0, 1.0),
                    2 => Vec2::new(-1.0, 0.0),
                    _ => Vec2::new(0.0, -1.0),
                },
            };
            let _ = self.enemy_orbs.spawn(
                EnemyOrbSpec {
                    position,
                    velocity: direction * profile.projectile_speed.max(180.0),
                    radius: if profile.pattern == ProjectilePattern::Beam {
                        6.0
                    } else {
                        4.0
                    },
                    lifespan: Some(600),
                    damage: profile.damage,
                },
                self.tick,
            );
        }
    }

    fn queue_virus_death_effect(&mut self, index: usize, owner_slot: u8) {
        let species = self.viruses.kind[index].expect("live virus has a species");
        if self.viruses.summon_parent[index].is_some() {
            return;
        }
        let infected = self.viruses.infected[index]
            && self.viruses.split_level[index] < 4
            && self.viruses.ability[index].offspring_count < 2;
        let death_armed = self.viruses.ability[index].death_armed
            && self.viruses.split_level[index] < 4
            && self.viruses.ability[index].offspring_count < 2;
        let kind = if species == VirusId::Explode {
            Some(DeathSpellKind::Explosion)
        } else if species == VirusId::Mid {
            Some(DeathSpellKind::Implosion)
        } else if death_armed || infected || species == VirusId::Split {
            Some(DeathSpellKind::Infection)
        } else {
            None
        };
        let Some(kind) = kind else { return };
        let profile = *profile_for(species);
        let Some(slot) = self.death_spells.iter().position(Option::is_none) else {
            return;
        };
        let ticks_left = match kind {
            DeathSpellKind::Explosion => 54,
            DeathSpellKind::Infection => profile.telegraph_ticks,
            DeathSpellKind::Implosion => 24,
        };
        let radius = if kind == DeathSpellKind::Explosion {
            match self.viruses.rank[index] {
                EnemyRank::Normal => profile.radius * 0.4,
                EnemyRank::Elite => profile.radius * 0.6,
                EnemyRank::MiniBoss => profile.radius * 0.8,
                EnemyRank::Boss => profile.radius.min(210.0),
            }
        } else {
            profile.radius
        };
        let spell = DeathSpell {
            kind,
            position: self.viruses.current[index],
            ticks_left,
            radius,
            damage: profile.damage,
            split_level: self.viruses.split_level[index],
            offspring_count: 2_u8
                .saturating_sub(self.viruses.ability[index].offspring_count)
                .min(2),
            owner_slot,
        };
        self.death_spells[slot] = Some(spell);
        self.fx.push(
            FxKind::VirusDeath,
            spell.position,
            spell.radius,
            species_index(species) as u8,
        );
    }

    fn resolve_death_spells(&mut self) {
        for slot in 0..MAX_DEATH_SPELLS {
            let Some(mut spell) = self.death_spells[slot] else {
                continue;
            };
            if spell.ticks_left > 0 {
                spell.ticks_left -= 1;
                if spell.ticks_left > 0 {
                    self.death_spells[slot] = Some(spell);
                    self.fx.push(
                        FxKind::VirusWarning,
                        spell.position,
                        spell.radius,
                        spell.kind as u8,
                    );
                    continue;
                }
            }
            self.death_spells[slot] = None;
            match spell.kind {
                DeathSpellKind::Explosion => self.resolve_explosion(spell),
                DeathSpellKind::Infection => self.resolve_infected_split(spell),
                DeathSpellKind::Implosion => self.resolve_implosion(spell),
            }
        }
    }

    fn resolve_implosion(&mut self, spell: DeathSpell) {
        let radius_squared = f64::from(spell.radius).powi(2);
        for &slot in self.viruses.slots.indices() {
            let index = usize::from(slot);
            let delta = spell.position - self.viruses.current[index];
            if f64::from(delta.x).powi(2) + f64::from(delta.y).powi(2) <= radius_squared {
                self.viruses.velocity[index] =
                    (self.viruses.velocity[index] + delta.normalized() * 180.0).clamp_length(420.0);
            }
        }
        self.fx.push(
            FxKind::VirusAbility,
            spell.position,
            spell.radius,
            species_index(VirusId::Mid) as u8,
        );
    }

    fn try_capture_death_spell(&mut self, source: usize, ship: usize, input: &FrameInput) -> bool {
        if !input.pilots.get(ship).is_some_and(|pilot| pilot.overdrive)
            || self.ship_combat[ship].overdrive().charge_basis_points() < 8_000
        {
            return false;
        }
        let target = self.viruses.current[source];
        let capture = self.death_spells.iter().position(|spell| {
            spell.is_some_and(|spell| (spell.position - target).length() <= spell.radius)
        });
        let Some(slot) = capture else { return false };
        self.death_spells[slot] = None;
        self.ship_combat[ship].overdrive_mut().charge(2_000);
        self.fx.push(FxKind::Overdrive, target, 0.2, ship as u8);
        true
    }

    fn resolve_explosion(&mut self, spell: DeathSpell) {
        let radius_squared = f64::from(spell.radius).powi(2);
        for ship_slot in 0..MAX_SHIPS {
            let Some(ship_id) = self.ships.slots.id_at(ship_slot) else {
                continue;
            };
            if (self.ships.current[ship_slot] - spell.position).length_squared() as f64
                > radius_squared
            {
                continue;
            }
            let ship = ship_id.index();
            if self.ships.shield[ship] > 0.0 {
                self.ships.shield[ship] = (self.ships.shield[ship] - 1.0).max(0.0);
            } else {
                self.ships.lives[ship] = self.ships.lives[ship].saturating_sub(1);
                self.ships.hit_points[ship] = self.ships.max_hit_points[ship];
                if self.ships.lives[ship] == 0 {
                    self.ships.slots.remove(ship_id);
                } else {
                    self.ships.invincible_ticks[ship] = SHIP_INVINCIBLE_TICKS;
                }
            }
            self.fx.push(
                FxKind::ShipHit,
                self.ships.current[ship],
                1.0,
                ship_id.index as u8,
            );
        }
        let damage = DamagePacket::new(spell.damage, DamageKind::Kinetic);
        let mut ordinal = 0;
        while ordinal < self.viruses.slots.len() {
            let index = usize::from(self.viruses.slots.indices()[ordinal]);
            if (self.viruses.current[index] - spell.position).length_squared() as f64
                > radius_squared
            {
                ordinal += 1;
                continue;
            }
            let outcome = self.viruses.apply_hit(index, damage, self.tick);
            self.emit_damage_events(self.viruses.current[index], outcome);
            if outcome.killed {
                let id = self
                    .viruses
                    .slots
                    .id_at(index)
                    .expect("live explosion target");
                if self.defer_boss_finisher(id, spell.owner_slot) {
                    ordinal += 1;
                } else {
                    self.queue_virus_death_effect(index, spell.owner_slot);
                    self.remove_virus(id);
                    self.eliminations = self.eliminations.saturating_add(1);
                }
            } else {
                ordinal += 1;
            }
        }
        if self
            .ships
            .slots
            .id_at(usize::from(spell.owner_slot))
            .is_some()
        {
            self.ship_combat[usize::from(spell.owner_slot)].record_kill(self.tick);
        }
        self.fx
            .push(FxKind::Destruction, spell.position, spell.radius, 10);
    }

    fn resolve_infected_split(&mut self, spell: DeathSpell) {
        if spell.split_level >= 4 {
            return;
        }
        let count = spell.offspring_count.min(2);
        for child in 0..count {
            let direction = if child == 0 { -1.0 } else { 1.0 };
            let mut spec = VirusSpec::normal(
                VirusId::Split,
                Vec2::new(
                    (spell.position.x + direction * 12.0).clamp(1.0, ARENA_W - 1.0),
                    (spell.position.y + 10.0).clamp(1.0, ARENA_H * 0.45),
                ),
            );
            spec.rank = EnemyRank::Normal;
            spec.radius = 8.0;
            spec.hit_points = 6.0;
            spec.split_level = spell.split_level + 1;
            spec.lifespan_ticks = Some(360);
            if self.spawn_virus(spec).is_ok() {
                self.fx.push(FxKind::VirusAbility, spell.position, 1.0, 19);
            }
        }
    }

    fn emit_main_fire(&mut self, input: &FrameInput) {
        let mut ordinal = 0;
        while ordinal < self.ships.slots.len() {
            let slot = usize::from(self.ships.slots.indices()[ordinal]);
            if input.pilots.get(slot).is_some_and(|pilot| pilot.fire) {
                let rate_bonus = self.ship_combat[slot]
                    .overdrive()
                    .activation(self.tick)
                    .map_or(10_000, |activation| {
                        activation.fire_rate_multiplier_basis_points
                    });
                let count = self.ships.aim_fire(slot, rate_bonus);
                for _ in 0..count {
                    let (pellets, armor_piercing, ricochet) =
                        match self.ships.main_stats[slot].milestone {
                            MainRateMilestone::None => (1_u8, false, false),
                            MainRateMilestone::TwinShot => (2, false, false),
                            MainRateMilestone::TripleShot => (3, false, false),
                            MainRateMilestone::FiveShotSpread => (5, false, false),
                            MainRateMilestone::ArmorPiercing => (1, true, false),
                            MainRateMilestone::Ricochet => (1, true, true),
                            MainRateMilestone::OverclockBeam => (1, true, true),
                        };
                    for pellet in 0..pellets {
                        let lateral = f32::from(pellet) - f32::from(pellets - 1) * 0.5;
                        let position = self.ships.current[slot]
                            + Vec2::new(lateral * 7.0, -self.ships.radius[slot] - 2.0);
                        let mut projectile = ProjectileSpec {
                            position,
                            velocity: Vec2::new(lateral * 13.0, -680.0),
                            owner: slot as u8,
                            damage: self.ships.fire_damage[slot],
                            armor_piercing,
                            wall_bounces: Some(u16::from(ricochet)),
                            hit_limit: if self.ships.main_stats[slot].milestone
                                == MainRateMilestone::OverclockBeam
                            {
                                None
                            } else {
                                Some(1)
                            },
                            ..ProjectileSpec::default()
                        };
                        if self.ships.main_stats[slot].milestone == MainRateMilestone::OverclockBeam
                        {
                            projectile.velocity.y = -1_200.0;
                            projectile.element = Some(Element::Radiant);
                        }
                        if self.projectiles.spawn(projectile, self.tick).is_ok() {
                            self.shots_fired = self.shots_fired.saturating_add(1);
                            self.fx.push(
                                FxKind::Fire,
                                position,
                                self.ships.fire_damage[slot] as f32,
                                slot as u8,
                            );
                        }
                    }
                }
            }
            ordinal += 1;
        }
    }

    fn activate_overdrives(&mut self, input: &FrameInput) {
        let mut ships = [u16::MAX; MAX_SHIPS];
        let mut ship_count = 0;
        for &slot in self.ships.slots.indices() {
            ships[ship_count] = slot;
            ship_count += 1;
        }
        for slot in ships.into_iter().take(ship_count) {
            let index = usize::from(slot);
            if input.pilots[index].overdrive
                && self.ship_combat[index]
                    .overdrive_mut()
                    .try_activate(self.tick)
                    .is_some()
            {
                self.clear_overdrive_dangers(index);
                self.fx.push(
                    FxKind::Overdrive,
                    self.ships.current[index],
                    1.0,
                    slot as u8,
                );
            }
        }
    }

    fn clear_overdrive_dangers(&mut self, ship_index: usize) {
        let center = self.ships.current[ship_index];
        let radius_squared = 180.0_f32 * 180.0;
        let mut ordnance = [u16::MAX; MAX_ENEMY_ORBS];
        let mut ordnance_count = 0;
        for &slot in self.enemy_orbs.slots.indices() {
            let index = usize::from(slot);
            if (self.enemy_orbs.current[index] - center).length_squared() <= radius_squared {
                ordnance[ordnance_count] = slot;
                ordnance_count += 1;
            }
        }
        for slot in ordnance.into_iter().take(ordnance_count) {
            if let Some(id) = self.enemy_orbs.slots.id_at(usize::from(slot)) {
                self.enemy_orbs.slots.remove(id);
            }
        }

        for slot in 0..MAX_DEATH_SPELLS {
            let Some(active) = self.death_spells[slot] else {
                continue;
            };
            if (active.position - center).length() <= 180.0 {
                self.death_spells[slot] = None;
                self.ship_combat[ship_index].overdrive_mut().charge(2_000);
                self.fx
                    .push(FxKind::Overdrive, active.position, 0.2, ship_index as u8);
            }
        }
    }

    fn tick_actor_statuses(&mut self) {
        let mut ordinal = 0;
        while ordinal < self.viruses.slots.len() {
            let index = usize::from(self.viruses.slots.indices()[ordinal]);
            let outcome = self.viruses.tick_status(index, self.tick);
            self.emit_damage_events(self.viruses.current[index], outcome);
            if outcome.killed {
                let id = self.viruses.slots.id_at(index).expect("live virus slot");
                if self.defer_boss_finisher(id, u8::MAX) {
                    ordinal += 1;
                } else {
                    self.queue_virus_death_effect(index, u8::MAX);
                    self.remove_virus(id);
                    self.eliminations = self.eliminations.saturating_add(1);
                    self.fx
                        .push(FxKind::Destruction, self.viruses.current[index], 1.0, 0);
                }
            } else {
                ordinal += 1;
            }
        }

        let mut ordinal = 0;
        while ordinal < self.ships.slots.len() {
            let index = usize::from(self.ships.slots.indices()[ordinal]);
            self.ship_combat[index].tick(self.tick);
            let outcome = self.ships.tick_status(index, self.tick);
            self.emit_damage_events(self.ships.current[index], outcome);
            if outcome.killed {
                self.ships.lives[index] = self.ships.lives[index].saturating_sub(1);
                if self.ships.lives[index] == 0 {
                    let id = self.ships.slots.id_at(index).expect("live ship slot");
                    self.ships.slots.remove(id);
                    continue;
                }
                self.ships.hit_points[index] = self.ships.max_hit_points[index];
                self.ships.invincible_ticks[index] = SHIP_INVINCIBLE_TICKS;
            }
            ordinal += 1;
        }
    }

    fn emit_damage_events(&mut self, position: Vec2, outcome: starsweep_combat::DamageOutcome) {
        let total_damage = outcome.health_damage + outcome.shield_damage;
        if total_damage > 0.0 {
            self.fx.push(FxKind::Hit, position, total_damage as f32, 0);
        }
        if outcome.broke {
            self.fx
                .push(FxKind::Stagger, position, outcome.stagger_damage as f32, 0);
        }
        for reaction in outcome.reactions.iter() {
            self.fx.push(
                FxKind::Reaction,
                position,
                reaction.instant_damage as f32,
                reaction.kind as u8,
            );
        }
    }

    fn resolve_projectile_hits(&mut self) {
        let mut ordinal = 0;
        while ordinal < self.projectiles.slots.len() {
            let bullet_index = usize::from(self.projectiles.slots.indices()[ordinal]);
            if self.projectiles.expired(bullet_index, self.tick) {
                self.projectiles.slots.remove(
                    self.projectiles
                        .slots
                        .id_at(bullet_index)
                        .expect("live projectile slot"),
                );
                continue;
            }

            let mut contact_count = 0_u8;
            while contact_count < 8 {
                let bullet_id = self
                    .projectiles
                    .slots
                    .id_at(bullet_index)
                    .expect("live projectile slot");
                let shot = self.projectiles.shots[bullet_index];
                let virus_contact = self.first_projectile_contact(bullet_index);
                let cloud_contact = self.first_spore_cloud_contact(bullet_index);
                if let Some((cloud_time, cloud_slot)) = cloud_contact {
                    if virus_contact.is_none_or(|(virus_time, _)| cloud_time <= virus_time) {
                        if let Some(element) = shot.element.filter(|element| {
                            matches!(
                                element,
                                Element::Thermal
                                    | Element::Corrosive
                                    | Element::Volt
                                    | Element::Radiant
                            )
                        }) {
                            self.burn_spore_cloud(cloud_slot, element, shot.owner);
                        }
                        self.projectiles.slots.remove(bullet_id);
                        break;
                    }
                }
                let Some((_, target)) = virus_contact else {
                    break;
                };
                let (boss_id, hit_position, outcome, body_target) = match target {
                    ProjectileTarget::Body(id) => (
                        id,
                        self.viruses.current[id.index()],
                        self.apply_virus_damage(bullet_index, id),
                        Some(id),
                    ),
                    ProjectileTarget::BossPart { boss, part } => {
                        let (position, outcome) =
                            self.apply_boss_part_damage(bullet_index, boss, part);
                        (boss, position, outcome, None)
                    }
                };
                if self.projectiles.shots[bullet_index].expires_at == Some(self.tick) {
                    self.projectiles.slots.remove(bullet_id);
                    break;
                }
                self.projectiles.shots[bullet_index]
                    .recent
                    .record(boss_id, self.tick);
                self.projectiles.shots[bullet_index].hit_count = self.projectiles.shots
                    [bullet_index]
                    .hit_count
                    .saturating_add(1);
                self.emit_damage_events(hit_position, outcome);
                if let Some(target) = body_target {
                    self.apply_reaction_effects(target, shot.owner as usize, outcome.reactions);
                }
                contact_count += 1;

                if outcome.killed {
                    let virus_position = self.viruses.current[boss_id.index()];
                    if let Some(Element::Corrosive | Element::Cryo) = shot.element {
                        self.viruses.infected[boss_id.index()] = false;
                    }
                    self.ship_combat[shot.owner as usize].record_hit(self.tick);
                    if self.defer_boss_finisher(boss_id, shot.owner) {
                        self.fx.push(FxKind::BossFinisher, virus_position, 0.0, 2);
                    } else {
                        self.queue_virus_death_effect(boss_id.index(), shot.owner);
                        self.remove_virus(boss_id);
                        self.eliminations = self.eliminations.saturating_add(1);
                        self.ship_combat[shot.owner as usize].record_kill(self.tick);
                        self.fx.push(FxKind::Destruction, virus_position, 1.0, 0);
                    }
                } else {
                    self.ship_combat[shot.owner as usize].record_hit(self.tick);
                }

                let shot = &self.projectiles.shots[bullet_index];
                if shot
                    .hit_limit
                    .is_some_and(|limit| shot.hit_count >= u32::from(limit))
                {
                    self.projectiles.slots.remove(bullet_id);
                    break;
                }
            }
            if self.projectiles.slots.id_at(bullet_index).is_some() {
                ordinal += 1;
            }
        }
    }

    fn first_projectile_contact(&mut self, bullet_index: usize) -> Option<(f32, ProjectileTarget)> {
        let shot = self.projectiles.shots[bullet_index];
        let radius = self.projectiles.radius[bullet_index];
        let recent = shot.recent;
        let traces = self.projectiles.traces[bullet_index].legs();
        let viruses = &self.viruses;
        let mut collision: Option<(f32, ProjectileTarget)> = None;

        for leg in traces {
            let query_bounds = swept_bounds(leg.start, leg.end, radius + self.max_virus_radius);
            self.virus_grid.query_aabb(query_bounds, |slot| {
                let Some(id) = viruses.slots.id_at(slot as usize) else {
                    return;
                };
                if recent.blocked(id, self.tick, HIT_COOLDOWN_TICKS) {
                    return;
                }
                let index = id.index();
                if viruses.kind[index] == Some(VirusId::Ghost)
                    && viruses.ability[index].phase == AbilityPhaseState::Active
                {
                    return;
                }
                let start_time = leg.time_start;
                let end_time = leg.time_end;
                let target_start = viruses.previous[index].lerp(viruses.current[index], start_time);
                let target_end = viruses.previous[index].lerp(viruses.current[index], end_time);
                let relative_start = leg.start - target_start;
                let relative_end = leg.end - target_end;
                let combined_radius = radius + viruses.radius[index];
                let Some(time) = circle_contact_time(relative_start, relative_end, combined_radius)
                else {
                    return;
                };
                let global_time = start_time + (end_time - start_time) * time;
                if collision.is_none_or(|(nearest, _)| global_time < nearest) {
                    collision = Some((global_time, ProjectileTarget::Body(id)));
                }
            });
            for owner_slot in 0..MAX_VIRUSES {
                let Some(owner) = self.bosses.owner(owner_slot) else {
                    continue;
                };
                if recent.blocked(owner, self.tick, HIT_COOLDOWN_TICKS)
                    || self
                        .bosses
                        .runtime(owner_slot)
                        .is_none_or(|runtime| runtime.is_invulnerable(self.tick))
                    || self.bosses.is_ability_invulnerable(owner_slot, self.tick)
                {
                    continue;
                }
                let boss_start =
                    viruses.previous[owner_slot].lerp(viruses.current[owner_slot], leg.time_start);
                let boss_end =
                    viruses.previous[owner_slot].lerp(viruses.current[owner_slot], leg.time_end);
                let part_count = self
                    .bosses
                    .runtime(owner_slot)
                    .map_or(0, |runtime| usize::from(runtime.script().part_count));
                for part_index in 0..part_count {
                    let part = self
                        .bosses
                        .runtime(owner_slot)
                        .expect("owner has runtime")
                        .script()
                        .parts[part_index];
                    if self
                        .bosses
                        .runtime(owner_slot)
                        .and_then(|runtime| runtime.part_health(part.id))
                        .is_none_or(|health| health <= 0.0)
                    {
                        continue;
                    }
                    let offset = viruses.radius[owner_slot] + 16.0;
                    let start = self
                        .bosses
                        .runtime(owner_slot)
                        .unwrap()
                        .part_position(part.id, boss_start, offset)
                        .unwrap_or(boss_start);
                    let end = self
                        .bosses
                        .runtime(owner_slot)
                        .unwrap()
                        .part_position(part.id, boss_end, offset)
                        .unwrap_or(boss_end);
                    for trace in [(leg.start, leg.end, start, end, leg.time_start, leg.time_end)] {
                        let (shot_start, shot_end, part_start, part_end, time_start, time_end) =
                            trace;
                        let relative_start = shot_start - part_start;
                        let relative_end = shot_end - part_end;
                        let hit_radius = radius + (viruses.radius[owner_slot] * 0.12).max(6.0);
                        let Some(local_time) =
                            circle_contact_time(relative_start, relative_end, hit_radius)
                        else {
                            continue;
                        };
                        let global_time = time_start + (time_end - time_start) * local_time;
                        if collision.is_none_or(|(nearest, _)| global_time < nearest) {
                            collision = Some((
                                global_time,
                                ProjectileTarget::BossPart {
                                    boss: owner,
                                    part: part.id,
                                },
                            ));
                        }
                    }
                }
            }
        }
        collision
    }

    fn apply_boss_part_damage(
        &mut self,
        bullet_index: usize,
        owner: EntityId,
        part: u8,
    ) -> (Vec2, starsweep_combat::DamageOutcome) {
        let index = owner.index();
        let position = self
            .bosses
            .runtime(index)
            .and_then(|runtime| {
                runtime.part_position(
                    part,
                    self.viruses.current[index],
                    self.viruses.radius[index] + 16.0,
                )
            })
            .unwrap_or(self.viruses.current[index]);
        let shot = self.projectiles.shots[bullet_index];
        let events = self
            .bosses
            .runtime_mut(index)
            .expect("Boss part contact has a runtime")
            .apply_command(BossCommand::HitPart(starsweep_boss::PartHit::new(
                part,
                shot.damage.min(f32::MAX as f64) as f32,
                shot.element,
            )));
        let Some(hit) = events.part_hit() else {
            return (position, starsweep_combat::DamageOutcome::default());
        };
        for event in events.iter().copied() {
            if let BossEvent::PartBroken { id, effect, .. } = event {
                self.fx.push(
                    FxKind::BossPartBroken,
                    position,
                    f32::from(id),
                    effect_variant(effect),
                );
            }
        }
        let outcome = self.viruses.apply_hit(
            index,
            DamagePacket::new(0.0, DamageKind::TrueDamage)
                .with_stagger(f64::from(hit.stagger_budget)),
            self.tick,
        );
        (position, outcome)
    }

    fn first_spore_cloud_contact(&self, bullet_index: usize) -> Option<(f32, usize)> {
        if self.active_spore_clouds == 0 {
            return None;
        }
        let radius = self.projectiles.radius[bullet_index];
        let traces = self.projectiles.traces[bullet_index].legs();
        let mut collision: Option<(f32, usize)> = None;
        for leg in traces {
            for (cloud_slot, cloud) in self.spore_clouds.iter().enumerate() {
                let Some(cloud) = cloud else { continue };
                let relative_start = leg.start - cloud.view.position;
                let relative_end = leg.end - cloud.view.position;
                let Some(time) =
                    circle_contact_time(relative_start, relative_end, radius + cloud.view.radius)
                else {
                    continue;
                };
                let global_time = leg.time_start + (leg.time_end - leg.time_start) * time;
                if collision.is_none_or(|(nearest, _)| global_time < nearest) {
                    collision = Some((global_time, cloud_slot));
                }
            }
            if let Some(hit) = collision {
                return Some(hit);
            }
        }
        collision
    }

    fn apply_virus_damage(
        &mut self,
        bullet_index: usize,
        target: EntityId,
    ) -> starsweep_combat::DamageOutcome {
        let index = target.index();
        let shot = self.projectiles.shots[bullet_index];
        if self
            .bosses
            .runtime(index)
            .is_some_and(|runtime| runtime.is_invulnerable(self.tick))
            || self.bosses.is_ability_invulnerable(index, self.tick)
        {
            return starsweep_combat::DamageOutcome::default();
        }
        let mut damage = shot.damage * f64::from(self.viruses.damage_multiplier[index]);
        if let Some(runtime) = self.bosses.runtime(index) {
            damage *= f64::from(runtime.damage_multiplier_at(self.tick));
        }
        if self.viruses.ability[index].vulnerable_until_tick > self.tick {
            damage *= if self.viruses.kind[index] == Some(VirusId::Charger) {
                1.30
            } else {
                1.25
            };
        }
        if self.viruses.kind[index] == Some(VirusId::Slow)
            && self.viruses.ability[index].phase == AbilityPhaseState::Active
            && (shot.damage >= 18.0 || shot.element == Some(Element::Radiant))
        {
            self.shorten_gravity_well(index, *profile_for(VirusId::Slow));
        }

        if self.viruses.kind[index] == Some(VirusId::Reflector)
            && self.viruses.ability[index].vulnerable_until_tick <= self.tick
            && !shot.armor_piercing
            && !matches!(shot.element, Some(Element::Corrosive | Element::Volt))
        {
            let offset = self.projectiles.current[bullet_index] - self.viruses.current[index];
            let axis_index = ((self.tick / 60) as usize + 4) % SHIELD_ARC_DIRECTIONS.len();
            let covered_by_prism =
                offset.normalized().dot(SHIELD_ARC_DIRECTIONS[axis_index]) >= 0.642_787_6;
            if covered_by_prism {
                let heat = self.viruses.ability[index].charges.saturating_add(1);
                self.viruses.ability[index].charges = heat;
                let incoming_direction = (self.projectiles.velocity[bullet_index]).normalized();
                let projectile_speed = self.projectiles.velocity[bullet_index].length();
                let reflection = -incoming_direction;
                let reflected = EnemyOrbSpec {
                    position: self.projectiles.current[bullet_index],
                    velocity: reflection * projectile_speed.min(420.0),
                    radius: 4.0,
                    lifespan: Some(360),
                    damage: shot.damage.min(30.0),
                };
                let _ = self.enemy_orbs.spawn(reflected, self.tick);
                self.projectiles.shots[bullet_index].expires_at = Some(self.tick);
                if heat >= 6 {
                    self.viruses.ability[index].charges = 0;
                    self.viruses.ability[index].vulnerable_until_tick =
                        self.tick.saturating_add(180);
                    self.fx
                        .push(FxKind::Vulnerability, self.viruses.current[index], 3.0, 12);
                }
                return starsweep_combat::DamageOutcome::default();
            }
        }

        if self.viruses.kind[index] == Some(VirusId::Shield) && self.viruses.shield[index] > 0.0 {
            let offset = self.projectiles.current[bullet_index] - self.viruses.current[index];
            let axis_index = ((self.tick / 45) as usize + 4) % SHIELD_ARC_DIRECTIONS.len();
            let weak_gap =
                offset.normalized().dot(SHIELD_ARC_DIRECTIONS[axis_index]) >= 0.707_106_77;
            if weak_gap || matches!(shot.element, Some(Element::Corrosive | Element::Volt)) {
                damage *= 2.5;
            } else {
                damage *= 0.25;
            }
        }

        if self.viruses.kind[index] == Some(VirusId::Frost)
            && matches!(shot.element, Some(Element::Thermal | Element::Radiant))
        {
            self.viruses.frozen_ticks[index] = 0;
            self.viruses.ability[index].vulnerable_until_tick = self.tick.saturating_add(60);
            let radius_squared = f64::from(profile_for(VirusId::Frost).radius).powi(2);
            for &slot in self.ships.slots.indices() {
                let ship = usize::from(slot);
                if (self.ships.current[ship] - self.viruses.current[index]).length_squared() as f64
                    <= radius_squared
                {
                    self.ships.frozen_ticks[ship] = 0;
                    self.ships.slow_ticks[ship] = 0;
                }
            }
        }
        if (self.viruses.infected[index] || self.viruses.ability[index].death_armed)
            && (matches!(shot.element, Some(Element::Corrosive | Element::Cryo))
                || shot.damage >= self.viruses.hit_points[index] * 0.8)
        {
            self.viruses.infected[index] = false;
            self.viruses.ability[index].death_armed = false;
            self.viruses.ability[index].death_armed = false;
            self.fx
                .push(FxKind::Vulnerability, self.viruses.current[index], 1.0, 19);
        }
        if self.viruses.kind[index] == Some(VirusId::Spore)
            && self.viruses.ability[index].phase == AbilityPhaseState::Active
            && matches!(
                shot.element,
                Some(Element::Thermal | Element::Corrosive | Element::Volt | Element::Radiant)
            )
        {
            self.viruses.ability[index].phase = AbilityPhaseState::Recovery;
            self.viruses.ability[index].timer_ticks = 1;
            self.fx.push(
                FxKind::Destruction,
                self.viruses.current[index],
                self.viruses.radius[index],
                6,
            );
        }

        let mut packet = DamagePacket::new(damage, DamageKind::MainWeapon)
            .with_stagger(shot.damage)
            .with_armor_piercing(shot.armor_piercing);
        let absorbed_by_over_shield = damage.min(self.viruses.over_shield[index]);
        self.viruses.over_shield[index] -= absorbed_by_over_shield;
        if absorbed_by_over_shield > 0.0 {
            packet = DamagePacket::new(damage - absorbed_by_over_shield, DamageKind::MainWeapon)
                .with_stagger(shot.damage)
                .with_armor_piercing(shot.armor_piercing);
        }
        if let Some(element) = shot.element {
            packet = packet.with_status(StatusApplication::default_for(element));
        }
        self.viruses.apply_hit(index, packet, self.tick)
    }

    fn apply_reaction_effects(
        &mut self,
        source: EntityId,
        owner: usize,
        reactions: starsweep_combat::ReactionBatch,
    ) {
        if self.ships.slots.id_at(owner).is_some() {
            self.ship_combat[owner].apply_reactions(&reactions);
        }
        let center = self.viruses.current[source.index()];

        for reaction in reactions.iter().copied() {
            if reaction.kind == ReactionKind::SingularitySpread {
                if let Some(snapshot) = reaction.status_snapshot() {
                    let radius_squared = f64::from(reaction.radius).powi(2);
                    let spread_count = self.viruses.slots.len();
                    for ordinal in 0..spread_count {
                        let index = usize::from(self.viruses.slots.indices()[ordinal]);
                        if index == source.index() {
                            continue;
                        }
                        let delta = self.viruses.current[index] - center;
                        if f64::from(delta.x).powi(2) + f64::from(delta.y).powi(2) <= radius_squared
                        {
                            self.viruses.inherit_statuses(index, snapshot, self.tick);
                        }
                    }
                }
            }

            let (radius, damage, damage_kind) = match reaction.kind {
                ReactionKind::VolatileMeltdown => (
                    reaction.radius,
                    reaction.instant_damage,
                    DamageKind::Kinetic,
                ),
                ReactionKind::RadiantOvercharge => {
                    (160.0, reaction.piercing_wave_damage, DamageKind::Radiant)
                }
                _ => continue,
            };
            if radius <= 0.0 || damage <= 0.0 {
                continue;
            }

            let radius_squared = f64::from(radius).powi(2);
            let packet = DamagePacket::new(damage, damage_kind).with_stagger(damage);
            let mut ordinal = 0;
            while ordinal < self.viruses.slots.len() {
                let index = usize::from(self.viruses.slots.indices()[ordinal]);
                if index == source.index() {
                    ordinal += 1;
                    continue;
                }
                let delta = self.viruses.current[index] - center;
                if f64::from(delta.x).powi(2) + f64::from(delta.y).powi(2) > radius_squared {
                    ordinal += 1;
                    continue;
                }
                let outcome = self.viruses.apply_hit(index, packet, self.tick);
                self.emit_damage_events(self.viruses.current[index], outcome);
                if outcome.killed {
                    let id = self
                        .viruses
                        .slots
                        .id_at(index)
                        .expect("live reaction target");
                    let position = self.viruses.current[index];
                    if self.defer_boss_finisher(id, owner as u8) {
                        ordinal += 1;
                    } else {
                        self.queue_virus_death_effect(index, owner as u8);
                        self.remove_virus(id);
                        self.eliminations = self.eliminations.saturating_add(1);
                        if self.ships.slots.id_at(owner).is_some() {
                            self.ship_combat[owner].record_kill(self.tick);
                        }
                        self.fx.push(FxKind::Destruction, position, 1.0, 0);
                    }
                } else {
                    ordinal += 1;
                }
            }
        }
    }

    fn rebuild_virus_grid(&mut self) {
        self.max_virus_radius = 0.0;
        let mut maximum_radius = 0.0_f32;
        let viruses = &self.viruses;
        let entries = viruses.slots.indices().iter().copied().map(|slot| {
            let index = usize::from(slot);
            let radius = viruses.radius[index];
            maximum_radius = maximum_radius.max(radius);
            let half_extent = Vec2::splat(radius);
            (
                u32::from(slot),
                starsweep_grid::Aabb::new(
                    viruses.current[index] - half_extent,
                    viruses.current[index] + half_extent,
                ),
            )
        });
        let report = self.virus_grid.rebuild(entries);
        self.max_virus_radius = maximum_radius;
        debug_assert_eq!(report.rejected, 0);
    }

    fn resolve_orb_interactions(&mut self, input: &FrameInput) {
        let mut ordinal = 0;
        while ordinal < self.enemy_orbs.slots.len() {
            let orb_index = usize::from(self.enemy_orbs.slots.indices()[ordinal]);
            if self.enemy_orbs.expired(orb_index, self.tick) {
                let id = self
                    .enemy_orbs
                    .slots
                    .id_at(orb_index)
                    .expect("live enemy orb slot");
                self.enemy_orbs.slots.remove(id);
                continue;
            }

            let mut hit_ship = None;
            for &ship_slot in self.ships.slots.indices() {
                let ship_index = usize::from(ship_slot);
                if self.enemy_orbs.protect_lane(
                    orb_index,
                    self.ships.previous[ship_index],
                    self.ships.current[ship_index],
                    self.ships.radius[ship_index],
                ) {
                    continue;
                }
                let ship_id = self.ships.slots.id_at(ship_index).expect("live ship slot");
                let contact = GrazeRing::new(self.ships.radius[ship_index]).classify_sweep(
                    self.ships.previous[ship_index],
                    self.ships.current[ship_index],
                    self.enemy_orbs.previous[orb_index],
                    self.enemy_orbs.current[orb_index],
                    self.enemy_orbs.radius[orb_index],
                );

                if contact == GrazeContact::Collision
                    && self.ships.invincible_ticks[ship_index] == 0
                {
                    hit_ship = Some(ship_id);
                    break;
                }
                let orb_id = self
                    .enemy_orbs
                    .slots
                    .id_at(orb_index)
                    .expect("live enemy orb slot");
                let hazard_id = (u64::from(orb_id.generation) << 32) | u64::from(orb_id.index);
                if self.ship_combat[ship_index].record_graze(
                    ship_slot as u8,
                    hazard_id,
                    contact,
                    self.tick,
                ) {
                    self.graze_counts[ship_index] = self.graze_counts[ship_index].saturating_add(1);
                    self.fx.push(
                        FxKind::Graze,
                        self.ships.current[ship_index],
                        0.025,
                        ship_slot as u8,
                    );
                }
            }

            if let Some(id) = hit_ship {
                let ship_index = id.index();
                let damage = self.enemy_orbs.damage[orb_index];
                let mut cleared = false;
                let mut danger_id = ordinal;
                while danger_id < self.viruses.slots.len() {
                    let virus_index = usize::from(self.viruses.slots.indices()[danger_id]);
                    if self.viruses.kind[virus_index] == Some(VirusId::Explode)
                        && self.try_capture_death_spell(virus_index, ship_index, input)
                    {
                        cleared = true;
                        break;
                    }
                    danger_id += 1;
                }
                if cleared {
                    self.enemy_orbs.slots.remove(
                        self.enemy_orbs
                            .slots
                            .id_at(orb_index)
                            .expect("captured projectile slot remains alive"),
                    );
                    continue;
                }
                let outcome = self.ships.apply_hit(
                    ship_index,
                    DamagePacket::new(damage, DamageKind::Kinetic),
                    self.tick,
                );
                if outcome.killed {
                    self.ships.lives[ship_index] = self.ships.lives[ship_index].saturating_sub(1);
                    self.ship_combat[ship_index].record_hit(self.tick);
                } else if outcome.health_damage > 0.0 || outcome.shield_damage > 0.0 {
                    self.ship_combat[ship_index].record_hit(self.tick);
                }
                if self.ships.lives[ship_index] > 0 {
                    if outcome.killed {
                        self.ships.hit_points[ship_index] = self.ships.max_hit_points[ship_index];
                    }
                    self.ships.invincible_ticks[ship_index] = SHIP_INVINCIBLE_TICKS;
                    self.emit_damage_events(self.ships.current[ship_index], outcome);
                    self.fx.push(
                        FxKind::ShipHit,
                        self.ships.current[ship_index],
                        damage as f32,
                        id.index as u8,
                    );
                } else {
                    self.ships.slots.remove(id);
                }
                let orb_id = self
                    .enemy_orbs
                    .slots
                    .id_at(orb_index)
                    .expect("live enemy orb slot");
                self.enemy_orbs.slots.remove(orb_id);
                continue;
            }

            ordinal += 1;
        }
    }

    fn result(&self, simulated: bool) -> TickResult {
        TickResult {
            tick: self.tick,
            simulated,
            defeated: self.ships.slots.is_empty(),
            living_ships: self.ships.slots.len(),
            living_viruses: self.viruses.slots.len(),
            live_projectiles: self.projectiles.slots.len(),
            live_enemy_orbs: self.enemy_orbs.slots.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use starsweep_boss::patterns::PatternEmitter;
    use starsweep_boss::BossPhase;
    use starsweep_combat::Element;
    use starsweep_content::{BossId, VirusId, BOSS_SPECS};

    use super::{
        profile_for, species_index, AbilityPhaseState, ProjectileTarget, SimWorld, TickResult,
    };
    use crate::{
        DirectorEvent, EnemyOrbSpec, EnemyRank, FrameInput, MoveIntent, PilotInput, ProjectileSpec,
        RunMode, ShipSpec, Vec2, VirusSpec, ARENA_H, ARENA_W, MAX_SHIPS,
    };

    fn idle_frame() -> FrameInput {
        FrameInput {
            pilots: [PilotInput {
                fire: false,
                ..PilotInput::default()
            }; MAX_SHIPS],
            paused: false,
        }
    }

    fn authored_boss_world(boss: BossId) -> (SimWorld, crate::EntityId) {
        let spec = starsweep_content::boss_spec(boss).unwrap();
        let mut world = SimWorld::new(0xB055_0001);
        world.spawn_ship(ShipSpec::default()).unwrap();
        let mut body = VirusSpec::normal(spec.virus, Vec2::new(ARENA_W * 0.5, ARENA_H * 0.25));
        body.rank = EnemyRank::Boss;
        body.radius = 42.0;
        body.hit_points = 2_000.0;
        body.shield = 0.0;
        body.max_stagger = 900.0;
        body.velocity = Vec2::ZERO;
        let owner = world.spawn_boss(boss, body).unwrap();
        (world, owner)
    }

    fn enter_authored_phase_one(world: &mut SimWorld) {
        for _ in 0..=72 {
            world.step(idle_frame());
        }
    }

    #[test]
    fn all_twenty_director_catalog_bosses_register_their_own_hud_and_unique_part_mounts() {
        assert_eq!(BOSS_SPECS.len(), 20);
        for spec in BOSS_SPECS {
            let (world, owner) = authored_boss_world(spec.id);
            let hud = world.boss_hud(owner).unwrap();
            assert_eq!(hud.boss, spec.id);
            assert_eq!(hud.phase, BossPhase::Intro);
            assert_eq!(
                hud.part_count,
                starsweep_boss::boss_script(spec.id).unwrap().part_count
            );
            assert!(hud.parts[..usize::from(hud.part_count)]
                .iter()
                .all(Option::is_some));
            for left in 0..usize::from(hud.part_count) {
                for right in (left + 1)..usize::from(hud.part_count) {
                    assert_ne!(
                        hud.parts[left].unwrap().position,
                        hud.parts[right].unwrap().position,
                        "{:?} part sockets overlap",
                        spec.id
                    );
                }
            }
        }
    }

    #[test]
    fn authored_boss_transitions_at_exact_hp_thresholds_and_exposes_live_phase_hints() {
        let (mut world, boss) = authored_boss_world(BossId::Apex01);
        enter_authored_phase_one(&mut world);
        assert_eq!(world.boss_hud(boss).unwrap().phase, BossPhase::PhaseOne);
        assert!(world.boss_hud(boss).unwrap().phase_hint.is_some());

        let slot = boss.index();
        world.viruses.hit_points[slot] = world.viruses.max_hit_points[slot] * 0.651;
        world.step(idle_frame());
        assert_eq!(world.boss_hud(boss).unwrap().phase, BossPhase::PhaseOne);
        world.viruses.hit_points[slot] = world.viruses.max_hit_points[slot] * 0.65;
        world.step(idle_frame());
        assert_eq!(world.boss_hud(boss).unwrap().phase, BossPhase::PhaseTwo);

        world.viruses.hit_points[slot] = world.viruses.max_hit_points[slot] * 0.30;
        for _ in 0..48 {
            world.step(idle_frame());
        }
        assert_eq!(world.boss_hud(boss).unwrap().phase, BossPhase::PhaseThree);
    }

    #[test]
    fn phase_transition_clears_the_screen_and_converts_enemy_orbs_into_overdrive() {
        let (mut world, boss) = authored_boss_world(BossId::Apex01);
        let ship = world
            .ships
            .slots
            .id_at(usize::from(world.ships.slots.indices()[0]))
            .unwrap();
        enter_authored_phase_one(&mut world);
        world
            .spawn_enemy_orb(EnemyOrbSpec {
                position: Vec2::new(225.0, 300.0),
                velocity: Vec2::ZERO,
                lifespan: Some(600),
                ..EnemyOrbSpec::default()
            })
            .unwrap();
        assert_eq!(world.overdrive_charge(ship), Some(0.0));
        let index = boss.index();
        world.viruses.hit_points[index] = world.viruses.max_hit_points[index] * 0.65;
        world.step(idle_frame());
        assert_eq!(world.boss_hud(boss).unwrap().phase, BossPhase::PhaseTwo);
        assert_eq!(world.result(false).live_enemy_orbs, 0);
        assert_eq!(world.overdrive_charge(ship), Some(0.01));
        assert!(world
            .fx_events()
            .iter()
            .any(|event| event.kind == crate::FxKind::BossOrbConverted));
    }

    #[test]
    fn authored_pattern_emitter_reaches_the_simulation_and_spawns_boss_projectiles() {
        let (mut world, boss) = authored_boss_world(BossId::Apex01);
        enter_authored_phase_one(&mut world);
        for _ in 0..200 {
            world.step(idle_frame());
        }
        assert!(world
            .bosses
            .attack_pool()
            .views(world.tick())
            .next()
            .is_some());
        assert!(!world.enemy_orbs.slots.is_empty());
        assert!(world
            .bosses
            .attack_pool()
            .views(world.tick())
            .all(|attack| attack.lane.half_width * 2.0 >= 22.4
                && attack.lane.center_x - attack.lane.half_width >= 0.0
                && attack.lane.center_x + attack.lane.half_width <= ARENA_W));
        assert!(world.boss_hud(boss).is_some());
    }

    #[test]
    fn matching_element_breaks_a_located_part_and_routes_its_stagger_through_combat_vitals() {
        let (mut world, boss) = authored_boss_world(BossId::Apex01);
        enter_authored_phase_one(&mut world);
        let part = world.boss_hud(boss).unwrap().parts[0].unwrap();
        let script_part = starsweep_boss::boss_script(BossId::Apex01).unwrap().parts[0];
        let shot = world
            .spawn_projectile(ProjectileSpec {
                position: part.position,
                velocity: Vec2::ZERO,
                radius: 2.0,
                damage: f64::from(part.max_hit_points) * 2.0,
                element: script_part.weakness,
                hit_limit: None,
                lifespan: Some(5),
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.projectiles.step();
        world.rebuild_virus_grid();
        let contact = world.first_projectile_contact(shot.index());
        assert!(
            matches!(
                contact,
                Some((_, ProjectileTarget::BossPart { boss: target, part: 0 })) if target == boss
            ),
            "contact {contact:?}, part position {:?}, boss position {:?}",
            part.position,
            world.viruses.current[boss.index()]
        );
        world.step(idle_frame());
        let hud = world.boss_hud(boss).unwrap();
        assert_eq!(hud.parts[0].unwrap().hit_points, 0.0);
        assert!(world.virus(boss).unwrap().stagger > 0.0);
        assert!(world
            .fx_events()
            .iter()
            .any(|event| event.kind == crate::FxKind::BossPartBroken));
    }

    #[test]
    fn lethal_boss_damage_runs_the_full_thirty_nine_tick_finisher_before_removal() {
        let (mut world, boss) = authored_boss_world(BossId::Apex01);
        enter_authored_phase_one(&mut world);
        world.viruses.hit_points[boss.index()] = 10.0;
        world.viruses.velocity[boss.index()] = Vec2::ZERO;
        world.viruses.base_velocity[boss.index()] = Vec2::ZERO;
        world.bosses.attack_pool_mut().clear();
        world.enemy_orbs.clear_all();
        world
            .spawn_projectile(ProjectileSpec {
                position: world.viruses.current[boss.index()],
                velocity: Vec2::ZERO,
                radius: 2.0,
                damage: 100.0,
                hit_limit: Some(1),
                lifespan: Some(4),
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.projectiles.step();
        world.rebuild_virus_grid();
        assert!(world.first_projectile_contact(0).is_some());
        world.resolve_projectile_hits();
        assert_eq!(world.virus(boss).unwrap().hit_points, 0.0);
        world.step(idle_frame());
        assert_eq!(world.virus(boss).unwrap().hit_points, 0.0);
        for _ in 0..8 {
            world.step(idle_frame());
        }
        assert_eq!(world.boss_hud(boss).unwrap().phase, BossPhase::Finisher);
        for _ in 0..30 {
            world.step(idle_frame());
            assert!(world.virus(boss).is_some());
        }
        world.step(idle_frame());
        assert!(world.virus(boss).is_none());
        assert_eq!(world.eliminations(), 1);
    }

    #[test]
    fn director_boss_warning_and_spawn_bind_the_same_authored_encounter_runtime() {
        let mut world =
            SimWorld::with_run_mode(0xD1EC_7001, RunMode::Campaign { level: 5 }).unwrap();
        let request = starsweep_director::SpawnRequest::boss(BossId::Apex01).unwrap();
        assert!(world.spawn_directed_virus(5, 0xB055, request));
        let boss = world
            .viruses
            .slots
            .indices()
            .iter()
            .find_map(|slot| {
                let index = usize::from(*slot);
                (world.viruses.rank[index] == EnemyRank::Boss && world.bosses.has_index(index))
                    .then(|| world.viruses.slots.id_at(index).unwrap())
            })
            .expect("director Boss request must register its cinematic script");
        assert_eq!(world.boss_hud(boss).unwrap().boss, BossId::Apex01);
        assert!(world.director_state().unwrap().effective_boss_count <= 4);
    }

    #[test]
    fn every_boss_pattern_family_has_a_live_attack_and_projectile_contact_path() {
        let patterns = [
            starsweep_boss::PatternKind::RingScatter,
            starsweep_boss::PatternKind::TwinSpiral,
            starsweep_boss::PatternKind::AimedFan,
            starsweep_boss::PatternKind::CrossGrid,
            starsweep_boss::PatternKind::DelayedBurst,
            starsweep_boss::PatternKind::GravityArc,
            starsweep_boss::PatternKind::RefractingWall,
            starsweep_boss::PatternKind::SweepLaser,
            starsweep_boss::PatternKind::CrossLaserCage,
            starsweep_boss::PatternKind::HomingOrbs,
            starsweep_boss::PatternKind::DelayedMinefield,
            starsweep_boss::PatternKind::WaveCurtain,
            starsweep_boss::PatternKind::BlackHolePull,
            starsweep_boss::PatternKind::SafeCorridor,
        ];
        for kind in patterns {
            let (mut world, boss) = authored_boss_world(BossId::Apex01);
            enter_authored_phase_one(&mut world);
            let spec = starsweep_boss::boss_script(BossId::Apex01)
                .unwrap()
                .phase_one
                .primary;
            let mut spec = spec;
            spec.kind = kind;
            spec.telegraph_ticks = 1;
            spec.projectile_count = 1;
            spec.safe_lane_center_permille = 500;
            spec.safe_lane_width_permille = 150;
            let emission = PatternEmitter::emit(
                spec,
                Vec2::new(ARENA_W * 0.5, ARENA_H * 0.25),
                Vec2::new(ARENA_W * 0.5, ARENA_H * 0.80),
                0x1234 ^ kind as u32,
            )
            .unwrap();
            let tick = world.tick();
            world.bosses.attack_pool_mut().clear();
            assert!(world
                .bosses
                .attack_pool_mut()
                .schedule(boss, tick, &emission));
            for _ in 0..64 {
                world.tick = world.tick.saturating_add(1);
                world.advance_boss_projectiles();
                if !world.enemy_orbs.slots.is_empty()
                    || world.bosses.attack_pool().views(world.tick()).any(|view| {
                        view.kind == kind && view.stage == crate::BossAttackStage::Active
                    })
                {
                    break;
                }
            }
            let view = world
                .bosses
                .attack_pool()
                .views(world.tick())
                .find(|view| view.kind == kind);
            assert!(
                view.is_some() || !world.enemy_orbs.slots.is_empty(),
                "{kind:?} attack should stay active or emit a projectile"
            );
            if view
                .is_some_and(|view| view.shape == starsweep_boss::patterns::AttackShape::Projectile)
            {
                assert!(
                    !world.enemy_orbs.slots.is_empty(),
                    "{kind:?} should emit its projectile"
                );
            }
            assert!(world.boss_hud(boss).is_some());
        }
    }

    #[test]
    fn one_heavy_and_one_light_boss_skill_never_close_the_shared_safe_lane() {
        let mut world = SimWorld::new(0x0B05_5A11);
        world.spawn_ship(ShipSpec::default()).unwrap();
        for (index, boss_id) in [BossId::Apex01, BossId::Titan02].into_iter().enumerate() {
            let spec = starsweep_content::boss_spec(boss_id).unwrap();
            let mut body = VirusSpec::normal(
                spec.virus,
                Vec2::new(ARENA_W * (0.25 + index as f32 * 0.5), ARENA_H * 0.25),
            );
            body.rank = EnemyRank::Boss;
            body.radius = 34.0;
            body.hit_points = 2_000.0;
            body.max_stagger = 900.0;
            world.spawn_boss(boss_id, body).unwrap();
        }
        enter_authored_phase_one(&mut world);
        for _ in 0..240 {
            world.step(idle_frame());
            let views: Vec<_> = world.boss_attacks().collect();
            let active_patterns: Vec<_> = views
                .iter()
                .filter(|view| view.stage == crate::BossAttackStage::Active)
                .map(|view| (view.boss, view.kind))
                .fold(Vec::new(), |mut unique, candidate| {
                    if !unique.contains(&candidate) {
                        unique.push(candidate);
                    }
                    unique
                });
            assert!(active_patterns.len() <= 2, "{active_patterns:?}");
            let mut left = 0.0_f32;
            let mut right = ARENA_W;
            for view in &views {
                left = left.max(view.lane.center_x - view.lane.half_width);
                right = right.min(view.lane.center_x + view.lane.half_width);
            }
            world.enemy_orbs.intersect_boss_lanes(&mut left, &mut right);
            assert!(right - left >= 22.4, "shared corridor {left}..{right}");
        }
    }

    #[test]
    fn directed_campaign_world_uses_the_same_fixed_tick_engine_for_p2c_debut_spawns() {
        let mut world = SimWorld::with_run_mode(0x5157, RunMode::Campaign { level: 5 }).unwrap();
        world.spawn_ship(ShipSpec::default()).unwrap();
        assert_eq!(world.run_mode(), Some(RunMode::Campaign { level: 5 }));
        assert_eq!(world.result(false).living_viruses, 0);

        let result = world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(result.tick, 1);
        assert_eq!(result.living_viruses, 2);
        let debut = world
            .director_events()
            .unwrap()
            .iter()
            .find_map(|event| match event {
                DirectorEvent::Spawn { request, .. }
                    if request.kind == starsweep_director::SpawnKind::Debut =>
                {
                    Some(request)
                }
                _ => None,
            })
            .unwrap();
        assert_eq!(debut.virus, VirusId::Fast);
        let fast = world
            .viruses
            .slots
            .indices()
            .iter()
            .find_map(|slot| {
                let index = usize::from(*slot);
                (world.viruses.kind[index] == Some(VirusId::Fast)).then_some(index)
            })
            .unwrap();
        assert_eq!(world.viruses.max_hit_points[fast], 10.5);
        assert_eq!(world.viruses.split_level[fast], 4);
        assert!(world.viruses.current[fast].y <= crate::ARENA_H * 0.45);
    }

    #[test]
    fn ordinary_manual_world_stays_undirected_and_mode_bounds_are_validated() {
        let mut world = SimWorld::new(3);
        for _ in 0..100 {
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        assert!(world.director_state().is_none());
        assert!(world.director_events().is_none());
        assert!(SimWorld::with_run_mode(3, RunMode::Campaign { level: 0 }).is_none());
        assert!(SimWorld::with_run_mode(
            3,
            RunMode::Endless {
                tier: 0,
                ascension: 0
            }
        )
        .is_none());
    }

    #[test]
    fn campaign_mode_ticks_hash_identically_and_includes_director_latent_state() {
        let mode = RunMode::Campaign { level: 24 };
        let mut left = SimWorld::with_run_mode(19, mode).unwrap();
        let mut right = SimWorld::with_run_mode(19, mode).unwrap();
        for _ in 0..180 {
            let input = FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            };
            assert_eq!(left.step(input), right.step(input));
            assert_eq!(left.state_hash(), right.state_hash());
        }
        let manual = SimWorld::new(19);
        assert_ne!(manual.state_hash(), left.state_hash());
        assert_eq!(left.director_state().unwrap().level, 24);
    }

    #[test]
    fn finale_world_enforces_four_live_bosses_while_act_roster_remains_scheduled() {
        let mut world = SimWorld::with_run_mode(21, RunMode::Campaign { level: 300 }).unwrap();
        world.spawn_ship(ShipSpec::default()).unwrap();
        let idle = FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        };
        for _ in 0..1_000 {
            world.step(idle);
        }
        let bosses = world
            .viruses
            .slots
            .indices()
            .iter()
            .filter(|slot| world.viruses.rank[usize::from(**slot)] == EnemyRank::Boss)
            .count();
        assert_eq!(bosses, usize::from(starsweep_director::GLOBAL_BOSS_CAP));
        assert!(
            world
                .director_events()
                .unwrap()
                .state()
                .effective_boss_count
                <= u16::from(starsweep_director::GLOBAL_BOSS_CAP)
        );
    }

    #[test]
    fn directed_wave_spawns_a_shared_six_slot_spline_and_releases_after_72_ticks() {
        let mut world = SimWorld::with_run_mode(22, RunMode::Campaign { level: 1 }).unwrap();
        let idle = FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        };
        for _ in 0..62 {
            world.step(idle);
        }
        let members: Vec<_> = world
            .viruses
            .slots
            .indices()
            .iter()
            .copied()
            .map(usize::from)
            .filter(|index| {
                world.viruses.formation[*index].is_some()
                    && world.viruses.kind[*index] == Some(VirusId::Normal)
            })
            .collect();
        assert_eq!(members.len(), 4);
        let group = world.viruses.formation_group[members[0]];
        let started_at = world.viruses.formation_started_at[members[0]];
        assert!(members.iter().all(|index| {
            world.viruses.formation_group[*index] == group
                && world.viruses.formation_started_at[*index] == started_at
        }));
        let mut slots: Vec<_> = members
            .iter()
            .map(|index| world.viruses.formation_slot[*index])
            .collect();
        slots.sort_unstable();
        assert_eq!(slots, [0, 1, 2, 3]);
        for _ in 0..starsweep_director::FORMATION_LOCK_TICKS {
            world.step(idle);
        }
        assert!(members
            .iter()
            .all(|index| world.viruses.formation[*index].is_none()));
        assert!(members
            .iter()
            .all(|index| world.viruses.velocity[*index].y > 0.0));
    }

    #[test]
    fn every_non_death_virus_state_machine_enters_a_telegraphed_run_state() {
        for species in VirusId::ALL.iter().copied() {
            let profile = profile_for(species);
            if profile.trigger == crate::virus_behavior::AbilityTrigger::Never {
                continue;
            }
            let mut world = SimWorld::with_fx(species_index(species) as u32 + 300, false);
            world
                .spawn_ship(ShipSpec {
                    position: Vec2::new(225.0, 350.0),
                    main_rate: 1,
                    ..ShipSpec::default()
                })
                .unwrap();
            let virus = world
                .spawn_virus(VirusSpec::normal(species, Vec2::new(225.0, 300.0)))
                .unwrap();
            if profile.trigger == crate::virus_behavior::AbilityTrigger::BelowHalfHealth {
                world.viruses.hit_points[virus.index()] *= 0.4;
            }
            world.step(FrameInput {
                pilots: [PilotInput {
                    fire: false,
                    ..PilotInput::default()
                }; crate::MAX_SHIPS],
                paused: false,
            });
            assert_eq!(
                world.viruses.ability[virus.index()].phase,
                AbilityPhaseState::Telegraph,
                "{} failed to enter its telegraphed ability",
                species.as_str()
            );
            assert!(world.viruses.ability[virus.index()].timer_ticks > 0);
        }
    }

    #[test]
    fn normal_cluster_kill_immediately_breaks_its_allies_resonance_boost() {
        let mut world = SimWorld::with_fx(300, false);
        let center = world
            .spawn_virus(VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 200.0)))
            .unwrap();
        let ally = world
            .spawn_virus(VirusSpec {
                velocity: Vec2::new(30.0, 0.0),
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(290.0, 200.0))
            })
            .unwrap();
        world.viruses.ability[ally.index()].phase = AbilityPhaseState::Cooldown;
        world.viruses.ability[ally.index()].timer_ticks = 100;
        let idle = FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        };
        for _ in 0..20 {
            world.step(idle);
        }
        assert_eq!(
            world.viruses.ability[ally.index()].resonance_source,
            Some(center)
        );
        assert!((world.viruses.damage_multiplier[ally.index()] - 1.12).abs() < 0.001);
        assert!((world.viruses.velocity[ally.index()].x - 33.6).abs() < 0.01);

        world
            .spawn_projectile(ProjectileSpec {
                position: world.virus(center).unwrap().position,
                velocity: Vec2::ZERO,
                damage: 100.0,
                hit_limit: Some(1),
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(idle);
        assert!(world.virus(center).is_none());
        assert_eq!(world.viruses.ability[ally.index()].resonance_source, None);
        assert_eq!(world.viruses.damage_multiplier[ally.index()], 1.0);
        assert_eq!(world.viruses.velocity[ally.index()], Vec2::new(30.0, 0.0));
    }

    #[test]
    fn tadpole_hatch_spawns_four_six_second_homing_larvae_with_a_live_parent_cap() {
        let mut world = SimWorld::with_fx(301, false);
        world
            .spawn_ship(ShipSpec {
                position: Vec2::new(225.0, 350.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let mother = world
            .spawn_virus(VirusSpec::normal(VirusId::Tadpole, Vec2::new(225.0, 300.0)))
            .unwrap();
        let idle = FrameInput {
            pilots: [PilotInput {
                fire: false,
                ..PilotInput::default()
            }; crate::MAX_SHIPS],
            paused: false,
        };
        for _ in 0..34 {
            world.step(idle);
        }
        let larvae: Vec<_> = world
            .viruses
            .slots
            .indices()
            .iter()
            .copied()
            .filter(|slot| usize::from(*slot) != mother.index())
            .map(usize::from)
            .collect();
        assert_eq!(larvae.len(), 4);
        assert_eq!(world.viruses.ability[mother.index()].offspring_count, 4);
        for larva in larvae {
            assert_eq!(world.viruses.kind[larva], Some(VirusId::Tadpole));
            assert_eq!(world.viruses.expires_at[larva], Some(31 + 360));
            assert!(world.viruses.velocity[larva].length() <= 210.0);
            assert!(world.viruses.velocity[larva].y > 0.0);
            assert_eq!(world.viruses.summon_parent[larva], Some(mother));
        }
    }

    #[test]
    fn vampire_siphon_transfers_health_and_caps_overflow_at_sixty_percent() {
        let mut world = SimWorld::with_fx(302, false);
        let vampire = world
            .spawn_virus(VirusSpec {
                kind: VirusId::Vampire,
                position: Vec2::new(225.0, 180.0),
                ..VirusSpec::normal(VirusId::Vampire, Vec2::new(225.0, 180.0))
            })
            .unwrap();
        let donor = world
            .spawn_virus(VirusSpec {
                hit_points: 20.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 200.0))
            })
            .unwrap();
        for _ in 0..32 {
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        assert!(world.virus(donor).unwrap().hit_points < 20.0);
        assert!(world.virus(vampire).unwrap().over_shield > 0.0);
        assert!(world.virus(vampire).unwrap().over_shield <= 60.0);
    }

    #[test]
    fn devourer_keeps_strict_next_rank_consumption_and_the_132px_boss_cap() {
        let mut world = SimWorld::with_fx(303, false);
        world
            .spawn_ship(ShipSpec {
                position: Vec2::new(245.0, 175.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let devourer = world
            .spawn_virus(VirusSpec {
                rank: EnemyRank::Boss,
                split_level: 0,
                position: Vec2::new(225.0, 160.0),
                radius: 132.0,
                hit_points: 500.0,
                ..VirusSpec::normal(VirusId::Devourer, Vec2::new(225.0, 160.0))
            })
            .unwrap();
        let weaker = world
            .spawn_virus(VirusSpec {
                rank: EnemyRank::MiniBoss,
                position: Vec2::new(240.0, 160.0),
                hit_points: 100.0,
                ..VirusSpec::normal(VirusId::Fast, Vec2::new(240.0, 160.0))
            })
            .unwrap();
        let peer = world
            .spawn_virus(VirusSpec {
                rank: EnemyRank::Boss,
                position: Vec2::new(235.0, 180.0),
                hit_points: 100.0,
                ..VirusSpec::normal(VirusId::Fast, Vec2::new(235.0, 180.0))
            })
            .unwrap();
        for _ in 0..36 {
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        assert!(world.virus(weaker).is_none());
        assert!(world.virus(peer).is_some());
        assert!(world.virus(devourer).unwrap().radius <= 132.0);
        assert!(world.virus(devourer).unwrap().max_hit_points > 500.0);
    }

    #[test]
    fn explode_death_warning_hits_once_after_a_fixed_nine_hundred_milliseconds() {
        let mut world = SimWorld::with_fx(304, false);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(200.0, 260.0),
                main_rate: 1,
                max_shield: 50.0,
                ..ShipSpec::default()
            })
            .unwrap();
        let exploder = world
            .spawn_virus(VirusSpec::normal(VirusId::Explode, Vec2::new(200.0, 290.0)))
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(200.0, 290.0),
                velocity: Vec2::ZERO,
                damage: 40.0,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert!(world.virus(exploder).is_none());
        assert_eq!(world.ship(ship).unwrap().shield, 50.0);
        assert_eq!(world.ship(ship).unwrap().lives, 3);
        assert_eq!(world.death_spells.iter().flatten().count(), 1);
        for _ in 0..53 {
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        assert_eq!(world.ship(ship).unwrap().lives, 3);
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(world.ship(ship).unwrap().lives, 3);
        assert_eq!(world.ship(ship).unwrap().shield, 49.0);
    }

    #[test]
    fn split_death_spell_warns_then_creates_only_next_level_offspring() {
        let mut world = SimWorld::with_fx(305, false);
        let split = world
            .spawn_virus(VirusSpec::normal(VirusId::Split, Vec2::new(200.0, 200.0)))
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(200.0, 200.0),
                velocity: Vec2::ZERO,
                damage: 40.0,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert!(world.virus(split).is_none());
        for _ in 0..31 {
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        let offspring: Vec<_> = world
            .viruses
            .slots
            .indices()
            .iter()
            .map(|slot| usize::from(*slot))
            .collect();
        assert_eq!(offspring.len(), 2);
        assert!(offspring
            .iter()
            .all(|child| world.viruses.split_level[*child] == 1));
        assert!(offspring
            .iter()
            .all(|child| world.viruses.expires_at[*child].is_some()));
    }

    #[test]
    fn split_active_pulse_marks_nearby_units_and_exposes_the_warning_flag() {
        let mut world = SimWorld::with_fx(306, true);
        let _split = world
            .spawn_virus(VirusSpec::normal(VirusId::Split, Vec2::new(200.0, 200.0)))
            .unwrap();
        let target = world
            .spawn_virus(VirusSpec::normal(VirusId::Normal, Vec2::new(250.0, 200.0)))
            .unwrap();
        let idle = FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        };
        for _ in 0..32 {
            world.step(idle);
        }
        let view = world.virus(target).unwrap();
        assert!(view.infected);
        assert!(world
            .fx_events()
            .iter()
            .any(|event| event.kind == crate::FxKind::VirusWarning));
    }

    #[test]
    fn new_world_starts_at_virtual_tick_zero_and_has_no_entities() {
        let world = SimWorld::new(42);
        assert_eq!(world.tick(), 0);
        assert_eq!(
            world.result(false),
            TickResult {
                tick: 0,
                simulated: false,
                defeated: true,
                living_ships: 0,
                living_viruses: 0,
                live_projectiles: 0,
                live_enemy_orbs: 0
            }
        );
    }

    #[test]
    fn paused_frames_preserve_virtual_time_and_simulation_state() {
        let mut world = SimWorld::new(1);
        let ship = world.spawn_ship(ShipSpec::default()).unwrap();
        let hash = world.state_hash();
        let result = world.step(FrameInput {
            paused: true,
            ..FrameInput::default()
        });
        assert_eq!(world.tick(), 0);
        assert_eq!(world.state_hash(), hash);
        assert!(!result.simulated);
        assert_eq!(
            world.ship(ship).unwrap().position,
            ShipSpec::default().position
        );
    }

    #[test]
    fn empty_but_unpaused_world_advances_exactly_one_fixed_tick() {
        let mut world = SimWorld::new(1);
        assert_eq!(
            world
                .step(FrameInput {
                    pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                    paused: false
                })
                .tick,
            1
        );
        assert_eq!(world.step(FrameInput::default()).tick, 2);
    }

    #[test]
    fn repeated_seed_and_inputs_produce_the_same_hash_each_tick() {
        let mut left = SimWorld::new(0xDEADBEEF);
        let mut right = SimWorld::new(0xDEADBEEF);
        for world in [&mut left, &mut right] {
            world.spawn_ship(ShipSpec::default()).unwrap();
            world
                .spawn_virus(VirusSpec {
                    position: Vec2::new(225.0, 220.0),
                    ..VirusSpec::normal(VirusId::Fast, Vec2::new(225.0, 220.0))
                })
                .unwrap();
            world
                .spawn_enemy_orb(EnemyOrbSpec {
                    position: Vec2::new(215.0, 500.0),
                    velocity: Vec2::new(12.0, 80.0),
                    ..EnemyOrbSpec::default()
                })
                .unwrap();
        }
        for tick in 0..240 {
            let mut input = FrameInput::default();
            input.pilots[0].movement = if tick % 80 < 40 {
                MoveIntent::Axis(Vec2::new(1.0, -0.25))
            } else {
                MoveIntent::Axis(Vec2::new(-0.5, 0.75))
            };
            left.step(input);
            right.step(input);
            assert_eq!(left.state_hash(), right.state_hash(), "tick {tick}");
        }
    }

    #[test]
    fn visual_fx_enablement_does_not_change_any_simulation_hash() {
        let mut visible = SimWorld::with_fx(9, true);
        let mut headless = SimWorld::with_fx(9, false);
        for world in [&mut visible, &mut headless] {
            world.spawn_ship(ShipSpec::default()).unwrap();
            world
                .spawn_virus(VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 210.0)))
                .unwrap();
        }
        let mut saw_visual_events = false;
        for _ in 0..300 {
            visible.step(FrameInput::default());
            headless.step(FrameInput::default());
            assert_eq!(visible.state_hash(), headless.state_hash());
            saw_visual_events |= !visible.fx_events().is_empty();
        }
        assert!(saw_visual_events);
        assert!(headless.fx_events().is_empty());
    }

    #[test]
    fn offscreen_resize_cannot_change_the_fixed_logical_coordinate_system() {
        let mut world = SimWorld::new(1);
        let id = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(220.0, 630.0),
                ..ShipSpec::default()
            })
            .unwrap();
        for _ in 0..30 {
            world.step(FrameInput::default());
        }
        let ship = world.ship(id).unwrap();
        assert!((0.0..=crate::ARENA_W).contains(&ship.position.x));
        assert!((crate::ARENA_H * 0.45..=crate::ARENA_H).contains(&ship.position.y));
        assert_eq!(crate::ARENA_W, 450.0);
        assert_eq!(crate::ARENA_H, 800.0);
    }

    #[test]
    fn projectiles_hit_and_destroy_a_virus_using_the_shared_damage_state() {
        let mut world = SimWorld::with_fx(1, true);
        let virus = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(90.0, 90.0),
                radius: 5.0,
                hit_points: 5.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(90.0, 90.0))
            })
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 55.0),
                velocity: Vec2::new(0.0, 2_400.0),
                radius: 1.0,
                damage: 10.0,
                element: Some(Element::Radiant),
                ..ProjectileSpec::default()
            })
            .unwrap();
        let result = world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(result.living_viruses, 0);
        assert!(world.virus(virus).is_none());
        assert_eq!(world.eliminations(), 1);
        assert!(world
            .fx_events()
            .iter()
            .any(|event| event.kind == crate::FxKind::Destruction));
    }

    #[test]
    fn continuous_collision_catches_a_projectile_that_crosses_the_virus_between_ticks() {
        let mut world = SimWorld::with_fx(1, false);
        let virus = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(90.0, 90.0),
                radius: 8.0,
                hit_points: 10.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(90.0, 90.0))
            })
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 35.0),
                velocity: Vec2::new(0.0, 5_400.0),
                radius: 1.0,
                damage: 10.0,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert!(world.virus(virus).is_none());
    }

    #[test]
    fn moving_virus_and_player_projectile_use_relative_swept_collision() {
        let mut world = SimWorld::new(1);
        let virus = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(90.0, 80.0),
                velocity: Vec2::new(0.0, 600.0),
                radius: 6.0,
                hit_points: 10.0,
                ..VirusSpec::normal(VirusId::Fast, Vec2::new(90.0, 80.0))
            })
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 90.0),
                velocity: Vec2::ZERO,
                radius: 1.0,
                damage: 10.0,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert!(world.virus(virus).is_none());
    }

    #[test]
    fn nearest_projectile_contact_is_resolved_before_bodies_behind_it() {
        let mut world = SimWorld::new(1);
        let front = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(90.0, 75.0),
                radius: 5.0,
                hit_points: 5.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(90.0, 75.0))
            })
            .unwrap();
        let rear = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(90.0, 100.0),
                radius: 5.0,
                hit_points: 5.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(90.0, 100.0))
            })
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 50.0),
                velocity: Vec2::new(0.0, 2_400.0),
                radius: 1.0,
                damage: 10.0,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert!(world.virus(front).is_none());
        assert!(world.virus(rear).is_some());
    }

    #[test]
    fn armor_and_shields_are_applied_before_health() {
        let mut world = SimWorld::new(1);
        let virus = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(90.0, 75.0),
                radius: 5.0,
                hit_points: 100.0,
                shield: 20.0,
                armor: 0.5,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(90.0, 75.0))
            })
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 50.0),
                velocity: Vec2::new(0.0, 2_400.0),
                radius: 1.0,
                damage: 30.0,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        let view = world.virus(virus).unwrap();
        assert_eq!(view.shield, 0.0);
        assert_eq!(view.hit_points, 95.0);
    }

    #[test]
    fn armor_piercing_bypasses_armor_but_still_strips_a_boss_shield() {
        let mut world = SimWorld::new(1);
        let virus = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(90.0, 75.0),
                radius: 5.0,
                hit_points: 100.0,
                shield: 20.0,
                armor: 0.95,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(90.0, 75.0))
            })
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 50.0),
                velocity: Vec2::new(0.0, 2_400.0),
                radius: 1.0,
                damage: 30.0,
                armor_piercing: true,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        let view = world.virus(virus).unwrap();
        assert_eq!(view.shield, 0.0);
        assert_eq!(view.hit_points, 90.0);
    }

    #[test]
    fn piercing_projectile_damages_several_distinct_targets_in_one_tick() {
        let mut world = SimWorld::new(1);
        let first = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(90.0, 65.0),
                radius: 5.0,
                hit_points: 10.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(90.0, 65.0))
            })
            .unwrap();
        let second = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(90.0, 95.0),
                radius: 5.0,
                hit_points: 10.0,
                ..VirusSpec::normal(VirusId::Fast, Vec2::new(90.0, 95.0))
            })
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 40.0),
                velocity: Vec2::new(0.0, 5_400.0),
                radius: 1.0,
                damage: 10.0,
                hit_limit: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert!(world.virus(first).is_none());
        assert!(world.virus(second).is_none());
    }

    #[test]
    fn repeated_contacts_respect_the_generation_aware_hit_cooldown() {
        let mut world = SimWorld::new(1);
        let virus = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(90.0, 75.0),
                radius: 5.0,
                hit_points: 100.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(90.0, 75.0))
            })
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 72.0),
                velocity: Vec2::ZERO,
                radius: 1.0,
                damage: 10.0,
                hit_limit: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(world.virus(virus).unwrap().hit_points, 90.0);
        for _ in 0..5 {
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        assert_eq!(world.virus(virus).unwrap().hit_points, 90.0);
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert!(world.virus(virus).unwrap().hit_points < 90.0);
    }

    #[test]
    fn one_ship_can_graze_a_projectile_only_once() {
        let mut world = SimWorld::new(1);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(100.0, 600.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        world
            .spawn_enemy_orb(EnemyOrbSpec {
                position: Vec2::new(120.0, 588.0),
                velocity: Vec2::new(0.0, 720.0),
                radius: 4.0,
                lifespan: None,
                ..EnemyOrbSpec::default()
            })
            .unwrap();
        for _ in 0..120 {
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        assert_eq!(world.grazes(ship), Some(1));
        assert_eq!(world.overdrive_charge(ship), Some(0.025));
    }

    #[test]
    fn high_speed_enemy_projectile_cannot_tunnel_through_player() {
        let mut world = SimWorld::new(1);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(100.0, 600.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        world
            .spawn_enemy_orb(EnemyOrbSpec {
                position: Vec2::new(100.0, 560.0),
                velocity: Vec2::new(0.0, 5_400.0),
                radius: 2.0,
                ..EnemyOrbSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(world.ship(ship).unwrap().hit_points, 75.0);
        assert_eq!(world.ship(ship).unwrap().lives, 3);
    }

    #[test]
    fn ship_hit_loses_a_life_once_then_respects_invulnerability_window() {
        let mut world = SimWorld::new(1);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(100.0, 600.0),
                hit_points: 10.0,
                ..ShipSpec::default()
            })
            .unwrap();
        world
            .spawn_enemy_orb(EnemyOrbSpec {
                position: Vec2::new(100.0, 560.0),
                velocity: Vec2::new(0.0, 2_400.0),
                radius: 2.0,
                damage: 25.0,
                ..EnemyOrbSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(world.ship(ship).unwrap().lives, 2);
        assert_eq!(world.ship(ship).unwrap().hit_points, 10.0);
        for _ in 0..40 {
            world
                .spawn_enemy_orb(EnemyOrbSpec {
                    position: world.ship(ship).unwrap().position,
                    velocity: Vec2::ZERO,
                    radius: 4.0,
                    damage: 25.0,
                    ..EnemyOrbSpec::default()
                })
                .unwrap();
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        assert_eq!(world.ship(ship).unwrap().lives, 2);
    }

    #[test]
    fn all_ten_ships_and_all_caps_obey_fixed_workspace_bounds_and_performance_gate() {
        let mut world = SimWorld::new(1);
        for slot in 0..crate::MAX_SHIPS {
            world
                .spawn_ship(ShipSpec {
                    position: Vec2::new(40.0 + slot as f32 * 32.0, 650.0),
                    ..ShipSpec::default()
                })
                .unwrap();
        }
        for slot in 0..512 {
            world
                .spawn_virus(VirusSpec::normal(
                    VirusId::Normal,
                    Vec2::new((slot % 22) as f32 * 20.0, (slot % 17) as f32 * 20.0),
                ))
                .unwrap();
        }
        for _ in 0..crate::MAX_PROJECTILES {
            world
                .spawn_projectile(ProjectileSpec {
                    position: Vec2::new(200.0, 400.0),
                    velocity: Vec2::ZERO,
                    lifespan: None,
                    ..ProjectileSpec::default()
                })
                .unwrap();
        }
        for _ in 0..crate::MAX_ENEMY_ORBS {
            world
                .spawn_enemy_orb(EnemyOrbSpec {
                    position: Vec2::new(200.0, 400.0),
                    velocity: Vec2::ZERO,
                    lifespan: None,
                    ..EnemyOrbSpec::default()
                })
                .unwrap();
        }
        let input = FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        };
        let mut result = world.step(input);
        let mut elapsed_ns = [0_u128; 120];
        for sample in &mut elapsed_ns {
            let started = std::time::Instant::now();
            result = world.step(input);
            *sample = started.elapsed().as_nanos();
        }
        elapsed_ns.sort_unstable();
        let total_ns: u128 = elapsed_ns.iter().sum();
        let mean_ns = total_ns / elapsed_ns.len() as u128;
        let p99_ns = elapsed_ns[elapsed_ns.len() * 99 / 100];
        println!("512 viruses + 4,096 projectiles + 1,024 enemy orbs + 10 ships: mean {mean_ns} ns/tick, p99 {p99_ns} ns/tick");
        #[cfg(not(debug_assertions))]
        assert!(
            mean_ns < 1_000_000,
            "mean tick time {mean_ns}ns exceeds 1ms"
        );
        assert_eq!(result.living_ships, crate::MAX_SHIPS);
        assert_eq!(result.living_viruses, 512);
        assert_eq!(result.live_projectiles, crate::MAX_PROJECTILES);
        assert_eq!(result.live_enemy_orbs, crate::MAX_ENEMY_ORBS);
        assert!(world.fx_events().len() <= crate::MAX_FX_EVENTS);
    }

    #[test]
    fn saturated_actor_and_projectile_pools_report_capacity_without_overwrite() {
        let mut world = SimWorld::new(1);
        for _ in 0..crate::MAX_SHIPS {
            world.spawn_ship(ShipSpec::default()).unwrap();
        }
        assert!(world.spawn_ship(ShipSpec::default()).is_err());
        for _ in 0..crate::MAX_VIRUSES {
            world
                .spawn_virus(VirusSpec::normal(VirusId::Normal, Vec2::new(10.0, 10.0)))
                .unwrap();
        }
        assert!(world
            .spawn_virus(VirusSpec::normal(VirusId::Normal, Vec2::new(10.0, 10.0)))
            .is_err());
        for _ in 0..crate::MAX_PROJECTILES {
            world
                .spawn_projectile(ProjectileSpec {
                    velocity: Vec2::ZERO,
                    ..ProjectileSpec::default()
                })
                .unwrap();
        }
        assert!(world.spawn_projectile(ProjectileSpec::default()).is_err());
    }

    #[test]
    fn invalid_or_non_finite_ordnance_is_rejected_without_consuming_capacity() {
        let mut world = SimWorld::new(1);
        for spec in [
            ProjectileSpec {
                position: Vec2::new(f32::NAN, 0.0),
                ..ProjectileSpec::default()
            },
            ProjectileSpec {
                velocity: Vec2::new(6_001.0, 0.0),
                ..ProjectileSpec::default()
            },
            ProjectileSpec {
                damage: f64::INFINITY,
                ..ProjectileSpec::default()
            },
            ProjectileSpec {
                lifespan: Some(0),
                ..ProjectileSpec::default()
            },
            ProjectileSpec {
                hit_limit: Some(0),
                ..ProjectileSpec::default()
            },
            ProjectileSpec {
                radius: 33.0,
                ..ProjectileSpec::default()
            },
        ] {
            assert!(world.spawn_projectile(spec).is_err());
        }
        assert_eq!(world.result(false).live_projectiles, 0);
        assert!(world
            .spawn_enemy_orb(EnemyOrbSpec {
                damage: f64::NAN,
                ..EnemyOrbSpec::default()
            })
            .is_err());
    }

    #[test]
    fn default_main_weapon_generates_exactly_eight_shots_per_second() {
        let mut world = SimWorld::new(1);
        world.spawn_ship(ShipSpec::default()).unwrap();
        for _ in 0..60 {
            world.step(FrameInput::default());
        }
        assert_eq!(world.shots_fired(), 8);
    }

    #[test]
    fn player_fire_button_stops_the_weapon_without_corrupting_fractional_cooldown() {
        let mut world = SimWorld::new(1);
        world.spawn_ship(ShipSpec::default()).unwrap();
        for _ in 0..30 {
            world.step(FrameInput {
                pilots: [PilotInput {
                    fire: false,
                    ..PilotInput::default()
                }; crate::MAX_SHIPS],
                paused: false,
            });
        }
        let stopped = world.result(false).live_projectiles;
        assert_eq!(stopped, 0);
        world.step(FrameInput::default());
        assert_eq!(world.result(false).live_projectiles, 0);
    }

    #[test]
    fn primary_fire_rate_upgrade_and_overdrive_both_change_shots_per_second() {
        let mut base = SimWorld::new(1);
        let mut upgraded = SimWorld::new(1);
        base.spawn_ship(ShipSpec {
            main_rate: 1,
            ..ShipSpec::default()
        })
        .unwrap();
        upgraded
            .spawn_ship(ShipSpec {
                main_rate: 120,
                ..ShipSpec::default()
            })
            .unwrap();
        for _ in 0..60 {
            base.step(FrameInput::default());
            upgraded.step(FrameInput::default());
        }
        assert_eq!(base.shots_fired(), 8);
        assert_eq!(upgraded.shots_fired(), 22);

        let mut overdriven = SimWorld::new(1);
        let ship = overdriven
            .spawn_ship(ShipSpec {
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        overdriven.ship_combat[ship.index()]
            .overdrive_mut()
            .charge(10_000);
        let mut activation = FrameInput::default();
        activation.pilots[0].fire = false;
        activation.pilots[0].overdrive = true;
        overdriven.step(activation);
        assert!(overdriven.ship_combat[ship.index()]
            .overdrive()
            .is_active(0));
        assert_eq!(overdriven.overdrive_charge(ship), Some(0.0));
        assert!(overdriven
            .fx_events()
            .iter()
            .any(|event| event.kind == crate::FxKind::Overdrive));
        let fire = FrameInput::default();
        for _ in 0..60 {
            overdriven.step(fire);
        }
        assert_eq!(overdriven.shots_fired(), 12);
    }

    #[test]
    fn elemental_reactions_flow_through_projectiles_actor_states_and_fx_events() {
        let mut world = SimWorld::new(1);
        let virus = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(90.0, 75.0),
                radius: 5.0,
                hit_points: 100.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(90.0, 75.0))
            })
            .unwrap();
        for element in [Element::Thermal, Element::Cryo] {
            world
                .spawn_projectile(ProjectileSpec {
                    position: Vec2::new(90.0, 75.0),
                    velocity: Vec2::ZERO,
                    radius: 1.0,
                    damage: 1.0,
                    element: Some(element),
                    hit_limit: None,
                    ..ProjectileSpec::default()
                })
                .unwrap();
        }
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        let target = world.virus(virus).unwrap();
        assert!(target.statuses.is_active(Element::Thermal, 1));
        assert!(target.statuses.is_active(Element::Cryo, 1));
        assert!(target.hit_points < 98.0);
        assert!(world
            .fx_events()
            .iter()
            .any(|event| event.kind == crate::FxKind::Reaction));
    }

    #[test]
    fn singularity_reaction_spreads_the_snapshot_only_within_its_true_radius() {
        let mut world = SimWorld::new(1);
        let source = world
            .spawn_virus(VirusSpec::normal(VirusId::Normal, Vec2::new(90.0, 75.0)))
            .unwrap();
        let nearby = world
            .spawn_virus(VirusSpec::normal(VirusId::Fast, Vec2::new(120.0, 75.0)))
            .unwrap();
        let distant = world
            .spawn_virus(VirusSpec::normal(VirusId::Fast, Vec2::new(300.0, 75.0)))
            .unwrap();
        for element in [Element::Thermal, Element::Gravity] {
            world
                .spawn_projectile(ProjectileSpec {
                    position: Vec2::new(90.0, 75.0),
                    velocity: Vec2::ZERO,
                    radius: 1.0,
                    damage: 1.0,
                    element: Some(element),
                    hit_limit: None,
                    ..ProjectileSpec::default()
                })
                .unwrap();
        }
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert!(world
            .virus(source)
            .unwrap()
            .statuses
            .is_active(Element::Thermal, 1));
        assert!(world
            .virus(nearby)
            .unwrap()
            .statuses
            .is_active(Element::Thermal, 1));
        assert!(!world
            .virus(distant)
            .unwrap()
            .statuses
            .is_active(Element::Thermal, 1));
    }

    #[test]
    fn volatile_meltdown_splashes_its_consumed_dot_damage_to_nearby_viruses() {
        let mut world = SimWorld::new(1);
        let source = world
            .spawn_virus(VirusSpec {
                hit_points: 1_000.0,
                ..VirusSpec::normal(VirusId::Spore, Vec2::new(90.0, 75.0))
            })
            .unwrap();
        let nearby = world
            .spawn_virus(VirusSpec {
                hit_points: 200.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(130.0, 75.0))
            })
            .unwrap();
        let distant = world
            .spawn_virus(VirusSpec {
                hit_points: 200.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(250.0, 75.0))
            })
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 75.0),
                velocity: Vec2::ZERO,
                radius: 1.0,
                damage: 1.0,
                element: Some(Element::Thermal),
                hit_limit: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        let nearby_health = world.virus(nearby).unwrap().hit_points;
        let distant_health = world.virus(distant).unwrap().hit_points;
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 75.0),
                velocity: Vec2::ZERO,
                radius: 1.0,
                damage: 1.0,
                element: Some(Element::Corrosive),
                hit_limit: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert!(world.virus(source).unwrap().hit_points < 999.0);
        assert!(world.virus(nearby).unwrap().hit_points < nearby_health);
        assert_eq!(world.virus(distant).unwrap().hit_points, distant_health);
    }

    #[test]
    fn radiant_overcharge_reaction_fills_the_ships_meter_and_emits_a_piercing_wave() {
        let mut world = SimWorld::new(1);
        let ship = world
            .spawn_ship(ShipSpec {
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let source = world
            .spawn_virus(VirusSpec::normal(VirusId::Normal, Vec2::new(90.0, 75.0)))
            .unwrap();
        let neighbor = world
            .spawn_virus(VirusSpec::normal(VirusId::Fast, Vec2::new(120.0, 75.0)))
            .unwrap();
        for element in [Element::Volt, Element::Radiant] {
            world
                .spawn_projectile(ProjectileSpec {
                    position: Vec2::new(90.0, 75.0),
                    velocity: Vec2::ZERO,
                    radius: 1.0,
                    damage: 1.0,
                    element: Some(element),
                    hit_limit: None,
                    ..ProjectileSpec::default()
                })
                .unwrap();
        }
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(world.overdrive_charge(ship), Some(0.06));
        assert!(world.virus(neighbor).unwrap().hit_points < 30.0);
        assert!(world.virus(source).unwrap().hit_points < 29.0);
    }

    #[test]
    fn boss_stagger_break_uses_the_fixed_three_point_five_second_window() {
        let mut world = SimWorld::new(1);
        let boss = world
            .spawn_virus(VirusSpec {
                kind: VirusId::Fast,
                rank: crate::EnemyRank::Boss,
                position: Vec2::new(90.0, 75.0),
                radius: 12.0,
                hit_points: 100.0,
                max_stagger: 10.0,
                ..VirusSpec::normal(VirusId::Fast, Vec2::new(90.0, 75.0))
            })
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 75.0),
                velocity: Vec2::ZERO,
                radius: 1.0,
                damage: 10.0,
                hit_limit: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(world.virus(boss).unwrap().break_ticks, 210);
        assert!(world
            .fx_events()
            .iter()
            .any(|event| event.kind == crate::FxKind::Stagger));
        world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(90.0, 75.0),
                velocity: Vec2::ZERO,
                radius: 1.0,
                damage: 10.0,
                hit_limit: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(world.virus(boss).unwrap().hit_points, 73.5);
        assert_eq!(world.virus(boss).unwrap().break_ticks, 209);
    }

    #[test]
    fn spore_ability_runs_for_regular_viruses_and_its_cloud_slow_is_visible_and_repeatable() {
        let mut world = SimWorld::with_fx(7, true);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(225.0, 230.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let spore = world
            .spawn_virus(VirusSpec::normal(VirusId::Spore, Vec2::new(225.0, 330.0)))
            .unwrap();
        world.step(FrameInput::default());
        assert_eq!(
            world.viruses.ability[spore.index()].phase,
            AbilityPhaseState::Telegraph
        );
        let mut saw_warning = world
            .fx_events()
            .iter()
            .any(|event| event.kind == crate::FxKind::VirusWarning);
        let mut saw_field = false;
        let mut saw_slowed = false;
        let idle = FrameInput {
            pilots: [PilotInput {
                fire: false,
                ..PilotInput::default()
            }; crate::MAX_SHIPS],
            paused: false,
        };
        for _ in 0..200 {
            world.step(idle);
            saw_warning |= world
                .fx_events()
                .iter()
                .any(|event| event.kind == crate::FxKind::VirusWarning);
            saw_field |= world
                .fx_events()
                .iter()
                .any(|event| event.kind == crate::FxKind::VirusAbility);
            saw_slowed |= world.ships.slow_ticks[ship.index()] > 0;
        }
        assert!(saw_warning);
        assert!(saw_field);
        assert!(world.enemy_orbs.slots.len() >= 3);
        assert!(saw_slowed);
        assert_ne!(
            world.viruses.ability[spore.index()].phase,
            AbilityPhaseState::Idle
        );
    }

    #[test]
    fn spore_cloud_blocks_plain_rounds_and_special_elements_burn_the_cloud() {
        let mut world = SimWorld::with_fx(17, true);
        let mut idle = FrameInput::default();
        idle.pilots[0].fire = false;
        world
            .spawn_ship(ShipSpec {
                position: Vec2::new(225.0, 230.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        world
            .spawn_virus(VirusSpec::normal(VirusId::Spore, Vec2::new(225.0, 330.0)))
            .unwrap();
        let target = world
            .spawn_virus(VirusSpec {
                hit_points: 200.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(225.0, 340.0))
            })
            .unwrap();
        for _ in 0..30 {
            world.step(idle);
        }
        assert_eq!(world.spore_clouds().count(), 3);

        let plain_id = world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(225.0, 330.0),
                velocity: Vec2::ZERO,
                lifespan: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.projectiles.step();
        assert!(world.first_spore_cloud_contact(plain_id.index()).is_some());
        world.resolve_projectile_hits();
        assert_eq!(world.result(false).live_projectiles, 0);
        assert_eq!(world.spore_clouds().count(), 3);

        let hit_points_before_burn = world.virus(target).unwrap().hit_points;
        let thermal_id = world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(225.0, 330.0),
                velocity: Vec2::ZERO,
                element: Some(Element::Thermal),
                lifespan: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.projectiles.step();
        assert!(world
            .first_spore_cloud_contact(thermal_id.index())
            .is_some());
        world.resolve_projectile_hits();
        assert_eq!(world.spore_clouds().count(), 3);
        let reduced_cloud = world.spore_clouds().next().unwrap();
        let reduced_radius = reduced_cloud.radius;
        assert!(reduced_radius < 135.0);
        assert!(world.virus(target).unwrap().hit_points < hit_points_before_burn);
        assert!(world
            .fx_events()
            .iter()
            .any(|event| event.kind == crate::FxKind::Destruction));

        for _ in 0..4 {
            world
                .spawn_projectile(ProjectileSpec {
                    position: reduced_cloud.position,
                    velocity: Vec2::ZERO,
                    element: Some(Element::Thermal),
                    lifespan: None,
                    ..ProjectileSpec::default()
                })
                .unwrap();
            world.projectiles.step();
            world.resolve_projectile_hits();
        }
        assert_eq!(world.spore_clouds().count(), 2);
    }

    #[test]
    fn spore_cloud_lifetime_expires_on_a_fixed_tick_boundary() {
        let mut world = SimWorld::with_fx(18, false);
        let mut idle = FrameInput::default();
        idle.pilots[0].fire = false;
        world
            .spawn_virus(VirusSpec::normal(VirusId::Spore, Vec2::new(225.0, 330.0)))
            .unwrap();
        for _ in 0..32 {
            world.step(idle);
        }
        assert_eq!(world.spore_clouds().count(), 3);
        for _ in 0..150 {
            world.step(idle);
        }
        assert!(world.spore_clouds().next().is_none());
    }

    #[test]
    fn fan_double_arc_fires_eight_telegraphed_projectiles_without_velocity_squaring() {
        let mut world = SimWorld::with_fx(8, true);
        world
            .spawn_ship(ShipSpec {
                position: Vec2::new(180.0, 780.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let fan = world
            .spawn_virus(VirusSpec::normal(VirusId::Fan, Vec2::new(180.0, 100.0)))
            .unwrap();
        let mut saw_warning = false;
        for _ in 0..62 {
            world.step(FrameInput::default());
            saw_warning |= world
                .fx_events()
                .iter()
                .any(|event| event.kind == crate::FxKind::VirusWarning);
        }
        assert_eq!(world.enemy_orbs.slots.len(), 4);
        let first_arc: [Vec2; 4] = std::array::from_fn(|i| {
            world.enemy_orbs.velocity[usize::from(world.enemy_orbs.slots.indices()[i])]
        });
        for _ in 0..45 {
            world.step(FrameInput::default());
        }
        assert_eq!(world.enemy_orbs.slots.len(), 8);
        for (i, &slot) in world.enemy_orbs.slots.indices().iter().enumerate() {
            let velocity = world.enemy_orbs.velocity[usize::from(slot)];
            assert!(velocity.length() <= 260.0);
            if i < 4 {
                assert_eq!(velocity, first_arc[i]);
            } else {
                assert!((velocity.x + first_arc[i - 4].x).abs() < 0.01);
                assert!((velocity.y - first_arc[i - 4].y).abs() < 0.01);
            }
        }
        assert_eq!(
            world.viruses.ability[fan.index()].phase,
            AbilityPhaseState::Active
        );
        assert!(saw_warning);
    }

    #[test]
    fn charger_locks_the_warned_heading_and_recovers_to_its_authored_speed() {
        let mut world = SimWorld::new(9);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(150.0, 360.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let charger = world
            .spawn_virus(VirusSpec {
                position: Vec2::new(150.0, 100.0),
                velocity: Vec2::new(10.0, 0.0),
                ..VirusSpec::normal(VirusId::Charger, Vec2::new(150.0, 100.0))
            })
            .unwrap();
        for _ in 0..44 {
            world.step(FrameInput::default());
        }
        let locked_velocity = world.viruses.velocity[charger.index()];
        assert!((locked_velocity.length() - 450.0).abs() < 0.01);
        let ship_position = world.ship(ship).unwrap().position;
        for _ in 0..5 {
            let mut input = FrameInput::default();
            input.pilots[0].movement = MoveIntent::Axis(Vec2::new(-1.0, 0.0));
            world.step(input);
        }
        assert_eq!(world.viruses.velocity[charger.index()], locked_velocity);
        let warned_direction = locked_velocity.normalized();
        assert!(warned_direction.y > 0.8);
        assert!(world.ship(ship).unwrap().position.x < ship_position.x);
    }

    #[test]
    fn charger_wall_stagger_applies_exactly_thirty_percent_bonus_damage() {
        let mut world = SimWorld::with_fx(43, false);
        world
            .spawn_ship(ShipSpec {
                position: Vec2::new(440.0, 350.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let charger = world
            .spawn_virus(VirusSpec::normal(VirusId::Charger, Vec2::new(420.0, 300.0)))
            .unwrap();
        for _ in 0..50 {
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        assert_eq!(
            world.viruses.ability[charger.index()].phase,
            AbilityPhaseState::Recovery
        );
        world
            .spawn_projectile(ProjectileSpec {
                position: world.virus(charger).unwrap().position,
                velocity: Vec2::ZERO,
                damage: 10.0,
                hit_limit: Some(1),
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert!((world.virus(charger).unwrap().hit_points - 17.0).abs() < 0.001);
    }

    #[test]
    fn frost_applies_chill_then_freezes_and_thermal_breaks_the_ice() {
        let mut world = SimWorld::with_fx(44, false);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(225.0, 360.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let frost = world
            .spawn_virus(VirusSpec::normal(VirusId::Frost, Vec2::new(225.0, 300.0)))
            .unwrap();
        let idle = FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        };
        for _ in 0..32 {
            world.step(idle);
        }
        assert!(world.ships.slow_ticks[ship.index()] > 0);
        assert_eq!(world.ships.frozen_ticks[ship.index()], 0);
        for _ in 0..66 {
            world.step(idle);
        }
        assert!((65..=66).contains(&world.ships.frozen_ticks[ship.index()]));
        world
            .spawn_projectile(ProjectileSpec {
                position: world.virus(frost).unwrap().position,
                velocity: Vec2::ZERO,
                damage: 1.0,
                hit_limit: Some(1),
                element: Some(Element::Thermal),
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(idle);
        assert_eq!(world.ships.frozen_ticks[ship.index()], 0);
        assert_eq!(world.ships.slow_ticks[ship.index()], 0);
    }

    #[test]
    fn berserk_warning_exposes_one_exact_twenty_five_percent_damage_window() {
        let mut world = SimWorld::with_fx(45, false);
        let berserk = world
            .spawn_virus(VirusSpec::normal(VirusId::Berserk, Vec2::new(225.0, 200.0)))
            .unwrap();
        world.viruses.hit_points[berserk.index()] = 15.0;
        let idle = FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        };
        for _ in 0..34 {
            world.step(idle);
        }
        assert!(world.viruses.ability[berserk.index()].vulnerable_until_tick > world.tick);
        world
            .spawn_projectile(ProjectileSpec {
                position: world.virus(berserk).unwrap().position,
                velocity: Vec2::ZERO,
                damage: 4.0,
                hit_limit: Some(1),
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(idle);
        assert!((world.virus(berserk).unwrap().hit_points - 10.0).abs() < 0.001);
    }

    #[test]
    fn a_strong_hit_shortens_the_slow_virus_gravity_field() {
        let mut world = SimWorld::with_fx(46, false);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(225.0, 280.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let slow = world
            .spawn_virus(VirusSpec::normal(VirusId::Slow, Vec2::new(225.0, 200.0)))
            .unwrap();
        let idle = FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        };
        for _ in 0..44 {
            world.step(idle);
        }
        assert_eq!(world.ships.slow_ticks[ship.index()], 180);
        world
            .spawn_projectile(ProjectileSpec {
                position: world.virus(slow).unwrap().position,
                velocity: Vec2::ZERO,
                damage: 18.0,
                hit_limit: Some(1),
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(idle);
        assert!(world.ships.slow_ticks[ship.index()] <= 18);
        assert_eq!(
            world.virus(slow).unwrap().ability_phase,
            AbilityPhaseState::Recovery
        );
    }

    #[test]
    fn ghost_warning_marks_the_teleport_landing_and_exposes_phase_state() {
        let mut world = SimWorld::with_fx(47, true);
        world
            .spawn_ship(ShipSpec {
                position: Vec2::new(220.0, 360.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let ghost = world
            .spawn_virus(VirusSpec::normal(VirusId::Ghost, Vec2::new(200.0, 340.0)))
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        let warning = world
            .fx_events()
            .iter()
            .find(|event| event.kind == crate::FxKind::VirusWarning)
            .unwrap();
        assert_eq!(warning.position, Vec2::new(220.0, 290.0));
        let view = world.virus(ghost).unwrap();
        assert_eq!(view.ability_phase, AbilityPhaseState::Telegraph);
        assert_eq!(view.ability_ticks_remaining, 18);
        assert_eq!(view.ability_target, Vec2::new(220.0, 360.0));
    }

    #[test]
    fn mid_death_implosion_pulls_nearby_viruses_into_an_aoe_cluster() {
        let mut world = SimWorld::with_fx(48, true);
        let mid = world
            .spawn_virus(VirusSpec::normal(VirusId::Mid, Vec2::new(225.0, 200.0)))
            .unwrap();
        let target = world
            .spawn_virus(VirusSpec::normal(VirusId::Normal, Vec2::new(275.0, 200.0)))
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: world.virus(mid).unwrap().position,
                velocity: Vec2::ZERO,
                damage: 100.0,
                hit_limit: Some(1),
                ..ProjectileSpec::default()
            })
            .unwrap();
        let idle = FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        };
        world.step(idle);
        assert!(world.virus(mid).is_none());
        for _ in 0..24 {
            world.step(idle);
        }
        assert!(world.virus(target).unwrap().velocity.x < 0.0);
        let before = world.virus(target).unwrap().position.x;
        world.step(idle);
        assert!(world.virus(target).unwrap().position.x < before);
    }

    #[test]
    fn reflector_has_a_repeatable_breakable_overheat_arc_and_boss_is_not_immune() {
        let mut world = SimWorld::new(10);
        let reflector = world
            .spawn_virus(VirusSpec {
                rank: crate::EnemyRank::Boss,
                position: Vec2::new(100.0, 100.0),
                radius: 30.0,
                hit_points: 100.0,
                ..VirusSpec::normal(VirusId::Reflector, Vec2::new(100.0, 100.0))
            })
            .unwrap();
        for _ in 0..6 {
            world
                .spawn_projectile(ProjectileSpec {
                    position: Vec2::new(100.0, 124.0),
                    velocity: Vec2::ZERO,
                    radius: 1.0,
                    damage: 5.0,
                    hit_limit: None,
                    ..ProjectileSpec::default()
                })
                .unwrap();
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        assert_eq!(
            world.viruses.ability[reflector.index()].vulnerable_until_tick,
            185
        );
        assert!(world
            .fx_events()
            .iter()
            .any(|event| event.kind == crate::FxKind::Vulnerability));
    }

    #[test]
    fn prism_guard_reflects_standard_bullets_and_leaves_radial_weapons_counterplay() {
        let mut world = SimWorld::with_fx(38, false);
        let prism = world
            .spawn_virus(VirusSpec {
                rank: EnemyRank::Boss,
                radius: 24.0,
                position: Vec2::new(120.0, 120.0),
                hit_points: 100.0,
                ..VirusSpec::normal(VirusId::Reflector, Vec2::new(120.0, 120.0))
            })
            .unwrap();
        let projectile = world
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(120.0, 140.0),
                velocity: Vec2::new(0.0, -180.0),
                radius: 1.0,
                damage: 8.0,
                hit_limit: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(world.virus(prism).unwrap().hit_points, 100.0);
        assert_eq!(world.enemy_orbs.slots.len(), 1);
        assert!(world.enemy_orbs.velocity[0].y > 0.0);
        assert!(world.projectiles.slots.id_at(projectile.index()).is_none());

        let before = world.virus(prism).unwrap().hit_points;
        world
            .spawn_projectile(ProjectileSpec {
                position: world.virus(prism).unwrap().position,
                velocity: Vec2::ZERO,
                radius: 1.0,
                damage: 8.0,
                hit_limit: None,
                element: Some(Element::Corrosive),
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert!(world.virus(prism).unwrap().hit_points < before);
    }

    #[test]
    fn phase_shield_uses_a_rotating_ninety_degree_gap_and_elemental_break_damage() {
        let mut guarded = SimWorld::with_fx(31, false);
        let core = guarded
            .spawn_virus(VirusSpec::normal(VirusId::Shield, Vec2::new(100.0, 100.0)))
            .unwrap();
        guarded
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(114.0, 100.0),
                velocity: Vec2::ZERO,
                damage: 10.0,
                hit_limit: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        guarded.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(guarded.virus(core).unwrap().shield, 17.5);
        assert_eq!(guarded.virus(core).unwrap().hit_points, 30.0);

        let mut weak_gap = SimWorld::with_fx(32, false);
        let core = weak_gap
            .spawn_virus(VirusSpec::normal(VirusId::Shield, Vec2::new(100.0, 100.0)))
            .unwrap();
        weak_gap
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(100.0, 114.0),
                velocity: Vec2::ZERO,
                damage: 10.0,
                hit_limit: None,
                element: Some(Element::Corrosive),
                ..ProjectileSpec::default()
            })
            .unwrap();
        weak_gap.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(weak_gap.virus(core).unwrap().shield, 0.0);
        assert!(weak_gap.virus(core).unwrap().hit_points < 30.0);
    }

    #[test]
    fn shield_weak_gap_rotates_and_incoming_shield_arcs_reduce_standard_damage() {
        let mut guarded = SimWorld::new(36);
        let core = guarded
            .spawn_virus(VirusSpec::normal(VirusId::Shield, Vec2::new(100.0, 100.0)))
            .unwrap();
        guarded
            .spawn_projectile(ProjectileSpec {
                position: Vec2::new(114.0, 100.0),
                velocity: Vec2::ZERO,
                damage: 10.0,
                hit_limit: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        guarded.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(guarded.virus(core).unwrap().shield, 17.5);
        assert_eq!(guarded.virus(core).unwrap().hit_points, 30.0);

        let mut gap = SimWorld::new(37);
        let core = gap
            .spawn_virus(VirusSpec::normal(VirusId::Shield, Vec2::new(100.0, 100.0)))
            .unwrap();
        gap.spawn_projectile(ProjectileSpec {
            position: Vec2::new(100.0, 114.0),
            velocity: Vec2::ZERO,
            damage: 10.0,
            hit_limit: None,
            ..ProjectileSpec::default()
        })
        .unwrap();
        gap.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(gap.virus(core).unwrap().shield, 0.0);
        gap.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        gap.spawn_projectile(ProjectileSpec {
            position: Vec2::new(86.0, 100.0),
            velocity: Vec2::ZERO,
            damage: 10.0,
            hit_limit: None,
            ..ProjectileSpec::default()
        })
        .unwrap();
        gap.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        assert!(gap.virus(core).unwrap().shield < 10.0);
    }

    #[test]
    fn ghost_is_untargetable_for_the_dash_and_becomes_vulnerable_on_rematerialization() {
        let mut world = SimWorld::with_fx(33, false);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(225.0, 350.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let ghost = world
            .spawn_virus(VirusSpec::normal(VirusId::Ghost, Vec2::new(225.0, 300.0)))
            .unwrap();
        let idle = FrameInput {
            pilots: [PilotInput {
                fire: false,
                ..PilotInput::default()
            }; crate::MAX_SHIPS],
            paused: false,
        };
        for _ in 0..19 {
            world.step(idle);
        }
        assert!(world.virus(ghost).unwrap().phased);
        let hit_points = world.virus(ghost).unwrap().hit_points;
        world
            .spawn_projectile(ProjectileSpec {
                position: world.virus(ghost).unwrap().position,
                velocity: Vec2::ZERO,
                hit_limit: None,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(idle);
        assert_eq!(world.virus(ghost).unwrap().hit_points, hit_points);
        for _ in 0..72 {
            world.step(idle);
        }
        assert!(!world.virus(ghost).unwrap().phased);
        assert!(world.virus(ghost).unwrap().position.x.is_finite());
        assert!(world.ship(ship).is_some());
    }

    #[test]
    fn moving_while_brittle_frozen_breaks_the_ice_before_the_full_timer() {
        let mut world = SimWorld::new(34);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(225.0, 380.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        world.ships.frozen_ticks[ship.index()] = 66;
        let before = world.ship(ship).unwrap().position;
        let mut wiggle = FrameInput::default();
        wiggle.pilots[0].movement = MoveIntent::Axis(Vec2::new(1.0, 0.0));
        for _ in 0..11 {
            world.step(wiggle);
        }
        assert_eq!(world.ships.frozen_ticks[ship.index()], 0);
        assert!(world.ship(ship).unwrap().position.x > before.x);
    }

    #[test]
    fn magnetic_pulse_never_closes_the_authored_ship_to_boss_safe_distance() {
        let mut world = SimWorld::with_fx(39, false);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(220.0, 380.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let magnet = world
            .spawn_virus(VirusSpec {
                rank: EnemyRank::Boss,
                position: Vec2::new(220.0, 200.0),
                radius: 40.0,
                ..VirusSpec::normal(VirusId::Magnet, Vec2::new(220.0, 200.0))
            })
            .unwrap();
        for _ in 0..50 {
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        let distance = world
            .ship(ship)
            .unwrap()
            .position
            .distance(world.virus(magnet).unwrap().position);
        assert!(distance >= 40.0 + 8.0 + 14.0 - 0.01);
        assert!(distance < 180.0);
    }

    #[test]
    fn track_uses_a_timed_projected_target_lead_for_its_aimed_shot() {
        let mut world = SimWorld::with_fx(40, false);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(50.0, 300.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let tracker = world
            .spawn_virus(VirusSpec::normal(VirusId::Track, Vec2::new(100.0, 230.0)))
            .unwrap();
        let mut input = FrameInput::default();
        input.pilots[0].movement = MoveIntent::Axis(Vec2::new(1.0, 0.0));
        for _ in 0..68 {
            world.step(input);
        }
        assert_eq!(world.enemy_orbs.slots.len(), 1);
        let velocity = world.enemy_orbs.velocity[0];
        assert!(velocity.x > 0.0);
        assert!(velocity.y > 0.0);
        assert!((180.0..=300.0).contains(&velocity.length()));
        let line_of_sight =
            world.ship(ship).unwrap().position - world.virus(tracker).unwrap().position;
        assert!(velocity.x * line_of_sight.y > velocity.y * line_of_sight.x);
        assert!(world.virus(tracker).is_some());
    }

    #[test]
    fn nanite_repair_heals_a_damaged_guard_and_acid_status_reduces_the_pulse() {
        let mut world = SimWorld::with_fx(41, false);
        let healer = world
            .spawn_virus(VirusSpec::normal(VirusId::Healer, Vec2::new(200.0, 160.0)))
            .unwrap();
        let guard = world
            .spawn_virus(VirusSpec {
                hit_points: 20.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(210.0, 160.0))
            })
            .unwrap();
        world.viruses.hit_points[guard.index()] = 10.0;
        for _ in 0..58 {
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        let first = world.virus(guard).unwrap().hit_points;
        assert!((first - 11.5).abs() < 0.001);

        let acid_target = world
            .spawn_virus(VirusSpec {
                hit_points: 20.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(260.0, 160.0))
            })
            .unwrap();
        world.viruses.hit_points[acid_target.index()] = 10.0;
        let corrosion_control = world
            .spawn_virus(VirusSpec {
                hit_points: 20.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(400.0, 160.0))
            })
            .unwrap();
        world.viruses.hit_points[corrosion_control.index()] = 10.0;
        world
            .spawn_projectile(ProjectileSpec {
                position: world.virus(acid_target).unwrap().position,
                velocity: Vec2::ZERO,
                damage: 0.01,
                hit_limit: Some(1),
                element: Some(Element::Corrosive),
                ..ProjectileSpec::default()
            })
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: world.virus(corrosion_control).unwrap().position,
                velocity: Vec2::ZERO,
                damage: 0.01,
                hit_limit: Some(1),
                element: Some(Element::Corrosive),
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
            paused: false,
        });
        let acid_start = world.virus(acid_target).unwrap().hit_points;
        let control_start = world.virus(corrosion_control).unwrap().hit_points;
        for _ in 0..15 {
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        let acid_heal = world.virus(acid_target).unwrap().hit_points - acid_start;
        let control_change = world.virus(corrosion_control).unwrap().hit_points - control_start;
        assert!(
            (acid_heal - control_change - 0.45).abs() < 0.001,
            "acid healing delta {acid_heal} versus corrosion-only delta {control_change}"
        );
        assert!(world.virus(healer).is_some());
    }

    #[test]
    fn overdrive_clears_nearby_enemy_orbs_and_captures_warning_circles() {
        let mut world = SimWorld::new(35);
        let ship = world
            .spawn_ship(ShipSpec {
                position: Vec2::new(220.0, 360.0),
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let explosive = world
            .spawn_virus(VirusSpec::normal(VirusId::Explode, Vec2::new(220.0, 350.0)))
            .unwrap();
        world
            .spawn_projectile(ProjectileSpec {
                position: world.virus(explosive).unwrap().position,
                velocity: Vec2::ZERO,
                damage: 40.0,
                ..ProjectileSpec::default()
            })
            .unwrap();
        world.step(FrameInput {
            pilots: [PilotInput {
                fire: false,
                ..PilotInput::default()
            }; crate::MAX_SHIPS],
            paused: false,
        });
        assert_eq!(world.death_spells.iter().flatten().count(), 1);
        world
            .spawn_enemy_orb(EnemyOrbSpec {
                position: Vec2::new(220.0, 350.0),
                velocity: Vec2::ZERO,
                ..EnemyOrbSpec::default()
            })
            .unwrap();
        world.ship_combat[ship.index()]
            .overdrive_mut()
            .charge(10_000);
        let mut activate = FrameInput::default();
        activate.pilots[0].fire = false;
        activate.pilots[0].overdrive = true;
        world.step(activate);
        assert_eq!(world.death_spells.iter().flatten().count(), 0);
        assert_eq!(world.enemy_orbs.slots.len(), 0);
        assert!(world.ship_combat[ship.index()]
            .overdrive()
            .is_active(world.tick() - 1));
        assert_eq!(world.overdrive_charge(ship), Some(0.2));
    }

    #[test]
    fn summoner_guard_cap_blocks_recursive_boss_summoning() {
        let mut world = SimWorld::with_fx(11, false);
        let summoner = world
            .spawn_virus(VirusSpec {
                rank: crate::EnemyRank::Boss,
                position: Vec2::new(200.0, 100.0),
                ..VirusSpec::normal(VirusId::Summoner, Vec2::new(200.0, 100.0))
            })
            .unwrap();
        for _ in 0..400 {
            world.step(FrameInput {
                pilots: [PilotInput::IDLE; crate::MAX_SHIPS],
                paused: false,
            });
        }
        assert!(world.virus(summoner).is_some());
        let summons = world
            .viruses
            .slots
            .indices()
            .iter()
            .filter(|slot| world.viruses.rank[usize::from(**slot)] == crate::EnemyRank::MiniBoss)
            .count();
        assert_eq!(summons, 2);
        assert_eq!(world.viruses.ability[summoner.index()].offspring_count, 2);
    }

    #[test]
    fn changing_any_future_affecting_resource_changes_the_replay_hash() {
        let mut no_shield = SimWorld::new(1);
        let mut shield = SimWorld::new(1);
        no_shield.spawn_ship(ShipSpec::default()).unwrap();
        shield
            .spawn_ship(ShipSpec {
                max_shield: 1.0,
                ..ShipSpec::default()
            })
            .unwrap();
        assert_ne!(no_shield.state_hash(), shield.state_hash());
    }

    #[test]
    fn one_generation_handle_stops_referring_to_a_recycled_virus() {
        let mut world = SimWorld::new(1);
        let old = world
            .spawn_virus(VirusSpec::normal(VirusId::Normal, Vec2::new(20.0, 20.0)))
            .unwrap();
        world.viruses.slots.remove(old);
        let new = world
            .spawn_virus(VirusSpec::normal(VirusId::Fast, Vec2::new(40.0, 40.0)))
            .unwrap();
        assert_eq!(old.index, new.index);
        assert_ne!(old.generation, new.generation);
        assert!(world.virus(old).is_none());
        assert_eq!(world.virus(new).unwrap().kind, VirusId::Fast);
    }
}
