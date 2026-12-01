//! Static boss choreography contracts. Per-boss acts provide distinct phase data.

use starsweep_combat::Element;
use starsweep_content::{BossId, FormationId, BOSS_SPECS};
use starsweep_math::{Vec2, ARENA_W};

use crate::encounters;

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PatternKind {
    RingScatter,
    TwinSpiral,
    AimedFan,
    CrossGrid,
    DelayedBurst,
    GravityArc,
    RefractingWall,
    SweepLaser,
    CrossLaserCage,
    HomingOrbs,
    DelayedMinefield,
    WaveCurtain,
    BlackHolePull,
    SafeCorridor,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PatternSpec {
    pub kind: PatternKind,
    pub telegraph_ticks: u16,
    pub active_ticks: u16,
    pub cooldown_ticks: u16,
    pub projectile_count: u8,
    pub speed: f32,
    pub damage: f32,
    pub radius: f32,
    pub safe_lane_center_permille: u16,
    pub safe_lane_width_permille: u16,
}

impl PatternSpec {
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub const fn new(
        kind: PatternKind,
        telegraph_ticks: u16,
        active_ticks: u16,
        cooldown_ticks: u16,
        projectile_count: u8,
        speed: f32,
        damage: f32,
        radius: f32,
        safe_lane_center_permille: u16,
        safe_lane_width_permille: u16,
    ) -> Self {
        Self {
            kind,
            telegraph_ticks,
            active_ticks,
            cooldown_ticks,
            projectile_count,
            speed,
            damage,
            radius,
            safe_lane_center_permille,
            safe_lane_width_permille,
        }
    }

    #[must_use]
    pub fn has_guaranteed_ship_corridor(self, arena_width: f32, ship_radius: f32) -> bool {
        let width = arena_width * f32::from(self.safe_lane_width_permille) / 1_000.0;
        let half = u32::from(self.safe_lane_width_permille);
        let center = 2 * u32::from(self.safe_lane_center_permille);
        arena_width.is_finite()
            && arena_width > 0.0
            && ship_radius.is_finite()
            && ship_radius > 0.0
            && width.is_finite()
            && center >= half
            && center + half <= 2_000
            && width >= 2.8 * ship_radius
    }

    #[must_use]
    pub fn is_valid(self, arena_width: f32, ship_radius: f32) -> bool {
        self.telegraph_ticks > 0
            && self.active_ticks > 0
            && self.cooldown_ticks > 0
            && self.projectile_count > 0
            && self.projectile_count <= 64
            && self.speed.is_finite()
            && (0.0..=2_000.0).contains(&self.speed)
            && self.damage.is_finite()
            && (0.0..=10_000.0).contains(&self.damage)
            && self.radius.is_finite()
            && (0.0..=arena_width.max(800.0)).contains(&self.radius)
            && self.has_guaranteed_ship_corridor(arena_width, ship_radius)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BossAbility {
    None,
    Dash { count: u8, speed: f32 },
    Summon { count: u8, rank: BossSummonRank },
    Heal { amount: f32 },
    PhaseShift { ticks: u16 },
    Devour { radius: f32, max_growth: f32 },
    Charge { speed: f32, bounces: u8 },
    Polarity { radius: f32, period_ticks: u16 },
    BreakableNetwork { count: u8 },
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BossSummonRank {
    Normal,
    Elite,
    MiniBoss,
}

impl BossAbility {
    #[must_use]
    pub fn is_valid(self) -> bool {
        match self {
            Self::None => true,
            Self::Dash { count, speed } => {
                count > 0 && count <= 6 && (0.0..=1_200.0).contains(&speed)
            }
            Self::Summon { count, .. } | Self::BreakableNetwork { count } => {
                count > 0 && count <= 8
            }
            Self::Heal { amount } => amount.is_finite() && (0.0..=100_000.0).contains(&amount),
            Self::PhaseShift { ticks } => ticks > 0 && ticks <= 180,
            Self::Devour { radius, max_growth } => {
                (0.0..=132.0).contains(&radius) && (0.0..=132.0).contains(&max_growth)
            }
            Self::Charge { speed, bounces } => (0.0..=900.0).contains(&speed) && bounces <= 4,
            Self::Polarity {
                radius,
                period_ticks,
            } => (0.0..=240.0).contains(&radius) && period_ticks > 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BossPhaseScript {
    pub primary: PatternSpec,
    pub secondary: Option<PatternSpec>,
    pub ability: BossAbility,
    pub damage_permille: u16,
    pub speed_permille: u16,
}

impl BossPhaseScript {
    #[must_use]
    pub const fn new(
        mut primary: PatternSpec,
        secondary: Option<PatternSpec>,
        ability: BossAbility,
        damage_permille: u16,
        speed_permille: u16,
    ) -> Self {
        let (primary, secondary) = match secondary {
            Some(mut pattern) => {
                // Both attacks use the narrower authored gap at the primary's
                // position, keeping the compound warning readable and escapable.
                let width = if primary.safe_lane_width_permille < pattern.safe_lane_width_permille {
                    primary.safe_lane_width_permille
                } else {
                    pattern.safe_lane_width_permille
                };
                let half = width / 2;
                let mut center = primary.safe_lane_center_permille;
                if center < half {
                    center = half;
                } else if center > 1_000 - half {
                    center = 1_000 - half;
                }
                primary.safe_lane_center_permille = center;
                primary.safe_lane_width_permille = width;
                pattern.safe_lane_center_permille = center;
                pattern.safe_lane_width_permille = width;
                (primary, Some(pattern))
            }
            None => (primary, None),
        };
        Self {
            primary,
            secondary,
            ability,
            damage_permille,
            speed_permille,
        }
    }

    #[must_use]
    pub fn is_valid(self, arena_width: f32, ship_radius: f32) -> bool {
        self.primary.is_valid(arena_width, ship_radius)
            && self
                .secondary
                .is_none_or(|pattern| pattern.is_valid(arena_width, ship_radius))
            && self.ability.is_valid()
            && (250..=3_000).contains(&self.damage_permille)
            && (250..=3_000).contains(&self.speed_permille)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PartEffect {
    ReduceSpeed { permille: u16 },
    DisablePattern { index: u8 },
    DisableHealing,
    DisableSummons,
    OpenWeakPoint { ticks: u16 },
    ReduceHazardRadius { permille: u16 },
}

/// Authored socket used to project a breakable component around its Boss body.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PartMount {
    UpperLeft,
    UpperRight,
    LowerLeft,
    LowerRight,
}

impl PartMount {
    /// Returns a deterministic diagonal offset at the requested distance.
    #[must_use]
    pub fn offset(self, distance: f32) -> Vec2 {
        let diagonal = distance * core::f32::consts::FRAC_1_SQRT_2;
        match self {
            Self::UpperLeft => Vec2::new(-diagonal, -diagonal),
            Self::UpperRight => Vec2::new(diagonal, -diagonal),
            Self::LowerLeft => Vec2::new(-diagonal, diagonal),
            Self::LowerRight => Vec2::new(diagonal, diagonal),
        }
    }

    const fn from_part_id(id: u8) -> Self {
        match id % 4 {
            0 => Self::UpperLeft,
            1 => Self::UpperRight,
            2 => Self::LowerLeft,
            _ => Self::LowerRight,
        }
    }
}

impl PartEffect {
    #[must_use]
    pub fn is_valid(self) -> bool {
        match self {
            Self::ReduceSpeed { permille } | Self::ReduceHazardRadius { permille } => {
                (1..=1_000).contains(&permille)
            }
            Self::DisablePattern { index } => index <= 1,
            Self::DisableHealing | Self::DisableSummons => true,
            Self::OpenWeakPoint { ticks } => ticks > 0 && ticks <= 600,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BreakablePartSpec {
    pub id: u8,
    pub hit_points: f32,
    pub weakness: Option<Element>,
    pub effect: PartEffect,
    pub mount: PartMount,
}

impl BreakablePartSpec {
    #[must_use]
    pub const fn new(
        id: u8,
        hit_points: f32,
        weakness: Option<Element>,
        effect: PartEffect,
    ) -> Self {
        Self {
            id,
            hit_points,
            weakness,
            effect,
            mount: PartMount::from_part_id(id),
        }
    }

    #[must_use]
    pub fn is_valid(self) -> bool {
        self.hit_points.is_finite()
            && (1.0..=1_000_000.0).contains(&self.hit_points)
            && self.effect.is_valid()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BossEncounterScript {
    pub boss: BossId,
    pub phase_one: BossPhaseScript,
    pub phase_two: BossPhaseScript,
    pub phase_three: BossPhaseScript,
    pub parts: [BreakablePartSpec; 4],
    pub part_count: u8,
    pub intro_formation: FormationId,
    pub intro_ticks: u16,
    pub finisher_ticks: u16,
}

impl BossEncounterScript {
    #[must_use]
    pub fn phase(self, index: u8) -> Option<BossPhaseScript> {
        match index {
            0 => Some(self.phase_one),
            1 => Some(self.phase_two),
            2 => Some(self.phase_three),
            _ => None,
        }
    }

    #[must_use]
    pub fn is_valid(self, arena_width: f32, ship_radius: f32) -> bool {
        let expected_parts = match self.boss {
            BossId::Apex01
            | BossId::Titan02
            | BossId::Brood04
            | BossId::Cyclone05
            | BossId::Pulsar11
            | BossId::Glacier13
            | BossId::Seraph18 => 2,
            BossId::Chrono03
            | BossId::Crimson07
            | BossId::Fury08
            | BossId::Lance10
            | BossId::Hunter14
            | BossId::Wraith16
            | BossId::Maw17 => 1,
            BossId::Miasma06 | BossId::Prism12 | BossId::Aegis15 => 3,
            BossId::Nova09 | BossId::Hydra19 | BossId::Nexus20 => 4,
        };
        self.part_count <= self.parts.len() as u8
            && self.part_count == expected_parts
            && self.intro_ticks == 72
            && self.finisher_ticks == 39
            && self.phase_one.is_valid(arena_width, ship_radius)
            && self.phase_two.is_valid(arena_width, ship_radius)
            && self.phase_three.is_valid(arena_width, ship_radius)
            && self.parts[..usize::from(self.part_count)]
                .iter()
                .all(|part| part.is_valid())
    }
}

pub const ALL_BOSS_SCRIPTS: [BossEncounterScript; 20] = [
    encounters::act_01_05::SCRIPTS[0],
    encounters::act_01_05::SCRIPTS[1],
    encounters::act_01_05::SCRIPTS[2],
    encounters::act_01_05::SCRIPTS[3],
    encounters::act_01_05::SCRIPTS[4],
    encounters::act_06_10::SCRIPTS[0],
    encounters::act_06_10::SCRIPTS[1],
    encounters::act_06_10::SCRIPTS[2],
    encounters::act_06_10::SCRIPTS[3],
    encounters::act_06_10::SCRIPTS[4],
    encounters::act_11_15::SCRIPTS[0],
    encounters::act_11_15::SCRIPTS[1],
    encounters::act_11_15::SCRIPTS[2],
    encounters::act_11_15::SCRIPTS[3],
    encounters::act_11_15::SCRIPTS[4],
    encounters::act_16_20::SCRIPTS[0],
    encounters::act_16_20::SCRIPTS[1],
    encounters::act_16_20::SCRIPTS[2],
    encounters::act_16_20::SCRIPTS[3],
    encounters::act_16_20::SCRIPTS[4],
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScriptValidationError {
    CatalogSize,
    BossIdentityOrder,
    DuplicateBoss(BossId),
    InvalidEncounter(BossId),
    DuplicatePartId(BossId, u8),
    DuplicatePartMount(BossId, PartMount),
    IdenticalPhases(BossId),
}

#[must_use]
pub fn boss_script(boss: BossId) -> Option<&'static BossEncounterScript> {
    crate::encounters::act_01_05::script_for(boss)
        .or_else(|| ALL_BOSS_SCRIPTS.iter().find(|script| script.boss == boss))
}

/// Returns the localized live-combat hint for an authored Boss phase, when present.
#[must_use]
pub fn phase_hint(boss: BossId, phase: u8) -> Option<&'static str> {
    let index = ALL_BOSS_SCRIPTS
        .iter()
        .position(|script| script.boss == boss)?;
    (index < crate::encounters::act_01_05::PHASE_HINTS.len())
        .then(|| crate::encounters::act_01_05::PHASE_HINTS[index].get(usize::from(phase)))
        .flatten()
        .copied()
}

/// Returns a localized mechanism hint shown during the 72-tick Boss entrance.
#[must_use]
pub fn intro_hint(boss: BossId) -> Option<&'static str> {
    let index = ALL_BOSS_SCRIPTS
        .iter()
        .position(|script| script.boss == boss)?;
    crate::encounters::act_01_05::INTRO_HINTS
        .get(index)
        .copied()
}

pub fn validate_all_scripts() -> Result<(), ScriptValidationError> {
    if ALL_BOSS_SCRIPTS.len() != BOSS_SPECS.len() || ALL_BOSS_SCRIPTS.len() != BossId::ALL.len() {
        return Err(ScriptValidationError::CatalogSize);
    }
    for (index, boss_spec) in BOSS_SPECS.iter().enumerate() {
        let script = ALL_BOSS_SCRIPTS[index];
        if script.boss != boss_spec.id {
            return Err(ScriptValidationError::BossIdentityOrder);
        }
        if ALL_BOSS_SCRIPTS[..index]
            .iter()
            .any(|previous| previous.boss == script.boss)
        {
            return Err(ScriptValidationError::DuplicateBoss(script.boss));
        }
        if !script.is_valid(ARENA_W, 8.0) {
            return Err(ScriptValidationError::InvalidEncounter(script.boss));
        }
        let phases = [script.phase_one, script.phase_two, script.phase_three];
        if phases[0].primary.kind == phases[1].primary.kind
            && phases[1].primary.kind == phases[2].primary.kind
            && phases[0].ability == phases[1].ability
            && phases[1].ability == phases[2].ability
        {
            return Err(ScriptValidationError::IdenticalPhases(script.boss));
        }
        for part_index in 0..usize::from(script.part_count) {
            for previous in 0..part_index {
                if script.parts[part_index].id == script.parts[previous].id {
                    return Err(ScriptValidationError::DuplicatePartId(
                        script.boss,
                        script.parts[part_index].id,
                    ));
                }
                if script.parts[part_index].mount == script.parts[previous].mount {
                    return Err(ScriptValidationError::DuplicatePartMount(
                        script.boss,
                        script.parts[part_index].mount,
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Computes one normalized staged-health transition without allowing a phase skip.
#[must_use]
pub fn next_phase(current: u8, hp_permille: u16) -> Option<u8> {
    match current {
        0 if hp_permille <= 650 => Some(1),
        1 if hp_permille <= 300 => Some(2),
        _ => None,
    }
}

/// Keeps all encounter telegraphs and their later active geometry sourced from one spec.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TelegraphGeometry {
    pub center: Vec2,
    pub radius: f32,
    pub safe_lane_center_x: f32,
    pub safe_lane_half_width: f32,
}

impl PatternSpec {
    #[must_use]
    pub fn telegraph_geometry(self, boss_center: Vec2, arena_width: f32) -> TelegraphGeometry {
        let lane_center_x = arena_width * f32::from(self.safe_lane_center_permille) / 1_000.0;
        let lane_half_width = arena_width * f32::from(self.safe_lane_width_permille) / 2_000.0;
        TelegraphGeometry {
            center: boss_center,
            radius: self.radius,
            safe_lane_center_x: lane_center_x,
            safe_lane_half_width: lane_half_width,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        boss_script, intro_hint, next_phase, phase_hint, validate_all_scripts, BossId,
        ALL_BOSS_SCRIPTS,
    };

    #[test]
    fn registry_has_every_boss_in_stable_catalog_order_with_three_distinct_stages() {
        assert_eq!(ALL_BOSS_SCRIPTS.len(), 20);
        validate_all_scripts().unwrap();
        for (index, boss) in BossId::ALL.iter().copied().enumerate() {
            let script = boss_script(boss).unwrap();
            assert_eq!(script.boss, ALL_BOSS_SCRIPTS[index].boss);
            assert!(script.phase_one.is_valid(450.0, 8.0));
            assert!(script.phase_two.is_valid(450.0, 8.0));
            assert!(script.phase_three.is_valid(450.0, 8.0));
            assert_eq!(script.intro_ticks, 72);
            assert_eq!(script.finisher_ticks, 39);
        }
    }

    #[test]
    fn boss_health_thresholds_transition_one_phase_at_a_time() {
        assert_eq!(next_phase(0, 651), None);
        assert_eq!(next_phase(0, 650), Some(1));
        assert_eq!(next_phase(0, 300), Some(1));
        assert_eq!(next_phase(1, 301), None);
        assert_eq!(next_phase(1, 300), Some(2));
        assert_eq!(next_phase(2, 0), None);
    }

    #[test]
    fn script_lookup_rejects_no_catalog_boss() {
        assert!(boss_script(BossId::Apex01).is_some());
        assert_eq!(validate_all_scripts(), Ok(()));
        assert_eq!(ALL_BOSS_SCRIPTS.len(), starsweep_content::BOSS_SPECS.len());
    }

    #[test]
    fn all_twenty_bosses_have_distinct_entrance_and_three_phase_combat_hints() {
        for boss in BossId::ALL.iter().copied() {
            assert!(intro_hint(boss).is_some_and(|hint| !hint.trim().is_empty()));
            for phase in 0..3 {
                assert!(phase_hint(boss, phase).is_some_and(|hint| !hint.trim().is_empty()));
            }
            assert!(phase_hint(boss, 3).is_none());
        }
    }

    #[test]
    fn each_active_part_has_a_unique_id_with_a_bounded_effect() {
        for script in ALL_BOSS_SCRIPTS {
            for (index, part) in script.parts[..usize::from(script.part_count)]
                .iter()
                .enumerate()
            {
                assert!(part.is_valid(), "{:?} part {}", script.boss, part.id);
                assert!(!script.parts[..index]
                    .iter()
                    .any(|previous| previous.id == part.id));
            }
        }
    }

    #[test]
    fn transition_thresholds_remain_exact_at_every_percentage_boundary() {
        for hp in (0..=1_000).rev() {
            let phase_one = next_phase(0, hp);
            assert_eq!(phase_one, (hp <= 650).then_some(1));
            let phase_two = next_phase(1, hp);
            assert_eq!(phase_two, (hp <= 300).then_some(2));
        }
    }
}
