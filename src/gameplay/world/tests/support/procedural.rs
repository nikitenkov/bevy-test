use super::snapshots::{resource_nodes, wildlife_water_access};
use super::wildlife_reproduction::assert_wildlife_reproduction_readiness;
use crate::gameplay::construction::building_footprint;
use crate::gameplay::construction::prelude::{Building, ConstructionCatalog, ConstructionSite};
use crate::gameplay::economy::test_support;
use crate::gameplay::settlement::{BelongsToSettlement, Citizen, StarterStash};
use crate::gameplay::testing::autonomy::player_controlled_settlement;
use crate::gameplay::testing::runtime::bootstrapped_gameplay_app_with_procedural_preset;
use crate::gameplay::testing::scenarios::manifest::scenario_manifest_snapshot;
use crate::gameplay::world::bootstrap::{
    ProceduralGenerationReviewSnapshot, ProceduralStartPresetRegistry,
    ScenarioSettlementControlKind, StarterSettlementPlacementVariant,
    StarterSettlementTemplateRegistry, evaluate_generated_manifest_pacing,
    procedural_generation_review_snapshot, resolve_generated_preset_manifest_with_seed,
};
use crate::gameplay::world::{
    GridPosition, GridRect, MapDimensions, NavigationBlocker, NavigationGrid,
    ResourceNodeBlockerOptions, ResourceNodeHarvestAccessState, SettlementSpawnSlot, SpawnRegion,
    StarterClearing, TerrainCell, TerrainFixture, TerrainKind, TerrainRegistry, WorldMap,
    resource_node_blocker, resource_node_interaction_cells,
};
use crate::prelude::*;

pub const BOUNDED_V1_SEED_SWEEP: &[u64] = &[0, 1, 7, 19, 42, 256];
pub const FORAGER_SHORE_V1_SEED_SWEEP: &[u64] = &[7, 42];
pub const REPEATABILITY_SEED: u64 = 42;
pub const RIDGE_PUSH_V1_SEED_SWEEP: &[u64] = &[19, 42];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProceduralStartWorldSnapshot {
    pub starter_clearing: GridRect,
    pub player_spawn_region: GridRect,
    pub player_settlement_area: GridRect,
    pub manifest: crate::gameplay::testing::scenarios::manifest::ScenarioManifestSnapshot,
}

pub fn assert_procedural_start_invariants(world: &mut World, preset_id: &str, seed: u64) {
    let manifest =
        resolve_generated_preset_manifest_with_seed(preset_id, seed).unwrap_or_else(|error| {
            panic!("failed to resolve generated manifest for `{preset_id}` seed {seed}: {error}")
        });
    let preset = ProceduralStartPresetRegistry::shared()
        .preset(preset_id)
        .unwrap_or_else(|| panic!("procedural preset `{preset_id}` should exist"));
    let starter_template = StarterSettlementTemplateRegistry::shared()
        .template(preset.starter_template_id())
        .unwrap_or_else(|| {
            panic!(
                "starter template `{}` for preset `{preset_id}` should exist",
                preset.starter_template_id()
            )
        });

    let bounds = world_bounds(world);
    let navigation = world_navigation(world).clone();
    let starter_clearing = starter_clearing(world);
    let player_spawn_region = player_spawn_region(world);
    let player_settlement = player_controlled_settlement(world);

    assert_eq!(
        starter_clearing, manifest.starter_clearing_area,
        "procedural seed {seed} should preserve the generated starter clearing"
    );
    assert_eq!(
        player_spawn_region,
        manifest
            .spawn_regions
            .iter()
            .find(|region| region.slot == Some(SettlementSpawnSlot(0)))
            .unwrap_or_else(|| panic!("generated manifest should expose a player spawn region"))
            .area,
        "procedural seed {seed} should preserve the generated player spawn region"
    );
    assert!(
        bounds.contains_rect(starter_clearing),
        "starter clearing {starter_clearing:?} should stay within map bounds {bounds:?}"
    );
    assert!(
        starter_clearing.contains_rect(player_spawn_region),
        "player spawn region {player_spawn_region:?} should stay within starter clearing {starter_clearing:?}"
    );

    assert_starter_clearing_walkability(&navigation, starter_clearing);
    assert_player_settlement_fits_start(
        world,
        player_settlement,
        player_spawn_region,
        starter_clearing,
        starter_template
            .matching_variant_for_loaded_settlement(
                manifest.settlement_by_control(
                    ScenarioSettlementControlKind::PlayerControlled,
                ),
            )
            .unwrap_or_else(|| {
                panic!(
                    "procedural seed {seed} should keep the player settlement aligned to a supported starter-template variant"
                )
            }),
    );

    let player_start = player_navigation_start(
        &navigation,
        starter_clearing,
        settlement_anchor(world, player_settlement),
    );
    assert_settlement_path_connectivity(world, player_settlement, &navigation, player_start);
    assert_nearby_resource_coverage(world, &navigation, player_start);
    assert_wildlife_water_validity(world, starter_clearing, bounds, &navigation);
    let wildlife_summary = assert_wildlife_reproduction_readiness(world, "procedural wildlife");
    assert!(
        wildlife_summary
            .herd_keys
            .iter()
            .all(|key| key.starts_with("generated:")),
        "procedural wildlife should use generated herd keys: {:?}",
        wildlife_summary.herd_keys
    );

    // Verify pacing benchmarks against the resolved manifest for every swept seed, not just the
    // default, so generator changes that degrade calibration are caught across the sweep.
    assert_procedural_pacing_benchmarks(world, preset_id, seed);
}

