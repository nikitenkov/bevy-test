use std::cell::RefCell;

use std::hash::BuildHasher;

use super::footprint::RasterizedFootprint;
#[cfg(test)]
use super::footprint::WorldFootprint;
use super::pathfinding::NavigationPath;
use super::{GridPosition, GridRect, NavigationGrid};
use crate::prelude::*;

thread_local! {
    static INTERACTION_FRINGE_POOL: RefCell<Vec<Vec<GridPosition>>> = const { RefCell::new(Vec::new()) };
}

const MAX_POOLED_INTERACTION_FRINGES: usize = 16;

#[derive(Debug, Default)]
pub struct InteractionFringe {
    cells: PooledInteractionCells,
}

#[derive(Debug)]
struct PooledInteractionCells {
    cells: Option<Vec<GridPosition>>,
}

impl PooledInteractionCells {
    fn with_capacity(min_capacity: usize) -> Self {
        let cells = INTERACTION_FRINGE_POOL.with(|pool| {
            let mut pool = pool.borrow_mut();
            let mut cells = pool.pop().unwrap_or_default();
            cells.clear();
            if cells.capacity() < min_capacity {
                cells.reserve(min_capacity - cells.capacity());
            }
            cells
        });
        Self { cells: Some(cells) }
    }

    fn as_slice(&self) -> &[GridPosition] {
        self.cells.as_deref().unwrap_or_default()
    }

    fn as_mut_vec(&mut self) -> &mut Vec<GridPosition> {
        self.cells
            .as_mut()
            .expect("pooled interaction cells missing backing storage")
    }

    fn into_vec(mut self) -> Vec<GridPosition> {
        self.cells.take().unwrap_or_default()
    }
}

impl Default for PooledInteractionCells {
    fn default() -> Self {
        Self {
            cells: Some(Vec::new()),
        }
    }
}

impl Drop for PooledInteractionCells {
    fn drop(&mut self) {
        let Some(mut cells) = self.cells.take() else {
            return;
        };
        cells.clear();
        INTERACTION_FRINGE_POOL.with(|pool| {
            let mut pool = pool.borrow_mut();
            if pool.len() < MAX_POOLED_INTERACTION_FRINGES {
                pool.push(cells);
            }
        });
    }
}

impl Clone for InteractionFringe {
    fn clone(&self) -> Self {
        let mut cells = PooledInteractionCells::with_capacity(self.cells().len());
        cells.as_mut_vec().extend_from_slice(self.cells());
        Self { cells }
    }
}

impl PartialEq for InteractionFringe {
    fn eq(&self, other: &Self) -> bool {
        self.cells() == other.cells()
    }
}

impl Eq for InteractionFringe {}

