use starsweep_grid::Aabb;

use crate::Vec2;

pub(crate) fn swept_bounds(start: Vec2, end: Vec2, radius: f32) -> Aabb {
    let padding = Vec2::splat(radius);
    Aabb::new(
        start.component_min(end) - padding,
        start.component_max(end) + padding,
    )
}

pub(crate) fn circle_contact_time(start: Vec2, end: Vec2, radius: f32) -> Option<f32> {
    let offset = end - start;
    let excess = start.length_squared() - radius * radius;
    if excess <= 0.0 {
        return Some(0.0);
    }
    let projection = start.dot(offset);
    if projection >= 0.0 {
        return None;
    }
    let squared_speed = offset.length_squared();
    let discriminant = projection * projection - squared_speed * excess;
    if discriminant < 0.0 {
        return None;
    }
    let time = excess / (-projection + discriminant.sqrt());
    (time <= 1.0).then_some(time)
}

#[cfg(test)]
mod tests {
    use super::{circle_contact_time, swept_bounds};
    use crate::Vec2;

    #[test]
    fn sweep_detects_high_speed_crossing_between_frames() {
        let first_contact = circle_contact_time(Vec2::new(-20.0, 0.0), Vec2::new(20.0, 0.0), 4.0);
        assert_eq!(first_contact, Some(0.4));
    }

    #[test]
    fn sweep_gets_tangent_at_the_end() {
        assert_eq!(
            circle_contact_time(Vec2::new(-20.0, 4.0), Vec2::new(0.0, 4.0), 4.0),
            Some(1.0)
        );
    }

    #[test]
    fn sweep_detects_already_overlapping_bodies() {
        assert_eq!(
            circle_contact_time(Vec2::new(1.0, 1.0), Vec2::new(11.0, 11.0), 2.0),
            Some(0.0)
        );
    }

    #[test]
    fn sweep_rejects_non_intersecting_and_receding_paths() {
        assert_eq!(
            circle_contact_time(Vec2::new(20.0, 0.0), Vec2::new(30.0, 0.0), 5.0),
            None
        );
        assert_eq!(
            circle_contact_time(Vec2::new(-20.0, 6.0), Vec2::new(30.0, 6.0), 5.0),
            None
        );
        assert_eq!(
            circle_contact_time(Vec2::new(-20.0, 0.0), Vec2::new(-10.0, 0.0), 5.0),
            None
        );
    }

    #[test]
    fn sweep_bounds_include_extent_in_both_directions() {
        let bounds = swept_bounds(Vec2::new(10.0, 20.0), Vec2::new(4.0, 22.0), 3.0);
        assert_eq!(bounds.min, Vec2::new(1.0, 17.0));
        assert_eq!(bounds.max, Vec2::new(13.0, 25.0));
    }
}
