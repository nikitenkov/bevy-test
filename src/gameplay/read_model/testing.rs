#[cfg(test)]
use super::diagnostics::SettlementAlertKind;
use super::diagnostics::{
    SettlementDiagnosticsQueries, SettlementDiagnosticsSnapshot,
    collect_settlement_diagnostics_snapshot,
};
#[cfg(test)]
use super::hud::HudActionTone;
#[cfg(test)]
use super::inspection::SettlementOverviewAttentionView;
use super::inspection::{
    InspectionContentView, InspectionProjectionQueries, collect_inspection_content_view,
};
use super::naming::EntityNamingQueries;
use super::{
    StructureViewContext, UiFrameReadModel, UiFrameReadModelQueries, collect_ui_frame_read_model,
};
#[cfg(test)]
use crate::gameplay::construction::components::{
    ConstructionMaterialRequirements, PublicStorageCapacity, RemainingConstructionWork,
};
#[cfg(test)]
use crate::gameplay::construction::prelude::ConstructionSite;
#[cfg(test)]
use crate::gameplay::economy::{Inventory, StorageAccess, test_id};
#[cfg(test)]
use crate::gameplay::presentation::support::InspectableEntity;
#[cfg(test)]
use crate::gameplay::settlement::{BelongsToSettlement, ResourceSummary};
#[cfg(test)]
use crate::gameplay::testing::runtime::{
    TestAppBuilder, bootstrapped_gameplay_app, run_fixed_steps, run_update_steps,
};
use crate::gameplay::ui::UiState;
#[cfg(test)]
use crate::gameplay::ui::testing::UiWorldFixture;
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub struct ReadModelSnapshot {
    pub frame: UiFrameReadModel,
    pub inspection_content: InspectionContentView,
    pub selected_structure: Option<StructureViewContext>,
}

fn ensure_read_model_test_bootstrap(world: &mut World) {
    crate::gameplay::catalog::install_gameplay_catalogs(world)
        .expect("read-model testing helpers should bootstrap gameplay catalogs");
    world.init_resource::<crate::gameplay::ai::NeedCatalog>();
    world.init_resource::<WildlifeSpeciesRegistry>();
    crate::gameplay::ui::install_ui_runtime_environment(world);
    crate::gameplay::ui::install_ui_authored_data(world).expect(
        "read-model testing helpers should install UI authored data through the shared bootstrap",
    );
    world.init_resource::<UiState>();
    world.init_resource::<crate::gameplay::ui::ManagementPanelState>();
}

pub fn collect_ui_frame_read_model_from_world(world: &mut World) -> UiFrameReadModel {
    ensure_read_model_test_bootstrap(world);
    let mut system_state = SystemState::<UiFrameReadModelQueries>::new(world);
    let queries = system_state.get(world);
    collect_ui_frame_read_model(&queries)
}

pub fn collect_settlement_diagnostics_snapshot_from_world(
    world: &mut World,
    settlement: Option<Entity>,
) -> SettlementDiagnosticsSnapshot {
    if !world.contains_resource::<ResourceCatalog>() {
        ensure_read_model_test_bootstrap(world);
    } else {
        if !world.contains_resource::<crate::gameplay::ai::NeedCatalog>() {
            world.init_resource::<crate::gameplay::ai::NeedCatalog>();
        }
        if !world.contains_resource::<ResourceTaxonomyQueryService>() {
            world.insert_resource(
                crate::gameplay::catalog::default_resource_taxonomy_query_service().clone(),
            );
        }
    }
    let mut system_state = SystemState::<SettlementDiagnosticsQueries>::new(world);
    let queries = system_state.get(world);
    collect_settlement_diagnostics_snapshot(&queries, settlement)
}

pub fn with_entity_naming_queries<T>(
    world: &mut World,
    read: impl for<'w, 's> FnOnce(&EntityNamingQueries<'w, 's>) -> T,
) -> T {
    ensure_read_model_test_bootstrap(world);
    let mut system_state = SystemState::<EntityNamingQueries>::new(world);
    let queries = system_state.get(world);
    read(&queries)
}

