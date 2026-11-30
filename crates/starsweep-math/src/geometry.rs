use core::f64::consts::{FRAC_PI_2, PI};

use crate::{finite_or, Vec2};

/// Squared distance to the closed segment, saturating to `f32::MAX`.
pub fn point_segment_distance_squared(point: Vec2, start: Vec2, end: Vec2) -> f32 {
    segment_distance_squared(point, start, end).min(f64::from(f32::MAX)) as f32
}

/// Distance to the closed segment, saturating to `f32::MAX`.
pub fn distance_point_to_segment(point: Vec2, start: Vec2, end: Vec2) -> f32 {
    segment_distance_squared(point, start, end)
        .sqrt()
        .min(f64::from(f32::MAX)) as f32
}

fn segment_distance_squared(point: Vec2, start: Vec2, end: Vec2) -> f64 {
    if !point.is_finite() || !start.is_finite() || !end.is_finite() {
        return f64::INFINITY;
    }

    let segment_x = f64::from(end.x) - f64::from(start.x);
    let segment_y = f64::from(end.y) - f64::from(start.y);
    let from_start_x = f64::from(point.x) - f64::from(start.x);
    let from_start_y = f64::from(point.y) - f64::from(start.y);
    let projection = from_start_x * segment_x + from_start_y * segment_y;
    if projection <= 0.0 {
        return from_start_x * from_start_x + from_start_y * from_start_y;
    }

    let from_end_x = f64::from(point.x) - f64::from(end.x);
    let from_end_y = f64::from(point.y) - f64::from(end.y);
    if from_end_x * segment_x + from_end_y * segment_y >= 0.0 {
        return from_end_x * from_end_x + from_end_y * from_end_y;
    }

    let cross = from_start_x * segment_y - from_start_y * segment_x;
    cross * cross / (segment_x * segment_x + segment_y * segment_y)
}

/// Tests a circle against a swept circle (capsule), including tangency.
pub fn circle_capsule_intersects(
    circle_center: Vec2,
    circle_radius: f32,
    segment_start: Vec2,
    segment_end: Vec2,
    capsule_radius: f32,
) -> bool {
    if !circle_radius.is_finite()
        || !capsule_radius.is_finite()
        || circle_radius < 0.0
        || capsule_radius < 0.0
    {
        return false;
    }

    let radius = f64::from(circle_radius) + f64::from(capsule_radius);
    segment_distance_squared(circle_center, segment_start, segment_end) <= radius * radius
}

pub fn circle_intersects_circle(
    center_a: Vec2,
    radius_a: f32,
    center_b: Vec2,
    radius_b: f32,
) -> bool {
    if !center_a.is_finite()
        || !center_b.is_finite()
        || !radius_a.is_finite()
        || !radius_b.is_finite()
        || radius_a < 0.0
        || radius_b < 0.0
    {
        return false;
    }

    let delta_x = f64::from(center_a.x) - f64::from(center_b.x);
    let delta_y = f64::from(center_a.y) - f64::from(center_b.y);
    let radius = f64::from(radius_a) + f64::from(radius_b);
    delta_x * delta_x + delta_y * delta_y <= radius * radius
}

/// Tests a closed circular sector. The forward vector need not be a unit vector;
/// the angular half-width is clamped to `[0, π]`.
pub fn point_in_fan(
    point: Vec2,
    origin: Vec2,
    forward: Vec2,
    max_distance: f32,
    half_angle_radians: f32,
) -> bool {
    if !point.is_finite()
        || !origin.is_finite()
        || !forward.is_finite()
        || forward == Vec2::ZERO
        || !max_distance.is_finite()
        || !half_angle_radians.is_finite()
        || max_distance < 0.0
    {
        return false;
    }

    let delta_x = f64::from(point.x) - f64::from(origin.x);
    let delta_y = f64::from(point.y) - f64::from(origin.y);
    let distance_squared = delta_x * delta_x + delta_y * delta_y;
    let radius = f64::from(max_distance);
    if distance_squared > radius * radius {
        return false;
    }
    if distance_squared == 0.0 || half_angle_radians >= core::f32::consts::PI {
        return true;
    }

    let forward_x = f64::from(forward.x);
    let forward_y = f64::from(forward.y);
    let dot = delta_x * forward_x + delta_y * forward_y;
    let cross = (delta_x * forward_y - delta_y * forward_x).abs();
    let half_angle = f64::from(half_angle_radians.max(0.0));
    if half_angle <= FRAC_PI_2 {
        dot >= 0.0
            && cross * sin_quarter_turn(FRAC_PI_2 - half_angle)
                <= dot * sin_quarter_turn(half_angle)
    } else {
        dot >= 0.0
            || cross * sin_quarter_turn(half_angle - FRAC_PI_2)
                >= -dot * sin_quarter_turn(PI - half_angle)
    }
}

