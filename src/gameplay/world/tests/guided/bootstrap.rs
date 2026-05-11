use super::super::support::bootstrap::bootstrapped_scenario_app;
use super::super::support::layout_fixtures::guided_opening;
use super::fixtures::{ORIGINAL_GUIDED_AREA, assert_guided_bootstrap_access_invariants};
use crate::gameplay::settlement::PlayerControlledSettlement;
use crate::gameplay::world::scenario_ids;
use crate::gameplay::world::{
    GridPosition, MapDimensions, ResourceNode, ResourceNodeKind, WorldMap,
};
use crate::prelude::*;

#[test]
fn guided_opening_authoring_invariants_hold() {
    let mut app = bootstrapped_scenario_app(scenario_ids::GUIDED_OPENING);
    assert_guided_bootstrap_access_invariants(app.world_mut());
}

#[test]
fn guided_opening_map_area_is_at_least_ten_times_larger_than_the_original_default() {
    let mut app = bootstrapped_scenario_app(scenario_ids::GUIDED_OPENING);
    let dimensions = *app
        .world_mut()
        .query_filtered::<&MapDimensions, With<WorldMap>>()
        .single(app.world_mut())
        .unwrap();
    let expanded_area = dimensions.cells.x * dimensions.cells.y;

    assert!(expanded_area >= ORIGINAL_GUIDED_AREA * 10);
}

#[test]
fn guided_opening_populates_each_far_quadrant_of_the_expanded_map() {
    let mut app = bootstrapped_scenario_app(scenario_ids::GUIDED_OPENING);
    let world = app.world_mut();
    let camp_center = world
        .query_filtered::<&GridPosition, With<PlayerControlledSettlement>>()
        .single(world)
        .unwrap()
        .to_owned();
    let mut northwest = false;
    let mut northeast = false;
    let mut southwest = false;
    let mut southeast = false;

    let mut nodes = world.query::<(&ResourceNodeKind, &GridPosition)>();
    for (_kind, position) in nodes.iter(world) {
        if position.manhattan_distance(camp_center) < 30 {
            continue;
        }

        let delta = position.coords() - camp_center.coords();
        if delta.x < -15 && delta.y < -10 {
            northwest = true;
        } else if delta.x > 15 && delta.y < -10 {
            northeast = true;
        } else if delta.x < -15 && delta.y > 10 {
            southwest = true;
        } else if delta.x > 15 && delta.y > 10 {
            southeast = true;
        }
    }

    assert!(northwest, "expected far northwest resource content");
    assert!(northeast, "expected far northeast resource content");
    assert!(southwest, "expected far southwest resource content");
    assert!(southeast, "expected far southeast resource content");
}

#[test]
fn guided_opening_expands_forest_stands_into_expected_timber_tree_nodes() {
    let mut app = bootstrapped_scenario_app(scenario_ids::GUIDED_OPENING);
    let world = app.world_mut();
    let mut positions = world
        .query_filtered::<(Entity, &ResourceNodeKind, &GridPosition), With<ResourceNode>>()
        .iter(world)
        .filter_map(|(entity, kind, position)| {
            (*kind == node_kinds::TIMBER_TREE).then_some((entity, *position))
        })
        .collect::<Vec<_>>();
    positions.sort_unstable_by_key(|(_, position)| (position.0.y, position.0.x));

    let total_stock = positions
        .iter()
        .map(|(entity, _position)| {
            crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
                world,
                |resolver| {
                    resolver.harvest_source_state_for_resource(*entity, test_id("wood_logs"))
                },
            )
            .expect("timber tree should expose a wood-log harvest facet")
            .primary_facet()
            .stock()
            .remaining()
        })
        .sum::<u32>();
    let positions = positions
        .into_iter()
        .map(|(_entity, position)| position)
        .collect::<Vec<_>>();
    let mut expected_positions = guided_opening::TIMBER_TREE_POSITIONS.to_vec();
    expected_positions.sort_unstable_by_key(|position| (position.0.y, position.0.x));

    assert_eq!(positions, expected_positions);
    assert_eq!(total_stock, guided_opening::TIMBER_TREE_TOTAL_STOCK);
}
