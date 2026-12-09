#![forbid(unsafe_code)]

use starsweep_math::Vec2;

pub const CELL_SIZE: f32 = 48.0;
pub const GRID_COLS: usize = 10;
pub const GRID_ROWS: usize = 18;
pub const GRID_CELLS: usize = GRID_COLS * GRID_ROWS;
pub const MAX_CELLS_PER_ENTITY: usize = 16;

const EMPTY: u32 = u32::MAX;
const NODES_PER_ENTITY: usize = 4;

/// An axis-aligned box in the logical arena coordinate system.
#[derive(Clone, Copy)]
pub struct Aabb {
    pub min: Vec2,
    pub max: Vec2,
}

impl Aabb {
    pub fn new(min: Vec2, max: Vec2) -> Self {
        Self { min, max }
    }

    pub fn from_center_half_extents(center: Vec2, half_extents: Vec2) -> Self {
        let center_x = f64::from(center.x);
        let center_y = f64::from(center.y);
        let half_x = f64::from(half_extents.x.abs());
        let half_y = f64::from(half_extents.y.abs());
        Self {
            min: Vec2::new(-round_up(half_x - center_x), -round_up(half_y - center_y)),
            max: Vec2::new(round_up(center_x + half_x), round_up(center_y + half_y)),
        }
    }

    fn is_finite(self) -> bool {
        self.min.is_finite() && self.max.is_finite()
    }

