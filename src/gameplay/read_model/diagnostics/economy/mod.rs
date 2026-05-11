pub mod math;
pub mod queries;
pub mod snapshot;

pub use self::math::{
    collect_resource_source_availability, describe_resource_source_blocker, find_source_status,
    source_mix_resource_label, storage_constraint,
};

pub use self::queries::EconomyDiagnosticsQueries;

pub use self::snapshot::{
    EconomyDiagnosticsSnapshotQueries, collect_settlement_economy_diagnostics,
    collect_settlement_food_diagnostics,
};

#[cfg(test)]
pub use self::snapshot::collect_food_diagnostics;
