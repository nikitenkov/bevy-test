use super::{GridPosition, GridRect, NavigationGrid};
use crate::gameplay::world::DynamicBlocker;
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldFootprint {
    pub center: Vec2,
    pub size: Vec2,
}

impl WorldFootprint {
    pub const fn new(center: Vec2, size: Vec2) -> Self {
        Self { center, size }
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss,
        clippy::suboptimal_flops
    )]
    pub fn from_grid_anchor(anchor: GridPosition, size_cells: UVec2, cell_size: u16) -> Self {
        let cell_size = f32::from(cell_size);
        let width = size_cells.x as f32 * cell_size;
        let height = size_cells.y as f32 * cell_size;
        let center = Vec2::new(
            anchor.0.x as f32 * cell_size + width / 2.0,
            anchor.0.y as f32 * cell_size + height / 2.0,
        );

        Self {
            center,
            size: Vec2::new(width, height),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RasterizedFootprint {
    cells: Vec<GridPosition>,
    pub bounds: GridRect,
    pub touches_out_of_bounds: bool,
}

impl RasterizedFootprint {
    pub fn iter(&self) -> impl Iterator<Item = GridPosition> + '_ {
        self.cells.iter().copied()
    }

    pub fn cells(&self) -> &[GridPosition] {
        &self.cells
    }
}

impl NavigationGrid {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss
    )]
    pub fn rasterize_footprint(&self, footprint: WorldFootprint) -> RasterizedFootprint {
        let cell_size = f32::from(self.cell_size());
        let half_size = footprint.size / 2.0;
        let min_world = footprint.center - half_size;
        let max_world = footprint.center + half_size;
        let min_x = (min_world.x / cell_size).floor() as i32;
        let min_y = (min_world.y / cell_size).floor() as i32;
        let max_x = (max_world.x / cell_size).ceil() as i32;
        let max_y = (max_world.y / cell_size).ceil() as i32;
        let bounds =
            GridRect::from_min_max_exclusive(IVec2::new(min_x, min_y), IVec2::new(max_x, max_y));

        let mut cells = Vec::new();
        let mut touches_out_of_bounds = false;

        for cell in bounds.iter_cells() {
            if self.get(cell).is_some() {
                cells.push(cell);
            } else {
                touches_out_of_bounds = true;
            }
        }

        RasterizedFootprint {
            cells,
            bounds,
            touches_out_of_bounds,
        }
    }

    pub fn apply_dynamic_footprint(
        &mut self,
        footprint: &RasterizedFootprint,
        blocker: DynamicBlocker,
    ) {
        self.apply_dynamic_cells(footprint.cells(), blocker);
    }

    pub fn clear_dynamic_footprint(
        &mut self,
        footprint: &RasterizedFootprint,
        blocker: DynamicBlocker,
    ) {
        self.clear_dynamic_cells(footprint.cells(), blocker);
    }

    pub fn can_place_footprint(&self, footprint: &RasterizedFootprint) -> bool {
        !footprint.touches_out_of_bounds
            && !footprint.cells().is_empty()
            && footprint.iter().all(|cell| self.is_walkable(cell))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::world::{DynamicBlocker, NavigationBlocker, TerrainCell, TerrainRegistry};

    fn expected_rasterized_cells(
        grid: &NavigationGrid,
        anchor: GridPosition,
        size: UVec2,
    ) -> Vec<GridPosition> {
        GridRect::from_min_max_exclusive(anchor.0, anchor.0 + size.as_ivec2())
            .iter_cells()
            .filter(|cell| grid.get(*cell).is_some())
            .collect()
    }

    fn touches_out_of_bounds(grid: &NavigationGrid, anchor: GridPosition, size: UVec2) -> bool {
        GridRect::from_min_max_exclusive(anchor.0, anchor.0 + size.as_ivec2())
            .iter_cells()
            .any(|cell| grid.get(cell).is_none())
    }

    #[test]
    fn shared_footprint_rasterizer_feeds_building_and_construction_blockers() {
        let mut grid = NavigationGrid::new(UVec2::new(8, 8), 1);

        let building = grid.rasterize_footprint(WorldFootprint::new(
            Vec2::new(2.0, 2.0),
            Vec2::new(2.0, 2.0),
        ));
        let construction = grid.rasterize_footprint(WorldFootprint::new(
            Vec2::new(5.5, 5.5),
            Vec2::new(1.0, 1.0),
        ));

        assert!(grid.can_place_footprint(&building));
        assert!(grid.can_place_footprint(&construction));

        grid.apply_dynamic_footprint(&building, DynamicBlocker::Building);
        grid.apply_dynamic_footprint(&construction, DynamicBlocker::ConstructionSite);

        for cell in building.iter() {
            assert_eq!(
                grid.get(cell),
                Some(TerrainCell::Blocked(NavigationBlocker::Building))
            );
        }

        for cell in construction.iter() {
            assert_eq!(
                grid.get(cell),
                Some(TerrainCell::Blocked(NavigationBlocker::ConstructionSite))
            );
        }

        grid.clear_dynamic_footprint(&building, DynamicBlocker::Building);
        grid.clear_dynamic_footprint(&construction, DynamicBlocker::ConstructionSite);

        for cell in building.iter().chain(construction.iter()) {
            assert_eq!(grid.get(cell), Some(TerrainCell::Walkable));
        }
    }

    #[test]
    fn footprint_placement_rejects_out_of_bounds_and_static_overlap() {
        let terrain_registry = TerrainRegistry::shared();
        let mut grid = NavigationGrid::new(UVec2::new(6, 6), 1);
        grid.set_terrain_rect(
            GridRect::new(3, 3, 2, 2),
            terrain_registry.water(),
            terrain_registry,
        );

        let out_of_bounds = grid.rasterize_footprint(WorldFootprint::new(
            Vec2::new(0.0, 0.0),
            Vec2::new(2.0, 2.0),
        ));
        let blocked_by_water = grid.rasterize_footprint(WorldFootprint::new(
            Vec2::new(4.0, 4.0),
            Vec2::new(2.0, 2.0),
        ));

        assert!(!grid.can_place_footprint(&out_of_bounds));
        assert!(!grid.can_place_footprint(&blocked_by_water));
    }

    #[test]
    fn deterministic_footprint_sweep_matches_bounds_walkability_and_rasterized_cells() {
        let terrain_registry = TerrainRegistry::shared();
        let mut grid = NavigationGrid::new(UVec2::new(6, 6), 1);
        grid.set_terrain_rect(
            GridRect::new(1, 1, 2, 1),
            terrain_registry.water(),
            terrain_registry,
        );
        grid.set_terrain_rect(
            GridRect::new(4, 3, 1, 2),
            terrain_registry.dense_forest(),
            terrain_registry,
        );

        for width in 1..=3 {
            for height in 1..=3 {
                let size = UVec2::new(width, height);
                for y in -1..=5 {
                    for x in -1..=5 {
                        let anchor = GridPosition::new(x, y);
                        let footprint = WorldFootprint::from_grid_anchor(anchor, size, 1);
                        let rasterized = grid.rasterize_footprint(footprint);
                        let expected_cells = expected_rasterized_cells(&grid, anchor, size);
                        let expected_touches = touches_out_of_bounds(&grid, anchor, size);
                        let expected_bounds = GridRect::new(x, y, width, height);
                        let expected_placeable = !expected_touches
                            && !expected_cells.is_empty()
                            && expected_cells.iter().all(|cell| grid.is_walkable(*cell));

                        assert_eq!(
                            rasterized.bounds, expected_bounds,
                            "unexpected bounds for anchor={anchor:?} size={size:?}"
                        );
                        assert_eq!(
                            rasterized.cells(),
                            expected_cells.as_slice(),
                            "unexpected rasterized cells for anchor={anchor:?} size={size:?}"
                        );
                        assert_eq!(
                            rasterized.touches_out_of_bounds, expected_touches,
                            "unexpected out-of-bounds flag for anchor={anchor:?} size={size:?}"
                        );
                        assert_eq!(
                            grid.can_place_footprint(&rasterized),
                            expected_placeable,
                            "unexpected placement result for anchor={anchor:?} size={size:?}"
                        );
                    }
                }
            }
        }
    }
}
