use std::collections::HashSet;

use crate::{
    boss_at_level, boss_spec, formation_spec, sector_for_level, sector_spec,
    validate_content_records, validate_static_content, virus_spec, BossId, Catalog,
    FormationFamily, FormationId, SectorId, ValidationError, VirusId, BOSS_SPECS, FORMATION_SPECS,
    SECTOR_SPECS, VIRUS_SPECS,
};

const EXPECTED_P2C_ORDER: [&str; 21] = [
    "normal",
    "fast",
    "mid",
    "slow",
    "tadpole",
    "fan",
    "spore",
    "vampire",
    "berserk",
    "explode",
    "charger",
    "magnet",
    "reflector",
    "frost",
    "track",
    "shield",
    "ghost",
    "devourer",
    "healer",
    "split",
    "summoner",
];

#[test]
fn built_in_catalogs_pass_cross_catalog_validation() {
    assert_eq!(validate_static_content(), Ok(()));
}

#[test]
fn virus_catalog_contains_exactly_twenty_one_species() {
    assert_eq!(VIRUS_SPECS.len(), 21);
    assert_eq!(VirusId::ALL.len(), VIRUS_SPECS.len());
}

#[test]
fn virus_order_matches_the_p2c_unlock_sequence() {
    let actual: Vec<_> = VIRUS_SPECS.iter().map(|spec| spec.id.as_str()).collect();
    assert_eq!(actual, EXPECTED_P2C_ORDER);
}

#[test]
fn virus_ids_round_trip_through_their_stable_slugs() {
    for id in VirusId::ALL {
        assert_eq!(VirusId::parse(id.as_str()), Some(*id));
    }
    assert_eq!(VirusId::parse("unknown-virus"), None);
}

#[test]
fn virus_ids_are_unique() {
    let ids: HashSet<_> = VIRUS_SPECS.iter().map(|spec| spec.id.as_str()).collect();
    assert_eq!(ids.len(), VIRUS_SPECS.len());
}

#[test]
fn virus_unlocks_follow_exact_five_level_p2c_steps() {
    let actual: Vec<_> = VIRUS_SPECS.iter().map(|spec| spec.unlock_level).collect();
    assert_eq!(
        actual,
        [1, 5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 85, 90, 95, 100]
    );
}

#[test]
fn every_virus_has_a_name_role_and_valid_accent_color() {
    for spec in VIRUS_SPECS {
        assert!(!spec.display_name_zh.trim().is_empty());
        assert!(!spec.role.as_str().is_empty());
        assert_eq!(spec.accent_hex.len(), 7);
        assert!(spec.accent_hex.starts_with('#'));
        assert!(spec.accent_hex[1..]
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit()));
    }
}

#[test]
fn virus_lookup_covers_every_stable_id() {
    for id in VirusId::ALL {
        assert_eq!(virus_spec(*id).map(|spec| spec.id), Some(*id));
    }
}

#[test]
fn boss_catalog_contains_twenty_distinct_identities() {
    assert_eq!(BOSS_SPECS.len(), 20);
    assert_eq!(BossId::ALL.len(), BOSS_SPECS.len());
    let ids: HashSet<_> = BOSS_SPECS.iter().map(|spec| spec.id.as_str()).collect();
    assert_eq!(ids.len(), 20);
}

#[test]
fn boss_codes_and_titles_are_unique_and_nonempty() {
    let codes: HashSet<_> = BOSS_SPECS.iter().map(|spec| spec.code).collect();
    let titles: HashSet<_> = BOSS_SPECS.iter().map(|spec| spec.title_zh).collect();
    assert_eq!(codes.len(), 20);
    assert_eq!(titles.len(), 20);
    assert!(BOSS_SPECS
        .iter()
        .all(|spec| !spec.code.is_empty() && !spec.title_zh.trim().is_empty()));
}

#[test]
fn boss_unlocks_match_the_twenty_p2c_debut_levels() {
    let expected: Vec<_> = (1..=20).map(|index| index * 5).collect();
    let actual: Vec<_> = BOSS_SPECS.iter().map(|spec| spec.unlock_level).collect();
    assert_eq!(actual, expected);
}

