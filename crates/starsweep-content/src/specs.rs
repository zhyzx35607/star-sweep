use crate::{BossId, FormationFamily, FormationId, SectorId, VirusId, VirusRole};

/// Identity and presentation metadata only; behavior is implemented in M2.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct VirusSpec {
    pub id: VirusId,
    pub display_name_zh: &'static str,
    pub unlock_level: u16,
    pub role: VirusRole,
    pub accent_hex: &'static str,
}

/// Boss identity and first encounter metadata; phase scripts are implemented in M4.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct BossSpec {
    pub id: BossId,
    pub code: &'static str,
    pub title_zh: &'static str,
    pub virus: VirusId,
    pub unlock_level: u16,
    pub sector: SectorId,
}

/// Static star-sector theme and inclusive campaign range (`None` means unbounded).
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct SectorSpec {
    pub id: SectorId,
    pub name_en: &'static str,
    pub name_zh: &'static str,
    pub first_level: u16,
    pub last_level: Option<u16>,
    pub palette_hex: &'static str,
    pub motif_en: &'static str,
}

/// Formation identity and taxonomy; spline geometry is implemented in M3.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct FormationSpec {
    pub id: FormationId,
    pub family: FormationFamily,
    pub variant: u8,
    pub name_en: &'static str,
    pub name_zh: &'static str,
}

/// Authoritative P2-C unlock table, including the level-one baseline species.
pub const VIRUS_UNLOCK_SPEC: [VirusSpec; 21] = [
    VirusSpec {
        id: VirusId::Normal,
        display_name_zh: "普通病毒",
        unlock_level: 1,
        role: VirusRole::Baseline,
        accent_hex: "#8be04e",
    },
    VirusSpec {
        id: VirusId::Fast,
        display_name_zh: "快速病毒",
        unlock_level: 5,
        role: VirusRole::Assault,
        accent_hex: "#f5c242",
    },
    VirusSpec {
        id: VirusId::Mid,
        display_name_zh: "中型病毒",
        unlock_level: 10,
        role: VirusRole::Control,
        accent_hex: "#3ba55d",
    },
    VirusSpec {
        id: VirusId::Slow,
        display_name_zh: "减速病毒",
        unlock_level: 15,
        role: VirusRole::Control,
        accent_hex: "#7986cb",
    },
    VirusSpec {
        id: VirusId::Tadpole,
        display_name_zh: "蝌蚪病毒",
        unlock_level: 20,
        role: VirusRole::Breeder,
        accent_hex: "#26a69a",
    },
    VirusSpec {
        id: VirusId::Fan,
        display_name_zh: "风扇病毒",
        unlock_level: 25,
        role: VirusRole::Hazard,
        accent_hex: "#eceff1",
    },
    VirusSpec {
        id: VirusId::Spore,
        display_name_zh: "孢子病毒",
        unlock_level: 30,
        role: VirusRole::Hazard,
        accent_hex: "#7cb342",
    },
    VirusSpec {
        id: VirusId::Vampire,
        display_name_zh: "吸血病毒",
        unlock_level: 35,
        role: VirusRole::Support,
        accent_hex: "#c2185b",
    },
    VirusSpec {
        id: VirusId::Berserk,
        display_name_zh: "狂暴病毒",
        unlock_level: 40,
        role: VirusRole::Assault,
        accent_hex: "#d81b60",
    },
    VirusSpec {
        id: VirusId::Explode,
        display_name_zh: "爆炸病毒",
        unlock_level: 45,
        role: VirusRole::Hazard,
        accent_hex: "#ff9248",
    },
    VirusSpec {
        id: VirusId::Charger,
        display_name_zh: "冲锋病毒",
        unlock_level: 50,
        role: VirusRole::Assault,
        accent_hex: "#ff5722",
    },
    VirusSpec {
        id: VirusId::Magnet,
        display_name_zh: "吸附病毒",
        unlock_level: 55,
        role: VirusRole::Control,
        accent_hex: "#ff4da6",
    },
    VirusSpec {
        id: VirusId::Reflector,
        display_name_zh: "偏转病毒",
        unlock_level: 60,
        role: VirusRole::Control,
        accent_hex: "#90a4ae",
    },
    VirusSpec {
        id: VirusId::Frost,
        display_name_zh: "寒霜病毒",
        unlock_level: 65,
        role: VirusRole::Control,
        accent_hex: "#4fc3f7",
    },
    VirusSpec {
        id: VirusId::Track,
        display_name_zh: "追踪病毒",
        unlock_level: 70,
        role: VirusRole::Assault,
        accent_hex: "#ff6b6b",
    },
    VirusSpec {
        id: VirusId::Shield,
        display_name_zh: "护盾病毒",
        unlock_level: 75,
        role: VirusRole::Support,
        accent_hex: "#9aa5ff",
    },
    VirusSpec {
        id: VirusId::Ghost,
        display_name_zh: "幽灵病毒",
        unlock_level: 80,
        role: VirusRole::Phase,
        accent_hex: "#b0bec5",
    },
    VirusSpec {
        id: VirusId::Devourer,
        display_name_zh: "吞噬病毒",
        unlock_level: 85,
        role: VirusRole::Breeder,
        accent_hex: "#9c27b0",
    },
    VirusSpec {
        id: VirusId::Healer,
        display_name_zh: "治疗病毒",
        unlock_level: 90,
        role: VirusRole::Support,
        accent_hex: "#4dd0e1",
    },
    VirusSpec {
        id: VirusId::Split,
        display_name_zh: "分裂病毒",
        unlock_level: 95,
        role: VirusRole::Breeder,
        accent_hex: "#b565d8",
    },
    VirusSpec {
        id: VirusId::Summoner,
        display_name_zh: "召唤病毒",
        unlock_level: 100,
        role: VirusRole::Breeder,
        accent_hex: "#ffcc33",
    },
];

