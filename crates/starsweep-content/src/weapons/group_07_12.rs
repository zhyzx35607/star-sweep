use super::{
    EvolutionKind as E, EvolutionSpec, WeaponAction as A, WeaponId as I, WeaponRole as R,
    WeaponSpec, ELEMENT_CORROSIVE as CO, ELEMENT_CRYO as CR, ELEMENT_GRAVITY as GR,
    ELEMENT_RADIANT as RA, ELEMENT_THERMAL as TH,
};

pub const SPECS: [WeaponSpec; 6] = [
    WeaponSpec {
        id: I::W07BoostLine,
        name_en: "Twin Boost Line",
        name_zh: "双联增幅线",
        unlock_level: 50,
        element_mask: RA,
        role: R::Support,
        action: A::BoostLine,
        base_damage: 8.0,
        cooldown_ticks: 240,
        range: 600.0,
        radius: 28.0,
        projectile_speed: 0.0,
        targets: 8,
        evolution: EvolutionSpec {
            kind: E::PrismaticRefractionNet,
            name_en: "Prismatic Refraction Net",
            name_zh: "光棱折射网",
            damage_permille: 1_400,
            radius_permille: 1_500,
            bonus_targets: 2,
            description: "Two independent boost gates amplify player and allied primary fire; shots crossing both gates split.",
        },
    },
    WeaponSpec {
        id: I::W08Saw,
        name_en: "Orbiting Saw",
        name_zh: "电锯切割器",
        unlock_level: 60,
        element_mask: TH,
        role: R::Area,
        action: A::SawOrbit,
        // Raise the evolved saw's per-cut payload into the live-combat band
        // while preserving its orbit cadence and three-saw identity.
        base_damage: 120.0,
        cooldown_ticks: 42,
        range: 128.0,
        radius: 48.0,
        projectile_speed: 360.0,
        targets: 8,
        evolution: EvolutionSpec {
            kind: E::SawstormRing,
            name_en: "Sawstorm Ring",
            name_zh: "链锯风暴环",
            damage_permille: 1_300,
            radius_permille: 1_600,
            bonus_targets: 3,
            description: "Three powered saws orbit the ship, cut ordinary enemy orbs and throw return blades as combo rises.",
        },
    },
    WeaponSpec {
        id: I::W09Acid,
        name_en: "Corrosive Mortar",
        name_zh: "酸液喷射器",
        unlock_level: 70,
        element_mask: CO,
        role: R::Area,
        action: A::AcidPool,
        // Lift the long-cooldown mortar into the shared-encounter DPS band;
        // its persistent area and corrosion hooks stay unchanged.
        base_damage: 90.0,
        cooldown_ticks: 120,
        range: 420.0,
        radius: 68.0,
        projectile_speed: 250.0,
        targets: 8,
        evolution: EvolutionSpec {
            kind: E::BioCorrosionSea,
            name_en: "Bio-Corrosion Sea",
            name_zh: "生化融甲海",
            damage_permille: 1_350,
            radius_permille: 1_400,
            bonus_targets: 4,
            description: "Corrosive pools merge and grow within bounded radii; wounds deal 2.5x shield damage, reduce healing by 70% and increase damage from all sources. Defeated targets release infectious acid clouds.",
        },
    },
    WeaponSpec {
        id: I::W10TimeField,
        name_en: "Time Dilation Dome",
        name_zh: "时间缓滞场",
        unlock_level: 80,
        element_mask: CR,
        role: R::Control,
        action: A::TimeField,
        base_damage: 156.0,
        cooldown_ticks: 300,
        range: 210.0,
        radius: 150.0,
        projectile_speed: 0.0,
        targets: 8,
        evolution: EvolutionSpec {
            kind: E::AbsoluteZeroDome,
            name_en: "Absolute Zero Dome",
            name_zh: "绝对时停穹顶",
            damage_permille: 1_200,
            radius_permille: 1_250,
            bonus_targets: 0,
            description: "Hostile orbs inside slow by eighty-five percent; the evolved 150-tick field echoes thirty-five percent of captured damage as a cryo shatter.",
        },
    },
    WeaponSpec {
        id: I::W11Inferno,
        name_en: "Inferno Tower",
        name_zh: "地狱塔",
        unlock_level: 100,
        element_mask: TH,
        role: R::Precision,
        action: A::InfernoTower,
        // The one-target tower was under the matched squad band; this modest
        // beam increase preserves its precise multi-target identity.
        base_damage: 39.0,
        cooldown_ticks: 60,
        range: 690.0,
        radius: 18.0,
        projectile_speed: 0.0,
        targets: 1,
        evolution: EvolutionSpec {
            kind: E::InfernalTrident,
            name_en: "Infernal Trident",
            name_zh: "炼狱三叉塔",
            damage_permille: 1_250,
            radius_permille: 1_100,
            bonus_targets: 2,
            description: "Shared heat locks up to three durable targets; a kill transfers half of accumulated heat.",
        },
    },
    WeaponSpec {
        id: I::W12Bubble,
        name_en: "Cryo-G Graviton Bubbles",
        name_zh: "引力晶泡机",
        unlock_level: 120,
        element_mask: CR | GR,
        role: R::Control,
        action: A::BubbleTrap,
        base_damage: 296.0,
        cooldown_ticks: 108,
        range: 500.0,
        radius: 54.0,
        projectile_speed: 210.0,
        targets: 6,
        evolution: EvolutionSpec {
            kind: E::DeepCrystalMatrix,
            name_en: "Deep Crystal Matrix",
            name_zh: "深海晶泡矩阵",
            damage_permille: 1_350,
            radius_permille: 1_250,
            bonus_targets: 3,
            description: "Traps normal targets; Boss impacts drain stagger and chained bubbles detonate within a hard 180px radius.",
        },
    },
];

