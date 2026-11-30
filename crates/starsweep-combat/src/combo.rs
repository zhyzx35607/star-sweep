pub const COMBO_TIMEOUT_TICKS: u64 = 180;
const MIN_HIT_SCORE_INTERVAL: u64 = 6;

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum ComboRank {
    #[default]
    D = 0,
    C = 1,
    B = 2,
    A = 3,
    S = 4,
    SS = 5,
    SSS = 6,
}

impl ComboRank {
    pub const ALL: [Self; 7] = [
        Self::D,
        Self::C,
        Self::B,
        Self::A,
        Self::S,
        Self::SS,
        Self::SSS,
    ];

    pub const fn coin_bonus_basis_points(self) -> u16 {
        [0, 400, 1_000, 2_000, 3_200, 4_500, 6_000][self as usize]
    }

    pub const fn critical_bonus_basis_points(self) -> u16 {
        [0, 250, 500, 900, 1_300, 1_800, 2_500][self as usize]
    }

    pub const fn score_threshold(self) -> u32 {
        [0, 10, 25, 50, 100, 180, 300][self as usize]
    }

    fn for_score(score: u32) -> Self {
        match score {
            300.. => Self::SSS,
            180..=299 => Self::SS,
            100..=179 => Self::S,
            50..=99 => Self::A,
            25..=49 => Self::B,
            10..=24 => Self::C,
            _ => Self::D,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ComboTracker {
    score: u32,
    expires_at_tick: u64,
    last_hit_tick: Option<u64>,
    last_event_tick: Option<u64>,
    last_processed_tick: Option<u64>,
}

impl ComboTracker {
    pub fn score(&self) -> u32 {
        self.score
    }

    pub fn rank(&self, tick: u64) -> ComboRank {
        if self.expires_at_tick > tick {
            ComboRank::for_score(self.score)
        } else {
            ComboRank::D
        }
    }

    pub fn expires_at_tick(&self) -> u64 {
        self.expires_at_tick
    }

    pub fn coin_bonus_basis_points(&self, tick: u64) -> u16 {
        self.rank(tick).coin_bonus_basis_points()
    }

    pub fn critical_bonus_basis_points(&self, tick: u64) -> u16 {
        self.rank(tick).critical_bonus_basis_points()
    }

    pub fn record_hit(&mut self, tick: u64) -> bool {
        if !self.accept_tick(tick) {
            return false;
        }
        self.refresh(tick);
        let earns_score = self
            .last_hit_tick
            .is_none_or(|last_hit| tick.saturating_sub(last_hit) >= MIN_HIT_SCORE_INTERVAL);
        if earns_score {
            self.score = self.score.saturating_add(1);
            self.last_hit_tick = Some(tick);
        }
        true
    }

    pub fn record_kill(&mut self, tick: u64) -> bool {
        self.record_event(tick, 8)
    }

    pub fn record_graze(&mut self, tick: u64) -> bool {
        self.record_event(tick, 5)
    }

    /// Expires the combo if its fixed-tick grace window has elapsed.
    pub fn tick(&mut self, tick: u64) -> ComboRank {
        if self.last_processed_tick.is_some_and(|last| tick < last) {
            return self.rank(tick);
        }
        self.last_processed_tick = Some(tick);
        if self.expires_at_tick <= tick {
            self.score = 0;
            self.last_hit_tick = None;
        }
        self.rank(tick)
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn hash_into(&self, mut write: impl FnMut(u64)) {
        write(u64::from(self.score));
        write(self.expires_at_tick);
        write(u64::from(self.last_hit_tick.is_some()));
        write(self.last_hit_tick.unwrap_or_default());
        write(u64::from(self.last_event_tick.is_some()));
        write(self.last_event_tick.unwrap_or_default());
        write(u64::from(self.last_processed_tick.is_some()));
        write(self.last_processed_tick.unwrap_or_default());
    }

    fn record_event(&mut self, tick: u64, score: u32) -> bool {
        if !self.accept_tick(tick) {
            return false;
        }
        self.refresh(tick);
        self.score = self.score.saturating_add(score);
        true
    }

    fn accept_tick(&self, tick: u64) -> bool {
        self.last_event_tick.is_none_or(|last| tick >= last)
            && self.last_processed_tick.is_none_or(|last| tick >= last)
    }

    fn refresh(&mut self, tick: u64) {
        if self.expires_at_tick <= tick {
            self.score = 0;
            self.last_hit_tick = None;
        }
        self.expires_at_tick = tick.saturating_add(COMBO_TIMEOUT_TICKS);
        self.last_event_tick = Some(tick);
    }
}

#[cfg(test)]
mod tests {
    use super::{ComboRank, ComboTracker, COMBO_TIMEOUT_TICKS};

    #[test]
    fn every_rank_has_ordered_thresholds_and_the_authored_maximum_bonuses() {
        assert_eq!(
            ComboRank::ALL.map(ComboRank::score_threshold),
            [0, 10, 25, 50, 100, 180, 300]
        );
        assert_eq!(ComboRank::SSS.coin_bonus_basis_points(), 6_000);
        assert_eq!(ComboRank::SSS.critical_bonus_basis_points(), 2_500);
        assert!(ComboRank::ALL.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn kill_and_graze_points_reach_ranks_and_keep_the_combo_alive() {
        let mut combo = ComboTracker::default();
        for tick in 0..12 {
            combo.record_kill(tick);
        }
        assert_eq!(combo.rank(11), ComboRank::A);
        assert_eq!(combo.score(), 96);
        combo.record_graze(12);
        assert_eq!(combo.rank(12), ComboRank::S);
        assert_eq!(combo.expires_at_tick(), 12 + COMBO_TIMEOUT_TICKS);
    }

    #[test]
    fn sustained_hits_score_at_most_once_every_six_ticks() {
        let mut combo = ComboTracker::default();
        for tick in 0..=12 {
            assert!(combo.record_hit(tick));
        }
        assert_eq!(combo.score(), 3);
        assert_eq!(combo.rank(12), ComboRank::D);
        assert_eq!(combo.rank(13), ComboRank::D);
        assert_eq!(combo.rank(12), ComboRank::D);
    }

    #[test]
    fn timeout_drops_all_rank_bonuses_and_restarts_score_cleanly() {
        let mut combo = ComboTracker::default();
        for tick in 0..15 {
            combo.record_kill(tick);
        }
        assert_eq!(combo.rank(14), ComboRank::S);
        assert_eq!(combo.critical_bonus_basis_points(14), 1_300);
        assert_eq!(combo.tick(14 + COMBO_TIMEOUT_TICKS), ComboRank::D);
        assert_eq!(combo.score(), 0);
        combo.record_kill(14 + COMBO_TIMEOUT_TICKS + 1);
        assert_eq!(combo.score(), 8);
    }

    #[test]
    fn stale_events_cannot_rewind_or_extend_combo_state() {
        let mut combo = ComboTracker::default();
        combo.record_kill(20);
        assert!(!combo.record_graze(19));
        assert_eq!(combo.score(), 8);
        assert_eq!(combo.expires_at_tick(), 20 + COMBO_TIMEOUT_TICKS);
        let mut advanced = ComboTracker::default();
        advanced.record_kill(10);
        assert_eq!(advanced.tick(200), ComboRank::D);
        assert!(!advanced.record_kill(199));
        assert_eq!(advanced.score(), 0);
    }

    #[test]
    fn hash_distinguishes_pending_timeout_and_hit_cadence_state() {
        let mut left = ComboTracker::default();
        let mut right = ComboTracker::default();
        left.record_hit(1);
        right.record_hit(2);
        let mut left_hash = Vec::new();
        let mut right_hash = Vec::new();
        left.hash_into(|word| left_hash.push(word));
        right.hash_into(|word| right_hash.push(word));
        assert_ne!(left_hash, right_hash);
    }
}
