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
    lane_center: u16,
    lane_width: u16,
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
        lane_center,
        lane_width,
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
        BossId::Miasma06,
        phase(
            pattern(
                PatternKind::WaveCurtain,
                48,
                150,
                174,
                3,
                62.0,
                5.0,
                78.0,
                330,
                220,
            ),
            Some(pattern(
                PatternKind::GravityArc,
                42,
                36,
                96,
                5,
                158.0,
                8.0,
                12.0,
                670,
                180,
            )),
            BossAbility::None,
            820,
            760,
        ),
        phase(
            pattern(
                PatternKind::SafeCorridor,
                66,
                174,
                180,
                4,
                76.0,
                8.0,
                70.0,
                550,
                280,
            ),
            Some(pattern(
                PatternKind::WaveCurtain,
                54,
                42,
                126,
                8,
                172.0,
                10.0,
                16.0,
                390,
                200,
            )),
            BossAbility::BreakableNetwork { count: 3 },
            1010,
            920,
        ),
        phase(
            pattern(
                PatternKind::RingScatter,
                72,
                30,
                150,
                8,
                218.0,
                12.0,
                18.0,
                500,
                190,
            ),
            Some(pattern(
                PatternKind::AimedFan,
                60,
                54,
                156,
                10,
                202.0,
                11.0,
                22.0,
                500,
                240,
            )),
            BossAbility::BreakableNetwork { count: 3 },
            1240,
            1080,
        ),
        [
            part(
                60,
                180.0,
                Some(Element::Thermal),
                PartEffect::ReduceHazardRadius { permille: 620 },
            ),
            part(
                61,
                210.0,
                Some(Element::Volt),
                PartEffect::DisablePattern { index: 0 },
            ),
            part(
                62,
                180.0,
                Some(Element::Radiant),
                PartEffect::ReduceHazardRadius { permille: 620 },
            ),
            part(
                63,
                180.0,
                Some(Element::Radiant),
                PartEffect::ReduceHazardRadius { permille: 620 },
            ),
        ],
        3,
        FormationId::BossMeteorCover,
    ),
    encounter(
        BossId::Crimson07,
        phase(
            pattern(
                PatternKind::HomingOrbs,
                54,
                108,
                168,
                3,
                116.0,
                7.0,
                26.0,
                350,
                240,
            ),
            Some(pattern(
                PatternKind::GravityArc,
                45,
                48,
                108,
                7,
                146.0,
                8.0,
                11.0,
                650,
                200,
            )),
            BossAbility::Summon {
                count: 3,
                rank: BossSummonRank::Normal,
            },
            860,
            820,
        ),
        phase(
            pattern(
                PatternKind::CrossGrid,
                60,
                96,
                156,
                2,
                154.0,
                9.0,
                15.0,
                420,
                180,
            ),
            Some(pattern(
                PatternKind::HomingOrbs,
                48,
                24,
                120,
                6,
                190.0,
                10.0,
                14.0,
                610,
                190,
            )),
            BossAbility::Heal { amount: 48.0 },
            1040,
            960,
        ),
        phase(
            pattern(
                PatternKind::CrossLaserCage,
                72,
                54,
                150,
                4,
                252.0,
                12.0,
                10.0,
                500,
                210,
            ),
            Some(pattern(
                PatternKind::TwinSpiral,
                60,
                90,
                174,
                12,
                188.0,
                10.0,
                12.0,
                500,
                260,
            )),
            BossAbility::PhaseShift { ticks: 60 },
            1280,
            1120,
        ),
        [
            part(
                70,
                260.0,
                Some(Element::Corrosive),
                PartEffect::DisableHealing,
            ),
            part(
                71,
                260.0,
                Some(Element::Corrosive),
                PartEffect::DisableHealing,
            ),
            part(
                72,
                260.0,
                Some(Element::Corrosive),
                PartEffect::DisableHealing,
            ),
            part(
                73,
                260.0,
                Some(Element::Corrosive),
                PartEffect::DisableHealing,
            ),
        ],
        1,
        FormationId::BossFinalProcession,
    ),
    encounter(
        BossId::Fury08,
        phase(
            pattern(
                PatternKind::AimedFan,
                48,
                42,
                120,
                7,
                168.0,
                9.0,
                14.0,
                500,
                190,
            ),
            Some(pattern(
                PatternKind::SafeCorridor,
                54,
                24,
                138,
                1,
                190.0,
                11.0,
                24.0,
                360,
                210,
            )),
            BossAbility::Charge {
                speed: 190.0,
                bounces: 0,
            },
            900,
            780,
        ),
        phase(
            pattern(
                PatternKind::RefractingWall,
                66,
                72,
                162,
                3,
                244.0,
                11.0,
                18.0,
                500,
                230,
            ),
            Some(pattern(
                PatternKind::DelayedBurst,
                48,
                48,
                120,
                8,
                182.0,
                10.0,
                14.0,
                620,
                200,
            )),
            BossAbility::Charge {
                speed: 244.0,
                bounces: 2,
            },
            1120,
            1030,
        ),
        phase(
            pattern(
                PatternKind::RingScatter,
                60,
                48,
                126,
                12,
                226.0,
                12.0,
                20.0,
                500,
                280,
            ),
            Some(pattern(
                PatternKind::GravityArc,
                72,
                66,
                162,
                9,
                204.0,
                12.0,
                16.0,
                420,
                220,
            )),
            BossAbility::Dash {
                count: 3,
                speed: 270.0,
            },
            1450,
            1280,
        ),
        [
            part(
                80,
                300.0,
                Some(Element::Cryo),
                PartEffect::OpenWeakPoint { ticks: 210 },
            ),
            part(
                81,
                300.0,
                Some(Element::Cryo),
                PartEffect::OpenWeakPoint { ticks: 210 },
            ),
            part(
                82,
                300.0,
                Some(Element::Cryo),
                PartEffect::OpenWeakPoint { ticks: 210 },
            ),
            part(
                83,
                300.0,
                Some(Element::Cryo),
                PartEffect::OpenWeakPoint { ticks: 210 },
            ),
        ],
        1,
        FormationId::BossSoloGuardDiamond,
    ),
    encounter(
        BossId::Nova09,
        phase(
            pattern(
                PatternKind::DelayedMinefield,
                90,
                18,
                174,
                3,
                104.0,
                10.0,
                54.0,
                340,
                210,
            ),
            Some(pattern(
                PatternKind::DelayedBurst,
                54,
                30,
                126,
                6,
                172.0,
                8.0,
                12.0,
                650,
                200,
            )),
            BossAbility::BreakableNetwork { count: 4 },
            880,
            760,
        ),
        phase(
            pattern(
                PatternKind::CrossLaserCage,
                72,
                24,
                150,
                4,
                214.0,
                12.0,
                160.0,
                500,
                300,
            ),
            Some(pattern(
                PatternKind::SafeCorridor,
                78,
                42,
                168,
                4,
                196.0,
                11.0,
                18.0,
                250,
                240,
            )),
            BossAbility::PhaseShift { ticks: 54 },
            1080,
            960,
        ),
        phase(
            pattern(
                PatternKind::BlackHolePull,
                90,
                30,
                180,
                4,
                238.0,
                14.0,
                210.0,
                500,
                320,
            ),
            Some(pattern(
                PatternKind::RingScatter,
                60,
                48,
                132,
                8,
                208.0,
                11.0,
                16.0,
                500,
                240,
            )),
            BossAbility::BreakableNetwork { count: 4 },
            1320,
            1160,
        ),
        [
            part(
                90,
                150.0,
                Some(Element::Cryo),
                PartEffect::ReduceHazardRadius { permille: 650 },
            ),
            part(
                91,
                150.0,
                Some(Element::Volt),
                PartEffect::ReduceHazardRadius { permille: 650 },
            ),
            part(
                92,
                150.0,
                Some(Element::Corrosive),
                PartEffect::ReduceHazardRadius { permille: 650 },
            ),
            part(
                93,
                150.0,
                Some(Element::Thermal),
                PartEffect::ReduceHazardRadius { permille: 650 },
            ),
        ],
        4,
        FormationId::BossFinalePentagram,
    ),
    encounter(
        BossId::Lance10,
        phase(
            pattern(
                PatternKind::SweepLaser,
                60,
                24,
                138,
                1,
                232.0,
                10.0,
                20.0,
                500,
                240,
            ),
            Some(pattern(
                PatternKind::AimedFan,
                48,
                36,
                108,
                5,
                174.0,
                8.0,
                10.0,
                660,
                190,
            )),
            BossAbility::Charge {
                speed: 232.0,
                bounces: 0,
            },
            900,
            840,
        ),
        phase(
            pattern(
                PatternKind::RefractingWall,
                78,
                72,
                168,
                2,
                268.0,
                12.0,
                18.0,
                500,
                280,
            ),
            Some(pattern(
                PatternKind::CrossGrid,
                60,
                48,
                132,
                6,
                202.0,
                10.0,
                12.0,
                350,
                210,
            )),
            BossAbility::Charge {
                speed: 268.0,
                bounces: 2,
            },
            1120,
            1060,
        ),
        phase(
            pattern(
                PatternKind::CrossLaserCage,
                84,
                36,
                162,
                3,
                286.0,
                13.0,
                16.0,
                500,
                300,
            ),
            Some(pattern(
                PatternKind::TwinSpiral,
                66,
                78,
                168,
                10,
                210.0,
                11.0,
                14.0,
                500,
                260,
            )),
            BossAbility::Dash {
                count: 3,
                speed: 286.0,
            },
            1380,
            1240,
        ),
        [
            part(
                100,
                270.0,
                Some(Element::Volt),
                PartEffect::ReduceSpeed { permille: 720 },
            ),
            part(
                101,
                270.0,
                Some(Element::Volt),
                PartEffect::ReduceSpeed { permille: 720 },
            ),
            part(
                102,
                270.0,
                Some(Element::Volt),
                PartEffect::ReduceSpeed { permille: 720 },
            ),
            part(
                103,
                270.0,
                Some(Element::Volt),
                PartEffect::ReduceSpeed { permille: 720 },
            ),
        ],
        1,
        FormationId::BossRiftArrival,
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn act_six_through_ten_has_stable_ids_and_valid_parts() {
        let expected_bosses = [
            BossId::Miasma06,
            BossId::Crimson07,
            BossId::Fury08,
            BossId::Nova09,
            BossId::Lance10,
        ];

        for (index, script) in SCRIPTS.iter().enumerate() {
            assert_eq!(script.boss, expected_bosses[index]);
            assert_eq!(script.intro_ticks, INTRO_TICKS);
            assert_eq!(script.finisher_ticks, FINISHER_TICKS);
            assert!(script.part_count > 0);
            assert!(script.part_count <= script.parts.len() as u8);

            let active_parts = &script.parts[..usize::from(script.part_count)];
            for (part_index, part) in active_parts.iter().enumerate() {
                assert!(part.is_valid());
                assert!(active_parts[part_index + 1..]
                    .iter()
                    .all(|other| other.id != part.id));
            }
        }
    }

    fn assert_corridor(pattern: &PatternSpec) {
        let center = i32::from(pattern.safe_lane_center_permille);
        let width = i32::from(pattern.safe_lane_width_permille);
        assert!((160..=360).contains(&width));
        assert!(center >= width / 2);
        assert!(center + width / 2 <= 1_000);
        assert!(pattern.has_guaranteed_ship_corridor(800.0, 14.0));
    }

    fn assert_pattern_bounds(pattern: &PatternSpec) {
        assert!((30..=120).contains(&pattern.telegraph_ticks));
        assert!((18..=180).contains(&pattern.active_ticks));
        assert!((60..=240).contains(&pattern.cooldown_ticks));
        assert!((1..=12).contains(&pattern.projectile_count));
        assert!((0.0..=300.0).contains(&pattern.speed));
        assert!((0.0..=20.0).contains(&pattern.damage));
        assert!((0.0..=220.0).contains(&pattern.radius));
    }

    macro_rules! encounter_tests {
        ($phase_diff:ident, $corridor:ident, $bounds:ident, $index:expr) => {
            #[test]
            fn $phase_diff() {
                let script = SCRIPTS[$index];
                let phases = [&script.phase_one, &script.phase_two, &script.phase_three];
                assert_ne!(phases[0].primary.kind, phases[1].primary.kind);
                assert_ne!(phases[1].primary.kind, phases[2].primary.kind);
                assert_ne!(phases[0].primary.kind, phases[2].primary.kind);
                assert_ne!(
                    phases[0].secondary.unwrap().kind,
                    phases[1].secondary.unwrap().kind
                );
                assert_ne!(
                    phases[1].secondary.unwrap().kind,
                    phases[2].secondary.unwrap().kind
                );
                assert_ne!(
                    phases[0].secondary.unwrap().kind,
                    phases[2].secondary.unwrap().kind
                );
                assert!(phases[0].damage_permille < phases[1].damage_permille);
                assert!(phases[1].damage_permille < phases[2].damage_permille);
                assert!(phases[0].speed_permille < phases[1].speed_permille);
                assert!(phases[1].speed_permille < phases[2].speed_permille);
            }

            #[test]
            fn $corridor() {
                let script = SCRIPTS[$index];
                for phase in [&script.phase_one, &script.phase_two, &script.phase_three] {
                    assert_corridor(&phase.primary);
                    assert_corridor(&phase.secondary.unwrap());
                }
            }

            #[test]
            fn $bounds() {
                let script = SCRIPTS[$index];
                assert!(script.is_valid(800.0, 14.0));
                for phase in [&script.phase_one, &script.phase_two, &script.phase_three] {
                    assert!((600..=1_500).contains(&phase.damage_permille));
                    assert!((600..=1_500).contains(&phase.speed_permille));
                    assert_pattern_bounds(&phase.primary);
                    assert_pattern_bounds(&phase.secondary.unwrap());
                    match phase.ability {
                        BossAbility::Dash { speed, .. } | BossAbility::Charge { speed, .. } => {
                            assert!((50.0..=900.0).contains(&speed));
                        }
                        _ => {}
                    }
                }
            }
        };
    }

    encounter_tests!(
        miasma_phases_escalate_distinct_patterns,
        miasma_corridors_remain_open,
        miasma_positions_and_speeds_are_bounded,
        0
    );
    encounter_tests!(
        crimson_phases_escalate_distinct_patterns,
        crimson_corridors_remain_open,
        crimson_positions_and_speeds_are_bounded,
        1
    );
    encounter_tests!(
        fury_phases_escalate_distinct_patterns,
        fury_corridors_remain_open,
        fury_positions_and_speeds_are_bounded,
        2
    );
    encounter_tests!(
        nova_phases_escalate_distinct_patterns,
        nova_corridors_remain_open,
        nova_positions_and_speeds_are_bounded,
        3
    );
    encounter_tests!(
        lance_phases_escalate_distinct_patterns,
        lance_corridors_remain_open,
        lance_positions_and_speeds_are_bounded,
        4
    );
}
