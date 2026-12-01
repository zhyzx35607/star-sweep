//! Fixed-size attack geometry shared by the telegraph and the active attack.
//! Arena coordinates are pixels, with +x right and +y down. The runtime clips
//! collision and pull against the lane for every shape, and kills or slides
//! projectiles that cross into it. The geometry below is not pre-clipped.

use crate::script::{PatternKind, PatternSpec};
use starsweep_math::{GameRng, Vec2, ARENA_H, ARENA_W};

const CAPACITY: usize = 64;
const SHIP_RADIUS: f32 = 8.0;
const MIN_LANE_WIDTH: f32 = 2.8 * SHIP_RADIUS;
const TICKS_PER_SECOND: f32 = 60.0;
/// Leave rounding room when scaling an approximately unit vector to the speed limit.
const MAX_LAUNCH_SPEED: f32 = 2_000.0 * (1.0 - 4.0 * f32::EPSILON);
const QUARTER_TURN: u16 = 16_384;
const HALF_TURN: u16 = 32_768;
const DOWN: Vec2 = Vec2::new(0.0, 1.0);

/// A full-height vertical strip, from `center_x - half_width` to
/// `center_x + half_width`, inclusive.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SafeLane {
    pub center_x: f32,
    pub half_width: f32,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AttackShape {
    /// `position` is the spawn, `velocity` the initial motion in px/s, and
    /// `radius` the hit radius. `extent` is zero. Steering is keyed by `kind`.
    Projectile,
    /// `position` and `extent` are absolute endpoints. `radius` is the beam
    /// half-width. A sweep translates both endpoints by `velocity` in px/s.
    Laser,
    /// `position` is the center and `radius` the hit radius. `extent` is zero.
    HazardCircle,
    /// `position` is the vertex, `extent` the unit axis, and `radius` the reach
    /// of a filled sector extending 45 degrees on each side of its axis.
    HazardArc,
    /// `position` is the center, `radius` the reach, and `extent.x` the inward
    /// acceleration in px/s². `extent.y` is zero.
    BlackHolePull,
    /// Non-damaging rectangle with center `position` and half-size `extent`.
    /// `radius` is unused and zero.
    SafeCorridor,
}

/// Draw the warning from the emitted geometry starting at tick zero. At
/// `telegraph_ticks + delay_ticks` (add in `u32`), the instance activates and
/// starts moving. It remains active for `active_ticks`, excluding the end tick.
/// `delay_ticks` is the extra warning time for each record, not another lifetime.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PatternInstance {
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
}

/// Only the first `len` records are active or visible. The unused tail is
/// initialized to inert records and carries the same lane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PatternEmission {
    pub instances: [PatternInstance; 64],
    pub len: u8,
    pub lane: SafeLane,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EmissionError {
    /// The script spec failed `PatternSpec::is_valid`.
    InvalidSpec,
    /// An input point or the specified lane lies outside the arena.
    InvalidGeometry,
    /// The attack records, including a corridor marker when needed, do not fit.
    Capacity,
}

pub struct PatternEmitter;

impl PatternEmitter {
    /// Emits `projectile_count` attack records. `SafeCorridor` prepends one
    /// extra record for the safe rectangle before its flanking projectiles.
    pub fn emit(
        spec: PatternSpec,
        origin: Vec2,
        target: Vec2,
        seed: u32,
    ) -> Result<PatternEmission, EmissionError> {
        if !spec.is_valid(ARENA_W, SHIP_RADIUS) {
            return Err(EmissionError::InvalidSpec);
        }
        let warning = spec.telegraph_geometry(origin, ARENA_W);
        let lane = SafeLane {
            center_x: warning.safe_lane_center_x,
            half_width: warning.safe_lane_half_width,
        };
        if !point_in_arena(origin)
            || !point_in_arena(target)
            || !(MIN_LANE_WIDTH..=ARENA_W).contains(&(2.0 * lane.half_width))
            || lane.center_x - lane.half_width < 0.0
            || lane.center_x + lane.half_width > ARENA_W
        {
            return Err(EmissionError::InvalidGeometry);
        }

        let has_marker = spec.kind == PatternKind::SafeCorridor;
        let offset = if has_marker { 1 } else { 0 };
        let len = usize::from(spec.projectile_count) + offset;
        if len > CAPACITY {
            return Err(EmissionError::Capacity);
        }

        let mut rng = GameRng::new(seed);
        let layout = Layout {
            spec,
            origin,
            target,
            lane,
            phase: (rng.next_u32() >> 16) as u16,
        };
        let empty = PatternInstance {
            radius: 0.0,
            damage: 0.0,
            telegraph_ticks: 0,
            active_ticks: 0,
            ..layout.at(AttackShape::SafeCorridor, Vec2::ZERO)
        };
        let mut instances = [empty; CAPACITY];
        if has_marker {
            instances[0] = PatternInstance {
                extent: Vec2::new(lane.half_width, ARENA_H * 0.5),
                radius: 0.0,
                damage: 0.0,
                ..layout.at(
                    AttackShape::SafeCorridor,
                    Vec2::new(lane.center_x, ARENA_H * 0.5),
                )
            };
        }
        for (index, record) in
            (0..u16::from(spec.projectile_count)).zip(&mut instances[offset..len])
        {
            *record = layout.attack(index, &mut rng);
        }
        Ok(PatternEmission {
            instances,
            len: len as u8,
            lane,
        })
    }
}

