const MULBERRY32_INCREMENT: u32 = 0x6D2B_79F5;
const FX_SEED_XOR: u32 = 0x9E37_79B9;
const UNIT_24: f32 = 1.0 / 16_777_216.0;
const UNIT_32: f64 = 1.0 / 4_294_967_296.0;

/// The random stream for simulation decisions. Keep it out of FX code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameRng {
    state: u32,
}

impl GameRng {
    pub const fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    pub const fn state(self) -> u32 {
        self.state
    }

    pub fn next_u32(&mut self) -> u32 {
        next_mulberry32(&mut self.state)
    }

    pub fn f32_01(&mut self) -> f32 {
        f32_01(self)
    }

    pub fn range_f32(&mut self, lo: f32, hi: f32) -> f32 {
        range_f32(self, lo, hi)
    }

    pub fn range_usize(&mut self, lo: usize, hi: usize) -> usize {
        range_usize(self, lo, hi)
    }

    pub fn weighted_pick(&mut self, weights: &[f32]) -> Option<usize> {
        weighted_pick(self, weights)
    }

    pub fn shuffle<T>(&mut self, values: &mut [T]) {
        shuffle(self, values);
    }
}

/// An independent visual stream derived from the run seed by XOR.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FxRng {
    state: u32,
}

impl FxRng {
    pub const fn new(seed: u32) -> Self {
        Self {
            state: seed ^ FX_SEED_XOR,
        }
    }

    pub const fn state(self) -> u32 {
        self.state
    }

    pub fn next_u32(&mut self) -> u32 {
        next_mulberry32(&mut self.state)
    }

    pub fn f32_01(&mut self) -> f32 {
        f32_01(self)
    }

    pub fn range_f32(&mut self, lo: f32, hi: f32) -> f32 {
        range_f32(self, lo, hi)
    }

    pub fn range_usize(&mut self, lo: usize, hi: usize) -> usize {
        range_usize(self, lo, hi)
    }

    pub fn weighted_pick(&mut self, weights: &[f32]) -> Option<usize> {
        weighted_pick(self, weights)
    }

    pub fn shuffle<T>(&mut self, values: &mut [T]) {
        shuffle(self, values);
    }
}

pub trait DeterministicRng {
    fn next_u32(&mut self) -> u32;
}

impl DeterministicRng for GameRng {
    fn next_u32(&mut self) -> u32 {
        GameRng::next_u32(self)
    }
}

impl DeterministicRng for FxRng {
    fn next_u32(&mut self) -> u32 {
        FxRng::next_u32(self)
    }
}

/// Samples the 24-bit lattice in `[0, 1)` without rounding up to 1.
pub fn f32_01<R: DeterministicRng + ?Sized>(rng: &mut R) -> f32 {
    ((rng.next_u32() >> 8) as f32) * UNIT_24
}

/// Samples from `lo` toward `hi`, excluding `hi` when the bounds differ.
/// Non-finite or equal bounds return a finite fallback without sampling.
pub fn range_f32<R: DeterministicRng + ?Sized>(rng: &mut R, lo: f32, hi: f32) -> f32 {
    if !lo.is_finite() || !hi.is_finite() {
        return crate::finite_or(lo, hi);
    }
    if lo == hi {
        return lo;
    }

    let unit = f64::from(rng.next_u32()) * UNIT_32;
    let value = (f64::from(lo) + (f64::from(hi) - f64::from(lo)) * unit) as f32;
    if value == hi {
        adjacent_toward(hi, lo)
    } else {
        value
    }
}

fn adjacent_toward(value: f32, toward: f32) -> f32 {
    if value == 0.0 {
        f32::from_bits(1).copysign(toward)
    } else if (toward > value) == (value > 0.0) {
        f32::from_bits(value.to_bits() + 1)
    } else {
        f32::from_bits(value.to_bits() - 1)
    }
}

/// Samples `[lo, hi)` by rejection without modulo bias. Empty or reversed
/// bounds return `lo` without advancing the stream.
pub fn range_usize<R: DeterministicRng + ?Sized>(rng: &mut R, lo: usize, hi: usize) -> usize {
    if lo >= hi {
        return lo;
    }

    let span = hi - lo;
    if let Ok(span) = u32::try_from(span) {
        let threshold = span.wrapping_neg() % span;
        loop {
            let product = u64::from(rng.next_u32()) * u64::from(span);
            if product as u32 >= threshold {
                return lo + (product >> 32) as usize;
            }
        }
    }

    let span = span as u64;
    let threshold = span.wrapping_neg() % span;
    loop {
        let sample = (u64::from(rng.next_u32()) << 32) | u64::from(rng.next_u32());
        if sample >= threshold {
            return lo + (sample % span) as usize;
        }
    }
}

