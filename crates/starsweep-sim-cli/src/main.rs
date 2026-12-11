use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use rayon::prelude::*;
use starsweep_ai::{
    AIPersonality, BattlefieldPerception, PilotDecision, SquadCommand, SquadCoordinator,
    TacticalRole,
};
use starsweep_combat::{fusion_for, power_multiplier, FusionSpec, WEAPON_FUSIONS};
use starsweep_content::{
    boss_at_level, virus_spec, BossId, VirusId, VirusRole, WeaponId, BOSS_SPECS,
};
use starsweep_core::{
    DirectorEvent, DirectorState, EnemyOrbSpec, EnemyRank, FrameInput, MoveIntent, PilotInput,
    ProjectileSpec, ShipSpec, SimWorld, Vec2, VirusSpec, ARENA_H,
};
use starsweep_economy::{EconomyCurve, UpgradeTrack, CAMPAIGN_LEVELS};

const CAMPAIGN_SAMPLE_TICKS: usize = 9_000;
// The balance sample models a fresh account's default 2-ship capacity. Larger
// squads are exercised separately by the AI and weapon-contribution benches.
const CAMPAIGN_SQUAD_SHIPS: usize = 2;
const MAX_WEAPON_CONTRIBUTION_RATIO: f64 = 1.35;
const WEAPON_CONTRIBUTION_TEAM_SHIPS: usize = 6;
// A 60-second live-fire window still observes multiple full cycles of the
// slowest weapon fields. Every rate and all three seeds remain independently
// simulated. Each weapon's low, middle, and high rates also get an exact
// same-seed replay witness, while campaign outcomes retain full sample-by-
// sample deterministic replay coverage below.
const WEAPON_RATE_TICKS: usize = 3_600;
const WEAPON_RATE_DETERMINISM_LEVELS: [u8; 3] = [1, 18, 36];
const WEAPON_CONTRIBUTION_TICKS: usize = 3_600;
const WEAPON_BOSS_SETUP_TICKS: usize = 1_500;
const WEAPON_BOSS_MEASUREMENT_TICKS: usize = 3_600;
const NORMAL_CLEAR_P50_SECONDS: (f64, f64) = (30.0, 110.0);
const BOSS_CLEAR_P50_SECONDS: (f64, f64) = (55.0, 150.0);
const NORMAL_WALL_CLEAR_SECONDS: (f64, f64) = (45.0, 110.0);
const BOSS_WALL_CLEAR_SECONDS: (f64, f64) = (55.0, 150.0);
const WEAPON_RATE_SEEDS: [u32; 3] = [0xA11C_E001, 0xA11C_E002, 0xA11C_E003];
const WEAPON_CONTRIBUTION_SEEDS: [u32; 3] = [0xC0A7_0001, 0xC0A7_0002, 0xC0A7_0003];
const BOSS_FIRST_SHOW_LEVELS: [u16; 20] = [
    5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 85, 90, 95, 100,
];
const CAMPAIGN_WALL_LEVELS: [u16; 12] = [47, 55, 62, 90, 100, 120, 150, 180, 200, 250, 295, 300];
const AI_RESCUE_RANGE: f32 = 52.0;
const AI_MIN_SHIP_SPACING: f32 = 68.0;
const AI_BENCH_START_POSITIONS: [Vec2; 10] = [
    Vec2::new(225.0, 700.0),
    Vec2::new(135.0, 700.0),
    Vec2::new(315.0, 700.0),
    Vec2::new(45.0, 610.0),
    Vec2::new(135.0, 610.0),
    Vec2::new(225.0, 610.0),
    Vec2::new(315.0, 610.0),
    Vec2::new(405.0, 610.0),
    Vec2::new(135.0, 520.0),
    Vec2::new(315.0, 520.0),
];
const CAMPAIGN_SEEDS: [u32; 3] = [0x51A7_0001, 0x51A7_0002, 0x51A7_0003];
const CAMPAIGN_SAMPLES: [u16; 32] = [
    1, 5, 10, 15, 20, 25, 30, 35, 40, 45, 47, 50, 55, 60, 62, 65, 70, 75, 80, 85, 90, 95, 100, 120,
    150, 180, 200, 250, 295, 300, 350, 400,
];
const CAMPAIGN_FINALE_LEVELS: [u16; 3] = [300, 400, 500];
const PERF_MEAN_BUDGET_MS: f64 = 1.2;
const PERF_P99_BUDGET_MS: f64 = 2.5;

#[derive(Clone, Copy, Debug, PartialEq)]
struct EncounterMeasurement {
    damage_per_second: f64,
    target_damage: f64,
    allied_damage_taken: f64,
    utility_ticks: u64,
    final_hash: u64,
}

