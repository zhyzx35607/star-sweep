use crate::specs::{
    BossSpec, FormationSpec, SectorSpec, VirusSpec, BOSS_SPECS, FORMATION_SPECS, SECTOR_SPECS,
    VIRUS_UNLOCK_SPEC,
};
use crate::{validate_weapon_catalog, WeaponCatalogError};
use crate::{BossId, FormationFamily, FormationId, SectorId, VirusId};

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Catalog {
    Viruses,
    Bosses,
    Sectors,
    Formations,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidationError {
    InvalidWeaponCatalog(WeaponCatalogError),
    WrongCount {
        catalog: Catalog,
        expected: usize,
        actual: usize,
    },
    EmptyField {
        catalog: Catalog,
        id: &'static str,
        field: &'static str,
    },
    DuplicateId {
        catalog: Catalog,
        id: &'static str,
    },
    DuplicateValue {
        catalog: Catalog,
        field: &'static str,
        value: &'static str,
    },
    InvalidIdOrder {
        catalog: Catalog,
        index: usize,
        expected: &'static str,
        actual: &'static str,
    },
    InvalidUnlockLevel {
        catalog: Catalog,
        index: usize,
        expected: u16,
        actual: u16,
    },
    InvalidReference {
        catalog: Catalog,
        index: usize,
        field: &'static str,
        expected: &'static str,
        actual: &'static str,
    },
    InvalidColor {
        catalog: Catalog,
        id: &'static str,
        field: &'static str,
        value: &'static str,
    },
    InvalidSectorRange {
        index: usize,
        expected_first: u16,
        actual_first: u16,
        expected_last: Option<u16>,
        actual_last: Option<u16>,
    },
    InvalidFormationVariant {
        id: &'static str,
        actual: u8,
    },
    IncompleteFormationFamily {
        family: FormationFamily,
        expected: usize,
        actual: usize,
    },
}

/// Validates the built-in M0 catalogs and their cross-catalog invariants.
pub fn validate_static_content() -> Result<(), ValidationError> {
    validate_content_records(
        &VIRUS_UNLOCK_SPEC,
        &BOSS_SPECS,
        &SECTOR_SPECS,
        &FORMATION_SPECS,
    )?;
    validate_weapon_catalog().map_err(ValidationError::InvalidWeaponCatalog)
}

/// Validates catalog data, including canonical P2-C order and complete family coverage.
pub fn validate_content_records(
    viruses: &[VirusSpec],
    bosses: &[BossSpec],
    sectors: &[SectorSpec],
    formations: &[FormationSpec],
) -> Result<(), ValidationError> {
    require_count(Catalog::Viruses, 21, viruses.len())?;
    require_count(Catalog::Bosses, 20, bosses.len())?;
    require_count(Catalog::Sectors, 6, sectors.len())?;
    require_count(Catalog::Formations, 36, formations.len())?;

    validate_viruses(viruses)?;
    validate_sectors(sectors)?;
    validate_bosses(bosses, sectors)?;
    validate_formations(formations)?;
    Ok(())
}

fn require_count(catalog: Catalog, expected: usize, actual: usize) -> Result<(), ValidationError> {
    if actual == expected {
        Ok(())
    } else {
        Err(ValidationError::WrongCount {
            catalog,
            expected,
            actual,
        })
    }
}

fn validate_viruses(viruses: &[VirusSpec]) -> Result<(), ValidationError> {
    for (index, spec) in viruses.iter().enumerate() {
        let id = spec.id.as_str();
        ensure_nonempty(
            Catalog::Viruses,
            id,
            "display_name_zh",
            spec.display_name_zh,
        )?;
        ensure_nonempty(Catalog::Viruses, id, "role", spec.role.as_str())?;
        ensure_nonempty(Catalog::Viruses, id, "accent_hex", spec.accent_hex)?;
        ensure_color(Catalog::Viruses, id, "accent_hex", spec.accent_hex)?;
        ensure_unique_id(
            Catalog::Viruses,
            id,
            viruses[..index].iter().map(|previous| previous.id.as_str()),
        )?;
        ensure_unique_value(
            Catalog::Viruses,
            "display_name_zh",
            spec.display_name_zh,
            viruses[..index]
                .iter()
                .map(|previous| previous.display_name_zh),
        )?;

        let expected_id = VirusId::ALL[index];
        if spec.id != expected_id {
            return Err(ValidationError::InvalidIdOrder {
                catalog: Catalog::Viruses,
                index,
                expected: expected_id.as_str(),
                actual: id,
            });
        }

        let expected_level = if index == 0 { 1 } else { 5 * index as u16 };
        if spec.unlock_level != expected_level {
            return Err(ValidationError::InvalidUnlockLevel {
                catalog: Catalog::Viruses,
                index,
                expected: expected_level,
                actual: spec.unlock_level,
            });
        }
    }
    Ok(())
}

fn validate_bosses(bosses: &[BossSpec], sectors: &[SectorSpec]) -> Result<(), ValidationError> {
    for (index, spec) in bosses.iter().enumerate() {
        let id = spec.id.as_str();
        ensure_nonempty(Catalog::Bosses, id, "code", spec.code)?;
        ensure_nonempty(Catalog::Bosses, id, "title_zh", spec.title_zh)?;
        ensure_nonempty(Catalog::Bosses, id, "virus", spec.virus.as_str())?;
        ensure_nonempty(Catalog::Bosses, id, "sector", spec.sector.as_str())?;
        ensure_unique_id(
            Catalog::Bosses,
            id,
            bosses[..index].iter().map(|previous| previous.id.as_str()),
        )?;
        ensure_unique_value(
            Catalog::Bosses,
            "code",
            spec.code,
            bosses[..index].iter().map(|previous| previous.code),
        )?;
        ensure_unique_value(
            Catalog::Bosses,
            "title_zh",
            spec.title_zh,
            bosses[..index].iter().map(|previous| previous.title_zh),
        )?;

        let expected_id = BossId::ALL[index];
        if spec.id != expected_id {
            return Err(ValidationError::InvalidIdOrder {
                catalog: Catalog::Bosses,
                index,
                expected: expected_id.as_str(),
                actual: id,
            });
        }

        let expected_virus = VirusId::ALL[index + 1];
        if spec.virus != expected_virus {
            return Err(ValidationError::InvalidReference {
                catalog: Catalog::Bosses,
                index,
                field: "virus",
                expected: expected_virus.as_str(),
                actual: spec.virus.as_str(),
            });
        }

        let expected_level = 5 * (index as u16 + 1);
        if spec.unlock_level != expected_level {
            return Err(ValidationError::InvalidUnlockLevel {
                catalog: Catalog::Bosses,
                index,
                expected: expected_level,
                actual: spec.unlock_level,
            });
        }

        let expected_sector = sector_for_level_in(sectors, spec.unlock_level)
            .expect("validated sector ranges cover all campaign levels")
            .id;
        if spec.sector != expected_sector {
            return Err(ValidationError::InvalidReference {
                catalog: Catalog::Bosses,
                index,
                field: "sector",
                expected: expected_sector.as_str(),
                actual: spec.sector.as_str(),
            });
        }
    }
    Ok(())
}

fn validate_sectors(sectors: &[SectorSpec]) -> Result<(), ValidationError> {
    for (index, spec) in sectors.iter().enumerate() {
        let id = spec.id.as_str();
        ensure_nonempty(Catalog::Sectors, id, "name_en", spec.name_en)?;
        ensure_nonempty(Catalog::Sectors, id, "name_zh", spec.name_zh)?;
        ensure_nonempty(Catalog::Sectors, id, "palette_hex", spec.palette_hex)?;
        ensure_nonempty(Catalog::Sectors, id, "motif_en", spec.motif_en)?;
        ensure_color(Catalog::Sectors, id, "palette_hex", spec.palette_hex)?;
        ensure_unique_id(
            Catalog::Sectors,
            id,
            sectors[..index].iter().map(|previous| previous.id.as_str()),
        )?;
        ensure_unique_value(
            Catalog::Sectors,
            "name_en",
            spec.name_en,
            sectors[..index].iter().map(|previous| previous.name_en),
        )?;
        ensure_unique_value(
            Catalog::Sectors,
            "name_zh",
            spec.name_zh,
            sectors[..index].iter().map(|previous| previous.name_zh),
        )?;

        let expected_id = SectorId::ALL[index];
        if spec.id != expected_id {
            return Err(ValidationError::InvalidIdOrder {
                catalog: Catalog::Sectors,
                index,
                expected: expected_id.as_str(),
                actual: id,
            });
        }

        let expected_first = 1 + (index as u16 * 50);
        let expected_last = if index == 5 {
            None
        } else {
            Some(expected_first + 49)
        };
        if spec.first_level != expected_first || spec.last_level != expected_last {
            return Err(ValidationError::InvalidSectorRange {
                index,
                expected_first,
                actual_first: spec.first_level,
                expected_last,
                actual_last: spec.last_level,
            });
        }
    }
    Ok(())
}

fn validate_formations(formations: &[FormationSpec]) -> Result<(), ValidationError> {
    let mut family_counts = [0_usize; 6];
    let mut family_variants = [[false; 6]; 6];

    for (index, spec) in formations.iter().enumerate() {
        let id = spec.id.as_str();
        ensure_nonempty(Catalog::Formations, id, "name_en", spec.name_en)?;
        ensure_nonempty(Catalog::Formations, id, "name_zh", spec.name_zh)?;
        ensure_nonempty(Catalog::Formations, id, "family", spec.family.as_str())?;
        ensure_unique_id(
            Catalog::Formations,
            id,
            formations[..index]
                .iter()
                .map(|previous| previous.id.as_str()),
        )?;
        ensure_unique_value(
            Catalog::Formations,
            "name_en",
            spec.name_en,
            formations[..index].iter().map(|previous| previous.name_en),
        )?;
        ensure_unique_value(
            Catalog::Formations,
            "name_zh",
            spec.name_zh,
            formations[..index].iter().map(|previous| previous.name_zh),
        )?;
        if !FormationId::ALL.contains(&spec.id) {
            return Err(ValidationError::InvalidReference {
                catalog: Catalog::Formations,
                index,
                field: "id",
                expected: "a registered formation id",
                actual: id,
            });
        }

        if !(1..=6).contains(&spec.variant) {
            return Err(ValidationError::InvalidFormationVariant {
                id,
                actual: spec.variant,
            });
        }

        let family_index = FormationFamily::ALL
            .iter()
            .position(|family| *family == spec.family)
            .expect("formation family is a closed enum");
        let variant_index = usize::from(spec.variant - 1);
        if family_variants[family_index][variant_index] {
            return Err(ValidationError::DuplicateValue {
                catalog: Catalog::Formations,
                field: "family_variant",
                value: spec.family.as_str(),
            });
        }
        family_variants[family_index][variant_index] = true;
        family_counts[family_index] += 1;
    }

    for (index, family) in FormationFamily::ALL.iter().copied().enumerate() {
        if family_counts[index] != 6 || family_variants[index].iter().any(|present| !present) {
            return Err(ValidationError::IncompleteFormationFamily {
                family,
                expected: 6,
                actual: family_counts[index],
            });
        }
    }

    Ok(())
}

fn sector_for_level_in(sectors: &[SectorSpec], level: u16) -> Option<&SectorSpec> {
    sectors
        .iter()
        .find(|spec| level >= spec.first_level && spec.last_level.is_none_or(|last| level <= last))
}

fn ensure_nonempty(
    catalog: Catalog,
    id: &'static str,
    field: &'static str,
    value: &str,
) -> Result<(), ValidationError> {
    if value.trim().is_empty() {
        Err(ValidationError::EmptyField { catalog, id, field })
    } else {
        Ok(())
    }
}

fn ensure_unique_id<'a>(
    catalog: Catalog,
    id: &'static str,
    earlier_ids: impl Iterator<Item = &'a str>,
) -> Result<(), ValidationError> {
    if earlier_ids.into_iter().any(|previous| previous == id) {
        Err(ValidationError::DuplicateId { catalog, id })
    } else {
        Ok(())
    }
}

fn ensure_unique_value<'a>(
    catalog: Catalog,
    field: &'static str,
    value: &'static str,
    earlier_values: impl Iterator<Item = &'a str>,
) -> Result<(), ValidationError> {
    if earlier_values.into_iter().any(|previous| previous == value) {
        Err(ValidationError::DuplicateValue {
            catalog,
            field,
            value,
        })
    } else {
        Ok(())
    }
}

fn ensure_color(
    catalog: Catalog,
    id: &'static str,
    field: &'static str,
    value: &'static str,
) -> Result<(), ValidationError> {
    let bytes = value.as_bytes();
    if bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(u8::is_ascii_hexdigit) {
        Ok(())
    } else {
        Err(ValidationError::InvalidColor {
            catalog,
            id,
            field,
            value,
        })
    }
}
