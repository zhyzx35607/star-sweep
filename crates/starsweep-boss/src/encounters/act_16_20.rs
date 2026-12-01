use crate::script::*;
use starsweep_combat::Element;
use starsweep_content::{BossId, FormationId};

const INTRO_TICKS: u16 = 72;
const FINISHER_TICKS: u16 = 39;

#[allow(clippy::too_many_arguments)]
const fn pattern(
    kind: PatternKind,
    telegraph: u16,
    active: u16,
    cooldown: u16,
    count: u8,
    speed: f32,
    damage: f32,
    radius: f32,
    safe_lane_center_permille: u16,
    safe_lane_width_permille: u16,
) -> PatternSpec {
    PatternSpec::new(
        kind,
        telegraph,
        active,
        cooldown,
        count,
        speed,
        damage,
        radius,
        safe_lane_center_permille,
        safe_lane_width_permille,
    )
}

const fn phase(
    primary: PatternSpec,
    secondary: Option<PatternSpec>,
    ability: BossAbility,
    damage_permille: u16,
    speed_permille: u16,
) -> BossPhaseScript {
    BossPhaseScript::new(primary, secondary, ability, damage_permille, speed_permille)
}

const fn part(
    id: u8,
    hit_points: f32,
    weakness: Option<Element>,
    effect: PartEffect,
) -> BreakablePartSpec {
    BreakablePartSpec::new(id, hit_points, weakness, effect)
}

const fn encounter(
    boss: BossId,
    phase_one: BossPhaseScript,
    phase_two: BossPhaseScript,
    phase_three: BossPhaseScript,
    parts: [BreakablePartSpec; 4],
    part_count: u8,
    intro_formation: FormationId,
) -> BossEncounterScript {
    BossEncounterScript {
        boss,
        phase_one,
        phase_two,
        phase_three,
        parts,
        part_count,
        intro_formation,
        intro_ticks: INTRO_TICKS,
        finisher_ticks: FINISHER_TICKS,
    }
}

