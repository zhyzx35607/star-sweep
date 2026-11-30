use core::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

pub const NORMALIZE_EPSILON: f32 = 1.0e-6;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const ZERO: Self = Self::new(0.0, 0.0);
    pub const ONE: Self = Self::new(1.0, 1.0);

    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub const fn splat(value: f32) -> Self {
        Self::new(value, value)
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y
    }

    pub fn cross(self, other: Self) -> f32 {
        self.x * other.y - self.y * other.x
    }

    pub fn length_squared(self) -> f32 {
        self.dot(self)
    }

    pub fn length(self) -> f32 {
        let length = self.x.hypot(self.y);
        finite_or(length, f32::MAX)
    }

    pub fn distance(self, other: Self) -> f32 {
        (self - other).length()
    }

    pub fn perpendicular(self) -> Self {
        Self::new(-self.y, self.x)
    }

    pub fn normalized(self) -> Self {
        safe_normalize(self)
    }

    pub fn clamp_length(self, max_length: f32) -> Self {
        if !self.is_finite() || !max_length.is_finite() || max_length <= 0.0 {
            return Self::ZERO;
        }

        let length = self.length();
        if length <= max_length {
            self
        } else {
            safe_normalize(self) * max_length
        }
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = finite_or(t, 0.0);
        self + (other - self) * t
    }

    pub fn component_min(self, other: Self) -> Self {
        Self::new(self.x.min(other.x), self.y.min(other.y))
    }

    pub fn component_max(self, other: Self) -> Self {
        Self::new(self.x.max(other.x), self.y.max(other.y))
    }
}

pub fn finite_or(value: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value
    } else if fallback.is_finite() {
        fallback
    } else {
        0.0
    }
}

pub fn safe_normalize(vector: Vec2) -> Vec2 {
    if !vector.is_finite() {
        return Vec2::ZERO;
    }

    let scale = vector.x.abs().max(vector.y.abs());
    if scale == 0.0 {
        return Vec2::ZERO;
    }

    let scaled = Vec2::new(vector.x / scale, vector.y / scale);
    let scaled_length = scaled.x.hypot(scaled.y);
    if scale <= NORMALIZE_EPSILON
        && f64::from(scale) * f64::from(scaled_length) <= f64::from(NORMALIZE_EPSILON)
    {
        return Vec2::ZERO;
    }

    let normalized = scaled / scaled_length;
    if normalized.is_finite() {
        normalized
    } else {
        Vec2::ZERO
    }
}

impl Add for Vec2 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Self::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl AddAssign for Vec2 {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

impl Sub for Vec2 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        Self::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl SubAssign for Vec2 {
    fn sub_assign(&mut self, rhs: Self) {
        *self = *self - rhs;
    }
}

impl Mul<f32> for Vec2 {
    type Output = Self;

    fn mul(self, rhs: f32) -> Self::Output {
        Self::new(self.x * rhs, self.y * rhs)
    }
}

impl Mul<Vec2> for f32 {
    type Output = Vec2;

    fn mul(self, rhs: Vec2) -> Self::Output {
        rhs * self
    }
}

impl Div<f32> for Vec2 {
    type Output = Self;

    fn div(self, rhs: f32) -> Self::Output {
        Self::new(self.x / rhs, self.y / rhs)
    }
}

impl Neg for Vec2 {
    type Output = Self;

    fn neg(self) -> Self::Output {
        Self::new(-self.x, -self.y)
    }
}

#[cfg(test)]
mod tests {
    use super::{finite_or, safe_normalize, Vec2, NORMALIZE_EPSILON};

    fn assert_vec_approx_eq(actual: Vec2, expected: Vec2) {
        assert!(
            (actual.x - expected.x).abs() < 1.0e-5,
            "x: {actual:?} != {expected:?}"
        );
        assert!(
            (actual.y - expected.y).abs() < 1.0e-5,
            "y: {actual:?} != {expected:?}"
        );
    }

    #[test]
    fn constants_match_the_fixed_logical_arena() {
        assert_eq!(super::super::ARENA_W, 450.0);
        assert_eq!(super::super::ARENA_H, 800.0);
        assert_eq!(Vec2::ZERO, Vec2::new(0.0, 0.0));
        assert_eq!(Vec2::ONE, Vec2::new(1.0, 1.0));
    }

