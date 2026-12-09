use starsweep_boss::patterns::{AttackShape, PatternEmission, PatternInstance, SafeLane};
use starsweep_boss::PatternKind;
use starsweep_math::{
    circle_capsule_intersects, circle_intersects_circle, distance_point_to_segment, point_in_fan,
    Vec2, ARENA_W,
};

use crate::hash::StateHasher;
use crate::{EntityId, DT};

pub const MAX_BOSS_ATTACKS: usize = 128;

const HALF_ARC_ANGLE: f32 = core::f32::consts::FRAC_PI_4;
const QUARTER_TURN_COMPONENT: f32 = core::f32::consts::FRAC_1_SQRT_2;

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BossAttackStage {
    Telegraph,
    Active,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BossAttackGeometry {
    Projectile {
        position: Vec2,
        velocity: Vec2,
        radius: f32,
        lane: SafeLane,
    },
    Laser {
        start: Vec2,
        end: Vec2,
        half_width: f32,
        lane: SafeLane,
    },
    HazardCircle {
        center: Vec2,
        radius: f32,
        lane: SafeLane,
    },
    HazardArc {
        vertex: Vec2,
        axis: Vec2,
        reach: f32,
        half_angle_radians: f32,
        lane: SafeLane,
    },
    BlackHolePull {
        center: Vec2,
        reach: f32,
        acceleration: f32,
        lane: SafeLane,
    },
    SafeCorridor {
        center: Vec2,
        half_extents: Vec2,
        lane: SafeLane,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BossAttackView {
    pub boss: EntityId,
    pub handle: u64,
    pub kind: PatternKind,
    pub shape: AttackShape,
    pub position: Vec2,
    pub velocity: Vec2,
    pub extent: Vec2,
    pub radius: f32,
    pub damage: f32,
    pub delay_ticks: u16,
    pub telegraph_ticks: u16,
    pub active_ticks: u16,
    pub lane: SafeLane,
    pub stage: BossAttackStage,
    pub tick: u64,
    pub stage_tick: u64,
}

impl BossAttackView {
    #[must_use]
    pub fn instance(self) -> PatternInstance {
        PatternInstance {
            kind: self.kind,
            shape: self.shape,
            position: self.position,
            velocity: self.velocity,
            extent: self.extent,
            radius: self.radius,
            damage: self.damage,
            delay_ticks: self.delay_ticks,
            telegraph_ticks: self.telegraph_ticks,
            active_ticks: self.active_ticks,
            lane: self.lane,
        }
    }

    #[must_use]
    pub fn geometry(self) -> BossAttackGeometry {
        let movement_ticks = if self.stage == BossAttackStage::Active {
            self.stage_tick
        } else {
            0
        };
        let elapsed_seconds = movement_ticks as f32 * DT;
        let position = self.position + self.velocity * elapsed_seconds;
        match self.shape {
            AttackShape::Projectile => BossAttackGeometry::Projectile {
                position,
                velocity: self.velocity,
                radius: self.radius,
                lane: self.lane,
            },
            AttackShape::Laser => BossAttackGeometry::Laser {
                start: position,
                end: self.extent + self.velocity * elapsed_seconds,
                half_width: self.radius,
                lane: self.lane,
            },
            AttackShape::HazardCircle => BossAttackGeometry::HazardCircle {
                center: position,
                radius: self.radius,
                lane: self.lane,
            },
            AttackShape::HazardArc => BossAttackGeometry::HazardArc {
                vertex: position,
                axis: self.extent.normalized(),
                reach: self.radius,
                half_angle_radians: HALF_ARC_ANGLE,
                lane: self.lane,
            },
            AttackShape::BlackHolePull => BossAttackGeometry::BlackHolePull {
                center: position,
                reach: self.radius,
                acceleration: self.extent.x,
                lane: self.lane,
            },
            AttackShape::SafeCorridor => BossAttackGeometry::SafeCorridor {
                center: position,
                half_extents: self.extent,
                lane: self.lane,
            },
        }
    }

    #[must_use]
    pub fn safe_lane_contains(self, point: Vec2, radius: f32) -> bool {
        safe_lane_contains(self.lane, point, radius)
    }

    #[must_use]
    pub fn contacts(self, point: Vec2, radius: f32) -> bool {
        if self.stage != BossAttackStage::Active
            || !point.is_finite()
            || !radius.is_finite()
            || radius < 0.0
            || self.safe_lane_contains(point, radius)
        {
            return false;
        }

        match self.geometry() {
            BossAttackGeometry::Projectile { .. } => false,
            BossAttackGeometry::Laser {
                start,
                end,
                half_width,
                ..
            } => circle_capsule_intersects(point, radius, start, end, half_width),
            BossAttackGeometry::HazardCircle {
                center,
                radius: hazard_radius,
                ..
            } => circle_intersects_circle(point, radius, center, hazard_radius),
            BossAttackGeometry::BlackHolePull { center, reach, .. } => {
                circle_intersects_circle(point, radius, center, reach)
            }
            BossAttackGeometry::HazardArc {
                vertex,
                axis,
                reach,
                ..
            } => circle_touches_arc(point, radius, vertex, axis, reach),
            BossAttackGeometry::SafeCorridor {
                center,
                half_extents,
                ..
            } => circle_touches_rect(point, radius, center, half_extents),
        }
    }
}

#[derive(Clone, Copy)]
struct AttackRecord {
    boss: EntityId,
    handle: u64,
    instance: PatternInstance,
    scheduled_tick: u64,
    activation_tick: u64,
    end_tick: u64,
}

#[derive(Clone)]
pub struct BossAttacks {
    records: [Option<AttackRecord>; MAX_BOSS_ATTACKS],
    len: usize,
    next_handle: u64,
}

impl BossAttacks {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            records: [None; MAX_BOSS_ATTACKS],
            len: 0,
            next_handle: 0,
        }
    }

    pub fn schedule(&mut self, boss: EntityId, now: u64, emission: &PatternEmission) -> bool {
        let count = usize::from(emission.len);
        if count > emission.instances.len()
            || count > MAX_BOSS_ATTACKS - self.len
            || self.next_handle.checked_add(count as u64).is_none()
        {
            return false;
        }

        let instances = &emission.instances[..count];
        let mut timings = [(0_u64, 0_u64); 64];
        let mut free_slots = [0_usize; 64];
        let mut vacancy_count = 0;
        for (index, instance) in instances.iter().copied().enumerate() {
            if validate_instance(instance, emission.lane).is_none() {
                return false;
            }
            let Some(activation_tick) = now
                .checked_add(u64::from(instance.telegraph_ticks))
                .and_then(|activation| activation.checked_add(u64::from(instance.delay_ticks)))
            else {
                return false;
            };
            let Some(end_tick) = activation_tick.checked_add(u64::from(instance.active_ticks))
            else {
                return false;
            };
            timings[index] = (activation_tick, end_tick);
        }
        for (slot, record) in self.records.iter().enumerate() {
            if record.is_none() && vacancy_count < count {
                free_slots[vacancy_count] = slot;
                vacancy_count += 1;
            }
        }
        if vacancy_count != count {
            return false;
        }

        for (index, instance) in instances.iter().copied().enumerate() {
            let slot = free_slots[index];
            let (activation_tick, end_tick) = timings[index];
            self.records[slot] = Some(AttackRecord {
                boss,
                handle: self.next_handle,
                instance,
                scheduled_tick: now,
                activation_tick,
                end_tick,
            });
            self.next_handle += 1;
            self.len += 1;
        }

        true
    }

    #[must_use]
    pub fn free_slots(&self) -> usize {
        MAX_BOSS_ATTACKS.saturating_sub(self.len)
    }

    pub fn cancel(&mut self, boss: EntityId) {
        for record in &mut self.records {
            if record.is_some_and(|record| record.boss == boss) {
                *record = None;
                self.len -= 1;
            }
        }
    }

    pub fn clear(&mut self) {
        self.records.fill(None);
        self.len = 0;
    }

    pub fn views(&self, tick: u64) -> impl Iterator<Item = BossAttackView> + '_ {
        self.records
            .iter()
            .flatten()
            .filter(move |record| record.scheduled_tick <= tick && tick < record.end_tick)
            .map(move |record| attack_view(*record, tick))
    }

    pub fn advance(&mut self, tick: u64, mut on_projectile: impl FnMut(BossAttackView)) {
        for record in &mut self.records {
            let Some(current) = *record else {
                continue;
            };

            if current.instance.shape == AttackShape::Projectile && tick >= current.activation_tick
            {
                *record = None;
                self.len -= 1;
                on_projectile(attack_view(current, current.activation_tick));
            } else if tick >= current.end_tick {
                *record = None;
                self.len -= 1;
            }
        }
    }

    pub fn write_state(&self, hash: &mut StateHasher) {
        hash.word(self.len as u64);
        hash.word(self.next_handle);
        for record in &self.records {
            if let Some(record) = record {
                hash.bytes(&[1]);
                hash.bytes(&record.boss.index.to_le_bytes());
                hash.bytes(&record.boss.generation.to_le_bytes());
                hash.word(record.handle);
                hash.word(record.scheduled_tick);
                hash.word(record.activation_tick);
                hash.word(record.end_tick);
                hash_instance(hash, record.instance);
            } else {
                hash.bytes(&[0]);
            }
        }
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.len
    }
}

