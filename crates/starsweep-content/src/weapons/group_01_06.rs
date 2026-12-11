use super::{
    EvolutionKind as E, EvolutionSpec, WeaponAction as A, WeaponId as I, WeaponRole as R,
    WeaponSpec, ELEMENT_RADIANT as RA, ELEMENT_THERMAL as TH, ELEMENT_VOLT as VO,
};

pub const SPECS: [WeaponSpec; 6] = [
    WeaponSpec {
        id: I::W01Ricochet,
        name_en: "Ricochet Cannon",
        name_zh: "能量弹珠炮",
        unlock_level: 1,
        element_mask: RA,
        role: R::Ricochet,
        action: A::Ricochet,
        base_damage: 12.0,
        cooldown_ticks: 42,
        range: 920.0,
        radius: 5.0,
        projectile_speed: 680.0,
        targets: 8,
        evolution: EvolutionSpec {
            kind: E::QuantumMarbleMatrix,
            name_en: "Quantum Marble Matrix",
            name_zh: "量子弹珠矩阵",
            damage_permille: 1_000,
            radius_permille: 1_150,
            bonus_targets: 1,
            description: "Eternal four-wall ricochets remain uncapped; each sixth wall bounce emits a low-damage child orb.",
        },
    },
    WeaponSpec {
        id: I::W02Flame,
        name_en: "Corona Flame",
        name_zh: "日冕喷焰器",
        unlock_level: 1,
        element_mask: TH,
        role: R::Area,
        action: A::FlameCone,
        // The cone is uptime-heavy and re-applies its damage/status while
        // active. Calibrate its per-pulse value against the other single-slot
        // weapons instead of letting its short cooldown hide a low profile.
        base_damage: 180.0,
        cooldown_ticks: 36,
        range: 170.0,
        radius: 84.0,
        projectile_speed: 0.0,
        targets: 8,
        evolution: EvolutionSpec {
            kind: E::CoronaMeltflow,
            name_en: "Corona Meltflow",
            name_zh: "日冕熔流",
            damage_permille: 1_350,
            radius_permille: 1_300,
            bonus_targets: 4,
            description: "Five burn stacks trigger a secondary area detonation; thermal hits also ablate spore clouds.",
        },
    },
    WeaponSpec {
        id: I::W03Laser,
        name_en: "Orbital Laser",
        name_zh: "轨道激光炮",
        unlock_level: 10,
        element_mask: RA,
        role: R::Precision,
        action: A::Beam,
        // The shared live-combat matrix placed the evolved precision laser
        // above the squad band; keep its penetrating side beams while tuning
        // the per-contact payload back into range.
        base_damage: 120.0,
        cooldown_ticks: 72,
        range: 800.0,
        radius: 6.0,
        projectile_speed: 0.0,
        targets: 8,
        evolution: EvolutionSpec {
            kind: E::OrbitalAnnihilator,
            name_en: "Orbital Annihilator",
            name_zh: "轨道歼星炮",
            damage_permille: 1_400,
            radius_permille: 2_000,
            bonus_targets: 2,
            description: "Doubles laser width and adds two linked side beams; kills extend beam duration, and the penetrating beam clears prism shields.",
        },
    },
    WeaponSpec {
        id: I::W04HomingMissile,
        name_en: "Homing Missile",
        name_zh: "追踪导弹",
        unlock_level: 20,
        element_mask: TH,
        role: R::Precision,
        action: A::HomingMissile,
        base_damage: 330.0,
        cooldown_ticks: 96,
        range: 700.0,
        radius: 26.0,
        projectile_speed: 310.0,
        targets: 3,
        evolution: EvolutionSpec {
            kind: E::CruiseCluster,
            name_en: "Cruise Cluster",
            name_zh: "巡航集束弹",
            damage_permille: 1_300,
            radius_permille: 1_250,
            bonus_targets: 4,
            description: "A parent hit splits into four bounded homing sub-missiles; broken Bosses take a precision bonus.",
        },
    },
    WeaponSpec {
        id: I::W05Drones,
        name_en: "Orbit Drones",
        name_zh: "星环浮游炮",
        unlock_level: 30,
        element_mask: RA,
        role: R::Escort,
        action: A::OrbitDrones,
        base_damage: 82.0,
        cooldown_ticks: 30,
        range: 130.0,
        radius: 34.0,
        projectile_speed: 450.0,
        targets: 4,
        evolution: EvolutionSpec {
            kind: E::StarHaloArray,
            name_en: "Star Halo Array",
            name_zh: "星环浮游阵列",
            damage_permille: 1_300,
            radius_permille: 1_350,
            bonus_targets: 4,
            description: "Drones double to eight, form crossing beams and intercept nearby hostile orbs.",
        },
    },
    WeaponSpec {
        id: I::W06Vanguard,
        name_en: "Vanguard Skirmisher",
        name_zh: "先锋狙击机",
        unlock_level: 40,
        element_mask: VO,
        role: R::Support,
        action: A::VanguardStrike,
        base_damage: 560.0,
        cooldown_ticks: 108,
        range: 760.0,
        radius: 16.0,
        projectile_speed: 720.0,
        targets: 1,
        evolution: EvolutionSpec {
            kind: E::PhantomDecapitation,
            name_en: "Phantom Decapitation Wing",
            name_zh: "幽灵斩首中队",
            damage_permille: 1_500,
            radius_permille: 1_100,
            bonus_targets: 1,
            description: "Glides to support a high-threat target; a confirmed kill refreshes the strike and calls a lightning column.",
        },
    },
];

