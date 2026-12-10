use starsweep_boss::{PatternKind, SafeLane};
use starsweep_combat::Element;

use crate::hash::StateHasher;
use crate::{EntityId, Slots, SpawnError, Vec2, ARENA_H, ARENA_W, DT, MAX_SHIPS};

pub const MAX_PROJECTILES: usize = 4_096;
pub const MAX_ENEMY_ORBS: usize = 1_024;

const MAX_ORDNANCE_SPEED: f32 = 6_000.0;
const MAX_ORDNANCE_RADIUS: f32 = 32.0;
const MAX_PLAYER_PROJECTILE_DAMAGE: f64 = 1.0e100;
const MAX_ENEMY_ORB_DAMAGE: f64 = 100_000.0;
const BOSS_LANE_CLEARANCE: f32 = 0.5;
#[cfg(test)]
const HOMING_TURN_SIN: f32 = 0.022_048;
const DELAYED_BURST_DELAY: u64 = 18;
const DELAYED_BURST_RAMP: u64 = 24;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProjectileSpec {
    pub position: Vec2,
    pub velocity: Vec2,
    pub radius: f32,
    pub owner: u8,
    pub damage: f64,
    pub element: Option<Element>,
    pub hit_limit: Option<u8>,
    pub wall_bounces: Option<u16>,
    pub armor_piercing: bool,
    pub lifespan: Option<u32>,
    pub homing_target: Option<Vec2>,
    pub homing_turn_permille: u16,
    pub ricochet_split_every: u8,
    pub ricochet_child_damage_permille: u16,
    /// Gains a small amount of speed and radius each time the projectile hits a wall.
    pub momentum_refraction: bool,
    /// Spawns a four-missile cluster after the projectile's first target impact.
    pub impact_cluster: bool,
    /// Creates a localized lightning strike after the projectile kills a target.
    pub lightning_on_kill: bool,
    pub weapon_id: Option<u8>,
}