pub const BOSS_SPECS: [BossSpec; 20] = [
    BossSpec {
        id: BossId::Apex01,
        code: "APEX-01",
        title_zh: "疾风迅影",
        virus: VirusId::Fast,
        unlock_level: 5,
        sector: SectorId::OrbitalBastion,
    },
    BossSpec {
        id: BossId::Titan02,
        code: "TITAN-02",
        title_zh: "震荡巨像",
        virus: VirusId::Mid,
        unlock_level: 10,
        sector: SectorId::OrbitalBastion,
    },
    BossSpec {
        id: BossId::Chrono03,
        code: "CHRONO-03",
        title_zh: "泥沼时钟",
        virus: VirusId::Slow,
        unlock_level: 15,
        sector: SectorId::OrbitalBastion,
    },
    BossSpec {
        id: BossId::Brood04,
        code: "BROOD-04",
        title_zh: "霓虹母巢",
        virus: VirusId::Tadpole,
        unlock_level: 20,
        sector: SectorId::OrbitalBastion,
    },
    BossSpec {
        id: BossId::Cyclone05,
        code: "CYCLONE-05",
        title_zh: "飓风双镰",
        virus: VirusId::Fan,
        unlock_level: 25,
        sector: SectorId::OrbitalBastion,
    },
    BossSpec {
        id: BossId::Miasma06,
        code: "MIASMA-06",
        title_zh: "瘴气菌皇",
        virus: VirusId::Spore,
        unlock_level: 30,
        sector: SectorId::OrbitalBastion,
    },
    BossSpec {
        id: BossId::Crimson07,
        code: "CRIMSON-07",
        title_zh: "猩红血皇",
        virus: VirusId::Vampire,
        unlock_level: 35,
        sector: SectorId::OrbitalBastion,
    },
    BossSpec {
        id: BossId::Fury08,
        code: "FURY-08",
        title_zh: "熔核狂狮",
        virus: VirusId::Berserk,
        unlock_level: 40,
        sector: SectorId::OrbitalBastion,
    },
    BossSpec {
        id: BossId::Nova09,
        code: "NOVA-09",
        title_zh: "殉爆恒星",
        virus: VirusId::Explode,
        unlock_level: 45,
        sector: SectorId::OrbitalBastion,
    },
    BossSpec {
        id: BossId::Lance10,
        code: "LANCE-10",
        title_zh: "折跃枪骑",
        virus: VirusId::Charger,
        unlock_level: 50,
        sector: SectorId::OrbitalBastion,
    },
    BossSpec {
        id: BossId::Pulsar11,
        code: "PULSAR-11",
        title_zh: "磁暴脉冲星",
        virus: VirusId::Magnet,
        unlock_level: 55,
        sector: SectorId::AmberNebula,
    },
    BossSpec {
        id: BossId::Prism12,
        code: "PRISM-12",
        title_zh: "棱镜光尊",
        virus: VirusId::Reflector,
        unlock_level: 60,
        sector: SectorId::AmberNebula,
    },
    BossSpec {
        id: BossId::Glacier13,
        code: "GLACIER-13",
        title_zh: "极寒霜后",
        virus: VirusId::Frost,
        unlock_level: 65,
        sector: SectorId::AmberNebula,
    },
    BossSpec {
        id: BossId::Hunter14,
        code: "HUNTER-14",
        title_zh: "天眼猎杀者",
        virus: VirusId::Track,
        unlock_level: 70,
        sector: SectorId::AmberNebula,
    },
    BossSpec {
        id: BossId::Aegis15,
        code: "AEGIS-15",
        title_zh: "圣盾堡垒",
        virus: VirusId::Shield,
        unlock_level: 75,
        sector: SectorId::AmberNebula,
    },
    BossSpec {
        id: BossId::Wraith16,
        code: "WRAITH-16",
        title_zh: "量子魅影",
        virus: VirusId::Ghost,
        unlock_level: 80,
        sector: SectorId::AmberNebula,
    },
    BossSpec {
        id: BossId::Maw17,
        code: "MAW-17",
        title_zh: "虚空巨噬",
        virus: VirusId::Devourer,
        unlock_level: 85,
        sector: SectorId::AmberNebula,
    },
    BossSpec {
        id: BossId::Seraph18,
        code: "SERAPH-18",
        title_zh: "纳米圣愈",
        virus: VirusId::Healer,
        unlock_level: 90,
        sector: SectorId::AmberNebula,
    },
    BossSpec {
        id: BossId::Hydra19,
        code: "HYDRA-19",
        title_zh: "裂变九头蛇",
        virus: VirusId::Split,
        unlock_level: 95,
        sector: SectorId::AmberNebula,
    },
    BossSpec {
        id: BossId::Nexus20,
        code: "NEXUS-20",
        title_zh: "折跃枢纽",
        virus: VirusId::Summoner,
        unlock_level: 100,
        sector: SectorId::AmberNebula,
    },
];

