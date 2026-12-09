//! Headless deterministic campaign samples for the browser Balance Studio.

use starsweep_ai::{AIPersonality, BattlefieldPerception, SquadCommand, SquadCoordinator};
use starsweep_combat::{
    power_multiplier, Element, ElementalStates, ReactionKind, StatusApplication, ELEMENTS,
};
use starsweep_content::{
    boss_spec, formation_spec, weapon_spec, BossId, FormationFamily, FormationId, VirusId,
    WeaponId, FORMATION_SPECS,
};
use starsweep_core::{
    EnemyRank, FrameInput, FxEvent, FxKind, MoveIntent, PilotInput, RunMode, ShipSpec, SimWorld,
    Vec2, VirusSpec, MAX_SHIPS,
};
use starsweep_economy::{EconomyCurve, UpgradeTrack, CAMPAIGN_LEVELS};
use starsweep_roguelike::{relic_spec, RelicId, CAMPAIGN_RELIC_SLOTS};
use wasm_bindgen::prelude::*;

const MAX_SAMPLE_TICKS: u32 = 9_000;
const MAX_AI_SHIPS: usize = MAX_SHIPS - 1;
const SCENARIO_CAMPAIGN: u8 = 0;
const SCENARIO_CUSTOM_WAVE: u8 = 1;
const SCENARIO_BOSS_ENCOUNTER: u8 = 2;
const MAX_CUSTOM_WAVE_ENEMIES: u8 = 48;
const PRESSURE_SAMPLE_INTERVAL: u32 = 300;
const PRESSURE_SAMPLE_STRIDE: usize = 5;
const MAX_PRESSURE_SAMPLES: usize = (MAX_SAMPLE_TICKS / PRESSURE_SAMPLE_INTERVAL) as usize + 2;
const STUDIO_PROGRESSION_LEVELS: u16 = CAMPAIGN_LEVELS + 100;
const PROGRESSION_ROW_STRIDE: usize = 29;
const MAX_BOSS_LINEUP: usize = 20;
const AI_PERSONALITY_PRESET_COUNT: usize = 6;
const DEFAULT_AI_PERSONALITIES: [u8; MAX_AI_SHIPS] = [0, 1, 2, 3, 4, 5, 1, 3, 2];

struct ScenarioSetup<'a> {
    kind: u8,
    boss_index: u8,
    virus_roster: &'a [u8],
    enemy_count: u8,
    tier: u8,
    formation_index: u8,
    boss_lineup: Vec<u8>,
    relic_loadout: Vec<u8>,
    ai_personalities: Vec<u8>,
}

#[derive(Clone, Copy)]
struct PressureSample {
    tick: u32,
    active_viruses: u32,
    enemy_orbs: u32,
    scheduled_enemies: u32,
    director_tension_permille: Option<u16>,
}
const AI_PERSONALITIES: [AIPersonality; MAX_AI_SHIPS] = [
    AIPersonality::VANGUARD,
    AIPersonality::GUNSHIP,
    AIPersonality::SNIPER,
    AIPersonality::FLANKER,
    AIPersonality::GUARDIAN,
    AIPersonality::TACTICIAN,
    AIPersonality::GUNSHIP,
    AIPersonality::FLANKER,
    AIPersonality::SNIPER,
];

#[wasm_bindgen]
pub struct StudioSampleResult {
    seed: u32,
    level: u16,
    squad_size: u8,
    weapon_index: u8,
    clear_tick: u32,
    terminal_tick: u32,
    state_hash: String,
    eliminations: u64,
    remaining_viruses: u32,
    weapon_damage: [f64; 18],
    teammate_damage: [f64; MAX_SHIPS],
    pressure_samples: Vec<PressureSample>,
    boss_encountered: bool,
    pilot_survived: bool,
    target_boss_encountered: bool,
    bosses_spawned: u8,
    bosses_cleared: u8,
}

#[wasm_bindgen]
impl StudioSampleResult {
    pub fn seed(&self) -> u32 {
        self.seed
    }

    pub fn level(&self) -> u16 {
        self.level
    }

    pub fn squad_size(&self) -> u8 {
        self.squad_size
    }

    pub fn weapon_index(&self) -> u8 {
        self.weapon_index
    }

    /// Returns a fixed-tick clear duration, or -1 when the world did not clear within the limit.
    pub fn clear_seconds(&self) -> f32 {
        if self.clear_tick == 0 {
            -1.0
        } else {
            self.clear_tick as f32 / 60.0
        }
    }

    /// Returns the actual simulation tick at which this scenario stopped, whether it cleared,
    /// ended in defeat, or reached the fixed sampling limit.
    pub fn terminal_tick(&self) -> u32 {
        self.terminal_tick
    }

    /// Returns damage dealt by the configured secondary weapon in the isolated Studio run.
    /// Other weapon slots return zero because only the configured weapon is installed.
    pub fn weapon_damage(&self, weapon_index: u8) -> f64 {
        self.weapon_damage
            .get(usize::from(weapon_index))
            .copied()
            .unwrap_or(0.0)
    }

    /// Returns source-attributed direct damage dealt by the ship in the given squad slot.
    pub fn teammate_damage(&self, ship_slot: u8) -> f64 {
        self.teammate_damage
            .get(usize::from(ship_slot))
            .copied()
            .unwrap_or(0.0)
    }

    /// Flattens bounded five-word pressure records for a zero-copy-friendly JS/WASM bridge:
    /// tick, active viruses, enemy orbs, scheduled enemies, director tension (u16::MAX if absent).
    pub fn pressure_samples(&self) -> Vec<u32> {
        let mut data = Vec::with_capacity(self.pressure_samples.len() * PRESSURE_SAMPLE_STRIDE);
        for sample in &self.pressure_samples {
            data.extend_from_slice(&[
                sample.tick,
                sample.active_viruses,
                sample.enemy_orbs,
                sample.scheduled_enemies,
                sample
                    .director_tension_permille
                    .map_or(u32::from(u16::MAX), u32::from),
            ]);
        }
        data
    }

    pub fn state_hash(&self) -> String {
        self.state_hash.clone()
    }

    pub fn eliminations(&self) -> u64 {
        self.eliminations
    }

    pub fn remaining_viruses(&self) -> u32 {
        self.remaining_viruses
    }

    pub fn boss_encountered(&self) -> bool {
        self.boss_encountered
    }

    pub fn pilot_survived(&self) -> bool {
        self.pilot_survived
    }

    pub fn target_boss_encountered(&self) -> bool {
        self.target_boss_encountered
    }

    pub fn bosses_spawned(&self) -> u8 {
        self.bosses_spawned
    }

    pub fn bosses_cleared(&self) -> u8 {
        self.bosses_cleared
    }
}

/// Runs one fixed-seed campaign level through the authoritative Rust simulation and squad AI.
#[wasm_bindgen]
pub fn run_studio_sample(
    seed: u32,
    level: u16,
    squad_size: u8,
    weapon_index: u8,
) -> Result<StudioSampleResult, JsValue> {
    run_sample(seed, level, squad_size, weapon_index).map_err(|error| JsValue::from_str(&error))
}

