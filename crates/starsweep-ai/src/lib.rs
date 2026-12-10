//! Tactical squad perception, coordination, and movement.

#![forbid(unsafe_code)]

use starsweep_combat::Element;
use starsweep_content::{weapon_spec, VirusId, WeaponRole};
use starsweep_core::{
    BossAttackGeometry, BossAttackStage, FieldKind, SimWorld, Vec2, VirusAbilityKind,
    VirusAbilityPhase, WeaponEvent, WeaponId, ARENA_H, ARENA_W, DT, MAX_ENEMY_ORBS, MAX_VIRUSES,
};
use starsweep_roguelike::{
    card_spec, CardId, HookCondition, HookEvent, HookStat, Rarity, WeaponClass,
};
use std::cell::RefCell;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;

#[cfg(not(target_arch = "wasm32"))]
static PROFILE_NEXT_PLAN: AtomicBool = AtomicBool::new(true);

#[derive(Clone, Copy)]
enum ProfileMark {
    Setup = 1,
    Rescue = 2,
    Targets = 3,
    Prepare = 4,
    Grid = 5,
    GridDone = 6,
    #[cfg(not(target_arch = "wasm32"))]
    Decisions = 7,
}

#[cfg(not(target_arch = "wasm32"))]
struct AiPlannerProfile {
    enabled: bool,
    marks: [Option<Instant>; 8],
}

#[cfg(not(target_arch = "wasm32"))]
impl AiPlannerProfile {
    fn new(tick: u64) -> Self {
        let enabled = tick >= 60 && PROFILE_NEXT_PLAN.swap(false, Ordering::Relaxed);
        let mut marks = [None; 8];
        if enabled {
            marks[0] = Some(Instant::now());
        }
        Self { enabled, marks }
    }

    fn mark(&mut self, mark: ProfileMark) {
        if self.enabled {
            self.marks[mark as usize] = Some(Instant::now());
        }
    }

    fn report(&mut self, nodes: usize, global: usize) {
        if !self.enabled {
            return;
        }
        self.mark(ProfileMark::Decisions);
        let [Some(start), Some(setup), Some(rescue), Some(targets), Some(prepare), Some(grid), Some(rebuild), Some(decisions)] =
            self.marks
        else {
            return;
        };
        eprintln!(
            "AI profile setup={:.3}us rescue={:.3}us targets={:.3}us prepare={:.3}us grid={:.3}us decisions={:.3}us nodes={} global={}",
            (setup - start).as_secs_f64() * 1e6,
            (rescue - setup).as_secs_f64() * 1e6,
            (targets - rescue).as_secs_f64() * 1e6,
            (prepare - targets).as_secs_f64() * 1e6,
            (rebuild - grid).as_secs_f64() * 1e6,
            (decisions - rebuild).as_secs_f64() * 1e6,
            nodes,
            global,
        );
    }
}

#[cfg(target_arch = "wasm32")]
struct AiPlannerProfile;

#[cfg(target_arch = "wasm32")]
impl AiPlannerProfile {
    fn new(_tick: u64) -> Self {
        Self
    }

    fn mark(&mut self, _mark: ProfileMark) {}

    fn report(&mut self, _nodes: usize, _global: usize) {}
}

/// Number of ships supported by the core simulation and squad planner.
pub const MAX_SQUAD_SHIPS: usize = 10;

/// Scores an offered draft card against the ship's current two-weapon loadout.
/// Higher scores are preferred. Weapon-conditioned hooks are weighted by the
/// share of the loadout's estimated damage output that can trigger them.
#[must_use]
pub fn score_draft_card(card: CardId, weapons: &[Option<WeaponId>; 2]) -> u32 {
    let spec = card_spec(card);
    let effect = spec.effect;
    let mut score = f64::from(card_stat_weight(effect.stat));
    score *= card_event_weight(effect.event);
    score *= card_condition_weight(effect.condition, weapons);
    score *= card_amount_weight(effect.stat, effect.amount);
    score *= match spec.rarity {
        Rarity::Common => 1.0,
        Rarity::Rare => 1.10,
        Rarity::Epic => 1.20,
        Rarity::Legendary => 1.30,
    };
    (score * 1_000.0).round() as u32
}

/// Selects the highest-scoring offered card, keeping the earliest offer on a
/// tie so the result remains stable for a fixed draft order and loadout.
#[must_use]
pub fn select_draft_card(offered: &[CardId], weapons: &[Option<WeaponId>; 2]) -> Option<CardId> {
    let mut selected = None;
    let mut best_score = 0;
    for &card in offered {
        let score = score_draft_card(card, weapons);
        if selected.is_none() || score > best_score {
            selected = Some(card);
            best_score = score;
        }
    }
    selected
}

fn card_stat_weight(stat: HookStat) -> u16 {
    match stat {
        HookStat::DamagePermille => 145,
        HookStat::FireRatePermille => 140,
        HookStat::CritChancePermille | HookStat::CritDamagePermille => 125,
        HookStat::ExtraProjectiles => 155,
        HookStat::Pierce => 130,
        HookStat::ChainTargets => 120,
        HookStat::Shield | HookStat::Healing => 105,
        HookStat::Credits => 55,
        HookStat::Rerolls => 85,
        HookStat::PickupRadiusPermille => 50,
        HookStat::MoveSpeedPermille => 75,
        HookStat::DamageReductionPermille => 130,
        HookStat::StatusDurationPermille => 85,
        HookStat::ScorePermille => 35,
        HookStat::AreaRadiusPermille => 120,
        HookStat::RicochetDamagePermille => 125,
        HookStat::GrazeRewardPermille => 65,
        HookStat::OverdriveGainPermille => 90,
    }
}

fn card_amount_weight(stat: HookStat, amount: i16) -> f64 {
    let reference = match stat {
        HookStat::DamagePermille
        | HookStat::FireRatePermille
        | HookStat::CritChancePermille
        | HookStat::MoveSpeedPermille
        | HookStat::DamageReductionPermille
        | HookStat::StatusDurationPermille
        | HookStat::ScorePermille
        | HookStat::AreaRadiusPermille
        | HookStat::RicochetDamagePermille
        | HookStat::GrazeRewardPermille
        | HookStat::OverdriveGainPermille => 100.0,
        HookStat::CritDamagePermille => 300.0,
        HookStat::ExtraProjectiles | HookStat::Pierce | HookStat::ChainTargets => 1.0,
        HookStat::Shield | HookStat::Healing => 8.0,
        HookStat::Credits => 8.0,
        HookStat::Rerolls => 1.0,
        HookStat::PickupRadiusPermille => 100.0,
    };
    let magnitude_ratio = f64::from(amount.max(0)) / reference;
    (0.5 + 0.5 * magnitude_ratio).clamp(0.25, 2.5)
}

fn card_event_weight(event: HookEvent) -> f64 {
    match event {
        HookEvent::Passive => 1.0,
        HookEvent::Shot => 0.95,
        HookEvent::Hit => 0.85,
        HookEvent::Kill => 0.55,
        HookEvent::Graze => 0.50,
        HookEvent::Pickup => 0.35,
        HookEvent::WaveStart => 0.70,
        HookEvent::WaveClear => 0.60,
    }
}

fn card_condition_weight(condition: HookCondition, weapons: &[Option<WeaponId>; 2]) -> f64 {
    match condition {
        HookCondition::Any => 1.0,
        HookCondition::Boss => 0.30,
        HookCondition::Elite => 0.45,
        HookCondition::LowHealthTarget => 0.55,
        HookCondition::HighCombo => 0.65,
        HookCondition::FullHealth => 0.50,
        HookCondition::LowHealthPlayer => 0.30,
        HookCondition::RicochetWeapon => weapon_class_share(WeaponClass::Ricochet, weapons),
        HookCondition::KineticWeapon => weapon_class_share(WeaponClass::Kinetic, weapons),
        HookCondition::EnergyWeapon => weapon_class_share(WeaponClass::Energy, weapons),
        HookCondition::ExplosiveWeapon => weapon_class_share(WeaponClass::Explosive, weapons),
        HookCondition::PrecisionWeapon => weapon_class_share(WeaponClass::Precision, weapons),
        HookCondition::AtLeastThreeBounces => weapon_class_share(WeaponClass::Ricochet, weapons),
    }
}

fn weapon_class_share(class: WeaponClass, weapons: &[Option<WeaponId>; 2]) -> f64 {
    let mut total_weight = 0.0;
    let mut class_weight = 0.0;
    for weapon in weapons.iter().flatten().copied() {
        let weight = weapon_weight(weapon);
        total_weight += weight;
        if roguelike_weapon_class(weapon) == class {
            class_weight += weight;
        }
    }
    if total_weight > 0.0 {
        class_weight / total_weight
    } else {
        0.0
    }
}

fn weapon_weight(weapon: WeaponId) -> f64 {
    let spec = weapon_spec(weapon);
    f64::from(spec.base_damage) * f64::from(spec.targets) / f64::from(spec.cooldown_ticks)
}

fn roguelike_weapon_class(weapon: WeaponId) -> WeaponClass {
    match weapon {
        WeaponId::W01Ricochet => WeaponClass::Ricochet,
        WeaponId::W02Flame
        | WeaponId::W04HomingMissile
        | WeaponId::W09Acid
        | WeaponId::W13Swarm => WeaponClass::Explosive,
        WeaponId::W03Laser | WeaponId::W16ChainLightning | WeaponId::W17Blade => {
            WeaponClass::Energy
        }
        WeaponId::W05Drones | WeaponId::W06Vanguard | WeaponId::W11Inferno => {
            WeaponClass::Precision
        }
        WeaponId::W07BoostLine
        | WeaponId::W08Saw
        | WeaponId::W10TimeField
        | WeaponId::W12Bubble
        | WeaponId::W14BlackHole
        | WeaponId::W15HolyWard
        | WeaponId::W18Nuke => WeaponClass::Kinetic,
    }
}

/// Behavioral profile used to tune a ship's risk and role preferences.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AIPersonality {
    pub aggression: f32,
    pub rescue_devotion: f32,
    pub preferred_range: f32,
}

impl AIPersonality {
    pub const VANGUARD: Self = Self {
        aggression: 1.30,
        rescue_devotion: 0.70,
        preferred_range: 150.0,
    };
    pub const GUNSHIP: Self = Self {
        aggression: 0.85,
        rescue_devotion: 0.80,
        preferred_range: 210.0,
    };
    pub const SNIPER: Self = Self {
        aggression: 0.60,
        rescue_devotion: 0.75,
        preferred_range: 280.0,
    };
    pub const FLANKER: Self = Self {
        aggression: 1.10,
        rescue_devotion: 0.70,
        preferred_range: 190.0,
    };
    pub const GUARDIAN: Self = Self {
        aggression: 0.75,
        rescue_devotion: 1.80,
        preferred_range: 140.0,
    };
    pub const TACTICIAN: Self = Self {
        aggression: 0.80,
        rescue_devotion: 1.10,
        preferred_range: 230.0,
    };

    pub fn sanitized(self) -> Self {
        Self {
            aggression: finite_clamp(self.aggression, 0.0, 2.0, 1.0),
            rescue_devotion: finite_clamp(self.rescue_devotion, 0.0, 3.0, 1.0),
            preferred_range: finite_clamp(self.preferred_range, 40.0, 500.0, 200.0),
        }
    }
}

impl Default for AIPersonality {
    fn default() -> Self {
        Self::GUNSHIP
    }
}

/// Squad formations that distribute ships across distinct tactical positions.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Formation {
    #[default]
    Broadside,
    Spearhead,
    Escort,
    Crossfire,
    FocusPin,
    FreeRoam,
}

/// Independent specialist role that biases the auction toward useful targets.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TacticalRole {
    #[default]
    Generalist,
    Sniper,
    Breaker,
    AreaControl,
    Support,
}

/// Player-issued squad order.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SquadCommand {
    #[default]
    FreeHunt,
    FocusFire,
    Spread,
    EscortMe,
    AllOutOverdrive,
}

impl SquadCommand {
    pub const fn formation(self) -> Formation {
        match self {
            Self::FreeHunt => Formation::FreeRoam,
            Self::FocusFire => Formation::FocusPin,
            Self::Spread => Formation::Broadside,
            Self::EscortMe => Formation::Escort,
            Self::AllOutOverdrive => Formation::Spearhead,
        }
    }
}

/// A threat sampled from the authoritative simulation state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Threat {
    pub position: Vec2,
    pub velocity: Vec2,
    pub radius: f32,
    /// Positive values describe a hazard. A negative value describes a
    /// preferred safe lane: `position.x` is its center and `radius` its half-width.
    pub urgency: f32,
}

/// Per-tick battle data for movement and target selection.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BattlefieldPerception {
    pub tick: u64,
    pub ships: Vec<ShipObservation>,
    pub viruses: Vec<TargetObservation>,
    pub threats: Vec<Threat>,
    pub boost_lines: Vec<BoostLineObservation>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShipObservation {
    pub id: u32,
    pub position: Vec2,
    pub velocity: Vec2,
    pub radius: f32,
    pub lives: u8,
    pub hit_points: f64,
    pub max_hit_points: f64,
    pub shield: f64,
    pub max_shield: f64,
    pub overdrive_charge: f64,
    pub invincible_ticks: u16,
    pub slow_ticks: u16,
    pub frozen_ticks: u16,
    pub weapon_cooldowns: [u16; 2],
    pub pilot: bool,
    /// Authored weapon loadout, used by target bidding for role and element synergy.
    pub weapons: [Option<WeaponId>; 2],
}

/// Recently emitted boost gate geometry. `expires_at` is bounded from the
/// authored weapon cooldown because the core exposes fire events but keeps its
/// active weapon-field pool private.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoostLineObservation {
    pub owner_id: u32,
    pub start: Vec2,
    pub end: Vec2,
    pub radius: f32,
    pub expires_at: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TargetObservation {
    pub id: u32,
    pub position: Vec2,
    pub velocity: Vec2,
    pub hit_points: f64,
    pub radius: f32,
    pub rank_priority: f32,
    pub kind: VirusId,
    /// Active element bitset using the stable starsweep-content element order.
    pub active_elements: u8,
    pub break_ticks: u16,
    pub phased: bool,
    pub ability_kind: VirusAbilityKind,
    pub ability_phase: VirusAbilityPhase,
    pub ability_ticks_remaining: u16,
    pub ability_target: Vec2,
    pub ability_dash_velocity: Vec2,
    /// Current axis used by the rotating weak gap / reflecting shield, when active.
    pub shield_axis: Option<Vec2>,
}

const THREAT_CELL_SIZE: f32 = 24.0;
const THREAT_GRID_COLUMNS: usize = 20;
const THREAT_GRID_ROWS: usize = 36;
const THREAT_GRID_CELLS: usize = THREAT_GRID_COLUMNS * THREAT_GRID_ROWS;
const MAX_INDEXED_THREATS: usize = MAX_ENEMY_ORBS + MAX_VIRUSES * 40 + 128 * 40 + 64;
const PILOT_MOVEMENT_CANDIDATES: usize = 24;
const PILOT_MOVEMENT_DIRECTIONS: [(f32, f32); PILOT_MOVEMENT_CANDIDATES - 1] = [
    (1.0, 0.0),
    (0.962_917_29, 0.269_796_77),
    (0.854_419_4, 0.519_583_95),
    (0.682_553_1, 0.730_836),
    (0.460_065_04, 0.887_885_2),
    (0.203_456_01, 0.979_084_1),
    (-0.068_242_413, 0.997_668_77),
    (-0.334_879_6, 0.942_260_9),
    (-0.576_680_3, 0.816_969_9),
    (-0.775_711_3, 0.631_087_94),
    (-0.917_211_3, 0.398_401_09),
    (-0.990_685_95, 0.136_166_65),
    (-0.990_685_95, -0.136_166_65),
    (-0.917_211_3, -0.398_401_09),
    (-0.775_711_3, -0.631_087_94),
    (-0.576_680_3, -0.816_969_9),
    (-0.334_879_6, -0.942_260_9),
    (-0.068_242_413, -0.997_668_77),
    (0.203_456_01, -0.979_084_1),
    (0.460_065_04, -0.887_885_2),
    (0.682_553_1, -0.730_836),
    (0.854_419_4, -0.519_583_95),
    (0.962_917_29, -0.269_796_77),
];
const PILOT_MOVEMENT_SPEED: f32 = 305.0;
const MAX_SQUAD_MOVEMENT_SPEED: f32 = PILOT_MOVEMENT_SPEED * 2.0;
const PHASED_TARGET_PENALTY: f32 = 2_000.0;
const MOVEMENT_HORIZONS: [f32; 4] = [0.0, 0.15, 0.35, 0.60];
/// Keep ships from crossing the minimum spacing boundary between 60 Hz plans,
/// including when both ships have a temporary movement-speed buff.
const SPACING_LOOKAHEAD: f32 = 32.0;

#[derive(Clone, Copy, Debug, Default)]
struct ThreatProjection {
    positions: [Vec2; MOVEMENT_HORIZONS.len()],
    radius: f32,
    urgency: f32,
    nonnegative_radius: f32,
    positive_urgency: f32,
    safe_radius: f32,
    safe_radius_squared: f32,
    soft_radius: f32,
    soft_radius_squared: f32,
}

#[derive(Clone, Copy)]
struct WeaponSynergyWeapon {
    role: WeaponRole,
    element_mask: u8,
}

/// Per-ship lookup tables for the target-dependent parts of weapon synergy.
/// The auction evaluates each ship-target pair once, so amortizing the small
/// role/mask checks here avoids repeating them for every virus in the wave.
struct WeaponSynergyProfile {
    role_bonus_by_target_flags: [u8; 16],
    element_bonus_by_compatible_mask: [u8; 64],
}