/// Sine on `[0, π/2]` with fixed arithmetic across native and WASM.
fn sin_quarter_turn(angle: f64) -> f64 {
    const COEFFICIENTS: [f64; 8] = [
        1.0 / 355_687_428_096_000.0,
        -1.0 / 1_307_674_368_000.0,
        1.0 / 6_227_020_800.0,
        -1.0 / 39_916_800.0,
        1.0 / 362_880.0,
        -1.0 / 5_040.0,
        1.0 / 120.0,
        -1.0 / 6.0,
    ];
    let squared = angle * angle;
    let tail = COEFFICIENTS
        .into_iter()
        .fold(0.0, |sum, coefficient| sum * squared + coefficient);
    angle * (1.0 + squared * tail)
}

/// Evaluates a cubic Bézier segment at `t` clamped to `[0, 1]`.
pub fn cubic_bezier(p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2, t: f32) -> Vec2 {
    if !p0.is_finite() || !p1.is_finite() || !p2.is_finite() || !p3.is_finite() {
        return Vec2::ZERO;
    }

    let t = f64::from(finite_or(t, 0.0).clamp(0.0, 1.0));
    let inverse = 1.0 - t;
    spline_point(
        [p0, p1, p2, p3],
        [
            inverse * inverse * inverse,
            3.0 * inverse * inverse * t,
            3.0 * inverse * t * t,
            t * t * t,
        ],
    )
}

/// Evaluates the uniform Catmull–Rom segment from `p1` to `p2`, clamping `t`.
pub fn catmull_rom(p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2, t: f32) -> Vec2 {
    if !p0.is_finite() || !p1.is_finite() || !p2.is_finite() || !p3.is_finite() {
        return Vec2::ZERO;
    }

    let t = f64::from(finite_or(t, 0.0).clamp(0.0, 1.0));
    let inverse = 1.0 - t;
    let squared = t * t;
    spline_point(
        [p0, p1, p2, p3],
        [
            -0.5 * t * inverse * inverse,
            inverse * (1.0 + t - 1.5 * squared),
            t * (0.5 + 2.0 * t - 1.5 * squared),
            -0.5 * squared * inverse,
        ],
    )
}

fn spline_point(points: [Vec2; 4], weights: [f64; 4]) -> Vec2 {
    let (sum_x, sum_y) =
        points
            .into_iter()
            .zip(weights)
            .fold((0.0, 0.0), |(sum_x, sum_y), (point, weight)| {
                (
                    sum_x + weight * f64::from(point.x),
                    sum_y + weight * f64::from(point.y),
                )
            });
    let limit = f64::from(f32::MAX);
    Vec2::new(
        sum_x.clamp(-limit, limit) as f32,
        sum_y.clamp(-limit, limit) as f32,
    )
}

#[cfg(test)]
mod tests {
    use super::{
        catmull_rom, circle_capsule_intersects, circle_intersects_circle, cubic_bezier,
        distance_point_to_segment, point_in_fan, point_segment_distance_squared,
    };
    use crate::Vec2;

    #[test]
    fn segment_distance_projects_to_the_interior() {
        assert_eq!(
            distance_point_to_segment(Vec2::new(4.0, 3.0), Vec2::ZERO, Vec2::new(8.0, 0.0)),
            3.0
        );
        assert_eq!(
            point_segment_distance_squared(Vec2::new(4.0, 3.0), Vec2::ZERO, Vec2::new(8.0, 0.0)),
            9.0
        );
    }

    #[test]
    fn segment_distance_clamps_projection_to_endpoints() {
        assert_eq!(
            distance_point_to_segment(Vec2::new(-3.0, 4.0), Vec2::ZERO, Vec2::new(8.0, 0.0)),
            5.0
        );
        assert_eq!(
            distance_point_to_segment(Vec2::new(12.0, 0.0), Vec2::ZERO, Vec2::new(8.0, 0.0)),
            4.0
        );
    }