/// Samples an index using only positive finite weights, or returns `None`
/// without sampling if there are none.
pub fn weighted_pick<R: DeterministicRng + ?Sized>(rng: &mut R, weights: &[f32]) -> Option<usize> {
    let total: f64 = weights
        .iter()
        .filter(|weight| weight.is_finite() && **weight > 0.0)
        .map(|weight| f64::from(*weight))
        .sum();
    if total <= 0.0 || !total.is_finite() {
        return None;
    }

    let target = f64::from(rng.next_u32()) * UNIT_32 * total;
    let mut cumulative = 0.0;
    let mut last_positive = None;
    for (index, weight) in weights.iter().enumerate() {
        if weight.is_finite() && *weight > 0.0 {
            last_positive = Some(index);
            cumulative += f64::from(*weight);
            if target < cumulative {
                return Some(index);
            }
        }
    }
    last_positive
}

/// Shuffles in place using Fisher–Yates.
pub fn shuffle<R: DeterministicRng + ?Sized, T>(rng: &mut R, values: &mut [T]) {
    for upper in (1..values.len()).rev() {
        let selected = range_usize(rng, 0, upper + 1);
        values.swap(upper, selected);
    }
}

/// Mixes a seed into a word without advancing any stream.
pub fn hash32(mut value: u32) -> u32 {
    next_mulberry32(&mut value)
}

fn next_mulberry32(state: &mut u32) -> u32 {
    *state = state.wrapping_add(MULBERRY32_INCREMENT);
    let mut value = *state;
    value = (value ^ (value >> 15)).wrapping_mul(value | 1);
    value ^= value.wrapping_add((value ^ (value >> 7)).wrapping_mul(value | 61));
    value ^ (value >> 14)
}

#[cfg(test)]
mod tests {
    use super::{
        f32_01, hash32, range_f32, range_usize, shuffle, weighted_pick, DeterministicRng, FxRng,
        GameRng,
    };

