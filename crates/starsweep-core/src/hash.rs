pub(crate) struct StateHasher(u64);

impl StateHasher {
    pub(crate) const fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    pub(crate) fn bytes(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 ^= u64::from(*byte);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }

    pub(crate) fn word(&mut self, value: u64) {
        self.bytes(&value.to_le_bytes());
    }

    pub(crate) fn scalar(&mut self, value: f32) {
        let bits = if value == 0.0 { 0 } else { value.to_bits() };
        self.bytes(&bits.to_le_bytes());
    }

    pub(crate) fn real(&mut self, value: f64) {
        self.word(if value == 0.0 { 0 } else { value.to_bits() });
    }

    pub(crate) fn point(&mut self, point: starsweep_math::Vec2) {
        self.scalar(point.x);
        self.scalar(point.y);
    }

    pub(crate) const fn finish(self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::StateHasher;

    #[test]
    fn checksum_matches_fnv1a_reference() {
        let mut hash = StateHasher::new();
        hash.bytes(b"hello");
        assert_eq!(hash.finish(), 0xa430_d846_80aa_bd0b);
    }

    #[test]
    fn scalar_encodes_little_endian_and_canonical_zero() {
        let mut first = StateHasher::new();
        let mut second = StateHasher::new();
        first.scalar(1.0);
        first.scalar(-0.0);
        second.bytes(&[0, 0, 128, 63, 0, 0, 0, 0]);
        assert_eq!(first.finish(), second.finish());
    }
}