pub fn assert_procedural_seed_repeatability(preset_id: &str, seed: u64) {
    let mut first = bootstrapped_gameplay_app_with_procedural_preset(preset_id, Some(seed));
    let first_snapshot = procedural_start_world_snapshot(first.world_mut());

    let mut second = bootstrapped_gameplay_app_with_procedural_preset(preset_id, Some(seed));
    let second_snapshot = procedural_start_world_snapshot(second.world_mut());

    let first_review_snapshot = review_snapshot(preset_id, seed);
    let second_review_snapshot = review_snapshot(preset_id, seed);

    assert_eq!(
        first_snapshot, second_snapshot,
        "procedural preset `{preset_id}` should bootstrap repeatably for seed {seed}"
    );
    assert_eq!(
        first_review_snapshot, second_review_snapshot,
        "procedural review snapshot for `{preset_id}` should stay repeatable for seed {seed}"
    );
}

pub fn assert_procedural_seed_variance_contract(preset_id: &str, seeds: &[u64]) {
    let review_snapshots = seeds
        .iter()
        .copied()
        .map(|seed| review_snapshot(preset_id, seed))
        .collect::<Vec<_>>();

    let unique_topology_signatures = review_snapshots
        .iter()
        .map(ProceduralGenerationReviewSnapshot::material_topology_signature)
        .fold(Vec::new(), push_unique);
    let unique_placement_signatures = review_snapshots
        .iter()
        .map(ProceduralGenerationReviewSnapshot::material_placement_signature)
        .fold(Vec::new(), push_unique);
    let unique_opening_frame_signatures = review_snapshots
        .iter()
        .map(ProceduralGenerationReviewSnapshot::opening_frame_signature)
        .fold(Vec::new(), push_unique);

    assert!(
        unique_topology_signatures.len() > 1,
        "procedural preset `{preset_id}` should produce more than one topology signature across seeds {seeds:?}"
    );
    assert!(
        unique_placement_signatures.len() > 1,
        "procedural preset `{preset_id}` should produce more than one placement signature across seeds {seeds:?}"
    );
    assert!(
        unique_opening_frame_signatures.len() > 1,
        "procedural preset `{preset_id}` should produce more than one opening-frame signature across seeds {seeds:?}"
    );
}

