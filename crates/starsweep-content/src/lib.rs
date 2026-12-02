//! Stable, dependency-free identifiers and validated static content for StarSweep.
//!
//! M0 owns identity, unlock order, sector metadata, and formation catalogs. Detailed
//! virus abilities and all Boss phase choreography belong to the later M2/M4 crates.

mod ids;
mod specs;
mod validation;
mod weapons;

pub use ids::{BossId, FormationFamily, FormationId, SectorId, VirusId, VirusRole, WeaponId};
pub use specs::VIRUS_UNLOCK_SPEC as VIRUS_SPECS;
pub use specs::{
    boss_at_level, boss_spec, formation_spec, sector_for_level, sector_spec, virus_spec, BossSpec,
    FormationSpec, SectorSpec, VirusSpec, BOSS_SPECS, FORMATION_SPECS, SECTOR_SPECS,
    VIRUS_UNLOCK_SPEC,
};
pub use validation::{validate_content_records, validate_static_content, Catalog, ValidationError};
pub use weapons::{
    validate_weapon_catalog, weapon_spec, EvolutionKind, EvolutionSpec, WeaponAction,
    WeaponCatalogError, WeaponRole, WeaponSpec, ALL_ELEMENT_BITS, ELEMENT_CORROSIVE, ELEMENT_CRYO,
    ELEMENT_GRAVITY, ELEMENT_RADIANT, ELEMENT_THERMAL, ELEMENT_VOLT, WEAPON_SPECS,
};

#[cfg(test)]
mod tests;