/// Runs a user-authored campaign, wave, or scripted Boss scenario in SimWorld.
#[wasm_bindgen]
#[allow(clippy::too_many_arguments)] // Keep each user-authored setting named in the JavaScript API.
pub fn run_studio_scenario_sample(
    seed: u32,
    level: u16,
    squad_size: u8,
    weapon_index: u8,
    scenario: u8,
    boss_index: u8,
    virus_roster: Vec<u8>,
    enemy_count: u8,
    tier: u8,
    formation_index: u8,
) -> Result<StudioSampleResult, JsValue> {
    let boss_lineup = if scenario == SCENARIO_BOSS_ENCOUNTER {
        vec![boss_index]
    } else {
        Vec::new()
    };
    let personalities = default_ai_personalities(squad_size);
    run_studio_scenario_configured_sample(
        seed,
        level,
        squad_size,
        weapon_index,
        scenario,
        boss_index,
        virus_roster,
        enemy_count,
        tier,
        formation_index,
        boss_lineup,
        Vec::new(),
        personalities,
    )
}

/// Runs one deterministic scenario with a sequential Boss lineup, campaign relics,
/// and a per-wing-ship tactical personality selection.
#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn run_studio_scenario_configured_sample(
    seed: u32,
    level: u16,
    squad_size: u8,
    weapon_index: u8,
    scenario: u8,
    boss_index: u8,
    virus_roster: Vec<u8>,
    enemy_count: u8,
    tier: u8,
    formation_index: u8,
    boss_lineup: Vec<u8>,
    relic_loadout: Vec<u8>,
    ai_personalities: Vec<u8>,
) -> Result<StudioSampleResult, JsValue> {
    run_scenario_sample(
        seed,
        level,
        squad_size,
        weapon_index,
        ScenarioSetup {
            kind: scenario,
            boss_index,
            virus_roster: &virus_roster,
            enemy_count,
            tier,
            formation_index,
            boss_lineup,
            relic_loadout,
            ai_personalities,
        },
    )
    .map_err(|error| JsValue::from_str(&error))
}

fn default_ai_personalities(squad_size: u8) -> Vec<u8> {
    DEFAULT_AI_PERSONALITIES
        .iter()
        .take(usize::from(squad_size.saturating_sub(1)))
        .copied()
        .collect()
}

#[wasm_bindgen]
pub fn studio_relic_count() -> u8 {
    RelicId::ALL.len() as u8
}

#[wasm_bindgen]
pub fn studio_relic_name(index: u8) -> String {
    RelicId::ALL
        .get(usize::from(index))
        .map(|relic| relic_spec(*relic).name_zh.to_owned())
        .unwrap_or_default()
}

#[wasm_bindgen]
pub fn studio_ai_personality_count() -> u8 {
    AI_PERSONALITY_PRESET_COUNT as u8
}

#[wasm_bindgen]
pub fn studio_ai_personality_name(index: u8) -> String {
    match index {
        0 => "先锋".to_owned(),
        1 => "炮艇".to_owned(),
        2 => "狙击".to_owned(),
        3 => "侧翼".to_owned(),
        4 => "守护".to_owned(),
        5 => "战术".to_owned(),
        _ => String::new(),
    }
}

/// Returns balanced-economy progression through campaign and 100 projected Endless levels.
/// Rows contain level, income, cumulative income, available credits, wing-rate reserve,
/// main power, main rate, wing power, wing rate, next wing-power cost, next wing-rate cost,
/// followed by the 18 authored weapons' single-target theoretical DPS values.
#[wasm_bindgen]
pub fn studio_progression_curve() -> Vec<f64> {
    progression_curve()
}

#[wasm_bindgen]
pub fn studio_formation_count() -> u8 {
    FORMATION_SPECS.len() as u8
}

#[wasm_bindgen]
pub fn studio_formation_id(index: u8) -> String {
    FormationId::ALL
        .get(usize::from(index))
        .map_or_else(String::new, |formation| formation.as_str().to_owned())
}

#[wasm_bindgen]
pub fn studio_formation_name(index: u8) -> String {
    FormationId::ALL
        .get(usize::from(index))
        .and_then(|formation| formation_spec(*formation))
        .map_or_else(String::new, |spec| spec.name_zh.to_owned())
}

#[wasm_bindgen]
pub fn studio_element_count() -> u8 {
    ELEMENTS.len() as u8
}

#[wasm_bindgen]
pub fn studio_element_name(index: u8) -> String {
    ELEMENTS
        .get(usize::from(index))
        .map_or_else(String::new, |element| match element {
            Element::Thermal => "热能".to_owned(),
            Element::Cryo => "极寒".to_owned(),
            Element::Corrosive => "腐蚀".to_owned(),
            Element::Volt => "电弧".to_owned(),
            Element::Gravity => "引力".to_owned(),
            Element::Radiant => "辉光".to_owned(),
        })
}

#[wasm_bindgen]
pub fn studio_reaction_name(index: u8) -> String {
    match index {
        value if value == ReactionKind::ThermalShatter as u8 => "热裂".to_owned(),
        value if value == ReactionKind::VolatileMeltdown as u8 => "挥发熔解".to_owned(),
        value if value == ReactionKind::Superconduct as u8 => "超导".to_owned(),
        value if value == ReactionKind::ElectroCorrosion as u8 => "电蚀".to_owned(),
        value if value == ReactionKind::SingularitySpread as u8 => "奇点扩散".to_owned(),
        value if value == ReactionKind::RadiantOvercharge as u8 => "辉光过载".to_owned(),
        _ => String::new(),
    }
}

/// Builds the matrix by applying each pair through the same status/reaction engine used in combat.
#[wasm_bindgen]
pub fn studio_element_reaction_matrix() -> Vec<u8> {
    let mut matrix = Vec::with_capacity(ELEMENTS.len() * ELEMENTS.len());
    for first in ELEMENTS {
        for second in ELEMENTS {
            let mut states = ElementalStates::default();
            let _ = states.apply_with_application(
                1_000.0,
                1_000.0,
                100.0,
                StatusApplication::default_for(first),
                0,
            );
            let reactions = states.apply_with_application(
                1_000.0,
                1_000.0,
                100.0,
                StatusApplication::default_for(second),
                1,
            );
            matrix.push(reactions.get(0).map_or(u8::MAX, |event| event.kind as u8));
        }
    }
    matrix
}

