//! Authored cross-weapon fusion matrix. Pair lookup is order independent.

use starsweep_content::WeaponId;

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FusionId {
    ArcBallLightning,
    EternalPrismArray,
    VolatileMelt,
    CrossBladeVerdict,
    SaturationCommand,
    HunterMarkNetwork,
    HolySawBastion,
    GravitationalPrison,
    MeltArmorRay,
    ThunderCrystalChain,
    OrbitalSlingshot,
    NuclearWinter,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FusionEffect {
    ArcBetweenRicochets,
    ResetRicochetFalloff,
    IgniteAcidPool,
    CrossBeamsOnBladeArc,
    MarkForSwarmFocus,
    DetonateHunterMark,
    ClearOrbsAndExtendSaw,
    AmplifyOverlappingGravityFields,
    DoubleInfernoHeat,
    ChargeBubbleWithLightning,
    AccelerateRicochetAroundHole,
    NuclearTimeDilation,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FusionSpec {
    pub id: FusionId,
    pub first: WeaponId,
    pub second: WeaponId,
    pub name_en: &'static str,
    pub name_zh: &'static str,
    pub damage_permille: u16,
    pub radius: f32,
    pub duration_ticks: u16,
    pub effect: FusionEffect,
}

impl FusionId {
    #[must_use]
    pub const fn trigger_weapon(self) -> WeaponId {
        match fusion_spec(self).effect {
            FusionEffect::CrossBeamsOnBladeArc => WeaponId::W17Blade,
            FusionEffect::DetonateHunterMark => WeaponId::W06Vanguard,
            FusionEffect::ChargeBubbleWithLightning => WeaponId::W16ChainLightning,
            _ => fusion_spec(self).first,
        }
    }

    #[must_use]
    pub const fn partner(self) -> WeaponId {
        fusion_spec(self).second
    }
}

pub const WEAPON_FUSIONS: [FusionSpec; 12] = [
    FusionSpec {
        id: FusionId::ArcBallLightning,
        first: WeaponId::W01Ricochet,
        second: WeaponId::W16ChainLightning,
        name_en: "Arc Ball Lightning Field",
        name_zh: "电弧弹球场",
        damage_permille: 650,
        radius: 110.0,
        duration_ticks: 72,
        effect: FusionEffect::ArcBetweenRicochets,
    },
    FusionSpec {
        id: FusionId::EternalPrismArray,
        first: WeaponId::W01Ricochet,
        second: WeaponId::W07BoostLine,
        name_en: "Eternal Prism Array",
        name_zh: "永动棱镜阵",
        damage_permille: 1_000,
        radius: 56.0,
        duration_ticks: 120,
        effect: FusionEffect::ResetRicochetFalloff,
    },
    FusionSpec {
        id: FusionId::VolatileMelt,
        first: WeaponId::W02Flame,
        second: WeaponId::W09Acid,
        name_en: "Volatile Melt",
        name_zh: "焦熔剧毒爆",
        damage_permille: 1_450,
        radius: 112.0,
        duration_ticks: 54,
        effect: FusionEffect::IgniteAcidPool,
    },
    FusionSpec {
        id: FusionId::CrossBladeVerdict,
        first: WeaponId::W03Laser,
        second: WeaponId::W17Blade,
        name_en: "Cross-Blade Verdict",
        name_zh: "光刃十字裁决",
        damage_permille: 1_600,
        radius: 36.0,
        duration_ticks: 12,
        effect: FusionEffect::CrossBeamsOnBladeArc,
    },
    FusionSpec {
        id: FusionId::SaturationCommand,
        first: WeaponId::W04HomingMissile,
        second: WeaponId::W13Swarm,
        name_en: "Saturation Strike Command",
        name_zh: "饱和打击指挥链",
        damage_permille: 1_400,
        radius: 82.0,
        duration_ticks: 90,
        effect: FusionEffect::MarkForSwarmFocus,
    },
    FusionSpec {
        id: FusionId::HunterMarkNetwork,
        first: WeaponId::W05Drones,
        second: WeaponId::W06Vanguard,
        name_en: "Hunter Mark Network",
        name_zh: "猎杀蜂群网络",
        damage_permille: 1_650,
        radius: 64.0,
        duration_ticks: 96,
        effect: FusionEffect::DetonateHunterMark,
    },
    FusionSpec {
        id: FusionId::HolySawBastion,
        first: WeaponId::W08Saw,
        second: WeaponId::W15HolyWard,
        name_en: "Holy Saw Bastion",
        name_zh: "神圣锯刃壁垒",
        damage_permille: 1_300,
        radius: 104.0,
        duration_ticks: 42,
        effect: FusionEffect::ClearOrbsAndExtendSaw,
    },
    FusionSpec {
        id: FusionId::GravitationalPrison,
        first: WeaponId::W10TimeField,
        second: WeaponId::W14BlackHole,
        name_en: "Gravitational Prison",
        name_zh: "引力奇点监狱",
        damage_permille: 900,
        radius: 180.0,
        duration_ticks: 150,
        effect: FusionEffect::AmplifyOverlappingGravityFields,
    },
    FusionSpec {
        id: FusionId::MeltArmorRay,
        first: WeaponId::W11Inferno,
        second: WeaponId::W09Acid,
        name_en: "Melt Armor Ray",
        name_zh: "熔甲穿透射线",
        damage_permille: 1_500,
        radius: 18.0,
        duration_ticks: 120,
        effect: FusionEffect::DoubleInfernoHeat,
    },
    FusionSpec {
        id: FusionId::ThunderCrystalChain,
        first: WeaponId::W12Bubble,
        second: WeaponId::W16ChainLightning,
        name_en: "Thunder Crystal Chain",
        name_zh: "雷爆晶泡链",
        damage_permille: 1_300,
        radius: 96.0,
        duration_ticks: 36,
        effect: FusionEffect::ChargeBubbleWithLightning,
    },
    FusionSpec {
        id: FusionId::OrbitalSlingshot,
        first: WeaponId::W14BlackHole,
        second: WeaponId::W01Ricochet,
        name_en: "Orbital Marble Slingshot",
        name_zh: "轨道弹球加速器",
        damage_permille: 1_250,
        radius: 132.0,
        duration_ticks: 180,
        effect: FusionEffect::AccelerateRicochetAroundHole,
    },
    FusionSpec {
        id: FusionId::NuclearWinter,
        first: WeaponId::W18Nuke,
        second: WeaponId::W10TimeField,
        name_en: "Nuclear Winter",
        name_zh: "时停核冬降临",
        damage_permille: 1_500,
        radius: 180.0,
        duration_ticks: 300,
        effect: FusionEffect::NuclearTimeDilation,
    },
];

#[must_use]
pub const fn fusion_spec(id: FusionId) -> &'static FusionSpec {
    &WEAPON_FUSIONS[id as usize]
}

#[must_use]
pub fn fusion_for(first: WeaponId, second: WeaponId) -> Option<FusionId> {
    WEAPON_FUSIONS
        .iter()
        .find(|fusion| {
            (fusion.first == first && fusion.second == second)
                || (fusion.first == second && fusion.second == first)
        })
        .map(|fusion| fusion.id)
}

#[cfg(test)]
mod tests {
    use super::{fusion_for, fusion_spec, FusionEffect, FusionId, WEAPON_FUSIONS};
    use starsweep_content::WeaponId;

    #[test]
    fn all_twelve_fusions_are_unique_bounded_and_match_in_both_orders() {
        assert_eq!(WEAPON_FUSIONS.len(), 12);
        for (index, fusion) in WEAPON_FUSIONS.iter().enumerate() {
            assert_eq!(fusion.id as usize, index);
            assert_ne!(fusion.first, fusion.second);
            assert_eq!(fusion_for(fusion.first, fusion.second), Some(fusion.id));
            assert_eq!(fusion_for(fusion.second, fusion.first), Some(fusion.id));
            assert!(!fusion.name_en.trim().is_empty());
            assert!(!fusion.name_zh.trim().is_empty());
            assert!(fusion.damage_permille > 0 && fusion.damage_permille <= 2_000);
            assert!(fusion.radius > 0.0 && fusion.radius <= 180.0);
            assert!(fusion.duration_ticks > 0 && fusion.duration_ticks <= 600);
            assert!(!WEAPON_FUSIONS[..index].iter().any(|previous| {
                previous.first == fusion.first && previous.second == fusion.second
                    || previous.first == fusion.second && previous.second == fusion.first
            }));
        }
    }

    #[test]
    fn all_fusion_effects_are_distinct_and_only_catalog_pairs_match() {
        let effects = WEAPON_FUSIONS.map(|fusion| fusion.effect);
        for index in 0..effects.len() {
            assert!(!effects[index + 1..].contains(&effects[index]));
        }
        assert_eq!(
            fusion_spec(FusionId::ArcBallLightning).first,
            WeaponId::W01Ricochet
        );
        assert_eq!(
            fusion_for(WeaponId::W03Laser, WeaponId::W04HomingMissile),
            None
        );
        assert_eq!(effects.len(), 12);
        assert!(matches!(effects[1], FusionEffect::ResetRicochetFalloff));
    }

    #[test]
    fn timing_sensitive_fusions_trigger_on_the_weapon_that_performs_the_interaction() {
        assert_eq!(
            FusionId::CrossBladeVerdict.trigger_weapon(),
            WeaponId::W17Blade
        );
        assert_eq!(
            FusionId::HunterMarkNetwork.trigger_weapon(),
            WeaponId::W06Vanguard
        );
        assert_eq!(
            FusionId::ThunderCrystalChain.trigger_weapon(),
            WeaponId::W16ChainLightning
        );
    }
}