    #[test]
    fn degenerate_segment_distance_reduces_to_point_distance() {
        assert_eq!(
            distance_point_to_segment(Vec2::new(3.0, 4.0), Vec2::ZERO, Vec2::ZERO),
            5.0
        );
    }

    #[test]
    fn non_finite_segment_inputs_produce_safe_distance() {
        assert_eq!(
            distance_point_to_segment(Vec2::new(f32::NAN, 0.0), Vec2::ZERO, Vec2::ONE),
            f32::MAX
        );
        assert_eq!(
            point_segment_distance_squared(Vec2::ZERO, Vec2::ZERO, Vec2::new(f32::INFINITY, 0.0)),
            f32::MAX
        );
    }

    #[test]
    fn circle_capsule_detects_crossing_and_tangent_contact() {
        let start = Vec2::new(0.0, 0.0);
        let end = Vec2::new(10.0, 0.0);
        assert!(circle_capsule_intersects(
            Vec2::new(5.0, 2.0),
            1.0,
            start,
            end,
            1.0
        ));
        assert!(circle_capsule_intersects(
            Vec2::new(5.0, 2.01),
            1.0,
            start,
            end,
            1.01
        ));
    }

    #[test]
    fn circle_capsule_rejects_clear_misses_and_negative_radii() {
        let start = Vec2::ZERO;
        let end = Vec2::new(10.0, 0.0);
        assert!(!circle_capsule_intersects(
            Vec2::new(5.0, 3.0),
            1.0,
            start,
            end,
            1.0
        ));
        assert!(!circle_capsule_intersects(
            Vec2::new(5.0, 0.0),
            -1.0,
            start,
            end,
            1.0
        ));
    }

    #[test]
    fn zero_length_capsule_is_a_circle() {
        assert!(circle_capsule_intersects(
            Vec2::new(3.0, 4.0),
            2.0,
            Vec2::ZERO,
            Vec2::ZERO,
            3.0
        ));
        assert!(!circle_capsule_intersects(
            Vec2::new(3.0, 4.0),
            1.0,
            Vec2::ZERO,
            Vec2::ZERO,
            2.0
        ));
    }

    #[test]
    fn circle_capsule_rejects_non_finite_geometry() {
        assert!(!circle_capsule_intersects(
            Vec2::ZERO,
            1.0,
            Vec2::ZERO,
            Vec2::new(f32::NAN, 0.0),
            1.0
        ));
        assert!(!circle_capsule_intersects(
            Vec2::ZERO,
            f32::INFINITY,
            Vec2::ZERO,
            Vec2::ONE,
            1.0
        ));
    }

    #[test]
    fn circle_circle_collision_includes_tangent_edges() {
        assert!(circle_intersects_circle(
            Vec2::ZERO,
            3.0,
            Vec2::new(5.0, 0.0),
            2.0
        ));
        assert!(!circle_intersects_circle(
            Vec2::ZERO,
            3.0,
            Vec2::new(5.01, 0.0),
            2.0
        ));
    }

    #[test]
    fn circle_circle_collision_rejects_invalid_radii() {
        assert!(!circle_intersects_circle(Vec2::ZERO, -1.0, Vec2::ONE, 1.0));
        assert!(!circle_intersects_circle(
            Vec2::ZERO,
            1.0,
            Vec2::ONE,
            f32::NAN
        ));
    }

    #[test]
    fn fan_contains_forward_points_and_includes_its_boundary() {
        let origin = Vec2::ZERO;
        let forward = Vec2::new(1.0, 0.0);
        assert!(point_in_fan(
            Vec2::new(10.0, 0.0),
            origin,
            forward,
            12.0,
            0.25
        ));
        assert!(point_in_fan(
            Vec2::new(10.0, 10.0 * 0.25_f32.tan()),
            origin,
            forward,
            20.0,
            0.25
        ));
    }

    #[test]
    fn fan_rejects_points_behind_or_outside_its_range() {
        let origin = Vec2::ZERO;
        let forward = Vec2::new(0.0, 1.0);
        assert!(!point_in_fan(
            Vec2::new(0.0, -1.0),
            origin,
            forward,
            10.0,
            0.5
        ));
        assert!(!point_in_fan(
            Vec2::new(0.0, 11.0),
            origin,
            forward,
            10.0,
            0.5
        ));
    }

