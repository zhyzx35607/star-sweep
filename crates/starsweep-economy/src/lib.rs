//! Parameterized progression economy, meta progression, and save migration.

use core::fmt;

pub const CAMPAIGN_LEVELS: u16 = 300;
pub const PRESTIGE_MAX: u8 = 20;
pub const TECH_NODE_COUNT: usize = 24;
pub const SAVE_SCHEMA_VERSION: u16 = 3;
pub const ACHIEVEMENT_COUNT: usize = 60;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AchievementCategory {
    Campaign,
    Boss,
    Arsenal,
    Elemental,
    Combat,
    Squadron,
}

impl AchievementCategory {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Campaign => "战役",
            Self::Boss => "Boss 战",
            Self::Arsenal => "武器",
            Self::Elemental => "元素反应",
            Self::Combat => "战斗",
            Self::Squadron => "舰队",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AchievementGoal {
    FirstSortie,
    CampaignClear(u16),
    Prestige,
    BossKills(u16),
    BossParts(u16),
    BossPhase(u8),
    SurvivalTicks(u64),
    LivesAtCampaignClear(u8),
    WeaponFired(u8),
    AllWeaponsFired,
    FusionTriggered,
    ElementReaction(u8),
    ShotsFired(u64),
    Eliminations(u64),
    Grazes(u64),
    ComboRank(u8),
    Overdrives(u16),
    SquadSize(u8),
    FullHullCampaignClear,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Achievement {
    pub id: u8,
    pub category: AchievementCategory,
    pub title: &'static str,
    pub description: &'static str,
    pub star_shards: u16,
    pub goal: AchievementGoal,
}

const fn make_achievement(
    id: u8,
    category: AchievementCategory,
    title: &'static str,
    description: &'static str,
    star_shards: u16,
    goal: AchievementGoal,
) -> Achievement {
    Achievement {
        id,
        category,
        title,
        description,
        star_shards,
        goal,
    }
}

/// Stable career achievements. IDs map directly to the existing v3 save bitset.
pub const ACHIEVEMENTS: [Achievement; ACHIEVEMENT_COUNT] = [
    make_achievement(
        0,
        AchievementCategory::Campaign,
        "初次出击",
        "完成首次有效模拟帧。",
        1,
        AchievementGoal::FirstSortie,
    ),
    make_achievement(
        1,
        AchievementCategory::Campaign,
        "首战告捷",
        "完成第 1 关战役。",
        1,
        AchievementGoal::CampaignClear(1),
    ),
    make_achievement(
        2,
        AchievementCategory::Campaign,
        "前线开拓者",
        "完成第 10 关战役。",
        2,
        AchievementGoal::CampaignClear(10),
    ),
    make_achievement(
        3,
        AchievementCategory::Campaign,
        "星区先锋",
        "完成第 25 关战役。",
        3,
        AchievementGoal::CampaignClear(25),
    ),
    make_achievement(
        4,
        AchievementCategory::Campaign,
        "五十关航程",
        "完成第 50 关战役。",
        5,
        AchievementGoal::CampaignClear(50),
    ),
    make_achievement(
        5,
        AchievementCategory::Campaign,
        "百关老兵",
        "完成第 100 关战役。",
        8,
        AchievementGoal::CampaignClear(100),
    ),
    make_achievement(
        6,
        AchievementCategory::Campaign,
        "晶界远征",
        "完成第 150 关战役。",
        10,
        AchievementGoal::CampaignClear(150),
    ),
    make_achievement(
        7,
        AchievementCategory::Campaign,
        "深空守望者",
        "完成第 200 关战役。",
        15,
        AchievementGoal::CampaignClear(200),
    ),
    make_achievement(
        8,
        AchievementCategory::Campaign,
        "虚空航行者",
        "完成第 250 关战役。",
        20,
        AchievementGoal::CampaignClear(250),
    ),
    make_achievement(
        9,
        AchievementCategory::Campaign,
        "星穹终章",
        "完成第 300 关战役。",
        50,
        AchievementGoal::CampaignClear(300),
    ),
    make_achievement(
        10,
        AchievementCategory::Boss,
        "破局者",
        "在一场出击中击败 1 名 Boss。",
        2,
        AchievementGoal::BossKills(1),
    ),
    make_achievement(
        11,
        AchievementCategory::Boss,
        "连战不退",
        "在一场出击中击败 5 名 Boss。",
        5,
        AchievementGoal::BossKills(5),
    ),
    make_achievement(
        12,
        AchievementCategory::Boss,
        "Boss 猎手",
        "在一场出击中击败 20 名 Boss。",
        20,
        AchievementGoal::BossKills(20),
    ),
    make_achievement(
        13,
        AchievementCategory::Boss,
        "弱点打击",
        "摧毁 1 个 Boss 部件。",
        2,
        AchievementGoal::BossParts(1),
    ),
    make_achievement(
        14,
        AchievementCategory::Boss,
        "拆解专家",
        "在一场出击中摧毁 10 个 Boss 部件。",
        8,
        AchievementGoal::BossParts(10),
    ),
    make_achievement(
        15,
        AchievementCategory::Boss,
        "深入核心",
        "将一名 Boss 推进至第二阶段。",
        3,
        AchievementGoal::BossPhase(2),
    ),
    make_achievement(
        16,
        AchievementCategory::Boss,
        "终局压力",
        "将一名 Boss 推进至第三阶段。",
        5,
        AchievementGoal::BossPhase(3),
    ),
    make_achievement(
        17,
        AchievementCategory::Boss,
        "坚守阵线",
        "在一场出击中存活 60 秒。",
        2,
        AchievementGoal::SurvivalTicks(3_600),
    ),
    make_achievement(
        18,
        AchievementCategory::Campaign,
        "星穹升阶",
        "完成一次声望升阶。",
        10,
        AchievementGoal::Prestige,
    ),
    make_achievement(
        19,
        AchievementCategory::Boss,
        "满编返航",
        "以至少 3 条生命完成战役关卡。",
        5,
        AchievementGoal::LivesAtCampaignClear(3),
    ),
    make_achievement(
        20,
        AchievementCategory::Arsenal,
        "能量弹珠",
        "发射 w1 能量炮。",
        1,
        AchievementGoal::WeaponFired(0),
    ),
    make_achievement(
        21,
        AchievementCategory::Arsenal,
        "日冕熔流",
        "发射 w2 火焰喷射器。",
        1,
        AchievementGoal::WeaponFired(1),
    ),
    make_achievement(
        22,
        AchievementCategory::Arsenal,
        "轨道激光",
        "发射 w3 激光炮。",
        1,
        AchievementGoal::WeaponFired(2),
    ),
    make_achievement(
        23,
        AchievementCategory::Arsenal,
        "集束追猎",
        "发射 w4 跟踪导弹。",
        1,
        AchievementGoal::WeaponFired(3),
    ),
    make_achievement(
        24,
        AchievementCategory::Arsenal,
        "星环阵列",
        "发射 w5 浮游炮。",
        1,
        AchievementGoal::WeaponFired(4),
    ),
    make_achievement(
        25,
        AchievementCategory::Arsenal,
        "侧翼狙击",
        "发射 w6 先锋狙击机。",
        1,
        AchievementGoal::WeaponFired(5),
    ),
    make_achievement(
        26,
        AchievementCategory::Arsenal,
        "光棱增幅",
        "发射 w7 双联增幅线。",
        1,
        AchievementGoal::WeaponFired(6),
    ),
    make_achievement(
        27,
        AchievementCategory::Arsenal,
        "锯刃先锋",
        "发射 w8 电锯切割器。",
        1,
        AchievementGoal::WeaponFired(7),
    ),
    make_achievement(
        28,
        AchievementCategory::Arsenal,
        "生化融甲",
        "发射 w9 酸液喷射器。",
        1,
        AchievementGoal::WeaponFired(8),
    ),
    make_achievement(
        29,
        AchievementCategory::Arsenal,
        "时滞领域",
        "发射 w10 时间缓滞场。",
        1,
        AchievementGoal::WeaponFired(9),
    ),
    make_achievement(
        30,
        AchievementCategory::Arsenal,
        "炼狱锁定",
        "发射 w11 地狱塔。",
        1,
        AchievementGoal::WeaponFired(10),
    ),
    make_achievement(
        31,
        AchievementCategory::Arsenal,
        "晶泡矩阵",
        "发射 w12 泡泡机。",
        1,
        AchievementGoal::WeaponFired(11),
    ),
    make_achievement(
        32,
        AchievementCategory::Arsenal,
        "蜂巢弹幕",
        "发射 w13 蜂群导弹。",
        1,
        AchievementGoal::WeaponFired(12),
    ),
    make_achievement(
        33,
        AchievementCategory::Arsenal,
        "奇点坍缩",
        "发射 w14 黑洞发生器。",
        1,
        AchievementGoal::WeaponFired(13),
    ),
    make_achievement(
        34,
        AchievementCategory::Arsenal,
        "圣光庇护",
        "发射 w15 圣光庇护。",
        1,
        AchievementGoal::WeaponFired(14),
    ),
    make_achievement(
        35,
        AchievementCategory::Arsenal,
        "雷暴网络",
        "发射 w16 连锁闪电。",
        1,
        AchievementGoal::WeaponFired(15),
    ),
    make_achievement(
        36,
        AchievementCategory::Arsenal,
        "星穹居合",
        "发射 w17 激光利刃。",
        1,
        AchievementGoal::WeaponFired(16),
    ),
    make_achievement(
        37,
        AchievementCategory::Arsenal,
        "热核天罚",
        "发射 w18 核弹发射器。",
        1,
        AchievementGoal::WeaponFired(17),
    ),
    make_achievement(
        38,
        AchievementCategory::Arsenal,
        "全域火力",
        "在一场出击中使用全部 18 把副武器。",
        12,
        AchievementGoal::AllWeaponsFired,
    ),
    make_achievement(
        39,
        AchievementCategory::Arsenal,
        "融合技首秀",
        "实际触发一套跨武器融合技。",
        5,
        AchievementGoal::FusionTriggered,
    ),
    make_achievement(
        40,
        AchievementCategory::Elemental,
        "温差碎裂",
        "触发热能与极寒的碎裂反应。",
        2,
        AchievementGoal::ElementReaction(0),
    ),
    make_achievement(
        41,
        AchievementCategory::Elemental,
        "剧毒爆燃",
        "触发热能与腐蚀的爆燃反应。",
        2,
        AchievementGoal::ElementReaction(1),
    ),
    make_achievement(
        42,
        AchievementCategory::Elemental,
        "超导破防",
        "触发极寒与雷电的超导反应。",
        2,
        AchievementGoal::ElementReaction(2),
    ),
    make_achievement(
        43,
        AchievementCategory::Elemental,
        "电化学蚀盾",
        "触发腐蚀与雷电的蚀盾反应。",
        2,
        AchievementGoal::ElementReaction(3),
    ),
    make_achievement(
        44,
        AchievementCategory::Elemental,
        "奇点扩散",
        "触发引力扩散反应。",
        2,
        AchievementGoal::ElementReaction(4),
    ),
    make_achievement(
        45,
        AchievementCategory::Elemental,
        "链式过载",
        "触发辐射过载反应。",
        2,
        AchievementGoal::ElementReaction(5),
    ),
    make_achievement(
        46,
        AchievementCategory::Combat,
        "首发命中",
        "累计发射 1 发主炮或副武器。",
        1,
        AchievementGoal::ShotsFired(1),
    ),
    make_achievement(
        47,
        AchievementCategory::Combat,
        "持续火力",
        "在一场出击中发射 100 发主炮或副武器。",
        2,
        AchievementGoal::ShotsFired(100),
    ),
    make_achievement(
        48,
        AchievementCategory::Combat,
        "清剿开始",
        "在一场出击中击败 10 个敌人。",
        1,
        AchievementGoal::Eliminations(10),
    ),
    make_achievement(
        49,
        AchievementCategory::Combat,
        "千锤百炼",
        "在一场出击中击败 100 个敌人。",
        3,
        AchievementGoal::Eliminations(100),
    ),
    make_achievement(
        50,
        AchievementCategory::Combat,
        "弹幕清道夫",
        "在一场出击中击败 500 个敌人。",
        10,
        AchievementGoal::Eliminations(500),
    ),
    make_achievement(
        51,
        AchievementCategory::Combat,
        "擦弹入门",
        "完成 1 次有效擦弹。",
        1,
        AchievementGoal::Grazes(1),
    ),
    make_achievement(
        52,
        AchievementCategory::Combat,
        "贴身穿梭",
        "在一场出击中完成 100 次擦弹。",
        3,
        AchievementGoal::Grazes(100),
    ),
    make_achievement(
        53,
        AchievementCategory::Combat,
        "弹幕舞者",
        "在一场出击中完成 500 次擦弹。",
        10,
        AchievementGoal::Grazes(500),
    ),
    make_achievement(
        54,
        AchievementCategory::Combat,
        "连击大师",
        "达到 A 级连击。",
        2,
        AchievementGoal::ComboRank(4),
    ),
    make_achievement(
        55,
        AchievementCategory::Combat,
        "连击传说",
        "达到 SSS 级连击。",
        8,
        AchievementGoal::ComboRank(6),
    ),
    make_achievement(
        56,
        AchievementCategory::Combat,
        "极限超频",
        "在一场出击中激活 5 次过载。",
        5,
        AchievementGoal::Overdrives(5),
    ),
    make_achievement(
        57,
        AchievementCategory::Squadron,
        "编队出航",
        "以至少 5 艘战机开始出击。",
        3,
        AchievementGoal::SquadSize(5),
    ),
    make_achievement(
        58,
        AchievementCategory::Squadron,
        "十舰舰队",
        "以 10 艘战机开始出击。",
        10,
        AchievementGoal::SquadSize(10),
    ),
    make_achievement(
        59,
        AchievementCategory::Squadron,
        "无伤返航",
        "保持满生命值完成战役关卡。",
        10,
        AchievementGoal::FullHullCampaignClear,
    ),
];

#[must_use]
pub fn achievement(id: u8) -> Option<&'static Achievement> {
    ACHIEVEMENTS.get(usize::from(id))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UpgradeTrack {
    MainPower,
    MainRate,
    WingPower,
    WingRate,
}

impl UpgradeTrack {
    #[must_use]
    pub const fn max_level(self) -> u16 {
        match self {
            Self::MainPower | Self::WingPower => 2_700,
            Self::MainRate => 120,
            Self::WingRate => 36,
        }
    }

    const fn multiplier(self) -> f64 {
        match self {
            Self::MainPower => 1.0,
            Self::MainRate => 0.72,
            Self::WingPower => 1.35,
            Self::WingRate => 0.35,
        }
    }
}

/// Persistent upgrade level stored in a v3 player save.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UpgradeLevel {
    MainPower,
    MainRate,
    WingPower,
    WingRate,
}

/// Compact analytic economy curves replace per-level price tables.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EconomyCurve {
    pub base_income: f64,
    pub income_growth: f64,
    pub base_upgrade_cost: f64,
    pub cost_growth: f64,
    pub wing_rate_budget_share: f64,
}