pub(super) fn spawn_studio_custom_wave(
    world: &mut SimWorld,
    virus_roster: &[u8],
    enemy_count: u8,
    tier: u8,
    formation_index: u8,
) -> Result<(), String> {
    if virus_roster.is_empty() || virus_roster.len() > VirusId::ALL.len() {
        return Err("Custom wave roster must contain between 1 and 21 species".to_owned());
    }
    let mut roster = [None; 21];
    for (index, species_index) in virus_roster.iter().copied().enumerate() {
        let species = VirusId::ALL
            .get(usize::from(species_index))
            .copied()
            .ok_or_else(|| "Custom wave roster contains an unknown virus species".to_owned())?;
        if roster[..index].contains(&Some(species)) {
            return Err("Custom wave roster species must be unique".to_owned());
        }
        roster[index] = Some(species);
    }
    if !(1..=48).contains(&enemy_count) {
        return Err("Custom wave enemy count must be between 1 and 48".to_owned());
    }
    if !(1..=20).contains(&tier) {
        return Err("Custom wave tier must be between 1 and 20".to_owned());
    }
    let formation = FormationId::ALL
        .get(usize::from(formation_index))
        .copied()
        .ok_or_else(|| "Formation index must be between 0 and 35".to_owned())?;
    spawn_custom_wave(
        world,
        &roster,
        virus_roster.len(),
        enemy_count,
        tier,
        formation,
    )
}

fn progression_curve() -> Vec<f64> {
    let economy = EconomyCurve::default();
    let mut output =
        Vec::with_capacity(usize::from(STUDIO_PROGRESSION_LEVELS) * PROGRESSION_ROW_STRIDE);
    let mut credits = 0_u64;
    let mut wing_reserve = 0_u64;
    let mut wing_remainder = 0_u64;
    let mut cumulative_income = 0_u64;
    let mut levels = [1_u16; 4];

    for level in 1..=STUDIO_PROGRESSION_LEVELS {
        let income = economy.level_income(level);
        cumulative_income = cumulative_income.saturating_add(income);
        if level <= CAMPAIGN_LEVELS && levels[3] < UpgradeTrack::WingRate.max_level() {
            let numerator = income.saturating_mul(35).saturating_add(wing_remainder);
            let allocation = numerator / 100;
            wing_remainder = numerator % 100;
            wing_reserve = wing_reserve.saturating_add(allocation);
            credits = credits.saturating_add(income.saturating_sub(allocation));
            while let Some(cost) = economy.upgrade_cost(UpgradeTrack::WingRate, levels[3]) {
                if cost > wing_reserve {
                    break;
                }
                wing_reserve -= cost;
                levels[3] += 1;
            }
        } else {
            credits = credits.saturating_add(income);
        }

        loop {
            let next = [
                (UpgradeTrack::MainPower, 0),
                (UpgradeTrack::WingPower, 2),
                (UpgradeTrack::MainRate, 1),
            ]
            .into_iter()
            .find_map(|(track, slot)| {
                economy
                    .upgrade_cost(track, levels[slot])
                    .filter(|cost| *cost <= credits)
                    .map(|cost| (slot, cost))
            });
            let Some((slot, cost)) = next else {
                break;
            };
            credits -= cost;
            levels[slot] += 1;
        }

        let wing_rate = levels[3].clamp(1, u16::from(starsweep_combat::WEAPON_RATE_MAX));
        let wing_power = levels[2].clamp(1, starsweep_combat::WEAPON_POWER_MAX);
        let rate = u32::from(wing_rate - 1);
        let rate_damage = f64::from(
            10_000 + u32::from(starsweep_combat::WEAPON_RATE_DAMAGE_BONUS_BASIS_POINTS) * rate,
        ) / 10_000.0;
        let cadence_bonus_permille =
            u32::from(starsweep_combat::WEAPON_RATE_CADENCE_BASIS_POINTS) * rate / 10;
        let rate_permille = (1_000 + cadence_bonus_permille).min(4_000);

        output.extend_from_slice(&[
            f64::from(level),
            income as f64,
            cumulative_income as f64,
            credits as f64,
            wing_reserve as f64,
            f64::from(levels[0]),
            f64::from(levels[1]),
            f64::from(wing_power),
            f64::from(wing_rate),
            economy
                .upgrade_cost(UpgradeTrack::WingPower, levels[2])
                .unwrap_or_default() as f64,
            economy
                .upgrade_cost(UpgradeTrack::WingRate, levels[3])
                .unwrap_or_default() as f64,
        ]);
        for weapon in WeaponId::ALL.iter().copied() {
            let spec = weapon_spec(weapon);
            let dps = if level < spec.unlock_level {
                0.0
            } else {
                let cooldown = (u32::from(spec.cooldown_ticks) * 1_000 / rate_permille.max(1)) + 1;
                f64::from(spec.base_damage) * power_multiplier(wing_power) * rate_damage * 60.0
                    / f64::from(cooldown.max(1))
            };
            output.push(dps);
        }
    }
    output
}

/// Reports whether a weapon is unlocked for the authored scenario's effective campaign level.
#[wasm_bindgen]
pub fn studio_weapon_available(
    weapon_index: u8,
    level: u16,
    scenario: u8,
    boss_index: u8,
    tier: u8,
) -> bool {
    if !(1..=300).contains(&level) || scenario > SCENARIO_BOSS_ENCOUNTER {
        return false;
    }
    let Some(weapon) = WeaponId::ALL.get(usize::from(weapon_index)).copied() else {
        return false;
    };
    let run_level = if scenario == SCENARIO_BOSS_ENCOUNTER {
        let Some(boss) = BossId::ALL.get(usize::from(boss_index)).copied() else {
            return false;
        };
        let Some(spec) = boss_spec(boss) else {
            return false;
        };
        if !(1..=3).contains(&tier) {
            return false;
        }
        spec.unlock_level
            .saturating_add(u16::from(tier.saturating_sub(1)) * 100)
    } else {
        level
    };
    u32::from(weapon_spec(weapon).unlock_level) <= u32::from(run_level)
}

fn run_sample(
    seed: u32,
    level: u16,
    squad_size: u8,
    weapon_index: u8,
) -> Result<StudioSampleResult, String> {
    run_scenario_sample(
        seed,
        level,
        squad_size,
        weapon_index,
        ScenarioSetup {
            kind: SCENARIO_CAMPAIGN,
            boss_index: 0,
            virus_roster: &[0, 1],
            enemy_count: 12,
            tier: 1,
            formation_index: 0,
            boss_lineup: Vec::new(),
            relic_loadout: Vec::new(),
            ai_personalities: default_ai_personalities(squad_size),
        },
    )
}