pub const SCRIPTS: [BossEncounterScript; 5] = [
    encounter(
        BossId::Wraith16,
        phase(
            pattern(
                PatternKind::AimedFan,
                60,
                72,
                210,
                6,
                280.0,
                5.5,
                12.0,
                420,
                240,
            ),
            Some(pattern(
                PatternKind::RefractingWall,
                72,
                60,
                240,
                3,
                210.0,
                4.0,
                10.0,
                620,
                220,
            )),
            BossAbility::PhaseShift { ticks: 72 },
            850,
            1000,
        ),
        phase(
            pattern(
                PatternKind::CrossGrid,
                60,
                90,
                240,
                2,
                200.0,
                6.0,
                10.0,
                500,
                320,
            ),
            Some(pattern(
                PatternKind::HomingOrbs,
                48,
                120,
                210,
                3,
                220.0,
                5.0,
                13.0,
                400,
                220,
            )),
            BossAbility::PhaseShift { ticks: 54 },
            1000,
            1100,
        ),
        phase(
            pattern(
                PatternKind::DelayedMinefield,
                72,
                150,
                240,
                3,
                0.0,
                7.0,
                18.0,
                500,
                380,
            ),
            Some(pattern(
                PatternKind::TwinSpiral,
                48,
                180,
                210,
                2,
                240.0,
                5.0,
                11.0,
                620,
                220,
            )),
            BossAbility::PhaseShift { ticks: 18 },
            1250,
            1200,
        ),
        [
            part(
                0,
                900.0,
                Some(Element::Volt),
                PartEffect::DisablePattern { index: 1 },
            ),
            part(
                1,
                900.0,
                Some(Element::Volt),
                PartEffect::DisablePattern { index: 1 },
            ),
            part(
                2,
                900.0,
                Some(Element::Volt),
                PartEffect::DisablePattern { index: 1 },
            ),
            part(
                3,
                900.0,
                Some(Element::Volt),
                PartEffect::DisablePattern { index: 1 },
            ),
        ],
        1,
        FormationId::BossRiftArrival,
    ),
    encounter(
        BossId::Maw17,
        phase(
            pattern(
                PatternKind::HomingOrbs,
                36,
                72,
                210,
                2,
                170.0,
                3.5,
                12.0,
                420,
                260,
            ),
            Some(pattern(
                PatternKind::AimedFan,
                36,
                54,
                180,
                5,
                190.0,
                5.0,
                10.0,
                580,
                220,
            )),
            BossAbility::Summon {
                count: 2,
                rank: BossSummonRank::Normal,
            },
            900,
            900,
        ),
        phase(
            pattern(
                PatternKind::BlackHolePull,
                36,
                90,
                240,
                1,
                0.0,
                7.0,
                132.0,
                500,
                600,
            ),
            Some(pattern(
                PatternKind::WaveCurtain,
                60,
                96,
                210,
                4,
                160.0,
                5.5,
                15.0,
                340,
                240,
            )),
            BossAbility::Devour {
                radius: 132.0,
                max_growth: 24.0,
            },
            1080,
            980,
        ),
        phase(
            pattern(
                PatternKind::AimedFan,
                30,
                90,
                180,
                7,
                210.0,
                7.0,
                11.0,
                550,
                200,
            ),
            Some(pattern(
                PatternKind::BlackHolePull,
                48,
                120,
                240,
                2,
                0.0,
                8.0,
                132.0,
                500,
                600,
            )),
            BossAbility::Devour {
                radius: 132.0,
                max_growth: 32.0,
            },
            1250,
            1100,
        ),
        [
            part(
                0,
                1100.0,
                Some(Element::Radiant),
                PartEffect::ReduceHazardRadius { permille: 500 },
            ),
            part(
                1,
                1100.0,
                Some(Element::Radiant),
                PartEffect::ReduceHazardRadius { permille: 500 },
            ),
            part(
                2,
                1100.0,
                Some(Element::Radiant),
                PartEffect::ReduceHazardRadius { permille: 500 },
            ),
            part(
                3,
                1100.0,
                Some(Element::Radiant),
                PartEffect::ReduceHazardRadius { permille: 500 },
            ),
        ],
        1,
        FormationId::BossMeteorCover,
    ),
    encounter(
        BossId::Seraph18,
        phase(
            pattern(
                PatternKind::RingScatter,
                54,
                54,
                240,
                2,
                140.0,
                1.5,
                96.0,
                400,
                340,
            ),
            Some(pattern(
                PatternKind::SafeCorridor,
                48,
                72,
                210,
                3,
                160.0,
                2.0,
                10.0,
                600,
                260,
            )),
            BossAbility::Heal { amount: 7.0 },
            800,
            900,
        ),
        phase(
            pattern(
                PatternKind::DelayedBurst,
                54,
                54,
                240,
                3,
                150.0,
                3.0,
                22.0,
                500,
                280,
            ),
            Some(pattern(
                PatternKind::HomingOrbs,
                42,
                90,
                210,
                2,
                190.0,
                2.5,
                12.0,
                420,
                220,
            )),
            BossAbility::Heal { amount: 12.0 },
            1000,
            1000,
        ),
        phase(
            pattern(
                PatternKind::SweepLaser,
                60,
                120,
                270,
                2,
                180.0,
                6.0,
                8.0,
                500,
                240,
            ),
            Some(pattern(
                PatternKind::TwinSpiral,
                42,
                150,
                210,
                2,
                210.0,
                4.5,
                11.0,
                600,
                200,
            )),
            BossAbility::Heal { amount: 6.0 },
            1200,
            1080,
        ),
        [
            part(
                0,
                720.0,
                Some(Element::Corrosive),
                PartEffect::DisableHealing,
            ),
            part(
                1,
                720.0,
                Some(Element::Corrosive),
                PartEffect::DisableHealing,
            ),
            part(
                2,
                720.0,
                Some(Element::Corrosive),
                PartEffect::DisableHealing,
            ),
            part(
                3,
                720.0,
                Some(Element::Corrosive),
                PartEffect::DisableHealing,
            ),
        ],
        2,
        FormationId::BossSoloGuardDiamond,
    ),
    encounter(
        BossId::Hydra19,
        phase(
            pattern(
                PatternKind::DelayedBurst,
                30,
                96,
                180,
                3,
                170.0,
                3.5,
                18.0,
                500,
                340,
            ),
            Some(pattern(
                PatternKind::RingScatter,
                42,
                60,
                210,
                8,
                180.0,
                4.0,
                9.0,
                500,
                300,
            )),
            BossAbility::BreakableNetwork { count: 1 },
            900,
            950,
        ),
        phase(
            pattern(
                PatternKind::CrossGrid,
                48,
                120,
                210,
                2,
                190.0,
                5.5,
                9.0,
                500,
                340,
            ),
            Some(pattern(
                PatternKind::TwinSpiral,
                42,
                120,
                210,
                4,
                210.0,
                5.0,
                12.0,
                600,
                220,
            )),
            BossAbility::BreakableNetwork { count: 2 },
            1080,
            1050,
        ),
        phase(
            pattern(
                PatternKind::WaveCurtain,
                30,
                150,
                210,
                8,
                220.0,
                6.5,
                16.0,
                500,
                240,
            ),
            Some(pattern(
                PatternKind::DelayedMinefield,
                42,
                90,
                210,
                4,
                0.0,
                5.0,
                18.0,
                500,
                280,
            )),
            BossAbility::BreakableNetwork { count: 3 },
            1280,
            1150,
        ),
        [
            part(
                0,
                950.0,
                Some(Element::Volt),
                PartEffect::OpenWeakPoint { ticks: 210 },
            ),
            part(
                1,
                680.0,
                Some(Element::Cryo),
                PartEffect::DisablePattern { index: 0 },
            ),
            part(
                2,
                680.0,
                Some(Element::Thermal),
                PartEffect::DisablePattern { index: 1 },
            ),
            part(
                3,
                620.0,
                Some(Element::Corrosive),
                PartEffect::ReduceSpeed { permille: 850 },
            ),
        ],
        4,
        FormationId::BossTwinMirror,
    ),
    encounter(
        BossId::Nexus20,
        phase(
            pattern(
                PatternKind::RingScatter,
                48,
                72,
                300,
                8,
                150.0,
                3.0,
                9.0,
                500,
                300,
            ),
            Some(pattern(
                PatternKind::HomingOrbs,
                48,
                120,
                300,
                2,
                140.0,
                4.0,
                12.0,
                500,
                280,
            )),
            BossAbility::Summon {
                count: 2,
                rank: BossSummonRank::Elite,
            },
            900,
            900,
        ),
        phase(
            pattern(
                PatternKind::CrossLaserCage,
                60,
                120,
                240,
                2,
                180.0,
                6.0,
                8.0,
                500,
                280,
            ),
            Some(pattern(
                PatternKind::GravityArc,
                48,
                96,
                210,
                4,
                170.0,
                4.5,
                13.0,
                560,
                240,
            )),
            BossAbility::PhaseShift { ticks: 30 },
            1080,
            1080,
        ),
        phase(
            pattern(
                PatternKind::CrossGrid,
                36,
                150,
                300,
                4,
                210.0,
                7.0,
                10.0,
                500,
                220,
            ),
            Some(pattern(
                PatternKind::SafeCorridor,
                60,
                120,
                240,
                4,
                190.0,
                5.0,
                16.0,
                400,
                280,
            )),
            BossAbility::BreakableNetwork { count: 4 },
            1300,
            1200,
        ),
        [
            part(0, 780.0, Some(Element::Volt), PartEffect::DisableSummons),
            part(1, 780.0, Some(Element::Volt), PartEffect::DisableSummons),
            part(
                2,
                840.0,
                Some(Element::Corrosive),
                PartEffect::DisablePattern { index: 0 },
            ),
            part(
                3,
                840.0,
                Some(Element::Corrosive),
                PartEffect::OpenWeakPoint { ticks: 210 },
            ),
        ],
        4,
        FormationId::BossFinalePentagram,
    ),
];

