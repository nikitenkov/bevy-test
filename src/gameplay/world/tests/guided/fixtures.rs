use std::time::Duration;

use bevy::ecs::system::{RunSystemOnce, SystemState};

use super::super::support::bootstrap::bootstrapped_scenario_app;
use super::super::support::bounds::assert_bootstrapped_world_authored_invariants;
use super::super::support::layout::assert_scenario_resource_layout;
use super::super::support::layout_fixtures::guided_opening;
use crate::gameplay::construction::placement::{
    RuntimeBuildingPlacementContext, ScriptedBuildingPlacement, place_scripted_building_order,
};
use crate::gameplay::construction::prelude::{
    Building, BuildingContentId, ConstructionSite, ConstructionState, ConstructionTarget,
};
use crate::gameplay::construction::{building_footprint, validate_building_placement};
use crate::gameplay::economy::ResourceCatalog;
use crate::gameplay::settlement::{PlayerControlledSettlement, Settlement};
use crate::gameplay::testing::capture::collect_settlement_job_snapshots;
use crate::gameplay::testing::inspectors::{
    TestingJobSnapshot, collect_worker_snapshots, format_worker_snapshot,
};
use crate::gameplay::testing::runtime::{LiveLoopCadenceConfig, run_live_loop_cadence_probe};
use crate::gameplay::world::scenario_ids;
use crate::gameplay::world::{
    GridPosition, GridRect, NavigationGrid, ResourceNode, ResourceNodeBlockerOptions,
    ResourceNodeHarvestAccessState, ResourceNodeKind, ResourceNodeStock, Season, WorldMap,
    WorldSeasonState, resource_node_blocker,
};
use crate::prelude::*;

pub const ORIGINAL_GUIDED_AREA: u32 = 40 * 28;
const GUIDED_RUNTIME_PROBE_FIXED_TIMESTEP: Duration = Duration::from_millis(125);
const GUIDED_RUNTIME_PROBE_FRAME_DURATION: Duration = Duration::from_millis(33);
const GUIDED_RUNTIME_PROBE_TARGET_VIRTUAL_DURATION: Duration = Duration::from_secs(240);

pub type ResourceNodeQuery = bevy::ecs::query::QueryState<
    (Entity, &'static ResourceNodeKind, &'static GridPosition),
    With<ResourceNode>,
>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuidedOpeningRuntimeSnapshot {
    pub frames: u32,
    pub fixed_steps: u32,
    pub max_fixed_steps_per_frame: u32,
    pub frames_with_multiple_fixed_steps: u64,
    pub season: Season,
    pub total_citizens: usize,
    pub alive_citizens: usize,
    pub death_reasons: Vec<String>,
    pub completed_buildings: Vec<(BuildingContentId, GridPosition)>,
    pub unfinished_sites: Vec<(BuildingContentId, GridPosition, ConstructionState)>,
    pub workers: Vec<String>,
    pub jobs: Vec<TestingJobSnapshot>,
}

pub fn assert_guided_bootstrap_access_invariants(world: &mut World) {
    assert_bootstrapped_world_authored_invariants(world);
    assert_scenario_resource_layout(world, &guided_opening::RESOURCE_LAYOUT);

    let settlement_position = world
        .query_filtered::<(&GridPosition, Has<PlayerControlledSettlement>), With<Settlement>>()
        .iter(world)
        .find_map(|(position, is_player)| is_player.then_some(*position))
        .unwrap();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap()
        .clone();
    let resource_nodes = world
        .query::<(&crate::gameplay::world::HarvestFacetOf, &ResourceNodeStock)>()
        .iter(world)
        .filter_map(|(owner, stock)| {
            world
                .get::<GridPosition>(owner.owner())
                .copied()
                .map(|position| (stock.resource(), position))
        })
        .collect::<Vec<_>>();

    let catalog = world.resource::<ResourceCatalog>().clone();
    for (resource, position) in resource_nodes {
        let coords = position.coords();
        assert!(
            navigation
                .resolve_interaction_path(
                    settlement_position,
                    GridRect::new(coords.x, coords.y, 1, 1)
                )
                .is_some(),
            "resource node {} at {:?} should be reachable from the player camp",
            catalog.key(resource),
            position
        );
    }
}

pub fn setup_renewable_food_test() -> (App, NavigationGrid, ResourceNodeQuery) {
    let mut app = bootstrapped_scenario_app(scenario_ids::GUIDED_OPENING);
    let world = app.world_mut();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap()
        .clone();
    let query =
        world.query_filtered::<(Entity, &ResourceNodeKind, &GridPosition), With<ResourceNode>>();
    (app, navigation, query)
}