impl Default for EconomyCurve {
    fn default() -> Self {
        Self {
            base_income: 1_000.0,
            income_growth: 0.0085,
            base_upgrade_cost: 3_500.0,
            cost_growth: 0.0102,
            wing_rate_budget_share: 0.35,
        }
    }
}

impl EconomyCurve {
    #[must_use]
    pub fn level_income(self, level: u16) -> u64 {
        let level = f64::from(level.max(1) - 1);
        finite_round(self.base_income.max(0.0) * (1.0 + self.income_growth.max(0.0)).powf(level))
    }

    #[must_use]
    pub fn total_income(self, through_level: u16) -> u64 {
        (1..=through_level.min(CAMPAIGN_LEVELS))
            .map(|level| self.level_income(level))
            .fold(0_u64, u64::saturating_add)
    }

    #[must_use]
    pub fn upgrade_cost(self, track: UpgradeTrack, current_level: u16) -> Option<u64> {
        let next_level = current_level.checked_add(1)?;
        if next_level > track.max_level() {
            return None;
        }
        let cost = if track == UpgradeTrack::WingRate {
            let campaign_budget =
                self.total_income(295) as f64 * self.wing_rate_budget_share.clamp(0.0, 1.0) * 0.995;
            let (segment_len, segment_share) = match current_level {
                1..=21 => (21, 0.191),
                22..=31 => (10, 0.403),
                _ => (4, 0.406),
            };
            campaign_budget * segment_share / f64::from(segment_len)
        } else {
            self.base_upgrade_cost.max(0.0)
                * track.multiplier()
                * (1.0 + self.cost_growth.max(0.0)).powf(f64::from(current_level))
        };
        Some(finite_round(cost))
    }

