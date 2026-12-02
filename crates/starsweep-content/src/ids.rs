macro_rules! define_stable_ids {
    ($name:ident { $($variant:ident => $slug:literal),+ $(,)? }) => {
        #[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $slug),+
                }
            }

            pub fn parse(value: &str) -> Option<Self> {
                match value {
                    $($slug => Some(Self::$variant),)+
                    _ => None,
                }
            }
        }

        impl core::fmt::Display for $name {
            fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                formatter.write_str(self.as_str())
            }
        }
    };
}

define_stable_ids!(VirusId {
    Normal => "normal",
    Fast => "fast",
    Mid => "mid",
    Slow => "slow",
    Tadpole => "tadpole",
    Fan => "fan",
    Spore => "spore",
    Vampire => "vampire",
    Berserk => "berserk",
    Explode => "explode",
    Charger => "charger",
    Magnet => "magnet",
    Reflector => "reflector",
    Frost => "frost",
    Track => "track",
    Shield => "shield",
    Ghost => "ghost",
    Devourer => "devourer",
    Healer => "healer",
    Split => "split",
    Summoner => "summoner",
});

define_stable_ids!(BossId {
    Apex01 => "apex_01",
    Titan02 => "titan_02",
    Chrono03 => "chrono_03",
    Brood04 => "brood_04",
    Cyclone05 => "cyclone_05",
    Miasma06 => "miasma_06",
    Crimson07 => "crimson_07",
    Fury08 => "fury_08",
    Nova09 => "nova_09",
    Lance10 => "lance_10",
    Pulsar11 => "pulsar_11",
    Prism12 => "prism_12",
    Glacier13 => "glacier_13",
    Hunter14 => "hunter_14",
    Aegis15 => "aegis_15",
    Wraith16 => "wraith_16",
    Maw17 => "maw_17",
    Seraph18 => "seraph_18",
    Hydra19 => "hydra_19",
    Nexus20 => "nexus_20",
});

define_stable_ids!(WeaponId {
    W01Ricochet => "w1",
    W02Flame => "w2",
    W03Laser => "w3",
    W04HomingMissile => "w4",
    W05Drones => "w5",
    W06Vanguard => "w6",
    W07BoostLine => "w7",
    W08Saw => "w8",
    W09Acid => "w9",
    W10TimeField => "w10",
    W11Inferno => "w11",
    W12Bubble => "w12",
    W13Swarm => "w13",
    W14BlackHole => "w14",
    W15HolyWard => "w15",
    W16ChainLightning => "w16",
    W17Blade => "w17",
    W18Nuke => "w18",
});

define_stable_ids!(SectorId {
    OrbitalBastion => "orbital_bastion",
    AmberNebula => "amber_nebula",
    CryoExpanse => "cryo_expanse",
    MiasmaRift => "miasma_rift",
    SolarCrucible => "solar_crucible",
    VoidSingularity => "void_singularity",
});

define_stable_ids!(FormationId {
    ArrowVPoint => "arrow_v_point",
    ArrowDoubleSwallowtail => "arrow_double_swallowtail",
    ArrowPiercingWedge => "arrow_piercing_wedge",
    ArrowZigzag => "arrow_interlaced_zigzag",
    ArrowCrossingScissors => "arrow_crossing_scissors",
    ArrowAsyncStaircase => "arrow_async_staircase",
    WingPincers => "wing_pincers",
    WingCornerCut => "wing_corner_cut",
    WingMirroredSerpent => "wing_mirrored_s_serpent",
    WingArcEnclosure => "wing_arc_enclosure",
    WingHighTwin => "wing_high_twin",
    WingStaggeredWave => "wing_staggered_wave",
    FrontShieldWall => "front_shield_wall",
    FrontDepthColumns => "front_depth_columns",
    FrontDiamondCore => "front_diamond_core",
    FrontHexHoneycomb => "front_hex_honeycomb",
    FrontRotatingCross => "front_rotating_cross_star",
    FrontCrescentBattery => "front_crescent_battery",
    EscortHeavyVanguard => "escort_heavy_vanguard",
    EscortMagneticCore => "escort_magnetic_core",
    EscortPrismGuard => "escort_prism_guard",
    EscortFrostAndCharger => "escort_frost_charger",
    EscortSporeScreen => "escort_spore_screen",
    EscortVampiricArray => "escort_vampiric_array",
    CruiseHighHorizontal => "cruise_high_horizontal",
    CruiseFigureEight => "cruise_figure_eight",
    CruiseOverheadVolley => "cruise_overhead_volley",
    CruiseDiveEchelon => "cruise_dive_echelon",
    CruiseOrbitalRing => "cruise_orbital_ring",
    CruiseRelayWaves => "cruise_relay_waves",
    BossSoloGuardDiamond => "boss_solo_guard_diamond",
    BossTwinMirror => "boss_twin_mirror_entry",
    BossFinalePentagram => "boss_finale_pentagram",
    BossRiftArrival => "boss_rift_arrival",
    BossMeteorCover => "boss_meteor_cover",
    BossFinalProcession => "boss_final_procession",
});

define_stable_ids!(VirusRole {
    Baseline => "baseline",
    Assault => "assault",
    Control => "control",
    Breeder => "breeder",
    Hazard => "hazard",
    Support => "support",
    Phase => "phase",
});

define_stable_ids!(FormationFamily {
    ArrowAssault => "arrow_assault",
    WingEncirclement => "wing_encirclement",
    GeometricFront => "geometric_front",
    EscortCoordination => "escort_coordination",
    BulletCruise => "bullet_cruise",
    BossProcession => "boss_procession",
});