struct Layout {
    spec: PatternSpec,
    origin: Vec2,
    target: Vec2,
    lane: SafeLane,
    phase: u16,
}

impl Layout {
    fn at(&self, shape: AttackShape, position: Vec2) -> PatternInstance {
        PatternInstance {
            kind: self.spec.kind,
            shape,
            position: clamp_point(position),
            velocity: Vec2::ZERO,
            extent: Vec2::ZERO,
            radius: self.spec.radius,
            damage: self.spec.damage,
            delay_ticks: 0,
            telegraph_ticks: self.spec.telegraph_ticks,
            active_ticks: self.spec.active_ticks,
            lane: self.lane,
        }
    }

    fn projectile(&self, position: Vec2, direction: Vec2) -> PatternInstance {
        PatternInstance {
            velocity: direction * self.spec.speed.min(MAX_LAUNCH_SPEED),
            ..self.at(AttackShape::Projectile, position)
        }
    }

    fn stagger(&self, step: u16, last_step: u16) -> u16 {
        let window = u32::from((self.spec.active_ticks / 2).max(1));
        (window * u32::from(step) / u32::from(last_step.max(1))) as u16
    }

    fn flank_x(&self, right: bool, fraction: f32) -> f32 {
        let left_edge = self.lane.center_x - self.lane.half_width;
        let right_edge = self.lane.center_x + self.lane.half_width;
        if left_edge == 0.0 || (right && right_edge < ARENA_W) {
            ARENA_W - (ARENA_W - right_edge) * fraction
        } else {
            left_edge * fraction
        }
    }

