use super::interaction::process_place_building_requests;
use super::*;
use crate::gameplay::catalog::ensure_gameplay_catalog_plugin;
use bevy::app::RunFixedMainLoop;

pub mod capabilities;
mod issues;
mod materialization;
mod promotion;
mod site_runtime;
mod workstation_buffers;

pub use self::capabilities::{
    AuthoredCapabilityParseContext, BuildingCapabilityRegistry, ConstructionCapabilityRuntimeError,
    ConstructionRuntimeError,
};
pub use self::issues::{ConstructionRuntimeIssuePhase, ConstructionRuntimeIssues};
#[cfg(test)]
pub use self::materialization::{
    ConstructionDefinitionMaterializationPlugin,
    register_building_materialization_observer_for_test,
    register_site_materialization_observer_for_test,
};
#[cfg(test)]
pub use self::promotion::promote_construction_site;
#[cfg(test)]
pub use self::site_runtime::ConstructionSiteRuntimePlugin;
#[cfg(test)]
pub use self::workstation_buffers::{
    ConstructionWorkstationBufferRuntimePlugin, register_workstation_buffer_runtime_for_test,
};

#[cfg(not(test))]
struct ConstructionPlacementRuntimePlugin;

#[cfg(test)]
pub struct ConstructionPlacementRuntimePlugin;

impl Plugin for ConstructionPlacementRuntimePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<PlaceBuildingRequest>()
            .add_message::<BuildingPlacementOutcome>()
            .add_systems(
                RunFixedMainLoop,
                process_place_building_requests.in_set(GameplayFixedLoopSet::SimulationIngress),
            );
    }
}

pub struct ConstructionPlugin;

impl Plugin for ConstructionPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(ConstructionPlacementRuntimePlugin);
        add_shared_construction_runtime_plugins(app);
    }
}

#[cfg(test)]
pub struct IsolatedConstructionPlugin;

#[cfg(test)]
impl Plugin for IsolatedConstructionPlugin {
    fn build(&self, app: &mut App) {
        add_shared_construction_runtime_plugins(app);
    }
}

fn add_shared_construction_runtime_plugins(app: &mut App) {
    if !app
        .world()
        .contains_resource::<capabilities::BuildingCapabilityRegistry>()
    {
        app.insert_resource(capabilities::BuildingCapabilityRegistry::empty());
    }
    {
        let mut registry = app
            .world_mut()
            .resource_mut::<capabilities::BuildingCapabilityRegistry>();
        capabilities::register_builtin_capability_builders(&mut registry);
        capabilities::register_builtin_building_capability_handlers(&mut registry);
    }

    ensure_gameplay_catalog_plugin(app);
    app.add_plugins((
        materialization::ConstructionDefinitionMaterializationPlugin,
        workstation_buffers::ConstructionWorkstationBufferRuntimePlugin,
        site_runtime::ConstructionSiteRuntimePlugin,
    ));
    super::activity_observers::register_activity_observers(app);
}

fn health_for_capability_max(existing: Option<Health>, max_health: u16) -> Health {
    existing.map_or_else(
        || Health::new(f32::from(max_health)),
        |health| health.with_max_preserving_damage(f32::from(max_health)),
    )
}