/// Asserts that the generated manifest for `preset_id` at `seed` meets the authored pacing
/// benchmarks.  The `world` parameter is used only to cross-check that the bootstrapped world
/// and the separately resolved manifest agree on the player settlement anchor; pacing itself
/// is evaluated against the re-resolved manifest.
pub fn assert_procedural_pacing_benchmarks(world: &mut World, preset_id: &str, seed: u64) {
    let manifest =
        resolve_generated_preset_manifest_with_seed(preset_id, seed).unwrap_or_else(|error| {
            panic!("failed to resolve generated manifest for `{preset_id}` seed {seed}: {error}")
        });
    let manifest_settlement = manifest
        .settlement_by_control(ScenarioSettlementControlKind::PlayerControlled)
        .position;
    let settlement = player_controlled_settlement(world);
    let world_settlement = settlement_anchor(world, settlement);

    assert_eq!(
        world_settlement, manifest_settlement,
        "procedural world and loaded manifest should agree on the player settlement anchor for `{preset_id}` seed {seed}"
    );

    let warnings = evaluate_generated_manifest_pacing(&manifest, manifest_settlement);
    assert!(
        warnings.is_empty(),
        "procedural preset `{preset_id}` seed {seed} should meet authored pacing benchmarks, but got: {}",
        warnings
            .iter()
            .map(|warning| format!("{}: {}", warning.metric, warning.message))
            .collect::<Vec<_>>()
            .join(" | ")
    );
}

pub fn procedural_start_world_snapshot(world: &mut World) -> ProceduralStartWorldSnapshot {
    ProceduralStartWorldSnapshot {
        starter_clearing: starter_clearing(world),
        player_spawn_region: player_spawn_region(world),
        player_settlement_area: player_settlement_area(world),
        manifest: scenario_manifest_snapshot(world),
    }
}

fn review_snapshot(preset_id: &str, seed: u64) -> ProceduralGenerationReviewSnapshot {
    procedural_generation_review_snapshot(preset_id, seed).unwrap_or_else(|error| {
        panic!("failed to build procedural review snapshot for `{preset_id}` seed {seed}: {error}")
    })
}

fn push_unique(mut values: Vec<String>, value: String) -> Vec<String> {
    if !values.contains(&value) {
        values.push(value);
    }
    values
}

fn world_bounds(world: &mut World) -> GridRect {
    let dimensions = *world
        .query_filtered::<&MapDimensions, With<WorldMap>>()
        .single(world)
        .expect("bootstrapped procedural world should expose one map");
    GridRect::new(0, 0, dimensions.cells.x, dimensions.cells.y)
}

fn world_navigation(world: &mut World) -> &NavigationGrid {
    world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .expect("bootstrapped procedural world should expose navigation")
}

fn starter_clearing(world: &mut World) -> GridRect {
    *world
        .query_filtered::<&GridRect, With<StarterClearing>>()
        .single(world)
        .expect("bootstrapped procedural world should expose one starter clearing")
}

fn player_spawn_region(world: &mut World) -> GridRect {
    world
        .query_filtered::<(&GridRect, &SettlementSpawnSlot), With<SpawnRegion>>()
        .iter(world)
        .find_map(|(area, slot)| (*slot == SettlementSpawnSlot(0)).then_some(*area))
        .expect("bootstrapped procedural world should expose a player spawn region")
}

fn settlement_anchor(world: &mut World, settlement: Entity) -> GridPosition {
    *world
        .get::<GridPosition>(settlement)
        .expect("player settlement should expose a grid position")
}

fn player_settlement_area(world: &mut World) -> GridRect {
    let settlement = player_controlled_settlement(world);
    let anchor = settlement_anchor(world, settlement);
    settlement_area_from_world(world, settlement, anchor)
}