#[derive(Clone, Copy, Debug, Default)]
struct TargetAuctionValue {
    species_bonus: f32,
    health_penalty: f32,
    compatible_weapon_mask: u8,
    weapon_synergy_flags: u8,
}

impl WeaponSynergyProfile {
    fn for_weapons(weapons: [Option<WeaponSynergyWeapon>; 2]) -> Self {
        let mut role_bonus_by_target_flags = [0_u8; 16];
        for (flags, bonus) in role_bonus_by_target_flags.iter_mut().enumerate() {
            for weapon in weapons.into_iter().flatten() {
                *bonus = (*bonus).max(match weapon.role {
                    WeaponRole::Precision if flags & 0b0001 != 0 => 28,
                    WeaponRole::Precision if flags & 0b0100 != 0 => 24,
                    WeaponRole::Area if flags & 0b0010 != 0 => 14,
                    WeaponRole::Control if flags & 0b1000 != 0 => 18,
                    WeaponRole::Support if flags & 0b0001 != 0 => 10,
                    _ => 0,
                });
            }
        }

        let mut element_bonus_by_compatible_mask = [0_u8; 64];
        for (compatible_mask, bonus) in element_bonus_by_compatible_mask.iter_mut().enumerate() {
            for weapon in weapons.into_iter().flatten() {
                if weapon.element_mask & compatible_mask as u8 != 0 {
                    *bonus += 65;
                }
            }
        }

        Self {
            role_bonus_by_target_flags,
            element_bonus_by_compatible_mask,
        }
    }

    fn bonus(&self, target: TargetAuctionValue) -> f32 {
        f32::from(self.role_bonus_by_target_flags[target.weapon_synergy_flags as usize])
            + f32::from(
                self.element_bonus_by_compatible_mask[target.compatible_weapon_mask as usize],
            )
    }
}

#[derive(Clone, Copy, Debug)]
struct ThreatScoringProfile {
    critical_health_multiplier: f32,
    safe_radius_offset: f32,
    uses_cached_radii: bool,
    invincibility_multipliers: [f32; MOVEMENT_HORIZONS.len()],
}

fn effective_ship_radius(ship: &ShipObservation) -> f32 {
    if ship.radius.is_finite() && ship.radius > 0.0 {
        ship.radius
    } else {
        18.0
    }
}

impl ThreatScoringProfile {
    fn for_ship(ship: &ShipObservation, threat_grid: &ThreatGrid) -> Self {
        let safe_radius_offset = effective_ship_radius(ship);
        let invincible_ticks = f32::from(ship.invincible_ticks);
        Self {
            critical_health_multiplier: if ship.lives <= 1 && ship.shield <= 0.0 {
                1.45
            } else {
                1.0
            },
            safe_radius_offset,
            uses_cached_radii: safe_radius_offset == threat_grid.ship_radius_bound,
            invincibility_multipliers: MOVEMENT_HORIZONS.map(|horizon| {
                if invincible_ticks > horizon * 60.0 {
                    0.12
                } else {
                    1.0
                }
            }),
        }
    }
}

/// Reusable fixed-grid broadphase for local movement threats. Out-of-arena,
/// invalid, and authored safe-lane threats stay in a small always-visited list.
fn threat_grid_ship_radius_bound(ships: &[ShipObservation]) -> f32 {
    ships
        .iter()
        .filter(|ship| !ship.pilot)
        .map(effective_ship_radius)
        .fold(0.0_f32, f32::max)
}

#[derive(Clone, Copy)]
struct ThreatGridRect {
    first_column: usize,
    last_column: usize,
    first_row: usize,
    last_row: usize,
}

struct ThreatGrid {
    // Index the union of each threat's four projected bounds once. Enemy
    // projectiles usually move less than one cell across the prediction
    // horizon, so four independent grids duplicate nearly every node. Each
    // cell owns a contiguous range in `nodes`, which keeps the planner's hot
    // threat-query loop cache-friendly.
    cell_starts: [u32; THREAT_GRID_CELLS],
    cell_ends: [u32; THREAT_GRID_CELLS],
    nodes: Vec<u16>,
    global: Vec<usize>,
    /// Threat positions at the planner's fixed prediction horizons. Most
    /// threats are visited by several movement candidates, so computing their
    /// linear extrapolation in each candidate callback multiplies work by 24.
    projections: Vec<ThreatProjection>,
    /// Cell bounds are shared by the counting and bucket-fill passes. Caching
    /// them avoids repeating the projection and floor/clamp work for every
    /// indexed threat on each frame.
    indexed_rects: Vec<Option<ThreatGridRect>>,
    ship_radius_bound: f32,
    enabled: bool,
}

impl ThreatGrid {
    #[cfg(test)]
    fn build(threats: &[Threat]) -> Self {
        let mut grid = Self::default();
        grid.rebuild(threats, 18.0);
        grid
    }

    fn rebuild(&mut self, threats: &[Threat], ship_radius_bound: f32) {
        self.cell_starts.fill(0);
        self.cell_ends.fill(0);
        self.nodes.clear();
        self.global.clear();
        self.ship_radius_bound = if ship_radius_bound.is_finite() && ship_radius_bound > 0.0 {
            ship_radius_bound
        } else {
            18.0
        };
        self.projections
            .resize(threats.len(), ThreatProjection::default());
        self.indexed_rects.resize(threats.len(), None);
        self.indexed_rects.fill(None);
        for (index, threat) in threats.iter().enumerate() {
            let nonnegative_radius = threat.radius.max(0.0);
            let safe_radius = nonnegative_radius + self.ship_radius_bound;
            let soft_radius = safe_radius + 28.0;
            self.projections[index] = ThreatProjection {
                positions: MOVEMENT_HORIZONS
                    .map(|horizon| threat.position + threat.velocity * horizon),
                radius: threat.radius,
                urgency: threat.urgency,
                nonnegative_radius,
                positive_urgency: threat.urgency.max(0.0),
                safe_radius,
                safe_radius_squared: safe_radius * safe_radius,
                soft_radius,
                soft_radius_squared: soft_radius * soft_radius,
            };
        }
        self.enabled = threats.len() <= MAX_INDEXED_THREATS;
        if !self.enabled {
            return;
        }

        let mut cell_counts = [0_u32; THREAT_GRID_CELLS];
        for (index, threat) in threats.iter().enumerate() {
            if threat.urgency <= 0.0 || !threat_has_finite_geometry(*threat) {
                self.global.push(index);
                continue;
            }
            let influence_radius = self.projections[index].soft_radius;
            if !influence_radius.is_finite() {
                self.global.push(index);
                continue;
            }
            let projected_positions = &self.projections[index].positions;
            let first_position = projected_positions[0];
            let last_position = projected_positions[MOVEMENT_HORIZONS.len() - 1];
            if !grid_position_is_indexable(first_position)
                || !grid_position_is_indexable(last_position)
            {
                self.global.push(index);
                continue;
            }
            // Linear projection is monotonic for each axis, so the first
            // and last horizons bound the intermediate projected positions.
            let min_x = first_position.x.min(last_position.x);
            let min_y = first_position.y.min(last_position.y);
            let max_x = first_position.x.max(last_position.x);
            let max_y = first_position.y.max(last_position.y);
            let min_column = ((min_x - influence_radius) / THREAT_CELL_SIZE).floor() as isize;
            let max_column = ((max_x + influence_radius) / THREAT_CELL_SIZE).floor() as isize;
            let min_row = ((min_y - influence_radius) / THREAT_CELL_SIZE).floor() as isize;
            let max_row = ((max_y + influence_radius) / THREAT_CELL_SIZE).floor() as isize;
            let first_column = min_column.max(0) as usize;
            let last_column = max_column.min(THREAT_GRID_COLUMNS as isize - 1);
            let first_row = min_row.max(0) as usize;
            let last_row = max_row.min(THREAT_GRID_ROWS as isize - 1);
            if first_column > last_column as usize || first_row > last_row as usize {
                continue;
            }
            let cell_count =
                (last_column as usize - first_column + 1) * (last_row as usize - first_row + 1);
            if cell_count > 36 {
                self.global.push(index);
                continue;
            }
            self.indexed_rects[index] = Some(ThreatGridRect {
                first_column,
                last_column: last_column as usize,
                first_row,
                last_row: last_row as usize,
            });
            for row in first_row..=last_row as usize {
                for column in first_column..=last_column as usize {
                    let cell = row * THREAT_GRID_COLUMNS + column;
                    cell_counts[cell] += 1;
                }
            }
        }

        let mut total_nodes = 0_u32;
        for cell in 0..THREAT_GRID_CELLS {
            self.cell_starts[cell] = total_nodes;
            total_nodes += cell_counts[cell];
            self.cell_ends[cell] = total_nodes;
        }
        self.nodes.resize(total_nodes as usize, 0);

        let mut cell_cursors = self.cell_starts;
        // The old head-linked lists were traversed in descending threat index
        // order. Fill each contiguous bucket in that same order so floating
        // point score accumulation and tie-breaking remain unchanged.
        for (index, rect) in self.indexed_rects.iter().enumerate().rev() {
            let Some(rect) = rect else {
                continue;
            };
            for row in rect.first_row..=rect.last_row {
                for column in rect.first_column..=rect.last_column {
                    let cell = row * THREAT_GRID_COLUMNS + column;
                    let cursor = cell_cursors[cell] as usize;
                    self.nodes[cursor] = index as u16;
                    cell_cursors[cell] += 1;
                }
            }
        }
    }

    #[cfg(test)]
    fn visit_nearby(
        &self,
        position: Vec2,
        movement_range: f32,
        threats: &[Threat],
        mut visit: impl FnMut(&Threat) -> bool,
    ) {
        self.visit_nearby_indexed(0, position, movement_range, threats, |index| {
            visit(&threats[index])
        });
    }

    fn visit_nearby_indexed(
        &self,
        _horizon_index: usize,
        position: Vec2,
        movement_range: f32,
        threats: &[Threat],
        mut visit: impl FnMut(usize) -> bool,
    ) {
        if !self.enabled {
            for index in 0..threats.len() {
                if !visit(index) {
                    return;
                }
            }
            return;
        }

        for &index in &self.global {
            if !visit(index) {
                return;
            }
        }

        if !grid_position_is_indexable(position) {
            return;
        }
        let radius = movement_range.max(0.0);
        let min_column = ((position.x - radius) / THREAT_CELL_SIZE).floor() as isize;
        let max_column = ((position.x + radius) / THREAT_CELL_SIZE).floor() as isize;
        let min_row = ((position.y - radius) / THREAT_CELL_SIZE).floor() as isize;
        let max_row = ((position.y + radius) / THREAT_CELL_SIZE).floor() as isize;
        if max_column < 0
            || min_column >= THREAT_GRID_COLUMNS as isize
            || max_row < 0
            || min_row >= THREAT_GRID_ROWS as isize
        {
            return;
        }

        let first_column = min_column.max(0) as usize;
        let last_column = max_column.min(THREAT_GRID_COLUMNS as isize - 1) as usize;
        let first_row = min_row.max(0) as usize;
        let last_row = max_row.min(THREAT_GRID_ROWS as isize - 1) as usize;
        for row in first_row..=last_row {
            for column in first_column..=last_column {
                let cell = row * THREAT_GRID_COLUMNS + column;
                for node_index in self.cell_starts[cell]..self.cell_ends[cell] {
                    if !visit(usize::from(self.nodes[node_index as usize])) {
                        return;
                    }
                }
            }
        }
    }
}

impl Default for ThreatGrid {
    fn default() -> Self {
        Self {
            cell_starts: [0; THREAT_GRID_CELLS],
            cell_ends: [0; THREAT_GRID_CELLS],
            nodes: Vec::new(),
            global: Vec::new(),
            projections: Vec::new(),
            indexed_rects: Vec::new(),
            ship_radius_bound: 18.0,
            enabled: true,
        }
    }
}

#[cfg(test)]
fn threat_is_indexable(threat: Threat) -> bool {
    threat.position.is_finite()
        && threat.velocity.is_finite()
        && threat.radius.is_finite()
        && threat.urgency.is_finite()
        && threat.position.x >= 0.0
        && threat.position.x < THREAT_GRID_COLUMNS as f32 * THREAT_CELL_SIZE
        && threat.position.y >= 0.0
        && threat.position.y < THREAT_GRID_ROWS as f32 * THREAT_CELL_SIZE
}

fn threat_has_finite_geometry(threat: Threat) -> bool {
    threat.position.is_finite()
        && threat.velocity.is_finite()
        && threat.radius.is_finite()
        && threat.urgency.is_finite()
}

fn grid_position_is_indexable(position: Vec2) -> bool {
    position.is_finite()
        && position.x >= 0.0
        && position.x < THREAT_GRID_COLUMNS as f32 * THREAT_CELL_SIZE
        && position.y >= 0.0
        && position.y < THREAT_GRID_ROWS as f32 * THREAT_CELL_SIZE
}

fn active_shield_axis(kind: VirusId, shield: f64, break_ticks: u16, tick: u64) -> Option<Vec2> {
    if shield <= 0.0 || break_ticks > 0 {
        return None;
    }
    let period = match kind {
        VirusId::Reflector => 60,
        VirusId::Shield => 45,
        _ => return None,
    };
    const DIRECTIONS: [Vec2; 16] = [
        Vec2::new(1.0, 0.0),
        Vec2::new(0.923_879_5, 0.382_683_43),
        Vec2::new(0.707_106_77, 0.707_106_77),
        Vec2::new(0.382_683_43, 0.923_879_5),
        Vec2::new(0.0, 1.0),
        Vec2::new(-0.382_683_43, 0.923_879_5),
        Vec2::new(-0.707_106_77, 0.707_106_77),
        Vec2::new(-0.923_879_5, 0.382_683_43),
        Vec2::new(-1.0, 0.0),
        Vec2::new(-0.923_879_5, -0.382_683_43),
        Vec2::new(-0.707_106_77, -0.707_106_77),
        Vec2::new(-0.382_683_43, -0.923_879_5),
        Vec2::new(0.0, -1.0),
        Vec2::new(0.382_683_43, -0.923_879_5),
        Vec2::new(0.707_106_77, -0.707_106_77),
        Vec2::new(0.923_879_5, -0.382_683_43),
    ];
    let direction_index = ((tick / period + 4) % DIRECTIONS.len() as u64) as usize;
    Some(DIRECTIONS[direction_index])
}