    #[must_use]
    pub fn enemy_health(self, level: u16, anchor_health: f64) -> f64 {
        let x = f64::from(level.max(1) - 1);
        let growth = if x <= 46.0 {
            1.0105_f64.powf(x)
        } else if x <= 61.0 {
            1.0105_f64.powf(46.0) * 1.006_f64.powf(x - 46.0)
        } else if x <= 179.0 {
            1.0105_f64.powf(46.0) * 1.006_f64.powf(15.0) * 1.0078_f64.powf(x - 61.0)
        } else {
            1.0105_f64.powf(46.0)
                * 1.006_f64.powf(15.0)
                * 1.0078_f64.powf(118.0)
                * 1.0064_f64.powf(x - 179.0)
        };
        let health = anchor_health.max(1.0) * growth;
        if health.is_finite() {
            health
        } else {
            f64::MAX
        }
    }

    /// Allocates stage income across combat, bounty, combo, and medal channels.
    #[must_use]
    pub fn reward(
        self,
        level: u16,
        bounty_permille: u16,
        combo_permille: u16,
        medal_permille: u16,
    ) -> RewardBreakdown {
        let income = self.level_income(level);
        let combat = income.saturating_mul(35) / 100;
        let bounty = income.saturating_mul(35) / 100;
        let combo_pool = income.saturating_mul(15) / 100;
        let medal_pool = income.saturating_mul(15) / 100;
        RewardBreakdown {
            combat,
            bounty: bounty.saturating_mul(u64::from(bounty_permille)) / 1_000,
            combo: combo_pool.saturating_mul(u64::from(combo_permille)) / 1_000,
            medals: medal_pool.saturating_mul(u64::from(medal_permille)) / 1_000,
        }
    }