pub fn runtime_speed_guided_snapshot(
    mut app: App,
    settlement: Entity,
    tracked_buildings: &[(BuildingContentId, GridPosition)],
    speed: f32,
) -> GuidedOpeningRuntimeSnapshot {
    let cadence = run_live_loop_cadence_probe(
        &mut app,
        LiveLoopCadenceConfig {
            speed,
            frame_duration: GUIDED_RUNTIME_PROBE_FRAME_DURATION,
            fixed_timestep: GUIDED_RUNTIME_PROBE_FIXED_TIMESTEP,
            target_virtual_duration: GUIDED_RUNTIME_PROBE_TARGET_VIRTUAL_DURATION,
            max_frames: 20_000,
        },
    );

    collect_guided_runtime_snapshot(
        app.world_mut(),
        settlement,
        tracked_buildings,
        cadence.frames,
        cadence.fixed_steps,
        cadence.max_fixed_steps_per_frame,
        cadence.frames_with_multiple_fixed_steps,
    )
}

fn collect_guided_runtime_snapshot(
    world: &mut World,
    settlement: Entity,
    tracked_buildings: &[(BuildingContentId, GridPosition)],
    frames: u32,
    fixed_steps: u32,
    max_fixed_steps_per_frame: u32,
    frames_with_multiple_fixed_steps: u64,
) -> GuidedOpeningRuntimeSnapshot {
    let season = world.resource::<WorldSeasonState>().current();
    let mut total_citizens = 0;
    let mut alive_citizens = 0;
    let mut death_reasons = Vec::new();

    for (belongs_to, _citizen, life_state, death_record) in world
        .query::<(
            &crate::gameplay::settlement::BelongsToSettlement,
            &crate::gameplay::settlement::Citizen,
            &crate::prelude::LifeState,
            Option<&crate::prelude::DeathRecord>,
        )>()
        .iter(world)
    {
        if belongs_to.settlement() != settlement {
            continue;
        }

        total_citizens += 1;
        if *life_state == crate::prelude::LifeState::Alive {
            alive_citizens += 1;
        }
        if let Some(death_record) = death_record {
            death_reasons.push(format!("{:?}", death_record.reason));
        }
    }

    let completed_buildings = tracked_buildings
        .iter()
        .cloned()
        .filter(|(kind, anchor)| {
            world
                .query::<(&GridPosition, &Building)>()
                .iter(world)
                .any(|(position, building)| *position == *anchor && *building.content_id() == *kind)
        })
        .collect();
    let unfinished_sites = tracked_buildings
        .iter()
        .filter_map(|(kind, anchor)| {
            world
                .query_filtered::<(&GridPosition, &ConstructionTarget, &ConstructionState), With<ConstructionSite>>()
                .iter(world)
                .find_map(|(position, target, state)| {
                    (*position == *anchor && *target == ConstructionTarget(kind.clone()))
                        .then_some((kind.clone(), *position, *state))
                })
        })
        .collect();
    let workers = collect_worker_snapshots(world, settlement)
        .iter()
        .map(format_worker_snapshot)
        .collect();
    let jobs = collect_settlement_job_snapshots(world, settlement);

    GuidedOpeningRuntimeSnapshot {
        frames,
        fixed_steps,
        max_fixed_steps_per_frame,
        frames_with_multiple_fixed_steps,
        season,
        total_citizens,
        alive_citizens,
        death_reasons,
        completed_buildings,
        unfinished_sites,
        workers,
        jobs,
    }
}

pub fn player_camp_anchor(world: &mut World) -> GridPosition {
    world
        .query_filtered::<&GridPosition, With<PlayerControlledSettlement>>()
        .single(world)
        .copied()
        .expect("guided opening should expose a player settlement anchor")
}

fn nearest_valid_build_anchor(
    world: &mut World,
    building: BuildingContentId,
    origin: GridPosition,
) -> GridPosition {
    let construction_catalog = world
        .resource::<crate::gameplay::construction::prelude::ConstructionCatalog>()
        .clone();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .expect("guided opening should expose a navigation grid")
        .clone();
    let dimensions = navigation.dimensions();
    let mut candidates = Vec::with_capacity((dimensions.x * dimensions.y) as usize);
    for y in 0..dimensions.y as i32 {
        for x in 0..dimensions.x as i32 {
            candidates.push(GridPosition::new(x, y));
        }
    }
    candidates.sort_by_key(|position| {
        (
            position.manhattan_distance(origin),
            position.coords().y,
            position.coords().x,
        )
    });

    for candidate in candidates {
        if validate_building_placement(
            &navigation,
            building_footprint(
                &construction_catalog,
                &building,
                candidate,
                navigation.cell_size(),
            ),
        )
        .is_ok()
        {
            return candidate;
        }
    }

    panic!(
        "guided opening should expose a valid placement anchor for {:?} near {:?}",
        building, origin
    );
}

