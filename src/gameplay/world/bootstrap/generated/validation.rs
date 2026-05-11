use super::super::layout::{GeneratedMacroLayout, GeneratedResourceBandKind, rect_center_cell};
use super::super::loaded::{
    LoadedScenarioManifest, LoadedScenarioResourceNode, LoadedScenarioSettlement,
};
use super::super::presets::ProceduralStartPreset;
use super::super::provenance::ProceduralGenerationStage;
use super::super::spec::ScenarioSettlementControlKind;
use super::super::start_policies::ProceduralStartPolicy;
use crate::gameplay::construction::prelude::{BuildingContentId, ConstructionCatalog};
use crate::gameplay::economy::{NodeCatalog, ResourceId, ResourceNodeKind};
use crate::gameplay::world::{
    DynamicBlocker, GridPosition, GridRect, NavigationGrid, ResourceNodeBlockerOptions,
    ResourceNodeHarvestAccessState, SettlementSpawnSlot, TerrainRegistry, resource_node_blocker,
    resource_node_interaction_cells,
};
use crate::prelude::*;

#[derive(Clone, Copy)]
pub struct ValidationStageInput<'a> {
    pub preset: &'a ProceduralStartPreset,
    pub start_policy: &'a ProceduralStartPolicy,
    pub manifest: &'a LoadedScenarioManifest,
    pub macro_layout: &'a GeneratedMacroLayout,
    pub construction_catalog: &'a ConstructionCatalog,
    pub node_catalog: &'a NodeCatalog,
    pub terrain_registry: &'a TerrainRegistry,
}

pub fn validate_generated_preset_manifest(input: ValidationStageInput<'_>) -> Result<(), Box<str>> {
    let player_spawn_region = input
        .manifest
        .spawn_regions
        .iter()
        .find(|region| region.slot == Some(SettlementSpawnSlot(0)))
        .ok_or_else(|| Box::<str>::from("generated world is missing the player spawn region"))?;
    if !input
        .manifest
        .starter_clearing_area
        .contains_rect(player_spawn_region.area)
    {
        return Err(format!(
            "starter clearing {:?} does not fully contain player spawn region {:?}",
            input.manifest.starter_clearing_area, player_spawn_region.area
        )
        .into_boxed_str());
    }
    for plateau in input.macro_layout.buildable_plateaus.iter() {
        if !input
            .manifest
            .starter_clearing_area
            .contains_rect(plateau.area)
        {
            return Err(format!(
                "buildable plateau {:?} for starter clearing variant `{}` falls outside starter clearing {:?}",
                plateau.area,
                input.macro_layout.starter_clearing_variant_id,
                input.manifest.starter_clearing_area
            )
            .into_boxed_str());
        }
    }
    validate_buildable_plateau_coverage(
        input.macro_layout,
        player_spawn_region.area,
        "player spawn region",
    )?;

    let player_settlement = input
        .manifest
        .settlements
        .iter()
        .find(|settlement| settlement.control == ScenarioSettlementControlKind::PlayerControlled)
        .ok_or_else(|| Box::<str>::from("generated world is missing the player settlement"))?;
    let settlement_area = player_settlement.occupied_area();
    if !player_spawn_region.area.contains_rect(settlement_area) {
        return Err(format!(
            "player settlement area {:?} does not fit inside player spawn region {:?}",
            settlement_area, player_spawn_region.area
        )
        .into_boxed_str());
    }
    if !input
        .manifest
        .starter_clearing_area
        .contains_rect(settlement_area)
    {
        return Err(format!(
            "player settlement area {:?} does not fit inside starter clearing {:?}",
            settlement_area, input.manifest.starter_clearing_area
        )
        .into_boxed_str());
    }
    validate_buildable_plateau_coverage(
        input.macro_layout,
        settlement_area,
        "player settlement area",
    )?;
    validate_anchor_driven_siting_contract(
        input.macro_layout,
        player_spawn_region.area,
        settlement_area,
    )?;
    validate_opening_policy_contract(input.start_policy, player_settlement)?;

    let water_regions = generated_water_regions(input.manifest, input.terrain_registry)?;
    validate_wildlife_layout(
        input.preset,
        input.manifest,
        input.macro_layout,
        &water_regions,
    )?;
    validate_fishing_spots_overlap_water(
        input.manifest,
        resolve_node_kind(input.node_catalog, "fishing_spot")?,
        &water_regions,
    )?;
    let navigation = validate_structure_placements(
        input.manifest,
        input.construction_catalog,
        input.terrain_registry,
    )?;
    let route_navigation =
        navigation_with_occupying_resource_nodes(input.manifest, input.node_catalog, &navigation);
    let player_start = player_navigation_start(
        &route_navigation,
        input.macro_layout,
        player_settlement.position,
    )?;
    validate_first_wave_build_space(
        &route_navigation,
        input.construction_catalog,
        input.macro_layout,
        player_settlement.position,
        player_start,
    )?;
    validate_settlement_connectivity(
        &route_navigation,
        input.construction_catalog,
        player_settlement,
        player_start,
    )?;
    validate_traversal_corridors(input.macro_layout, &route_navigation, player_start)?;
    validate_resource_layout(
        input.preset,
        input.manifest,
        input.node_catalog,
        input.macro_layout,
        player_settlement.position,
        &route_navigation,
        player_start,
    )?;

    Ok(())
}

fn validate_opening_policy_contract(
    start_policy: &ProceduralStartPolicy,
    player_settlement: &LoadedScenarioSettlement,
) -> Result<(), Box<str>> {
    validate_policy_defined_population(start_policy, player_settlement)?;
    validate_policy_defined_placement_envelope(start_policy, player_settlement)?;
    validate_policy_defined_structure_guarantees(start_policy, player_settlement)?;
    validate_policy_defined_site_guarantees(start_policy, player_settlement)?;
    validate_policy_defined_starter_stock(start_policy, player_settlement)?;
    Ok(())
}

fn validate_policy_defined_population(
    start_policy: &ProceduralStartPolicy,
    player_settlement: &LoadedScenarioSettlement,
) -> Result<(), Box<str>> {
    let household_count = player_settlement.households.len();
    let citizen_count = player_settlement
        .households
        .iter()
        .map(|household| household.citizens.len())
        .sum::<usize>();

    if household_count != usize::from(start_policy.household_count()) {
        return Err(format!(
            "player settlement keeps {household_count} households, but start policy `{}` requires {}",
            start_policy.id(),
            start_policy.household_count()
        )
        .into_boxed_str());
    }
    if citizen_count != usize::from(start_policy.citizen_count()) {
        return Err(format!(
            "player settlement keeps {citizen_count} citizens, but start policy `{}` requires {}",
            start_policy.id(),
            start_policy.citizen_count()
        )
        .into_boxed_str());
    }

    Ok(())
}

fn validate_policy_defined_placement_envelope(
    start_policy: &ProceduralStartPolicy,
    player_settlement: &LoadedScenarioSettlement,
) -> Result<(), Box<str>> {
    let settlement_area = player_settlement.occupied_area();
    let matches_envelope = start_policy
        .placement_profile()
        .variants()
        .iter()
        .any(|placement| {
            anchored_area(placement.occupied_area(), player_settlement.position) == settlement_area
        });
    if !matches_envelope {
        return Err(format!(
            "player settlement area {:?} does not match any {} placement envelope for start policy `{}`",
            settlement_area,
            start_policy.placement_intent().label(),
            start_policy.id()
        )
        .into_boxed_str());
    }

    Ok(())
}

