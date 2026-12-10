use starsweep_grid::Aabb;

use crate::{EntityId, Vec2, MAX_VIRUSES};

const PROJECTILE_CELL_SIZE: f32 = 16.0;
const PROJECTILE_GRID_COLS: usize = 29;
const PROJECTILE_GRID_ROWS: usize = 51;
const PROJECTILE_GRID_CELLS: usize = PROJECTILE_GRID_COLS * PROJECTILE_GRID_ROWS;
const PROJECTILE_MAX_INDEXED_RADIUS: f32 = 16.0;
const PROJECTILE_GRID_NODES: usize = MAX_VIRUSES;
const EMPTY: u32 = u32::MAX;
const PROJECTILE_GRID_SMALL_QUERY_CELLS: usize = 16;

/// Fine, fixed-storage broadphase dedicated to swept projectile/body contacts.
/// Other weapon-area queries keep using the general 48px spatial grid. Finer
/// cells reduce candidate scans in projectile-heavy waves while cell and
/// overflow visitation remain deterministic and allocation-free per tick.
#[derive(Clone)]
pub(crate) struct ProjectileVirusGrid {
    cell_head: Box<[u32; PROJECTILE_GRID_CELLS]>,
    row_occupied: Box<[u32; PROJECTILE_GRID_ROWS]>,
    occupied_rows: u64,
    next_node: Box<[u32; PROJECTILE_GRID_NODES]>,
    node_entity: Box<[u32; PROJECTILE_GRID_NODES]>,
    overflow_entities: Box<[u32; MAX_VIRUSES]>,
    entity_bounds: Box<[[f32; 4]; MAX_VIRUSES]>,
    overflow_len: usize,
    node_len: usize,
    max_indexed_radius: f32,
}

impl ProjectileVirusGrid {
    pub(crate) fn new() -> Self {
        Self {
            cell_head: Box::new([EMPTY; PROJECTILE_GRID_CELLS]),
            row_occupied: Box::new([0; PROJECTILE_GRID_ROWS]),
            occupied_rows: 0,
            next_node: Box::new([EMPTY; PROJECTILE_GRID_NODES]),
            node_entity: Box::new([0; PROJECTILE_GRID_NODES]),
            overflow_entities: Box::new([0; MAX_VIRUSES]),
            entity_bounds: Box::new([[0.0; 4]; MAX_VIRUSES]),
            overflow_len: 0,
            node_len: 0,
            max_indexed_radius: 0.0,
        }
    }

    pub(crate) fn rebuild<I>(&mut self, entities: I)
    where
        I: IntoIterator<Item = (EntityId, Aabb)>,
    {
        self.cell_head.fill(EMPTY);
        self.row_occupied.fill(0);
        self.occupied_rows = 0;
        self.overflow_len = 0;
        self.node_len = 0;
        self.max_indexed_radius = 0.0;
        for (entity, bounds) in entities {
            self.insert(entity, bounds);
        }
    }