#[cfg(test)]
mod tests {
    use super::SPECS;
    use crate::{WeaponAction, WeaponId, WeaponRole};

    #[test]
    fn group_profiles_cover_six_different_combat_roles_and_evolutions() {
        let actions = SPECS.map(|spec| spec.action);
        let evolutions = SPECS.map(|spec| spec.evolution.kind);
        for index in 0..6 {
            assert_eq!(SPECS[index].id, WeaponId::ALL[index]);
            assert!(SPECS[index].is_valid());
            assert!(!actions[index + 1..].contains(&actions[index]));
            assert!(!evolutions[index + 1..].contains(&evolutions[index]));
        }
        assert_eq!(SPECS[0].action, WeaponAction::Ricochet);
        assert_eq!(SPECS[0].role, WeaponRole::Ricochet);
    }

    #[test]
    fn w1_evolution_explicitly_preserves_eternal_unlimited_ricochets() {
        let ricochet = SPECS[0];
        assert_eq!(ricochet.projectile_speed, 680.0);
        assert_eq!(ricochet.evolution.bonus_targets, 1);
        assert!(ricochet.evolution.description.contains("uncapped"));
        assert!(ricochet.evolution.description.contains("Eternal"));
    }

    #[test]
    fn w3_evolution_description_matches_its_beam_upgrade() {
        let description = SPECS[2].evolution.description;
        assert!(description.contains("Doubles laser width"));
        assert!(description.contains("two linked side beams"));
        assert!(description.contains("kills extend beam duration"));
    }

    #[test]
    fn early_weapon_profiles_keep_shared_encounter_output_in_a_comparable_band() {
        // These values are tuned from the fixed-squad live-combat balance
        // encounter; W1 remains unchanged because its unlimited ricochet
        // behavior is a protected design contract.
        assert_eq!(SPECS[0].base_damage, 12.0);
        assert_eq!(SPECS[1].base_damage, 180.0);
        assert_eq!(SPECS[2].base_damage, 120.0);
        assert!((320.0..=340.0).contains(&SPECS[3].base_damage));
        assert_eq!(SPECS[4].base_damage, 82.0);
        assert_eq!(SPECS[5].base_damage, 560.0);
    }
}