impl Default for BossAttacks {
    fn default() -> Self {
        Self::new()
    }
}

fn attack_view(record: AttackRecord, tick: u64) -> BossAttackView {
    let stage = if tick >= record.activation_tick {
        BossAttackStage::Active
    } else {
        BossAttackStage::Telegraph
    };
    let stage_tick = match stage {
        BossAttackStage::Telegraph => tick.saturating_sub(record.scheduled_tick),
        BossAttackStage::Active => tick.saturating_sub(record.activation_tick),
    };
    BossAttackView {
        boss: record.boss,
        handle: record.handle,
        kind: record.instance.kind,
        shape: record.instance.shape,
        position: record.instance.position,
        velocity: record.instance.velocity,
        extent: record.instance.extent,
        radius: record.instance.radius,
        damage: record.instance.damage,
        delay_ticks: record.instance.delay_ticks,
        telegraph_ticks: record.instance.telegraph_ticks,
        active_ticks: record.instance.active_ticks,
        lane: record.instance.lane,
        stage,
        tick,
        stage_tick,
    }
}

fn validate_instance(instance: PatternInstance, emission_lane: SafeLane) -> Option<()> {
    let lane = instance.lane;
    if !instance.position.is_finite()
        || !instance.velocity.is_finite()
        || !instance.extent.is_finite()
        || !instance.radius.is_finite()
        || instance.radius < 0.0
        || !instance.damage.is_finite()
        || instance.damage < 0.0
        || instance.active_ticks == 0
        || !lane.center_x.is_finite()
        || !lane.half_width.is_finite()
        || lane.half_width < 0.0
        || lane.center_x - lane.half_width < 0.0
        || lane.center_x + lane.half_width > ARENA_W
        || lane != emission_lane
    {
        return None;
    }

    match instance.shape {
        AttackShape::HazardArc if instance.extent == Vec2::ZERO => None,
        AttackShape::SafeCorridor if instance.extent.x < 0.0 || instance.extent.y < 0.0 => None,
        _ => Some(()),
    }
}

