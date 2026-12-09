use crate::hash::StateHasher;
use crate::virus_behavior::{profile_for, AbilityKind, AbilityPhaseState, VirusAbilityState};
use crate::{EntityId, FrameInput, MoveIntent, Slots, Vec2, ARENA_H, ARENA_W};
use starsweep_combat::{
    resolve_hit, tick_target, CombatVitals, DamageOutcome, DamagePacket, ElementalStates,
    StatusSnapshot,
};
use starsweep_combat::{MainWeaponClock, MainWeaponStats, MAIN_SHOTS_PER_TICK_MAX};
use starsweep_content::{FormationId, VirusId};

pub const MAX_SHIPS: usize = 10;
pub const MAX_VIRUSES: usize = 512;
pub(crate) const SHIP_RADIUS: f32 = 8.0;
pub(crate) const SHIP_SPEED: f32 = 305.0;
pub(crate) const DEFAULT_LIVES: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnemyRank {
    Normal,
    Elite,
    MiniBoss,
    Boss,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShipSpec {
    pub position: Vec2,
    pub speed: f32,
    pub radius: f32,
    pub lives: u8,
    pub hit_points: f64,
    pub max_shield: f64,
    pub armor: f64,
    pub max_stagger: f64,
    pub main_power: u16,
    pub main_rate: u16,
    pub wing_power: u16,
    pub wing_rate: u8,
    pub pilot: bool,
}

impl Default for ShipSpec {
    fn default() -> Self {
        Self {
            position: Vec2::new(ARENA_W * 0.5, ARENA_H * 0.82),
            speed: SHIP_SPEED,
            radius: SHIP_RADIUS,
            lives: DEFAULT_LIVES,
            hit_points: 100.0,
            max_shield: 0.0,
            armor: 0.0,
            max_stagger: 0.0,
            main_power: 1,
            main_rate: 8,
            wing_power: 1,
            wing_rate: 1,
            pilot: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ship {
    pub id: EntityId,
    pub position: Vec2,
    pub velocity: Vec2,
    pub radius: f32,
    pub lives: u8,
    pub hit_points: f64,
    pub max_hit_points: f64,
    pub shield: f64,
    pub max_shield: f64,
    pub armor: f64,
    pub stagger: f64,
    pub max_stagger: f64,
    pub break_ticks: u16,
    pub wing_power: u16,
    pub wing_rate: u8,
    pub statuses: ElementalStates,
    /// Remaining invulnerability ticks used by collision resolution.
    pub invincible_ticks: u16,
    /// Remaining movement-slow ticks applied by enemy abilities.
    pub slow_ticks: u16,
    /// Remaining frozen ticks. Moving input shortens this timer more quickly.
    pub frozen_ticks: u16,
    pub pilot: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VirusSpec {
    pub kind: VirusId,
    pub rank: EnemyRank,
    pub position: Vec2,
    pub velocity: Vec2,
    pub radius: f32,
    pub hit_points: f64,
    pub shield: f64,
    pub max_stagger: f64,
    pub armor: f64,
    pub contact_damage: f64,
    pub split_level: u8,
    pub lifespan_ticks: Option<u32>,
    pub summon_gate: bool,
}

impl VirusSpec {
    pub const fn normal(kind: VirusId, position: Vec2) -> Self {
        Self {
            kind,
            rank: EnemyRank::Normal,
            position,
            velocity: Vec2::ZERO,
            radius: 16.0,
            hit_points: 30.0,
            shield: if matches!(kind, VirusId::Shield) {
                20.0
            } else {
                0.0
            },
            max_stagger: 0.0,
            armor: 0.0,
            contact_damage: 1.0,
            split_level: 0,
            lifespan_ticks: None,
            summon_gate: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct VirusView {
    pub id: EntityId,
    pub kind: VirusId,
    pub rank: EnemyRank,
    pub phased: bool,
    pub summon_gate: bool,
    pub position: Vec2,
    pub velocity: Vec2,
    pub radius: f32,
    pub hit_points: f64,
    pub max_hit_points: f64,
    pub shield: f64,
    pub max_shield: f64,
    pub over_shield: f64,
    pub stagger: f64,
    pub max_stagger: f64,
    pub break_ticks: u16,
    pub armor: f64,
    pub contact_damage: f64,
    pub statuses: ElementalStates,
    pub ability_kind: AbilityKind,
    pub ability_radius: f32,
    pub ability_phase: AbilityPhaseState,
    pub ability_ticks_remaining: u16,
    pub ability_target: Vec2,
    pub ability_dash_velocity: Vec2,
    pub infected: bool,
    pub formation: Option<FormationId>,
    pub formation_group: u32,
    pub formation_slot: u8,
    pub formation_started_at: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SpawnError {
    Capacity,
    Invalid,
}

#[derive(Clone)]
pub(crate) struct ShipPool {
    pub(crate) slots: Slots<MAX_SHIPS>,
    pub(crate) current: Box<[Vec2]>,
    pub(crate) previous: Box<[Vec2]>,
    pub(crate) velocity: Box<[Vec2]>,
    speed: Box<[f32]>,
    pub(crate) radius: Box<[f32]>,
    pub(crate) lives: Box<[u8]>,
    pub(crate) hit_points: Box<[f64]>,
    pub(crate) max_hit_points: Box<[f64]>,
    pub(crate) shield: Box<[f64]>,
    pub(crate) max_shield: Box<[f64]>,
    armor: Box<[f64]>,
    stagger: Box<[f64]>,
    max_stagger: Box<[f64]>,
    break_ticks: Box<[u16]>,
    pub(crate) statuses: Box<[ElementalStates]>,
    pilot: Box<[bool]>,
    pub(crate) main_stats: Box<[MainWeaponStats]>,
    pub(crate) wing_power_level: Box<[u16]>,
    pub(crate) wing_rate_level: Box<[u8]>,
    fire_clocks: Box<[MainWeaponClock]>,
    pub(crate) fire_damage: Box<[f64]>,
    pub(crate) weapon_power_buff_permille: Box<[u16]>,
    pub(crate) weapon_rate_buff_permille: Box<[u16]>,
    pub(crate) weapon_buff_until: Box<[u64]>,
    pub(crate) invincible_ticks: Box<[u16]>,
    pub(crate) slow_ticks: Box<[u16]>,
    pub(crate) frozen_ticks: Box<[u16]>,
}

impl ShipPool {
    pub(crate) fn new() -> Self {
        Self {
            slots: Slots::new(),
            current: vec![Vec2::ZERO; MAX_SHIPS].into_boxed_slice(),
            previous: vec![Vec2::ZERO; MAX_SHIPS].into_boxed_slice(),
            velocity: vec![Vec2::ZERO; MAX_SHIPS].into_boxed_slice(),
            speed: vec![0.0; MAX_SHIPS].into_boxed_slice(),
            radius: vec![0.0; MAX_SHIPS].into_boxed_slice(),
            lives: vec![0; MAX_SHIPS].into_boxed_slice(),
            hit_points: vec![0.0; MAX_SHIPS].into_boxed_slice(),
            max_hit_points: vec![0.0; MAX_SHIPS].into_boxed_slice(),
            shield: vec![0.0; MAX_SHIPS].into_boxed_slice(),
            max_shield: vec![0.0; MAX_SHIPS].into_boxed_slice(),
            armor: vec![0.0; MAX_SHIPS].into_boxed_slice(),
            stagger: vec![0.0; MAX_SHIPS].into_boxed_slice(),
            max_stagger: vec![0.0; MAX_SHIPS].into_boxed_slice(),
            break_ticks: vec![0; MAX_SHIPS].into_boxed_slice(),
            statuses: vec![ElementalStates::default(); MAX_SHIPS].into_boxed_slice(),
            pilot: vec![false; MAX_SHIPS].into_boxed_slice(),
            main_stats: vec![MainWeaponStats::new(1, 1); MAX_SHIPS].into_boxed_slice(),
            wing_power_level: vec![1; MAX_SHIPS].into_boxed_slice(),
            wing_rate_level: vec![1; MAX_SHIPS].into_boxed_slice(),
            fire_clocks: vec![MainWeaponClock::default(); MAX_SHIPS].into_boxed_slice(),
            fire_damage: vec![0.0; MAX_SHIPS].into_boxed_slice(),
            weapon_power_buff_permille: vec![1_000; MAX_SHIPS].into_boxed_slice(),
            weapon_rate_buff_permille: vec![1_000; MAX_SHIPS].into_boxed_slice(),
            weapon_buff_until: vec![0; MAX_SHIPS].into_boxed_slice(),
            invincible_ticks: vec![0; MAX_SHIPS].into_boxed_slice(),
            slow_ticks: vec![0; MAX_SHIPS].into_boxed_slice(),
            frozen_ticks: vec![0; MAX_SHIPS].into_boxed_slice(),
        }
    }

    pub(crate) fn spawn(&mut self, spec: ShipSpec) -> Result<EntityId, SpawnError> {
        if !valid_ship(spec) {
            return Err(SpawnError::Invalid);
        }
        let id = self.slots.insert().ok_or(SpawnError::Capacity)?;
        let index = usize::from(id.index);
        self.current[index] = clamp_ship_position(spec.position, spec.radius);
        self.previous[index] = self.current[index];
        self.velocity[index] = Vec2::ZERO;
        self.speed[index] = spec.speed;
        self.radius[index] = spec.radius;
        self.lives[index] = spec.lives;
        self.hit_points[index] = spec.hit_points;
        self.max_hit_points[index] = spec.hit_points;
        self.shield[index] = spec.max_shield;
        self.max_shield[index] = spec.max_shield;
        self.armor[index] = spec.armor;
        self.stagger[index] = 0.0;
        self.max_stagger[index] = spec.max_stagger;
        self.break_ticks[index] = 0;
        self.statuses[index] = ElementalStates::default();
        self.pilot[index] = spec.pilot;
        self.main_stats[index] = MainWeaponStats::new(spec.main_power, spec.main_rate);
        self.wing_power_level[index] = spec.wing_power.clamp(1, 2_700);
        self.wing_rate_level[index] = spec.wing_rate.clamp(1, 36);
        self.fire_clocks[index].reset();
        self.fire_damage[index] = self.main_stats[index].damage_multiplier;
        self.weapon_power_buff_permille[index] = 1_000;
        self.weapon_rate_buff_permille[index] = 1_000;
        self.weapon_buff_until[index] = 0;
        self.invincible_ticks[index] = 0;
        self.slow_ticks[index] = 0;
        self.frozen_ticks[index] = 0;
        Ok(id)
    }

    #[cfg(test)]
    pub(crate) fn move_all(&mut self, input: &FrameInput) {
        self.move_all_with_speed_modifiers(input, &[1_000; MAX_SHIPS]);
    }

    pub(crate) fn move_all_with_speed_modifiers(
        &mut self,
        input: &FrameInput,
        speed_permille: &[u16; MAX_SHIPS],
    ) {
        for &slot in self.slots.indices() {
            let index = usize::from(slot);
            self.previous[index] = self.current[index];
            if self.invincible_ticks[index] > 0 {
                self.invincible_ticks[index] -= 1;
            }
            let speed_factor = if self.frozen_ticks[index] > 0 {
                let wiggling = !matches!(input.pilots[index].movement, MoveIntent::Hold);
                self.frozen_ticks[index] =
                    self.frozen_ticks[index].saturating_sub(if wiggling { 6 } else { 1 });
                if self.frozen_ticks[index] == 0 {
                    1.0
                } else {
                    0.0
                }
            } else if self.slow_ticks[index] > 0 {
                self.slow_ticks[index] -= 1;
                0.55
            } else {
                1.0
            };
            let PilotMove { direction, pointer } = move_for_ship(input, index);
            let position = self.current[index];
            let effective_speed = self.speed[index] * f32::from(speed_permille[index]) / 1_000.0;
            let desired = (if let Some(target) = pointer {
                (target - position).clamp_length(effective_speed * super::DT)
            } else {
                direction.clamp_length(1.0) * effective_speed * super::DT
            }) * speed_factor;
            self.current[index] = clamp_ship_position(position + desired, self.radius[index]);
            self.velocity[index] = (self.current[index] - position) * (1.0 / super::DT);
        }
    }

    pub(crate) fn aim_fire(&mut self, index: usize, bonus_basis_points: u16) -> u32 {
        if self.slots.id_at(index).is_none() {
            return 0;
        }
        let rate =
            8.0 * self.main_stats[index].fire_rate_multiplier * f64::from(bonus_basis_points)
                / 10_000.0;
        self.fire_clocks[index]
            .tick(rate)
            .min(MAIN_SHOTS_PER_TICK_MAX)
    }

    pub(crate) fn ship(&self, id: EntityId) -> Option<Ship> {
        if !self.slots.contains(id) {
            return None;
        }
        let index = usize::from(id.index);
        Some(Ship {
            id,
            position: self.current[index],
            velocity: self.velocity[index],
            radius: self.radius[index],
            lives: self.lives[index],
            hit_points: self.hit_points[index],
            max_hit_points: self.max_hit_points[index],
            shield: self.shield[index],
            max_shield: self.max_shield[index],
            armor: self.armor[index],
            stagger: self.stagger[index],
            max_stagger: self.max_stagger[index],
            break_ticks: self.break_ticks[index],
            wing_power: self.wing_power_level[index],
            wing_rate: self.wing_rate_level[index],
            statuses: self.statuses[index].clone(),
            invincible_ticks: self.invincible_ticks[index],
            slow_ticks: self.slow_ticks[index],
            frozen_ticks: self.frozen_ticks[index],
            pilot: self.pilot[index],
        })
    }

    pub(crate) fn write_state(&self, hash: &mut StateHasher) {
        self.slots
            .write_state(|word| hash.bytes(&word.to_le_bytes()));
        for &slot in self.slots.indices() {
            let index = usize::from(slot);
            hash.point(self.current[index]);
            hash.point(self.velocity[index]);
            hash.scalar(self.speed[index]);
            hash.scalar(self.radius[index]);
            hash.bytes(&[self.lives[index], u8::from(self.pilot[index])]);
            hash.real(self.hit_points[index]);
            hash.real(self.max_hit_points[index]);
            hash.real(self.shield[index]);
            hash.real(self.max_shield[index]);
            hash.real(self.armor[index]);
            hash.real(self.stagger[index]);
            hash.real(self.max_stagger[index]);
            hash.bytes(&self.break_ticks[index].to_le_bytes());
            self.statuses[index].hash_into(|word| hash.word(word));
            self.main_stats[index].hash_into(|word| hash.word(word));
            hash.bytes(&self.wing_power_level[index].to_le_bytes());
            hash.bytes(&[self.wing_rate_level[index]]);
            self.fire_clocks[index].hash_into(|word| hash.word(word));
            hash.real(self.fire_damage[index]);
            hash.bytes(&self.weapon_power_buff_permille[index].to_le_bytes());
            hash.bytes(&self.weapon_rate_buff_permille[index].to_le_bytes());
            hash.word(self.weapon_buff_until[index]);
            hash.bytes(&self.invincible_ticks[index].to_le_bytes());
            hash.bytes(&self.slow_ticks[index].to_le_bytes());
            hash.bytes(&self.frozen_ticks[index].to_le_bytes());
        }
    }

    pub(crate) fn apply_hit(
        &mut self,
        index: usize,
        hit: DamagePacket,
        tick: u64,
    ) -> DamageOutcome {
        let mut target = VitalRef {
            health: &mut self.hit_points[index],
            max_health: self.max_hit_points[index],
            shield: &mut self.shield[index],
            max_shield: self.max_shield[index],
            armor: self.armor[index],
            stagger: &mut self.stagger[index],
            max_stagger: self.max_stagger[index],
            break_ticks: &mut self.break_ticks[index],
        };
        resolve_hit(&mut target, &mut self.statuses[index], hit, tick)
    }

    pub(crate) fn tick_status(&mut self, index: usize, tick: u64) -> DamageOutcome {
        let mut target = VitalRef {
            health: &mut self.hit_points[index],
            max_health: self.max_hit_points[index],
            shield: &mut self.shield[index],
            max_shield: self.max_shield[index],
            armor: self.armor[index],
            stagger: &mut self.stagger[index],
            max_stagger: self.max_stagger[index],
            break_ticks: &mut self.break_ticks[index],
        };
        tick_target(&mut target, &mut self.statuses[index], tick)
    }
}

#[derive(Clone)]
pub(crate) struct VirusPool {
    pub(crate) slots: Slots<MAX_VIRUSES>,
    pub(crate) current: Box<[Vec2]>,
    pub(crate) previous: Box<[Vec2]>,
    pub(crate) base_velocity: Box<[Vec2]>,
    pub(crate) velocity: Box<[Vec2]>,
    pub(crate) radius: Box<[f32]>,
    pub(crate) hit_points: Box<[f64]>,
    pub(crate) max_hit_points: Box<[f64]>,
    pub(crate) shield: Box<[f64]>,
    pub(crate) max_shield: Box<[f64]>,
    pub(crate) armor: Box<[f64]>,
    stagger: Box<[f64]>,
    max_stagger: Box<[f64]>,
    pub(crate) break_ticks: Box<[u16]>,
    pub(crate) statuses: Box<[ElementalStates]>,
    pub(crate) contact_damage: Box<[f64]>,
    pub(crate) damage_multiplier: Box<[f32]>,
    pub(crate) kind: Box<[Option<VirusId>]>,
    pub(crate) rank: Box<[EnemyRank]>,
    pub(crate) ability: Box<[VirusAbilityState]>,
    pub(crate) summon_parent: Box<[Option<EntityId>]>,
    pub(crate) split_level: Box<[u8]>,
    pub(crate) expires_at: Box<[Option<u64>]>,
    pub(crate) summon_gate: Box<[bool]>,
    pub(crate) summon_armed_at: Box<[Option<u64>]>,
    pub(crate) over_shield: Box<[f64]>,
    pub(crate) slow_ticks: Box<[u16]>,
    pub(crate) frozen_ticks: Box<[u16]>,
    pub(crate) infected: Box<[bool]>,
    pub(crate) formation: Box<[Option<FormationId>]>,
    pub(crate) formation_group: Box<[u32]>,
    pub(crate) formation_slot: Box<[u8]>,
    pub(crate) formation_started_at: Box<[u64]>,
}

impl VirusPool {
    pub(crate) fn new() -> Self {
        Self {
            slots: Slots::new(),
            current: vec![Vec2::ZERO; MAX_VIRUSES].into_boxed_slice(),
            previous: vec![Vec2::ZERO; MAX_VIRUSES].into_boxed_slice(),
            base_velocity: vec![Vec2::ZERO; MAX_VIRUSES].into_boxed_slice(),
            velocity: vec![Vec2::ZERO; MAX_VIRUSES].into_boxed_slice(),
            radius: vec![0.0; MAX_VIRUSES].into_boxed_slice(),
            hit_points: vec![0.0; MAX_VIRUSES].into_boxed_slice(),
            max_hit_points: vec![0.0; MAX_VIRUSES].into_boxed_slice(),
            shield: vec![0.0; MAX_VIRUSES].into_boxed_slice(),
            max_shield: vec![0.0; MAX_VIRUSES].into_boxed_slice(),
            armor: vec![0.0; MAX_VIRUSES].into_boxed_slice(),
            stagger: vec![0.0; MAX_VIRUSES].into_boxed_slice(),
            max_stagger: vec![0.0; MAX_VIRUSES].into_boxed_slice(),
            break_ticks: vec![0; MAX_VIRUSES].into_boxed_slice(),
            statuses: vec![ElementalStates::default(); MAX_VIRUSES].into_boxed_slice(),
            contact_damage: vec![0.0; MAX_VIRUSES].into_boxed_slice(),
            damage_multiplier: vec![1.0; MAX_VIRUSES].into_boxed_slice(),
            kind: vec![None; MAX_VIRUSES].into_boxed_slice(),
            rank: vec![EnemyRank::Normal; MAX_VIRUSES].into_boxed_slice(),
            ability: vec![VirusAbilityState::default(); MAX_VIRUSES].into_boxed_slice(),
            summon_parent: vec![None; MAX_VIRUSES].into_boxed_slice(),
            split_level: vec![0; MAX_VIRUSES].into_boxed_slice(),
            expires_at: vec![None; MAX_VIRUSES].into_boxed_slice(),
            summon_gate: vec![false; MAX_VIRUSES].into_boxed_slice(),
            summon_armed_at: vec![None; MAX_VIRUSES].into_boxed_slice(),
            over_shield: vec![0.0; MAX_VIRUSES].into_boxed_slice(),
            slow_ticks: vec![0; MAX_VIRUSES].into_boxed_slice(),
            frozen_ticks: vec![0; MAX_VIRUSES].into_boxed_slice(),
            infected: vec![false; MAX_VIRUSES].into_boxed_slice(),
            formation: vec![None; MAX_VIRUSES].into_boxed_slice(),
            formation_group: vec![0; MAX_VIRUSES].into_boxed_slice(),
            formation_slot: vec![0; MAX_VIRUSES].into_boxed_slice(),
            formation_started_at: vec![0; MAX_VIRUSES].into_boxed_slice(),
        }
    }

    pub(crate) fn spawn(&mut self, spec: VirusSpec) -> Result<EntityId, SpawnError> {
        self.spawn_with_parent(spec, None)
    }

    pub(crate) fn spawn_with_parent(
        &mut self,
        spec: VirusSpec,
        parent: Option<EntityId>,
    ) -> Result<EntityId, SpawnError> {
        if !valid_virus(spec) {
            return Err(SpawnError::Invalid);
        }
        let id = self.slots.insert().ok_or(SpawnError::Capacity)?;
        let index = usize::from(id.index);
        self.current[index] = spec.position;
        self.previous[index] = spec.position;
        self.base_velocity[index] = spec.velocity;
        self.velocity[index] = spec.velocity;
        self.radius[index] = spec.radius;
        self.hit_points[index] = spec.hit_points;
        self.max_hit_points[index] = spec.hit_points;
        self.shield[index] = spec.shield;
        self.max_shield[index] = spec.shield;
        self.armor[index] = spec.armor;
        self.stagger[index] = 0.0;
        self.max_stagger[index] = spec.max_stagger;
        self.break_ticks[index] = 0;
        self.statuses[index] = ElementalStates::default();
        self.contact_damage[index] = spec.contact_damage;
        self.damage_multiplier[index] = 1.0;
        self.kind[index] = Some(spec.kind);
        self.rank[index] = spec.rank;
        self.ability[index] = VirusAbilityState::default();
        self.ability[index].death_armed = spec.kind == VirusId::Split;
        self.summon_parent[index] = parent;
        self.split_level[index] = spec.split_level.min(4);
        self.expires_at[index] = spec.lifespan_ticks.map(|duration| {
            self.ability[index]
                .last_tick
                .unwrap_or(0)
                .saturating_add(u64::from(duration))
        });
        self.summon_gate[index] = spec.summon_gate;
        self.summon_armed_at[index] = None;
        self.over_shield[index] = 0.0;
        self.slow_ticks[index] = 0;
        self.frozen_ticks[index] = 0;
        self.infected[index] = false;
        self.formation[index] = None;
        self.formation_group[index] = 0;
        self.formation_slot[index] = 0;
        self.formation_started_at[index] = 0;
        Ok(id)
    }

    pub(crate) fn move_all(&mut self) {
        for &slot in self.slots.indices() {
            let index = usize::from(slot);
            self.previous[index] = self.current[index];
            let factor = if self.frozen_ticks[index] > 0 {
                self.frozen_ticks[index] -= 1;
                0.0
            } else if self.slow_ticks[index] > 0 {
                self.slow_ticks[index] -= 1;
                0.55
            } else {
                1.0
            };
            self.current[index] += self.velocity[index] * (super::DT * factor);
        }
    }

    pub(crate) fn view(&self, id: EntityId) -> Option<VirusView> {
        if !self.slots.contains(id) {
            return None;
        }
        let index = usize::from(id.index);
        let kind = self.kind[index]?;
        let ability_profile = profile_for(kind);
        Some(VirusView {
            id,
            kind,
            rank: self.rank[index],
            phased: self.kind[index] == Some(VirusId::Ghost)
                && self.ability[index].phase == AbilityPhaseState::Active,
            summon_gate: self.summon_gate[index],
            position: self.current[index],
            velocity: self.velocity[index],
            radius: self.radius[index],
            hit_points: self.hit_points[index],
            max_hit_points: self.max_hit_points[index],
            shield: self.shield[index],
            max_shield: self.max_shield[index],
            over_shield: self.over_shield[index],
            stagger: self.stagger[index],
            max_stagger: self.max_stagger[index],
            break_ticks: self.break_ticks[index],
            armor: self.armor[index],
            contact_damage: self.contact_damage[index],
            statuses: self.statuses[index].clone(),
            ability_kind: ability_profile.kind,
            ability_radius: ability_profile.radius,
            ability_phase: self.ability[index].phase,
            ability_ticks_remaining: self.ability[index].timer_ticks,
            ability_target: self.ability[index].target_position,
            ability_dash_velocity: self.ability[index].dash_velocity,
            infected: self.infected[index],
            formation: self.formation[index],
            formation_group: self.formation_group[index],
            formation_slot: self.formation_slot[index],
            formation_started_at: self.formation_started_at[index],
        })
    }

    pub(crate) fn write_state(&self, hash: &mut StateHasher) {
        self.slots
            .write_state(|word| hash.bytes(&word.to_le_bytes()));
        for &slot in self.slots.indices() {
            let index = usize::from(slot);
            hash.bytes(&[virus_kind_index(
                self.kind[index].expect("live viruses have a kind"),
            )]);
            hash.bytes(&[self.rank[index] as u8]);
            hash.point(self.current[index]);
            hash.point(self.base_velocity[index]);
            hash.point(self.velocity[index]);
            hash.scalar(self.radius[index]);
            hash.real(self.hit_points[index]);
            hash.real(self.max_hit_points[index]);
            hash.real(self.shield[index]);
            hash.real(self.max_shield[index]);
            hash.real(self.armor[index]);
            hash.real(self.stagger[index]);
            hash.real(self.max_stagger[index]);
            hash.bytes(&self.break_ticks[index].to_le_bytes());
            hash.real(self.contact_damage[index]);
            hash.scalar(self.damage_multiplier[index]);
            self.ability[index].hash_into(|word| hash.word(word));
            hash.word(self.summon_parent[index].map_or(u64::MAX, |parent| {
                (u64::from(parent.generation) << 16) | u64::from(parent.index)
            }));
            hash.bytes(&[self.split_level[index], u8::from(self.infected[index])]);
            hash.word(self.expires_at[index].unwrap_or(u64::MAX));
            hash.bytes(&[u8::from(self.summon_gate[index])]);
            hash.word(self.summon_armed_at[index].unwrap_or(u64::MAX));
            hash.word(self.formation[index].map_or(u64::MAX, |formation| {
                starsweep_content::FORMATION_SPECS
                    .iter()
                    .position(|spec| spec.id == formation)
                    .unwrap_or_default() as u64
            }));
            hash.word(u64::from(self.formation_group[index]));
            hash.bytes(&[self.formation_slot[index]]);
            hash.word(self.formation_started_at[index]);
            hash.real(self.over_shield[index]);
            hash.bytes(&self.slow_ticks[index].to_le_bytes());
            hash.bytes(&self.frozen_ticks[index].to_le_bytes());
            self.statuses[index].hash_into(|word| hash.word(word));
        }
    }

    pub(crate) fn apply_hit(
        &mut self,
        index: usize,
        hit: DamagePacket,
        tick: u64,
    ) -> DamageOutcome {
        let mut target = VitalRef {
            health: &mut self.hit_points[index],
            max_health: self.max_hit_points[index],
            shield: &mut self.shield[index],
            max_shield: self.max_shield[index],
            armor: self.armor[index],
            stagger: &mut self.stagger[index],
            max_stagger: self.max_stagger[index],
            break_ticks: &mut self.break_ticks[index],
        };
        resolve_hit(&mut target, &mut self.statuses[index], hit, tick)
    }

    pub(crate) fn tick_status(&mut self, index: usize, tick: u64) -> DamageOutcome {
        let mut target = VitalRef {
            health: &mut self.hit_points[index],
            max_health: self.max_hit_points[index],
            shield: &mut self.shield[index],
            max_shield: self.max_shield[index],
            armor: self.armor[index],
            stagger: &mut self.stagger[index],
            max_stagger: self.max_stagger[index],
            break_ticks: &mut self.break_ticks[index],
        };
        tick_target(&mut target, &mut self.statuses[index], tick)
    }

    pub(crate) fn inherit_statuses(&mut self, index: usize, snapshot: StatusSnapshot, tick: u64) {
        self.statuses[index].inherit_statuses(snapshot, tick);
    }
}

fn move_for_ship(input: &FrameInput, index: usize) -> PilotMove {
    match input.pilots[index].movement {
        MoveIntent::Hold => PilotMove::default(),
        MoveIntent::Axis(axis) => PilotMove {
            direction: axis,
            pointer: None,
        },
        MoveIntent::Pointer(point) => PilotMove {
            direction: Vec2::ZERO,
            pointer: Some(point),
        },
    }
}

#[derive(Default)]
struct PilotMove {
    direction: Vec2,
    pointer: Option<Vec2>,
}

struct VitalRef<'a> {
    health: &'a mut f64,
    max_health: f64,
    shield: &'a mut f64,
    max_shield: f64,
    armor: f64,
    stagger: &'a mut f64,
    max_stagger: f64,
    break_ticks: &'a mut u16,
}

impl CombatVitals for VitalRef<'_> {
    fn health(&self) -> f64 {
        *self.health
    }
    fn max_health(&self) -> f64 {
        self.max_health
    }
    fn shield(&self) -> f64 {
        *self.shield
    }
    fn max_shield(&self) -> f64 {
        self.max_shield
    }
    fn armor(&self) -> f64 {
        self.armor
    }
    fn stagger(&self) -> f64 {
        *self.stagger
    }
    fn max_stagger(&self) -> f64 {
        self.max_stagger
    }
    fn break_ticks(&self) -> u16 {
        *self.break_ticks
    }
    fn set_health(&mut self, value: f64) {
        *self.health = value;
    }
    fn set_shield(&mut self, value: f64) {
        *self.shield = value;
    }
    fn set_stagger(&mut self, value: f64) {
        *self.stagger = value;
    }
    fn set_break_ticks(&mut self, value: u16) {
        *self.break_ticks = value;
    }
}

fn clamp_ship_position(position: Vec2, radius: f32) -> Vec2 {
    Vec2::new(
        position.x.clamp(radius, ARENA_W - radius),
        position.y.clamp(ARENA_H * 0.45, ARENA_H - radius),
    )
}

fn valid_ship(spec: ShipSpec) -> bool {
    spec.position.is_finite()
        && spec.speed.is_finite()
        && (0.0..=640.0).contains(&spec.speed)
        && spec.radius.is_finite()
        && (1.0..=24.0).contains(&spec.radius)
        && (1..=10).contains(&spec.lives)
        && spec.hit_points.is_finite()
        && (1.0..=10_000.0).contains(&spec.hit_points)
        && spec.max_shield.is_finite()
        && (0.0..=10_000.0).contains(&spec.max_shield)
        && spec.armor.is_finite()
        && (0.0..=1.0).contains(&spec.armor)
        && spec.max_stagger.is_finite()
        && (0.0..=1_000_000.0).contains(&spec.max_stagger)
        && (1..=2_700).contains(&spec.main_power)
        && (1..=120).contains(&spec.main_rate)
        && (1..=2_700).contains(&spec.wing_power)
        && (1..=36).contains(&spec.wing_rate)
}

fn valid_virus(spec: VirusSpec) -> bool {
    spec.position.is_finite()
        && spec.position.y >= 0.0
        && spec.position.y <= ARENA_H * 0.45
        && spec.velocity.is_finite()
        && spec.velocity.length_squared() <= 1_500.0 * 1_500.0
        && spec.radius.is_finite()
        && (1.0..=132.0).contains(&spec.radius)
        && spec.hit_points.is_finite()
        && (1.0..=1_000_000_000.0).contains(&spec.hit_points)
        && spec.shield.is_finite()
        && (0.0..=spec.hit_points * 1.6).contains(&spec.shield)
        && spec.armor.is_finite()
        && (0.0..=1.0).contains(&spec.armor)
        && spec.max_stagger.is_finite()
        && (0.0..=1_000_000.0).contains(&spec.max_stagger)
        && spec.contact_damage.is_finite()
        && (0.0..=100_000.0).contains(&spec.contact_damage)
}

#[cfg(test)]
fn main_weapon_damage(power: u16) -> f64 {
    MainWeaponStats::new(power, 1).damage_multiplier
}

fn virus_kind_index(kind: VirusId) -> u8 {
    match kind {
        VirusId::Normal => 0,
        VirusId::Fast => 1,
        VirusId::Mid => 2,
        VirusId::Slow => 3,
        VirusId::Tadpole => 4,
        VirusId::Fan => 5,
        VirusId::Spore => 6,
        VirusId::Vampire => 7,
        VirusId::Berserk => 8,
        VirusId::Explode => 9,
        VirusId::Charger => 10,
        VirusId::Magnet => 11,
        VirusId::Reflector => 12,
        VirusId::Frost => 13,
        VirusId::Track => 14,
        VirusId::Shield => 15,
        VirusId::Ghost => 16,
        VirusId::Devourer => 17,
        VirusId::Healer => 18,
        VirusId::Split => 19,
        VirusId::Summoner => 20,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        main_weapon_damage, AbilityKind, AbilityPhaseState, EnemyRank, ShipPool, ShipSpec,
        VirusPool, VirusSpec,
    };
    use crate::{FrameInput, MoveIntent, Vec2};
    use starsweep_content::VirusId;

    #[test]
    fn default_ship_is_centered_in_the_lower_fire_lane() {
        let spec = ShipSpec::default();
        assert_eq!(spec.position, Vec2::new(225.0, 656.0));
        assert!(spec.main_rate <= 120);
    }

    #[test]
    fn spawned_ship_clamps_to_screen_and_gets_full_health_and_lives() {
        let mut ships = ShipPool::new();
        let id = ships
            .spawn(ShipSpec {
                position: Vec2::new(-10.0, 0.0),
                ..ShipSpec::default()
            })
            .unwrap();
        let ship = ships.ship(id).unwrap();
        assert_eq!(ship.position, Vec2::new(8.0, 360.0));
        assert_eq!(ship.lives, 3);
        assert_eq!(ship.hit_points, ship.max_hit_points);
    }

    #[test]
    fn invalid_ship_stats_are_rejected_before_allocation() {
        for invalid in [
            ShipSpec {
                position: Vec2::new(f32::NAN, 0.0),
                ..ShipSpec::default()
            },
            ShipSpec {
                speed: f32::INFINITY,
                ..ShipSpec::default()
            },
            ShipSpec {
                radius: 0.0,
                ..ShipSpec::default()
            },
            ShipSpec {
                lives: 0,
                ..ShipSpec::default()
            },
            ShipSpec {
                hit_points: f64::NAN,
                ..ShipSpec::default()
            },
            ShipSpec {
                max_shield: f64::INFINITY,
                ..ShipSpec::default()
            },
            ShipSpec {
                main_power: 0,
                ..ShipSpec::default()
            },
            ShipSpec {
                main_rate: 0,
                ..ShipSpec::default()
            },
        ] {
            let mut ships = ShipPool::new();
            assert!(ships.spawn(invalid).is_err());
            assert_eq!(ships.slots.len(), 0);
        }
    }

    #[test]
    fn ship_movement_normalizes_diagonals_and_stays_inside_logical_lane() {
        let mut ships = ShipPool::new();
        let id = ships.spawn(ShipSpec::default()).unwrap();
        let mut input = FrameInput::default();
        input.pilots[0].movement = MoveIntent::Axis(Vec2::new(1.0, 1.0));
        for _ in 0..20 {
            ships.move_all(&input);
        }
        let moved = ships.ship(id).unwrap();
        assert!((moved.position.x - 225.0 - 305.0 / (3.0 * 2.0_f32.sqrt())).abs() < 0.1);
        assert!((moved.position.y - 656.0 - 305.0 / (3.0 * 2.0_f32.sqrt())).abs() < 0.1);
    }

    #[test]
    fn pointer_movement_is_speed_limited_not_a_teleport() {
        let mut ships = ShipPool::new();
        let id = ships.spawn(ShipSpec::default()).unwrap();
        let mut input = FrameInput::default();
        input.pilots[0].movement = MoveIntent::Pointer(Vec2::ZERO);
        ships.move_all(&input);
        assert!(
            (ships
                .ship(id)
                .unwrap()
                .position
                .distance(Vec2::new(225.0, 656.0))
                - 305.0 / 60.0)
                .abs()
                < 0.001
        );
    }

    #[test]
    fn ship_velocity_is_derived_from_the_clamped_displacement() {
        let mut ships = ShipPool::new();
        let id = ships
            .spawn(ShipSpec {
                position: Vec2::new(441.0, 500.0),
                ..ShipSpec::default()
            })
            .unwrap();
        let mut input = FrameInput::default();
        input.pilots[0].movement = MoveIntent::Axis(Vec2::new(1.0, 0.0));
        ships.move_all(&input);
        assert!((ships.ship(id).unwrap().velocity.x - 60.0).abs() < 0.001);
    }

    #[test]
    fn rate_clock_uses_fixed_seconds_and_applies_upgrade_and_overdrive_rates() {
        let mut ships = ShipPool::new();
        let id = ships
            .spawn(ShipSpec {
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let base_shots: u32 = (0..60)
            .map(|_| ships.aim_fire(usize::from(id.index), 10_000))
            .sum();
        assert_eq!(base_shots, 8);

        let overdrive = ships
            .spawn(ShipSpec {
                main_rate: 1,
                ..ShipSpec::default()
            })
            .unwrap();
        let boosted_shots: u32 = (0..60)
            .map(|_| ships.aim_fire(usize::from(overdrive.index), 15_000))
            .sum();
        assert_eq!(boosted_shots, 12);

        let fast = ships
            .spawn(ShipSpec {
                main_rate: 120,
                ..ShipSpec::default()
            })
            .unwrap();
        let upgraded_shots: u32 = (0..60)
            .map(|_| ships.aim_fire(usize::from(fast.index), 10_000))
            .sum();
        assert_eq!(upgraded_shots, 22);
    }

    #[test]
    fn main_power_increases_damage_without_dividing_out_weapon_effects() {
        for power in 1..2_700 {
            assert!(main_weapon_damage(power + 1) > main_weapon_damage(power));
        }
        assert!((main_weapon_damage(2) / main_weapon_damage(1) - 1.0526).abs() < 1.0e-12);
        assert!(main_weapon_damage(2_700).is_finite());
    }

    #[test]
    fn ship_pool_saturates_at_ten_and_reuses_slots_after_removal() {
        let mut ships = ShipPool::new();
        let ids: Vec<_> = (0..10)
            .map(|_| ships.spawn(ShipSpec::default()).unwrap())
            .collect();
        assert!(ships.spawn(ShipSpec::default()).is_err());
        assert!(ships.slots.remove(ids[4]));
        let replacement = ships.spawn(ShipSpec::default()).unwrap();
        assert_eq!(replacement.index, ids[4].index);
        assert_ne!(replacement.generation, ids[4].generation);
        assert!(ships.ship(ids[4]).is_none());
    }

    #[test]
    fn virus_spawn_requires_readable_upper_half_arena_entry() {
        let mut viruses = VirusPool::new();
        let mut spec = VirusSpec::normal(VirusId::Fast, Vec2::new(225.0, 360.0));
        assert!(viruses.spawn(spec).is_ok());
        for y in [-1.0, 360.01, f32::NAN] {
            spec.position.y = y;
            assert!(viruses.spawn(spec).is_err());
        }
        assert_eq!(viruses.slots.len(), 1);
    }

    #[test]
    fn virus_stats_reject_nan_infinite_excessive_or_zero_values() {
        for invalid in [
            VirusSpec {
                position: Vec2::new(20.0, f32::INFINITY),
                ..VirusSpec::normal(VirusId::Normal, Vec2::ZERO)
            },
            VirusSpec {
                velocity: Vec2::new(f32::INFINITY, 0.0),
                ..VirusSpec::normal(VirusId::Normal, Vec2::ZERO)
            },
            VirusSpec {
                radius: 0.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::ZERO)
            },
            VirusSpec {
                hit_points: 0.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::ZERO)
            },
            VirusSpec {
                shield: 1.0,
                hit_points: 0.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::ZERO)
            },
            VirusSpec {
                armor: 1.01,
                ..VirusSpec::normal(VirusId::Normal, Vec2::ZERO)
            },
            VirusSpec {
                contact_damage: f64::NAN,
                ..VirusSpec::normal(VirusId::Normal, Vec2::ZERO)
            },
        ] {
            let mut viruses = VirusPool::new();
            assert!(viruses.spawn(invalid).is_err());
        }
    }

    #[test]
    fn virus_view_preserves_rank_resources_and_generation_handle() {
        let mut viruses = VirusPool::new();
        let id = viruses
            .spawn(VirusSpec {
                kind: VirusId::Summoner,
                rank: EnemyRank::Boss,
                position: Vec2::new(225.0, 200.0),
                velocity: Vec2::new(12.0, 5.0),
                radius: 132.0,
                hit_points: 25_000.0,
                shield: 10_000.0,
                max_stagger: 5_000.0,
                armor: 0.75,
                contact_damage: 100.0,
                split_level: 0,
                lifespan_ticks: None,
                summon_gate: false,
            })
            .unwrap();
        viruses.ability[id.index()].phase = AbilityPhaseState::Telegraph;
        viruses.ability[id.index()].timer_ticks = 48;
        viruses.ability[id.index()].target_position = Vec2::new(210.0, 310.0);
        viruses.ability[id.index()].dash_velocity = Vec2::new(180.0, -40.0);
        viruses.infected[id.index()] = true;
        let view = viruses.view(id).unwrap();
        assert_eq!(view.rank, EnemyRank::Boss);
        assert_eq!(view.kind, VirusId::Summoner);
        assert_eq!(view.shield, 10_000.0);
        assert_eq!(view.max_stagger, 5_000.0);
        assert_eq!(view.velocity, Vec2::new(12.0, 5.0));
        assert_eq!(view.ability_phase, AbilityPhaseState::Telegraph);
        assert_eq!(view.ability_kind, AbilityKind::SummonGate);
        assert_eq!(view.ability_radius, 90.0);
        assert_eq!(view.ability_ticks_remaining, 48);
        assert_eq!(view.ability_target, Vec2::new(210.0, 310.0));
        assert_eq!(view.ability_dash_velocity, Vec2::new(180.0, -40.0));
        assert!(view.infected);
    }
}
