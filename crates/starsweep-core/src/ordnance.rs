use starsweep_combat::Element;

use crate::hash::StateHasher;
use crate::{EntityId, Slots, SpawnError, Vec2, ARENA_H, ARENA_W, DT, MAX_SHIPS};

pub const MAX_PROJECTILES: usize = 4_096;
pub const MAX_ENEMY_ORBS: usize = 1_024;

const MAX_ORDNANCE_SPEED: f32 = 6_000.0;
const MAX_ORDNANCE_RADIUS: f32 = 32.0;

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

#[derive(Clone, Copy, Default)]
pub(crate) struct Trace {
    legs: [TraceLeg; 3],
    len: u8,
}

impl Trace {
    fn push(&mut self, start: Vec2, end: Vec2, time_start: f32, time_end: f32) {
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
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Shot {
    pub(crate) damage: f64,
    pub(crate) expires_at: Option<u64>,
    pub(crate) element: Option<Element>,
    pub(crate) armor_piercing: bool,
    pub(crate) owner: u8,
    pub(crate) hit_limit: Option<u8>,
    pub(crate) hit_count: u32,
    pub(crate) bounces: Option<u16>,
    pub(crate) recent: RecentHits,
}

pub(crate) struct ProjectilePool {
    pub(crate) slots: Slots<MAX_PROJECTILES>,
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
            owner: spec.owner,
            hit_limit: spec.hit_limit,
            hit_count: 0,
            bounces: spec.wall_bounces,
            recent: RecentHits::default(),
        };
        self.traces[slot] = Trace::default();
        Ok(id)
    }

    pub(crate) fn step(&mut self) {
        for &slot in self.slots.indices() {
            let slot = usize::from(slot);
            let start = self.current[slot];
            self.previous[slot] = start;
            let velocity = &mut self.velocity[slot];
            let bounces = &mut self.shots[slot].bounces;
            let trace = &mut self.traces[slot];
            trace.len = 0;
            self.current[slot] = if *bounces == Some(0) {
                let end = start + *velocity * DT;
                trace.push(start, end, 0.0, 1.0);
                end
            } else {
                ricochet_trace(start, velocity, self.radius[slot], bounces, trace)
            };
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
            ]);
            hash.word(u64::from(shot.hit_count));
            hash.word(u64::from(shot.bounces.unwrap_or(u16::MAX)));
            hash.bytes(&[shot.element.map_or(0, |element| element as u8 + 1)]);
            shot.recent.write_state(hash);
        }
    }
}

pub(crate) struct EnemyOrbPool {
    pub(crate) slots: Slots<MAX_ENEMY_ORBS>,
    pub(crate) current: Box<[Vec2]>,
    pub(crate) previous: Box<[Vec2]>,
    pub(crate) velocity: Box<[Vec2]>,
    pub(crate) radius: Box<[f32]>,
    expires_at: Box<[Option<u64>]>,
    pub(crate) slow_ticks: Box<[u16]>,
    pub(crate) damage: Box<[f64]>,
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
            damage: vec![0.0; MAX_ENEMY_ORBS].into_boxed_slice(),
        }
    }

    pub(crate) fn spawn(&mut self, spec: EnemyOrbSpec, tick: u64) -> Result<EntityId, SpawnError> {
        if !valid_ordnance(spec.position, spec.velocity, spec.radius, spec.lifespan) {
            return Err(SpawnError::Invalid);
        }
        if !spec.damage.is_finite() || spec.damage <= 0.0 || spec.damage > 100_000.0 {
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
        Ok(id)
    }

    pub(crate) fn step(&mut self) {
        for &slot in self.slots.indices() {
            let slot = usize::from(slot);
            self.previous[slot] = self.current[slot];
            let factor = if self.slow_ticks[slot] > 0 {
                self.slow_ticks[slot] -= 1;
                0.55
            } else {
                1.0
            };
            self.current[slot] += self.velocity[slot] * (DT * factor);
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
        }
    }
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

fn ricochet_trace(
    mut start: Vec2,
    velocity: &mut Vec2,
    radius: f32,
    bounces: &mut Option<u16>,
    trace: &mut Trace,
) -> Vec2 {
    let mut time = 0.0;
    while bounces.is_none_or(|remaining| remaining > 0) && time < 1.0 && trace.len < 2 {
        let delta = *velocity * DT;
        let x_time = wall_time(start.x, delta.x, radius, ARENA_W - radius);
        let y_time = wall_time(start.y, delta.y, radius, ARENA_H - radius);
        let travel = x_time.min(y_time);
        if travel > 1.0 - time {
            break;
        }
        let mut end = start + delta * travel;
        if x_time == travel {
            end.x = if delta.x > 0.0 {
                ARENA_W - radius
            } else {
                radius
            };
            velocity.x = -velocity.x;
        }
        if y_time == travel {
            end.y = if delta.y > 0.0 {
                ARENA_H - radius
            } else {
                radius
            };
            velocity.y = -velocity.y;
        }
        trace.push(start, end, time, time + travel);
        time += travel;
        start = end;
        if let Some(remaining) = bounces {
            *remaining -= 1;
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
        let mut trace = Trace::default();
        let end = ricochet_trace(
            Vec2::new(442.0, 60.0),
            &mut velocity,
            3.0,
            &mut remaining,
            &mut trace,
        );
        assert_eq!(trace.legs().len(), 2);
        assert_eq!(trace.legs()[0].end, Vec2::new(447.0, 60.0));
        assert_eq!(velocity.x, -600.0);
        assert!((end.x - 442.0).abs() < 0.001);
        assert_eq!(remaining, Some(0));
    }

    #[test]
    fn corner_reflects_both_axes_as_one_bounce() {
        let mut velocity = Vec2::new(600.0, 600.0);
        let mut remaining = Some(2);
        let end = ricochet_trace(
            Vec2::new(442.0, 792.0),
            &mut velocity,
            3.0,
            &mut remaining,
            &mut Trace::default(),
        );
        assert_eq!(remaining, Some(1));
        assert_eq!(velocity, Vec2::new(-600.0, -600.0));
        assert!((end - Vec2::new(442.0, 792.0)).length() < 0.001);
    }
}
