use starsweep_content::BossId;
use starsweep_math::{Vec2, ARENA_W};

use crate::patterns::{AttackShape, PatternEmitter};
use crate::script::{boss_script, validate_all_scripts, PatternKind, ALL_BOSS_SCRIPTS};

fn phases(script: &crate::BossEncounterScript) -> [crate::BossPhaseScript; 3] {
    [script.phase_one, script.phase_two, script.phase_three]
}

#[test]
fn the_twenty_boss_catalog_contains_exactly_sixty_valid_phase_records() {
    validate_all_scripts().unwrap();
    assert_eq!(ALL_BOSS_SCRIPTS.len(), 20);
    assert_eq!(BossId::ALL.len(), 20);
    assert_eq!(ALL_BOSS_SCRIPTS.len() * 3, 60);

    for (index, boss) in BossId::ALL.iter().copied().enumerate() {
        let script = boss_script(boss).expect("every catalog Boss has a script");
        assert_eq!(script.boss, ALL_BOSS_SCRIPTS[index].boss);
        assert!(script.phase(0).is_some());
        assert!(script.phase(1).is_some());
        assert!(script.phase(2).is_some());
        assert!(script.phase(3).is_none());
    }
}

#[test]
fn all_fourteen_attack_primitives_are_used_and_every_phase_changes_its_primary_move() {
    let mut covered = [false; 14];
    for script in ALL_BOSS_SCRIPTS {
        let stages = phases(&script);
        assert_ne!(
            stages[0].primary.kind, stages[1].primary.kind,
            "{:?}",
            script.boss
        );
        assert_ne!(
            stages[1].primary.kind, stages[2].primary.kind,
            "{:?}",
            script.boss
        );
        assert_ne!(
            stages[0].primary.kind, stages[2].primary.kind,
            "{:?}",
            script.boss
        );
        for stage in stages {
            covered[stage.primary.kind as usize] = true;
            if let Some(secondary) = stage.secondary {
                covered[secondary.kind as usize] = true;
                assert_ne!(stage.primary.kind, secondary.kind, "{:?}", script.boss);
            }
        }
    }
    assert!(
        covered.into_iter().all(|seen| seen),
        "all PatternKind variants must appear in authored data"
    );
    assert_eq!(PatternKind::SafeCorridor as usize, 13);
}

#[test]
fn each_of_the_sixty_primary_patterns_emits_deterministic_finite_geometry_with_a_safe_lane() {
    for script in ALL_BOSS_SCRIPTS {
        for (phase_index, phase) in phases(&script).into_iter().enumerate() {
            let origin = Vec2::new(ARENA_W * 0.5, 200.0 + phase_index as f32 * 32.0);
            let target = Vec2::new(ARENA_W * 0.5 + 48.0, 680.0);
            let seed = (script.boss as u32).wrapping_mul(0x9e37_79b9) ^ phase_index as u32;
            let first = PatternEmitter::emit(phase.primary, origin, target, seed).unwrap();
            let second = PatternEmitter::emit(phase.primary, origin, target, seed).unwrap();
            assert_eq!(first, second, "{:?} phase {phase_index}", script.boss);
            assert!(usize::from(first.len) >= 1);
            assert!(usize::from(first.len) <= first.instances.len());
            assert!(first.lane.half_width * 2.0 >= 2.8 * 8.0);
            assert!(first.lane.center_x - first.lane.half_width >= 0.0);
            assert!(first.lane.center_x + first.lane.half_width <= ARENA_W);

            for attack in &first.instances[..usize::from(first.len)] {
                assert_eq!(attack.lane, first.lane);
                assert!(attack.position.is_finite());
                assert!(attack.velocity.is_finite());
                assert!(attack.extent.is_finite());
                assert!(attack.radius.is_finite() && attack.radius >= 0.0);
                assert!(attack.damage.is_finite() && attack.damage >= 0.0);
                assert!(attack.telegraph_ticks > 0);
                assert!(attack.active_ticks > 0);
                assert!(attack.velocity.length() <= 2_000.01);
            }
        }
    }
}

