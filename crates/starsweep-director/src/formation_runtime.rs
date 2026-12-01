//! Fixed-tick lifecycle for a formation's rigid 1.2-second entry window.

use crate::formations::{ArenaBounds, FormationGroup, FORMATION_SLOTS};
use starsweep_content::FormationId;
use starsweep_math::Vec2;

pub const FORMATION_LOCK_TICKS: u16 = 72;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FormationFrame {
    pub locked: bool,
    pub positions: [Option<Vec2>; FORMATION_SLOTS],
}

/// Advances a shared spline group until it releases members to individual movement.
#[derive(Clone, Copy, Debug)]
pub struct FormationEntry {
    group: FormationGroup,
    elapsed_ticks: u16,
}

impl FormationEntry {
    #[must_use]
    pub fn new(id: FormationId) -> Self {
        Self {
            group: FormationGroup::new(id),
            elapsed_ticks: 0,
        }
    }

    #[must_use]
    pub fn with_bounds(id: FormationId, bounds: ArenaBounds) -> Option<Self> {
        Some(Self {
            group: FormationGroup::with_bounds(id, bounds)?,
            elapsed_ticks: 0,
        })
    }

    #[must_use]
    pub const fn elapsed_ticks(self) -> u16 {
        self.elapsed_ticks
    }

    #[must_use]
    pub const fn is_locked(self) -> bool {
        self.elapsed_ticks < FORMATION_LOCK_TICKS
    }

    /// Samples this tick's rigid formation, then advances its fixed-tick age.
    pub fn advance(&mut self) -> FormationFrame {
        let locked = self.is_locked();
        let positions = if locked {
            let progress = f32::from(self.elapsed_ticks) / f32::from(FORMATION_LOCK_TICKS);
            self.group.sample_points(progress).map(Some)
        } else {
            [None; FORMATION_SLOTS]
        };
        if locked {
            self.elapsed_ticks = self.elapsed_ticks.saturating_add(1);
        }
        FormationFrame { locked, positions }
    }
}

#[cfg(test)]
mod tests {
    use super::{FormationEntry, FORMATION_LOCK_TICKS};
    use crate::formations::FORMATION_SLOTS;
    use starsweep_content::FormationId;
    use starsweep_math::ARENA_H;

    #[test]
    fn all_groups_hold_a_rigid_spline_for_exactly_seventy_two_ticks() {
        for id in FormationId::ALL.iter().copied() {
            let mut entry = FormationEntry::new(id);
            for tick in 0..FORMATION_LOCK_TICKS {
                let frame = entry.advance();
                assert!(frame.locked, "{id} released at tick {tick}");
                assert!(frame.positions.iter().all(Option::is_some));
                assert_eq!(entry.elapsed_ticks(), tick + 1);
            }
            let released = entry.advance();
            assert!(!released.locked);
            assert!(released.positions.iter().all(Option::is_none));
            assert_eq!(entry.elapsed_ticks(), FORMATION_LOCK_TICKS);
        }
    }

    #[test]
    fn entry_lock_never_scatters_member_offsets_or_crosses_the_spawn_ceiling() {
        let mut entry = FormationEntry::new(FormationId::WingPincers);
        for _ in 0..FORMATION_LOCK_TICKS {
            let frame = entry.advance();
            let positions: [_; FORMATION_SLOTS] = frame
                .positions
                .map(|position| position.expect("locked member"));
            assert!(positions.iter().all(|position| position.is_finite()));
            assert!(positions
                .iter()
                .all(|position| position.y <= ARENA_H * 0.45 + f32::EPSILON));
        }
        assert!(entry.advance().positions.iter().all(Option::is_none));
    }

    #[test]
    fn constructor_rejects_invalid_custom_arena_bounds() {
        assert!(crate::formations::ArenaBounds::new(f32::NAN, 800.0).is_none());
        assert!(crate::formations::ArenaBounds::new(0.0, 800.0).is_none());
        let bounds = crate::formations::ArenaBounds::new(320.0, 480.0).unwrap();
        let mut entry = FormationEntry::with_bounds(FormationId::BossTwinMirror, bounds).unwrap();
        let positions = entry.advance().positions;
        assert!(positions
            .iter()
            .flatten()
            .all(|position| position.x >= 0.0 && position.x <= 320.0));
        assert!(positions
            .iter()
            .flatten()
            .all(|position| position.y <= 480.0 * 0.45 + f32::EPSILON));
    }
}