#[cfg(test)]
mod tests {
    use super::SCRIPTS;
    use crate::script::*;
    use starsweep_content::BossId;

    const EXPECTED_BOSSES: [BossId; 5] = [
        BossId::Wraith16,
        BossId::Maw17,
        BossId::Seraph18,
        BossId::Hydra19,
        BossId::Nexus20,
    ];

    fn phases(script: &BossEncounterScript) -> [&BossPhaseScript; 3] {
        [&script.phase_one, &script.phase_two, &script.phase_three]
    }

    fn patterns(phase: &BossPhaseScript) -> impl Iterator<Item = &PatternSpec> {
        core::iter::once(&phase.primary).chain(phase.secondary.iter())
    }

    #[test]
    fn scripts_match_the_act_16_to_20_boss_ids_in_order() {
        assert_eq!(SCRIPTS.len(), EXPECTED_BOSSES.len());
        for (script, expected) in SCRIPTS.iter().zip(EXPECTED_BOSSES) {
            assert_eq!(script.boss, expected);
        }
    }

    #[test]
    fn every_encounter_has_three_distinct_primary_modes() {
        for script in &SCRIPTS {
            assert_ne!(
                &script.phase_one.primary.kind, &script.phase_two.primary.kind,
                "{} P1/P2 must change pattern mode",
                script.boss
            );
            assert_ne!(
                &script.phase_two.primary.kind, &script.phase_three.primary.kind,
                "{} P2/P3 must change pattern mode",
                script.boss
            );
            assert_ne!(
                &script.phase_one.primary.kind, &script.phase_three.primary.kind,
                "{} P1/P3 must change pattern mode",
                script.boss
            );
        }
    }