impl Default for ProjectileSpec {
    fn default() -> Self {
        Self {
            position: Vec2::ZERO,
            velocity: Vec2::new(0.0, -680.0),
            radius: 3.0,
            owner: 0,
            damage: 10.0,
            element: None,
            hit_limit: Some(1),
            wall_bounces: Some(0),
            armor_piercing: false,
            lifespan: Some(120),
            homing_target: None,
            homing_turn_permille: 0,
            ricochet_split_every: 0,
            ricochet_child_damage_permille: 0,
            momentum_refraction: false,
            impact_cluster: false,
            lightning_on_kill: false,
            weapon_id: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnemyOrbSpec {
    pub position: Vec2,
    pub velocity: Vec2,
    pub radius: f32,
    pub lifespan: Option<u32>,
    pub damage: f64,
}

/// Compact read-only snapshot of a live friendly projectile for presentation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProjectileView {
    pub previous_position: Vec2,
    pub position: Vec2,
    pub velocity: Vec2,
    pub radius: f32,
    pub owner: u8,
    pub weapon_id: Option<u8>,
    pub element: Option<Element>,
}

#[derive(Clone, Copy)]
struct BossOrbTag {
    id: EntityId,
    owner: EntityId,
    pattern: PatternKind,
    lane: SafeLane,
    spawned_at: u64,
    authored_speed: f32,
}

impl Default for EnemyOrbSpec {
    fn default() -> Self {
        Self {
            position: Vec2::ZERO,
            velocity: Vec2::new(0.0, 175.0),
            radius: 5.0,
            lifespan: Some(360),
            damage: 25.0,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct RecentHits {
    stamps: [u64; 8],
    next: u8,
    count: u8,
}

impl RecentHits {
    fn packed(id: EntityId) -> u32 {
        (u32::from(id.generation) << 16) | u32::from(id.index)
    }

    pub(crate) fn blocked(&self, id: EntityId, tick: u64, cooldown: u32) -> bool {
        self.stamps[..usize::from(self.count)].iter().any(|stamp| {
            *stamp as u32 == Self::packed(id)
                && (tick as u32).wrapping_sub((stamp >> 32) as u32) < cooldown
        })
    }

    pub(crate) fn record(&mut self, id: EntityId, tick: u64) {
        self.stamps[usize::from(self.next)] = (tick << 32) | u64::from(Self::packed(id));
        self.next = (self.next + 1) % self.stamps.len() as u8;
        self.count = (self.count + 1).min(self.stamps.len() as u8);
    }

    fn write_state(&self, hash: &mut StateHasher) {
        hash.bytes(&[self.next, self.count]);
        self.stamps[..usize::from(self.count)]
            .iter()
            .for_each(|stamp| hash.word(*stamp));
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct TraceLeg {
    pub(crate) start: Vec2,
    pub(crate) end: Vec2,
    pub(crate) time_start: f32,
    pub(crate) time_end: f32,
}

pub(crate) const MAX_TRACE_LEGS: usize = 3;

#[derive(Clone, Copy, Default)]
pub(crate) struct Trace {
    legs: [TraceLeg; MAX_TRACE_LEGS],
    len: u8,
    bounds_min: Vec2,
    bounds_max: Vec2,
}

impl Trace {
    fn stationary(position: Vec2) -> Self {
        let mut trace = Self::default();
        trace.push(position, position, 0.0, 1.0);
        trace
    }

    fn push(&mut self, start: Vec2, end: Vec2, time_start: f32, time_end: f32) {
        let leg_min = start.component_min(end);
        let leg_max = start.component_max(end);
        if self.len == 0 {
            self.bounds_min = leg_min;
            self.bounds_max = leg_max;
        } else {
            self.bounds_min = self.bounds_min.component_min(leg_min);
            self.bounds_max = self.bounds_max.component_max(leg_max);
        }
        self.legs[usize::from(self.len)] = TraceLeg {
            start,
            end,
            time_start,
            time_end,
        };
        self.len += 1;
    }

    pub(crate) fn legs(&self) -> &[TraceLeg] {
        &self.legs[..usize::from(self.len)]
    }

    pub(crate) fn overlaps_expanded_bounds(
        &self,
        bounds_min: Vec2,
        bounds_max: Vec2,
        padding: f32,
    ) -> bool {
        self.len > 0
            && self.bounds_max.x + padding >= bounds_min.x
            && self.bounds_min.x - padding <= bounds_max.x
            && self.bounds_max.y + padding >= bounds_min.y
            && self.bounds_min.y - padding <= bounds_max.y
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Shot {
    pub(crate) damage: f64,
    pub(crate) expires_at: Option<u64>,
    pub(crate) element: Option<Element>,
    pub(crate) armor_piercing: bool,
    pub(crate) homing_target: Option<Vec2>,
    pub(crate) homing_turn_permille: u16,
    pub(crate) owner: u8,
    pub(crate) hit_limit: Option<u8>,
    pub(crate) hit_count: u32,
    pub(crate) bounces: Option<u16>,
    pub(crate) ricochet_split_every: u8,
    pub(crate) ricochet_child_damage_permille: u16,
    pub(crate) momentum_refraction: bool,
    pub(crate) impact_cluster: bool,
    pub(crate) lightning_on_kill: bool,
    pub(crate) ricochet_speed_cap: f32,
    pub(crate) ricochet_radius_cap: f32,
    pub(crate) ricochet_bounces_total: u32,
    pub(crate) ricochet_splits_done: u32,
    pub(crate) ricochet_damage_permille: u16,
    pub(crate) weapon_id: u8,
    pub(crate) recent: RecentHits,
}

#[derive(Clone)]
pub(crate) struct ProjectilePool {
    pub(crate) slots: Slots<MAX_PROJECTILES>,
    ricochet_split_count: usize,
    pub(crate) current: Box<[Vec2]>,
    pub(crate) previous: Box<[Vec2]>,
    pub(crate) velocity: Box<[Vec2]>,
    pub(crate) radius: Box<[f32]>,
    pub(crate) shots: Box<[Shot]>,
    pub(crate) traces: Box<[Trace]>,
}

impl ProjectilePool {
    pub(crate) fn new() -> Self {
        Self {
            slots: Slots::new(),
            ricochet_split_count: 0,
            current: vec![Vec2::ZERO; MAX_PROJECTILES].into_boxed_slice(),
            previous: vec![Vec2::ZERO; MAX_PROJECTILES].into_boxed_slice(),
            velocity: vec![Vec2::ZERO; MAX_PROJECTILES].into_boxed_slice(),
            radius: vec![0.0; MAX_PROJECTILES].into_boxed_slice(),
            shots: vec![Shot::default(); MAX_PROJECTILES].into_boxed_slice(),
            traces: vec![Trace::default(); MAX_PROJECTILES].into_boxed_slice(),
        }
    }

    pub(crate) fn spawn(
        &mut self,
        spec: ProjectileSpec,
        tick: u64,
    ) -> Result<EntityId, SpawnError> {
        if !valid_ordnance(spec.position, spec.velocity, spec.radius, spec.lifespan)
            || usize::from(spec.owner) >= MAX_SHIPS
            || !spec.damage.is_finite()
            || spec.damage <= 0.0
            || spec.damage > MAX_PLAYER_PROJECTILE_DAMAGE
            || spec.hit_limit == Some(0)
            || spec.wall_bounces.is_some_and(|bounces| bounces != 0)
                && outside_walls(spec.position, spec.radius)
        {
            return Err(SpawnError::Invalid);
        }
        let id = self.slots.insert().ok_or(SpawnError::Capacity)?;
        let slot = usize::from(id.index);
        self.current[slot] = spec.position;
        self.previous[slot] = spec.position;
        self.velocity[slot] = spec.velocity;
        self.radius[slot] = spec.radius;
        self.shots[slot] = Shot {
            damage: spec.damage,
            expires_at: spec
                .lifespan
                .map(|lifespan| tick.saturating_add(u64::from(lifespan))),
            element: spec.element,
            armor_piercing: spec.armor_piercing,
            homing_target: spec.homing_target.filter(|target| target.is_finite()),
            homing_turn_permille: spec.homing_turn_permille.min(500),
            owner: spec.owner,
            hit_limit: spec.hit_limit,
            hit_count: 0,
            bounces: spec.wall_bounces,
            ricochet_split_every: spec.ricochet_split_every.min(32),
            ricochet_child_damage_permille: spec.ricochet_child_damage_permille.min(1_000),
            momentum_refraction: spec.momentum_refraction,
            impact_cluster: spec.impact_cluster,
            lightning_on_kill: spec.lightning_on_kill,
            ricochet_speed_cap: spec.velocity.length() * 1.25,
            ricochet_radius_cap: spec.radius * 1.15,
            ricochet_bounces_total: 0,
            ricochet_splits_done: 0,
            ricochet_damage_permille: 1_000,
            weapon_id: spec.weapon_id.unwrap_or(u8::MAX),
            recent: RecentHits::default(),
        };
        if self.shots[slot].ricochet_split_every > 0 {
            self.ricochet_split_count += 1;
        }
        self.traces[slot] =
            if spec.velocity == Vec2::ZERO && !spec.homing_target.is_some_and(Vec2::is_finite) {
                // An inert projectile's swept trace is immutable for its entire
                // lifetime. Seed it at spawn so the hot per-tick path can leave it
                // untouched instead of rewriting the same leg thousands of times.
                Trace::stationary(spec.position)
            } else {
                Trace::default()
            };
        Ok(id)
    }

    pub(crate) fn has_ricochet_split_projectiles(&self) -> bool {
        self.ricochet_split_count > 0
    }

    pub(crate) fn remove(&mut self, id: EntityId) -> bool {
        if !self.slots.contains(id) {
            return false;
        }
        if self.shots[id.index()].ricochet_split_every > 0 {
            self.ricochet_split_count -= 1;
        }
        self.slots.remove(id)
    }

    pub(crate) fn step(&mut self) {
        for &slot in self.slots.indices() {
            let slot = usize::from(slot);
            if self.velocity[slot] == Vec2::ZERO && self.shots[slot].homing_target.is_none() {
                // These projectiles have been stationary since spawn. Their
                // current/previous positions and degenerate trace remain
                // identical, so avoid touching three SoA fields every tick.
                continue;
            }
            let start = self.current[slot];
            self.previous[slot] = start;
            let mut velocity = self.velocity[slot];
            let momentum_refraction = self.shots[slot].momentum_refraction;
            let speed_cap = self.shots[slot].ricochet_speed_cap;
            let radius_cap = self.shots[slot].ricochet_radius_cap;
            let mut radius = self.radius[slot];
            if let Some(target) = self.shots[slot].homing_target {
                velocity = home_toward(
                    velocity,
                    target - start,
                    self.shots[slot].homing_turn_permille,
                );
            }
            let bounces = &mut self.shots[slot].bounces;
            let bounces_total = &mut self.shots[slot].ricochet_bounces_total;
            let ricochet_damage = &mut self.shots[slot].ricochet_damage_permille;
            let trace = &mut self.traces[slot];
            trace.len = 0;
            self.current[slot] = if *bounces == Some(0) {
                let end = start + velocity * DT;
                trace.push(start, end, 0.0, 1.0);
                end
            } else {
                ricochet_trace(
                    RicochetTraceState {
                        start,
                        velocity: &mut velocity,
                        radius: &mut radius,
                        bounces,
                        bounces_total,
                        ricochet_damage,
                        momentum_refraction,
                        speed_cap,
                        radius_cap,
                    },
                    trace,
                )
            };
            self.velocity[slot] = velocity;
            self.radius[slot] = radius;
        }
    }

    pub(crate) fn expired(&self, slot: usize, tick: u64) -> bool {
        self.shots[slot]
            .expires_at
            .is_some_and(|expires| tick >= expires)
            || self.shots[slot].bounces == Some(0)
                && beyond_border(self.current[slot], self.radius[slot])
    }

    pub(crate) fn write_state(&self, hash: &mut StateHasher) {
        self.slots
            .write_state(|word| hash.bytes(&word.to_le_bytes()));
        for &slot in self.slots.indices() {
            let slot = usize::from(slot);
            let shot = &self.shots[slot];
            hash.point(self.current[slot]);
            hash.point(self.velocity[slot]);
            hash.scalar(self.radius[slot]);
            hash.real(shot.damage);
            hash.word(shot.expires_at.unwrap_or(u64::MAX));
            hash.bytes(&[
                shot.owner,
                shot.hit_limit.unwrap_or(u8::MAX),
                u8::from(shot.armor_piercing),
                shot.homing_turn_permille as u8,
            ]);
            hash.bytes(&[u8::from(shot.homing_target.is_some())]);
            hash.point(shot.homing_target.unwrap_or(Vec2::ZERO));
            hash.word(u64::from(shot.hit_count));
            hash.word(u64::from(shot.bounces.unwrap_or(u16::MAX)));
            hash.bytes(&[shot.ricochet_split_every]);
            hash.bytes(&shot.ricochet_child_damage_permille.to_le_bytes());
            hash.bytes(&[
                u8::from(shot.momentum_refraction),
                u8::from(shot.impact_cluster),
                u8::from(shot.lightning_on_kill),
            ]);
            hash.scalar(shot.ricochet_speed_cap);
            hash.scalar(shot.ricochet_radius_cap);
            hash.word(u64::from(shot.ricochet_bounces_total));
            hash.word(u64::from(shot.ricochet_splits_done));
            hash.bytes(&shot.ricochet_damage_permille.to_le_bytes());
            hash.bytes(&[shot.weapon_id]);
            hash.bytes(&[shot.element.map_or(0, |element| element as u8 + 1)]);
            shot.recent.write_state(hash);
        }
    }
}

#[derive(Clone)]
pub(crate) struct EnemyOrbPool {
    pub(crate) slots: Slots<MAX_ENEMY_ORBS>,
    pub(crate) current: Box<[Vec2]>,
    pub(crate) previous: Box<[Vec2]>,
    pub(crate) velocity: Box<[Vec2]>,
    pub(crate) radius: Box<[f32]>,
    expires_at: Box<[Option<u64>]>,
    pub(crate) slow_ticks: Box<[u16]>,
    pub(crate) slow_speed_permille: Box<[u16]>,
    pub(crate) damage: Box<[f64]>,
    boss_tags: Box<[Option<BossOrbTag>]>,
    boss_entries: Box<[EntityId]>,
    boss_count: usize,
}

impl EnemyOrbPool {
    pub(crate) fn new() -> Self {
        Self {
            slots: Slots::new(),
            current: vec![Vec2::ZERO; MAX_ENEMY_ORBS].into_boxed_slice(),
            previous: vec![Vec2::ZERO; MAX_ENEMY_ORBS].into_boxed_slice(),
            velocity: vec![Vec2::ZERO; MAX_ENEMY_ORBS].into_boxed_slice(),
            radius: vec![0.0; MAX_ENEMY_ORBS].into_boxed_slice(),
            expires_at: vec![None; MAX_ENEMY_ORBS].into_boxed_slice(),
            slow_ticks: vec![0; MAX_ENEMY_ORBS].into_boxed_slice(),
            slow_speed_permille: vec![550; MAX_ENEMY_ORBS].into_boxed_slice(),
            damage: vec![0.0; MAX_ENEMY_ORBS].into_boxed_slice(),
            boss_tags: vec![None; MAX_ENEMY_ORBS].into_boxed_slice(),
            boss_entries: vec![
                EntityId {
                    index: 0,
                    generation: 0
                };
                MAX_ENEMY_ORBS
            ]
            .into_boxed_slice(),
            boss_count: 0,
        }
    }

    pub(crate) fn spawn(&mut self, spec: EnemyOrbSpec, tick: u64) -> Result<EntityId, SpawnError> {
        if !valid_ordnance(spec.position, spec.velocity, spec.radius, spec.lifespan) {
            return Err(SpawnError::Invalid);
        }
        if !spec.damage.is_finite() || spec.damage <= 0.0 || spec.damage > MAX_ENEMY_ORB_DAMAGE {
            return Err(SpawnError::Invalid);
        }
        let id = self.slots.insert().ok_or(SpawnError::Capacity)?;
        let slot = usize::from(id.index);
        self.current[slot] = spec.position;
        self.previous[slot] = spec.position;
        self.velocity[slot] = spec.velocity;
        self.radius[slot] = spec.radius;
        self.expires_at[slot] = spec
            .lifespan
            .map(|lifespan| tick.saturating_add(u64::from(lifespan)));
        self.damage[slot] = spec.damage;
        self.slow_ticks[slot] = 0;
        self.slow_speed_permille[slot] = 550;
        self.boss_tags[slot] = None;
        Ok(id)
    }

    pub(crate) fn spawn_boss(
        &mut self,
        spec: EnemyOrbSpec,
        owner: EntityId,
        pattern: PatternKind,
        lane: SafeLane,
        tick: u64,
    ) -> Result<EntityId, SpawnError> {
        self.prune_boss_entries();
        if !valid_ordnance(spec.position, spec.velocity, spec.radius, spec.lifespan)
            || !spec.damage.is_finite()
            || spec.damage <= 0.0
            || spec.damage > MAX_ENEMY_ORB_DAMAGE
            || !valid_safe_lane(lane)
        {
            return Err(SpawnError::Invalid);
        }
        let Some(position) =
            safe_lane_spawn_position(spec.position, spec.velocity, spec.radius, lane)
        else {
            return Err(SpawnError::Invalid);
        };
        let id = self.slots.insert().ok_or(SpawnError::Capacity)?;
        let slot = usize::from(id.index);
        self.current[slot] = position;
        self.previous[slot] = position;
        self.velocity[slot] = spec.velocity;
        self.radius[slot] = spec.radius;
        self.expires_at[slot] = spec
            .lifespan
            .map(|lifespan| tick.saturating_add(u64::from(lifespan)));
        self.damage[slot] = spec.damage;
        self.slow_ticks[slot] = 0;
        self.slow_speed_permille[slot] = 550;
        self.boss_tags[slot] = Some(BossOrbTag {
            id,
            owner,
            pattern,
            lane,
            spawned_at: tick,
            authored_speed: spec.velocity.length(),
        });
        self.boss_entries[self.boss_count] = id;
        self.boss_count += 1;
        Ok(id)
    }

    pub(crate) fn step(&mut self) {
        for &slot in self.slots.indices() {
            let slot = usize::from(slot);
            self.previous[slot] = self.current[slot];
            if self.velocity[slot] == Vec2::ZERO {
                if self.slow_ticks[slot] > 0 {
                    self.slow_ticks[slot] -= 1;
                } else {
                    self.slow_speed_permille[slot] = 550;
                }
                continue;
            }
            let factor = if self.slow_ticks[slot] > 0 {
                self.slow_ticks[slot] -= 1;
                f32::from(self.slow_speed_permille[slot]) / 1_000.0
            } else {
                self.slow_speed_permille[slot] = 550;
                1.0
            };
            self.current[slot] += self.velocity[slot] * (DT * factor);
        }
    }

    pub(crate) fn step_boss(&mut self, target: Vec2, tick: u64) {
        let mut ordinal = 0;
        while ordinal < self.boss_count {
            let id = self.boss_entries[ordinal];
            let slot = usize::from(id.index);
            let tag = self.boss_tags[slot];
            if !self.slots.contains(id) || tag.is_none_or(|tag| tag.id != id) {
                if tag.is_some_and(|tag| tag.id == id) {
                    self.boss_tags[slot] = None;
                }
                self.remove_boss_entry(ordinal);
                continue;
            }
            let tag = tag.expect("boss tag was checked");
            if tag.pattern == PatternKind::RefractingWall {
                let mut end = self.current[slot];
                let mut velocity = self.velocity[slot];
                refract_arena_walls(&mut end, &mut velocity, self.radius[slot]);
                constrain_to_safe_lane(
                    self.previous[slot],
                    &mut end,
                    &mut velocity,
                    self.radius[slot],
                    tag.lane,
                    true,
                );
                self.current[slot] = end;
                self.velocity[slot] = velocity.clamp_length(MAX_ORDNANCE_SPEED);
                if self.expires_at[slot].is_some_and(|expires| tick >= expires) {
                    self.slots.remove(id);
                    self.boss_tags[slot] = None;
                    self.remove_boss_entry(ordinal);
                    continue;
                }
                ordinal += 1;
                continue;
            }
            if self.expired(slot, tick) {
                self.slots.remove(id);
                self.boss_tags[slot] = None;
                self.remove_boss_entry(ordinal);
                continue;
            }

            let age = tick.saturating_sub(tag.spawned_at);
            if age == 0 {
                ordinal += 1;
                continue;
            }

            let previous_velocity = self.velocity[slot];
            let movement_scale =
                motion_scale(self.current[slot] - self.previous[slot], previous_velocity);
            let mut velocity = previous_velocity;
            match tag.pattern {
                PatternKind::HomingOrbs if target.is_finite() => {
                    velocity = home_toward(velocity, target - self.previous[slot], 63);
                }
                PatternKind::GravityArc if target.is_finite() => {
                    let horizontal = (target.x - self.previous[slot].x).clamp(-260.0, 260.0);
                    velocity += Vec2::new(horizontal * 0.45, 280.0) * DT;
                }
                PatternKind::BlackHolePull if target.is_finite() => {
                    let toward = (target - self.previous[slot]).normalized();
                    velocity += toward * (420.0 * DT);
                }
                PatternKind::DelayedBurst if age >= DELAYED_BURST_DELAY => {
                    let ramp = age
                        .saturating_sub(DELAYED_BURST_DELAY)
                        .min(DELAYED_BURST_RAMP) as f32
                        / DELAYED_BURST_RAMP as f32;
                    let speed = (tag.authored_speed * (1.0 + 1.5 * ramp)).min(MAX_ORDNANCE_SPEED);
                    let direction = velocity.normalized();
                    if direction != Vec2::ZERO {
                        velocity = direction * speed;
                    }
                }
                _ => {}
            }
            velocity = velocity.clamp_length(MAX_ORDNANCE_SPEED);
            let start = self.previous[slot];
            let mut end = start + velocity * (DT * movement_scale);
            if tag.pattern == PatternKind::RefractingWall {
                refract_arena_walls(&mut end, &mut velocity, self.radius[slot]);
            }
            #[cfg(test)]
            if tag.pattern == PatternKind::RefractingWall {
                eprintln!(
                    "post_wall end={end:?} velocity={velocity:?} radius={}",
                    self.radius[slot]
                );
            }
            constrain_to_safe_lane(
                start,
                &mut end,
                &mut velocity,
                self.radius[slot],
                tag.lane,
                tag.pattern == PatternKind::RefractingWall,
            );
            velocity = velocity.clamp_length(MAX_ORDNANCE_SPEED);
            self.current[slot] = end;
            self.velocity[slot] = velocity;
            ordinal += 1;
        }
    }

    pub(crate) fn cancel_boss(&mut self, owner: EntityId) {
        let mut ordinal = 0;
        while ordinal < self.boss_count {
            let id = self.boss_entries[ordinal];
            let slot = usize::from(id.index);
            let tag = self.boss_tags[slot];
            if !self.slots.contains(id) || tag.is_none_or(|tag| tag.id != id) {
                if tag.is_some_and(|tag| tag.id == id) {
                    self.boss_tags[slot] = None;
                }
                self.remove_boss_entry(ordinal);
            } else if tag.is_some_and(|tag| tag.owner == owner) {
                self.slots.remove(id);
                self.boss_tags[slot] = None;
                self.remove_boss_entry(ordinal);
            } else {
                ordinal += 1;
            }
        }
    }

    /// Removes every live hostile orb for a cinematic screen-clear transition.
    pub(crate) fn clear_all(&mut self) -> usize {
        let removed = self.slots.len();
        while let Some(slot) = self.slots.indices().first().copied() {
            if let Some(id) = self.slots.id_at(usize::from(slot)) {
                self.slots.remove(id);
            }
        }
        self.boss_tags.fill(None);
        self.boss_entries.fill(EntityId {
            index: u16::MAX,
            generation: u16::MAX,
        });
        self.boss_count = 0;
        removed
    }

    pub(crate) fn protect_lane(
        &self,
        slot: usize,
        ship_prev: Vec2,
        ship_curr: Vec2,
        ship_radius: f32,
    ) -> bool {
        let Some(tag) = self.boss_tags.get(slot).copied().flatten() else {
            return false;
        };
        if self.slots.id_at(slot) != Some(tag.id)
            || !ship_prev.is_finite()
            || !ship_curr.is_finite()
            || !ship_radius.is_finite()
            || ship_radius <= 0.0
            || !valid_safe_lane(tag.lane)
        {
            return false;
        }

        let left = tag.lane.center_x - tag.lane.half_width;
        let right = tag.lane.center_x + tag.lane.half_width;
        let ship_left = ship_prev.x.min(ship_curr.x) - ship_radius;
        let ship_right = ship_prev.x.max(ship_curr.x) + ship_radius;
        if ship_left < left || ship_right > right {
            return false;
        }

        let orb_left = self.previous[slot].x.min(self.current[slot].x) - self.radius[slot];
        let orb_right = self.previous[slot].x.max(self.current[slot].x) + self.radius[slot];
        orb_right < left || orb_left > right
    }

    pub(crate) fn is_boss_orb(&self, slot: usize) -> bool {
        self.boss_tags
            .get(slot)
            .copied()
            .flatten()
            .is_some_and(|tag| self.slots.id_at(slot) == Some(tag.id))
    }

    pub(crate) fn intersect_boss_lanes(&self, left: &mut f32, right: &mut f32) {
        for &id in &self.boss_entries[..self.boss_count] {
            let slot = usize::from(id.index);
            let Some(tag) = self.boss_tags[slot]
                .filter(|tag| tag.id == id && self.slots.contains(id) && valid_safe_lane(tag.lane))
            else {
                continue;
            };
            *left = left.max(tag.lane.center_x - tag.lane.half_width);
            *right = right.min(tag.lane.center_x + tag.lane.half_width);
        }
    }

    pub(crate) fn expired(&self, slot: usize, tick: u64) -> bool {
        self.expires_at[slot].is_some_and(|expires| tick >= expires)
            || beyond_border(self.current[slot], self.radius[slot])
    }

    pub(crate) fn write_state(&self, hash: &mut StateHasher) {
        self.slots
            .write_state(|word| hash.bytes(&word.to_le_bytes()));
        for &slot in self.slots.indices() {
            let slot = usize::from(slot);
            hash.point(self.current[slot]);
            hash.point(self.velocity[slot]);
            hash.scalar(self.radius[slot]);
            hash.word(self.expires_at[slot].unwrap_or(u64::MAX));
            hash.real(self.damage[slot]);
            hash.bytes(&self.slow_ticks[slot].to_le_bytes());
            hash.bytes(&self.slow_speed_permille[slot].to_le_bytes());
            match self.boss_tags[slot] {
                Some(tag) if self.slots.id_at(slot) == Some(tag.id) => {
                    hash.bytes(&[1, tag.pattern as u8]);
                    hash.bytes(&tag.id.index.to_le_bytes());
                    hash.bytes(&tag.id.generation.to_le_bytes());
                    hash.bytes(&tag.owner.index.to_le_bytes());
                    hash.bytes(&tag.owner.generation.to_le_bytes());
                    hash.scalar(tag.lane.center_x);
                    hash.scalar(tag.lane.half_width);
                    hash.word(tag.spawned_at);
                    hash.scalar(tag.authored_speed);
                }
                _ => hash.bytes(&[0]),
            }
        }
        hash.word(self.boss_count as u64);
        for id in self.boss_entries[..self.boss_count].iter().copied() {
            hash.bytes(&id.index.to_le_bytes());
            hash.bytes(&id.generation.to_le_bytes());
        }
    }

    fn remove_boss_entry(&mut self, ordinal: usize) {
        self.boss_count -= 1;
        self.boss_entries[ordinal] = self.boss_entries[self.boss_count];
    }

    fn prune_boss_entries(&mut self) {
        let mut ordinal = 0;
        while ordinal < self.boss_count {
            let id = self.boss_entries[ordinal];
            let slot = usize::from(id.index);
            let tag = self.boss_tags[slot];
            if !self.slots.contains(id) || tag.is_none_or(|tag| tag.id != id) {
                if tag.is_some_and(|tag| tag.id == id) {
                    self.boss_tags[slot] = None;
                }
                self.remove_boss_entry(ordinal);
            } else {
                ordinal += 1;
            }
        }
    }
}

fn valid_safe_lane(lane: SafeLane) -> bool {
    lane.center_x.is_finite()
        && lane.half_width.is_finite()
        && lane.half_width > 0.0
        && lane.center_x - lane.half_width >= 0.0
        && lane.center_x + lane.half_width <= ARENA_W
}

fn safe_lane_spawn_position(
    position: Vec2,
    velocity: Vec2,
    radius: f32,
    lane: SafeLane,
) -> Option<Vec2> {
    let left = lane.center_x - lane.half_width - radius - BOSS_LANE_CLEARANCE;
    let right = lane.center_x + lane.half_width + radius + BOSS_LANE_CLEARANCE;
    if position.x <= left || position.x >= right {
        return Some(position);
    }
    let left_available = left >= radius;
    let right_available = right <= ARENA_W - radius;
    let x = match (left_available, right_available) {
        (true, true) if (position.x - left).abs() < (right - position.x).abs() => left,
        (true, true) if (position.x - left).abs() > (right - position.x).abs() => right,
        (true, true) if velocity.x > 0.0 => left,
        (true, true) => right,
        (true, false) => left,
        (false, true) => right,
        (false, false) => return None,
    };
    Some(Vec2::new(x, position.y))
}

fn motion_scale(displacement: Vec2, velocity: Vec2) -> f32 {
    let speed_squared = velocity.length_squared();
    if speed_squared <= 1.0e-8 {
        return 1.0;
    }
    let scale = displacement.dot(velocity) / (speed_squared * DT);
    if scale.is_finite() {
        scale.clamp(0.0, 1.0)
    } else {
        1.0
    }
}

fn home_toward(velocity: Vec2, target_delta: Vec2, turn_permille: u16) -> Vec2 {
    let speed = velocity.length();
    let direction = velocity.normalized();
    let desired = target_delta.normalized();
    if speed == 0.0 || direction == Vec2::ZERO || desired == Vec2::ZERO {
        return velocity;
    }
    let angle = f32::from(turn_permille.min(500)) * 0.000_35;
    let turn_sin = angle - angle * angle * angle / 6.0;
    let turn_cos = 1.0 - angle * angle * 0.5;
    let steered = if direction.dot(desired) >= turn_cos {
        desired
    } else {
        let turn_sign = if direction.cross(desired) < 0.0 {
            -1.0
        } else {
            1.0
        };
        Vec2::new(
            turn_cos * direction.x - turn_sign * turn_sin * direction.y,
            turn_sign * turn_sin * direction.x + turn_cos * direction.y,
        )
        .normalized()
    };
    if steered == Vec2::ZERO {
        velocity
    } else {
        steered * speed
    }
}

fn constrain_to_safe_lane(
    start: Vec2,
    end: &mut Vec2,
    velocity: &mut Vec2,
    radius: f32,
    lane: SafeLane,
    refract: bool,
) {
    let left = lane.center_x - lane.half_width - radius - BOSS_LANE_CLEARANCE;
    let right = lane.center_x + lane.half_width + radius + BOSS_LANE_CLEARANCE;
    let boundary = if start.x <= left && end.x > left {
        Some((left, -1.0))
    } else if start.x >= right && end.x < right {
        Some((right, 1.0))
    } else if start.x > left && start.x < right {
        if end.x <= left {
            Some((left, -1.0))
        } else if end.x >= right {
            Some((right, 1.0))
        } else {
            None
        }
    } else {
        None
    };
    let Some((x, away_sign)) = boundary else {
        return;
    };
    let delta_x = end.x - start.x;
    let fraction = if delta_x.abs() > 1.0e-6 {
        ((x - start.x) / delta_x).clamp(0.0, 1.0)
    } else {
        0.0
    };
    *end = start + (*end - start) * fraction;
    end.x = x;
    let incoming_x = velocity.x.abs();
    if refract {
        velocity.x = away_sign * incoming_x * 0.55;
        velocity.y += incoming_x * 0.45;
    } else {
        velocity.x = away_sign * incoming_x;
    }
}

fn refract_arena_walls(end: &mut Vec2, velocity: &mut Vec2, radius: f32) {
    let min_x = radius;
    let max_x = ARENA_W - radius;
    let min_y = radius;
    let max_y = ARENA_H - radius;
    if end.x < min_x {
        end.x = min_x + (min_x - end.x);
        velocity.x = velocity.x.abs() * 0.8;
        velocity.y += velocity.x.abs() * 0.2;
    } else if end.x > max_x {
        end.x = max_x - (end.x - max_x);
        velocity.x = -velocity.x.abs() * 0.8;
        velocity.y += velocity.x.abs() * 0.2;
    }
    if end.y < min_y {
        end.y = min_y + (min_y - end.y);
        velocity.y = velocity.y.abs() * 0.8;
        velocity.x -= velocity.y.abs() * 0.2;
    } else if end.y > max_y {
        end.y = max_y - (end.y - max_y);
        velocity.y = -velocity.y.abs() * 0.8;
        velocity.x += velocity.y.abs() * 0.2;
    }
    *end = end
        .component_min(Vec2::new(max_x, max_y))
        .component_max(Vec2::new(min_x, min_y));
}

fn valid_ordnance(position: Vec2, velocity: Vec2, radius: f32, lifespan: Option<u32>) -> bool {
    (0.0..=MAX_ORDNANCE_RADIUS).contains(&radius)
        && position.is_finite()
        && !beyond_border(position, 160.0)
        && velocity.length_squared() <= MAX_ORDNANCE_SPEED * MAX_ORDNANCE_SPEED
        && lifespan.is_none_or(|ticks| ticks > 0)
}

fn outside_walls(point: Vec2, radius: f32) -> bool {
    point.x < radius || point.x > ARENA_W - radius || point.y < radius || point.y > ARENA_H - radius
}

fn beyond_border(point: Vec2, padding: f32) -> bool {
    point.x < -padding
        || point.x > ARENA_W + padding
        || point.y < -padding
        || point.y > ARENA_H + padding
}

struct RicochetTraceState<'a> {
    start: Vec2,
    velocity: &'a mut Vec2,
    radius: &'a mut f32,
    bounces: &'a mut Option<u16>,
    bounces_total: &'a mut u32,
    ricochet_damage: &'a mut u16,
    momentum_refraction: bool,
    speed_cap: f32,
    radius_cap: f32,
}

fn ricochet_trace(state: RicochetTraceState<'_>, trace: &mut Trace) -> Vec2 {
    let RicochetTraceState {
        mut start,
        velocity,
        radius,
        bounces,
        bounces_total,
        ricochet_damage,
        momentum_refraction,
        speed_cap,
        radius_cap,
    } = state;
    let mut time = 0.0;
    while bounces.is_none_or(|remaining| remaining > 0) && time < 1.0 && trace.len < 2 {
        let delta = *velocity * DT;
        let x_time = wall_time(start.x, delta.x, *radius, ARENA_W - *radius);
        let y_time = wall_time(start.y, delta.y, *radius, ARENA_H - *radius);
        let travel = x_time.min(y_time);
        if travel > 1.0 - time {
            break;
        }
        let mut end = start + delta * travel;
        if x_time == travel {
            end.x = if delta.x > 0.0 {
                ARENA_W - *radius
            } else {
                *radius
            };
            velocity.x = -velocity.x;
        }
        if y_time == travel {
            end.y = if delta.y > 0.0 {
                ARENA_H - *radius
            } else {
                *radius
            };
            velocity.y = -velocity.y;
        }
        trace.push(start, end, time, time + travel);
        time += travel;
        start = end;
        if let Some(remaining) = bounces {
            *remaining -= 1;
        }
        *bounces_total = bounces_total.saturating_add(1);
        // Level-11 momentum refraction is a W1 upgrade. Preserve its larger,
        // faster orb's useful lifetime by reducing less damage per bounce;
        // both paths still decay to the same 8% infinite-stack floor.
        let damage_retention_permille = if momentum_refraction { 900 } else { 850 };
        *ricochet_damage =
            (u32::from(*ricochet_damage) * damage_retention_permille / 1_000).max(80) as u16;
        if momentum_refraction {
            *velocity = *velocity * (speed_cap / velocity.length()).min(1.02);
            *radius = (*radius * 1.005).min(radius_cap);
        }
    }
    let end = start + *velocity * (DT * (1.0 - time));
    trace.push(start, end, time, 1.0);
    end
}

fn wall_time(position: f32, delta: f32, min: f32, max: f32) -> f32 {
    if delta > 0.0 {
        ((max - position) / delta).max(0.0)
    } else if delta < 0.0 {
        ((min - position) / delta).max(0.0)
    } else {
        f32::INFINITY
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_history_sees_generation_and_tick_wrap() {
        let first = EntityId {
            index: 7,
            generation: 11,
        };
        let replacement = EntityId {
            generation: 12,
            ..first
        };
        let mut history = RecentHits::default();
        history.record(first, u64::from(u32::MAX));
        assert!(history.blocked(first, u64::from(u32::MAX) + 2, 3));
        assert!(!history.blocked(first, u64::from(u32::MAX) + 3, 3));
        assert!(!history.blocked(replacement, u64::from(u32::MAX) + 2, 3));
    }

    #[test]
    fn hit_history_is_bounded_and_preserves_recent_contacts() {
        let mut history = RecentHits::default();
        for index in 1..=9 {
            history.record(
                EntityId {
                    index,
                    generation: 0,
                },
                8,
            );
        }
        assert!(!history.blocked(
            EntityId {
                index: 1,
                generation: 0
            },
            9,
            3
        ));
        assert!(history.blocked(
            EntityId {
                index: 9,
                generation: 0
            },
            9,
            3
        ));
    }

    #[test]
    fn stationary_ordnance_keeps_projectile_trace_and_orb_slow_timers() {
        let position = Vec2::new(120.0, 240.0);
        let mut projectiles = ProjectilePool::new();
        let projectile = projectiles
            .spawn(
                ProjectileSpec {
                    position,
                    velocity: Vec2::ZERO,
                    ..ProjectileSpec::default()
                },
                0,
            )
            .unwrap();
        let projectile_slot = usize::from(projectile.index);
        for _ in 0..3 {
            projectiles.step();
            assert_eq!(projectiles.previous[projectile_slot], position);
            assert_eq!(projectiles.current[projectile_slot], position);
            let trace = projectiles.traces[projectile_slot].legs();
            assert_eq!(trace.len(), 1);
            assert_eq!(trace[0].start, position);
            assert_eq!(trace[0].end, position);
            assert_eq!(trace[0].time_start, 0.0);
            assert_eq!(trace[0].time_end, 1.0);
        }

        let mut enemy_orbs = EnemyOrbPool::new();
        let orb = enemy_orbs
            .spawn(
                EnemyOrbSpec {
                    position,
                    velocity: Vec2::ZERO,
                    lifespan: None,
                    ..EnemyOrbSpec::default()
                },
                0,
            )
            .unwrap();
        let orb_slot = usize::from(orb.index);
        enemy_orbs.slow_ticks[orb_slot] = 2;
        enemy_orbs.slow_speed_permille[orb_slot] = 400;

        enemy_orbs.step();
        assert_eq!(enemy_orbs.previous[orb_slot], position);
        assert_eq!(enemy_orbs.current[orb_slot], position);
        assert_eq!(enemy_orbs.slow_ticks[orb_slot], 1);
        assert_eq!(enemy_orbs.slow_speed_permille[orb_slot], 400);

        enemy_orbs.step();
        assert_eq!(enemy_orbs.slow_ticks[orb_slot], 0);
        assert_eq!(enemy_orbs.slow_speed_permille[orb_slot], 400);

        enemy_orbs.step();
        assert_eq!(enemy_orbs.slow_speed_permille[orb_slot], 550);
    }

    #[test]
    fn ricochet_split_projectile_count_tracks_spawn_removal_and_slot_reuse() {
        let mut projectiles = ProjectilePool::new();
        let ordinary = projectiles.spawn(ProjectileSpec::default(), 0).unwrap();
        assert!(!projectiles.has_ricochet_split_projectiles());

        let ricochet = projectiles
            .spawn(
                ProjectileSpec {
                    ricochet_split_every: 6,
                    wall_bounces: None,
                    lifespan: None,
                    ..ProjectileSpec::default()
                },
                0,
            )
            .unwrap();
        assert!(projectiles.has_ricochet_split_projectiles());
        assert!(!projectiles.remove(EntityId {
            generation: ricochet.generation.wrapping_add(1),
            ..ricochet
        }));
        assert!(projectiles.has_ricochet_split_projectiles());
        assert!(projectiles.remove(ricochet));
        assert!(!projectiles.has_ricochet_split_projectiles());

        assert!(projectiles.remove(ordinary));
        let replacement = projectiles
            .spawn(
                ProjectileSpec {
                    ricochet_split_every: 1,
                    wall_bounces: None,
                    lifespan: None,
                    ..ProjectileSpec::default()
                },
                0,
            )
            .unwrap();
        assert_eq!(replacement.index, ordinary.index);
        assert!(projectiles.has_ricochet_split_projectiles());
        assert!(projectiles.remove(replacement));
        assert!(!projectiles.has_ricochet_split_projectiles());
    }

    #[test]
    fn no_lifetime_or_bounce_limit_represents_the_w1_eternal_ricochet() {
        let mut pool = ProjectilePool::new();
        let id = pool
            .spawn(
                ProjectileSpec {
                    position: Vec2::new(225.0, 400.0),
                    velocity: Vec2::new(5_000.0, 3_000.0),
                    wall_bounces: None,
                    lifespan: None,
                    hit_limit: None,
                    ..ProjectileSpec::default()
                },
                0,
            )
            .unwrap();
        let slot = usize::from(id.index);
        for _ in 0..600 {
            pool.step();
            assert!(pool.current[slot].x >= pool.radius[slot]);
            assert!(pool.current[slot].x <= ARENA_W - pool.radius[slot]);
            assert!(pool.current[slot].y >= pool.radius[slot]);
            assert!(pool.current[slot].y <= ARENA_H - pool.radius[slot]);
            assert!(!pool.expired(slot, u64::MAX));
        }
        assert!(pool.slots.contains(id));
        assert_eq!(pool.shots[slot].bounces, None);
        assert_eq!(pool.shots[slot].expires_at, None);
    }

    #[test]
    fn projectile_hit_cooldown_is_generation_aware_when_virus_slots_are_reused() {
        let first = EntityId {
            index: 3,
            generation: 4,
        };
        let replacement = EntityId {
            index: 3,
            generation: 5,
        };
        let mut hits = RecentHits::default();
        hits.record(first, 20);
        assert!(hits.blocked(first, 21, 6));
        assert!(!hits.blocked(replacement, 21, 6));
    }

    #[test]
    fn wall_overshoot_becomes_a_second_collision_leg() {
        let mut velocity = Vec2::new(600.0, 0.0);
        let mut remaining = Some(1);
        let mut bounce_total = 0;
        let mut ricochet_damage = 1_000;
        let mut radius = 3.0;
        let mut trace = Trace::default();
        let end = ricochet_trace(
            RicochetTraceState {
                start: Vec2::new(442.0, 60.0),
                velocity: &mut velocity,
                radius: &mut radius,
                bounces: &mut remaining,
                bounces_total: &mut bounce_total,
                ricochet_damage: &mut ricochet_damage,
                momentum_refraction: false,
                speed_cap: 750.0,
                radius_cap: 3.45,
            },
            &mut trace,
        );
        assert_eq!(trace.legs().len(), 2);
        assert_eq!(trace.legs()[0].end, Vec2::new(447.0, 60.0));
        assert_eq!(velocity.x, -600.0);
        assert!((end.x - 442.0).abs() < 0.001);
        assert_eq!(remaining, Some(0));
        assert_eq!(bounce_total, 1);
        assert_eq!(ricochet_damage, 850);
    }

    #[test]
    fn corner_reflects_both_axes_as_one_bounce() {
        let mut velocity = Vec2::new(600.0, 600.0);
        let mut remaining = Some(2);
        let mut bounce_total = 0;
        let mut ricochet_damage = 1_000;
        let mut radius = 3.0;
        let end = ricochet_trace(
            RicochetTraceState {
                start: Vec2::new(442.0, 792.0),
                velocity: &mut velocity,
                radius: &mut radius,
                bounces: &mut remaining,
                bounces_total: &mut bounce_total,
                ricochet_damage: &mut ricochet_damage,
                momentum_refraction: false,
                speed_cap: 750.0,
                radius_cap: 3.45,
            },
            &mut Trace::default(),
        );
        assert_eq!(remaining, Some(1));
        assert_eq!(velocity, Vec2::new(-600.0, -600.0));
        assert!((end - Vec2::new(442.0, 792.0)).length() < 0.001);
    }

    #[test]
    fn momentum_refraction_adds_bounded_speed_and_radius_on_wall_contact() {
        let mut pool = ProjectilePool::new();
        let id = pool
            .spawn(
                ProjectileSpec {
                    position: Vec2::new(435.0, 300.0),
                    velocity: Vec2::new(680.0, 0.0),
                    radius: 5.6,
                    wall_bounces: None,
                    lifespan: None,
                    hit_limit: None,
                    momentum_refraction: true,
                    ..ProjectileSpec::default()
                },
                0,
            )
            .unwrap();
        let index = usize::from(id.index);

        pool.step();

        assert!(pool.velocity[index].length() > 680.0);
        assert!(pool.velocity[index].length() <= 680.0 * 1.25);
        assert!(pool.radius[index] > 5.6);
        assert!(pool.radius[index] <= 5.6 * 1.15);
        assert_eq!(pool.shots[index].bounces, None);
        assert_eq!(pool.shots[index].expires_at, None);
        assert_eq!(pool.shots[index].ricochet_damage_permille, 900);
    }

    #[test]
    fn eternal_w1_orb_damage_decays_to_eight_percent_then_stays_alive_and_finite() {
        let mut pool = ProjectilePool::new();
        let id = pool
            .spawn(
                ProjectileSpec {
                    position: Vec2::new(225.0, 400.0),
                    velocity: Vec2::new(6_000.0, 0.0),
                    damage: 500.0,
                    wall_bounces: None,
                    hit_limit: None,
                    lifespan: None,
                    ricochet_split_every: 0,
                    ricochet_child_damage_permille: 80,
                    weapon_id: Some(starsweep_content::WeaponId::W01Ricochet as u8),
                    ..ProjectileSpec::default()
                },
                0,
            )
            .unwrap();
        for _ in 0..900 {
            pool.step();
        }
        let slot = usize::from(id.index);
        assert_eq!(pool.shots[slot].ricochet_damage_permille, 80);
        assert_eq!(pool.shots[slot].bounces, None);
        assert!(pool.shots[slot].expires_at.is_none());
        assert!(pool.slots.contains(id));
        assert!(pool.current[slot].is_finite());
        assert!(pool.velocity[slot].is_finite());
    }

    fn test_lane() -> SafeLane {
        SafeLane {
            center_x: ARENA_W * 0.5,
            half_width: 30.0,
        }
    }

    fn test_owner(index: u16) -> EntityId {
        EntityId {
            index,
            generation: 4,
        }
    }

    fn spawn_test_boss_orb(
        pool: &mut EnemyOrbPool,
        position: Vec2,
        velocity: Vec2,
        pattern: PatternKind,
        lifespan: Option<u32>,
        owner: EntityId,
    ) -> EntityId {
        pool.spawn_boss(
            EnemyOrbSpec {
                position,
                velocity,
                lifespan,
                ..EnemyOrbSpec::default()
            },
            owner,
            pattern,
            test_lane(),
            0,
        )
        .unwrap()
    }

    #[test]
    fn homing_orbs_turn_by_a_bounded_amount_without_changing_authored_speed() {
        let mut pool = EnemyOrbPool::new();
        let id = spawn_test_boss_orb(
            &mut pool,
            Vec2::new(120.0, 300.0),
            Vec2::new(0.0, 180.0),
            PatternKind::HomingOrbs,
            None,
            test_owner(1),
        );
        pool.step();
        pool.step_boss(Vec2::new(400.0, 300.0), 1);

        let velocity = pool.velocity[usize::from(id.index)];
        assert!(velocity.x > 0.0);
        assert!(velocity.y > 0.0);
        assert!((velocity.length() - 180.0).abs() < 0.01);
        assert!(velocity.x / velocity.length() <= HOMING_TURN_SIN * 1.001);
    }

    #[test]
    fn gravity_arc_curves_toward_its_target_and_accelerates_downward() {
        let mut pool = EnemyOrbPool::new();
        let id = spawn_test_boss_orb(
            &mut pool,
            Vec2::new(100.0, 100.0),
            Vec2::new(100.0, 100.0),
            PatternKind::GravityArc,
            None,
            test_owner(1),
        );
        pool.step();
        pool.step_boss(Vec2::new(300.0, 500.0), 1);

        let velocity = pool.velocity[usize::from(id.index)];
        assert!(velocity.x > 100.0);
        assert!(velocity.y > 100.0);
    }

    #[test]
    fn delayed_burst_acceleration_waits_then_ramps_from_authored_speed() {
        let mut pool = EnemyOrbPool::new();
        let id = spawn_test_boss_orb(
            &mut pool,
            Vec2::new(100.0, 100.0),
            Vec2::new(0.0, 120.0),
            PatternKind::DelayedBurst,
            None,
            test_owner(1),
        );
        for tick in 1..=DELAYED_BURST_DELAY {
            pool.step();
            pool.step_boss(Vec2::ZERO, tick);
        }
        let speed_at_delay = pool.velocity[usize::from(id.index)].length();
        assert!((speed_at_delay - 120.0).abs() < 0.01);

        pool.step();
        pool.step_boss(Vec2::ZERO, DELAYED_BURST_DELAY + 1);
        assert!(pool.velocity[usize::from(id.index)].length() > speed_at_delay);
    }

    #[test]
    fn refracting_wall_bends_velocity_at_the_arena_boundary() {
        let mut pool = EnemyOrbPool::new();
        let id = spawn_test_boss_orb(
            &mut pool,
            Vec2::new(3.0, 100.0),
            Vec2::new(-600.0, 0.0),
            PatternKind::RefractingWall,
            None,
            test_owner(1),
        );
        assert_eq!(pool.boss_count, 1);
        assert_eq!(
            pool.boss_tags[usize::from(id.index)].unwrap().pattern,
            PatternKind::RefractingWall
        );
        pool.step();
        pool.step_boss(Vec2::ZERO, 1);

        let slot = usize::from(id.index);
        assert!(
            pool.current[slot].x >= pool.radius[slot],
            "position {:?}, velocity {:?}",
            pool.current[slot],
            pool.velocity[slot]
        );
        assert!(pool.velocity[slot].x > 0.0);
        assert!(pool.velocity[slot].y > 0.0);
    }

    #[test]
    fn safe_lane_is_a_real_gap_for_the_orbs_swept_geometry() {
        let mut pool = EnemyOrbPool::new();
        let id = spawn_test_boss_orb(
            &mut pool,
            Vec2::new(100.0, 300.0),
            Vec2::new(600.0, 0.0),
            PatternKind::RingScatter,
            None,
            test_owner(1),
        );
        let ship = Vec2::new(ARENA_W * 0.5, 400.0);
        for tick in 1..=20 {
            pool.step();
            pool.step_boss(ship, tick);
            assert!(pool.protect_lane(usize::from(id.index), ship, ship, 8.0));
        }
        let slot = usize::from(id.index);
        let lane_left = test_lane().center_x - test_lane().half_width;
        assert!(pool.current[slot].x + pool.radius[slot] < lane_left);

        let crossing = spawn_test_boss_orb(
            &mut pool,
            Vec2::new(220.0, 300.0),
            Vec2::ZERO,
            PatternKind::RingScatter,
            None,
            test_owner(2),
        );
        let crossing_slot = usize::from(crossing.index);
        assert!(pool.protect_lane(crossing_slot, ship, ship, 8.0));
        pool.previous[crossing_slot] = Vec2::new(180.0, 300.0);
        pool.current[crossing_slot] = Vec2::new(300.0, 300.0);
        assert!(!pool.protect_lane(crossing_slot, ship, ship, 8.0));
    }

    #[test]
    fn cancelling_owner_handles_swapped_slots_and_clears_reused_metadata() {
        let mut pool = EnemyOrbPool::new();
        let cancelled_first = spawn_test_boss_orb(
            &mut pool,
            Vec2::new(80.0, 100.0),
            Vec2::new(0.0, 100.0),
            PatternKind::RingScatter,
            None,
            test_owner(1),
        );
        let survivor = spawn_test_boss_orb(
            &mut pool,
            Vec2::new(100.0, 100.0),
            Vec2::new(0.0, 100.0),
            PatternKind::RingScatter,
            None,
            test_owner(2),
        );
        let cancelled_last = spawn_test_boss_orb(
            &mut pool,
            Vec2::new(120.0, 100.0),
            Vec2::new(0.0, 100.0),
            PatternKind::RingScatter,
            None,
            test_owner(1),
        );
        let ordinary = pool.spawn(EnemyOrbSpec::default(), 0).unwrap();

        pool.cancel_boss(test_owner(1));
        assert_eq!(pool.slots.len(), 2);
        assert!(!pool.slots.contains(cancelled_first));
        assert!(!pool.slots.contains(cancelled_last));
        assert!(pool.slots.contains(survivor));
        assert!(pool.slots.contains(ordinary));

        let replacement = pool.spawn(EnemyOrbSpec::default(), 1).unwrap();
        assert_eq!(replacement.index, cancelled_last.index);
        assert!(!pool.protect_lane(
            usize::from(replacement.index),
            Vec2::new(ARENA_W * 0.5, 200.0),
            Vec2::new(ARENA_W * 0.5, 200.0),
            8.0,
        ));
    }

    #[test]
    fn boss_expiry_removes_the_tagged_handle_and_allows_clean_reuse() {
        let mut pool = EnemyOrbPool::new();
        let expired = spawn_test_boss_orb(
            &mut pool,
            Vec2::new(100.0, 100.0),
            Vec2::new(0.0, 100.0),
            PatternKind::DelayedBurst,
            Some(1),
            test_owner(1),
        );
        pool.step();
        pool.step_boss(Vec2::ZERO, 1);

        assert!(!pool.slots.contains(expired));
        assert_eq!(pool.slots.len(), 0);
        let replacement = pool.spawn(EnemyOrbSpec::default(), 1).unwrap();
        assert_eq!(replacement.index, expired.index);
        assert!(!pool.protect_lane(
            usize::from(replacement.index),
            Vec2::new(ARENA_W * 0.5, 200.0),
            Vec2::new(ARENA_W * 0.5, 200.0),
            8.0,
        ));
    }

    #[test]
    fn boss_owner_pattern_lane_and_timing_are_hashed() {
        let make_pool = |owner, pattern, center_x, tick| {
            let mut pool = EnemyOrbPool::new();
            pool.spawn_boss(
                EnemyOrbSpec {
                    lifespan: None,
                    ..EnemyOrbSpec::default()
                },
                owner,
                pattern,
                SafeLane {
                    center_x,
                    half_width: 30.0,
                },
                tick,
            )
            .unwrap();
            pool
        };
        let first = make_pool(test_owner(1), PatternKind::HomingOrbs, 225.0, 12);
        let other_owner = make_pool(test_owner(2), PatternKind::HomingOrbs, 225.0, 12);
        let other_pattern = make_pool(test_owner(1), PatternKind::GravityArc, 225.0, 12);
        let other_lane = make_pool(test_owner(1), PatternKind::HomingOrbs, 220.0, 12);
        let other_timing = make_pool(test_owner(1), PatternKind::HomingOrbs, 225.0, 13);
        let mut first_hash = StateHasher::new();
        let mut owner_hash = StateHasher::new();
        let mut pattern_hash = StateHasher::new();
        let mut lane_hash = StateHasher::new();
        let mut timing_hash = StateHasher::new();
        first.write_state(&mut first_hash);
        other_owner.write_state(&mut owner_hash);
        other_pattern.write_state(&mut pattern_hash);
        other_lane.write_state(&mut lane_hash);
        other_timing.write_state(&mut timing_hash);
        let first_hash = first_hash.finish();

        assert_ne!(first_hash, owner_hash.finish());
        assert_ne!(first_hash, pattern_hash.finish());
        assert_ne!(first_hash, lane_hash.finish());
        assert_ne!(first_hash, timing_hash.finish());
    }
}