    #[must_use]
    pub fn reward_with_meta(
        self,
        level: u16,
        bounty_permille: u16,
        combo_permille: u16,
        medal_permille: u16,
        effects: MetaEffects,
    ) -> RewardBreakdown {
        let reward = self.reward(level, bounty_permille, combo_permille, medal_permille);
        let apply_bonus = |amount: u64, bonus_permille: u16| {
            (u128::from(amount) * u128::from(1_000_u16.saturating_add(bonus_permille)) / 1_000_u128)
                .min(u128::from(u64::MAX)) as u64
        };
        RewardBreakdown {
            combat: apply_bonus(reward.combat, effects.reward_bonus_permille[0]),
            bounty: apply_bonus(reward.bounty, effects.reward_bonus_permille[1]),
            combo: apply_bonus(reward.combo, effects.reward_bonus_permille[2]),
            medals: apply_bonus(reward.medals, effects.reward_bonus_permille[3]),
        }
    }

    /// Purchases one level on a persistent upgrade track.
    pub fn purchase_upgrade(
        self,
        save: &mut SaveData,
        track: UpgradeLevel,
    ) -> Result<u64, EconomyError> {
        let (upgrade_track, level) = match track {
            UpgradeLevel::MainPower => (UpgradeTrack::MainPower, &mut save.main_power),
            UpgradeLevel::MainRate => (UpgradeTrack::MainRate, &mut save.main_rate),
            UpgradeLevel::WingPower => (UpgradeTrack::WingPower, &mut save.wing_power),
            UpgradeLevel::WingRate => (UpgradeTrack::WingRate, &mut save.wing_rate),
        };
        let base_cost = self
            .upgrade_cost(upgrade_track, *level)
            .ok_or(EconomyError::UpgradeMaxed)?;
        let effect_index = match track {
            UpgradeLevel::MainPower => 0,
            UpgradeLevel::MainRate => 1,
            UpgradeLevel::WingPower => 2,
            UpgradeLevel::WingRate => 3,
        };
        let discount = save.meta.effects().upgrade_cost_permille[effect_index];
        let cost = (u128::from(base_cost) * u128::from(discount))
            .div_ceil(1_000)
            .min(u128::from(u64::MAX)) as u64;
        if save.credits < cost {
            return Err(EconomyError::InsufficientCredits {
                required: cost,
                available: save.credits,
            });
        }
        save.credits -= cost;
        *level += 1;
        Ok(cost)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EconomyError {
    InsufficientCredits { required: u64, available: u64 },
    UpgradeMaxed,
    TechAlreadyUnlocked,
    TechPrerequisiteMissing(TechNode),
}

impl fmt::Display for EconomyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InsufficientCredits {
                required,
                available,
            } => write!(f, "requires {required} credits, has {available}"),
            Self::UpgradeMaxed => f.write_str("upgrade is already at its maximum level"),
            Self::TechAlreadyUnlocked => f.write_str("technology is already unlocked"),
            Self::TechPrerequisiteMissing(node) => {
                write!(f, "technology prerequisite {node:?} is missing")
            }
        }
    }
}

impl std::error::Error for EconomyError {}