    #[test]
    fn fan_treats_the_origin_as_inside_and_rejects_invalid_directions() {
        assert!(point_in_fan(
            Vec2::ZERO,
            Vec2::ZERO,
            Vec2::new(1.0, 0.0),
            0.0,
            0.0
        ));
        assert!(!point_in_fan(Vec2::ONE, Vec2::ZERO, Vec2::ZERO, 10.0, 1.0));
        assert!(!point_in_fan(
            Vec2::ONE,
            Vec2::ZERO,
            Vec2::ONE,
            f32::NAN,
            1.0
        ));
    }

    #[test]
    fn full_angle_fan_contains_every_direction_within_radius() {
        assert!(point_in_fan(
            Vec2::new(-2.0, 0.0),
            Vec2::ZERO,
            Vec2::new(1.0, 0.0),
            2.0,
            core::f32::consts::PI
        ));
    }

    #[test]
    fn cubic_bezier_hits_both_endpoints() {
        let p0 = Vec2::new(1.0, 2.0);
        let p1 = Vec2::new(3.0, 7.0);
        let p2 = Vec2::new(8.0, 5.0);
        let p3 = Vec2::new(10.0, -1.0);
        assert_eq!(cubic_bezier(p0, p1, p2, p3, 0.0), p0);
        assert_eq!(cubic_bezier(p0, p1, p2, p3, 1.0), p3);
    }

    #[test]
    fn cubic_bezier_preserves_a_straight_line() {
        let point = cubic_bezier(
            Vec2::ZERO,
            Vec2::new(1.0, 2.0),
            Vec2::new(2.0, 4.0),
            Vec2::new(3.0, 6.0),
            0.5,
        );
        assert!((point.x - 1.5).abs() < 1.0e-6);
        assert!((point.y - 3.0).abs() < 1.0e-6);
    }

    #[test]
    fn cubic_bezier_clamps_parameter_and_safely_handles_invalid_inputs() {
        let points = [Vec2::ZERO, Vec2::ONE, Vec2::ONE, Vec2::new(2.0, 3.0)];
        assert_eq!(
            cubic_bezier(points[0], points[1], points[2], points[3], -1.0),
            points[0]
        );
        assert_eq!(
            cubic_bezier(points[0], points[1], points[2], points[3], 2.0),
            points[3]
        );
        assert_eq!(
            cubic_bezier(
                Vec2::new(f32::NAN, 0.0),
                points[1],
                points[2],
                points[3],
                0.5
            ),
            Vec2::ZERO
        );
    }

    #[test]
    fn catmull_rom_interpolates_its_middle_control_points() {
        let points = [
            Vec2::ZERO,
            Vec2::new(2.0, 3.0),
            Vec2::new(8.0, 7.0),
            Vec2::new(9.0, 1.0),
        ];
        assert_eq!(
            catmull_rom(points[0], points[1], points[2], points[3], 0.0),
            points[1]
        );
        assert_eq!(
            catmull_rom(points[0], points[1], points[2], points[3], 1.0),
            points[2]
        );
    }

    #[test]
    fn catmull_rom_has_constant_velocity_for_collinear_even_controls() {
        let curve = catmull_rom(
            Vec2::new(-1.0, -2.0),
            Vec2::ZERO,
            Vec2::new(1.0, 2.0),
            Vec2::new(2.0, 4.0),
            0.5,
        );
        assert!((curve.x - 0.5).abs() < 1.0e-6);
        assert!((curve.y - 1.0).abs() < 1.0e-6);
    }

    #[test]
    fn catmull_rom_clamps_parameter_and_sanitizes_bad_points() {
        let points = [Vec2::ZERO, Vec2::ONE, Vec2::new(2.0, 3.0), Vec2::splat(4.0)];
        assert_eq!(
            catmull_rom(points[0], points[1], points[2], points[3], -1.0),
            points[1]
        );
        assert_eq!(
            catmull_rom(points[0], points[1], points[2], points[3], 2.0),
            points[2]
        );
        assert_eq!(
            catmull_rom(
                Vec2::ZERO,
                Vec2::new(0.0, f32::INFINITY),
                points[2],
                points[3],
                0.5
            ),
            Vec2::ZERO
        );
    }

    #[test]
    fn spline_evaluation_stays_finite_for_extreme_finite_controls() {
        let extreme = Vec2::splat(f32::MAX);
        assert!(cubic_bezier(-extreme, extreme, -extreme, extreme, 0.5).is_finite());
        assert!(catmull_rom(extreme, -extreme, extreme, -extreme, 0.5).is_finite());
    }
}