    fn normalized(self) -> Self {
        Self {
            min: self.min.component_min(self.max),
            max: self.min.component_max(self.max),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InsertResult {
    Inserted,
    /// The entity is stored in the bounded overflow list and remains queryable.
    Overflowed,
    AlreadyInserted,
    EntityOutOfRange,
    InvalidBounds,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RebuildReport {
    pub inserted: usize,
    pub overflowed: usize,
    pub rejected: usize,
}

/// A fixed-storage spatial hash grid. Entity IDs are dense indices in `0..MAX_ENTITIES`.
///
/// The default layout is 10×18 with 48-unit cells. Coordinates outside the grid
/// map to its outermost cells; queries still test the original AABB. Clear or
/// rebuild after movement; stored entity IDs are slot indices, not generation handles.
/// A linear pool provides four links per entity slot on average. A body that
/// needs more than 16 links or cannot fit in the remaining pool is checked from
/// a fixed overflow list. Queries cost the visited cell links plus that list.
#[derive(Clone)]
pub struct SpatialHashGrid<const MAX_ENTITIES: usize, const NUM_CELLS: usize = GRID_CELLS> {
    cell_head: Box<[u32]>,
    next_node: Box<[[u32; NODES_PER_ENTITY]]>,
    node_entity: Box<[[u32; NODES_PER_ENTITY]]>,
    entity_bounds: Box<[[f32; 4]]>,
    inserted: Box<[bool]>,
    visit_stamp: Box<[u32]>,
    current_stamp: u32,
    overflow_entities: Box<[u32]>,
    overflow_len: usize,
    entity_len: usize,
    node_len: usize,
}

impl<const MAX_ENTITIES: usize, const NUM_CELLS: usize> SpatialHashGrid<MAX_ENTITIES, NUM_CELLS> {
    pub fn new() -> Self {
        Self {
            cell_head: vec![EMPTY; NUM_CELLS].into_boxed_slice(),
            next_node: vec![[EMPTY; NODES_PER_ENTITY]; MAX_ENTITIES].into_boxed_slice(),
            node_entity: vec![[0; NODES_PER_ENTITY]; MAX_ENTITIES].into_boxed_slice(),
            entity_bounds: vec![[0.0; 4]; MAX_ENTITIES].into_boxed_slice(),
            inserted: vec![false; MAX_ENTITIES].into_boxed_slice(),
            visit_stamp: vec![0; MAX_ENTITIES].into_boxed_slice(),
            current_stamp: 0,
            overflow_entities: vec![0; MAX_ENTITIES].into_boxed_slice(),
            overflow_len: 0,
            entity_len: 0,
            node_len: 0,
        }
    }

    /// Discards all entries for the next frame without clearing the node pool.
    pub fn clear(&mut self) {
        self.cell_head.fill(EMPTY);
        self.inserted.fill(false);
        self.overflow_len = 0;
        self.entity_len = 0;
        self.node_len = 0;
    }

    /// Alias for `clear`, useful at the start of a simulation rebuild.
    pub fn reset(&mut self) {
        self.clear();
    }

    /// Clears the grid and inserts a new batch without allocating grid-owned memory.
    pub fn rebuild<I>(&mut self, entities: I) -> RebuildReport
    where
        I: IntoIterator<Item = (u32, Aabb)>,
    {
        self.clear();
        let mut report = RebuildReport::default();

        for (entity, bounds) in entities {
            match self.insert(entity, bounds) {
                InsertResult::Inserted => report.inserted += 1,
                InsertResult::Overflowed => {
                    report.inserted += 1;
                    report.overflowed += 1;
                }
                InsertResult::AlreadyInserted
                | InsertResult::EntityOutOfRange
                | InsertResult::InvalidBounds => report.rejected += 1,
            }
        }

        report
    }

    /// Inserts an entity AABB. Rebuild the grid before inserting an entity ID again.
    pub fn insert(&mut self, entity: u32, bounds: Aabb) -> InsertResult {
        self.insert_aabb(entity, bounds.min, bounds.max)
    }

    /// Inserts the entity into every cell touched by its inclusive AABB.
    pub fn insert_aabb(&mut self, entity: u32, min: Vec2, max: Vec2) -> InsertResult {
        let index = entity as usize;
        if entity == EMPTY || index >= MAX_ENTITIES {
            return InsertResult::EntityOutOfRange;
        }
        if self.inserted[index] {
            return InsertResult::AlreadyInserted;
        }

        let bounds = Aabb::new(min, max);
        if !bounds.is_finite() {
            return InsertResult::InvalidBounds;
        }
        let bounds = bounds.normalized();
        self.entity_bounds[index] = [bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y];
        self.inserted[index] = true;
        self.entity_len += 1;

        let Some((min_col, max_col, min_row, max_row)) = self.cell_range(bounds) else {
            self.push_overflow(entity);
            return InsertResult::Overflowed;
        };

        let columns = max_col - min_col + 1;
        let last_row_cells =
            self.cell_index(max_col, max_row) - self.cell_index(min_col, max_row) + 1;
        let required_nodes = columns * (max_row - min_row) + last_row_cells;
        let capacity = MAX_ENTITIES
            .saturating_mul(NODES_PER_ENTITY)
            .min(EMPTY as usize);
        if required_nodes > MAX_CELLS_PER_ENTITY || required_nodes > capacity - self.node_len {
            self.push_overflow(entity);
            return InsertResult::Overflowed;
        }

        for row in min_row..=max_row {
            for cell in self.cell_index(min_col, row)..=self.cell_index(max_col, row) {
                let block = self.node_len / NODES_PER_ENTITY;
                let offset = self.node_len % NODES_PER_ENTITY;
                self.next_node[block][offset] = self.cell_head[cell];
                self.node_entity[block][offset] = entity;
                self.cell_head[cell] = self.node_len as u32;
                self.node_len += 1;
            }
        }

        InsertResult::Inserted
    }

    /// Inserts a circle using its enclosing AABB.
    pub fn insert_circle(&mut self, entity: u32, center: Vec2, radius: f32) -> InsertResult {
        if !center.is_finite() || !radius.is_finite() || radius < 0.0 {
            return InsertResult::InvalidBounds;
        }
        self.insert(
            entity,
            Aabb::from_center_half_extents(center, Vec2::splat(radius)),
        )
    }

    /// Visits each entity whose stored AABB overlaps `bounds`, at most once.
    pub fn query_aabb<F>(&mut self, bounds: Aabb, mut visit: F) -> usize
    where
        F: FnMut(u32),
    {
        if !bounds.is_finite() {
            return 0;
        }
        self.query_matching(bounds.normalized(), None, &mut visit)
    }

    /// Convenience form of `query_aabb` for separate minimum and maximum points.
    pub fn query_aabb_min_max<F>(&mut self, min: Vec2, max: Vec2, visit: F) -> usize
    where
        F: FnMut(u32),
    {
        self.query_aabb(Aabb::new(min, max), visit)
    }

    /// Visits each entity whose AABB intersects the requested circle, at most once.
    pub fn query_radius<F>(&mut self, center: Vec2, radius: f32, mut visit: F) -> usize
    where
        F: FnMut(u32),
    {
        if !center.is_finite() || !radius.is_finite() || radius < 0.0 {
            return 0;
        }

        let bounds = Aabb::from_center_half_extents(center, Vec2::splat(radius));
        self.query_matching(bounds, Some((center, f64::from(radius))), &mut visit)
    }

    pub fn len(&self) -> usize {
        self.entity_len
    }

    pub fn is_empty(&self) -> bool {
        self.entity_len == 0
    }

    /// Number of cell links; overflow entries are excluded.
    pub fn node_count(&self) -> usize {
        self.node_len
    }

    /// Number of entities using the bounded overflow scan.
    pub fn overflow_count(&self) -> usize {
        self.overflow_len
    }

    pub const fn cell_count(&self) -> usize {
        NUM_CELLS
    }

    pub const fn cell_size(&self) -> f32 {
        CELL_SIZE
    }

    pub fn dimensions(&self) -> (usize, usize) {
        Self::grid_dimensions()
    }

    fn push_overflow(&mut self, entity: u32) {
        self.overflow_entities[self.overflow_len] = entity;
        self.overflow_len += 1;
    }

    fn query_matching<F>(
        &mut self,
        bounds: Aabb,
        circle: Option<(Vec2, f64)>,
        visit: &mut F,
    ) -> usize
    where
        F: FnMut(u32),
    {
        let stamp = self.next_query_stamp();
        let mut matched = 0;

        if let Some((min_col, max_col, min_row, max_row)) = self.cell_range(bounds) {
            for row in min_row..=max_row {
                for cell in self.cell_index(min_col, row)..=self.cell_index(max_col, row) {
                    let mut node = self.cell_head[cell];
                    while node != EMPTY {
                        let block = node as usize / NODES_PER_ENTITY;
                        let offset = node as usize % NODES_PER_ENTITY;
                        let entity = self.node_entity[block][offset];
                        self.consider_entity(entity, stamp, bounds, circle, visit, &mut matched);
                        node = self.next_node[block][offset];
                    }
                }
            }
        }

        for overflow_index in 0..self.overflow_len {
            let entity = self.overflow_entities[overflow_index];
            self.consider_entity(entity, stamp, bounds, circle, visit, &mut matched);
        }

        matched
    }

    fn consider_entity<F>(
        &mut self,
        entity: u32,
        stamp: u32,
        query_bounds: Aabb,
        circle: Option<(Vec2, f64)>,
        visit: &mut F,
        matched: &mut usize,
    ) where
        F: FnMut(u32),
    {
        let index = entity as usize;
        if self.visit_stamp[index] == stamp {
            return;
        }
        self.visit_stamp[index] = stamp;
        let [min_x, min_y, max_x, max_y] = self.entity_bounds[index];
        let intersects = match circle {
            Some((center, radius)) => {
                aabb_intersects_circle(min_x, min_y, max_x, max_y, center, radius)
            }
            None => aabb_intersects_aabb(min_x, min_y, max_x, max_y, query_bounds),
        };

        if intersects {
            *matched += 1;
            visit(entity);
        }
    }

    fn next_query_stamp(&mut self) -> u32 {
        self.current_stamp = self.current_stamp.wrapping_add(1);
        if self.current_stamp == 0 {
            self.visit_stamp.fill(0);
            self.current_stamp = 1;
        }
        self.current_stamp
    }

    fn cell_range(&self, bounds: Aabb) -> Option<(usize, usize, usize, usize)> {
        if NUM_CELLS == 0 {
            return None;
        }
        let (cols, rows) = Self::grid_dimensions();
        if cols == 0 || rows == 0 {
            return None;
        }

        let min_col = Self::coordinate_to_cell(bounds.min.x, cols);
        let max_col = Self::coordinate_to_cell(bounds.max.x, cols);
        let min_row = Self::coordinate_to_cell(bounds.min.y, rows);
        let max_row = Self::coordinate_to_cell(bounds.max.y, rows);
        Some((min_col, max_col, min_row, max_row))
    }

    fn coordinate_to_cell(value: f32, extent: usize) -> usize {
        if value <= 0.0 {
            0
        } else {
            ((value / CELL_SIZE) as usize).min(extent - 1)
        }
    }

    fn cell_index(&self, col: usize, row: usize) -> usize {
        let (cols, _) = Self::grid_dimensions();
        (row * cols).saturating_add(col).min(NUM_CELLS - 1)
    }

    fn grid_dimensions() -> (usize, usize) {
        if NUM_CELLS == 0 {
            return (0, 0);
        }
        let cols = NUM_CELLS.min(GRID_COLS);
        let rows = 1 + (NUM_CELLS - 1) / cols;
        (cols, rows)
    }
}

impl<const MAX_ENTITIES: usize, const NUM_CELLS: usize> Default
    for SpatialHashGrid<MAX_ENTITIES, NUM_CELLS>
{
    fn default() -> Self {
        Self::new()
    }
}

fn aabb_intersects_aabb(min_x: f32, min_y: f32, max_x: f32, max_y: f32, query: Aabb) -> bool {
    min_x <= query.max.x && max_x >= query.min.x && min_y <= query.max.y && max_y >= query.min.y
}

fn aabb_intersects_circle(
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
    center: Vec2,
    radius: f64,
) -> bool {
    let nearest_x = center.x.max(min_x).min(max_x) as f64;
    let nearest_y = center.y.max(min_y).min(max_y) as f64;
    let dx = center.x as f64 - nearest_x;
    let dy = center.y as f64 - nearest_y;
    dx * dx + dy * dy <= radius * radius
}

fn round_up(value: f64) -> f32 {
    if !value.is_finite() {
        return value as f32;
    }
    let limit = f64::from(f32::MAX);
    let value = value.clamp(-limit, limit);
    let rounded = value as f32;
    if f64::from(rounded) >= value {
        rounded
    } else if rounded == 0.0 {
        f32::from_bits(1)
    } else if rounded.is_sign_negative() {
        f32::from_bits(rounded.to_bits() - 1)
    } else {
        f32::from_bits(rounded.to_bits() + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::{Aabb, InsertResult, SpatialHashGrid, GRID_CELLS};
    use starsweep_math::Vec2;

    fn point(x: f32, y: f32) -> Vec2 {
        Vec2 { x, y }
    }

    fn bounds(min_x: f32, min_y: f32, max_x: f32, max_y: f32) -> Aabb {
        Aabb::new(point(min_x, min_y), point(max_x, max_y))
    }

    fn radius_hits<const MAX: usize, const CELLS: usize>(
        grid: &mut SpatialHashGrid<MAX, CELLS>,
        center: Vec2,
        radius: f32,
    ) -> Vec<u32> {
        let mut hits = Vec::new();
        grid.query_radius(center, radius, |entity| hits.push(entity));
        hits.sort_unstable();
        hits
    }

    #[test]
    fn default_geometry_uses_48_unit_cells_and_ten_by_eighteen() {
        let grid = SpatialHashGrid::<64>::new();
        assert_eq!(grid.cell_size(), 48.0);
        assert_eq!(grid.dimensions(), (10, 18));
        assert_eq!(grid.cell_count(), GRID_CELLS);
    }

    #[test]
    fn inserts_and_queries_an_entity_in_one_cell() {
        let mut grid = SpatialHashGrid::<8, 180>::new();
        assert_eq!(
            grid.insert(3, bounds(12.0, 20.0, 24.0, 32.0)),
            InsertResult::Inserted
        );
        assert_eq!(radius_hits(&mut grid, point(18.0, 26.0), 0.0), vec![3]);
        assert_eq!(grid.len(), 1);
        assert_eq!(grid.node_count(), 1);
    }

    #[test]
    fn aabb_insert_covers_every_intersected_cell() {
        let mut grid = SpatialHashGrid::<8, 180>::new();
        grid.insert(1, bounds(40.0, 40.0, 60.0, 60.0));
        assert_eq!(grid.node_count(), 4);
        for coordinate in [41.0, 59.0] {
            for height in [41.0, 59.0] {
                assert_eq!(
                    radius_hits(&mut grid, point(coordinate, height), 0.0),
                    vec![1]
                );
            }
        }
    }

    #[test]
    fn multi_cell_queries_suppress_duplicate_visits() {
        let mut grid = SpatialHashGrid::<8, 180>::new();
        assert_eq!(
            grid.insert(2, bounds(0.0, 0.0, 150.0, 150.0)),
            InsertResult::Inserted
        );
        assert_eq!(grid.node_count(), 16);
        let mut visits = 0;
        let matches = grid.query_aabb(bounds(0.0, 0.0, 150.0, 150.0), |_| visits += 1);
        assert_eq!(matches, 1);
        assert_eq!(visits, 1);
        assert_eq!(radius_hits(&mut grid, point(149.0, 149.0), 0.0), vec![2]);
    }

    #[test]
    fn radius_query_uses_circle_to_aabb_distance() {
        let mut grid = SpatialHashGrid::<8, 180>::new();
        grid.insert(0, bounds(10.0, 0.0, 20.0, 10.0));
        grid.insert(1, bounds(10.0, 10.0, 20.0, 20.0));
        assert_eq!(radius_hits(&mut grid, point(0.0, 0.0), 10.0), vec![0]);
    }

    #[test]
    fn aabb_query_filters_non_overlapping_entities_in_the_same_cell() {
        let mut grid = SpatialHashGrid::<8, 180>::new();
        grid.insert(0, bounds(1.0, 1.0, 5.0, 5.0));
        grid.insert(1, bounds(30.0, 30.0, 35.0, 35.0));
        let mut hits = Vec::new();
        grid.query_aabb(bounds(2.0, 2.0, 6.0, 6.0), |entity| hits.push(entity));
        assert_eq!(hits, vec![0]);
    }

    #[test]
    fn touching_aabb_boundaries_are_inclusive() {
        let mut grid = SpatialHashGrid::<8, 180>::new();
        grid.insert(0, bounds(0.0, 0.0, 48.0, 48.0));
        let mut hits = Vec::new();
        grid.query_aabb(bounds(48.0, 48.0, 50.0, 50.0), |entity| hits.push(entity));
        assert_eq!(hits, vec![0]);
        assert_eq!(
            grid.query_aabb(bounds(48.01, 48.0, 50.0, 50.0), |_| panic!("no overlap")),
            0
        );
    }

    #[test]
    fn negative_positions_clamp_to_edge_cells_without_losing_hits() {
        let mut grid = SpatialHashGrid::<8, 180>::new();
        grid.insert(0, bounds(-30.0, -30.0, -10.0, -10.0));
        assert_eq!(radius_hits(&mut grid, point(-20.0, -20.0), 0.0), vec![0]);
    }

    #[test]
    fn positions_beyond_arena_extents_remain_queryable() {
        let mut grid = SpatialHashGrid::<8, 180>::new();
        grid.insert(4, bounds(900.0, 1200.0, 920.0, 1220.0));
        assert_eq!(radius_hits(&mut grid, point(910.0, 1210.0), 0.0), vec![4]);
    }

    #[test]
    fn oversized_aabb_uses_overflow_and_remains_queryable() {
        let mut grid = SpatialHashGrid::<8, 180>::new();
        assert_eq!(
            grid.insert(1, bounds(0.0, 0.0, 240.0, 240.0)),
            InsertResult::Overflowed
        );
        assert_eq!(grid.overflow_count(), 1);
        assert_eq!(grid.node_count(), 0);
        assert_eq!(radius_hits(&mut grid, point(239.0, 239.0), 0.0), vec![1]);
    }

    #[test]
    fn overflow_entities_are_exactly_filtered_for_distant_queries() {
        let mut grid = SpatialHashGrid::<8, 180>::new();
        grid.insert(1, bounds(0.0, 0.0, 240.0, 240.0));
        assert!(radius_hits(&mut grid, point(400.0, 400.0), 5.0).is_empty());
    }

    #[test]
    fn bounded_overflow_list_keeps_all_oversized_entities_queryable() {
        let mut grid = SpatialHashGrid::<32, 180>::new();
        for entity in 0..32 {
            let offset = entity as f32;
            assert_eq!(
                grid.insert(
                    entity,
                    bounds(offset, offset, offset + 300.0, offset + 300.0)
                ),
                InsertResult::Overflowed
            );
        }
        assert_eq!(grid.overflow_count(), 32);
        assert_eq!(radius_hits(&mut grid, point(150.0, 150.0), 0.0).len(), 32);
    }

    #[test]
    fn node_pool_exhaustion_preserves_all_entries_without_partial_links() {
        let mut grid = SpatialHashGrid::<4>::new();
        assert_eq!(
            grid.insert(0, bounds(1.0, 1.0, 235.0, 140.0)),
            InsertResult::Inserted
        );
        assert_eq!(grid.node_count(), 15);
        assert_eq!(
            grid.insert(1, bounds(280.0, 380.0, 300.0, 400.0)),
            InsertResult::Overflowed
        );
        assert_eq!(grid.node_count(), 15);
        assert_eq!(
            grid.insert(2, bounds(400.0, 500.0, 410.0, 510.0)),
            InsertResult::Inserted
        );
        assert_eq!(
            grid.insert(3, bounds(390.0, 500.0, 410.0, 510.0)),
            InsertResult::Overflowed
        );
        assert_eq!(grid.node_count(), 16);
        assert_eq!(grid.overflow_count(), 2);
        assert_eq!(radius_hits(&mut grid, point(290.0, 390.0), 0.0), vec![1]);
        assert_eq!(radius_hits(&mut grid, point(405.0, 505.0), 0.0), vec![2, 3]);
    }

    #[test]
    fn duplicate_entity_insert_is_rejected_without_consuming_nodes() {
        let mut grid = SpatialHashGrid::<8, 180>::new();
        assert_eq!(
            grid.insert(2, bounds(0.0, 0.0, 10.0, 10.0)),
            InsertResult::Inserted
        );
        assert_eq!(
            grid.insert(2, bounds(48.0, 48.0, 60.0, 60.0)),
            InsertResult::AlreadyInserted
        );
        assert_eq!(grid.len(), 1);
        assert_eq!(grid.node_count(), 1);
        assert_eq!(radius_hits(&mut grid, point(5.0, 5.0), 0.0), vec![2]);
    }

    #[test]
    fn entity_ids_outside_static_capacity_are_rejected() {
        let mut grid = SpatialHashGrid::<2, 180>::new();
        assert_eq!(
            grid.insert(2, bounds(0.0, 0.0, 1.0, 1.0)),
            InsertResult::EntityOutOfRange
        );
        assert!(grid.is_empty());
    }

    #[test]
    fn non_finite_aabbs_are_rejected() {
        let mut grid = SpatialHashGrid::<8, 180>::new();
        assert_eq!(
            grid.insert(0, bounds(f32::NAN, 0.0, 1.0, 1.0)),
            InsertResult::InvalidBounds
        );
        assert_eq!(
            grid.insert(1, bounds(0.0, 0.0, f32::INFINITY, 1.0)),
            InsertResult::InvalidBounds
        );
        assert!(grid.is_empty());
    }

    #[test]
    fn clear_removes_old_entities_and_allows_id_reuse() {
        let mut grid = SpatialHashGrid::<8, 180>::new();
        grid.insert(0, bounds(0.0, 0.0, 10.0, 10.0));
        grid.insert(1, bounds(0.0, 0.0, 400.0, 400.0));
        assert_eq!(radius_hits(&mut grid, point(5.0, 5.0), 0.0), vec![0, 1]);
        grid.clear();
        assert_eq!(grid.len(), 0);
        assert_eq!(grid.overflow_count(), 0);
        assert!(radius_hits(&mut grid, point(5.0, 5.0), 0.0).is_empty());
        assert_eq!(
            grid.insert(0, bounds(20.0, 20.0, 30.0, 30.0)),
            InsertResult::Inserted
        );
        assert_eq!(radius_hits(&mut grid, point(25.0, 25.0), 0.0), vec![0]);
    }

    #[test]
    fn reset_starts_a_clean_rebuild_generation() {
        let mut grid = SpatialHashGrid::<8, 180>::new();
        grid.insert(1, bounds(0.0, 0.0, 10.0, 10.0));
        grid.reset();
        assert_eq!(
            grid.insert(1, bounds(80.0, 80.0, 90.0, 90.0)),
            InsertResult::Inserted
        );
        assert_eq!(
            radius_hits(&mut grid, point(5.0, 5.0), 0.0),
            Vec::<u32>::new()
        );
    }

    #[test]
    fn rebuild_replaces_old_contents_and_reports_results() {
        let mut grid = SpatialHashGrid::<8, 180>::new();
        grid.insert(0, bounds(0.0, 0.0, 10.0, 10.0));
        let report = grid.rebuild([
            (1, bounds(100.0, 100.0, 110.0, 110.0)),
            (2, bounds(0.0, 0.0, 300.0, 300.0)),
            (8, bounds(0.0, 0.0, 1.0, 1.0)),
        ]);
        assert_eq!(report.inserted, 2);
        assert_eq!(report.overflowed, 1);
        assert_eq!(report.rejected, 1);
        assert_eq!(radius_hits(&mut grid, point(5.0, 5.0), 0.0), vec![2]);
        assert_eq!(radius_hits(&mut grid, point(105.0, 105.0), 0.0), vec![1, 2]);
    }

    #[test]
    fn query_stamp_wrap_clears_old_visit_marks() {
        let mut grid = SpatialHashGrid::<8, 180>::new();
        grid.insert(0, bounds(0.0, 0.0, 10.0, 10.0));
        grid.current_stamp = u32::MAX;
        grid.visit_stamp[0] = 1;
        assert_eq!(radius_hits(&mut grid, point(5.0, 5.0), 0.0), vec![0]);
        assert_eq!(grid.current_stamp, 1);
        assert_eq!(radius_hits(&mut grid, point(5.0, 5.0), 0.0), vec![0]);
    }

    #[test]
    fn zero_radius_query_matches_a_point_contact() {
        let mut grid = SpatialHashGrid::<8, 180>::new();
        grid.insert(0, bounds(10.0, 10.0, 20.0, 20.0));
        assert_eq!(radius_hits(&mut grid, point(10.0, 15.0), 0.0), vec![0]);
        assert!(radius_hits(&mut grid, point(9.99, 15.0), 0.0).is_empty());
    }

    #[test]
    fn invalid_radius_queries_do_not_visit_entities() {
        let mut grid = SpatialHashGrid::<8, 180>::new();
        grid.insert(0, bounds(0.0, 0.0, 10.0, 10.0));
        assert!(radius_hits(&mut grid, point(5.0, 5.0), -1.0).is_empty());
        assert!(radius_hits(&mut grid, point(f32::NAN, 5.0), 10.0).is_empty());
    }

    #[test]
    fn circle_insertion_rounds_bounds_outward_at_subpixel_contacts() {
        let mut grid = SpatialHashGrid::<2>::new();
        for (entity, sign) in [(0, 1.0), (1, -1.0)] {
            let center = point(sign * 256.0, 20.0);
            let other = point(sign * (256.0 + 1.0 / 32768.0), 20.0);
            assert_eq!(
                grid.insert_circle(entity, center, 0.00001),
                InsertResult::Inserted
            );
            assert_eq!(radius_hits(&mut grid, other, 0.000022), vec![entity]);
        }
    }

    #[test]
    fn deterministic_mixed_aabbs_have_no_radius_query_false_negatives() {
        const ENTITY_COUNT: usize = 64;
        let mut grid = SpatialHashGrid::<ENTITY_COUNT, 180>::new();
        let mut boxes = Vec::new();
        for entity in 0..ENTITY_COUNT {
            let min_x = ((entity * 73) % 700) as f32 - 100.0;
            let min_y = ((entity * 97) % 1000) as f32 - 100.0;
            let half = if entity % 5 == 0 {
                280.0
            } else {
                (entity % 45) as f32
            };
            let area = bounds(min_x, min_y, min_x + half, min_y + half * 0.7);
            assert_ne!(
                grid.insert(entity as u32, area),
                InsertResult::InvalidBounds
            );
            boxes.push((entity as u32, area.normalized()));
        }

        for query in 0..80 {
            let center = point(
                ((query * 53) % 650) as f32 - 80.0,
                ((query * 89) % 900) as f32 - 60.0,
            );
            let radius = (query % 120) as f32;
            let mut expected = boxes
                .iter()
                .filter_map(|(entity, area)| {
                    let gap_x = (area.min.x - center.x).max(center.x - area.max.x).max(0.0);
                    let gap_y = (area.min.y - center.y).max(center.y - area.max.y).max(0.0);
                    (f64::from(gap_x).hypot(f64::from(gap_y)) <= f64::from(radius))
                        .then_some(*entity)
                })
                .collect::<Vec<_>>();
            expected.sort_unstable();
            assert_eq!(radius_hits(&mut grid, center, radius), expected);
        }
    }

    #[test]
    fn zero_cell_grid_uses_overflow_scan_instead_of_dropping_entities() {
        let mut grid = SpatialHashGrid::<4, 0>::new();
        assert_eq!(grid.dimensions(), (0, 0));
        assert_eq!(
            grid.insert(0, bounds(10.0, 10.0, 20.0, 20.0)),
            InsertResult::Overflowed
        );
        assert_eq!(radius_hits(&mut grid, point(15.0, 15.0), 0.0), vec![0]);
    }

    #[test]
    fn zero_entity_capacity_is_safe() {
        let mut grid = SpatialHashGrid::<0, 180>::new();
        assert_eq!(
            grid.insert(0, bounds(0.0, 0.0, 1.0, 1.0)),
            InsertResult::EntityOutOfRange
        );
        assert!(radius_hits(&mut grid, point(0.0, 0.0), 1.0).is_empty());
    }
}