    pub(crate) fn query_aabb<F>(&mut self, bounds: Aabb, mut visit: F)
    where
        F: FnMut(EntityId),
    {
        if !bounds.min.is_finite() || !bounds.max.is_finite() {
            return;
        }
        let bounds = Aabb::new(
            bounds.min.component_min(bounds.max),
            bounds.min.component_max(bounds.max),
        );
        let indexed_padding = Vec2::splat(self.max_indexed_radius);
        let search_bounds = Aabb::new(bounds.min - indexed_padding, bounds.max + indexed_padding);
        let min_col = cell(search_bounds.min.x, PROJECTILE_GRID_COLS);
        let max_col = cell(search_bounds.max.x, PROJECTILE_GRID_COLS);
        let min_row = cell(search_bounds.min.y, PROJECTILE_GRID_ROWS);
        let max_row = cell(search_bounds.max.y, PROJECTILE_GRID_ROWS);
        let col_count = max_col - min_col + 1;
        let row_count = max_row - min_row + 1;
        if row_count * col_count <= PROJECTILE_GRID_SMALL_QUERY_CELLS {
            // Most projectile legs cover only a handful of cells. Direct
            // row-major head loads avoid two bit-mask scans for these small
            // ranges while preserving cell and linked-list visit order.
            for row in min_row..=max_row {
                let row_start = row * PROJECTILE_GRID_COLS;
                for col in min_col..=max_col {
                    let mut node = self.cell_head[row_start + col];
                    while node != EMPTY {
                        let node_index = node as usize;
                        let entity = unpack_entity(self.node_entity[node_index]);
                        node = self.next_node[node_index];
                        // The expanded bounds are only needed to locate cells
                        // by entity center. Refine against the actual query so
                        // targets outside it do not trigger unnecessary CCD.
                        if self.overlaps_bounds(entity.index(), bounds) {
                            visit(entity);
                        }
                    }
                }
            }
        } else {
            let col_mask = ((1_u32 << col_count) - 1) << min_col;
            let row_mask = ((1_u64 << row_count) - 1) << min_row;
            let mut occupied_rows = self.occupied_rows & row_mask;
            while occupied_rows != 0 {
                let row = occupied_rows.trailing_zeros() as usize;
                occupied_rows &= occupied_rows - 1;
                let mut occupied = self.row_occupied[row] & col_mask;
                let row_start = row * PROJECTILE_GRID_COLS;
                while occupied != 0 {
                    let col = occupied.trailing_zeros() as usize;
                    occupied &= occupied - 1;
                    let mut node = self.cell_head[row_start + col];
                    while node != EMPTY {
                        let node_index = node as usize;
                        let entity = unpack_entity(self.node_entity[node_index]);
                        node = self.next_node[node_index];
                        // The expanded bounds are only needed to locate cells
                        // by entity center. Refine against the actual query so
                        // targets outside it do not trigger unnecessary CCD.
                        if self.overlaps_bounds(entity.index(), bounds) {
                            visit(entity);
                        }
                    }
                }
            }
        }
        for index in 0..self.overflow_len {
            let entity = unpack_entity(self.overflow_entities[index]);
            if self.overlaps_bounds(entity.index(), bounds) {
                visit(entity);
            }
        }
    }

    fn insert(&mut self, entity: EntityId, bounds: Aabb) {
        let bounds = Aabb::new(
            bounds.min.component_min(bounds.max),
            bounds.min.component_max(bounds.max),
        );
        if !bounds.min.is_finite() || !bounds.max.is_finite() {
            return;
        }
        self.entity_bounds[entity.index()] =
            [bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y];
        let radius_x = (bounds.max.x - bounds.min.x) * 0.5;
        let radius_y = (bounds.max.y - bounds.min.y) * 0.5;
        let indexed_radius = radius_x.max(radius_y);
        if indexed_radius > PROJECTILE_MAX_INDEXED_RADIUS || self.node_len == PROJECTILE_GRID_NODES
        {
            self.overflow_entities[self.overflow_len] = pack_entity(entity);
            self.overflow_len += 1;
            return;
        }
        let center_x = (bounds.min.x + bounds.max.x) * 0.5;
        let center_y = (bounds.min.y + bounds.max.y) * 0.5;
        let cell_row = cell(center_y, PROJECTILE_GRID_ROWS);
        let cell_col = cell(center_x, PROJECTILE_GRID_COLS);
        let cell_index = cell_row * PROJECTILE_GRID_COLS + cell_col;
        let node = self.node_len;
        self.next_node[node] = self.cell_head[cell_index];
        self.node_entity[node] = pack_entity(entity);
        self.row_occupied[cell_row] |= 1_u32 << cell_col;
        self.occupied_rows |= 1_u64 << cell_row;
        self.cell_head[cell_index] = node as u32;
        self.node_len += 1;
        self.max_indexed_radius = self.max_indexed_radius.max(indexed_radius);
    }

    fn overlaps_bounds(&self, entity_index: usize, bounds: Aabb) -> bool {
        let [min_x, min_y, max_x, max_y] = self.entity_bounds[entity_index];
        min_x <= bounds.max.x
            && max_x >= bounds.min.x
            && min_y <= bounds.max.y
            && max_y >= bounds.min.y
    }
}

#[inline]
fn pack_entity(entity: EntityId) -> u32 {
    u32::from(entity.index) | (u32::from(entity.generation) << 16)
}

#[inline]
fn unpack_entity(entity: u32) -> EntityId {
    EntityId {
        index: entity as u16,
        generation: (entity >> 16) as u16,
    }
}

