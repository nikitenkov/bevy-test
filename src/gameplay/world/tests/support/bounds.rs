use super::snapshots::{
    authored_regions, authored_scenario_context, building_placements, construction_site_placements,
    positioned_entities, resource_nodes, wildlife_water_access,
};
use crate::gameplay::construction::building_footprint;
use crate::gameplay::construction::prelude::BuildingContentId;
use crate::gameplay::world::{
    GridPosition, GridRect, NavigationGrid, ResourceNodeBlockerOptions,
    ResourceNodeHarvestAccessState, resource_node_blocker,
};
use crate::prelude::*;

pub fn assert_bootstrapped_world_authored_invariants(world: &mut World) {
    let context = authored_scenario_context(world);

    assert_positioned_entities_stay_in_bounds(world, context.bounds);
    assert_authored_regions_stay_in_bounds(world, context.bounds);
    assert_buildings_keep_valid_footprints(world, context.cell_size, &context.navigation);
    assert_construction_sites_keep_valid_footprints(world, context.cell_size, &context.navigation);
    assert_resource_nodes_keep_authored_access(world, &context.navigation);
    assert_wildlife_keep_authored_water_access(world, context.bounds, &context.navigation);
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

fn assert_positioned_entities_stay_in_bounds(world: &mut World, bounds: GridRect) {
    for positioned_entity in positioned_entities(world) {
        assert!(
            bounds.contains(positioned_entity.position),
            "{} at {:?} should stay within authored map bounds {:?}",
            positioned_entity.label,
            positioned_entity.position,
            bounds
        );
    }
}

fn assert_authored_regions_stay_in_bounds(world: &mut World, bounds: GridRect) {
    for region in authored_regions(world) {
        assert_grid_rect_in_bounds(bounds, region.rect, &region.label);
    }
}

fn assert_buildings_keep_valid_footprints(
    world: &mut World,
    cell_size: u16,
    navigation: &NavigationGrid,
) {
    let construction_catalog = world
        .resource::<crate::gameplay::construction::prelude::ConstructionCatalog>()
        .clone();
    for placement in building_placements(world) {
        assert_structure_footprint(
            &construction_catalog,
            &placement.label,
            placement.building_key,
            placement.position,
            cell_size,
            navigation,
            "building",
        );
    }
}

fn assert_construction_sites_keep_valid_footprints(
    world: &mut World,
    cell_size: u16,
    navigation: &NavigationGrid,
) {
    let construction_catalog = world
        .resource::<crate::gameplay::construction::prelude::ConstructionCatalog>()
        .clone();
    for placement in construction_site_placements(world) {
        assert_structure_footprint(
            &construction_catalog,
            &placement.label,
            placement.building_key,
            placement.position,
            cell_size,
            navigation,
            "construction site",
        );
    }
}

fn assert_structure_footprint(
    construction_catalog: &crate::gameplay::construction::prelude::ConstructionCatalog,
    label: &str,
    building_key: BuildingContentId,
    position: GridPosition,
    cell_size: u16,
    navigation: &NavigationGrid,
    _structure_kind: &str,
) {
    let footprint = building_footprint(construction_catalog, &building_key, position, cell_size);
    let rasterized = navigation.rasterize_footprint(footprint);
    assert!(
        !rasterized.touches_out_of_bounds,
        "{label} at {position:?} should stay fully within authored map bounds"
    );
    assert!(
        !navigation.interaction_cells(rasterized.bounds).is_empty(),
        "{label} at {position:?} should keep at least one reachable interaction fringe"
    );
}

fn assert_resource_nodes_keep_authored_access(world: &mut World, navigation: &NavigationGrid) {
    for node in resource_nodes(world) {
        let label = node.label;
        let position = node.position;
        for facet in node.facets {
            assert!(
                resource_node_blocker(
                    navigation,
                    ResourceNodeHarvestAccessState::new(
                        position,
                        facet.stock,
                        facet.access,
                        facet.renewal,
                        facet.seasonal_state,
                    ),
                    ResourceNodeBlockerOptions::new(),
                )
                .is_none(),
                "{} facet {:?} at {:?} should keep authored interaction access",
                label,
                facet.stock.resource(),
                position
            );
        }
    }
}

fn assert_wildlife_keep_authored_water_access(
    world: &mut World,
    bounds: GridRect,
    navigation: &NavigationGrid,
) {
    for wildlife in wildlife_water_access(world) {
        assert_grid_rect_in_bounds(
            bounds,
            wildlife.habitat.0,
            &format!("{} habitat", wildlife.label),
        );
        assert_grid_rect_in_bounds(
            bounds,
            wildlife.water_access.0,
            &format!("{} water access", wildlife.label),
        );
        assert!(
            wildlife.habitat.0.contains(wildlife.position),
            "{} at {:?} should stay within its authored habitat {:?}",
            wildlife.label,
            wildlife.position,
            wildlife.habitat.0
        );
        assert!(
            navigation
                .resolve_interaction_path(wildlife.position, wildlife.water_access.0)
                .is_some(),
            "{} at {:?} should keep a reachable authored water access {:?}",
            wildlife.label,
            wildlife.position,
            wildlife.water_access.0
        );
    }
}