fn settlement_area_from_world(
    world: &mut World,
    settlement: Entity,
    anchor: GridPosition,
) -> GridRect {
    let mut min = anchor.coords();
    let mut max_exclusive = anchor.coords() + bevy::math::IVec2::new(1, 1);
    let mut include = |position: GridPosition| {
        let coords = position.coords();
        min.x = min.x.min(coords.x);
        min.y = min.y.min(coords.y);
        max_exclusive.x = max_exclusive.x.max(coords.x.saturating_add(1));
        max_exclusive.y = max_exclusive.y.max(coords.y.saturating_add(1));
    };

    for position in settlement_member_positions::<Building>(world, settlement) {
        include(position);
    }
    for position in settlement_member_positions::<ConstructionSite>(world, settlement) {
        include(position);
    }
    for position in settlement_member_positions::<Citizen>(world, settlement) {
        include(position);
    }
    for position in settlement_member_positions::<StarterStash>(world, settlement) {
        include(position);
    }

    GridRect::from_min_max_exclusive(min, max_exclusive)
}

fn assert_starter_clearing_walkability(navigation: &NavigationGrid, clearing: GridRect) {
    for position in clearing.iter_cells() {
        let cell = navigation
            .get(position)
            .unwrap_or_else(|| panic!("starter clearing cell {position:?} should stay in bounds"));
        assert!(
            matches!(
                cell,
                TerrainCell::Walkable
                    | TerrainCell::Blocked(
                        NavigationBlocker::Building | NavigationBlocker::ConstructionSite
                    )
            ),
            "starter clearing cell {position:?} should stay free of terrain blockers but was {cell:?}"
        );
    }
}

fn assert_player_settlement_fits_start(
    world: &mut World,
    settlement: Entity,
    player_spawn_region: GridRect,
    starter_clearing: GridRect,
    supported_variant: StarterSettlementPlacementVariant,
) {
    let anchor = settlement_anchor(world, settlement);
    let occupied_area = settlement_area_from_world(world, settlement, anchor);
    assert!(
        player_spawn_region.contains(anchor),
        "player settlement anchor {anchor:?} should fit inside player spawn region {player_spawn_region:?}"
    );
    assert!(
        starter_clearing.contains(anchor),
        "player settlement anchor {anchor:?} should fit inside starter clearing {starter_clearing:?}"
    );
    assert!(
        player_spawn_region.contains_rect(occupied_area),
        "player settlement area {occupied_area:?} should fit inside player spawn region {player_spawn_region:?} for supported variant {}",
        supported_variant.label()
    );
    assert!(
        starter_clearing.contains_rect(occupied_area),
        "player settlement area {occupied_area:?} should fit inside starter clearing {starter_clearing:?} for supported variant {}",
        supported_variant.label()
    );

    assert_settlement_member_positions_in_region::<Building>(
        world,
        settlement,
        player_spawn_region,
    );
    assert_settlement_member_positions_in_region::<ConstructionSite>(
        world,
        settlement,
        player_spawn_region,
    );
    assert_settlement_member_positions_in_region::<Citizen>(world, settlement, player_spawn_region);
    assert_settlement_member_positions_in_region::<StarterStash>(
        world,
        settlement,
        player_spawn_region,
    );
}

fn assert_settlement_member_positions_in_region<T: Component>(
    world: &mut World,
    settlement: Entity,
    region: GridRect,
) {
    let positions = settlement_member_positions::<T>(world, settlement);

    assert!(
        !positions.is_empty(),
        "settlement {settlement:?} should expose {} positions for procedural validation",
        std::any::type_name::<T>()
    );

    for position in positions {
        assert!(
            region.contains(position),
            "{} at {position:?} should stay inside player spawn region {region:?}",
            std::any::type_name::<T>()
        );
    }
}

fn settlement_member_positions<T: Component>(
    world: &mut World,
    settlement: Entity,
) -> Vec<GridPosition> {
    world
        .query_filtered::<(&GridPosition, &BelongsToSettlement), With<T>>()
        .iter(world)
        .filter_map(|(position, belongs_to)| {
            (belongs_to.settlement() == settlement).then_some(*position)
        })
        .collect::<Vec<_>>()
}

