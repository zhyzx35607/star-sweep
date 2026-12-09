use crate::boss_attacks::BossAttacks;
use crate::hash::StateHasher;
use crate::{EntityId, MAX_VIRUSES};
use starsweep_boss::scheduler::{BossInstance, MAX_ACTIVE_BOSSES};
use starsweep_boss::{BossPhase, BossRuntime, BossSkillScheduler, PartEffect, PartMount};
use starsweep_combat::Element;
use starsweep_content::BossId;
use starsweep_math::Vec2;

const MAX_BOSS_PARTS: usize = 4;
const BOSS_DASH_TICKS: u64 = 18;
const BOSS_DASH_RECOVERY_TICKS: u64 = 12;

#[derive(Clone, Copy, Debug)]
struct BossDashState {
    owner: EntityId,
    restore_velocity: Vec2,
    direction: Vec2,
    speed: f32,
    remaining: u8,
    next_at: u64,
    active_until: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BossPartView {
    pub id: u8,
    pub hit_points: f32,
    pub max_hit_points: f32,
    pub weakness: Option<Element>,
    pub effect: PartEffect,
    pub mount: PartMount,
    pub position: Vec2,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BossHud {
    pub owner: EntityId,
    pub boss: BossId,
    pub phase: BossPhase,
    pub phase_hint: Option<&'static str>,
    pub damage_multiplier: f32,
    pub part_count: u8,
    pub parts: [Option<BossPartView>; MAX_BOSS_PARTS],
}

#[derive(Clone)]
pub(crate) struct BossEncounters {
    runtimes: Box<[Option<BossRuntime>]>,
    owners: Box<[Option<EntityId>; MAX_VIRUSES]>,
    active: [Option<BossInstance>; MAX_ACTIVE_BOSSES],
    scheduler: BossSkillScheduler,
    attacks: BossAttacks,
    ability_invulnerable_until: Box<[u64; MAX_VIRUSES]>,
    finisher_owner: Box<[Option<u8>; MAX_VIRUSES]>,
    dashes: Box<[Option<BossDashState>; MAX_VIRUSES]>,
}

impl BossEncounters {
    pub(crate) fn new() -> Self {
        Self {
            runtimes: (0..MAX_VIRUSES)
                .map(|_| None)
                .collect::<Vec<_>>()
                .into_boxed_slice(),
            owners: Box::new([None; MAX_VIRUSES]),
            active: [None; MAX_ACTIVE_BOSSES],
            scheduler: BossSkillScheduler::new(),
            attacks: BossAttacks::new(),
            ability_invulnerable_until: Box::new([0; MAX_VIRUSES]),
            finisher_owner: Box::new([None; MAX_VIRUSES]),
            dashes: Box::new([None; MAX_VIRUSES]),
        }
    }

    pub(crate) fn register(&mut self, owner: EntityId, boss: BossId) -> bool {
        let index = owner.index();
        let Some((runtime_slot, owner_slot)) = self.runtimes.get(index).zip(self.owners.get(index))
        else {
            return false;
        };
        if runtime_slot.is_some()
            || owner_slot.is_some()
            || self.active_boss_count() >= MAX_ACTIVE_BOSSES
        {
            return false;
        }
        let Some(runtime) = BossRuntime::new(boss) else {
            return false;
        };

        self.runtimes[index] = Some(runtime);
        self.owners[index] = Some(owner);
        let instance_id = (u32::from(owner.generation) << 16) | u32::from(owner.index);
        let instance = BossInstance::new(boss, instance_id);
        let count = self.active.iter().flatten().count();
        let mut insert_at = count;
        while insert_at > 0
            && boss_instance_key(self.active[insert_at - 1].unwrap()) > boss_instance_key(instance)
        {
            self.active[insert_at] = self.active[insert_at - 1];
            insert_at -= 1;
        }
        self.active[insert_at] = Some(instance);
        true
    }

    pub(crate) fn has_index(&self, index: usize) -> bool {
        self.runtimes.get(index).is_some_and(Option::is_some)
            && self.owners.get(index).is_some_and(Option::is_some)
    }

    pub(crate) fn runtime(&self, index: usize) -> Option<&BossRuntime> {
        self.runtimes.get(index)?.as_ref()
    }

    pub(crate) fn runtime_mut(&mut self, index: usize) -> Option<&mut BossRuntime> {
        self.runtimes.get_mut(index)?.as_mut()
    }

    pub(crate) fn owner(&self, index: usize) -> Option<EntityId> {
        let owner = self.owners.get(index).copied().flatten()?;
        self.runtimes.get(index)?.as_ref()?;
        Some(owner)
    }

    pub(crate) fn active_owners(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.active.iter().flatten().map(|instance| EntityId {
            index: instance.instance_id as u16,
            generation: (instance.instance_id >> 16) as u16,
        })
    }

    pub(crate) fn retire(&mut self, owner: EntityId) {
        let index = owner.index();
        if self.owners.get(index).copied().flatten() != Some(owner) {
            return;
        }

        self.runtimes[index] = None;
        self.owners[index] = None;
        self.ability_invulnerable_until[index] = 0;
        self.finisher_owner[index] = None;
        self.dashes[index] = None;
        self.attacks.cancel(owner);
        let instance_id = (u32::from(owner.generation) << 16) | u32::from(owner.index);
        let boss = self
            .active
            .iter()
            .flatten()
            .copied()
            .find(|instance| instance.instance_id == instance_id);
        if let Some(boss) = boss {
            let mut cursor = self
                .active
                .iter()
                .position(|entry| *entry == Some(boss))
                .unwrap();
            while cursor + 1 < self.active.len() && self.active[cursor + 1].is_some() {
                self.active[cursor] = self.active[cursor + 1];
                cursor += 1;
            }
            self.active[cursor] = None;
        }
    }

    pub(crate) fn active_bosses(&self) -> [Option<BossInstance>; MAX_ACTIVE_BOSSES] {
        self.active
    }

    pub(crate) fn skill_scheduler(&self) -> &BossSkillScheduler {
        &self.scheduler
    }

    pub(crate) fn skill_scheduler_mut(&mut self) -> &mut BossSkillScheduler {
        &mut self.scheduler
    }

    pub(crate) fn attack_pool(&self) -> &BossAttacks {
        &self.attacks
    }

    pub(crate) fn attack_pool_mut(&mut self) -> &mut BossAttacks {
        &mut self.attacks
    }

    pub(crate) fn set_ability_invulnerability(&mut self, index: usize, until: u64) {
        if let Some(deadline) = self.ability_invulnerable_until.get_mut(index) {
            *deadline = (*deadline).max(until);
        }
    }

    pub(crate) fn is_ability_invulnerable(&self, index: usize, tick: u64) -> bool {
        self.ability_invulnerable_until
            .get(index)
            .is_some_and(|deadline| tick < *deadline)
    }

    pub(crate) fn set_finisher_owner(&mut self, owner: EntityId, source: u8) {
        if self.owner(owner.index()) == Some(owner) {
            self.finisher_owner[owner.index()] = Some(source);
        }
    }

    pub(crate) fn finisher_owner(&self, owner: EntityId) -> Option<u8> {
        (self.owner(owner.index()) == Some(owner))
            .then(|| self.finisher_owner[owner.index()])
            .flatten()
    }

    pub(crate) fn start_dash(
        &mut self,
        owner: EntityId,
        restore_velocity: Vec2,
        direction: Vec2,
        speed: f32,
        count: u8,
        tick: u64,
    ) -> Option<Vec2> {
        if self.owner(owner.index()) != Some(owner)
            || !restore_velocity.is_finite()
            || !direction.is_finite()
            || !speed.is_finite()
            || speed <= 0.0
            || count == 0
        {
            return None;
        }
        let direction = direction.normalized();
        if direction == Vec2::ZERO {
            return None;
        }
        self.dashes[owner.index()] = Some(BossDashState {
            owner,
            restore_velocity,
            direction,
            speed: speed.min(900.0),
            remaining: count.min(6),
            next_at: tick.saturating_add(1),
            active_until: Some(tick.saturating_add(1 + BOSS_DASH_TICKS)),
        });
        Some(direction * speed.min(900.0))
    }

    pub(crate) fn advance_dash(&mut self, owner: EntityId, tick: u64) -> Option<Vec2> {
        let state = self.dashes.get_mut(owner.index())?.as_mut()?;
        if state.owner != owner {
            self.dashes[owner.index()] = None;
            return None;
        }
        if state.active_until.is_some_and(|deadline| tick >= deadline) {
            state.remaining = state.remaining.saturating_sub(1);
            if state.remaining == 0 {
                let restore = state.restore_velocity;
                self.dashes[owner.index()] = None;
                return Some(restore);
            }
            state.active_until = None;
            state.next_at = tick.saturating_add(BOSS_DASH_RECOVERY_TICKS);
            return Some(state.restore_velocity);
        }
        if state.active_until.is_none() && tick >= state.next_at {
            state.active_until = Some(tick.saturating_add(BOSS_DASH_TICKS));
            return Some(state.direction * state.speed);
        }
        None
    }

    pub(crate) fn hud(
        &self,
        index: usize,
        owner_position: Vec2,
        owner_radius: f32,
    ) -> Option<BossHud> {
        if !owner_position.is_finite() || !owner_radius.is_finite() || owner_radius <= 0.0 {
            return None;
        }
        let runtime = self.runtime(index)?;
        let owner = self.owners.get(index).copied().flatten()?;
        let script = runtime.script();
        let part_count = usize::from(script.part_count).min(script.parts.len());
        let mut parts = [None; MAX_BOSS_PARTS];

        for (view, part) in parts.iter_mut().zip(&script.parts[..part_count]) {
            *view = Some(BossPartView {
                id: part.id,
                hit_points: runtime.part_health(part.id)?,
                max_hit_points: part.hit_points,
                weakness: part.weakness,
                effect: part.effect,
                mount: part.mount,
                position: owner_position + part.mount.offset(owner_radius + 16.0),
            });
        }

        Some(BossHud {
            owner,
            boss: runtime.boss(),
            phase: runtime.phase(),
            phase_hint: runtime
                .phase_index()
                .and_then(|phase| starsweep_boss::phase_hint(runtime.boss(), phase)),
            damage_multiplier: runtime.damage_multiplier(),
            part_count: part_count as u8,
            parts,
        })
    }

    pub(crate) fn write_state(&self, hash: &mut StateHasher) {
        for index in 0..MAX_VIRUSES {
            hash.word(index as u64);
            if let Some(owner) = self.owners[index] {
                hash.bytes(&[1]);
                hash.bytes(&owner.index.to_le_bytes());
                hash.bytes(&owner.generation.to_le_bytes());
            } else {
                hash.bytes(&[0]);
            }

            if let Some(runtime) = self.runtimes[index].as_ref() {
                hash.bytes(&[1]);
                runtime.write_state(|word| hash.word(word));
            } else {
                hash.bytes(&[0]);
            }
            hash.bytes(&[self.finisher_owner[index].unwrap_or(u8::MAX)]);
        }
        for boss in self.active {
            if let Some(boss) = boss {
                hash.word(1);
                hash.word(u64::from(boss.boss_id as u8));
                hash.word(u64::from(boss.instance_id));
            } else {
                hash.word(0);
                hash.word(0);
                hash.word(0);
            }
        }
        self.scheduler.write_state(|word| hash.word(word));
        self.attacks.write_state(hash);
        for deadline in self.ability_invulnerable_until.iter() {
            hash.word(*deadline);
        }
        for state in self.dashes.iter().copied() {
            if let Some(state) = state {
                hash.word(1);
                hash.word(u64::from(state.remaining));
                hash.word((u64::from(state.owner.generation) << 16) | u64::from(state.owner.index));
                hash.point(state.restore_velocity);
                hash.point(state.direction);
                hash.scalar(state.speed);
                hash.word(state.next_at);
                hash.word(state.active_until.unwrap_or(u64::MAX));
            } else {
                for _ in 0..10 {
                    hash.word(0);
                }
            }
        }
    }

    fn active_boss_count(&self) -> usize {
        self.runtimes
            .iter()
            .zip(self.owners.iter())
            .filter(|(runtime, owner)| runtime.is_some() && owner.is_some())
            .count()
    }
}

fn boss_instance_key(instance: BossInstance) -> (BossId, u16, u16) {
    (
        instance.boss_id,
        instance.instance_id as u16,
        (instance.instance_id >> 16) as u16,
    )
}

#[cfg(test)]
mod tests {
    use super::BossEncounters;
    use crate::hash::StateHasher;
    use crate::{EntityId, MAX_VIRUSES};
    use starsweep_boss::scheduler::{BossInstance, MAX_ACTIVE_BOSSES};
    use starsweep_content::BossId;
    use starsweep_math::Vec2;

    fn owner(index: u16, generation: u16) -> EntityId {
        EntityId { index, generation }
    }

    fn packed_instance_id(owner: EntityId) -> u32 {
        (u32::from(owner.generation) << 16) | u32::from(owner.index)
    }

    #[test]
    fn registration_rejects_out_of_range_duplicate_and_over_capacity_owners() {
        let mut encounters = BossEncounters::new();
        assert!(!encounters.register(owner(MAX_VIRUSES as u16, 0), BossId::Apex01));

        for index in 0..MAX_ACTIVE_BOSSES {
            assert!(encounters.register(owner(index as u16, 0), BossId::ALL[index]));
        }
        assert!(!encounters.register(owner(20, 0), BossId::Nexus20));
        assert!(!encounters.register(owner(0, 0), BossId::Apex01));
        assert_eq!(
            encounters.active_bosses().iter().flatten().count(),
            MAX_ACTIVE_BOSSES
        );
    }

    #[test]
    fn active_bosses_are_sorted_by_boss_and_owner_identity() {
        let mut encounters = BossEncounters::new();
        let late = owner(9, 3);
        let early = owner(2, 7);
        let middle = owner(4, 1);
        assert!(encounters.register(late, BossId::Titan02));
        assert!(encounters.register(early, BossId::Apex01));
        assert!(encounters.register(middle, BossId::Apex01));

        assert_eq!(
            encounters.active_bosses(),
            [
                Some(BossInstance::new(BossId::Apex01, packed_instance_id(early))),
                Some(BossInstance::new(
                    BossId::Apex01,
                    packed_instance_id(middle)
                )),
                Some(BossInstance::new(BossId::Titan02, packed_instance_id(late))),
                None,
            ]
        );
    }

    #[test]
    fn active_owner_iteration_tracks_registration_retirement_and_generations() {
        let mut encounters = BossEncounters::new();
        let first = owner(7, 2);
        let second = owner(3, 9);
        assert!(encounters.register(first, BossId::Apex01));
        assert!(encounters.register(second, BossId::Titan02));
        assert_eq!(
            encounters.active_owners().collect::<Vec<_>>(),
            vec![first, second]
        );

        encounters.retire(first);
        assert_eq!(encounters.active_owners().collect::<Vec<_>>(), vec![second]);
        assert!(encounters.register(owner(7, 3), BossId::Apex01));
        assert_eq!(
            encounters.active_owners().collect::<Vec<_>>(),
            vec![owner(7, 3), second]
        );
    }

    #[test]
    fn stale_owner_cannot_retire_a_reused_slot() {
        let mut encounters = BossEncounters::new();
        let old_owner = owner(5, 2);
        let new_owner = owner(5, 3);
        assert!(encounters.register(old_owner, BossId::Apex01));

        encounters.retire(new_owner);
        assert!(encounters.has_index(5));
        assert!(encounters.runtime(5).is_some());

        encounters.retire(old_owner);
        assert!(!encounters.has_index(5));
        assert!(encounters.register(new_owner, BossId::Titan02));
        assert!(encounters.has_index(5));
    }

    #[test]
    fn hud_places_parts_at_the_authored_mount_from_the_owner_position() {
        let mut encounters = BossEncounters::new();
        let owner = owner(5, 0);
        assert!(encounters.register(owner, BossId::Apex01));
        let owner_position = Vec2::new(120.0, 240.0);
        let owner_radius = 42.0;
        let authored_part = encounters.runtime(5).unwrap().script().parts[0];

        let hud = encounters.hud(5, owner_position, owner_radius).unwrap();
        let view = hud.parts[0].unwrap();
        assert_eq!(view.mount, authored_part.mount);
        assert_eq!(
            view.position,
            owner_position + authored_part.mount.offset(owner_radius + 16.0)
        );
    }

    #[test]
    fn authored_dash_count_is_bounded_restores_base_velocity_and_is_hash_visible() {
        let mut encounters = BossEncounters::new();
        let boss = owner(5, 2);
        assert!(encounters.register(boss, BossId::Lance10));
        let base = Vec2::new(4.0, 12.0);
        assert_eq!(
            encounters.start_dash(boss, base, Vec2::new(1.0, 0.0), 2_000.0, 3, 10),
            Some(Vec2::new(900.0, 0.0))
        );
        let mut idle_hash = StateHasher::new();
        let empty = BossEncounters::new();
        empty.write_state(&mut idle_hash);
        let idle_hash = idle_hash.finish();
        let mut active_hash = StateHasher::new();
        encounters.write_state(&mut active_hash);
        assert_ne!(active_hash.finish(), idle_hash);

        assert_eq!(encounters.advance_dash(boss, 28), None);
        assert_eq!(encounters.advance_dash(boss, 29), Some(base));
        assert_eq!(encounters.advance_dash(boss, 40), None);
        assert_eq!(
            encounters.advance_dash(boss, 41),
            Some(Vec2::new(900.0, 0.0))
        );
        assert_eq!(encounters.advance_dash(boss, 58), None);
        assert_eq!(encounters.advance_dash(boss, 59), Some(base));
        assert_eq!(encounters.advance_dash(boss, 70), None);
        assert_eq!(
            encounters.advance_dash(boss, 71),
            Some(Vec2::new(900.0, 0.0))
        );
        assert_eq!(encounters.advance_dash(boss, 89), Some(base));
        assert_eq!(encounters.advance_dash(boss, 100), None);
    }
}
