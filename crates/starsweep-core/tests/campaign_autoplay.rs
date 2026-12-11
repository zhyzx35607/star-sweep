use starsweep_core::{DirectorEvent, FrameInput, MoveIntent, RunMode, ShipSpec, SimWorld, Vec2};
use starsweep_director::SpawnKind;

const LEVEL_ONE_SEED: u32 = 0xCA4A_0001;
const MAX_SIMULATION_TICKS: usize = 4_200;

#[test]
fn default_autofire_and_simple_targeting_progress_campaign_waves() {
    let mut world = SimWorld::with_run_mode(LEVEL_ONE_SEED, RunMode::Campaign { level: 1 })
        .expect("level one is a valid campaign run");
    let ship_id = world
        .spawn_ship(ShipSpec::default())
        .expect("campaign player ship fits in the ship pool");
    let mut observed_waves = [false; 3];
    let mut observed_enemies_by_wave = [false; 3];
    let mut highest_wave = 0;

    for _ in 0..MAX_SIMULATION_TICKS {
        let ship = world.ship(ship_id).expect("autoplay ship remains present");
        let mut target_x = None;
        let mut target_distance = f32::INFINITY;
        world.for_each_virus(|virus| {
            if virus.position.y < ship.position.y {
                let distance = (virus.position - ship.position).length_squared();
                if distance < target_distance {
                    target_distance = distance;
                    target_x = Some(virus.position.x);
                }
            }
        });

        let horizontal_intent = target_x.map_or(Vec2::ZERO, |x| {
            let delta = x - ship.position.x;
            if delta.abs() < 9.0 {
                Vec2::ZERO
            } else {
                Vec2::new(delta.signum(), 0.0)
            }
        });
        let mut input = FrameInput::default();
        input.pilots[0].movement = MoveIntent::Axis(horizontal_intent);
        world.step(input);

        let state = world
            .director_state()
            .expect("campaign world retains its director");
        let wave = usize::from(state.current_budget_wave);
        assert!(wave >= highest_wave, "campaign wave moved backwards");
        highest_wave = wave;
        if wave < observed_waves.len() {
            observed_waves[wave] = true;
            observed_enemies_by_wave[wave] |= active_enemy_count(&world) > 0;
        }
    }

    assert_eq!(observed_waves, [true; 3]);
    assert_eq!(
        observed_enemies_by_wave, [true; 3],
        "each of the first three campaign waves must materialize enemies"
    );
    assert!(
        highest_wave >= 2,
        "campaign did not advance beyond wave one"
    );
    assert!(world.eliminations() > 0);
    assert!(world.score() > 0);
}

#[test]
fn long_autoplay_soak_keeps_spawning_and_progressing_past_late_campaign_ticks() {
    const SOAK_TICKS: usize = 7_800;
    const LATE_CAMPAIGN_TICK: usize = 7_774;

    let mut world = SimWorld::with_run_mode(LEVEL_ONE_SEED, RunMode::Campaign { level: 1 })
        .expect("level one is a valid campaign run");
    let ship_id = world
        .spawn_ship(ShipSpec::default())
        .expect("campaign player ship fits in the ship pool");
    let mut last_regular_spawn_tick = 0;
    let mut highest_wave = 0;
    let mut late_tick_state = None;
    let mut late_tick_active_enemies = 0;

    for _ in 0..SOAK_TICKS {
        let ship = world.ship(ship_id).expect("autoplay ship remains present");
        let mut target_x = None;
        let mut target_distance = f32::INFINITY;
        world.for_each_virus(|virus| {
            if virus.position.y < ship.position.y {
                let distance = (virus.position - ship.position).length_squared();
                if distance < target_distance {
                    target_distance = distance;
                    target_x = Some(virus.position.x);
                }
            }
        });

        let horizontal_intent = target_x.map_or(Vec2::ZERO, |x| {
            let delta = x - ship.position.x;
            if delta.abs() < 9.0 {
                Vec2::ZERO
            } else {
                Vec2::new(delta.signum(), 0.0)
            }
        });
        let mut input = FrameInput::default();
        input.pilots[0].movement = MoveIntent::Axis(horizontal_intent);
        world.step(input);

        let state = world
            .director_state()
            .expect("campaign world retains its director");
        highest_wave = highest_wave.max(usize::from(state.current_budget_wave));
        if world.director_events().is_some_and(|events| {
            events.iter().any(|event| {
                matches!(
                    event,
                    DirectorEvent::Spawn { request, .. } if request.kind == SpawnKind::Regular
                )
            })
        }) {
            last_regular_spawn_tick = state.tick as usize;
        }

        if state.tick as usize == LATE_CAMPAIGN_TICK {
            late_tick_state = Some(state);
            late_tick_active_enemies = active_enemy_count(&world);
        }
    }

    let late_tick_state = late_tick_state.expect("soak reaches the late campaign checkpoint");
    assert!(
        late_tick_state.current_budget_wave >= 4,
        "campaign had not progressed to at least its fifth budget wave by tick {LATE_CAMPAIGN_TICK}: {late_tick_state:?}"
    );
    assert!(
        late_tick_active_enemies > 0
            || late_tick_state.remaining_planned_enemies > 0
            || late_tick_state.spawn_queue_len > 0
            || late_tick_state.deferred_queue_len > 0
            || late_tick_state.in_flight_len > 0,
        "campaign had no live or planned enemies at tick {LATE_CAMPAIGN_TICK}: {late_tick_state:?}"
    );
    assert!(
        last_regular_spawn_tick > 4_000,
        "regular spawns stopped too early; last spawn was at tick {last_regular_spawn_tick}"
    );
    assert!(
        highest_wave > 0,
        "campaign director never advanced its wave index"
    );
    assert!(
        world.eliminations() > 0 && world.score() > 0,
        "autoplay did not clear any enemies during the soak"
    );
}

fn active_enemy_count(world: &SimWorld) -> usize {
    let mut count = 0;
    world.for_each_virus(|_| count += 1);
    count
}