#[test]
fn all_secondary_patterns_also_emit_finite_geometry_and_preserve_the_authored_corridor() {
    for script in ALL_BOSS_SCRIPTS {
        for phase in phases(&script) {
            let Some(spec) = phase.secondary else {
                continue;
            };
            let emission = PatternEmitter::emit(
                spec,
                Vec2::new(ARENA_W * 0.5, 250.0),
                Vec2::new(ARENA_W * 0.43, 700.0),
                script.boss as u32 ^ u32::from(spec.projectile_count),
            )
            .unwrap();
            assert!(emission.lane.half_width * 2.0 >= 2.8 * 8.0);
            assert!(emission.instances[..usize::from(emission.len)]
                .iter()
                .all(|attack| attack.position.is_finite()
                    && attack.velocity.is_finite()
                    && attack.extent.is_finite()));
        }
    }
}

#[test]
fn each_composite_boss_phase_keeps_one_ship_width_clear_after_lane_merging() {
    for script in ALL_BOSS_SCRIPTS {
        for phase in phases(&script) {
            let Some(secondary) = phase.secondary else {
                continue;
            };
            let left = f32::from(phase.primary.safe_lane_center_permille)
                - f32::from(phase.primary.safe_lane_width_permille) * 0.5;
            let right = f32::from(phase.primary.safe_lane_center_permille)
                + f32::from(phase.primary.safe_lane_width_permille) * 0.5;
            let secondary_left = f32::from(secondary.safe_lane_center_permille)
                - f32::from(secondary.safe_lane_width_permille) * 0.5;
            let secondary_right = f32::from(secondary.safe_lane_center_permille)
                + f32::from(secondary.safe_lane_width_permille) * 0.5;
            let overlap_permille = right.min(secondary_right) - left.max(secondary_left);
            assert!(
                overlap_permille * ARENA_W / 1_000.0 >= 2.8 * 8.0,
                "{:?} has no shared composite dodge corridor",
                script.boss
            );
        }
    }
}

#[test]
fn each_pattern_kind_uses_its_matching_attack_geometry() {
    let mut shapes = [false; 6];
    for script in ALL_BOSS_SCRIPTS {
        for phase in phases(&script) {
            for spec in [Some(phase.primary), phase.secondary].into_iter().flatten() {
                let emission = PatternEmitter::emit(
                    spec,
                    Vec2::new(ARENA_W * 0.5, 220.0),
                    Vec2::new(ARENA_W * 0.5, 720.0),
                    script.boss as u32,
                )
                .unwrap();
                for instance in &emission.instances[..usize::from(emission.len)] {
                    shapes[instance.shape as usize] = true;
                    match instance.shape {
                        AttackShape::Projectile => assert!(instance.velocity.length() > 0.0),
                        AttackShape::Laser => assert!(instance.extent.is_finite()),
                        AttackShape::HazardCircle => assert!(instance.radius > 0.0),
                        AttackShape::HazardArc => assert!(instance.extent.length() > 0.0),
                        AttackShape::BlackHolePull => assert!(instance.extent.x >= 0.0),
                        AttackShape::SafeCorridor => assert_eq!(instance.damage, 0.0),
                    }
                }
            }
        }
    }
    assert!(
        shapes.into_iter().all(|seen| seen),
        "each attack geometry has authored coverage"
    );
}

#[test]
fn all_breakable_part_ids_are_unique_and_part_effects_are_valid() {
    for script in ALL_BOSS_SCRIPTS {
        assert!((1..=4).contains(&script.part_count), "{:?}", script.boss);
        let active = &script.parts[..usize::from(script.part_count)];
        for (index, part) in active.iter().enumerate() {
            assert!(part.is_valid(), "{:?} part {}", script.boss, part.id);
            assert!(!active[..index]
                .iter()
                .any(|previous| previous.id == part.id));
            assert!(!active[..index]
                .iter()
                .any(|previous| previous.mount == part.mount));
            let offset = part.mount.offset(54.0);
            assert!(offset.is_finite());
            assert!((offset.length() - 54.0).abs() < 0.001);
        }
        assert!(script.intro_ticks >= 72);
        assert!(script.finisher_ticks >= 39);
    }
}

#[test]
fn the_health_gate_never_skips_phase_two_or_three() {
    for health in 0..=1_000 {
        assert_eq!(
            crate::script::next_phase(0, health),
            (health <= 650).then_some(1)
        );
        assert_eq!(
            crate::script::next_phase(1, health),
            (health <= 300).then_some(2)
        );
        assert_eq!(crate::script::next_phase(2, health), None);
    }
}
