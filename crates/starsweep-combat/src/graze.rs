use starsweep_math::Vec2;

pub const GRAZE_RING_EXTRA_RADIUS: f32 = 22.0;
pub const MAX_TRACKED_GRAZE_CONTACTS: usize = 2_048;

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum GrazeContact {
    #[default]
    None = 0,
    Grazed = 1,
    Collision = 2,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GrazeRing {
    ship_radius: f32,
}

impl GrazeRing {
    pub fn new(ship_radius: f32) -> Self {
        let ship_radius = if ship_radius.is_finite() {
            ship_radius.max(0.0)
        } else {
            0.0
        };
        Self { ship_radius }
    }

    pub fn ship_radius(self) -> f32 {
        self.ship_radius
    }

    pub fn outer_radius(self) -> f32 {
        self.ship_radius + GRAZE_RING_EXTRA_RADIUS
    }

    /// Classifies a pair of swept circles in relative motion. The annulus
    /// extends exactly 22 logical pixels beyond the ship/hazard collision edge.
    pub fn classify_sweep(
        &self,
        ship_previous: Vec2,
        ship_current: Vec2,
        hazard_previous: Vec2,
        hazard_current: Vec2,
        hazard_radius: f32,
    ) -> GrazeContact {
        if !ship_previous.is_finite()
            || !ship_current.is_finite()
            || !hazard_previous.is_finite()
            || !hazard_current.is_finite()
            || !hazard_radius.is_finite()
            || hazard_radius < 0.0
        {
            return GrazeContact::None;
        }

        let start = [
            f64::from(hazard_previous.x) - f64::from(ship_previous.x),
            f64::from(hazard_previous.y) - f64::from(ship_previous.y),
        ];
        let end = [
            f64::from(hazard_current.x) - f64::from(ship_current.x),
            f64::from(hazard_current.y) - f64::from(ship_current.y),
        ];
        let ship_radius = f64::from(self.ship_radius);
        let hazard_radius = f64::from(hazard_radius);
        let collision_radius = ship_radius + hazard_radius;
        let outer_radius = collision_radius + f64::from(GRAZE_RING_EXTRA_RADIUS);
        let distance_squared = origin_segment_distance_squared(start, end);

        if distance_squared > outer_radius * outer_radius {
            GrazeContact::None
        } else if distance_squared <= collision_radius * collision_radius {
            GrazeContact::Collision
        } else {
            GrazeContact::Grazed
        }
    }
}

impl Default for GrazeRing {
    fn default() -> Self {
        Self::new(0.0)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct GrazeRecord {
    hazard_id: u64,
    ship_slot: u8,
    occupied: bool,
}

/// Fixed-capacity, allocation-free per-run graze deduplication. Hazard IDs
/// should include the core entity generation; call `forget` when reusing one.
#[derive(Clone, Debug, PartialEq)]
pub struct GrazeTracker {
    records: [GrazeRecord; MAX_TRACKED_GRAZE_CONTACTS],
    next_replacement: usize,
    len: usize,
}

impl Default for GrazeTracker {
    fn default() -> Self {
        Self {
            records: [GrazeRecord::default(); MAX_TRACKED_GRAZE_CONTACTS],
            next_replacement: 0,
            len: 0,
        }
    }
}

impl GrazeTracker {
    /// Returns true once for each ship/hazard pair while its record is retained.
    pub fn record(
        &mut self,
        ship_slot: u8,
        hazard_id: u64,
        contact: GrazeContact,
        _tick: u64,
    ) -> bool {
        if contact != GrazeContact::Grazed {
            return false;
        }
        if self.records.iter().any(|record| {
            record.occupied && record.ship_slot == ship_slot && record.hazard_id == hazard_id
        }) {
            return false;
        }

        let index = self
            .records
            .iter()
            .position(|record| !record.occupied)
            .unwrap_or_else(|| {
                let index = self.next_replacement;
                self.next_replacement = (self.next_replacement + 1) % MAX_TRACKED_GRAZE_CONTACTS;
                index
            });
        if !self.records[index].occupied {
            self.len += 1;
        }
        self.records[index] = GrazeRecord {
            hazard_id,
            ship_slot,
            occupied: true,
        };
        true
    }

    pub fn forget(&mut self, ship_slot: u8, hazard_id: u64) -> bool {
        let Some(record) = self.records.iter_mut().find(|record| {
            record.occupied && record.ship_slot == ship_slot && record.hazard_id == hazard_id
        }) else {
            return false;
        };
        *record = GrazeRecord::default();
        self.len -= 1;
        true
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn hash_into(&self, mut write: impl FnMut(u64)) {
        write(self.next_replacement as u64);
        write(self.len as u64);
        for (index, record) in self.records.iter().enumerate() {
            if record.occupied {
                write(index as u64);
                write(u64::from(record.ship_slot));
                write(record.hazard_id);
            }
        }
    }
}

fn origin_segment_distance_squared(start: [f64; 2], end: [f64; 2]) -> f64 {
    let segment = [end[0] - start[0], end[1] - start[1]];
    let length_squared = segment[0] * segment[0] + segment[1] * segment[1];
    if length_squared == 0.0 {
        return start[0] * start[0] + start[1] * start[1];
    }
    let projection =
        (-(start[0] * segment[0] + start[1] * segment[1]) / length_squared).clamp(0.0, 1.0);
    let closest = [
        start[0] + projection * segment[0],
        start[1] + projection * segment[1],
    ];
    closest[0] * closest[0] + closest[1] * closest[1]
}

#[cfg(test)]
mod tests {
    use super::{GrazeContact, GrazeRing, GrazeTracker, GRAZE_RING_EXTRA_RADIUS};
    use starsweep_math::Vec2;

    #[test]
    fn static_contacts_distinguish_core_collision_inner_ring_and_outer_tangent() {
        let ring = GrazeRing::new(10.0);
        let ship = Vec2::ZERO;
        let at = |x| Vec2::new(x, 0.0);
        assert_eq!(
            ring.classify_sweep(ship, ship, at(10.0), at(10.0), 2.0),
            GrazeContact::Collision
        );
        assert_eq!(
            ring.classify_sweep(ship, ship, at(22.0), at(22.0), 2.0),
            GrazeContact::Grazed
        );
        assert_eq!(
            ring.classify_sweep(ship, ship, at(34.0), at(34.0), 2.0),
            GrazeContact::Grazed
        );
        assert_eq!(
            ring.classify_sweep(ship, ship, at(34.01), at(34.01), 2.0),
            GrazeContact::None
        );
    }

    #[test]
    fn swept_orb_crossing_the_annulus_is_detected_without_transcendental_math() {
        let ring = GrazeRing::new(8.0);
        let contact = ring.classify_sweep(
            Vec2::ZERO,
            Vec2::ZERO,
            Vec2::new(-40.0, 20.0),
            Vec2::new(40.0, 20.0),
            2.0,
        );
        assert_eq!(contact, GrazeContact::Grazed);
    }

    #[test]
    fn relative_sweep_accounts_for_motion_of_both_ship_and_hazard() {
        let ring = GrazeRing::new(6.0);
        let contact = ring.classify_sweep(
            Vec2::new(-20.0, 0.0),
            Vec2::new(20.0, 0.0),
            Vec2::new(0.0, 25.0),
            Vec2::new(0.0, 25.0),
            1.0,
        );
        assert_eq!(contact, GrazeContact::Grazed);
    }

    #[test]
    fn swept_path_through_the_ship_body_is_collision_not_a_graze_reward() {
        let ring = GrazeRing::new(8.0);
        assert_eq!(
            ring.classify_sweep(
                Vec2::ZERO,
                Vec2::ZERO,
                Vec2::new(-30.0, 0.0),
                Vec2::new(30.0, 0.0),
                1.0
            ),
            GrazeContact::Collision
        );
    }

    #[test]
    fn invalid_positions_radii_and_ship_sizes_are_safely_rejected() {
        let ring = GrazeRing::new(f32::NAN);
        assert_eq!(ring.ship_radius(), 0.0);
        assert_eq!(ring.outer_radius(), GRAZE_RING_EXTRA_RADIUS);
        assert_eq!(
            ring.classify_sweep(Vec2::ZERO, Vec2::ZERO, Vec2::ZERO, Vec2::ZERO, -1.0),
            GrazeContact::None
        );
        assert_eq!(
            ring.classify_sweep(
                Vec2::new(f32::INFINITY, 0.0),
                Vec2::ZERO,
                Vec2::ZERO,
                Vec2::ZERO,
                1.0
            ),
            GrazeContact::None
        );
    }

    #[test]
    fn tracker_deduplicates_per_ship_hazard_and_forgets_reused_generations() {
        let mut tracker = GrazeTracker::default();
        assert!(!tracker.record(0, 17, GrazeContact::Collision, 1));
        assert!(tracker.record(0, 17, GrazeContact::Grazed, 2));
        assert!(!tracker.record(0, 17, GrazeContact::Grazed, 3));
        assert!(tracker.record(1, 17, GrazeContact::Grazed, 3));
        assert_eq!(tracker.len(), 2);
        assert!(tracker.forget(0, 17));
        assert!(tracker.record(0, 17, GrazeContact::Grazed, 4));
        assert_eq!(tracker.len(), 2);
    }

    #[test]
    fn fixed_capacity_tracker_replaces_deterministically_and_hashes_latent_records() {
        let mut tracker = GrazeTracker::default();
        for hazard in 0..super::MAX_TRACKED_GRAZE_CONTACTS as u64 {
            assert!(tracker.record(0, hazard, GrazeContact::Grazed, 0));
        }
        assert_eq!(tracker.len(), super::MAX_TRACKED_GRAZE_CONTACTS);
        assert!(tracker.record(
            0,
            super::MAX_TRACKED_GRAZE_CONTACTS as u64,
            GrazeContact::Grazed,
            1
        ));
        assert!(tracker.record(0, 0, GrazeContact::Grazed, 2));
        assert!(!tracker.record(0, 0, GrazeContact::Grazed, 3));
        let mut hashes = Vec::new();
        tracker.hash_into(|word| hashes.push(word));
        assert_eq!(hashes[1], super::MAX_TRACKED_GRAZE_CONTACTS as u64);
    }
}
