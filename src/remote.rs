use bevy::ecs::system::{RunSystemOnce, SystemState};
use bevy::remote::{BrpError, BrpResult, RemotePlugin};
use serde::{Deserialize, Serialize};

use crate::gameplay::construction::placement::RuntimeBuildingPlacement;
use crate::gameplay::construction::workstation::{
    ActiveWorkstationWorkers, AllowedWorkstationRoutes, WorkstationBufferEntities,
    WorkstationWorkbenchAssignment, WorkstationWorkbenchEntities, WorkstationWorkbenchLifecycle,
    WorkstationWorkbenchSlot,
};
use crate::prelude::*;

// Approved World seam: Bevy Remote request handlers are required to operate on &mut World.
type RemoteRequestHandler = fn(In<Option<serde_json::Value>>, &mut World) -> BrpResult;

pub const CUSTOM_REMOTE_METHOD_NAMES: [&str; 10] = [
    "game.get_settlement",
    "game.get_inventory",
    "game.get_settlement_storage_summary",
    "game.get_resource_targets",
    "game.get_workstation_state",
    "game.queue_building",
    "game.unlock_tech",
    "game.advance_time",
    "game.get_exploration_state",
    "game.set_debug_vision",
];

pub fn register_remote_methods(plugin: RemotePlugin) -> RemotePlugin {
    remote_method_registrations()
        .into_iter()
        .fold(plugin, |plugin, (name, handler)| {
            plugin.with_method(name, handler)
        })
}