#[cfg(test)]
mod tests {
    use super::SPECS;
    use crate::{EvolutionKind, WeaponAction, WeaponId, WeaponRole};

    #[test]
    fn every_middle_arsenal_profile_has_distinct_action_and_evolution() {
        for (index, weapon) in SPECS.iter().enumerate() {
            assert_eq!(weapon.id, WeaponId::ALL[index + 6]);
            assert!(weapon.is_valid());
            assert!(!SPECS[..index].iter().any(|earlier| {
                earlier.action == weapon.action || earlier.evolution.kind == weapon.evolution.kind
            }));
        }
        assert_eq!(SPECS[0].action, WeaponAction::BoostLine);
        assert_eq!(SPECS[1].action, WeaponAction::SawOrbit);
        assert_eq!(SPECS[2].element_mask, super::CO);
        assert_eq!(SPECS[3].role, WeaponRole::Control);
        assert_eq!(SPECS[4].evolution.kind, EvolutionKind::InfernalTrident);
    }

    #[test]
    fn support_and_control_evolutions_keep_fields_bounded() {
        for weapon in SPECS {
            assert!(weapon.evolution.radius_permille <= 3_000);
            assert!(weapon.evolution.damage_permille <= 4_000);
            assert!(weapon.cooldown_ticks >= 36);
        }
        assert!(SPECS[3].radius <= 180.0);
        assert!(SPECS[5].radius <= 180.0);
    }

    #[test]
    fn saw_and_acid_profiles_keep_the_measured_shared_encounter_budget() {
        assert_eq!(SPECS[1].action, WeaponAction::SawOrbit);
        assert_eq!(SPECS[1].base_damage, 120.0);
        assert_eq!(SPECS[1].targets, 8);
        assert_eq!(SPECS[2].action, WeaponAction::AcidPool);
        assert_eq!(SPECS[2].base_damage, 90.0);
        assert_eq!(SPECS[2].targets, 8);
        assert_eq!(SPECS[3].base_damage, 156.0);
        assert!(SPECS[3].evolution.description.contains("150-tick"));
        assert_eq!(SPECS[4].base_damage, 39.0);
        assert_eq!(SPECS[5].base_damage, 296.0);
    }

    #[test]
    fn w9_description_preserves_corrosion_debuff_and_pool_evolution_details() {
        let description = SPECS[2].evolution.description;
        assert!(description.contains("pools merge"));
        assert!(description.contains("2.5x shield damage"));
        assert!(description.contains("reduce healing by 70%"));
        assert!(description.contains("damage from all sources"));
        assert!(description.contains("infectious acid clouds"));
    }
}