fn player_navigation_start(
    navigation: &NavigationGrid,
    starter_clearing: GridRect,
    player_anchor: GridPosition,
) -> GridPosition {
    starter_clearing
        .iter_cells()
        .filter(|cell| navigation.is_walkable(*cell))
        .min_by_key(|cell| {
            (
                cell.manhattan_distance(player_anchor),
                cell.0.y.abs_diff(player_anchor.0.y),
                cell.0.x.abs_diff(player_anchor.0.x),
                cell.0.y,
                cell.0.x,
            )
        })
        .expect("starter clearing should keep at least one walkable approach cell")
}

fn assert_settlement_path_connectivity(
    world: &mut World,
    settlement: Entity,
    navigation: &NavigationGrid,
    player_start: GridPosition,
) {
    let construction_catalog = world.resource::<ConstructionCatalog>().clone();

    let buildings = world
        .query_filtered::<(&Building, &GridPosition, &BelongsToSettlement), With<Building>>()
        .iter(world)
        .filter_map(|(building, position, belongs_to)| {
            (belongs_to.settlement() == settlement)
                .then_some((building.content_id().clone(), *position))
        })
        .collect::<Vec<_>>();
    let sites = world
        .query_filtered::<(
            &crate::gameplay::construction::prelude::ConstructionTarget,
            &GridPosition,
            &BelongsToSettlement,
        ), With<ConstructionSite>>()
        .iter(world)
        .filter_map(|(target, position, belongs_to)| {
            (belongs_to.settlement() == settlement).then_some((target.0.clone(), *position))
        })
        .collect::<Vec<_>>();

    for (building, position) in buildings.into_iter().chain(sites) {
        let footprint = building_footprint(
            &construction_catalog,
            &building,
            position,
            navigation.cell_size(),
        );
        let rasterized = navigation.rasterize_footprint(footprint);
        let interaction_cells = navigation.interaction_cells_for_rasterized(&rasterized);
        assert!(
            !interaction_cells.is_empty(),
            "structure `{building}` at {position:?} should keep at least one interaction cell"
        );
        assert!(
            navigation
                .find_path_to_any(player_start, &interaction_cells)
                .is_some(),
            "player start {player_start:?} should reach structure `{building}` at {position:?}"
        );
    }
}

fn assert_nearby_resource_coverage(
    world: &mut World,
    navigation: &NavigationGrid,
    player_start: GridPosition,
) {
    let nodes = resource_nodes(world);
    let renewable_food = [
        test_support::test_node_kind("berry_bush"),
        test_support::test_node_kind("fishing_spot"),
    ];
    let emergency_barley = [test_support::test_node_kind("wild_barley_patch")];
    let nearby_wood = [
        test_support::test_node_kind("stick_scrub"),
        test_support::test_node_kind("fallen_timber"),
    ];
    let stone = [test_support::test_node_kind("stone_outcrop_harvest")];

    assert!(
        nodes
            .iter()
            .filter(|node| renewable_food.contains(&node.kind))
            .count()
            >= 2,
        "procedural start should seed at least two renewable food nodes"
    );
    assert!(
        nodes
            .iter()
            .filter(|node| nearby_wood.contains(&node.kind))
            .count()
            >= 2,
        "procedural start should seed at least two nearby wood nodes"
    );
    assert!(
        nodes.iter().any(|node| stone.contains(&node.kind)),
        "procedural start should seed accessible stone"
    );

    let nearest_food_cost =
        nearest_accessible_resource_path_cost(&nodes, &renewable_food, navigation, player_start)
            .expect("procedural start should expose accessible renewable food");
    let nearest_barley_cost =
        nearest_accessible_resource_path_cost(&nodes, &emergency_barley, navigation, player_start)
            .expect("procedural start should expose reachable emergency barley");
    let nearest_wood_cost =
        nearest_accessible_resource_path_cost(&nodes, &nearby_wood, navigation, player_start)
            .expect("procedural start should expose accessible nearby wood");
    let stone_costs = accessible_resource_path_costs(&nodes, &stone, navigation, player_start);
    let nearest_stone_cost = *stone_costs
        .first()
        .expect("procedural start should expose accessible stone");

    assert!(
        nearest_barley_cost >= nearest_food_cost,
        "emergency barley path cost {nearest_barley_cost} should not undercut renewable food cost {nearest_food_cost}"
    );
    assert!(
        nearest_stone_cost > nearest_food_cost,
        "stone path cost {nearest_stone_cost} should stay farther than renewable food cost {nearest_food_cost}"
    );
    assert!(
        nearest_stone_cost > nearest_wood_cost,
        "stone path cost {nearest_stone_cost} should stay farther than nearby wood cost {nearest_wood_cost}"
    );
    assert!(
        stone_costs.len() >= 2,
        "procedural start should expose more than one accessible stone pull"
    );
    assert!(
        stone_costs.last().copied().unwrap_or(nearest_stone_cost) > nearest_stone_cost,
        "procedural start should keep a follow-up stone pull beyond the first accessible stone destination"
    );
}

