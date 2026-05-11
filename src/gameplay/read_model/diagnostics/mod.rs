use crate::prelude::*;

mod alerts;
mod economy;
mod model;
mod recipe_support;
mod snapshot;

pub use self::alerts::{
    SettlementAlertQueries, collect_alert_context, derive_settlement_alerts,
    derive_settlement_alerts_with_catalog,
};
#[cfg(test)]
pub use self::economy::collect_food_diagnostics;
pub use self::economy::{
    EconomyDiagnosticsQueries, EconomyDiagnosticsSnapshotQueries,
    collect_resource_source_availability, collect_settlement_economy_diagnostics,
    collect_settlement_food_diagnostics, describe_resource_source_blocker, find_source_status,
    source_mix_resource_label, storage_constraint,
};
pub use self::model::*;
pub use self::recipe_support::{RecipeStatusQueries, production_support_status};
pub use self::snapshot::{
    SettlementDiagnosticsQueries, collect_recipe_unlock_requirement,
    collect_settlement_diagnostics_snapshot,
    collect_settlement_diagnostics_snapshot_with_harvest_sources, collect_unlock_payload_view,
    recommended_unlock_definition, refresh_settlement_diagnostics_for_game_time_change,
};
