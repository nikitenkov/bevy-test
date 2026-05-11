use super::lifecycle::ConstructionSiteLifecycle;
use super::rules::reclaim_delivered_materials;
use super::runtime::{
    ConstructionDefinitionMaterializationPlugin, ConstructionPlacementRuntimePlugin,
    ConstructionSiteRuntimePlugin, ConstructionWorkstationBufferRuntimePlugin,
    IsolatedConstructionPlugin, promote_construction_site,
    register_building_materialization_observer_for_test,
    register_site_materialization_observer_for_test, register_workstation_buffer_runtime_for_test,
};
use super::test_fixtures::{building_inventory_supplied, building_requirements, inventory_with};
use super::*;
use crate::gameplay::read_model::StructureWorkstationViewContext;
use crate::gameplay::testing::runtime::{TestAppBuilder, run_fixed_steps, run_update_steps};
use crate::gameplay::world::SelectedStartVariant;
use crate::gameplay::world::bootstrap::scenario_ids;

pub fn building_kind(id: &str) -> BuildingContentId {
    BuildingContentId::from(id)
}

pub fn building_kinds() -> Vec<BuildingContentId> {
    test_construction_catalog()
        .entries()
        .map(|entry| entry.id().clone())
        .collect()
}

mod activity_observers;
mod authored;
mod catalog;
mod harness;
mod integration;
mod interaction;
mod lifecycle;
mod materialization;
mod placement;
mod promotion;
mod read_model;
mod rules;
mod runtime;
mod site_runtime;
mod workstation_buffers;

pub use self::authored::{
    AuthoredConstructionDefinitionBuilder, authored_asset_fixture, authored_capability,
    authored_capability_with_payload, authored_content_only_building,
    authored_test_construction_catalog, authored_workstation_capability,
    authored_workstation_capability_with_station_stock_targets,
    authored_workstation_capability_with_workbench_slots,
    insert_authored_test_construction_catalog,
};
pub use self::harness::{
    bootstrapped_construction_app, collect_structure_view, cooked_fish,
    install_building_materialization_test_runtime,
    install_construction_site_materialization_test_runtime,
    install_workstation_buffer_test_runtime, isolated_construction_app,
    run_place_scripted_building_order, run_spawn_test_construction_site,
    scheduled_construction_app, sticks, stone, wood_logs, workstation_buffer_entities,
    workstation_output_inventory_mut, workstation_station_stock_inventory_mut,
    workstation_workbench_entities,
};