fn remote_method_registrations() -> [(&'static str, RemoteRequestHandler); 10] {
    [
        (CUSTOM_REMOTE_METHOD_NAMES[0], get_settlement),
        (CUSTOM_REMOTE_METHOD_NAMES[1], get_inventory),
        (
            CUSTOM_REMOTE_METHOD_NAMES[2],
            get_settlement_storage_summary,
        ),
        (CUSTOM_REMOTE_METHOD_NAMES[3], get_resource_targets),
        (CUSTOM_REMOTE_METHOD_NAMES[4], get_workstation_state),
        (CUSTOM_REMOTE_METHOD_NAMES[5], queue_building),
        (CUSTOM_REMOTE_METHOD_NAMES[6], unlock_tech),
        (CUSTOM_REMOTE_METHOD_NAMES[7], advance_time),
        (CUSTOM_REMOTE_METHOD_NAMES[8], get_exploration_state),
        (CUSTOM_REMOTE_METHOD_NAMES[9], set_debug_vision),
    ]
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettlementInfo {
    pub entity: u64,
    pub adults: u32,
    pub children: u32,
    pub unlocked_techs: Vec<String>,
    pub queued_buildings: Vec<String>,
}

fn get_settlement(In(_params): In<Option<serde_json::Value>>, world: &mut World) -> BrpResult {
    let settlement_entity = find_player_settlement(world)?;
    let counts = crate::gameplay::settlement::settlement_population_counts_in_world(
        world,
        settlement_entity,
    );

    let unlocked_techs: Vec<String> = world
        .get::<SettlementUnlockState>(settlement_entity)
        .map(|u| u.iter().map(|unlock| unlock.as_ref().to_string()).collect())
        .unwrap_or_default();

    let queued_buildings: Vec<String> = world
        .get::<SettlementBuildQueue>(settlement_entity)
        .map(|q| q.iter().map(|o| o.building.as_str().to_string()).collect())
        .unwrap_or_default();

    serde_json::to_value(SettlementInfo {
        entity: settlement_entity.to_bits(),
        adults: counts.adults,
        children: counts.children,
        unlocked_techs,
        queued_buildings,
    })
    .map_err(|e| BrpError::component_error(e.to_string()))
}

fn find_player_settlement(world: &mut World) -> Result<Entity, BrpError> {
    let entity = crate::gameplay::settlement::player_controlled_settlement_in_world(world)
        .ok_or_else(|| BrpError::component_error("No player settlement found"))?;
    Ok(entity)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventoryInfo {
    pub entity: u64,
    pub resources: HashMap<String, u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplorationStateInfo {
    pub discovered_cells: u32,
    pub total_cells: u32,
    pub visible_cells: u32,
    pub debug_full_vision: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetDebugVisionParams {
    pub enabled: bool,
}

fn get_inventory(In(_params): In<Option<serde_json::Value>>, world: &mut World) -> BrpResult {
    let settlement_entity = find_player_settlement(world)?;

    let storage = world
        .get::<SettlementStorageSummary>(settlement_entity)
        .ok_or_else(|| BrpError::entity_not_found(settlement_entity))?;

    let catalog = world.resource::<ResourceCatalog>().clone();
    let mut resources = HashMap::new();
    for (key, summary) in storage.iter() {
        resources.insert(catalog.display_key(key), summary.total_owned);
    }

    serde_json::to_value(InventoryInfo {
        entity: settlement_entity.to_bits(),
        resources,
    })
    .map_err(|e| BrpError::component_error(e.to_string()))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceSummaryInfo {
    pub resource: String,
    pub total_owned: u32,
    pub fetchable_public: u32,
    pub reserved_or_committed: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StorageSummaryInfo {
    pub entity: u64,
    pub resources: Vec<ResourceSummaryInfo>,
}

fn get_settlement_storage_summary(
    In(_params): In<Option<serde_json::Value>>,
    world: &mut World,
) -> BrpResult {
    let settlement_entity = find_player_settlement(world)?;

    let storage = world
        .get::<SettlementStorageSummary>(settlement_entity)
        .ok_or_else(|| BrpError::entity_not_found(settlement_entity))?;

    let catalog = world.resource::<ResourceCatalog>().clone();
    let mut resources: Vec<ResourceSummaryInfo> = storage
        .iter()
        .map(|(key, summary)| ResourceSummaryInfo {
            resource: catalog.display_key(key),
            total_owned: summary.total_owned,
            fetchable_public: summary.fetchable_public,
            reserved_or_committed: summary.reserved_or_committed,
        })
        .collect();
    resources.sort_by(|a, b| a.resource.cmp(&b.resource));

    serde_json::to_value(StorageSummaryInfo {
        entity: settlement_entity.to_bits(),
        resources,
    })
    .map_err(|e| BrpError::component_error(e.to_string()))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResourceTargetInfo {
    pub resource: String,
    pub target: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResourceTargetsInfo {
    pub entity: u64,
    pub targets: Vec<ResourceTargetInfo>,
}

fn get_resource_targets(
    In(_params): In<Option<serde_json::Value>>,
    world: &mut World,
) -> BrpResult {
    let settlement_entity = find_player_settlement(world)?;

    let targets = world
        .get::<SettlementResourceTargets>(settlement_entity)
        .ok_or_else(|| BrpError::entity_not_found(settlement_entity))?;

    let catalog = world.resource::<ResourceCatalog>().clone();
    let mut entries: Vec<ResourceTargetInfo> = targets
        .iter()
        .map(|(resource, target)| ResourceTargetInfo {
            resource: catalog.display_key(resource),
            target,
        })
        .collect();
    entries.sort_by(|a, b| a.resource.cmp(&b.resource));

    serde_json::to_value(ResourceTargetsInfo {
        entity: settlement_entity.to_bits(),
        targets: entries,
    })
    .map_err(|e| BrpError::component_error(e.to_string()))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkbenchDebugInfo {
    pub entity: u64,
    pub slot: u8,
    pub lifecycle: String,
    pub assigned_recipe: Option<String>,
    pub owner_entity: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkstationDebugInfo {
    pub entity: u64,
    pub worker_slots: u8,
    pub workbench_slots: u8,
    pub input_buffer_capacity: u32,
    pub output_buffer_capacity: u32,
    pub allowed_routes: Vec<String>,
    pub active_workers: u8,
    pub input_buffer_entity: u64,
    pub output_buffer_entity: u64,
    pub workbenches: Vec<WorkbenchDebugInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkstationDebugResult {
    pub workstations: Vec<WorkstationDebugInfo>,
}

fn get_workstation_state(
    In(_params): In<Option<serde_json::Value>>,
    world: &mut World,
) -> BrpResult {
    let settlement_entity = find_player_settlement(world)?;

    let mut workstations: Vec<WorkstationDebugInfo> = Vec::new();

    let mut query = world.query::<(
        Entity,
        &Building,
        &WorkstationCapacity,
        &ActiveWorkstationWorkers,
        &AllowedWorkstationRoutes,
        &WorkstationBufferEntities,
        &WorkstationWorkbenchEntities,
    )>();

    for (entity, building, capacity, active_workers, routes, buffer_entities, workbench_entities) in
        query.iter(world)
    {
        let belongs_to = world.get::<BelongsToSettlement>(entity);
        if belongs_to.map(|b| b.settlement()) != Some(settlement_entity) {
            continue;
        }

        let _building_kind: &str = building.content_id().as_ref();

        let allowed_routes: Vec<String> = routes
            .iter()
            .map(|route| route.as_str().to_string())
            .collect();

        let recipe_catalog: Option<&RecipeCatalog> = world.get_resource::<RecipeCatalog>();

        let mut workbenches: Vec<WorkbenchDebugInfo> = Vec::new();
        for workbench_entity in workbench_entities.iter() {
            let slot: u8 = world
                .get::<WorkstationWorkbenchSlot>(workbench_entity)
                .map(|s: &WorkstationWorkbenchSlot| s.index())
                .unwrap_or(0);
            let lifecycle: String = world
                .get::<WorkstationWorkbenchLifecycle>(workbench_entity)
                .map(|lc: &WorkstationWorkbenchLifecycle| format!("{lc:?}"))
                .unwrap_or_default();
            let assigned_recipe: Option<String> = world
                .get::<WorkstationWorkbenchAssignment>(workbench_entity)
                .and_then(|a: &WorkstationWorkbenchAssignment| {
                    recipe_catalog.map(|rc: &RecipeCatalog| rc.key(a.recipe).to_string())
                });

            workbenches.push(WorkbenchDebugInfo {
                entity: workbench_entity.to_bits(),
                slot,
                lifecycle,
                assigned_recipe,
                owner_entity: entity.to_bits(),
            });
        }

        workbenches.sort_by_key(|wb: &WorkbenchDebugInfo| wb.slot);

        workstations.push(WorkstationDebugInfo {
            entity: entity.to_bits(),
            worker_slots: capacity.worker_slots,
            workbench_slots: capacity.workbench_slots,
            input_buffer_capacity: capacity.input_buffer_capacity,
            output_buffer_capacity: capacity.output_buffer_capacity,
            allowed_routes,
            active_workers: active_workers.0,
            input_buffer_entity: buffer_entities.input().to_bits(),
            output_buffer_entity: buffer_entities.output().to_bits(),
            workbenches,
        });
    }

    serde_json::to_value(WorkstationDebugResult { workstations })
        .map_err(|e| BrpError::component_error(e.to_string()))
}

fn exploration_state_info(world: &World) -> Result<ExplorationStateInfo, BrpError> {
    let exploration = world
        .get_resource::<crate::gameplay::world::WorldExplorationState>()
        .ok_or_else(|| BrpError::component_error("World exploration state is unavailable"))?;
    let mode = world
        .get_resource::<crate::gameplay::world::ExplorationPresentationMode>()
        .copied()
        .unwrap_or_default();

    Ok(ExplorationStateInfo {
        discovered_cells: exploration.discovered_cell_count(),
        total_cells: exploration.total_cell_count(),
        visible_cells: exploration.visible_cell_count(),
        debug_full_vision: matches!(
            mode,
            crate::gameplay::world::ExplorationPresentationMode::DebugFullVision
        ),
    })
}

fn get_exploration_state(
    In(_params): In<Option<serde_json::Value>>,
    world: &mut World,
) -> BrpResult {
    serde_json::to_value(exploration_state_info(world)?)
        .map_err(|e| BrpError::component_error(e.to_string()))
}

fn set_debug_vision(In(params): In<Option<serde_json::Value>>, world: &mut World) -> BrpResult {
    let params = match params {
        Some(p) => p,
        None => return Err(BrpError::component_error("No params provided")),
    };
    let params: SetDebugVisionParams =
        serde_json::from_value(params).map_err(|e| BrpError::component_error(e.to_string()))?;

    {
        let Some(mut mode) =
            world.get_resource_mut::<crate::gameplay::world::ExplorationPresentationMode>()
        else {
            return Err(BrpError::component_error(
                "Exploration presentation mode is unavailable",
            ));
        };
        *mode = if params.enabled {
            crate::gameplay::world::ExplorationPresentationMode::DebugFullVision
        } else {
            crate::gameplay::world::ExplorationPresentationMode::Normal
        };
    }

    serde_json::to_value(exploration_state_info(world)?)
        .map_err(|e| BrpError::component_error(e.to_string()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueueBuildingParams {
    pub building: String,
    pub x: i32,
    pub y: i32,
}

fn queue_building(In(params): In<Option<serde_json::Value>>, world: &mut World) -> BrpResult {
    let params = match params {
        Some(p) => p,
        None => return Err(BrpError::component_error("No params provided")),
    };
    let params: QueueBuildingParams =
        serde_json::from_value(params).map_err(|e| BrpError::component_error(e.to_string()))?;

    let settlement_entity = find_player_settlement(world)?;

    let building_key = BuildingContentId::from(params.building.as_str());

    let mut placement_state = SystemState::<
        crate::gameplay::construction::placement::RuntimeBuildingPlacementContext,
    >::new(world);
    let entity = {
        let mut placement = placement_state.get_mut(world);
        crate::gameplay::construction::placement::place_regular_building_order(
            &mut placement,
            RuntimeBuildingPlacement {
                settlement: settlement_entity,
                building: building_key,
                anchor: GridPosition::new(params.x, params.y),
            },
        )
    }
    .map_err(|error| BrpError::component_error(format!("failed to queue building: {error:?}")))?;
    placement_state.apply(world);
    world
        .run_system_once(crate::gameplay::settlement::queue_placed_construction_sites)
        .map_err(|error| {
            BrpError::component_error(format!(
                "failed to sync settlement build queue after placement: {error:?}"
            ))
        })?;

    serde_json::to_value(entity.to_bits()).map_err(|e| BrpError::component_error(e.to_string()))
}

#[cfg(test)]
mod tests {
    use bevy::remote::RemoteMethods;
    use serde::de::DeserializeOwned;

    use super::*;
    use crate::gameplay::configure_gameplay_schedule;
    use crate::gameplay::construction::ConstructionPlugin;
    use crate::gameplay::construction::components::{
        ConstructionMaterialRequirements, RemainingConstructionWork,
    };
    use crate::gameplay::read_model::hud::HudActionTone;
    use crate::gameplay::read_model::inspection::InspectionContentView;
    use crate::gameplay::read_model::testing::{
        collect_read_model_snapshot_from_world, select_read_model_entity,
    };
    use crate::gameplay::settlement::SettlementPlugin;
    use crate::gameplay::testing::runtime::{
        TestAppBuilder, bootstrapped_gameplay_app, run_fixed_steps, run_update_step,
    };
    use crate::gameplay::ui::testing::UiWorldFixture;
    use crate::gameplay::world::WorldPlugin;

    fn decode_response<T: DeserializeOwned>(value: serde_json::Value) -> T {
        serde_json::from_value(value).unwrap()
    }

    fn assert_error_contains(error: BrpError, expected: &str) {
        let debug = format!("{error:?}");
        assert!(
            debug.contains(expected),
            "expected `{expected}` in remote error\nDebug: {debug}"
        );
    }

    fn settlement_info_from_world(world: &mut World, settlement: Entity) -> SettlementInfo {
        let counts =
            crate::gameplay::settlement::settlement_population_counts_in_world(world, settlement);
        let unlocked_techs = world
            .entity(settlement)
            .get::<SettlementUnlockState>()
            .map(|unlocks| {
                unlocks
                    .iter()
                    .map(|unlock| unlock.as_ref().to_string())
                    .collect()
            })
            .unwrap_or_default();
        let queued_buildings = world
            .entity(settlement)
            .get::<SettlementBuildQueue>()
            .map(|queue| {
                queue
                    .iter()
                    .map(|entry| entry.building.as_str().to_string())
                    .collect()
            })
            .unwrap_or_default();

        SettlementInfo {
            entity: settlement.to_bits(),
            adults: counts.adults,
            children: counts.children,
            unlocked_techs,
            queued_buildings,
        }
    }

    fn inventory_info_from_world(world: &World, settlement: Entity) -> InventoryInfo {
        let storage = world.get::<SettlementStorageSummary>(settlement).unwrap();
        let catalog = world.resource::<ResourceCatalog>();
        let resources = storage
            .iter()
            .map(|(key, summary)| (catalog.display_key(key), summary.total_owned))
            .collect();

        InventoryInfo {
            entity: settlement.to_bits(),
            resources,
        }
    }

    fn set_exploration_fixture(
        world: &mut World,
        dimensions: UVec2,
        discovered: &[GridPosition],
        visible: &[GridPosition],
    ) {
        let mut exploration = world.resource_mut::<crate::gameplay::world::WorldExplorationState>();
        exploration.initialize_map(dimensions);
        for position in discovered {
            exploration.set_cell_discovered(*position);
        }
        for position in visible {
            exploration.set_cell_visible(*position);
        }
    }

    fn first_locked_unlock(world: &World, settlement: Entity) -> Unlock {
        let unlock_state = world
            .entity(settlement)
            .get::<SettlementUnlockState>()
            .unwrap();
        all_unlock_ids()
            .find(|unlock| !unlock_state.is_unlocked(unlock))
            .expect("bootstrapped settlement should leave at least one unlock locked")
    }

    fn registered_method_names(remote_methods: &RemoteMethods) -> Vec<String> {
        let mut methods = remote_methods.methods();
        methods.sort_unstable();
        methods
    }

    fn expected_custom_method_names() -> Vec<String> {
        let mut methods = CUSTOM_REMOTE_METHOD_NAMES
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>();
        methods.sort_unstable();
        methods
    }

    fn complete_site(world: &mut World, site: Entity) {
        let requirements = world
            .get::<ConstructionMaterialRequirements>(site)
            .cloned()
            .expect("construction sites should expose material requirements");
        let mut inventory = Inventory::default();
        for cost in requirements.iter() {
            inventory.add_stable(cost.resource, cost.amount);
        }
        *world
            .get_mut::<Inventory>(site)
            .expect("construction sites should expose inventory") = inventory;
        *world
            .get_mut::<RemainingConstructionWork>(site)
            .expect("construction sites should expose remaining work") =
            RemainingConstructionWork(0);
    }

    #[test]
    fn get_settlement_reports_bootstrapped_player_state() {
        let mut app = bootstrapped_gameplay_app();
        let settlement = find_player_settlement(app.world_mut()).unwrap();

        let response = get_settlement(In(None), app.world_mut()).unwrap();
        let info: SettlementInfo = decode_response(response);

        assert_eq!(
            info,
            settlement_info_from_world(app.world_mut(), settlement)
        );
    }

    #[test]
    fn get_settlement_returns_error_without_player_settlement() {
        let mut app = App::new();

        let error = get_settlement(In(None), app.world_mut()).unwrap_err();

        assert_error_contains(error, "No player settlement found");
    }

    #[test]
    fn get_inventory_reports_bootstrapped_storage_summary() {
        let mut app = bootstrapped_gameplay_app();
        let settlement = find_player_settlement(app.world_mut()).unwrap();

        let response = get_inventory(In(None), app.world_mut()).unwrap();
        let info: InventoryInfo = decode_response(response);

        assert_eq!(info, inventory_info_from_world(app.world(), settlement));
    }

    #[test]
    fn get_inventory_returns_error_without_player_settlement() {
        let mut app = App::new();

        let error = get_inventory(In(None), app.world_mut()).unwrap_err();

        assert_error_contains(error, "No player settlement found");
    }

    #[test]
    fn register_remote_methods_keeps_the_custom_method_set_explicit() {
        assert_eq!(expected_custom_method_names(), {
            let mut methods = remote_method_registrations()
                .iter()
                .map(|(name, _handler)| (*name).to_string())
                .collect::<Vec<_>>();
            methods.sort_unstable();
            methods
        });

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_plugins(register_remote_methods(RemotePlugin::default()));

        let methods = registered_method_names(app.world().resource::<RemoteMethods>());
        for method in expected_custom_method_names() {
            assert!(
                methods.iter().any(|candidate| candidate == &method),
                "remote app should register `{method}`; registered methods: {methods:?}"
            );
        }
    }

    #[test]
    fn get_exploration_state_reports_progress_and_debug_mode() {
        let mut app = bootstrapped_gameplay_app();
        set_exploration_fixture(
            app.world_mut(),
            UVec2::new(4, 3),
            &[GridPosition::new(1, 1), GridPosition::new(2, 1)],
            &[GridPosition::new(1, 1)],
        );
        *app.world_mut()
            .resource_mut::<crate::gameplay::world::ExplorationPresentationMode>() =
            crate::gameplay::world::ExplorationPresentationMode::DebugFullVision;

        let info: ExplorationStateInfo =
            decode_response(get_exploration_state(In(None), app.world_mut()).unwrap());

        assert_eq!(
            info,
            ExplorationStateInfo {
                discovered_cells: 2,
                total_cells: 12,
                visible_cells: 1,
                debug_full_vision: true,
            }
        );
    }

    #[test]
    fn set_debug_vision_only_changes_the_presentation_mode() {
        let mut app = bootstrapped_gameplay_app();
        set_exploration_fixture(
            app.world_mut(),
            UVec2::new(5, 4),
            &[GridPosition::new(0, 0), GridPosition::new(1, 0)],
            &[GridPosition::new(1, 0)],
        );

        let expected_counts = ExplorationStateInfo {
            discovered_cells: 2,
            total_cells: 20,
            visible_cells: 1,
            debug_full_vision: false,
        };
        let before_revisions = {
            let exploration = app
                .world()
                .resource::<crate::gameplay::world::WorldExplorationState>();
            (
                exploration.discovered_revision(),
                exploration.visible_revision(),
            )
        };

        let enabled: ExplorationStateInfo = decode_response(
            set_debug_vision(
                In(Some(serde_json::json!({
                    "enabled": true,
                }))),
                app.world_mut(),
            )
            .unwrap(),
        );
        assert_eq!(
            enabled,
            ExplorationStateInfo {
                debug_full_vision: true,
                ..expected_counts
            }
        );
        assert_eq!(
            *app.world()
                .resource::<crate::gameplay::world::ExplorationPresentationMode>(),
            crate::gameplay::world::ExplorationPresentationMode::DebugFullVision
        );
        let enabled_revisions = {
            let exploration = app
                .world()
                .resource::<crate::gameplay::world::WorldExplorationState>();
            (
                exploration.discovered_revision(),
                exploration.visible_revision(),
            )
        };
        assert_eq!(enabled_revisions, before_revisions);

        let disabled: ExplorationStateInfo = decode_response(
            set_debug_vision(
                In(Some(serde_json::json!({
                    "enabled": false,
                }))),
                app.world_mut(),
            )
            .unwrap(),
        );
        assert_eq!(disabled, expected_counts);
        assert_eq!(
            *app.world()
                .resource::<crate::gameplay::world::ExplorationPresentationMode>(),
            crate::gameplay::world::ExplorationPresentationMode::Normal
        );
        let disabled_revisions = {
            let exploration = app
                .world()
                .resource::<crate::gameplay::world::WorldExplorationState>();
            (
                exploration.discovered_revision(),
                exploration.visible_revision(),
            )
        };
        assert_eq!(disabled_revisions, before_revisions);
    }

    #[test]
    fn queue_building_uses_runtime_placement_side_effects() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        configure_gameplay_schedule(&mut app);
        app.add_plugins((WorldPlugin, SettlementPlugin, ConstructionPlugin));

        run_update_step(&mut app);
        let settlement = find_player_settlement(app.world_mut()).unwrap();
        app.world_mut()
            .get_mut::<SettlementUnlockState>(settlement)
            .unwrap()
            .unlock(STORAGE);

        let response = queue_building(
            In(Some(serde_json::json!({
                "building": "storage_hut",
                "x": 14,
                "y": 10
            }))),
            app.world_mut(),
        )
        .unwrap();

        let site_bits: u64 = serde_json::from_value(response).unwrap();
        let site = Entity::from_bits(site_bits);

        assert_eq!(
            app.world().get::<ConstructionTarget>(site),
            Some(&ConstructionTarget(
                crate::gameplay::construction::prelude::BuildingContentId::from("storage_hut")
            ))
        );
        assert!(
            app.world()
                .get::<SettlementBuildQueue>(settlement)
                .unwrap()
                .iter()
                .any(|entry| entry.building
                    == crate::gameplay::construction::prelude::BuildingContentId::from(
                        "storage_hut"
                    )
                    && entry.site == site)
        );

        let navigation = app
            .world_mut()
            .query_filtered::<&NavigationGrid, With<WorldMap>>()
            .single(app.world_mut())
            .unwrap();
        assert_eq!(
            navigation.get(GridPosition::new(14, 10)),
            Some(TerrainCell::Blocked(NavigationBlocker::ConstructionSite))
        );

        let settlement_info: SettlementInfo =
            decode_response(get_settlement(In(None), app.world_mut()).unwrap());
        assert!(
            settlement_info
                .queued_buildings
                .iter()
                .any(|building| building == "storage_hut")
        );
    }

    #[test]
    fn remote_unlock_and_building_actions_refresh_hud_and_inspection_views() {
        let mut app = bootstrapped_gameplay_app();
        let settlement = find_player_settlement(app.world_mut()).unwrap();

        let before = collect_read_model_snapshot_from_world(app.world_mut());
        assert_eq!(
            before
                .frame
                .hud
                .management
                .action(&management_build_action_id(
                    &crate::gameplay::construction::prelude::BuildingContentId::from(
                        "crafters_hut"
                    )
                ))
                .expect("bootstrapped HUD should expose the crafter hut card")
                .tone,
            HudActionTone::Disabled
        );

        let unlocked: bool = decode_response(
            unlock_tech(
                In(Some(serde_json::json!({
                    "tech": PRIMITIVE_CRAFTING.as_str(),
                }))),
                app.world_mut(),
            )
            .unwrap(),
        );
        assert!(unlocked);

        let after_unlock = collect_read_model_snapshot_from_world(app.world_mut());
        assert_eq!(
            after_unlock.frame.diagnostics.unlock_count,
            Some(
                before
                    .frame
                    .diagnostics
                    .unlock_count
                    .expect("bootstrapped app should surface unlock counts")
                    + 1
            )
        );
        assert_ne!(
            after_unlock
                .frame
                .hud
                .management
                .action(&management_build_action_id(
                    &crate::gameplay::construction::prelude::BuildingContentId::from(
                        "crafters_hut"
                    )
                ))
                .expect("remote unlocks should refresh the crafter hut card")
                .tone,
            HudActionTone::Disabled
        );
        let mut storage_unlocks = app
            .world_mut()
            .get_mut::<SettlementUnlockState>(settlement)
            .unwrap();
        let _ = apply_unlock(&mut storage_unlocks, STORAGE);
        drop(storage_unlocks);

        let site_bits: u64 = decode_response(
            queue_building(
                In(Some(serde_json::json!({
                    "building": "storage_hut",
                    "x": 14,
                    "y": 10
                }))),
                app.world_mut(),
            )
            .unwrap(),
        );
        let site = Entity::from_bits(site_bits);
        run_update_step(&mut app);

        select_read_model_entity(app.world_mut(), Some(site));
        let site_snapshot = collect_read_model_snapshot_from_world(app.world_mut());
        let structure = site_snapshot
            .selected_structure
            .as_ref()
            .expect("remote queued site should project through the selected structure path");
        assert_eq!(
            structure.kind(),
            &crate::gameplay::construction::prelude::BuildingContentId::from("storage_hut")
        );
        assert!(structure.construction_site().is_some());
        let InspectionContentView::ConstructionSite(site_view) = &site_snapshot.inspection_content
        else {
            panic!("remote queued site should surface construction-site inspection content");
        };
        assert_eq!(
            site_view.target,
            crate::gameplay::construction::prelude::BuildingContentId::from("storage_hut")
        );

        complete_site(app.world_mut(), site);
        run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);
        for _ in 0..3 {
            run_update_step(&mut app);
        }

        let building_snapshot = collect_read_model_snapshot_from_world(app.world_mut());
        let structure = building_snapshot.selected_structure.as_ref().expect(
            "promoted remote site should keep projecting through the selected structure path",
        );
        assert_eq!(
            structure.kind(),
            &crate::gameplay::construction::prelude::BuildingContentId::from("storage_hut")
        );
        assert!(
            structure
                .building()
                .expect("remote-promoted site should project as a building")
                .storage
                .is_some()
        );
        let InspectionContentView::Building(building_view) = &building_snapshot.inspection_content
        else {
            panic!("remote-promoted site should surface building inspection content");
        };
        assert_eq!(
            building_view.kind,
            crate::gameplay::construction::prelude::BuildingContentId::from("storage_hut")
        );
        assert!(building_view.storage.is_some());
    }

    #[test]
    fn remote_snapshot_contract_exposes_unattended_workbench_state() {
        let mut fixture = UiWorldFixture::new();
        let settlement = fixture.settlement();
        let building = fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("drying_rack"),
            GridPosition::new(0, 0),
        );
        fixture.world_mut().entity_mut(building).insert(
            crate::gameplay::construction::workstation::WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 2,
                input_buffer_capacity: 6,
                output_buffer_capacity: 4,
            },
        );
        crate::gameplay::construction::install_workstation_storage_entities(
            fixture.world_mut(),
            building,
            Some(BelongsToSettlement(settlement)),
            crate::gameplay::construction::workstation::WorkstationBuffers::default(),
            Vec::<crate::gameplay::construction::workstation::WorkstationWorkbenchState>::new(),
        );
        let workbenches = crate::gameplay::construction::workstation_workbench_entities(
            fixture.world(),
            building,
        )
        .expect("drying rack should own workbenches")
        .iter()
        .collect::<Vec<_>>();
        {
            let world = fixture.world_mut();
            let buffers =
                crate::gameplay::construction::workstation_buffer_entities(world, building)
                    .expect("drying rack should own workstation buffers");
            world
                .entity_mut(buffers.output())
                .get_mut::<Inventory>()
                .unwrap()
                .add_stable(test_id("dried_meat"), 2);
            world.entity_mut(workbenches[0]).insert((
                crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::PassiveProcessing,
                crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::DRY_FISH,
                },
                Inventory::default(),
                crate::gameplay::construction::workstation::UnattendedRecipeProcess::new(
                    crate::gameplay::crafting::DRY_FISH,
                    GameTimer::new(GameTimeDuration::from_hours(3))
                        .with_elapsed(GameTimeDuration::from_hours(1)),
                    [ResourceAmount::new(test_id("dried_fish"), 1)],
                ),
            ));
            world.entity_mut(workbenches[1]).insert((
                crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::ReadyToUnload,
                crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::DRY_FISH,
                },
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("dried_fish"), 1);
                    inventory
                },
                crate::gameplay::construction::workstation::UnattendedRecipeProcess::new(
                    crate::gameplay::crafting::DRY_FISH,
                    GameTimer::new(GameTimeDuration::from_hours(3))
                        .with_elapsed(GameTimeDuration::from_hours(3)),
                    [ResourceAmount::new(test_id("dried_fish"), 1)],
                ),
            ));
        }
        select_read_model_entity(fixture.world_mut(), Some(building));

        let snapshot = collect_read_model_snapshot_from_world(fixture.world_mut());
        let structure_workstation = snapshot
            .selected_structure
            .as_ref()
            .expect("selected drying rack should project a structure view")
            .building()
            .expect("selected drying rack should project a building view")
            .workstation
            .as_ref()
            .expect("selected drying rack should project a workstation view");
        let InspectionContentView::Building(building_view) = &snapshot.inspection_content else {
            panic!("selected drying rack should surface building inspection content");
        };

        assert_eq!(
            structure_workstation
                .output_buffer
                .amount(test_id("dried_meat")),
            2
        );
        assert_eq!(structure_workstation.workbenches, building_view.workbenches);
        assert!(structure_workstation.workbenches.iter().any(|workbench| {
            workbench.lifecycle
                == crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::PassiveProcessing
                && workbench.passive_progress
                    == Some(
                        crate::gameplay::read_model::inspection::WorkstationPassiveProgressView {
                            elapsed: GameTimeDuration::from_hours(1),
                            required: GameTimeDuration::from_hours(3),
                        },
                    )
        }));
        assert!(structure_workstation.workbenches.iter().any(|workbench| {
            workbench.lifecycle
                == crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::ReadyToUnload
                && workbench.completed_outputs
                    == vec![crate::gameplay::read_model::inspection::ResourceAmountView {
                        resource: test_id("dried_fish"),
                        amount: 1,
                    }]
        }));
    }

    #[test]
    fn queue_building_returns_error_when_params_are_missing() {
        let mut app = bootstrapped_gameplay_app();

        let error = queue_building(In(None), app.world_mut()).unwrap_err();

        assert_error_contains(error, "No params provided");
    }

    #[test]
    fn queue_building_returns_error_for_unknown_building_ids() {
        let mut app = bootstrapped_gameplay_app();

        let error = queue_building(
            In(Some(serde_json::json!({
                "building": "bogus_building",
                "x": 14,
                "y": 10
            }))),
            app.world_mut(),
        )
        .unwrap_err();

        assert_error_contains(error, "UnknownBuilding");
    }

    #[test]
    fn queue_building_returns_error_for_locked_building_ids() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        configure_gameplay_schedule(&mut app);
        app.add_plugins((WorldPlugin, SettlementPlugin, ConstructionPlugin));

        run_update_step(&mut app);

        let error = queue_building(
            In(Some(serde_json::json!({
                "building": "storage_hut",
                "x": 14,
                "y": 10
            }))),
            app.world_mut(),
        )
        .unwrap_err();

        assert_error_contains(error, "LockedForSettlement");
    }

    #[test]
    fn queue_building_returns_error_for_malformed_payloads() {
        let mut app = bootstrapped_gameplay_app();

        let error = queue_building(
            In(Some(serde_json::json!({
                "building": "storage_hut",
                "x": "east",
                "y": 10
            }))),
            app.world_mut(),
        )
        .unwrap_err();

        assert_error_contains(error, "invalid type");
    }

    #[test]
    fn set_debug_vision_returns_error_when_params_are_missing() {
        let mut app = bootstrapped_gameplay_app();

        let error = set_debug_vision(In(None), app.world_mut()).unwrap_err();

        assert_error_contains(error, "No params provided");
    }

    #[test]
    fn set_debug_vision_returns_error_for_malformed_payloads() {
        let mut app = bootstrapped_gameplay_app();

        let error = set_debug_vision(
            In(Some(serde_json::json!({
                "enabled": "yes",
            }))),
            app.world_mut(),
        )
        .unwrap_err();

        assert_error_contains(error, "invalid type");
    }

    #[test]
    fn unlock_tech_is_idempotent_and_immediately_visible_through_get_settlement() {
        let mut app = bootstrapped_gameplay_app();
        let settlement = find_player_settlement(app.world_mut()).unwrap();
        let unlock = first_locked_unlock(app.world(), settlement);

        let first_result: bool = decode_response(
            unlock_tech(
                In(Some(serde_json::json!({
                    "tech": unlock.as_str(),
                }))),
                app.world_mut(),
            )
            .unwrap(),
        );
        assert!(first_result);

        let settlement_info: SettlementInfo =
            decode_response(get_settlement(In(None), app.world_mut()).unwrap());
        assert!(
            settlement_info
                .unlocked_techs
                .iter()
                .any(|tech| tech == unlock.as_str())
        );

        let second_result: bool = decode_response(
            unlock_tech(
                In(Some(serde_json::json!({
                    "tech": unlock.as_str(),
                }))),
                app.world_mut(),
            )
            .unwrap(),
        );
        assert!(!second_result);
    }

    #[test]
    fn unlock_tech_returns_error_when_params_are_missing() {
        let mut app = bootstrapped_gameplay_app();

        let error = unlock_tech(In(None), app.world_mut()).unwrap_err();

        assert_error_contains(error, "No params provided");
    }

    #[test]
    fn unlock_tech_returns_error_for_unknown_unlock_ids() {
        let mut app = bootstrapped_gameplay_app();

        let error = unlock_tech(
            In(Some(serde_json::json!({
                "tech": "bogus_unlock",
            }))),
            app.world_mut(),
        )
        .unwrap_err();

        assert_error_contains(error, "unknown tech");
    }

    #[test]
    fn unlock_tech_returns_error_for_malformed_payloads() {
        let mut app = bootstrapped_gameplay_app();

        let error = unlock_tech(
            In(Some(serde_json::json!({
                "tech": 7,
            }))),
            app.world_mut(),
        )
        .unwrap_err();

        assert_error_contains(error, "invalid type");
    }

    #[test]
    fn advance_time_updates_the_time_resource() {
        let mut app = bootstrapped_gameplay_app();
        let before = app.world().resource::<Time>().elapsed();

        let result: bool = decode_response(
            advance_time(
                In(Some(serde_json::json!({
                    "seconds": 2.5,
                }))),
                app.world_mut(),
            )
            .unwrap(),
        );

        assert!(result);
        assert_eq!(
            app.world().resource::<Time>().elapsed(),
            before + std::time::Duration::from_secs_f64(2.5)
        );
    }

    #[test]
    fn advance_time_returns_error_when_params_are_missing() {
        let mut app = bootstrapped_gameplay_app();

        let error = advance_time(In(None), app.world_mut()).unwrap_err();

        assert_error_contains(error, "No params provided");
    }

    #[test]
    fn advance_time_returns_error_for_malformed_payloads() {
        let mut app = bootstrapped_gameplay_app();

        let error = advance_time(
            In(Some(serde_json::json!({
                "seconds": "soon",
            }))),
            app.world_mut(),
        )
        .unwrap_err();

        assert_error_contains(error, "invalid type");
    }

    #[test]
    fn advance_time_returns_error_for_negative_seconds() {
        let mut app = bootstrapped_gameplay_app();

        let error = advance_time(
            In(Some(serde_json::json!({
                "seconds": -1.0,
            }))),
            app.world_mut(),
        )
        .unwrap_err();

        assert_error_contains(error, "non-negative finite number");
    }

    #[test]
    fn remote_handlers_support_a_stateful_management_flow() {
        let mut app = bootstrapped_gameplay_app();
        let settlement = find_player_settlement(app.world_mut()).unwrap();
        let unlock = first_locked_unlock(app.world(), settlement);

        let before_settlement: SettlementInfo =
            decode_response(get_settlement(In(None), app.world_mut()).unwrap());
        assert!(
            before_settlement
                .unlocked_techs
                .iter()
                .all(|tech| tech != unlock.as_str())
        );

        let unlocked: bool = decode_response(
            unlock_tech(
                In(Some(serde_json::json!({
                    "tech": unlock.as_str(),
                }))),
                app.world_mut(),
            )
            .unwrap(),
        );
        assert!(unlocked);
        let mut storage_unlocks = app
            .world_mut()
            .get_mut::<SettlementUnlockState>(settlement)
            .unwrap();
        let _ = apply_unlock(&mut storage_unlocks, STORAGE);
        drop(storage_unlocks);

        let queued_site_bits: u64 = decode_response(
            queue_building(
                In(Some(serde_json::json!({
                    "building": "storage_hut",
                    "x": 14,
                    "y": 10
                }))),
                app.world_mut(),
            )
            .unwrap(),
        );
        assert!(
            app.world()
                .entities()
                .contains(Entity::from_bits(queued_site_bits))
        );

        let advanced: bool = decode_response(
            advance_time(
                In(Some(serde_json::json!({
                    "seconds": 2.5,
                }))),
                app.world_mut(),
            )
            .unwrap(),
        );
        assert!(advanced);

        let after_settlement: SettlementInfo =
            decode_response(get_settlement(In(None), app.world_mut()).unwrap());
        let inventory: InventoryInfo =
            decode_response(get_inventory(In(None), app.world_mut()).unwrap());

        assert!(
            after_settlement
                .unlocked_techs
                .iter()
                .any(|tech| tech == unlock.as_str()),
            "unlock_tech should be visible through get_settlement: {after_settlement:?}"
        );
        assert!(
            after_settlement
                .queued_buildings
                .iter()
                .any(|building| building == "storage_hut"),
            "queue_building should be visible through get_settlement: {after_settlement:?}"
        );
        assert_eq!(
            inventory,
            inventory_info_from_world(app.world(), settlement)
        );
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct UnlockTechParams {
    pub tech: String,
}

fn unlock_tech(In(params): In<Option<serde_json::Value>>, world: &mut World) -> BrpResult {
    let params = match params {
        Some(p) => p,
        None => return Err(BrpError::component_error("No params provided")),
    };
    let params: UnlockTechParams =
        serde_json::from_value(params).map_err(|e| BrpError::component_error(e.to_string()))?;

    let settlement_entity = find_player_settlement(world)?;

    let unlock = default_unlock_catalog()
        .resolve(&params.tech)
        .map_err(|error| BrpError::component_error(format!("unknown tech: {error}")))?;

    let mut entity_mut = world.entity_mut(settlement_entity);
    let mut unlock_state = entity_mut
        .get_mut::<SettlementUnlockState>()
        .ok_or_else(|| BrpError::entity_not_found(settlement_entity))?;

    let already_unlocked = unlock_state.is_unlocked(&unlock);
    if !already_unlocked {
        unlock_state.unlock(unlock);
    }

    serde_json::to_value(!already_unlocked).map_err(|e| BrpError::component_error(e.to_string()))
}

#[derive(Debug, Clone, Deserialize)]
pub struct AdvanceTimeParams {
    pub seconds: f64,
}

fn advance_time(In(params): In<Option<serde_json::Value>>, world: &mut World) -> BrpResult {
    let params = match params {
        Some(p) => p,
        None => return Err(BrpError::component_error("No params provided")),
    };
    let params: AdvanceTimeParams =
        serde_json::from_value(params).map_err(|e| BrpError::component_error(e.to_string()))?;
    if !params.seconds.is_finite() || params.seconds < 0.0 {
        return Err(BrpError::component_error(
            "seconds must be a non-negative finite number",
        ));
    }

    let mut time = world.resource_mut::<Time>();
    time.advance_by(std::time::Duration::from_secs_f64(params.seconds));

    serde_json::to_value(true).map_err(|e| BrpError::component_error(e.to_string()))
}