    struct SequenceRng<'a> {
        values: &'a [u32],
        index: usize,
    }

    impl<'a> SequenceRng<'a> {
        fn new(values: &'a [u32]) -> Self {
            Self { values, index: 0 }
        }
    }

    impl DeterministicRng for SequenceRng<'_> {
        fn next_u32(&mut self) -> u32 {
            let value = self.values[self.index];
            self.index += 1;
            value
        }
    }

    #[test]
    fn mulberry32_words_match_legacy_random_ts_including_wraparound() {
        let fixtures = [
            (
                0,
                [0x4434_B462, 0x0015_9C37, 0x3928_5B08, 0x256D_8104],
                0xB4AD_E7D4,
            ),
            (
                u32::MAX,
                [0xE57B_F3D3, 0x3081_A5A4, 0xB735_0390, 0xF1AD_E904],
                0xB4AD_E7D3,
            ),
            (
                0x1234_5678,
                [0x1B2C_C72E, 0xF0F7_7B89, 0xF09B_5C53, 0x3BDF_DFD7],
                0xC6E2_3E4C,
            ),
        ];
        for (seed, words, state) in fixtures {
            let mut rng = GameRng::new(seed);
            assert_eq!(hash32(seed), words[0]);
            assert_eq!(core::array::from_fn::<_, 4, _>(|_| rng.next_u32()), words);
            assert_eq!(rng.state(), state);
        }
    }

    #[test]
    fn effect_draws_use_the_xor_seed_and_do_not_shift_game_draws() {
        let seed = 0x1234_5678;
        let mut game = GameRng::new(seed);
        let mut headless = game;
        let mut fx = FxRng::new(seed);
        assert_eq!(fx.state(), 0x8C03_2FC1);
        for (tick, word) in [0xB47C_1701, 0x1FF9_63FC, 0xAE97_A3D6, 0xD8B2_C5E0]
            .into_iter()
            .enumerate()
        {
            assert_eq!(fx.next_u32(), word);
            assert_eq!(game.next_u32(), headless.next_u32(), "tick {tick}");
        }
        assert_eq!(fx.state(), 0x40B1_1795);
        assert_eq!(game.state(), headless.state());
    }

    #[test]
    fn unit_samples_never_round_to_one() {
        let mut rng = SequenceRng::new(&[0, 0x8000_0000, u32::MAX]);
        assert_eq!(f32_01(&mut rng), 0.0);
        assert_eq!(f32_01(&mut rng), 0.5);
        assert_eq!(f32_01(&mut rng).to_bits(), 0x3F7F_FFFF);
    }

    #[test]
    fn float_ranges_exclude_the_second_endpoint_even_after_rounding() {
        let mut rng = SequenceRng::new(&[0, 0x8000_0000, u32::MAX, u32::MAX, u32::MAX]);
        assert_eq!(range_f32(&mut rng, -2.0, 6.0), -2.0);
        assert_eq!(range_f32(&mut rng, -f32::MAX, f32::MAX), 0.0);
        assert_eq!(
            range_f32(&mut rng, 2.0, 6.0).to_bits(),
            6.0_f32.to_bits() - 1
        );
        assert_eq!(
            range_f32(&mut rng, 6.0, 2.0).to_bits(),
            2.0_f32.to_bits() + 1
        );
        assert_eq!(
            range_f32(&mut rng, -f32::from_bits(1), 0.0).to_bits(),
            0x8000_0001
        );
    }

    #[test]
    fn degenerate_or_invalid_bounds_leave_the_stream_untouched() {
        let mut rng = SequenceRng::new(&[]);
        assert_eq!(range_f32(&mut rng, 4.0, 4.0), 4.0);
        assert_eq!(range_f32(&mut rng, f32::NAN, 4.0), 4.0);
        assert_eq!(range_f32(&mut rng, 4.0, f32::INFINITY), 4.0);
        assert_eq!(range_f32(&mut rng, f32::NAN, f32::INFINITY), 0.0);
        assert_eq!(range_usize(&mut rng, 7, 7), 7);
        assert_eq!(range_usize(&mut rng, 9, 3), 9);
    }

    #[test]
    fn integer_ranges_reject_bias_and_exclude_the_upper_bound() {
        let mut rng = SequenceRng::new(&[0, u32::MAX, 0]);
        assert_eq!(range_usize(&mut rng, 4, 7), 6);
        assert_eq!(rng.index, 2);
        assert_eq!(range_usize(&mut rng, 9, 10), 9);

        if let Ok(upper) = usize::try_from(1_u64 << 40) {
            let mut wide_rng = SequenceRng::new(&[u32::MAX, u32::MAX]);
            assert_eq!(range_usize(&mut wide_rng, 0, upper), upper - 1);
        }
    }

    #[test]
    fn weighted_pick_obeys_cumulative_boundaries_and_skips_invalid_weights() {
        let weights = [0.0, 1.0, -1.0, f32::NAN, 3.0, f32::INFINITY];
        let mut rng = SequenceRng::new(&[0, 0x3FFF_FFFF, 0x4000_0000, u32::MAX]);
        assert_eq!(weighted_pick(&mut rng, &weights), Some(1));
        assert_eq!(weighted_pick(&mut rng, &weights), Some(1));
        assert_eq!(weighted_pick(&mut rng, &weights), Some(4));
        assert_eq!(weighted_pick(&mut rng, &weights), Some(4));
    }

    #[test]
    fn weighted_pick_without_positive_weights_consumes_no_sample() {
        let mut rng = SequenceRng::new(&[]);
        assert_eq!(weighted_pick(&mut rng, &[]), None);
        assert_eq!(
            weighted_pick(&mut rng, &[0.0, -1.0, f32::NAN, f32::INFINITY]),
            None
        );
    }

    #[test]
    fn shuffle_is_deterministic_and_preserves_every_element() {
        let mut first = GameRng::new(0xBEEF);
        let mut second = GameRng::new(0xBEEF);
        let mut left = [1, 2, 3, 4, 5, 6];
        let mut right = left;
        first.shuffle(&mut left);
        shuffle(&mut second, &mut right);
        assert_eq!(left, right);
        assert_ne!(left, [1, 2, 3, 4, 5, 6]);
        left.sort_unstable();
        assert_eq!(left, [1, 2, 3, 4, 5, 6]);
        let mut empty_rng = SequenceRng::new(&[]);
        shuffle(&mut empty_rng, &mut [42]);
        shuffle(&mut empty_rng, &mut [] as &mut [usize]);
    }
}
