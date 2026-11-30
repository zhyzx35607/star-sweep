//! Virtual simulation time and fixed-step presentation scheduling.

pub const TICK_HZ: u32 = 60;
pub const DT: f32 = 1.0 / TICK_HZ as f32;
pub const MAX_CATCHUP_TICKS: u32 = 4;

const NS_PER_SECOND: u64 = 1_000_000_000;

/// Returns the virtual time in whole milliseconds, saturating at `u64::MAX`.
pub fn now_ms(tick: u64) -> u64 {
    let tick_hz = u64::from(TICK_HZ);
    let whole_seconds = tick / tick_hz;
    let partial_ms = (tick % tick_hz) * 1_000 / tick_hz;
    whole_seconds
        .saturating_mul(1_000)
        .saturating_add(partial_ms)
}

/// Turns elapsed presentation time into whole ticks and a fractional tick.
#[derive(Debug, Default)]
pub struct FixedStepAccumulator {
    scaled_remainder: u64,
}

impl FixedStepAccumulator {
    pub const fn new() -> Self {
        Self {
            scaled_remainder: 0,
        }
    }

    /// Emits at most `MAX_CATCHUP_TICKS`, discarding excess whole ticks only.
    pub fn advance_ns(&mut self, elapsed_ns: u64) -> u32 {
        let tick_hz = u64::from(TICK_HZ);
        let scaled_subsecond = (elapsed_ns % NS_PER_SECOND) * tick_hz + self.scaled_remainder;
        let whole_ticks = (elapsed_ns / NS_PER_SECOND) * tick_hz + scaled_subsecond / NS_PER_SECOND;
        self.scaled_remainder = scaled_subsecond % NS_PER_SECOND;
        whole_ticks.min(u64::from(MAX_CATCHUP_TICKS)) as u32
    }

    /// Returns the remaining fraction of a tick, in `[0, 1)` even after rounding.
    pub fn alpha(&self) -> f32 {
        let fraction = (self.scaled_remainder as f64 / NS_PER_SECOND as f64) as f32;
        fraction.min(1.0 - f32::EPSILON / 2.0)
    }

    /// Clears any accumulated fraction, e.g. when restarting presentation.
    pub fn reset(&mut self) {
        self.scaled_remainder = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_milliseconds_floor_fraction_without_drift() {
        assert_eq!([0, 1, 2, 3].map(now_ms), [0, 16, 33, 50]);
        assert_eq!([59, 60, 61].map(now_ms), [983, 1_000, 1_016]);
        assert_eq!(now_ms(5_184_001), 86_400_016);
    }

    #[test]
    fn virtual_milliseconds_saturate_only_when_the_result_overflows() {
        let last_unsaturated_tick = 1_106_804_644_422_573_096;
        assert_eq!(now_ms(last_unsaturated_tick), u64::MAX - 15);
        assert_eq!(now_ms(last_unsaturated_tick + 1), u64::MAX);
        assert_eq!(now_ms(u64::MAX), u64::MAX);
    }

    #[test]
    fn fractional_elapsed_time_carries_without_emitting_early() {
        let mut clock = FixedStepAccumulator::new();
        assert_eq!(clock.advance_ns(16_666_666), 0);
        assert_eq!(clock.advance_ns(16_666_667), 1);
        assert!((0.99..1.0).contains(&clock.alpha()));
        assert_eq!(clock.advance_ns(1), 1);
        assert_eq!(clock.alpha(), 0.000_000_04);
    }

    #[test]
    fn refresh_rates_agree_for_the_same_total_elapsed_time() {
        let duration_ns = 7_012_500_000;
        for refresh_hz in [60, 120, 144, 240] {
            let mut clock = FixedStepAccumulator::new();
            let mut previous_ns = 0;
            let mut ticks = 0;
            for frame_index in 1.. {
                let timestamp_ns = (frame_index * 1_000_000_000 / refresh_hz).min(duration_ns);
                ticks += clock.advance_ns(timestamp_ns - previous_ns);
                if timestamp_ns == duration_ns {
                    break;
                }
                previous_ns = timestamp_ns;
            }
            assert_eq!(ticks, 420, "{refresh_hz} Hz");
            assert_eq!(clock.alpha(), 0.75, "{refresh_hz} Hz");
        }
    }

    #[test]
    fn catchup_drops_whole_ticks_but_keeps_the_fraction() {
        let mut clock = FixedStepAccumulator::new();
        assert_eq!(clock.advance_ns(12_500_000), 0);
        assert_eq!(clock.advance_ns(1_012_500_000), 4);
        assert_eq!(clock.advance_ns(0), 0);
        assert_eq!(clock.alpha(), 0.5);
        assert_eq!(clock.advance_ns(8_333_334), 1);
    }

    #[test]
    fn maximum_elapsed_time_preserves_the_exact_remainder() {
        let mut clock = FixedStepAccumulator::new();
        assert_eq!(clock.advance_ns(12_500_000), 0);
        assert_eq!(clock.advance_ns(u64::MAX), 4);
        assert_eq!(clock.advance_ns(0), 0);
        assert_eq!(clock.alpha(), 0.323_096_9);
    }

    #[test]
    fn reset_discards_fraction_and_restores_the_initial_state() {
        for mut clock in [FixedStepAccumulator::new(), FixedStepAccumulator::default()] {
            assert_eq!(clock.alpha(), 0.0);
            assert_eq!(clock.advance_ns(12_500_000), 0);
            assert_eq!(clock.alpha(), 0.75);
            clock.reset();
            assert_eq!(clock.alpha(), 0.0);
            assert_eq!(clock.advance_ns(12_500_000), 0);
        }
    }
}
