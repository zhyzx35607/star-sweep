use starsweep_core::{DirectorState, FrameInput, ProjectileSpec, RunMode, ShipSpec, SimWorld};

const LEVEL_ONE_SEED: u32 = 0xCA4A_0001;
const FIRST_THREE_WAVES: usize = 3;
const MAX_SIMULATION_TICKS: usize = 4_200;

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

fn has_active_or_planned_enemies(world: &SimWorld, state: DirectorState) -> bool {
    active_enemy_count(world) > 0
        || state.remaining_planned_enemies > 0
        || state.spawn_queue_len > 0
        || state.deferred_queue_len > 0
        || state.in_flight_len > 0
}

#[test]
fn level_one_campaign_progresses_through_waves_one_to_three_with_enemy_work_remaining() {
    let mut world = SimWorld::with_run_mode(LEVEL_ONE_SEED, RunMode::Campaign { level: 1 })
        .expect("level one is a valid campaign run");
    world
        .spawn_ship(ShipSpec::default())
        .expect("campaign player ship fits in the ship pool");
    let mut observed_waves = [false; FIRST_THREE_WAVES];
    let mut last_wave = 0;
    let mut observed_enemies_by_wave = [false; FIRST_THREE_WAVES];

    for _ in 0..MAX_SIMULATION_TICKS {
        world.step(FrameInput::IDLE);
        let state = world
            .director_state()
            .expect("campaign world retains its director");
        let wave = usize::from(state.current_budget_wave);

        assert!(wave >= last_wave, "campaign wave moved backwards");
        last_wave = wave;
        if wave < FIRST_THREE_WAVES && active_enemy_count(&world) > 0 {
            observed_enemies_by_wave[wave] = true;
        }

        if wave < FIRST_THREE_WAVES {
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
        observed_waves, [true; FIRST_THREE_WAVES],
        "level-one campaign did not progress through waves 1, 2, and 3"
    );
    assert!(
        observed_enemies_by_wave.iter().all(|observed| *observed),
        "one or more of the first three waves had no materialized enemies: {observed_enemies_by_wave:?}"
    );
    assert!(
        world.eliminations() > 0 && world.score() > 0,
        "campaign clear shots did not award player eliminations and score"
    );
}