#[test]
fn bosses_map_in_order_to_every_nonbaseline_virus() {
    let boss_viruses: Vec<_> = BOSS_SPECS.iter().map(|spec| spec.virus).collect();
    assert_eq!(boss_viruses.as_slice(), &VirusId::ALL[1..]);
}

#[test]
fn every_boss_is_assigned_to_the_sector_of_its_unlock_level() {
    for boss in BOSS_SPECS {
        assert_eq!(
            sector_for_level(u32::from(boss.unlock_level)).map(|sector| sector.id),
            Some(boss.sector)
        );
    }
}

#[test]
fn boss_lookups_work_by_identity_and_debut_level() {
    for boss in BOSS_SPECS {
        assert_eq!(boss_spec(boss.id), Some(&boss));
        assert_eq!(boss_at_level(boss.unlock_level), Some(&boss));
    }
    assert_eq!(boss_at_level(4), None);
    assert_eq!(boss_at_level(101), None);
}

#[test]
fn sector_catalog_contains_six_unique_stable_ids() {
    assert_eq!(SECTOR_SPECS.len(), 6);
    assert_eq!(SectorId::ALL.len(), 6);
    let ids: HashSet<_> = SECTOR_SPECS.iter().map(|spec| spec.id.as_str()).collect();
    assert_eq!(ids.len(), 6);
    for id in SectorId::ALL {
        assert_eq!(SectorId::parse(id.as_str()), Some(*id));
        assert_eq!(sector_spec(*id).map(|spec| spec.id), Some(*id));
    }
}

#[test]
fn every_sector_has_complete_bilingual_theme_metadata() {
    for sector in SECTOR_SPECS {
        assert!(!sector.name_en.trim().is_empty());
        assert!(!sector.name_zh.trim().is_empty());
        assert!(!sector.motif_en.trim().is_empty());
        assert_eq!(sector.palette_hex.len(), 7);
        assert!(sector.palette_hex.starts_with('#'));
        assert!(sector.palette_hex[1..]
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit()));
    }
}

#[test]
fn sector_boundaries_are_contiguous_from_level_one() {
    let expected = [
        (1, Some(50)),
        (51, Some(100)),
        (101, Some(150)),
        (151, Some(200)),
        (201, Some(250)),
        (251, None),
    ];
    let actual: Vec<_> = SECTOR_SPECS
        .iter()
        .map(|sector| (sector.first_level, sector.last_level))
        .collect();
    assert_eq!(actual, expected);
}

#[test]
fn sector_lookup_resolves_all_campaign_and_endless_levels() {
    for level in 1..=10_000 {
        let sector = sector_for_level(level).expect("positive levels belong to a sector");
        assert!(level >= u32::from(sector.first_level));
        assert!(sector
            .last_level
            .is_none_or(|last| level <= u32::from(last)));
    }
}

#[test]
fn sector_lookup_selects_the_correct_side_of_each_boundary() {
    let cases = [
        (1, SectorId::OrbitalBastion),
        (50, SectorId::OrbitalBastion),
        (51, SectorId::AmberNebula),
        (100, SectorId::AmberNebula),
        (101, SectorId::CryoExpanse),
        (150, SectorId::CryoExpanse),
        (151, SectorId::MiasmaRift),
        (200, SectorId::MiasmaRift),
        (201, SectorId::SolarCrucible),
        (250, SectorId::SolarCrucible),
        (251, SectorId::VoidSingularity),
        (301, SectorId::VoidSingularity),
    ];
    for (level, expected) in cases {
        assert_eq!(
            sector_for_level(level).map(|sector| sector.id),
            Some(expected)
        );
    }
}

#[test]
fn level_zero_has_no_sector() {
    assert_eq!(sector_for_level(0), None);
}

#[test]
fn formation_catalog_contains_thirty_six_distinct_ids() {
    assert_eq!(FORMATION_SPECS.len(), 36);
    assert_eq!(FormationId::ALL.len(), 36);
    let ids: HashSet<_> = FORMATION_SPECS
        .iter()
        .map(|spec| spec.id.as_str())
        .collect();
    assert_eq!(ids.len(), 36);
}

