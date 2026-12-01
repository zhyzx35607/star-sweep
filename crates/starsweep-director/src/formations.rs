//! Deterministic six-member formation geometry and shared entry splines.

use starsweep_content::{FormationFamily, FormationId};
use starsweep_math::{catmull_rom, cubic_bezier, finite_or, Vec2, ARENA_H, ARENA_W};

pub const FORMATION_COUNT: usize = 36;
pub const FORMATION_SLOTS: usize = 6;
pub const SPAWN_Y_LIMIT_RATIO: f32 = 0.45;
const SLOT_SPACING_X: f32 = 0.05;
const SLOT_SPACING_Y: f32 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplineKind {
    CubicBezier,
    CatmullRom,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FormationGeometry {
    pub id: FormationId,
    pub family: FormationFamily,
    pub variant: u8,
    pub spline: SplineKind,
    /// Normalized entry control points. Catmull–Rom uses points 1 and 2 as endpoints.
    pub route: [Vec2; 4],
    /// Stable relative member offsets, in formation-spacing units.
    pub slots: [Vec2; FORMATION_SLOTS],
}

const fn point(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

const fn geometry(
    id: FormationId,
    family: FormationFamily,
    variant: u8,
    spline: SplineKind,
    route: [Vec2; 4],
    slots: [Vec2; FORMATION_SLOTS],
) -> FormationGeometry {
    FormationGeometry {
        id,
        family,
        variant,
        spline,
        route,
        slots,
    }
}

/// Fixed catalog in the same stable order as `FormationId::ALL`.
pub const FORMATION_GEOMETRIES: [FormationGeometry; FORMATION_COUNT] = [
    geometry(
        FormationId::ArrowVPoint,
        FormationFamily::ArrowAssault,
        1,
        SplineKind::CubicBezier,
        [
            point(0.18, 0.04),
            point(0.25, 0.20),
            point(0.72, 0.06),
            point(0.50, 0.21),
        ],
        [
            point(0.0, -1.8),
            point(-0.8, -0.9),
            point(0.8, -0.9),
            point(-1.6, 0.0),
            point(1.6, 0.0),
            point(0.0, 0.7),
        ],
    ),
    geometry(
        FormationId::ArrowDoubleSwallowtail,
        FormationFamily::ArrowAssault,
        2,
        SplineKind::CatmullRom,
        [
            point(0.12, 0.16),
            point(0.27, 0.08),
            point(0.73, 0.23),
            point(0.89, 0.13),
        ],
        [
            point(0.0, -1.9),
            point(-0.7, -1.0),
            point(0.7, -1.0),
            point(-1.8, -0.2),
            point(1.8, -0.2),
            point(0.0, 0.8),
        ],
    ),
    geometry(
        FormationId::ArrowPiercingWedge,
        FormationFamily::ArrowAssault,
        3,
        SplineKind::CubicBezier,
        [
            point(0.82, 0.03),
            point(0.70, 0.16),
            point(0.30, 0.07),
            point(0.49, 0.25),
        ],
        [
            point(0.0, -2.0),
            point(-0.45, -1.0),
            point(0.45, -1.0),
            point(-0.9, 0.0),
            point(0.9, 0.0),
            point(0.0, 0.55),
        ],
    ),
    geometry(
        FormationId::ArrowZigzag,
        FormationFamily::ArrowAssault,
        4,
        SplineKind::CatmullRom,
        [
            point(0.13, 0.06),
            point(0.32, 0.22),
            point(0.68, 0.07),
            point(0.86, 0.24),
        ],
        [
            point(-1.8, -1.2),
            point(-0.7, -0.65),
            point(0.5, -0.1),
            point(1.7, 0.45),
            point(0.6, 1.0),
            point(-0.6, 1.4),
        ],
    ),
    geometry(
        FormationId::ArrowCrossingScissors,
        FormationFamily::ArrowAssault,
        5,
        SplineKind::CubicBezier,
        [
            point(0.86, 0.05),
            point(0.64, 0.25),
            point(0.36, 0.09),
            point(0.50, 0.29),
        ],
        [
            point(-1.8, -1.3),
            point(1.8, -1.3),
            point(-1.0, -0.2),
            point(1.0, -0.2),
            point(-0.4, 0.9),
            point(0.4, 0.9),
        ],
    ),
    geometry(
        FormationId::ArrowAsyncStaircase,
        FormationFamily::ArrowAssault,
        6,
        SplineKind::CatmullRom,
        [
            point(0.11, 0.14),
            point(0.28, 0.06),
            point(0.75, 0.26),
            point(0.90, 0.18),
        ],
        [
            point(-1.7, -1.4),
            point(-0.6, -0.9),
            point(0.5, -0.4),
            point(1.6, 0.1),
            point(-0.5, 0.7),
            point(0.6, 1.2),
        ],
    ),
    geometry(
        FormationId::WingPincers,
        FormationFamily::WingEncirclement,
        1,
        SplineKind::CubicBezier,
        [
            point(0.08, 0.03),
            point(0.20, 0.23),
            point(0.42, 0.27),
            point(0.50, 0.19),
        ],
        [
            point(-2.0, -1.0),
            point(-1.4, 0.0),
            point(-0.7, 1.0),
            point(2.0, -1.0),
            point(1.4, 0.0),
            point(0.7, 1.0),
        ],
    ),
    geometry(
        FormationId::WingCornerCut,
        FormationFamily::WingEncirclement,
        2,
        SplineKind::CatmullRom,
        [
            point(0.10, 0.23),
            point(0.29, 0.17),
            point(0.67, 0.08),
            point(0.88, 0.04),
        ],
        [
            point(-1.9, -1.3),
            point(-1.2, -0.4),
            point(-0.5, 0.5),
            point(0.5, 0.5),
            point(1.2, -0.4),
            point(1.9, -1.3),
        ],
    ),
    geometry(
        FormationId::WingMirroredSerpent,
        FormationFamily::WingEncirclement,
        3,
        SplineKind::CubicBezier,
        [
            point(0.90, 0.08),
            point(0.72, 0.29),
            point(0.27, 0.07),
            point(0.48, 0.24),
        ],
        [
            point(-1.9, -1.1),
            point(-1.1, -0.25),
            point(-0.2, 0.6),
            point(0.7, 1.35),
            point(1.4, 0.55),
            point(2.0, -0.2),
        ],
    ),
    geometry(
        FormationId::WingArcEnclosure,
        FormationFamily::WingEncirclement,
        4,
        SplineKind::CatmullRom,
        [
            point(0.15, 0.28),
            point(0.25, 0.18),
            point(0.75, 0.18),
            point(0.85, 0.28),
        ],
        [
            point(-2.0, 0.0),
            point(-1.5, -0.9),
            point(-0.55, -1.5),
            point(0.55, -1.5),
            point(1.5, -0.9),
            point(2.0, 0.0),
        ],
    ),
    geometry(
        FormationId::WingHighTwin,
        FormationFamily::WingEncirclement,
        5,
        SplineKind::CubicBezier,
        [
            point(0.06, 0.05),
            point(0.22, 0.10),
            point(0.78, 0.10),
            point(0.94, 0.05),
        ],
        [
            point(-1.9, -1.7),
            point(-1.25, -1.25),
            point(-0.6, -0.8),
            point(0.6, -0.8),
            point(1.25, -1.25),
            point(1.9, -1.7),
        ],
    ),
    geometry(
        FormationId::WingStaggeredWave,
        FormationFamily::WingEncirclement,
        6,
        SplineKind::CatmullRom,
        [
            point(0.91, 0.22),
            point(0.72, 0.08),
            point(0.28, 0.25),
            point(0.09, 0.11),
        ],
        [
            point(-2.0, -0.9),
            point(-1.2, -0.1),
            point(-0.4, 0.8),
            point(0.4, -0.8),
            point(1.2, 0.1),
            point(2.0, 0.9),
        ],
    ),
    geometry(
        FormationId::FrontShieldWall,
        FormationFamily::GeometricFront,
        1,
        SplineKind::CubicBezier,
        [
            point(0.14, 0.05),
            point(0.30, 0.18),
            point(0.70, 0.18),
            point(0.86, 0.05),
        ],
        [
            point(-2.0, -0.25),
            point(-1.2, -0.25),
            point(-0.4, -0.25),
            point(0.4, -0.25),
            point(1.2, -0.25),
            point(2.0, -0.25),
        ],
    ),
    geometry(
        FormationId::FrontDepthColumns,
        FormationFamily::GeometricFront,
        2,
        SplineKind::CatmullRom,
        [
            point(0.12, 0.19),
            point(0.30, 0.07),
            point(0.69, 0.25),
            point(0.88, 0.13),
        ],
        [
            point(-1.0, -1.5),
            point(1.0, -1.5),
            point(-1.0, 0.0),
            point(1.0, 0.0),
            point(-1.0, 1.5),
            point(1.0, 1.5),
        ],
    ),
    geometry(
        FormationId::FrontDiamondCore,
        FormationFamily::GeometricFront,
        3,
        SplineKind::CubicBezier,
        [
            point(0.84, 0.03),
            point(0.68, 0.22),
            point(0.31, 0.22),
            point(0.50, 0.13),
        ],
        [
            point(0.0, -2.0),
            point(-1.0, -1.0),
            point(1.0, -1.0),
            point(-1.0, 1.0),
            point(1.0, 1.0),
            point(0.0, 2.0),
        ],
    ),
    geometry(
        FormationId::FrontHexHoneycomb,
        FormationFamily::GeometricFront,
        4,
        SplineKind::CatmullRom,
        [
            point(0.09, 0.10),
            point(0.24, 0.25),
            point(0.76, 0.09),
            point(0.91, 0.24),
        ],
        [
            point(-1.7, 0.0),
            point(-0.85, -1.45),
            point(0.85, -1.45),
            point(1.7, 0.0),
            point(0.85, 1.45),
            point(-0.85, 1.45),
        ],
    ),
    geometry(
        FormationId::FrontRotatingCross,
        FormationFamily::GeometricFront,
        5,
        SplineKind::CubicBezier,
        [
            point(0.13, 0.26),
            point(0.34, 0.08),
            point(0.66, 0.08),
            point(0.87, 0.26),
        ],
        [
            point(0.0, -2.0),
            point(0.0, -0.75),
            point(-1.2, 0.0),
            point(1.2, 0.0),
            point(0.0, 0.75),
            point(0.0, 2.0),
        ],
    ),
    geometry(
        FormationId::FrontCrescentBattery,
        FormationFamily::GeometricFront,
        6,
        SplineKind::CatmullRom,
        [
            point(0.10, 0.03),
            point(0.25, 0.16),
            point(0.75, 0.16),
            point(0.90, 0.03),
        ],
        [
            point(-2.0, -0.15),
            point(-1.55, -1.0),
            point(-0.75, -1.55),
            point(0.2, -1.4),
            point(1.15, -0.8),
            point(1.8, 0.2),
        ],
    ),
    geometry(
        FormationId::EscortHeavyVanguard,
        FormationFamily::EscortCoordination,
        1,
        SplineKind::CubicBezier,
        [
            point(0.16, 0.27),
            point(0.30, 0.09),
            point(0.70, 0.09),
            point(0.84, 0.27),
        ],
        [
            point(-0.6, -1.6),
            point(0.6, -1.6),
            point(-1.7, -0.5),
            point(1.7, -0.5),
            point(-0.9, 0.9),
            point(0.9, 0.9),
        ],
    ),
    geometry(
        FormationId::EscortMagneticCore,
        FormationFamily::EscortCoordination,
        2,
        SplineKind::CatmullRom,
        [
            point(0.08, 0.15),
            point(0.26, 0.08),
            point(0.74, 0.22),
            point(0.92, 0.15),
        ],
        [
            point(0.0, 0.0),
            point(-1.7, 0.0),
            point(-0.85, -1.45),
            point(0.85, -1.45),
            point(1.7, 0.0),
            point(0.0, 1.7),
        ],
    ),
    geometry(
        FormationId::EscortPrismGuard,
        FormationFamily::EscortCoordination,
        3,
        SplineKind::CubicBezier,
        [
            point(0.88, 0.04),
            point(0.70, 0.16),
            point(0.30, 0.26),
            point(0.49, 0.17),
        ],
        [
            point(0.0, 0.0),
            point(-1.5, -1.35),
            point(0.0, -1.8),
            point(1.5, -1.35),
            point(-1.0, 0.9),
            point(1.0, 0.9),
        ],
    ),
    geometry(
        FormationId::EscortFrostAndCharger,
        FormationFamily::EscortCoordination,
        4,
        SplineKind::CatmullRom,
        [
            point(0.12, 0.07),
            point(0.28, 0.24),
            point(0.72, 0.08),
            point(0.88, 0.25),
        ],
        [
            point(-1.8, -1.25),
            point(-1.8, 0.35),
            point(0.0, -2.0),
            point(0.0, -0.65),
            point(1.8, -1.25),
            point(1.8, 0.35),
        ],
    ),
    geometry(
        FormationId::EscortSporeScreen,
        FormationFamily::EscortCoordination,
        5,
        SplineKind::CubicBezier,
        [
            point(0.07, 0.24),
            point(0.28, 0.12),
            point(0.72, 0.24),
            point(0.93, 0.12),
        ],
        [
            point(-1.9, -0.8),
            point(-1.1, 0.0),
            point(-0.3, 0.8),
            point(0.5, -0.8),
            point(1.3, 0.0),
            point(2.0, 0.8),
        ],
    ),
    geometry(
        FormationId::EscortVampiricArray,
        FormationFamily::EscortCoordination,
        6,
        SplineKind::CatmullRom,
        [
            point(0.90, 0.12),
            point(0.72, 0.25),
            point(0.28, 0.09),
            point(0.10, 0.22),
        ],
        [
            point(0.0, -0.25),
            point(-1.7, -1.25),
            point(-0.9, 0.5),
            point(0.9, 0.5),
            point(1.7, -1.25),
            point(0.0, 1.8),
        ],
    ),
    geometry(
        FormationId::CruiseHighHorizontal,
        FormationFamily::BulletCruise,
        1,
        SplineKind::CubicBezier,
        [
            point(0.06, 0.06),
            point(0.28, 0.16),
            point(0.72, 0.16),
            point(0.94, 0.06),
        ],
        [
            point(-2.1, -0.35),
            point(-1.25, -0.15),
            point(-0.4, 0.05),
            point(0.45, 0.25),
            point(1.3, 0.45),
            point(2.1, 0.65),
        ],
    ),
    geometry(
        FormationId::CruiseFigureEight,
        FormationFamily::BulletCruise,
        2,
        SplineKind::CatmullRom,
        [
            point(0.14, 0.18),
            point(0.29, 0.07),
            point(0.71, 0.26),
            point(0.86, 0.15),
        ],
        [
            point(-1.8, -0.35),
            point(-1.1, -1.25),
            point(0.0, -0.2),
            point(1.1, 1.25),
            point(1.8, 0.35),
            point(0.0, 0.65),
        ],
    ),
    geometry(
        FormationId::CruiseOverheadVolley,
        FormationFamily::BulletCruise,
        3,
        SplineKind::CubicBezier,
        [
            point(0.89, 0.04),
            point(0.68, 0.12),
            point(0.32, 0.12),
            point(0.11, 0.04),
        ],
        [
            point(-2.2, -1.5),
            point(-1.35, -1.5),
            point(-0.5, -1.5),
            point(0.5, -1.5),
            point(1.35, -1.5),
            point(2.2, -1.5),
        ],
    ),
    geometry(
        FormationId::CruiseDiveEchelon,
        FormationFamily::BulletCruise,
        4,
        SplineKind::CatmullRom,
        [
            point(0.08, 0.03),
            point(0.24, 0.08),
            point(0.78, 0.29),
            point(0.92, 0.24),
        ],
        [
            point(-2.0, -1.5),
            point(-1.2, -0.9),
            point(-0.4, -0.3),
            point(0.4, 0.3),
            point(1.2, 0.9),
            point(2.0, 1.5),
        ],
    ),
    geometry(
        FormationId::CruiseOrbitalRing,
        FormationFamily::BulletCruise,
        5,
        SplineKind::CubicBezier,
        [
            point(0.12, 0.26),
            point(0.34, 0.10),
            point(0.66, 0.10),
            point(0.88, 0.26),
        ],
        [
            point(-1.8, 0.0),
            point(-0.9, -1.55),
            point(0.9, -1.55),
            point(1.8, 0.0),
            point(0.9, 1.55),
            point(-0.9, 1.55),
        ],
    ),
    geometry(
        FormationId::CruiseRelayWaves,
        FormationFamily::BulletCruise,
        6,
        SplineKind::CatmullRom,
        [
            point(0.92, 0.05),
            point(0.74, 0.24),
            point(0.26, 0.08),
            point(0.08, 0.25),
        ],
        [
            point(-1.8, -1.0),
            point(-0.9, -1.0),
            point(0.0, -1.0),
            point(-1.8, 0.7),
            point(-0.9, 0.7),
            point(0.0, 0.7),
        ],
    ),
    geometry(
        FormationId::BossSoloGuardDiamond,
        FormationFamily::BossProcession,
        1,
        SplineKind::CubicBezier,
        [
            point(0.18, 0.11),
            point(0.30, 0.04),
            point(0.70, 0.04),
            point(0.82, 0.11),
        ],
        [
            point(0.0, 0.0),
            point(-1.4, -1.3),
            point(0.0, -1.8),
            point(1.4, -1.3),
            point(-1.4, 1.3),
            point(1.4, 1.3),
        ],
    ),
    geometry(
        FormationId::BossTwinMirror,
        FormationFamily::BossProcession,
        2,
        SplineKind::CatmullRom,
        [
            point(0.09, 0.05),
            point(0.27, 0.20),
            point(0.73, 0.20),
            point(0.91, 0.05),
        ],
        [
            point(-1.25, -0.4),
            point(1.25, -0.4),
            point(-2.0, -1.5),
            point(-0.55, 1.2),
            point(0.55, 1.2),
            point(2.0, -1.5),
        ],
    ),
    geometry(
        FormationId::BossFinalePentagram,
        FormationFamily::BossProcession,
        3,
        SplineKind::CubicBezier,
        [
            point(0.84, 0.25),
            point(0.68, 0.11),
            point(0.32, 0.11),
            point(0.16, 0.25),
        ],
        [
            point(0.0, -1.8),
            point(-1.7, -0.55),
            point(1.7, -0.55),
            point(-1.05, 1.45),
            point(1.05, 1.45),
            point(0.0, 0.1),
        ],
    ),
    geometry(
        FormationId::BossRiftArrival,
        FormationFamily::BossProcession,
        4,
        SplineKind::CatmullRom,
        [
            point(0.06, 0.17),
            point(0.24, 0.08),
            point(0.76, 0.27),
            point(0.94, 0.17),
        ],
        [
            point(-1.8, -1.4),
            point(-1.0, -0.6),
            point(-0.2, 0.2),
            point(0.2, -0.2),
            point(1.0, 0.6),
            point(1.8, 1.4),
        ],
    ),
    geometry(
        FormationId::BossMeteorCover,
        FormationFamily::BossProcession,
        5,
        SplineKind::CubicBezier,
        [
            point(0.90, 0.24),
            point(0.70, 0.05),
            point(0.30, 0.25),
            point(0.10, 0.07),
        ],
        [
            point(-1.9, -1.8),
            point(-1.2, -0.9),
            point(-0.5, 0.0),
            point(0.2, 0.9),
            point(1.0, 1.8),
            point(1.8, 0.6),
        ],
    ),
    geometry(
        FormationId::BossFinalProcession,
        FormationFamily::BossProcession,
        6,
        SplineKind::CatmullRom,
        [
            point(0.11, 0.25),
            point(0.29, 0.08),
            point(0.71, 0.08),
            point(0.89, 0.25),
        ],
        [
            point(0.0, -2.0),
            point(-1.5, -1.2),
            point(1.5, -1.2),
            point(-1.0, -0.1),
            point(1.0, -0.1),
            point(0.0, 1.0),
        ],
    ),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArenaBounds {
    width: f32,
    height: f32,
}

impl ArenaBounds {
    pub const fn standard() -> Self {
        Self {
            width: ARENA_W,
            height: ARENA_H,
        }
    }

    pub fn new(width: f32, height: f32) -> Option<Self> {
        (width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0)
            .then_some(Self { width, height })
    }

    #[must_use]
    pub const fn width(self) -> f32 {
        self.width
    }

    #[must_use]
    pub const fn height(self) -> f32 {
        self.height
    }

    #[must_use]
    pub fn spawn_y_limit(self) -> f32 {
        self.height * SPAWN_Y_LIMIT_RATIO
    }

    #[must_use]
    pub fn normalize(self, position: Vec2) -> Vec2 {
        Vec2::new(
            finite_or(position.x, self.width * 0.5).clamp(0.0, self.width),
            finite_or(position.y, self.height * 0.5).clamp(0.0, self.height),
        )
    }

    #[must_use]
    pub fn normalize_spawn(self, position: Vec2) -> Vec2 {
        Vec2::new(
            finite_or(position.x, self.width * 0.5).clamp(0.0, self.width),
            finite_or(position.y, 0.0).clamp(0.0, self.spawn_y_limit()),
        )
    }
}

impl Default for ArenaBounds {
    fn default() -> Self {
        Self::standard()
    }
}

#[must_use]
pub fn normalize_arena_position(position: Vec2, bounds: ArenaBounds) -> Vec2 {
    bounds.normalize(position)
}

#[must_use]
pub fn normalize_spawn_position(position: Vec2, bounds: ArenaBounds) -> Vec2 {
    bounds.normalize_spawn(position)
}

#[must_use]
pub fn sample_cubic_bezier(points: [Vec2; 4], progress: f32) -> Vec2 {
    cubic_bezier(points[0], points[1], points[2], points[3], progress)
}

#[must_use]
pub fn sample_catmull_rom(points: [Vec2; 4], progress: f32) -> Vec2 {
    catmull_rom(points[0], points[1], points[2], points[3], progress)
}

#[must_use]
pub fn formation_geometry(id: FormationId) -> Option<&'static FormationGeometry> {
    FORMATION_GEOMETRIES.iter().find(|entry| entry.id == id)
}

#[derive(Clone, Copy, Debug)]
pub struct FormationGroup {
    geometry: &'static FormationGeometry,
    bounds: ArenaBounds,
}

impl FormationGroup {
    #[must_use]
    pub fn new(id: FormationId) -> Self {
        Self::with_bounds(id, ArenaBounds::standard())
            .expect("every stable FormationId must have geometry")
    }

    #[must_use]
    pub fn with_bounds(id: FormationId, bounds: ArenaBounds) -> Option<Self> {
        formation_geometry(id).map(|geometry| Self { geometry, bounds })
    }

    #[must_use]
    pub const fn geometry(&self) -> &'static FormationGeometry {
        self.geometry
    }

    #[must_use]
    pub const fn bounds(&self) -> ArenaBounds {
        self.bounds
    }

    fn slot_scale(&self) -> f32 {
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for slot in self.geometry.slots {
            let offset_x = slot.x * SLOT_SPACING_X * self.bounds.width;
            let offset_y = slot.y * SLOT_SPACING_Y * self.bounds.height;
            min_x = min_x.min(offset_x);
            max_x = max_x.max(offset_x);
            min_y = min_y.min(offset_y);
            max_y = max_y.max(offset_y);
        }

        let span_x = max_x - min_x;
        let span_y = max_y - min_y;
        let fit_x = if span_x > 0.0 {
            self.bounds.width / span_x
        } else {
            1.0
        };
        let fit_y = if span_y > 0.0 {
            self.bounds.spawn_y_limit() / span_y
        } else {
            1.0
        };
        fit_x.min(fit_y).min(1.0)
    }

    fn slot_offset(&self, slot: Vec2) -> Vec2 {
        let scale = self.slot_scale();
        Vec2::new(
            slot.x * SLOT_SPACING_X * self.bounds.width * scale,
            slot.y * SLOT_SPACING_Y * self.bounds.height * scale,
        )
    }

    /// Samples the shared group anchor on the deterministic entry route.
    #[must_use]
    pub fn sample_anchor(&self, progress: f32) -> Vec2 {
        let points = self
            .geometry
            .route
            .map(|point| Vec2::new(point.x * self.bounds.width, point.y * self.bounds.height));
        let anchor = match self.geometry.spline {
            SplineKind::CubicBezier => sample_cubic_bezier(points, progress),
            SplineKind::CatmullRom => sample_catmull_rom(points, progress),
        };
        self.normalize_group_anchor(anchor)
    }

    fn normalize_group_anchor(&self, anchor: Vec2) -> Vec2 {
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for slot in self.geometry.slots {
            let offset = self.slot_offset(slot);
            min_x = min_x.min(offset.x);
            max_x = max_x.max(offset.x);
            min_y = min_y.min(offset.y);
            max_y = max_y.max(offset.y);
        }

        let anchor = self.bounds.normalize_spawn(anchor);
        Vec2::new(
            anchor.x.clamp(-min_x, self.bounds.width - max_x),
            anchor.y.clamp(-min_y, self.bounds.spawn_y_limit() - max_y),
        )
    }

    /// Samples one fixed formation slot. The first frame always uses its table offset.
    #[must_use]
    pub fn sample_member(&self, slot: usize, progress: f32) -> Option<Vec2> {
        let slot = *self.geometry.slots.get(slot)?;
        let anchor = self.sample_anchor(progress);
        let offset = self.slot_offset(slot);
        Some(anchor + offset)
    }

    #[must_use]
    pub fn sample_points(&self, progress: f32) -> [Vec2; FORMATION_SLOTS] {
        core::array::from_fn(|slot| {
            self.sample_member(slot, progress)
                .expect("formation slot index is in range")
        })
    }

    #[must_use]
    pub fn spawn_points(&self) -> [Vec2; FORMATION_SLOTS] {
        self.sample_points(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use starsweep_content::FORMATION_SPECS;
    use std::collections::HashSet;

    fn unique_points(points: &[Vec2]) -> usize {
        let mut unique = Vec::new();
        for point in points {
            if !unique.contains(point) {
                unique.push(*point);
            }
        }
        unique.len()
    }

    #[test]
    fn catalog_has_exactly_36_entries() {
        assert_eq!(FORMATION_GEOMETRIES.len(), FORMATION_COUNT);
        assert_eq!(FORMATION_GEOMETRIES.len(), FormationId::ALL.len());
    }

    #[test]
    fn catalog_contains_36_unique_ids() {
        let ids = FORMATION_GEOMETRIES
            .iter()
            .map(|entry| entry.id)
            .collect::<HashSet<_>>();
        assert_eq!(ids.len(), FORMATION_COUNT);
    }

    #[test]
    fn catalog_covers_every_stable_id() {
        for id in FormationId::ALL {
            assert!(formation_geometry(*id).is_some(), "missing {id}");
        }
    }

    #[test]
    fn catalog_order_matches_stable_id_order() {
        for (entry, id) in FORMATION_GEOMETRIES.iter().zip(FormationId::ALL) {
            assert_eq!(entry.id, *id);
        }
    }

    #[test]
    fn catalog_metadata_matches_content_specs() {
        for entry in &FORMATION_GEOMETRIES {
            let spec = FORMATION_SPECS
                .iter()
                .find(|spec| spec.id == entry.id)
                .expect("content spec exists for every formation");
            assert_eq!(entry.family, spec.family);
            assert_eq!(entry.variant, spec.variant);
        }
    }

    #[test]
    fn each_family_has_six_variants() {
        for family in FormationFamily::ALL {
            let entries = FORMATION_GEOMETRIES
                .iter()
                .filter(|entry| entry.family == *family)
                .collect::<Vec<_>>();
            assert_eq!(entries.len(), 6, "family {family}");
            let variants = entries
                .iter()
                .map(|entry| entry.variant)
                .collect::<HashSet<_>>();
            assert_eq!(variants, HashSet::from([1, 2, 3, 4, 5, 6]));
        }
    }

    #[test]
    fn every_shape_has_six_distinct_offsets() {
        for entry in &FORMATION_GEOMETRIES {
            assert_eq!(
                unique_points(&entry.slots),
                FORMATION_SLOTS,
                "shape {}",
                entry.id
            );
        }
    }

    #[test]
    fn every_formation_has_a_distinct_sample_signature() {
        let samples = FORMATION_GEOMETRIES
            .iter()
            .map(|entry| {
                let group = FormationGroup::new(entry.id);
                let mut signature = [Vec2::ZERO; FORMATION_SLOTS + 3];
                for (index, progress) in [0.2, 0.5, 0.8].into_iter().enumerate() {
                    signature[index] = group.sample_anchor(progress);
                }
                for (index, point) in group.sample_points(0.47).into_iter().enumerate() {
                    signature[index + 3] = point;
                }
                signature
            })
            .collect::<Vec<_>>();
        for left in 0..samples.len() {
            for right in (left + 1)..samples.len() {
                assert_ne!(samples[left], samples[right], "formation signatures alias");
            }
        }
    }

    #[test]
    fn each_formation_produces_multiple_member_points() {
        for id in FormationId::ALL {
            let points = FormationGroup::new(*id).sample_points(0.5);
            assert_eq!(unique_points(&points), FORMATION_SLOTS, "shape {id}");
        }
    }

    #[test]
    fn first_frame_slots_are_deterministic_and_unshuffled() {
        for id in FormationId::ALL {
            let first = FormationGroup::new(*id).spawn_points();
            let second = FormationGroup::new(*id).spawn_points();
            assert_eq!(first, second, "first frame changed for {id}");
        }
    }

    #[test]
    fn first_frame_slots_keep_their_shape_at_arena_edges() {
        for id in FormationId::ALL {
            let group = FormationGroup::new(*id);
            let points = group.spawn_points();
            assert_eq!(unique_points(&points), FORMATION_SLOTS, "formation {id}");
            for point in points {
                assert!((0.0..=ARENA_W).contains(&point.x), "{id}: {point:?}");
                assert!(
                    (0.0..=ARENA_H * SPAWN_Y_LIMIT_RATIO).contains(&point.y),
                    "{id}: {point:?}"
                );
            }
        }
    }

    #[test]
    fn entry_routes_move_between_samples() {
        for id in FormationId::ALL {
            let group = FormationGroup::new(*id);
            assert_ne!(
                group.sample_anchor(0.0),
                group.sample_anchor(1.0),
                "route {id}"
            );
        }
    }

    #[test]
    fn all_sampled_positions_are_finite() {
        for id in FormationId::ALL {
            let group = FormationGroup::new(*id);
            for progress in (0..=20).map(|step| step as f32 / 20.0) {
                assert!(
                    group.sample_anchor(progress).is_finite(),
                    "anchor {id} at {progress}"
                );
                for point in group.sample_points(progress) {
                    assert!(point.is_finite(), "member {id} at {progress}");
                }
            }
        }
    }

    #[test]
    fn every_spawn_sample_stays_above_the_arena_midline_limit() {
        for id in FormationId::ALL {
            let group = FormationGroup::new(*id);
            for progress in (0..=40).map(|step| step as f32 / 40.0) {
                for point in group.sample_points(progress) {
                    assert!(point.y <= ARENA_H * SPAWN_Y_LIMIT_RATIO, "{id}: {point:?}");
                    assert!(point.y >= 0.0, "{id}: {point:?}");
                }
            }
        }
    }

    #[test]
    fn every_spawn_sample_stays_within_horizontal_arena_bounds() {
        for id in FormationId::ALL {
            for point in FormationGroup::new(*id).sample_points(0.5) {
                assert!((0.0..=ARENA_W).contains(&point.x), "{id}: {point:?}");
            }
        }
    }

    #[test]
    fn arena_normalization_clamps_both_axes() {
        let bounds = ArenaBounds::standard();
        assert_eq!(bounds.normalize(point(-12.0, -30.0)), point(0.0, 0.0));
        assert_eq!(
            bounds.normalize(point(500.0, 900.0)),
            point(ARENA_W, ARENA_H)
        );
    }

    #[test]
    fn spawn_normalization_enforces_the_entry_ceiling() {
        let bounds = ArenaBounds::standard();
        assert_eq!(
            bounds.normalize_spawn(point(20.0, 900.0)),
            point(20.0, ARENA_H * 0.45)
        );
        assert_eq!(bounds.normalize_spawn(point(20.0, -4.0)), point(20.0, 0.0));
    }

    #[test]
    fn normalization_sanitizes_non_finite_coordinates() {
        let bounds = ArenaBounds::standard();
        assert_eq!(
            bounds.normalize(point(f32::NAN, f32::INFINITY)),
            point(ARENA_W * 0.5, ARENA_H * 0.5)
        );
        assert_eq!(
            bounds.normalize_spawn(point(f32::NEG_INFINITY, f32::NAN)),
            point(ARENA_W * 0.5, 0.0)
        );
    }

    #[test]
    fn custom_bounds_are_respected_by_samples() {
        let bounds = ArenaBounds::new(200.0, 400.0).unwrap();
        for id in FormationId::ALL {
            let group = FormationGroup::with_bounds(*id, bounds).unwrap();
            for point in group.sample_points(0.63) {
                assert!((0.0..=bounds.width()).contains(&point.x));
                assert!((0.0..=bounds.spawn_y_limit()).contains(&point.y));
            }
        }
    }

    #[test]
    fn tiny_custom_bounds_scale_slots_without_collapsing_them() {
        let bounds = ArenaBounds::new(20.0, 20.0).unwrap();
        for id in FormationId::ALL {
            let group = FormationGroup::with_bounds(*id, bounds).unwrap();
            let points = group.sample_points(0.4);
            assert_eq!(unique_points(&points), FORMATION_SLOTS, "formation {id}");
            for point in points {
                assert!((0.0..=bounds.width()).contains(&point.x));
                assert!((0.0..=bounds.spawn_y_limit()).contains(&point.y));
            }
        }
    }

    #[test]
    fn invalid_arena_bounds_are_rejected() {
        assert!(ArenaBounds::new(0.0, 800.0).is_none());
        assert!(ArenaBounds::new(450.0, f32::INFINITY).is_none());
        assert!(ArenaBounds::new(f32::NAN, 800.0).is_none());
    }

    #[test]
    fn invalid_slot_indices_return_none() {
        assert!(FormationGroup::new(FormationId::ArrowVPoint)
            .sample_member(FORMATION_SLOTS, 0.5)
            .is_none());
    }

    #[test]
    fn spline_sampling_hits_bezier_endpoints() {
        let points = [
            point(0.0, 0.0),
            point(2.0, 1.0),
            point(4.0, 2.0),
            point(6.0, 3.0),
        ];
        assert_eq!(sample_cubic_bezier(points, 0.0), points[0]);
        assert_eq!(sample_cubic_bezier(points, 1.0), points[3]);
    }

    #[test]
    fn spline_sampling_hits_catmull_rom_segment_endpoints() {
        let points = [
            point(-2.0, 0.0),
            point(0.0, 1.0),
            point(4.0, 2.0),
            point(7.0, 3.0),
        ];
        assert_eq!(sample_catmull_rom(points, 0.0), points[1]);
        assert_eq!(sample_catmull_rom(points, 1.0), points[2]);
    }

    #[test]
    fn arena_limits_match_the_shared_math_constants() {
        let bounds = ArenaBounds::default();
        assert_eq!(bounds.width(), ARENA_W);
        assert_eq!(bounds.height(), ARENA_H);
        assert_eq!(bounds.spawn_y_limit(), ARENA_H * 0.45);
    }
}