fn run_scenario_sample(
    seed: u32,
    level: u16,
    squad_size: u8,
    weapon_index: u8,
    setup: ScenarioSetup<'_>,
) -> Result<StudioSampleResult, String> {
    let ScenarioSetup {
        kind: scenario,
        boss_index,
        virus_roster,
        enemy_count,
        tier,
        formation_index,
        boss_lineup: configured_boss_lineup,
        relic_loadout,
        ai_personalities: configured_personalities,
    } = setup;
    if !(1..=300).contains(&level) {
        return Err("Campaign level must be between 1 and 300".to_owned());
    }
    if !(1..=MAX_SHIPS as u8).contains(&squad_size) {
        return Err("Squad size must be between 1 and 10".to_owned());
    }
    if scenario > SCENARIO_BOSS_ENCOUNTER {
        return Err("Studio scenario must be campaign, custom wave, or Boss encounter".to_owned());
    }
    let maximum_tier = if scenario == SCENARIO_BOSS_ENCOUNTER {
        3
    } else {
        20
    };
    if !(1..=maximum_tier).contains(&tier) {
        return Err(format!(
            "Scenario tier must be between 1 and {maximum_tier}"
        ));
    }
    if !(1..=MAX_CUSTOM_WAVE_ENEMIES).contains(&enemy_count) {
        return Err("Custom wave enemy count must be between 1 and 48".to_owned());
    }
    let formation = FormationId::ALL
        .get(usize::from(formation_index))
        .copied()
        .ok_or_else(|| "Formation index must be between 0 and 35".to_owned())?;
    if virus_roster.is_empty() || virus_roster.len() > VirusId::ALL.len() {
        return Err("Custom wave roster must contain between 1 and 21 species".to_owned());
    }
    let mut validated_roster = [None; 21];
    for (index, species_index) in virus_roster.iter().copied().enumerate() {
        let species = VirusId::ALL
            .get(usize::from(species_index))
            .copied()
            .ok_or_else(|| "Custom wave roster contains an unknown virus species".to_owned())?;
        if validated_roster[..index].contains(&Some(species)) {
            return Err("Custom wave roster species must be unique".to_owned());
        }
        validated_roster[index] = Some(species);
    }
    let target_boss = if scenario == SCENARIO_BOSS_ENCOUNTER {
        Some(
            BossId::ALL
                .get(usize::from(boss_index))
                .copied()
                .ok_or_else(|| "Boss index must be between 0 and 19".to_owned())?,
        )
    } else {
        None
    };
    if scenario != SCENARIO_BOSS_ENCOUNTER && usize::from(boss_index) >= BossId::ALL.len() {
        return Err("Boss index must be between 0 and 19".to_owned());
    }
    let weapon = *WeaponId::ALL
        .get(usize::from(weapon_index))
        .ok_or_else(|| "Weapon index must be between 0 and 17".to_owned())?;

    if configured_boss_lineup.len() > MAX_BOSS_LINEUP {
        return Err("Boss lineup accepts at most 20 encounters".to_owned());
    }
    if scenario != SCENARIO_BOSS_ENCOUNTER && !configured_boss_lineup.is_empty() {
        return Err("A Boss lineup is only valid in the Boss encounter scenario".to_owned());
    }
    let boss_lineup = if scenario == SCENARIO_BOSS_ENCOUNTER {
        if configured_boss_lineup.is_empty() {
            vec![target_boss.expect("validated Boss scenario has a selected Boss")]
        } else {
            configured_boss_lineup
                .iter()
                .copied()
                .map(|index| {
                    BossId::ALL
                        .get(usize::from(index))
                        .copied()
                        .ok_or_else(|| "Boss lineup contains an unknown Boss".to_owned())
                })
                .collect::<Result<Vec<_>, _>>()?
        }
    } else {
        Vec::new()
    };
    if relic_loadout.len() > CAMPAIGN_RELIC_SLOTS {
        return Err(format!(
            "Campaign relic loadout accepts at most {CAMPAIGN_RELIC_SLOTS} relics"
        ));
    }
    let mut selected_relics = [false; starsweep_roguelike::RELIC_COUNT];
    let mut relics = Vec::with_capacity(relic_loadout.len());
    for relic_index in relic_loadout {
        let relic = RelicId::ALL
            .get(usize::from(relic_index))
            .copied()
            .ok_or_else(|| "Relic loadout contains an unknown relic".to_owned())?;
        if selected_relics[usize::from(relic_index)] {
            return Err("Campaign relic loadout cannot contain duplicates".to_owned());
        }
        selected_relics[usize::from(relic_index)] = true;
        relics.push(relic);
    }
    let personalities = resolve_ai_personalities(&configured_personalities, squad_size)?;

    let run_level = target_boss.and_then(boss_spec).map_or(level, |spec| {
        spec.unlock_level
            .saturating_add(u16::from(tier.saturating_sub(1)) * 100)
    });
    if u32::from(weapon_spec(weapon).unlock_level) > u32::from(run_level) {
        return Err("Selected weapon is locked at this campaign level".to_owned());
    }

    let mut world = if matches!(scenario, SCENARIO_CUSTOM_WAVE | SCENARIO_BOSS_ENCOUNTER) {
        SimWorld::new(seed)
    } else {
        let mode = RunMode::Campaign {
            level: u32::from(run_level),
        };
        SimWorld::with_run_mode(seed, mode).ok_or_else(|| "Campaign level is invalid".to_owned())?
    };
    let mut pilot = None;
    for slot in 0..squad_size {
        let wing_slot = usize::from(slot.saturating_sub(1));
        let wing_count = usize::from(squad_size.saturating_sub(1));
        let spread = wing_slot as f32 - (wing_count.saturating_sub(1) as f32 * 0.5);
        let ship = world
            .spawn_ship(ShipSpec {
                position: if slot == 0 {
                    Vec2::new(225.0, 660.0)
                } else {
                    Vec2::new(225.0 + spread * 38.0, 708.0)
                },
                main_power: 8,
                main_rate: 18,
                wing_power: 4,
                wing_rate: 6,
                pilot: slot == 0,
                ..ShipSpec::default()
            })
            .map_err(|_| "Unable to allocate campaign squad".to_owned())?;
        if slot == 0 {
            pilot = Some(ship);
        }
        if !world.configure_weapon_loadout(ship, weapon, None, [false; 2]) {
            return Err("Unable to configure selected campaign weapon".to_owned());
        }
    }
    let pilot = pilot.ok_or_else(|| "Campaign requires a pilot".to_owned())?;
    if !relics.is_empty() {
        world
            .unlock_campaign_relic_slots(relics.len() as u8)
            .map_err(|_| "Unable to unlock the selected campaign relic slots".to_owned())?;
        for (slot, relic) in relics.into_iter().enumerate() {
            world
                .equip_campaign_relic(slot, relic)
                .map_err(|_| "Unable to equip the selected campaign relic loadout".to_owned())?;
        }
    }
    if scenario == SCENARIO_CUSTOM_WAVE {
        spawn_custom_wave(
            &mut world,
            &validated_roster,
            virus_roster.len(),
            enemy_count,
            tier,
            formation,
        )?;
    }
    let mut boss_lineup_cursor = 0;
    let mut active_boss = None;
    let mut bosses_spawned = 0_u8;
    let mut bosses_cleared = 0_u8;
    if let Some(boss) = boss_lineup.first().copied() {
        spawn_studio_boss(&mut world, boss, tier)?;
        boss_lineup_cursor = 1;
        active_boss = Some(boss);
        bosses_spawned = 1;
    }
    let mut coordinator = SquadCoordinator::default();
    coordinator.issue(SquadCommand::FreeHunt);
    let mut clear_tick = 0;
    let mut terminal_tick = 0;
    let mut boss_encountered = false;
    let mut remaining_viruses = 0;
    let mut target_boss_encountered = false;
    let mut weapon_damage = [0.0; 18];
    let mut teammate_damage = [0.0; MAX_SHIPS];
    let mut pressure_samples = Vec::with_capacity(MAX_PRESSURE_SAMPLES);
    let mut live_targets = Vec::with_capacity(512);
    let mut removed_targets = Vec::with_capacity(64);
    record_pressure_sample(&world, 0, 0, &mut pressure_samples);

    for _ in 0..MAX_SAMPLE_TICKS {
        let perception = BattlefieldPerception::capture(&world);
        let decisions = coordinator.plan(&perception, &personalities);
        let mut input = FrameInput::default();
        let pilot_movement = if (world.tick() / 90) % 2 == 0 {
            Vec2::new(-1.0, 0.0)
        } else {
            Vec2::new(1.0, 0.0)
        };
        input.pilots[pilot.index()] = PilotInput {
            movement: MoveIntent::Axis(pilot_movement),
            fire: false,
            overdrive: world
                .overdrive_charge(pilot)
                .is_some_and(|charge| charge >= 1.0),
        };
        for (ship, decision) in perception
            .ships
            .iter()
            .filter(|ship| !ship.pilot)
            .zip(decisions.iter())
        {
            let slot = ship.id as usize;
            if slot < MAX_SHIPS {
                input.pilots[slot] = PilotInput {
                    movement: MoveIntent::Axis(decision.movement),
                    // The Studio measures the configured secondary weapon independently of
                    // the ship's main cannon so its damage can be attributed without estimates.
                    fire: false,
                    overdrive: false,
                };
            }
        }
        // Main-gun fire and overdrive are disabled for every slot in this measurement run;
        // all enemy damage events therefore belong to the configured secondary weapon.
        input.pilots[pilot.index()].overdrive = false;
        let result = world.step(input);
        terminal_tick = result.tick.min(u64::from(u32::MAX)) as u32;
        remaining_viruses = result.living_viruses as u32;
        let (tick_damage, tick_teammate_damage) = virus_damage_by_ship_for_tick(
            world.fx_events(),
            &world,
            &mut live_targets,
            &mut removed_targets,
        );
        weapon_damage[usize::from(weapon_index)] += tick_damage;
        for (total, damage) in teammate_damage.iter_mut().zip(tick_teammate_damage) {
            *total += damage;
        }
        if result.tick % u64::from(PRESSURE_SAMPLE_INTERVAL) == 0 {
            record_pressure_sample(
                &world,
                result.tick.min(u64::from(u32::MAX)) as u32,
                result.live_enemy_orbs.min(u32::MAX as usize) as u32,
                &mut pressure_samples,
            );
        }
        if scenario == SCENARIO_BOSS_ENCOUNTER {
            if active_boss.is_some_and(|boss| !world_has_boss(&world, boss)) {
                bosses_cleared = bosses_cleared.saturating_add(1);
                active_boss = None;
            }
            if active_boss.is_none() && boss_lineup_cursor < boss_lineup.len() {
                let boss = boss_lineup[boss_lineup_cursor];
                spawn_studio_boss(&mut world, boss, tier)?;
                boss_lineup_cursor += 1;
                bosses_spawned = bosses_spawned.saturating_add(1);
                active_boss = Some(boss);
            }
            target_boss_encountered |= active_boss == target_boss;
            boss_encountered |= bosses_spawned > 0;
            if active_boss.is_none() && boss_lineup_cursor == boss_lineup.len() {
                clear_tick = result.tick.min(u64::from(u32::MAX)) as u32;
                break;
            }
        }
        if let Some(state) = world.director_state() {
            boss_encountered |= state.effective_boss_count > 0;
            if level_is_cleared(result.living_viruses, state) {
                clear_tick = result.tick.min(u64::from(u32::MAX)) as u32;
                break;
            }
        } else if result.living_viruses == 0 {
            clear_tick = result.tick.min(u64::from(u32::MAX)) as u32;
            break;
        }
        if !boss_encountered {
            world.for_each_virus(|virus| boss_encountered |= virus.rank == EnemyRank::Boss);
        }
        if result.defeated {
            break;
        }
    }
    if pressure_samples
        .last()
        .is_none_or(|sample| sample.tick != terminal_tick)
    {
        let mut enemy_orbs = 0_u32;
        world.for_each_enemy_orb(|_| enemy_orbs = enemy_orbs.saturating_add(1));
        record_pressure_sample(&world, terminal_tick, enemy_orbs, &mut pressure_samples);
    }
    let pilot_survived = world
        .ship(pilot)
        .is_some_and(|ship| ship.hit_points > 0.0 && ship.lives > 0);

    Ok(StudioSampleResult {
        seed,
        level,
        squad_size,
        weapon_index,
        clear_tick,
        terminal_tick,
        state_hash: format!("{:016x}", world.state_hash()),
        eliminations: world.eliminations(),
        remaining_viruses,
        weapon_damage,
        teammate_damage,
        pressure_samples,
        boss_encountered,
        pilot_survived,
        target_boss_encountered,
        bosses_spawned,
        bosses_cleared,
    })
}