#[test]
fn formation_ids_round_trip_and_all_have_lookup_entries() {
    for id in FormationId::ALL {
        assert_eq!(FormationId::parse(id.as_str()), Some(*id));
        assert_eq!(formation_spec(*id).map(|spec| spec.id), Some(*id));
    }
    assert_eq!(FormationId::parse("not_a_formation"), None);
}

#[test]
fn each_formation_family_has_six_distinct_variants() {
    for family in FormationFamily::ALL {
        let members: Vec<_> = FORMATION_SPECS
            .iter()
            .filter(|spec| spec.family == *family)
            .collect();
        assert_eq!(members.len(), 6, "family {}", family.as_str());
        for variant in 1..=6 {
            assert_eq!(
                members
                    .iter()
                    .filter(|spec| spec.variant == variant)
                    .count(),
                1,
                "family {} variant {variant}",
                family.as_str()
            );
        }
    }
}

#[test]
fn formation_names_are_unique_in_both_locales() {
    let english: HashSet<_> = FORMATION_SPECS.iter().map(|spec| spec.name_en).collect();
    let chinese: HashSet<_> = FORMATION_SPECS.iter().map(|spec| spec.name_zh).collect();
    assert_eq!(english.len(), 36);
    assert_eq!(chinese.len(), 36);
}

#[test]
fn validator_rejects_a_truncated_virus_table() {
    let error = validate_content_records(
        &VIRUS_SPECS[..20],
        &BOSS_SPECS,
        &SECTOR_SPECS,
        &FORMATION_SPECS,
    )
    .unwrap_err();
    assert_eq!(
        error,
        ValidationError::WrongCount {
            catalog: Catalog::Viruses,
            expected: 21,
            actual: 20,
        }
    );
}

#[test]
fn validator_rejects_virus_order_drift() {
    let mut viruses = VIRUS_SPECS;
    viruses.swap(1, 2);
    assert!(matches!(
        validate_content_records(&viruses, &BOSS_SPECS, &SECTOR_SPECS, &FORMATION_SPECS),
        Err(ValidationError::InvalidIdOrder {
            catalog: Catalog::Viruses,
            index: 1,
            ..
        })
    ));
}

#[test]
fn validator_rejects_an_early_virus_unlock() {
    let mut viruses = VIRUS_SPECS;
    viruses[19].unlock_level = 90;
    assert!(matches!(
        validate_content_records(&viruses, &BOSS_SPECS, &SECTOR_SPECS, &FORMATION_SPECS),
        Err(ValidationError::InvalidUnlockLevel {
            catalog: Catalog::Viruses,
            index: 19,
            expected: 95,
            actual: 90,
        })
    ));
}

#[test]
fn validator_rejects_duplicate_virus_ids_before_order_checks() {
    let mut viruses = VIRUS_SPECS;
    viruses[1].id = VirusId::Normal;
    assert!(matches!(
        validate_content_records(&viruses, &BOSS_SPECS, &SECTOR_SPECS, &FORMATION_SPECS),
        Err(ValidationError::DuplicateId {
            catalog: Catalog::Viruses,
            id: "normal",
        })
    ));
}

#[test]
fn validator_rejects_empty_virus_names_and_malformed_colors() {
    let mut viruses = VIRUS_SPECS;
    viruses[0].display_name_zh = "  ";
    assert!(matches!(
        validate_content_records(&viruses, &BOSS_SPECS, &SECTOR_SPECS, &FORMATION_SPECS),
        Err(ValidationError::EmptyField {
            catalog: Catalog::Viruses,
            field: "display_name_zh",
            ..
        })
    ));

    let mut viruses = VIRUS_SPECS;
    viruses[0].accent_hex = "#GG0000";
    assert!(matches!(
        validate_content_records(&viruses, &BOSS_SPECS, &SECTOR_SPECS, &FORMATION_SPECS),
        Err(ValidationError::InvalidColor {
            catalog: Catalog::Viruses,
            ..
        })
    ));
}

