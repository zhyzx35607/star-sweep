//! Shared simulation coordinates, geometry, and deterministic random streams.
#![forbid(unsafe_code)]

mod geometry;
mod rng;
mod vec2;

pub use geometry::{
    catmull_rom, circle_capsule_intersects, circle_intersects_circle, cubic_bezier,
    distance_point_to_segment, point_in_fan, point_segment_distance_squared,
};
pub use rng::{
    f32_01, hash32, range_f32, range_usize, shuffle, weighted_pick, DeterministicRng, FxRng,
    GameRng,
};
pub use vec2::{finite_or, safe_normalize, Vec2, NORMALIZE_EPSILON};

pub const ARENA_W: f32 = 450.0;
pub const ARENA_H: f32 = 800.0;

/// Checks scalars or vectors in debug builds and tests. Does not evaluate the
/// arguments in production builds.
#[macro_export]
macro_rules! assert_finite {
    ($($value:expr),+ $(,)?) => {
        if cfg!(any(debug_assertions, test)) {
            $(assert!(($value).is_finite(), "non-finite value: {}", stringify!($value));)+
        }
    };
}