    #[test]
    fn all_encounters_use_the_shared_intro_and_finisher_boundaries() {
        for script in &SCRIPTS {
            assert_eq!(script.intro_ticks, 72);
            assert_eq!(script.finisher_ticks, 39);
        }
    }

    #[test]
    fn phase_lookup_handles_valid_and_out_of_range_indices() {
        for script in &SCRIPTS {
            assert!(script.phase(0).is_some());
            assert!(script.phase(1).is_some());
            assert!(script.phase(2).is_some());
            assert!(script.phase(3).is_none());
            assert!(script.phase(u8::MAX).is_none());
        }
    }

    #[test]
    fn all_part_counts_fit_the_fixed_part_capacity() {
        for script in &SCRIPTS {
            assert!(script.part_count > 0);
            assert!(usize::from(script.part_count) <= script.parts.len());
        }
        assert_eq!(SCRIPTS[0].part_count, 1);
        assert_eq!(SCRIPTS[1].part_count, 1);
        assert_eq!(SCRIPTS[2].part_count, 2);
        assert_eq!(SCRIPTS[3].part_count, 4);
        assert_eq!(SCRIPTS[4].part_count, 4);
    }

    #[test]
    fn each_pattern_has_a_readable_telegraph_and_positive_active_window() {
        for script in &SCRIPTS {
            for phase in phases(script) {
                for pattern in patterns(phase) {
                    assert!(pattern.telegraph_ticks > 0);
                    assert!(pattern.active_ticks > 0);
                    assert!(pattern.cooldown_ticks >= pattern.active_ticks);
                    assert!((1..=12).contains(&pattern.projectile_count));
                }
            }
        }
    }

    #[test]
    fn each_pattern_exposes_a_bounded_safe_corridor() {
        for script in &SCRIPTS {
            for phase in phases(script) {
                for pattern in patterns(phase) {
                    let center = u32::from(pattern.safe_lane_center_permille);
                    let width = u32::from(pattern.safe_lane_width_permille);
                    let half_width = width / 2;
                    assert!(width >= 200);
                    assert!(center >= half_width);
                    assert!(center + half_width <= 1_000);
                }
            }
        }
    }

    #[test]
    fn phase_damage_and_speed_scalars_stay_within_the_encounter_caps() {
        for script in &SCRIPTS {
            for phase in phases(script) {
                assert!((700..=1400).contains(&phase.damage_permille));
                assert!((800..=1300).contains(&phase.speed_permille));
            }
        }
    }

    #[test]
    fn scripts_validate_at_small_and_standard_arena_boundaries() {
        for script in &SCRIPTS {
            assert!(script.is_valid(320.0, 20.0), "{} small arena", script.boss);
            assert!(
                script.is_valid(800.0, 12.0),
                "{} standard arena",
                script.boss
            );
        }
    }

    #[test]
    fn wraith_phase_shift_is_strictly_bounded_by_the_documented_1_2_seconds() {
        assert!(matches!(
            &SCRIPTS[0].phase_one.ability,
            BossAbility::PhaseShift { ticks: 72 }
        ));
        assert!(matches!(
            &SCRIPTS[0].phase_two.ability,
            BossAbility::PhaseShift { ticks: 54 }
        ));
        assert!(matches!(
            &SCRIPTS[0].phase_three.ability,
            BossAbility::PhaseShift { ticks: 18 }
        ));
        assert!(SCRIPTS[0].phase_one.primary.active_ticks <= 72);
    }

