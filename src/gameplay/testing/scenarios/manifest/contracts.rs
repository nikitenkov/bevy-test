use crate::gameplay::catalog::vanilla_ids::node_kinds;
use crate::prelude::*;

use super::snapshots::{
    ScenarioWildlifeSnapshot, authored_scenario_manifest,
    authored_scenario_manifest_for_world_state, scenario_manifest_snapshot,
    scenario_storage_anchor_snapshots,
};
use crate::gameplay::settlement::Building;
use crate::gameplay::world::bootstrap::contracts::{
    authored_scenario_contract, authored_structure_counts,
};
use crate::gameplay::world::{GridRect, Wildlife};

pub fn assert_scenario_storage_manifest_matches_authored(world: &mut World, scenario_id: &str) {
    assert_eq!(
        scenario_storage_anchor_snapshots(world),
        authored_scenario_manifest(scenario_id).storage_anchors
    );
}

pub fn assert_scenario_manifest_matches_authored(world: &mut World, scenario_id: &str) {
    assert_eq!(
        scenario_manifest_snapshot(world),
        authored_scenario_manifest_for_world_state(world, scenario_id)
    );
}

pub fn assert_scenario_manifest_stays_within_authored_bounds(world: &mut World, scenario_id: &str) {
    let node_catalog = world
        .resource::<crate::gameplay::economy::NodeCatalog>()
        .clone();
    let bounds = scenario_bounds(scenario_id);
    let manifest = scenario_manifest_snapshot(world);

    for settlement in manifest.settlements {
        assert!(
            bounds.contains(settlement.position),
            "settlement {:?} at {:?} should stay within authored bounds {:?}",
            settlement.id,
            settlement.position,
            bounds
        );
    }

    for anchor in manifest.storage_anchors {
        assert!(
            bounds.contains(anchor.position),
            "storage anchor at {:?} should stay within authored bounds {:?}",
            anchor.position,
            bounds
        );
    }

    for node in manifest.resource_nodes {
        assert!(
            bounds.contains(node.position),
            "resource node {} at {:?} should stay within authored bounds {:?}",
            node.kind.label(&node_catalog),
            node.position,
            bounds
        );
    }

    assert_wildlife_snapshots_stay_within_bounds(bounds, manifest.wildlife);
}

pub fn assert_scenario_bootstrap_manifest_contract(world: &mut World, scenario_id: &str) {
    assert_scenario_manifest_matches_authored(world, scenario_id);
    assert_scenario_manifest_stays_within_authored_bounds(world, scenario_id);
}

pub fn assert_scenario_world_fixture_contract(world: &mut World, scenario_id: &str) {
    let authored = authored_scenario_contract(scenario_id);
    let dimensions = *world
        .query_filtered::<
            &crate::gameplay::world::MapDimensions,
            With<crate::gameplay::world::WorldMap>,
        >()
        .single(world)
        .expect("scenario should expose map dimensions");
    let clearing = *world
        .query_filtered::<&GridRect, With<crate::gameplay::world::StarterClearing>>()
        .single(world)
        .expect("scenario should expose the starter clearing");
    assert_eq!(dimensions, authored.world.dimensions);
    assert_eq!(clearing, authored.world.starter_clearing_area);

    assert_eq!(
        authored_structure_counts(
            world
                .query::<&Building>()
                .iter(world)
                .map(|building| building.content_id().clone())
        ),
        authored.world.building_counts
    );
    assert_eq!(
        authored_structure_counts(
            world.query_filtered::<
                &crate::gameplay::construction::prelude::ConstructionTarget,
                With<crate::gameplay::settlement::ConstructionSite>,
            >()
            .iter(world)
            .map(|target| target.0.clone())
        ),
        authored.world.site_counts
    );
    assert_eq!(
        world
            .query_filtered::<Entity, With<crate::gameplay::world::SpawnRegion>>()
            .iter(world)
            .count(),
        authored.world.spawn_region_count
    );
    assert_eq!(
        world
            .query_filtered::<Entity, With<crate::gameplay::world::ResourceNode>>()
            .iter(world)
            .count(),
        authored.world.resource_node_count
    );
    assert_eq!(
        world
            .query_filtered::<Entity, With<Wildlife>>()
            .iter(world)
            .count(),
        authored.world.wildlife_count
    );
}

fn scenario_bounds(scenario_id: &str) -> GridRect {
    let dimensions = authored_scenario_contract(scenario_id).world.dimensions;
    GridRect::new(0, 0, dimensions.cells.x, dimensions.cells.y)
}

fn assert_grid_rect_in_bounds(bounds: GridRect, rect: GridRect, label: &str) {
    let max = rect.max_exclusive();
    let bounds_max = bounds.max_exclusive();
    assert!(
        rect.min.x >= bounds.min.x
            && rect.min.y >= bounds.min.y
            && max.x <= bounds_max.x
            && max.y <= bounds_max.y,
        "{label} rect {rect:?} should stay within authored map bounds {bounds:?}"
    );
}

fn assert_wildlife_snapshots_stay_within_bounds(
    bounds: GridRect,
    wildlife_snapshots: Vec<ScenarioWildlifeSnapshot>,
) {
    for wildlife in wildlife_snapshots {
        assert!(
            bounds.contains(wildlife.position),
            "wildlife at {:?} should stay within authored bounds {:?}",
            wildlife.position,
            bounds
        );
        assert_grid_rect_in_bounds(
            bounds,
            wildlife.habitat,
            &format!("wildlife at {:?} habitat", wildlife.position),
        );
        assert_grid_rect_in_bounds(
            bounds,
            wildlife.water_access,
            &format!("wildlife at {:?} water access", wildlife.position),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::world::scenario_ids;

    #[test]
    fn guided_manifest_pins_the_apple_tree_as_a_multi_facet_authored_node() {
        let catalog = crate::gameplay::economy::test_resource_catalog();
        let manifest = authored_scenario_contract(scenario_ids::GUIDED_OPENING).manifest;
        let apple_tree = manifest
            .resource_nodes
            .into_iter()
            .find(|node| node.kind == node_kinds::APPLE_TREE)
            .expect("guided opening should declare one authored apple tree");

        assert_eq!(apple_tree.facets.len(), 2);
        assert_eq!(catalog.key(apple_tree.facets[0].resource), "apples");
        assert_eq!(apple_tree.facets[0].amount, 6);
        assert_eq!(catalog.key(apple_tree.facets[1].resource), "sticks");
        assert_eq!(apple_tree.facets[1].amount, 4);
    }

    #[test]
    fn sandbox_manifest_pins_the_far_apple_tree_as_a_multi_facet_authored_node() {
        let catalog = crate::gameplay::economy::test_resource_catalog();
        let manifest = authored_scenario_contract(scenario_ids::SANDBOX).manifest;
        let apple_tree = manifest
            .resource_nodes
            .into_iter()
            .find(|node| node.kind == node_kinds::APPLE_TREE)
            .expect("sandbox should declare one authored apple tree");

        assert_eq!(
            apple_tree.position,
            crate::gameplay::world::GridPosition::new(30, 16)
        );
        assert_eq!(apple_tree.facets.len(), 2);
        assert_eq!(catalog.key(apple_tree.facets[0].resource), "apples");
        assert_eq!(apple_tree.facets[0].amount, 6);
        assert_eq!(catalog.key(apple_tree.facets[1].resource), "sticks");
        assert_eq!(apple_tree.facets[1].amount, 4);
    }
}
