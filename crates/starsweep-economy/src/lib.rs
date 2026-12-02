//! Parameterized progression economy, meta progression, and save migration.

use core::fmt;

pub const CAMPAIGN_LEVELS: u16 = 300;
pub const PRESTIGE_MAX: u8 = 20;
pub const TECH_NODE_COUNT: usize = 24;
pub const SAVE_SCHEMA_VERSION: u16 = 3;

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
            Self::MainPower | Self::WingPower => 120,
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
        let segment: f64 = if x <= 46.0 {
            0.0105
        } else if x <= 61.0 {
            0.0060
        } else if x <= 179.0 {
            0.0078
        } else {
            0.0064
        };
        let health = anchor_health.max(1.0) * (1.0 + segment).powf(x);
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
}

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
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MetaProgression {
    unlocked_tech: u32,
    pub prestige: u8,
    pub star_core_shards: u64,
    pub campaign_completed: bool,
}

impl MetaProgression {
    pub fn unlock(&mut self, node: TechNode) {
        self.unlocked_tech |= 1 << node as u8;
    }

    #[must_use]
    pub const fn is_unlocked(&self, node: TechNode) -> bool {
        self.unlocked_tech & (1 << node as u8) != 0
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
#[derive(Clone, Debug, Default, Eq, PartialEq)]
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
}

impl SaveData {
    #[must_use]
    pub fn migrate(mut self) -> Self {
        self.campaign_level = self.campaign_level.clamp(1, CAMPAIGN_LEVELS);
        self.main_power = self.main_power.clamp(1, 120);
        self.main_rate = self.main_rate.clamp(1, 120);
        self.wing_power = self.wing_power.clamp(1, 120);
        self.wing_rate = self.wing_rate.clamp(1, 36);
        self.meta.prestige = self.meta.prestige.min(PRESTIGE_MAX);
        self.schema_version = SAVE_SCHEMA_VERSION;
        self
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
        meta.unlock(TechNode::SupportSlot);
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
        assert_eq!(migrated.main_power, 120);
        assert_eq!(migrated.achievements, 7);
    }

    #[test]
    fn health_anchors_do_not_have_the_level_47_62_cliff() {
        let curve = EconomyCurve::default();
        for level in [47, 48, 55, 61, 62, 180, 181, 250] {
            let ratio = curve.enemy_health(level, 100.0)
                / curve.enemy_health(level.saturating_sub(1), 100.0);
            assert!(ratio < 1.02);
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
