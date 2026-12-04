//! Deterministic card drafts, bounded run hooks, relic sets, and campaign loadouts.

pub const RELIC_COUNT: usize = 48;
pub const CARD_COUNT: usize = 36;
pub const CAMPAIGN_RELIC_SLOTS: usize = 3;
pub const DRAFT_CHOICE_COUNT: usize = 3;
pub const RELIC_STACK_CAP: u8 = 99;
pub const CARD_STACK_CAP: u8 = 9;
pub const SET_THRESHOLDS: [u8; 3] = [2, 4, 6];

pub const MIN_DAMAGE_PERMILLE: u16 = 100;
pub const MAX_DAMAGE_PERMILLE: u16 = 5_000;
pub const MIN_FIRE_RATE_PERMILLE: u16 = 250;
pub const MAX_FIRE_RATE_PERMILLE: u16 = 3_000;
pub const MAX_CRIT_CHANCE_PERMILLE: u16 = 1_000;
pub const MAX_CRIT_DAMAGE_PERMILLE: u16 = 5_000;
pub const MAX_BONUS_COUNT: u8 = 32;
pub const MAX_RESOURCE_BONUS: u16 = 1_000;
pub const MAX_REROLL_BONUS: u8 = 16;
pub const MIN_UTILITY_MULTIPLIER_PERMILLE: u16 = 250;
pub const MAX_UTILITY_MULTIPLIER_PERMILLE: u16 = 5_000;
pub const MAX_DAMAGE_REDUCTION_PERMILLE: u16 = 900;

macro_rules! define_ids {
    ($name:ident, $count:expr, { $($variant:ident => $stable_id:literal),+ $(,)? }) => {
        #[repr(u8)]
        #[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            pub const ALL: [Self; $count] = [$(Self::$variant),+];

            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $stable_id),+
                }
            }

            const fn index(self) -> usize {
                self as usize
            }
        }
    };
}

define_ids!(RelicId, RELIC_COUNT, {
    EmberLens => "relic.barrage.ember_lens",
    SiegePrimer => "relic.barrage.siege_primer",
    VectorCapacitor => "relic.barrage.vector_capacitor",
    KillSwitch => "relic.barrage.kill_switch",
    OverclockedCoil => "relic.barrage.overclocked_coil",
    BossBane => "relic.barrage.boss_bane",
    LastWord => "relic.barrage.last_word",
    SplitCore => "relic.barrage.split_core",
    AegisLattice => "relic.bulwark.aegis_lattice",
    RedlinePlating => "relic.bulwark.redline_plating",
    EmergencyCell => "relic.bulwark.emergency_cell",
    GuardianPulse => "relic.bulwark.guardian_pulse",
    StoicCircuit => "relic.bulwark.stoic_circuit",
    Countercurrent => "relic.bulwark.countercurrent",
    SecondHeart => "relic.bulwark.second_heart",
    VoidMantle => "relic.bulwark.void_mantle",
    Slipstream => "relic.ricochet.slipstream",
    PhaseBoots => "relic.ricochet.phase_boots",
    Afterburn => "relic.ricochet.afterburn",
    LongReach => "relic.ricochet.long_reach",
    Quicksilver => "relic.ricochet.quicksilver",
    WarpCoil => "relic.ricochet.warp_coil",
    Tailwind => "relic.ricochet.tailwind",
    MomentumShot => "relic.ricochet.momentum_shot",
    Payday => "relic.command.payday",
    LuckyStrike => "relic.command.lucky_strike",
    SalvagersEye => "relic.command.salvagers_eye",
    BountyMark => "relic.command.bounty_mark",
    SpareDie => "relic.command.spare_die",
    Jackpot => "relic.command.jackpot",
    ScavengerKit => "relic.command.scavenger_kit",
    StreakBonus => "relic.command.streak_bonus",
    PrismaticCore => "relic.cataclysm.prismatic_core",
    ChronoSeal => "relic.cataclysm.chrono_seal",
    GravityWell => "relic.cataclysm.gravity_well",
    EchoRune => "relic.cataclysm.echo_rune",
    NovaScript => "relic.cataclysm.nova_script",
    FluxSigil => "relic.cataclysm.flux_sigil",
    AetherLens => "relic.cataclysm.aether_lens",
    PhaseInk => "relic.cataclysm.phase_ink",
    NeedleArray => "relic.execution.needle_array",
    Deadeye => "relic.execution.deadeye",
    GlassCannon => "relic.execution.glass_cannon",
    MarkedPrey => "relic.execution.marked_prey",
    PinpointKill => "relic.execution.pinpoint_kill",
    FocusDial => "relic.execution.focus_dial",
    Headhunter => "relic.execution.headhunter",
    PerfectForm => "relic.execution.perfect_form",
});

define_ids!(CardId, CARD_COUNT, {
    FieldPatch => "card.common.field_patch",
    RapidLoader => "card.common.rapid_loader",
    CopperMagnet => "card.common.copper_magnet",
    Broadside => "card.common.broadside",
    GrazeCapacitor => "card.common.graze_capacitor",
    ReinforcedHull => "card.common.reinforced_hull",
    MarkingRound => "card.common.marking_round",
    QuickStudy => "card.common.quick_study",
    ExtraPocket => "card.common.extra_pocket",
    PhaseBattery => "card.rare.phase_battery",
    FocusedBurst => "card.rare.focused_burst",
    SalvageDrone => "card.rare.salvage_drone",
    Penetrator => "card.rare.penetrator",
    CriticalMass => "card.rare.critical_mass",
    LongFuse => "card.rare.long_fuse",
    Afterimage => "card.rare.afterimage",
    ChainReaction => "card.rare.chain_reaction",
    GlassRepair => "card.rare.glass_repair",
    OverdriveEngine => "card.epic.overdrive_engine",
    TimeDilation => "card.epic.time_dilation",
    LuckyOrbit => "card.epic.lucky_orbit",
    PrismBomb => "card.epic.prism_bomb",
    TwinNova => "card.epic.twin_nova",
    NemesisContract => "card.epic.nemesis_contract",
    Starforge => "card.epic.starforge",
    PhaseArmor => "card.epic.phase_armor",
    RedEnvelope => "card.epic.red_envelope",
    SingularityCore => "card.legendary.singularity_core",
    InfiniteChamber => "card.legendary.infinite_chamber",
    GoldenEncore => "card.legendary.golden_encore",
    CelestialAim => "card.legendary.celestial_aim",
    PhoenixProtocol => "card.legendary.phoenix_protocol",
    EventHorizon => "card.legendary.event_horizon",
    EternalRicochet => "card.legendary.eternal_ricochet",
    CrownOfStars => "card.legendary.crown_of_stars",
    PerfectStorm => "card.legendary.perfect_storm",
});

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum RelicTag {
    Barrage,
    Bulwark,
    Ricochet,
    Command,
    Cataclysm,
    Execution,
}

impl RelicTag {
    pub const ALL: [Self; 6] = [
        Self::Barrage,
        Self::Bulwark,
        Self::Ricochet,
        Self::Command,
        Self::Cataclysm,
        Self::Execution,
    ];

