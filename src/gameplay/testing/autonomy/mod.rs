mod report;

mod runtime;

mod trace;

pub use report::{
    AutonomyProbeOptions, AutonomySignal, ObservedMilestone, RuntimeInvariantFailure,
    SettlementAutonomyCounters, SettlementAutonomyExpectationPreset,
    SettlementAutonomyExpectations, SettlementAutonomyReport,
};
#[cfg(test)]
pub use report::{FoodWorkPlanningDiagnostics, collect_food_work_planning_diagnostics};
pub use runtime::{
    GuidedAutonomyFixture, clear_settlement_food_stock, configure_guided_autonomy_scenario,
    configure_guided_progression_autonomy_probe, configure_sandbox_cellular_field_autonomy_probe,
    configure_sandbox_field_autonomy_probe, configure_sandbox_field_pressure_autonomy_probe,
    configure_sandbox_fish_cascade_autonomy_probe,
    configure_sandbox_food_preservation_autonomy_probe,
    configure_sandbox_forest_lifecycle_autonomy_probe,
    configure_sandbox_max_field_profile_autonomy_probe,
    configure_sandbox_second_wave_autonomy_probe,
    configure_sandbox_small_field_profile_autonomy_probe,
    configure_sandbox_tight_storage_cellular_field_autonomy_probe, player_controlled_settlement,
    run_settlement_autonomy_probe, run_settlement_autonomy_probe_with_options,
};
pub use trace::{AutonomyClaimedFieldWork, AutonomyFieldState, AutonomyTraceEntry};