fn validate_policy_defined_structure_guarantees(
    start_policy: &ProceduralStartPolicy,
    player_settlement: &LoadedScenarioSettlement,
) -> Result<(), Box<str>> {
    validate_expected_label_counts(
        "seeded buildings",
        start_policy.id(),
        start_policy.starter_structure_kinds(),
        player_settlement
            .buildings
            .iter()
            .map(|building| building.kind.as_ref()),
    )
}

fn validate_policy_defined_site_guarantees(
    start_policy: &ProceduralStartPolicy,
    player_settlement: &LoadedScenarioSettlement,
) -> Result<(), Box<str>> {
    validate_expected_label_counts(
        "seeded construction sites",
        start_policy.id(),
        start_policy.starter_site_targets(),
        player_settlement
            .sites
            .iter()
            .map(|site| site.target.as_ref()),
    )
}

fn validate_policy_defined_starter_stock(
    start_policy: &ProceduralStartPolicy,
    player_settlement: &LoadedScenarioSettlement,
) -> Result<(), Box<str>> {
    let mut expected = HashMap::new();
    for stock in start_policy.starting_stock() {
        *expected
            .entry(ResourceId::from_authored_key(stock.resource_id()))
            .or_insert(0) += stock.amount();
    }

    let mut actual = HashMap::new();
    for anchor in player_settlement
        .storage_anchors
        .iter()
        .filter(|anchor| anchor.starter_stash)
    {
        for amount in anchor.contents.iter() {
            *actual.entry(amount.resource).or_insert(0) += amount.amount;
        }
    }

    if expected != actual {
        return Err(format!(
            "starter stash for start policy `{}` drifted: expected [{}], actual [{}]",
            start_policy.id(),
            format_resource_counts(&expected),
            format_resource_counts(&actual)
        )
        .into_boxed_str());
    }

    Ok(())
}

fn validate_expected_label_counts<'a>(
    label: &str,
    policy_id: &str,
    expected: impl Iterator<Item = &'a str>,
    actual: impl Iterator<Item = &'a str>,
) -> Result<(), Box<str>> {
    let expected = count_labels(expected);
    let actual = count_labels(actual);

    if expected != actual {
        return Err(format!(
            "{label} for start policy `{policy_id}` drifted: expected [{}], actual [{}]",
            format_label_counts(&expected),
            format_label_counts(&actual)
        )
        .into_boxed_str());
    }

    Ok(())
}

fn count_labels<'a>(values: impl Iterator<Item = &'a str>) -> HashMap<Box<str>, u32> {
    let mut counts = HashMap::new();
    for value in values {
        *counts.entry(Box::<str>::from(value)).or_insert(0) += 1;
    }
    counts
}

fn format_label_counts(counts: &HashMap<Box<str>, u32>) -> String {
    let mut entries = counts
        .iter()
        .map(|(label, count)| format!("{label}:{count}"))
        .collect::<Vec<_>>();
    entries.sort();
    entries.join(", ")
}

fn format_resource_counts(counts: &HashMap<ResourceId, u32>) -> String {
    let mut entries = counts
        .iter()
        .map(|(resource, count)| format!("{resource:?}:{count}"))
        .collect::<Vec<_>>();
    entries.sort();
    entries.join(", ")
}

fn validate_buildable_plateau_coverage(
    macro_layout: &GeneratedMacroLayout,
    area: GridRect,
    label: &str,
) -> Result<(), Box<str>> {
    if macro_layout
        .buildable_plateau_containing_rect(area)
        .is_none()
    {
        return Err(format!(
            "{label} {:?} does not fit inside any buildable plateau for starter clearing variant `{}`",
            area, macro_layout.starter_clearing_variant_id
        )
        .into_boxed_str());
    }

    Ok(())
}

fn validate_anchor_driven_siting_contract(
    macro_layout: &GeneratedMacroLayout,
    player_spawn_region: GridRect,
    settlement_area: GridRect,
) -> Result<(), Box<str>> {
    let plateau = macro_layout
        .buildable_plateau_containing_rect(settlement_area)
        .ok_or_else(|| {
            format!(
                "player settlement area {:?} does not fit inside any buildable plateau for starter clearing variant `{}`",
                settlement_area, macro_layout.starter_clearing_variant_id
            )
            .into_boxed_str()
        })?;
    let siting_anchor = macro_layout
        .starter_siting_anchor_for_plateau(plateau.area)
        .ok_or_else(|| {
            format!(
                "buildable plateau `{}` at {:?} is missing its `starter_siting_candidate` anchor",
                plateau.name, plateau.area
            )
            .into_boxed_str()
        })?;

    if !plateau.area.contains_rect(player_spawn_region) {
        return Err(format!(
            "player spawn region {:?} escapes anchor-driven siting plateau `{}` at {:?}",
            player_spawn_region, plateau.name, plateau.area
        )
        .into_boxed_str());
    }
    if !player_spawn_region.contains(siting_anchor.position) {
        return Err(format!(
            "player spawn region {:?} does not preserve starter siting anchor `{}` at {:?}",
            player_spawn_region, siting_anchor.name, siting_anchor.position
        )
        .into_boxed_str());
    }

    Ok(())
}

fn anchored_area(area: GridRect, anchor: GridPosition) -> GridRect {
    GridRect::from_min_max_exclusive(
        area.min + anchor.coords(),
        area.max_exclusive() + anchor.coords(),
    )
}

fn validate_structure_placements(
    manifest: &LoadedScenarioManifest,
    construction_catalog: &ConstructionCatalog,
    terrain_registry: &TerrainRegistry,
) -> Result<NavigationGrid, Box<str>> {
    let mut grid =
        super::super::navigation_grid::terrain_navigation_grid(manifest, terrain_registry);
    let mut occupied_structure_cells = HashSet::new();

    for settlement in manifest.settlements.iter() {
        for building in settlement.buildings.iter() {
            let footprint = super::super::navigation_grid::loaded_structure_footprint(
                &grid,
                construction_catalog,
                &building.kind,
                building.position,
            )
            .map_err(|error| {
                format!(
                    "failed to resolve building footprint for `{}` at {:?}: {error}",
                    building.kind, building.position
                )
                .into_boxed_str()
            })?;
            if !grid.can_place_footprint(&footprint) {
                return Err(format!(
                    "building `{}` at {:?} overlaps blocked terrain or another structure",
                    building.kind, building.position
                )
                .into_boxed_str());
            }
            occupied_structure_cells.extend(footprint.iter());
            grid.apply_dynamic_footprint(&footprint, DynamicBlocker::Building);
        }

        for site in settlement.sites.iter() {
            let footprint = super::super::navigation_grid::loaded_structure_footprint(
                &grid,
                construction_catalog,
                &site.target,
                site.position,
            )
            .map_err(|error| {
                format!(
                    "failed to resolve construction site footprint for `{}` at {:?}: {error}",
                    site.target, site.position
                )
                .into_boxed_str()
            })?;
            if !grid.can_place_footprint(&footprint) {
                return Err(format!(
                    "construction site `{}` at {:?} overlaps blocked terrain or another structure",
                    site.target, site.position
                )
                .into_boxed_str());
            }
            occupied_structure_cells.extend(footprint.iter());
            grid.apply_dynamic_footprint(&footprint, DynamicBlocker::ConstructionSite);
        }
    }

    let mut occupied_points = HashMap::<GridPosition, Box<str>>::new();
    for node in manifest.resource_nodes.iter() {
        validate_point_placement(
            &grid,
            &mut occupied_points,
            &occupied_structure_cells,
            node.position,
            format!("resource node `{:?}`", node.kind),
        )?;
    }
    for spawn in manifest.wildlife_spawns.iter() {
        validate_point_placement(
            &grid,
            &mut occupied_points,
            &occupied_structure_cells,
            spawn.position,
            format!("wildlife at {:?}", spawn.position),
        )?;
    }

    Ok(grid)
}

