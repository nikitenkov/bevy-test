use crate::gameplay::{GameplaySimulationSet, catalog::ensure_gameplay_catalog_plugin, world};
use crate::prelude::*;

mod carry;
pub mod catalog;

mod inventory;

mod activity_observers;
mod activity_runtime;
mod nodes;
mod seasonal;
mod tick_context;

mod reservation;

mod node_lifecycle;
mod runtime_requests;
mod settlement_aggregation;
mod settlement_projections;
mod spoilage;
mod storage;
mod storage_summary_builder;
mod transfer_executor;
mod tuning;

#[cfg(test)]
pub mod test_support;

pub use activity_observers::{
    complete_deposit_primitive, execute_harvest_primitive,
    execute_public_storage_deposit_primitive, execute_workstation_input_deposit_primitive,
    require_storage_role,
};
pub use activity_runtime::EconomyActivityRuntimePlugin;
#[cfg(test)]
pub use activity_runtime::{
    InventoryParams, WorkstationParams, execute_inventory_pickup_primitive,
    execute_workstation_output_pickup_primitive,
};
pub use carry::{
    FreshInventoryContext, add_worker_fresh_inventory_cmd, add_worker_inventory_stacks_cmd,
    apply_worker_carry_state_request, clear_worker_carry_state_cmd, deliver_to_public_storage,
    deliver_to_workstation_input, mark_worker_carry_recovery_cmd, mark_worker_carrying,
    stack_amount, take_inventory_resource, take_worker_inventory, take_workstation_output_resource,
};
pub use node_lifecycle::EconomyNodeLifecyclePlugin;
pub use nodes::validate_harvest_access_requirements;
pub use runtime_requests::{
    EconomyRuntimeRequestsPlugin, InvalidateSettlementStorageSummariesRequest,
    ReleaseWorkerReservationsRequest, UpdateWorkerCarryStateRequest,
    request_worker_reservation_release,
};
pub use seasonal::{Seasonal, SeasonalAsset};
pub use spoilage::EconomySpoilagePlugin;
pub use storage::{
    EconomyStorageCleanupSet, EconomyStoragePlugin, mark_dirty_settlement_storage_summaries,
    run_storage_summary_runtime,
};
pub use transfer_executor::{
    TransferOutcome, classify_transfer_outcome, finalize_capacity_limited_delivery,
    finalize_fresh_worker_pickup, finalize_worker_delivery, finalize_worker_pickup,
};

#[cfg(test)]
pub use test_support::{
    test_economy_policy, test_economy_tuning, test_harvest_access_requirement, test_id,
    test_reservation_purpose, test_resource_catalog,
};

pub mod prelude;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum EconomyFixedRuntimeSet {
    NodeSync,
    Spoilage,
    NodeRegrowth,
}

fn configure_economy_fixed_runtime_schedule(app: &mut App) {
    app.configure_sets(
        FixedUpdate,
        (
            EconomyFixedRuntimeSet::NodeSync.after(world::season::sync_season_from_game_time),
            EconomyFixedRuntimeSet::Spoilage.after(EconomyFixedRuntimeSet::NodeSync),
            EconomyFixedRuntimeSet::NodeRegrowth.after(EconomyFixedRuntimeSet::Spoilage),
        )
            .in_set(GameplaySimulationSet::Economy),
    );
}

pub struct EconomyPlugin;

impl Plugin for EconomyPlugin {
    fn build(&self, app: &mut App) {
        ensure_gameplay_catalog_plugin(app);
        app.init_resource::<tuning::EconomyTuning>();
        app.init_resource::<world::GameTimeConfig>();
        configure_economy_fixed_runtime_schedule(app);
        app.add_plugins((
            EconomyStoragePlugin,
            EconomyRuntimeRequestsPlugin,
            EconomyActivityRuntimePlugin,
            EconomyNodeLifecyclePlugin,
            EconomySpoilagePlugin,
        ));
    }
}

#[cfg(test)]
mod tests;
pub use prelude::*;