fn safe_lane_contains(lane: SafeLane, point: Vec2, radius: f32) -> bool {
    point.is_finite()
        && radius.is_finite()
        && radius >= 0.0
        && (point.x - lane.center_x).abs() + radius <= lane.half_width
}

fn circle_touches_arc(
    point: Vec2,
    circle_radius: f32,
    vertex: Vec2,
    axis: Vec2,
    reach: f32,
) -> bool {
    if point_in_fan(point, vertex, axis, reach, HALF_ARC_ANGLE) {
        return true;
    }

    let direction = axis.normalized();
    if direction == Vec2::ZERO {
        return false;
    }

    let side_direction = direction * QUARTER_TURN_COMPONENT;
    let side_perpendicular = direction.perpendicular() * QUARTER_TURN_COMPONENT;
    let positive_end = vertex + (side_direction + side_perpendicular) * reach;
    let negative_end = vertex + (side_direction - side_perpendicular) * reach;
    if distance_point_to_segment(point, vertex, positive_end) <= circle_radius
        || distance_point_to_segment(point, vertex, negative_end) <= circle_radius
    {
        return true;
    }

    let offset = point - vertex;
    let along_axis = offset.dot(direction);
    let across_axis = offset.cross(direction).abs();
    along_axis >= 0.0 && across_axis <= along_axis && offset.length() - reach <= circle_radius
}