impl EncounterMeasurement {
    fn effectiveness(self, elapsed_seconds: f64) -> f64 {
        if self.damage_per_second > 0.01 {
            self.damage_per_second
        } else if elapsed_seconds > 0.0 {
            self.utility_ticks as f64 / elapsed_seconds
        } else {
            0.0
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct RateRegression {
    seed_index: usize,
    previous_rate: u8,
    current_rate: u8,
    previous_effectiveness: f64,
    current_effectiveness: f64,
}

fn first_rate_regression(effectiveness_by_rate: &[Vec<f64>]) -> Option<RateRegression> {
    let seed_count = effectiveness_by_rate.first()?.len();
    for seed_index in 0..seed_count {
        for (rate_index, adjacent_rates) in effectiveness_by_rate.windows(2).enumerate() {
            let previous = adjacent_rates[0][seed_index];
            let current = adjacent_rates[1][seed_index];
            if current + 1.0e-9 < previous {
                return Some(RateRegression {
                    seed_index,
                    previous_rate: rate_index as u8 + 1,
                    current_rate: rate_index as u8 + 2,
                    previous_effectiveness: previous,
                    current_effectiveness: current,
                });
            }
        }
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct WeaponMatrixRow {
    boss: BossId,
    weapon: WeaponId,
    evolution_name: &'static str,
    base: BossEncounterMeasurement,
    evolved: BossEncounterMeasurement,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct FusionMatrixRow {
    boss: BossId,
    spec: &'static FusionSpec,
    measurement: BossEncounterMeasurement,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct BossEncounterMeasurement {
    health_damage: f64,
    shield_damage: f64,
    damage_per_second: f64,
    stagger_damage: f64,
    stagger_breaks: u16,
    part_damage: f64,
    parts_broken: u8,
    health_cleared_ratio: f64,
    elapsed_ticks: usize,
    kill_ticks: Option<usize>,
    final_hash: u64,
}

impl BossEncounterMeasurement {
    fn target_damage(self) -> f64 {
        self.health_damage + self.shield_damage
    }

    fn performed_work(self) -> bool {
        self.target_damage() > 0.01
            || self.stagger_damage > 0.01
            || self.part_damage > 0.01
            || self.kill_ticks.is_some()
    }
}

fn boss_matrix_effectiveness_per_second(measurement: BossEncounterMeasurement) -> f64 {
    let elapsed_seconds = measurement.elapsed_ticks.max(1) as f64 / 60.0;
    (measurement.target_damage() + measurement.stagger_damage + measurement.part_damage)
        / elapsed_seconds
}

fn boss_evolution_preserves_or_improves_outcome(
    base: BossEncounterMeasurement,
    evolved: BossEncounterMeasurement,
) -> bool {
    let evolved_kills_no_later = match (base.kill_ticks, evolved.kill_ticks) {
        (Some(base_kill), Some(evolved_kill)) => evolved_kill <= base_kill,
        (Some(_), None) => false,
        _ => true,
    };
    boss_matrix_effectiveness_per_second(evolved) + 1.0e-9
        >= boss_matrix_effectiveness_per_second(base)
        && evolved_kills_no_later
}

struct WeaponMatrixMeasurements {
    weapons: Vec<WeaponMatrixRow>,
    fusions: Vec<FusionMatrixRow>,
    failures: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct WeaponContribution {
    weapon: WeaponId,
    /// Average per-carrier output from the matched all-six-carrier encounter.
    marginal_objective: f64,
    /// Raw paired objective delta for the matched six-ship squad.
    shared_objective: f64,
    team_damage: f64,
    allied_damage_prevented: f64,
    control_ticks: u64,
    final_hash: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ContributionSpread {
    minimum_weapon: WeaponId,
    minimum: f64,
    maximum_weapon: WeaponId,
    maximum: f64,
}

impl ContributionSpread {
    fn ratio(self) -> f64 {
        self.maximum / self.minimum
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_else(|| "help".to_owned());
    let result = match command.as_str() {
        "balance-gate" => balance_gate(),
        "weapon-contribution-audit" => weapon_contribution_audit(),
        "weapon-matrix" => weapon_matrix(),
        "econ-audit" => econ_audit(),
        "ai-bench" => ai_bench(),
        "perf-bench" => perf_bench(),
        "campaign-scan" => campaign_scan(),
        "trace-one" => trace_one(),
        "help" | "--help" | "-h" => {
            print_help();
            Ok(())
        }
        _ => Err(format!("unknown command `{command}`")),
    };
    if let Err(error) = result {
        eprintln!("FAIL {error}");
        std::process::exit(1);
    }
}

fn print_help() {
    println!(
        "StarSweep simulation diagnostics\n\nCommands:\n  balance-gate             Check weapon progression and sampled campaign outcomes\n  weapon-contribution-audit Measure the paired 18-weapon fixed-squad contribution matrix\n  weapon-matrix             Measure all weapon emissions at 36 rate levels\n  econ-audit                Simulate four upgrade purchasing strategies through L300\n  ai-bench                  Benchmark squad planner latency and decision bounds\n  perf-bench                Measure fixed-tick campaign simulation throughput"
    );
}

fn encounter_loadout(
    primary: WeaponId,
    support: Option<WeaponId>,
    evolved: [bool; 2],
    rate_level: u8,
    seed: u32,
    ticks: usize,
) -> Result<EncounterMeasurement, String> {
    let spec = starsweep_content::weapon_spec(primary);
    let target_distance = match primary {
        WeaponId::W15HolyWard => 72.0,
        WeaponId::W17Blade => 90.0,
        _ => (spec.range * 0.7).clamp(48.0, 330.0),
    };
    let target_position = Vec2::new(225.0, 320.0);
    let mut world = SimWorld::new(seed);
    let ship = world
        .spawn_ship(ShipSpec {
            position: Vec2::new(225.0, target_position.y + target_distance),
            wing_power: 12,
            wing_rate: rate_level,
            ..ShipSpec::default()
        })
        .map_err(|error| format!("weapon test ship spawn failed: {error:?}"))?;
    if !world.configure_weapon_loadout(ship, primary, support, evolved) {
        return Err(format!(
            "{} + {:?} could not be equipped in test encounter",
            primary, support
        ));
    }
    // Place one durable target in the upper virus arena within each weapon's
    // authored reach so short-range area tools and long-range precision tools
    // receive a valid firing opportunity in the same single-target encounter.
    let target = world
        .spawn_virus(VirusSpec {
            position: target_position,
            hit_points: 1_000_000_000.0,
            radius: 30.0,
            // Rate comparisons need a stationary target. Letting it drift
            // through the arena changes area overlap and ricochet timing as
            // cadence changes, which mixes target movement into the upgrade
            // measurement.
            velocity: Vec2::ZERO,
            ..VirusSpec::normal(VirusId::Normal, Vec2::ZERO)
        })
        .map_err(|error| {
            format!(
                "{} weapon test target at ({:.1}, {:.1}) spawn failed: {error:?}",
                primary.as_str(),
                target_position.x,
                target_position.y
            )
        })?;
    let mut previous_hp = 1_000_000_000.0;
    let mut previous_position = target_position;
    let mut damage = 0.0;
    let mut utility_ticks = 0_u64;
    for _ in 0..ticks {
        // Main-gun fire is disabled here so the measured result belongs to
        // the selected secondary weapon alone.
        world.step(FrameInput::IDLE);
        if let Some(view) = world.virus(target) {
            let actual_damage = (previous_hp - view.hit_points).max(0.0);
            damage += actual_damage;
            previous_hp = view.hit_points;
            let distance = (view.position - previous_position).length();
            let expected_distance = view.velocity.length() / 60.0;
            if expected_distance > 0.0 && distance < expected_distance * 0.8 {
                utility_ticks = utility_ticks.saturating_add(1);
            }
            previous_position = view.position;
        }
    }
    let elapsed_seconds = ticks as f64 / 60.0;
    Ok(EncounterMeasurement {
        damage_per_second: if elapsed_seconds > 0.0 {
            damage / elapsed_seconds
        } else {
            0.0
        },
        target_damage: damage,
        allied_damage_taken: 0.0,
        utility_ticks,
        final_hash: world.state_hash(),
    })
}

fn matrix_boss_for_level(level: u16) -> Option<BossId> {
    if let Some(spec) = boss_at_level(level) {
        return Some(spec.id);
    }
    let encounter = usize::from(level.saturating_div(5).saturating_sub(1));
    BOSS_SPECS
        .get(encounter % BOSS_SPECS.len())
        .map(|spec| spec.id)
}

fn matrix_encounter_level(primary: WeaponId, support: Option<WeaponId>) -> u16 {
    let primary_unlock = starsweep_content::weapon_spec(primary).unlock_level;
    let unlock_level = support.map_or(primary_unlock, |support| {
        primary_unlock.max(starsweep_content::weapon_spec(support).unlock_level)
    });
    unlock_level.max(5).div_ceil(5) * 5
}

fn matrix_weapon_distance(weapon: WeaponId) -> f32 {
    match weapon {
        // Keep these attacks inside a boss-sized target envelope. Long-range
        // weapon specs otherwise let nearby campaign adds win the target
        // selector before a nuke, missile, or bubble reaches its authored
        // boss test subject.
        WeaponId::W04HomingMissile | WeaponId::W12Bubble | WeaponId::W18Nuke => 110.0,
        WeaponId::W15HolyWard => 72.0,
        WeaponId::W17Blade => 90.0,
        _ => (starsweep_content::weapon_spec(weapon).range * 0.7).clamp(48.0, 330.0),
    }
}

fn find_campaign_boss(world: &SimWorld, boss: BossId) -> Option<starsweep_core::EntityId> {
    let mut candidates = Vec::new();
    world.for_each_virus(|virus| {
        if virus.rank == EnemyRank::Boss {
            candidates.push(virus.id);
        }
    });
    candidates
        .into_iter()
        .find(|id| world.boss_hud(*id).is_some_and(|hud| hud.boss == boss))
}

fn boss_encounter_loadout(
    primary: WeaponId,
    support: Option<WeaponId>,
    evolved: [bool; 2],
    seed: u32,
    ticks: usize,
) -> Result<(BossId, BossEncounterMeasurement), String> {
    let level = matrix_encounter_level(primary, support);
    let boss = matrix_boss_for_level(level)
        .ok_or_else(|| format!("no authored Boss encounter is available at L{level}"))?;
    let mut world = SimWorld::with_run_mode(
        seed,
        starsweep_core::RunMode::Campaign {
            level: u32::from(level),
        },
    )
    .ok_or_else(|| format!("could not create a campaign Boss encounter at L{level}"))?;
    let ship = world
        .spawn_ship(ShipSpec {
            position: Vec2::new(225.0, 700.0),
            hit_points: 10_000.0,
            lives: 10,
            // The primary cannon is used only to clear the campaign setup
            // wave before the boss-only subweapon trial starts. Measurement
            // ticks leave `fire` false, so this fixture power never enters
            // weapon attribution.
            main_power: 100,
            main_rate: 120,
            wing_power: 12,
            wing_rate: 36,
            ..ShipSpec::default()
        })
        .map_err(|error| format!("Boss matrix ship spawn failed: {error:?}"))?;

    let mut boss_entity = None;
    for _ in 0..WEAPON_BOSS_SETUP_TICKS {
        // Actually clear the director's leading wave so the first boss is
        // tested in the same campaign encounter instead of leaving the
        // simulation full of untargeted regulars. The weapon under test is
        // equipped only after the authored boss enters.
        let mut setup_input = FrameInput::IDLE;
        setup_input.pilots[ship.index()].fire = true;
        world.step(setup_input);
        boss_entity = find_campaign_boss(&world, boss);
        if boss_entity.is_some() {
            break;
        }
    }
    let boss_entity = boss_entity.ok_or_else(|| {
        format!(
            "authored Boss {} did not spawn at campaign level {level}",
            boss.as_str()
        )
    })?;
    if !world.configure_weapon_loadout(ship, primary, support, evolved) {
        return Err(format!(
            "{} + {:?} could not be equipped in the L{level} Boss encounter",
            primary.as_str(),
            support
        ));
    }

    let support_team = primary == WeaponId::W07BoostLine || support == Some(WeaponId::W07BoostLine);
    let mut supporting_ships = Vec::new();
    if support_team {
        for x in [190.0, 192.0, 258.0, 260.0] {
            let ally = world
                .spawn_ship(ShipSpec {
                    position: Vec2::new(x, 700.0),
                    pilot: false,
                    hit_points: 10_000.0,
                    lives: 10,
                    ..ShipSpec::default()
                })
                .map_err(|error| format!("W07 support ship spawn failed: {error:?}"))?;
            supporting_ships.push(ally);
        }
    }

    let initial = world
        .virus(boss_entity)
        .ok_or_else(|| format!("authored Boss {} disappeared before measurement", boss))?;
    let max_hit_points = initial.max_hit_points.max(1.0);
    let mut previous_hit_points = initial.hit_points;
    let mut previous_shield = initial.shield;
    let mut previous_stagger = initial.stagger;
    let mut previous_break_ticks = initial.break_ticks;
    let mut previous_part_health = [0.0_f32; 4];
    let mut part_count = 0;
    if let Some(hud) = world.boss_hud(boss_entity) {
        for (index, part) in hud.parts.iter().enumerate() {
            if let Some(part) = part {
                previous_part_health[index] = part.hit_points;
                part_count += 1;
            }
        }
    }

    let desired_distance = support
        .map_or(matrix_weapon_distance(primary), |support| {
            matrix_weapon_distance(primary).min(matrix_weapon_distance(support))
        })
        .clamp(48.0, 330.0);
    let mut health_damage = 0.0;
    let mut shield_damage = 0.0;
    let mut stagger_damage = 0.0;
    let mut stagger_breaks = 0_u16;
    let mut part_damage = 0.0;
    let mut parts_broken = 0_u8;
    let mut elapsed_ticks = 0;
    let mut kill_ticks = None;

    for _ in 0..ticks {
        let Some(target) = world.virus(boss_entity) else {
            break;
        };
        let destination = Vec2::new(
            if support_team {
                ARENA_H * 0.0 + 225.0
            } else {
                target.position.x
            },
            (target.position.y + desired_distance).clamp(ARENA_H * 0.45, ARENA_H - 24.0),
        );
        let mut input = FrameInput::IDLE;
        input.pilots[ship.index()] = PilotInput {
            movement: MoveIntent::Pointer(destination),
            fire: false,
            overdrive: false,
        };
        for ally in &supporting_ships {
            input.pilots[ally.index()].fire = true;
        }
        world.step(input);
        elapsed_ticks += 1;

        let Some(current) = world.virus(boss_entity) else {
            break;
        };
        health_damage += (previous_hit_points - current.hit_points).max(0.0);
        shield_damage += (previous_shield - current.shield).max(0.0);
        if previous_break_ticks == 0 && current.break_ticks > 0 {
            stagger_damage += (current.max_stagger - previous_stagger).max(0.0);
            stagger_breaks = stagger_breaks.saturating_add(1);
        } else if previous_break_ticks == 0 && current.break_ticks == 0 {
            stagger_damage += (current.stagger - previous_stagger).max(0.0);
        }
        previous_hit_points = current.hit_points;
        previous_shield = current.shield;
        previous_stagger = current.stagger;
        previous_break_ticks = current.break_ticks;

        if let Some(hud) = world.boss_hud(boss_entity) {
            let mut broken_now = 0_u8;
            for (index, part) in hud.parts.iter().enumerate() {
                if let Some(part) = part {
                    part_damage +=
                        f64::from((previous_part_health[index] - part.hit_points).max(0.0));
                    previous_part_health[index] = part.hit_points;
                    broken_now += u8::from(part.hit_points <= 0.0);
                }
            }
            parts_broken = parts_broken.max(broken_now.min(part_count));
        }
        if current.hit_points <= 0.0 {
            kill_ticks.get_or_insert(elapsed_ticks);
        }
    }

    let elapsed_for_dps = kill_ticks.unwrap_or(elapsed_ticks).max(1);
    let elapsed_seconds = elapsed_for_dps as f64 / 60.0;
    Ok((
        boss,
        BossEncounterMeasurement {
            health_damage,
            shield_damage,
            damage_per_second: (health_damage + shield_damage) / elapsed_seconds,
            stagger_damage,
            stagger_breaks,
            part_damage,
            parts_broken,
            health_cleared_ratio: (health_damage / max_hit_points).clamp(0.0, 1.0),
            elapsed_ticks: elapsed_for_dps,
            kill_ticks,
            final_hash: world.state_hash(),
        },
    ))
}

fn fixed_team_encounter(
    test_weapon: Option<WeaponId>,
    seed: u32,
    ticks: usize,
    rate_level: u8,
) -> Result<EncounterMeasurement, String> {
    const BOSS_POSITION: Vec2 = Vec2::new(225.0, 322.0);
    // The cap-rate evolved trials can deal several hundred thousand damage in
    // a minute. Keep every target alive for the full window so max-HP clipping
    // does not make high-output weapons appear artificially equal.
    const BOSS_HEALTH: f64 = 10_000_000.0;
    const ADD_HEALTH: f64 = 2_000_000.0;
    const TEAM_SHIP_HEALTH: f64 = 10_000.0;
    const SHIP_POSITIONS: [Vec2; WEAPON_CONTRIBUTION_TEAM_SHIPS] = [
        Vec2::new(225.0, 430.0),
        // W7's two parallel gates sit about 34px to either side of its firing
        // lane. Put allied cannons directly on both lanes so support value is
        // measured amplifying live fire rather than depending on a grazing hit.
        Vec2::new(190.0, 430.0),
        Vec2::new(192.0, 430.0),
        Vec2::new(258.0, 430.0),
        Vec2::new(260.0, 430.0),
        Vec2::new(225.0, 400.0),
    ];

    let mut world = SimWorld::new(seed);
    let mut enemy_targets = Vec::with_capacity(9);
    let boss = world
        .spawn_virus(VirusSpec {
            position: BOSS_POSITION,
            hit_points: BOSS_HEALTH,
            radius: 42.0,
            rank: EnemyRank::Boss,
            velocity: Vec2::ZERO,
            ..VirusSpec::normal(VirusId::Normal, BOSS_POSITION)
        })
        .map_err(|error| format!("weapon contribution target spawn failed: {error:?}"))?;
    enemy_targets.push((boss, BOSS_HEALTH));
    for position in [
        Vec2::new(195.0, 315.0),
        Vec2::new(215.0, 348.0),
        Vec2::new(235.0, 348.0),
        Vec2::new(255.0, 315.0),
        Vec2::new(205.0, 330.0),
        Vec2::new(245.0, 330.0),
        Vec2::new(225.0, 355.0),
        Vec2::new(225.0, 290.0),
    ] {
        let add = world
            .spawn_virus(VirusSpec {
                position,
                hit_points: ADD_HEALTH,
                radius: 12.0,
                velocity: Vec2::ZERO,
                ..VirusSpec::normal(VirusId::Normal, position)
            })
            .map_err(|error| format!("weapon contribution add spawn failed: {error:?}"))?;
        enemy_targets.push((add, ADD_HEALTH));
    }
    for (slot, position) in SHIP_POSITIONS.into_iter().enumerate() {
        let ship = world
            .spawn_ship(ShipSpec {
                position,
                wing_power: 12,
                wing_rate: rate_level,
                hit_points: TEAM_SHIP_HEALTH,
                lives: 10,
                pilot: false,
                // Model a developed late-campaign squad so the support-only
                // Boost Line is measured amplifying substantial allied fire.
                main_power: 20,
                main_rate: 120,
                ..ShipSpec::default()
            })
            .map_err(|error| format!("weapon contribution ship spawn failed: {error:?}"))?;
        // Each paired trial uses one sampled weapon carrier in the same
        // six-ship build. This keeps the tested upgrade slot and all five
        // supporting allies identical across the weapon matrix without
        // multiplying nonlinear duplicate fields for weapons such as W10.
        let evolved = test_weapon.is_some() && rate_level >= 36;
        let weapon_carrier = slot + 1 == SHIP_POSITIONS.len();
        if weapon_carrier
            && test_weapon.is_some_and(|weapon| {
                !world.configure_weapon_loadout(ship, weapon, None, [evolved, false])
            })
        {
            return Err("fixed-team weapon could not be equipped".to_owned());
        }
    }
    const ORB_LANES: [f32; 6] = [90.0, 150.0, 225.0, 300.0, 360.0, 225.0];
    for (lane, &lane_x) in ORB_LANES.iter().enumerate() {
        for shot in 0..12 {
            let lateral_offset = (shot % 3) as f32 * 12.0 - 12.0;
            world
                .spawn_enemy_orb(EnemyOrbSpec {
                    position: Vec2::new(lane_x + lateral_offset, 82.0 + shot as f32 * 11.0),
                    velocity: Vec2::new(0.0, 210.0),
                    damage: 30.0,
                    lifespan: None,
                    ..EnemyOrbSpec::default()
                })
                .map_err(|error| {
                    format!(
                        "weapon contribution pressure orb {lane}:{shot} spawn failed: {error:?}"
                    )
                })?;
        }
    }

    let mut team_input = FrameInput::IDLE;
    for pilot in team_input.pilots.iter_mut().take(SHIP_POSITIONS.len()) {
        pilot.fire = true;
    }
    for _ in 0..ticks {
        // Main-cannon fire is part of the live team context. It is essential
        // for measuring support weapons such as W7, whose value is amplifying
        // allied shots rather than producing a standalone projectile.
        world.step(team_input);
    }
    let mut remaining_health = 0.0;
    for (target_index, (target, initial_health)) in enemy_targets.iter().enumerate() {
        let Some(virus) = world.virus(*target) else {
            return Err(format!(
                "fixed-team contribution target {target_index} ({target:?}, initial HP {initial_health:.0}) died during measurement"
            ));
        };
        if !virus.hit_points.is_finite() || virus.hit_points <= 0.0 {
            return Err(format!(
                "fixed-team contribution target {target_index} ({target:?}, initial HP {initial_health:.0}) had invalid final HP {:.3}",
                virus.hit_points
            ));
        }
        remaining_health += virus.hit_points;
    }
    let initial_health = enemy_targets.iter().map(|(_, health)| *health).sum::<f64>();
    let target_damage = (initial_health - remaining_health).max(0.0);
    let remaining_team_health = (0..SHIP_POSITIONS.len())
        .filter_map(|slot| world.ship_id_at(slot).and_then(|ship| world.ship(ship)))
        .map(|ship| ship.hit_points)
        .sum::<f64>();
    let allied_damage_taken =
        (TEAM_SHIP_HEALTH * SHIP_POSITIONS.len() as f64 - remaining_team_health).max(0.0);
    let elapsed_seconds = ticks as f64 / 60.0;
    Ok(EncounterMeasurement {
        damage_per_second: if elapsed_seconds > 0.0 {
            target_damage / elapsed_seconds
        } else {
            0.0
        },
        target_damage,
        allied_damage_taken,
        utility_ticks: 0,
        final_hash: world.state_hash(),
    })
}

fn rate_encounter_measurement(
    weapon: WeaponId,
    rate_level: u8,
    seed: u32,
    ticks: usize,
    boost_line_baseline: Option<EncounterMeasurement>,
) -> Result<EncounterMeasurement, String> {
    if weapon != WeaponId::W07BoostLine {
        return encounter_loadout(
            weapon,
            None,
            [rate_level >= 36, false],
            rate_level,
            seed,
            ticks,
        );
    }

    // Boost Line is a team amplifier. Its rate measurement therefore uses
    // the same paired ally/orb-pressure encounter as the squad contribution
    // check instead of a lone ship with no shots to amplify.
    let baseline = boost_line_baseline
        .ok_or_else(|| "boost-line rate measurement is missing its paired baseline".to_owned())?;
    let equipped = fixed_team_encounter(Some(weapon), seed, ticks, rate_level)?;
    let objective_delta = marginal_team_objective(
        baseline.target_damage,
        baseline.allied_damage_taken,
        equipped.target_damage,
        equipped.allied_damage_taken,
    )?;
    let elapsed_seconds = ticks as f64 / 60.0;
    Ok(EncounterMeasurement {
        damage_per_second: objective_delta / elapsed_seconds,
        target_damage: objective_delta,
        allied_damage_taken: 0.0,
        utility_ticks: equipped.utility_ticks,
        final_hash: equipped.final_hash,
    })
}

fn marginal_team_objective(
    baseline_damage: f64,
    baseline_damage_taken: f64,
    equipped_damage: f64,
    equipped_damage_taken: f64,
) -> Result<f64, String> {
    if ![
        baseline_damage,
        baseline_damage_taken,
        equipped_damage,
        equipped_damage_taken,
    ]
    .into_iter()
    .all(f64::is_finite)
    {
        return Err("weapon contribution encounter produced a non-finite outcome".to_owned());
    }
    let marginal_objective =
        (equipped_damage - baseline_damage) + (baseline_damage_taken - equipped_damage_taken);
    Ok(marginal_objective)
}

fn weapon_contribution_spread(
    contributions: &[WeaponContribution],
) -> Result<ContributionSpread, String> {
    if contributions.len() != WeaponId::ALL.len() {
        return Err(format!(
            "weapon contribution encounter measured {} weapons, expected {}",
            contributions.len(),
            WeaponId::ALL.len()
        ));
    }

    let mut seen = [false; WeaponId::ALL.len()];
    let mut minimum: Option<(WeaponId, f64)> = None;
    let mut maximum: Option<(WeaponId, f64)> = None;
    for contribution in contributions {
        let Some(index) = WeaponId::ALL
            .iter()
            .position(|weapon| *weapon == contribution.weapon)
        else {
            return Err(format!(
                "unknown weapon {} in contribution encounter",
                contribution.weapon.as_str()
            ));
        };
        if seen[index] {
            return Err(format!(
                "duplicate {} in weapon contribution encounter",
                contribution.weapon.as_str()
            ));
        }
        seen[index] = true;
        if !contribution.marginal_objective.is_finite() || contribution.marginal_objective <= 0.01 {
            return Err(format!(
                "{} has invalid marginal shared encounter objective {:.3}",
                contribution.weapon.as_str(),
                contribution.marginal_objective
            ));
        }
        if minimum.is_none_or(|(_, score)| contribution.marginal_objective < score) {
            minimum = Some((contribution.weapon, contribution.marginal_objective));
        }
        if maximum.is_none_or(|(_, score)| contribution.marginal_objective > score) {
            maximum = Some((contribution.weapon, contribution.marginal_objective));
        }
    }
    if seen.iter().any(|weapon_measured| !weapon_measured) {
        return Err("weapon contribution encounter omitted a catalog weapon".to_owned());
    }
    let (minimum_weapon, minimum) =
        minimum.ok_or_else(|| "weapon contribution encounter was empty".to_owned())?;
    let (maximum_weapon, maximum) =
        maximum.ok_or_else(|| "weapon contribution encounter was empty".to_owned())?;
    Ok(ContributionSpread {
        minimum_weapon,
        minimum,
        maximum_weapon,
        maximum,
    })
}

fn weapon_contribution_rows() -> Result<(Vec<WeaponContribution>, Vec<String>), String> {
    // Sample every authored evolution at the level-cap rate while the separate
    // rate sweep verifies that all intermediate upgrades remain monotonic.
    // Every paired seed contributes to the measured objective; replay the first
    // seed for each weapon as the deterministic witness instead of repeating
    // all three expensive full-squad encounters.
    let baseline_measurements = WEAPON_CONTRIBUTION_SEEDS
        .iter()
        .enumerate()
        .map(|(seed_index, &seed)| {
            let first = fixed_team_encounter(None, seed, WEAPON_CONTRIBUTION_TICKS, 1)?;
            if seed_index == 0 {
                let repeated = fixed_team_encounter(None, seed, WEAPON_CONTRIBUTION_TICKS, 1)?;
                if first != repeated {
                    return Err("fixed reference team encounter was not deterministic".to_owned());
                }
            }
            Ok(first)
        })
        .collect::<Result<Vec<_>, String>>()?;
    if baseline_measurements.is_empty() {
        return Err("fixed reference team encounter had no seeded measurements".to_owned());
    }
    let baseline_utility = baseline_measurements
        .iter()
        .map(|measurement| measurement.utility_ticks)
        .sum::<u64>()
        / baseline_measurements.len() as u64;
    let baseline_hash = baseline_measurements
        .iter()
        .fold(0_u64, |hash, measurement| {
            hash.rotate_left(7) ^ measurement.final_hash
        });

    let measurements = WeaponId::ALL
        .par_iter()
        .map(|&weapon| {
            let mut measurements = Vec::with_capacity(WEAPON_CONTRIBUTION_SEEDS.len());
            for (seed_index, &seed) in WEAPON_CONTRIBUTION_SEEDS.iter().enumerate() {
                let first = fixed_team_encounter(
                    Some(weapon),
                    seed,
                    WEAPON_CONTRIBUTION_TICKS,
                    36,
                )
                .map_err(|error| {
                    format!(
                        "{} fixed-team contribution encounter failed for seed {seed:08x}: {error}",
                        weapon.as_str()
                    )
                })?;
                if seed_index == 0 {
                    let repeated = fixed_team_encounter(
                        Some(weapon),
                        seed,
                        WEAPON_CONTRIBUTION_TICKS,
                        36,
                    )
                    .map_err(|error| {
                        format!(
                            "{} repeated fixed-team contribution encounter failed for seed {seed:08x}: {error}",
                            weapon.as_str()
                        )
                    })?;
                    if first != repeated {
                        return Err(format!(
                            "{} fixed-team contribution encounter was not deterministic for seed {seed:08x}",
                            weapon.as_str()
                        ));
                    }
                }
                measurements.push(first);
            }
            let team_damage = measurements
                .iter()
                .map(|measurement| measurement.target_damage)
                .sum::<f64>()
                / measurements.len() as f64;
            let allied_damage_prevented = measurements
                .iter()
                .zip(&baseline_measurements)
                .map(|(equipped, baseline)| {
                    baseline.allied_damage_taken - equipped.allied_damage_taken
                })
                .sum::<f64>()
                / measurements.len() as f64;
            let utility_ticks = measurements
                .iter()
                .map(|measurement| measurement.utility_ticks)
                .sum::<u64>()
                / measurements.len() as u64;
            let paired_objective_deltas = measurements
                .iter()
                .zip(&baseline_measurements)
                .map(|(equipped, baseline)| {
                    marginal_team_objective(
                        baseline.target_damage,
                        baseline.allied_damage_taken,
                        equipped.target_damage,
                        equipped.allied_damage_taken,
                    )
                })
                .collect::<Result<Vec<_>, _>>()?;
            let shared_objective = paired_objective_deltas.iter().sum::<f64>()
                / paired_objective_deltas.len() as f64;
            // Each matched trial has one weapon carrier, so the raw paired
            // team delta is the per-slot contribution. Do not dilute
            // squad-wide support effects with a synthetic divisor.
            let marginal_objective = shared_objective;
            Ok(WeaponContribution {
                weapon,
                marginal_objective,
                shared_objective,
                team_damage,
                allied_damage_prevented,
                control_ticks: utility_ticks.saturating_sub(baseline_utility),
                final_hash: measurements.iter().fold(baseline_hash, |hash, measurement| {
                    hash.rotate_left(7) ^ measurement.final_hash
                }),
            })
        })
        .collect::<Vec<_>>();
    let mut contributions = Vec::with_capacity(measurements.len());
    let mut failures = Vec::new();
    for measurement in measurements {
        match measurement {
            Ok(contribution) => contributions.push(contribution),
            Err(error) => failures.push(error),
        }
    }
    Ok((contributions, failures))
}

fn weapon_contribution_audit() -> Result<(), String> {
    let (contributions, mut failures) = weapon_contribution_rows()?;
    for contribution in &contributions {
        println!(
            "weapon_contribution={} marginal_objective_per_carrier={:.3} raw_shared_objective={:.3} target_damage={:.3} allied_damage_prevented={:.3} control_ticks={} state={:016x}",
            contribution.weapon.as_str(),
            contribution.marginal_objective,
            contribution.shared_objective,
            contribution.team_damage,
            contribution.allied_damage_prevented,
            contribution.control_ticks,
            contribution.final_hash,
        );
    }
    let spread = weapon_contribution_spread(&contributions)?;
    let ratio = spread.ratio();
    println!(
        "matched six-ship/one-carrier contribution spread: min={}:per-carrier {:.3} max={}:per-carrier {:.3} spread={ratio:.3}x limit={MAX_WEAPON_CONTRIBUTION_RATIO:.2}x",
        spread.minimum_weapon.as_str(),
        spread.minimum,
        spread.maximum_weapon.as_str(),
        spread.maximum,
    );
    failures.extend((ratio > MAX_WEAPON_CONTRIBUTION_RATIO).then(|| {
        format!(
            "18-weapon fixed-squad per-carrier objective spread {ratio:.3}x exceeds {MAX_WEAPON_CONTRIBUTION_RATIO:.2}x ({} {:.3}, {} {:.3})",
            spread.minimum_weapon.as_str(),
            spread.minimum,
            spread.maximum_weapon.as_str(),
            spread.maximum,
        )
    }));
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("; "))
    }
}

fn weapon_matrix_rows() -> Result<WeaponMatrixMeasurements, String> {
    let weapon_results = WeaponId::ALL
        .par_iter()
        .map(|&id| {
            let spec = starsweep_content::weapon_spec(id);
            let seed = 0xA11C_E001 ^ u32::from(id as u8);
            let (boss, base) = boss_encounter_loadout(
                id,
                None,
                [false; 2],
                seed,
                WEAPON_BOSS_MEASUREMENT_TICKS,
            )?;
            let (evolved_boss, evolved) = boss_encounter_loadout(
                id,
                None,
                [true, false],
                seed,
                WEAPON_BOSS_MEASUREMENT_TICKS,
            )?;
            let mut failures = Vec::new();
            if !base.performed_work() {
                failures.push(format!(
                    "{} produced no damage, stagger, part damage, or kill in its authored Boss encounter",
                    id.as_str()
                ));
            }
            if !evolved.performed_work() {
                failures.push(format!(
                    "{} evolution produced no damage, stagger, part damage, or kill in its authored Boss encounter",
                    id.as_str()
                ));
            }
            let base_rate = boss_matrix_effectiveness_per_second(base);
            let evolved_rate = boss_matrix_effectiveness_per_second(evolved);
            if !boss_evolution_preserves_or_improves_outcome(base, evolved) {
                failures.push(format!(
                    "{} evolution reduced measured Boss output rate ({base_rate:.3} -> {evolved_rate:.3}) or required more time to kill",
                    id.as_str(),
                ));
            }
            if evolved_boss != boss {
                failures.push(format!(
                    "{} base and evolution trials resolved to different Boss encounters",
                    id.as_str()
                ));
            }
            Ok((
                WeaponMatrixRow {
                    boss,
                    weapon: id,
                    evolution_name: spec.evolution.name_en,
                    base,
                    evolved,
                },
                failures,
            ))
        })
        .collect::<Vec<_>>();
    let fusion_results = WEAPON_FUSIONS
        .par_iter()
        .map(|spec| {
            let mut failures = Vec::new();
            let measured_fusion = fusion_for(spec.first, spec.second);
            if measured_fusion != Some(spec.id) {
                failures.push(format!(
                    "fusion pair {} + {} did not resolve to its authored fusion",
                    spec.first, spec.second
                ));
            }
            let (boss, measurement) = boss_encounter_loadout(
                spec.first,
                Some(spec.second),
                [true, true],
                0xF051_0000 ^ spec.id as u32,
                WEAPON_BOSS_MEASUREMENT_TICKS,
            )?;
            if !measurement.performed_work() {
                failures.push(format!(
                    "fusion {} produced no damage, stagger, part damage, or kill in its authored Boss encounter",
                    spec.name_en
                ));
            }
            Ok((FusionMatrixRow { boss, spec, measurement }, failures))
        })
        .collect::<Vec<_>>();
    let mut weapons = Vec::with_capacity(weapon_results.len());
    let mut fusions = Vec::with_capacity(fusion_results.len());
    let mut failures = Vec::new();
    for result in weapon_results {
        match result {
            Ok((row, mut row_failures)) => {
                weapons.push(row);
                failures.append(&mut row_failures);
            }
            Err(error) => failures.push(error),
        }
    }
    for result in fusion_results {
        match result {
            Ok((row, mut row_failures)) => {
                fusions.push(row);
                failures.append(&mut row_failures);
            }
            Err(error) => failures.push(error),
        }
    }
    Ok(WeaponMatrixMeasurements {
        weapons,
        fusions,
        failures,
    })
}

fn matrix_measurement_json(measurement: BossEncounterMeasurement) -> String {
    let kill_ticks = measurement
        .kill_ticks
        .map_or_else(|| "null".to_owned(), |ticks| ticks.to_string());
    format!(
        "{{\"healthDamage\":{:.3},\"shieldDamage\":{:.3},\"damage\":{:.3},\"dps\":{:.3},\"staggerDamage\":{:.3},\"staggerBreaks\":{},\"partDamage\":{:.3},\"partsBroken\":{},\"healthClearedRatio\":{:.5},\"elapsedTicks\":{},\"killTicks\":{},\"stateHash\":\"{:016x}\"}}",
        measurement.health_damage,
        measurement.shield_damage,
        measurement.target_damage(),
        measurement.damage_per_second,
        measurement.stagger_damage,
        measurement.stagger_breaks,
        measurement.part_damage,
        measurement.parts_broken,
        measurement.health_cleared_ratio,
        measurement.elapsed_ticks,
        kill_ticks,
        measurement.final_hash,
    )
}

fn weapon_matrix_json(weapons: &[WeaponMatrixRow], fusions: &[FusionMatrixRow]) -> String {
    let mut json = String::from("{\"weapons\":[");
    for (index, row) in weapons.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str(&format!(
            "{{\"boss\":\"{}\",\"weapon\":\"{}\",\"evolution\":\"{}\",\"base\":{},\"evolved\":{}}}",
            row.boss.as_str(),
            row.weapon.as_str(),
            row.evolution_name,
            matrix_measurement_json(row.base),
            matrix_measurement_json(row.evolved),
        ));
    }
    json.push_str("],\"fusions\":[");
    for (index, row) in fusions.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str(&format!(
            "{{\"boss\":\"{}\",\"fusion\":\"{}\",\"first\":\"{}\",\"second\":\"{}\",\"measurement\":{}}}",
            row.boss.as_str(),
            row.spec.name_en,
            row.spec.first.as_str(),
            row.spec.second.as_str(),
            matrix_measurement_json(row.measurement),
        ));
    }
    json.push_str("]}");
    json
}

fn weapon_matrix_markdown(weapons: &[WeaponMatrixRow], fusions: &[FusionMatrixRow]) -> String {
    let mut markdown = String::from(
        "# Boss Weapon Matrix\n\n| Boss | Weapon | Evolution | Base Damage / DPS | Evolved Damage / DPS | Base Stagger / Breaks | Evolved Stagger / Breaks | Base Part Damage / Broken | Evolved Part Damage / Broken | Base Clear | Evolved Clear | Base Kill (s) | Evolved Kill (s) | Base Hash | Evolved Hash |\n|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|---|\n",
    );
    for row in weapons {
        let base_kill = row.base.kill_ticks.map_or_else(
            || "—".to_owned(),
            |ticks| format!("{:.2}", ticks as f64 / 60.0),
        );
        let evolved_kill = row.evolved.kill_ticks.map_or_else(
            || "—".to_owned(),
            |ticks| format!("{:.2}", ticks as f64 / 60.0),
        );
        markdown.push_str(&format!(
            "| {} | {} | {} | {:.1} / {:.2} | {:.1} / {:.2} | {:.1} / {} | {:.1} / {} | {:.1} / {} | {:.1} / {} | {:.1}% | {:.1}% | {} | {} | {:016x} | {:016x} |\n",
            row.boss.as_str(),
            row.weapon.as_str(),
            row.evolution_name,
            row.base.target_damage(),
            row.base.damage_per_second,
            row.evolved.target_damage(),
            row.evolved.damage_per_second,
            row.base.stagger_damage,
            row.base.stagger_breaks,
            row.evolved.stagger_damage,
            row.evolved.stagger_breaks,
            row.base.part_damage,
            row.base.parts_broken,
            row.evolved.part_damage,
            row.evolved.parts_broken,
            row.base.health_cleared_ratio * 100.0,
            row.evolved.health_cleared_ratio * 100.0,
            base_kill,
            evolved_kill,
            row.base.final_hash,
            row.evolved.final_hash,
        ));
    }
    markdown.push_str("\n## Fusion Trials\n\n| Boss | Fusion | Pair | Damage | DPS | Stagger / Breaks | Part Damage / Broken | Health Cleared | Kill (s) | State Hash |\n|---|---|---|---:|---:|---:|---:|---:|---:|---|\n");
    for row in fusions {
        let kill = row.measurement.kill_ticks.map_or_else(
            || "—".to_owned(),
            |ticks| format!("{:.2}", ticks as f64 / 60.0),
        );
        markdown.push_str(&format!(
            "| {} | {} | {} + {} | {:.1} | {:.2} | {:.1} / {} | {:.1} / {} | {:.1}% | {} | {:016x} |\n",
            row.boss.as_str(),
            row.spec.name_en,
            row.spec.first.as_str(),
            row.spec.second.as_str(),
            row.measurement.target_damage(),
            row.measurement.damage_per_second,
            row.measurement.stagger_damage,
            row.measurement.stagger_breaks,
            row.measurement.part_damage,
            row.measurement.parts_broken,
            row.measurement.health_cleared_ratio * 100.0,
            kill,
            row.measurement.final_hash,
        ));
    }
    markdown
}

fn weapon_matrix() -> Result<(), String> {
    let WeaponMatrixMeasurements {
        weapons,
        fusions,
        failures,
    } = weapon_matrix_rows()?;
    println!("JSON\n{}", weapon_matrix_json(&weapons, &fusions));
    println!("MARKDOWN\n{}", weapon_matrix_markdown(&weapons, &fusions));
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("; "))
    }
}

#[derive(Clone, Debug, PartialEq)]
struct CampaignOutcome {
    state_hash: u64,
    ship_health: f64,
    simulated_ticks: usize,
    director_state: Option<DirectorState>,
    clear_tick: Option<usize>,
    eliminations: u64,
    shots_fired: u64,
    remaining_viruses: usize,
    max_effective_boss_count: u16,
    breeder_boss_packs: BTreeMap<BreederBossPackKey, u8>,
    unassigned_finale_breeder_spawns: usize,
    max_live_breeder_bosses: usize,
    boss_encountered: bool,
    player_defeated: bool,
    squad_defeated: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct CampaignLevelSummary {
    samples: usize,
    clears: usize,
    clear_rate: f64,
    pilot_alive_wins: usize,
    pilot_alive_win_rate: f64,
    pilot_survivors: usize,
    pilot_survival_rate: f64,
    clear_time_p50_seconds: Option<f64>,
}

fn campaign_level_summary<'a>(
    samples: impl Iterator<Item = &'a (u16, u32, CampaignOutcome)>,
    level: u16,
) -> Option<CampaignLevelSummary> {
    let level_samples = samples
        .filter(|sample| sample.0 == level)
        .collect::<Vec<_>>();
    let sample_count = level_samples.len();
    if sample_count == 0 {
        return None;
    }

    let clears = level_samples
        .iter()
        .filter(|sample| sample.2.clear_tick.is_some())
        .count();
    let pilot_alive_wins = level_samples
        .iter()
        .filter(|sample| {
            sample.2.clear_tick.is_some() && !sample.2.player_defeated && !sample.2.squad_defeated
        })
        .count();
    let pilot_survivors = level_samples
        .iter()
        .filter(|sample| !sample.2.player_defeated)
        .count();
    let clear_times = level_samples
        .iter()
        .filter_map(|sample| sample.2.clear_tick.map(|tick| tick as f64 / 60.0))
        .collect::<Vec<_>>();

    Some(CampaignLevelSummary {
        samples: sample_count,
        clears,
        clear_rate: clears as f64 / sample_count as f64,
        pilot_alive_wins,
        pilot_alive_win_rate: pilot_alive_wins as f64 / sample_count as f64,
        pilot_survivors,
        pilot_survival_rate: pilot_survivors as f64 / sample_count as f64,
        clear_time_p50_seconds: median(clear_times),
    })
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum BreederBossPackKey {
    Ordinary { level: u16, formation_group: u32 },
    Finale { level: u16, act: u8 },
}

impl BreederBossPackKey {
    const fn level(self) -> u16 {
        match self {
            Self::Ordinary { level, .. } | Self::Finale { level, .. } => level,
        }
    }
}

fn is_campaign_finale_level(level: u16) -> bool {
    CAMPAIGN_FINALE_LEVELS.contains(&level)
}

fn breeder_boss_pack_limit(level: u16) -> u8 {
    if level < 200 || is_campaign_finale_level(level) {
        1
    } else {
        2
    }
}

fn record_breeder_boss_spawn(
    packs: &mut BTreeMap<BreederBossPackKey, u8>,
    level: u16,
    formation_group: u32,
    finale_act: Option<u8>,
) -> bool {
    let pack = if is_campaign_finale_level(level) {
        finale_act.map(|act| BreederBossPackKey::Finale { level, act })
    } else {
        Some(BreederBossPackKey::Ordinary {
            level,
            formation_group,
        })
    };
    let Some(pack) = pack else {
        return false;
    };
    let count = packs.entry(pack).or_default();
    *count = count.saturating_add(1);
    true
}

fn breeder_boss_pack_violations(
    packs: &BTreeMap<BreederBossPackKey, u8>,
) -> Vec<(BreederBossPackKey, u8, u8)> {
    packs
        .iter()
        .filter_map(|(&pack, &count)| {
            let limit = breeder_boss_pack_limit(pack.level());
            (count > limit).then_some((pack, count, limit))
        })
        .collect()
}

fn count_live_breeder_bosses(world: &SimWorld) -> usize {
    let mut count = 0;
    world.for_each_virus(|virus| {
        if virus.rank == EnemyRank::Boss
            && virus_spec(virus.kind).is_some_and(|spec| spec.role == VirusRole::Breeder)
        {
            count += 1;
        }
    });
    count
}

fn update_live_breeder_boss_high_water(
    world: &SimWorld,
    check_needed: bool,
    high_water: &mut usize,
) {
    if check_needed {
        *high_water = (*high_water).max(count_live_breeder_bosses(world));
    }
}

fn apply_campaign_ai_decisions<F>(
    perception: &BattlefieldPerception,
    decisions: &[PilotDecision],
    mut apply: F,
) -> Result<(), String>
where
    F: FnMut(usize, &PilotDecision) -> Result<(), String>,
{
    let ai_ships = perception
        .ships
        .iter()
        .filter(|ship| !ship.pilot)
        .collect::<Vec<_>>();
    let ai_ship_count = ai_ships.len();
    if decisions.len() != ai_ship_count {
        return Err(format!(
            "campaign AI planner returned {} decisions for {ai_ship_count} wingmen",
            decisions.len()
        ));
    }

    let mut applied_slots = Vec::with_capacity(ai_ship_count);
    for (ship, decision) in ai_ships.iter().zip(decisions) {
        if !decision.movement.is_finite() {
            return Err("campaign AI returned a non-finite movement decision".to_owned());
        }
        let slot = usize::try_from(ship.id)
            .map_err(|_| "campaign AI returned an invalid ship slot".to_owned())?;
        if applied_slots.contains(&slot) {
            return Err(format!("campaign AI returned duplicate ship slot {slot}"));
        }
        applied_slots.push(slot);
    }
    for (slot, decision) in applied_slots.into_iter().zip(decisions) {
        apply(slot, decision)?;
    }
    Ok(())
}

fn simulate_campaign(level: u16, seed: u32, ticks: usize) -> Result<CampaignOutcome, String> {
    let endless_tier = u32::from(level.saturating_sub(301)).div_ceil(25) + 1;
    let mode = if level <= CAMPAIGN_LEVELS {
        starsweep_core::RunMode::Campaign {
            level: u32::from(level),
        }
    } else {
        starsweep_core::RunMode::Endless {
            tier: endless_tier,
            ascension: 0,
        }
    };
    let mut world = SimWorld::with_run_mode(seed, mode)
        .ok_or_else(|| format!("invalid campaign sample level {level}"))?;
    let simulation_level = world
        .director_state()
        .map(|state| state.level)
        .ok_or_else(|| format!("campaign sample level {level} has no active director"))?;
    let build_level = level.min(CAMPAIGN_LEVELS);
    let [main_power, main_rate_level, wing_power, wing_rate_level] =
        standard_economy_build(build_level);
    let main_rate = main_rate_level;
    let wing_rate = wing_rate_level as u8;
    let unlock_level = if level <= CAMPAIGN_LEVELS {
        u32::from(level)
    } else {
        301 + (endless_tier - 1) * 25
    };
    let available_weapons = WeaponId::ALL
        .iter()
        .copied()
        .filter(|weapon| {
            u32::from(starsweep_content::weapon_spec(*weapon).unlock_level) <= unlock_level
        })
        .collect::<Vec<_>>();
    if available_weapons.is_empty() {
        return Err(format!(
            "level {level} has no unlocked weapon for the squad"
        ));
    }
    let mut ship_ids = Vec::with_capacity(CAMPAIGN_SQUAD_SHIPS);
    for slot in 0..CAMPAIGN_SQUAD_SHIPS {
        let ship = world
            .spawn_ship(ShipSpec {
                position: match slot {
                    0 => Vec2::new(225.0, 700.0),
                    1 => Vec2::new(125.0, 725.0),
                    2 => Vec2::new(325.0, 725.0),
                    3 => Vec2::new(175.0, 790.0),
                    _ => Vec2::new(275.0, 790.0),
                },
                main_power,
                main_rate,
                wing_power,
                wing_rate,
                pilot: slot == 0,
                ..ShipSpec::default()
            })
            .map_err(|error| format!("ship spawn failed: {error:?}"))?;
        // A standard progression loadout should grow with the arsenal the
        // player has unlocked. Cycling from W1 forever left the campaign
        // balance simulation testing only the launch-era kit at L250–L300,
        // even though late weapons are available and intended to solve those
        // boss health curves. Keep distinct primary roles by advancing the
        // squad window as new weapons unlock.
        let loadout_start = available_weapons.len().saturating_sub(CAMPAIGN_SQUAD_SHIPS);
        let primary_index = (loadout_start + slot) % available_weapons.len();
        let primary = available_weapons[primary_index];
        let support = (unlock_level >= 30 && available_weapons.len() > 1)
            .then(|| available_weapons[(primary_index + 1) % available_weapons.len()]);
        let evolved = [
            wing_rate >= 32 && primary == WeaponId::W01Ricochet,
            wing_rate >= 32 && support == Some(WeaponId::W01Ricochet),
        ];
        if !world.configure_weapon_loadout(ship, primary, support, evolved) {
            return Err(format!(
                "failed to configure standard squad loadout for ship slot {slot} at level {level}"
            ));
        }
        ship_ids.push(ship);
    }
    let personalities = [
        AIPersonality::VANGUARD,
        AIPersonality::SNIPER,
        AIPersonality::FLANKER,
        AIPersonality::GUARDIAN,
    ];
    let roles = [
        TacticalRole::Breaker,
        TacticalRole::Sniper,
        TacticalRole::AreaControl,
        TacticalRole::Support,
    ];
    let coordinator = SquadCoordinator {
        roles: roles.to_vec(),
        ..SquadCoordinator::default()
    };
    let pilot_coordinator = SquadCoordinator {
        roles: vec![TacticalRole::Breaker],
        ..SquadCoordinator::default()
    };
    let pilot_personalities = [AIPersonality::VANGUARD];
    let mut simulated_ticks = 0;
    let mut remaining_viruses = 0;
    let mut max_effective_boss_count = 0;
    let mut active_boss_act = None;
    let mut breeder_boss_packs = BTreeMap::new();
    let mut unassigned_finale_breeder_spawns = 0;
    let mut max_live_breeder_bosses = 0;
    // The first post-step check preserves the initial-world observation. Later
    // checks are needed only after a director event can add a breeder Boss.
    let mut breeder_boss_high_water_check_needed = true;
    let mut boss_encountered = false;
    let mut player_defeated = false;
    let mut squad_defeated = false;
    let mut clear_tick = None;
    let mut perception = BattlefieldPerception::default();
    let mut decisions = Vec::with_capacity(CAMPAIGN_SQUAD_SHIPS.saturating_sub(1));
    let mut pilot_decisions = Vec::with_capacity(1);
    for _ in 0..ticks {
        perception.capture_into(&world);
        coordinator.plan_into(&perception, &personalities, &mut decisions);
        let pilot_observation_id = u32::try_from(ship_ids[0].index())
            .map_err(|_| "campaign pilot has an invalid entity slot".to_owned())?;
        let pilot_observation_index = perception
            .ships
            .iter()
            .position(|ship| ship.id == pilot_observation_id);
        let wingman_observation_index = perception
            .ships
            .iter()
            .position(|ship| ship.id != pilot_observation_id && !ship.pilot);
        if let Some(pilot_index) = pilot_observation_index {
            perception.ships[pilot_index].pilot = false;
            if let Some(wingman_index) = wingman_observation_index {
                perception.ships[wingman_index].pilot = true;
            }
        }
        pilot_coordinator.plan_into(&perception, &pilot_personalities, &mut pilot_decisions);
        if let Some(wingman_index) = wingman_observation_index {
            perception.ships[wingman_index].pilot = false;
        }
        if let Some(pilot_index) = pilot_observation_index {
            perception.ships[pilot_index].pilot = true;
        }
        let mut input = FrameInput::default();
        let pilot_direction = pilot_decisions
            .first()
            .map_or(Vec2::ZERO, |decision| decision.movement);
        input.pilots[0] = PilotInput {
            movement: MoveIntent::Axis(pilot_direction),
            fire: true,
            overdrive: world
                .overdrive_charge(ship_ids[0])
                .is_some_and(|charge| charge >= 1.0),
        };
        apply_campaign_ai_decisions(&perception, &decisions, |slot, decision| {
            let ship = ship_ids
                .iter()
                .find(|ship| ship.index() == slot)
                .copied()
                .ok_or_else(|| "campaign AI ship slot lost its entity id".to_owned())?;
            let pilot = input.pilots.get_mut(slot).ok_or_else(|| {
                "campaign AI ship slot is outside the pilot input buffer".to_owned()
            })?;
            *pilot = PilotInput {
                movement: MoveIntent::Axis(decision.movement),
                fire: true,
                overdrive: world
                    .overdrive_charge(ship)
                    .is_some_and(|charge| charge >= 1.0),
            };
            Ok(())
        })?;
        let result = world.step(input);
        simulated_ticks += usize::from(result.simulated);
        remaining_viruses = result.living_viruses;

        if let Some(events) = world.director_events() {
            for event in events.iter() {
                match event {
                    DirectorEvent::BossActStarted { act, .. } => {
                        active_boss_act = Some(act);
                    }
                    DirectorEvent::Spawn { request, .. }
                        if request.boss.is_some()
                            && virus_spec(request.virus)
                                .is_some_and(|spec| spec.role == VirusRole::Breeder) =>
                    {
                        breeder_boss_high_water_check_needed = true;
                        unassigned_finale_breeder_spawns +=
                            usize::from(!record_breeder_boss_spawn(
                                &mut breeder_boss_packs,
                                simulation_level,
                                request.formation_group,
                                active_boss_act,
                            ));
                    }
                    _ => {}
                }
            }
        }
        update_live_breeder_boss_high_water(
            &world,
            breeder_boss_high_water_check_needed,
            &mut max_live_breeder_bosses,
        );
        breeder_boss_high_water_check_needed = false;

        if let Some(snapshot) = world.director_state() {
            max_effective_boss_count = max_effective_boss_count.max(snapshot.effective_boss_count);
            boss_encountered |= snapshot.effective_boss_count > 0;
        }
        if !boss_encountered {
            world.for_each_virus(|virus| {
                boss_encountered |= virus.rank == EnemyRank::Boss;
            });
        }
        player_defeated |= world
            .ship(ship_ids[0])
            .is_none_or(|pilot| pilot.lives == 0 || pilot.hit_points <= 0.0);
        squad_defeated |= result.defeated;
        if world
            .director_state()
            .is_some_and(|state| level_is_cleared(result.living_viruses, state))
        {
            clear_tick = Some(simulated_ticks);
            break;
        }
        if result.defeated {
            break;
        }
    }
    let health = world.ship(ship_ids[0]).map_or(0.0, |view| view.hit_points);
    Ok(CampaignOutcome {
        state_hash: world.state_hash(),
        ship_health: health,
        simulated_ticks,
        director_state: world.director_state(),
        clear_tick,
        eliminations: world.eliminations(),
        shots_fired: world.shots_fired(),
        remaining_viruses,
        max_effective_boss_count,
        breeder_boss_packs,
        unassigned_finale_breeder_spawns,
        max_live_breeder_bosses,
        boss_encountered,
        player_defeated,
        squad_defeated,
    })
}

fn level_is_cleared(living_viruses: usize, state: DirectorState) -> bool {
    living_viruses == 0
        && state.remaining_planned_enemies == 0
        && state.remaining_wave_budget == 0
        && state.spawn_queue_len == 0
        && state.deferred_queue_len == 0
        && state.in_flight_len == 0
        && state.effective_boss_count == 0
}

fn median(mut values: Vec<f64>) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let middle = values.len() / 2;
    if values.len() % 2 == 0 {
        Some((values[middle - 1] + values[middle]) * 0.5)
    } else {
        Some(values[middle])
    }
}

fn percentile(values: &[f64], percentile: usize) -> Option<f64> {
    if values.is_empty() || percentile > 100 {
        return None;
    }
    let mut ordered = values.to_vec();
    ordered.sort_by(f64::total_cmp);
    let rank = ordered.len().saturating_mul(percentile).div_ceil(100);
    ordered.get(rank.saturating_sub(1)).copied()
}

fn standard_economy_build(through_level: u16) -> [u16; 4] {
    let curve = EconomyCurve::default();
    let mut credits = 0_u64;
    let mut wing_reserve = 0_u64;
    let mut wing_remainder = 0_u64;
    let mut levels = [1_u16; 4];

    for stage in 1..=through_level.min(CAMPAIGN_LEVELS) {
        let income = curve.level_income(stage);
        let numerator = income.saturating_mul(35).saturating_add(wing_remainder);
        let wing_allocation = numerator / 100;
        wing_remainder = numerator % 100;
        wing_reserve = wing_reserve.saturating_add(wing_allocation);
        credits = credits.saturating_add(income.saturating_sub(wing_allocation));

        while let Some(cost) = curve.upgrade_cost(UpgradeTrack::WingRate, levels[3]) {
            if cost > wing_reserve {
                break;
            }
            wing_reserve -= cost;
            levels[3] += 1;
        }
        if curve
            .upgrade_cost(UpgradeTrack::WingRate, levels[3])
            .is_none()
        {
            credits = credits.saturating_add(wing_reserve);
            wing_reserve = 0;
        }

        loop {
            let next_upgrade = [
                (UpgradeTrack::MainPower, 0),
                (UpgradeTrack::WingPower, 2),
                (UpgradeTrack::MainRate, 1),
            ]
            .into_iter()
            .find_map(|(track, slot)| {
                curve
                    .upgrade_cost(track, levels[slot])
                    .filter(|cost| *cost <= credits)
                    .map(|cost| (slot, cost))
            });
            let Some((slot, cost)) = next_upgrade else {
                break;
            };
            credits -= cost;
            levels[slot] += 1;
        }
    }

    levels
}

fn campaign_scan() -> Result<(), String> {
    let cases = CAMPAIGN_SAMPLES
        .into_iter()
        .filter(|level| *level <= CAMPAIGN_LEVELS)
        .flat_map(|level| CAMPAIGN_SEEDS.into_iter().map(move |seed| (level, seed)));
    let outcomes = cases
        .map(|(level, seed)| {
            simulate_campaign(level, seed, CAMPAIGN_SAMPLE_TICKS)
                .map(|outcome| (level, seed, outcome))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let clears = outcomes
        .iter()
        .filter(|(_, _, outcome)| outcome.clear_tick.is_some())
        .count();
    let wins = outcomes
        .iter()
        .filter(|(_, _, outcome)| {
            outcome.clear_tick.is_some() && !outcome.player_defeated && !outcome.squad_defeated
        })
        .count();
    let survivors = outcomes
        .iter()
        .filter(|(_, _, outcome)| !outcome.player_defeated)
        .count();
    let boss_p50 = median(
        outcomes
            .iter()
            .filter(|(_, _, outcome)| outcome.boss_encountered)
            .filter_map(|(_, _, outcome)| outcome.clear_tick.map(|tick| tick as f64 / 60.0))
            .collect(),
    );
    println!(
        "clears={clears}/{} wins={wins}/{} survivors={survivors}/{} boss_p50={boss_p50:?}",
        outcomes.len(),
        outcomes.len(),
        outcomes.len()
    );
    for (level, seed, outcome) in outcomes {
        println!("L{level}/seed={seed:08x} clear={:?} alive={} hp={:.1} rem={} elim={} boss={} state={:?}", outcome.clear_tick.map(|tick| tick as f64 / 60.0), !outcome.player_defeated, outcome.ship_health, outcome.remaining_viruses, outcome.eliminations, outcome.boss_encountered, outcome.director_state);
    }
    Ok(())
}

fn trace_one() -> Result<(), String> {
    let outcome = simulate_campaign(300, 0x51a7_0003, CAMPAIGN_SAMPLE_TICKS)?;
    println!("{outcome:#?}");
    Ok(())
}

fn balance_gate() -> Result<(), String> {
    let gate_started = Instant::now();
    eprintln!("[balance-gate] starting seeded weapon-rate baseline");
    // The W07 support weapon is measured against an unmodified team encounter.
    // That baseline depends on the seed and duration, not W07's rate level, so
    // simulate and deterministically verify it once per seed instead of
    // repeating the identical 7,200-tick baseline for every rate sample.
    let baseline_started = Instant::now();
    let boost_line_baselines = WEAPON_RATE_SEEDS
        .par_iter()
        .map(|&seed| {
            let baseline = fixed_team_encounter(None, seed, WEAPON_RATE_TICKS, 1)?;
            let repeated = fixed_team_encounter(None, seed, WEAPON_RATE_TICKS, 1)?;
            if baseline != repeated {
                return Err(format!(
                    "W07 paired baseline encounter was not deterministic for seed {seed:08x}"
                ));
            }
            Ok(baseline)
        })
        .collect::<Result<Vec<_>, String>>()?;
    eprintln!(
        "[balance-gate] seeded weapon-rate baseline complete in {:.1}s",
        baseline_started.elapsed().as_secs_f64()
    );
    eprintln!("[balance-gate] starting 18-weapon x 36-rate live-fire matrix");
    let rate_matrix_started = Instant::now();
    let completed_rate_cases = AtomicUsize::new(0);
    let results: Vec<_> = WeaponId::ALL
        .par_iter()
        .map(|&id| {
            let rates = (1..=36)
                .into_par_iter()
                .map(|rate| {
                    let samples = WEAPON_RATE_SEEDS
                        .par_iter()
                        .map(|&seed| {
                            let boost_line_baseline = (id == WeaponId::W07BoostLine)
                                .then(|| {
                                    WEAPON_RATE_SEEDS
                                        .iter()
                                        .position(|candidate| *candidate == seed)
                                        .and_then(|index| boost_line_baselines.get(index).copied())
                                })
                                .flatten();
                            rate_encounter_measurement(
                                id,
                                rate,
                                seed,
                                WEAPON_RATE_TICKS,
                                boost_line_baseline,
                            )
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                    if WEAPON_RATE_DETERMINISM_LEVELS.contains(&rate) {
                        let deterministic_seed = WEAPON_RATE_SEEDS[0];
                        let deterministic_replay = rate_encounter_measurement(
                            id,
                            rate,
                            deterministic_seed,
                            WEAPON_RATE_TICKS,
                            (id == WeaponId::W07BoostLine).then(|| {
                                let index = WEAPON_RATE_SEEDS
                                    .iter()
                                    .position(|candidate| *candidate == deterministic_seed)
                                    .expect("the deterministic seed is in the seed catalog");
                                boost_line_baselines[index]
                            }),
                        )?;
                        if samples.first().copied() != Some(deterministic_replay) {
                            return Err(format!(
                                "{} rate-{rate} encounter was not deterministic for seed {deterministic_seed:08x}",
                                id.as_str()
                            ));
                        }
                    }
                    let effectiveness_by_seed = samples
                        .iter()
                        .copied()
                        .map(|sample| sample.effectiveness(WEAPON_RATE_TICKS as f64 / 60.0))
                        .collect::<Vec<_>>();
                    let mean = effectiveness_by_seed.iter().sum::<f64>()
                        / effectiveness_by_seed.len() as f64;
                    let completed = completed_rate_cases.fetch_add(1, Ordering::Relaxed) + 1;
                    if completed % 36 == 0 {
                        eprintln!(
                            "[balance-gate] weapon-rate matrix {completed}/{} cases in {:.1}s",
                            WeaponId::ALL.len() * 36,
                            rate_matrix_started.elapsed().as_secs_f64()
                        );
                    }
                    Ok((mean, effectiveness_by_seed))
                })
                .collect::<Result<Vec<(f64, Vec<f64>)>, String>>();
            (id, rates)
        })
        .collect();
    let results = results
        .into_iter()
        .map(|(id, rates)| rates.map(|rates| (id, rates)))
        .collect::<Result<Vec<_>, _>>()?;
    eprintln!(
        "[balance-gate] weapon-rate matrix complete in {:.1}s",
        rate_matrix_started.elapsed().as_secs_f64()
    );
    let mut failures = Vec::new();
    for (id, rate_measurements) in &results {
        let mean_effectiveness_by_rate = rate_measurements
            .iter()
            .map(|(mean, _)| *mean)
            .collect::<Vec<_>>();
        for (rate_index, (mean, effectiveness_by_seed)) in rate_measurements.iter().enumerate() {
            if !mean.is_finite()
                || *mean <= 0.01
                || effectiveness_by_seed
                    .iter()
                    .any(|effectiveness| !effectiveness.is_finite() || *effectiveness <= 0.01)
            {
                failures.push(format!(
                    "{} rate-{} failed to produce positive finite damage or control utility in every seeded live-combat encounter",
                    id.as_str(),
                    rate_index + 1,
                ));
            }
        }
        if let Some((index, pair)) = mean_effectiveness_by_rate
            .windows(2)
            .enumerate()
            .find(|(_, pair)| pair[1] + 1.0e-9 < pair[0])
        {
            println!(
                "rate mean diagnostic {} levels 1..{}: {:?}",
                id.as_str(),
                mean_effectiveness_by_rate.len(),
                mean_effectiveness_by_rate
            );
            failures.push(format!(
                "{} mean live-combat effectiveness falls as wing rate increases across {} seeds ({:.3} at level {}, {:.3} at level {})",
                id.as_str(),
                WEAPON_RATE_SEEDS.len(),
                pair[0],
                index + 1,
                pair[1],
                index + 2,
            ));
        }
        let effectiveness_by_rate = rate_measurements
            .iter()
            .map(|(_, effectiveness_by_seed)| effectiveness_by_seed.clone())
            .collect::<Vec<_>>();
        if let Some(regression) = first_rate_regression(&effectiveness_by_rate) {
            println!(
                "rate seed diagnostic {} seed={:08x} rates {}..{}: {:.3} -> {:.3}",
                id.as_str(),
                WEAPON_RATE_SEEDS[regression.seed_index],
                regression.previous_rate,
                regression.current_rate,
                regression.previous_effectiveness,
                regression.current_effectiveness,
            );
            failures.push(format!(
                "{} live-combat effectiveness falls for seed {:08x} as wing rate increases ({:.3} at level {}, {:.3} at level {})",
                id.as_str(),
                WEAPON_RATE_SEEDS[regression.seed_index],
                regression.previous_effectiveness,
                regression.previous_rate,
                regression.current_effectiveness,
                regression.current_rate,
            ));
        }
    }

    eprintln!("[balance-gate] starting matched fixed-squad weapon contributions");
    let contribution_started = Instant::now();
    let (weapon_contributions, contribution_failures) = weapon_contribution_rows()?;
    eprintln!(
        "[balance-gate] fixed-squad contributions complete in {:.1}s",
        contribution_started.elapsed().as_secs_f64()
    );
    failures.extend(contribution_failures);
    let contribution_spread = match weapon_contribution_spread(&weapon_contributions) {
        Ok(spread) => Some(spread),
        Err(error) => {
            failures.push(error);
            None
        }
    };
    if let Some(spread) = contribution_spread {
        let contribution_ratio = spread.ratio();
        println!(
            "18-weapon evolved level-36 matched six-ship/one-carrier encounter over {:.0}s and {} paired seeds min={}:per-carrier {:.3} (raw team {:.3}) max={}:per-carrier {:.3} (raw team {:.3}) spread={contribution_ratio:.3}x limit={MAX_WEAPON_CONTRIBUTION_RATIO:.2}x",
            WEAPON_CONTRIBUTION_TICKS as f64 / 60.0,
            WEAPON_CONTRIBUTION_SEEDS.len(),
            spread.minimum_weapon.as_str(),
            spread.minimum,
            weapon_contributions
                .iter()
                .find(|entry| entry.weapon == spread.minimum_weapon)
                .map_or(0.0, |entry| entry.shared_objective),
            spread.maximum_weapon.as_str(),
            spread.maximum,
            weapon_contributions
                .iter()
                .find(|entry| entry.weapon == spread.maximum_weapon)
                .map_or(0.0, |entry| entry.shared_objective),
        );
        if contribution_ratio > MAX_WEAPON_CONTRIBUTION_RATIO {
            failures.push(format!(
                "18-weapon fixed-squad per-carrier objective spread {contribution_ratio:.3}x exceeds {MAX_WEAPON_CONTRIBUTION_RATIO:.2}x ({} {:.3}, {} {:.3})",
                spread.minimum_weapon.as_str(),
                spread.minimum,
                spread.maximum_weapon.as_str(),
                spread.maximum,
            ));
        }
    } else {
        println!(
            "fixed-squad weapon contributions: measured {}/{} weapons over {:.0}s and {} paired seeds; full spread unavailable",
            weapon_contributions.len(),
            WeaponId::ALL.len(),
            WEAPON_CONTRIBUTION_TICKS as f64 / 60.0,
            WEAPON_CONTRIBUTION_SEEDS.len(),
        );
    }
    for contribution in &weapon_contributions {
        println!(
            "weapon_contribution={} marginal_objective_per_carrier={:.3} raw_shared_objective={:.3} target_damage={:.3} allied_damage_prevented={:.3} control_ticks={} state={:016x}",
            contribution.weapon.as_str(),
            contribution.marginal_objective,
            contribution.shared_objective,
            contribution.team_damage,
            contribution.allied_damage_prevented,
            contribution.control_ticks,
            contribution.final_hash,
        );
    }
    let campaign_cases = CAMPAIGN_SAMPLES
        .into_iter()
        .flat_map(|level| CAMPAIGN_SEEDS.into_iter().map(move |seed| (level, seed)))
        .collect::<Vec<_>>();
    eprintln!(
        "[balance-gate] starting {} campaign samples",
        campaign_cases.len()
    );
    let campaign_started = Instant::now();
    let completed_campaign_samples = AtomicUsize::new(0);
    let sample_results: Vec<_> = campaign_cases
        .into_par_iter()
        .map(|(level, seed)| {
            let result = simulate_campaign(level, seed, CAMPAIGN_SAMPLE_TICKS)
                .map(|result| (level, seed, result));
            let completed = completed_campaign_samples.fetch_add(1, Ordering::Relaxed) + 1;
            if completed % 12 == 0 {
                eprintln!(
                    "[balance-gate] campaign samples {completed}/{} in {:.1}s",
                    CAMPAIGN_SAMPLES.len() * CAMPAIGN_SEEDS.len(),
                    campaign_started.elapsed().as_secs_f64()
                );
            }
            result
        })
        .collect::<Result<Vec<_>, _>>()?;
    eprintln!(
        "[balance-gate] campaign samples complete in {:.1}s",
        campaign_started.elapsed().as_secs_f64()
    );
    let timed_out_samples = sample_results
        .iter()
        .filter(|(_, _, outcome)| {
            outcome.clear_tick.is_none()
                && !outcome.squad_defeated
                && outcome.simulated_ticks == CAMPAIGN_SAMPLE_TICKS
        })
        .count();
    let invalid_health_samples = sample_results
        .iter()
        .filter(|(_, _, outcome)| !outcome.ship_health.is_finite())
        .count();
    if invalid_health_samples > 0 {
        failures.push(format!(
            "{invalid_health_samples} campaign samples ended with non-finite ship health"
        ));
    }
    let mut breeder_pack_groups = 0;
    let mut breeder_pack_violation_count = 0;
    let mut unassigned_finale_breeder_spawns = 0;
    let mut max_live_breeder_bosses = 0;
    for (sample_level, seed, outcome) in &sample_results {
        max_live_breeder_bosses = max_live_breeder_bosses.max(outcome.max_live_breeder_bosses);
        unassigned_finale_breeder_spawns += outcome.unassigned_finale_breeder_spawns;
        breeder_pack_groups += outcome.breeder_boss_packs.len();
        for (pack, count, limit) in breeder_boss_pack_violations(&outcome.breeder_boss_packs) {
            breeder_pack_violation_count += 1;
            failures.push(format!(
                "campaign sample L{sample_level}/seed={seed:08x} breeder Boss pack {pack:?} spawned {count}, above limit {limit}"
            ));
        }
    }
    if unassigned_finale_breeder_spawns > 0 {
        failures.push(format!(
            "{unassigned_finale_breeder_spawns} finale breeder Boss spawn requests had no active BossActStarted act"
        ));
    }
    if max_live_breeder_bosses > 2 {
        failures.push(format!(
            "sampled worlds had {max_live_breeder_bosses} simultaneously live breeder Bosses, above the limit of 2"
        ));
    }
    // Campaign determinism witnesses are independent full simulations. Run
    // them through Rayon as a second parallel batch instead of serializing 96
    // additional 9,000-tick campaigns after the sampled outcomes complete.
    // Every sampled level/seed still gets its own same-seed replay and exact
    // outcome comparison; this only changes how the work is scheduled.
    eprintln!("[balance-gate] starting campaign determinism replays");
    let replay_started = Instant::now();
    let completed_campaign_replays = AtomicUsize::new(0);
    let repeated_samples = sample_results
        .par_iter()
        .map(|(level, seed, first)| {
            let result = simulate_campaign(*level, *seed, CAMPAIGN_SAMPLE_TICKS)
                .map(|repeated| (*level, *seed, *first == repeated));
            let completed = completed_campaign_replays.fetch_add(1, Ordering::Relaxed) + 1;
            if completed % 12 == 0 {
                eprintln!(
                    "[balance-gate] campaign determinism replays {completed}/{} in {:.1}s",
                    sample_results.len(),
                    replay_started.elapsed().as_secs_f64()
                );
            }
            result
        })
        .collect::<Result<Vec<_>, String>>()?;
    eprintln!(
        "[balance-gate] campaign determinism replays complete in {:.1}s",
        replay_started.elapsed().as_secs_f64()
    );
    for (level, seed, matches) in repeated_samples {
        if !matches {
            failures.push(format!(
                "non-deterministic or invalid campaign state at level {level} seed {seed:08x}"
            ));
        }
    }
    let inactive_worlds = sample_results
        .iter()
        .filter(|(_, _, outcome)| outcome.shots_fired == 0 || outcome.eliminations == 0)
        .map(|(level, seed, outcome)| (*level, *seed, outcome.shots_fired, outcome.eliminations))
        .collect::<Vec<_>>();
    if let Some(first) = inactive_worlds.first() {
        failures.push(format!(
            "{} sampled worlds did not both fire and eliminate an enemy (first: level={} seed={} shots={} eliminations={})",
            inactive_worlds.len(), first.0, first.1, first.2, first.3
        ));
    }
    let boss_samples = sample_results
        .iter()
        .filter(|(level, _, _)| *level >= 5 && *level <= CAMPAIGN_LEVELS && *level % 5 == 0)
        .collect::<Vec<_>>();
    let boss_encounters = boss_samples
        .iter()
        .filter(|(_, _, outcome)| outcome.boss_encountered)
        .count();
    if boss_encounters != boss_samples.len() {
        failures.push(format!(
            "only {boss_encounters}/{} sampled boss levels spawned a live boss within the 150s simulation window",
            boss_samples.len()
        ));
    }
    for boss_level in BOSS_FIRST_SHOW_LEVELS {
        let outcomes = sample_results
            .iter()
            .filter(|(level, _, _)| *level == boss_level)
            .collect::<Vec<_>>();
        if outcomes.len() != CAMPAIGN_SEEDS.len()
            || outcomes
                .iter()
                .any(|(_, _, outcome)| !outcome.boss_encountered)
        {
            failures.push(format!(
                "Boss first-show level L{boss_level} did not run all {} seeded encounters",
                CAMPAIGN_SEEDS.len()
            ));
        }
    }
    for wall_level in CAMPAIGN_WALL_LEVELS {
        let expected_window = if wall_level % 5 == 0 {
            BOSS_WALL_CLEAR_SECONDS
        } else {
            NORMAL_WALL_CLEAR_SECONDS
        };
        let outcomes = sample_results
            .iter()
            .filter(|(level, _, _)| *level == wall_level)
            .collect::<Vec<_>>();
        if outcomes.len() != CAMPAIGN_SEEDS.len() {
            failures.push(format!(
                "required wall sample L{wall_level} has {} seeded runs, expected {}",
                outcomes.len(),
                CAMPAIGN_SEEDS.len()
            ));
            continue;
        }
        for (_, seed, outcome) in outcomes {
            let Some(clear_tick) = outcome.clear_tick else {
                failures.push(format!(
                    "wall sample L{wall_level}/seed={seed:08x} timed out before clear"
                ));
                continue;
            };
            let clear_seconds = clear_tick as f64 / 60.0;
            if clear_seconds < expected_window.0 || clear_seconds > expected_window.1 {
                failures.push(format!(
                    "wall sample L{wall_level}/seed={seed:08x} cleared in {clear_seconds:.1}s, outside [{:.0}s, {:.0}s]",
                    expected_window.0, expected_window.1
                ));
            }
        }
    }
    let max_effective_boss_count = sample_results
        .iter()
        .map(|(_, _, outcome)| outcome.max_effective_boss_count)
        .max()
        .unwrap_or_default();
    let cap_violations = sample_results
        .iter()
        .filter(|(_, _, outcome)| outcome.max_effective_boss_count > 4)
        .count();
    if cap_violations > 0 {
        failures.push(format!(
            "{cap_violations} sampled worlds exceeded the four-boss effective cap"
        ));
    }
    let total_eliminations = sample_results
        .iter()
        .map(|(_, _, outcome)| outcome.eliminations)
        .sum::<u64>();
    let campaign_outcomes = sample_results
        .iter()
        .filter(|(level, _, _)| *level <= CAMPAIGN_LEVELS)
        .collect::<Vec<_>>();
    let campaign_clears = campaign_outcomes
        .iter()
        .filter_map(|(_, _, outcome)| outcome.clear_tick.map(|tick| tick as f64 / 60.0))
        .count();
    let campaign_clear_rate = campaign_clears as f64 / campaign_outcomes.len() as f64;
    if campaign_clear_rate < 0.85 {
        let failed_samples = campaign_outcomes
            .iter()
            .filter(|(_, _, outcome)| outcome.clear_tick.is_none())
            .map(|(level, seed, outcome)| {
                format!(
                    "L{level}/seed={seed:08x}/remaining={}/bosses={}/director={:?}",
                    outcome.remaining_viruses,
                    outcome.max_effective_boss_count,
                    outcome.director_state,
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        failures.push(format!(
            "sampled campaign clear rate {:.1}% is below 85%; incomplete samples: {failed_samples}",
            campaign_clear_rate * 100.0
        ));
    }
    let campaign_wins = campaign_outcomes
        .iter()
        .filter(|(_, _, outcome)| {
            outcome.clear_tick.is_some() && !outcome.player_defeated && !outcome.squad_defeated
        })
        .count();
    let campaign_win_rate = campaign_wins as f64 / campaign_outcomes.len() as f64;
    if campaign_win_rate < 0.85 {
        failures.push(format!(
            "sampled campaign win rate with a surviving pilot {:.1}% is below 85%",
            campaign_win_rate * 100.0
        ));
    }
    let pilot_survival = campaign_outcomes
        .iter()
        .filter(|(_, _, outcome)| !outcome.player_defeated)
        .count() as f64
        / campaign_outcomes.len() as f64;
    if pilot_survival < 0.85 {
        failures.push(format!(
            "sampled campaign pilot survival {pilot_survival:.1}% is below 85%"
        ));
    }
    let normal_clear_times = campaign_outcomes
        .iter()
        .filter(|(level, _, _)| *level % 5 != 0)
        .filter_map(|(_, _, outcome)| outcome.clear_tick.map(|tick| tick as f64 / 60.0))
        .collect::<Vec<_>>();
    let boss_clear_times = campaign_outcomes
        .iter()
        .filter(|(level, _, _)| *level % 5 == 0)
        .filter_map(|(_, _, outcome)| outcome.clear_tick.map(|tick| tick as f64 / 60.0))
        .collect::<Vec<_>>();
    let normal_clear_p50 = median(normal_clear_times);
    let boss_clear_p50 = median(boss_clear_times);
    if normal_clear_p50
        .is_none_or(|p50| !(NORMAL_CLEAR_P50_SECONDS.0..=NORMAL_CLEAR_P50_SECONDS.1).contains(&p50))
    {
        failures.push(format!(
            "normal-level clear-time P50 {:?} is outside [{:.0}s, {:.0}s]",
            normal_clear_p50, NORMAL_CLEAR_P50_SECONDS.0, NORMAL_CLEAR_P50_SECONDS.1
        ));
    }
    if boss_clear_p50
        .is_none_or(|p50| !(BOSS_CLEAR_P50_SECONDS.0..=BOSS_CLEAR_P50_SECONDS.1).contains(&p50))
    {
        failures.push(format!(
            "boss-level clear-time P50 {:?} is outside [{:.0}s, {:.0}s]",
            boss_clear_p50, BOSS_CLEAR_P50_SECONDS.0, BOSS_CLEAR_P50_SECONDS.1
        ));
    }
    let player_defeats = campaign_outcomes
        .iter()
        .filter(|(_, _, outcome)| outcome.player_defeated)
        .count();
    let average_remaining_viruses = sample_results
        .iter()
        .map(|(_, _, outcome)| outcome.remaining_viruses)
        .sum::<usize>() as f64
        / sample_results.len() as f64;
    println!(
        "sampled levels={} seeds={} window={:.0}s campaign_clears={}/{} clear_rate={:.1}% wins_with_pilot_alive={}/{} win_rate={:.1}% pilot_survival={:.1}% normal_clear_p50={:?} boss_clear_p50={:?} pilot_defeats={} timeouts={} active_combat={}/{} eliminations={} avg_remaining_viruses={:.1} live_boss_entries={}/{} max_observed_effective_bosses={} cap_violations={} breeder_pack_groups={} breeder_pack_violations={} unassigned_finale_breeder_spawns={} max_live_breeder_bosses={} 18_weapon_live_squad_objective_spread={:?}",
        CAMPAIGN_SAMPLES.len(),
        CAMPAIGN_SEEDS.len(),
        CAMPAIGN_SAMPLE_TICKS as f64 / 60.0,
        campaign_clears,
        campaign_outcomes.len(),
        campaign_clear_rate * 100.0,
        campaign_wins,
        campaign_outcomes.len(),
        campaign_win_rate * 100.0,
        pilot_survival * 100.0,
        normal_clear_p50,
        boss_clear_p50,
        player_defeats,
        timed_out_samples,
        sample_results.len() - inactive_worlds.len(),
        sample_results.len(),
        total_eliminations,
        average_remaining_viruses,
        boss_encounters,
        boss_samples.len(),
        max_effective_boss_count,
        cap_violations,
        breeder_pack_groups,
        breeder_pack_violation_count,
        unassigned_finale_breeder_spawns,
        max_live_breeder_bosses,
        contribution_spread,
    );
    for level in CAMPAIGN_SAMPLES {
        let Some(summary) = campaign_level_summary(sample_results.iter(), level) else {
            continue;
        };
        println!(
            "campaign_level L{level} samples={} clears={}/{} clear_rate={:.1}% pilot_alive_wins={}/{} pilot_alive_win_rate={:.1}% pilot_survivors={}/{} pilot_survival={:.1}% clear_time_p50_seconds={:?}",
            summary.samples,
            summary.clears,
            summary.samples,
            summary.clear_rate * 100.0,
            summary.pilot_alive_wins,
            summary.samples,
            summary.pilot_alive_win_rate * 100.0,
            summary.pilot_survivors,
            summary.samples,
            summary.pilot_survival_rate * 100.0,
            summary.clear_time_p50_seconds,
        );
    }
    if failures.is_empty() {
        eprintln!(
            "[balance-gate] all checks passed in {:.1}s",
            gate_started.elapsed().as_secs_f64()
        );
        Ok(())
    } else {
        eprintln!(
            "[balance-gate] finished with {} failures in {:.1}s",
            failures.len(),
            gate_started.elapsed().as_secs_f64()
        );
        Err(failures.join("; "))
    }
}

fn track_index(track: UpgradeTrack) -> usize {
    match track {
        UpgradeTrack::MainPower => 0,
        UpgradeTrack::MainRate => 1,
        UpgradeTrack::WingPower => 2,
        UpgradeTrack::WingRate => 3,
    }
}

fn marginal_upgrade_value(track: UpgradeTrack, current_level: u16) -> f64 {
    let Some(next_level) = current_level.checked_add(1) else {
        return 0.0;
    };
    match track {
        UpgradeTrack::MainPower => {
            let current =
                starsweep_combat::MainWeaponStats::new(current_level, 1).damage_multiplier;
            let next = starsweep_combat::MainWeaponStats::new(next_level, 1).damage_multiplier;
            next / current - 1.0
        }
        UpgradeTrack::MainRate => {
            let current =
                starsweep_combat::MainWeaponStats::new(1, current_level).fire_rate_multiplier;
            let next = starsweep_combat::MainWeaponStats::new(1, next_level).fire_rate_multiplier;
            next / current - 1.0
        }
        UpgradeTrack::WingPower => {
            power_multiplier(next_level) / power_multiplier(current_level) - 1.0
        }
        UpgradeTrack::WingRate => {
            let damage_per_level =
                f64::from(starsweep_combat::WEAPON_RATE_DAMAGE_BONUS_BASIS_POINTS) / 10_000.0;
            let cadence_per_level =
                f64::from(starsweep_combat::WEAPON_RATE_CADENCE_BASIS_POINTS) / 10_000.0;
            let current = (1.0 + damage_per_level * f64::from(current_level - 1))
                * (1.0 + cadence_per_level * f64::from(current_level - 1));
            let next = (1.0 + damage_per_level * f64::from(next_level - 1))
                * (1.0 + cadence_per_level * f64::from(next_level - 1));
            let milestone_bonus = if [2, 6, 12, 18, 26, 36].contains(&next_level) {
                0.20
            } else {
                0.0
            };
            next / current - 1.0 + milestone_bonus
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum EconomyPolicy {
    Balanced,
    MainFirst,
    WingFirst,
    BestAffordable,
}

impl EconomyPolicy {
    const ALL: [Self; 4] = [
        Self::Balanced,
        Self::MainFirst,
        Self::WingFirst,
        Self::BestAffordable,
    ];

    const fn name(self) -> &'static str {
        match self {
            Self::Balanced => "balanced",
            Self::MainFirst => "main-first",
            Self::WingFirst => "wing-first",
            Self::BestAffordable => "best-affordable",
        }
    }

    const fn priority(self) -> [UpgradeTrack; 4] {
        match self {
            Self::Balanced => [
                UpgradeTrack::MainPower,
                UpgradeTrack::WingPower,
                UpgradeTrack::MainRate,
                UpgradeTrack::WingRate,
            ],
            Self::MainFirst => [
                UpgradeTrack::MainPower,
                UpgradeTrack::MainRate,
                UpgradeTrack::WingPower,
                UpgradeTrack::WingRate,
            ],
            Self::WingFirst => [
                UpgradeTrack::WingPower,
                UpgradeTrack::WingRate,
                UpgradeTrack::MainPower,
                UpgradeTrack::MainRate,
            ],
            Self::BestAffordable => [
                UpgradeTrack::MainPower,
                UpgradeTrack::MainRate,
                UpgradeTrack::WingPower,
                UpgradeTrack::WingRate,
            ],
        }
    }
}

fn choose_best_affordable(
    curve: EconomyCurve,
    levels: [u16; 4],
    credits: u64,
    wing_rate_reserved: bool,
) -> Option<(UpgradeTrack, u64, f64)> {
    [
        UpgradeTrack::MainPower,
        UpgradeTrack::MainRate,
        UpgradeTrack::WingPower,
        UpgradeTrack::WingRate,
    ]
    .into_iter()
    .filter(|track| !(wing_rate_reserved && *track == UpgradeTrack::WingRate))
    .filter_map(|track| {
        let level = levels[track_index(track)];
        let cost = curve.upgrade_cost(track, level)?;
        if cost > credits {
            return None;
        }
        let value_per_credit = marginal_upgrade_value(track, level) / cost.max(1) as f64;
        Some((track, cost, value_per_credit))
    })
    .max_by(|left, right| left.2.total_cmp(&right.2))
}

fn econ_audit() -> Result<(), String> {
    let curve = EconomyCurve::default();
    for policy in EconomyPolicy::ALL {
        let mut credits = 0_u64;
        let mut wing_reserve = 0_u64;
        let mut wing_remainder = 0_u64;
        let mut total_income = 0_u64;
        let mut total_spent = 0_u64;
        let mut purchases = 0_u64;
        let mut levels = [1_u16; 4];
        let mut wing_milestones = [1_u16; 3];
        for stage in 1..=CAMPAIGN_LEVELS {
            let income = curve.level_income(stage);
            total_income = total_income.saturating_add(income);
            if policy == EconomyPolicy::Balanced {
                let numerator = income.saturating_mul(35).saturating_add(wing_remainder);
                let exact_allocation = numerator / 100;
                wing_remainder = numerator % 100;
                wing_reserve = wing_reserve.saturating_add(exact_allocation);
                credits = credits.saturating_add(income.saturating_sub(exact_allocation));
                while let Some(cost) = curve.upgrade_cost(UpgradeTrack::WingRate, levels[3]) {
                    if cost > wing_reserve {
                        break;
                    }
                    wing_reserve -= cost;
                    levels[3] += 1;
                    total_spent = total_spent.saturating_add(cost);
                    purchases += 1;
                }
                if curve
                    .upgrade_cost(UpgradeTrack::WingRate, levels[3])
                    .is_none()
                {
                    credits = credits.saturating_add(wing_reserve);
                    wing_reserve = 0;
                }
            } else {
                credits = credits.saturating_add(income);
            }

            loop {
                let selected = if policy == EconomyPolicy::BestAffordable {
                    choose_best_affordable(curve, levels, credits, false)
                        .map(|(track, cost, _)| (track, cost))
                } else {
                    policy.priority().into_iter().find_map(|track| {
                        if policy == EconomyPolicy::Balanced && track == UpgradeTrack::WingRate {
                            return None;
                        }
                        curve
                            .upgrade_cost(track, levels[track_index(track)])
                            .filter(|cost| *cost <= credits)
                            .map(|cost| (track, cost))
                    })
                };
                let Some((track, cost)) = selected else {
                    break;
                };
                let index = track_index(track);
                let Some(next_level) = levels[index].checked_add(1) else {
                    return Err(format!("{} upgrade level overflow", policy.name()));
                };
                if next_level > track.max_level() {
                    return Err(format!(
                        "{} strategy exceeded the {:?} upgrade cap",
                        policy.name(),
                        track
                    ));
                }
                credits -= cost;
                total_spent = total_spent.saturating_add(cost);
                purchases = purchases.saturating_add(1);
                levels[index] = next_level;
            }
            match stage {
                150 => wing_milestones[0] = levels[3],
                240 => wing_milestones[1] = levels[3],
                295 => wing_milestones[2] = levels[3],
                _ => {}
            }
        }

        if purchases == 0 || levels.iter().all(|level| *level <= 1) {
            return Err(format!(
                "{} strategy made no progression from L1 through L300",
                policy.name()
            ));
        }
        for track in [
            UpgradeTrack::MainPower,
            UpgradeTrack::MainRate,
            UpgradeTrack::WingPower,
            UpgradeTrack::WingRate,
        ] {
            if let Some(next_cost) = curve.upgrade_cost(track, levels[track_index(track)]) {
                if credits.saturating_add(wing_reserve) >= next_cost {
                    return Err(format!(
                        "{} strategy ended with stranded funds (credits={credits}, wing reserve={wing_reserve}) sufficient for {:?} level {}",
                        policy.name(),
                        track,
                        levels[track_index(track)] + 1
                    ));
                }
            }
        }
        if policy == EconomyPolicy::Balanced {
            if wing_milestones != [22, 32, 36] {
                return Err(format!(
                    "balanced wing-rate milestones {:?} do not meet [22, 32, 36]",
                    wing_milestones
                ));
            }
            if let Some(next_wing_cost) = curve.upgrade_cost(UpgradeTrack::WingRate, levels[3]) {
                if wing_reserve >= next_wing_cost {
                    return Err(format!(
                        "balanced strategy ended with stranded wing reserve {wing_reserve} sufficient for the next wing-rate level"
                    ));
                }
            }
        }
        println!(
            "{}: income={total_income} spent={total_spent} remaining={credits} wing_reserve={wing_reserve} purchases={purchases} main_power={} main_rate={} wing_power={} wing_rate={} wing_rate@L150/L240/L295={}/{}/{}",
            policy.name(),
            levels[0],
            levels[1],
            levels[2],
            levels[3],
            wing_milestones[0],
            wing_milestones[1],
            wing_milestones[2]
        );
        if total_spent > total_income {
            return Err(format!(
                "{} spent more currency than it earned",
                policy.name()
            ));
        }
    }
    Ok(())
}

fn ai_bench() -> Result<(), String> {
    const PLANS: usize = 1_000;
    const PERSONALITIES: [AIPersonality; 6] = [
        AIPersonality::VANGUARD,
        AIPersonality::GUNSHIP,
        AIPersonality::SNIPER,
        AIPersonality::FLANKER,
        AIPersonality::GUARDIAN,
        AIPersonality::TACTICIAN,
    ];
    const COMMANDS: [SquadCommand; 5] = [
        SquadCommand::FocusFire,
        SquadCommand::Spread,
        SquadCommand::EscortMe,
        SquadCommand::FreeHunt,
        SquadCommand::AllOutOverdrive,
    ];

    let benchmark_cases = [(1_u8, false), (2, true), (5, true), (10, true), (10, false)];
    let mut timing_failures = Vec::new();
    for (squad_size, human_pilot) in benchmark_cases {
        let perception = ai_benchmark_perception(squad_size, human_pilot)?;
        let ai_count = usize::from(squad_size) - usize::from(human_pilot);
        let personalities = (0..ai_count)
            .map(|slot| PERSONALITIES[slot % PERSONALITIES.len()])
            .collect::<Vec<_>>();
        let roles = (0..ai_count)
            .map(|slot| match slot % 4 {
                0 => TacticalRole::Sniper,
                1 => TacticalRole::Breaker,
                2 => TacticalRole::AreaControl,
                _ => TacticalRole::Support,
            })
            .collect::<Vec<_>>();
        let mut coordinator = SquadCoordinator {
            roles,
            ..SquadCoordinator::default()
        };

        for command in COMMANDS {
            coordinator.issue(command);
            let decisions = coordinator.plan(&perception, &personalities);
            validate_ai_decisions(&decisions, &perception, ai_count)?;
        }
        coordinator.issue(SquadCommand::FreeHunt);
        let mut decisions = Vec::with_capacity(ai_count);
        for _ in 0..50 {
            coordinator.plan_into(&perception, &personalities, &mut decisions);
            std::hint::black_box(&decisions);
        }

        let mut samples = Vec::with_capacity(PLANS);
        for _ in 0..PLANS {
            let start = Instant::now();
            coordinator.plan_into(&perception, &personalities, &mut decisions);
            std::hint::black_box(&decisions);
            samples.push(start.elapsed().as_secs_f64() * 1_000.0);
        }
        let mean_ms = samples.iter().sum::<f64>() / samples.len() as f64;
        let p99_ms = percentile(&samples, 99)
            .ok_or_else(|| "AI planner benchmark produced no timing samples".to_owned())?;
        println!(
            "ships={squad_size} human_pilot={human_pilot} ai_decisions={} viruses={} threats={} mean={mean_ms:.4}ms/tick p99={p99_ms:.4}ms/tick",
            ai_count,
            perception.viruses.len(),
            perception.threats.len(),
        );
        if !mean_ms.is_finite() || !p99_ms.is_finite() {
            return Err("AI planner benchmark produced a non-finite duration".to_owned());
        }
        if squad_size == 10 && (mean_ms >= 0.25 || p99_ms >= 0.25) {
            timing_failures.push(format!(
                "10-ship planner exceeds 0.25ms/tick (mean={mean_ms:.4}ms, p99={p99_ms:.4}ms, human_pilot={human_pilot})"
            ));
        }
    }
    let outcomes = ai_outcome_bench()?;
    for squad_size in [2_u8, 5, 10] {
        let cases = outcomes
            .iter()
            .filter(|outcome| outcome.squad_size == squad_size)
            .collect::<Vec<_>>();
        let successes = cases
            .iter()
            .filter(|outcome| outcome.rescue_reached)
            .count();
        for missed in cases.iter().filter(|outcome| !outcome.rescue_reached) {
            println!(
                "rescue_miss ships={} personality={} command={:?}",
                missed.squad_size, missed.personality_index, missed.command
            );
        }
        let rescue_rate = successes as f64 / cases.len() as f64;
        println!(
            "outcomes ships={squad_size} fixtures={} rescue_arrivals={successes}/{} rate={:.1}%",
            cases.len(),
            cases.len(),
            rescue_rate * 100.0
        );
        if rescue_rate < 0.80 {
            timing_failures.push(format!(
                "{squad_size}-ship tactical rescue reached the downed pilot in only {:.1}% of personality/command fixtures (minimum 80%)",
                rescue_rate * 100.0
            ));
        }
    }
    let survival_ratio = outcomes
        .iter()
        .map(|outcome| outcome.surviving_ai as f64)
        .sum::<f64>()
        / outcomes
            .iter()
            .map(|outcome| outcome.initial_ai as f64)
            .sum::<f64>();
    let overlap_ticks = outcomes
        .iter()
        .map(|outcome| outcome.player_overlap_ticks)
        .sum::<u64>();
    let spacing_violation_ticks = outcomes
        .iter()
        .map(|outcome| outcome.spacing_violation_ticks)
        .sum::<u64>();
    for outcome in outcomes
        .iter()
        .filter(|outcome| outcome.first_spacing_violation.is_some())
    {
        let violation = outcome
            .first_spacing_violation
            .expect("filtered outcome has a spacing violation");
        println!(
            "spacing_violation ships={} personality={} command={:?} tick={} pair={}:{} distance={:.3}px",
            outcome.squad_size,
            outcome.personality_index,
            outcome.command,
            violation.tick,
            violation.left_ship,
            violation.right_ship,
            violation.distance,
        );
    }
    println!(
        "outcomes personality_command_fixtures={} AI_survival={:.1}% human_overlap_ticks={overlap_ticks} close_spacing_ticks={spacing_violation_ticks}",
        outcomes.len(),
        survival_ratio * 100.0
    );
    if survival_ratio < 0.90 {
        timing_failures.push(format!(
            "AI ship survival across personality/command fixtures is {:.1}% (minimum 90%)",
            survival_ratio * 100.0
        ));
    }
    if overlap_ticks > 0 {
        timing_failures.push(format!(
            "AI ships overlapped the human pilot in {overlap_ticks} measured ticks"
        ));
    }
    if spacing_violation_ticks > 0 {
        timing_failures.push(format!(
            "AI squads violated the {:.0}px minimum spacing in {spacing_violation_ticks} measured ticks",
            AI_MIN_SHIP_SPACING
        ));
    }
    if timing_failures.is_empty() {
        Ok(())
    } else {
        Err(timing_failures.join("; "))
    }
}

#[derive(Clone, Copy, Debug)]
struct AIBenchCase {
    squad_size: u8,
    personality_index: usize,
    command: SquadCommand,
}

#[derive(Clone, Copy, Debug)]
struct AIBenchOutcome {
    squad_size: u8,
    personality_index: usize,
    command: SquadCommand,
    initial_ai: usize,
    surviving_ai: usize,
    rescue_reached: bool,
    player_overlap_ticks: u64,
    spacing_violation_ticks: u64,
    first_spacing_violation: Option<SpacingViolation>,
}

#[derive(Clone, Copy, Debug)]
struct SpacingViolation {
    tick: usize,
    left_ship: u32,
    right_ship: u32,
    distance: f32,
}

fn ai_outcome_bench() -> Result<Vec<AIBenchOutcome>, String> {
    const PERSONALITIES: [AIPersonality; 6] = [
        AIPersonality::VANGUARD,
        AIPersonality::GUNSHIP,
        AIPersonality::SNIPER,
        AIPersonality::FLANKER,
        AIPersonality::GUARDIAN,
        AIPersonality::TACTICIAN,
    ];
    const COMMANDS: [SquadCommand; 5] = [
        SquadCommand::FocusFire,
        SquadCommand::Spread,
        SquadCommand::EscortMe,
        SquadCommand::FreeHunt,
        SquadCommand::AllOutOverdrive,
    ];
    let cases = [1_u8, 2, 5, 10]
        .into_iter()
        .flat_map(|squad_size| {
            (0..PERSONALITIES.len()).flat_map(move |personality_index| {
                COMMANDS.into_iter().map(move |command| AIBenchCase {
                    squad_size,
                    personality_index,
                    command,
                })
            })
        })
        .collect::<Vec<_>>();
    cases
        .par_iter()
        .map(|case| ai_outcome_case(*case, PERSONALITIES[case.personality_index]))
        .collect()
}

fn ai_outcome_case(
    case: AIBenchCase,
    personality: AIPersonality,
) -> Result<AIBenchOutcome, String> {
    const TICKS: usize = 240;
    let human_pilot = case.squad_size > 1;
    let ai_count = usize::from(case.squad_size) - usize::from(human_pilot);
    let seed = 0x0A17_2026
        ^ (u32::from(case.squad_size) << 16)
        ^ (case.personality_index as u32)
        ^ ((case.command as u32) << 8);
    let mut world = SimWorld::new(seed);
    let mut ai_ids = Vec::with_capacity(ai_count);
    let mut pilot_id = None;
    for slot in 0..case.squad_size {
        let position = AI_BENCH_START_POSITIONS[usize::from(slot)];
        let is_pilot = human_pilot && slot == 0;
        let ship = world
            .spawn_ship(ShipSpec {
                position,
                pilot: is_pilot,
                lives: 10,
                hit_points: 1_000.0,
                ..ShipSpec::default()
            })
            .map_err(|error| format!("AI outcome ship spawn failed: {error:?}"))?;
        if is_pilot {
            pilot_id = Some(ship);
        } else {
            ai_ids.push(ship);
        }
        if !is_pilot
            && !world.configure_weapon_loadout(ship, WeaponId::W01Ricochet, None, [true, false])
        {
            return Err("AI outcome fixture could not equip a real weapon loadout".to_owned());
        }
    }
    for index in 0..48 {
        let x = 20.0 + (index % 8) as f32 * 58.0;
        let y = 55.0 + (index / 8) as f32 * 56.0;
        world
            .spawn_virus(VirusSpec {
                hit_points: 800.0,
                velocity: Vec2::new(0.0, 18.0),
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(x, y))
            })
            .map_err(|error| format!("AI outcome virus spawn failed: {error:?}"))?;
    }
    if let Some(pilot_id) = pilot_id {
        let pilot_position = world
            .ship(pilot_id)
            .ok_or_else(|| "AI outcome pilot disappeared during setup".to_owned())?
            .position;
        for side in [-1.0_f32, 1.0] {
            world
                .spawn_enemy_orb(EnemyOrbSpec {
                    position: Vec2::new(pilot_position.x + side * 24.0, pilot_position.y - 150.0),
                    velocity: Vec2::new(-side * 18.0, 190.0),
                    radius: 6.0,
                    lifespan: Some(240),
                    damage: 8.0,
                })
                .map_err(|error| format!("AI outcome threat spawn failed: {error:?}"))?;
        }
    }

    let roles = (0..ai_count)
        .map(|slot| match slot % 4 {
            0 => TacticalRole::Sniper,
            1 => TacticalRole::Breaker,
            2 => TacticalRole::AreaControl,
            _ => TacticalRole::Support,
        })
        .collect::<Vec<_>>();
    let personalities = vec![personality; ai_count];
    let coordinator = SquadCoordinator {
        roles,
        ..SquadCoordinator::default()
    };
    let mut coordinator = coordinator;
    coordinator.issue(case.command);
    let mut rescue_reached = false;
    let mut player_overlap_ticks = 0_u64;
    let mut spacing_violation_ticks = 0_u64;
    let mut first_spacing_violation = None;

    for tick in 0..TICKS {
        let mut perception = BattlefieldPerception::capture(&world);
        if let Some(pilot_id) = pilot_id {
            if let Ok(pilot_ship_id) = u32::try_from(pilot_id.index()) {
                if let Some(pilot) = perception
                    .ships
                    .iter_mut()
                    .find(|ship| ship.id == pilot_ship_id)
                {
                    // Keep the downed target in the live world so movement and
                    // path arrival are measured by SimWorld; only its tactical
                    // condition is marked downed for the rescue planner.
                    pilot.lives = 0;
                }
            }
        }
        let decisions = coordinator.plan(&perception, &personalities);
        let live_ai = perception
            .ships
            .iter()
            .filter(|ship| !ship.pilot)
            .collect::<Vec<_>>();
        if decisions.len() != live_ai.len() {
            return Err(format!(
                "{}-ship {:?} outcome returned {} decisions for {} live AI ships",
                case.squad_size,
                case.command,
                decisions.len(),
                live_ai.len()
            ));
        }
        validate_ai_decisions(&decisions, &perception, live_ai.len())?;
        let mut input = FrameInput::IDLE;
        for (ship, decision) in live_ai.iter().zip(&decisions) {
            let index = usize::try_from(ship.id)
                .map_err(|_| "AI outcome returned an invalid ship slot".to_owned())?;
            input.pilots[index] = PilotInput {
                movement: MoveIntent::Axis(decision.movement),
                fire: true,
                overdrive: false,
            };
            if decision.rescue_target.is_some() {
                if let Some(pilot_id) = pilot_id {
                    if let Some(pilot) = world.ship(pilot_id) {
                        if (pilot.position - ship.position).length() <= AI_RESCUE_RANGE {
                            rescue_reached = true;
                        }
                    }
                }
            }
        }
        if let Some(pilot_id) = pilot_id {
            let index = pilot_id.index();
            input.pilots[index] = PilotInput::IDLE;
        }
        world.step(input);

        let mut ships = Vec::with_capacity(usize::from(case.squad_size));
        world.for_each_ship(|ship| ships.push(ship));
        for left in 0..ships.len() {
            for right in left + 1..ships.len() {
                let distance = (ships[left].position - ships[right].position).length();
                if distance < ships[left].radius + ships[right].radius
                    && human_pilot
                    && (ships[left].pilot || ships[right].pilot)
                {
                    player_overlap_ticks = player_overlap_ticks.saturating_add(1);
                }
                if distance < AI_MIN_SHIP_SPACING
                    && !(human_pilot && (ships[left].pilot || ships[right].pilot))
                {
                    spacing_violation_ticks = spacing_violation_ticks.saturating_add(1);
                    first_spacing_violation.get_or_insert(SpacingViolation {
                        tick,
                        left_ship: u32::from(ships[left].id.index),
                        right_ship: u32::from(ships[right].id.index),
                        distance,
                    });
                }
            }
        }
    }
    if let Some(pilot_id) = pilot_id {
        let pilot = world
            .ship(pilot_id)
            .ok_or_else(|| "AI outcome downed-pilot proxy was lost".to_owned())?;
        for ai_id in &ai_ids {
            if world
                .ship(*ai_id)
                .is_some_and(|ai| (pilot.position - ai.position).length() <= AI_RESCUE_RANGE)
            {
                rescue_reached = true;
            }
        }
    }
    let surviving_ai = ai_ids
        .iter()
        .filter(|id| world.ship(**id).is_some())
        .count();
    Ok(AIBenchOutcome {
        squad_size: case.squad_size,
        personality_index: case.personality_index,
        command: case.command,
        initial_ai: ai_count,
        surviving_ai,
        rescue_reached,
        player_overlap_ticks,
        spacing_violation_ticks,
        first_spacing_violation,
    })
}

fn ai_benchmark_perception(
    squad_size: u8,
    human_pilot: bool,
) -> Result<BattlefieldPerception, String> {
    let mut world = SimWorld::new(0xA1B3_2026 ^ u32::from(squad_size));
    for slot in 0..squad_size {
        world
            .spawn_ship(ShipSpec {
                pilot: human_pilot && slot == 0,
                position: Vec2::new(60.0 + f32::from(slot) * 35.0, 700.0),
                ..ShipSpec::default()
            })
            .map_err(|error| format!("AI benchmark ship spawn failed: {error:?}"))?;
    }
    for index in 0..512 {
        let position = Vec2::new(
            10.0 + (index % 32) as f32 * 13.0,
            50.0 + (index / 32) as f32 * 18.0,
        );
        world
            .spawn_virus(VirusSpec::normal(VirusId::Normal, position))
            .map_err(|error| format!("AI benchmark virus spawn failed: {error:?}"))?;
    }
    for index in 0..1_024 {
        let position = Vec2::new(
            4.0 + (index % 64) as f32 * 7.0,
            20.0 + (index / 64) as f32 * 48.0,
        );
        world
            .spawn_enemy_orb(EnemyOrbSpec {
                position,
                velocity: Vec2::new(0.0, 15.0),
                lifespan: None,
                ..EnemyOrbSpec::default()
            })
            .map_err(|error| format!("AI benchmark hostile-orb spawn failed: {error:?}"))?;
    }
    Ok(BattlefieldPerception::capture(&world))
}

fn validate_ai_decisions(
    decisions: &[starsweep_ai::PilotDecision],
    perception: &BattlefieldPerception,
    expected_count: usize,
) -> Result<(), String> {
    if decisions.len() != expected_count {
        return Err(format!(
            "AI planner returned {} decisions for {expected_count} controlled ships",
            decisions.len()
        ));
    }
    for decision in decisions {
        let movement_length = decision.movement.length();
        if !decision.movement.is_finite()
            || !movement_length.is_finite()
            || movement_length > 1.000_01
            || !decision.danger.is_finite()
            || decision.danger < 0.0
        {
            return Err(
                "AI planner returned a non-finite or unbounded movement decision".to_owned(),
            );
        }
        if decision
            .target_id
            .is_some_and(|target_id| !perception.viruses.iter().any(|virus| virus.id == target_id))
        {
            return Err(
                "AI planner selected a target missing from the perception snapshot".to_owned(),
            );
        }
        if decision
            .rescue_target
            .is_some_and(|ship_id| !perception.ships.iter().any(|ship| ship.id == ship_id))
        {
            return Err(
                "AI planner selected a rescue target missing from the perception snapshot"
                    .to_owned(),
            );
        }
    }
    Ok(())
}

fn perf_bench() -> Result<(), String> {
    let mut world = SimWorld::new(0xBEEF_2026);
    for ship_index in 0..10 {
        let ship = ShipSpec {
            position: Vec2::new(42.0 + ship_index as f32 * 42.0, 780.0),
            pilot: ship_index == 0,
            hit_points: 10_000.0,
            lives: 10,
            ..ShipSpec::default()
        };
        world
            .spawn_ship(ship)
            .map_err(|error| format!("ship pool fill failed: {error:?}"))?;
    }
    for index in 0..512 {
        // Keep maximum-pool actors inside the playfield without stacking 512
        // default-size bodies into a handful of cells. This exercises the
        // bounded SoA/grid workload while avoiding a pathological overlap
        // pile-up that is not representative of a valid wave layout.
        let x = 8.0 + (index % 32) as f32 * 14.0;
        let y = 20.0 + (index / 32) as f32 * 21.0;
        world
            .spawn_virus(VirusSpec {
                hit_points: 1_000_000_000.0,
                radius: 6.0,
                ..VirusSpec::normal(VirusId::Normal, Vec2::new(x, y))
            })
            .map_err(|error| format!("virus pool fill failed: {error:?}"))?;
    }
    for index in 0..4_096 {
        let x = 4.0 + (index % 74) as f32 * 6.0;
        let ricochet = index < 1_000;
        let y = if ricochet {
            640.0 + (index as f32 / 74.0).floor() * 8.0
        } else {
            570.0 + (((index - 1_000) / 74) % 16) as f32 * 12.0
        };
        let projectile = ProjectileSpec {
            position: Vec2::new(x, y),
            velocity: if ricochet {
                Vec2::new(310.0, 235.0)
            } else {
                Vec2::ZERO
            },
            owner: (index % 10) as u8,
            damage: 1.0,
            radius: 1.5,
            // Only the 1,000 W1 ricochets use the unlimited-hit contact path.
            // The other persistent shots retain the normal one-target limit
            // used by production projectiles, while remaining outside the
            // live virus envelope for the duration of this throughput case.
            hit_limit: (!ricochet).then_some(1),
            wall_bounces: if ricochet { None } else { Some(0) },
            lifespan: None,
            ricochet_split_every: 0,
            weapon_id: ricochet.then_some(WeaponId::W01Ricochet as u8),
            ..ProjectileSpec::default()
        };
        world
            .spawn_projectile(projectile)
            .map_err(|error| format!("projectile pool fill failed: {error:?}"))?;
    }
    for index in 0..1_024 {
        let x = 4.0 + (index % 74) as f32 * 6.0;
        let y = 20.0 + (index / 64) as f32 * 30.0;
        world
            .spawn_enemy_orb(EnemyOrbSpec {
                position: Vec2::new(x, y),
                velocity: Vec2::ZERO,
                lifespan: None,
                ..EnemyOrbSpec::default()
            })
            .map_err(|error| format!("hostile-orb pool fill failed: {error:?}"))?;
    }

    const PERSONALITIES: [AIPersonality; 6] = [
        AIPersonality::VANGUARD,
        AIPersonality::GUNSHIP,
        AIPersonality::SNIPER,
        AIPersonality::FLANKER,
        AIPersonality::GUARDIAN,
        AIPersonality::TACTICIAN,
    ];
    let personalities = (0..9)
        .map(|slot| PERSONALITIES[slot % PERSONALITIES.len()])
        .collect::<Vec<_>>();
    let roles = (0..9)
        .map(|slot| match slot % 4 {
            0 => TacticalRole::Sniper,
            1 => TacticalRole::Breaker,
            2 => TacticalRole::AreaControl,
            _ => TacticalRole::Support,
        })
        .collect::<Vec<_>>();
    let coordinator = SquadCoordinator {
        roles,
        ..SquadCoordinator::default()
    };

    let mut warmup_result = None;
    let mut perception = BattlefieldPerception::default();
    let mut decisions = Vec::with_capacity(CAMPAIGN_SQUAD_SHIPS);
    // The native planner and this helper emit a one-shot timing profile on
    // tick 60. Keep that diagnostic, plus one ordinary tick after it, outside
    // the measured window so neither its timers nor stderr output skew a
    // benchmark sample.
    for _ in 0..62 {
        let input = ai_frame_input(
            &world,
            &coordinator,
            &personalities,
            &mut perception,
            &mut decisions,
        )?;
        warmup_result = Some(world.step(input));
    }
    validate_perf_population(warmup_result.expect("warm-up runs at least one tick"))?;

    #[cfg(feature = "bench-profile")]
    SimWorld::reset_bench_profile();

    // Each timed tick includes authoritative perception capture, nine
    // production-planner decisions, their translation into pilot inputs, and
    // the core simulation step under the full persistent entity load.
    // The 99th percentile from 1,000 samples is only ten observations away
    // from the maximum, so a small number of scheduler pauses can dominate
    // the tail estimate. A 10,000-tick sample gives the same nearest-rank P99
    // definition more than one hundred observations in the upper tail while
    // still timing every production planner decision and complete world tick.
    const MEASURED_TICKS: usize = 10_000;
    let mut samples = Vec::with_capacity(MEASURED_TICKS);
    let mut planner_samples = Vec::with_capacity(MEASURED_TICKS);
    let mut simulation_samples = Vec::with_capacity(MEASURED_TICKS);
    let mut planner_time = Duration::ZERO;
    let mut simulation_time = Duration::ZERO;
    for _ in 0..MEASURED_TICKS {
        let start = Instant::now();
        let planner_start = Instant::now();
        let input = ai_frame_input(
            &world,
            &coordinator,
            &personalities,
            &mut perception,
            &mut decisions,
        )?;
        let planner_elapsed = planner_start.elapsed();
        planner_time += planner_elapsed;
        let simulation_start = Instant::now();
        let result = world.step(input);
        let simulation_elapsed = simulation_start.elapsed();
        simulation_time += simulation_elapsed;
        planner_samples.push(planner_elapsed.as_secs_f64() * 1_000.0);
        simulation_samples.push(simulation_elapsed.as_secs_f64() * 1_000.0);
        samples.push(start.elapsed().as_secs_f64() * 1_000.0);
        validate_perf_population(result)?;
    }
    let mean_ms = samples.iter().sum::<f64>() / samples.len() as f64;
    let p99 = percentile(&samples, 99)
        .ok_or_else(|| "performance benchmark produced no per-tick timings".to_owned())?;
    let planner_ms = planner_time.as_secs_f64() * 1_000.0 / MEASURED_TICKS as f64;
    let simulation_ms = simulation_time.as_secs_f64() * 1_000.0 / MEASURED_TICKS as f64;
    let planner_p99 = percentile(&planner_samples, 99)
        .ok_or_else(|| "performance benchmark produced no planner timings".to_owned())?;
    let simulation_p99 = percentile(&simulation_samples, 99)
        .ok_or_else(|| "performance benchmark produced no simulation timings".to_owned())?;
    let ticks_at_or_over_p99_budget = samples
        .iter()
        .filter(|sample| **sample >= PERF_P99_BUDGET_MS)
        .count();
    println!(
        "512 viruses + 4,096 projectiles (1,000 persistent W1 ricochets) + 1,024 persistent hostile orbs + 10 ships (one pilot + nine production AI decisions per tick): samples={MEASURED_TICKS} mean={mean_ms:.4}ms/tick p99={p99:.4}ms/tick planner={planner_ms:.4}ms planner_p99={planner_p99:.4}ms simulation={simulation_ms:.4}ms simulation_p99={simulation_p99:.4}ms ticks_at_or_over_p99_budget={ticks_at_or_over_p99_budget} budget=mean<{PERF_MEAN_BUDGET_MS:.2}ms/tick,p99<{PERF_P99_BUDGET_MS:.2}ms/tick state={:016x}",
        world.state_hash()
    );
    #[cfg(feature = "bench-profile")]
    {
        let names = [
            "setup+movement",
            "orbs",
            "director+viruses",
            "weapons+shots",
            "ricochet+grid",
            "statuses",
            "projectile hits",
            "effects+result",
        ];
        let phases = SimWorld::bench_profile_ns();
        let summary = names
            .iter()
            .zip(phases)
            .map(|(name, nanos)| {
                format!(
                    "{name}={:.4}us",
                    nanos as f64 / MEASURED_TICKS as f64 / 1_000.0
                )
            })
            .collect::<Vec<_>>()
            .join(" ");
        println!("simulation phases mean/tick: {summary}");
        let projectile = SimWorld::bench_projectile_profile();
        println!(
            "projectile contact profile mean/tick: snapshot_collect={:.4}us heapify={:.4}us candidates={:.2} collectors={:.2} hit_limited_contact={:.4}us calls={:.2} preflight={:.4}us processing={:.4}us resolver={:.4}us",
            projectile[0] as f64 / MEASURED_TICKS as f64 / 1_000.0,
            projectile[1] as f64 / MEASURED_TICKS as f64 / 1_000.0,
            projectile[2] as f64 / MEASURED_TICKS as f64,
            projectile[3] as f64 / MEASURED_TICKS as f64,
            projectile[4] as f64 / MEASURED_TICKS as f64 / 1_000.0,
            projectile[5] as f64 / MEASURED_TICKS as f64,
            projectile[6] as f64 / MEASURED_TICKS as f64 / 1_000.0,
            projectile[7] as f64 / MEASURED_TICKS as f64 / 1_000.0,
            projectile[8] as f64 / MEASURED_TICKS as f64 / 1_000.0,
        );
    }
    if mean_ms >= PERF_MEAN_BUDGET_MS || p99 >= PERF_P99_BUDGET_MS {
        return Err(format!(
            "performance budget exceeded: mean={mean_ms:.4}ms (budget <{PERF_MEAN_BUDGET_MS:.2}ms/tick), p99={p99:.4}ms (budget <{PERF_P99_BUDGET_MS:.2}ms/tick)"
        ));
    }
    Ok(())
}

fn ai_frame_input(
    world: &SimWorld,
    coordinator: &SquadCoordinator,
    personalities: &[AIPersonality],
    perception: &mut BattlefieldPerception,
    decisions: &mut Vec<starsweep_ai::PilotDecision>,
) -> Result<FrameInput, String> {
    let profile = world.tick() == 60;
    let profile_start = profile.then(Instant::now);
    perception.capture_into(world);
    let capture_done = profile.then(Instant::now);
    coordinator.plan_into(perception, personalities, decisions);
    let plan_done = profile.then(Instant::now);
    let ai_ships = perception.ships.iter().filter(|ship| !ship.pilot);
    if decisions.len() != ai_ships.clone().count() {
        return Err(format!(
            "AI planner returned {} decisions for {} benchmark wingmen",
            decisions.len(),
            ai_ships.count()
        ));
    }

    let mut input = FrameInput::IDLE;
    for (ship, decision) in ai_ships.zip(decisions.iter().copied()) {
        let slot = usize::try_from(ship.id)
            .map_err(|_| "AI planner returned an invalid benchmark ship slot".to_owned())?;
        let pilot = input
            .pilots
            .get_mut(slot)
            .ok_or_else(|| "AI planner returned an out-of-range benchmark ship slot".to_owned())?;
        *pilot = PilotInput {
            movement: MoveIntent::Axis(decision.movement),
            fire: false,
            overdrive: false,
        };
    }
    if let (Some(start), Some(capture_done), Some(plan_done)) =
        (profile_start, capture_done, plan_done)
    {
        eprintln!(
            "AI frame profile capture={:.3}us plan={:.3}us translation={:.3}us ships={} viruses={} threats={}",
            (capture_done - start).as_secs_f64() * 1e6,
            (plan_done - capture_done).as_secs_f64() * 1e6,
            (Instant::now() - plan_done).as_secs_f64() * 1e6,
            perception.ships.len(),
            perception.viruses.len(),
            perception.threats.len(),
        );
    }
    Ok(input)
}

fn validate_perf_population(result: starsweep_core::TickResult) -> Result<(), String> {
    if result.living_ships != 10
        || result.living_viruses != 512
        || result.live_projectiles != 4_096
        || result.live_enemy_orbs != 1_024
    {
        return Err(format!(
            "performance workload population changed: ships={} viruses={} projectiles={} hostile_orbs={}",
            result.living_ships,
            result.living_viruses,
            result.live_projectiles,
            result.live_enemy_orbs
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        apply_campaign_ai_decisions, boss_encounter_loadout,
        boss_evolution_preserves_or_improves_outcome, breeder_boss_pack_limit,
        breeder_boss_pack_violations, campaign_level_summary, count_live_breeder_bosses,
        first_rate_regression, is_campaign_finale_level, level_is_cleared, marginal_team_objective,
        matrix_boss_for_level, matrix_encounter_level, median, record_breeder_boss_spawn,
        update_live_breeder_boss_high_water, weapon_contribution_spread, BossEncounterMeasurement,
        BossId, BreederBossPackKey, CampaignOutcome, ContributionSpread, RateRegression, VirusRole,
        WeaponContribution, CAMPAIGN_SAMPLES, CAMPAIGN_SQUAD_SHIPS, CAMPAIGN_WALL_LEVELS,
        MAX_WEAPON_CONTRIBUTION_RATIO, WEAPON_BOSS_MEASUREMENT_TICKS,
    };
    use starsweep_ai::{BattlefieldPerception, Formation, PilotDecision, ShipObservation};
    use starsweep_content::{virus_spec, WeaponId, BOSS_SPECS};
    use starsweep_core::{FrameInput, RunMode, ShipSpec, SimWorld, Vec2, VirusSpec};
    use std::collections::BTreeMap;

    #[test]
    fn campaign_balance_uses_default_meta_squad_capacity() {
        assert_eq!(
            CAMPAIGN_SQUAD_SHIPS,
            usize::from(starsweep_economy::MetaProgression::default().squad_limit())
        );
    }

    fn campaign_ship_observation(id: u32, pilot: bool) -> ShipObservation {
        ShipObservation {
            id,
            position: Vec2::new(100.0 + id as f32, 700.0),
            velocity: Vec2::ZERO,
            radius: 10.0,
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
            pilot,
            weapons: [None; 2],
        }
    }

    fn campaign_decision(movement: Vec2) -> PilotDecision {
        PilotDecision {
            movement,
            target_id: None,
            formation: Formation::Broadside,
            danger: 0.0,
            rescue_target: None,
        }
    }

    #[test]
    fn campaign_ai_decisions_map_to_each_non_pilot_ship_in_order() {
        let perception = BattlefieldPerception {
            ships: vec![
                campaign_ship_observation(0, true),
                campaign_ship_observation(4, false),
                campaign_ship_observation(7, false),
            ],
            ..BattlefieldPerception::default()
        };
        let decisions = [
            campaign_decision(Vec2::new(1.0, 0.0)),
            campaign_decision(Vec2::new(-1.0, 0.5)),
        ];
        let mut applied = Vec::new();

        apply_campaign_ai_decisions(&perception, &decisions, |slot, decision| {
            applied.push((slot, decision.movement));
            Ok(())
        })
        .unwrap();

        assert_eq!(
            applied,
            vec![(4, Vec2::new(1.0, 0.0)), (7, Vec2::new(-1.0, 0.5)),]
        );
    }

    #[test]
    fn campaign_ai_decisions_reject_mismatches_and_non_finite_movement() {
        let perception = BattlefieldPerception {
            ships: vec![
                campaign_ship_observation(0, true),
                campaign_ship_observation(3, false),
            ],
            ..BattlefieldPerception::default()
        };
        let mut applied = 0;
        let mismatch = apply_campaign_ai_decisions(&perception, &[], |_, _| {
            applied += 1;
            Ok(())
        });
        assert!(mismatch.unwrap_err().contains("0 decisions for 1 wingmen"));
        assert_eq!(applied, 0);

        let non_finite = [campaign_decision(Vec2::new(f32::NAN, 0.0))];
        assert!(
            apply_campaign_ai_decisions(&perception, &non_finite, |_, _| {
                applied += 1;
                Ok(())
            })
            .unwrap_err()
            .contains("non-finite movement")
        );
        assert_eq!(applied, 0);
    }

    #[test]
    fn campaign_ai_decisions_reject_duplicate_ship_slots() {
        let perception = BattlefieldPerception {
            ships: vec![
                campaign_ship_observation(0, true),
                campaign_ship_observation(3, false),
                campaign_ship_observation(3, false),
            ],
            ..BattlefieldPerception::default()
        };
        let decisions = [campaign_decision(Vec2::ZERO); 2];
        let mut applied = 0;

        let error = apply_campaign_ai_decisions(&perception, &decisions, |_, _| {
            applied += 1;
            Ok(())
        })
        .unwrap_err();

        assert!(error.contains("duplicate ship slot 3"));
        assert_eq!(applied, 0);
    }

    fn contributions(damages: [f64; WeaponId::ALL.len()]) -> Vec<WeaponContribution> {
        WeaponId::ALL
            .iter()
            .copied()
            .zip(damages)
            .map(|(weapon, marginal_objective)| WeaponContribution {
                weapon,
                marginal_objective,
                shared_objective: marginal_objective,
                team_damage: marginal_objective,
                allied_damage_prevented: 0.0,
                control_ticks: 0,
                final_hash: u64::from(weapon as u8),
            })
            .collect()
    }

    #[test]
    fn a_level_clears_only_after_live_and_planned_work_is_empty() {
        let mut world =
            SimWorld::with_run_mode(0xC1EA_0001, RunMode::Campaign { level: 1 }).unwrap();
        world.spawn_ship(ShipSpec::default()).unwrap();
        world.step(FrameInput::default());
        let mut state = world.director_state().unwrap();
        state.remaining_planned_enemies = 0;
        state.remaining_wave_budget = 0;
        state.spawn_queue_len = 0;
        state.deferred_queue_len = 0;
        state.in_flight_len = 0;
        state.effective_boss_count = 0;

        assert!(!level_is_cleared(1, state));
        assert!(level_is_cleared(0, state));

        state.in_flight_len = 1;
        assert!(!level_is_cleared(0, state));
        state.in_flight_len = 0;
        state.effective_boss_count = 1;
        assert!(!level_is_cleared(0, state));
    }

    #[test]
    fn median_handles_empty_odd_and_even_samples() {
        assert_eq!(median(Vec::new()), None);
        assert_eq!(median(vec![9.0, 1.0, 5.0]), Some(5.0));
        assert_eq!(median(vec![4.0, 1.0, 3.0, 2.0]), Some(2.5));
    }

    fn campaign_outcome(
        clear_tick: Option<usize>,
        player_defeated: bool,
        squad_defeated: bool,
    ) -> CampaignOutcome {
        CampaignOutcome {
            state_hash: 0,
            ship_health: 1.0,
            simulated_ticks: clear_tick.unwrap_or_default(),
            director_state: None,
            clear_tick,
            eliminations: 0,
            shots_fired: 0,
            remaining_viruses: 0,
            max_effective_boss_count: 0,
            breeder_boss_packs: BTreeMap::new(),
            unassigned_finale_breeder_spawns: 0,
            max_live_breeder_bosses: 0,
            boss_encountered: false,
            player_defeated,
            squad_defeated,
        }
    }

    #[test]
    fn campaign_level_summary_reports_clear_win_survival_and_time_rates() {
        let samples = [
            (7, 1, campaign_outcome(Some(60), false, false)),
            (7, 2, campaign_outcome(Some(180), true, false)),
            (7, 3, campaign_outcome(None, false, false)),
            (8, 1, campaign_outcome(Some(600), false, false)),
        ];

        let summary = campaign_level_summary(samples.iter(), 7).unwrap();
        assert_eq!(summary.samples, 3);
        assert_eq!(summary.clears, 2);
        assert!((summary.clear_rate - 2.0 / 3.0).abs() < f64::EPSILON);
        assert_eq!(summary.pilot_alive_wins, 1);
        assert!((summary.pilot_alive_win_rate - 1.0 / 3.0).abs() < f64::EPSILON);
        assert_eq!(summary.pilot_survivors, 2);
        assert!((summary.pilot_survival_rate - 2.0 / 3.0).abs() < f64::EPSILON);
        assert_eq!(summary.clear_time_p50_seconds, Some(2.0));
        assert_eq!(campaign_level_summary(samples.iter(), 9), None);
    }

    #[test]
    fn rate_progression_rejects_a_seed_regression_hidden_by_a_rising_mean() {
        let effectiveness_by_rate = [vec![10.0, 10.0], vec![9.0, 13.0]];
        let mean_at_rate_one = effectiveness_by_rate[0].iter().sum::<f64>() / 2.0;
        let mean_at_rate_two = effectiveness_by_rate[1].iter().sum::<f64>() / 2.0;

        assert!(mean_at_rate_two > mean_at_rate_one);
        assert_eq!(
            first_rate_regression(&effectiveness_by_rate),
            Some(RateRegression {
                seed_index: 0,
                previous_rate: 1,
                current_rate: 2,
                previous_effectiveness: 10.0,
                current_effectiveness: 9.0,
            })
        );

        let monotone_effectiveness_by_rate = [vec![10.0, 10.0], vec![11.0, 12.0], vec![12.0, 13.0]];
        assert_eq!(first_rate_regression(&monotone_effectiveness_by_rate), None);
    }

    #[test]
    fn breeder_boss_pack_limits_separate_ordinary_packs_and_finale_acts() {
        assert_eq!(breeder_boss_pack_limit(199), 1);
        assert_eq!(breeder_boss_pack_limit(200), 2);
        assert_eq!(breeder_boss_pack_limit(299), 2);
        for level in [300, 400, 500] {
            assert!(is_campaign_finale_level(level));
            assert_eq!(breeder_boss_pack_limit(level), 1);
        }

        let mut packs = BTreeMap::new();
        assert!(record_breeder_boss_spawn(&mut packs, 199, 10, None));
        assert!(record_breeder_boss_spawn(&mut packs, 199, 11, None));
        assert!(record_breeder_boss_spawn(&mut packs, 200, 20, None));
        assert!(record_breeder_boss_spawn(&mut packs, 200, 20, None));
        assert!(record_breeder_boss_spawn(&mut packs, 200, 21, None));
        assert!(record_breeder_boss_spawn(&mut packs, 200, 21, None));
        assert!(record_breeder_boss_spawn(&mut packs, 200, 21, None));
        assert!(record_breeder_boss_spawn(&mut packs, 300, 30, Some(0)));
        assert!(record_breeder_boss_spawn(&mut packs, 300, 30, Some(0)));
        assert!(record_breeder_boss_spawn(&mut packs, 300, 31, Some(1)));
        assert!(!record_breeder_boss_spawn(&mut packs, 300, 32, None));

        assert_eq!(
            breeder_boss_pack_violations(&packs),
            vec![
                (
                    BreederBossPackKey::Ordinary {
                        level: 200,
                        formation_group: 21
                    },
                    3,
                    2
                ),
                (BreederBossPackKey::Finale { level: 300, act: 0 }, 2, 1),
            ]
        );
    }

    #[test]
    fn breeder_boss_high_water_rescans_only_when_requested() {
        let boss = BOSS_SPECS
            .iter()
            .find(|boss| virus_spec(boss.virus).is_some_and(|spec| spec.role == VirusRole::Breeder))
            .expect("authored breeder Boss fixture");
        let mut world = SimWorld::new(0xB055_BEEE);
        world
            .spawn_scripted_boss(
                boss.id,
                VirusSpec::normal(boss.virus, Vec2::new(225.0, 120.0)),
            )
            .expect("breeder Boss spawn");
        let mut high_water = 0;

        update_live_breeder_boss_high_water(&world, false, &mut high_water);
        assert_eq!(high_water, 0);

        update_live_breeder_boss_high_water(&world, true, &mut high_water);
        assert_eq!(high_water, 1);
        assert_eq!(count_live_breeder_bosses(&world), 1);
    }

    #[test]
    fn weapon_evolution_comparison_rewards_faster_kills_instead_of_capped_totals() {
        let base = BossEncounterMeasurement {
            health_damage: 1_000.0,
            shield_damage: 200.0,
            damage_per_second: 120.0,
            stagger_damage: 100.0,
            stagger_breaks: 1,
            part_damage: 0.0,
            parts_broken: 0,
            health_cleared_ratio: 1.0,
            elapsed_ticks: 650,
            kill_ticks: Some(650),
            final_hash: 1,
        };
        let evolved = BossEncounterMeasurement {
            stagger_damage: 30.0,
            elapsed_ticks: 400,
            kill_ticks: Some(400),
            final_hash: 2,
            ..base
        };

        assert_eq!(base.target_damage(), evolved.target_damage());
        assert!(evolved.stagger_damage < base.stagger_damage);
        assert!(boss_evolution_preserves_or_improves_outcome(base, evolved));
        assert!(!boss_evolution_preserves_or_improves_outcome(evolved, base));
    }

    #[test]
    fn weapon_evolution_comparison_rejects_slower_or_less_effective_boss_trials() {
        let base = BossEncounterMeasurement {
            health_damage: 1_000.0,
            shield_damage: 0.0,
            damage_per_second: 100.0,
            stagger_damage: 100.0,
            stagger_breaks: 1,
            part_damage: 0.0,
            parts_broken: 0,
            health_cleared_ratio: 0.8,
            elapsed_ticks: 600,
            kill_ticks: None,
            final_hash: 1,
        };
        let slower = BossEncounterMeasurement {
            health_damage: 900.0,
            elapsed_ticks: 900,
            final_hash: 2,
            ..base
        };

        assert!(!boss_evolution_preserves_or_improves_outcome(base, slower));
    }

    #[test]
    fn boss_matrix_uses_the_authored_debut_boss() {
        let (boss, measurement) =
            boss_encounter_loadout(WeaponId::W01Ricochet, None, [false; 2], 0xB055_0005, 1)
                .unwrap();

        assert_eq!(boss, BossId::Apex01);
        assert!(measurement.elapsed_ticks > 0);
    }

    #[test]
    fn boss_matrix_specialized_weapons_damage_the_selected_authored_boss() {
        for weapon in [
            WeaponId::W04HomingMissile,
            WeaponId::W12Bubble,
            WeaponId::W17Blade,
            WeaponId::W18Nuke,
        ] {
            let (boss, measurement) = boss_encounter_loadout(
                weapon,
                None,
                [false; 2],
                0xB055_0100 ^ u32::from(weapon as u8),
                WEAPON_BOSS_MEASUREMENT_TICKS,
            )
            .unwrap_or_else(|error| {
                panic!("{} boss test fixture failed: {error}", weapon.as_str())
            });
            assert_eq!(
                boss,
                matrix_boss_for_level(matrix_encounter_level(weapon, None)).unwrap()
            );
            assert!(
                measurement.performed_work(),
                "{} produced no measured damage against {}",
                weapon.as_str(),
                boss.as_str()
            );
        }
    }

    #[test]
    fn late_game_wall_time_anchors_are_in_the_campaign_sample_and_assertion_sets() {
        for level in [250, 295, 300] {
            assert!(CAMPAIGN_SAMPLES.contains(&level));
            assert!(CAMPAIGN_WALL_LEVELS.contains(&level));
        }
    }

    #[test]
    fn shared_objective_combines_observed_damage_and_damage_prevented() {
        assert_eq!(marginal_team_objective(200.0, 80.0, 275.0, 55.0), Ok(100.0));
        assert_eq!(marginal_team_objective(200.0, 80.0, 200.0, 55.0), Ok(25.0));
        assert!(marginal_team_objective(200.0, 80.0, 200.0, f64::NAN).is_err());
    }

    #[test]
    fn contribution_spread_uses_minimum_and_maximum_across_all_eighteen_weapons() {
        let mut damages = [100.0; WeaponId::ALL.len()];
        damages[usize::from(WeaponId::W07BoostLine as u8)] = 125.0;
        damages[usize::from(WeaponId::W18Nuke as u8)] = 135.0;

        let spread = weapon_contribution_spread(&contributions(damages)).unwrap();

        assert_eq!(
            spread,
            ContributionSpread {
                minimum_weapon: WeaponId::W01Ricochet,
                minimum: 100.0,
                maximum_weapon: WeaponId::W18Nuke,
                maximum: 135.0,
            }
        );
        assert!(spread.ratio() <= MAX_WEAPON_CONTRIBUTION_RATIO);
    }

    #[test]
    fn contribution_spread_rejects_missing_duplicate_and_out_of_band_weapons() {
        let complete = contributions([100.0; WeaponId::ALL.len()]);
        assert!(weapon_contribution_spread(&complete[..complete.len() - 1]).is_err());

        let mut duplicate = complete.clone();
        duplicate[1].weapon = duplicate[0].weapon;
        assert!(weapon_contribution_spread(&duplicate).is_err());

        let mut weak = [100.0; WeaponId::ALL.len()];
        weak[0] = 10.0;
        weak[17] = 14.0;
        let spread = weapon_contribution_spread(&contributions(weak)).unwrap();
        assert!(spread.ratio() > MAX_WEAPON_CONTRIBUTION_RATIO);
    }
}