pub fn place_runtime_building_near_camp(
    world: &mut World,
    settlement: Entity,
    building: BuildingContentId,
    origin: GridPosition,
) -> GridPosition {
    let anchor = nearest_valid_build_anchor(world, building.clone(), origin);
    let mut system_state = SystemState::<RuntimeBuildingPlacementContext>::new(world);
    let site = {
        let mut placement = system_state.get_mut(world);
        place_scripted_building_order(
            &mut placement,
            ScriptedBuildingPlacement {
                settlement,
                building: building.clone(),
                anchor,
            },
        )
        .unwrap_or_else(|error| {
            panic!(
                "guided opening should accept {:?} placement at {:?}: {error:?}",
                building, anchor
            )
        })
    };
    system_state.apply(world);
    world
        .run_system_once(crate::gameplay::settlement::queue_placed_construction_sites)
        .expect("guided placement should sync settlement queues");
    assert_eq!(
        world.get::<ConstructionTarget>(site),
        Some(&ConstructionTarget(building.clone()))
    );
    anchor
}

pub fn validate_fruit_node(
    world: &mut World,
    navigation: &NavigationGrid,
    entity: Entity,
    position: GridPosition,
    expected_resource: crate::gameplay::settlement::ResourceId,
) {
    let source =
        crate::gameplay::world::testing::harvest::with_harvest_source_resolver(world, |resolver| {
            resolver.harvest_source_state_for_resource(entity, expected_resource)
        })
        .expect("fruit-bearing node should expose the expected harvest facet");
    let facet = source.primary_facet();
    let stock = facet.stock();

    assert!(
        resource_node_blocker(
            navigation,
            ResourceNodeHarvestAccessState::new(
                position,
                stock,
                facet.access(),
                facet.renewal(),
                facet.seasonal_state(),
            ),
            ResourceNodeBlockerOptions::new(),
        )
        .is_none(),
        "fruit node at {position:?} should be immediately harvestable"
    );
    assert!(facet.renewal().is_some(), "fruit node should regrow");
    assert_eq!(stock.resource(), expected_resource);

    let harvest_work = facet
        .harvest_work()
        .expect("fruit-bearing shrubs and trees should define knife work");
    assert_eq!(
        harvest_work.base_work_duration,
        crate::gameplay::world::GameTimeDuration::from_hours_f32(1.125)
    );
    let tool = harvest_work
        .tool
        .expect("fruit-bearing shrubs and trees should define an optional tool boost");
    assert_eq!(tool.resource, test_id("primitive_knife"));
    assert!(!tool.required);
    assert_eq!(
        tool.work_duration_with_tool,
        crate::gameplay::world::GameTimeDuration::from_hours_f32(0.5625)
    );
}

pub fn validate_fishing_spot(
    world: &mut World,
    navigation: &NavigationGrid,
    entity: Entity,
    position: GridPosition,
) {
    let source =
        crate::gameplay::world::testing::harvest::with_harvest_source_resolver(world, |resolver| {
            resolver.harvest_source_state_for_resource(entity, test_id("raw_fish"))
        })
        .expect("fishing spot should expose the expected harvest facet");
    let facet = source.primary_facet();
    let stock = facet.stock();

    assert!(
        resource_node_blocker(
            navigation,
            ResourceNodeHarvestAccessState::new(
                position,
                stock,
                facet.access(),
                facet.renewal(),
                facet.seasonal_state(),
            ),
            ResourceNodeBlockerOptions::new(),
        )
        .is_none(),
        "fishing spot at {position:?} should be immediately harvestable"
    );
    assert!(facet.renewal().is_some(), "fishing spot should regrow");
    assert_eq!(stock.resource(), test_id("raw_fish"));

    let harvest_work = facet
        .harvest_work()
        .expect("fishing spot should define harvest work");
    assert_eq!(
        harvest_work.base_work_duration,
        crate::gameplay::world::GameTimeDuration::from_hours_f32(1.875)
    );
    let tool = harvest_work
        .tool
        .expect("fishing spot should define an optional tool boost");
    assert_eq!(tool.resource, test_id("wooden_harpoon"));
    assert!(!tool.required);
    assert_eq!(
        tool.work_duration_with_tool,
        crate::gameplay::world::GameTimeDuration::from_hours_f32(0.75)
    );
}