fn validate_point_placement(
    grid: &NavigationGrid,
    occupied_points: &mut HashMap<GridPosition, Box<str>>,
    occupied_structure_cells: &HashSet<GridPosition>,
    position: GridPosition,
    label: impl Into<Box<str>>,
) -> Result<(), Box<str>> {
    let label = label.into();
    if grid.get(position).is_none() {
        return Err(format!("{label} at {:?} is out of bounds", position).into_boxed_str());
    }
    if occupied_structure_cells.contains(&position) {
        return Err(format!("{label} at {:?} overlaps a structure", position).into_boxed_str());
    }
    if let Some(existing) = occupied_points.insert(position, label.clone()) {
        return Err(format!("{label} at {:?} overlaps {existing}", position).into_boxed_str());
    }

    Ok(())
}

fn navigation_with_occupying_resource_nodes(
    manifest: &LoadedScenarioManifest,
    node_catalog: &NodeCatalog,
    navigation: &NavigationGrid,
) -> NavigationGrid {
    let mut route_navigation = navigation.clone();
    let occupied_cells = manifest
        .resource_nodes
        .iter()
        .filter(|node| node.kind.definition(node_catalog).occupies_cell())
        .map(|node| node.position)
        .collect::<Vec<_>>();
    route_navigation.apply_dynamic_cells(&occupied_cells, DynamicBlocker::ResourceNode);
    route_navigation
}

fn validate_traversal_corridors(
    macro_layout: &GeneratedMacroLayout,
    navigation: &NavigationGrid,
    player_start: GridPosition,
) -> Result<(), Box<str>> {
    for corridor in macro_layout.traversal_corridors.iter() {
        let walkable_cells = corridor
            .area
            .iter_cells()
            .filter(|cell| navigation.is_walkable(*cell))
            .collect::<Vec<_>>();
        if walkable_cells.is_empty() {
            return Err(format!(
                "traversal corridor `{}` at {:?} is fully blocked",
                corridor.name, corridor.area
            )
            .into_boxed_str());
        }
        if navigation
            .find_path_to_any(player_start, &walkable_cells)
            .is_none()
        {
            return Err(format!(
                "player start cannot reach traversal corridor `{}` at {:?}",
                corridor.name, corridor.area
            )
            .into_boxed_str());
        }
    }

    Ok(())
}

fn validate_settlement_connectivity(
    navigation: &NavigationGrid,
    construction_catalog: &ConstructionCatalog,
    settlement: &LoadedScenarioSettlement,
    player_start: GridPosition,
) -> Result<(), Box<str>> {
    for building in settlement.buildings.iter() {
        let footprint = super::super::navigation_grid::loaded_structure_footprint(
            navigation,
            construction_catalog,
            &building.kind,
            building.position,
        )
        .map_err(|error| {
            format!(
                "failed to resolve building footprint for connectivity check `{}` at {:?}: {error}",
                building.kind, building.position
            )
            .into_boxed_str()
        })?;
        let interaction_cells = navigation.interaction_cells_for_rasterized(&footprint);
        if interaction_cells.is_empty()
            || navigation
                .find_path_to_any(player_start, &interaction_cells)
                .is_none()
        {
            return Err(format!(
                "player start cannot reach building `{}` at {:?}",
                building.kind, building.position
            )
            .into_boxed_str());
        }
    }

    for site in settlement.sites.iter() {
        let footprint = super::super::navigation_grid::loaded_structure_footprint(
            navigation,
            construction_catalog,
            &site.target,
            site.position,
        )
        .map_err(|error| {
            format!(
                "failed to resolve construction site footprint for connectivity check `{}` at {:?}: {error}",
                site.target, site.position
            )
            .into_boxed_str()
        })?;
        let interaction_cells = navigation.interaction_cells_for_rasterized(&footprint);
        if interaction_cells.is_empty()
            || navigation
                .find_path_to_any(player_start, &interaction_cells)
                .is_none()
        {
            return Err(format!(
                "player start cannot reach construction site `{}` at {:?}",
                site.target, site.position
            )
            .into_boxed_str());
        }
    }

    Ok(())
}

fn player_navigation_start(
    navigation: &NavigationGrid,
    macro_layout: &GeneratedMacroLayout,
    player_anchor: GridPosition,
) -> Result<GridPosition, Box<str>> {
    let siting_anchor = macro_layout
        .buildable_plateaus
        .iter()
        .find(|plateau| plateau.area.contains(player_anchor))
        .and_then(|plateau| macro_layout.starter_siting_anchor_for_plateau(plateau.area))
        .map(|anchor| anchor.position)
        .unwrap_or(player_anchor);
    macro_layout
        .buildable_cells()
        .filter(|cell| navigation.is_walkable(*cell))
        .min_by_key(|cell| {
            (
                cell.manhattan_distance(siting_anchor),
                cell.0.y.abs_diff(siting_anchor.0.y),
                cell.0.x.abs_diff(siting_anchor.0.x),
                cell.0.y,
                cell.0.x,
            )
        })
        .ok_or_else(|| {
            format!(
                "buildable plateaus for starter clearing variant `{}` do not contain any walkable player approach cell",
                macro_layout.starter_clearing_variant_id
            )
            .into_boxed_str()
        })
}

fn validate_first_wave_build_space(
    navigation: &NavigationGrid,
    construction_catalog: &ConstructionCatalog,
    macro_layout: &GeneratedMacroLayout,
    player_anchor: GridPosition,
    player_start: GridPosition,
) -> Result<(), Box<str>> {
    for (building_id, label) in [
        ("storage_hut", "storage expansion"),
        ("drying_rack", "food-preservation support"),
    ] {
        find_buildable_anchor(
            navigation,
            construction_catalog,
            macro_layout,
            player_anchor,
            player_start,
            building_id,
            label,
        )?;
    }

    Ok(())
}

