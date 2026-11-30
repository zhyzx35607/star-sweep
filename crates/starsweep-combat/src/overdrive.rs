pub const OVERDRIVE_CHARGE_MAX_BASIS_POINTS: u16 = 10_000;
pub const OVERDRIVE_DURATION_TICKS: u64 = 300;
pub const OVERDRIVE_FIRE_RATE_MULTIPLIER_BASIS_POINTS: u16 = 15_000;
pub const OVERDRIVE_CRITICAL_CHANCE_MULTIPLIER_BASIS_POINTS: u16 = 15_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OverdriveActivation {
    pub activated_at_tick: u64,
    pub ends_at_tick: u64,
    pub duration_ticks: u64,
    pub fire_rate_multiplier_basis_points: u16,
    pub critical_chance_multiplier_basis_points: u16,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Overdrive {
    charge_basis_points: u16,
    active_from_tick: u64,
    active_until_tick: u64,
}

impl Overdrive {
    pub fn charge_basis_points(&self) -> u16 {
        self.charge_basis_points
    }

    /// Adds charge and returns the amount actually accepted after saturation.
    pub fn charge(&mut self, basis_points: u16) -> u16 {
        let accepted =
            basis_points.min(OVERDRIVE_CHARGE_MAX_BASIS_POINTS - self.charge_basis_points);
        self.charge_basis_points += accepted;
        accepted
    }

    pub fn is_ready(&self) -> bool {
        self.charge_basis_points == OVERDRIVE_CHARGE_MAX_BASIS_POINTS
    }

    pub fn is_active(&self, tick: u64) -> bool {
        self.active_until_tick > self.active_from_tick
            && tick >= self.active_from_tick
            && tick < self.active_until_tick
    }

    pub fn remaining_ticks(&self, tick: u64) -> u64 {
        if self.is_active(tick) {
            self.active_until_tick.saturating_sub(tick)
        } else {
            0
        }
    }

    pub fn activation(&self, tick: u64) -> Option<OverdriveActivation> {
        self.is_active(tick).then_some(OverdriveActivation {
            activated_at_tick: self.active_from_tick,
            ends_at_tick: self.active_until_tick,
            duration_ticks: OVERDRIVE_DURATION_TICKS,
            fire_rate_multiplier_basis_points: OVERDRIVE_FIRE_RATE_MULTIPLIER_BASIS_POINTS,
            critical_chance_multiplier_basis_points:
                OVERDRIVE_CRITICAL_CHANCE_MULTIPLIER_BASIS_POINTS,
        })
    }

    /// Consumes a full charge once and returns the fixed-tick activation window.
    pub fn try_activate(&mut self, tick: u64) -> Option<OverdriveActivation> {
        if !self.is_ready() || self.is_active(tick) {
            return None;
        }
        self.charge_basis_points = 0;
        self.active_from_tick = tick;
        self.active_until_tick = tick.saturating_add(OVERDRIVE_DURATION_TICKS);
        Some(OverdriveActivation {
            activated_at_tick: tick,
            ends_at_tick: self.active_until_tick,
            duration_ticks: OVERDRIVE_DURATION_TICKS,
            fire_rate_multiplier_basis_points: OVERDRIVE_FIRE_RATE_MULTIPLIER_BASIS_POINTS,
            critical_chance_multiplier_basis_points:
                OVERDRIVE_CRITICAL_CHANCE_MULTIPLIER_BASIS_POINTS,
        })
    }

    pub fn hash_into(&self, mut write: impl FnMut(u64)) {
        write(u64::from(self.charge_basis_points));
        write(self.active_from_tick);
        write(self.active_until_tick);
    }
}

#[cfg(test)]
mod tests {
    use super::{Overdrive, OVERDRIVE_CHARGE_MAX_BASIS_POINTS, OVERDRIVE_DURATION_TICKS};

    #[test]
    fn activation_consumes_charge_and_exposes_exact_five_second_bonuses() {
        let mut overdrive = Overdrive::default();
        assert_eq!(overdrive.charge(2_500), 2_500);
        assert_eq!(overdrive.charge(8_000), 7_500);
        assert_eq!(overdrive.charge(1), 0);
        assert_eq!(
            overdrive.charge_basis_points(),
            OVERDRIVE_CHARGE_MAX_BASIS_POINTS
        );
        assert!(overdrive.is_ready());
        let activation = overdrive.try_activate(60).unwrap();
        assert_eq!(activation.activated_at_tick, 60);
        assert_eq!(activation.ends_at_tick, 360);
        assert_eq!(activation.duration_ticks, OVERDRIVE_DURATION_TICKS);
        assert_eq!(activation.fire_rate_multiplier_basis_points, 15_000);
        assert_eq!(activation.critical_chance_multiplier_basis_points, 15_000);
        assert_eq!(overdrive.charge_basis_points(), 0);
    }

    #[test]
    fn active_window_is_start_inclusive_and_end_exclusive() {
        let mut overdrive = Overdrive::default();
        overdrive.charge(10_000);
        overdrive.try_activate(100).unwrap();
        assert!(!overdrive.is_active(99));
        assert!(overdrive.is_active(100));
        assert!(overdrive.is_active(399));
        assert!(!overdrive.is_active(400));
        assert_eq!(overdrive.remaining_ticks(250), 150);
    }

    #[test]
    fn repeated_activation_is_rejected_until_the_current_window_ends() {
        let mut overdrive = Overdrive::default();
        overdrive.charge(10_000);
        assert!(overdrive.try_activate(0).is_some());
        overdrive.charge(10_000);
        assert!(overdrive.try_activate(1).is_none());
        assert!(overdrive.try_activate(300).is_some());
    }

    #[test]
    fn latent_charge_and_activation_expiry_are_part_of_the_state_hash() {
        let mut charged = Overdrive::default();
        let idle = Overdrive::default();
        charged.charge(250);
        let mut charged_hash = Vec::new();
        let mut idle_hash = Vec::new();
        charged.hash_into(|word| charged_hash.push(word));
        idle.hash_into(|word| idle_hash.push(word));
        assert_ne!(charged_hash, idle_hash);
    }
}