    fn attack(&self, index: u16, rng: &mut GameRng) -> PatternInstance {
        let count = u16::from(self.spec.projectile_count);
        let mirrored = self.phase >= HALF_TURN;
        let odd = index & 1 != 0;
        let pair = index / 2;
        let pair_count = count.div_ceil(2);
        let even_cell = cell_center(pair, pair_count);
        let other_flank = odd ^ mirrored;

        match self.spec.kind {
            PatternKind::RingScatter => {
                let direction = turn_direction(self.phase.wrapping_add(ring_turn(index, count)));
                self.projectile(self.origin, direction)
            }
            PatternKind::TwinSpiral => {
                let turn = self.phase.wrapping_add(pair.wrapping_mul(5_729));
                let direction = turn_direction(if odd {
                    turn.wrapping_add(HALF_TURN)
                } else {
                    turn
                });
                let spawn = self.origin + direction * (6.0 + 34.0 * even_cell);
                PatternInstance {
                    delay_ticks: self.stagger(pair, pair_count - 1),
                    ..self.projectile(spawn, direction)
                }
            }
            PatternKind::AimedFan => {
                let aim = unit_or_down(self.target - self.origin);
                let direction = rotate(aim, fan_turn(index, count, 6_144));
                self.projectile(self.origin, direction)
            }
            PatternKind::CrossGrid => {
                let reverse = (pair & 1 != 0) ^ mirrored;
                if odd {
                    let x = ARENA_W * (0.10 + 0.80 * cell_center(pair, pair_count));
                    let y = if reverse { ARENA_H - 20.0 } else { 20.0 };
                    self.projectile(Vec2::new(x, y), if reverse { -DOWN } else { DOWN })
                } else {
                    let x = if reverse { ARENA_W - 20.0 } else { 20.0 };
                    let y = ARENA_H * (0.2 + 0.6 * even_cell);
                    let direction = Vec2::new(if reverse { -1.0 } else { 1.0 }, 0.0);
                    self.projectile(Vec2::new(x, y), direction)
                }
            }
            PatternKind::DelayedBurst => {
                let waves = count.min(3);
                let wave = index % waves;
                let wave_count = (count - wave).div_ceil(waves);
                let turn = self
                    .phase
                    .wrapping_add(ring_turn(index / waves, wave_count))
                    .wrapping_add(wave * 2_731);
                let direction = turn_direction(turn);
                let spawn = self.origin + direction * (12.0 + 10.0 * f32::from(wave));
                let mut record = self.projectile(spawn, direction);
                record.velocity = record.velocity * (0.72 + 0.14 * f32::from(wave));
                record.delay_ticks = 1 + self.stagger(wave, waves - 1);
                record
            }
            PatternKind::GravityArc => {
                let approach = unit_or_down(self.target - self.origin);
                let axis = rotate(approach, fan_turn(index, count, 12_288));
                let spread = (self.spec.radius * 0.9).clamp(12.0, 120.0);
                let vertex = clamp_point(self.target - axis * spread);
                PatternInstance {
                    extent: unit_or_down(self.target - vertex),
                    ..self.at(AttackShape::HazardArc, vertex)
                }
            }
            PatternKind::RefractingWall => {
                let x = ARENA_W * (0.06 + 0.88 * cell_center(index, count));
                let y = self.origin.y + if odd { 32.0 } else { 8.0 };
                let angle = if other_flank {
                    6_144
                } else {
                    0u16.wrapping_sub(6_144)
                };
                self.projectile(Vec2::new(x, y), rotate(DOWN, angle))
            }
            PatternKind::SweepLaser => {
                let start = ARENA_W * (0.10 + 0.24 * cell_center(index, count));
                let x = if mirrored { ARENA_W - start } else { start };
                let travel = ARENA_W * 0.90 - start;
                let speed = self
                    .spec
                    .speed
                    .min(travel * TICKS_PER_SECOND / f32::from(self.spec.active_ticks));
                PatternInstance {
                    extent: Vec2::new(x, ARENA_H),
                    velocity: Vec2::new(if mirrored { -speed } else { speed }, 0.0),
                    delay_ticks: self.stagger(index, count - 1),
                    ..self.at(AttackShape::Laser, Vec2::new(x, 0.0))
                }
            }
            PatternKind::CrossLaserCage => {
                let (start, end) = if odd {
                    let cell = cell_center(pair, count / 2);
                    let x = in_band(self.target.x, ARENA_W * 0.52, ARENA_W, cell);
                    (Vec2::new(x, 0.0), Vec2::new(x, ARENA_H))
                } else {
                    let y = in_band(self.target.y, ARENA_H * 0.32, ARENA_H, even_cell);
                    (Vec2::new(0.0, y), Vec2::new(ARENA_W, y))
                };
                PatternInstance {
                    extent: end,
                    delay_ticks: self.stagger(pair, pair_count - 1),
                    ..self.at(AttackShape::Laser, start)
                }
            }
            PatternKind::HomingOrbs => {
                let aim = unit_or_down(self.target - self.origin);
                let pod = rotate(aim, fan_turn(index, count, 12_288));
                let spread = (self.spec.radius + 22.0).min(76.0);
                let spawn = clamp_point(self.origin + pod * spread);
                PatternInstance {
                    delay_ticks: self.stagger(index, count - 1),
                    ..self.projectile(spawn, unit_or_down(self.target - spawn))
                }
            }
            PatternKind::DelayedMinefield => {
                let columns = count.min(5);
                let rows = count.div_ceil(columns);
                let row = index / columns;
                let column = index % columns;
                let across = (f32::from(column) + 0.25 + 0.5 * rng.f32_01()) / f32::from(columns);
                let down = (f32::from(row) + 0.25 + 0.5 * rng.f32_01()) / f32::from(rows);
                let center = Vec2::new(
                    in_band(self.target.x, ARENA_W * 0.62, ARENA_W, across),
                    in_band(self.target.y, ARENA_H * 0.22, ARENA_H, down),
                );
                PatternInstance {
                    delay_ticks: 1 + self.stagger(index, count - 1),
                    ..self.at(AttackShape::HazardCircle, center)
                }
            }
            PatternKind::WaveCurtain => {
                let turn = self.phase.wrapping_add(ring_turn(index, count));
                let x = ARENA_W * (0.06 + 0.88 * cell_center(index, count));
                let y = self.origin.y + 34.0 * turn_direction(turn).y;
                self.projectile(Vec2::new(x, y), DOWN)
            }
            PatternKind::BlackHolePull => {
                let cell = cell_center(pair, if odd { count / 2 } else { pair_count });
                let x = self.flank_x(other_flank, 0.24 + 0.52 * cell);
                let y = in_band(self.target.y, ARENA_H * 0.22, ARENA_H, cell);
                PatternInstance {
                    extent: Vec2::new(120.0 + 0.9 * self.spec.speed, 0.0),
                    ..self.at(AttackShape::BlackHolePull, Vec2::new(x, y))
                }
            }
            PatternKind::SafeCorridor => {
                let cell = cell_center(pair, if odd { count / 2 } else { pair_count });
                let x = self.flank_x(other_flank, 0.12 + 0.76 * cell);
                self.projectile(Vec2::new(x, self.origin.y), DOWN)
            }
        }
    }
}

fn point_in_arena(point: Vec2) -> bool {
    (0.0..=ARENA_W).contains(&point.x) && (0.0..=ARENA_H).contains(&point.y)
}

fn clamp_point(point: Vec2) -> Vec2 {
    Vec2::new(point.x.clamp(0.0, ARENA_W), point.y.clamp(0.0, ARENA_H))
}

fn cell_center(index: u16, count: u16) -> f32 {
    (f32::from(index) + 0.5) / f32::from(count)
}