pub const SECTOR_SPECS: [SectorSpec; 6] = [
    SectorSpec {
        id: SectorId::OrbitalBastion,
        name_en: "Orbital Bastion",
        name_zh: "近地蓝星轨道",
        first_level: 1,
        last_level: Some(50),
        palette_hex: "#244D87",
        motif_en: "Deep indigo orbit, atmospheric bands, and radar grid",
    },
    SectorSpec {
        id: SectorId::AmberNebula,
        name_en: "Amber Nebula",
        name_zh: "琥珀星云带",
        first_level: 51,
        last_level: Some(100),
        palette_hex: "#C27641",
        motif_en: "Amber and magenta nebulae with drifting asteroids",
    },
    SectorSpec {
        id: SectorId::CryoExpanse,
        name_en: "Cryo Expanse",
        name_zh: "极寒晶界",
        first_level: 101,
        last_level: Some(150),
        palette_hex: "#60C9EB",
        motif_en: "Cyan aurora curtains and falling ice dust",
    },
    SectorSpec {
        id: SectorId::MiasmaRift,
        name_en: "Miasma Rift",
        name_zh: "腐化瘴域",
        first_level: 151,
        last_level: Some(200),
        palette_hex: "#8A3F95",
        motif_en: "Toxic violet rifts, green bioluminescence, and spores",
    },
    SectorSpec {
        id: SectorId::SolarCrucible,
        name_en: "Solar Crucible",
        name_zh: "熔核恒星缘",
        first_level: 201,
        last_level: Some(250),
        palette_hex: "#F45B35",
        motif_en: "Solar prominences and flowing stellar dust",
    },
    SectorSpec {
        id: SectorId::VoidSingularity,
        name_en: "Void Singularity",
        name_zh: "虚空奇点回廊",
        first_level: 251,
        last_level: None,
        palette_hex: "#9B7AF2",
        motif_en: "Quantum gold-violet rings and warped spacetime lattice",
    },
];

