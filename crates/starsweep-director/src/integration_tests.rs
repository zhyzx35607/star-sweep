use crate::campaign::{budget_for_level, FINALE_LEVELS};
use crate::director::{
    boss_act_roster, build_pure_boss_phases, DirectorEvent, DirectorFrame, SpawnDirector,
    SpawnKind, TickEvents, GLOBAL_BOSS_CAP,
};
use crate::formation_runtime::{FormationEntry, FORMATION_LOCK_TICKS};
use crate::formations::FORMATION_COUNT;
use starsweep_content::{BossId, FormationId, BOSS_SPECS};

fn idle_frame(alive_bosses: u8) -> DirectorFrame {
    DirectorFrame {
        alive_bosses,
        leading_wave_ehp_permille: 1_000,
        ..DirectorFrame::default()
    }
}

fn spawns(events: &TickEvents) -> impl Iterator<Item = (u32, crate::SpawnRequest)> + '_ {
    events.iter().filter_map(|event| match event {
        DirectorEvent::Spawn { ticket, request } => Some((ticket, request)),
        _ => None,
    })
}

#[test]
fn finale_campaign_rosters_match_the_runtime_director_act_assignments() {
    for level in FINALE_LEVELS {
        let budget = budget_for_level(level).unwrap();
        let planned: Vec<_> = budget
            .waves
            .iter()
            .filter(|wave| wave.boss_count > 0)
            .map(|wave| {
                let mut ids: Vec<_> = wave.bosses.iter().flatten().copied().collect();
                ids.sort_unstable();
                ids
            })
            .collect();
        assert_eq!(planned.len(), 4, "L{level}");
        assert!(planned.iter().all(|roster| roster.len() == 5));

        for act in 0..4 {
            let mut runtime: Vec<_> = boss_act_roster(level as u16, act).unwrap().into();
            runtime.sort_unstable();
            assert_eq!(runtime, planned[usize::from(act)], "L{level} act {act}");
        }
    }
}

#[test]
fn twenty_boss_endgame_runs_four_acts_without_exceeding_live_queue_or_inflight_cap() {
    for level in FINALE_LEVELS {
        let mut director = SpawnDirector::new(level as u16);
        let mut alive = 0_u8;
        let mut max_effective = 0_u16;
        let mut max_alive = 0_u8;
        let mut spawned = Vec::with_capacity(BOSS_SPECS.len());
        let mut acts = Vec::with_capacity(4);
        let mut spawned_this_act = 0_u8;
        let phases = build_pure_boss_phases(5);
        assert_eq!(phases.bosses_in_phase(0), Some(GLOBAL_BOSS_CAP));
        assert_eq!(phases.bosses_in_phase(1), Some(1));

        for _ in 0..8_000 {
            // Model the active entities owned by the simulation. Killing current actors
            // frees capacity; the director never counts the remaining act roster early.
            if alive >= GLOBAL_BOSS_CAP || spawned_this_act == 5 {
                alive = 0;
            }
            let events = director.advance(idle_frame(alive));
            max_effective = max_effective.max(events.state().effective_boss_count);
            for event in events.iter() {
                if let DirectorEvent::BossActStarted { act, .. } = event {
                    acts.push(act);
                    spawned_this_act = 0;
                }
            }
            for (ticket, request) in spawns(&events) {
                if request.kind != SpawnKind::Boss {
                    continue;
                }
                spawned.push(request.boss.unwrap());
                director.report_spawn_result(ticket, true).unwrap();
                alive = alive.saturating_add(1);
                spawned_this_act = spawned_this_act.saturating_add(1);
                max_alive = max_alive.max(alive);
                assert!(director.effective_boss_count() <= u16::from(GLOBAL_BOSS_CAP));
            }
            assert!(events.state().effective_boss_count <= u16::from(GLOBAL_BOSS_CAP));
            if spawned.len() == 20 && acts.len() == 4 {
                break;
            }
        }

        assert_eq!(spawned.len(), 20, "L{level}");
        assert_eq!(acts, [0, 1, 2, 3], "L{level}");
        assert_eq!(max_alive, GLOBAL_BOSS_CAP);
        assert!(max_effective <= u16::from(GLOBAL_BOSS_CAP));
        let mut actual = spawned;
        actual.sort_unstable();
        let mut expected: Vec<BossId> = BOSS_SPECS.iter().map(|boss| boss.id).collect();
        expected.sort_unstable();
        assert_eq!(actual, expected, "L{level}");
    }
}

#[test]
fn all_campaign_and_endless_levels_have_exact_integer_budget_conservation() {
    for level in 1..=500 {
        let budget = budget_for_level(level).unwrap();
        assert_eq!(
            budget.summed_wave_budget(),
            budget.total_enemy_budget,
            "L{level}"
        );
        assert_eq!(
            budget.summed_species_budget(),
            budget.total_enemy_budget,
            "L{level}"
        );
        for wave in budget.waves {
            if wave.boss_count == 0 {
                continue;
            }
            let breeder_limit = if level >= 200 { 2 } else { 1 };
            assert!(wave.breeder_boss_count <= breeder_limit, "L{level}");
            if !FINALE_LEVELS.contains(&level) {
                assert!(wave.boss_count <= 4, "L{level}");
            }
        }
    }
}

