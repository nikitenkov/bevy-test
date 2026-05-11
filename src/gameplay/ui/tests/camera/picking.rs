use super::*;
use crate::gameplay::presentation::support::grid_to_vec2;
use crate::gameplay::testing::fixtures::NavigationGridBuilder;
use crate::gameplay::world::testing::exploration::{
    discover_cells_for_tests, set_currently_visible_cells_for_tests,
};

#[test]
fn ground_pick_selection_includes_starter_stash_cells() {
    let mut world = World::new();
    world.insert_resource(crate::gameplay::construction::test_construction_catalog());
    world.spawn((
        WorldMap,
        NavigationGridBuilder::new(UVec2::new(8, 8), 1).build(),
    ));
    let stash_position = GridPosition::new(3, 4);
    let stash = world.spawn((StarterStash, stash_position)).id();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(&world)
        .unwrap()
        .clone();

    let mut state = SystemState::<GroundPickProjectionQueries>::new(&mut world);
    let projection = state.get(&world);
    let selected =
        pick_entity_at_ground_position(&projection, &navigation, grid_to_vec2(stash_position));

    assert_eq!(selected, Some(stash));
}

#[test]
fn ground_pick_selection_includes_wildlife_positions() {
    let mut world = World::new();
    world.insert_resource(crate::gameplay::construction::test_construction_catalog());
    world.spawn((
        WorldMap,
        NavigationGridBuilder::new(UVec2::new(8, 8), 1).build(),
    ));
    let wildlife_position = GridPosition::new(4, 2);
    let wildlife_world_position = grid_to_vec2(wildlife_position);
    let wildlife = world
        .spawn((
            Wildlife,
            wildlife_position,
            PhysicalPosition(wildlife_world_position),
        ))
        .id();
    discover_cells_for_tests(&mut world, [wildlife_position]);
    set_currently_visible_cells_for_tests(&mut world, [wildlife_position]);
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(&world)
        .unwrap()
        .clone();

    let mut state = SystemState::<GroundPickProjectionQueries>::new(&mut world);
    let projection = state.get(&world);
    let selected =
        pick_entity_at_ground_position(&projection, &navigation, wildlife_world_position);

    assert_eq!(selected, Some(wildlife));
}

#[test]
fn ground_pick_selection_includes_resource_node_positions() {
    let mut world = World::new();
    world.insert_resource(crate::gameplay::construction::test_construction_catalog());
    world.spawn((
        WorldMap,
        NavigationGridBuilder::new(UVec2::new(8, 8), 1).build(),
    ));
    let node_position = GridPosition::new(5, 1);
    let node = world.spawn((ResourceNode, node_position)).id();
    discover_cells_for_tests(&mut world, [node_position]);
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(&world)
        .unwrap()
        .clone();

    let mut state = SystemState::<GroundPickProjectionQueries>::new(&mut world);
    let projection = state.get(&world);
    let selected =
        pick_entity_at_ground_position(&projection, &navigation, grid_to_vec2(node_position));

    assert_eq!(selected, Some(node));
}