fn find_buildable_anchor(
    navigation: &NavigationGrid,
    construction_catalog: &ConstructionCatalog,
    macro_layout: &GeneratedMacroLayout,
    player_anchor: GridPosition,
    player_start: GridPosition,
    building_id: &str,
    label: &str,
) -> Result<GridPosition, Box<str>> {
    let footprint_size = construction_catalog
        .lookup_definition(&BuildingContentId::from(building_id))
        .map_err(|error| {
            format!("failed to resolve first-wave building `{building_id}`: {error}")
                .into_boxed_str()
        })?
        .footprint;
    let siting_anchor = macro_layout
        .buildable_plateaus
        .iter()
        .find(|plateau| plateau.area.contains(player_anchor))
        .and_then(|plateau| macro_layout.starter_siting_anchor_for_plateau(plateau.area))
        .map(|anchor| anchor.position)
        .unwrap_or(player_anchor);

    macro_layout
        .buildable_plateaus
        .iter()
        .flat_map(|plateau| {
            plateau.area.iter_cells().filter_map(|anchor| {
                let footprint_area =
                    GridRect::new(anchor.0.x, anchor.0.y, footprint_size.x, footprint_size.y);
                if !plateau.area.contains_rect(footprint_area) {
                    return None;
                }
                let footprint = planned_structure_footprint(
                    navigation,
                    construction_catalog,
                    building_id,
                    anchor,
                    label,
                )
                .ok()?;
                if !navigation.can_place_footprint(&footprint) {
                    return None;
                }
                let interaction_cells = navigation.interaction_cells_for_rasterized(&footprint);
                if interaction_cells.is_empty()
                    || navigation
                        .find_path_to_any(player_start, &interaction_cells)
                        .is_none()
                {
                    return None;
                }

                Some((anchor, plateau.area))
            })
        })
        .min_by_key(|(anchor, plateau)| {
            (
                anchor.manhattan_distance(siting_anchor),
                rect_center_cell(*plateau).manhattan_distance(siting_anchor),
                anchor.0.y.abs_diff(siting_anchor.0.y),
                anchor.0.x.abs_diff(siting_anchor.0.x),
                anchor.0.y,
                anchor.0.x,
            )
        })
        .map(|(anchor, _)| anchor)
        .ok_or_else(|| {
            format!(
                "starter clearing variant `{}` does not keep enough buildable plateau space for {label} `{building_id}`",
                macro_layout.starter_clearing_variant_id
            )
            .into_boxed_str()
        })
}

fn planned_structure_footprint(
    navigation: &NavigationGrid,
    construction_catalog: &ConstructionCatalog,
    building_id: &str,
    anchor: GridPosition,
    label: &str,
) -> Result<crate::gameplay::world::RasterizedFootprint, Box<str>> {
    let footprint = construction_catalog
        .lookup_building_footprint(
            &BuildingContentId::from(building_id),
            anchor,
            navigation.cell_size(),
        )
        .map_err(|error| {
            format!(
                "failed to resolve footprint for {label} building `{building_id}` at {:?}: {error}",
                anchor
            )
            .into_boxed_str()
        })?;

    Ok(navigation.rasterize_footprint(footprint))
}

fn validate_resource_layout(
    preset: &ProceduralStartPreset,
    manifest: &LoadedScenarioManifest,
    node_catalog: &NodeCatalog,
    macro_layout: &GeneratedMacroLayout,
    settlement_position: GridPosition,
    navigation: &NavigationGrid,
    player_start: GridPosition,
) -> Result<(), Box<str>> {
    let renewable_food_kinds = [
        resolve_node_kind(node_catalog, "berry_bush")?,
        resolve_node_kind(node_catalog, "fishing_spot")?,
    ];
    let nearby_wood_kinds = [
        resolve_node_kind(node_catalog, "stick_scrub")?,
        resolve_node_kind(node_catalog, "fallen_timber")?,
    ];
    let stone_kind = resolve_node_kind(node_catalog, "stone_outcrop_harvest")?;

    let nearest_food_cost = nearest_accessible_resource_path_cost(
        manifest,
        &renewable_food_kinds,
        navigation,
        player_start,
    )
    .ok_or_else(|| Box::<str>::from("generated world is missing accessible renewable food"))?;
    let nearest_wood_cost = nearest_accessible_resource_path_cost(
        manifest,
        &nearby_wood_kinds,
        navigation,
        player_start,
    )
    .ok_or_else(|| Box::<str>::from("generated world is missing accessible nearby wood"))?;
    let nearest_stone_cost =
        nearest_accessible_resource_path_cost(manifest, &[stone_kind], navigation, player_start)
            .ok_or_else(|| Box::<str>::from("generated world is missing accessible stone"))?;

    if nearest_stone_cost <= nearest_food_cost {
        return Err(format!(
            "stone should be farther than renewable food, but best stone path cost {nearest_stone_cost} is not greater than food cost {nearest_food_cost}"
        )
        .into_boxed_str());
    }
    if nearest_stone_cost <= nearest_wood_cost {
        return Err(format!(
            "stone should be farther than nearby wood, but best stone path cost {nearest_stone_cost} is not greater than wood cost {nearest_wood_cost}"
        )
        .into_boxed_str());
    }
    validate_generated_resource_band_layout(
        preset,
        manifest,
        node_catalog,
        macro_layout,
        settlement_position,
        navigation,
        player_start,
    )?;
    validate_generated_forest_stand_metadata(preset, manifest, macro_layout, settlement_position)?;

    Ok(())
}

fn validate_generated_resource_band_layout(
    preset: &ProceduralStartPreset,
    manifest: &LoadedScenarioManifest,
    node_catalog: &NodeCatalog,
    macro_layout: &GeneratedMacroLayout,
    settlement_position: GridPosition,
    navigation: &NavigationGrid,
    player_start: GridPosition,
) -> Result<(), Box<str>> {
    let generation_provenance = manifest
        .generation_provenance()
        .ok_or_else(|| Box::<str>::from("generated world is missing generation provenance"))?;
    let resource_seed = generation_provenance
        .stream_seed(ProceduralGenerationStage::Resources)
        .ok_or_else(|| {
            Box::<str>::from("generated world is missing the resources stage seed in provenance")
        })?;
    let ecology_pacing = preset.resolved_ecology_pacing_bundle(
        generation_provenance.request.requested_seed(),
        generation_provenance.attempt_index,
    );
    let planned_groups =
        super::resources::planned_resource_node_groups(super::resources::ResourcesStageInput {
            ecology_pacing,
            macro_layout,
            stage_seed: resource_seed,
            settlement_position,
        });
    let mut nearby_stick_costs = None;
    let mut farther_stick_costs = None;
    let mut nearby_fallen_timber_costs = None;
    let mut farther_fallen_timber_costs = None;
    let mut nearby_berry_costs = None;
    let mut farther_berry_costs = None;
    let mut nearby_fishing_costs = None;
    let mut farther_fishing_costs = None;
    let mut primary_stone_costs = None;
    let mut follow_up_stone_costs = None;

    for group in planned_groups.into_iter().filter(|group| {
        matches!(
            group.kind,
            GeneratedResourceBandKind::NearbySticks
                | GeneratedResourceBandKind::FartherSticks
                | GeneratedResourceBandKind::NearbyFallenTimber
                | GeneratedResourceBandKind::FartherFallenTimber
                | GeneratedResourceBandKind::NearbyBerries
                | GeneratedResourceBandKind::FartherBerries
                | GeneratedResourceBandKind::NearbyBarley
                | GeneratedResourceBandKind::FartherBarley
                | GeneratedResourceBandKind::NearbyFishing
                | GeneratedResourceBandKind::FartherFishing
                | GeneratedResourceBandKind::FarStoneRidge
        )
    }) {
        let node_kind = resolve_node_kind(node_catalog, group.node_id.as_ref())?;
        let mut costs = group
            .positions
            .iter()
            .copied()
            .filter_map(|position| {
                manifest
                    .resource_nodes
                    .iter()
                    .find(|node| node.kind == node_kind && node.position == position)
                    .and_then(|node| resource_path_cost(node, navigation, player_start))
            })
            .collect::<Vec<_>>();
        costs.sort_unstable();
        if costs.len() < group.minimum_accessible_nodes {
            return Err(format!(
                "resource band `{:?}` only keeps {} accessible nodes, but {} are required for opening redundancy",
                group.kind,
                costs.len(),
                group.minimum_accessible_nodes
            )
            .into_boxed_str());
        }

        match group.kind {
            GeneratedResourceBandKind::NearbySticks => nearby_stick_costs = Some(costs),
            GeneratedResourceBandKind::FartherSticks => farther_stick_costs = Some(costs),
            GeneratedResourceBandKind::NearbyFallenTimber => {
                nearby_fallen_timber_costs = Some(costs)
            }
            GeneratedResourceBandKind::FartherFallenTimber => {
                farther_fallen_timber_costs = Some(costs)
            }
            GeneratedResourceBandKind::NearbyBerries => nearby_berry_costs = Some(costs),
            GeneratedResourceBandKind::FartherBerries => farther_berry_costs = Some(costs),
            GeneratedResourceBandKind::NearbyFishing => nearby_fishing_costs = Some(costs),
            GeneratedResourceBandKind::FartherFishing => farther_fishing_costs = Some(costs),
            GeneratedResourceBandKind::FrontierFallenTimber
            | GeneratedResourceBandKind::FrontierBerries
            | GeneratedResourceBandKind::NearbyBarley
            | GeneratedResourceBandKind::FartherBarley
            | GeneratedResourceBandKind::FrontierBarley
            | GeneratedResourceBandKind::FrontierFishing => {}
            GeneratedResourceBandKind::FarStoneRidge => {
                primary_stone_costs = Some(material_expedition_phase_costs(
                    &group,
                    super::resources::GeneratedMaterialExpeditionPhase::Primary,
                    manifest,
                    node_kind,
                    navigation,
                    player_start,
                )?);
                follow_up_stone_costs = Some(material_expedition_phase_costs(
                    &group,
                    super::resources::GeneratedMaterialExpeditionPhase::FollowUp,
                    manifest,
                    node_kind,
                    navigation,
                    player_start,
                )?);
            }
        }
    }

    validate_nearby_band_precedes_farther(
        "stick_scrub",
        nearby_stick_costs.as_deref(),
        farther_stick_costs.as_deref(),
    )?;
    validate_nearby_band_precedes_farther(
        "fallen_timber",
        nearby_fallen_timber_costs.as_deref(),
        farther_fallen_timber_costs.as_deref(),
    )?;
    validate_nearby_band_precedes_farther(
        "berry_bush",
        nearby_berry_costs.as_deref(),
        farther_berry_costs.as_deref(),
    )?;
    validate_nearby_band_precedes_farther(
        "fishing_spot",
        nearby_fishing_costs.as_deref(),
        farther_fishing_costs.as_deref(),
    )?;
    validate_primary_material_precedes_follow_up(
        primary_stone_costs.as_deref(),
        follow_up_stone_costs.as_deref(),
    )?;
    if nearby_fishing_costs
        .as_deref()
        .is_none_or(|costs| costs.is_empty())
    {
        return Err(
            "generated world must keep at least one accessible nearby fishing cluster for winter-safe opening food"
                .into(),
        );
    }

    Ok(())
}