fn in_band(center: f32, width: f32, limit: f32, fraction: f32) -> f32 {
    let half = width * 0.5;
    center.clamp(half, limit - half) + (fraction - 0.5) * width
}

fn ring_turn(index: u16, count: u16) -> u16 {
    ((u32::from(index) << 16) / u32::from(count)) as u16
}

fn fan_turn(index: u16, count: u16, half_span: i32) -> u16 {
    if count == 1 {
        return 0;
    }
    let intervals = i32::from(count - 1);
    ((2 * i32::from(index) - intervals) * half_span / intervals) as u16
}

fn rotate(axis: Vec2, turn: u16) -> Vec2 {
    let direction = turn_direction(turn);
    axis * direction.x + axis.perpendicular() * direction.y
}

/// Angles are integer turns. A table and linear interpolation avoid libm
/// trig; IEEE square root restores unit length after interpolation.
fn turn_direction(turn: u16) -> Vec2 {
    let offset = turn % QUARTER_TURN;
    let cosine = quarter_sine(QUARTER_TURN - offset);
    let sine = quarter_sine(offset);
    unit_or_down(match turn / QUARTER_TURN {
        0 => Vec2::new(cosine, sine),
        1 => Vec2::new(-sine, cosine),
        2 => Vec2::new(-cosine, -sine),
        _ => Vec2::new(sine, -cosine),
    })
}

fn quarter_sine(offset: u16) -> f32 {
    const SAMPLES: [f32; 17] = [
        0.0,
        0.098_017_14,
        0.195_090_32,
        0.290_284_7,
        0.382_683_43,
        0.471_396_74,
        0.555_570_24,
        0.634_393_3,
        core::f32::consts::FRAC_1_SQRT_2,
        0.773_010_43,
        0.831_469_6,
        0.881_921_3,
        0.923_879_5,
        0.956_940_35,
        0.980_785_25,
        0.995_184_7,
        1.0,
    ];
    const STEP: u16 = QUARTER_TURN / 16;
    let index = usize::from(offset / STEP);
    let start = SAMPLES[index];
    let end = SAMPLES[(index + 1).min(16)];
    start + (end - start) * (f32::from(offset % STEP) / f32::from(STEP))
}

