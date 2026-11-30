pub const MAIN_POWER_MAX: u16 = 2_700;
pub const MAIN_RATE_MAX: u16 = 120;
pub const MAIN_SHOTS_PER_TICK_MAX: u32 = 64;
const POWER_GROWTH_PER_LEVEL: f64 = 1.0526;
const RATE_GROWTH_PER_LEVEL: f64 = 0.015;
const TICKS_PER_SECOND: f64 = 60.0;
const RATE_UNITS_PER_SHOT: u64 = 60_000_000;
const RATE_UNITS_PER_SECOND: f64 = 1_000_000.0;

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MainRateMilestone {
    #[default]
    None = 0,
    TwinShot = 1,
    TripleShot = 2,
    FiveShotSpread = 3,
    ArmorPiercing = 4,
    Ricochet = 5,
    OverclockBeam = 6,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MainWeaponStats {
    pub power_level: u16,
    pub rate_level: u16,
    pub damage_multiplier: f64,
    pub fire_rate_multiplier: f64,
    pub milestone: MainRateMilestone,
}

impl MainWeaponStats {
    pub fn new(power: u16, rate: u16) -> Self {
        let power_level = power.clamp(1, MAIN_POWER_MAX);
        let rate_level = rate.clamp(1, MAIN_RATE_MAX);
        Self {
            power_level,
            rate_level,
            damage_multiplier: deterministic_power(
                POWER_GROWTH_PER_LEVEL,
                u32::from(power_level - 1),
            ),
            fire_rate_multiplier: 1.0 + RATE_GROWTH_PER_LEVEL * f64::from(rate_level - 1),
            milestone: milestone_for_rate(rate_level),
        }
    }

    pub fn hash_into(&self, mut write: impl FnMut(u64)) {
        write(u64::from(self.power_level));
        write(u64::from(self.rate_level));
        write(self.damage_multiplier.to_bits());
        write(self.fire_rate_multiplier.to_bits());
        write(self.milestone as u64);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MainWeaponClock {
    fractional_rate_units: u64,
}

impl MainWeaponClock {
    pub fn fractional_shots(&self) -> f64 {
        self.fractional_rate_units as f64 / RATE_UNITS_PER_SHOT as f64
    }

    /// Adds one fixed 1/60-second interval and returns due shots (capped at 64).
    /// Very high or non-finite rates are bounded before they can create a burst.
    pub fn tick(&mut self, shots_per_second: f64) -> u32 {
        let rate = if shots_per_second.is_nan() || shots_per_second.is_sign_negative() {
            0.0
        } else if shots_per_second.is_finite() {
            shots_per_second
                .max(0.0)
                .min(f64::from(MAIN_SHOTS_PER_TICK_MAX) * TICKS_PER_SECOND)
        } else if shots_per_second.is_sign_positive() {
            f64::from(MAIN_SHOTS_PER_TICK_MAX) * TICKS_PER_SECOND
        } else {
            0.0
        };
        let rate_units = (rate * RATE_UNITS_PER_SECOND).round() as u64;
        let accrued = self.fractional_rate_units.saturating_add(rate_units);
        let shots = (accrued / RATE_UNITS_PER_SHOT).min(u64::from(MAIN_SHOTS_PER_TICK_MAX)) as u32;
        self.fractional_rate_units = accrued % RATE_UNITS_PER_SHOT;
        shots
    }

    pub fn reset(&mut self) {
        self.fractional_rate_units = 0;
    }

    pub fn hash_into(&self, mut write: impl FnMut(u64)) {
        write(self.fractional_rate_units);
    }
}

fn milestone_for_rate(rate: u16) -> MainRateMilestone {
    match rate {
        120.. => MainRateMilestone::OverclockBeam,
        95..=119 => MainRateMilestone::Ricochet,
        70..=94 => MainRateMilestone::ArmorPiercing,
        45..=69 => MainRateMilestone::FiveShotSpread,
        25..=44 => MainRateMilestone::TripleShot,
        10..=24 => MainRateMilestone::TwinShot,
        _ => MainRateMilestone::None,
    }
}

fn deterministic_power(mut base: f64, mut exponent: u32) -> f64 {
    let mut result = 1.0;
    while exponent > 0 {
        if exponent & 1 == 1 {
            result *= base;
        }
        exponent >>= 1;
        if exponent > 0 {
            base *= base;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::{
        MainRateMilestone, MainWeaponClock, MainWeaponStats, MAIN_POWER_MAX, MAIN_RATE_MAX,
    };

    #[test]
    fn level_clamps_and_all_rate_milestones_match_the_published_tracks() {
        let low = MainWeaponStats::new(0, 0);
        let high = MainWeaponStats::new(u16::MAX, u16::MAX);
        assert_eq!((low.power_level, low.rate_level), (1, 1));
        assert_eq!(
            (high.power_level, high.rate_level),
            (MAIN_POWER_MAX, MAIN_RATE_MAX)
        );
        assert_eq!(high.milestone, MainRateMilestone::OverclockBeam);
        assert_eq!(
            MainWeaponStats::new(1, 9).milestone,
            MainRateMilestone::None
        );
        for (level, expected) in [
            (10, MainRateMilestone::TwinShot),
            (25, MainRateMilestone::TripleShot),
            (45, MainRateMilestone::FiveShotSpread),
            (70, MainRateMilestone::ArmorPiercing),
            (95, MainRateMilestone::Ricochet),
            (120, MainRateMilestone::OverclockBeam),
        ] {
            assert_eq!(MainWeaponStats::new(1, level).milestone, expected);
        }
    }

    #[test]
    fn power_uses_deterministic_exponentiation_with_the_authored_per_level_growth() {
        let base = MainWeaponStats::new(1, 1);
        let second = MainWeaponStats::new(2, 1);
        let third = MainWeaponStats::new(3, 1);
        assert_eq!(base.damage_multiplier, 1.0);
        assert_eq!(second.damage_multiplier, 1.0526);
        assert_eq!(third.damage_multiplier, 1.0526 * 1.0526);
    }

    #[test]
    fn maximum_power_is_finite_in_f64_and_exceeds_f32_range() {
        let stats = MainWeaponStats::new(MAIN_POWER_MAX, 1);
        assert!(stats.damage_multiplier.is_finite());
        assert!(stats.damage_multiplier > f64::from(f32::MAX));
    }

    #[test]
    fn every_power_and_rate_step_is_strictly_monotonic() {
        let mut previous_damage = 0.0;
        for power in 1..=MAIN_POWER_MAX {
            let current = MainWeaponStats::new(power, 1).damage_multiplier;
            assert!(current > previous_damage);
            previous_damage = current;
        }
        let mut previous_rate = 0.0;
        for rate in 1..=MAIN_RATE_MAX {
            let current = MainWeaponStats::new(1, rate).fire_rate_multiplier;
            assert!(current > previous_rate);
            previous_rate = current;
        }
    }

    #[test]
    fn fixed_tick_clock_preserves_fractional_rate_without_integer_interval_loss() {
        let mut clock = MainWeaponClock::default();
        assert_eq!(clock.tick(30.0), 0);
        assert_eq!(clock.tick(30.0), 1);
        assert_eq!(clock.tick(30.0), 0);
        assert_eq!(clock.tick(30.0), 1);
        assert_eq!(clock.fractional_shots(), 0.0);
    }

    #[test]
    fn clock_bounds_nan_infinity_negative_rates_and_per_tick_bursts() {
        let mut clock = MainWeaponClock::default();
        assert_eq!(clock.tick(f64::NAN), 0);
        assert_eq!(clock.tick(-10.0), 0);
        assert_eq!(clock.tick(f64::INFINITY), 64);
        assert_eq!(clock.tick(f64::MAX), 64);
        assert!(clock.fractional_shots().is_finite());
    }
}