fn append_virus_ability_threats(threats: &mut Vec<Threat>, virus: starsweep_core::VirusView) {
    if !matches!(
        virus.ability_phase,
        VirusAbilityPhase::Telegraph | VirusAbilityPhase::Active
    ) {
        return;
    }
    let urgency = if virus.ability_phase == VirusAbilityPhase::Telegraph {
        1.55
    } else {
        1.9
    };
    let target = match virus.ability_kind {
        VirusAbilityKind::QuantumShift if virus.ability_phase == VirusAbilityPhase::Telegraph => {
            Vec2::new(
                virus
                    .ability_target
                    .x
                    .clamp(virus.radius, ARENA_W - virus.radius),
                (virus.position.y - 50.0).clamp(virus.radius, ARENA_H * 0.45),
            )
        }
        _ => virus.ability_target,
    };
    match virus.ability_kind {
        VirusAbilityKind::TailwindDash
        | VirusAbilityKind::BerserkCharge
        | VirusAbilityKind::LaneCharge
        | VirusAbilityKind::QuantumShift => {
            let start = virus.position;
            let end = if virus.ability_phase == VirusAbilityPhase::Telegraph {
                target
            } else {
                start
                    + virus.ability_dash_velocity * (f32::from(virus.ability_ticks_remaining) * DT)
            };
            append_corridor_threats(
                threats,
                start,
                end,
                virus.ability_dash_velocity,
                (virus.radius * 0.8).max(14.0),
                f32::NAN,
                0.0,
                urgency,
            );
            if virus.ability_kind == VirusAbilityKind::QuantumShift
                && virus.ability_phase == VirusAbilityPhase::Telegraph
            {
                threats.push(Threat {
                    position: target,
                    velocity: Vec2::ZERO,
                    radius: (virus.ability_radius * 0.45).max(20.0),
                    urgency,
                });
            }
        }
        VirusAbilityKind::GravityWell
        | VirusAbilityKind::SporeCloud
        | VirusAbilityKind::Shockwave
        | VirusAbilityKind::NovaCountdown
        | VirusAbilityKind::MagnetPulse
        | VirusAbilityKind::FrostPulse
        | VirusAbilityKind::DeathInfection => threats.push(Threat {
            position: virus.position,
            velocity: Vec2::ZERO,
            radius: virus.ability_radius.max(virus.radius),
            urgency,
        }),
        VirusAbilityKind::PredictiveVolley | VirusAbilityKind::TwinArc
            if target.is_finite() && (target - virus.position).length_squared() > 1.0 =>
        {
            append_corridor_threats(
                threats,
                virus.position,
                target,
                Vec2::ZERO,
                10.0,
                f32::NAN,
                0.0,
                urgency,
            );
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn append_corridor_threats(
    threats: &mut Vec<Threat>,
    start: Vec2,
    end: Vec2,
    velocity: Vec2,
    half_width: f32,
    safe_lane_center_x: f32,
    safe_lane_half_width: f32,
    urgency: f32,
) {
    if !start.is_finite()
        || !end.is_finite()
        || !velocity.is_finite()
        || !half_width.is_finite()
        || half_width < 0.0
        || !safe_lane_half_width.is_finite()
        || safe_lane_half_width < 0.0
        || !urgency.is_finite()
        || urgency <= 0.0
    {
        return;
    }

    const MAX_SAMPLE_SPACING: f32 = 24.0;
    const MAX_SEGMENTS: usize = 39;
    let delta = end - start;
    let distance = delta.length();
    if !distance.is_finite() {
        return;
    }
    let segments = (distance / MAX_SAMPLE_SPACING)
        .ceil()
        .max(1.0)
        .min(MAX_SEGMENTS as f32) as usize;
    for index in 0..=segments {
        let point = start + delta * (index as f32 / segments as f32);
        if safe_lane_center_x.is_finite()
            && (point.x - safe_lane_center_x).abs() <= safe_lane_half_width + half_width
        {
            continue;
        }
        threats.push(Threat {
            position: point,
            velocity,
            radius: half_width,
            urgency,
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn append_fan_threats(
    threats: &mut Vec<Threat>,
    vertex: Vec2,
    axis: Vec2,
    reach: f32,
    half_angle_radians: f32,
    safe_lane_center_x: f32,
    safe_lane_half_width: f32,
    urgency: f32,
) {
    if !vertex.is_finite()
        || !axis.is_finite()
        || !reach.is_finite()
        || reach <= 0.0
        || !half_angle_radians.is_finite()
        || half_angle_radians <= 0.0
        || !urgency.is_finite()
        || urgency <= 0.0
    {
        return;
    }
    const RADIAL_SAMPLES: [f32; 4] = [0.25, 0.5, 0.75, 1.0];
    const ANGULAR_SAMPLES: [usize; 4] = [3, 5, 9, 15];
    let axis = axis.normalized();
    if axis == Vec2::ZERO {
        return;
    }
    let perpendicular = Vec2::new(-axis.y, axis.x);
    let hazard_radius = (reach * 0.1).clamp(20.0, 36.0);
    for (radius_fraction, sample_count) in RADIAL_SAMPLES.into_iter().zip(ANGULAR_SAMPLES) {
        let distance = reach * radius_fraction;
        for sample in 0..sample_count {
            let angle = -half_angle_radians
                + 2.0 * half_angle_radians * sample as f32 / (sample_count - 1) as f32;
            let direction = (axis * angle.cos() + perpendicular * angle.sin()).normalized();
            let position = vertex + direction * distance;
            if safe_lane_center_x.is_finite()
                && (position.x - safe_lane_center_x).abs()
                    <= safe_lane_half_width + hazard_radius + 18.0
            {
                continue;
            }
            threats.push(Threat {
                position,
                velocity: Vec2::ZERO,
                radius: hazard_radius,
                urgency,
            });
        }
    }
}

impl BattlefieldPerception {
    /// Refreshes perception directly from the simulation's public snapshots.
    pub fn capture(world: &SimWorld) -> Self {
        let mut perception = Self::default();
        perception.capture_into(world);
        perception
    }

    /// Refreshes an existing snapshot while reusing its bounded collection
    /// allocations. The normal per-tick AI path should keep and reuse this.
    pub fn capture_into(&mut self, world: &SimWorld) {
        self.ships.clear();
        self.viruses.clear();
        self.threats.clear();
        self.boost_lines.clear();
        world.for_each_ship(|s| {
            self.ships.push(ShipObservation {
                id: u32::from(s.id.index),
                position: s.position,
                velocity: s.velocity,
                radius: s.radius,
                lives: s.lives,
                hit_points: s.hit_points,
                max_hit_points: s.max_hit_points,
                shield: s.shield,
                max_shield: s.max_shield,
                overdrive_charge: world.overdrive_charge(s.id).unwrap_or(0.0),
                invincible_ticks: s.invincible_ticks,
                slow_ticks: s.slow_ticks,
                frozen_ticks: s.frozen_ticks,
                weapon_cooldowns: world.weapon_cooldowns(s.id).unwrap_or([0; 2]),
                pilot: s.pilot,
                weapons: world.weapon_loadout(s.id).unwrap_or([None; 2]),
            })
        });
        self.viruses.reserve(MAX_VIRUSES);
        world.for_each_virus(|v| {
            let part_target = (v.rank == starsweep_core::EnemyRank::Boss)
                .then(|| world.boss_hud(v.id))
                .flatten()
                .and_then(|hud| {
                    boss_part_target_position(
                        v.position,
                        hud.parts.iter().flatten().map(|part| {
                            (
                                part.position,
                                part.hit_points,
                                part.max_hit_points,
                                part.weakness.is_some(),
                            )
                        }),
                    )
                });
            self.viruses.push(TargetObservation {
                id: u32::from(v.id.index),
                // The public target ID stays the Boss body ID, while the aim
                // point follows an exposed, still-live weak component.
                position: part_target.unwrap_or(v.position),
                velocity: v.velocity,
                hit_points: v.hit_points,
                radius: v.radius,
                rank_priority: match v.rank {
                    starsweep_core::EnemyRank::Normal => 1.0,
                    starsweep_core::EnemyRank::Elite => 2.0,
                    starsweep_core::EnemyRank::MiniBoss => 3.0,
                    starsweep_core::EnemyRank::Boss => 4.0 + f32::from(part_target.is_some()),
                },
                kind: v.kind,
                active_elements: active_element_mask(&v.statuses, world.tick()),
                break_ticks: v.break_ticks,
                phased: v.phased,
                ability_kind: v.ability_kind,
                ability_phase: v.ability_phase,
                ability_ticks_remaining: v.ability_ticks_remaining,
                ability_target: v.ability_target,
                ability_dash_velocity: v.ability_dash_velocity,
                shield_axis: active_shield_axis(v.kind, v.shield, v.break_ticks, world.tick()),
            });
            append_virus_ability_threats(&mut self.threats, v);
        });
        self.threats
            .reserve(MAX_ENEMY_ORBS + MAX_VIRUSES + 128 * 40);
        world.for_each_enemy_orb(|orb| {
            self.threats.push(Threat {
                position: orb.position,
                velocity: orb.velocity,
                radius: orb.radius,
                urgency: 1.0 + (orb.damage as f32).clamp(0.0, 100.0) / 100.0,
            })
        });
        for cloud in world.spore_clouds() {
            self.threats.push(Threat {
                position: cloud.position,
                velocity: Vec2::ZERO,
                radius: cloud.radius,
                urgency: 0.8,
            });
        }
        let mut safe_lanes = [(0.0_f32, 0.0_f32); 128];
        let mut safe_lane_count = 0;
        for attack in world.boss_attacks() {
            let lane = (attack.lane.center_x, attack.lane.half_width);
            if lane.0.is_finite()
                && lane.1.is_finite()
                && lane.1 > 0.0
                && !safe_lanes[..safe_lane_count].iter().any(
                    |(center_x, half_width): &(f32, f32)| {
                        (*center_x - lane.0).abs() < 0.5 && (*half_width - lane.1).abs() < 0.5
                    },
                )
            {
                safe_lanes[safe_lane_count] = lane;
                safe_lane_count += 1;
                self.threats.push(Threat {
                    position: Vec2::new(lane.0, 0.0),
                    velocity: Vec2::ZERO,
                    radius: lane.1,
                    urgency: if attack.stage == BossAttackStage::Active {
                        -1.0
                    } else {
                        -0.6
                    },
                });
            }

            let urgency = if attack.stage == BossAttackStage::Telegraph {
                1.8
            } else {
                2.2
            };
            match attack.geometry() {
                BossAttackGeometry::Projectile {
                    position,
                    velocity,
                    radius,
                    ..
                } if attack.stage == BossAttackStage::Telegraph => {
                    self.threats.push(Threat {
                        position,
                        velocity,
                        radius,
                        urgency,
                    });
                }
                BossAttackGeometry::Laser {
                    start,
                    end,
                    half_width,
                    lane,
                } => append_corridor_threats(
                    &mut self.threats,
                    start,
                    end,
                    attack.velocity,
                    half_width,
                    lane.center_x,
                    lane.half_width,
                    urgency,
                ),
                BossAttackGeometry::HazardCircle { center, radius, .. }
                    if attack.stage == BossAttackStage::Telegraph
                        || attack.stage == BossAttackStage::Active =>
                {
                    self.threats.push(Threat {
                        position: center,
                        velocity: attack.velocity,
                        radius,
                        urgency,
                    });
                }
                BossAttackGeometry::HazardArc {
                    vertex,
                    axis,
                    reach,
                    half_angle_radians,
                    lane,
                } if attack.stage == BossAttackStage::Telegraph
                    || attack.stage == BossAttackStage::Active =>
                {
                    append_fan_threats(
                        &mut self.threats,
                        vertex,
                        axis,
                        reach,
                        half_angle_radians,
                        lane.center_x,
                        lane.half_width,
                        urgency,
                    );
                }
                BossAttackGeometry::BlackHolePull { center, reach, .. }
                    if attack.stage == BossAttackStage::Telegraph
                        || attack.stage == BossAttackStage::Active =>
                {
                    self.threats.push(Threat {
                        position: center,
                        velocity: attack.velocity,
                        radius: reach,
                        urgency,
                    });
                }
                BossAttackGeometry::SafeCorridor {
                    center,
                    half_extents,
                    ..
                } => self.threats.push(Threat {
                    position: Vec2::new(center.x, 0.0),
                    velocity: Vec2::ZERO,
                    radius: half_extents.x,
                    urgency: -1.0,
                }),
                _ => {}
            }
        }
        self.boost_lines
            .extend(
                world
                    .active_boost_line_fields()
                    .filter_map(|(event, expires_at)| {
                        let WeaponEvent::Field {
                            weapon: WeaponId::W07BoostLine,
                            owner,
                            kind: FieldKind::BoostLine,
                            start,
                            end,
                            radius,
                            ..
                        } = event
                        else {
                            return None;
                        };
                        Some(BoostLineObservation {
                            owner_id: u32::from(owner),
                            start,
                            end,
                            radius,
                            expires_at,
                        })
                    }),
            );
        self.tick = world.tick();
    }
}

/// A movement and targeting decision for one AI-controlled ship.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PilotDecision {
    pub movement: Vec2,
    pub target_id: Option<u32>,
    pub formation: Formation,
    pub danger: f32,
    pub rescue_target: Option<u32>,
}

/// Four-stage squad planner with bounded, deterministic work per ship.
#[derive(Clone, Debug)]
pub struct SquadCoordinator {
    pub command: SquadCommand,
    pub formation: Formation,
    pub minimum_ship_spacing: f32,
    /// Target specialist role per AI slot; omitted entries use `Generalist`.
    pub roles: Vec<TacticalRole>,
    pub active_boost_lines: RefCell<Vec<BoostLineObservation>>,
}

#[derive(Clone, Debug, Default)]
struct AuctionScratch {
    assignments: Vec<Option<usize>>,
    owners: Vec<Option<usize>>,
    prices: Vec<f32>,
    eligible_targets: Vec<usize>,
    target_values: Vec<TargetAuctionValue>,
    scores: Vec<f32>,
    offers: Vec<Option<(usize, f32)>>,
}

thread_local! {
    static AUCTION_SCRATCH: RefCell<AuctionScratch> = RefCell::new(AuctionScratch::default());
    static THREAT_GRID_SCRATCH: RefCell<ThreatGrid> = RefCell::new(ThreatGrid::default());
}

impl Default for SquadCoordinator {
    fn default() -> Self {
        Self {
            command: SquadCommand::FreeHunt,
            formation: Formation::Broadside,
            minimum_ship_spacing: 68.0,
            roles: Vec::new(),
            active_boost_lines: RefCell::new(Vec::new()),
        }
    }
}

impl SquadCoordinator {
    pub fn issue(&mut self, command: SquadCommand) {
        self.command = command;
        self.formation = command.formation();
    }

    /// Assigns distinct targets and safe movement vectors for AI ships.
    /// The human pilot remains part of spacing and escort calculations.
    pub fn plan(
        &self,
        perception: &BattlefieldPerception,
        personalities: &[AIPersonality],
    ) -> Vec<PilotDecision> {
        let mut decisions = Vec::with_capacity(MAX_SQUAD_SHIPS);
        self.plan_into(perception, personalities, &mut decisions);
        decisions
    }

    /// Plans into a caller-owned buffer to avoid per-tick decision allocations.
    pub fn plan_into(
        &self,
        perception: &BattlefieldPerception,
        personalities: &[AIPersonality],
        decisions: &mut Vec<PilotDecision>,
    ) {
        // Native CLI runs can capture a one-shot steady-state profile. WebAssembly
        // deliberately uses a no-op profiler because std::time::Instant is not
        // available on wasm32-unknown-unknown and timing must not affect gameplay.
        let mut profile = AiPlannerProfile::new(perception.tick);
        let mut ai_ship_indices = [0; MAX_SQUAD_SHIPS];
        let mut ai_ship_count = 0;
        for (ship_index, ship) in perception.ships.iter().enumerate() {
            if !ship.pilot {
                ai_ship_indices[ai_ship_count] = ship_index;
                ai_ship_count += 1;
            }
        }
        let pilot_position = perception
            .ships
            .iter()
            .find(|ship| ship.pilot)
            .map(|ship| ship.position)
            .unwrap_or(Vec2::new(ARENA_W * 0.5, ARENA_H * 0.82));
        let boost_lines_guard = self.refresh_boost_lines(perception);
        let boost_lines = boost_lines_guard.as_ref();
        profile.mark(ProfileMark::Setup);
        let rescue_assignments = assign_rescuers(perception, personalities);
        profile.mark(ProfileMark::Rescue);
        let mut target_assignments = [None; MAX_SQUAD_SHIPS];
        AUCTION_SCRATCH.with_borrow_mut(|scratch| {
            if let Some(break_target) = best_break_target(&perception.viruses) {
                scratch.assignments.clear();
                scratch
                    .assignments
                    .resize(ai_ship_count, Some(break_target));
            } else if self.command == SquadCommand::FocusFire {
                scratch.assignments.clear();
                scratch
                    .assignments
                    .resize(ai_ship_count, best_focus_target(&perception.viruses));
            } else {
                auction_targets(perception, personalities, &self.roles, scratch);
            }
            target_assignments[..ai_ship_count].copy_from_slice(&scratch.assignments);
        });
        profile.mark(ProfileMark::Targets);
        let formation = self.formation;
        let minimum_ship_spacing = self.minimum_ship_spacing;
        let squad_future_positions = squad_future_positions(&perception.ships);
        let ship_radius_bound = threat_grid_ship_radius_bound(&perception.ships);
        let ai_ship_indices = &ai_ship_indices[..ai_ship_count];
        let plan_slot = |threat_grid: &ThreatGrid, slot| {
            plan_ship_decision(
                slot,
                ai_ship_indices[slot],
                ai_ship_count,
                pilot_position,
                formation,
                minimum_ship_spacing,
                &perception.ships,
                &perception.viruses,
                &perception.threats,
                personalities,
                &target_assignments,
                &rescue_assignments,
                &squad_future_positions,
                threat_grid,
                boost_lines,
            )
        };
        let plan_decisions = |threat_grid: &ThreatGrid, decisions: &mut Vec<PilotDecision>| {
            decisions.clear();
            decisions.extend((0..ai_ship_count).map(|slot| plan_slot(threat_grid, slot)));

            enforce_predicted_squad_spacing(
                &perception.ships,
                ai_ship_indices,
                decisions,
                minimum_ship_spacing,
            );
        };
        profile.mark(ProfileMark::Prepare);
        THREAT_GRID_SCRATCH.with(|scratch| {
            if let Ok(mut threat_grid) = scratch.try_borrow_mut() {
                profile.mark(ProfileMark::Grid);
                threat_grid.rebuild(&perception.threats, ship_radius_bound);
                profile.mark(ProfileMark::GridDone);
                plan_decisions(&threat_grid, decisions);
                profile.report(threat_grid.nodes.len(), threat_grid.global.len());
            } else {
                // Nested Rayon callers can re-enter the planner on the same
                // worker. Give those uncommon calls a local grid while the
                // outer plan safely uses its thread-local scratch.
                let mut threat_grid = ThreatGrid::default();
                threat_grid.rebuild(&perception.threats, ship_radius_bound);
                plan_decisions(&threat_grid, decisions)
            }
        });
    }

    fn refresh_boost_lines(
        &self,
        perception: &BattlefieldPerception,
    ) -> std::cell::Ref<'_, [BoostLineObservation]> {
        let mut active = self.active_boost_lines.borrow_mut();
        active.retain(|line| line.expires_at > perception.tick);
        for observed in &perception.boost_lines {
            if !observed.start.is_finite()
                || !observed.end.is_finite()
                || !observed.radius.is_finite()
                || observed.radius < 0.0
                || observed.expires_at <= perception.tick
            {
                continue;
            }
            let already_tracked = active.iter().any(|line| {
                line.owner_id == observed.owner_id
                    && (line.start - observed.start).length_squared() < 4.0
                    && (line.end - observed.end).length_squared() < 4.0
            });
            if !already_tracked {
                active.push(*observed);
            }
        }
        drop(active);
        std::cell::Ref::map(self.active_boost_lines.borrow(), Vec::as_slice)
    }
}

#[allow(clippy::too_many_arguments)]
fn plan_ship_decision(
    slot: usize,
    ship_index: usize,
    ai_ship_count: usize,
    pilot_position: Vec2,
    formation: Formation,
    minimum_ship_spacing: f32,
    ships: &[ShipObservation],
    viruses: &[TargetObservation],
    threats: &[Threat],
    personalities: &[AIPersonality],
    target_assignments: &[Option<usize>; MAX_SQUAD_SHIPS],
    rescue_assignments: &[Option<u32>; MAX_SQUAD_SHIPS],
    squad_future_positions: &[[Vec2; 2]; MAX_SQUAD_SHIPS],
    threat_grid: &ThreatGrid,
    boost_lines: &[BoostLineObservation],
) -> PilotDecision {
    let ship = &ships[ship_index];
    let personality = personalities
        .get(slot)
        .copied()
        .unwrap_or_default()
        .sanitized();
    let target_index = target_assignments[slot];
    let target = target_index.and_then(|index| viruses.get(index));
    let mut movement = desired_position(
        slot,
        ai_ship_count,
        ship.position,
        formation,
        pilot_position,
    );
    let rescue_target = rescue_assignments[slot]
        .and_then(|target_id| ships.iter().find(|ally| ally.id == target_id));
    if let Some(ally) = rescue_target {
        movement = rescue_movement(ship.position, ally.position, threats);
    }
    let rescue_target_id = rescue_target.map(|ally| ally.id);
    if rescue_target.is_none() {
        if let Some(target) = target {
            let target_position = target_approach_position(target, personality.preferred_range);
            let aim = target_position - ship.position;
            if aim.length_squared() > personality.preferred_range * personality.preferred_range {
                movement += aim.normalized() * 0.45 * personality.aggression;
            }
        }
    }
    let target = if rescue_target.is_some() {
        None
    } else {
        target
    };
    let movement_goal = rescue_target.map(|ally| ally.position).or_else(|| {
        target.map(|enemy| target_approach_position(enemy, personality.preferred_range))
    });
    let goal_range = if rescue_target.is_some() {
        52.0
    } else {
        personality.preferred_range
    };
    let (mut movement, mut danger) = evaluate_movement(
        ship,
        movement,
        target,
        movement_goal,
        goal_range,
        rescue_target_id,
        ships,
        squad_future_positions,
        threats,
        threat_grid,
        boost_lines,
        minimum_ship_spacing,
    );
    movement = constrain_inward_spacing(
        movement,
        ship,
        ships,
        minimum_ship_spacing,
        rescue_target_id,
        &mut danger,
    )
    .clamp_length(1.0);
    PilotDecision {
        movement,
        target_id: if rescue_target.is_some() {
            None
        } else {
            target.map(|target| target.id)
        },
        formation,
        danger,
        rescue_target: rescue_target.map(|ally| ally.id),
    }
}

/// Runs three lightweight price-adjustment rounds, then completes any remaining
/// one-to-one matches using the best available ship-target pair.
fn auction_targets(
    perception: &BattlefieldPerception,
    personalities: &[AIPersonality],
    roles: &[TacticalRole],
    scratch: &mut AuctionScratch,
) {
    let ai_ship_count = perception.ships.iter().filter(|ship| !ship.pilot).count();
    let target_count = perception.viruses.len();
    let AuctionScratch {
        assignments,
        owners,
        prices,
        eligible_targets,
        target_values,
        scores,
        offers,
    } = scratch;
    assignments.clear();
    assignments.resize(ai_ship_count, None);
    if target_count == 0 {
        return;
    }
    eligible_targets.clear();
    eligible_targets.extend(
        perception
            .viruses
            .iter()
            .enumerate()
            .filter_map(|(index, target)| (!target.phased).then_some(index)),
    );
    if eligible_targets.is_empty() {
        return;
    }

    owners.clear();
    owners.resize(target_count, None);
    prices.clear();
    prices.resize(target_count, 0.0_f32);
    target_values.resize(target_count, TargetAuctionValue::default());
    for &target_index in eligible_targets.iter() {
        let target = perception.viruses[target_index];
        target_values[target_index] = TargetAuctionValue {
            species_bonus: species_priority(target.kind),
            health_penalty: target.hit_points.max(0.0) as f32 * 0.001,
            compatible_weapon_mask: reaction_compatible_weapon_mask(target.active_elements),
            weapon_synergy_flags: u8::from(target.rank_priority >= 3.0)
                | (u8::from(target.rank_priority <= 1.0) << 1)
                | (u8::from(matches!(
                    target.kind,
                    VirusId::Healer | VirusId::Summoner | VirusId::Devourer
                )) << 2)
                | (u8::from(matches!(
                    target.kind,
                    VirusId::Fast | VirusId::Charger | VirusId::Reflector
                )) << 3),
        };
    }
    // The auction revisits the same ship-target pairs across all bid rounds,
    // the completion pass, and its final fallback. Scores depend only on the
    // immutable perception snapshot, so calculate them once and keep the exact
    // same f32 values for each later comparison.
    scores.resize(ai_ship_count * target_count, 0.0);
    for (ship_slot, ship) in perception
        .ships
        .iter()
        .filter(|ship| !ship.pilot)
        .enumerate()
    {
        let personality = personalities
            .get(ship_slot)
            .copied()
            .unwrap_or_default()
            .sanitized();
        let role = roles.get(ship_slot).copied().unwrap_or_default();
        let synergy_weapons = ship.weapons.map(|weapon| {
            weapon.map(|weapon| {
                let spec = weapon_spec(weapon);
                WeaponSynergyWeapon {
                    role: spec.role,
                    element_mask: spec.element_mask,
                }
            })
        });
        let synergy_profile = WeaponSynergyProfile::for_weapons(synergy_weapons);
        for &target_index in eligible_targets.iter() {
            scores[ship_slot * target_count + target_index] = assignment_score(
                perception.viruses[target_index],
                target_values[target_index],
                ship.position,
                personality,
                role,
                &synergy_profile,
            );
        }
    }

    // Reuse the offer table across rounds instead of allocating a target-sized
    // buffer on every iteration.
    offers.clear();
    offers.resize(target_count, None::<(usize, f32)>);
    let mut offered_target_indices = [0_usize; MAX_SQUAD_SHIPS];
    for _round in 0..3 {
        let mut offered_target_count = 0;
        for (ship_slot, _) in perception
            .ships
            .iter()
            .filter(|ship| !ship.pilot)
            .enumerate()
        {
            if assignments[ship_slot].is_some() {
                continue;
            }
            let mut best: Option<(usize, f32)> = None;
            let mut second_score = f32::NEG_INFINITY;
            for &target_index in eligible_targets.iter() {
                let score = scores[ship_slot * target_count + target_index] - prices[target_index];
                if best.is_none_or(|(_, best_score)| score.total_cmp(&best_score).is_gt()) {
                    if let Some((_, previous_best)) = best {
                        second_score = previous_best;
                    }
                    best = Some((target_index, score));
                } else if score.total_cmp(&second_score).is_gt() {
                    second_score = score;
                }
            }
            let Some((target_index, best_score)) = best else {
                continue;
            };
            let margin = if second_score.is_finite() {
                (best_score - second_score).max(0.01)
            } else {
                best_score.abs().max(1.0) * 0.01
            };
            let offer = prices[target_index] + margin;
            let existing_offer = offers[target_index];
            if existing_offer.is_none() {
                offered_target_indices[offered_target_count] = target_index;
                offered_target_count += 1;
            }
            if existing_offer.is_none_or(|(_, previous)| offer.total_cmp(&previous).is_gt()) {
                offers[target_index] = Some((ship_slot, offer));
            }
        }
        offered_target_indices[..offered_target_count].sort_unstable();
        for &target_index in &offered_target_indices[..offered_target_count] {
            let offer = offers[target_index].take();
            let Some((ship_slot, price)) = offer else {
                continue;
            };
            if price <= prices[target_index] {
                continue;
            }
            if let Some(previous_owner) = owners[target_index].replace(ship_slot) {
                assignments[previous_owner] = None;
            }
            assignments[ship_slot] = Some(target_index);
            prices[target_index] = price;
        }
    }

    complete_unassigned_targets(
        assignments,
        owners,
        prices,
        scores,
        target_count,
        eligible_targets,
    );

    for (ship_slot, assignment) in assignments.iter_mut().enumerate() {
        if assignment.is_some() {
            continue;
        }
        *assignment = eligible_targets
            .iter()
            .copied()
            .max_by(|left_index, right_index| {
                scores[ship_slot * target_count + *left_index]
                    .total_cmp(&scores[ship_slot * target_count + *right_index])
            });
    }
}

/// Completes unique assignments after the price-adjustment rounds. Each
/// unmatched ship's best available target changes only when that target is
/// claimed, so cache those winners and rescan only the rows invalidated by an
/// assignment.
fn complete_unassigned_targets(
    assignments: &mut [Option<usize>],
    owners: &mut [Option<usize>],
    prices: &mut [f32],
    scores: &[f32],
    target_count: usize,
    eligible_targets: &[usize],
) {
    if assignments.iter().all(Option::is_some) {
        return;
    }

    let ship_count = assignments.len();
    let mut best_targets = [None; MAX_SQUAD_SHIPS];
    for (ship_slot, best_target) in best_targets.iter_mut().enumerate().take(ship_count) {
        if assignments[ship_slot].is_some() {
            continue;
        }
        *best_target = best_unowned_target(
            ship_slot,
            scores,
            prices,
            owners,
            target_count,
            eligible_targets,
        );
    }

    let mut unassigned_ship_count = assignments
        .iter()
        .filter(|assignment| assignment.is_none())
        .count();
    let mut unowned_target_count = eligible_targets
        .iter()
        .filter(|&&target_index| owners[target_index].is_none())
        .count();
    while unassigned_ship_count > 0 && unowned_target_count > 0 {
        let mut best_pair = None::<(usize, usize, f32)>;
        for ship_slot in 0..ship_count {
            if assignments[ship_slot].is_some() {
                continue;
            }
            let Some((target_index, score)) = best_targets[ship_slot] else {
                continue;
            };
            if best_pair.is_none_or(|(_, _, best_score)| score.total_cmp(&best_score).is_gt()) {
                best_pair = Some((ship_slot, target_index, score));
            }
        }
        let Some((ship_slot, target_index, score)) = best_pair else {
            break;
        };
        owners[target_index] = Some(ship_slot);
        assignments[ship_slot] = Some(target_index);
        prices[target_index] = score.max(0.0);
        unassigned_ship_count -= 1;
        unowned_target_count -= 1;

        for (other_ship, best_target) in best_targets.iter_mut().enumerate().take(ship_count) {
            if assignments[other_ship].is_none()
                && best_target.is_some_and(|(best_index, _)| best_index == target_index)
            {
                *best_target = best_unowned_target(
                    other_ship,
                    scores,
                    prices,
                    owners,
                    target_count,
                    eligible_targets,
                );
            }
        }
    }
}

/// Returns the highest-scoring unowned target for one ship. Strict comparison
/// preserves the previous ascending-index tie break.
fn best_unowned_target(
    ship_slot: usize,
    scores: &[f32],
    prices: &[f32],
    owners: &[Option<usize>],
    target_count: usize,
    eligible_targets: &[usize],
) -> Option<(usize, f32)> {
    let mut best = None::<(usize, f32)>;
    for &target_index in eligible_targets {
        if owners[target_index].is_some() {
            continue;
        }
        let score = scores[ship_slot * target_count + target_index] - prices[target_index];
        if best.is_none_or(|(_, best_score)| score.total_cmp(&best_score).is_gt()) {
            best = Some((target_index, score));
        }
    }
    best
}

fn best_focus_target(targets: &[TargetObservation]) -> Option<usize> {
    targets
        .iter()
        .enumerate()
        .filter(|(_, target)| !target.phased)
        .max_by(|(_, left), (_, right)| target_score(left).total_cmp(&target_score(right)))
        .map(|(index, _)| index)
}

fn best_break_target(targets: &[TargetObservation]) -> Option<usize> {
    targets
        .iter()
        .enumerate()
        .filter(|(_, target)| target.break_ticks > 0 && !target.phased)
        .max_by(|(_, left), (_, right)| target_score(left).total_cmp(&target_score(right)))
        .map(|(index, _)| index)
}

fn target_approach_position(target: &TargetObservation, preferred_range: f32) -> Vec2 {
    target.shield_axis.map_or(target.position, |axis| {
        target.position + axis * (target.radius + preferred_range)
    })
}

#[allow(clippy::too_many_arguments)]
fn evaluate_movement(
    ship: &ShipObservation,
    preferred: Vec2,
    target: Option<&TargetObservation>,
    movement_goal: Option<Vec2>,
    goal_range: f32,
    rescue_target_id: Option<u32>,
    squad: &[ShipObservation],
    squad_future_positions: &[[Vec2; 2]; MAX_SQUAD_SHIPS],
    threats: &[Threat],
    threat_grid: &ThreatGrid,
    boost_lines: &[BoostLineObservation],
    minimum_spacing: f32,
) -> (Vec2, f32) {
    let preferred = preferred.normalized();
    let threat_scoring = ThreatScoringProfile::for_ship(ship, threat_grid);
    let prediction_margin = ship.radius.max(0.0);
    let moving_effective_seconds =
        MOVEMENT_HORIZONS.map(|horizon| movement_effective_seconds(ship, horizon, true));
    let stationary_effective_seconds =
        MOVEMENT_HORIZONS.map(|horizon| movement_effective_seconds(ship, horizon, false));
    // The 23 non-stationary candidates form a fixed radial pattern. Rotate a
    // precomputed unit direction by the preferred vector instead of evaluating
    // sin/cos for every candidate on every ship's per-tick plan.
    let rotation = if preferred == Vec2::ZERO {
        Vec2::new(1.0, 0.0)
    } else {
        preferred
    };
    let mut candidates = [MovementCandidate::default(); PILOT_MOVEMENT_CANDIDATES];
    for (candidate_index, candidate) in candidates.iter_mut().enumerate() {
        let movement = if candidate_index == 0 {
            Vec2::ZERO
        } else {
            let (cos, sin) = PILOT_MOVEMENT_DIRECTIONS[candidate_index - 1];
            Vec2::new(
                rotation.x * cos - rotation.y * sin,
                rotation.x * sin + rotation.y * cos,
            )
        };
        let base_score = movement_preference_score(preferred, movement);
        let effective_seconds = if movement.length_squared() > 0.0 {
            &moving_effective_seconds
        } else {
            &stationary_effective_seconds
        };
        let predicted_positions = std::array::from_fn(|horizon_index| {
            predicted_ship_position_with_effective_seconds(
                ship,
                movement,
                effective_seconds[horizon_index],
                PILOT_MOVEMENT_SPEED,
                prediction_margin,
            )
        });
        let (baseline_score, baseline_danger) = movement_non_threat_score(
            ship,
            base_score,
            &predicted_positions,
            target,
            movement_goal,
            goal_range,
            rescue_target_id,
            squad,
            boost_lines,
            squad_future_positions,
            minimum_spacing,
        );
        *candidate = MovementCandidate {
            index: candidate_index,
            movement,
            predicted_positions,
            baseline_score,
            baseline_danger,
            // Threat penalties are non-negative, so the complete no-threat
            // score is a tighter admissible bound for the safety search.
            score_floor: baseline_score - 0.001,
        };
    }
    candidates.sort_unstable_by(|left, right| {
        left.score_floor
            .total_cmp(&right.score_floor)
            .then_with(|| left.index.cmp(&right.index))
    });

    let first = candidates[0];
    let baseline_candidate = first.index;
    let (first_penalty, first_danger, _) = movement_threat_penalty_at_positions(
        &first.predicted_positions,
        threats,
        threat_grid,
        threat_scoring,
        f32::INFINITY,
    );
    let mut best_score = first.baseline_score + first_penalty;
    let mut best_movement = first.movement;
    let mut best_danger = first.baseline_danger.max(first_danger);
    let mut best_candidate_index = baseline_candidate;
    // Threat costs are non-negative. If the best no-threat route is safe,
    // no other candidate can improve on its already minimal baseline.
    if first_penalty == 0.0 {
        return (best_movement, best_danger);
    }

    for candidate in candidates.into_iter().skip(1) {
        if candidate.index == baseline_candidate {
            continue;
        }
        let lower_bound_order = candidate.score_floor.total_cmp(&best_score);
        if lower_bound_order.is_gt() {
            break;
        }
        if lower_bound_order.is_eq() && candidate.index > best_candidate_index {
            continue;
        }
        let baseline = candidate.baseline_score;
        if baseline.total_cmp(&best_score).is_gt() {
            continue;
        }
        let (threat_penalty, danger, exceeded_budget) = movement_threat_penalty_at_positions(
            &candidate.predicted_positions,
            threats,
            threat_grid,
            threat_scoring,
            (best_score - baseline).max(0.0),
        );
        if exceeded_budget {
            continue;
        }
        let score = baseline + threat_penalty;
        let score_order = score.total_cmp(&best_score);
        if score_order.is_lt() || score_order.is_eq() && candidate.index < best_candidate_index {
            best_candidate_index = candidate.index;
            best_movement = candidate.movement;
            best_score = score;
            best_danger = candidate.baseline_danger.max(danger);
        }
    }
    (best_movement, best_danger)
}

#[derive(Clone, Copy, Debug, Default)]
struct MovementCandidate {
    index: usize,
    movement: Vec2,
    predicted_positions: [Vec2; MOVEMENT_HORIZONS.len()],
    baseline_score: f32,
    baseline_danger: f32,
    score_floor: f32,
}

fn movement_preference_score(preferred: Vec2, movement: Vec2) -> f32 {
    if preferred == Vec2::ZERO {
        movement.length() * 0.65
    } else if movement == Vec2::ZERO {
        0.85
    } else {
        (1.0 - movement.dot(preferred)).max(0.0) * 1.4
    }
}

#[allow(clippy::too_many_arguments)]
fn movement_non_threat_score(
    ship: &ShipObservation,
    base_score: f32,
    candidate_positions: &[Vec2; MOVEMENT_HORIZONS.len()],
    target: Option<&TargetObservation>,
    movement_goal: Option<Vec2>,
    goal_range: f32,
    rescue_target_id: Option<u32>,
    squad: &[ShipObservation],
    boost_lines: &[BoostLineObservation],
    squad_future_positions: &[[Vec2; 2]; MAX_SQUAD_SHIPS],
    minimum_spacing: f32,
) -> (f32, f32) {
    let minimum_spacing_squared = minimum_spacing * minimum_spacing;
    let mut score = base_score;
    let mut danger = 0.0_f32;
    let safe_radius_offset = effective_ship_radius(ship);

    for (ally_index, ally) in squad
        .iter()
        .enumerate()
        .filter(|(_, ally)| ally.id != ship.id && Some(ally.id) != rescue_target_id)
    {
        for (horizon_index, candidate_horizon_index) in [(0, 2), (1, 3)] {
            let candidate_position = candidate_positions[candidate_horizon_index];
            let ally_future = if ally_index < MAX_SQUAD_SHIPS {
                squad_future_positions[ally_index]
            } else {
                [
                    ally.position + ally.velocity * 0.35,
                    ally.position + ally.velocity * 0.60,
                ]
            };
            let ally_position = ally_future[horizon_index];
            let distance_squared = (candidate_position - ally_position).length_squared();
            // Most candidate/ally pairs are outside the spacing radius. Avoid
            // a square root for those while retaining the original distance
            // comparison for values near the boundary, where f32 rounding can
            // otherwise change a decision.
            if minimum_spacing > 0.0 && distance_squared < minimum_spacing_squared {
                let distance = distance_squared.sqrt();
                if distance < minimum_spacing {
                    let overlap = (1.0 - distance / minimum_spacing).clamp(0.0, 1.0);
                    score += 14.0 + overlap * overlap * 28.0;
                    danger = danger.max(overlap);
                }
            }
        }
    }

    let future_position = candidate_positions[3];
    let boundary_margin = safe_radius_offset;
    let left_penetration = (boundary_margin - future_position.x).max(0.0);
    let right_penetration = (future_position.x - (ARENA_W - boundary_margin)).max(0.0);
    let top_penetration = (boundary_margin - future_position.y).max(0.0);
    let bottom_penetration = (future_position.y - (ARENA_H - boundary_margin)).max(0.0);
    score += (left_penetration + right_penetration + top_penetration + bottom_penetration) * 0.4;

    if let Some(goal) = movement_goal {
        let future_goal = if target.is_some() {
            goal + target.map_or(Vec2::ZERO, |target| target.velocity * 0.60)
        } else {
            goal
        };
        let range_error = (future_position - future_goal).length_squared().sqrt() - goal_range;
        score += if range_error > 0.0 {
            range_error * 0.004
        } else {
            range_error.abs() * 0.002
        };
    }
    if let Some(target) = target {
        let future_target = target.position + target.velocity * 0.60;
        if ship.weapons.iter().any(Option::is_some)
            && boost_lines.iter().any(|line| {
                segments_within_distance(
                    future_position,
                    future_target,
                    line.start,
                    line.end,
                    line.radius + 3.0,
                )
            })
        {
            score -= 2.5;
        }
    }

    (score, danger)
}

#[cfg(test)]
fn movement_threat_penalty(
    ship: &ShipObservation,
    movement: Vec2,
    threats: &[Threat],
    threat_grid: &ThreatGrid,
    maximum_penalty: f32,
) -> (f32, f32, bool) {
    let candidate_positions =
        MOVEMENT_HORIZONS.map(|horizon| predicted_ship_position(ship, movement, horizon));
    movement_threat_penalty_at_positions(
        &candidate_positions,
        threats,
        threat_grid,
        ThreatScoringProfile::for_ship(ship, threat_grid),
        maximum_penalty,
    )
}

fn movement_threat_penalty_at_positions(
    candidate_positions: &[Vec2; MOVEMENT_HORIZONS.len()],
    threats: &[Threat],
    threat_grid: &ThreatGrid,
    scoring: ThreatScoringProfile,
    maximum_penalty: f32,
) -> (f32, f32, bool) {
    let mut score = 0.0_f32;
    let mut danger = 0.0_f32;
    let mut exceeded_budget = false;
    for horizon_index in 0..MOVEMENT_HORIZONS.len() {
        let invincibility_multiplier = scoring.invincibility_multipliers[horizon_index];
        if exceeded_budget {
            break;
        }
        let candidate_position = candidate_positions[horizon_index];
        threat_grid.visit_nearby_indexed(
            horizon_index,
            candidate_position,
            (scoring.safe_radius_offset - threat_grid.ship_radius_bound).max(0.0),
            threats,
            |threat_index| {
                let projection = &threat_grid.projections[threat_index];
                if projection.urgency < 0.0 {
                    let pull = projection.urgency.abs().min(1.5);
                    let outside = (candidate_position.x - projection.positions[0].x).abs()
                        - projection.radius;
                    if outside > 0.0 {
                        score += (outside / 120.0).min(1.5) * pull * 0.9;
                    }
                    if score > maximum_penalty {
                        exceeded_budget = true;
                        return false;
                    }
                    return true;
                }
                let (safe_radius, safe_radius_squared, soft_radius, soft_radius_squared) =
                    if scoring.uses_cached_radii {
                        (
                            projection.safe_radius,
                            projection.safe_radius_squared,
                            projection.soft_radius,
                            projection.soft_radius_squared,
                        )
                    } else {
                        let safe_radius =
                            projection.nonnegative_radius + scoring.safe_radius_offset;
                        let soft_radius = safe_radius + 28.0;
                        (
                            safe_radius,
                            safe_radius * safe_radius,
                            soft_radius,
                            soft_radius * soft_radius,
                        )
                    };
                let threat_position = projection.positions[horizon_index];
                let delta_x = (candidate_position.x - threat_position.x).abs();
                let delta_y = (candidate_position.y - threat_position.y).abs();
                if delta_x > soft_radius || delta_y > soft_radius {
                    return true;
                }
                let distance_squared = delta_x * delta_x + delta_y * delta_y;
                if distance_squared < safe_radius_squared {
                    let risk = (1.0 - distance_squared.sqrt() / safe_radius).clamp(0.0, 1.0)
                        * projection.positive_urgency
                        * scoring.critical_health_multiplier
                        * invincibility_multiplier;
                    danger = danger.max(risk);
                    score += risk * 12.0;
                } else if distance_squared < soft_radius_squared {
                    score += projection.positive_urgency
                        * (1.0 - distance_squared.sqrt() / soft_radius)
                        * 1.5
                        * invincibility_multiplier;
                }
                if score > maximum_penalty {
                    exceeded_budget = true;
                    return false;
                }
                true
            },
        );
    }
    (score, danger, exceeded_budget)
}

#[cfg(test)]
fn predicted_ship_position(ship: &ShipObservation, movement: Vec2, horizon: f32) -> Vec2 {
    predicted_ship_position_at_speed(ship, movement, horizon, PILOT_MOVEMENT_SPEED)
}

fn squad_future_positions(squad: &[ShipObservation]) -> [[Vec2; 2]; MAX_SQUAD_SHIPS] {
    let mut future_positions = [[Vec2::ZERO; 2]; MAX_SQUAD_SHIPS];
    for (index, ally) in squad.iter().take(MAX_SQUAD_SHIPS).enumerate() {
        future_positions[index] = [
            ally.position + ally.velocity * 0.35,
            ally.position + ally.velocity * 0.60,
        ];
    }
    future_positions
}

fn predicted_ship_position_at_speed(
    ship: &ShipObservation,
    movement: Vec2,
    horizon: f32,
    speed: f32,
) -> Vec2 {
    let margin = ship.radius.max(0.0);
    let effective_seconds =
        movement_effective_seconds(ship, horizon, movement.length_squared() > 0.0);
    predicted_ship_position_with_effective_seconds(ship, movement, effective_seconds, speed, margin)
}

fn movement_effective_seconds(ship: &ShipObservation, horizon: f32, moving: bool) -> f32 {
    let future_ticks = horizon.max(0.0) * 60.0;
    let frozen_movement_ticks = if moving {
        f32::from(ship.frozen_ticks.saturating_add(5) / 6)
    } else {
        f32::from(ship.frozen_ticks)
    };
    let after_freeze = (future_ticks - frozen_movement_ticks).max(0.0);
    let slowed_ticks = after_freeze.min(f32::from(ship.slow_ticks));
    (after_freeze - slowed_ticks + slowed_ticks * 0.55) / 60.0
}

fn predicted_ship_position_with_effective_seconds(
    ship: &ShipObservation,
    movement: Vec2,
    effective_seconds: f32,
    speed: f32,
    margin: f32,
) -> Vec2 {
    Vec2::new(
        (ship.position.x + movement.x * speed * effective_seconds).clamp(margin, ARENA_W - margin),
        (ship.position.y + movement.y * speed * effective_seconds).clamp(margin, ARENA_H - margin),
    )
}

fn segments_within_distance(
    a_start: Vec2,
    a_end: Vec2,
    b_start: Vec2,
    b_end: Vec2,
    radius: f32,
) -> bool {
    if segments_intersect(a_start, a_end, b_start, b_end) {
        return true;
    }
    distance_from_segment(a_start, b_start, b_end) <= radius
        || distance_from_segment(a_end, b_start, b_end) <= radius
        || distance_from_segment(b_start, a_start, a_end) <= radius
        || distance_from_segment(b_end, a_start, a_end) <= radius
}

fn segments_intersect(a_start: Vec2, a_end: Vec2, b_start: Vec2, b_end: Vec2) -> bool {
    let cross = |left: Vec2, right: Vec2| left.x * right.y - left.y * right.x;
    let first = a_end - a_start;
    let second = b_end - b_start;
    let denominator = cross(first, second);
    if denominator.abs() <= 0.0001 {
        return false;
    }
    let offset = b_start - a_start;
    let along_first = cross(offset, second) / denominator;
    let along_second = cross(offset, first) / denominator;
    (0.0..=1.0).contains(&along_first) && (0.0..=1.0).contains(&along_second)
}

/// Assigns one living AI rescuer to each downed ally. Rescue devotion, travel
/// distance, survivability, control loadouts, and predicted route risk all
/// contribute to the assignment.
fn assign_rescuers(
    perception: &BattlefieldPerception,
    personalities: &[AIPersonality],
) -> [Option<u32>; MAX_SQUAD_SHIPS] {
    let mut assignments = [None; MAX_SQUAD_SHIPS];
    let mut assigned = [false; MAX_SQUAD_SHIPS];
    if !perception.ships.iter().any(|ship| ship.lives == 0) {
        return assignments;
    }
    for downed in perception.ships.iter().filter(|ship| ship.lives == 0) {
        let mut best: Option<(usize, f32)> = None;
        for (slot, ship) in perception
            .ships
            .iter()
            .filter(|ship| !ship.pilot)
            .enumerate()
        {
            if ship.lives == 0 || assigned[slot] {
                continue;
            }
            let personality = personalities
                .get(slot)
                .copied()
                .unwrap_or_default()
                .sanitized();
            let score = rescue_assignment_score(ship, downed, personality, &perception.threats);
            if best.is_none_or(|(_, best_score)| score.total_cmp(&best_score).is_lt()) {
                best = Some((slot, score));
            }
        }
        if let Some((slot, _)) = best {
            assignments[slot] = Some(downed.id);
            assigned[slot] = true;
        }
    }
    assignments
}

fn rescue_assignment_score(
    rescuer: &ShipObservation,
    downed: &ShipObservation,
    personality: AIPersonality,
    threats: &[Threat],
) -> f32 {
    let route_cost = rescue_hazard_cost(rescuer.position, downed.position, threats);
    let hit_point_fraction = if rescuer.max_hit_points > 0.0 {
        (rescuer.hit_points / rescuer.max_hit_points).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let shield_fraction = if rescuer.max_shield > 0.0 {
        (rescuer.shield / rescuer.max_shield).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let has_ready_rescue_weapon = rescuer.weapons.iter().enumerate().any(|(slot, weapon)| {
        *weapon == Some(WeaponId::W15HolyWard) && rescuer.weapon_cooldowns[slot] == 0
    });
    let has_ready_control_weapon = rescuer.weapons.iter().enumerate().any(|(slot, weapon)| {
        matches!(
            *weapon,
            Some(WeaponId::W10TimeField | WeaponId::W14BlackHole)
        ) && rescuer.weapon_cooldowns[slot] == 0
    });
    let critical_rescuer_penalty = if rescuer.lives == 1 && rescuer.shield <= 0.0 {
        48.0
    } else {
        0.0
    };
    let overdrive_readiness = if rescuer.overdrive_charge >= 0.8 {
        12.0
    } else {
        0.0
    };
    (downed.position - rescuer.position).length() - personality.rescue_devotion.max(0.05) * 45.0
        + route_cost.min(8_000.0) * 0.012
        + critical_rescuer_penalty
        - hit_point_fraction * 12.0
        - shield_fraction * 22.0
        - if has_ready_rescue_weapon { 42.0 } else { 0.0 }
        - if has_ready_control_weapon { 18.0 } else { 0.0 }
        - overdrive_readiness
}

/// Prevents an AI ship from steering inward through a nearby squadmate.
/// A one-tick lookahead is needed because plans are applied simultaneously and
/// two ships can otherwise cross the spacing boundary before the next plan.
fn constrain_inward_spacing(
    mut movement: Vec2,
    ship: &ShipObservation,
    squad: &[ShipObservation],
    minimum_spacing: f32,
    rescue_target_id: Option<u32>,
    danger: &mut f32,
) -> Vec2 {
    let guard_distance = minimum_spacing + SPACING_LOOKAHEAD;
    for other in squad
        .iter()
        .filter(|other| other.id != ship.id && Some(other.id) != rescue_target_id)
    {
        let offset = ship.position - other.position;
        let distance_squared = offset.length_squared();
        if distance_squared >= guard_distance * guard_distance {
            continue;
        }
        let separation = if distance_squared > 0.001 {
            offset / distance_squared.sqrt()
        } else if ship.id < other.id {
            Vec2::new(-1.0, 0.0)
        } else {
            Vec2::new(1.0, 0.0)
        };
        let inward_speed = movement.dot(separation);
        if inward_speed < 0.0 {
            movement -= separation * inward_speed;
        }
        if distance_squared < minimum_spacing * minimum_spacing {
            let amount = (1.0 - distance_squared / (minimum_spacing * minimum_spacing)).max(0.0);
            *danger = danger.max(amount);
            let distance = distance_squared.sqrt();
            let escape_speed = ((minimum_spacing - distance) / minimum_spacing).clamp(0.35, 1.0);
            let outward_speed = movement.dot(separation);
            if outward_speed < escape_speed {
                movement += separation * (escape_speed - outward_speed);
            }
        }
    }
    movement
}

/// Resolves conflicts between independently selected ship movements before
/// applying them together. Each correction is symmetric, deterministic, and
/// reserves enough distance for the core's maximum 2x movement-speed bonus.
fn enforce_predicted_squad_spacing(
    squad: &[ShipObservation],
    ai_ship_indices: &[usize],
    decisions: &mut [PilotDecision],
    minimum_spacing: f32,
) {
    if ai_ship_indices.len() != decisions.len() || minimum_spacing <= 0.0 {
        return;
    }

    const CORRECTION_PASSES: usize = 12;
    const NUMERICAL_CLEARANCE: f32 = 1.5;
    let movement_per_tick = MAX_SQUAD_MOVEMENT_SPEED * DT;
    let mut predicted_positions = [Vec2::ZERO; MAX_SQUAD_SHIPS];
    for (decision_index, &ship_index) in ai_ship_indices.iter().enumerate() {
        predicted_positions[decision_index] = predicted_ship_position_at_speed(
            &squad[ship_index],
            decisions[decision_index].movement,
            DT,
            MAX_SQUAD_MOVEMENT_SPEED,
        );
    }

    for _ in 0..CORRECTION_PASSES {
        let mut corrected_pair = false;
        for left_index in 0..ai_ship_indices.len() {
            let left_ship = &squad[ai_ship_indices[left_index]];
            for right_index in left_index + 1..ai_ship_indices.len() {
                let right_ship = &squad[ai_ship_indices[right_index]];
                let left_position = predicted_positions[left_index];
                let right_position = predicted_positions[right_index];
                let offset = left_position - right_position;
                let distance_squared = offset.length_squared();
                if distance_squared >= minimum_spacing * minimum_spacing {
                    continue;
                }

                let distance = distance_squared.sqrt();
                let separation = if distance > 0.001 {
                    offset / distance
                } else if left_ship.id < right_ship.id {
                    Vec2::new(-1.0, 0.0)
                } else {
                    Vec2::new(1.0, 0.0)
                };
                let correction =
                    (minimum_spacing - distance + NUMERICAL_CLEARANCE) / movement_per_tick * 0.5;
                decisions[left_index].movement =
                    (decisions[left_index].movement + separation * correction).clamp_length(1.0);
                decisions[right_index].movement =
                    (decisions[right_index].movement - separation * correction).clamp_length(1.0);
                predicted_positions[left_index] = predicted_ship_position_at_speed(
                    left_ship,
                    decisions[left_index].movement,
                    DT,
                    MAX_SQUAD_MOVEMENT_SPEED,
                );
                predicted_positions[right_index] = predicted_ship_position_at_speed(
                    right_ship,
                    decisions[right_index].movement,
                    DT,
                    MAX_SQUAD_MOVEMENT_SPEED,
                );
                corrected_pair = true;
            }
        }
        if !corrected_pair {
            break;
        }
    }
}

/// Picks a direct or one-waypoint route to a downed ally. Hazard intersections
/// carry a substantial path cost, while nearby hazards add a smaller clearance
/// cost so the selected route leaves room for steering corrections.
fn rescue_movement(start: Vec2, target: Vec2, threats: &[Threat]) -> Vec2 {
    let direct = target - start;
    if direct.length_squared() <= 52.0 * 52.0 {
        return Vec2::ZERO;
    }

    let mut next_waypoint = target;
    let mut best_score = direct.length() + rescue_hazard_cost(start, target, threats);
    let mut blocking_threat = None;
    let mut greatest_direct_risk = 0.0_f32;

    for threat in threats.iter().copied().filter(|threat| {
        threat.position.is_finite()
            && threat.velocity.is_finite()
            && threat.radius.is_finite()
            && threat.urgency.is_finite()
            && threat.urgency > 0.0
    }) {
        let risk = rescue_hazard_cost(start, target, std::slice::from_ref(&threat));
        if risk > greatest_direct_risk {
            greatest_direct_risk = risk;
            blocking_threat = Some(threat);
        }
    }

    if let Some(threat) = blocking_threat {
        const WAYPOINT_DIRECTIONS: usize = 16;
        let center = threat.position + threat.velocity * 0.35;
        let clearance = threat.radius.max(0.0) + 34.0;
        for direction in 0..WAYPOINT_DIRECTIONS {
            let angle = core::f32::consts::TAU * direction as f32 / WAYPOINT_DIRECTIONS as f32;
            let waypoint = center + Vec2::new(angle.cos(), angle.sin()) * clearance;
            let score = (waypoint - start).length()
                + (target - waypoint).length()
                + rescue_hazard_cost(start, waypoint, threats)
                + rescue_hazard_cost(waypoint, target, threats);
            if score < best_score {
                best_score = score;
                next_waypoint = waypoint;
            }
        }
    }

    (next_waypoint - start).normalized()
}

fn rescue_hazard_cost(start: Vec2, end: Vec2, threats: &[Threat]) -> f32 {
    const PREDICTION_HORIZONS: [f32; 4] = [0.0, 0.15, 0.35, 0.60];
    let mut cost = 0.0_f32;
    for threat in threats {
        if threat.urgency <= 0.0
            || !threat.urgency.is_finite()
            || !threat.position.is_finite()
            || !threat.velocity.is_finite()
            || !threat.radius.is_finite()
        {
            continue;
        }
        let safe_radius = threat.radius.max(0.0) + 18.0;
        let soft_radius = safe_radius + 30.0;
        let urgency = threat.urgency.clamp(0.1, 8.0);
        for horizon in PREDICTION_HORIZONS {
            let center = threat.position + threat.velocity * horizon;
            let distance = distance_from_segment(center, start, end);
            if distance < safe_radius {
                let overlap = (1.0 - distance / safe_radius).clamp(0.0, 1.0);
                cost += urgency * (1_000.0 + overlap * 1_000.0);
            } else if distance < soft_radius {
                cost += urgency * 8.0 * (1.0 - (distance - safe_radius) / 30.0);
            }
        }
    }
    cost
}

fn distance_from_segment(point: Vec2, start: Vec2, end: Vec2) -> f32 {
    let segment = end - start;
    let length_squared = segment.length_squared();
    if length_squared <= 0.0001 {
        return point.distance(start);
    }
    let progress = ((point - start).dot(segment) / length_squared).clamp(0.0, 1.0);
    point.distance(start + segment * progress)
}

/// Chooses the most useful live Boss component. A declared elemental weakness
/// wins over a modest health advantage; otherwise the lowest remaining health
/// fraction focuses squad fire to finish the component promptly.
fn boss_part_target_position(
    fallback: Vec2,
    parts: impl Iterator<Item = (Vec2, f32, f32, bool)>,
) -> Option<Vec2> {
    parts
        .filter(|(_, hit_points, max_hit_points, _)| {
            hit_points.is_finite()
                && max_hit_points.is_finite()
                && *hit_points > 0.0
                && *max_hit_points > 0.0
        })
        .max_by(|left, right| {
            let score = |part: &(Vec2, f32, f32, bool)| {
                f32::from(part.3) * 1.25 + (1.0 - part.1 / part.2).clamp(0.0, 1.0)
            };
            score(left).total_cmp(&score(right))
        })
        .map(|part| if part.0.is_finite() { part.0 } else { fallback })
}

#[cfg(test)]
fn laser_corridor_threats(
    start: Vec2,
    end: Vec2,
    velocity: Vec2,
    half_width: f32,
    safe_lane_center_x: f32,
    safe_lane_half_width: f32,
    urgency: f32,
) -> Vec<Threat> {
    let mut threats = Vec::new();
    append_corridor_threats(
        &mut threats,
        start,
        end,
        velocity,
        half_width,
        safe_lane_center_x,
        safe_lane_half_width,
        urgency,
    );
    threats
}

fn desired_position(
    slot: usize,
    count: usize,
    current: Vec2,
    formation: Formation,
    pilot: Vec2,
) -> Vec2 {
    let spread = slot as f32 - (count.saturating_sub(1) as f32 * 0.5);
    let anchor = match formation {
        Formation::Broadside => Vec2::new(pilot.x + spread * 42.0, pilot.y - 112.0),
        Formation::Spearhead => Vec2::new(
            pilot.x + spread * 26.0,
            pilot.y - 145.0 - (slot == 0) as u8 as f32 * 45.0,
        ),
        Formation::Escort => Vec2::new(pilot.x + spread * 35.0, pilot.y - 55.0),
        Formation::Crossfire => Vec2::new(
            if slot % 2 == 0 { 55.0 } else { ARENA_W - 55.0 },
            pilot.y - 110.0,
        ),
        Formation::FocusPin => Vec2::new(pilot.x + spread * 18.0, pilot.y - 155.0),
        Formation::FreeRoam => current,
    };
    (anchor - current).normalized()
}

fn assignment_score(
    target: TargetObservation,
    target_value: TargetAuctionValue,
    position: Vec2,
    personality: AIPersonality,
    role: TacticalRole,
    synergy_profile: &WeaponSynergyProfile,
) -> f32 {
    let distance_squared = (target.position - position).length_squared();
    let specialist_bonus = match role {
        TacticalRole::Generalist => 0.0,
        TacticalRole::Sniper if target.rank_priority >= 3.0 => 65.0,
        TacticalRole::Breaker if target.rank_priority >= 2.0 => 40.0,
        TacticalRole::AreaControl if target.rank_priority < 2.0 => 18.0,
        TacticalRole::Support if target.rank_priority >= 3.0 => 25.0,
        _ => 0.0,
    };
    target.rank_priority * 120.0
        + if target.break_ticks > 0 { 500.0 } else { 0.0 }
        + personality.aggression * 8.0
        + specialist_bonus
        + target_value.species_bonus
        + synergy_profile.bonus(target_value)
        // Ghosts in their active phase ignore projectiles. Keep that target
        // below ordinary targets even when rank and element bonuses stack.
        - if target.phased {
            PHASED_TARGET_PENALTY
        } else {
            0.0
        }
        - distance_squared.sqrt() * 0.025
        - target_value.health_penalty
}

fn target_score(target: &TargetObservation) -> f32 {
    target.rank_priority * 100.0 + if target.break_ticks > 0 { 500.0 } else { 0.0 }
        - if target.phased {
            PHASED_TARGET_PENALTY
        } else {
            0.0
        }
        + species_priority(target.kind)
        + target.hit_points.max(0.0) as f32 * 0.01
}

fn species_priority(kind: VirusId) -> f32 {
    match kind {
        VirusId::Healer => 36.0,
        VirusId::Summoner => 32.0,
        VirusId::Devourer => 24.0,
        VirusId::Shield | VirusId::Reflector => 12.0,
        _ => 0.0,
    }
}

#[cfg(test)]
fn completes_element_reaction(weapon_elements: u8, active_elements: u8) -> bool {
    weapon_elements & reaction_compatible_weapon_mask(active_elements) != 0
}

fn reaction_compatible_weapon_mask(active_elements: u8) -> u8 {
    const REACTION_COMPATIBLE_MASKS: [u8; 6] = [
        (1 << 1) | (1 << 2) | (1 << 4) | (1 << 5), // thermal
        (1 << 0) | (1 << 3) | (1 << 4),            // cryo
        (1 << 0) | (1 << 3) | (1 << 4),            // corrosive
        (1 << 1) | (1 << 2) | (1 << 4) | (1 << 5), // volt
        (1 << 0) | (1 << 1) | (1 << 2) | (1 << 3) | (1 << 5), // gravity
        (1 << 0) | (1 << 3) | (1 << 4),            // radiant
    ];
    let mut compatible_weapons = 0_u8;
    for (element_index, compatible_mask) in REACTION_COMPATIBLE_MASKS.into_iter().enumerate() {
        if active_elements & (1 << element_index) != 0 {
            compatible_weapons |= compatible_mask;
        }
    }
    compatible_weapons
}

fn active_element_mask(statuses: &starsweep_combat::ElementalStates, tick: u64) -> u8 {
    [
        Element::Thermal,
        Element::Cryo,
        Element::Corrosive,
        Element::Volt,
        Element::Gravity,
        Element::Radiant,
    ]
    .into_iter()
    .enumerate()
    .fold(0, |mask, (index, element)| {
        mask | (u8::from(statuses.is_active(element, tick)) << index)
    })
}

fn finite_clamp(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draft_card_preferences_follow_weapon_class_in_the_loadout() {
        let energy_loadout = [Some(WeaponId::W03Laser), None];
        let explosive_loadout = [Some(WeaponId::W02Flame), None];
        let offered = [CardId::LongFuse, CardId::ChainReaction];

        assert_eq!(
            select_draft_card(&offered, &energy_loadout),
            Some(CardId::ChainReaction)
        );
        assert_eq!(
            select_draft_card(&offered, &explosive_loadout),
            Some(CardId::LongFuse)
        );
    }

    #[test]
    fn draft_card_selection_is_repeatable_and_keeps_first_card_on_ties() {
        let irrelevant_loadout = [Some(WeaponId::W01Ricochet), None];
        let offered = [CardId::LongFuse, CardId::ChainReaction];

        assert_eq!(score_draft_card(offered[0], &irrelevant_loadout), 0);
        assert_eq!(score_draft_card(offered[1], &irrelevant_loadout), 0);
        for _ in 0..8 {
            assert_eq!(
                select_draft_card(&offered, &irrelevant_loadout),
                Some(CardId::LongFuse)
            );
        }
        assert_eq!(select_draft_card(&[], &irrelevant_loadout), None);
    }

    #[test]
    fn boss_part_selection_prefers_live_weak_components_and_skips_broken_parts() {
        let body = Vec2::new(225.0, 180.0);
        let parts = [
            (Vec2::new(170.0, 125.0), 9.0, 10.0, true),
            (Vec2::new(280.0, 125.0), 1.0, 10.0, false),
            (Vec2::new(170.0, 235.0), 0.0, 10.0, true),
        ];
        assert_eq!(
            boss_part_target_position(body, parts.into_iter()),
            Some(Vec2::new(170.0, 125.0))
        );
        assert_eq!(boss_part_target_position(body, [].into_iter()), None);
    }

    #[test]
    fn laser_corridor_threats_include_telegraph_geometry_and_respect_safe_lane() {
        let threats = laser_corridor_threats(
            Vec2::new(100.0, 0.0),
            Vec2::new(100.0, ARENA_H),
            Vec2::ZERO,
            8.0,
            225.0,
            28.0,
            1.8,
        );
        assert!(threats.len() > 20);
        assert!(threats.iter().all(|threat| threat.urgency == 1.8));
        assert!(threats
            .iter()
            .all(|threat| (threat.position.x - 225.0).abs() > 36.0));

        let mut perception = sample();
        perception.ships[1].position = Vec2::new(100.0, 400.0);
        perception.threats.extend(threats);
        let decisions = SquadCoordinator::default().plan(&perception, &[AIPersonality::GUNSHIP; 2]);
        assert!(decisions[0].danger > 0.0);
        assert_ne!(decisions[0].movement.x, 0.0);
    }

    #[test]
    fn squad_moves_toward_authored_safe_lane_when_outside_it() {
        let mut perception = sample();
        perception.ships[1].position = Vec2::new(340.0, 610.0);
        perception.viruses.clear();
        perception.threats.push(Threat {
            position: Vec2::new(225.0, 0.0),
            velocity: Vec2::ZERO,
            radius: 38.0,
            urgency: -1.0,
        });
        let decision =
            SquadCoordinator::default().plan(&perception, &[AIPersonality::GUNSHIP; 2])[0];
        assert!(decision.movement.x < 0.0);
    }

    fn sample() -> BattlefieldPerception {
        BattlefieldPerception {
            tick: 0,
            ships: vec![
                ShipObservation {
                    id: 0,
                    position: Vec2::new(225.0, 650.0),
                    velocity: Vec2::ZERO,
                    radius: 18.0,
                    lives: 3,
                    hit_points: 100.0,
                    max_hit_points: 100.0,
                    shield: 0.0,
                    max_shield: 0.0,
                    overdrive_charge: 0.0,
                    invincible_ticks: 0,
                    slow_ticks: 0,
                    frozen_ticks: 0,
                    weapon_cooldowns: [0; 2],
                    pilot: true,
                    weapons: [None; 2],
                },
                ShipObservation {
                    id: 1,
                    position: Vec2::new(225.0, 650.0),
                    velocity: Vec2::ZERO,
                    radius: 18.0,
                    lives: 3,
                    hit_points: 100.0,
                    max_hit_points: 100.0,
                    shield: 0.0,
                    max_shield: 0.0,
                    overdrive_charge: 0.0,
                    invincible_ticks: 0,
                    slow_ticks: 0,
                    frozen_ticks: 0,
                    weapon_cooldowns: [0; 2],
                    pilot: false,
                    weapons: [None; 2],
                },
                ShipObservation {
                    id: 2,
                    position: Vec2::new(225.0, 650.0),
                    velocity: Vec2::ZERO,
                    radius: 18.0,
                    lives: 3,
                    hit_points: 100.0,
                    max_hit_points: 100.0,
                    shield: 0.0,
                    max_shield: 0.0,
                    overdrive_charge: 0.0,
                    invincible_ticks: 0,
                    slow_ticks: 0,
                    frozen_ticks: 0,
                    weapon_cooldowns: [0; 2],
                    pilot: false,
                    weapons: [None; 2],
                },
            ],
            viruses: vec![
                TargetObservation {
                    id: 10,
                    position: Vec2::new(100.0, 200.0),
                    velocity: Vec2::ZERO,
                    hit_points: 30.0,
                    radius: 15.0,
                    rank_priority: 1.0,
                    kind: VirusId::Normal,
                    active_elements: 0,
                    break_ticks: 0,
                    phased: false,
                    ability_kind: VirusAbilityKind::ClusterResonance,
                    ability_phase: VirusAbilityPhase::Idle,
                    ability_ticks_remaining: 0,
                    ability_target: Vec2::ZERO,
                    ability_dash_velocity: Vec2::ZERO,
                    shield_axis: None,
                },
                TargetObservation {
                    id: 11,
                    position: Vec2::new(350.0, 220.0),
                    velocity: Vec2::ZERO,
                    hit_points: 100.0,
                    radius: 20.0,
                    rank_priority: 4.0,
                    kind: VirusId::Normal,
                    active_elements: 0,
                    break_ticks: 0,
                    phased: false,
                    ability_kind: VirusAbilityKind::ClusterResonance,
                    ability_phase: VirusAbilityPhase::Idle,
                    ability_ticks_remaining: 0,
                    ability_target: Vec2::ZERO,
                    ability_dash_velocity: Vec2::ZERO,
                    shield_axis: None,
                },
            ],
            threats: Vec::new(),
            boost_lines: Vec::new(),
        }
    }

    #[test]
    fn personalities_are_bounded_and_aggression_changes_target_assignment() {
        assert_eq!(
            AIPersonality {
                aggression: f32::NAN,
                rescue_devotion: 9.0,
                preferred_range: 0.0
            }
            .sanitized(),
            AIPersonality {
                aggression: 1.0,
                rescue_devotion: 3.0,
                preferred_range: 40.0
            }
        );
        let vanguard = AIPersonality::VANGUARD.sanitized();
        let sniper = AIPersonality::SNIPER.sanitized();
        let guardian = AIPersonality::GUARDIAN.sanitized();
        let gunship = AIPersonality::GUNSHIP.sanitized();
        assert!(vanguard.aggression > sniper.aggression);
        assert!(guardian.rescue_devotion > gunship.rescue_devotion);
    }

    #[test]
    fn cached_weapon_synergy_matches_pairwise_scoring_for_all_target_masks() {
        let roles = [
            None,
            Some(WeaponRole::Ricochet),
            Some(WeaponRole::Area),
            Some(WeaponRole::Precision),
            Some(WeaponRole::Escort),
            Some(WeaponRole::Support),
            Some(WeaponRole::Control),
            Some(WeaponRole::Chain),
            Some(WeaponRole::Blade),
            Some(WeaponRole::Ultimate),
        ];
        let weapon_masks = [0, 1, 2, 7, 16, 32, 63];
        let target_flags = [0, 1, 2, 4, 5, 6, 8, 9, 10];

        for first_role in roles {
            for second_role in roles {
                for first_mask in weapon_masks {
                    for second_mask in weapon_masks {
                        let weapons = [
                            first_role.map(|role| WeaponSynergyWeapon {
                                role,
                                element_mask: first_mask,
                            }),
                            second_role.map(|role| WeaponSynergyWeapon {
                                role,
                                element_mask: second_mask,
                            }),
                        ];
                        let profile = WeaponSynergyProfile::for_weapons(weapons);

                        for target_flags in target_flags {
                            for compatible_mask in 0..64 {
                                let mut expected_role = 0.0_f32;
                                let mut expected_element = 0.0_f32;
                                for weapon in weapons.into_iter().flatten() {
                                    expected_role = expected_role.max(match weapon.role {
                                        WeaponRole::Precision if target_flags & 0b0001 != 0 => 28.0,
                                        WeaponRole::Precision if target_flags & 0b0100 != 0 => 24.0,
                                        WeaponRole::Area if target_flags & 0b0010 != 0 => 14.0,
                                        WeaponRole::Control if target_flags & 0b1000 != 0 => 18.0,
                                        WeaponRole::Support if target_flags & 0b0001 != 0 => 10.0,
                                        _ => 0.0,
                                    });
                                    if weapon.element_mask & compatible_mask != 0 {
                                        expected_element += 65.0;
                                    }
                                }
                                let target = TargetAuctionValue {
                                    compatible_weapon_mask: compatible_mask,
                                    weapon_synergy_flags: target_flags,
                                    ..TargetAuctionValue::default()
                                };
                                assert_eq!(profile.bonus(target), expected_role + expected_element);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn weapon_bids_follow_authored_roles_and_complete_live_element_reactions() {
        let mut perception = sample();
        perception.viruses = vec![
            TargetObservation {
                id: 20,
                position: Vec2::new(200.0, 220.0),
                velocity: Vec2::ZERO,
                hit_points: 30.0,
                radius: 16.0,
                rank_priority: 1.0,
                kind: VirusId::Normal,
                active_elements: 1 << 1, // cryo is active; thermal or volt can react
                break_ticks: 0,
                phased: false,
                ability_kind: VirusAbilityKind::ClusterResonance,
                ability_phase: VirusAbilityPhase::Idle,
                ability_ticks_remaining: 0,
                ability_target: Vec2::ZERO,
                ability_dash_velocity: Vec2::ZERO,
                shield_axis: None,
            },
            TargetObservation {
                active_elements: 0,
                id: 21,
                ..perception.viruses[0]
            },
        ];
        perception.ships[1].weapons = [Some(WeaponId::W04HomingMissile), None];
        perception.ships[2].weapons = [Some(WeaponId::W03Laser), None];

        let decisions = SquadCoordinator::default().plan(&perception, &[AIPersonality::GUNSHIP; 2]);

        assert_eq!(decisions[0].target_id, Some(20));
        assert_eq!(decisions[1].target_id, Some(21));
        assert!(completes_element_reaction(1 << 0, 1 << 1));
        assert!(!completes_element_reaction(1 << 5, 1 << 1));
    }

    #[test]
    fn reaction_mask_lookup_matches_the_authored_matrix_for_all_element_masks() {
        let pairs: [(u8, u8); 11] = [
            (1 << 0, 1 << 1),
            (1 << 0, 1 << 2),
            (1 << 1, 1 << 3),
            (1 << 2, 1 << 3),
            (1 << 4, 1 << 0),
            (1 << 4, 1 << 1),
            (1 << 4, 1 << 2),
            (1 << 4, 1 << 3),
            (1 << 4, 1 << 5),
            (1 << 5, 1 << 3),
            (1 << 5, 1 << 0),
        ];

        for weapon_elements in 0..64 {
            for active_elements in 0..64 {
                let expected = pairs.iter().any(|(first, second)| {
                    (weapon_elements & first != 0 && active_elements & second != 0)
                        || (weapon_elements & second != 0 && active_elements & first != 0)
                });
                assert_eq!(
                    completes_element_reaction(weapon_elements, active_elements),
                    expected,
                    "weapon mask {weapon_elements:#08b}, active mask {active_elements:#08b}"
                );
            }
        }
    }

    #[test]
    fn captured_observation_reports_loadouts_and_live_statuses() {
        let mut world = SimWorld::new(42);
        let ship = world
            .spawn_ship(starsweep_core::ShipSpec::default())
            .unwrap();
        assert!(world.configure_weapon_loadout(
            ship,
            WeaponId::W07BoostLine,
            Some(WeaponId::W01Ricochet),
            [false, false],
        ));
        let target = world
            .spawn_virus(starsweep_core::VirusSpec::normal(
                VirusId::Normal,
                Vec2::new(225.0, 200.0),
            ))
            .unwrap();
        let perception = BattlefieldPerception::capture(&world);

        assert_eq!(
            perception.ships[0].weapons,
            [Some(WeaponId::W07BoostLine), Some(WeaponId::W01Ricochet)]
        );
        assert_eq!(perception.viruses[0].id, u32::from(target.index));
        assert_eq!(perception.viruses[0].active_elements, 0);
        assert_eq!(perception.ships[0].weapon_cooldowns, [0; 2]);
        let mut statuses = starsweep_combat::ElementalStates::default();
        statuses.apply(100.0, Element::Cryo, world.tick());
        assert_ne!(active_element_mask(&statuses, world.tick()) & (1 << 1), 0);
    }

    #[test]
    fn capture_tracks_live_boost_line_geometry_from_active_fields() {
        let mut world = SimWorld::new(0xB007_0001);
        let ship = world
            .spawn_ship(starsweep_core::ShipSpec::default())
            .unwrap();
        assert!(world.configure_weapon_loadout(ship, WeaponId::W07BoostLine, None, [false, false],));
        world
            .spawn_virus(starsweep_core::VirusSpec::normal(
                VirusId::Normal,
                Vec2::new(225.0, 200.0),
            ))
            .unwrap();
        world.step(starsweep_core::FrameInput::default());

        let perception = BattlefieldPerception::capture(&world);

        assert_eq!(perception.tick, 1);
        assert_eq!(perception.boost_lines.len(), 1);
        let line = perception.boost_lines[0];
        assert_eq!(line.owner_id, u32::from(ship.index));
        assert!(line.start.is_finite() && line.end.is_finite());
        assert!((line.start.y - line.end.y).abs() < f32::EPSILON);
        assert!((line.start.x - line.end.x).abs() >= 599.0);
        assert_eq!(line.radius, 22.0);
        assert!(line.expires_at > perception.tick);
        assert!(perception.ships[0].weapon_cooldowns[0] > 0);
    }

    #[test]
    fn capture_uses_both_authoritative_evolved_boost_gates() {
        let mut world = SimWorld::new(0xB007_0002);
        let ship = world
            .spawn_ship(starsweep_core::ShipSpec::default())
            .unwrap();
        assert!(world.configure_weapon_loadout(ship, WeaponId::W07BoostLine, None, [true, false],));
        world
            .spawn_virus(starsweep_core::VirusSpec::normal(
                VirusId::Normal,
                Vec2::new(225.0, 200.0),
            ))
            .unwrap();
        world.step(starsweep_core::FrameInput::default());

        let perception = BattlefieldPerception::capture(&world);

        assert_eq!(perception.boost_lines.len(), 2);
        let first = perception.boost_lines[0];
        let second = perception.boost_lines[1];
        assert!((first.start.x - first.end.x).abs() >= 599.0);
        assert!((second.start.x - second.end.x).abs() >= 599.0);
        // The two evolved gates are separated along the firing axis by the
        // authored spacing, while each spans the full horizontal fire lane.
        assert!((first.start.y - second.start.y).abs() >= 20.0);
        assert_eq!(first.expires_at, second.expires_at);
    }

    #[test]
    fn capture_includes_ship_invincibility_and_enemy_ability_telegraphs() {
        let mut world = SimWorld::new(0xA11_004);
        let ship = world
            .spawn_ship(starsweep_core::ShipSpec {
                position: Vec2::new(220.0, 360.0),
                ..starsweep_core::ShipSpec::default()
            })
            .unwrap();
        world
            .spawn_enemy_orb(starsweep_core::EnemyOrbSpec {
                position: Vec2::new(220.0, 360.0),
                velocity: Vec2::ZERO,
                radius: 8.0,
                lifespan: Some(60),
                damage: 10.0,
            })
            .unwrap();
        let ghost = world
            .spawn_virus(starsweep_core::VirusSpec::normal(
                VirusId::Ghost,
                Vec2::new(200.0, 340.0),
            ))
            .unwrap();
        world.step(starsweep_core::FrameInput::IDLE);

        let perception = BattlefieldPerception::capture(&world);
        let ghost_observation = perception
            .viruses
            .iter()
            .find(|virus| virus.id == u32::from(ghost.index))
            .unwrap();

        assert!(perception.ships[0].invincible_ticks > 0);
        assert_eq!(perception.ships[0].id, u32::from(ship.index));
        assert_eq!(
            ghost_observation.ability_phase,
            VirusAbilityPhase::Telegraph
        );
        assert_eq!(
            ghost_observation.ability_kind,
            VirusAbilityKind::QuantumShift
        );
        assert!(ghost_observation.ability_ticks_remaining > 0);
        assert!(perception
            .threats
            .iter()
            .any(|threat| { threat.position.distance(Vec2::new(220.0, 290.0)) < 80.0 }));
    }

    #[test]
    fn capture_indexes_charger_telegraph_lane_and_rotating_shield_gap() {
        let mut world = SimWorld::new(0xA11_005);
        let ship = world
            .spawn_ship(starsweep_core::ShipSpec {
                position: Vec2::new(225.0, 700.0),
                ..starsweep_core::ShipSpec::default()
            })
            .unwrap();
        let charger = world
            .spawn_virus(starsweep_core::VirusSpec::normal(
                VirusId::Charger,
                Vec2::new(400.0, 300.0),
            ))
            .unwrap();
        let reflector = world
            .spawn_virus(starsweep_core::VirusSpec {
                shield: 20.0,
                ..starsweep_core::VirusSpec::normal(VirusId::Reflector, Vec2::new(100.0, 180.0))
            })
            .unwrap();
        world.step(starsweep_core::FrameInput::IDLE);
        let perception = BattlefieldPerception::capture(&world);

        let charger = perception
            .viruses
            .iter()
            .find(|virus| virus.id == u32::from(charger.index))
            .unwrap();
        let reflector = perception
            .viruses
            .iter()
            .find(|virus| virus.id == u32::from(reflector.index))
            .unwrap();
        assert_eq!(charger.ability_kind, VirusAbilityKind::LaneCharge);
        assert_eq!(charger.ability_phase, VirusAbilityPhase::Telegraph);
        assert!(charger.ability_dash_velocity.length() > 0.0);
        assert!(perception.threats.iter().any(|threat| {
            distance_from_segment(
                threat.position,
                Vec2::new(400.0, 300.0),
                Vec2::new(225.0, 700.0),
            ) < 40.0
        }));
        assert!(reflector.shield_axis.is_some());
        assert_eq!(perception.ships[0].id, u32::from(ship.index));
    }

    #[test]
    fn break_windows_override_ordinary_auction_and_shield_approach_uses_the_open_gap() {
        let mut perception = sample();
        perception.viruses[0].break_ticks = 60;
        let decisions = SquadCoordinator::default().plan(&perception, &[AIPersonality::GUNSHIP; 2]);
        assert!(decisions
            .iter()
            .all(|decision| decision.target_id == Some(10)));

        let mut shielded = perception.viruses[0];
        shielded.position = Vec2::new(200.0, 200.0);
        shielded.radius = 16.0;
        shielded.shield_axis = Some(Vec2::new(1.0, 0.0));
        assert_eq!(
            target_approach_position(&shielded, 200.0),
            Vec2::new(416.0, 200.0)
        );
        assert_eq!(
            active_shield_axis(VirusId::Reflector, 20.0, 0, 0),
            Some(Vec2::new(0.0, 1.0))
        );
        assert_eq!(active_shield_axis(VirusId::Shield, 0.0, 0, 0), None);
    }

    #[test]
    fn target_auction_deprioritizes_currently_phased_ghosts() {
        let mut perception = sample();
        perception.ships[1].position = Vec2::new(225.0, 600.0);
        perception.viruses = vec![
            TargetObservation {
                id: 4,
                position: Vec2::new(225.0, 540.0),
                velocity: Vec2::ZERO,
                hit_points: 100.0,
                radius: 18.0,
                rank_priority: 1.0,
                kind: VirusId::Ghost,
                active_elements: 0,
                break_ticks: 0,
                phased: true,
                ability_kind: VirusAbilityKind::QuantumShift,
                ability_phase: VirusAbilityPhase::Active,
                ability_ticks_remaining: 20,
                ability_target: Vec2::ZERO,
                ability_dash_velocity: Vec2::ZERO,
                shield_axis: None,
            },
            TargetObservation {
                id: 5,
                position: Vec2::new(285.0, 540.0),
                velocity: Vec2::ZERO,
                hit_points: 100.0,
                radius: 18.0,
                rank_priority: 1.0,
                kind: VirusId::Normal,
                active_elements: 0,
                break_ticks: 0,
                phased: false,
                ability_kind: VirusAbilityKind::ClusterResonance,
                ability_phase: VirusAbilityPhase::Idle,
                ability_ticks_remaining: 0,
                ability_target: Vec2::ZERO,
                ability_dash_velocity: Vec2::ZERO,
                shield_axis: None,
            },
        ];

        let decision = SquadCoordinator::default()
            .plan(&perception, &[AIPersonality::GUNSHIP])
            .remove(0);

        assert_eq!(decision.target_id, Some(5));
    }

    #[test]
    fn invincibility_and_control_statuses_change_movement_risk_predictions() {
        let ship = sample().ships[1];
        let threats = [Threat {
            position: ship.position,
            velocity: Vec2::ZERO,
            radius: 20.0,
            urgency: 1.5,
        }];
        let grid = ThreatGrid::build(&threats);
        let (ordinary_cost, _, _) =
            movement_threat_penalty(&ship, Vec2::ZERO, &threats, &grid, f32::INFINITY);
        let protected = ShipObservation {
            invincible_ticks: 36,
            ..ship
        };
        let (protected_cost, _, _) =
            movement_threat_penalty(&protected, Vec2::ZERO, &threats, &grid, f32::INFINITY);
        let slowed = ShipObservation {
            slow_ticks: 36,
            frozen_ticks: 30,
            ..ship
        };
        let normal_position = predicted_ship_position(&ship, Vec2::new(0.0, -1.0), 0.60);
        let slowed_position = predicted_ship_position(&slowed, Vec2::new(0.0, -1.0), 0.60);

        assert!(protected_cost < ordinary_cost);
        assert!(slowed_position.y > normal_position.y);
    }

    #[test]
    fn coordinator_includes_human_for_spacing_and_issues_formations() {
        let mut planner = SquadCoordinator::default();
        let perception = sample();
        let decisions = planner.plan(&perception, &[AIPersonality::VANGUARD; 2]);
        assert_eq!(decisions.len(), 2);
        assert!(decisions.iter().any(|d| d.danger > 0.0));
        planner.issue(SquadCommand::Spread);
        assert_eq!(planner.formation, Formation::Broadside);
        assert_eq!(planner.command, SquadCommand::Spread);
    }

    #[test]
    fn focus_fire_is_shared_and_free_hunt_distributes_targets() {
        let perception = sample();
        let mut planner = SquadCoordinator::default();
        let free = planner.plan(&perception, &[AIPersonality::GUNSHIP; 2]);
        assert_ne!(free[0].target_id, free[1].target_id);
        planner.issue(SquadCommand::FocusFire);
        let focused = planner.plan(&perception, &[AIPersonality::GUNSHIP; 2]);
        assert_eq!(focused[0].target_id, focused[1].target_id);
        assert_eq!(focused[0].target_id, Some(11));
    }

    #[test]
    fn role_auction_assigns_distinct_targets_to_specialists() {
        let perception = sample();
        let planner = SquadCoordinator {
            roles: vec![TacticalRole::Generalist, TacticalRole::Sniper],
            ..SquadCoordinator::default()
        };
        let choices = planner.plan(&perception, &[AIPersonality::GUNSHIP; 2]);
        assert_eq!(choices.len(), 2);
        assert_ne!(choices[0].target_id, choices[1].target_id);
    }

    #[test]
    fn target_auction_keeps_distinct_targets_after_ten_candidates() {
        let mut perception = sample();
        perception.viruses = (0..11)
            .map(|index| TargetObservation {
                id: 1_000 + index as u32,
                position: Vec2::new(225.0, 300.0),
                velocity: Vec2::ZERO,
                hit_points: 1.0,
                radius: 12.0,
                rank_priority: match index {
                    10 => 10.0,
                    0 => 9.0,
                    _ => 1.0,
                },
                kind: VirusId::Normal,
                active_elements: 0,
                break_ticks: 0,
                phased: false,
                ability_kind: VirusAbilityKind::ClusterResonance,
                ability_phase: VirusAbilityPhase::Idle,
                ability_ticks_remaining: 0,
                ability_target: Vec2::ZERO,
                ability_dash_velocity: Vec2::ZERO,
                shield_axis: None,
            })
            .collect();

        let choices = SquadCoordinator::default().plan(&perception, &[AIPersonality::GUNSHIP; 2]);

        assert_eq!(choices[0].target_id, Some(1_010));
        assert_eq!(choices[1].target_id, Some(1_000));
    }

    #[test]
    fn command_wheel_maps_each_order_to_a_tactical_formation() {
        assert_eq!(SquadCommand::EscortMe.formation(), Formation::Escort);
        assert_eq!(
            SquadCommand::AllOutOverdrive.formation(),
            Formation::Spearhead
        );
        assert_eq!(SquadCommand::FreeHunt.formation(), Formation::FreeRoam);
    }

    #[test]
    fn pilot_moves_away_from_projectiles_using_future_positions() {
        let mut perception = sample();
        perception.ships[2].position = Vec2::new(350.0, 650.0);
        perception.threats.push(Threat {
            position: Vec2::new(225.0, 590.0),
            velocity: Vec2::new(0.0, 100.0),
            radius: 12.0,
            urgency: 1.0,
        });
        let planner = SquadCoordinator::default();
        let decisions = planner.plan(&perception, &[AIPersonality::GUNSHIP; 2]);
        assert!(decisions[0].danger > 0.0);
        assert!(decisions[0].movement.x.abs() > decisions[0].movement.y.abs());
    }

    #[test]
    fn threat_grid_visits_each_threat_once_for_invalid_radius_ships() {
        let mut perception = sample();
        perception.ships[1].radius = 8.0;
        perception.ships[2].radius = f32::NAN;
        let threats = [Threat {
            position: Vec2::new(100.0, 100.0),
            velocity: Vec2::ZERO,
            radius: 8.0,
            urgency: 1.0,
        }];
        let mut grid = ThreatGrid::default();
        grid.rebuild(&threats, threat_grid_ship_radius_bound(&perception.ships));

        let invalid_radius_ship = &perception.ships[2];
        let scoring = ThreatScoringProfile::for_ship(invalid_radius_ship, &grid);
        let movement_range = (scoring.safe_radius_offset - grid.ship_radius_bound).max(0.0);
        let mut visits = 0;
        grid.visit_nearby_indexed(0, Vec2::new(100.0, 100.0), movement_range, &threats, |_| {
            visits += 1;
            true
        });

        assert_eq!(scoring.safe_radius_offset, 18.0);
        assert_eq!(visits, 1);
    }

    #[test]
    fn threat_grid_keeps_every_threat_that_can_reach_the_broadphase() {
        let threats = [
            Threat {
                position: Vec2::new(60.0, 600.0),
                velocity: Vec2::new(0.0, 140.0),
                radius: 10.0,
                urgency: 1.0,
            },
            Threat {
                position: Vec2::new(380.0, 680.0),
                velocity: Vec2::new(-80.0, 0.0),
                radius: 18.0,
                urgency: 2.0,
            },
            Threat {
                position: Vec2::new(-20.0, 500.0),
                velocity: Vec2::ZERO,
                radius: 20.0,
                urgency: 1.0,
            },
            Threat {
                position: Vec2::new(225.0, 0.0),
                velocity: Vec2::ZERO,
                radius: 40.0,
                urgency: -1.0,
            },
        ];
        let grid = ThreatGrid::build(&threats);
        let ship = Vec2::new(225.0, 650.0);
        let mut candidates = Vec::new();
        grid.visit_nearby(ship, 0.0, &threats, |threat| {
            candidates.push(*threat);
            true
        });

        for threat in threats
            .iter()
            .filter(|threat| threat.urgency <= 0.0 || !threat_is_indexable(**threat))
        {
            assert!(candidates.contains(threat));
        }
        for threat in threats
            .iter()
            .filter(|threat| threat.urgency > 0.0 && threat_is_indexable(**threat))
        {
            let safe_radius = threat.radius + 18.0;
            let motion = (threat.velocity.x.abs() + threat.velocity.y.abs()) * 0.60;
            let broadphase_radius = safe_radius + motion;
            if (ship - threat.position).length_squared() < broadphase_radius * broadphase_radius {
                assert!(candidates.contains(threat), "threat {threat:?} was culled");
            }
        }
    }

    #[test]
    fn threat_grid_caches_exact_positions_at_every_prediction_horizon() {
        let threat = Threat {
            position: Vec2::new(73.0, 611.0),
            velocity: Vec2::new(-31.0, 47.0),
            radius: 8.0,
            urgency: 1.75,
        };
        let grid = ThreatGrid::build(&[threat]);

        for (index, horizon) in MOVEMENT_HORIZONS.into_iter().enumerate() {
            assert_eq!(
                grid.projections[0].positions[index],
                threat.position + threat.velocity * horizon
            );
        }
        assert_eq!(grid.projections[0].radius, threat.radius);
        assert_eq!(grid.projections[0].urgency, threat.urgency);
        assert_eq!(grid.projections[0].nonnegative_radius, threat.radius);
        assert_eq!(grid.projections[0].positive_urgency, threat.urgency);
        assert_eq!(grid.projections[0].safe_radius, threat.radius + 18.0);
        assert_eq!(
            grid.projections[0].safe_radius_squared,
            (threat.radius + 18.0).powi(2)
        );
        assert_eq!(grid.projections[0].soft_radius, threat.radius + 46.0);
        assert_eq!(
            grid.projections[0].soft_radius_squared,
            (threat.radius + 46.0).powi(2)
        );
    }

    #[test]
    fn threat_grid_indexes_fast_projectiles_at_their_predicted_positions() {
        let threat = Threat {
            position: Vec2::new(10.0, 100.0),
            velocity: Vec2::new(500.0, 350.0),
            radius: 8.0,
            urgency: 1.0,
        };
        let threats = [threat];
        let grid = ThreatGrid::build(&threats);

        for (horizon_index, horizon) in MOVEMENT_HORIZONS.into_iter().enumerate() {
            let projected_position = threat.position + threat.velocity * horizon;
            let mut found = false;
            grid.visit_nearby_indexed(horizon_index, projected_position, 0.0, &threats, |index| {
                found |= index == 0;
                true
            });
            assert!(found, "threat was missing at horizon {horizon_index}");
        }
    }

    #[test]
    fn threat_grid_stops_visiting_when_the_score_budget_is_exceeded() {
        let threats = (0..8)
            .map(|index| Threat {
                position: Vec2::new(220.0 + index as f32, 650.0),
                velocity: Vec2::ZERO,
                radius: 8.0,
                urgency: 1.0,
            })
            .collect::<Vec<_>>();
        let grid = ThreatGrid::build(&threats);
        let mut visited = 0;
        grid.visit_nearby(Vec2::new(225.0, 650.0), 0.0, &threats, |_| {
            visited += 1;
            false
        });
        assert_eq!(visited, 1);
    }

    #[test]
    fn repeated_plans_from_the_same_snapshot_are_deterministic() {
        let perception = sample();
        let planner = SquadCoordinator::default();
        let first = planner.plan(&perception, &[AIPersonality::GUNSHIP; 2]);
        let second = planner.plan(&perception, &[AIPersonality::GUNSHIP; 2]);

        assert_eq!(first, second);
    }

    #[test]
    fn guardian_prioritizes_nearest_downed_ally_with_rescue_order() {
        let mut perception = sample();
        perception.ships[0].position = Vec2::new(50.0, 700.0);
        perception.ships[1].position = Vec2::new(100.0, 650.0);
        perception.ships[2].position = Vec2::new(350.0, 650.0);
        perception.ships[0].lives = 0;
        let decisions =
            SquadCoordinator::default().plan(&perception, &[AIPersonality::GUARDIAN; 2]);
        assert_eq!(decisions[0].rescue_target, Some(0));
        assert_eq!(decisions[0].target_id, None);
        assert!(decisions[0].movement.x < 0.0);
    }

    #[test]
    fn rescuers_are_assigned_once_and_nearest_guardian_gets_the_nearer_ally() {
        let mut perception = sample();
        perception.ships.extend([ShipObservation {
            id: 3,
            position: Vec2::new(400.0, 650.0),
            velocity: Vec2::ZERO,
            radius: 18.0,
            lives: 0,
            hit_points: 0.0,
            max_hit_points: 100.0,
            shield: 0.0,
            max_shield: 0.0,
            overdrive_charge: 0.0,
            invincible_ticks: 0,
            slow_ticks: 0,
            frozen_ticks: 0,
            weapon_cooldowns: [0; 2],
            pilot: false,
            weapons: [None; 2],
        }]);
        perception.ships[0].lives = 0;
        perception.ships[0].position = Vec2::new(50.0, 650.0);
        perception.ships[1].position = Vec2::new(55.0, 650.0);
        perception.ships[2].position = Vec2::new(395.0, 650.0);

        let decisions = SquadCoordinator::default().plan(
            &perception,
            &[AIPersonality::GUNSHIP, AIPersonality::GUARDIAN],
        );

        assert_eq!(decisions.len(), 3);
        assert_eq!(decisions[0].rescue_target, Some(0));
        assert_eq!(decisions[1].rescue_target, Some(3));
        assert_eq!(decisions[2].rescue_target, None);
    }

    #[test]
    fn rescue_ranking_accounts_for_devotion_survivability_and_control_loadout() {
        let mut perception = sample();
        let downed = perception.ships[0];
        let fragile_nearby = ShipObservation {
            lives: 1,
            hit_points: 10.0,
            shield: 0.0,
            weapons: [None; 2],
            ..perception.ships[1]
        };
        let protected_specialist = ShipObservation {
            position: fragile_nearby.position + Vec2::new(36.0, 0.0),
            lives: 3,
            hit_points: 100.0,
            shield: 50.0,
            max_shield: 50.0,
            weapons: [Some(WeaponId::W15HolyWard), Some(WeaponId::W10TimeField)],
            overdrive_charge: 0.9,
            ..perception.ships[2]
        };
        perception.ships[1] = fragile_nearby;
        perception.ships[2] = protected_specialist;
        let fragile_score = rescue_assignment_score(
            &fragile_nearby,
            &downed,
            AIPersonality::GUARDIAN,
            &perception.threats,
        );
        let specialist_score = rescue_assignment_score(
            &protected_specialist,
            &downed,
            AIPersonality::GUARDIAN,
            &perception.threats,
        );

        assert!(specialist_score < fragile_score);
    }

    #[test]
    fn target_assignment_auction_prefers_the_best_team_wide_distinct_pairing() {
        let mut perception = sample();
        perception.ships[1].weapons = [Some(WeaponId::W03Laser), None];
        perception.ships[2].weapons = [Some(WeaponId::W08Saw), None];
        perception.viruses = vec![
            TargetObservation {
                id: 20,
                position: Vec2::new(220.0, 160.0),
                velocity: Vec2::ZERO,
                hit_points: 200.0,
                radius: 26.0,
                rank_priority: 3.0,
                kind: VirusId::Healer,
                active_elements: 0,
                break_ticks: 0,
                phased: false,
                ability_kind: VirusAbilityKind::ClusterResonance,
                ability_phase: VirusAbilityPhase::Idle,
                ability_ticks_remaining: 0,
                ability_target: Vec2::ZERO,
                ability_dash_velocity: Vec2::ZERO,
                shield_axis: None,
            },
            TargetObservation {
                id: 21,
                position: Vec2::new(300.0, 200.0),
                velocity: Vec2::ZERO,
                hit_points: 20.0,
                radius: 14.0,
                rank_priority: 1.0,
                kind: VirusId::Normal,
                active_elements: 0,
                break_ticks: 0,
                phased: false,
                ability_kind: VirusAbilityKind::ClusterResonance,
                ability_phase: VirusAbilityPhase::Idle,
                ability_ticks_remaining: 0,
                ability_target: Vec2::ZERO,
                ability_dash_velocity: Vec2::ZERO,
                shield_axis: None,
            },
        ];

        let mut scratch = AuctionScratch::default();
        auction_targets(
            &perception,
            &[AIPersonality::SNIPER, AIPersonality::VANGUARD],
            &[TacticalRole::Sniper, TacticalRole::AreaControl],
            &mut scratch,
        );

        assert_eq!(scratch.assignments, [Some(0), Some(1)]);
    }

    #[test]
    fn target_assignment_completion_recomputes_claimed_cached_winners_and_keeps_ties_stable() {
        let target = sample().viruses[0];
        let targets = [target, target, target];
        let mut assignments = [Some(0), None, None, None];
        let mut owners = [Some(0), None, None];
        let mut prices = [0.0; 3];
        // Ship 1 ties its first two targets and wins the lower index. Ships 2
        // and 3 had cached that target too, so after it is claimed ship 2 must
        // be reconsidered and assigned the next target.
        let scores = [
            0.0, 0.0, 0.0, // Already assigned ship.
            0.0, 10.0, 10.0, // Lower target index wins this tie.
            0.0, 10.0, 8.0, 0.0, 10.0, 7.0,
        ];

        complete_unassigned_targets(
            &mut assignments,
            &mut owners,
            &mut prices,
            &scores,
            targets.len(),
            &[0, 1, 2],
        );

        assert_eq!(assignments, [Some(0), Some(1), Some(2), None]);
        assert_eq!(owners, [Some(0), Some(1), Some(2)]);
    }

    #[test]
    fn movement_candidate_evaluation_selects_a_safe_route_around_a_direct_threat() {
        let ship = ShipObservation {
            position: Vec2::new(225.0, 650.0),
            ..sample().ships[1]
        };
        let target = TargetObservation {
            position: Vec2::new(225.0, 400.0),
            ..sample().viruses[0]
        };
        let threats = [Threat {
            position: Vec2::new(225.0, 540.0),
            velocity: Vec2::ZERO,
            radius: 34.0,
            urgency: 2.0,
        }];
        let grid = ThreatGrid::build(&threats);
        let squad = [ship];
        let future_positions = squad_future_positions(&squad);
        let (movement, danger) = evaluate_movement(
            &ship,
            Vec2::new(0.0, -1.0),
            Some(&target),
            Some(target.position),
            AIPersonality::GUNSHIP.preferred_range,
            None,
            &squad,
            &future_positions,
            &threats,
            &grid,
            &[],
            68.0,
        );

        assert!(
            movement.x.abs() > 0.5,
            "unsafe straight-line choice {movement:?}"
        );
        assert!(movement.y < 0.0);
        assert!(danger < 0.5);
    }

    #[test]
    fn spacing_guard_removes_inward_motion_before_the_spacing_boundary() {
        let ship = ShipObservation {
            id: 2,
            position: Vec2::new(100.0, 100.0),
            velocity: Vec2::ZERO,
            radius: 18.0,
            lives: 3,
            hit_points: 100.0,
            max_hit_points: 100.0,
            shield: 0.0,
            max_shield: 0.0,
            overdrive_charge: 0.0,
            invincible_ticks: 0,
            slow_ticks: 0,
            frozen_ticks: 0,
            weapon_cooldowns: [0; 2],
            pilot: false,
            weapons: [None; 2],
        };
        let ally = ShipObservation {
            id: 1,
            position: Vec2::new(172.0, 100.0),
            ..ship
        };
        let mut danger = 0.0;
        let movement = constrain_inward_spacing(
            Vec2::new(1.0, 0.0),
            &ship,
            &[ship, ally],
            68.0,
            None,
            &mut danger,
        );

        assert!(movement.x <= 0.0);
        assert!(movement.is_finite());
    }

    #[test]
    fn simultaneous_movement_projection_preserves_minimum_ship_spacing() {
        let left = ShipObservation {
            id: 1,
            position: Vec2::new(200.0, 300.0),
            velocity: Vec2::ZERO,
            radius: 8.0,
            lives: 3,
            hit_points: 100.0,
            max_hit_points: 100.0,
            shield: 0.0,
            max_shield: 0.0,
            overdrive_charge: 0.0,
            invincible_ticks: 0,
            slow_ticks: 0,
            frozen_ticks: 0,
            weapon_cooldowns: [0; 2],
            pilot: false,
            weapons: [None; 2],
        };
        let right = ShipObservation {
            id: 2,
            position: Vec2::new(272.0, 300.0),
            ..left
        };
        let squad = [left, right];
        let ai_ship_indices = [0, 1];
        let mut decisions = [
            PilotDecision {
                movement: Vec2::new(1.0, 0.0),
                target_id: None,
                formation: Formation::Broadside,
                danger: 0.0,
                rescue_target: None,
            },
            PilotDecision {
                movement: Vec2::new(-1.0, 0.0),
                target_id: None,
                formation: Formation::Broadside,
                danger: 0.0,
                rescue_target: None,
            },
        ];

        enforce_predicted_squad_spacing(&squad, &ai_ship_indices, &mut decisions, 68.0);

        let left_future = predicted_ship_position_at_speed(
            &left,
            decisions[0].movement,
            DT,
            MAX_SQUAD_MOVEMENT_SPEED,
        );
        let right_future = predicted_ship_position_at_speed(
            &right,
            decisions[1].movement,
            DT,
            MAX_SQUAD_MOVEMENT_SPEED,
        );
        assert!(
            (left_future - right_future).length() >= 68.0,
            "projected positions still violate the spacing invariant: {left_future:?} {right_future:?}"
        );
    }

    #[test]
    fn rescue_routes_around_a_hazard_blocking_the_direct_path() {
        let mut perception = sample();
        perception.ships[0].position = Vec2::new(350.0, 650.0);
        perception.ships[0].lives = 0;
        perception.ships[1].position = Vec2::new(100.0, 650.0);
        perception.ships[2].position = Vec2::new(50.0, 500.0);
        perception.viruses.clear();
        perception.threats.push(Threat {
            position: Vec2::new(225.0, 650.0),
            velocity: Vec2::ZERO,
            radius: 42.0,
            urgency: 2.0,
        });

        let decision = SquadCoordinator::default().plan(&perception, &[AIPersonality::GUARDIAN])[0];

        assert_eq!(decision.rescue_target, Some(0));
        assert!(decision.movement.x > 0.0);
        assert!(
            decision.movement.y.abs() > 0.1,
            "rescue movement {:#?} should leave the hazardous direct line",
            decision.movement
        );
    }
}
