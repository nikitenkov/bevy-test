use crate::gameplay::world::{DynamicBlocker, GridPosition, NavigationGrid, TerrainKind, WorldMap};
use crate::prelude::*;

pub struct NavigationGridBuilder {
    grid: NavigationGrid,
}

impl NavigationGridBuilder {
    pub fn new(dimensions: UVec2, cell_size: u16) -> Self {
        Self {
            grid: NavigationGrid::new(dimensions, cell_size),
        }
    }

    pub fn terrain_rect(
        mut self,
        area: crate::gameplay::world::GridRect,
        terrain: TerrainKind,
    ) -> Self {
        self.grid.set_terrain_rect(
            area,
            terrain,
            crate::gameplay::world::TerrainRegistry::shared(),
        );
        self
    }

    pub fn building_cells(mut self, cells: &[GridPosition]) -> Self {
        self.grid
            .apply_dynamic_cells(cells, DynamicBlocker::Building);
        self
    }

    pub fn construction_cells(mut self, cells: &[GridPosition]) -> Self {
        self.grid
            .apply_dynamic_cells(cells, DynamicBlocker::ConstructionSite);
        self
    }

    pub fn build(self) -> NavigationGrid {
        self.grid
    }
}

/// Convert a grid cell from the shared handcrafted navigation map into a world-space center.
pub fn navigation_cell_world_position(world: &mut World, position: GridPosition) -> Vec2 {
    world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .expect("a single handcrafted navigation grid")
        .cell_center(position)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::testing::harness::ScheduledAppBuilder;

    #[test]
    fn scheduled_app_builder_can_attach_navigation() {
        let mut app = ScheduledAppBuilder::new()
            .with_navigation(NavigationGrid::new(UVec2::new(4, 3), 1))
            .build();

        let cell_center = navigation_cell_world_position(app.world_mut(), GridPosition::new(2, 1));

        assert_eq!(cell_center, Vec2::new(2.5, 1.5));
    }
}
