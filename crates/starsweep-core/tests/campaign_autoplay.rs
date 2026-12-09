use starsweep_core::{FrameInput, MoveIntent, RunMode, ShipSpec, SimWorld, Vec2};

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

fn active_enemy_count(world: &SimWorld) -> usize {
    let mut count = 0;
    world.for_each_virus(|_| count += 1);
    count
}