fn nearest_accessible_resource_path_cost(
    nodes: &[super::snapshots::ResourceNodeSnapshot],
    kinds: &[crate::gameplay::economy::ResourceNodeKind],
    navigation: &NavigationGrid,
    player_start: GridPosition,
) -> Option<u32> {
    accessible_resource_path_costs(nodes, kinds, navigation, player_start)
        .into_iter()
        .next()
}

fn accessible_resource_path_costs(
    nodes: &[super::snapshots::ResourceNodeSnapshot],
    kinds: &[crate::gameplay::economy::ResourceNodeKind],
    navigation: &NavigationGrid,
    player_start: GridPosition,
) -> Vec<u32> {
    let mut costs = nodes
        .iter()
        .filter(|node| kinds.contains(&node.kind))
        .filter_map(|node| {
            let harvest_accessible = node.facets.iter().any(|facet| {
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
            navigation
                .find_path_to_any(player_start, &interaction_cells)
                .map(|path| path.total_cost)
        })
        .collect::<Vec<_>>();
    costs.sort_unstable();
    costs
}

fn assert_wildlife_water_validity(
    world: &mut World,
    starter_clearing: GridRect,
    bounds: GridRect,
    navigation: &NavigationGrid,
) {
    let terrain_registry = TerrainRegistry::shared();
    let water_regions = world
        .query_filtered::<(&TerrainKind, &GridRect), With<TerrainFixture>>()
        .iter(world)
        .filter_map(|(terrain, area)| terrain_registry.is_water(*terrain).then_some(*area))
        .collect::<Vec<_>>();
    assert!(
        !water_regions.is_empty(),
        "procedural start should keep water terrain for wildlife access"
    );

    for wildlife in wildlife_water_access(world) {
        assert!(
            bounds.contains_rect(wildlife.habitat.0),
            "{} habitat {:?} should stay within world bounds {bounds:?}",
            wildlife.label,
            wildlife.habitat.0
        );
        assert!(
            bounds.contains_rect(wildlife.water_access.0),
            "{} water access {:?} should stay within world bounds {bounds:?}",
            wildlife.label,
            wildlife.water_access.0
        );
        assert!(
            wildlife.habitat.0.contains(wildlife.position),
            "{} at {:?} should stay inside habitat {:?}",
            wildlife.label,
            wildlife.position,
            wildlife.habitat.0
        );
        assert!(
            !starter_clearing.contains(wildlife.position),
            "{} at {:?} should stay outside starter clearing {:?}",
            wildlife.label,
            wildlife.position,
            starter_clearing
        );
        assert!(
            water_regions
                .iter()
                .any(|water_region| water_region.overlaps(wildlife.water_access.0)),
            "{} water access {:?} should overlap generated water",
            wildlife.label,
            wildlife.water_access.0
        );
        assert!(
            navigation
                .resolve_interaction_path(wildlife.position, wildlife.water_access.0)
                .is_some(),
            "{} at {:?} should keep reachable water access {:?}",
            wildlife.label,
            wildlife.position,
            wildlife.water_access.0
        );
    }
}