#[test]
fn runtime_regular_spawn_reports_consume_the_authored_l1_species_budget_exactly() {
    let plan = budget_for_level(1).unwrap();
    let mut expected = [0_u32; starsweep_content::VIRUS_SPECS.len()];
    for wave in plan.waves {
        for (index, count) in wave.species_counts.into_iter().enumerate() {
            expected[index] += count;
        }
    }
    let mut actual = [0_u32; starsweep_content::VIRUS_SPECS.len()];
    let mut observed_budget_waves = [false; crate::director::CAMPAIGN_WAVE_COUNT];
    let mut last_budget_wave = 0_u8;
    let mut director = SpawnDirector::with_seed(1, 0xfeed);
    for _ in 0..10_000 {
        // The default frame has no living enemies, so each successful spawn is
        // removed before the next tick. This models a player clearing every batch.
        let events = director.advance(DirectorFrame::default());
        for (ticket, request) in spawns(&events) {
            if request.kind == SpawnKind::Regular {
                let index = starsweep_content::VIRUS_SPECS
                    .iter()
                    .position(|spec| spec.id == request.virus)
                    .unwrap();
                actual[index] += 1;
            }
            director.report_spawn_result(ticket, true).unwrap();
        }
        let snapshot = director.snapshot();
        let wave = usize::from(snapshot.current_budget_wave);
        assert!(wave < observed_budget_waves.len());
        assert!(snapshot.current_budget_wave >= last_budget_wave);
        observed_budget_waves[wave] = true;
        last_budget_wave = snapshot.current_budget_wave;
        if snapshot.remaining_planned_enemies == 0
            && snapshot.spawn_queue_len == 0
            && snapshot.deferred_queue_len == 0
            && snapshot.in_flight_len == 0
        {
            break;
        }
    }
    assert_eq!(actual, expected);
    assert_eq!(director.remaining_planned_enemies(), 0);
    assert_eq!(
        observed_budget_waves,
        [true; crate::director::CAMPAIGN_WAVE_COUNT]
    );
}

#[test]
fn level_one_campaign_never_stalls_after_each_wave_is_cleared() {
    const WAVE_COUNT: usize = crate::director::CAMPAIGN_WAVE_COUNT;

    let budget = budget_for_level(1).unwrap();
    let mut director = SpawnDirector::with_seed(1, 0xCA4A_0001);
    let mut observed_waves = [false; WAVE_COUNT];
    let mut spawned_per_wave = [0_u32; WAVE_COUNT];
    let mut previous_wave = 0_u8;

    for _ in 0..10_000 {
        // The empty frame models an arcade pilot clearing each spawned group
        // before the next simulation tick. Spawn reservations and planned
        // enemies still have to carry the director into the next wave.
        let events = director.advance(DirectorFrame::default());
        let state = events.state();
        let wave_index = usize::from(state.current_budget_wave);

        assert!(wave_index < WAVE_COUNT, "director reported an invalid wave");
        assert!(
            state.current_budget_wave >= previous_wave,
            "campaign wave moved backwards"
        );
        previous_wave = state.current_budget_wave;
        observed_waves[wave_index] = true;

        let mut spawns_this_tick = 0_u32;
        for (ticket, request) in spawns(&events) {
            if request.kind == SpawnKind::Regular {
                spawns_this_tick += 1;
                spawned_per_wave[wave_index] += 1;
            }
            director.report_spawn_result(ticket, true).unwrap();
        }

        let has_pending_work = state.remaining_wave_budget > 0
            || state.spawn_queue_len > 0
            || state.deferred_queue_len > 0
            || state.in_flight_len > 0;
        if wave_index + 1 < WAVE_COUNT {
            assert!(
                has_pending_work || spawns_this_tick > 0,
                "campaign wave {} had no active or scheduled work on tick {}",
                wave_index + 1,
                state.tick
            );
        }

        let all_authored_enemies_spawned = budget
            .waves
            .iter()
            .enumerate()
            .all(|(index, wave)| spawned_per_wave[index] == wave.total_species_budget());
        let settled = director.remaining_planned_enemies() == 0
            && director.spawn_queue_len() == 0
            && director.deferred_queue_len() == 0
            && director.in_flight_len() == 0;
        if observed_waves.iter().all(|observed| *observed)
            && all_authored_enemies_spawned
            && settled
        {
            break;
        }
    }

    assert_eq!(observed_waves, [true; WAVE_COUNT]);
    assert!(
        spawned_per_wave.iter().all(|count| *count > 0),
        "every campaign wave must materialize a regular enemy: {spawned_per_wave:?}"
    );
    for (wave_index, wave) in budget.waves.iter().enumerate() {
        assert_eq!(
            spawned_per_wave[wave_index],
            wave.total_species_budget(),
            "campaign wave {} did not spawn its authored enemy budget",
            wave_index + 1
        );
    }
}

#[test]
fn every_formation_remains_rigid_for_the_shared_entry_lock_window() {
    assert_eq!(FormationId::ALL.len(), FORMATION_COUNT);
    for id in FormationId::ALL.iter().copied() {
        let mut entry = FormationEntry::new(id);
        for _ in 0..FORMATION_LOCK_TICKS {
            let frame = entry.advance();
            assert!(frame.locked);
            assert!(frame.positions.iter().all(Option::is_some));
        }
        let released = entry.advance();
        assert!(!released.locked);
        assert!(released.positions.iter().all(Option::is_none));
    }
}
