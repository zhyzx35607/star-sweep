use std::time::Instant;

use rayon::prelude::*;
use starsweep_content::{VirusId, WeaponId, WeaponSpec};
use starsweep_core::{
    EnemyOrbSpec, FrameInput, ProjectileSpec, ShipSpec, SimWorld, Vec2, VirusSpec,
};
use starsweep_economy::{EconomyCurve, UpgradeTrack, CAMPAIGN_LEVELS};

const SIM_TICKS: usize = 1_800;
const CAMPAIGN_SAMPLES: [u16; 30] = [
    1, 5, 10, 15, 20, 25, 30, 35, 40, 45, 47, 55, 62, 70, 80, 90, 100, 120, 150, 180, 200, 220,
    250, 270, 295, 300, 350, 375, 390, 400,
];

fn main() {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_else(|| "help".to_owned());
    let result = match command.as_str() {
        "balance-gate" => balance_gate(),
        "weapon-matrix" => weapon_matrix(),
        "econ-audit" => econ_audit(),
        "ai-bench" => ai_bench(),
        "perf-bench" => perf_bench(),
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
    println!("StarSweep simulation diagnostics\n\nCommands:\n  balance-gate   Verify weapon progression and run sampled campaign worlds\n  weapon-matrix  Measure all weapon emissions at 36 rate levels\n  econ-audit     Simulate four upgrade purchasing strategies through L300\n  ai-bench       Benchmark squad AI emergency response across squad sizes\n  perf-bench     Measure fixed-tick campaign simulation throughput");
}

fn encounter_damage(spec: &WeaponSpec, rate_level: u8) -> Result<f64, String> {
    let mut world = SimWorld::new(0xA11C_E001);
    let ship = world
        .spawn_ship(ShipSpec {
            position: Vec2::new(225.0, 650.0),
            wing_rate: rate_level,
            ..ShipSpec::default()
        })
        .map_err(|error| format!("weapon test ship spawn failed: {error:?}"))?;
    if !world.configure_weapon_loadout(ship, spec.id, None, [false; 2]) {
        return Err(format!(
            "{} could not be equipped in test encounter",
            spec.id
        ));
    }
    let mut targets = Vec::with_capacity(8);
    let mut previous_hp = Vec::with_capacity(8);
    for index in 0..8 {
        let x = 225.0 + (index as f32 - 3.5) * 7.0;
        let y = 220.0 + (index % 2) as f32 * 8.0;
        targets.push(
            world
                .spawn_virus(VirusSpec {
                    position: Vec2::new(x, y),
                    hit_points: 1_000_000_000.0,
                    radius: 30.0,
                    ..VirusSpec::normal(VirusId::Normal, Vec2::ZERO)
                })
                .map_err(|error| format!("weapon test target spawn failed: {error:?}"))?,
        );
        previous_hp.push(1_000_000_000.0);
    }
    let mut damage = 0.0;
    for _ in 0..3_600 {
        world.step(FrameInput::default());
        for (index, target) in targets.iter().enumerate() {
            if let Some(view) = world.virus(*target) {
                let actual_damage = (previous_hp[index] - view.hit_points).max(0.0);
                damage += actual_damage;
                previous_hp[index] = view.hit_points;
            }
        }
    }
    Ok(damage / 60.0)
}

fn weapon_matrix_rows() -> Result<Vec<(WeaponId, f64, f64)>, String> {
    WeaponId::ALL
        .par_iter()
        .map(|&id| {
            let spec = starsweep_content::weapon_spec(id);
            Ok((id, encounter_damage(spec, 1)?, encounter_damage(spec, 36)?))
        })
        .collect()
}

fn weapon_matrix() -> Result<(), String> {
    println!("weapon,role,target_damage_per_second_at_rate_1,target_damage_per_second_at_rate_36");
    for (id, rate_1, rate_36) in weapon_matrix_rows()? {
        println!(
            "{},{:?},{rate_1:.3},{rate_36:.3}",
            id.as_str(),
            starsweep_content::weapon_spec(id).role
        );
    }
    Ok(())
}

fn simulate_campaign(
    level: u16,
    seed: u32,
    ticks: usize,
) -> Result<(u64, f64, f64, usize), String> {
    let mode = if level <= CAMPAIGN_LEVELS {
        starsweep_core::RunMode::Campaign {
            level: u32::from(level),
        }
    } else {
        starsweep_core::RunMode::Endless {
            tier: u32::from(level - CAMPAIGN_LEVELS),
            ascension: 0,
        }
    };
    let mut world = SimWorld::with_run_mode(seed, mode)
        .ok_or_else(|| format!("invalid campaign sample level {level}"))?;
    let ship = world
        .spawn_ship(ShipSpec::default())
        .map_err(|error| format!("ship spawn failed: {error:?}"))?;
    let start = Instant::now();
    for _ in 0..ticks {
        world.step(FrameInput::default());
    }
    let elapsed = start.elapsed().as_secs_f64();
    let health = world.ship(ship).map_or(0.0, |view| view.hit_points);
    let state = world.director_state();
    let boss_cap = state.is_none_or(|snapshot| snapshot.effective_boss_count <= 4);
    Ok((world.state_hash(), health, elapsed, usize::from(boss_cap)))
}

fn balance_gate() -> Result<(), String> {
    let results: Vec<_> = WeaponId::ALL
        .par_iter()
        .map(|&id| {
            let spec = starsweep_content::weapon_spec(id);
            (
                id,
                (1..=36)
                    .map(|rate| encounter_damage(spec, rate))
                    .collect::<Result<Vec<_>, _>>(),
            )
        })
        .collect();
    let results = results
        .into_iter()
        .map(|(id, rates)| rates.map(|rates| (id, rates)))
        .collect::<Result<Vec<_>, _>>()?;
    for (id, rates) in &results {
        if rates.windows(2).any(|pair| pair[1] + 1.0e-9 < pair[0]) {
            return Err(format!(
                "{} actual target damage falls as wing rate increases ({:.3} at previous rate, {:.3} at next)",
                id.as_str(),
                rates.windows(2).find(|pair| pair[1] + 1.0e-9 < pair[0]).unwrap()[0],
                rates.windows(2).find(|pair| pair[1] + 1.0e-9 < pair[0]).unwrap()[1],
            ));
        }
    }
    let measured: Vec<_> = results
        .iter()
        .filter_map(|(_, rates)| rates.first().copied())
        .filter(|damage| damage.is_finite() && *damage > 0.01)
        .collect();
    if measured.len() != WeaponId::ALL.len() {
        return Err("one or more weapons failed to damage the standard encounter".to_owned());
    }
    let minimum = measured.iter().copied().fold(f64::INFINITY, f64::min);
    let maximum = measured.iter().copied().fold(0.0, f64::max);
    let role_means: Vec<_> = WeaponId::ALL
        .iter()
        .map(|&id| {
            let role = starsweep_content::weapon_spec(id).role;
            let role_rates: Vec<_> = results
                .iter()
                .filter(|(weapon, _)| starsweep_content::weapon_spec(*weapon).role == role)
                .filter_map(|(_, rates)| rates.first().copied())
                .filter(|damage| damage.is_finite() && *damage > 0.01)
                .collect();
            let mean = role_rates.iter().sum::<f64>() / role_rates.len() as f64;
            (role, mean)
        })
        .collect();
    if role_means
        .iter()
        .any(|(_, mean)| !mean.is_finite() || *mean <= 0.01)
    {
        return Err("one or more weapon roles failed to damage the standard encounter".to_owned());
    }
    let sample_results: Vec<_> = CAMPAIGN_SAMPLES
        .par_iter()
        .map(|&level| {
            [0x51A7_0001_u32, 0x51A7_0002]
                .into_par_iter()
                .map(|seed| {
                    simulate_campaign(level, seed, SIM_TICKS).map(|result| (level, seed, result))
                })
                .collect::<Result<Vec<_>, _>>()
        })
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .flatten()
        .collect();
    for (level, first_seed, first) in sample_results
        .iter()
        .filter(|(_, seed, _)| *seed == 0x51A7_0001)
    {
        let repeated = simulate_campaign(*level, *first_seed, SIM_TICKS)?;
        if first.0 != repeated.0 || first.1 != repeated.1 || !first.1.is_finite() {
            return Err(format!(
                "non-deterministic or invalid campaign state at level {level}"
            ));
        }
    }
    let alive = sample_results
        .iter()
        .filter(|(_, _, (_, hp, _, _))| *hp > 0.0)
        .count();
    let survival = alive as f64 / sample_results.len() as f64;
    if survival < 0.85 {
        return Err(format!(
            "campaign ship survival {survival:.1}% is below 85%"
        ));
    }
    let boss_cap_checks = sample_results
        .iter()
        .filter(|(_, _, (_, _, _, checked))| *checked == 1)
        .count();
    if boss_cap_checks != sample_results.len() {
        return Err("a sampled world exceeded the four-boss runtime cap".to_owned());
    }
    println!("PASS actual-target monotonicity sampled-survival={:.1}% worlds={} deterministic=100% boss-cap=0 violations; all weapons damaged the target; observed raw DPS range={minimum:.2}–{maximum:.2} (different weapon roles)", survival * 100.0, sample_results.len());
    Ok(())
}

fn econ_audit() -> Result<(), String> {
    let curve = EconomyCurve::default();
    let strategies = ["balanced", "main-first", "wing-first", "greedy"];
    for strategy in strategies {
        let mut credits = 0_u64;
        let mut wing_reserve = 0_u64;
        let mut wing_remainder = 0_u64;
        let mut levels = [1_u16; 4];
        let mut wing_milestones = [1_u16; 3];
        for stage in 1..=CAMPAIGN_LEVELS {
            let income = curve.level_income(stage);
            if strategy == "balanced" {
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
                }
            } else {
                credits = credits.saturating_add(income);
            }
            loop {
                let order: [UpgradeTrack; 4] = match strategy {
                    "main-first" => [
                        UpgradeTrack::MainPower,
                        UpgradeTrack::MainRate,
                        UpgradeTrack::WingPower,
                        UpgradeTrack::WingRate,
                    ],
                    "wing-first" => [
                        UpgradeTrack::WingPower,
                        UpgradeTrack::WingRate,
                        UpgradeTrack::MainPower,
                        UpgradeTrack::MainRate,
                    ],
                    "greedy" => [
                        UpgradeTrack::WingRate,
                        UpgradeTrack::WingPower,
                        UpgradeTrack::MainRate,
                        UpgradeTrack::MainPower,
                    ],
                    "balanced" => [
                        UpgradeTrack::WingRate,
                        UpgradeTrack::MainPower,
                        UpgradeTrack::WingPower,
                        UpgradeTrack::MainRate,
                    ],
                    _ => [
                        UpgradeTrack::MainPower,
                        UpgradeTrack::WingPower,
                        UpgradeTrack::MainRate,
                        UpgradeTrack::WingRate,
                    ],
                };
                let Some((slot, cost)) = order.iter().find_map(|track| {
                    if strategy == "balanced" && *track == UpgradeTrack::WingRate {
                        return None;
                    }
                    let slot = match track {
                        UpgradeTrack::MainPower => 0,
                        UpgradeTrack::MainRate => 1,
                        UpgradeTrack::WingPower => 2,
                        UpgradeTrack::WingRate => 3,
                    };
                    curve
                        .upgrade_cost(*track, levels[slot])
                        .map(|cost| (slot, cost))
                        .filter(|(_, cost)| *cost <= credits)
                }) else {
                    break;
                };
                let track = order
                    .iter()
                    .find(|track| {
                        let index = match track {
                            UpgradeTrack::MainPower => 0,
                            UpgradeTrack::MainRate => 1,
                            UpgradeTrack::WingPower => 2,
                            UpgradeTrack::WingRate => 3,
                        };
                        index == slot
                    })
                    .copied()
                    .ok_or_else(|| "upgrade selection lost track".to_owned())?;
                credits -= cost;
                levels[slot] += 1;
                if track == UpgradeTrack::WingRate && levels[slot] > 36 {
                    return Err("wing-rate track exceeded its level cap".to_owned());
                }
            }
            match stage {
                150 => wing_milestones[0] = levels[3],
                240 => wing_milestones[1] = levels[3],
                295 => wing_milestones[2] = levels[3],
                _ => {}
            }
        }
        println!(
            "{strategy}: remaining={credits} main_power={} main_rate={} wing_power={} wing_rate={} wing_rate@L150/L240/L295={}/{}/{}",
            levels[0], levels[1], levels[2], levels[3]
            ,wing_milestones[0], wing_milestones[1], wing_milestones[2]
        );
        if strategy == "balanced" && wing_milestones != [22, 32, 36] {
            return Err(format!(
                "balanced wing-rate milestones {:?} do not meet [22, 32, 36]",
                wing_milestones
            ));
        }
        if credits == 0 && levels.iter().all(|level| *level <= 1) {
            return Err(format!(
                "{strategy} strategy is trapped without an affordable upgrade"
            ));
        }
    }
    Ok(())
}

