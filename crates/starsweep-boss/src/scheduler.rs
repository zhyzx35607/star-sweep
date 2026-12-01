//! Fixed-capacity, deterministic scheduling for concurrent Boss abilities.

use starsweep_content::BossId;

pub const MAX_ACTIVE_BOSSES: usize = 4;
pub const MAX_SKILL_CANDIDATES: usize = MAX_ACTIVE_BOSSES * 2;
pub const MAX_ACTIVE_SKILLS: usize = 2;
pub const MAX_SYNERGY_TAGS: usize = 3;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct BossInstance {
    pub boss_id: BossId,
    pub instance_id: u32,
}

impl BossInstance {
    #[must_use]
    pub const fn new(boss_id: BossId, instance_id: u32) -> Self {
        Self {
            boss_id,
            instance_id,
        }
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum SkillClass {
    CinematicHeavy,
    Light,
}

impl SkillClass {
    const fn slot(self) -> usize {
        match self {
            Self::CinematicHeavy => 0,
            Self::Light => 1,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SkillCandidate {
    pub boss: BossInstance,
    pub class: SkillClass,
    pub active_ticks: u16,
    pub cooldown_ticks: u16,
}

impl SkillCandidate {
    #[must_use]
    pub const fn new(
        boss: BossInstance,
        class: SkillClass,
        active_ticks: u16,
        cooldown_ticks: u16,
    ) -> Self {
        Self {
            boss,
            class,
            active_ticks,
            cooldown_ticks,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SkillDecision {
    pub boss: BossInstance,
    pub class: SkillClass,
    pub started_at_tick: u64,
    pub expires_at_tick: u64,
    pub cooldown_ready_at_tick: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CancellationReason {
    Expired,
    BossDespawned,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SkillCancellation {
    pub boss: BossInstance,
    pub class: SkillClass,
    pub cancelled_at_tick: u64,
    pub reason: CancellationReason,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SynergyTag {
    GlacierFury,
    PulsarNova,
    PrismHunter,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SynergyEvent {
    pub tag: SynergyTag,
    pub first: BossInstance,
    pub second: BossInstance,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SkillTickOutput {
    pub scheduled: [Option<SkillDecision>; MAX_ACTIVE_SKILLS],
    pub cancelled: [Option<SkillCancellation>; MAX_ACTIVE_SKILLS],
    pub synergies: [Option<SynergyEvent>; MAX_SYNERGY_TAGS],
}

#[derive(Clone, Copy, Debug, Default)]
struct BossCooldowns {
    boss: Option<BossInstance>,
    ready_at: [u64; MAX_ACTIVE_SKILLS],
}

/// Schedules at most one heavy and one light ability without allocating.
#[derive(Clone, Debug, Default)]
pub struct BossSkillScheduler {
    cooldowns: [BossCooldowns; MAX_ACTIVE_BOSSES],
    running: [Option<SkillDecision>; MAX_ACTIVE_SKILLS],
}

impl BossSkillScheduler {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            cooldowns: [BossCooldowns {
                boss: None,
                ready_at: [0; MAX_ACTIVE_SKILLS],
            }; MAX_ACTIVE_BOSSES],
            running: [None; MAX_ACTIVE_SKILLS],
        }
    }

    /// Advances the scheduler for one monotonic tick.
    ///
    /// Running abilities occupy their class slot on the half-open interval
    /// `[started_at_tick, expires_at_tick)`. Cooldowns begin when an ability is
    /// scheduled. Inputs may be in any order; Boss ID and instance ID decide
    /// conflicts. Duplicate active Boss instances are ignored after their
    /// first occurrence.
    pub fn tick(
        &mut self,
        tick: u64,
        active_bosses: &[Option<BossInstance>; MAX_ACTIVE_BOSSES],
        candidates: &[Option<SkillCandidate>; MAX_SKILL_CANDIDATES],
    ) -> SkillTickOutput {
        let (active, active_count) = sorted_active_bosses(active_bosses);
        let mut output = SkillTickOutput::default();

        self.cancel_finished(tick, &active, active_count, &mut output);
        self.reconcile_cooldowns(&active, active_count);
        output.synergies = synergy_events(&active, active_count);
        self.schedule_candidates(tick, &active, active_count, candidates, &mut output);

        output
    }

    #[must_use]
    pub fn active_skill(&self, class: SkillClass) -> Option<SkillDecision> {
        self.running[class.slot()]
    }

    /// Cancels both concurrently running skills owned by one exact Boss
    /// instance while preserving the already-earned cooldown deadlines.
    pub fn cancel_boss(&mut self, boss: BossInstance) -> bool {
        let mut cancelled = false;
        for running in &mut self.running {
            if running.is_some_and(|decision| decision.boss == boss) {
                *running = None;
                cancelled = true;
            }
        }
        cancelled
    }

    /// Writes all scheduler state, including dormant per-Boss cooldowns, in
    /// fixed slot order for deterministic replay hashing.
    pub fn write_state(&self, mut write: impl FnMut(u64)) {
        for cooldowns in self.cooldowns {
            if let Some(boss) = cooldowns.boss {
                write(1);
                write(u64::from(boss.boss_id as u8));
                write(u64::from(boss.instance_id));
            } else {
                write(0);
                write(0);
                write(0);
            }
            for ready_at in cooldowns.ready_at {
                write(ready_at);
            }
        }
        for decision in self.running {
            if let Some(decision) = decision {
                write(1);
                write(u64::from(decision.boss.boss_id as u8));
                write(u64::from(decision.boss.instance_id));
                write(u64::from(decision.class as u8));
                write(decision.started_at_tick);
                write(decision.expires_at_tick);
                write(decision.cooldown_ready_at_tick);
            } else {
                write(0);
                for _ in 0..6 {
                    write(0);
                }
            }
        }
    }

    fn cancel_finished(
        &mut self,
        tick: u64,
        active: &[Option<BossInstance>; MAX_ACTIVE_BOSSES],
        active_count: usize,
        output: &mut SkillTickOutput,
    ) {
        for slot in 0..MAX_ACTIVE_SKILLS {
            let Some(decision) = self.running[slot] else {
                continue;
            };

            let reason = if !contains_boss(active, active_count, decision.boss) {
                Some(CancellationReason::BossDespawned)
            } else if tick >= decision.expires_at_tick {
                Some(CancellationReason::Expired)
            } else {
                None
            };

            if let Some(reason) = reason {
                output.cancelled[slot] = Some(SkillCancellation {
                    boss: decision.boss,
                    class: decision.class,
                    cancelled_at_tick: tick,
                    reason,
                });
                self.running[slot] = None;
            }
        }
    }

    fn reconcile_cooldowns(
        &mut self,
        active: &[Option<BossInstance>; MAX_ACTIVE_BOSSES],
        active_count: usize,
    ) {
        for cooldowns in &mut self.cooldowns {
            if cooldowns
                .boss
                .is_some_and(|boss| !contains_boss(active, active_count, boss))
            {
                *cooldowns = BossCooldowns::default();
            }
        }

        for boss in active[..active_count].iter().flatten().copied() {
            if self
                .cooldowns
                .iter()
                .any(|cooldowns| cooldowns.boss == Some(boss))
            {
                continue;
            }

            if let Some(slot) = self.cooldowns.iter_mut().find(|slot| slot.boss.is_none()) {
                slot.boss = Some(boss);
            }
        }
    }

    fn schedule_candidates(
        &mut self,
        tick: u64,
        active: &[Option<BossInstance>; MAX_ACTIVE_BOSSES],
        active_count: usize,
        candidates: &[Option<SkillCandidate>; MAX_SKILL_CANDIDATES],
        output: &mut SkillTickOutput,
    ) {
        let (sorted, candidate_count) = sorted_candidates(candidates);

        for candidate in sorted[..candidate_count].iter().flatten().copied() {
            let slot = candidate.class.slot();
            if candidate.active_ticks == 0
                || self.running[slot].is_some()
                || !contains_boss(active, active_count, candidate.boss)
            {
                continue;
            }

            let Some(cooldowns) = self
                .cooldowns
                .iter_mut()
                .find(|cooldowns| cooldowns.boss == Some(candidate.boss))
            else {
                continue;
            };

            if tick < cooldowns.ready_at[slot] {
                continue;
            }

            let expires_at_tick = tick.saturating_add(u64::from(candidate.active_ticks));
            let cooldown_ready_at_tick = tick.saturating_add(u64::from(candidate.cooldown_ticks));
            let decision = SkillDecision {
                boss: candidate.boss,
                class: candidate.class,
                started_at_tick: tick,
                expires_at_tick,
                cooldown_ready_at_tick,
            };

            cooldowns.ready_at[slot] = cooldown_ready_at_tick;
            self.running[slot] = Some(decision);
            output.scheduled[slot] = Some(decision);
        }
    }
}

fn sorted_active_bosses(
    bosses: &[Option<BossInstance>; MAX_ACTIVE_BOSSES],
) -> ([Option<BossInstance>; MAX_ACTIVE_BOSSES], usize) {
    let mut sorted = [None; MAX_ACTIVE_BOSSES];
    let mut count = 0;

    for boss in bosses.iter().flatten().copied() {
        if sorted[..count].contains(&Some(boss)) {
            continue;
        }

        let mut index = count;
        while index > 0 && sorted[index - 1].is_some_and(|previous| previous > boss) {
            sorted[index] = sorted[index - 1];
            index -= 1;
        }
        sorted[index] = Some(boss);
        count += 1;
    }

    (sorted, count)
}

fn sorted_candidates(
    candidates: &[Option<SkillCandidate>; MAX_SKILL_CANDIDATES],
) -> ([Option<SkillCandidate>; MAX_SKILL_CANDIDATES], usize) {
    let mut sorted = [None; MAX_SKILL_CANDIDATES];
    let mut count = 0;

    for candidate in candidates.iter().flatten().copied() {
        let mut index = count;
        while index > 0
            && candidate_sort_key(candidate) < candidate_sort_key(sorted[index - 1].unwrap())
        {
            sorted[index] = sorted[index - 1];
            index -= 1;
        }
        sorted[index] = Some(candidate);
        count += 1;
    }

    (sorted, count)
}

fn candidate_sort_key(candidate: SkillCandidate) -> (BossId, u32, SkillClass, u16, u16) {
    (
        candidate.boss.boss_id,
        candidate.boss.instance_id,
        candidate.class,
        candidate.active_ticks,
        candidate.cooldown_ticks,
    )
}

fn contains_boss(
    bosses: &[Option<BossInstance>; MAX_ACTIVE_BOSSES],
    count: usize,
    target: BossInstance,
) -> bool {
    bosses[..count].contains(&Some(target))
}

fn synergy_events(
    active: &[Option<BossInstance>; MAX_ACTIVE_BOSSES],
    active_count: usize,
) -> [Option<SynergyEvent>; MAX_SYNERGY_TAGS] {
    [
        synergy_event(
            active,
            active_count,
            SynergyTag::GlacierFury,
            BossId::Glacier13,
            BossId::Fury08,
        ),
        synergy_event(
            active,
            active_count,
            SynergyTag::PulsarNova,
            BossId::Pulsar11,
            BossId::Nova09,
        ),
        synergy_event(
            active,
            active_count,
            SynergyTag::PrismHunter,
            BossId::Prism12,
            BossId::Hunter14,
        ),
    ]
}

fn synergy_event(
    active: &[Option<BossInstance>; MAX_ACTIVE_BOSSES],
    active_count: usize,
    tag: SynergyTag,
    first_id: BossId,
    second_id: BossId,
) -> Option<SynergyEvent> {
    let first = first_instance(active, active_count, first_id)?;
    let second = first_instance(active, active_count, second_id)?;
    Some(SynergyEvent { tag, first, second })
}

fn first_instance(
    active: &[Option<BossInstance>; MAX_ACTIVE_BOSSES],
    active_count: usize,
    boss_id: BossId,
) -> Option<BossInstance> {
    active[..active_count]
        .iter()
        .flatten()
        .copied()
        .find(|boss| boss.boss_id == boss_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boss(boss_id: BossId, instance_id: u32) -> BossInstance {
        BossInstance::new(boss_id, instance_id)
    }

    fn active_bosses(bosses: &[BossInstance]) -> [Option<BossInstance>; MAX_ACTIVE_BOSSES] {
        let mut active = [None; MAX_ACTIVE_BOSSES];
        for (slot, boss) in active.iter_mut().zip(bosses.iter().copied()) {
            *slot = Some(boss);
        }
        active
    }

    fn candidates(skills: &[SkillCandidate]) -> [Option<SkillCandidate>; MAX_SKILL_CANDIDATES] {
        let mut candidates = [None; MAX_SKILL_CANDIDATES];
        for (slot, skill) in candidates.iter_mut().zip(skills.iter().copied()) {
            *slot = Some(skill);
        }
        candidates
    }

    fn candidate(boss: BossInstance, class: SkillClass) -> SkillCandidate {
        SkillCandidate::new(boss, class, 5, 10)
    }

    fn scheduled_count(output: &SkillTickOutput) -> usize {
        output.scheduled.iter().flatten().count()
    }

    #[test]
    fn starts_a_skill_and_expires_at_the_half_open_boundary() {
        let owner = boss(BossId::Apex01, 1);
        let mut scheduler = BossSkillScheduler::new();
        let output = scheduler.tick(
            20,
            &active_bosses(&[owner]),
            &candidates(&[SkillCandidate::new(owner, SkillClass::Light, 3, 8)]),
        );

        let decision = output.scheduled[SkillClass::Light.slot()].unwrap();
        assert_eq!(decision.started_at_tick, 20);
        assert_eq!(decision.expires_at_tick, 23);
        assert_eq!(decision.cooldown_ready_at_tick, 28);

        let during = scheduler.tick(22, &active_bosses(&[owner]), &candidates(&[]));
        assert_eq!(during.cancelled, [None; MAX_ACTIVE_SKILLS]);
        assert!(scheduler.active_skill(SkillClass::Light).is_some());

        let after = scheduler.tick(23, &active_bosses(&[owner]), &candidates(&[]));
        assert_eq!(
            after.cancelled[SkillClass::Light.slot()].unwrap().reason,
            CancellationReason::Expired
        );
        assert!(scheduler.active_skill(SkillClass::Light).is_none());
    }

    #[test]
    fn heavy_and_light_slots_can_run_concurrently() {
        let heavy_boss = boss(BossId::Apex01, 1);
        let light_boss = boss(BossId::Titan02, 2);
        let mut scheduler = BossSkillScheduler::new();
        let output = scheduler.tick(
            1,
            &active_bosses(&[heavy_boss, light_boss]),
            &candidates(&[
                candidate(light_boss, SkillClass::Light),
                candidate(heavy_boss, SkillClass::CinematicHeavy),
            ]),
        );

        assert_eq!(scheduled_count(&output), 2);
        assert_eq!(
            output.scheduled[SkillClass::CinematicHeavy.slot()]
                .unwrap()
                .boss,
            heavy_boss
        );
        assert_eq!(
            output.scheduled[SkillClass::Light.slot()].unwrap().boss,
            light_boss
        );
    }

    #[test]
    fn heavy_conflicts_are_won_by_boss_id() {
        let later = boss(BossId::Glacier13, 1);
        let earlier = boss(BossId::Fury08, 9);
        let mut scheduler = BossSkillScheduler::new();
        let output = scheduler.tick(
            0,
            &active_bosses(&[later, earlier]),
            &candidates(&[
                candidate(later, SkillClass::CinematicHeavy),
                candidate(earlier, SkillClass::CinematicHeavy),
            ]),
        );

        assert_eq!(
            output.scheduled[SkillClass::CinematicHeavy.slot()]
                .unwrap()
                .boss,
            earlier
        );
    }

    #[test]
    fn same_boss_id_conflicts_are_won_by_instance_id() {
        let later_instance = boss(BossId::Nova09, 12);
        let earlier_instance = boss(BossId::Nova09, 2);
        let mut scheduler = BossSkillScheduler::new();
        let output = scheduler.tick(
            0,
            &active_bosses(&[later_instance, earlier_instance]),
            &candidates(&[
                candidate(later_instance, SkillClass::Light),
                candidate(earlier_instance, SkillClass::Light),
            ]),
        );

        assert_eq!(
            output.scheduled[SkillClass::Light.slot()].unwrap().boss,
            earlier_instance
        );
    }

    #[test]
    fn simultaneous_demands_are_independent_of_candidate_order() {
        let first_heavy = boss(BossId::Fury08, 2);
        let second_heavy = boss(BossId::Glacier13, 1);
        let first_light = boss(BossId::Apex01, 3);
        let second_light = boss(BossId::Titan02, 4);
        let active = active_bosses(&[second_heavy, first_light, first_heavy, second_light]);
        let first_order = candidates(&[
            candidate(second_heavy, SkillClass::CinematicHeavy),
            candidate(first_light, SkillClass::Light),
            candidate(first_heavy, SkillClass::CinematicHeavy),
            candidate(second_light, SkillClass::Light),
        ]);
        let second_order = candidates(&[
            candidate(second_light, SkillClass::Light),
            candidate(first_heavy, SkillClass::CinematicHeavy),
            candidate(first_light, SkillClass::Light),
            candidate(second_heavy, SkillClass::CinematicHeavy),
        ]);
        let mut first_scheduler = BossSkillScheduler::new();
        let mut second_scheduler = BossSkillScheduler::new();

        let first = first_scheduler.tick(7, &active, &first_order);
        let second = second_scheduler.tick(7, &active, &second_order);

        assert_eq!(first.scheduled, second.scheduled);
        assert_eq!(
            first.scheduled[SkillClass::CinematicHeavy.slot()]
                .unwrap()
                .boss,
            first_heavy
        );
        assert_eq!(
            first.scheduled[SkillClass::Light.slot()].unwrap().boss,
            first_light
        );
    }

    #[test]
    fn duplicate_demands_use_a_stable_fallback_order() {
        let owner = boss(BossId::Apex01, 1);
        let short = SkillCandidate::new(owner, SkillClass::Light, 2, 3);
        let long = SkillCandidate::new(owner, SkillClass::Light, 4, 1);
        let mut scheduler = BossSkillScheduler::new();
        let output = scheduler.tick(5, &active_bosses(&[owner]), &candidates(&[long, short]));

        assert_eq!(
            output.scheduled[SkillClass::Light.slot()]
                .unwrap()
                .expires_at_tick,
            7
        );
    }

    #[test]
    fn expiry_releases_the_global_slot_on_its_boundary() {
        let first = boss(BossId::Apex01, 1);
        let second = boss(BossId::Titan02, 2);
        let mut scheduler = BossSkillScheduler::new();
        scheduler.tick(
            10,
            &active_bosses(&[first, second]),
            &candidates(&[SkillCandidate::new(first, SkillClass::CinematicHeavy, 2, 0)]),
        );

        let output = scheduler.tick(
            12,
            &active_bosses(&[first, second]),
            &candidates(&[candidate(second, SkillClass::CinematicHeavy)]),
        );

        assert_eq!(
            output.cancelled[SkillClass::CinematicHeavy.slot()]
                .unwrap()
                .reason,
            CancellationReason::Expired
        );
        assert_eq!(
            output.scheduled[SkillClass::CinematicHeavy.slot()]
                .unwrap()
                .boss,
            second
        );
    }

    #[test]
    fn explicit_boss_stagger_cancels_both_skills_but_preserves_cooldown() {
        let owner = boss(BossId::Apex01, 19);
        let mut scheduler = BossSkillScheduler::new();
        let first = scheduler.tick(
            100,
            &active_bosses(&[owner]),
            &candidates(&[
                SkillCandidate::new(owner, SkillClass::CinematicHeavy, 100, 180),
                SkillCandidate::new(owner, SkillClass::Light, 80, 120),
            ]),
        );
        assert_eq!(scheduled_count(&first), 2);
        assert!(scheduler.cancel_boss(owner));
        assert!(scheduler.active_skill(SkillClass::CinematicHeavy).is_none());
        assert!(scheduler.active_skill(SkillClass::Light).is_none());

        let blocked = scheduler.tick(
            101,
            &active_bosses(&[owner]),
            &candidates(&[candidate(owner, SkillClass::CinematicHeavy)]),
        );
        assert_eq!(scheduled_count(&blocked), 0);
        let ready = scheduler.tick(
            280,
            &active_bosses(&[owner]),
            &candidates(&[candidate(owner, SkillClass::CinematicHeavy)]),
        );
        assert_eq!(scheduled_count(&ready), 1);
    }

    #[test]
    fn despawn_cancels_a_running_skill_and_releases_its_slot() {
        let departed = boss(BossId::Apex01, 1);
        let arrived = boss(BossId::Titan02, 2);
        let mut scheduler = BossSkillScheduler::new();
        scheduler.tick(
            0,
            &active_bosses(&[departed]),
            &candidates(&[candidate(departed, SkillClass::Light)]),
        );

        let output = scheduler.tick(
            1,
            &active_bosses(&[arrived]),
            &candidates(&[candidate(arrived, SkillClass::Light)]),
        );

        assert_eq!(
            output.cancelled[SkillClass::Light.slot()].unwrap().reason,
            CancellationReason::BossDespawned
        );
        assert_eq!(
            output.scheduled[SkillClass::Light.slot()].unwrap().boss,
            arrived
        );
    }

    #[test]
    fn despawn_clears_cooldown_for_a_new_boss_instance() {
        let old_instance = boss(BossId::Pulsar11, 5);
        let new_instance = boss(BossId::Pulsar11, 6);
        let mut scheduler = BossSkillScheduler::new();
        scheduler.tick(
            3,
            &active_bosses(&[old_instance]),
            &candidates(&[SkillCandidate::new(old_instance, SkillClass::Light, 1, 50)]),
        );

        let output = scheduler.tick(
            4,
            &active_bosses(&[new_instance]),
            &candidates(&[candidate(new_instance, SkillClass::Light)]),
        );

        assert_eq!(scheduled_count(&output), 1);
        assert_eq!(
            output.scheduled[SkillClass::Light.slot()].unwrap().boss,
            new_instance
        );
    }

    #[test]
    fn cooldown_blocks_reuse_until_its_tick() {
        let owner = boss(BossId::Apex01, 1);
        let mut scheduler = BossSkillScheduler::new();
        scheduler.tick(
            10,
            &active_bosses(&[owner]),
            &candidates(&[SkillCandidate::new(owner, SkillClass::Light, 1, 5)]),
        );

        let blocked = scheduler.tick(
            11,
            &active_bosses(&[owner]),
            &candidates(&[candidate(owner, SkillClass::Light)]),
        );
        assert_eq!(scheduled_count(&blocked), 0);

        let ready = scheduler.tick(
            15,
            &active_bosses(&[owner]),
            &candidates(&[candidate(owner, SkillClass::Light)]),
        );
        assert_eq!(scheduled_count(&ready), 1);
    }

    #[test]
    fn candidates_for_inactive_bosses_are_ignored() {
        let inactive = boss(BossId::Apex01, 1);
        let mut scheduler = BossSkillScheduler::new();
        let output = scheduler.tick(
            0,
            &active_bosses(&[]),
            &candidates(&[candidate(inactive, SkillClass::CinematicHeavy)]),
        );

        assert_eq!(scheduled_count(&output), 0);
        assert!(scheduler.active_skill(SkillClass::CinematicHeavy).is_none());
    }

    #[test]
    fn four_active_bosses_still_obey_both_global_gates() {
        let bosses = [
            boss(BossId::Apex01, 1),
            boss(BossId::Titan02, 2),
            boss(BossId::Fury08, 3),
            boss(BossId::Nova09, 4),
        ];
        let demands = [
            candidate(bosses[0], SkillClass::CinematicHeavy),
            candidate(bosses[1], SkillClass::CinematicHeavy),
            candidate(bosses[2], SkillClass::Light),
            candidate(bosses[3], SkillClass::Light),
        ];
        let mut scheduler = BossSkillScheduler::new();
        let output = scheduler.tick(1, &active_bosses(&bosses), &candidates(&demands));

        assert_eq!(scheduled_count(&output), MAX_ACTIVE_SKILLS);
        assert_eq!(
            output.scheduled[SkillClass::CinematicHeavy.slot()]
                .unwrap()
                .boss,
            bosses[0]
        );
        assert_eq!(
            output.scheduled[SkillClass::Light.slot()].unwrap().boss,
            bosses[2]
        );
    }

    #[test]
    fn glacier_fury_synergy_emits_data_without_scheduling_an_attack() {
        let glacier = boss(BossId::Glacier13, 1);
        let fury = boss(BossId::Fury08, 2);
        let mut scheduler = BossSkillScheduler::new();
        let output = scheduler.tick(0, &active_bosses(&[glacier, fury]), &candidates(&[]));

        assert_eq!(scheduled_count(&output), 0);
        assert_eq!(
            output.synergies[0],
            Some(SynergyEvent {
                tag: SynergyTag::GlacierFury,
                first: glacier,
                second: fury,
            })
        );
    }

    #[test]
    fn pulsar_nova_synergy_emits_deterministic_data_only() {
        let nova = boss(BossId::Nova09, 9);
        let pulsar = boss(BossId::Pulsar11, 11);
        let mut scheduler = BossSkillScheduler::new();
        let output = scheduler.tick(0, &active_bosses(&[nova, pulsar]), &candidates(&[]));

        assert_eq!(scheduled_count(&output), 0);
        assert_eq!(
            output.synergies[1],
            Some(SynergyEvent {
                tag: SynergyTag::PulsarNova,
                first: pulsar,
                second: nova,
            })
        );
    }

    #[test]
    fn prism_hunter_synergy_emits_deterministic_data_only() {
        let hunter = boss(BossId::Hunter14, 14);
        let prism = boss(BossId::Prism12, 12);
        let mut scheduler = BossSkillScheduler::new();
        let output = scheduler.tick(0, &active_bosses(&[hunter, prism]), &candidates(&[]));

        assert_eq!(scheduled_count(&output), 0);
        assert_eq!(
            output.synergies[2],
            Some(SynergyEvent {
                tag: SynergyTag::PrismHunter,
                first: prism,
                second: hunter,
            })
        );
    }

    #[test]
    fn synergy_pair_selection_uses_the_lowest_instance_ids() {
        let glacier_low = boss(BossId::Glacier13, 1);
        let glacier_high = boss(BossId::Glacier13, 8);
        let fury_low = boss(BossId::Fury08, 2);
        let fury_high = boss(BossId::Fury08, 9);
        let mut scheduler = BossSkillScheduler::new();
        let output = scheduler.tick(
            0,
            &active_bosses(&[glacier_high, fury_high, glacier_low, fury_low]),
            &candidates(&[]),
        );

        assert_eq!(
            output.synergies[0],
            Some(SynergyEvent {
                tag: SynergyTag::GlacierFury,
                first: glacier_low,
                second: fury_low,
            })
        );
    }

    #[test]
    fn synergy_disappears_when_either_boss_despawns() {
        let glacier = boss(BossId::Glacier13, 1);
        let fury = boss(BossId::Fury08, 2);
        let mut scheduler = BossSkillScheduler::new();
        assert!(scheduler
            .tick(0, &active_bosses(&[glacier, fury]), &candidates(&[]))
            .synergies[0]
            .is_some());

        let output = scheduler.tick(1, &active_bosses(&[glacier]), &candidates(&[]));
        assert!(output.synergies[0].is_none());
    }
}