fn circle_touches_rect(point: Vec2, circle_radius: f32, center: Vec2, half_extents: Vec2) -> bool {
    if !point.is_finite()
        || !center.is_finite()
        || !half_extents.is_finite()
        || !circle_radius.is_finite()
        || circle_radius < 0.0
    {
        return false;
    }
    let dx = (point.x - center.x).abs() - half_extents.x;
    let dy = (point.y - center.y).abs() - half_extents.y;
    dx.max(0.0).hypot(dy.max(0.0)) <= circle_radius
}

fn hash_instance(hash: &mut StateHasher, instance: PatternInstance) {
    hash.bytes(&[instance.kind as u8, instance.shape as u8]);
    hash.point(instance.position);
    hash.point(instance.velocity);
    hash.point(instance.extent);
    hash.scalar(instance.radius);
    hash.scalar(instance.damage);
    hash.bytes(&instance.delay_ticks.to_le_bytes());
    hash.bytes(&instance.telegraph_ticks.to_le_bytes());
    hash.bytes(&instance.active_ticks.to_le_bytes());
    hash.scalar(instance.lane.center_x);
    hash.scalar(instance.lane.half_width);
}

#[cfg(test)]
mod tests {
    use super::{AttackShape, BossAttackStage, BossAttackView, BossAttacks, MAX_BOSS_ATTACKS};
    use crate::hash::StateHasher;
    use crate::{EntityId, Vec2, DT};
    use starsweep_boss::patterns::{PatternEmission, PatternInstance, SafeLane};
    use starsweep_boss::PatternKind;

    const BOSS: EntityId = EntityId {
        index: 7,
        generation: 2,
    };
    const OTHER_BOSS: EntityId = EntityId {
        index: 8,
        generation: 1,
    };
    const LANE: SafeLane = SafeLane {
        center_x: 225.0,
        half_width: 24.0,
    };

    fn emission(shape: AttackShape, telegraph_ticks: u16, delay_ticks: u16) -> PatternEmission {
        let instance = PatternInstance {
            kind: PatternKind::SweepLaser,
            shape,
            position: Vec2::new(120.0, 100.0),
            velocity: Vec2::ZERO,
            extent: match shape {
                AttackShape::Laser => Vec2::new(120.0, 700.0),
                AttackShape::HazardArc => Vec2::new(0.0, 1.0),
                AttackShape::SafeCorridor => Vec2::new(60.0, 80.0),
                AttackShape::BlackHolePull => Vec2::new(100.0, 0.0),
                _ => Vec2::ZERO,
            },
            radius: 12.0,
            damage: 5.0,
            delay_ticks,
            telegraph_ticks,
            active_ticks: 2,
            lane: LANE,
        };
        PatternEmission {
            instances: [instance; 64],
            len: 1,
            lane: LANE,
        }
    }

