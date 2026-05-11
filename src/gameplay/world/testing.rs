pub mod harvest {

    use crate::gameplay::world::HarvestSourceResolver;
    use crate::prelude::*;

    pub fn with_harvest_source_resolver<T>(
        world: &mut World,
        read: impl for<'w, 's> FnOnce(HarvestSourceResolver<'w, 's>) -> T,
    ) -> T {
        let mut system_state = SystemState::<HarvestSourceResolver>::new(world);
        let resolver = system_state.get(world);
        read(resolver)
    }
}

pub mod exploration {
    use crate::gameplay::world::{
        GridPosition, GridRect, NavigationGrid, WorldExplorationState, WorldMap,
    };
    use crate::prelude::*;

    fn initialize_exploration_state_for_tests(world: &mut World) {
        world.init_resource::<WorldExplorationState>();
        let dimensions = {
            let mut maps = world.query_filtered::<&NavigationGrid, With<WorldMap>>();
            maps.single(world)
                .expect("exploration test helpers require exactly one world navigation grid")
                .dimensions()
        };
        world
            .resource_mut::<WorldExplorationState>()
            .initialize_map(dimensions);
    }

    pub fn reveal_entire_world_for_tests(world: &mut World) {
        initialize_exploration_state_for_tests(world);
        let dimensions = world.resource::<WorldExplorationState>().dimensions();
        reveal_rect_for_tests(world, GridRect::new(0, 0, dimensions.x, dimensions.y));
    }

    pub fn discover_rect_for_tests(world: &mut World, rect: GridRect) {
        discover_cells_for_tests(world, rect.iter_cells());
    }

    pub fn discover_cells_for_tests(
        world: &mut World,
        cells: impl IntoIterator<Item = GridPosition>,
    ) {
        initialize_exploration_state_for_tests(world);
        let cells = cells.into_iter().collect::<Vec<_>>();
        let state = &mut world.resource_mut::<WorldExplorationState>();
        state.rebuild_visible_from_reveals(cells.iter().copied().map(|cell| (cell, 0)));
        state.clear_visible_cells();
    }

    pub fn reveal_rect_for_tests(world: &mut World, rect: GridRect) {
        reveal_cells_for_tests(world, rect.iter_cells());
    }

    pub fn reveal_cells_for_tests(
        world: &mut World,
        cells: impl IntoIterator<Item = GridPosition>,
    ) {
        initialize_exploration_state_for_tests(world);
        world
            .resource_mut::<WorldExplorationState>()
            .rebuild_visible_from_reveals(cells.into_iter().map(|cell| (cell, 0)));
    }

    pub fn set_currently_visible_cells_for_tests(
        world: &mut World,
        cells: impl IntoIterator<Item = GridPosition>,
    ) {
        initialize_exploration_state_for_tests(world);
        world
            .resource_mut::<WorldExplorationState>()
            .rebuild_visible_from_cells(cells);
    }
}