fn validate_generated_forest_stand_metadata(
    preset: &ProceduralStartPreset,
    manifest: &LoadedScenarioManifest,
    macro_layout: &GeneratedMacroLayout,
    settlement_position: GridPosition,
) -> Result<(), Box<str>> {
    let generation_provenance = manifest
        .generation_provenance()
        .ok_or_else(|| Box::<str>::from("generated world is missing generation provenance"))?;
    let resource_seed = generation_provenance
        .stream_seed(ProceduralGenerationStage::Resources)
        .ok_or_else(|| {
            Box::<str>::from("generated world is missing the resources stage seed in provenance")
        })?;
    let ecology_pacing = preset.resolved_ecology_pacing_bundle(
        generation_provenance.request.requested_seed(),
        generation_provenance.attempt_index,
    );
    let expected_stands =
        super::resources::run_resource_stage(super::resources::ResourcesStageInput {
            ecology_pacing,
            macro_layout,
            stage_seed: resource_seed,
            settlement_position,
        })
        .forest_stands;
    let observed_stands = manifest
        .terrain_features
        .iter()
        .filter_map(|feature| {
            feature
                .resource_stand
                .as_ref()
                .map(|stand| (feature.footprint, stand))
        })
        .collect::<Vec<_>>();
    if observed_stands.len() != expected_stands.len() {
        return Err(format!(
            "generated manifest keeps {} forest stand metadata entries, but {} were planned",
            observed_stands.len(),
            expected_stands.len()
        )
        .into_boxed_str());
    }

    for expected in expected_stands {
        let observed = observed_stands
            .iter()
            .find(|(area, stand)| {
                *area == expected.area
                    && stand.node_id.as_ref() == expected.node_id.as_ref()
                    && stand.initial_amount_per_node == expected.amount_per_node
            })
            .ok_or_else(|| {
                format!(
                    "generated manifest is missing forest stand metadata for area {:?}",
                    expected.area
                )
                .into_boxed_str()
            })?;
        let observed_recovery = observed.1.recovery.as_ref().ok_or_else(|| {
            format!(
                "generated manifest dropped recovery metadata for forest stand area {:?}",
                expected.area
            )
            .into_boxed_str()
        })?;
        if observed_recovery.stand_family_id.as_ref() != expected.recovery.stand_family_id.as_ref()
            || observed_recovery.target_density_per_100_cells
                != expected.recovery.target_density_per_100_cells
            || observed_recovery.regeneration_bias != expected.recovery.regeneration_bias
        {
            return Err(format!(
                "generated manifest forest stand metadata drifted for area {:?}",
                expected.area
            )
            .into_boxed_str());
        }
    }

    Ok(())
}

fn material_expedition_phase_costs(
    group: &super::resources::GeneratedResourceNodeGroup,
    phase: super::resources::GeneratedMaterialExpeditionPhase,
    manifest: &LoadedScenarioManifest,
    node_kind: ResourceNodeKind,
    navigation: &NavigationGrid,
    player_start: GridPosition,
) -> Result<Vec<u32>, Box<str>> {
    let positions = group
        .material_expeditions
        .iter()
        .find(|expedition| expedition.phase == phase)
        .map(|expedition| expedition.positions.as_ref())
        .ok_or_else(|| {
            format!(
                "resource band `{:?}` is missing the `{phase}` material expedition phase",
                group.kind
            )
            .into_boxed_str()
        })?;
    let mut costs =
        accessible_costs_for_positions(manifest, node_kind, positions, navigation, player_start);
    costs.sort_unstable();
    Ok(costs)
}

fn validate_nearby_band_precedes_farther(
    node_id: &str,
    nearby_costs: Option<&[u32]>,
    farther_costs: Option<&[u32]>,
) -> Result<(), Box<str>> {
    let nearby_cost = nearby_costs
        .and_then(|costs| costs.iter().copied().min())
        .ok_or_else(|| {
            format!("generated world is missing accessible nearby `{node_id}`").into_boxed_str()
        })?;
    let farther_cost = farther_costs
        .and_then(|costs| costs.iter().copied().min())
        .ok_or_else(|| {
            format!("generated world is missing accessible farther `{node_id}`").into_boxed_str()
        })?;
    if nearby_cost >= farther_cost {
        return Err(format!(
            "nearby `{node_id}` should be easier to reach than farther `{node_id}`, but nearby path cost {nearby_cost} is not less than farther cost {farther_cost}"
        )
        .into_boxed_str());
    }

    Ok(())
}

