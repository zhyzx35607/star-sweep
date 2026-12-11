use starsweep_core::{
    DirectorState, EnemyRank, FrameInput, ProjectileSpec, RunMode, ShipSpec, SimWorld,
};
use starsweep_director::{DirectorEvent, SpawnKind};

const LEVEL_ONE_SEED: u32 = 0xCA4A_0001;
const CAMPAIGN_WAVE_COUNT: usize = 6;
const MAX_SIMULATION_TICKS: usize = 8_000;

fn clear_live_enemies(world: &mut SimWorld) {
    let mut targets = Vec::new();
    world.for_each_virus(|virus| targets.push((virus.position, virus.velocity)));

    // Use ordinary public projectile collision and damage paths to model a
    // player clearing each encounter, without reaching into SimWorld internals.
    for (position, velocity) in targets {
        world
            .spawn_projectile(ProjectileSpec {
                position,
                velocity,
                radius: 32.0,
                owner: 0,
                damage: 1.0e90,
                hit_limit: Some(1),
                armor_piercing: true,
                lifespan: Some(3),
                ..ProjectileSpec::default()
            })
            .expect("campaign clear shot fits in the projectile pool");
    }
}

fn active_enemy_count(world: &SimWorld) -> usize {
    let mut count = 0;
    world.for_each_virus(|_| count += 1);
    count
}

fn active_non_boss_enemy_count(world: &SimWorld) -> usize {
    let mut count = 0;
    world.for_each_virus(|virus| {
        if virus.rank != EnemyRank::Boss {
            count += 1;
        }
    });
    count
}

fn active_boss_count(world: &SimWorld) -> usize {
    let mut count = 0;
    world.for_each_virus(|virus| {
        if virus.rank == EnemyRank::Boss {
            count += 1;
        }
    });
    count
}

fn clear_live_non_boss_enemies(world: &mut SimWorld) {
    let mut targets = Vec::new();
    world.for_each_virus(|virus| {
        if virus.rank != EnemyRank::Boss {
            targets.push((virus.position, virus.velocity));
        }
    });

    for (position, velocity) in targets {
        world
            .spawn_projectile(ProjectileSpec {
                position,
                velocity,
                radius: 32.0,
                owner: 0,
                damage: 1.0e90,
                hit_limit: Some(1),
                armor_piercing: true,
                lifespan: Some(3),
                ..ProjectileSpec::default()
            })
            .expect("campaign clear shot fits in the projectile pool");
    }
}

fn has_active_or_planned_enemies(world: &SimWorld, state: DirectorState) -> bool {
    active_enemy_count(world) > 0
        || state.remaining_planned_enemies > 0
        || state.spawn_queue_len > 0
        || state.deferred_queue_len > 0
        || state.in_flight_len > 0
}

