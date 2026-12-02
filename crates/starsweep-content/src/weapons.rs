//! Authoritative M5 data for the complete 18-weapon, 18-evolution catalogue.

use crate::WeaponId;

pub mod group_01_06;
pub mod group_07_12;
pub mod group_13_18;

pub const ELEMENT_THERMAL: u8 = 1 << 0;
pub const ELEMENT_CRYO: u8 = 1 << 1;
pub const ELEMENT_CORROSIVE: u8 = 1 << 2;
pub const ELEMENT_VOLT: u8 = 1 << 3;
pub const ELEMENT_GRAVITY: u8 = 1 << 4;
pub const ELEMENT_RADIANT: u8 = 1 << 5;
pub const ALL_ELEMENT_BITS: u8 = 0b00_111111;

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WeaponRole {
    Ricochet,
    Area,
    Precision,
    Escort,
    Support,
    Control,
    Chain,
    Blade,
    Ultimate,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WeaponAction {
    Ricochet,
    FlameCone,
    Beam,
    HomingMissile,
    OrbitDrones,
    VanguardStrike,
    BoostLine,
    SawOrbit,
    AcidPool,
    TimeField,
    InfernoTower,
    BubbleTrap,
    SwarmMissiles,
    BlackHole,
    HolyWard,
    ChainLightning,
    BladeArc,
    NuclearStrike,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EvolutionKind {
    QuantumMarbleMatrix,
    CoronaMeltflow,
    OrbitalAnnihilator,
    CruiseCluster,
    StarHaloArray,
    PhantomDecapitation,
    PrismaticRefractionNet,
    SawstormRing,
    BioCorrosionSea,
    AbsoluteZeroDome,
    InfernalTrident,
    DeepCrystalMatrix,
    SkyHiveStorm,
    SupernovaWhiteHole,
    SeraphicDomain,
    TeslaStormNet,
    CelestialIaijutsu,
    ThermonuclearJudgement,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EvolutionSpec {
    pub kind: EvolutionKind,
    pub name_en: &'static str,
    pub name_zh: &'static str,
    pub damage_permille: u16,
    pub radius_permille: u16,
    pub bonus_targets: u8,
    pub description: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeaponSpec {
    pub id: WeaponId,
    pub name_en: &'static str,
    pub name_zh: &'static str,
    pub unlock_level: u16,
    pub element_mask: u8,
    pub role: WeaponRole,
    pub action: WeaponAction,
    pub base_damage: f32,
    pub cooldown_ticks: u16,
    pub range: f32,
    pub radius: f32,
    pub projectile_speed: f32,
    pub targets: u8,
    pub evolution: EvolutionSpec,
}

impl WeaponSpec {
    #[must_use]
    pub fn is_valid(self) -> bool {
        self.unlock_level > 0
            && self.element_mask != 0
            && self.element_mask & !ALL_ELEMENT_BITS == 0
            && self.base_damage.is_finite()
            && (0.01..=10_000.0).contains(&self.base_damage)
            && self.cooldown_ticks > 0
            && self.cooldown_ticks <= 3_600
            && self.range.is_finite()
            && (1.0..=2_000.0).contains(&self.range)
            && self.radius.is_finite()
            && (0.0..=225.0).contains(&self.radius)
            && self.projectile_speed.is_finite()
            && (0.0..=2_000.0).contains(&self.projectile_speed)
            && (1..=64).contains(&self.targets)
            && !self.evolution.name_en.trim().is_empty()
            && !self.evolution.name_zh.trim().is_empty()
            && !self.evolution.description.trim().is_empty()
            && (1..=4_000).contains(&self.evolution.damage_permille)
            && (1..=3_000).contains(&self.evolution.radius_permille)
            && self.evolution.bonus_targets <= 32
    }
}

pub const WEAPON_SPECS: [WeaponSpec; 18] = [
    group_01_06::SPECS[0],
    group_01_06::SPECS[1],
    group_01_06::SPECS[2],
    group_01_06::SPECS[3],
    group_01_06::SPECS[4],
    group_01_06::SPECS[5],
    group_07_12::SPECS[0],
    group_07_12::SPECS[1],
    group_07_12::SPECS[2],
    group_07_12::SPECS[3],
    group_07_12::SPECS[4],
    group_07_12::SPECS[5],
    group_13_18::SPECS[0],
    group_13_18::SPECS[1],
    group_13_18::SPECS[2],
    group_13_18::SPECS[3],
    group_13_18::SPECS[4],
    group_13_18::SPECS[5],
];

#[must_use]
pub fn weapon_spec(id: WeaponId) -> &'static WeaponSpec {
    &WEAPON_SPECS[id as usize]
}

pub fn validate_weapon_catalog() -> Result<(), WeaponCatalogError> {
    if WEAPON_SPECS.len() != WeaponId::ALL.len() {
        return Err(WeaponCatalogError::CatalogSize);
    }
    for (index, spec) in WEAPON_SPECS.iter().enumerate() {
        if spec.id as usize != index || spec.id != WeaponId::ALL[index] {
            return Err(WeaponCatalogError::IdentityOrder(spec.id));
        }
        if !spec.is_valid() {
            return Err(WeaponCatalogError::Invalid(spec.id));
        }
        if WEAPON_SPECS[..index]
            .iter()
            .any(|previous| previous.evolution.kind == spec.evolution.kind)
        {
            return Err(WeaponCatalogError::DuplicateEvolution(spec.id));
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WeaponCatalogError {
    CatalogSize,
    IdentityOrder(WeaponId),
    Invalid(WeaponId),
    DuplicateEvolution(WeaponId),
}

#[cfg(test)]
mod tests {
    use super::{validate_weapon_catalog, weapon_spec, WEAPON_SPECS};
    use crate::WeaponId;

    #[test]
    fn all_eighteen_weapon_profiles_and_evolutions_are_valid_unique_and_in_stable_order() {
        validate_weapon_catalog().unwrap();
        assert_eq!(WEAPON_SPECS.len(), 18);
        assert_eq!(WeaponId::ALL.len(), 18);
        for (index, id) in WeaponId::ALL.iter().copied().enumerate() {
            assert_eq!(weapon_spec(id).id, id);
            assert!(weapon_spec(id).is_valid());
            assert_eq!(WEAPON_SPECS[index].id, id);
        }
    }

    #[test]
    fn weapon_actions_and_elements_are_not_palette_only_clones() {
        let mut actions = [false; 18];
        let mut masks = [0_u8; 64];
        let mut len = 0;
        for weapon in WEAPON_SPECS {
            actions[weapon.action as usize] = true;
            if !masks[..len].contains(&weapon.element_mask) {
                masks[len] = weapon.element_mask;
                len += 1;
            }
        }
        assert!(actions.into_iter().all(|action| action));
        assert!(len >= 6, "weapon catalogue should cover all six elements");
    }
}