    #[test]
    fn vector_arithmetic_and_scaling_are_component_wise() {
        let mut value = Vec2::new(2.0, 3.0);
        value += Vec2::new(4.0, -1.0);
        assert_eq!(value, Vec2::new(6.0, 2.0));
        value -= Vec2::new(1.0, 5.0);
        assert_eq!(value, Vec2::new(5.0, -3.0));
        assert_eq!(value * 2.0, Vec2::new(10.0, -6.0));
        assert_eq!(2.0 * value, Vec2::new(10.0, -6.0));
        assert_eq!(value / 2.0, Vec2::new(2.5, -1.5));
        assert_eq!(-value, Vec2::new(-5.0, 3.0));
    }

    #[test]
    fn dot_and_cross_products_have_expected_orientation() {
        let right = Vec2::new(1.0, 0.0);
        let up = Vec2::new(0.0, 1.0);
        assert_eq!(right.dot(up), 0.0);
        assert_eq!(right.cross(up), 1.0);
        assert_eq!(up.cross(right), -1.0);
    }

    #[test]
    fn length_and_distance_use_euclidean_geometry() {
        let point = Vec2::new(3.0, 4.0);
        assert_eq!(point.length(), 5.0);
        assert_eq!(point.distance(Vec2::ZERO), 5.0);
    }

    #[test]
    fn length_stays_finite_for_large_finite_components() {
        let length = Vec2::new(f32::MAX, f32::MAX).length();
        assert!(length.is_finite());
        assert_eq!(length, f32::MAX);
    }

    #[test]
    fn perpendicular_rotates_counter_clockwise() {
        assert_eq!(Vec2::new(2.0, 5.0).perpendicular(), Vec2::new(-5.0, 2.0));
    }

    #[test]
    fn normalization_returns_unit_vectors() {
        assert_vec_approx_eq(safe_normalize(Vec2::new(3.0, 4.0)), Vec2::new(0.6, 0.8));
        assert!((safe_normalize(Vec2::new(3.0, 4.0)).length() - 1.0).abs() < 1.0e-6);
    }

    #[test]
    fn normalization_handles_zero_tiny_and_non_finite_vectors() {
        assert_eq!(safe_normalize(Vec2::ZERO), Vec2::ZERO);
        assert_eq!(
            safe_normalize(Vec2::splat(NORMALIZE_EPSILON * 0.1)),
            Vec2::ZERO
        );
        assert_eq!(safe_normalize(Vec2::new(f32::NAN, 1.0)), Vec2::ZERO);
        assert_eq!(safe_normalize(Vec2::new(f32::INFINITY, 0.0)), Vec2::ZERO);
    }

    #[test]
    fn normalization_is_stable_for_extreme_finite_vectors() {
        let normalized = safe_normalize(Vec2::new(f32::MAX, f32::MAX));
        assert_vec_approx_eq(
            normalized,
            Vec2::new(
                core::f32::consts::FRAC_1_SQRT_2,
                core::f32::consts::FRAC_1_SQRT_2,
            ),
        );
    }

    #[test]
    fn clamp_length_preserves_short_vectors_and_limits_long_vectors() {
        assert_eq!(Vec2::new(3.0, 4.0).clamp_length(6.0), Vec2::new(3.0, 4.0));
        assert_vec_approx_eq(Vec2::new(3.0, 4.0).clamp_length(2.0), Vec2::new(1.2, 1.6));
        assert_eq!(Vec2::new(3.0, 4.0).clamp_length(0.0), Vec2::ZERO);
    }

    #[test]
    fn lerp_and_component_extrema_are_consistent() {
        let start = Vec2::new(2.0, -4.0);
        let end = Vec2::new(8.0, 5.0);
        assert_eq!(start.lerp(end, 0.0), start);
        assert_eq!(start.lerp(end, 1.0), end);
        assert_eq!(start.lerp(end, 0.5), Vec2::new(5.0, 0.5));
        assert_eq!(start.component_min(end), Vec2::new(2.0, -4.0));
        assert_eq!(start.component_max(end), Vec2::new(8.0, 5.0));
    }

    #[test]
    fn finite_or_rejects_non_finite_values_and_fallbacks() {
        assert_eq!(finite_or(3.0, 9.0), 3.0);
        assert_eq!(finite_or(f32::NAN, 9.0), 9.0);
        assert_eq!(finite_or(f32::INFINITY, f32::NEG_INFINITY), 0.0);
    }
}