fn cell(coordinate: f32, extent: usize) -> usize {
    if coordinate <= 0.0 {
        0
    } else {
        ((coordinate / PROJECTILE_CELL_SIZE) as usize).min(extent - 1)
    }
}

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
    use super::{circle_contact_time, swept_bounds, ProjectileVirusGrid};
    use crate::{EntityId, Vec2};
    use starsweep_grid::Aabb;

    fn entity_id(index: u16) -> EntityId {
        EntityId {
            index,
            generation: 0,
        }
    }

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

    #[test]
    fn projectile_grid_visits_multi_cell_viruses_once_and_keeps_overflow_visible() {
        let mut grid = ProjectileVirusGrid::new();
        grid.rebuild([
            (
                entity_id(7),
                Aabb::new(Vec2::new(17.0, 17.0), Vec2::new(47.0, 47.0)),
            ),
            (
                entity_id(9),
                Aabb::new(Vec2::new(10.0, 10.0), Vec2::new(210.0, 210.0)),
            ),
            (
                entity_id(12),
                Aabb::new(Vec2::new(33.0, 17.0), Vec2::new(47.0, 31.0)),
            ),
        ]);

        let mut visited = Vec::new();
        grid.query_aabb(
            Aabb::new(Vec2::new(0.0, 0.0), Vec2::new(64.0, 64.0)),
            |entity| visited.push(entity),
        );
        visited.sort_unstable_by_key(|entity| entity.index);

        assert_eq!(visited, [entity_id(7), entity_id(9), entity_id(12)]);

        let mut distant = Vec::new();
        grid.query_aabb(
            Aabb::new(Vec2::new(300.0, 300.0), Vec2::new(320.0, 320.0)),
            |entity| distant.push(entity),
        );
        assert!(distant.is_empty());
    }

    #[test]
    fn projectile_grid_uses_expanded_bounds_only_for_cell_selection() {
        let mut grid = ProjectileVirusGrid::new();
        grid.rebuild([
            // This indexed body sets the search padding to eight pixels.
            (
                entity_id(1),
                Aabb::new(Vec2::new(20.0, 20.0), Vec2::new(36.0, 36.0)),
            ),
            // Its center is inside the expanded cell range, but its AABB is
            // entirely beyond the actual query and must not be visited.
            (
                entity_id(2),
                Aabb::new(Vec2::new(66.0, 30.0), Vec2::new(74.0, 38.0)),
            ),
        ]);

        let mut visited = Vec::new();
        grid.query_aabb(
            Aabb::new(Vec2::new(0.0, 0.0), Vec2::new(64.0, 64.0)),
            |entity| visited.push(entity),
        );

        assert_eq!(visited, [entity_id(1)]);
    }

    #[test]
    fn projectile_grid_preserves_entity_generations() {
        let mut grid = ProjectileVirusGrid::new();
        let live_entity = EntityId {
            index: 7,
            generation: 42,
        };
        grid.rebuild([(
            live_entity,
            Aabb::new(Vec2::new(20.0, 20.0), Vec2::new(28.0, 28.0)),
        )]);

        let mut visited = Vec::new();
        grid.query_aabb(
            Aabb::new(Vec2::new(16.0, 16.0), Vec2::new(32.0, 32.0)),
            |entity| visited.push(entity),
        );

        assert_eq!(visited, [live_entity]);
    }

    #[test]
    fn row_masks_preserve_cell_and_overflow_visit_order() {
        let mut grid = ProjectileVirusGrid::new();
        grid.rebuild([
            (
                entity_id(10),
                Aabb::new(Vec2::new(17.0, 17.0), Vec2::new(23.0, 23.0)),
            ),
            (
                entity_id(20),
                Aabb::new(Vec2::new(17.0, 17.0), Vec2::new(23.0, 23.0)),
            ),
            (
                entity_id(30),
                Aabb::new(Vec2::new(1.0, 17.0), Vec2::new(7.0, 23.0)),
            ),
            (
                entity_id(40),
                Aabb::new(Vec2::new(33.0, 1.0), Vec2::new(39.0, 7.0)),
            ),
            (
                entity_id(50),
                Aabb::new(Vec2::new(80.0, 80.0), Vec2::new(120.0, 120.0)),
            ),
        ]);

        let mut visited = Vec::new();
        grid.query_aabb(
            Aabb::new(Vec2::new(0.0, 0.0), Vec2::new(450.0, 800.0)),
            |entity| visited.push(entity),
        );

        // Query order remains row-major, each cell's linked-list insertion
        // order remains newest-first, and oversized entities remain last.
        assert_eq!(
            visited,
            [
                entity_id(40),
                entity_id(30),
                entity_id(20),
                entity_id(10),
                entity_id(50)
            ]
        );
    }

    #[test]
    fn small_query_preserves_row_major_and_overflow_visit_order() {
        let mut grid = ProjectileVirusGrid::new();
        grid.rebuild([
            (
                entity_id(10),
                Aabb::new(Vec2::new(20.0, 20.0), Vec2::new(24.0, 24.0)),
            ),
            (
                entity_id(20),
                Aabb::new(Vec2::new(20.0, 20.0), Vec2::new(24.0, 24.0)),
            ),
            (
                entity_id(30),
                Aabb::new(Vec2::new(30.0, 20.0), Vec2::new(34.0, 24.0)),
            ),
            (
                entity_id(40),
                Aabb::new(Vec2::new(20.0, 30.0), Vec2::new(24.0, 34.0)),
            ),
            (
                entity_id(50),
                Aabb::new(Vec2::new(14.0, 14.0), Vec2::new(50.0, 50.0)),
            ),
        ]);

        let mut visited = Vec::new();
        grid.query_aabb(
            Aabb::new(Vec2::new(16.0, 16.0), Vec2::new(32.0, 32.0)),
            |entity| visited.push(entity),
        );

        assert_eq!(
            visited,
            [
                entity_id(20),
                entity_id(10),
                entity_id(30),
                entity_id(40),
                entity_id(50)
            ]
        );
    }

    #[test]
    fn occupied_row_mask_is_rebuilt_without_stale_rows() {
        let mut grid = ProjectileVirusGrid::new();
        grid.rebuild([(
            entity_id(1),
            Aabb::new(Vec2::new(17.0, 801.0), Vec2::new(23.0, 807.0)),
        )]);
        grid.rebuild([(
            entity_id(2),
            Aabb::new(Vec2::new(17.0, 17.0), Vec2::new(23.0, 23.0)),
        )]);

        let mut visited = Vec::new();
        grid.query_aabb(
            Aabb::new(Vec2::new(0.0, 768.0), Vec2::new(32.0, 816.0)),
            |entity| visited.push(entity),
        );

        assert!(visited.is_empty());
    }

    #[test]
    fn center_grid_covers_tangencies_edges_and_oversized_overflow_without_duplicates() {
        let mut grid = ProjectileVirusGrid::new();
        let mut entities = Vec::new();
        for index in 0..128_u16 {
            let x = f32::from((index * 37) % 530) - 40.0;
            let y = f32::from((index * 53) % 880) - 40.0;
            let radius = if index % 11 == 0 {
                20.0 + f32::from(index % 7)
            } else {
                4.0 + f32::from(index % 13)
            };
            entities.push((
                entity_id(index),
                Aabb::new(
                    Vec2::new(x - radius, y - radius),
                    Vec2::new(x + radius, y + radius),
                ),
            ));
        }
        entities.push((
            entity_id(200),
            Aabb::new(Vec2::new(24.0, 224.0), Vec2::new(56.0, 256.0)),
        ));
        grid.rebuild(entities.iter().copied());

        let mut queries = Vec::new();
        for index in 0..128_u16 {
            let x = f32::from((index * 71) % 560) - 48.0;
            let y = f32::from((index * 43) % 900) - 48.0;
            let width = f32::from(index % 33);
            queries.push(Aabb::new(
                Vec2::new(x, y),
                Vec2::new(x + width, y + width * 0.75),
            ));
        }
        queries.push(Aabb::new(Vec2::new(0.0, 240.0), Vec2::new(24.0, 240.0)));
        queries.push(Aabb::new(Vec2::new(-24.0, -24.0), Vec2::new(-8.0, -8.0)));
        queries.push(Aabb::new(Vec2::new(448.0, 768.0), Vec2::new(472.0, 824.0)));

        for query in queries {
            let mut visited = Vec::new();
            grid.query_aabb(query, |entity| visited.push(entity));
            visited.sort_unstable_by_key(|entity| entity.index);
            assert!(visited
                .windows(2)
                .all(|pair| pair[0].index != pair[1].index));

            for (entity, bounds) in &entities {
                let intersects = bounds.min.x <= query.max.x
                    && bounds.max.x >= query.min.x
                    && bounds.min.y <= query.max.y
                    && bounds.max.y >= query.min.y;
                if intersects {
                    assert!(
                        visited
                            .binary_search_by_key(&entity.index, |candidate| candidate.index)
                            .is_ok(),
                        "query ({:?}, {:?}) missed entity {:?} with bounds ({:?}, {:?})",
                        query.min,
                        query.max,
                        entity,
                        bounds.min,
                        bounds.max
                    );
                }
            }
        }
    }
}
