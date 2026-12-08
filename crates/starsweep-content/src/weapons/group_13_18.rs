use super::{
    EvolutionKind as E, EvolutionSpec, WeaponAction as A, WeaponId as I, WeaponRole as R,
    WeaponSpec, ELEMENT_GRAVITY as GR, ELEMENT_RADIANT as RA, ELEMENT_THERMAL as TH,
    ELEMENT_VOLT as VO,
};

pub const SPECS: [WeaponSpec; 6] = [
    WeaponSpec {
        id: I::W13Swarm,
        name_en: "Sky Hive Swarm",
        name_zh: "蜂群导弹",
        unlock_level: 130,
        element_mask: VO,
        role: R::Area,
        action: A::SwarmMissiles,
        base_damage: 50.0,
        cooldown_ticks: 120,
        range: 760.0,
        radius: 14.0,
        projectile_speed: 420.0,
        targets: 8,
        evolution: EvolutionSpec {
            kind: E::SkyHiveStorm,
            name_en: "Sky Hive Storm",
            name_zh: "天幕蜂巢风暴",
            damage_permille: 1_650,
            radius_permille: 1_350,
            bonus_targets: 16,
            description: "Scales from eight to twenty-four micro-missiles; marked hits pass a bounded chain arc to nearby targets.",
        },
    },
    WeaponSpec {
        id: I::W14BlackHole,
        name_en: "Black Hole Generator",
        name_zh: "黑洞发生器",
        unlock_level: 140,
        element_mask: GR,
        role: R::Control,
        action: A::BlackHole,
        // Keep the long-lived singularity strong without letting the repeated
        // field pulses dominate the fixed six-ship contribution audit.
        base_damage: 280.0,
        cooldown_ticks: 240,
        range: 620.0,
        radius: 132.0,
        projectile_speed: 0.0,
        targets: 8,
        evolution: EvolutionSpec {
            kind: E::SupernovaWhiteHole,
            name_en: "Supernova White Hole",
            name_zh: "超新星白洞坍缩",
            damage_permille: 2_100,
            radius_permille: 1_250,
            bonus_targets: 8,
            description: "Captures nearby hostile orbs into a bounded field then returns their stored energy in a white-hole pulse.",
        },
    },
    WeaponSpec {
        id: I::W15HolyWard,
        name_en: "Seraphic Ward",
        name_zh: "圣光庇护",
        unlock_level: 150,
        element_mask: RA,
        role: R::Support,
        action: A::HolyWard,
        base_damage: 236.0,
        cooldown_ticks: 180,
        range: 170.0,
        radius: 88.0,
        projectile_speed: 0.0,
        targets: 8,
        evolution: EvolutionSpec {
            kind: E::SeraphicDomain,
            name_en: "Seraphic Domain",
            name_zh: "炽天使神域",
            damage_permille: 1_700,
            radius_permille: 1_300,
            bonus_targets: 0,
            description: "Pulses clear nearby orbs and damage foes; a stored ward charge blocks one hit without spending ship health.",
        },
    },
    WeaponSpec {
        id: I::W16ChainLightning,
        name_en: "Chain Lightning",
        name_zh: "连锁闪电",
        unlock_level: 160,
        element_mask: VO,
        role: R::Chain,
        action: A::ChainLightning,
        base_damage: 35.0,
        cooldown_ticks: 78,
        range: 340.0,
        radius: 14.0,
        projectile_speed: 0.0,
        targets: 8,
        evolution: EvolutionSpec {
            kind: E::TeslaStormNet,
            name_en: "Tesla Storm Net",
            name_zh: "雷暴特斯拉网",
            damage_permille: 1_800,
            radius_permille: 1_200,
            bonus_targets: 4,
            description: "Chains across eight targets; evolved marks connect a bounded Tesla net that periodically shocks crossings.",
        },
    },
    WeaponSpec {
        id: I::W17Blade,
        name_en: "Celestial Blade",
        name_zh: "激光利刃",
        unlock_level: 170,
        element_mask: RA | TH,
        role: R::Blade,
        action: A::BladeArc,
        // Preserve the blade's short charge, lane coverage and execute cap;
        // tune its per-contact payload to match other evolved single slots.
        base_damage: 18.5,
        cooldown_ticks: 48,
        range: 176.0,
        radius: 36.0,
        projectile_speed: 0.0,
        targets: 8,
        evolution: EvolutionSpec {
            kind: E::CelestialIaijutsu,
            name_en: "Celestial Iaijutsu",
            name_zh: "星穹居合斩",
            damage_permille: 2_700,
            radius_permille: 1_800,
            bonus_targets: 0,
            description: "Charge for at most 0.18s while sliding, then release a full-lane arc with a capped twenty-percent execute.",
        },
    },
    WeaponSpec {
        id: I::W18Nuke,
        name_en: "Thermonuclear Strike",
        name_zh: "核弹发射器",
        unlock_level: 180,
        element_mask: RA | TH,
        role: R::Ultimate,
        action: A::NuclearStrike,
        base_damage: 2_500.0,
        cooldown_ticks: 900,
        range: 760.0,
        radius: 180.0,
        projectile_speed: 0.0,
        targets: 1,
        evolution: EvolutionSpec {
            kind: E::ThermonuclearJudgement,
            name_en: "Thermonuclear Judgement",
            name_zh: "热核聚变天罚",
            damage_permille: 2_000,
            radius_permille: 1_000,
            bonus_targets: 0,
            description: "Squad-wide unique strike emits a laser mark, three capped shock rings and a persistent radiation field; execute never exceeds 65%.",
        },
    },
];

#[cfg(test)]
mod tests {
    use super::SPECS;
    use crate::{EvolutionKind, WeaponAction, WeaponId, WeaponRole};

    #[test]
    fn late_arsenal_profiles_are_distinct_and_follow_the_l180_nuke_unlock() {
        for (index, weapon) in SPECS.iter().enumerate() {
            assert_eq!(weapon.id, WeaponId::ALL[index + 12]);
            assert!(weapon.is_valid());
            assert!(!SPECS[..index].iter().any(|earlier| {
                earlier.action == weapon.action || earlier.evolution.kind == weapon.evolution.kind
            }));
        }
        assert_eq!(SPECS[0].action, WeaponAction::SwarmMissiles);
        assert_eq!(SPECS[1].role, WeaponRole::Control);
        assert_eq!(SPECS[2].action, WeaponAction::HolyWard);
        assert_eq!(SPECS[4].evolution.kind, EvolutionKind::CelestialIaijutsu);
        assert_eq!(SPECS[5].unlock_level, 180);
        assert_eq!(SPECS[5].targets, 1);
        assert!(SPECS[5].evolution.description.contains("65%"));
    }

    #[test]
    fn holy_ward_does_not_pay_for_its_effect_with_ship_health() {
        let ward = SPECS[2];
        assert_eq!(ward.role, WeaponRole::Support);
        assert!(ward
            .evolution
            .description
            .contains("without spending ship health"));
    }

    #[test]
    fn late_evolution_damage_profiles_cover_the_fixed_squad_contribution_floor() {
        assert_eq!(
            SPECS.map(|weapon| weapon.evolution.damage_permille),
            [1_650, 2_100, 1_700, 1_800, 2_700, 2_000]
        );
        assert!(SPECS
            .iter()
            .all(|weapon| weapon.evolution.damage_permille <= 4_000));
        assert_eq!(SPECS[1].base_damage, 280.0);
        assert_eq!(SPECS[4].base_damage, 18.5);
    }
}