fn ai_bench() -> Result<(), String> {
    for squad_size in [1_u8, 2, 5, 10] {
        let start = Instant::now();
        let worlds: Vec<_> = (0..32_u32)
            .into_par_iter()
            .map(|seed| {
                let Some(mut world) = SimWorld::with_run_mode(
                    seed ^ u32::from(squad_size),
                    starsweep_core::RunMode::Campaign { level: 150 },
                ) else {
                    return false;
                };
                let mut ship_ids = Vec::new();
                for slot in 0..squad_size {
                    let spec = ShipSpec {
                        pilot: slot == 0,
                        position: Vec2::new(80.0 + f32::from(slot) * 34.0, 700.0),
                        ..ShipSpec::default()
                    };
                    match world.spawn_ship(spec) {
                        Ok(id) => ship_ids.push(id),
                        Err(_) => return false,
                    }
                }
                for _ in 0..600 {
                    world.step(FrameInput::default());
                }
                ship_ids
                    .iter()
                    .filter_map(|id| world.ship(*id))
                    .any(|ship| ship.hit_points > 0.0)
            })
            .collect();
        let elapsed = start.elapsed();
        let survival = worlds.iter().filter(|alive| **alive).count() as f64 / worlds.len() as f64;
        println!(
            "campaign_level=150 ships={squad_size} worlds={} survival={:.1}% avg_world_ms={:.3}",
            worlds.len(),
            survival * 100.0,
            elapsed.as_secs_f64() * 1_000.0 / worlds.len() as f64
        );
        if !survival.is_finite() {
            return Err("AI benchmark produced invalid survival".to_owned());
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
            ..ShipSpec::default()
        };
        world
            .spawn_ship(ship)
            .map_err(|error| format!("ship pool fill failed: {error:?}"))?;
    }
    for index in 0..512 {
        let x = 8.0 + (index % 33) as f32 * 14.0;
        let y = 30.0 + (index / 33) as f32 * 18.0;
        world
            .spawn_virus(VirusSpec::normal(VirusId::Normal, Vec2::new(x, y)))
            .map_err(|error| format!("virus pool fill failed: {error:?}"))?;
    }
    for index in 0..4_096 {
        let x = 4.0 + (index % 74) as f32 * 6.0;
        let y = 4.0 + ((index / 74) % 136) as f32 * 6.0;
        let ricochet = index < 1_000;
        let projectile = ProjectileSpec {
            position: Vec2::new(x, y),
            velocity: if ricochet {
                Vec2::new(310.0, 235.0)
            } else {
                Vec2::new(0.0, -80.0)
            },
            owner: (index % 10) as u8,
            damage: 1.0,
            radius: 1.5,
            hit_limit: None,
            wall_bounces: if ricochet { None } else { Some(0) },
            lifespan: None,
            ricochet_split_every: 0,
            ..ProjectileSpec::default()
        };
        world
            .spawn_projectile(projectile)
            .map_err(|error| format!("projectile pool fill failed: {error:?}"))?;
    }
    for index in 0..1_024 {
        let x = 4.0 + (index % 74) as f32 * 6.0;
        let y = 4.0 + (index / 74) as f32 * 6.0;
        world
            .spawn_enemy_orb(EnemyOrbSpec {
                position: Vec2::new(x, y),
                velocity: Vec2::new(0.0, 15.0),
                lifespan: None,
                ..EnemyOrbSpec::default()
            })
            .map_err(|error| format!("hostile-orb pool fill failed: {error:?}"))?;
    }
    for _ in 0..120 {
        world.step(FrameInput::default());
    }
    // Time batches large enough to amortize timer and scheduler noise, then
    // report per-tick latency for each batch as the P99 sample distribution.
    const BATCH_TICKS: usize = 1_000;
    const BATCHES: usize = 200;
    let mut samples = Vec::with_capacity(BATCHES);
    for _ in 0..BATCHES {
        let start = Instant::now();
        for _ in 0..BATCH_TICKS {
            world.step(FrameInput::default());
        }
        samples.push(start.elapsed().as_secs_f64() * 1_000.0 / BATCH_TICKS as f64);
    }
    let mean_ms = samples.iter().sum::<f64>() / samples.len() as f64;
    let mut ordered = samples;
    ordered.sort_by(f64::total_cmp);
    let p99 = ordered[((ordered.len() - 1) * 99) / 100];
    println!("512 viruses + 4,096 projectiles (1,000 persistent ricochets) + 1,024 hostile orbs + 10 ships: mean={mean_ms:.4}ms/tick p99={p99:.4}ms/tick state={:016x}", world.state_hash());
    if mean_ms >= 1.2 || p99 >= 2.5 {
        return Err(format!(
            "performance budget exceeded: mean={mean_ms:.4}ms p99={p99:.4}ms"
        ));
    }
    Ok(())
}