    const fn index(self) -> usize {
        self as usize
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Rarity {
    Common,
    Rare,
    Epic,
    Legendary,
}

impl Rarity {
    pub const ALL: [Self; 4] = [Self::Common, Self::Rare, Self::Epic, Self::Legendary];
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum WeaponClass {
    #[default]
    Any,
    Ricochet,
    Kinetic,
    Energy,
    Explosive,
    Precision,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum HookEvent {
    #[default]
    Passive,
    Shot,
    Hit,
    Kill,
    Graze,
    Pickup,
    WaveStart,
    WaveClear,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HookCondition {
    Any,
    Boss,
    Elite,
    LowHealthTarget,
    HighCombo,
    FullHealth,
    LowHealthPlayer,
    RicochetWeapon,
    KineticWeapon,
    EnergyWeapon,
    ExplosiveWeapon,
    PrecisionWeapon,
    AtLeastThreeBounces,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HookStat {
    DamagePermille,
    FireRatePermille,
    CritChancePermille,
    CritDamagePermille,
    ExtraProjectiles,
    Pierce,
    ChainTargets,
    Shield,
    Healing,
    Credits,
    Rerolls,
    PickupRadiusPermille,
    MoveSpeedPermille,
    DamageReductionPermille,
    StatusDurationPermille,
    ScorePermille,
    AreaRadiusPermille,
    RicochetDamagePermille,
    GrazeRewardPermille,
    OverdriveGainPermille,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HookEffect {
    pub event: HookEvent,
    pub condition: HookCondition,
    pub stat: HookStat,
    pub amount: i16,
}

impl HookEffect {
    #[must_use]
    pub const fn new(
        event: HookEvent,
        condition: HookCondition,
        stat: HookStat,
        amount: i16,
    ) -> Self {
        Self {
            event,
            condition,
            stat,
            amount,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HookContext {
    pub event: HookEvent,
    pub weapon: WeaponClass,
    pub is_boss: bool,
    pub is_elite: bool,
    pub target_health_permille: u16,
    pub player_health_permille: u16,
    pub combo: u16,
    pub wall_bounces: u16,
    pub ricochet_limit: Option<u16>,
}

impl HookContext {
    #[must_use]
    pub const fn new(event: HookEvent) -> Self {
        Self {
            event,
            weapon: WeaponClass::Any,
            is_boss: false,
            is_elite: false,
            target_health_permille: 1_000,
            player_health_permille: 1_000,
            combo: 0,
            wall_bounces: 0,
            ricochet_limit: None,
        }
    }
}

impl Default for HookContext {
    fn default() -> Self {
        Self::new(HookEvent::Passive)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HookOutcome {
    pub damage_permille: u16,
    pub fire_rate_permille: u16,
    pub crit_chance_permille: u16,
    pub crit_damage_permille: u16,
    pub extra_projectiles: u8,
    pub pierce: u8,
    pub chain_targets: u8,
    pub shield: u16,
    pub healing: u16,
    pub credits: u16,
    pub rerolls: u8,
    pub pickup_radius_permille: u16,
    pub move_speed_permille: u16,
    pub damage_reduction_permille: u16,
    pub status_duration_permille: u16,
    pub score_permille: u16,
    pub area_radius_permille: u16,
    pub ricochet_damage_permille: u16,
    pub graze_reward_permille: u16,
    pub overdrive_gain_permille: u16,
    pub ricochet_limit: Option<u16>,
}

impl Default for HookOutcome {
    fn default() -> Self {
        Self {
            damage_permille: 1_000,
            fire_rate_permille: 1_000,
            crit_chance_permille: 0,
            crit_damage_permille: 1_000,
            extra_projectiles: 0,
            pierce: 0,
            chain_targets: 0,
            shield: 0,
            healing: 0,
            credits: 0,
            rerolls: 0,
            pickup_radius_permille: 1_000,
            move_speed_permille: 1_000,
            damage_reduction_permille: 0,
            status_duration_permille: 1_000,
            score_permille: 1_000,
            area_radius_permille: 1_000,
            ricochet_damage_permille: 1_000,
            graze_reward_permille: 1_000,
            overdrive_gain_permille: 1_000,
            ricochet_limit: None,
        }
    }
}

impl HookOutcome {
    #[must_use]
    pub fn is_bounded(self) -> bool {
        (MIN_DAMAGE_PERMILLE..=MAX_DAMAGE_PERMILLE).contains(&self.damage_permille)
            && (MIN_FIRE_RATE_PERMILLE..=MAX_FIRE_RATE_PERMILLE).contains(&self.fire_rate_permille)
            && self.crit_chance_permille <= MAX_CRIT_CHANCE_PERMILLE
            && (1_000..=MAX_CRIT_DAMAGE_PERMILLE).contains(&self.crit_damage_permille)
            && self.extra_projectiles <= MAX_BONUS_COUNT
            && self.pierce <= MAX_BONUS_COUNT
            && self.chain_targets <= MAX_BONUS_COUNT
            && self.shield <= MAX_RESOURCE_BONUS
            && self.healing <= MAX_RESOURCE_BONUS
            && self.credits <= MAX_RESOURCE_BONUS
            && self.rerolls <= MAX_REROLL_BONUS
            && (MIN_UTILITY_MULTIPLIER_PERMILLE..=MAX_UTILITY_MULTIPLIER_PERMILLE)
                .contains(&self.pickup_radius_permille)
            && (MIN_UTILITY_MULTIPLIER_PERMILLE..=2_000).contains(&self.move_speed_permille)
            && self.damage_reduction_permille <= MAX_DAMAGE_REDUCTION_PERMILLE
            && (MIN_UTILITY_MULTIPLIER_PERMILLE..=MAX_UTILITY_MULTIPLIER_PERMILLE)
                .contains(&self.status_duration_permille)
            && (MIN_UTILITY_MULTIPLIER_PERMILLE..=MAX_UTILITY_MULTIPLIER_PERMILLE)
                .contains(&self.score_permille)
            && (MIN_UTILITY_MULTIPLIER_PERMILLE..=4_000).contains(&self.area_radius_permille)
            && (MIN_DAMAGE_PERMILLE..=MAX_DAMAGE_PERMILLE).contains(&self.ricochet_damage_permille)
            && (MIN_UTILITY_MULTIPLIER_PERMILLE..=MAX_UTILITY_MULTIPLIER_PERMILLE)
                .contains(&self.graze_reward_permille)
            && (MIN_UTILITY_MULTIPLIER_PERMILLE..=4_000).contains(&self.overdrive_gain_permille)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RelicSpec {
    pub id: RelicId,
    pub stable_id: &'static str,
    pub tag: RelicTag,
    pub rarity: Rarity,
    pub name_en: &'static str,
    pub name_zh: &'static str,
    pub description: &'static str,
    pub max_stacks: u8,
    pub effect: HookEffect,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CardSpec {
    pub id: CardId,
    pub stable_id: &'static str,
    pub rarity: Rarity,
    pub name_en: &'static str,
    pub name_zh: &'static str,
    pub description: &'static str,
    pub max_stacks: u8,
    pub effect: HookEffect,
}

macro_rules! effect {
    ($event:ident, $condition:ident, $stat:ident, $amount:expr) => {
        HookEffect::new(
            HookEvent::$event,
            HookCondition::$condition,
            HookStat::$stat,
            $amount,
        )
    };
}

macro_rules! relic {
    ($id:ident, $tag:ident, $rarity:ident, $name_en:literal, $name_zh:literal, $description:literal, $event:ident, $condition:ident, $stat:ident, $amount:expr) => {
        RelicSpec {
            id: RelicId::$id,
            stable_id: RelicId::$id.as_str(),
            tag: RelicTag::$tag,
            rarity: Rarity::$rarity,
            name_en: $name_en,
            name_zh: $name_zh,
            description: $description,
            max_stacks: RELIC_STACK_CAP,
            effect: effect!($event, $condition, $stat, $amount),
        }
    };
}

macro_rules! card {
    ($id:ident, $rarity:ident, $name_en:literal, $name_zh:literal, $description:literal, $event:ident, $condition:ident, $stat:ident, $amount:expr) => {
        CardSpec {
            id: CardId::$id,
            stable_id: CardId::$id.as_str(),
            rarity: Rarity::$rarity,
            name_en: $name_en,
            name_zh: $name_zh,
            description: $description,
            max_stacks: CARD_STACK_CAP,
            effect: effect!($event, $condition, $stat, $amount),
        }
    };
}

pub const RELIC_SPECS: [RelicSpec; RELIC_COUNT] = [
    relic!(
        EmberLens,
        Barrage,
        Common,
        "Ember Lens",
        "余烬透镜",
        "Shots strike harder.",
        Shot,
        Any,
        DamagePermille,
        120
    ),
    relic!(
        SiegePrimer,
        Barrage,
        Common,
        "Siege Primer",
        "攻城底火",
        "Hits deal bonus damage to bosses.",
        Hit,
        Boss,
        DamagePermille,
        180
    ),
    relic!(
        VectorCapacitor,
        Barrage,
        Rare,
        "Vector Capacitor",
        "矢量电容",
        "Shots cycle faster.",
        Shot,
        Any,
        FireRatePermille,
        100
    ),
    relic!(
        KillSwitch,
        Barrage,
        Rare,
        "Kill Switch",
        "终结开关",
        "A kill briefly sharpens all damage.",
        Kill,
        Any,
        DamagePermille,
        140
    ),
    relic!(
        OverclockedCoil,
        Barrage,
        Epic,
        "Overclocked Coil",
        "超频线圈",
        "Ricochet shots cycle faster.",
        Shot,
        RicochetWeapon,
        FireRatePermille,
        160
    ),
    relic!(
        BossBane,
        Barrage,
        Epic,
        "Boss Bane",
        "弑首印记",
        "Critical hits against bosses hit harder.",
        Hit,
        Boss,
        CritDamagePermille,
        400
    ),
    relic!(
        LastWord,
        Barrage,
        Legendary,
        "Last Word",
        "最后通牒",
        "Wounded targets take increased damage.",
        Hit,
        LowHealthTarget,
        DamagePermille,
        250
    ),
    relic!(
        SplitCore,
        Barrage,
        Legendary,
        "Split Core",
        "裂变核心",
        "Long combos add a shot to each volley.",
        Shot,
        HighCombo,
        ExtraProjectiles,
        1
    ),
    relic!(
        AegisLattice,
        Bulwark,
        Common,
        "Aegis Lattice",
        "神盾格栅",
        "Gain a small shield at wave start.",
        WaveStart,
        Any,
        Shield,
        12
    ),
    relic!(
        RedlinePlating,
        Bulwark,
        Common,
        "Redline Plating",
        "红线装甲",
        "Incoming hits are reduced.",
        Hit,
        Any,
        DamageReductionPermille,
        50
    ),
    relic!(
        EmergencyCell,
        Bulwark,
        Rare,
        "Emergency Cell",
        "应急能源",
        "Recover health while critically wounded.",
        Hit,
        LowHealthPlayer,
        Healing,
        8
    ),
    relic!(
        GuardianPulse,
        Bulwark,
        Rare,
        "Guardian Pulse",
        "守护脉冲",
        "Restore shield between waves.",
        WaveClear,
        Any,
        Shield,
        18
    ),
    relic!(
        StoicCircuit,
        Bulwark,
        Epic,
        "Stoic Circuit",
        "磐石回路",
        "Boss hits are less punishing.",
        Hit,
        Boss,
        DamageReductionPermille,
        120
    ),
    relic!(
        Countercurrent,
        Bulwark,
        Epic,
        "Countercurrent",
        "逆流回路",
        "Grazing charges the overdrive meter.",
        Graze,
        Any,
        OverdriveGainPermille,
        100
    ),
    relic!(
        SecondHeart,
        Bulwark,
        Legendary,
        "Second Heart",
        "第二心脏",
        "Kills restore a little health.",
        Kill,
        Any,
        Healing,
        4
    ),
    relic!(
        VoidMantle,
        Bulwark,
        Legendary,
        "Void Mantle",
        "虚空披风",
        "A persistent shield buffers each hook.",
        Passive,
        Any,
        Shield,
        2
    ),
    relic!(
        Slipstream,
        Ricochet,
        Common,
        "Slipstream",
        "滑流",
        "Shots cycle faster.",
        Shot,
        Any,
        FireRatePermille,
        80
    ),
    relic!(
        PhaseBoots,
        Ricochet,
        Common,
        "Phase Boots",
        "相位战靴",
        "Moving through hits grants speed.",
        Hit,
        Any,
        MoveSpeedPermille,
        80
    ),
    relic!(
        Afterburn,
        Ricochet,
        Rare,
        "Afterburn",
        "余燃推进",
        "Kills build movement speed.",
        Kill,
        Any,
        MoveSpeedPermille,
        120
    ),
    relic!(
        LongReach,
        Ricochet,
        Rare,
        "Long Reach",
        "远距牵引",
        "Pickups are gathered from farther away.",
        Pickup,
        Any,
        PickupRadiusPermille,
        180
    ),
    relic!(
        Quicksilver,
        Ricochet,
        Epic,
        "Quicksilver",
        "水银步",
        "Grazing briefly increases movement speed.",
        Graze,
        Any,
        MoveSpeedPermille,
        110
    ),
    relic!(
        WarpCoil,
        Ricochet,
        Epic,
        "Warp Coil",
        "曲速线圈",
        "Entering a wave accelerates overdrive gain.",
        WaveStart,
        Any,
        OverdriveGainPermille,
        140
    ),
    relic!(
        Tailwind,
        Ricochet,
        Legendary,
        "Tailwind",
        "顺风脉冲",
        "Wave clears accelerate weapon cycling.",
        WaveClear,
        Any,
        FireRatePermille,
        150
    ),
    relic!(
        MomentumShot,
        Ricochet,
        Legendary,
        "Momentum Shot",
        "动能弹",
        "Long combos amplify shot damage.",
        Shot,
        HighCombo,
        DamagePermille,
        200
    ),
    relic!(
        Payday,
        Command,
        Common,
        "Payday",
        "发薪日",
        "Kills yield extra credits.",
        Kill,
        Any,
        Credits,
        6
    ),
    relic!(
        LuckyStrike,
        Command,
        Common,
        "Lucky Strike",
        "幸运一击",
        "Hits have an improved critical chance.",
        Hit,
        Any,
        CritChancePermille,
        100
    ),
    relic!(
        SalvagersEye,
        Command,
        Rare,
        "Salvager's Eye",
        "拾荒者之眼",
        "Collected drops are worth more.",
        Pickup,
        Any,
        Credits,
        8
    ),
    relic!(
        BountyMark,
        Command,
        Rare,
        "Bounty Mark",
        "悬赏印记",
        "Boss kills award bonus score.",
        Kill,
        Boss,
        ScorePermille,
        220
    ),
    relic!(
        SpareDie,
        Command,
        Epic,
        "Spare Die",
        "备用骰子",
        "Each cleared wave grants a reroll.",
        WaveClear,
        Any,
        Rerolls,
        1
    ),
    relic!(
        Jackpot,
        Command,
        Epic,
        "Jackpot",
        "头奖",
        "Elite kills drop extra credits.",
        Kill,
        Elite,
        Credits,
        18
    ),
    relic!(
        ScavengerKit,
        Command,
        Legendary,
        "Scavenger Kit",
        "拾荒工具组",
        "Pickups attract from greater distance.",
        Pickup,
        Any,
        PickupRadiusPermille,
        240
    ),
    relic!(
        StreakBonus,
        Command,
        Legendary,
        "Streak Bonus",
        "连胜红利",
        "High-combo kills boost score.",
        Kill,
        HighCombo,
        ScorePermille,
        260
    ),
    relic!(
        PrismaticCore,
        Cataclysm,
        Common,
        "Prismatic Core",
        "棱镜核心",
        "Energy hits extend status effects.",
        Hit,
        EnergyWeapon,
        StatusDurationPermille,
        160
    ),
    relic!(
        ChronoSeal,
        Cataclysm,
        Common,
        "Chrono Seal",
        "时序封印",
        "Waves begin with a faster firing cadence.",
        WaveStart,
        Any,
        FireRatePermille,
        90
    ),
    relic!(
        GravityWell,
        Cataclysm,
        Rare,
        "Gravity Well",
        "引力井",
        "Hits enlarge area effects.",
        Hit,
        Any,
        AreaRadiusPermille,
        140
    ),
    relic!(
        EchoRune,
        Cataclysm,
        Rare,
        "Echo Rune",
        "回响符文",
        "Shots can chain to another target.",
        Shot,
        Any,
        ChainTargets,
        1
    ),
    relic!(
        NovaScript,
        Cataclysm,
        Epic,
        "Nova Script",
        "新星咒式",
        "Wave clears charge overdrive.",
        WaveClear,
        Any,
        OverdriveGainPermille,
        180
    ),
    relic!(
        FluxSigil,
        Cataclysm,
        Epic,
        "Flux Sigil",
        "通量印记",
        "Explosive hits deal bonus damage.",
        Hit,
        ExplosiveWeapon,
        DamagePermille,
        150
    ),
    relic!(
        AetherLens,
        Cataclysm,
        Legendary,
        "Aether Lens",
        "以太透镜",
        "Ricochet hits carry more force.",
        Hit,
        RicochetWeapon,
        RicochetDamagePermille,
        180
    ),
    relic!(
        PhaseInk,
        Cataclysm,
        Legendary,
        "Phase Ink",
        "相位墨迹",
        "Grazes lengthen status effects.",
        Graze,
        Any,
        StatusDurationPermille,
        220
    ),
    relic!(
        NeedleArray,
        Execution,
        Common,
        "Needle Array",
        "针刺阵列",
        "Execution shots pierce an extra target.",
        Shot,
        PrecisionWeapon,
        Pierce,
        1
    ),
    relic!(
        Deadeye,
        Execution,
        Common,
        "Deadeye",
        "鹰眼",
        "Hits are more likely to critically strike.",
        Hit,
        Any,
        CritChancePermille,
        140
    ),
    relic!(
        GlassCannon,
        Execution,
        Rare,
        "Glass Cannon",
        "玻璃大炮",
        "Low hull raises shot damage.",
        Shot,
        LowHealthPlayer,
        DamagePermille,
        300
    ),
    relic!(
        MarkedPrey,
        Execution,
        Rare,
        "Marked Prey",
        "标记猎物",
        "Elite targets take bonus damage.",
        Hit,
        Elite,
        DamagePermille,
        210
    ),
    relic!(
        PinpointKill,
        Execution,
        Epic,
        "Pinpoint Kill",
        "精准处决",
        "Execution kills increase score.",
        Kill,
        PrecisionWeapon,
        ScorePermille,
        190
    ),
    relic!(
        FocusDial,
        Execution,
        Epic,
        "Focus Dial",
        "聚焦刻度",
        "Long combos increase critical damage.",
        Shot,
        HighCombo,
        CritDamagePermille,
        280
    ),
    relic!(
        Headhunter,
        Execution,
        Legendary,
        "Headhunter",
        "猎首者",
        "Boss targets take heavier critical hits.",
        Hit,
        Boss,
        CritDamagePermille,
        360
    ),
    relic!(
        PerfectForm,
        Execution,
        Legendary,
        "Perfect Form",
        "完美姿态",
        "Full hull improves shot damage.",
        Shot,
        FullHealth,
        DamagePermille,
        100
    ),
];

pub const CARD_SPECS: [CardSpec; CARD_COUNT] = [
    card!(
        FieldPatch,
        Common,
        "Field Patch",
        "战地修补",
        "Hits restore health while the hull is low.",
        Hit,
        LowHealthPlayer,
        Healing,
        3
    ),
    card!(
        RapidLoader,
        Common,
        "Rapid Loader",
        "快速装填",
        "Shots cycle slightly faster.",
        Shot,
        Any,
        FireRatePermille,
        60
    ),
    card!(
        CopperMagnet,
        Common,
        "Copper Magnet",
        "铜币磁铁",
        "Pickups grant a few extra credits.",
        Pickup,
        Any,
        Credits,
        3
    ),
    card!(
        Broadside,
        Common,
        "Broadside",
        "齐射",
        "Add one projectile to each shot.",
        Shot,
        Any,
        ExtraProjectiles,
        1
    ),
    card!(
        GrazeCapacitor,
        Common,
        "Graze Capacitor",
        "擦弹电容",
        "Grazes charge overdrive faster.",
        Graze,
        Any,
        OverdriveGainPermille,
        60
    ),
    card!(
        ReinforcedHull,
        Common,
        "Reinforced Hull",
        "强化船壳",
        "Reduce damage taken on each hit.",
        Hit,
        Any,
        DamageReductionPermille,
        40
    ),
    card!(
        MarkingRound,
        Common,
        "Marking Round",
        "标记弹",
        "Hits deal more damage to elite targets.",
        Hit,
        Elite,
        DamagePermille,
        90
    ),
    card!(
        QuickStudy,
        Common,
        "Quick Study",
        "快速复盘",
        "Wave clears improve score gain.",
        WaveClear,
        Any,
        ScorePermille,
        100
    ),
    card!(
        ExtraPocket,
        Common,
        "Extra Pocket",
        "额外口袋",
        "Wave clears provide a reroll.",
        WaveClear,
        Any,
        Rerolls,
        1
    ),
    card!(
        PhaseBattery,
        Rare,
        "Phase Battery",
        "相位电池",
        "Start waves with a protective shield.",
        WaveStart,
        Any,
        Shield,
        8
    ),
    card!(
        FocusedBurst,
        Rare,
        "Focused Burst",
        "聚焦爆发",
        "High combos amplify shot damage.",
        Shot,
        HighCombo,
        DamagePermille,
        180
    ),
    card!(
        SalvageDrone,
        Rare,
        "Salvage Drone",
        "回收无人机",
        "Kills return extra credits.",
        Kill,
        Any,
        Credits,
        8
    ),
    card!(
        Penetrator,
        Rare,
        "Penetrator",
        "贯穿弹芯",
        "Shots pierce an additional target.",
        Shot,
        Any,
        Pierce,
        1
    ),
    card!(
        CriticalMass,
        Rare,
        "Critical Mass",
        "临界质量",
        "Critical hits deal more damage.",
        Hit,
        Any,
        CritDamagePermille,
        300
    ),
    card!(
        LongFuse,
        Rare,
        "Long Fuse",
        "长引信",
        "Explosive hits cover a larger area.",
        Hit,
        ExplosiveWeapon,
        AreaRadiusPermille,
        150
    ),
    card!(
        Afterimage,
        Rare,
        "Afterimage",
        "残像",
        "Grazes improve movement speed.",
        Graze,
        Any,
        MoveSpeedPermille,
        80
    ),
    card!(
        ChainReaction,
        Rare,
        "Chain Reaction",
        "链式反应",
        "Energy hits jump to another target.",
        Hit,
        EnergyWeapon,
        ChainTargets,
        1
    ),
    card!(
        GlassRepair,
        Rare,
        "Glass Repair",
        "玻璃修复",
        "Kills mend the hull when critically low.",
        Kill,
        LowHealthPlayer,
        Healing,
        7
    ),
    card!(
        OverdriveEngine,
        Epic,
        "Overdrive Engine",
        "超载引擎",
        "Start waves with faster overdrive gain.",
        WaveStart,
        Any,
        OverdriveGainPermille,
        220
    ),
    card!(
        TimeDilation,
        Epic,
        "Time Dilation",
        "时间膨胀",
        "Shots cycle much faster.",
        Shot,
        Any,
        FireRatePermille,
        170
    ),
    card!(
        LuckyOrbit,
        Epic,
        "Lucky Orbit",
        "幸运轨道",
        "Hits gain a strong critical chance.",
        Hit,
        Any,
        CritChancePermille,
        180
    ),
    card!(
        PrismBomb,
        Epic,
        "Prism Bomb",
        "棱镜炸弹",
        "Energy hits extend status effects.",
        Hit,
        EnergyWeapon,
        StatusDurationPermille,
        240
    ),
    card!(
        TwinNova,
        Epic,
        "Twin Nova",
        "双生新星",
        "Gain a projectile against bosses.",
        Shot,
        Boss,
        ExtraProjectiles,
        1
    ),
    card!(
        NemesisContract,
        Epic,
        "Nemesis Contract",
        "宿敌契约",
        "Hits deal heavy damage to bosses.",
        Hit,
        Boss,
        DamagePermille,
        320
    ),
    card!(
        Starforge,
        Epic,
        "Starforge",
        "铸星炉",
        "Wave clears substantially raise score.",
        WaveClear,
        Any,
        ScorePermille,
        240
    ),
    card!(
        PhaseArmor,
        Epic,
        "Phase Armor",
        "相位护甲",
        "Boss hits are strongly mitigated.",
        Hit,
        Boss,
        DamageReductionPermille,
        110
    ),
    card!(
        RedEnvelope,
        Epic,
        "Red Envelope",
        "红包",
        "Elite kills grant a credit bonus.",
        Kill,
        Elite,
        Credits,
        18
    ),
    card!(
        SingularityCore,
        Legendary,
        "Singularity Core",
        "奇点核心",
        "Hits dramatically expand area effects.",
        Hit,
        Any,
        AreaRadiusPermille,
        320
    ),
    card!(
        InfiniteChamber,
        Legendary,
        "Infinite Chamber",
        "无限弹仓",
        "Shots cycle at a greatly increased rate.",
        Shot,
        Any,
        FireRatePermille,
        240
    ),
    card!(
        GoldenEncore,
        Legendary,
        "Golden Encore",
        "黄金返场",
        "Each cleared wave grants two rerolls.",
        WaveClear,
        Any,
        Rerolls,
        2
    ),
    card!(
        CelestialAim,
        Legendary,
        "Celestial Aim",
        "天穹瞄准",
        "Critical hits devastate boss targets.",
        Hit,
        Boss,
        CritDamagePermille,
        600
    ),
    card!(
        PhoenixProtocol,
        Legendary,
        "Phoenix Protocol",
        "凤凰协议",
        "Kills restore a large amount of low hull.",
        Kill,
        LowHealthPlayer,
        Healing,
        16
    ),
    card!(
        EventHorizon,
        Legendary,
        "Event Horizon",
        "事件视界",
        "Ricochet hits chain across extra targets.",
        Hit,
        RicochetWeapon,
        ChainTargets,
        2
    ),
    card!(
        EternalRicochet,
        Legendary,
        "Eternal Ricochet",
        "永恒弹射",
        "Ricochet damage rises without adding a bounce limit.",
        Hit,
        RicochetWeapon,
        RicochetDamagePermille,
        240
    ),
    card!(
        CrownOfStars,
        Legendary,
        "Crown of Stars",
        "群星之冠",
        "Score gain is always increased.",
        Passive,
        Any,
        ScorePermille,
        200
    ),
    card!(
        PerfectStorm,
        Legendary,
        "Perfect Storm",
        "完美风暴",
        "Long combos add two projectiles per shot.",
        Shot,
        HighCombo,
        ExtraProjectiles,
        2
    ),
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SetBonus {
    pub tag: RelicTag,
    pub pieces: u8,
    pub effect: HookEffect,
}

pub const SET_BONUSES: [SetBonus; 18] = [
    SetBonus {
        tag: RelicTag::Barrage,
        pieces: 2,
        effect: effect!(Hit, Any, DamagePermille, 80),
    },
    SetBonus {
        tag: RelicTag::Barrage,
        pieces: 4,
        effect: effect!(Shot, Any, FireRatePermille, 80),
    },
    SetBonus {
        tag: RelicTag::Barrage,
        pieces: 6,
        effect: effect!(Shot, Any, ExtraProjectiles, 1),
    },
    SetBonus {
        tag: RelicTag::Bulwark,
        pieces: 2,
        effect: effect!(Hit, Any, DamageReductionPermille, 50),
    },
    SetBonus {
        tag: RelicTag::Bulwark,
        pieces: 4,
        effect: effect!(Hit, Any, Shield, 6),
    },
    SetBonus {
        tag: RelicTag::Bulwark,
        pieces: 6,
        effect: effect!(Hit, LowHealthPlayer, Healing, 8),
    },
    SetBonus {
        tag: RelicTag::Ricochet,
        pieces: 2,
        effect: effect!(Passive, Any, MoveSpeedPermille, 80),
    },
    SetBonus {
        tag: RelicTag::Ricochet,
        pieces: 4,
        effect: effect!(Graze, Any, FireRatePermille, 90),
    },
    SetBonus {
        tag: RelicTag::Ricochet,
        pieces: 6,
        effect: effect!(Kill, Any, MoveSpeedPermille, 100),
    },
    SetBonus {
        tag: RelicTag::Command,
        pieces: 2,
        effect: effect!(Kill, Any, Credits, 5),
    },
    SetBonus {
        tag: RelicTag::Command,
        pieces: 4,
        effect: effect!(WaveClear, Any, Rerolls, 1),
    },
    SetBonus {
        tag: RelicTag::Command,
        pieces: 6,
        effect: effect!(Kill, Any, ScorePermille, 160),
    },
    SetBonus {
        tag: RelicTag::Cataclysm,
        pieces: 2,
        effect: effect!(Hit, EnergyWeapon, StatusDurationPermille, 100),
    },
    SetBonus {
        tag: RelicTag::Cataclysm,
        pieces: 4,
        effect: effect!(Shot, Any, ChainTargets, 1),
    },
    SetBonus {
        tag: RelicTag::Cataclysm,
        pieces: 6,
        effect: effect!(WaveStart, Any, OverdriveGainPermille, 150),
    },
    SetBonus {
        tag: RelicTag::Execution,
        pieces: 2,
        effect: effect!(Hit, Any, CritChancePermille, 80),
    },
    SetBonus {
        tag: RelicTag::Execution,
        pieces: 4,
        effect: effect!(Hit, Any, CritDamagePermille, 180),
    },
    SetBonus {
        tag: RelicTag::Execution,
        pieces: 6,
        effect: effect!(Hit, Boss, DamagePermille, 140),
    },
];

#[must_use]
pub const fn relic_spec(id: RelicId) -> &'static RelicSpec {
    &RELIC_SPECS[id.index()]
}

#[must_use]
pub const fn card_spec(id: CardId) -> &'static CardSpec {
    &CARD_SPECS[id.index()]
}

#[must_use]
pub fn draft_cards(seed: u64) -> [CardId; DRAFT_CHOICE_COUNT] {
    let mut choices = CardId::ALL;
    let mut state = seed;
    for index in (1..choices.len()).rev() {
        state = splitmix64(state);
        let selected = (state % (index as u64 + 1)) as usize;
        choices.swap(index, selected);
    }
    [choices[0], choices[1], choices[2]]
}

fn splitmix64(state: u64) -> u64 {
    let mut value = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RunMode {
    Campaign,
    Endless,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BuildError {
    CampaignEquipmentOnly,
    EndlessRelicsOnly,
    CampaignSlotOutOfRange,
    CampaignSlotLocked,
    DuplicateEquippedRelic,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RoguelikeBuild {
    mode: RunMode,
    seed: u64,
    campaign_equipment: [Option<RelicId>; CAMPAIGN_RELIC_SLOTS],
    campaign_relic_capacity: u8,
    endless_relic_stacks: [u8; RELIC_COUNT],
    card_stacks: [u8; CARD_COUNT],
    nonempty_effect_entries: u8,
    relic_set_counts: [u16; RelicTag::ALL.len()],
}

impl RoguelikeBuild {
    #[must_use]
    pub const fn new(mode: RunMode, seed: u64) -> Self {
        Self {
            mode,
            seed,
            campaign_equipment: [None; CAMPAIGN_RELIC_SLOTS],
            campaign_relic_capacity: 1,
            endless_relic_stacks: [0; RELIC_COUNT],
            card_stacks: [0; CARD_COUNT],
            nonempty_effect_entries: 0,
            relic_set_counts: [0; RelicTag::ALL.len()],
        }
    }

    #[must_use]
    pub const fn campaign(seed: u64) -> Self {
        Self::new(RunMode::Campaign, seed)
    }

    #[must_use]
    pub const fn endless(seed: u64) -> Self {
        Self::new(RunMode::Endless, seed)
    }

    #[must_use]
    pub const fn mode(&self) -> RunMode {
        self.mode
    }

    /// Whether this build has any relic or card effect entries.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.nonempty_effect_entries == 0
    }

    #[must_use]
    pub const fn campaign_equipment(&self) -> [Option<RelicId>; CAMPAIGN_RELIC_SLOTS] {
        self.campaign_equipment
    }

    /// Returns the currently unlocked campaign loadout capacity.
    #[must_use]
    pub const fn campaign_relic_capacity(&self) -> u8 {
        self.campaign_relic_capacity
    }

    /// Unlocks campaign relic slots through the requested capacity. Capacity
    /// only increases and is bounded by the three authored equipment slots.
    pub fn unlock_campaign_relic_slots(&mut self, capacity: u8) -> Result<u8, BuildError> {
        if self.mode != RunMode::Campaign {
            return Err(BuildError::CampaignEquipmentOnly);
        }
        self.campaign_relic_capacity = self
            .campaign_relic_capacity
            .max(capacity.max(1).min(CAMPAIGN_RELIC_SLOTS as u8));
        Ok(self.campaign_relic_capacity)
    }

    pub fn equip_campaign_relic(&mut self, slot: usize, relic: RelicId) -> Result<(), BuildError> {
        if self.mode != RunMode::Campaign {
            return Err(BuildError::CampaignEquipmentOnly);
        }
        if slot >= CAMPAIGN_RELIC_SLOTS {
            return Err(BuildError::CampaignSlotOutOfRange);
        }
        if slot >= usize::from(self.campaign_relic_capacity) {
            return Err(BuildError::CampaignSlotLocked);
        }
        if self
            .campaign_equipment
            .iter()
            .enumerate()
            .any(|(index, equipped)| index != slot && *equipped == Some(relic))
        {
            return Err(BuildError::DuplicateEquippedRelic);
        }
        let previous = self.campaign_equipment[slot];
        if previous != Some(relic) {
            if let Some(previous) = previous {
                self.adjust_relic_set(previous, -1);
            } else {
                self.nonempty_effect_entries = self.nonempty_effect_entries.saturating_add(1);
            }
            self.adjust_relic_set(relic, 1);
        }
        self.campaign_equipment[slot] = Some(relic);
        Ok(())
    }

    pub fn unequip_campaign_relic(&mut self, slot: usize) -> Result<Option<RelicId>, BuildError> {
        if self.mode != RunMode::Campaign {
            return Err(BuildError::CampaignEquipmentOnly);
        }
        if slot >= CAMPAIGN_RELIC_SLOTS {
            return Err(BuildError::CampaignSlotOutOfRange);
        }
        let previous = self.campaign_equipment[slot].take();
        if let Some(relic) = previous {
            self.nonempty_effect_entries = self.nonempty_effect_entries.saturating_sub(1);
            self.adjust_relic_set(relic, -1);
        }
        Ok(previous)
    }

    pub fn acquire_relic(&mut self, relic: RelicId, stacks: u8) -> Result<u8, BuildError> {
        if self.mode != RunMode::Endless {
            return Err(BuildError::EndlessRelicsOnly);
        }
        let current = &mut self.endless_relic_stacks[relic.index()];
        let previous = *current;
        *current = current
            .saturating_add(stacks)
            .min(relic_spec(relic).max_stacks);
        let added = *current - previous;
        if added > 0 {
            if previous == 0 {
                self.nonempty_effect_entries = self.nonempty_effect_entries.saturating_add(1);
            }
            self.adjust_relic_set(relic, i16::from(added));
        }
        Ok(added)
    }

    pub fn acquire_card(&mut self, card: CardId, stacks: u8) -> u8 {
        let current = &mut self.card_stacks[card.index()];
        let previous = *current;
        *current = current
            .saturating_add(stacks)
            .min(card_spec(card).max_stacks);
        let added = *current - previous;
        if added > 0 && previous == 0 {
            self.nonempty_effect_entries = self.nonempty_effect_entries.saturating_add(1);
        }
        added
    }

    #[must_use]
    pub const fn card_stacks(&self, card: CardId) -> u8 {
        self.card_stacks[card.index()]
    }

    #[must_use]
    pub fn relic_stacks(&self, relic: RelicId) -> u8 {
        match self.mode {
            RunMode::Campaign => self
                .campaign_equipment
                .iter()
                .filter(|equipped| **equipped == Some(relic))
                .count() as u8,
            RunMode::Endless => self.endless_relic_stacks[relic.index()],
        }
    }

    #[must_use]
    pub fn relic_set_pieces(&self, tag: RelicTag) -> u16 {
        self.relic_set_counts[tag.index()]
    }

    fn adjust_relic_set(&mut self, relic: RelicId, delta: i16) {
        let set_count = &mut self.relic_set_counts[relic_spec(relic).tag.index()];
        if delta >= 0 {
            *set_count = set_count.saturating_add(delta as u16);
        } else {
            *set_count = set_count.saturating_sub(delta.unsigned_abs());
        }
    }

    #[must_use]
    pub fn next_draft(&mut self) -> [CardId; DRAFT_CHOICE_COUNT] {
        let offer = draft_cards(self.seed);
        self.seed = splitmix64(self.seed);
        offer
    }

    #[must_use]
    pub fn apply(&self, context: HookContext) -> HookOutcome {
        let mut outcome = HookOutcome {
            ricochet_limit: context.ricochet_limit,
            ..HookOutcome::default()
        };

        if self.is_empty() {
            return outcome;
        }

        for spec in &RELIC_SPECS {
            let stacks = self.relic_stacks(spec.id);
            if stacks > 0 && effect_matches(spec.effect, context) {
                apply_effect(&mut outcome, spec.effect, stacks);
            }
        }

        for spec in &CARD_SPECS {
            let stacks = self.card_stacks[spec.id.index()];
            if stacks > 0 && effect_matches(spec.effect, context) {
                apply_effect(&mut outcome, spec.effect, stacks);
            }
        }

        for bonus in SET_BONUSES {
            if self.relic_set_pieces(bonus.tag) >= u16::from(bonus.pieces)
                && effect_matches(bonus.effect, context)
            {
                apply_effect(&mut outcome, bonus.effect, 1);
            }
        }

        outcome
    }

    /// Writes all build selections, stacks and future draft RNG state for the
    /// deterministic world checkpoint hash.
    pub fn write_state(&self, mut write: impl FnMut(u64)) {
        write(self.mode as u64);
        write(self.seed);
        write(u64::from(self.campaign_relic_capacity));
        for relic in self.campaign_equipment {
            write(relic.map_or(u64::MAX, |id| id as u64));
        }
        for stacks in self.endless_relic_stacks {
            write(u64::from(stacks));
        }
        for stacks in self.card_stacks {
            write(u64::from(stacks));
        }
    }
}

impl Default for RoguelikeBuild {
    fn default() -> Self {
        Self::campaign(0)
    }
}

fn effect_matches(effect: HookEffect, context: HookContext) -> bool {
    if effect.event != context.event {
        return false;
    }
    match effect.condition {
        HookCondition::Any => true,
        HookCondition::Boss => context.is_boss,
        HookCondition::Elite => context.is_elite,
        HookCondition::LowHealthTarget => context.target_health_permille <= 250,
        HookCondition::HighCombo => context.combo >= 10,
        HookCondition::FullHealth => context.player_health_permille >= 1_000,
        HookCondition::LowHealthPlayer => context.player_health_permille <= 250,
        HookCondition::RicochetWeapon => context.weapon == WeaponClass::Ricochet,
        HookCondition::KineticWeapon => context.weapon == WeaponClass::Kinetic,
        HookCondition::EnergyWeapon => context.weapon == WeaponClass::Energy,
        HookCondition::ExplosiveWeapon => context.weapon == WeaponClass::Explosive,
        HookCondition::PrecisionWeapon => context.weapon == WeaponClass::Precision,
        HookCondition::AtLeastThreeBounces => context.wall_bounces >= 3,
    }
}

fn apply_effect(outcome: &mut HookOutcome, effect: HookEffect, stacks: u8) {
    let delta = i32::from(effect.amount).saturating_mul(i32::from(stacks));
    match effect.stat {
        HookStat::DamagePermille => {
            outcome.damage_permille = bounded_add(
                outcome.damage_permille,
                delta,
                MIN_DAMAGE_PERMILLE,
                MAX_DAMAGE_PERMILLE,
            );
        }
        HookStat::FireRatePermille => {
            outcome.fire_rate_permille = bounded_add(
                outcome.fire_rate_permille,
                delta,
                MIN_FIRE_RATE_PERMILLE,
                MAX_FIRE_RATE_PERMILLE,
            );
        }
        HookStat::CritChancePermille => {
            outcome.crit_chance_permille = bounded_add(
                outcome.crit_chance_permille,
                delta,
                0,
                MAX_CRIT_CHANCE_PERMILLE,
            );
        }
        HookStat::CritDamagePermille => {
            outcome.crit_damage_permille = bounded_add(
                outcome.crit_damage_permille,
                delta,
                1_000,
                MAX_CRIT_DAMAGE_PERMILLE,
            );
        }
        HookStat::ExtraProjectiles => {
            outcome.extra_projectiles =
                bounded_add_u8(outcome.extra_projectiles, delta, 0, MAX_BONUS_COUNT);
        }
        HookStat::Pierce => {
            outcome.pierce = bounded_add_u8(outcome.pierce, delta, 0, MAX_BONUS_COUNT);
        }
        HookStat::ChainTargets => {
            outcome.chain_targets =
                bounded_add_u8(outcome.chain_targets, delta, 0, MAX_BONUS_COUNT);
        }
        HookStat::Shield => {
            outcome.shield = bounded_add(outcome.shield, delta, 0, MAX_RESOURCE_BONUS);
        }
        HookStat::Healing => {
            outcome.healing = bounded_add(outcome.healing, delta, 0, MAX_RESOURCE_BONUS);
        }
        HookStat::Credits => {
            outcome.credits = bounded_add(outcome.credits, delta, 0, MAX_RESOURCE_BONUS);
        }
        HookStat::Rerolls => {
            outcome.rerolls = bounded_add_u8(outcome.rerolls, delta, 0, MAX_REROLL_BONUS);
        }
        HookStat::PickupRadiusPermille => {
            outcome.pickup_radius_permille = bounded_add(
                outcome.pickup_radius_permille,
                delta,
                MIN_UTILITY_MULTIPLIER_PERMILLE,
                MAX_UTILITY_MULTIPLIER_PERMILLE,
            );
        }
        HookStat::MoveSpeedPermille => {
            outcome.move_speed_permille =
                bounded_add(outcome.move_speed_permille, delta, 250, 2_000);
        }
        HookStat::DamageReductionPermille => {
            outcome.damage_reduction_permille = bounded_add(
                outcome.damage_reduction_permille,
                delta,
                0,
                MAX_DAMAGE_REDUCTION_PERMILLE,
            );
        }
        HookStat::StatusDurationPermille => {
            outcome.status_duration_permille = bounded_add(
                outcome.status_duration_permille,
                delta,
                MIN_UTILITY_MULTIPLIER_PERMILLE,
                MAX_UTILITY_MULTIPLIER_PERMILLE,
            );
        }
        HookStat::ScorePermille => {
            outcome.score_permille = bounded_add(
                outcome.score_permille,
                delta,
                MIN_UTILITY_MULTIPLIER_PERMILLE,
                MAX_UTILITY_MULTIPLIER_PERMILLE,
            );
        }
        HookStat::AreaRadiusPermille => {
            outcome.area_radius_permille =
                bounded_add(outcome.area_radius_permille, delta, 250, 4_000);
        }
        HookStat::RicochetDamagePermille => {
            outcome.ricochet_damage_permille = bounded_add(
                outcome.ricochet_damage_permille,
                delta,
                MIN_DAMAGE_PERMILLE,
                MAX_DAMAGE_PERMILLE,
            );
        }
        HookStat::GrazeRewardPermille => {
            outcome.graze_reward_permille = bounded_add(
                outcome.graze_reward_permille,
                delta,
                MIN_UTILITY_MULTIPLIER_PERMILLE,
                MAX_UTILITY_MULTIPLIER_PERMILLE,
            );
        }
        HookStat::OverdriveGainPermille => {
            outcome.overdrive_gain_permille =
                bounded_add(outcome.overdrive_gain_permille, delta, 250, 4_000);
        }
    }
}

fn bounded_add(value: u16, delta: i32, minimum: u16, maximum: u16) -> u16 {
    (i32::from(value) + delta).clamp(i32::from(minimum), i32::from(maximum)) as u16
}

fn bounded_add_u8(value: u8, delta: i32, minimum: u8, maximum: u8) -> u8 {
    (i32::from(value) + delta).clamp(i32::from(minimum), i32::from(maximum)) as u8
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{
        apply_effect, card_spec, draft_cards, effect_matches, relic_spec, BuildError, CardId,
        HookCondition, HookContext, HookEffect, HookEvent, HookOutcome, HookStat, Rarity, RelicId,
        RelicTag, RoguelikeBuild, WeaponClass, CAMPAIGN_RELIC_SLOTS, CARD_COUNT, CARD_SPECS,
        DRAFT_CHOICE_COUNT, MAX_BONUS_COUNT, MAX_CRIT_CHANCE_PERMILLE, MAX_CRIT_DAMAGE_PERMILLE,
        MAX_DAMAGE_PERMILLE, MAX_DAMAGE_REDUCTION_PERMILLE, MAX_FIRE_RATE_PERMILLE,
        MAX_REROLL_BONUS, MAX_RESOURCE_BONUS, MAX_UTILITY_MULTIPLIER_PERMILLE, MIN_DAMAGE_PERMILLE,
        MIN_FIRE_RATE_PERMILLE, MIN_UTILITY_MULTIPLIER_PERMILLE, RELIC_COUNT, RELIC_SPECS,
        SET_BONUSES,
    };

    fn event_context(event: HookEvent) -> HookContext {
        HookContext::new(event)
    }

    fn matching_context(effect: HookEffect) -> HookContext {
        let mut context = event_context(effect.event);
        match effect.condition {
            HookCondition::Any => {}
            HookCondition::Boss => context.is_boss = true,
            HookCondition::Elite => context.is_elite = true,
            HookCondition::LowHealthTarget => context.target_health_permille = 250,
            HookCondition::HighCombo => context.combo = 10,
            HookCondition::FullHealth => context.player_health_permille = 1_000,
            HookCondition::LowHealthPlayer => context.player_health_permille = 250,
            HookCondition::RicochetWeapon => context.weapon = WeaponClass::Ricochet,
            HookCondition::KineticWeapon => context.weapon = WeaponClass::Kinetic,
            HookCondition::EnergyWeapon => context.weapon = WeaponClass::Energy,
            HookCondition::ExplosiveWeapon => context.weapon = WeaponClass::Explosive,
            HookCondition::PrecisionWeapon => context.weapon = WeaponClass::Precision,
            HookCondition::AtLeastThreeBounces => context.wall_bounces = 3,
        }
        context
    }

    fn stat_value(outcome: HookOutcome, stat: HookStat) -> u16 {
        match stat {
            HookStat::DamagePermille => outcome.damage_permille,
            HookStat::FireRatePermille => outcome.fire_rate_permille,
            HookStat::CritChancePermille => outcome.crit_chance_permille,
            HookStat::CritDamagePermille => outcome.crit_damage_permille,
            HookStat::ExtraProjectiles => u16::from(outcome.extra_projectiles),
            HookStat::Pierce => u16::from(outcome.pierce),
            HookStat::ChainTargets => u16::from(outcome.chain_targets),
            HookStat::Shield => outcome.shield,
            HookStat::Healing => outcome.healing,
            HookStat::Credits => outcome.credits,
            HookStat::Rerolls => u16::from(outcome.rerolls),
            HookStat::PickupRadiusPermille => outcome.pickup_radius_permille,
            HookStat::MoveSpeedPermille => outcome.move_speed_permille,
            HookStat::DamageReductionPermille => outcome.damage_reduction_permille,
            HookStat::StatusDurationPermille => outcome.status_duration_permille,
            HookStat::ScorePermille => outcome.score_permille,
            HookStat::AreaRadiusPermille => outcome.area_radius_permille,
            HookStat::RicochetDamagePermille => outcome.ricochet_damage_permille,
            HookStat::GrazeRewardPermille => outcome.graze_reward_permille,
            HookStat::OverdriveGainPermille => outcome.overdrive_gain_permille,
        }
    }

    #[test]
    fn catalogues_have_expected_counts_tags_rarities_and_unique_stable_ids() {
        assert_eq!(RELIC_SPECS.len(), RELIC_COUNT);
        assert_eq!(CARD_SPECS.len(), CARD_COUNT);

        let mut relic_tag_counts = [0_u8; 6];
        let mut relic_ids = BTreeSet::new();
        for (index, relic) in RELIC_SPECS.iter().enumerate() {
            assert_eq!(relic.id, RelicId::ALL[index]);
            assert_eq!(relic.stable_id, relic.id.as_str());
            assert!(!relic.name_en.is_empty());
            assert!(!relic.name_zh.is_empty());
            assert!(!relic.description.is_empty());
            assert_ne!(relic.effect.amount, 0);
            assert!(relic_ids.insert(relic.stable_id));
            relic_tag_counts[relic.tag as usize] += 1;
        }
        assert_eq!(relic_tag_counts, [8; 6]);

        let mut card_rarity_counts = [0_u8; 4];
        let mut card_ids = BTreeSet::new();
        for (index, card) in CARD_SPECS.iter().enumerate() {
            assert_eq!(card.id, CardId::ALL[index]);
            assert_eq!(card.stable_id, card.id.as_str());
            assert!(!card.name_en.is_empty());
            assert!(!card.name_zh.is_empty());
            assert!(!card.description.is_empty());
            assert_ne!(card.effect.amount, 0);
            assert!(card_ids.insert(card.stable_id));
            card_rarity_counts[card.rarity as usize] += 1;
        }
        assert_eq!(card_rarity_counts, [9; 4]);
        assert!(relic_ids.is_disjoint(&card_ids));

        assert_eq!(RelicTag::ALL.len(), 6);
        assert_eq!(Rarity::ALL.len(), 4);
    }

    #[test]
    fn every_relic_and_card_has_a_live_matching_hook() {
        let neutral = HookOutcome::default();
        for spec in RELIC_SPECS {
            let mut build = RoguelikeBuild::endless(23);
            build.acquire_relic(spec.id, 1).unwrap();
            let outcome = build.apply(matching_context(spec.effect));
            assert_ne!(
                stat_value(outcome, spec.effect.stat),
                stat_value(neutral, spec.effect.stat),
                "{} did not affect its declared hook stat",
                spec.stable_id
            );
        }

        for spec in CARD_SPECS {
            let mut build = RoguelikeBuild::endless(29);
            build.acquire_card(spec.id, 1);
            let outcome = build.apply(matching_context(spec.effect));
            assert_ne!(
                stat_value(outcome, spec.effect.stat),
                stat_value(neutral, spec.effect.stat),
                "{} did not affect its declared hook stat",
                spec.stable_id
            );
        }
    }

    #[test]
    fn draft_is_seeded_and_returns_three_distinct_cards() {
        let seed = 0xD1CE_BA5E_1234_5678;
        let offer = draft_cards(seed);
        assert_eq!(offer, draft_cards(seed));
        assert_eq!(offer.len(), DRAFT_CHOICE_COUNT);
        assert_ne!(offer[0], offer[1]);
        assert_ne!(offer[0], offer[2]);
        assert_ne!(offer[1], offer[2]);
        assert!(offer
            .iter()
            .all(|card| CARD_SPECS.iter().any(|spec| spec.id == *card)));

        let mut first = RoguelikeBuild::campaign(seed);
        let mut second = RoguelikeBuild::campaign(seed);
        assert_eq!(first.next_draft(), second.next_draft());
        assert_eq!(first.next_draft(), second.next_draft());
    }

    #[test]
    fn relic_and_card_hooks_change_only_matching_events_and_conditions() {
        let mut build = RoguelikeBuild::campaign(7);
        build.equip_campaign_relic(0, RelicId::EmberLens).unwrap();
        build.unlock_campaign_relic_slots(2).unwrap();
        build.equip_campaign_relic(1, RelicId::SiegePrimer).unwrap();
        build.acquire_card(CardId::Penetrator, 1);

        let passive = build.apply(event_context(HookEvent::Passive));
        assert_eq!(passive.damage_permille, 1_000);
        assert_eq!(passive.pierce, 0);

        let mut shot = event_context(HookEvent::Shot);
        shot.weapon = WeaponClass::Kinetic;
        let shot = build.apply(shot);
        assert_eq!(shot.damage_permille, 1_120);
        assert_eq!(shot.pierce, 1);

        let mut boss_hit = event_context(HookEvent::Hit);
        boss_hit.is_boss = true;
        assert_eq!(build.apply(boss_hit).damage_permille, 1_260);
    }

    #[test]
    fn legendary_ricochet_card_preserves_unlimited_w1_bounces() {
        let mut build = RoguelikeBuild::endless(11);
        assert_eq!(build.acquire_card(CardId::EternalRicochet, 1), 1);

        let mut hit = event_context(HookEvent::Hit);
        hit.weapon = WeaponClass::Ricochet;
        hit.wall_bounces = u16::MAX;
        hit.ricochet_limit = None;
        let outcome = build.apply(hit);
        assert_eq!(outcome.ricochet_damage_permille, 1_240);
        assert_eq!(outcome.ricochet_limit, None);
        assert!(outcome.is_bounded());
    }

    #[test]
    fn campaign_relic_slots_unlock_sequentially_and_endless_stacks_are_capped() {
        let mut campaign = RoguelikeBuild::default();
        assert_eq!(campaign.campaign_relic_capacity(), 1);
        campaign
            .equip_campaign_relic(0, RelicId::EmberLens)
            .unwrap();
        assert_eq!(
            campaign.equip_campaign_relic(1, RelicId::AegisLattice),
            Err(BuildError::CampaignSlotLocked)
        );
        assert_eq!(campaign.unlock_campaign_relic_slots(2), Ok(2));
        campaign
            .equip_campaign_relic(1, RelicId::AegisLattice)
            .unwrap();
        assert_eq!(
            campaign.equip_campaign_relic(1, RelicId::EmberLens),
            Err(BuildError::DuplicateEquippedRelic)
        );
        assert_eq!(
            campaign.equip_campaign_relic(2, RelicId::Slipstream),
            Err(BuildError::CampaignSlotLocked)
        );
        assert_eq!(campaign.unlock_campaign_relic_slots(3), Ok(3));
        campaign
            .equip_campaign_relic(2, RelicId::Slipstream)
            .unwrap();
        assert_eq!(campaign.campaign_equipment().len(), CAMPAIGN_RELIC_SLOTS);
        assert_eq!(campaign.campaign_relic_capacity(), 3);
        assert_eq!(campaign.unlock_campaign_relic_slots(1), Ok(3));
        assert_eq!(campaign.unlock_campaign_relic_slots(u8::MAX), Ok(3));
        assert_eq!(
            campaign.equip_campaign_relic(3, RelicId::Payday),
            Err(BuildError::CampaignSlotOutOfRange)
        );
        assert_eq!(
            campaign.equip_campaign_relic(2, RelicId::EmberLens),
            Err(BuildError::DuplicateEquippedRelic)
        );
        assert_eq!(campaign.relic_stacks(RelicId::EmberLens), 1);
        assert_eq!(
            campaign.acquire_relic(RelicId::Payday, 1),
            Err(BuildError::EndlessRelicsOnly)
        );

        let mut endless = RoguelikeBuild::endless(13);
        assert_eq!(endless.acquire_relic(RelicId::Payday, u8::MAX), Ok(99));
        assert_eq!(endless.acquire_relic(RelicId::Payday, 1), Ok(0));
        assert_eq!(endless.relic_stacks(RelicId::Payday), 99);
        assert_eq!(endless.acquire_card(CardId::Broadside, u8::MAX), 9);
        assert_eq!(endless.acquire_card(CardId::Broadside, 1), 0);
        assert_eq!(endless.card_stacks(CardId::Broadside), 9);
        assert_eq!(
            endless.equip_campaign_relic(0, RelicId::EmberLens),
            Err(BuildError::CampaignEquipmentOnly)
        );
        assert_eq!(
            endless.unlock_campaign_relic_slots(3),
            Err(BuildError::CampaignEquipmentOnly)
        );
        assert_eq!(endless.campaign_relic_capacity(), 1);
    }

    #[test]
    fn relic_sets_activate_at_two_four_and_six_pieces() {
        let mut build = RoguelikeBuild::endless(17);
        let assault = [
            RelicId::EmberLens,
            RelicId::SiegePrimer,
            RelicId::VectorCapacitor,
            RelicId::KillSwitch,
            RelicId::OverclockedCoil,
            RelicId::BossBane,
        ];
        for relic in assault.iter().take(2).copied() {
            build.acquire_relic(relic, 1).unwrap();
        }
        assert_eq!(build.relic_set_pieces(RelicTag::Barrage), 2);
        let hit = build.apply(event_context(HookEvent::Hit));
        assert_eq!(hit.damage_permille, 1_080);

        for relic in assault.iter().skip(2).take(2).copied() {
            build.acquire_relic(relic, 1).unwrap();
        }
        assert_eq!(build.relic_set_pieces(RelicTag::Barrage), 4);
        let mut shot = event_context(HookEvent::Shot);
        shot.weapon = WeaponClass::Ricochet;
        assert_eq!(build.apply(shot).fire_rate_permille, 1_180);

        build.acquire_relic(RelicId::LastWord, 1).unwrap();
        build.acquire_relic(RelicId::SplitCore, 1).unwrap();
        assert_eq!(build.relic_set_pieces(RelicTag::Barrage), 6);
        shot.combo = 0;
        assert_eq!(build.apply(shot).extra_projectiles, 1);

        assert_eq!(
            SET_BONUSES.iter().filter(|bonus| bonus.pieces == 2).count(),
            6
        );
        assert_eq!(
            SET_BONUSES.iter().filter(|bonus| bonus.pieces == 4).count(),
            6
        );
        assert_eq!(
            SET_BONUSES.iter().filter(|bonus| bonus.pieces == 6).count(),
            6
        );
    }

    #[test]
    fn empty_build_uses_default_hook_values_and_tracks_effect_entry_lifecycle() {
        let mut build = RoguelikeBuild::campaign(0xE001);
        let mut context = HookContext::new(HookEvent::Passive);
        context.ricochet_limit = Some(7);
        assert!(build.is_empty());
        assert_eq!(
            build.apply(context),
            HookOutcome {
                ricochet_limit: Some(7),
                ..HookOutcome::default()
            }
        );

        build.equip_campaign_relic(0, RelicId::EmberLens).unwrap();
        assert!(!build.is_empty());
        assert_eq!(build.relic_set_pieces(RelicTag::Barrage), 1);
        build.unequip_campaign_relic(0).unwrap();
        assert!(build.is_empty());
        assert_eq!(build.relic_set_pieces(RelicTag::Barrage), 0);

        let mut endless = RoguelikeBuild::endless(0xE002);
        endless.acquire_relic(RelicId::EmberLens, 3).unwrap();
        endless.acquire_card(CardId::FieldPatch, 1);
        assert_eq!(endless.relic_set_pieces(RelicTag::Barrage), 3);
        endless.acquire_relic(RelicId::EmberLens, u8::MAX).unwrap();
        assert_eq!(endless.relic_set_pieces(RelicTag::Barrage), 99);
    }

    #[test]
    fn every_relic_tag_set_bonus_activates_at_its_declared_piece_count() {
        for bonus in SET_BONUSES {
            let tagged_relics = RELIC_SPECS
                .iter()
                .filter(|spec| spec.tag == bonus.tag)
                .map(|spec| spec.id)
                .collect::<Vec<_>>();
            assert!(usize::from(bonus.pieces) <= tagged_relics.len());

            let mut below_threshold = RoguelikeBuild::endless(0x5E7_B0A5);
            for relic in tagged_relics.iter().take(usize::from(bonus.pieces) - 1) {
                below_threshold.acquire_relic(*relic, 1).unwrap();
            }
            assert_eq!(
                below_threshold.relic_set_pieces(bonus.tag),
                u16::from(bonus.pieces - 1)
            );

            let context = matching_context(bonus.effect);
            let before = below_threshold.apply(context);
            let threshold_relic = tagged_relics[usize::from(bonus.pieces) - 1];
            let threshold_effect = relic_spec(threshold_relic).effect;
            let mut expected = before;
            if effect_matches(threshold_effect, context) {
                apply_effect(&mut expected, threshold_effect, 1);
            }
            apply_effect(&mut expected, bonus.effect, 1);

            below_threshold.acquire_relic(threshold_relic, 1).unwrap();
            assert_eq!(
                below_threshold.relic_set_pieces(bonus.tag),
                u16::from(bonus.pieces),
                "{}-piece {:?} set did not reach its threshold",
                bonus.pieces,
                bonus.tag
            );
            assert_eq!(
                below_threshold.apply(context),
                expected,
                "{}-piece {:?} set bonus did not apply as authored",
                bonus.pieces,
                bonus.tag
            );
        }
    }

    #[test]
    fn stacked_build_outputs_remain_within_gameplay_bounds() {
        let mut build = RoguelikeBuild::endless(19);
        for spec in RELIC_SPECS {
            build.acquire_relic(spec.id, u8::MAX).unwrap();
        }
        for spec in CARD_SPECS {
            build.acquire_card(spec.id, u8::MAX);
        }

        for event in [
            HookEvent::Passive,
            HookEvent::Shot,
            HookEvent::Hit,
            HookEvent::Kill,
            HookEvent::Graze,
            HookEvent::Pickup,
            HookEvent::WaveStart,
            HookEvent::WaveClear,
        ] {
            let mut context = event_context(event);
            context.weapon = WeaponClass::Ricochet;
            context.is_boss = true;
            context.is_elite = true;
            context.target_health_permille = 0;
            context.player_health_permille = 0;
            context.combo = u16::MAX;
            context.wall_bounces = u16::MAX;
            context.ricochet_limit = None;
            let outcome: HookOutcome = build.apply(context);
            assert!(
                outcome.is_bounded(),
                "unbounded outcome for {event:?}: {outcome:?}"
            );
            assert!((MIN_DAMAGE_PERMILLE..=MAX_DAMAGE_PERMILLE).contains(&outcome.damage_permille));
            assert!((MIN_FIRE_RATE_PERMILLE..=MAX_FIRE_RATE_PERMILLE)
                .contains(&outcome.fire_rate_permille));
            assert!(outcome.crit_chance_permille <= MAX_CRIT_CHANCE_PERMILLE);
            assert!(outcome.crit_damage_permille <= MAX_CRIT_DAMAGE_PERMILLE);
            assert!(outcome.extra_projectiles <= MAX_BONUS_COUNT);
            assert!(outcome.damage_reduction_permille <= MAX_DAMAGE_REDUCTION_PERMILLE);
            assert!(outcome.shield <= MAX_RESOURCE_BONUS);
            assert!(outcome.rerolls <= MAX_REROLL_BONUS);
            assert!(
                (MIN_UTILITY_MULTIPLIER_PERMILLE..=MAX_UTILITY_MULTIPLIER_PERMILLE)
                    .contains(&outcome.score_permille)
            );
        }

        assert_eq!(
            relic_spec(RelicId::EmberLens).stable_id,
            "relic.barrage.ember_lens"
        );
        assert_eq!(card_spec(CardId::EternalRicochet).rarity, Rarity::Legendary);
    }
}