pub const FORMATION_SPECS: [FormationSpec; 36] = [
    FormationSpec {
        id: FormationId::ArrowVPoint,
        family: FormationFamily::ArrowAssault,
        variant: 1,
        name_en: "V-Point Spearhead",
        name_zh: "V 字尖锋",
    },
    FormationSpec {
        id: FormationId::ArrowDoubleSwallowtail,
        family: FormationFamily::ArrowAssault,
        variant: 2,
        name_en: "Double Swallowtail",
        name_zh: "双层燕尾",
    },
    FormationSpec {
        id: FormationId::ArrowPiercingWedge,
        family: FormationFamily::ArrowAssault,
        variant: 3,
        name_en: "Piercing Wedge",
        name_zh: "穿甲楔阵",
    },
    FormationSpec {
        id: FormationId::ArrowZigzag,
        family: FormationFamily::ArrowAssault,
        variant: 4,
        name_en: "Interlaced Zigzag",
        name_zh: "交错锯齿",
    },
    FormationSpec {
        id: FormationId::ArrowCrossingScissors,
        family: FormationFamily::ArrowAssault,
        variant: 5,
        name_en: "Crossing Scissors",
        name_zh: "交叉剪刀",
    },
    FormationSpec {
        id: FormationId::ArrowAsyncStaircase,
        family: FormationFamily::ArrowAssault,
        variant: 6,
        name_en: "Async Staircase",
        name_zh: "异步阶梯",
    },
    FormationSpec {
        id: FormationId::WingPincers,
        family: FormationFamily::WingEncirclement,
        variant: 1,
        name_en: "Pincer Wings",
        name_zh: "左右钳形",
    },
    FormationSpec {
        id: FormationId::WingCornerCut,
        family: FormationFamily::WingEncirclement,
        variant: 2,
        name_en: "Upper-Corner Cut",
        name_zh: "上角斜切",
    },
    FormationSpec {
        id: FormationId::WingMirroredSerpent,
        family: FormationFamily::WingEncirclement,
        variant: 3,
        name_en: "Mirrored S Serpents",
        name_zh: "镜像 S 蛇形",
    },
    FormationSpec {
        id: FormationId::WingArcEnclosure,
        family: FormationFamily::WingEncirclement,
        variant: 4,
        name_en: "Symmetric Arc Enclosure",
        name_zh: "对称圆弧合围",
    },
    FormationSpec {
        id: FormationId::WingHighTwin,
        family: FormationFamily::WingEncirclement,
        variant: 5,
        name_en: "High Twin Wings",
        name_zh: "高空压顶双翼",
    },
    FormationSpec {
        id: FormationId::WingStaggeredWave,
        family: FormationFamily::WingEncirclement,
        variant: 6,
        name_en: "Staggered Wave Flanks",
        name_zh: "错时波浪侧翼",
    },
    FormationSpec {
        id: FormationId::FrontShieldWall,
        family: FormationFamily::GeometricFront,
        variant: 1,
        name_en: "Horizontal Shield Wall",
        name_zh: "横排盾墙",
    },
    FormationSpec {
        id: FormationId::FrontDepthColumns,
        family: FormationFamily::GeometricFront,
        variant: 2,
        name_en: "Depth Columns",
        name_zh: "双排纵深梯队",
    },
    FormationSpec {
        id: FormationId::FrontDiamondCore,
        family: FormationFamily::GeometricFront,
        variant: 3,
        name_en: "Diamond Core Guard",
        name_zh: "菱形护核阵",
    },
    FormationSpec {
        id: FormationId::FrontHexHoneycomb,
        family: FormationFamily::GeometricFront,
        variant: 4,
        name_en: "Hexagonal Honeycomb",
        name_zh: "六边形蜂巢",
    },
    FormationSpec {
        id: FormationId::FrontRotatingCross,
        family: FormationFamily::GeometricFront,
        variant: 5,
        name_en: "Rotating Cross Star",
        name_zh: "旋转十字星",
    },
    FormationSpec {
        id: FormationId::FrontCrescentBattery,
        family: FormationFamily::GeometricFront,
        variant: 6,
        name_en: "Crescent Arc Battery",
        name_zh: "弧形新月炮阵",
    },
    FormationSpec {
        id: FormationId::EscortHeavyVanguard,
        family: FormationFamily::EscortCoordination,
        variant: 1,
        name_en: "Heavy Vanguard Guard",
        name_zh: "重装前盾护核",
    },
    FormationSpec {
        id: FormationId::EscortMagneticCore,
        family: FormationFamily::EscortCoordination,
        variant: 2,
        name_en: "Magnetic Core and Fast Orbit",
        name_zh: "磁吸中心与高速外环",
    },
    FormationSpec {
        id: FormationId::EscortPrismGuard,
        family: FormationFamily::EscortCoordination,
        variant: 3,
        name_en: "Prism Guard and Split Core",
        name_zh: "偏转护卫与分裂内核",
    },
    FormationSpec {
        id: FormationId::EscortFrostAndCharger,
        family: FormationFamily::EscortCoordination,
        variant: 4,
        name_en: "Frost Towers and Charger Spear",
        name_zh: "寒霜双塔与冲锋尖兵",
    },
    FormationSpec {
        id: FormationId::EscortSporeScreen,
        family: FormationFamily::EscortCoordination,
        variant: 5,
        name_en: "Spore Screen Cover",
        name_zh: "孢子烟幕掩护",
    },
    FormationSpec {
        id: FormationId::EscortVampiricArray,
        family: FormationFamily::EscortCoordination,
        variant: 6,
        name_en: "Vampiric Sacrifice Array",
        name_zh: "吸血献祭阵列",
    },
    FormationSpec {
        id: FormationId::CruiseHighHorizontal,
        family: FormationFamily::BulletCruise,
        variant: 1,
        name_en: "High Horizontal Cruise",
        name_zh: "高空水平巡航",
    },
    FormationSpec {
        id: FormationId::CruiseFigureEight,
        family: FormationFamily::BulletCruise,
        variant: 2,
        name_en: "Figure-Eight Orbit",
        name_zh: "八字回环",
    },
    FormationSpec {
        id: FormationId::CruiseOverheadVolley,
        family: FormationFamily::BulletCruise,
        variant: 3,
        name_en: "Overhead Stationary Volley",
        name_zh: "定点头顶悬停齐射",
    },
    FormationSpec {
        id: FormationId::CruiseDiveEchelon,
        family: FormationFamily::BulletCruise,
        variant: 4,
        name_en: "Three-Step Dive Echelon",
        name_zh: "三段阶梯俯冲",
    },
    FormationSpec {
        id: FormationId::CruiseOrbitalRing,
        family: FormationFamily::BulletCruise,
        variant: 5,
        name_en: "Orbital Satellite Ring",
        name_zh: "轨道卫星环",
    },
    FormationSpec {
        id: FormationId::CruiseRelayWaves,
        family: FormationFamily::BulletCruise,
        variant: 6,
        name_en: "Relay Shift Waves",
        name_zh: "波次接力换防",
    },
    FormationSpec {
        id: FormationId::BossSoloGuardDiamond,
        family: FormationFamily::BossProcession,
        variant: 1,
        name_en: "Solo Boss Guard Diamond",
        name_zh: "单 Boss 护卫菱阵",
    },
    FormationSpec {
        id: FormationId::BossTwinMirror,
        family: FormationFamily::BossProcession,
        variant: 2,
        name_en: "Twin Boss Mirror Entry",
        name_zh: "双子 Boss 镜像进场",
    },
    FormationSpec {
        id: FormationId::BossFinalePentagram,
        family: FormationFamily::BossProcession,
        variant: 3,
        name_en: "Finale Pentagram Arrival",
        name_zh: "五芒星终局降临",
    },
    FormationSpec {
        id: FormationId::BossRiftArrival,
        family: FormationFamily::BossProcession,
        variant: 4,
        name_en: "Rift Phase Arrival",
        name_zh: "相位裂隙瞬现",
    },
    FormationSpec {
        id: FormationId::BossMeteorCover,
        family: FormationFamily::BossProcession,
        variant: 5,
        name_en: "Meteor Shower Cover",
        name_zh: "陨石雨掩护",
    },
    FormationSpec {
        id: FormationId::BossFinalProcession,
        family: FormationFamily::BossProcession,
        variant: 6,
        name_en: "Final Procession",
        name_zh: "终焉仪仗列队",
    },
];

#[must_use]
pub fn virus_spec(id: VirusId) -> Option<&'static VirusSpec> {
    VIRUS_UNLOCK_SPEC.iter().find(|spec| spec.id == id)
}

#[must_use]
pub fn boss_spec(id: BossId) -> Option<&'static BossSpec> {
    BOSS_SPECS.iter().find(|spec| spec.id == id)
}

#[must_use]
/// Looks up a Boss by its first encounter level.
pub fn boss_at_level(level: u16) -> Option<&'static BossSpec> {
    BOSS_SPECS.iter().find(|spec| spec.unlock_level == level)
}

#[must_use]
pub fn sector_spec(id: SectorId) -> Option<&'static SectorSpec> {
    SECTOR_SPECS.iter().find(|spec| spec.id == id)
}

#[must_use]
pub fn sector_for_level(level: u32) -> Option<&'static SectorSpec> {
    SECTOR_SPECS.iter().find(|spec| {
        level >= u32::from(spec.first_level)
            && spec.last_level.is_none_or(|last| level <= u32::from(last))
    })
}

#[must_use]
pub fn formation_spec(id: FormationId) -> Option<&'static FormationSpec> {
    FORMATION_SPECS.iter().find(|spec| spec.id == id)
}