    #[test]
    fn wraith_stabilizer_disables_a_phase_pattern() {
        assert!(matches!(
            &SCRIPTS[0].parts[0].effect,
            PartEffect::DisablePattern { index: 1 }
        ));
    }

    #[test]
    fn maw_devour_radius_and_growth_respect_hard_caps_after_the_summon_phase() {
        assert!(matches!(
            &SCRIPTS[1].phase_one.ability,
            BossAbility::Summon {
                count: 2,
                rank: BossSummonRank::Normal
            }
        ));
        for phase in [&SCRIPTS[1].phase_two, &SCRIPTS[1].phase_three] {
            assert!(matches!(
                &phase.ability,
                BossAbility::Devour {
                    radius,
                    max_growth
                } if *radius <= 132.0 && *max_growth <= 32.0
            ));
        }
    }

    #[test]
    fn maw_mouth_break_reduces_the_suction_hazard_radius() {
        assert!(matches!(
            &SCRIPTS[1].parts[0].effect,
            PartEffect::ReduceHazardRadius { permille } if *permille == 500
        ));
    }

    #[test]
    fn seraph_repair_read_has_the_full_nine_tenths_second_telegraph() {
        assert_eq!(SCRIPTS[2].phase_two.primary.telegraph_ticks, 54);
        assert!(matches!(
            &SCRIPTS[2].phase_two.ability,
            BossAbility::Heal { amount } if *amount > 0.0 && *amount <= 12.0
        ));
    }

    #[test]
    fn seraph_both_repair_beacons_disable_healing_when_broken() {
        assert!(SCRIPTS[2].parts[..usize::from(SCRIPTS[2].part_count)]
            .iter()
            .all(|part| matches!(&part.effect, PartEffect::DisableHealing)));
    }

    #[test]
    fn hydra_network_growth_is_capped_at_four_live_nodes() {
        for phase in phases(&SCRIPTS[3]) {
            assert!(matches!(
                &phase.ability,
                BossAbility::BreakableNetwork { count } if *count <= 4
            ));
        }
        assert!(matches!(
            &SCRIPTS[3].phase_one.ability,
            BossAbility::BreakableNetwork { count: 1 }
        ));
        assert!(matches!(
            &SCRIPTS[3].phase_two.ability,
            BossAbility::BreakableNetwork { count: 2 }
        ));
        assert!(matches!(
            &SCRIPTS[3].phase_three.ability,
            BossAbility::BreakableNetwork { count: 3 }
        ));
    }

    #[test]
    fn hydra_core_break_opens_a_bounded_weak_point_window() {
        assert!(matches!(
            &SCRIPTS[3].parts[0].effect,
            PartEffect::OpenWeakPoint { ticks } if *ticks == 210
        ));
    }

    #[test]
    fn nexus_never_summons_more_than_two_guards_at_once() {
        assert!(matches!(
            &SCRIPTS[4].phase_one.ability,
            BossAbility::Summon {
                count: 2,
                rank: BossSummonRank::Elite
            }
        ));
        assert!(matches!(
            &SCRIPTS[4].phase_two.ability,
            BossAbility::PhaseShift { ticks: 30 }
        ));
        assert!(matches!(
            &SCRIPTS[4].phase_three.ability,
            BossAbility::BreakableNetwork { count: 4 }
        ));
    }

    #[test]
    fn nexus_gate_anchors_disable_summons_and_open_the_core() {
        assert!(matches!(
            &SCRIPTS[4].parts[0].effect,
            PartEffect::DisableSummons
        ));
        assert!(matches!(
            &SCRIPTS[4].parts[1].effect,
            PartEffect::DisableSummons
        ));
        assert!(matches!(
            &SCRIPTS[4].parts[3].effect,
            PartEffect::OpenWeakPoint { ticks: 210 }
        ));
    }

    #[test]
    fn p3_damage_increases_without_exceeding_the_permille_ceiling() {
        for script in &SCRIPTS {
            assert!(script.phase_three.damage_permille > script.phase_one.damage_permille);
            assert!(script.phase_three.damage_permille <= 1400);
        }
    }

    #[test]
    fn the_phase_scripts_keep_secondary_patterns_for_counterplay() {
        for script in &SCRIPTS {
            assert!(script.phase_one.secondary.is_some());
            assert!(script.phase_two.secondary.is_some());
            assert!(script.phase_three.secondary.is_some());
        }
    }
}