fn finite_round(value: f64) -> u64 {
    if !value.is_finite() || value >= u64::MAX as f64 {
        u64::MAX
    } else {
        value.max(1.0).round() as u64
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RewardBreakdown {
    pub combat: u64,
    pub bounty: u64,
    pub combo: u64,
    pub medals: u64,
}

impl RewardBreakdown {
    #[must_use]
    pub const fn total(self) -> u64 {
        self.combat
            .saturating_add(self.bounty)
            .saturating_add(self.combo)
            .saturating_add(self.medals)
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum TechNode {
    SupportSlot,
    StartingRelicSlots,
    GrazeRadius,
    OverdriveCharge,
    SquadSlot03,
    SquadSlot04,
    SquadSlot05,
    SquadSlot06,
    SquadSlot07,
    SquadSlot08,
    SquadSlot09,
    SquadSlot10,
    AiCoordination,
    RescueEfficiency,
    CombatIncome,
    BountyIncome,
    ComboIncome,
    MedalIncome,
    WingPowerEfficiency,
    WingRateEfficiency,
    MainPowerEfficiency,
    MainRateEfficiency,
    RelicCapacity,
    DailyReward,
}

impl TechNode {
    pub const ALL: [Self; TECH_NODE_COUNT] = [
        Self::SupportSlot,
        Self::StartingRelicSlots,
        Self::GrazeRadius,
        Self::OverdriveCharge,
        Self::SquadSlot03,
        Self::SquadSlot04,
        Self::SquadSlot05,
        Self::SquadSlot06,
        Self::SquadSlot07,
        Self::SquadSlot08,
        Self::SquadSlot09,
        Self::SquadSlot10,
        Self::AiCoordination,
        Self::RescueEfficiency,
        Self::CombatIncome,
        Self::BountyIncome,
        Self::ComboIncome,
        Self::MedalIncome,
        Self::WingPowerEfficiency,
        Self::WingRateEfficiency,
        Self::MainPowerEfficiency,
        Self::MainRateEfficiency,
        Self::RelicCapacity,
        Self::DailyReward,
    ];

    #[must_use]
    pub const fn cost(self) -> u64 {
        match self {
            Self::SupportSlot | Self::StartingRelicSlots => 8_000,
            Self::GrazeRadius | Self::OverdriveCharge => 6_000,
            Self::SquadSlot03 => 4_000,
            Self::SquadSlot04 => 6_000,
            Self::SquadSlot05 => 8_000,
            Self::SquadSlot06 => 10_000,
            Self::SquadSlot07 => 12_000,
            Self::SquadSlot08 => 14_000,
            Self::SquadSlot09 => 16_000,
            Self::SquadSlot10 => 18_000,
            Self::AiCoordination | Self::RescueEfficiency => 10_000,
            Self::CombatIncome | Self::BountyIncome | Self::ComboIncome | Self::MedalIncome => {
                7_500
            }
            Self::WingPowerEfficiency
            | Self::WingRateEfficiency
            | Self::MainPowerEfficiency
            | Self::MainRateEfficiency => 9_000,
            Self::RelicCapacity | Self::DailyReward => 12_000,
        }
    }

    #[must_use]
    pub const fn prerequisite(self) -> Option<Self> {
        match self {
            Self::StartingRelicSlots | Self::GrazeRadius | Self::OverdriveCharge => {
                Some(Self::SupportSlot)
            }
            Self::SquadSlot03 | Self::CombatIncome => None,
            Self::SquadSlot04 => Some(Self::SquadSlot03),
            Self::SquadSlot05 => Some(Self::SquadSlot04),
            Self::SquadSlot06 => Some(Self::SquadSlot05),
            Self::SquadSlot07 => Some(Self::SquadSlot06),
            Self::SquadSlot08 => Some(Self::SquadSlot07),
            Self::SquadSlot09 => Some(Self::SquadSlot08),
            Self::SquadSlot10 => Some(Self::SquadSlot09),
            Self::AiCoordination => Some(Self::SquadSlot03),
            Self::RescueEfficiency => Some(Self::AiCoordination),
            Self::BountyIncome => Some(Self::CombatIncome),
            Self::ComboIncome => Some(Self::BountyIncome),
            Self::MedalIncome => Some(Self::ComboIncome),
            Self::WingPowerEfficiency | Self::MainPowerEfficiency => Some(Self::SupportSlot),
            Self::WingRateEfficiency => Some(Self::WingPowerEfficiency),
            Self::MainRateEfficiency => Some(Self::MainPowerEfficiency),
            Self::RelicCapacity => Some(Self::StartingRelicSlots),
            Self::DailyReward => Some(Self::MedalIncome),
            Self::SupportSlot => None,
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MetaProgression {
    unlocked_tech: u32,
    pub prestige: u8,
    pub star_core_shards: u64,
    pub campaign_completed: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MetaEffects {
    pub support_weapon_slots: u8,
    pub starting_relic_slots: u8,
    pub relic_capacity_bonus: u8,
    pub graze_radius_bonus_pixels: u8,
    pub starting_overdrive_permille: u16,
    pub squad_size_limit: u8,
    pub ai_coordination_permille: u16,
    pub rescue_efficiency_permille: u16,
    pub reward_bonus_permille: [u16; 4],
    pub upgrade_cost_permille: [u16; 4],
    pub daily_reward_credits: u64,
}

impl Default for MetaEffects {
    fn default() -> Self {
        Self {
            support_weapon_slots: 1,
            starting_relic_slots: 0,
            relic_capacity_bonus: 0,
            graze_radius_bonus_pixels: 0,
            starting_overdrive_permille: 0,
            squad_size_limit: 2,
            ai_coordination_permille: 1_000,
            rescue_efficiency_permille: 1_000,
            reward_bonus_permille: [0; 4],
            upgrade_cost_permille: [1_000; 4],
            daily_reward_credits: 0,
        }
    }
}

impl MetaProgression {
    pub fn purchase(&mut self, node: TechNode, credits: &mut u64) -> Result<u64, EconomyError> {
        if self.is_unlocked(node) {
            return Err(EconomyError::TechAlreadyUnlocked);
        }
        if let Some(prerequisite) = node.prerequisite() {
            if !self.is_unlocked(prerequisite) {
                return Err(EconomyError::TechPrerequisiteMissing(prerequisite));
            }
        }
        let cost = node.cost();
        if *credits < cost {
            return Err(EconomyError::InsufficientCredits {
                required: cost,
                available: *credits,
            });
        }
        *credits -= cost;
        self.unlocked_tech |= 1 << node as u8;
        Ok(cost)
    }

    #[must_use]
    pub const fn is_unlocked(&self, node: TechNode) -> bool {
        self.unlocked_tech & (1 << node as u8) != 0
    }

    #[must_use]
    pub const fn unlocked_mask(&self) -> u32 {
        self.unlocked_tech
    }

    pub fn restore_unlocked_mask(&mut self, mask: u32) {
        self.unlocked_tech = mask & ((1_u32 << TECH_NODE_COUNT) - 1);
    }

    pub fn ascend(&mut self) -> Result<u8, ProgressionError> {
        if !self.campaign_completed {
            return Err(ProgressionError::CampaignIncomplete);
        }
        if self.prestige >= PRESTIGE_MAX {
            return Err(ProgressionError::PrestigeLimit);
        }
        self.prestige += 1;
        self.star_core_shards = self
            .star_core_shards
            .saturating_add(u64::from(self.prestige) * 10);
        self.campaign_completed = false;
        Ok(self.prestige)
    }

    #[must_use]
    pub fn breakthrough_permille(&self) -> u16 {
        1_000 + u16::from(self.prestige) * 25
    }

    #[must_use]
    pub fn squad_limit(&self) -> u8 {
        let squad_nodes = [
            TechNode::SquadSlot03,
            TechNode::SquadSlot04,
            TechNode::SquadSlot05,
            TechNode::SquadSlot06,
            TechNode::SquadSlot07,
            TechNode::SquadSlot08,
            TechNode::SquadSlot09,
            TechNode::SquadSlot10,
        ];
        let unlocked_slots = squad_nodes
            .into_iter()
            .take_while(|node| self.is_unlocked(*node))
            .count();
        (2 + unlocked_slots) as u8
    }

    #[must_use]
    pub const fn support_slot_count(&self) -> u8 {
        if self.is_unlocked(TechNode::SupportSlot) {
            2
        } else {
            1
        }
    }

    #[must_use]
    pub fn effects(&self) -> MetaEffects {
        MetaEffects {
            support_weapon_slots: self.support_slot_count(),
            starting_relic_slots: if self.is_unlocked(TechNode::StartingRelicSlots) {
                2
            } else {
                0
            },
            relic_capacity_bonus: u8::from(self.is_unlocked(TechNode::RelicCapacity)),
            graze_radius_bonus_pixels: 12 * u8::from(self.is_unlocked(TechNode::GrazeRadius)),
            starting_overdrive_permille: 100
                * u16::from(self.is_unlocked(TechNode::OverdriveCharge)),
            squad_size_limit: self.squad_limit(),
            ai_coordination_permille: 1_000
                + 150 * u16::from(self.is_unlocked(TechNode::AiCoordination)),
            rescue_efficiency_permille: 1_000
                + 250 * u16::from(self.is_unlocked(TechNode::RescueEfficiency)),
            reward_bonus_permille: [
                100 * u16::from(self.is_unlocked(TechNode::CombatIncome)),
                100 * u16::from(self.is_unlocked(TechNode::BountyIncome)),
                100 * u16::from(self.is_unlocked(TechNode::ComboIncome)),
                100 * u16::from(self.is_unlocked(TechNode::MedalIncome)),
            ],
            upgrade_cost_permille: [
                cost_permille(self.is_unlocked(TechNode::MainPowerEfficiency)),
                cost_permille(self.is_unlocked(TechNode::MainRateEfficiency)),
                cost_permille(self.is_unlocked(TechNode::WingPowerEfficiency)),
                cost_permille(self.is_unlocked(TechNode::WingRateEfficiency)),
            ],
            daily_reward_credits: if self.is_unlocked(TechNode::DailyReward) {
                1_000
            } else {
                0
            },
        }
    }
}

const fn cost_permille(unlocked: bool) -> u16 {
    if unlocked {
        950
    } else {
        1_000
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProgressionError {
    CampaignIncomplete,
    PrestigeLimit,
}

impl fmt::Display for ProgressionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CampaignIncomplete => f.write_str("campaign level 300 has not been completed"),
            Self::PrestigeLimit => f.write_str("maximum prestige reached"),
        }
    }
}

impl std::error::Error for ProgressionError {}

/// Migrates historical save versions by preserving fields known to each schema.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SaveData {
    pub schema_version: u16,
    pub credits: u64,
    pub campaign_level: u16,
    pub main_power: u16,
    pub main_rate: u16,
    pub wing_power: u16,
    pub wing_rate: u16,
    pub achievements: u64,
    pub encyclopedia: u64,
    pub meta: MetaProgression,
    pub last_offline_claim_ms: u64,
}

impl Default for SaveData {
    fn default() -> Self {
        Self {
            schema_version: SAVE_SCHEMA_VERSION,
            credits: 0,
            campaign_level: 1,
            main_power: 1,
            main_rate: 8,
            wing_power: 1,
            wing_rate: 1,
            achievements: 0,
            encyclopedia: 0,
            meta: MetaProgression::default(),
            last_offline_claim_ms: 0,
        }
    }
}

impl SaveData {
    #[must_use]
    pub const fn tech_mask(&self) -> u32 {
        self.meta.unlocked_mask()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn restore_progression(
        &mut self,
        credits: u64,
        campaign_level: u16,
        main_power: u16,
        main_rate: u16,
        wing_power: u16,
        wing_rate: u16,
        tech_mask: u32,
        prestige: u8,
        star_core_shards: u64,
        campaign_completed: bool,
        achievements: u64,
        encyclopedia: u64,
    ) {
        self.credits = credits;
        self.campaign_level = campaign_level;
        self.main_power = main_power;
        self.main_rate = main_rate;
        self.wing_power = wing_power;
        self.wing_rate = wing_rate;
        self.meta.restore_unlocked_mask(tech_mask);
        self.meta.prestige = prestige;
        self.meta.star_core_shards = star_core_shards;
        self.meta.campaign_completed = campaign_completed;
        self.achievements = achievements;
        self.encyclopedia = encyclopedia;
        self.schema_version = SAVE_SCHEMA_VERSION;
        self.last_offline_claim_ms = 0;
        *self = core::mem::take(self).migrate();
    }

    #[must_use]
    pub fn migrate(mut self) -> Self {
        self.campaign_level = self.campaign_level.clamp(1, CAMPAIGN_LEVELS);
        self.main_power = self.main_power.clamp(1, 2_700);
        self.main_rate = self.main_rate.clamp(1, 120);
        self.wing_power = self.wing_power.clamp(1, 2_700);
        self.wing_rate = self.wing_rate.clamp(1, 36);
        self.meta.prestige = self.meta.prestige.min(PRESTIGE_MAX);
        self.schema_version = SAVE_SCHEMA_VERSION;
        self
    }

    pub fn apply_reward(&mut self, reward: RewardBreakdown) {
        self.credits = self.credits.saturating_add(reward.total());
    }

    pub fn purchase_tech(&mut self, node: TechNode) -> Result<u64, EconomyError> {
        self.meta.purchase(node, &mut self.credits)
    }

    /// Claims timestamp-based offline earnings with caller-selected rate and time cap.
    pub fn claim_offline_earnings(
        &mut self,
        now_ms: u64,
        credits_per_hour: u64,
        maximum_elapsed_ms: u64,
    ) -> u64 {
        if self.last_offline_claim_ms == 0 {
            self.last_offline_claim_ms = now_ms;
            return 0;
        }
        let elapsed_ms = now_ms
            .saturating_sub(self.last_offline_claim_ms)
            .min(maximum_elapsed_ms);
        self.last_offline_claim_ms = now_ms.max(self.last_offline_claim_ms);
        let earned = u128::from(credits_per_hour) * u128::from(elapsed_ms) / 3_600_000_u128;
        let earned = earned.min(u128::from(u64::MAX)) as u64;
        self.credits = self.credits.saturating_add(earned);
        earned
    }

    pub fn record_achievement(&mut self, achievement_index: u8) -> bool {
        if usize::from(achievement_index) >= ACHIEVEMENT_COUNT {
            return false;
        }
        let flag = 1_u64 << achievement_index;
        let newly_unlocked = self.achievements & flag == 0;
        self.achievements |= flag;
        newly_unlocked
    }

    #[must_use]
    pub fn has_achievement(&self, achievement_index: u8) -> bool {
        usize::from(achievement_index) < ACHIEVEMENT_COUNT
            && self.achievements & (1_u64 << achievement_index) != 0
    }

    /// Unlocks a catalog achievement and awards its star shards exactly once.
    pub fn unlock_achievement(&mut self, achievement_index: u8) -> Option<u16> {
        let entry = achievement(achievement_index)?;
        if !self.record_achievement(achievement_index) {
            return Some(0);
        }
        self.meta.star_core_shards = self
            .meta
            .star_core_shards
            .saturating_add(u64::from(entry.star_shards));
        Some(entry.star_shards)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn costs_are_monotone_bounded_and_wing_rate_has_calibrated_share() {
        let curve = EconomyCurve::default();
        for track in [
            UpgradeTrack::MainPower,
            UpgradeTrack::MainRate,
            UpgradeTrack::WingPower,
            UpgradeTrack::WingRate,
        ] {
            let costs: Vec<_> = (1..track.max_level())
                .map(|level| curve.upgrade_cost(track, level).unwrap())
                .collect();
            assert!(costs.windows(2).all(|pair| pair[0] <= pair[1]));
            assert!(curve.upgrade_cost(track, track.max_level()).is_none());
        }
        let wing_cost: u64 = (1..36)
            .map(|level| curve.upgrade_cost(UpgradeTrack::WingRate, level).unwrap())
            .sum();
        let total = curve.total_income(CAMPAIGN_LEVELS);
        assert!((wing_cost as f64 / total as f64 - 0.35).abs() < 0.02);
        let cost_through = |level: u16| {
            (1..level)
                .map(|current| curve.upgrade_cost(UpgradeTrack::WingRate, current).unwrap())
                .sum::<u64>()
        };
        assert!(cost_through(22) <= curve.total_income(150) * 35 / 100);
        assert!(cost_through(24) > curve.total_income(150) * 35 / 100);
        assert!(cost_through(32) <= curve.total_income(240) * 35 / 100);
        assert!(cost_through(36) <= curve.total_income(295) * 35 / 100);
    }

    #[test]
    fn income_rewards_follow_the_four_channel_split_and_combo_bonus() {
        let curve = EconomyCurve::default();
        let baseline = curve.reward(55, 1_000, 1_000, 1_000);
        let top = curve.reward(55, 1_600, 1_600, 1_600);
        assert!(top.total() > baseline.total());
        assert_eq!(baseline.combat, curve.level_income(55) * 35 / 100);
    }

    #[test]
    fn tech_tree_prestige_and_save_migration_preserve_progress() {
        let mut meta = MetaProgression::default();
        assert_eq!(meta.ascend(), Err(ProgressionError::CampaignIncomplete));
        let mut credits = 100_000;
        assert_eq!(
            meta.purchase(TechNode::SupportSlot, &mut credits),
            Ok(8_000)
        );
        meta.campaign_completed = true;
        assert_eq!(meta.ascend(), Ok(1));
        assert!(meta.is_unlocked(TechNode::SupportSlot));
        assert_eq!(meta.breakthrough_permille(), 1_025);
        let migrated = SaveData {
            schema_version: 1,
            credits: 45,
            campaign_level: 350,
            main_power: 200,
            achievements: 7,
            ..SaveData::default()
        }
        .migrate();
        assert_eq!(migrated.schema_version, SAVE_SCHEMA_VERSION);
        assert_eq!(migrated.credits, 45);
        assert_eq!(migrated.campaign_level, 300);
        assert_eq!(migrated.main_power, 200);
        assert_eq!(migrated.achievements, 7);
    }

    #[test]
    fn upgrade_and_tech_purchases_are_atomic_and_apply_effects() {
        let mut save = SaveData {
            credits: 100_000,
            ..SaveData::default()
        };
        let initial_credits = save.credits;
        let cost = EconomyCurve::default()
            .purchase_upgrade(&mut save, UpgradeLevel::WingRate)
            .unwrap();
        assert_eq!(save.wing_rate, 2);
        assert_eq!(save.credits, initial_credits - cost);

        assert_eq!(save.meta.squad_limit(), 2);
        assert_eq!(
            save.purchase_tech(TechNode::SquadSlot04),
            Err(EconomyError::TechPrerequisiteMissing(TechNode::SquadSlot03))
        );
        assert_eq!(save.meta.squad_limit(), 2);
        save.purchase_tech(TechNode::SquadSlot03).unwrap();
        assert_eq!(save.meta.squad_limit(), 3);
        assert_eq!(
            save.purchase_tech(TechNode::SquadSlot03),
            Err(EconomyError::TechAlreadyUnlocked)
        );

        let before_failed_purchase = save.credits;
        save.credits = 0;
        assert!(matches!(
            EconomyCurve::default().purchase_upgrade(&mut save, UpgradeLevel::MainPower),
            Err(EconomyError::InsufficientCredits { .. })
        ));
        assert_eq!(save.main_power, 1);
        assert_eq!(save.credits, 0);
        assert!(before_failed_purchase > 0);
    }

    #[test]
    fn power_tracks_reach_the_authored_2700_level_cap() {
        let curve = EconomyCurve::default();
        assert_eq!(UpgradeTrack::MainPower.max_level(), 2_700);
        assert_eq!(UpgradeTrack::WingPower.max_level(), 2_700);
        let mut save = SaveData {
            credits: u64::MAX,
            main_power: 2_699,
            wing_power: 2_699,
            ..SaveData::default()
        };

        curve
            .purchase_upgrade(&mut save, UpgradeLevel::MainPower)
            .unwrap();
        curve
            .purchase_upgrade(&mut save, UpgradeLevel::WingPower)
            .unwrap();
        assert_eq!(save.main_power, 2_700);
        assert_eq!(save.wing_power, 2_700);
        assert_eq!(
            curve.purchase_upgrade(&mut save, UpgradeLevel::MainPower),
            Err(EconomyError::UpgradeMaxed)
        );
        assert_eq!(
            curve.purchase_upgrade(&mut save, UpgradeLevel::WingPower),
            Err(EconomyError::UpgradeMaxed)
        );

        let migrated = SaveData {
            main_power: u16::MAX,
            wing_power: u16::MAX,
            ..SaveData::default()
        }
        .migrate();
        assert_eq!(migrated.main_power, 2_700);
        assert_eq!(migrated.wing_power, 2_700);
    }

    #[test]
    fn every_tech_node_has_a_transactional_purchase_and_runtime_effect() {
        let mut save = SaveData {
            credits: 1_000_000,
            ..SaveData::default()
        };
        for node in TechNode::ALL {
            save.purchase_tech(node).unwrap_or_else(|error| {
                panic!("catalog order must satisfy {node:?} prerequisites: {error}")
            });
        }
        let effects = save.meta.effects();
        assert_eq!(effects.support_weapon_slots, 2);
        assert_eq!(effects.starting_relic_slots, 2);
        assert_eq!(effects.relic_capacity_bonus, 1);
        assert_eq!(effects.graze_radius_bonus_pixels, 12);
        assert_eq!(effects.starting_overdrive_permille, 100);
        assert_eq!(effects.squad_size_limit, 10);
        assert_eq!(effects.ai_coordination_permille, 1_150);
        assert_eq!(effects.rescue_efficiency_permille, 1_250);
        assert_eq!(effects.reward_bonus_permille, [100; 4]);
        assert_eq!(effects.upgrade_cost_permille, [950; 4]);
        assert_eq!(effects.daily_reward_credits, 1_000);

        let curve = EconomyCurve::default();
        let base_cost = curve.upgrade_cost(UpgradeTrack::MainPower, 1).unwrap();
        let discounted_cost = curve
            .purchase_upgrade(&mut save, UpgradeLevel::MainPower)
            .unwrap();
        assert_eq!(discounted_cost, (base_cost * 950).div_ceil(1_000));

        let base_reward = curve.reward(30, 1_000, 1_000, 1_000);
        let improved_reward = curve.reward_with_meta(30, 1_000, 1_000, 1_000, effects);
        assert!(improved_reward.total() > base_reward.total());
    }

    #[test]
    fn offline_claims_are_idempotent_safe_on_clock_rollback_and_time_bounded() {
        const HOURLY_CREDITS: u64 = 3_600;
        const MAXIMUM_ELAPSED: u64 = 8 * 3_600_000;
        let mut save = SaveData {
            last_offline_claim_ms: 1_000,
            ..SaveData::default()
        };
        assert_eq!(
            save.claim_offline_earnings(1_800_001, HOURLY_CREDITS, MAXIMUM_ELAPSED),
            1_799
        );
        assert_eq!(
            save.claim_offline_earnings(1_800_001, HOURLY_CREDITS, MAXIMUM_ELAPSED),
            0
        );
        assert_eq!(
            save.claim_offline_earnings(1, HOURLY_CREDITS, MAXIMUM_ELAPSED),
            0
        );
        assert_eq!(
            save.claim_offline_earnings(u64::MAX, HOURLY_CREDITS, MAXIMUM_ELAPSED),
            HOURLY_CREDITS * 8
        );
    }

    #[test]
    fn achievements_are_idempotent_and_reserved_to_sixty_entries() {
        let mut save = SaveData::default();
        assert!(save.record_achievement(59));
        assert!(save.has_achievement(59));
        assert!(!save.record_achievement(59));
        assert!(!save.record_achievement(60));
        assert!(!save.has_achievement(60));
        assert_eq!(save.achievements.count_ones(), 1);
    }

    #[test]
    fn achievement_catalog_has_stable_unique_ids_and_realized_categories() {
        assert_eq!(ACHIEVEMENTS.len(), ACHIEVEMENT_COUNT);
        assert!(ACHIEVEMENTS
            .iter()
            .enumerate()
            .all(|(index, entry)| usize::from(entry.id) == index));
        assert!(ACHIEVEMENTS.iter().all(|entry| {
            !entry.title.is_empty() && !entry.description.is_empty() && entry.star_shards > 0
        }));
        for category in [
            AchievementCategory::Campaign,
            AchievementCategory::Boss,
            AchievementCategory::Arsenal,
            AchievementCategory::Elemental,
            AchievementCategory::Combat,
            AchievementCategory::Squadron,
        ] {
            assert!(ACHIEVEMENTS.iter().any(|entry| entry.category == category));
        }
    }

    #[test]
    fn catalog_unlock_grants_shards_once_and_preserves_the_existing_bitset() {
        let mut save = SaveData {
            achievements: 1 << 7,
            ..SaveData::default()
        };
        assert_eq!(save.unlock_achievement(0), Some(1));
        assert_eq!(save.unlock_achievement(0), Some(0));
        assert_eq!(save.unlock_achievement(7), Some(0));
        assert_eq!(save.unlock_achievement(60), None);
        assert_eq!(save.meta.star_core_shards, 1);
        assert!(save.has_achievement(0));
        assert!(save.has_achievement(7));
        assert_eq!(save.achievements.count_ones(), 2);
    }

    #[test]
    fn achievement_goals_encode_campaign_boss_weapon_and_squad_milestones() {
        assert_eq!(
            achievement(9).unwrap().goal,
            AchievementGoal::CampaignClear(300)
        );
        assert_eq!(achievement(15).unwrap().goal, AchievementGoal::BossPhase(2));
        assert_eq!(
            achievement(37).unwrap().goal,
            AchievementGoal::WeaponFired(17)
        );
        assert_eq!(
            achievement(58).unwrap().goal,
            AchievementGoal::SquadSize(10)
        );
    }

    #[test]
    fn health_anchors_do_not_have_the_level_47_62_cliff() {
        let curve = EconomyCurve::default();
        for level in 2..=CAMPAIGN_LEVELS {
            let previous = curve.enemy_health(level - 1, 100.0);
            let current = curve.enemy_health(level, 100.0);
            let ratio = current / previous;
            assert!(
                ratio >= 1.0,
                "enemy health decreased from L{} to L{} ({previous} -> {current})",
                level - 1,
                level
            );
            assert!(
                ratio < 1.02,
                "enemy health jumped {ratio:.4}x from L{} to L{}",
                level - 1,
                level
            );
        }

        for (previous_level, level, expected_growth) in
            [(47, 48, 1.006), (62, 63, 1.0078), (180, 181, 1.0064)]
        {
            let ratio =
                curve.enemy_health(level, 100.0) / curve.enemy_health(previous_level, 100.0);
            assert!(
                (ratio - expected_growth).abs() < 1.0e-12,
                "L{level} growth should be {expected_growth}, got {ratio}"
            );
        }
    }

    #[test]
    fn invalid_curve_parameters_cannot_create_negative_or_nan_currency() {
        let curve = EconomyCurve {
            base_income: f64::NAN,
            income_growth: f64::NAN,
            base_upgrade_cost: -1_000.0,
            cost_growth: f64::INFINITY,
            wing_rate_budget_share: f64::NAN,
        };
        assert_eq!(curve.level_income(120), 1);
        assert!(curve.upgrade_cost(UpgradeTrack::WingRate, 1).unwrap() >= 1);
        assert!(curve.upgrade_cost(UpgradeTrack::MainPower, 1).unwrap() >= 1);
    }
}