    fn fill(mut emission: PatternEmission, len: usize) -> PatternEmission {
        emission.len = len as u8;
        emission
    }

    fn checksum(attacks: &BossAttacks) -> u64 {
        let mut hash = StateHasher::new();
        attacks.write_state(&mut hash);
        hash.finish()
    }

    #[test]
    fn views_and_contacts_follow_inclusive_activation_and_exclusive_expiry() {
        let mut attacks = BossAttacks::new();
        let laser = emission(AttackShape::Laser, 2, 3);
        assert!(attacks.schedule(BOSS, 10, &laser));

        assert!(attacks.views(9).next().is_none());
        let warning = attacks.views(14).next().unwrap();
        assert_eq!(warning.stage, BossAttackStage::Telegraph);
        assert_eq!(warning.stage_tick, 4);
        assert!(!warning.contacts(Vec2::new(120.0, 400.0), 2.0));

        let active = attacks.views(15).next().unwrap();
        assert_eq!(active.stage, BossAttackStage::Active);
        assert_eq!(active.stage_tick, 0);
        assert!(active.contacts(Vec2::new(120.0, 400.0), 2.0));
        assert!(attacks
            .views(16)
            .next()
            .unwrap()
            .contacts(Vec2::new(120.0, 400.0), 2.0));
        assert!(attacks.views(17).next().is_none());
    }

    #[test]
    fn advance_emits_projectiles_once_at_the_exact_activation_tick() {
        let mut attacks = BossAttacks::new();
        let projectile = emission(AttackShape::Projectile, 4, 2);
        assert!(attacks.schedule(BOSS, 30, &projectile));

        let mut emitted = Vec::new();
        attacks.advance(35, |view| emitted.push(view));
        assert!(emitted.is_empty());
        attacks.advance(36, |view| emitted.push(view));
        attacks.advance(36, |view| emitted.push(view));

        assert_eq!(emitted.len(), 1);
        assert_eq!(emitted[0].tick, 36);
        assert_eq!(emitted[0].stage, BossAttackStage::Active);
        assert!(attacks.views(36).next().is_none());
        assert_eq!(attacks.len(), 0);
    }

    #[test]
    fn contacts_match_arc_corridor_and_safe_lane_geometry() {
        let mut attacks = BossAttacks::new();
        let arc = emission(AttackShape::HazardArc, 0, 0);
        assert!(attacks.schedule(BOSS, 0, &arc));
        let view = attacks.views(0).next().unwrap();
        assert!(view.contacts(Vec2::new(120.0, 110.0), 0.0));
        assert!(!view.contacts(Vec2::new(120.0, 50.0), 0.0));

        attacks.clear();
        let corridor = emission(AttackShape::SafeCorridor, 0, 0);
        assert!(attacks.schedule(BOSS, 0, &corridor));
        let view = attacks.views(0).next().unwrap();
        assert!(view.contacts(Vec2::new(120.0, 150.0), 0.0));

        attacks.clear();
        let mut safe_lane_laser = emission(AttackShape::Laser, 0, 0);
        safe_lane_laser.instances[0].position.x = LANE.center_x;
        safe_lane_laser.instances[0].extent.x = LANE.center_x;
        assert!(attacks.schedule(BOSS, 0, &safe_lane_laser));
        let view = attacks.views(0).next().unwrap();
        assert!(view.safe_lane_contains(Vec2::new(LANE.center_x, 400.0), 8.0));
        assert!(!view.contacts(Vec2::new(LANE.center_x, 400.0), 8.0));
    }