fn validate_primary_material_precedes_follow_up(
    primary_costs: Option<&[u32]>,
    follow_up_costs: Option<&[u32]>,
) -> Result<(), Box<str>> {
    let primary_cost = primary_costs
        .and_then(|costs| costs.iter().copied().min())
        .ok_or_else(|| {
            Box::<str>::from("generated world is missing an accessible primary stone expedition")
        })?;
    let follow_up_cost = follow_up_costs
        .and_then(|costs| costs.iter().copied().min())
        .ok_or_else(|| {
            Box::<str>::from("generated world is missing an accessible follow-up stone expedition")
        })?;
    if primary_cost >= follow_up_cost {
        return Err(format!(
            "follow-up stone should stay farther than the primary stone pull, but primary path cost {primary_cost} is not less than follow-up cost {follow_up_cost}"
        )
        .into_boxed_str());
    }

    Ok(())
}

fn nearest_accessible_resource_path_cost(
    manifest: &LoadedScenarioManifest,
    node_kinds: &[ResourceNodeKind],
    navigation: &NavigationGrid,
    player_start: GridPosition,
) -> Option<u32> {
    manifest
        .resource_nodes
        .iter()
        .filter(|node| node_kinds.contains(&node.kind))
        .filter_map(|node| resource_path_cost(node, navigation, player_start))
        .min()
}

fn accessible_costs_for_positions(
    manifest: &LoadedScenarioManifest,
    node_kind: ResourceNodeKind,
    positions: &[GridPosition],
    navigation: &NavigationGrid,
    player_start: GridPosition,
) -> Vec<u32> {
    manifest
        .resource_nodes
        .iter()
        .filter(|node| node.kind == node_kind && positions.contains(&node.position))
        .filter_map(|node| resource_path_cost(node, navigation, player_start))
        .collect()
}

fn resource_path_cost(
    node: &LoadedScenarioResourceNode,
    navigation: &NavigationGrid,
    player_start: GridPosition,
) -> Option<u32> {
    let harvest_accessible = node.facet_templates.iter().any(|facet| {
        resource_node_blocker(
            navigation,
            ResourceNodeHarvestAccessState::new(
                node.position,
                facet.stock,
                facet.access,
                facet.renewal,
                facet.seasonal_state,
            ),
            ResourceNodeBlockerOptions::new(),
        )
        .is_none()
    });
    if !harvest_accessible {
        return None;
    }

    let interaction_cells = resource_node_interaction_cells(navigation, node.position);
    if interaction_cells.is_empty() {
        return None;
    }

    navigation
        .find_path_to_any(player_start, &interaction_cells)
        .map(|path| path.total_cost)
}

fn generated_water_regions(
    manifest: &LoadedScenarioManifest,
    terrain_registry: &TerrainRegistry,
) -> Result<Vec<GridRect>, Box<str>> {
    let water_regions = manifest
        .terrain_features
        .iter()
        .filter(|feature| terrain_registry.is_water(feature.kind))
        .map(|feature| feature.footprint)
        .collect::<Vec<_>>();
    if water_regions.is_empty() {
        return Err("generated world is missing water terrain for wildlife access".into());
    }

    Ok(water_regions)
}

fn validate_wildlife_layout(
    preset: &ProceduralStartPreset,
    manifest: &LoadedScenarioManifest,
    macro_layout: &GeneratedMacroLayout,
    water_regions: &[GridRect],
) -> Result<(), Box<str>> {
    let generation_provenance = manifest
        .generation_provenance()
        .ok_or_else(|| Box::<str>::from("generated world is missing generation provenance"))?;
    let landscape_profile = preset.resolved_landscape_profile(
        generation_provenance.request.requested_seed(),
        generation_provenance.attempt_index,
    );

    for spawn in manifest.wildlife_spawns.iter() {
        if !spawn.habitat.contains(spawn.position) {
            return Err(format!(
                "wildlife at {:?} is outside habitat {:?}",
                spawn.position, spawn.habitat
            )
            .into_boxed_str());
        }
        if manifest.starter_clearing_area.contains(spawn.position) {
            return Err(format!(
                "wildlife at {:?} should stay outside starter clearing {:?}",
                spawn.position, manifest.starter_clearing_area
            )
            .into_boxed_str());
        }
        if !water_regions
            .iter()
            .any(|water_region| water_region.overlaps(spawn.water_access))
        {
            return Err(format!(
                "wildlife at {:?} water access {:?} does not overlap generated water terrain",
                spawn.position, spawn.water_access
            )
            .into_boxed_str());
        }
    }

    let habitats = macro_layout.wildlife_habitat_regions().collect::<Vec<_>>();
    for habitat in habitats {
        let Some(family_id) = habitat.wildlife_family_id() else {
            return Err(format!(
                "generated wildlife habitat `{}` is missing a family id",
                habitat.name
            )
            .into_boxed_str());
        };
        let family = landscape_profile
            .ecology_pacing_bundle
            .wildlife
            .habitat_family(family_id)
            .ok_or_else(|| {
                format!("preset is missing wildlife habitat family `{family_id}`").into_boxed_str()
            })?;
        let habitat_spawns = manifest
            .wildlife_spawns
            .iter()
            .filter(|spawn| spawn.habitat == habitat.area)
            .collect::<Vec<_>>();
        for (index, spawn) in habitat_spawns.iter().enumerate() {
            for other in habitat_spawns.iter().skip(index + 1) {
                let separation = spawn.position.manhattan_distance(other.position);
                if separation < family.min_spawn_separation {
                    return Err(format!(
                        "wildlife at {:?} and {:?} in habitat `{}` are closer than the minimum separation {}",
                        spawn.position, other.position, habitat.name, family.min_spawn_separation
                    )
                    .into_boxed_str());
                }
            }
        }
    }

    Ok(())
}

fn validate_fishing_spots_overlap_water(
    manifest: &LoadedScenarioManifest,
    fishing_spot_kind: ResourceNodeKind,
    water_regions: &[GridRect],
) -> Result<(), Box<str>> {
    for node in manifest
        .resource_nodes
        .iter()
        .filter(|node| node.kind == fishing_spot_kind)
    {
        if !water_regions
            .iter()
            .any(|water_region| water_region.contains(node.position))
        {
            return Err(format!(
                "fishing spot at {:?} does not sit on generated water terrain",
                node.position
            )
            .into_boxed_str());
        }
    }

    Ok(())
}

