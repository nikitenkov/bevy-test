use super::super::support::bootstrap::{
    assert_scenario_world_fixture_contract, bootstrapped_scenario_app,
};
use super::super::support::layout_fixtures::sandbox;
use super::fixtures::assert_sandbox_bootstrap_access_invariants;
use crate::gameplay::economy::ResourceNodeKind;
use crate::gameplay::world::scenario_ids;
use crate::gameplay::world::{
    GridPosition, MapDimensions, NavigationBlocker, NavigationGrid, ResourceNode, TerrainCell,
    TerrainRegistry, WorldMap,
};
use crate::prelude::*;

#[test]
fn sandbox_authoring_invariants_hold() {
    let mut app = bootstrapped_scenario_app(scenario_ids::SANDBOX);
    assert_sandbox_bootstrap_access_invariants(app.world_mut());
}

#[test]
fn sandbox_bootstrap_key_world_fixtures_match_authored_contract() {
    let mut app = bootstrapped_scenario_app(scenario_ids::SANDBOX);
    let world = app.world_mut();
    let terrain_registry = TerrainRegistry::shared();

    assert_scenario_world_fixture_contract(world, scenario_ids::SANDBOX);

    let (dimensions, navigation) = world
        .query_filtered::<(&MapDimensions, &NavigationGrid), With<WorldMap>>()
        .single(world)
        .unwrap();
    assert_eq!(dimensions.cells, UVec2::new(42, 30));
    assert_eq!(dimensions.cell_size, 1);
    assert!(navigation.is_walkable(GridPosition::new(16, 14)));
    assert_eq!(
        navigation.get(GridPosition::new(0, 8)),
        Some(TerrainCell::Blocked(NavigationBlocker::Terrain(
            terrain_registry.boundary()
        )))
    );
    assert_eq!(
        navigation.get(GridPosition::new(34, 14)),
        Some(TerrainCell::Blocked(NavigationBlocker::Terrain(
            terrain_registry.ridge()
        )))
    );
    assert!(navigation.is_walkable(GridPosition::new(32, 17)));
    assert_eq!(
        navigation.get(GridPosition::new(40, 10)),
        Some(TerrainCell::Blocked(NavigationBlocker::Terrain(
            terrain_registry.boundary_bluff()
        )))
    );
}

#[test]
fn sandbox_keeps_ground_timber_alongside_live_woodcutting_sources() {
    let mut app = bootstrapped_scenario_app(scenario_ids::SANDBOX);
    let world = app.world_mut();
    let node_catalog = crate::gameplay::economy::test_support::test_node_catalog();
    let mut fallen_timber = 0;
    let mut live_timber_trees = 0;
    let mut woodcutting_sources = 0;

    for (_entity, kind) in world
        .query_filtered::<(Entity, &ResourceNodeKind), With<ResourceNode>>()
        .iter(world)
    {
        if *kind == node_kinds::FALLEN_TIMBER {
            fallen_timber += 1;
        }
        if *kind == node_kinds::TIMBER_TREE {
            live_timber_trees += 1;
            assert!(kind.definition(&node_catalog).occupies_cell());
        }
        if kind
            .definition(&node_catalog)
            .has_role(node_roles::WOODCUTTING_SOURCE)
        {
            woodcutting_sources += 1;
        }
    }

    assert_eq!(fallen_timber, 3);
    assert_eq!(live_timber_trees, 24);
    assert_eq!(woodcutting_sources, 24);
}

#[test]
fn sandbox_bootstrap_normalizes_outdoor_living_agents_onto_walkable_cells() {
    use crate::gameplay::ai::{InsideBuilding, PhysicalPosition};
    use crate::gameplay::testing::runtime::describe_entity;

    let mut app = bootstrapped_scenario_app(scenario_ids::SANDBOX);
    let world = app.world_mut();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap()
        .clone();
    let blocked_agents = world
        .query::<(
            Entity,
            &LifeState,
            Option<&PhysicalPosition>,
            Option<&GridPosition>,
            Option<&InsideBuilding>,
        )>()
        .iter(world)
        .filter_map(|(entity, life_state, physical, grid, inside_building)| {
            if *life_state != LifeState::Alive || inside_building.is_some() {
                return None;
            }

            let physical = physical.copied()?;
            let current_cell = navigation.world_to_cell(physical.0)?;
            if navigation.is_walkable(current_cell) {
                return None;
            }

            Some(format!(
                "entity={} current_cell={current_cell:?} grid={grid:?} blocker={:?}",
                describe_entity(world, entity),
                navigation.get(current_cell),
            ))
        })
        .collect::<Vec<_>>();

    assert!(
        blocked_agents.is_empty(),
        "sandbox bootstrap should not leave outdoor living agents on blocked cells:\n{}",
        blocked_agents.join("\n")
    );
}

#[test]
fn sandbox_expands_forest_stands_into_expected_timber_tree_nodes() {
    let mut app = bootstrapped_scenario_app(scenario_ids::SANDBOX);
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
    let mut expected_positions = sandbox::TIMBER_TREE_POSITIONS.to_vec();
    expected_positions.sort_unstable_by_key(|position| (position.0.y, position.0.x));

    assert_eq!(positions, expected_positions);
    assert_eq!(total_stock, sandbox::TIMBER_TREE_TOTAL_STOCK);
}