    #[test]
    fn laser_geometry_tracks_swept_absolute_endpoints() {
        let mut attacks = BossAttacks::new();
        let mut laser = emission(AttackShape::Laser, 0, 0);
        laser.instances[0].velocity = Vec2::new(60.0, -30.0);
        assert!(attacks.schedule(BOSS, 5, &laser));

        let view = attacks.views(6).next().unwrap();
        let super::BossAttackGeometry::Laser { start, end, .. } = view.geometry() else {
            panic!("laser view must expose laser geometry");
        };
        assert_eq!(start, view.position + view.velocity * DT);
        assert_eq!(end, view.extent + view.velocity * DT);
        assert_eq!(view.instance().position, view.position);
    }

    #[test]
    fn admission_is_atomic_and_cancel_and_clear_reuse_capacity() {
        let mut attacks = BossAttacks::new();
        let lasers = fill(emission(AttackShape::Laser, 5, 0), 64);
        let hazards = fill(emission(AttackShape::HazardCircle, 5, 0), 64);
        assert!(attacks.schedule(BOSS, 0, &lasers));
        assert!(attacks.schedule(OTHER_BOSS, 0, &hazards));
        assert_eq!(attacks.len(), MAX_BOSS_ATTACKS);

        let full_checksum = checksum(&attacks);
        assert!(!attacks.schedule(BOSS, 0, &emission(AttackShape::Laser, 5, 0)));
        assert_eq!(checksum(&attacks), full_checksum);

        attacks.cancel(EntityId {
            index: OTHER_BOSS.index,
            generation: OTHER_BOSS.generation + 1,
        });
        assert_eq!(attacks.len(), MAX_BOSS_ATTACKS);
        attacks.cancel(OTHER_BOSS);
        assert_eq!(attacks.len(), 64);
        assert!(attacks.schedule(OTHER_BOSS, 1, &hazards));
        attacks.clear();
        assert_eq!(attacks.len(), 0);
        assert!(attacks.schedule(BOSS, 2, &hazards));
    }

    #[test]
    fn invalid_emissions_leave_records_and_handle_sequence_unchanged() {
        let mut attacks = BossAttacks::new();
        let before = checksum(&attacks);
        let mut invalid = emission(AttackShape::Laser, 5, 0);
        invalid.instances[0].position.x = f32::NAN;
        assert!(!attacks.schedule(BOSS, 0, &invalid));
        assert_eq!(checksum(&attacks), before);

        let valid = emission(AttackShape::Laser, 5, 0);
        assert!(attacks.schedule(BOSS, 0, &valid));
        assert_eq!(attacks.views(0).next().unwrap().handle, 0);
    }

    #[test]
    fn checksum_tracks_attack_geometry_timing_and_ownership() {
        let mut baseline = BossAttacks::new();
        let mut changed_geometry = BossAttacks::new();
        let mut changed_owner = BossAttacks::new();
        let laser = emission(AttackShape::Laser, 5, 0);
        let mut shifted = laser;
        shifted.instances[0].position.x += 1.0;
        assert!(baseline.schedule(BOSS, 0, &laser));
        assert!(changed_geometry.schedule(BOSS, 0, &shifted));
        assert!(changed_owner.schedule(OTHER_BOSS, 0, &laser));

        assert_ne!(checksum(&baseline), checksum(&changed_geometry));
        assert_ne!(checksum(&baseline), checksum(&changed_owner));
        assert_eq!(checksum(&baseline), checksum(&baseline));
    }

    #[test]
    fn public_view_is_copyable_and_preserves_all_pattern_data() {
        fn assert_view(_: BossAttackView) {}

        let mut attacks = BossAttacks::new();
        let mut original = emission(AttackShape::BlackHolePull, 3, 4).instances[0];
        original.damage = 9.0;
        let mut pattern = emission(AttackShape::BlackHolePull, 3, 4);
        pattern.instances[0] = original;
        assert!(attacks.schedule(BOSS, 10, &pattern));
        let view = attacks.views(10).next().unwrap();
        assert_view(view);
        assert_eq!(view.instance(), original);
        assert_eq!(view.stage_tick, 0);
    }
}