fn resolve_ai_personalities(
    configured: &[u8],
    squad_size: u8,
) -> Result<[AIPersonality; MAX_AI_SHIPS], String> {
    let ai_ship_count = usize::from(squad_size.saturating_sub(1));
    if !configured.is_empty() && configured.len() != ai_ship_count {
        return Err(format!(
            "AI personality list must contain exactly {ai_ship_count} entries"
        ));
    }
    let mut resolved = [AIPersonality::default(); MAX_AI_SHIPS];
    for (slot, personality) in resolved.iter_mut().take(ai_ship_count).enumerate() {
        let index = configured
            .get(slot)
            .copied()
            .unwrap_or(DEFAULT_AI_PERSONALITIES[slot]);
        *personality = *AI_PERSONALITIES
            .get(usize::from(index))
            .ok_or_else(|| "AI personality list contains an unknown personality".to_owned())?;
    }
    Ok(resolved)
}

fn spawn_studio_boss(world: &mut SimWorld, boss: BossId, tier: u8) -> Result<(), String> {
    let definition = boss_spec(boss).ok_or_else(|| "Unknown Boss in Studio lineup".to_owned())?;
    let tier_scale = 1.0 + 0.75 * f64::from(tier.saturating_sub(1));
    let mut body = VirusSpec::normal(definition.virus, Vec2::new(225.0, 250.0));
    body.rank = EnemyRank::Boss;
    body.radius = 42.0;
    body.hit_points = 2_000.0 * tier_scale;
    body.max_stagger = 900.0 * tier_scale;
    body.velocity = Vec2::ZERO;
    world
        .spawn_scripted_boss(boss, body)
        .map(|_| ())
        .map_err(|_| format!("Unable to spawn scripted Boss {}", definition.code))
}