fn unit_or_down(direction: Vec2) -> Vec2 {
    let square = direction.length_squared();
    if square <= 1.0e-12 {
        DOWN
    } else {
        direction / square.sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::{AttackShape, EmissionError, PatternEmitter};
    use crate::script::{BossEncounterScript, PatternKind, PatternSpec, ALL_BOSS_SCRIPTS};
    use starsweep_math::{Vec2, ARENA_H, ARENA_W};

    const ORIGIN: Vec2 = Vec2::new(214.0, 120.0);
    const TARGET: Vec2 = Vec2::new(278.0, 604.0);
    const KINDS: [PatternKind; 14] = [
        PatternKind::RingScatter,
        PatternKind::TwinSpiral,
        PatternKind::AimedFan,
        PatternKind::CrossGrid,
        PatternKind::DelayedBurst,
        PatternKind::GravityArc,
        PatternKind::RefractingWall,
        PatternKind::SweepLaser,
        PatternKind::CrossLaserCage,
        PatternKind::HomingOrbs,
        PatternKind::DelayedMinefield,
        PatternKind::WaveCurtain,
        PatternKind::BlackHolePull,
        PatternKind::SafeCorridor,
    ];

    fn spec(kind: PatternKind, projectile_count: u8) -> PatternSpec {
        let spec = PatternSpec::new(
            kind,
            42,
            36,
            60,
            projectile_count,
            240.0,
            7.0,
            12.0,
            500,
            50,
        );
        assert!(spec.is_valid(ARENA_W, 8.0));
        spec
    }

    fn emit(kind: PatternKind, count: u8) -> super::PatternEmission {
        PatternEmitter::emit(spec(kind, count), ORIGIN, TARGET, 0xB055_2026)
            .unwrap_or_else(|error| panic!("{kind:?}: {error:?}"))
    }

    fn assert_shape(emission: &super::PatternEmission, expected: AttackShape) {
        assert!(emission.instances[..usize::from(emission.len)]
            .iter()
            .all(|instance| instance.shape == expected));
    }

    fn assert_point_in_arena(point: Vec2) {
        assert!((0.0..=ARENA_W).contains(&point.x), "{point:?}");
        assert!((0.0..=ARENA_H).contains(&point.y), "{point:?}");
    }

    fn assert_safe_lane(emission: &super::PatternEmission) {
        let lane = emission.lane;
        let width = lane.half_width * 2.0;
        assert!(width >= 2.8 * 8.0, "lane width is only {width}");
        assert!(lane.center_x - lane.half_width >= 0.0, "{lane:?}");
        assert!(lane.center_x + lane.half_width <= ARENA_W, "{lane:?}");
        assert!(emission.instances[..usize::from(emission.len)]
            .iter()
            .all(|instance| instance.lane == lane));
    }

    #[test]
    fn ring_scatter_distributes_its_full_projectile_ring() {
        let emission = emit(PatternKind::RingScatter, 16);
        assert_shape(&emission, AttackShape::Projectile);
        assert!(emission.instances[1..16]
            .iter()
            .any(|instance| instance.velocity != emission.instances[0].velocity));
        for instance in &emission.instances[..16] {
            assert_eq!(instance.position, ORIGIN);
            assert!((instance.velocity.length() - 240.0).abs() < 0.01);
        }
    }

    #[test]
    fn twin_spiral_emits_counter_rotating_delayed_streams() {
        let emission = emit(PatternKind::TwinSpiral, 12);
        assert_shape(&emission, AttackShape::Projectile);
        for pair in emission.instances[..12].chunks_exact(2) {
            assert!(pair[0].velocity.dot(pair[1].velocity) < -57_000.0);
            assert_eq!(pair[0].delay_ticks, pair[1].delay_ticks);
            assert_ne!(pair[0].position, pair[1].position);
        }
        assert_ne!(
            emission.instances[0].delay_ticks,
            emission.instances[2].delay_ticks
        );
    }

    #[test]
    fn aimed_fan_points_every_spoke_toward_the_target() {
        let emission = emit(PatternKind::AimedFan, 9);
        assert_shape(&emission, AttackShape::Projectile);
        let aim = (TARGET - ORIGIN).normalized();
        for instance in &emission.instances[..9] {
            assert!(instance.velocity.normalized().dot(aim) > 0.35);
            assert_eq!(instance.position, ORIGIN);
        }
        assert!(
            emission.instances[0]
                .velocity
                .cross(emission.instances[8].velocity)
                .abs()
                > 1.0
        );
    }

    #[test]
    fn cross_grid_alternates_horizontal_and_vertical_salvos() {
        let emission = emit(PatternKind::CrossGrid, 12);
        assert_shape(&emission, AttackShape::Projectile);
        for instance in &emission.instances[..12] {
            let velocity = instance.velocity;
            assert!((velocity.x == 0.0) ^ (velocity.y == 0.0));
            assert_point_in_arena(instance.position);
        }
        assert!(emission.instances[..12]
            .iter()
            .any(|instance| instance.velocity.x == 0.0));
        assert!(emission.instances[..12]
            .iter()
            .any(|instance| instance.velocity.y == 0.0));
    }

    #[test]
    fn delayed_burst_staggers_three_radial_waves() {
        let emission = emit(PatternKind::DelayedBurst, 9);
        assert_shape(&emission, AttackShape::Projectile);
        for wave in 0..3 {
            assert!(emission.instances[wave..9]
                .iter()
                .step_by(3)
                .all(|instance| {
                    instance.delay_ticks == emission.instances[wave].delay_ticks
                        && (instance.velocity.length() - emission.instances[wave].velocity.length())
                            .abs()
                            < 0.05
                }));
        }
        assert!(emission.instances[..9]
            .iter()
            .all(|instance| instance.delay_ticks > 0));
        assert!(emission.instances[0].velocity.length() < emission.instances[2].velocity.length());
    }

    #[test]
    fn gravity_arc_emits_separate_oriented_fan_hazards() {
        let emission = emit(PatternKind::GravityArc, 7);
        assert_shape(&emission, AttackShape::HazardArc);
        assert!(emission.instances[..7]
            .iter()
            .any(|instance| instance.extent != emission.instances[0].extent));
        for instance in &emission.instances[..7] {
            assert_point_in_arena(instance.position);
            assert!((instance.extent.length() - 1.0).abs() < 0.001);
            assert_eq!(instance.velocity, Vec2::ZERO);
        }
    }

    #[test]
    fn refracting_wall_scales_and_bends_individual_shots() {
        let emission = emit(PatternKind::RefractingWall, 12);
        assert_shape(&emission, AttackShape::Projectile);
        assert!(emission.instances[..12]
            .iter()
            .any(|instance| instance.velocity.x > 1.0));
        assert!(emission.instances[..12]
            .iter()
            .any(|instance| instance.velocity.x < -1.0));
        assert!(emission.instances[..12]
            .iter()
            .all(|instance| instance.position.y <= ORIGIN.y + 32.0));
    }

    #[test]
    fn sweep_laser_warns_with_a_full_height_moving_beam() {
        let emission = emit(PatternKind::SweepLaser, 3);
        assert_shape(&emission, AttackShape::Laser);
        for laser in &emission.instances[..3] {
            assert_eq!(laser.position.y, 0.0);
            assert_eq!(laser.extent.y, ARENA_H);
            assert_eq!(laser.position.x, laser.extent.x);
            assert_ne!(laser.velocity.x, 0.0);
            assert_eq!(laser.velocity.y, 0.0);
            assert!((laser.velocity.x * f32::from(laser.active_ticks) / 60.0).abs() <= ARENA_W);
        }
    }

    #[test]
    fn cross_laser_cage_alternates_full_width_and_height_beams() {
        let emission = emit(PatternKind::CrossLaserCage, 8);
        assert_shape(&emission, AttackShape::Laser);
        assert!(emission.instances[..8].iter().any(|laser| {
            laser.position.x == 0.0
                && laser.extent.x == ARENA_W
                && laser.position.y == laser.extent.y
        }));
        assert!(emission.instances[..8].iter().any(|laser| {
            laser.position.y == 0.0
                && laser.extent.y == ARENA_H
                && laser.position.x == laser.extent.x
        }));
    }

    #[test]
    fn homing_orbs_spawn_in_a_fan_aimed_at_the_target() {
        let emission = emit(PatternKind::HomingOrbs, 6);
        assert_shape(&emission, AttackShape::Projectile);
        for orb in &emission.instances[..6] {
            assert!(
                orb.velocity
                    .normalized()
                    .dot((TARGET - orb.position).normalized())
                    > 0.99
            );
            assert!(orb.position.distance(ORIGIN) <= 76.0);
        }
        assert!(emission.instances[..6]
            .iter()
            .any(|instance| instance.delay_ticks != emission.instances[0].delay_ticks));
    }

    #[test]
    fn minefield_seeds_staggered_dangerous_circles() {
        let first = emit(PatternKind::DelayedMinefield, 12);
        let second = emit(PatternKind::DelayedMinefield, 12);
        assert_shape(&first, AttackShape::HazardCircle);
        assert!(first.instances[..12]
            .iter()
            .all(|instance| instance.delay_ticks > 0));
        assert!(first.instances[..12]
            .iter()
            .any(|instance| instance.position != first.instances[0].position));
        assert_same_instance_bits(&first.instances[..12], &second.instances[..12]);
    }

    #[test]
    fn wave_curtain_combines_spaced_columns_and_rolling_launch_rows() {
        let emission = emit(PatternKind::WaveCurtain, 12);
        assert_shape(&emission, AttackShape::Projectile);
        assert!(emission.instances[..12]
            .iter()
            .all(|instance| instance.velocity.x == 0.0 && instance.velocity.y == 240.0));
        let first_row = emission.instances[0].position.y;
        assert!(emission.instances[..12]
            .iter()
            .any(|instance| instance.position.y != first_row));
        assert!(emission.instances[..12]
            .iter()
            .any(|instance| instance.position.x != emission.instances[0].position.x));
    }

    #[test]
    fn black_hole_generates_stationary_pull_centers_and_acceleration() {
        let emission = emit(PatternKind::BlackHolePull, 4);
        assert_shape(&emission, AttackShape::BlackHolePull);
        for hole in &emission.instances[..4] {
            assert_eq!(hole.velocity, Vec2::ZERO);
            assert_eq!(hole.extent.y, 0.0);
            assert!(hole.extent.x > 0.0);
            assert!((hole.position.x - emission.lane.center_x).abs() >= emission.lane.half_width);
        }
    }

    #[test]
    fn safe_corridor_emits_visible_geometry_and_projectiles_on_both_flanks() {
        let emission = emit(PatternKind::SafeCorridor, 8);
        assert_eq!(emission.instances[0].shape, AttackShape::SafeCorridor);
        assert!(emission.instances[1..9]
            .iter()
            .all(|instance| instance.shape == AttackShape::Projectile));
        let marker = emission.instances[0];
        assert_eq!(marker.position.x, emission.lane.center_x);
        assert_eq!(marker.extent.x, emission.lane.half_width);
        assert_eq!(marker.extent.y, ARENA_H * 0.5);
        assert!(emission.instances[1..9].iter().any(|instance| {
            instance.position.x < emission.lane.center_x - emission.lane.half_width
        }));
        assert!(emission.instances[1..9].iter().any(|instance| {
            instance.position.x > emission.lane.center_x + emission.lane.half_width
        }));
    }

    fn assert_same_instance_bits(
        left: &[super::PatternInstance],
        right: &[super::PatternInstance],
    ) {
        assert_eq!(left.len(), right.len());
        for (left, right) in left.iter().zip(right) {
            assert_eq!(left.kind, right.kind);
            assert_eq!(left.shape, right.shape);
            assert_eq!(left.position.x.to_bits(), right.position.x.to_bits());
            assert_eq!(left.position.y.to_bits(), right.position.y.to_bits());
            assert_eq!(left.velocity.x.to_bits(), right.velocity.x.to_bits());
            assert_eq!(left.velocity.y.to_bits(), right.velocity.y.to_bits());
            assert_eq!(left.extent.x.to_bits(), right.extent.x.to_bits());
            assert_eq!(left.extent.y.to_bits(), right.extent.y.to_bits());
            assert_eq!(left.radius.to_bits(), right.radius.to_bits());
            assert_eq!(left.damage.to_bits(), right.damage.to_bits());
            assert_eq!(left.delay_ticks, right.delay_ticks);
            assert_eq!(left.telegraph_ticks, right.telegraph_ticks);
            assert_eq!(left.active_ticks, right.active_ticks);
            assert_eq!(left.lane.center_x.to_bits(), right.lane.center_x.to_bits());
            assert_eq!(
                left.lane.half_width.to_bits(),
                right.lane.half_width.to_bits()
            );
        }
    }

    fn assert_same_emission_bits(left: &super::PatternEmission, right: &super::PatternEmission) {
        assert_eq!(left.len, right.len);
        assert_eq!(left.lane.center_x.to_bits(), right.lane.center_x.to_bits());
        assert_eq!(
            left.lane.half_width.to_bits(),
            right.lane.half_width.to_bits()
        );
        assert_same_instance_bits(&left.instances, &right.instances);
    }

    #[test]
    fn all_fourteen_attack_kinds_have_distinct_shape_or_behavior() {
        let outputs = KINDS.map(|kind| emit(kind, 8));
        assert_eq!(outputs[0].instances[0].shape, AttackShape::Projectile);
        assert_eq!(outputs[1].instances[0].shape, AttackShape::Projectile);
        assert_ne!(
            outputs[0].instances[0].position,
            outputs[1].instances[0].position
        );
        assert_eq!(outputs[2].instances[0].shape, AttackShape::Projectile);
        assert_eq!(outputs[3].instances[0].shape, AttackShape::Projectile);
        assert_eq!(outputs[4].instances[0].shape, AttackShape::Projectile);
        assert_eq!(outputs[5].instances[0].shape, AttackShape::HazardArc);
        assert_eq!(outputs[6].instances[0].shape, AttackShape::Projectile);
        assert_eq!(outputs[7].instances[0].shape, AttackShape::Laser);
        assert_eq!(outputs[8].instances[0].shape, AttackShape::Laser);
        assert_ne!(
            outputs[7].instances[0].extent,
            outputs[8].instances[0].extent
        );
        assert_eq!(outputs[9].instances[0].shape, AttackShape::Projectile);
        assert_eq!(outputs[10].instances[0].shape, AttackShape::HazardCircle);
        assert_eq!(outputs[11].instances[0].shape, AttackShape::Projectile);
        assert_eq!(outputs[12].instances[0].shape, AttackShape::BlackHolePull);
        assert_eq!(outputs[13].instances[0].shape, AttackShape::SafeCorridor);
        assert_eq!(outputs[13].len, 9);
    }

    #[test]
    fn repeated_emissions_match_in_every_output_float_bit() {
        for kind in KINDS {
            let first = emit(kind, 12);
            let second = emit(kind, 12);
            assert_same_emission_bits(&first, &second);
            assert_safe_lane(&first);
        }
    }

    #[test]
    fn every_real_boss_pattern_emits_bounded_safe_geometry() {
        for script in ALL_BOSS_SCRIPTS {
            for (phase_index, phase) in [script.phase_one, script.phase_two, script.phase_three]
                .into_iter()
                .enumerate()
            {
                for attack in [Some(phase.primary), phase.secondary].into_iter().flatten() {
                    check_script_pattern(script, phase_index, attack);
                }
            }
        }
    }

    #[test]
    fn composite_primary_and_secondary_attacks_share_the_safe_lane() {
        for script in ALL_BOSS_SCRIPTS {
            for phase in [script.phase_one, script.phase_two, script.phase_three] {
                let Some(secondary) = phase.secondary else {
                    continue;
                };
                assert_eq!(
                    phase.primary.safe_lane_center_permille, secondary.safe_lane_center_permille,
                    "{:?}",
                    script.boss
                );
                let overlap_permille = phase
                    .primary
                    .safe_lane_width_permille
                    .min(secondary.safe_lane_width_permille);
                assert!(
                    ARENA_W * f32::from(overlap_permille) / 1_000.0 >= 2.8 * 8.0,
                    "{:?} composite safe lane",
                    script.boss
                );
                let seed = u32::from(script.boss as u8);
                let primary = emit_with_spec(phase.primary, seed);
                let secondary = emit_with_spec(secondary, seed);
                assert_eq!(
                    primary.lane.center_x, secondary.lane.center_x,
                    "{:?}",
                    script.boss
                );
                assert!(primary.lane.half_width <= secondary.lane.half_width);
            }
        }
    }

    fn emit_with_spec(spec: PatternSpec, seed: u32) -> super::PatternEmission {
        PatternEmitter::emit(spec, ORIGIN, TARGET, seed)
            .unwrap_or_else(|error| panic!("{:?}: {error:?}", spec.kind))
    }

    fn check_script_pattern(script: BossEncounterScript, phase: usize, spec: PatternSpec) {
        assert!(
            spec.is_valid(ARENA_W, 8.0),
            "{:?} {phase}: {spec:?}",
            script.boss
        );
        let output = PatternEmitter::emit(
            spec,
            Vec2::new(ARENA_W * 0.5, ARENA_H * 0.2),
            Vec2::new(ARENA_W * 0.62, ARENA_H * 0.8),
            (u32::from(script.boss as u8) << 16) | phase as u32,
        )
        .unwrap_or_else(|error| panic!("{:?} {phase} {:?}: {error:?}", script.boss, spec.kind));
        assert_safe_lane(&output);
        assert!(output.len > 0 && output.len <= 64);
        if spec.kind == PatternKind::SweepLaser && spec.speed > 0.0 {
            assert!(output.instances[..usize::from(output.len)]
                .iter()
                .all(|laser| laser.velocity.x != 0.0));
        }
        for attack in &output.instances[..usize::from(output.len)] {
            assert_eq!(attack.kind, spec.kind);
            assert_point_in_arena(attack.position);
            assert!(attack.velocity.is_finite());
            assert!(attack.velocity.length() <= 2_000.01);
            assert!(attack.extent.is_finite());
            assert!(attack.extent.x.abs() <= 2_000.0);
            assert!(attack.extent.y.abs() <= ARENA_H);
            assert!(attack.radius.is_finite() && (0.0..=800.0).contains(&attack.radius));
            assert!(attack.damage.is_finite() && (0.0..=10_000.0).contains(&attack.damage));
            assert_eq!(attack.telegraph_ticks, spec.telegraph_ticks);
            assert_eq!(attack.active_ticks, spec.active_ticks);
        }
    }

    #[test]
    fn invalid_script_specs_and_unsafe_lanes_are_rejected() {
        let base = spec(PatternKind::AimedFan, 8);
        assert_eq!(
            PatternEmitter::emit(
                PatternSpec {
                    speed: f32::NAN,
                    ..base
                },
                ORIGIN,
                TARGET,
                1,
            ),
            Err(EmissionError::InvalidSpec)
        );
        for invalid in [
            PatternSpec {
                damage: f32::INFINITY,
                ..base
            },
            PatternSpec {
                radius: f32::NAN,
                ..base
            },
            PatternSpec {
                speed: -1.0,
                ..base
            },
            PatternSpec {
                damage: 10_001.0,
                ..base
            },
            PatternSpec {
                radius: 801.0,
                ..base
            },
            PatternSpec {
                telegraph_ticks: 0,
                ..base
            },
            PatternSpec {
                active_ticks: 0,
                ..base
            },
            PatternSpec {
                cooldown_ticks: 0,
                ..base
            },
            PatternSpec {
                projectile_count: 0,
                ..base
            },
            PatternSpec {
                projectile_count: 65,
                ..base
            },
            PatternSpec {
                safe_lane_width_permille: 49,
                ..base
            },
            PatternSpec {
                safe_lane_width_permille: 1_001,
                ..base
            },
            PatternSpec {
                safe_lane_center_permille: 1_001,
                ..base
            },
        ] {
            assert_eq!(
                PatternEmitter::emit(invalid, ORIGIN, TARGET, 1),
                Err(EmissionError::InvalidSpec),
                "{invalid:?}"
            );
        }
    }

    #[test]
    fn nonfinite_or_out_of_arena_input_points_are_rejected() {
        let valid = spec(PatternKind::RingScatter, 8);
        for (origin, target) in [
            (Vec2::new(f32::NAN, 0.0), TARGET),
            (Vec2::new(0.0, f32::INFINITY), TARGET),
            (Vec2::new(-1.0, ORIGIN.y), TARGET),
            (ORIGIN, Vec2::new(ARENA_W + 1.0, TARGET.y)),
        ] {
            assert_eq!(
                PatternEmitter::emit(valid, origin, target, 1),
                Err(EmissionError::InvalidGeometry)
            );
        }
    }

    #[test]
    fn corridor_marker_reserves_a_slot_and_rejects_overflow() {
        let full = spec(PatternKind::RingScatter, 64);
        let emission = PatternEmitter::emit(full, ORIGIN, TARGET, 1).unwrap();
        assert_eq!(emission.len, 64);
        let overflow = spec(PatternKind::SafeCorridor, 64);
        assert_eq!(
            PatternEmitter::emit(overflow, ORIGIN, TARGET, 1),
            Err(EmissionError::Capacity)
        );
    }

    #[test]
    fn exact_ship_clearance_boundary_is_accepted() {
        let minimum = PatternSpec {
            safe_lane_width_permille: 50,
            ..spec(PatternKind::AimedFan, 1)
        };
        assert!(minimum.is_valid(ARENA_W, 8.0));
        let emission = PatternEmitter::emit(minimum, ORIGIN, TARGET, 0).unwrap();
        assert_eq!(emission.lane.half_width * 2.0, ARENA_W * 0.05);
        assert!(emission.lane.half_width * 2.0 >= 2.8 * 8.0);
    }
}