#[test]
fn validator_rejects_duplicate_boss_identity_and_code() {
    let mut bosses = BOSS_SPECS;
    bosses[1].id = BossId::Apex01;
    assert!(matches!(
        validate_content_records(&VIRUS_SPECS, &bosses, &SECTOR_SPECS, &FORMATION_SPECS),
        Err(ValidationError::DuplicateId {
            catalog: Catalog::Bosses,
            ..
        })
    ));

    let mut bosses = BOSS_SPECS;
    bosses[1].code = bosses[0].code;
    assert!(matches!(
        validate_content_records(&VIRUS_SPECS, &bosses, &SECTOR_SPECS, &FORMATION_SPECS),
        Err(ValidationError::DuplicateValue {
            catalog: Catalog::Bosses,
            field: "code",
            ..
        })
    ));
}

#[test]
fn validator_rejects_boss_unlock_and_species_mapping_drift() {
    let mut bosses = BOSS_SPECS;
    bosses[4].unlock_level = 30;
    assert!(matches!(
        validate_content_records(&VIRUS_SPECS, &bosses, &SECTOR_SPECS, &FORMATION_SPECS),
        Err(ValidationError::InvalidUnlockLevel {
            catalog: Catalog::Bosses,
            index: 4,
            expected: 25,
            actual: 30,
        })
    ));

    let mut bosses = BOSS_SPECS;
    bosses[0].virus = VirusId::Mid;
    assert!(matches!(
        validate_content_records(&VIRUS_SPECS, &bosses, &SECTOR_SPECS, &FORMATION_SPECS),
        Err(ValidationError::InvalidReference {
            catalog: Catalog::Bosses,
            field: "virus",
            ..
        })
    ));
}

#[test]
fn validator_rejects_a_boss_assigned_to_the_wrong_sector() {
    let mut bosses = BOSS_SPECS;
    bosses[10].sector = SectorId::OrbitalBastion;
    assert!(matches!(
        validate_content_records(&VIRUS_SPECS, &bosses, &SECTOR_SPECS, &FORMATION_SPECS),
        Err(ValidationError::InvalidReference {
            catalog: Catalog::Bosses,
            field: "sector",
            ..
        })
    ));
}

#[test]
fn validator_rejects_sector_gaps_and_empty_theme_fields() {
    let mut sectors = SECTOR_SPECS;
    sectors[2].first_level = 102;
    assert!(matches!(
        validate_content_records(&VIRUS_SPECS, &BOSS_SPECS, &sectors, &FORMATION_SPECS),
        Err(ValidationError::InvalidSectorRange { index: 2, .. })
    ));

    let mut sectors = SECTOR_SPECS;
    sectors[3].motif_en = "";
    assert!(matches!(
        validate_content_records(&VIRUS_SPECS, &BOSS_SPECS, &sectors, &FORMATION_SPECS),
        Err(ValidationError::EmptyField {
            catalog: Catalog::Sectors,
            field: "motif_en",
            ..
        })
    ));
}

#[test]
fn validator_rejects_duplicate_formation_ids_and_variants() {
    let mut formations = FORMATION_SPECS;
    formations[1].id = formations[0].id;
    assert!(matches!(
        validate_content_records(&VIRUS_SPECS, &BOSS_SPECS, &SECTOR_SPECS, &formations),
        Err(ValidationError::DuplicateId {
            catalog: Catalog::Formations,
            ..
        })
    ));

    let mut formations = FORMATION_SPECS;
    formations[1].variant = formations[0].variant;
    assert!(matches!(
        validate_content_records(&VIRUS_SPECS, &BOSS_SPECS, &SECTOR_SPECS, &formations),
        Err(ValidationError::DuplicateValue {
            catalog: Catalog::Formations,
            field: "family_variant",
            ..
        })
    ));
}

#[test]
fn validator_rejects_empty_formation_labels_and_out_of_range_variants() {
    let mut formations = FORMATION_SPECS;
    formations[0].name_en = "";
    assert!(matches!(
        validate_content_records(&VIRUS_SPECS, &BOSS_SPECS, &SECTOR_SPECS, &formations),
        Err(ValidationError::EmptyField {
            catalog: Catalog::Formations,
            field: "name_en",
            ..
        })
    ));

    let mut formations = FORMATION_SPECS;
    formations[0].variant = 7;
    assert!(matches!(
        validate_content_records(&VIRUS_SPECS, &BOSS_SPECS, &SECTOR_SPECS, &formations),
        Err(ValidationError::InvalidFormationVariant {
            id: "arrow_v_point",
            actual: 7,
        })
    ));
}