impl InteractionFringe {
    pub fn iter(&self) -> impl Iterator<Item = GridPosition> + '_ {
        self.cells().iter().copied()
    }

    pub fn cells(&self) -> &[GridPosition] {
        self.cells.as_slice()
    }

    pub fn contains(&self, cell: GridPosition) -> bool {
        self.cells().contains(&cell)
    }

    pub fn is_empty(&self) -> bool {
        self.cells().is_empty()
    }

    pub fn into_cells(self) -> Vec<GridPosition> {
        self.cells.into_vec()
    }

    pub fn all_occupied<S: BuildHasher>(&self, occupied_cells: &HashSet<GridPosition, S>) -> bool {
        !self.is_empty()
            && self
                .cells()
                .iter()
                .all(|cell| occupied_cells.contains(cell))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedInteractionPath {
    pub approach_cell: GridPosition,
    pub path: NavigationPath,
}

impl NavigationGrid {
    pub fn interaction_fringe(&self, footprint: GridRect) -> InteractionFringe {
        self.interaction_fringe_from_rect(footprint, false)
    }

    pub fn interaction_fringe_for_rasterized(
        &self,
        footprint: &RasterizedFootprint,
    ) -> InteractionFringe {
        self.interaction_fringe_from_rect(footprint.bounds, footprint.touches_out_of_bounds)
    }

    pub fn interaction_cells(&self, footprint: GridRect) -> Vec<GridPosition> {
        self.interaction_fringe(footprint).into_cells()
    }

    pub fn interaction_cells_for_rasterized(
        &self,
        footprint: &RasterizedFootprint,
    ) -> Vec<GridPosition> {
        self.interaction_fringe_for_rasterized(footprint)
            .into_cells()
    }

    pub fn resolve_interaction_path(
        &self,
        start: GridPosition,
        footprint: GridRect,
    ) -> Option<ResolvedInteractionPath> {
        let interaction = self.interaction_fringe(footprint);
        // Perf metrics are wired into the AI navigation workload path; these interaction helpers are
        // used by tests and geometry validation rather than runtime perf-probe workloads.
        let path = self.find_path_to_any(start, interaction.cells())?;
        let approach_cell = path.destination()?;

        Some(ResolvedInteractionPath {
            approach_cell,
            path,
        })
    }

    fn interaction_fringe_from_rect(
        &self,
        footprint: GridRect,
        touches_out_of_bounds: bool,
    ) -> InteractionFringe {
        if touches_out_of_bounds
            || footprint.size.x == 0
            || footprint.size.y == 0
            || footprint.iter_cells().any(|cell| self.get(cell).is_none())
        {
            return InteractionFringe::default();
        }

        let min = footprint.min - IVec2::ONE;
        let max = footprint.max_exclusive() + IVec2::ONE;
        let expanded = GridRect::from_min_max_exclusive(min, max);
        let expanded_area = usize::try_from(expanded.size.x)
            .unwrap_or_default()
            .saturating_mul(usize::try_from(expanded.size.y).unwrap_or_default());
        let footprint_area = usize::try_from(footprint.size.x)
            .unwrap_or_default()
            .saturating_mul(usize::try_from(footprint.size.y).unwrap_or_default());
        let mut interaction_cells =
            PooledInteractionCells::with_capacity(expanded_area.saturating_sub(footprint_area));
        let cells = interaction_cells.as_mut_vec();

        for cell in expanded.iter_cells() {
            if footprint.contains(cell) || !self.is_walkable(cell) {
                continue;
            }

            cells.push(cell);
        }

        cells.sort_by_key(|cell| {
            (
                footprint_distance_to_cell(footprint, *cell),
                cell.0.x.abs_diff(footprint.min.x),
                cell.0.y.abs_diff(footprint.min.y),
                cell.0.y,
                cell.0.x,
            )
        });

        InteractionFringe {
            cells: interaction_cells,
        }
    }
}

fn footprint_distance_to_cell(footprint: GridRect, cell: GridPosition) -> u32 {
    let max = footprint.max_exclusive() - IVec2::ONE;
    let dx = axis_distance_to_range(cell.0.x, footprint.min.x, max.x);
    let dy = axis_distance_to_range(cell.0.y, footprint.min.y, max.y);

    dx.max(dy)
}

const fn axis_distance_to_range(value: i32, min: i32, max: i32) -> u32 {
    if value < min {
        value.abs_diff(min)
    } else if value > max {
        value.abs_diff(max)
    } else {
        0
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::gameplay::world::{DynamicBlocker, TerrainRegistry};

    fn reachable_cells(grid: &NavigationGrid, start: GridPosition) -> HashSet<GridPosition> {
        if !grid.is_walkable(start) {
            return HashSet::new();
        }

        let mut visited = HashSet::from([start]);
        let mut frontier = vec![start];

        while let Some(cell) = frontier.pop() {
            for (neighbor, _cost) in grid.walkable_neighbors(cell) {
                if visited.insert(neighbor) {
                    frontier.push(neighbor);
                }
            }
        }

        visited
    }

    #[test]
    fn interaction_paths_resolve_to_walkable_nearby_cells() {
        let mut grid = NavigationGrid::new(UVec2::new(6, 6), 1);
        let footprint = GridRect::new(2, 2, 2, 2);
        let blocked_cells = footprint.iter_cells().collect::<Vec<_>>();
        grid.apply_dynamic_cells(&blocked_cells, DynamicBlocker::Building);

        let interaction = grid.interaction_fringe(footprint);

        assert!(interaction.contains(GridPosition::new(1, 3)));
        assert!(!interaction.contains(GridPosition::new(2, 2)));
        assert!(interaction.iter().all(|cell| grid.is_walkable(cell)));

        let resolved = grid
            .resolve_interaction_path(GridPosition::new(0, 3), footprint)
            .unwrap();

        assert_eq!(resolved.approach_cell, GridPosition::new(1, 3));
        assert_eq!(
            resolved.path.cells(),
            &[GridPosition::new(0, 3), GridPosition::new(1, 3)]
        );
    }

    #[test]
    fn interaction_cells_reject_targets_that_extend_out_of_bounds() {
        let grid = NavigationGrid::new(UVec2::new(4, 4), 1);

        assert!(
            grid.interaction_fringe(GridRect::new(3, 3, 2, 1))
                .is_empty()
        );
        assert_eq!(
            grid.resolve_interaction_path(GridPosition::new(1, 1), GridRect::new(3, 3, 2, 1)),
            None
        );
    }

    #[test]
    fn interaction_fringe_reports_when_all_cells_are_occupied() {
        let mut grid = NavigationGrid::new(UVec2::new(5, 5), 1);
        let footprint = GridRect::new(2, 2, 1, 1);
        let footprint_cells = footprint.iter_cells().collect::<Vec<_>>();
        grid.apply_dynamic_cells(&footprint_cells, DynamicBlocker::Building);
        let interaction = grid.interaction_fringe(footprint);
        let occupied = interaction.iter().collect::<HashSet<_>>();

        assert!(interaction.all_occupied(&occupied));

        let mut partially_occupied = occupied;
        partially_occupied.remove(&GridPosition::new(1, 2));
        assert!(!interaction.all_occupied(&partially_occupied));
    }

    #[test]
    fn repeated_interaction_fringe_calls_reuse_the_pooled_buffer() {
        let mut grid = NavigationGrid::new(UVec2::new(6, 6), 1);
        let footprint = GridRect::new(2, 2, 2, 2);
        let blocked_cells = footprint.iter_cells().collect::<Vec<_>>();
        grid.apply_dynamic_cells(&blocked_cells, DynamicBlocker::Building);

        let (first_cells, first_ptr) = {
            let interaction = grid.interaction_fringe(footprint);
            (
                interaction.cells().to_vec(),
                interaction.cells.as_slice().as_ptr(),
            )
        };

        let second = grid.interaction_fringe(footprint);

        assert_eq!(second.cells(), first_cells.as_slice());
        assert_eq!(second.cells.as_slice().as_ptr(), first_ptr);
    }

    #[test]
    fn deterministic_interaction_path_sweep_tracks_reachable_approach_cells() {
        let terrain_registry = TerrainRegistry::shared();
        let mut template = NavigationGrid::new(UVec2::new(7, 7), 1);
        template.set_terrain_rect(
            GridRect::new(0, 2, 2, 1),
            terrain_registry.water(),
            terrain_registry,
        );
        template.set_terrain_rect(
            GridRect::new(4, 0, 1, 3),
            terrain_registry.dense_forest(),
            terrain_registry,
        );
        template.set_terrain_rect(
            GridRect::new(5, 5, 2, 1),
            terrain_registry.stone_outcrop(),
            terrain_registry,
        );

        for width in 1..=2 {
            for height in 1..=2 {
                let size = UVec2::new(width, height);
                for y in 1..=4 {
                    for x in 1..=4 {
                        let anchor = GridPosition::new(x, y);
                        let footprint = template
                            .rasterize_footprint(WorldFootprint::from_grid_anchor(anchor, size, 1));
                        if !template.can_place_footprint(&footprint) {
                            continue;
                        }

                        let mut grid = template.clone();
                        grid.apply_dynamic_footprint(&footprint, DynamicBlocker::Building);
                        let interaction = grid.interaction_fringe(footprint.bounds);

                        assert!(
                            interaction.iter().all(|cell| grid.is_walkable(cell)),
                            "interaction cells must stay walkable for anchor={anchor:?} size={size:?}"
                        );
                        assert!(
                            interaction.iter().all(|cell| {
                                footprint_distance_to_cell(footprint.bounds, cell) == 1
                            }),
                            "interaction cells must hug the occupied footprint for anchor={anchor:?} size={size:?}"
                        );

                        for start_y in 0..7 {
                            for start_x in 0..7 {
                                let start = GridPosition::new(start_x, start_y);
                                if !grid.is_walkable(start) {
                                    continue;
                                }

                                let reachable = reachable_cells(&grid, start);
                                let expected_reachable = interaction
                                    .iter()
                                    .filter(|cell| reachable.contains(cell))
                                    .collect::<Vec<_>>();
                                let resolved =
                                    grid.resolve_interaction_path(start, footprint.bounds);

                                assert_eq!(
                                    resolved.is_some(),
                                    !expected_reachable.is_empty(),
                                    "reachability mismatch for start={start:?} anchor={anchor:?} size={size:?}"
                                );

                                if let Some(resolved) = resolved {
                                    assert!(
                                        expected_reachable.contains(&resolved.approach_cell),
                                        "resolved approach cell {:?} was not reachable from {:?} for anchor={anchor:?} size={size:?}",
                                        resolved.approach_cell,
                                        start,
                                    );
                                    assert_eq!(
                                        resolved.path.destination(),
                                        Some(resolved.approach_cell),
                                        "path destination must match the resolved approach cell for start={start:?} anchor={anchor:?} size={size:?}"
                                    );
                                    assert!(
                                        resolved
                                            .path
                                            .cells()
                                            .iter()
                                            .all(|cell| reachable.contains(cell)),
                                        "resolved path must stay on reachable walkable cells for start={start:?} anchor={anchor:?} size={size:?}"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