#[test]
fn level_one_campaign_keeps_spawning_through_all_six_waves_after_each_clear() {
    let mut world = SimWorld::with_run_mode(LEVEL_ONE_SEED, RunMode::Campaign { level: 1 })
        .expect("level one is a valid campaign run");
    world
        .spawn_ship(ShipSpec::default())
        .expect("campaign player ship fits in the ship pool");
    let mut observed_waves = [false; CAMPAIGN_WAVE_COUNT];
    let mut last_wave = 0;
    let mut wave_entry_score = world.score();
    let mut previous_score = world.score();
    let mut observed_enemies_by_wave = [false; CAMPAIGN_WAVE_COUNT];

    for _ in 0..MAX_SIMULATION_TICKS {
        world.step(FrameInput::IDLE);
        let state = world
            .director_state()
            .expect("campaign world retains its director");
        let wave = usize::from(state.current_budget_wave);
        let score = world.score();

        assert!(wave >= last_wave, "campaign wave moved backwards");
        assert!(score >= previous_score, "campaign score moved backwards");
        if wave > last_wave {
            assert_eq!(
                wave,
                last_wave + 1,
                "campaign skipped a wave boundary from {} to {}",
                last_wave + 1,
                wave + 1
            );
            if last_wave > 0 {
                assert!(
                    score > wave_entry_score,
                    "campaign score did not advance while clearing wave {}",
                    last_wave
                );
            }
            wave_entry_score = score;
        }
        last_wave = wave;
        previous_score = score;
        if wave < CAMPAIGN_WAVE_COUNT && active_enemy_count(&world) > 0 {
            observed_enemies_by_wave[wave] = true;
        }

        if wave < CAMPAIGN_WAVE_COUNT {
            if !observed_waves[wave] {
                assert!(
                    has_active_or_planned_enemies(&world, state),
                    "campaign entered wave {} with no active or planned enemies at tick {}",
                    wave + 1,
                    state.tick
                );
            }
            observed_waves[wave] = true;
        }

        clear_live_enemies(&mut world);
        if observed_waves.iter().all(|observed| *observed)
            && observed_enemies_by_wave.iter().all(|observed| *observed)
        {
            break;
        }
    }

    assert_eq!(
        observed_waves, [true; CAMPAIGN_WAVE_COUNT],
        "level-one campaign did not progress through all six authored waves"
    );
    assert!(
        observed_enemies_by_wave.iter().all(|observed| *observed),
        "one or more campaign waves had no materialized enemies: {observed_enemies_by_wave:?}"
    );
    assert!(
        world.eliminations() > 0 && world.score() > 0,
        "campaign clear shots did not award player eliminations and score"
    );
}

#[test]
fn boss_level_campaign_keeps_spawning_across_waves_and_materializes_its_boss() {
    const LEVEL_FIVE_SEED: u32 = 0xCA4A_0005;

    let mut world = SimWorld::with_run_mode(LEVEL_FIVE_SEED, RunMode::Campaign { level: 5 })
        .expect("level five is a valid campaign run");
    world
        .spawn_ship(ShipSpec::default())
        .expect("campaign player ship fits in the ship pool");

    let mut observed_waves = [false; CAMPAIGN_WAVE_COUNT];
    let mut observed_regular_enemies_by_wave = [false; CAMPAIGN_WAVE_COUNT];
    let mut last_wave = 0;
    let mut boss_spawn_requested = false;
    let mut boss_materialized = false;

    for _ in 0..MAX_SIMULATION_TICKS {
        world.step(FrameInput::IDLE);
        let state = world
            .director_state()
            .expect("campaign world retains its director");
        let wave = usize::from(state.current_budget_wave);

        assert!(wave >= last_wave, "campaign wave moved backwards");
        last_wave = wave;
        if wave < CAMPAIGN_WAVE_COUNT {
            if !observed_waves[wave] {
                assert!(
                    has_active_or_planned_enemies(&world, state),
                    "level-five campaign entered wave {} with no active or planned enemies at tick {}",
                    wave + 1,
                    state.tick
                );
            }
            observed_waves[wave] = true;
            observed_regular_enemies_by_wave[wave] |= active_non_boss_enemy_count(&world) > 0;
        }

        boss_spawn_requested |= world.director_events().is_some_and(|events| {
            events.iter().any(|event| {
                matches!(
                    event,
                    DirectorEvent::Spawn { request, .. } if request.kind == SpawnKind::Boss
                )
            })
        });
        boss_materialized |= active_boss_count(&world) > 0;

        clear_live_non_boss_enemies(&mut world);
        if observed_waves.iter().all(|observed| *observed)
            && observed_regular_enemies_by_wave
                .iter()
                .all(|observed| *observed)
            && boss_spawn_requested
            && boss_materialized
        {
            break;
        }
    }

    assert_eq!(
        observed_waves, [true; CAMPAIGN_WAVE_COUNT],
        "level-five campaign stalled before all six authored waves"
    );
    assert_eq!(
        observed_regular_enemies_by_wave, [true; CAMPAIGN_WAVE_COUNT],
        "one or more level-five campaign waves did not materialize regular enemies"
    );
    assert!(
        boss_spawn_requested,
        "level-five campaign never dispatched its Boss"
    );
    assert!(
        boss_materialized,
        "level-five campaign never materialized its Boss"
    );
}