fn resolve_node_kind(
    node_catalog: &NodeCatalog,
    node_id: &str,
) -> Result<ResourceNodeKind, Box<str>> {
    node_catalog.resolve(node_id).map_err(|error| {
        format!("missing generated-world validation node kind `{node_id}`: {error}")
            .into_boxed_str()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::catalog::load_gameplay_catalogs_from_assets;
    use crate::gameplay::world::bootstrap::{
        layout::GeneratedTopologyAnchorKind, preset_ids,
        start_policies::ProceduralStartPolicyRegistry,
    };

    fn macro_layout_for_manifest(
        preset: &ProceduralStartPreset,
        manifest: &LoadedScenarioManifest,
    ) -> GeneratedMacroLayout {
        let generation_provenance = manifest
            .generation_provenance()
            .expect("generated manifest should retain generation provenance");
        let topology_seed = generation_provenance
            .stream_seed(crate::gameplay::world::bootstrap::ProceduralGenerationStage::Topology)
            .expect("generated manifest should retain the topology stream seed");

        super::super::topology::run_topology_stage(super::super::topology::TopologyStageInput {
            preset,
            requested_seed: generation_provenance.request.requested_seed(),
            attempt_index: generation_provenance.attempt_index,
            stage_seed: topology_seed,
            terrain_registry: TerrainRegistry::shared(),
        })
        .macro_layout
    }

    fn manifest_with_start_policy(
        preset: &ProceduralStartPreset,
        start_policy_id: &str,
        seed: u64,
    ) -> (LoadedScenarioManifest, GeneratedMacroLayout) {
        let start_policy = ProceduralStartPolicyRegistry::shared()
            .policy(start_policy_id)
            .unwrap_or_else(|| panic!("start policy `{start_policy_id}` should exist"));
        let manifest = super::super::resolve_generated_world_manifest(
            &preset.world_request_with_start_policy(seed, start_policy),
        )
        .expect("generated world request should resolve");
        let macro_layout = macro_layout_for_manifest(preset, &manifest);
        (manifest, macro_layout)
    }

    #[test]
    fn validation_stage_rejects_missing_water_access_terrain() {
        let catalogs = load_gameplay_catalogs_from_assets().expect("catalogs should load");
        let preset = super::super::super::presets::ProceduralStartPresetRegistry::shared()
            .preset(preset_ids::BOUNDED_V1)
            .expect("bounded preset should exist");
        let mut manifest =
            super::super::resolve_generated_preset_manifest_with_seed(preset_ids::BOUNDED_V1, 42)
                .expect("generated preset should resolve");
        let macro_layout = macro_layout_for_manifest(preset, &manifest);
        let terrain_registry = TerrainRegistry::shared();
        manifest.terrain_features = manifest
            .terrain_features
            .iter()
            .filter(|feature| !terrain_registry.is_water(feature.kind))
            .cloned()
            .collect::<Vec<_>>()
            .into();

        let error = validate_generated_preset_manifest(ValidationStageInput {
            preset,
            start_policy: preset.start_policy(),
            manifest: &manifest,
            macro_layout: &macro_layout,
            construction_catalog: &catalogs.construction_catalog,
            node_catalog: &catalogs.node_catalog,
            terrain_registry,
        })
        .expect_err("manifest without water terrain should fail validation");

        assert!(error.contains("missing water terrain"));
    }

    #[test]
    fn validation_stage_rejects_seeded_structure_kind_drift() {
        let catalogs = load_gameplay_catalogs_from_assets().expect("catalogs should load");
        let preset = super::super::super::presets::ProceduralStartPresetRegistry::shared()
            .preset(preset_ids::BOUNDED_V1)
            .expect("bounded preset should exist");
        let (mut manifest, macro_layout) = manifest_with_start_policy(preset, "seeded_camp_v1", 42);
        let seeded_policy = ProceduralStartPolicyRegistry::shared()
            .policy("seeded_camp_v1")
            .expect("seeded policy should exist");
        let player_settlement = Arc::make_mut(&mut manifest.settlements)
            .iter_mut()
            .find(|settlement| {
                settlement.control == ScenarioSettlementControlKind::PlayerControlled
            })
            .expect("player settlement should exist");
        Arc::make_mut(&mut player_settlement.buildings)[0].kind = "drifted_hut".into();

        let error = validate_generated_preset_manifest(ValidationStageInput {
            preset,
            start_policy: seeded_policy,
            manifest: &manifest,
            macro_layout: &macro_layout,
            construction_catalog: &catalogs.construction_catalog,
            node_catalog: &catalogs.node_catalog,
            terrain_registry: TerrainRegistry::shared(),
        })
        .expect_err("building kind drift should fail seeded-policy validation");

        assert!(error.contains("seeded buildings"));
        assert!(error.contains("seeded_camp_v1"));
    }

    #[test]
    fn validation_stage_rejects_sparse_site_target_drift() {
        let catalogs = load_gameplay_catalogs_from_assets().expect("catalogs should load");
        let preset = super::super::super::presets::ProceduralStartPresetRegistry::shared()
            .preset(preset_ids::BOUNDED_V1)
            .expect("bounded preset should exist");
        let (mut manifest, macro_layout) = manifest_with_start_policy(preset, "sparse_camp_v1", 42);
        let sparse_policy = ProceduralStartPolicyRegistry::shared()
            .policy("sparse_camp_v1")
            .expect("sparse policy should exist");
        let player_settlement = Arc::make_mut(&mut manifest.settlements)
            .iter_mut()
            .find(|settlement| {
                settlement.control == ScenarioSettlementControlKind::PlayerControlled
            })
            .expect("player settlement should exist");
        Arc::make_mut(&mut player_settlement.sites)[0].target = "drifted_campfire".into();

        let error = validate_generated_preset_manifest(ValidationStageInput {
            preset,
            start_policy: sparse_policy,
            manifest: &manifest,
            macro_layout: &macro_layout,
            construction_catalog: &catalogs.construction_catalog,
            node_catalog: &catalogs.node_catalog,
            terrain_registry: TerrainRegistry::shared(),
        })
        .expect_err("site target drift should fail sparse-policy validation");

        assert!(error.contains("seeded construction sites"));
        assert!(error.contains("sparse_camp_v1"));
    }

    #[test]
    fn validation_stage_rejects_fishing_spot_off_water() {
        let catalogs = load_gameplay_catalogs_from_assets().expect("catalogs should load");
        let preset = super::super::super::presets::ProceduralStartPresetRegistry::shared()
            .preset(preset_ids::BOUNDED_V1)
            .expect("bounded preset should exist");
        let fishing_spot = catalogs
            .node_catalog
            .resolve("fishing_spot")
            .expect("fishing spot should exist");
        let mut manifest =
            super::super::resolve_generated_preset_manifest_with_seed(preset_ids::BOUNDED_V1, 42)
                .expect("generated preset should resolve");
        let macro_layout = macro_layout_for_manifest(preset, &manifest);
        let invalid_position = GridPosition::new(
            manifest.starter_clearing_area.min.x + 1,
            manifest.starter_clearing_area.min.y + 1,
        );
        let mut rewritten_fishing_node = false;
        manifest.resource_nodes = manifest
            .resource_nodes
            .iter()
            .cloned()
            .map(|mut node| {
                if !rewritten_fishing_node && node.kind == fishing_spot {
                    node.position = invalid_position;
                    rewritten_fishing_node = true;
                }
                node
            })
            .collect::<Vec<_>>()
            .into();
        assert!(rewritten_fishing_node);

        let error = validate_generated_preset_manifest(ValidationStageInput {
            preset,
            start_policy: preset.start_policy(),
            manifest: &manifest,
            macro_layout: &macro_layout,
            construction_catalog: &catalogs.construction_catalog,
            node_catalog: &catalogs.node_catalog,
            terrain_registry: TerrainRegistry::shared(),
        })
        .expect_err("manifest with fishing off water should fail validation");

        assert!(error.contains("does not sit on generated water terrain"));
    }

    #[test]
    fn validation_stage_rejects_missing_nearby_fishing_redundancy() {
        let catalogs = load_gameplay_catalogs_from_assets().expect("catalogs should load");
        let preset = super::super::super::presets::ProceduralStartPresetRegistry::shared()
            .preset(preset_ids::BOUNDED_V1)
            .expect("bounded preset should exist");
        let fishing_spot = catalogs
            .node_catalog
            .resolve("fishing_spot")
            .expect("fishing spot should exist");
        let mut manifest =
            super::super::resolve_generated_preset_manifest_with_seed(preset_ids::BOUNDED_V1, 42)
                .expect("generated preset should resolve");
        let macro_layout = macro_layout_for_manifest(preset, &manifest);
        let settlement_position = manifest
            .settlement_by_control(ScenarioSettlementControlKind::PlayerControlled)
            .position;
        let resource_seed = manifest
            .generation_provenance()
            .and_then(|provenance| provenance.stream_seed(ProceduralGenerationStage::Resources))
            .expect("generated manifest should retain the resources stream seed");
        let nearby_fishing_positions = super::super::resources::planned_resource_node_groups(
            super::super::resources::ResourcesStageInput {
                ecology_pacing: preset.resolved_ecology_pacing_bundle(
                    manifest
                        .generation_provenance()
                        .expect("generated manifest should retain generation provenance")
                        .request
                        .requested_seed(),
                    manifest
                        .generation_provenance()
                        .expect("generated manifest should retain generation provenance")
                        .attempt_index,
                ),
                macro_layout: &macro_layout,
                stage_seed: resource_seed,
                settlement_position,
            },
        )
        .into_iter()
        .find(|group| {
            group.kind
                == crate::gameplay::world::bootstrap::layout::GeneratedResourceBandKind::NearbyFishing
        })
        .expect("planned nearby fishing group should exist")
        .positions
        .into_vec();
        manifest.resource_nodes = manifest
            .resource_nodes
            .iter()
            .filter(|node| {
                !(node.kind == fishing_spot && nearby_fishing_positions.contains(&node.position))
            })
            .cloned()
            .collect::<Vec<_>>()
            .into();

        let error = validate_generated_preset_manifest(ValidationStageInput {
            preset,
            start_policy: preset.start_policy(),
            manifest: &manifest,
            macro_layout: &macro_layout,
            construction_catalog: &catalogs.construction_catalog,
            node_catalog: &catalogs.node_catalog,
            terrain_registry: TerrainRegistry::shared(),
        })
        .expect_err("manifest without nearby fishing redundancy should fail validation");

        assert!(
            error.contains("opening redundancy") || error.contains("winter-safe opening food"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn validation_stage_rejects_fully_blocked_traversal_corridor() {
        let catalogs = load_gameplay_catalogs_from_assets().expect("catalogs should load");
        let preset = super::super::super::presets::ProceduralStartPresetRegistry::shared()
            .preset(preset_ids::BOUNDED_V1)
            .expect("bounded preset should exist");
        let timber_tree = catalogs
            .node_catalog
            .resolve("timber_tree")
            .expect("timber tree should exist");
        let mut manifest =
            super::super::resolve_generated_preset_manifest_with_seed(preset_ids::BOUNDED_V1, 42)
                .expect("generated preset should resolve");
        let macro_layout = macro_layout_for_manifest(preset, &manifest);
        let template = manifest
            .resource_nodes
            .iter()
            .find(|node| node.kind == timber_tree)
            .cloned()
            .expect("generated preset should include a timber tree");
        let blocked_corridor = macro_layout
            .traversal_corridors
            .first()
            .expect("generated layout should include a traversal corridor");
        manifest.wildlife_spawns = Vec::new().into();
        let mut rewritten_nodes = manifest
            .resource_nodes
            .iter()
            .filter(|node| !blocked_corridor.area.contains(node.position))
            .cloned()
            .collect::<Vec<_>>();
        rewritten_nodes.extend(blocked_corridor.area.iter_cells().map(|position| {
            let mut node = template.clone();
            node.position = position;
            node
        }));
        manifest.resource_nodes = rewritten_nodes.into();

        let error = validate_generated_preset_manifest(ValidationStageInput {
            preset,
            start_policy: preset.start_policy(),
            manifest: &manifest,
            macro_layout: &macro_layout,
            construction_catalog: &catalogs.construction_catalog,
            node_catalog: &catalogs.node_catalog,
            terrain_registry: TerrainRegistry::shared(),
        })
        .expect_err("manifest with a blocked traversal corridor should fail validation");

        assert!(error.contains("traversal corridor"));
    }

    #[test]
    fn validation_stage_rejects_player_spawn_region_that_drops_siting_anchor() {
        let catalogs = load_gameplay_catalogs_from_assets().expect("catalogs should load");
        let preset = super::super::super::presets::ProceduralStartPresetRegistry::shared()
            .preset(preset_ids::BOUNDED_V1)
            .expect("bounded preset should exist");
        let manifest =
            super::super::resolve_generated_preset_manifest_with_seed(preset_ids::BOUNDED_V1, 42)
                .expect("generated preset should resolve");
        let mut macro_layout = macro_layout_for_manifest(preset, &manifest);
        let player_spawn_region = manifest
            .spawn_regions
            .iter()
            .find(|region| region.slot == Some(SettlementSpawnSlot(0)))
            .expect("generated manifest should include a player spawn region")
            .area;
        let plateau_area = macro_layout
            .buildable_plateau_containing_rect(player_spawn_region)
            .expect("player spawn region should fit inside a buildable plateau")
            .area;
        let replacement_anchor = GridPosition::new(plateau_area.min.x, plateau_area.min.y);
        assert!(!player_spawn_region.contains(replacement_anchor));
        let mutated = macro_layout
            .topology_anchors
            .iter_mut()
            .find(|anchor| {
                anchor.kind == GeneratedTopologyAnchorKind::StarterSitingCandidate
                    && plateau_area.contains(anchor.position)
            })
            .expect("selected plateau should include a siting anchor");
        mutated.position = replacement_anchor;

        let error = validate_generated_preset_manifest(ValidationStageInput {
            preset,
            start_policy: preset.start_policy(),
            manifest: &manifest,
            macro_layout: &macro_layout,
            construction_catalog: &catalogs.construction_catalog,
            node_catalog: &catalogs.node_catalog,
            terrain_registry: TerrainRegistry::shared(),
        })
        .expect_err("manifest that drops the siting anchor should fail validation");

        assert!(error.contains("does not preserve starter siting anchor"));
    }

    #[test]
    fn validation_stage_rejects_missing_forest_stand_recovery_metadata() {
        let catalogs = load_gameplay_catalogs_from_assets().expect("catalogs should load");
        let preset = super::super::super::presets::ProceduralStartPresetRegistry::shared()
            .preset(preset_ids::BOUNDED_V1)
            .expect("bounded preset should exist");
        let mut manifest =
            super::super::resolve_generated_preset_manifest_with_seed(preset_ids::BOUNDED_V1, 42)
                .expect("generated preset should resolve");
        let macro_layout = macro_layout_for_manifest(preset, &manifest);
        let mut stripped = false;
        manifest.terrain_features = manifest
            .terrain_features
            .iter()
            .cloned()
            .map(|mut feature| {
                if !stripped {
                    if let Some(resource_stand) = feature.resource_stand.as_mut() {
                        resource_stand.recovery = None;
                        stripped = true;
                    }
                }
                feature
            })
            .collect::<Vec<_>>()
            .into();
        assert!(
            stripped,
            "generated manifest should expose at least one forest stand"
        );

        let error = validate_generated_preset_manifest(ValidationStageInput {
            preset,
            start_policy: preset.start_policy(),
            manifest: &manifest,
            macro_layout: &macro_layout,
            construction_catalog: &catalogs.construction_catalog,
            node_catalog: &catalogs.node_catalog,
            terrain_registry: TerrainRegistry::shared(),
        })
        .expect_err("manifest without forest stand recovery metadata should fail validation");

        assert!(error.contains("recovery metadata"));
    }
}