pub fn with_inspection_projection_queries<T>(
    world: &mut World,
    read: impl for<'w, 's> FnOnce(&InspectionProjectionQueries<'w, 's>) -> T,
) -> T {
    let frame = collect_ui_frame_read_model_from_world(world);
    world.insert_resource(frame);
    let mut system_state = SystemState::<InspectionProjectionQueries>::new(world);
    let queries = system_state.get(world);
    read(&queries)
}

pub fn collect_read_model_snapshot_from_world(world: &mut World) -> ReadModelSnapshot {
    let frame = collect_ui_frame_read_model_from_world(world);
    let selected_entity = frame.selected_inspection.selected_entity();
    let selected_inspectable = frame.selected_inspection.selected_inspectable();
    world.insert_resource(frame.clone());

    let mut system_state = SystemState::<InspectionProjectionQueries>::new(world);
    let queries = system_state.get(world);
    let inspection_content =
        collect_inspection_content_view(&queries, &frame.diagnostics, selected_inspectable);
    let selected_structure =
        selected_entity.and_then(|entity| queries.collect_structure_view_context(entity));

    ReadModelSnapshot {
        frame,
        inspection_content,
        selected_structure,
    }
}

pub fn select_read_model_entity(world: &mut World, entity: Option<Entity>) {
    ensure_read_model_test_bootstrap(world);
    world.resource_mut::<UiState>().selected_entity = entity;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn berries() -> ResourceId {
        test_id("berries")
    }

    fn sticks() -> ResourceId {
        test_id("sticks")
    }

    fn spawn_public_storage(
        world: &mut World,
        settlement: Entity,
        inventory: Inventory,
        capacity: u32,
    ) -> Entity {
        world
            .spawn((
                BelongsToSettlement(settlement),
                inventory,
                StorageAccess::Public,
                PublicStorageCapacity(capacity),
            ))
            .id()
    }

    fn single_site(world: &mut World) -> Entity {
        world
            .query_filtered::<Entity, With<ConstructionSite>>()
            .single(world)
            .expect("bootstrapped gameplay app should expose a starter construction site")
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
    fn snapshot_refreshes_unlock_targets_and_build_actions() {
        let mut fixture = UiWorldFixture::new();
        let before = collect_read_model_snapshot_from_world(fixture.world_mut());

        assert!(matches!(
            before.inspection_content,
            InspectionContentView::SettlementOverview(_)
        ));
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
                .expect("fixture frame should expose crafter build action")
                .tone,
            HudActionTone::Disabled
        );

        fixture
            .unlock(PRIMITIVE_CRAFTING)
            .target(sticks(), 55)
            .stock_summary(
                sticks(),
                ResourceSummary {
                    total_owned: 13,
                    fetchable_public: 8,
                    reserved_or_committed: 2,
                },
            );

        let after = collect_read_model_snapshot_from_world(fixture.world_mut());

        assert_eq!(
            after.frame.diagnostics.unlock_count,
            Some(
                before
                    .frame
                    .diagnostics
                    .unlock_count
                    .expect("fixture diagnostics should expose unlock counts")
                    + 1
            )
        );
        assert_eq!(
            after
                .frame
                .hud
                .management
                .resource_target_value_text(sticks()),
            "55"
        );
        assert!(after.frame.diagnostics.stock.iter().any(|entry| {
            entry.resource == sticks() && entry.owned == 13 && entry.fetchable_public == 8
        }));
        assert_ne!(
            after
                .frame
                .hud
                .management
                .action(&management_build_action_id(
                    &crate::gameplay::construction::prelude::BuildingContentId::from(
                        "crafters_hut"
                    )
                ))
                .expect("primitive crafting should expose crafter build action")
                .tone,
            HudActionTone::Disabled
        );
    }

    #[test]
    fn snapshot_refreshes_overview_attention_when_food_alerts_change() {
        let mut fixture = UiWorldFixture::new();
        let settlement = fixture.settlement();
        let mut healthy_inventory = Inventory::default();
        healthy_inventory.add_stable(berries(), 3);
        let storage = spawn_public_storage(fixture.world_mut(), settlement, healthy_inventory, 10);
        fixture.stock(berries(), 3, 3);

        let healthy = collect_read_model_snapshot_from_world(fixture.world_mut());

        assert!(healthy.frame.diagnostics.alerts.is_empty());
        let InspectionContentView::SettlementOverview(healthy_overview) =
            &healthy.inspection_content
        else {
            panic!("unselected snapshot should project the settlement overview");
        };
        assert_eq!(
            healthy_overview.attention,
            SettlementOverviewAttentionView::Stable
        );

        *fixture
            .world_mut()
            .get_mut::<Inventory>(storage)
            .expect("public storage should stay alive") = Inventory::default();
        fixture.stock(berries(), 0, 0);

        let hungry = collect_read_model_snapshot_from_world(fixture.world_mut());

        assert!(
            hungry
                .frame
                .diagnostics
                .alerts
                .iter()
                .any(|alert| { alert.kind == SettlementAlertKind::NoReadyFood })
        );
        let InspectionContentView::SettlementOverview(hungry_overview) = &hungry.inspection_content
        else {
            panic!("unselected snapshot should project the settlement overview");
        };
        assert!(matches!(
            &hungry_overview.attention,
            SettlementOverviewAttentionView::Alert(alert)
                if alert.kind == SettlementAlertKind::NoReadyFood
        ));
    }

    #[test]
    fn snapshot_refreshes_selected_site_into_building_after_live_promotion() {
        let mut app = bootstrapped_gameplay_app();
        let site = single_site(app.world_mut());
        select_read_model_entity(app.world_mut(), Some(site));
        let kind = app
            .world()
            .get::<crate::gameplay::construction::prelude::ConstructionTarget>(site)
            .expect("starter site should expose its building target")
            .0
            .clone();

        let before = collect_read_model_snapshot_from_world(app.world_mut());

        assert_eq!(
            before.frame.selected_inspection.selected_entity(),
            Some(site)
        );
        assert_eq!(
            before.frame.selected_inspection.selected_inspectable(),
            Some(InspectableEntity::ConstructionSite(site))
        );
        assert!(matches!(
            before.inspection_content,
            InspectionContentView::ConstructionSite(_)
        ));
        assert_eq!(
            before
                .selected_structure
                .as_ref()
                .expect("selected site should project a structure view")
                .kind(),
            &kind
        );
        assert!(
            before
                .selected_structure
                .as_ref()
                .expect("selected site should project a structure view")
                .construction_site()
                .is_some()
        );

        complete_site(app.world_mut(), site);
        run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);
        run_update_steps(&mut app, 1);

        let after = collect_read_model_snapshot_from_world(app.world_mut());

        assert!(app.world().get::<Building>(site).is_some());
        assert!(app.world().get::<ConstructionSite>(site).is_none());
        assert_eq!(
            after.frame.selected_inspection.selected_entity(),
            Some(site)
        );
        assert_eq!(
            after.frame.selected_inspection.selected_inspectable(),
            Some(InspectableEntity::Building(site))
        );
        assert!(matches!(
            after.inspection_content,
            InspectionContentView::Building(_)
        ));
        assert_eq!(
            after
                .selected_structure
                .as_ref()
                .expect("promoted building should project a structure view")
                .kind(),
            &kind
        );
        assert!(
            after
                .selected_structure
                .as_ref()
                .expect("promoted building should project a structure view")
                .building()
                .is_some()
        );
    }

    #[test]
    fn snapshot_surfaces_unattended_workbench_state_in_structure_and_inspection_views() {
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
        assert_eq!(structure_workstation.workbenches.len(), 2);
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
                && workbench.completed_outputs.is_empty()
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
}