fn record_pressure_sample(
    world: &SimWorld,
    tick: u32,
    enemy_orbs: u32,
    samples: &mut Vec<PressureSample>,
) {
    if samples.len() >= MAX_PRESSURE_SAMPLES {
        return;
    }
    let mut active_viruses = 0_u32;
    world.for_each_virus(|_| active_viruses = active_viruses.saturating_add(1));
    let director = world.director_state();
    let scheduled_enemies = director.map_or(0, |state| {
        state
            .remaining_planned_enemies
            .saturating_add(u32::from(state.spawn_queue_len))
            .saturating_add(u32::from(state.deferred_queue_len))
            .saturating_add(u32::from(state.in_flight_len))
    });
    samples.push(PressureSample {
        tick,
        active_viruses,
        enemy_orbs,
        scheduled_enemies,
        director_tension_permille: director.map(|state| state.tension_permille),
    });
}

fn virus_damage_by_ship_for_tick(
    events: &[FxEvent],
    world: &SimWorld,
    live_targets: &mut Vec<(Vec2, f32)>,
    removed_targets: &mut Vec<Vec2>,
) -> (f64, [f64; MAX_SHIPS]) {
    live_targets.clear();
    world.for_each_virus(|virus| {
        live_targets.push((virus.position, virus.radius));
        if virus.rank == EnemyRank::Boss {
            if let Some(hud) = world.boss_hud(virus.id) {
                live_targets.extend(
                    hud.parts
                        .into_iter()
                        .flatten()
                        .map(|part| (part.position, 12.0)),
                );
            }
        }
    });
    removed_targets.clear();
    removed_targets.extend(events.iter().filter_map(|event| {
        matches!(
            event.kind,
            FxKind::Destruction | FxKind::VirusDeath | FxKind::BossFinisher
        )
        .then_some(event.position)
    }));
    let mut total_damage = 0.0;
    let mut teammate_damage = [0.0; MAX_SHIPS];
    for event in events.iter().filter(|event| event.kind == FxKind::Hit) {
        let hit_virus = live_targets.iter().any(|(position, radius)| {
            (event.position - *position).length_squared() <= (radius + 2.0).powi(2)
        }) || removed_targets
            .iter()
            .any(|position| (event.position - *position).length_squared() <= 1.0);
        if !hit_virus {
            continue;
        }
        let damage = f64::from(event.magnitude.max(0.0));
        total_damage += damage;
        if let Some(ship_damage) = teammate_damage.get_mut(usize::from(event.variant)) {
            *ship_damage += damage;
        }
    }
    (total_damage, teammate_damage)
}

fn spawn_custom_wave(
    world: &mut SimWorld,
    roster: &[Option<VirusId>; 21],
    roster_len: usize,
    enemy_count: u8,
    tier: u8,
    formation: FormationId,
) -> Result<(), String> {
    let tier_scale = f64::from(tier);
    let rank = match tier {
        1 => EnemyRank::Normal,
        2..=4 => EnemyRank::Elite,
        _ => EnemyRank::MiniBoss,
    };
    for index in 0..enemy_count {
        let species = roster[usize::from(index) % roster_len]
            .ok_or_else(|| "Custom wave roster is incomplete".to_owned())?;
        let mut virus =
            VirusSpec::normal(species, formation_position(index, enemy_count, formation));
        virus.rank = rank;
        virus.radius = (14.0 + f32::from(tier) * 0.65).min(27.0);
        virus.hit_points = (30.0 + tier_scale * 14.0) * tier_scale;
        virus.shield = if species == VirusId::Shield {
            (20.0 + tier_scale * 12.0) * tier_scale
        } else {
            tier_scale * 3.0
        };
        virus.max_stagger = virus.hit_points * 0.25;
        virus.armor = (f64::from(tier.saturating_sub(1)) * 0.025).min(0.45);
        virus.contact_damage = 0.5 + tier_scale * 0.25;
        virus.velocity = Vec2::new(
            (index % 3) as f32 * 12.0 - 12.0,
            8.0 + f32::from(tier) * 3.0,
        );
        world
            .spawn_virus(virus)
            .map_err(|_| "Unable to allocate all custom wave enemies".to_owned())?;
    }
    Ok(())
}

fn formation_position(index: u8, count: u8, formation: FormationId) -> Vec2 {
    let spec = formation_spec(formation).expect("all stable formation IDs have a spec");
    let count = f32::from(count.max(1));
    let progress = (f32::from(index) + 0.5) / count;
    let centered = progress - 0.5;
    let variant = f32::from(spec.variant.saturating_sub(1));
    let slot = f32::from(index);
    let (x, y) = match spec.family {
        FormationFamily::ArrowAssault => {
            let x = 225.0 + centered * (125.0 + variant * 4.0);
            let depth = match spec.variant {
                1 => centered.abs() * 74.0,
                2 => f32::from(index % 2) * 26.0,
                3 => centered.abs().powi(2) * 90.0,
                4 => f32::from(index % 2) * 22.0,
                5 => f32::from(index % 4) * 14.0,
                _ => progress * 76.0,
            };
            (x, 44.0 + depth)
        }
        FormationFamily::WingEncirclement => {
            let side = if index % 2 == 0 { -1.0 } else { 1.0 };
            let wing = ((slot / 2.0).floor() + 0.5) / (count * 0.5).max(1.0);
            match spec.variant {
                1 => (225.0 + side * (58.0 + wing * 112.0), 48.0 + wing * 94.0),
                2 => (225.0 + side * (80.0 + wing * 135.0), 32.0 + wing * 90.0),
                3 => (
                    225.0 + side * (68.0 + wing * 112.0) * (1.0 - wing * 0.25),
                    42.0 + wing * 130.0,
                ),
                4 => {
                    let angle = progress * core::f32::consts::PI;
                    (225.0 + angle.cos() * 142.0, 74.0 + angle.sin() * 94.0)
                }
                5 => (225.0 + side * (104.0 + wing * 98.0), 35.0 + wing * 60.0),
                _ => (
                    225.0 + side * (52.0 + wing * 145.0),
                    50.0 + (wing * 4.0 + side).sin().abs() * 104.0,
                ),
            }
        }
        FormationFamily::GeometricFront => {
            let columns = count.sqrt().ceil().max(1.0);
            let column = slot % columns;
            let row = (slot / columns).floor();
            let grid_x = column - (columns - 1.0) * 0.5;
            let grid_y = row - ((count / columns).ceil() - 1.0) * 0.5;
            match spec.variant {
                1 => (225.0 + centered * 278.0, 62.0 + row * 7.0),
                2 => (225.0 + (column % 2.0 - 0.5) * 32.0, 45.0 + row * 38.0),
                3 => (
                    225.0 + grid_x * 54.0,
                    58.0 + (grid_x.abs() + grid_y.abs()) * 18.0,
                ),
                4 => (
                    225.0 + (grid_x + row.rem_euclid(2.0) * 0.25) * 58.0,
                    48.0 + row * 34.0,
                ),
                5 => (
                    225.0 + grid_x * 58.0,
                    44.0 + (grid_x.abs() * 24.0) + row * 16.0,
                ),
                _ => (225.0 + centered * 272.0, 54.0 + centered.powi(2) * 112.0),
            }
        }
        FormationFamily::EscortCoordination => {
            let angle = progress * core::f32::consts::TAU;
            let radius = 55.0 + variant * 8.0;
            match spec.variant {
                1 => (
                    225.0 + centered * 195.0,
                    if index == 0 { 44.0 } else { 84.0 },
                ),
                2 => (
                    225.0 + angle.cos() * radius,
                    96.0 + angle.sin() * radius * 0.55,
                ),
                3 => (225.0 + centered * 220.0, 54.0 + (slot % 2.0) * 44.0),
                4 => (225.0 + centered * 180.0, 42.0 + (slot % 2.0) * 76.0),
                5 => (225.0 + centered * 208.0, 62.0 + (slot % 3.0) * 28.0),
                _ => (225.0 + angle.cos() * 118.0, 92.0 + angle.sin() * 48.0),
            }
        }
        FormationFamily::BulletCruise => {
            let angle = progress * core::f32::consts::TAU;
            match spec.variant {
                1 => (225.0 + centered * 280.0, 42.0 + variant * 3.0),
                2 => (
                    225.0 + angle.sin() * 136.0,
                    96.0 + angle.sin() * angle.cos() * 82.0,
                ),
                3 => (225.0 + centered * 220.0, 58.0 + (slot % 2.0) * 5.0),
                4 => (225.0 + centered * 225.0, 40.0 + progress * 116.0),
                5 => (225.0 + angle.cos() * 116.0, 88.0 + angle.sin() * 56.0),
                _ => (225.0 + centered * 258.0, 50.0 + (slot % 3.0) * 30.0),
            }
        }
        FormationFamily::BossProcession => {
            let angle = progress * core::f32::consts::TAU;
            let radius = 46.0 + (variant % 3.0) * 19.0;
            match spec.variant {
                1 => (
                    225.0 + centered * 168.0,
                    if index == 0 { 48.0 } else { 82.0 },
                ),
                2 => (
                    225.0 + if index % 2 == 0 { -96.0 } else { 96.0 },
                    56.0 + (slot / 2.0).floor() * 30.0,
                ),
                3 => (
                    225.0 + angle.sin() * radius,
                    104.0 + angle.cos() * radius * 0.58,
                ),
                4 => {
                    let phase_angle = angle + 0.28;
                    (
                        225.0 + phase_angle.cos() * radius,
                        104.0 + phase_angle.sin() * radius * 0.58,
                    )
                }
                5 => (225.0 + centered * 244.0, 44.0 + (slot % 3.0) * 36.0),
                _ => (225.0 + centered * 224.0, 62.0 + centered.abs() * 70.0),
            }
        }
    };
    Vec2::new(x.clamp(24.0, 426.0), y.clamp(24.0, 0.45 * 800.0 - 1.0))
}

