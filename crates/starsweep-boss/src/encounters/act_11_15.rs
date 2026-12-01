//! Act 11–15 boss encounter scripts.

use crate::script::*;
use starsweep_combat::Element;
use starsweep_content::{BossId, FormationId};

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
    lane_center: f32,
    lane_width: f32,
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
        (lane_center * 1_000.0) as u16,
        (lane_width * 1_000.0) as u16,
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

const fn part(id: u8, hp: f32, weakness: Option<Element>, effect: PartEffect) -> BreakablePartSpec {
    BreakablePartSpec::new(id, hp, weakness, effect)
}

pub const SCRIPTS: [BossEncounterScript; 5] = [
    BossEncounterScript {
        boss: BossId::Pulsar11,
        phase_one: phase(
            pattern(
                PatternKind::RingScatter,
                48,
                72,
                144,
                12,
                220.0,
                14.0,
                64.0,
                0.50,
                0.32,
            ),
            Some(pattern(
                PatternKind::GravityArc,
                60,
                48,
                180,
                2,
                170.0,
                10.0,
                132.0,
                0.50,
                0.68,
            )),
            BossAbility::Polarity {
                radius: 132.0,
                period_ticks: 150,
            },
            820,
            860,
        ),
        phase_two: phase(
            pattern(
                PatternKind::GravityArc,
                60,
                84,
                132,
                4,
                225.0,
                18.0,
                168.0,
                0.50,
                0.46,
            ),
            Some(pattern(
                PatternKind::CrossGrid,
                72,
                48,
                174,
                6,
                220.0,
                13.0,
                104.0,
                0.50,
                0.52,
            )),
            BossAbility::Polarity {
                radius: 168.0,
                period_ticks: 120,
            },
            1000,
            1030,
        ),
        phase_three: phase(
            pattern(
                PatternKind::TwinSpiral,
                42,
                108,
                132,
                12,
                245.0,
                22.0,
                204.0,
                0.50,
                0.42,
            ),
            Some(pattern(
                PatternKind::DelayedMinefield,
                54,
                72,
                144,
                6,
                160.0,
                18.0,
                116.0,
                0.50,
                0.42,
            )),
            BossAbility::Polarity {
                radius: 204.0,
                period_ticks: 84,
            },
            1240,
            1190,
        ),
        parts: [
            part(
                110,
                720.0,
                Some(Element::Corrosive),
                PartEffect::ReduceHazardRadius { permille: 820 },
            ),
            part(
                111,
                720.0,
                Some(Element::Volt),
                PartEffect::ReduceHazardRadius { permille: 820 },
            ),
            part(
                112,
                460.0,
                Some(Element::Thermal),
                PartEffect::DisablePattern { index: 0 },
            ),
            part(
                113,
                460.0,
                Some(Element::Thermal),
                PartEffect::ReduceHazardRadius { permille: 680 },
            ),
        ],
        part_count: 2,
        intro_formation: FormationId::BossRiftArrival,
        intro_ticks: 72,
        finisher_ticks: 39,
    },
    BossEncounterScript {
        boss: BossId::Prism12,
        phase_one: phase(
            pattern(
                PatternKind::RefractingWall,
                72,
                78,
                162,
                3,
                200.0,
                16.0,
                112.0,
                0.50,
                0.48,
            ),
            Some(pattern(
                PatternKind::SweepLaser,
                84,
                18,
                198,
                1,
                1_080.0,
                20.0,
                190.0,
                0.50,
                0.20,
            )),
            BossAbility::PhaseShift { ticks: 108 },
            840,
            820,
        ),
        phase_two: phase(
            pattern(
                PatternKind::CrossLaserCage,
                90,
                54,
                156,
                4,
                0.0,
                23.0,
                186.0,
                0.50,
                0.34,
            ),
            Some(pattern(
                PatternKind::RefractingWall,
                66,
                72,
                168,
                5,
                220.0,
                17.0,
                148.0,
                0.50,
                0.42,
            )),
            BossAbility::PhaseShift { ticks: 84 },
            1000,
            1020,
        ),
        phase_three: phase(
            pattern(
                PatternKind::SweepLaser,
                48,
                66,
                120,
                7,
                1_080.0,
                25.0,
                210.0,
                0.50,
                0.28,
            ),
            Some(pattern(
                PatternKind::AimedFan,
                54,
                48,
                132,
                9,
                260.0,
                18.0,
                172.0,
                0.50,
                0.40,
            )),
            BossAbility::PhaseShift { ticks: 60 },
            1230,
            1160,
        ),
        parts: [
            part(
                120,
                560.0,
                Some(Element::Volt),
                PartEffect::OpenWeakPoint { ticks: 132 },
            ),
            part(
                121,
                560.0,
                Some(Element::Thermal),
                PartEffect::OpenWeakPoint { ticks: 132 },
            ),
            part(
                122,
                560.0,
                Some(Element::Corrosive),
                PartEffect::OpenWeakPoint { ticks: 132 },
            ),
            part(
                123,
                820.0,
                Some(Element::Radiant),
                PartEffect::DisablePattern { index: 1 },
            ),
        ],
        part_count: 3,
        intro_formation: FormationId::BossTwinMirror,
        intro_ticks: 72,
        finisher_ticks: 39,
    },
    BossEncounterScript {
        boss: BossId::Glacier13,
        phase_one: phase(
            pattern(
                PatternKind::WaveCurtain,
                66,
                108,
                180,
                3,
                180.0,
                12.0,
                138.0,
                0.50,
                0.56,
            ),
            Some(pattern(
                PatternKind::AimedFan,
                72,
                48,
                174,
                7,
                210.0,
                11.0,
                120.0,
                0.50,
                0.46,
            )),
            BossAbility::PhaseShift { ticks: 144 },
            780,
            820,
        ),
        phase_two: phase(
            pattern(
                PatternKind::CrossLaserCage,
                78,
                90,
                150,
                3,
                0.0,
                19.0,
                216.0,
                0.50,
                0.62,
            ),
            Some(pattern(
                PatternKind::SafeCorridor,
                60,
                96,
                156,
                2,
                180.0,
                13.0,
                164.0,
                0.50,
                0.36,
            )),
            BossAbility::PhaseShift { ticks: 108 },
            980,
            940,
        ),
        phase_three: phase(
            pattern(
                PatternKind::DelayedMinefield,
                48,
                120,
                150,
                12,
                165.0,
                17.0,
                222.0,
                0.50,
                0.48,
            ),
            Some(pattern(
                PatternKind::TwinSpiral,
                60,
                84,
                132,
                12,
                210.0,
                15.0,
                184.0,
                0.50,
                0.48,
            )),
            BossAbility::PhaseShift { ticks: 78 },
            1180,
            1080,
        ),
        parts: [
            part(
                130,
                680.0,
                Some(Element::Thermal),
                PartEffect::ReduceHazardRadius { permille: 760 },
            ),
            part(
                131,
                680.0,
                Some(Element::Thermal),
                PartEffect::ReduceHazardRadius { permille: 760 },
            ),
            part(
                132,
                420.0,
                Some(Element::Thermal),
                PartEffect::ReduceSpeed { permille: 860 },
            ),
            part(
                133,
                420.0,
                Some(Element::Thermal),
                PartEffect::ReduceSpeed { permille: 860 },
            ),
        ],
        part_count: 2,
        intro_formation: FormationId::BossMeteorCover,
        intro_ticks: 72,
        finisher_ticks: 39,
    },
    BossEncounterScript {
        boss: BossId::Hunter14,
        phase_one: phase(
            pattern(
                PatternKind::SweepLaser,
                66,
                12,
                180,
                1,
                1_080.0,
                30.0,
                210.0,
                0.48,
                0.20,
            ),
            Some(pattern(
                PatternKind::HomingOrbs,
                66,
                60,
                156,
                2,
                240.0,
                12.0,
                148.0,
                0.50,
                0.40,
            )),
            BossAbility::Dash {
                count: 1,
                speed: 520.0,
            },
            880,
            900,
        ),
        phase_two: phase(
            pattern(
                PatternKind::CrossGrid,
                72,
                54,
                162,
                3,
                220.0,
                24.0,
                198.0,
                0.50,
                0.24,
            ),
            Some(pattern(
                PatternKind::HomingOrbs,
                60,
                72,
                144,
                4,
                250.0,
                15.0,
                174.0,
                0.50,
                0.44,
            )),
            BossAbility::Summon {
                count: 2,
                rank: BossSummonRank::Elite,
            },
            1040,
            1060,
        ),
        phase_three: phase(
            pattern(
                PatternKind::CrossLaserCage,
                48,
                72,
                126,
                3,
                0.0,
                27.0,
                216.0,
                0.50,
                0.30,
            ),
            Some(pattern(
                PatternKind::HomingOrbs,
                48,
                84,
                120,
                6,
                260.0,
                17.0,
                186.0,
                0.50,
                0.48,
            )),
            BossAbility::Dash {
                count: 3,
                speed: 780.0,
            },
            1280,
            1210,
        ),
        parts: [
            part(
                140,
                760.0,
                Some(Element::Volt),
                PartEffect::DisablePattern { index: 0 },
            ),
            part(141, 520.0, Some(Element::Volt), PartEffect::DisableSummons),
            part(
                142,
                520.0,
                Some(Element::Corrosive),
                PartEffect::DisableSummons,
            ),
            part(
                143,
                440.0,
                Some(Element::Radiant),
                PartEffect::OpenWeakPoint { ticks: 144 },
            ),
        ],
        part_count: 1,
        intro_formation: FormationId::BossSoloGuardDiamond,
        intro_ticks: 72,
        finisher_ticks: 39,
    },
    BossEncounterScript {
        boss: BossId::Aegis15,
        phase_one: phase(
            pattern(
                PatternKind::CrossGrid,
                72,
                84,
                174,
                8,
                210.0,
                15.0,
                174.0,
                0.50,
                0.54,
            ),
            Some(pattern(
                PatternKind::RingScatter,
                60,
                72,
                186,
                10,
                190.0,
                13.0,
                146.0,
                0.50,
                0.42,
            )),
            BossAbility::BreakableNetwork { count: 3 },
            800,
            820,
        ),
        phase_two: phase(
            pattern(
                PatternKind::SafeCorridor,
                72,
                108,
                156,
                3,
                180.0,
                19.0,
                198.0,
                0.50,
                0.34,
            ),
            Some(pattern(
                PatternKind::CrossLaserCage,
                84,
                48,
                168,
                2,
                0.0,
                21.0,
                204.0,
                0.50,
                0.22,
            )),
            BossAbility::PhaseShift { ticks: 102 },
            1000,
            980,
        ),
        phase_three: phase(
            pattern(
                PatternKind::WaveCurtain,
                48,
                102,
                120,
                6,
                235.0,
                24.0,
                220.0,
                0.50,
                0.50,
            ),
            Some(pattern(
                PatternKind::TwinSpiral,
                54,
                96,
                132,
                12,
                250.0,
                20.0,
                196.0,
                0.50,
                0.50,
            )),
            BossAbility::BreakableNetwork { count: 1 },
            1260,
            1140,
        ),
        parts: [
            part(
                150,
                740.0,
                Some(Element::Corrosive),
                PartEffect::OpenWeakPoint { ticks: 108 },
            ),
            part(
                151,
                740.0,
                Some(Element::Volt),
                PartEffect::OpenWeakPoint { ticks: 108 },
            ),
            part(
                152,
                740.0,
                Some(Element::Corrosive),
                PartEffect::OpenWeakPoint { ticks: 108 },
            ),
            part(
                153,
                1_040.0,
                Some(Element::Volt),
                PartEffect::DisablePattern { index: 0 },
            ),
        ],
        part_count: 3,
        intro_formation: FormationId::BossFinalePentagram,
        intro_ticks: 72,
        finisher_ticks: 39,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_phase_patterns_change(index: usize) {
        let script = &SCRIPTS[index];
        assert_ne!(script.phase_one.primary.kind, script.phase_two.primary.kind);
        assert_ne!(
            script.phase_two.primary.kind,
            script.phase_three.primary.kind
        );
        assert_ne!(
            script.phase_one.primary.kind,
            script.phase_three.primary.kind
        );
        for phase in [&script.phase_one, &script.phase_two, &script.phase_three] {
            if let Some(secondary) = phase.secondary.as_ref() {
                assert_ne!(phase.primary.kind, secondary.kind);
            }
        }
    }

    fn assert_hazard_ranges(index: usize) {
        let script = &SCRIPTS[index];
        for phase in [&script.phase_one, &script.phase_two, &script.phase_three] {
            for pattern in core::iter::once(&phase.primary).chain(phase.secondary.as_ref()) {
                assert!(pattern.radius.is_finite());
                assert!(pattern.radius > 0.0 && pattern.radius <= 225.0);
                assert!(pattern.cooldown_ticks >= pattern.active_ticks);
                assert!(pattern.projectile_count <= 12);
                let lane_width = u32::from(pattern.safe_lane_width_permille);
                let lane_center = u32::from(pattern.safe_lane_center_permille);
                assert!((200..=1_000).contains(&lane_width));
                assert!(lane_center >= lane_width / 2);
                assert!(lane_center + lane_width / 2 <= 1_000);
                assert!(pattern.is_valid(320.0, 20.0));
            }
        }
    }

    #[test]
    fn pulsar_phase_patterns_are_distinct() {
        assert_phase_patterns_change(0);
    }

    #[test]
    fn prism_phase_patterns_are_distinct() {
        assert_phase_patterns_change(1);
    }

    #[test]
    fn glacier_phase_patterns_are_distinct() {
        assert_phase_patterns_change(2);
    }

    #[test]
    fn hunter_phase_patterns_are_distinct() {
        assert_phase_patterns_change(3);
    }

    #[test]
    fn aegis_phase_patterns_are_distinct() {
        assert_phase_patterns_change(4);
    }

    #[test]
    fn pulsar_hazard_ranges_stay_in_arena() {
        assert_hazard_ranges(0);
    }

    #[test]
    fn prism_hazard_ranges_stay_in_arena() {
        assert_hazard_ranges(1);
    }

    #[test]
    fn glacier_hazard_ranges_stay_in_arena() {
        assert_hazard_ranges(2);
    }

    #[test]
    fn hunter_hazard_ranges_stay_in_arena() {
        assert_hazard_ranges(3);
    }

    #[test]
    fn aegis_hazard_ranges_stay_in_arena() {
        assert_hazard_ranges(4);
    }

    #[test]
    fn pulsar_phase_three_pattern_is_deterministic() {
        assert_eq!(
            SCRIPTS[0].phase_three.primary,
            pattern(
                PatternKind::TwinSpiral,
                42,
                108,
                132,
                12,
                245.0,
                22.0,
                204.0,
                0.50,
                0.42,
            )
        );
    }

    #[test]
    fn prism_phase_three_pattern_is_deterministic() {
        assert_eq!(
            SCRIPTS[1].phase_three.primary,
            pattern(
                PatternKind::SweepLaser,
                48,
                66,
                120,
                7,
                1_080.0,
                25.0,
                210.0,
                0.50,
                0.28,
            )
        );
    }

    #[test]
    fn glacier_phase_three_pattern_is_deterministic() {
        assert_eq!(
            SCRIPTS[2].phase_three.primary,
            pattern(
                PatternKind::DelayedMinefield,
                48,
                120,
                150,
                12,
                165.0,
                17.0,
                222.0,
                0.50,
                0.48,
            )
        );
    }

    #[test]
    fn hunter_phase_three_pattern_is_deterministic() {
        assert_eq!(
            SCRIPTS[3].phase_three.primary,
            pattern(
                PatternKind::CrossLaserCage,
                48,
                72,
                126,
                3,
                0.0,
                27.0,
                216.0,
                0.50,
                0.30,
            )
        );
    }

    #[test]
    fn aegis_phase_three_pattern_is_deterministic() {
        assert_eq!(
            SCRIPTS[4].phase_three.primary,
            pattern(
                PatternKind::WaveCurtain,
                48,
                102,
                120,
                6,
                235.0,
                24.0,
                220.0,
                0.50,
                0.50,
            )
        );
    }

    #[test]
    fn scripts_follow_stable_content_id_order() {
        assert_eq!(
            SCRIPTS.map(|script| script.boss),
            [
                BossId::Pulsar11,
                BossId::Prism12,
                BossId::Glacier13,
                BossId::Hunter14,
                BossId::Aegis15,
            ]
        );
    }

    #[test]
    fn encounter_part_counts_match_the_authored_boss_roster() {
        for (script, expected_parts) in SCRIPTS.iter().zip([2, 3, 2, 1, 3]) {
            assert_eq!(script.part_count, expected_parts);
            assert!(script.intro_ticks > 0);
            assert!(script.finisher_ticks > 0);
            assert!(script.phase_one.damage_permille < script.phase_two.damage_permille);
            assert!(script.phase_two.damage_permille < script.phase_three.damage_permille);
            assert!(script.phase_one.speed_permille < script.phase_three.speed_permille);
        }
    }

    #[test]
    fn encounters_and_numeric_part_ids_satisfy_the_shared_contract() {
        for script in &SCRIPTS {
            assert!(script.is_valid(320.0, 20.0), "{:?}", script.boss);
            let active = &script.parts[..usize::from(script.part_count)];
            for (index, part) in active.iter().enumerate() {
                assert!(part.is_valid());
                assert!(!active[index + 1..]
                    .iter()
                    .any(|other| other.id == part.id || other.mount == part.mount));
            }
        }
    }
}
