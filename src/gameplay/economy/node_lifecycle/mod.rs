use crate::prelude::*;

use super::EconomyFixedRuntimeSet;

mod annual_restock;
mod cleanup;
mod regrowth;
mod seasonal_sync;

pub struct EconomyNodeLifecyclePlugin;

impl Plugin for EconomyNodeLifecyclePlugin {
    fn build(&self, app: &mut App) {
        super::configure_economy_fixed_runtime_schedule(app);
        app.add_systems(
            FixedUpdate,
            (
                seasonal_sync::sync_seasonal_resource_nodes,
                seasonal_sync::sync_seasonal_pending_whole_node_regrowth,
                seasonal_sync::sync_seasonal_fixed_stock_resource_nodes,
                annual_restock::restock_annual_resource_nodes,
            )
                .chain()
                .in_set(EconomyFixedRuntimeSet::NodeSync),
        )
        .add_systems(
            FixedUpdate,
            (
                regrowth::regrow_renewable_resource_nodes,
                regrowth::regrow_pending_whole_node_regrowth,
                regrowth::apply_wildlife_browse_pressure_to_pending_saplings,
            )
                .chain()
                .in_set(EconomyFixedRuntimeSet::NodeRegrowth),
        )
        .add_systems(
            Update,
            cleanup::despawn_depleted_occupying_resource_nodes
                .after(crate::gameplay::GameplayFrameSet::EconomyBridge),
        )
        .add_systems(
            Update,
            regrowth::respawn_pending_whole_node_regrowth
                .after(cleanup::despawn_depleted_occupying_resource_nodes),
        )
        .add_systems(
            Update,
            regrowth::reseed_recovering_forest_stands
                .after(regrowth::respawn_pending_whole_node_regrowth),
        );
    }
}