fn world_has_boss(world: &SimWorld, target: BossId) -> bool {
    let mut found = false;
    world.for_each_virus(|virus| {
        if world
            .boss_hud(virus.id)
            .is_some_and(|hud| hud.boss == target)
        {
            found = true;
        }
    });
    found
}

fn level_is_cleared(living_viruses: usize, state: starsweep_core::DirectorState) -> bool {
    living_viruses == 0
        && state.remaining_planned_enemies == 0
        && state.remaining_wave_budget == 0
        && state.spawn_queue_len == 0
        && state.deferred_queue_len == 0
        && state.in_flight_len == 0
        && state.effective_boss_count == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(
        kind: u8,
        boss_index: u8,
        virus_roster: &'static [u8],
        enemy_count: u8,
        tier: u8,
    ) -> ScenarioSetup<'static> {
        ScenarioSetup {
            kind,
            boss_index,
            virus_roster,
            enemy_count,
            tier,
            formation_index: 0,
            boss_lineup: Vec::new(),
            relic_loadout: Vec::new(),
            ai_personalities: Vec::new(),
        }
    }

    #[test]
    fn studio_samples_validate_configuration_and_reject_locked_weapons() {
        assert!(run_sample(1, 0, 1, 0).is_err());
        assert!(run_sample(1, 301, 1, 0).is_err());
        assert!(run_sample(1, 1, 0, 0).is_err());
        assert!(run_sample(1, 1, 1, 18).is_err());
        assert!(run_sample(1, 1, 1, 2).is_err());
    }

    #[test]
    fn studio_weapon_comparison_skips_only_weapons_unavailable_to_the_scenario() {
        assert!(studio_weapon_available(0, 1, SCENARIO_CAMPAIGN, 0, 1));
        assert!(!studio_weapon_available(17, 1, SCENARIO_CAMPAIGN, 0, 1));
        assert!(!studio_weapon_available(18, 300, SCENARIO_CAMPAIGN, 0, 1));
        assert!(!studio_weapon_available(
            17,
            179,
            SCENARIO_CUSTOM_WAVE,
            0,
            1
        ));
        assert!(studio_weapon_available(17, 180, SCENARIO_CUSTOM_WAVE, 0, 1));
        assert!(studio_weapon_available(0, 300, SCENARIO_CUSTOM_WAVE, 0, 1));
        assert!(studio_weapon_available(
            17,
            300,
            SCENARIO_BOSS_ENCOUNTER,
            19,
            3
        ));
        assert!(!studio_weapon_available(
            0,
            300,
            SCENARIO_BOSS_ENCOUNTER,
            20,
            3
        ));
        assert!(!studio_weapon_available(
            0,
            300,
            SCENARIO_BOSS_ENCOUNTER,
            19,
            4
        ));
    }

    #[test]
    fn progression_curve_uses_balanced_economy_milestones_and_authored_weapon_stats() {
        let curve = progression_curve();
        assert_eq!(
            curve.len(),
            usize::from(STUDIO_PROGRESSION_LEVELS) * PROGRESSION_ROW_STRIDE
        );
        let row = |level: u16| {
            let start = usize::from(level - 1) * PROGRESSION_ROW_STRIDE;
            &curve[start..start + PROGRESSION_ROW_STRIDE]
        };
        assert_eq!(row(1)[0], 1.0);
        assert_eq!(row(1)[1], EconomyCurve::default().level_income(1) as f64);
        assert_eq!(row(150)[8], 22.0);
        assert_eq!(row(240)[8], 32.0);
        assert_eq!(row(295)[8], 36.0);
        assert_eq!(row(400)[8], 36.0);
        assert!(row(1)[11] > 0.0);
        assert_eq!(row(9)[11 + 2], 0.0);
        assert!(row(10)[11 + 2] > 0.0);
        assert!(row(300)[11 + 17] > 0.0);
        assert!(row(400)[2] > row(300)[2]);
    }

    #[test]
    fn elemental_matrix_is_materialized_by_the_authoritative_reaction_engine() {
        let matrix = studio_element_reaction_matrix();
        assert_eq!(matrix.len(), 36);
        let at = |first: usize, second: usize| matrix[first * 6 + second];
        assert_eq!(at(0, 1), ReactionKind::ThermalShatter as u8);
        assert_eq!(at(0, 2), ReactionKind::VolatileMeltdown as u8);
        assert_eq!(at(1, 3), ReactionKind::Superconduct as u8);
        assert_eq!(at(2, 3), ReactionKind::ElectroCorrosion as u8);
        for element in [0, 1, 2, 3, 5] {
            assert_eq!(at(4, element), ReactionKind::SingularitySpread as u8);
            assert_eq!(at(element, 4), ReactionKind::SingularitySpread as u8);
        }
        assert_eq!(at(5, 0), ReactionKind::RadiantOvercharge as u8);
        assert_eq!(at(0, 5), ReactionKind::RadiantOvercharge as u8);
        assert_eq!(at(1, 5), u8::MAX);
    }

    #[test]
    fn repeated_studio_sample_has_a_deterministic_end_hash() {
        let first = run_sample(0xA11C_E001, 5, 2, 0).unwrap();
        let repeated = run_sample(0xA11C_E001, 5, 2, 0).unwrap();
        assert_eq!(first.state_hash, repeated.state_hash);
        assert_eq!(first.clear_tick, repeated.clear_tick);
        assert_eq!(first.terminal_tick, repeated.terminal_tick);
        assert_eq!(first.eliminations, repeated.eliminations);
        assert_eq!(first.weapon_damage, repeated.weapon_damage);
        assert_eq!(
            first.pressure_samples.len(),
            repeated.pressure_samples.len()
        );
        assert!(first.pressure_samples.len() <= MAX_PRESSURE_SAMPLES);
        assert_eq!(
            first.pressure_samples.last().unwrap().tick,
            first.terminal_tick
        );
    }

    #[test]
    fn solo_studio_sample_uses_the_pilot_weapon_in_live_campaign_combat() {
        let sample = run_sample(0xA11C_E002, 1, 1, 0).unwrap();
        assert!(
            sample.eliminations > 0,
            "the configured secondary weapon must defeat a campaign enemy"
        );
        assert!(sample.weapon_damage[0] > 0.0);
        assert!(sample
            .weapon_damage
            .iter()
            .enumerate()
            .all(|(index, damage)| index == 0 || *damage == 0.0));
        assert!(sample.terminal_tick > 0);
        assert_eq!(sample.pressure_samples.first().unwrap().tick, 0);
        assert!(sample
            .pressure_samples
            .iter()
            .any(|point| { point.active_viruses > 0 || point.scheduled_enemies > 0 }));
    }

    #[test]
    fn custom_wave_spawns_only_the_selected_roster_with_tiered_enemy_ranks() {
        let mut world = SimWorld::new(77);
        let mut roster = [None; 21];
        roster[0] = Some(VirusId::Fast);
        roster[1] = Some(VirusId::Shield);
        spawn_custom_wave(&mut world, &roster, 2, 6, 5, FormationId::ArrowVPoint).unwrap();
        let mut count = 0;
        let mut species = Vec::new();
        let mut ranks = Vec::new();
        world.for_each_virus(|virus| {
            count += 1;
            species.push(virus.kind);
            ranks.push(virus.rank);
        });
        assert_eq!(count, 6);
        assert!(species
            .iter()
            .all(|kind| matches!(kind, VirusId::Fast | VirusId::Shield)));
        assert!(ranks.iter().all(|rank| *rank == EnemyRank::MiniBoss));
    }

    #[test]
    fn custom_wave_rejects_rosters_larger_than_the_species_table_without_panicking() {
        let oversized_roster = vec![0; VirusId::ALL.len() + 1];
        let result = spawn_studio_custom_wave(&mut SimWorld::new(79), &oversized_roster, 1, 1, 0);
        assert!(result.is_err());
    }

    #[test]
    fn all_authored_formations_create_bounded_deterministic_wave_positions() {
        use std::collections::HashSet;

        let mut signatures = HashSet::new();
        for formation in FormationId::ALL.iter().copied() {
            let mut world = SimWorld::new(77);
            spawn_studio_custom_wave(&mut world, &[0, 1], 12, 3, formation as u8).unwrap();
            let mut positions = Vec::new();
            world.for_each_virus(|virus| {
                assert!(virus.position.is_finite());
                assert!((24.0..=426.0).contains(&virus.position.x));
                assert!((24.0..360.0).contains(&virus.position.y));
                positions.push((virus.position.x.to_bits(), virus.position.y.to_bits()));
            });
            positions.sort_unstable();
            assert_eq!(positions.len(), 12);
            signatures.insert(positions);
        }
        assert_eq!(signatures.len(), FormationId::ALL.len());
        assert!(spawn_studio_custom_wave(&mut SimWorld::new(78), &[0], 1, 1, 36).is_err());
    }

    #[test]
    fn custom_wave_scenario_reports_authoritative_simulation_results() {
        let sample = run_scenario_sample(
            0xA11C_E003,
            1,
            2,
            0,
            setup(SCENARIO_CUSTOM_WAVE, 0, &[0, 1], 6, 1),
        )
        .unwrap();
        assert!(!sample.boss_encountered);
        assert!(!sample.target_boss_encountered);
        assert!(sample.eliminations > 0);
    }

    #[test]
    fn custom_wave_scenario_accepts_a_late_weapon_at_its_selected_unlock_level() {
        let sample = run_scenario_sample(
            0xA11C_E004,
            180,
            1,
            17,
            setup(SCENARIO_CUSTOM_WAVE, 0, &[0], 1, 1),
        )
        .unwrap();
        assert_eq!(sample.level, 180);
        assert_eq!(sample.weapon_index, 17);
    }

    #[test]
    fn selected_boss_scenario_runs_the_campaign_director_boss_script() {
        let sample = run_scenario_sample(
            0xA11C_E004,
            5,
            4,
            0,
            setup(SCENARIO_BOSS_ENCOUNTER, 0, &[0, 1], 12, 1),
        )
        .unwrap();
        assert!(sample.boss_encountered);
        assert!(sample.target_boss_encountered);
    }

    #[test]
    fn custom_scenario_rejects_invalid_tiers_and_rosters() {
        assert!(
            run_scenario_sample(1, 1, 1, 0, setup(SCENARIO_CUSTOM_WAVE, 0, &[21], 1, 1)).is_err()
        );
        assert!(
            run_scenario_sample(1, 1, 1, 0, setup(SCENARIO_CUSTOM_WAVE, 0, &[], 1, 1)).is_err()
        );
        assert!(
            run_scenario_sample(1, 1, 1, 0, setup(SCENARIO_CUSTOM_WAVE, 0, &[0], 49, 1)).is_err()
        );
        assert!(
            run_scenario_sample(1, 1, 1, 0, setup(SCENARIO_CUSTOM_WAVE, 0, &[0], 1, 21)).is_err()
        );
        assert!(
            run_scenario_sample(1, 1, 1, 0, setup(SCENARIO_BOSS_ENCOUNTER, 20, &[0], 1, 1))
                .is_err()
        );
        assert!(
            run_scenario_sample(1, 1, 1, 0, setup(SCENARIO_BOSS_ENCOUNTER, 0, &[0], 1, 4)).is_err()
        );
    }
}
