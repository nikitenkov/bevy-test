use std::time::Duration;

use super::artifact::{PerfAutonomySummary, PerfRunSummaries, PerfWorkloadMetadata};
use super::collector::{PerfTimingScope, PerformanceCollector, install_performance_collection};
use crate::gameplay::ai::{
    ActiveTimedPrimitive, CurrentActivityPlan, CurrentIntention, LifeState, MoveToTarget,
    NavigationRoute, Needs, PlanRefreshState, need_ids,
};
use crate::gameplay::catalog::vanilla_ids::node_kinds;
use crate::gameplay::construction::prelude::{
    Building as ConstructionBuilding, BuildingContentId, ConstructionCatalog, ConstructionState,
};
use crate::gameplay::construction::workstation::WorkstationBufferEntities;
use crate::gameplay::crafting::RecipeId;
use crate::gameplay::economy::{
    HarvestAccessRequirementId, Inventory, ResourceId, ResourceNodeStock, StorageAccess,
    mark_dirty_settlement_storage_summaries,
};
use crate::gameplay::jobs::{JobEndpoint, JobKind, JobRecipe};
use crate::gameplay::presentation::placeholder::{
    PlaceholderAssets, PlaceholderConfigs, initialize_placeholder_assets,
};
use crate::gameplay::read_model::diagnostics::SettlementStockEntry;
use crate::gameplay::settlement::{
    BelongsToSettlement, CitizenCapabilities, ConstructionSite, SettlementBuildQueue,
    SettlementJob, SettlementResourceTargets, StarterStash, WorkCategory,
};
#[cfg(test)]
use crate::gameplay::testing::autonomy::configure_sandbox_max_field_profile_autonomy_probe;
use crate::gameplay::testing::autonomy::{
    AutonomySignal, SettlementAutonomyExpectationPreset, SettlementAutonomyReport,
    configure_guided_autonomy_scenario, configure_guided_progression_autonomy_probe,
    configure_sandbox_field_pressure_autonomy_probe,
    configure_sandbox_food_preservation_autonomy_probe,
    configure_sandbox_second_wave_autonomy_probe,
    configure_sandbox_small_field_profile_autonomy_probe,
};
use crate::gameplay::testing::capture::{
    capture_entity_resource_amount, collect_settlement_job_snapshots,
};
use crate::gameplay::testing::fixtures::SettlementFixtureBuilder;
use crate::gameplay::testing::inspectors::{TestingJobSnapshot, collect_worker_snapshots};
use crate::gameplay::testing::perturbation::InventoryPerturbation;
use crate::gameplay::testing::runtime::{
    LiveLoopCadenceConfig, LiveLoopCadenceSnapshot, bootstrapped_gameplay_app_with_authored_start,
    performance_bootstrapped_gameplay_app_with_procedural_preset, run_live_loop_cadence_probe,
    snapshot_simulation_cadence,
};
use crate::gameplay::testing::scenarios::bootstrap::{
    ScenarioAutonomyProbeSpec, run_scenario_autonomy_probe,
};
use crate::gameplay::testing::scenarios::perturbation::{
    PerturbationNavigationBlocker, ScenarioPerturbationHarness,
    find_walkable_anchor_with_open_neighbors, nearby_walkable_empty_cells, orthogonal_neighbors,
    walkable_empty_cells,
};
use crate::gameplay::world::{
    Carcass, GameTimeConfig, GameplayClockPolicy, GridPosition, GridRect, HarvestFacetOf,
    HarvestFacets, NavigationGrid, PendingWholeNodeRespawn, ResourceNode, SelectedStartVariant,
    Wildlife, WorldExplorationPolicy, WorldExplorationState, WorldMap,
    bootstrap::ScenarioProgressionState, bootstrap::scenario_ids, preset_ids,
};
use crate::prelude::*;

#[derive(Debug, Clone, Copy)]
pub struct PerfWorkloadDefinition {
    pub id: &'static str,
    pub description: &'static str,
    pub scenario_id: Option<&'static str>,
    pub start_variant_id: Option<&'static str>,
    pub seed: Option<u64>,
    pub simulated_seconds: u32,
    pub run: fn(&PerformanceCollector) -> PerfWorkloadRunOutput,
}

impl PerfWorkloadDefinition {
    pub fn metadata(self) -> PerfWorkloadMetadata {
        let start_variant_diagnostics = self.start_variant_diagnostics();
        PerfWorkloadMetadata {
            id: self.id.to_string(),
            description: self.description.to_string(),
            selected_start_variant: start_variant_diagnostics
                .as_ref()
                .map(|diagnostics| diagnostics.selected_start_variant.clone()),
            start_variant_id: start_variant_diagnostics
                .as_ref()
                .map(|diagnostics| diagnostics.start_variant_id.clone())
                .or_else(|| self.start_variant_id.map(str::to_string)),
            authored_scenario_id: start_variant_diagnostics
                .as_ref()
                .and_then(|diagnostics| diagnostics.authored_scenario_id.clone())
                .or_else(|| self.scenario_id.map(str::to_string)),
            seed: self.seed,
            generation_request: start_variant_diagnostics
                .as_ref()
                .and_then(|diagnostics| diagnostics.generation_request.clone()),
            generation_summary: start_variant_diagnostics
                .as_ref()
                .and_then(|diagnostics| diagnostics.generation_summary.clone()),
            generation_provenance: start_variant_diagnostics
                .as_ref()
                .and_then(|diagnostics| diagnostics.generation_provenance.clone()),
            rerun_command: start_variant_diagnostics
                .as_ref()
                .and_then(|diagnostics| diagnostics.rerun_command.clone()),
            scenario_id: self.scenario_id.map(str::to_string),
            simulated_seconds: self.simulated_seconds,
        }
    }

    fn start_variant_diagnostics(
        self,
    ) -> Option<crate::gameplay::world::bootstrap::SelectedStartVariantDiagnostics> {
        let start_variant_id = self.start_variant_id?;
        Some(match self.seed {
            Some(seed) => {
                SelectedStartVariant::procedural_preset(start_variant_id, seed).diagnostics()
            }
            None => SelectedStartVariant::authored_scenario(start_variant_id).diagnostics(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerfWorkloadRunOutput {
    pub cadence: LiveLoopCadenceSnapshot,
    pub summaries: PerfRunSummaries,
}

const GUIDED_MEDIUM_WORKLOAD: PerfWorkloadDefinition = PerfWorkloadDefinition {
    id: "guided-medium-regression",
    description: "Guided opening medium regression scenario probe over 240 simulated seconds",
    scenario_id: Some(scenario_ids::GUIDED_OPENING),
    start_variant_id: Some(scenario_ids::GUIDED_OPENING),
    seed: None,
    simulated_seconds: 240,
    run: run_guided_medium_duration_regression_workload,
};

const GUIDED_MEDIUM_SIM_ONLY_WORKLOAD: PerfWorkloadDefinition = PerfWorkloadDefinition {
    id: "guided-medium-regression-sim-only",
    description: "Guided opening medium regression scenario probe over 240 simulated seconds without presentation work",
    scenario_id: Some(scenario_ids::GUIDED_OPENING),
    start_variant_id: Some(scenario_ids::GUIDED_OPENING),
    seed: None,
    simulated_seconds: 240,
    run: run_guided_medium_duration_regression_sim_only_workload,
};

const GUIDED_FIVE_MINUTE_SOAK_WORKLOAD: PerfWorkloadDefinition = PerfWorkloadDefinition {
    id: "guided-five-minute-soak",
    description: "Guided opening five-minute soak scenario probe over 300 simulated seconds",
    scenario_id: Some(scenario_ids::GUIDED_OPENING),
    start_variant_id: Some(scenario_ids::GUIDED_OPENING),
    seed: None,
    simulated_seconds: 300,
    run: run_guided_five_minute_soak_workload,
};

const SANDBOX_MEDIUM_WORKLOAD: PerfWorkloadDefinition = PerfWorkloadDefinition {
    id: "sandbox-medium-regression",
    description: "Sandbox medium regression scenario probe over 240 simulated seconds",
    scenario_id: Some(scenario_ids::SANDBOX),
    start_variant_id: Some(scenario_ids::SANDBOX),
    seed: None,
    simulated_seconds: 240,
    run: run_sandbox_medium_duration_regression_workload,
};

const SANDBOX_MEDIUM_SIM_ONLY_WORKLOAD: PerfWorkloadDefinition = PerfWorkloadDefinition {
    id: "sandbox-medium-regression-sim-only",
    description: "Sandbox medium regression scenario probe over 240 simulated seconds without presentation work",
    scenario_id: Some(scenario_ids::SANDBOX),
    start_variant_id: Some(scenario_ids::SANDBOX),
    seed: None,
    simulated_seconds: 240,
    run: run_sandbox_medium_duration_regression_sim_only_workload,
};

const SANDBOX_SECOND_WAVE_WORKLOAD: PerfWorkloadDefinition = PerfWorkloadDefinition {
    id: "sandbox-second-wave-progression",
    description: "Sandbox second-wave progression scenario probe over 240 simulated seconds",
    scenario_id: Some(scenario_ids::SANDBOX),
    start_variant_id: Some(scenario_ids::SANDBOX),
    seed: None,
    simulated_seconds: 240,
    run: run_sandbox_second_wave_progression_workload,
};

const SANDBOX_FOOD_PRESERVATION_THROUGHPUT_WORKLOAD: PerfWorkloadDefinition =
    PerfWorkloadDefinition {
        id: "sandbox-food-preservation-throughput",
        description: "Sandbox food preservation throughput probe over 180 simulated seconds with multi-rack unattended drying overlap",
        scenario_id: Some(scenario_ids::SANDBOX),
        start_variant_id: Some(scenario_ids::SANDBOX),
        seed: None,
        simulated_seconds: 180,
        run: run_sandbox_food_preservation_throughput_workload,
    };

const SANDBOX_CULTIVATED_FIELD_ROLLOVER_PRESSURE_WORKLOAD: PerfWorkloadDefinition =
    PerfWorkloadDefinition {
        id: "sandbox-cultivated-field-rollover-pressure",
        description: "Sandbox cultivated-field pressure probe over 300 simulated seconds with multi-field seasonal rollover and seed-demand churn",
        scenario_id: Some(scenario_ids::SANDBOX),
        start_variant_id: Some(scenario_ids::SANDBOX),
        seed: None,
        simulated_seconds: 300,
        run: run_sandbox_cultivated_field_rollover_pressure_workload,
    };

const SANDBOX_SMALL_FIELD_SESSION_BASELINE_WORKLOAD: PerfWorkloadDefinition =
    PerfWorkloadDefinition {
        id: "sandbox-small-field-session-baseline",
        description: "Focused sandbox field profile over 120 simulated seconds with one-cell session caps to emulate the pre-session baseline",
        scenario_id: Some(scenario_ids::SANDBOX),
        start_variant_id: Some(scenario_ids::SANDBOX),
        seed: None,
        simulated_seconds: 120,
        run: run_sandbox_small_field_session_baseline_workload,
    };

const SANDBOX_SMALL_FIELD_SESSION_WORKLOAD: PerfWorkloadDefinition = PerfWorkloadDefinition {
    id: "sandbox-small-field-session-profile",
    description: "Focused sandbox field profile over 120 simulated seconds with bounded work sessions enabled",
    scenario_id: Some(scenario_ids::SANDBOX),
    start_variant_id: Some(scenario_ids::SANDBOX),
    seed: None,
    simulated_seconds: 120,
    run: run_sandbox_small_field_session_workload,
};

const SANDBOX_NAVIGATION_BLOCKER_PRESSURE_WORKLOAD: PerfWorkloadDefinition =
    PerfWorkloadDefinition {
        id: "sandbox-navigation-blocker-pressure",
        description: "Sandbox navigation pressure workload over 30 simulated seconds with blocker pulses around a single public storage",
        scenario_id: Some(scenario_ids::SANDBOX),
        start_variant_id: Some(scenario_ids::SANDBOX),
        seed: None,
        simulated_seconds: 30,
        run: run_sandbox_navigation_blocker_pressure_workload,
    };

const SANDBOX_AI_PLAN_MATERIALIZATION_PRESSURE_WORKLOAD: PerfWorkloadDefinition =
    PerfWorkloadDefinition {
        id: "sandbox-ai-plan-materialization-pressure",
        description: "Sandbox AI materialization pressure over 22 simulated seconds with repeated reservation-heavy job replan cycles",
        scenario_id: Some(scenario_ids::SANDBOX),
        start_variant_id: Some(scenario_ids::SANDBOX),
        seed: None,
        simulated_seconds: 22,
        run: run_sandbox_ai_plan_materialization_pressure_workload,
    };

const SANDBOX_JOBS_INPUT_CHURN_WORKLOAD: PerfWorkloadDefinition = PerfWorkloadDefinition {
    id: "sandbox-jobs-input-churn",
    description: "Sandbox jobs-planning churn over 45 simulated seconds with oscillating targets, priorities, storage, and citizen arrivals",
    scenario_id: Some(scenario_ids::SANDBOX),
    start_variant_id: Some(scenario_ids::SANDBOX),
    seed: None,
    simulated_seconds: 45,
    run: run_sandbox_jobs_input_churn_workload,
};

const SANDBOX_JOBS_CONSTRUCTION_WORKSTATION_PRESSURE_WORKLOAD: PerfWorkloadDefinition =
    PerfWorkloadDefinition {
        id: "sandbox-jobs-construction-workstation-pressure",
        description: "Sandbox jobs pressure over 45 simulated seconds with campfire-site bursts and crafter buffer churn",
        scenario_id: Some(scenario_ids::SANDBOX),
        start_variant_id: Some(scenario_ids::SANDBOX),
        seed: None,
        simulated_seconds: 45,
        run: run_sandbox_jobs_construction_workstation_pressure_workload,
    };

const SANDBOX_UI_READ_MODEL_PRESSURE_WORKLOAD: PerfWorkloadDefinition = PerfWorkloadDefinition {
    id: "sandbox-ui-read-model-pressure",
    description: "Sandbox UI read-model pressure over 30 simulated seconds with management, job snapshot, and diagnostics churn",
    scenario_id: Some(scenario_ids::SANDBOX),
    start_variant_id: Some(scenario_ids::SANDBOX),
    seed: None,
    simulated_seconds: 30,
    run: run_sandbox_ui_read_model_pressure_workload,
};

const SANDBOX_UI_PROJECTION_REFRESH_PRESSURE_WORKLOAD: PerfWorkloadDefinition =
    PerfWorkloadDefinition {
        id: "sandbox-ui-projection-refresh-pressure",
        description: "Sandbox UI projection refresh pressure over 30 simulated seconds with construction site and management churn",
        scenario_id: Some(scenario_ids::SANDBOX),
        start_variant_id: Some(scenario_ids::SANDBOX),
        seed: None,
        simulated_seconds: 30,
        run: run_sandbox_ui_projection_refresh_pressure_workload,
    };

const SANDBOX_WORLD_EXPLORATION_PRESSURE_WORKLOAD: PerfWorkloadDefinition =
    PerfWorkloadDefinition {
        id: "sandbox-world-exploration-pressure",
        description: "Sandbox world exploration pressure over 26 simulated seconds with many-citizen scouting, discovery dirtying, and terrain fog refreshes",
        scenario_id: Some(scenario_ids::SANDBOX),
        start_variant_id: Some(scenario_ids::SANDBOX),
        seed: None,
        simulated_seconds: 26,
        run: run_sandbox_world_exploration_pressure_workload,
    };

const SANDBOX_FIVE_MINUTE_SOAK_WORKLOAD: PerfWorkloadDefinition = PerfWorkloadDefinition {
    id: "sandbox-five-minute-soak",
    description: "Sandbox five-minute soak scenario probe over 300 simulated seconds",
    scenario_id: Some(scenario_ids::SANDBOX),
    start_variant_id: Some(scenario_ids::SANDBOX),
    seed: None,
    simulated_seconds: 300,
    run: run_sandbox_five_minute_soak_workload,
};

const GUIDED_LIVE_LOOP_WORKLOAD: PerfWorkloadDefinition = PerfWorkloadDefinition {
    id: "guided-opening-live-loop-120s",
    description: "Guided opening live-loop cadence workload over 120 simulated seconds",
    scenario_id: Some(scenario_ids::GUIDED_OPENING),
    start_variant_id: Some(scenario_ids::GUIDED_OPENING),
    seed: None,
    simulated_seconds: 120,
    run: run_guided_live_loop_workload,
};

const PROCGEN_STARTUP_BOUNDED_V1_WORKLOAD: PerfWorkloadDefinition = PerfWorkloadDefinition {
    id: "procgen-startup-bounded-v1",
    description: "Procedural bounded_v1 startup bootstrap workload with stage-attributed generation timing",
    scenario_id: None,
    start_variant_id: Some(crate::gameplay::world::preset_ids::BOUNDED_V1),
    seed: Some(0),
    simulated_seconds: 0,
    run: run_procgen_startup_bounded_v1_workload,
};

const PROCGEN_STARTUP_FORAGER_SHORE_V1_WORKLOAD: PerfWorkloadDefinition = PerfWorkloadDefinition {
    id: "procgen-startup-forager-shore-v1",
    description: "Procedural forager_shore_v1 startup bootstrap workload with stage-attributed generation timing",
    scenario_id: None,
    start_variant_id: Some(crate::gameplay::world::preset_ids::FORAGER_SHORE_V1),
    seed: Some(7),
    simulated_seconds: 0,
    run: run_procgen_startup_forager_shore_v1_workload,
};

const PROCGEN_STARTUP_RIDGE_PUSH_V1_WORKLOAD: PerfWorkloadDefinition = PerfWorkloadDefinition {
    id: "procgen-startup-ridge-push-v1",
    description: "Procedural ridge_push_v1 startup bootstrap workload with stage-attributed generation timing",
    scenario_id: None,
    start_variant_id: Some(crate::gameplay::world::preset_ids::RIDGE_PUSH_V1),
    seed: Some(22),
    simulated_seconds: 0,
    run: run_procgen_startup_ridge_push_v1_workload,
};

const PROCGEN_RUNTIME_BOUNDED_V1_ACTIVATION_WORKLOAD: PerfWorkloadDefinition =
    PerfWorkloadDefinition {
        id: "procgen-runtime-bounded-v1-activation",
        description: "Procedural bounded_v1 runtime activation probe over 120 simulated seconds",
        scenario_id: None,
        start_variant_id: Some(crate::gameplay::world::preset_ids::BOUNDED_V1),
        seed: Some(0),
        simulated_seconds: 120,
        run: run_procgen_runtime_bounded_v1_activation_workload,
    };

const SANDBOX_LIVE_LOOP_WORKLOAD: PerfWorkloadDefinition = PerfWorkloadDefinition {
    id: "sandbox-live-loop-120s",
    description: "Sandbox live-loop cadence workload over 120 simulated seconds",
    scenario_id: Some(scenario_ids::SANDBOX),
    start_variant_id: Some(scenario_ids::SANDBOX),
    seed: None,
    simulated_seconds: 120,
    run: run_sandbox_live_loop_workload,
};

const PERF_WORKLOADS: &[PerfWorkloadDefinition] = &[
    GUIDED_MEDIUM_WORKLOAD,
    GUIDED_MEDIUM_SIM_ONLY_WORKLOAD,
    GUIDED_FIVE_MINUTE_SOAK_WORKLOAD,
    SANDBOX_MEDIUM_WORKLOAD,
    SANDBOX_MEDIUM_SIM_ONLY_WORKLOAD,
    SANDBOX_SECOND_WAVE_WORKLOAD,
    SANDBOX_FOOD_PRESERVATION_THROUGHPUT_WORKLOAD,
    SANDBOX_CULTIVATED_FIELD_ROLLOVER_PRESSURE_WORKLOAD,
    SANDBOX_SMALL_FIELD_SESSION_BASELINE_WORKLOAD,
    SANDBOX_SMALL_FIELD_SESSION_WORKLOAD,
    SANDBOX_NAVIGATION_BLOCKER_PRESSURE_WORKLOAD,
    SANDBOX_AI_PLAN_MATERIALIZATION_PRESSURE_WORKLOAD,
    SANDBOX_JOBS_INPUT_CHURN_WORKLOAD,
    SANDBOX_JOBS_CONSTRUCTION_WORKSTATION_PRESSURE_WORKLOAD,
    SANDBOX_UI_READ_MODEL_PRESSURE_WORKLOAD,
    SANDBOX_UI_PROJECTION_REFRESH_PRESSURE_WORKLOAD,
    SANDBOX_WORLD_EXPLORATION_PRESSURE_WORKLOAD,
    SANDBOX_FIVE_MINUTE_SOAK_WORKLOAD,
    GUIDED_LIVE_LOOP_WORKLOAD,
    PROCGEN_STARTUP_BOUNDED_V1_WORKLOAD,
    PROCGEN_STARTUP_FORAGER_SHORE_V1_WORKLOAD,
    PROCGEN_STARTUP_RIDGE_PUSH_V1_WORKLOAD,
    PROCGEN_RUNTIME_BOUNDED_V1_ACTIVATION_WORKLOAD,
    SANDBOX_LIVE_LOOP_WORKLOAD,
];

pub fn available_perf_workloads() -> &'static [PerfWorkloadDefinition] {
    PERF_WORKLOADS
}

pub fn find_perf_workload_by_id(workload_id: &str) -> Option<&'static PerfWorkloadDefinition> {
    available_perf_workloads()
        .iter()
        .find(|workload| workload.id == workload_id)
}

fn run_guided_live_loop_workload(collector: &PerformanceCollector) -> PerfWorkloadRunOutput {
    // Re-activate here so direct workload tests and nested Bevy execution both see the collector.
    let _collector_session = collector.activate();
    let _workload_scope = PerfTimingScope::start("workload", "guided_opening_live_loop");
    let mut app = bootstrapped_gameplay_app_with_authored_start(scenario_ids::GUIDED_OPENING);
    install_performance_collection(&mut app);
    let cadence = run_live_loop_cadence_probe(&mut app, live_loop_config(120));

    PerfWorkloadRunOutput {
        cadence,
        summaries: PerfRunSummaries::default(),
    }
}

fn run_procgen_startup_bounded_v1_workload(
    collector: &PerformanceCollector,
) -> PerfWorkloadRunOutput {
    run_procgen_startup_workload(
        collector,
        "procgen-startup-bounded-v1",
        preset_ids::BOUNDED_V1,
        0,
    )
}

fn run_procgen_startup_forager_shore_v1_workload(
    collector: &PerformanceCollector,
) -> PerfWorkloadRunOutput {
    run_procgen_startup_workload(
        collector,
        "procgen-startup-forager-shore-v1",
        preset_ids::FORAGER_SHORE_V1,
        7,
    )
}

fn run_procgen_startup_ridge_push_v1_workload(
    collector: &PerformanceCollector,
) -> PerfWorkloadRunOutput {
    run_procgen_startup_workload(
        collector,
        "procgen-startup-ridge-push-v1",
        preset_ids::RIDGE_PUSH_V1,
        22,
    )
}

fn run_procgen_runtime_bounded_v1_activation_workload(
    collector: &PerformanceCollector,
) -> PerfWorkloadRunOutput {
    run_scenario_probe_workload(
        collector,
        "procgen-runtime-bounded-v1-activation",
        ScenarioAutonomyProbeSpec::for_procedural_preset(preset_ids::BOUNDED_V1, Some(0), 120)
            .with_setup(configure_perf_collection_only)
            .with_diagnostic_label("procgen-runtime-bounded-v1-activation"),
        expect_procgen_runtime_activation_probe,
    )
}

fn run_sandbox_live_loop_workload(collector: &PerformanceCollector) -> PerfWorkloadRunOutput {
    // Re-activate here so direct workload tests and nested Bevy execution both see the collector.
    let _collector_session = collector.activate();
    let _workload_scope = PerfTimingScope::start("workload", "sandbox_live_loop");
    let mut app = bootstrapped_gameplay_app_with_authored_start(scenario_ids::SANDBOX);
    install_performance_collection(&mut app);
    let cadence = run_live_loop_cadence_probe(&mut app, live_loop_config(120));

    PerfWorkloadRunOutput {
        cadence,
        summaries: PerfRunSummaries::default(),
    }
}

fn run_procgen_startup_workload(
    collector: &PerformanceCollector,
    scope_name: &str,
    preset_id: &'static str,
    seed: u64,
) -> PerfWorkloadRunOutput {
    let _collector_session = collector.activate();
    let _workload_scope = PerfTimingScope::start("workload", scope_name);
    let app = run_profiled_procgen_startup_bootstrap(preset_id, seed);

    PerfWorkloadRunOutput {
        cadence: snapshot_simulation_cadence(app.world()),
        summaries: PerfRunSummaries::default(),
    }
}

#[inline(never)]
fn run_profiled_procgen_startup_bootstrap(preset_id: &'static str, seed: u64) -> App {
    performance_bootstrapped_gameplay_app_with_procedural_preset(preset_id, Some(seed))
}

fn run_guided_medium_duration_regression_workload(
    collector: &PerformanceCollector,
) -> PerfWorkloadRunOutput {
    run_scenario_probe_workload(
        collector,
        "guided-medium-regression",
        ScenarioAutonomyProbeSpec::new(scenario_ids::GUIDED_OPENING, 240)
            .with_setup(configure_perf_guided_progression_probe)
            .with_diagnostic_label("guided-medium-regression"),
        expect_guided_soak_probe,
    )
}

fn run_guided_medium_duration_regression_sim_only_workload(
    collector: &PerformanceCollector,
) -> PerfWorkloadRunOutput {
    run_scenario_probe_workload(
        collector,
        "guided-medium-regression-sim-only",
        ScenarioAutonomyProbeSpec::new(scenario_ids::GUIDED_OPENING, 240)
            .with_setup(configure_perf_guided_progression_probe_sim_only)
            .with_diagnostic_label("guided-medium-regression-sim-only"),
        expect_guided_soak_probe,
    )
}

fn run_guided_five_minute_soak_workload(collector: &PerformanceCollector) -> PerfWorkloadRunOutput {
    run_scenario_probe_workload(
        collector,
        "guided-five-minute-soak",
        ScenarioAutonomyProbeSpec::new(scenario_ids::GUIDED_OPENING, 300)
            .with_setup(configure_perf_guided_soak_probe)
            .with_diagnostic_label("guided-five-minute-soak"),
        expect_guided_soak_probe,
    )
}

fn run_sandbox_medium_duration_regression_workload(
    collector: &PerformanceCollector,
) -> PerfWorkloadRunOutput {
    run_scenario_probe_workload(
        collector,
        "sandbox-medium-regression",
        ScenarioAutonomyProbeSpec::new(scenario_ids::SANDBOX, 240)
            .with_setup(configure_perf_collection_only)
            .with_diagnostic_label("sandbox-medium-regression"),
        expect_sandbox_medium_regression_probe,
    )
}

fn run_sandbox_medium_duration_regression_sim_only_workload(
    collector: &PerformanceCollector,
) -> PerfWorkloadRunOutput {
    run_scenario_probe_workload(
        collector,
        "sandbox-medium-regression-sim-only",
        ScenarioAutonomyProbeSpec::new(scenario_ids::SANDBOX, 240)
            .with_setup(configure_perf_collection_only_sim_only)
            .with_diagnostic_label("sandbox-medium-regression-sim-only"),
        expect_sandbox_medium_regression_probe,
    )
}

fn run_sandbox_second_wave_progression_workload(
    collector: &PerformanceCollector,
) -> PerfWorkloadRunOutput {
    run_scenario_probe_workload(
        collector,
        "sandbox-second-wave-progression",
        ScenarioAutonomyProbeSpec::new(scenario_ids::SANDBOX, 240)
            .with_setup(configure_perf_sandbox_second_wave_probe)
            .with_diagnostic_label("sandbox-second-wave-progression"),
        expect_sandbox_second_wave_progression_probe,
    )
}

fn run_sandbox_food_preservation_throughput_workload(
    collector: &PerformanceCollector,
) -> PerfWorkloadRunOutput {
    run_scenario_probe_workload(
        collector,
        "sandbox-food-preservation-throughput",
        ScenarioAutonomyProbeSpec::new(scenario_ids::SANDBOX, 180)
            .with_setup(configure_perf_sandbox_food_preservation_probe)
            .with_diagnostic_label("sandbox-food-preservation-throughput"),
        expect_sandbox_food_preservation_probe,
    )
}

fn run_sandbox_cultivated_field_rollover_pressure_workload(
    collector: &PerformanceCollector,
) -> PerfWorkloadRunOutput {
    run_scenario_probe_workload(
        collector,
        "sandbox-cultivated-field-rollover-pressure",
        ScenarioAutonomyProbeSpec::new(scenario_ids::SANDBOX, 300)
            .with_setup(configure_perf_sandbox_field_pressure_probe)
            .with_diagnostic_label("sandbox-cultivated-field-rollover-pressure"),
        expect_sandbox_cultivated_field_rollover_pressure_probe,
    )
}

fn run_sandbox_cultivated_field_profile_workload(
    collector: &PerformanceCollector,
    workload_id: &'static str,
    diagnostic_label: &'static str,
    setup: fn(&mut App, Entity),
) -> PerfWorkloadRunOutput {
    run_scenario_probe_workload(
        collector,
        workload_id,
        ScenarioAutonomyProbeSpec::new(scenario_ids::SANDBOX, 120)
            .with_setup(setup)
            .with_diagnostic_label(diagnostic_label),
        expect_sandbox_cultivated_field_profile_probe,
    )
}

fn run_sandbox_small_field_session_baseline_workload(
    collector: &PerformanceCollector,
) -> PerfWorkloadRunOutput {
    run_sandbox_cultivated_field_profile_workload(
        collector,
        "sandbox-small-field-session-baseline",
        "sandbox-small-field-session-baseline",
        configure_perf_sandbox_small_field_session_baseline_probe,
    )
}

fn run_sandbox_small_field_session_workload(
    collector: &PerformanceCollector,
) -> PerfWorkloadRunOutput {
    run_sandbox_cultivated_field_profile_workload(
        collector,
        "sandbox-small-field-session-profile",
        "sandbox-small-field-session-profile",
        configure_perf_sandbox_small_field_profile_probe,
    )
}

#[cfg(test)]
fn run_sandbox_small_field_profile_workload(
    collector: &PerformanceCollector,
) -> PerfWorkloadRunOutput {
    run_sandbox_small_field_session_workload(collector)
}

#[cfg(test)]
fn run_sandbox_max_field_profile_workload(
    collector: &PerformanceCollector,
) -> PerfWorkloadRunOutput {
    run_sandbox_cultivated_field_profile_workload(
        collector,
        "sandbox-max-field-profile",
        "sandbox-max-field-profile",
        configure_perf_sandbox_max_field_profile_probe,
    )
}

#[derive(Debug)]
struct NavigationPressureFixture {
    sticks: ResourceId,
    settlement: Entity,
    storage: Entity,
    workers: Vec<Entity>,
    harvest_sources: HashSet<Entity>,
    blocker_cells: Vec<GridPosition>,
}

#[derive(Debug)]
struct JobsInputChurnFixture {
    starter_stash: Entity,
    sticks: ResourceId,
    wooden_harpoon: ResourceId,
    citizen_spawn_positions: Vec<GridPosition>,
}

#[derive(Debug)]
struct JobsConstructionWorkstationPressureFixture {
    starter_stash: Entity,
    crafters_hut_input: Entity,
    sticks: ResourceId,
    stone: ResourceId,
    wooden_harpoon: ResourceId,
    site_positions: Vec<GridPosition>,
}

#[derive(Debug)]
struct AiPlanMaterializationPressureFixture {
    wooden_harpoon: ResourceId,
    site_positions: Vec<GridPosition>,
}

#[derive(Debug)]
struct UiReadModelPressureFixture {
    starter_stash: Entity,
    sticks: ResourceId,
    wooden_harpoon: ResourceId,
}

#[derive(Debug)]
struct UiProjectionRefreshPressureFixture {
    starter_stash: Entity,
    sticks: ResourceId,
    stone: ResourceId,
    wooden_harpoon: ResourceId,
    site_positions: Vec<GridPosition>,
}

fn collect_harvest_jobs_for_sources(
    world: &mut World,
    settlement: Entity,
    sources: &HashSet<Entity>,
) -> Vec<crate::gameplay::testing::inspectors::TestingJobSnapshot> {
    collect_settlement_job_snapshots(world, settlement)
        .into_iter()
        .filter(|job| {
            job.kind == JobKind::Harvest
                && matches!(job.source, JobEndpoint::Entity(source) if sources.contains(&source))
        })
        .collect()
}

fn total_inventory_amount(world: &World, entities: &[Entity], resource: ResourceId) -> u32 {
    entities
        .iter()
        .map(|entity| {
            world
                .get::<Inventory>(*entity)
                .map_or(0, |inventory| inventory.amount(resource))
        })
        .sum()
}

fn metric_counter(collector: &PerformanceCollector, group: &str, counter: &str) -> u64 {
    collector
        .snapshot()
        .into_iter()
        .find(|metric_group| metric_group.name == group)
        .and_then(|metric_group| metric_group.counters.get(counter).copied())
        .unwrap_or_default()
}

fn metric_timing_count(collector: &PerformanceCollector, group: &str, timing: &str) -> u64 {
    collector
        .snapshot()
        .into_iter()
        .find(|metric_group| metric_group.name == group)
        .and_then(|metric_group| metric_group.timings.get(timing).map(|timing| timing.count))
        .unwrap_or_default()
}

#[cfg(test)]
fn metric_group_total_ns(collector: &PerformanceCollector, group: &str) -> u64 {
    collector
        .snapshot()
        .into_iter()
        .find(|metric_group| metric_group.name == group)
        .map(|metric_group| {
            metric_group
                .timings
                .values()
                .map(|timing| timing.total_ns)
                .sum()
        })
        .unwrap_or_default()
}

fn ui_frame_projection_refresh_runs(collector: &PerformanceCollector) -> u64 {
    [
        "refresh_ui_frame_selection_projection",
        "refresh_ui_frame_inspection_projection",
        "refresh_ui_frame_settlement_hud_projection",
    ]
    .into_iter()
    .map(|timing| metric_timing_count(collector, "UiFrameReadModel", timing))
    .sum()
}

fn settlement_stock_amount(entries: &[SettlementStockEntry], resource: ResourceId) -> u32 {
    entries
        .iter()
        .find_map(|entry| (entry.resource == resource).then_some(entry.owned))
        .unwrap_or_default()
}

const WORKLOAD_WOODEN_HARPOON_RECIPE: RecipeId = RecipeId(6);

fn has_wooden_harpoon_recipe_pressure(jobs: &[TestingJobSnapshot]) -> bool {
    jobs.iter().any(|job| {
        job.kind == JobKind::RecipeExecution
            && job.recipe == Some(JobRecipe(WORKLOAD_WOODEN_HARPOON_RECIPE))
    })
}

fn nearby_player_open_cells(world: &mut World, settlement: Entity) -> Vec<GridPosition> {
    let anchor = *world
        .get::<GridPosition>(settlement)
        .expect("player settlement should expose a grid position");
    nearby_walkable_empty_cells(world, anchor)
}

fn find_player_starter_stash(world: &mut World, settlement: Entity) -> Entity {
    world
        .query_filtered::<(Entity, &BelongsToSettlement), With<StarterStash>>()
        .iter(world)
        .find_map(|(entity, belongs_to)| (belongs_to.settlement() == settlement).then_some(entity))
        .expect("sandbox player settlement should expose a starter stash")
}

fn configured_sandbox_world_exploration_pressure_harness() -> ScenarioPerturbationHarness {
    ScenarioPerturbationHarness::sandbox().with_setup(configure_sandbox_world_exploration_pressure)
}

fn initialize_world_exploration_pressure_presentation_assets(app: &mut App) {
    app.world_mut().insert_resource(Assets::<Mesh>::default());
    app.world_mut()
        .insert_resource(Assets::<StandardMaterial>::default());
    let placeholder_configs = {
        let construction_catalog = app.world().resource::<ConstructionCatalog>();
        PlaceholderConfigs::load_from_assets(construction_catalog)
            .expect("exploration perf workload should load validated placeholder configs")
    };
    app.world_mut().insert_resource(placeholder_configs);

    let mut system_state = bevy::ecs::system::SystemState::<(
        Commands,
        ResMut<Assets<Mesh>>,
        ResMut<Assets<StandardMaterial>>,
        Res<PlaceholderConfigs>,
        Option<Res<PlaceholderAssets>>,
    )>::new(app.world_mut());
    {
        let (commands, meshes, materials, configs, existing) =
            system_state.get_mut(app.world_mut());
        initialize_placeholder_assets(
            commands,
            Some(meshes),
            Some(materials),
            None,
            Some(configs),
            existing,
        );
    }
    system_state.apply(app.world_mut());
}

fn configure_sandbox_world_exploration_pressure(app: &mut App, settlement: Entity) {
    const EXTRA_CITIZENS: usize = 10;
    const HIDDEN_SOURCE_COUNT: usize = 6;

    crate::gameplay::testing::runtime::run_update_step(app);

    let world = app.world_mut();
    let stone = ResourceId::from_authored_key("stone");
    world
        .resource_mut::<WorldExplorationPolicy>()
        .citizen_reveal_radius = 2;

    world
        .entity_mut(settlement)
        .insert(SettlementBuildQueue::default())
        .remove::<ScenarioProgressionState>();

    let site_entities = world
        .query_filtered::<(Entity, &BelongsToSettlement), With<ConstructionSite>>()
        .iter(world)
        .filter_map(|(entity, belongs_to)| {
            (belongs_to.settlement() == settlement).then_some(entity)
        })
        .collect::<Vec<_>>();
    for entity in site_entities {
        assert!(world.despawn(entity));
    }

    let job_entities = world
        .query_filtered::<(Entity, &BelongsToSettlement), With<SettlementJob>>()
        .iter(world)
        .filter_map(|(entity, belongs_to)| {
            (belongs_to.settlement() == settlement).then_some(entity)
        })
        .collect::<Vec<_>>();
    for entity in job_entities {
        assert!(world.despawn(entity));
    }

    let harvest_facets = world
        .query::<(Entity, &HarvestFacetOf)>()
        .iter(world)
        .map(|(entity, owner)| (entity, owner.owner()))
        .collect::<Vec<_>>();
    let resource_nodes = world
        .query_filtered::<Entity, With<ResourceNode>>()
        .iter(world)
        .collect::<Vec<_>>();
    for (facet, owner) in harvest_facets {
        if resource_nodes.contains(&owner) {
            assert!(world.despawn(facet));
        }
    }
    for entity in resource_nodes {
        assert!(world.despawn(entity));
    }
    let wildlife_entities = world
        .query_filtered::<
            Entity,
            Or<(With<Wildlife>, With<Carcass>, With<PendingWholeNodeRespawn>)>,
        >()
        .iter(world)
        .collect::<Vec<_>>();
    for entity in wildlife_entities {
        assert!(world.despawn(entity));
    }

    {
        let resource_catalog = world
            .resource::<crate::gameplay::economy::ResourceCatalog>()
            .clone();
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("sandbox exploration pressure should expose settlement targets");
        *targets = SettlementResourceTargets::dormant_outpost(&resource_catalog);
        targets.set(stone, 96);
        targets.set_reserve_days(0);
        targets.set_birth_reserve_days(0);
    }

    let nearby_open_cells = nearby_player_open_cells(world, settlement);
    {
        let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
        for (index, position) in nearby_open_cells
            .iter()
            .copied()
            .take(EXTRA_CITIZENS)
            .enumerate()
        {
            fixture.citizen(&format!("Scout {}", index + 1), position);
        }
    }

    let citizen_entities = world
        .query_filtered::<(Entity, &BelongsToSettlement), With<crate::gameplay::settlement::Citizen>>()
        .iter(world)
        .filter_map(|(entity, belongs_to)| (belongs_to.settlement() == settlement).then_some(entity))
        .collect::<Vec<_>>();
    for citizen in citizen_entities {
        let mut entity = world
            .get_entity_mut(citizen)
            .expect("sandbox exploration pressure should keep settlement citizens alive");
        entity
            .insert(CurrentIntention::Idle)
            .insert(PlanRefreshState::Required)
            .remove::<CurrentActivityPlan>()
            .remove::<ActiveTimedPrimitive>()
            .remove::<MoveToTarget>()
            .remove::<NavigationRoute>();
        if let Some(mut needs) = entity.get_mut::<Needs>() {
            needs.get_mut(need_ids::HUNGER).max = 3_000.0;
            needs.get_mut(need_ids::HUNGER).critical_threshold = 2_400.0;
            needs.get_mut(need_ids::HUNGER).current = 0.0;
            needs.get_mut(need_ids::REST).max = 3_000.0;
            needs.get_mut(need_ids::REST).critical_threshold = 2_400.0;
            needs.get_mut(need_ids::REST).current = 0.0;
        }
    }

    let mut settlement_inventories = world.query::<(&BelongsToSettlement, &mut Inventory)>();
    for (belongs_to, mut inventory) in settlement_inventories.iter_mut(world) {
        if belongs_to.settlement() != settlement {
            continue;
        }
        let amount = inventory.amount(stone);
        if amount > 0 {
            let _ = inventory.remove(stone, amount);
        }
    }

    let dimensions = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .expect("sandbox exploration pressure should expose one navigation grid")
        .dimensions();
    let settlement_position = *world
        .get::<GridPosition>(settlement)
        .expect("sandbox exploration pressure should expose a settlement position");
    let half_extent = 4i32;
    let min_x = (settlement_position.0.x - half_extent).max(0);
    let min_y = (settlement_position.0.y - half_extent).max(0);
    let max_x = (settlement_position.0.x + half_extent).min(
        i32::try_from(dimensions.x)
            .unwrap_or_default()
            .saturating_sub(1),
    );
    let max_y = (settlement_position.0.y + half_extent).min(
        i32::try_from(dimensions.y)
            .unwrap_or_default()
            .saturating_sub(1),
    );
    let initial_discovery = GridRect::new(
        min_x,
        min_y,
        u32::try_from(max_x - min_x + 1).unwrap_or_default(),
        u32::try_from(max_y - min_y + 1).unwrap_or_default(),
    );
    crate::gameplay::world::testing::exploration::reveal_rect_for_tests(world, initial_discovery);

    let mut hidden_node_positions = walkable_empty_cells(world)
        .into_iter()
        .filter(|position| !initial_discovery.contains(*position))
        .map(|position| (settlement_position.manhattan_distance(position), position))
        .filter(|(distance, _)| *distance >= 8)
        .collect::<Vec<_>>();
    hidden_node_positions.sort_unstable_by(|left, right| right.0.cmp(&left.0));
    hidden_node_positions.truncate(HIDDEN_SOURCE_COUNT);
    assert_eq!(
        hidden_node_positions.len(),
        HIDDEN_SOURCE_COUNT,
        "sandbox exploration pressure should reserve enough hidden source cells"
    );

    {
        let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
        for (_, position) in hidden_node_positions {
            fixture.authored_resource_node(position, "stone_outcrop_harvest", 48);
        }
    }

    crate::gameplay::economy::mark_dirty_settlement_storage_summaries(world, [settlement]);
    crate::gameplay::economy::run_storage_summary_runtime(world);
    crate::gameplay::settlement::mark_jobs_planning_inputs_dirty_entities(world, [settlement]);
}

fn find_player_building(world: &mut World, settlement: Entity, building_id: &str) -> Entity {
    let building_id = BuildingContentId::from(building_id);
    world
        .query::<(Entity, &BelongsToSettlement, &ConstructionBuilding)>()
        .iter(world)
        .find_map(|(entity, belongs_to, building)| {
            (belongs_to.settlement() == settlement && building.content_id() == &building_id)
                .then_some(entity)
        })
        .expect("sandbox player settlement should expose the requested built building")
}

fn reservation_heavy_job_plan_workers(world: &mut World, settlement: Entity) -> Vec<Entity> {
    world
        .query::<(
            Entity,
            &BelongsToSettlement,
            &CurrentIntention,
            &CurrentActivityPlan,
        )>()
        .iter(world)
        .filter_map(|(entity, belongs_to, intention, plan)| {
            (belongs_to.settlement() == settlement
                && matches!(*intention, CurrentIntention::ExecuteSettlementJob(_))
                && !plan.reservations().is_empty())
            .then_some(entity)
        })
        .collect()
}

fn force_reservation_heavy_job_plan_rebuild(world: &mut World, settlement: Entity) -> usize {
    let workers = reservation_heavy_job_plan_workers(world, settlement);
    for worker in workers.iter().copied() {
        let Ok(mut entity) = world.get_entity_mut(worker) else {
            continue;
        };
        entity
            .remove::<CurrentActivityPlan>()
            .remove::<ActiveTimedPrimitive>()
            .remove::<MoveToTarget>()
            .remove::<NavigationRoute>()
            .insert(PlanRefreshState::Required);
    }
    workers.len()
}

fn set_inventory_stable_amount(
    world: &mut World,
    entity: Entity,
    resource: ResourceId,
    amount: u32,
) {
    {
        let mut entity_mut = world
            .get_entity_mut(entity)
            .unwrap_or_else(|_| panic!("inventory mutation targeted missing entity {entity:?}"));
        if !entity_mut.contains::<Inventory>() {
            entity_mut.insert(Inventory::default());
        }
    }

    let mut inventory = world
        .get_mut::<Inventory>(entity)
        .expect("inventory mutation should ensure the target keeps an inventory");
    let existing = inventory.amount(resource);
    if existing > 0 {
        inventory.remove(resource, existing);
    }
    if amount > 0 {
        inventory.add_stable(resource, amount);
    }
}

fn build_sandbox_navigation_blocker_pressure_harness()
-> (ScenarioPerturbationHarness, NavigationPressureFixture) {
    const WORKER_COUNT: usize = 12;

    let sticks = ResourceId::from_authored_key("sticks");
    let mut settlement = Entity::PLACEHOLDER;
    let mut storage = Entity::PLACEHOLDER;
    let mut workers = Vec::new();
    let mut harvest_nodes = Vec::new();
    let mut harvest_facets = Vec::new();
    let mut blocker_cells = Vec::new();

    let harness = ScenarioPerturbationHarness::sandbox().with_setup(|app, player| {
        settlement = player;
        let world = app.world_mut();
        let storage_position = find_walkable_anchor_with_open_neighbors(world);
        blocker_cells = orthogonal_neighbors(storage_position).to_vec();
        let positions = nearby_walkable_empty_cells(world, storage_position)
            .into_iter()
            .filter(|position| !blocker_cells.contains(position))
            .collect::<Vec<_>>();
        assert!(
            positions.len() >= WORKER_COUNT * 2,
            "expected enough open cells for the navigation pressure scenario"
        );

        let existing_public_storages = world
            .query_filtered::<(Entity, &BelongsToSettlement, &StorageAccess), With<Inventory>>()
            .iter(world)
            .filter_map(|(entity, belongs_to, access)| {
                (belongs_to.settlement() == settlement && *access == StorageAccess::Public)
                    .then_some(entity)
            })
            .collect::<Vec<_>>();
        for existing_storage in existing_public_storages {
            world
                .entity_mut(existing_storage)
                .insert(StorageAccess::Restricted);
        }

        let existing_sites = world
            .query_filtered::<(Entity, &BelongsToSettlement), With<ConstructionSite>>()
            .iter(world)
            .filter_map(|(entity, belongs_to)| {
                (belongs_to.settlement() == settlement).then_some(entity)
            })
            .collect::<Vec<_>>();
        for site in existing_sites {
            let _ = world.despawn(site);
        }

        let existing_stick_nodes = world
            .query_filtered::<Entity, With<ResourceNode>>()
            .iter(world)
            .filter(|node| {
                world.get::<HarvestFacets>(*node).is_some_and(|facets| {
                    facets.iter().any(|facet| {
                        world
                            .get::<ResourceNodeStock>(facet)
                            .is_some_and(|stock| stock.resource() == sticks)
                    })
                })
            })
            .collect::<Vec<_>>();
        for node in existing_stick_nodes {
            let _ = world.despawn(node);
        }

        world
            .entity_mut(settlement)
            .insert(SettlementBuildQueue::default());
        world
            .entity_mut(settlement)
            .remove::<ScenarioProgressionState>();

        let worker_positions = &positions[..WORKER_COUNT];
        let node_positions = &positions[WORKER_COUNT..WORKER_COUNT * 2];
        let nodes = {
            let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
            storage = fixture.public_storage(storage_position, 128);
            for (index, position) in worker_positions.iter().copied().enumerate() {
                workers.push(fixture.citizen(&format!("Navigation Harvester {index}"), position));
            }

            node_positions
                .iter()
                .copied()
                .map(|position| {
                    fixture.resource_node(
                        position,
                        node_kinds::STICK_SCRUB,
                        HarvestAccessRequirementId::from_authored_key("adjacent_walkable"),
                        ResourceNodeStock::new(sticks, 8),
                    )
                })
                .collect::<Vec<_>>()
        };
        harvest_nodes.extend(nodes.iter().copied());

        for worker in &workers {
            world.entity_mut(*worker).insert(CitizenCapabilities {
                can_claim_jobs: true,
                can_haul_resources: true,
                can_build: false,
                can_execute_recipes: false,
            });
        }

        let mut targets = {
            let resource_catalog = world.resource::<crate::gameplay::economy::ResourceCatalog>();
            SettlementResourceTargets::dormant_outpost(resource_catalog)
        };
        targets.set(sticks, (WORKER_COUNT * 8) as u32);
        targets.set_reserve_days(0);
        world.entity_mut(settlement).insert(targets);

        for node in nodes {
            let facet = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
                world,
                |resolver| {
                    resolver
                        .harvest_source_facets_state(node)
                        .and_then(|state| state.primary_facet())
                        .map(|facet| facet.entity())
                },
            )
            .expect("navigation pressure nodes should expose primary facets");
            harvest_facets.push(facet);
        }

        mark_dirty_settlement_storage_summaries(world, vec![settlement]);
        crate::gameplay::world::testing::exploration::reveal_entire_world_for_tests(world);
    });

    (
        harness,
        NavigationPressureFixture {
            sticks,
            settlement,
            storage,
            workers,
            harvest_sources: harvest_facets.into_iter().collect(),
            blocker_cells,
        },
    )
}

fn run_sandbox_navigation_blocker_pressure_workload(
    collector: &PerformanceCollector,
) -> PerfWorkloadRunOutput {
    let _collector_session = collector.activate();
    let _workload_scope = PerfTimingScope::start("workload", "sandbox_navigation_blocker_pressure");
    let (mut harness, fixture) = build_sandbox_navigation_blocker_pressure_harness();
    install_performance_collection(harness.app_mut());

    let mut initial_storage_amount = 0;
    let mut initial_jobs = Vec::new();
    for _ in 0..6 {
        harness.advance_seconds(1);
        initial_jobs = collect_harvest_jobs_for_sources(
            harness.world_mut(),
            fixture.settlement,
            &fixture.harvest_sources,
        );
        initial_storage_amount =
            capture_entity_resource_amount(harness.world(), fixture.storage, fixture.sticks)
                .unwrap_or_default();
    }
    assert!(
        initial_jobs.len() >= 10,
        "navigation pressure warmup should create many harvest jobs: {initial_jobs:?}"
    );
    assert!(
        initial_storage_amount > 0,
        "navigation pressure warmup should deliver at least some sticks before blocker pulses"
    );

    let mut saw_blocked_delivery_pressure = false;
    for _ in 0..6 {
        harness
            .queue_navigation_cells(
                PerturbationNavigationBlocker::Building,
                true,
                fixture.blocker_cells.iter().copied(),
            )
            .advance_seconds(1);
        if total_inventory_amount(harness.world(), &fixture.workers, fixture.sticks) > 0 {
            saw_blocked_delivery_pressure = true;
        }
        harness
            .queue_navigation_cells(
                PerturbationNavigationBlocker::Building,
                false,
                fixture.blocker_cells.iter().copied(),
            )
            .advance_seconds(1);
    }
    assert!(
        saw_blocked_delivery_pressure,
        "blocker pulses should strand carried resources while storage access is blocked"
    );

    for _ in 0..12 {
        harness.advance_seconds(1);
    }

    let final_storage_amount =
        capture_entity_resource_amount(harness.world(), fixture.storage, fixture.sticks)
            .unwrap_or_default();
    let carried_after_recovery =
        total_inventory_amount(harness.world(), &fixture.workers, fixture.sticks);
    let worker_snapshots = collect_worker_snapshots(harness.world_mut(), fixture.settlement);

    assert!(
        final_storage_amount > initial_storage_amount,
        "navigation pressure workload should resume deliveries after blocker recovery: storage {initial_storage_amount} -> {final_storage_amount}"
    );
    assert_eq!(
        carried_after_recovery, 0,
        "navigation pressure workload should eventually drain carried resources after blocker recovery: {worker_snapshots:?}"
    );
    let blocked_route_invalidations =
        metric_counter(collector, "AiNavigation", "blocked_route_invalidations");
    let actual_replans = metric_counter(collector, "AiNavigation", "actual_replans");
    let pathfinding_calls = metric_counter(collector, "Pathfinding", "calls");
    assert!(
        blocked_route_invalidations >= 1,
        "navigation pressure workload should invalidate blocked routes repeatedly (saw {blocked_route_invalidations})"
    );
    assert!(
        actual_replans >= 1,
        "navigation pressure workload should force repeated replans (saw {actual_replans})"
    );
    assert!(
        pathfinding_calls >= 24,
        "navigation pressure workload should trigger many pathfinding calls (saw {pathfinding_calls})"
    );

    PerfWorkloadRunOutput {
        cadence: snapshot_simulation_cadence(harness.world()),
        summaries: PerfRunSummaries::default(),
    }
}

fn build_sandbox_jobs_input_churn_harness() -> (ScenarioPerturbationHarness, JobsInputChurnFixture)
{
    const EXTRA_CITIZENS: usize = 4;

    let sticks = ResourceId::from_authored_key("sticks");
    let wooden_harpoon = ResourceId::from_authored_key("wooden_harpoon");
    let mut settlement = Entity::PLACEHOLDER;
    let mut starter_stash = Entity::PLACEHOLDER;
    let mut citizen_spawn_positions = Vec::new();

    let harness = ScenarioPerturbationHarness::sandbox().with_setup(|app, player| {
        settlement = player;
        let world = app.world_mut();
        world
            .entity_mut(settlement)
            .remove::<ScenarioProgressionState>();

        starter_stash = find_player_starter_stash(world, settlement);
        let open_cells = nearby_player_open_cells(world, settlement);
        assert!(
            open_cells.len() >= EXTRA_CITIZENS,
            "expected enough nearby open cells to spawn churn citizens"
        );
        citizen_spawn_positions = open_cells.into_iter().take(EXTRA_CITIZENS).collect();

        set_inventory_stable_amount(world, starter_stash, sticks, 48);
        mark_dirty_settlement_storage_summaries(world, vec![settlement]);
        crate::gameplay::world::testing::exploration::reveal_entire_world_for_tests(world);
    });

    (
        harness,
        JobsInputChurnFixture {
            starter_stash,
            sticks,
            wooden_harpoon,
            citizen_spawn_positions,
        },
    )
}

fn build_sandbox_ai_plan_materialization_pressure_harness() -> (
    ScenarioPerturbationHarness,
    AiPlanMaterializationPressureFixture,
) {
    const EXTRA_CITIZENS: usize = 4;
    const EXTRA_CAMPFIRE_SITES: usize = 6;

    let sticks = ResourceId::from_authored_key("sticks");
    let stone = ResourceId::from_authored_key("stone");
    let wooden_harpoon = ResourceId::from_authored_key("wooden_harpoon");
    let mut site_positions = Vec::new();

    let harness = ScenarioPerturbationHarness::sandbox().with_setup(|app, player| {
        let world = app.world_mut();
        world
            .entity_mut(player)
            .remove::<ScenarioProgressionState>();

        let starter_stash = find_player_starter_stash(world, player);
        let open_cells = nearby_player_open_cells(world, player);
        assert!(
            open_cells.len() >= EXTRA_CITIZENS + EXTRA_CAMPFIRE_SITES,
            "expected enough nearby open cells to seed the AI materialization pressure scenario"
        );

        let citizen_positions = open_cells
            .iter()
            .copied()
            .take(EXTRA_CITIZENS)
            .collect::<Vec<_>>();
        site_positions = open_cells
            .into_iter()
            .skip(EXTRA_CITIZENS)
            .take(EXTRA_CAMPFIRE_SITES)
            .collect();

        {
            let mut fixture = SettlementFixtureBuilder::existing(world, player);
            for (index, position) in citizen_positions.iter().copied().enumerate() {
                fixture.citizen(
                    &format!("AI Materialization Citizen {}", index + 1),
                    position,
                );
            }
        }

        set_inventory_stable_amount(world, starter_stash, sticks, 192);
        set_inventory_stable_amount(world, starter_stash, stone, 96);
        mark_dirty_settlement_storage_summaries(world, vec![player]);
    });

    (
        harness,
        AiPlanMaterializationPressureFixture {
            wooden_harpoon,
            site_positions,
        },
    )
}

fn run_sandbox_ai_plan_materialization_pressure_workload(
    collector: &PerformanceCollector,
) -> PerfWorkloadRunOutput {
    const WARMUP_SECONDS: u32 = 4;
    const MEASURED_SECONDS: u32 = 18;
    const TOTAL_SIMULATED_SECONDS: u32 = WARMUP_SECONDS + MEASURED_SECONDS;
    const MIN_RESERVATION_HEAVY_WORKERS: usize = 4;

    let _collector_session = collector.activate();
    let _workload_scope =
        PerfTimingScope::start("workload", "sandbox_ai_plan_materialization_pressure");
    let (mut harness, fixture) = build_sandbox_ai_plan_materialization_pressure_harness();
    let settlement = harness.player_settlement();
    disable_presentation_work(harness.app_mut());
    install_performance_collection(harness.app_mut());

    harness
        .queue_player_resource_target(fixture.wooden_harpoon, 12)
        .queue_player_labor_priority(WorkCategory::Hauling, 3)
        .queue_player_labor_priority(WorkCategory::Construction, 3)
        .queue_player_labor_priority(WorkCategory::Processing, 3);
    for position in fixture.site_positions.iter().copied() {
        harness.queue_player_construction_site(BuildingContentId::from("campfire"), position);
    }

    for _ in 0..WARMUP_SECONDS {
        harness.advance_seconds(1);
    }

    let warmup_workers = reservation_heavy_job_plan_workers(harness.world_mut(), settlement);
    assert!(
        warmup_workers.len() >= MIN_RESERVATION_HEAVY_WORKERS,
        "AI materialization pressure warmup should produce several claimed reservation-heavy job plans, saw {} workers",
        warmup_workers.len()
    );

    let mut forced_replans_total = 0usize;
    for _ in 0..MEASURED_SECONDS {
        forced_replans_total +=
            force_reservation_heavy_job_plan_rebuild(harness.world_mut(), settlement);
        harness.advance_seconds(1);
    }

    let final_workers = reservation_heavy_job_plan_workers(harness.world_mut(), settlement);
    let final_snapshot = harness.assert_player_read_model_consistent();
    let materializations = metric_counter(
        collector,
        "AiPlanning",
        "deferred_plan_materializations_total",
    );
    let pending_batches = metric_counter(
        collector,
        "AiReservations",
        "pending_reservation_batches_materialized_total",
    );
    let validation_state_init_timings = metric_timing_count(
        collector,
        "AiReservations",
        "reservation_validation_query_state_init",
    );
    let reservation_attempts = metric_counter(
        collector,
        "AiReservations",
        "try_create_reservations_calls_total",
    );
    let jobs_refresh_runs = metric_counter(collector, "JobsPlanningSnapshot", "refresh_runs");

    assert_eq!(
        u64::from(TOTAL_SIMULATED_SECONDS),
        u64::from(snapshot_simulation_cadence(harness.world(),).fixed_steps)
    );
    assert!(
        forced_replans_total >= MEASURED_SECONDS as usize * MIN_RESERVATION_HEAVY_WORKERS,
        "AI materialization pressure should repeatedly force reservation-heavy replans, saw {forced_replans_total}"
    );
    assert!(
        !final_workers.is_empty(),
        "AI materialization pressure should keep some reservation-heavy job plans alive through the measured window: {final_snapshot:?}"
    );
    assert!(
        materializations >= u64::from(MEASURED_SECONDS),
        "AI materialization pressure should materialize deferred plans every measured second, saw {materializations}"
    );
    assert!(
        pending_batches >= u64::from(MEASURED_SECONDS),
        "AI materialization pressure should repeatedly materialize reservation batches, saw {pending_batches}"
    );
    assert!(
        reservation_attempts >= u64::from(MEASURED_SECONDS),
        "AI materialization pressure should repeatedly attempt reservation creation, saw {reservation_attempts}"
    );
    assert!(
        validation_state_init_timings > 0,
        "AI materialization pressure should still initialize reservation validation state at least once, saw {validation_state_init_timings}"
    );
    assert!(
        validation_state_init_timings < materializations,
        "AI materialization pressure should reuse reservation validation state after the first hot-path materializations: materializations {materializations}, init timings {validation_state_init_timings}"
    );
    assert!(
        jobs_refresh_runs > 0,
        "AI materialization pressure should still exercise jobs-planning refresh bookkeeping during warmup or steady state"
    );
    assert!(
        materializations > jobs_refresh_runs.saturating_mul(2),
        "AI materialization pressure should stay focused on plan materialization rather than jobs-planning refresh cadence: materializations {materializations}, refresh runs {jobs_refresh_runs}"
    );

    PerfWorkloadRunOutput {
        cadence: snapshot_simulation_cadence(harness.world()),
        summaries: PerfRunSummaries::default(),
    }
}

fn run_sandbox_jobs_input_churn_workload(
    collector: &PerformanceCollector,
) -> PerfWorkloadRunOutput {
    const SIMULATED_SECONDS: u32 = 45;
    const BASE_SANDBOX_CITIZEN_COUNT: u64 = 8;

    let _collector_session = collector.activate();
    let _workload_scope = PerfTimingScope::start("workload", "sandbox_jobs_input_churn");
    let (mut harness, fixture) = build_sandbox_jobs_input_churn_harness();
    install_performance_collection(harness.app_mut());

    let mut next_spawn = 0usize;
    for second in 0..SIMULATED_SECONDS {
        if second % 12 == 0 && next_spawn < fixture.citizen_spawn_positions.len() {
            let citizen_index = next_spawn + 1;
            let position = fixture.citizen_spawn_positions[next_spawn];
            harness.mutate_player_named(
                format!("spawn jobs churn citizen {citizen_index}"),
                move |app, settlement| {
                    let mut fixture =
                        SettlementFixtureBuilder::existing(app.world_mut(), settlement);
                    fixture.citizen(&format!("Jobs Churn Citizen {citizen_index}"), position);
                },
            );
            next_spawn += 1;
        }

        harness
            .queue_player_resource_target(fixture.sticks, 144 + (second % 4) * 12)
            .queue_player_resource_target(
                fixture.wooden_harpoon,
                if second % 2 == 0 { 4 } else { 6 },
            )
            .queue_player_labor_priority(
                WorkCategory::Gathering,
                if second % 2 == 0 { 3 } else { 1 },
            )
            .queue_player_labor_priority(WorkCategory::Hauling, if second % 3 == 0 { 3 } else { 2 })
            .queue_player_labor_priority(
                WorkCategory::Processing,
                if second % 2 == 0 { 3 } else { 1 },
            )
            .queue_inventory_edit(
                fixture.starter_stash,
                fixture.sticks,
                InventoryPerturbation::SetStable(36 + (second % 5) * 8),
            )
            .advance_seconds(1);
    }

    let final_snapshot = harness.assert_player_read_model_consistent();
    let wooden_harpoons = settlement_stock_amount(&final_snapshot.storage, fixture.wooden_harpoon);

    assert!(
        wooden_harpoons > 0 || has_wooden_harpoon_recipe_pressure(&final_snapshot.jobs),
        "jobs input churn workload should still keep wooden harpoon production pressure while planning inputs churn: {final_snapshot:?}"
    );
    assert!(
        metric_counter(collector, "JobsPlanningDirtying", "runs") >= u64::from(SIMULATED_SECONDS),
        "jobs input churn should mark planning inputs dirty on most simulated seconds"
    );
    assert!(
        metric_counter(collector, "JobsPlanningSnapshot", "refresh_runs")
            >= u64::from(SIMULATED_SECONDS),
        "jobs input churn should refresh the planning snapshot on most simulated seconds"
    );
    assert!(
        metric_counter(collector, "JobsPlanningSnapshot", "citizen_rows_total")
            > u64::from(SIMULATED_SECONDS) * BASE_SANDBOX_CITIZEN_COUNT,
        "jobs input churn should grow planning snapshot citizen rows beyond the authored sandbox baseline"
    );
    assert!(
        metric_timing_count(
            collector,
            "JobsPlanningSnapshot",
            "materialize_dirty_settlements"
        ) > 0,
        "jobs input churn should attribute dirty-settlement materialization work"
    );
    assert!(
        metric_timing_count(
            collector,
            "JobsPlanningSnapshot",
            "collect_directly_changed_settlements"
        ) == 0,
        "jobs input churn should no longer pay for broad changed-row classification work"
    );
    assert!(
        metric_timing_count(
            collector,
            "JobsPlanningSnapshot",
            "filter_dirty_settlements"
        ) > 0,
        "jobs input churn should attribute dirty-settlement filtering work"
    );
    assert!(
        metric_timing_count(
            collector,
            "JobsPlanningSnapshot",
            "classify_reusable_fragments"
        ) > 0,
        "jobs input churn should attribute reusable-fragment classification work"
    );
    assert!(
        metric_timing_count(collector, "JobsPlanningSnapshot", "collect_inputs") > 0,
        "jobs input churn should attribute planning input-cache refresh work"
    );
    assert!(
        metric_timing_count(
            collector,
            "JobsPlanningSnapshot",
            "sync_dirty_inputs_system"
        ) > 0,
        "jobs input churn should attribute the full dirty-input refresh system cost"
    );
    assert!(
        metric_timing_count(
            collector,
            "JobsPlanningSnapshot",
            "planning_cache_refresh_phase"
        ) > 0,
        "jobs input churn should attribute the full planning-cache refresh phase"
    );
    assert!(
        metric_timing_count(collector, "JobsPlanningSnapshot", "build_refresh_state") > 0,
        "jobs input churn should attribute refresh-state setup work"
    );
    assert!(
        metric_timing_count(
            collector,
            "JobsPlanningSnapshot",
            "build_fragment_workstation"
        ) > 0,
        "jobs input churn should attribute workstation fragment rebuild work"
    );
    assert!(
        metric_timing_count(
            collector,
            "JobsPlanningSnapshot",
            "compute_invalidated_job_families"
        ) > 0,
        "jobs input churn should attribute invalidation-family computation work"
    );
    assert!(
        metric_timing_count(
            collector,
            "JobsPlanningSnapshot",
            "apply_snapshot_bookkeeping"
        ) > 0,
        "jobs input churn should attribute snapshot bookkeeping work"
    );
    assert!(
        metric_timing_count(
            collector,
            "JobsPlanningSnapshot",
            "refresh_dirty_snapshot_system"
        ) > 0,
        "jobs input churn should attribute the full snapshot refresh system cost"
    );
    assert!(
        metric_timing_count(
            collector,
            "JobsPlanningSnapshot",
            "planning_cache_refresh_residual"
        ) > 0,
        "jobs input churn should isolate any remaining planning-cache refresh gap to a named residual seam"
    );
    assert!(
        metric_counter(collector, "JobsWorkstationInputSync", "created_jobs") > 0,
        "jobs input churn should create workstation input jobs"
    );
    assert!(
        metric_counter(collector, "JobsPublicStorageHaulSync", "created_jobs") > 0,
        "jobs input churn should create public-storage haul jobs while stash contents churn"
    );
    assert!(
        metric_counter(collector, "JobsRecipeExecutionSync", "runs")
            >= u64::from(SIMULATED_SECONDS),
        "jobs input churn should repeatedly refresh recipe execution jobs"
    );

    PerfWorkloadRunOutput {
        cadence: snapshot_simulation_cadence(harness.world()),
        summaries: PerfRunSummaries::default(),
    }
}

fn build_sandbox_jobs_construction_workstation_pressure_harness() -> (
    ScenarioPerturbationHarness,
    JobsConstructionWorkstationPressureFixture,
) {
    const EXTRA_CAMPFIRE_SITES: usize = 6;

    let sticks = ResourceId::from_authored_key("sticks");
    let stone = ResourceId::from_authored_key("stone");
    let wooden_harpoon = ResourceId::from_authored_key("wooden_harpoon");
    let mut settlement = Entity::PLACEHOLDER;
    let mut starter_stash = Entity::PLACEHOLDER;
    let mut crafters_hut_input = Entity::PLACEHOLDER;
    let mut site_positions = Vec::new();

    let harness = ScenarioPerturbationHarness::sandbox().with_setup(|app, player| {
        settlement = player;
        let world = app.world_mut();
        world
            .entity_mut(settlement)
            .remove::<ScenarioProgressionState>();

        starter_stash = find_player_starter_stash(world, settlement);
        let crafters_hut = find_player_building(world, settlement, "crafters_hut");
        let buffers = world
            .get::<WorkstationBufferEntities>(crafters_hut)
            .copied()
            .expect("sandbox crafter's hut should expose workstation buffers");
        crafters_hut_input = buffers.input();

        let open_cells = nearby_player_open_cells(world, settlement);
        assert!(
            open_cells.len() >= EXTRA_CAMPFIRE_SITES,
            "expected enough nearby open cells to place additional campfire sites"
        );
        site_positions = open_cells.into_iter().take(EXTRA_CAMPFIRE_SITES).collect();

        set_inventory_stable_amount(world, starter_stash, sticks, 160);
        set_inventory_stable_amount(world, starter_stash, stone, 64);
        mark_dirty_settlement_storage_summaries(world, vec![settlement]);
    });

    (
        harness,
        JobsConstructionWorkstationPressureFixture {
            starter_stash,
            crafters_hut_input,
            sticks,
            stone,
            wooden_harpoon,
            site_positions,
        },
    )
}

fn run_sandbox_jobs_construction_workstation_pressure_workload(
    collector: &PerformanceCollector,
) -> PerfWorkloadRunOutput {
    const SIMULATED_SECONDS: u32 = 45;

    let _collector_session = collector.activate();
    let _workload_scope =
        PerfTimingScope::start("workload", "sandbox_jobs_construction_workstation_pressure");
    let (mut harness, fixture) = build_sandbox_jobs_construction_workstation_pressure_harness();
    install_performance_collection(harness.app_mut());

    let mut next_site = 0usize;
    for second in 0..SIMULATED_SECONDS {
        if second % 3 == 0 && next_site < fixture.site_positions.len() {
            harness.queue_player_construction_site(
                BuildingContentId::from("campfire"),
                fixture.site_positions[next_site],
            );
            next_site += 1;
        }

        harness
            .queue_player_resource_target(
                fixture.wooden_harpoon,
                if second % 2 == 0 { 5 } else { 7 },
            )
            .queue_inventory_edit(
                fixture.starter_stash,
                fixture.sticks,
                InventoryPerturbation::SetStable(160 + (second % 4) * 16),
            )
            .queue_inventory_edit(
                fixture.starter_stash,
                fixture.stone,
                InventoryPerturbation::SetStable(64 + (second % 3) * 8),
            )
            .queue_inventory_edit(
                fixture.crafters_hut_input,
                fixture.sticks,
                InventoryPerturbation::SetStable(if second % 2 == 0 { 0 } else { 2 }),
            )
            .advance_seconds(1);
    }

    let final_snapshot = harness.assert_player_read_model_consistent();
    let wooden_harpoons = settlement_stock_amount(&final_snapshot.storage, fixture.wooden_harpoon);
    let active_construction_sites = final_snapshot
        .construction_sites
        .iter()
        .filter(|site| site.state != ConstructionState::Planned)
        .count();

    assert!(
        wooden_harpoons > 0 || has_wooden_harpoon_recipe_pressure(&final_snapshot.jobs),
        "construction/workstation jobs pressure should still keep wooden harpoon production pressure: {final_snapshot:?}"
    );
    assert!(
        active_construction_sites > 0,
        "construction/workstation jobs pressure should push at least one site beyond planned: {final_snapshot:?}"
    );
    assert!(
        metric_counter(collector, "JobsPlanningDirtying", "runs") >= u64::from(SIMULATED_SECONDS),
        "construction/workstation jobs pressure should keep planning inputs dirty"
    );
    assert!(
        metric_counter(collector, "JobsConstructionSupplySync", "created_jobs") > 0,
        "construction/workstation jobs pressure should create construction supply jobs"
    );
    assert!(
        metric_counter(
            collector,
            "JobsPlanningSnapshot",
            "construction_site_rows_total"
        ) > 360,
        "construction/workstation jobs pressure should amplify construction-site snapshot churn"
    );
    assert!(
        metric_counter(collector, "JobsConstructionWorkSync", "created_jobs") > 0,
        "construction/workstation jobs pressure should create construction work jobs"
    );
    assert!(
        metric_counter(collector, "JobsWorkstationInputSync", "created_jobs") > 0,
        "construction/workstation jobs pressure should create workstation input jobs"
    );
    assert!(
        metric_counter(collector, "JobsRecipeExecutionSync", "runs")
            >= u64::from(SIMULATED_SECONDS),
        "construction/workstation jobs pressure should repeatedly refresh recipe execution jobs"
    );
    assert!(
        metric_counter(
            collector,
            "JobsPlanningSnapshot",
            "cache_in_place_updates_total"
        ) > 0,
        "construction/workstation jobs pressure should exercise cache in-place diffs"
    );
    assert!(
        metric_counter(
            collector,
            "JobsPlanningSnapshot",
            "snapshot_in_place_updates_total"
        ) > 0,
        "construction/workstation jobs pressure should exercise snapshot in-place diffs"
    );
    assert!(
        metric_counter(
            collector,
            "JobsPlanningSnapshot",
            "cache_workstation_rows_updated_total"
        ) > 0,
        "construction/workstation jobs pressure should update workstation cache rows in place"
    );
    assert!(
        metric_counter(
            collector,
            "JobsPlanningSnapshot",
            "snapshot_construction_site_rows_updated_total"
        ) > 0,
        "construction/workstation jobs pressure should update construction snapshot rows in place"
    );
    PerfWorkloadRunOutput {
        cadence: snapshot_simulation_cadence(harness.world()),
        summaries: PerfRunSummaries::default(),
    }
}

fn build_sandbox_ui_read_model_pressure_harness()
-> (ScenarioPerturbationHarness, UiReadModelPressureFixture) {
    let sticks = ResourceId::from_authored_key("sticks");
    let wooden_harpoon = ResourceId::from_authored_key("wooden_harpoon");
    let mut settlement = Entity::PLACEHOLDER;
    let mut starter_stash = Entity::PLACEHOLDER;

    let harness = ScenarioPerturbationHarness::sandbox().with_setup(|app, player| {
        settlement = player;
        let world = app.world_mut();
        world
            .entity_mut(settlement)
            .remove::<ScenarioProgressionState>();
        starter_stash = find_player_starter_stash(world, settlement);
        set_inventory_stable_amount(world, starter_stash, sticks, 48);
        mark_dirty_settlement_storage_summaries(world, vec![settlement]);
    });

    (
        harness,
        UiReadModelPressureFixture {
            starter_stash,
            sticks,
            wooden_harpoon,
        },
    )
}

fn run_sandbox_ui_read_model_pressure_workload(
    collector: &PerformanceCollector,
) -> PerfWorkloadRunOutput {
    const SIMULATED_SECONDS: u32 = 30;

    let _collector_session = collector.activate();
    let _workload_scope = PerfTimingScope::start("workload", "sandbox_ui_read_model_pressure");
    let (mut harness, fixture) = build_sandbox_ui_read_model_pressure_harness();
    install_performance_collection(harness.app_mut());

    for second in 0..SIMULATED_SECONDS {
        harness
            .queue_player_resource_target(fixture.sticks, 100 + (second % 5) * 8)
            .queue_player_resource_target(
                fixture.wooden_harpoon,
                if second % 2 == 0 { 3 } else { 5 },
            )
            .queue_player_labor_priority(
                WorkCategory::Gathering,
                if second % 2 == 0 { 3 } else { 1 },
            )
            .queue_player_labor_priority(WorkCategory::Hauling, if second % 3 == 0 { 3 } else { 2 })
            .queue_inventory_edit(
                fixture.starter_stash,
                fixture.sticks,
                InventoryPerturbation::SetStable(32 + (second % 4) * 8),
            )
            .advance_seconds(1);
    }

    let refresh_runs = ui_frame_projection_refresh_runs(collector);
    let noop_refreshes = metric_counter(collector, "UiFrameReadModel", "noop_refreshes_total");
    let management_refreshes =
        metric_counter(collector, "UiFrameReadModel", "management_refreshes_total");
    let management_action_refreshes = metric_counter(
        collector,
        "UiFrameReadModel",
        "management_action_refreshes_total",
    );
    let management_value_refreshes = metric_counter(
        collector,
        "UiFrameReadModel",
        "management_value_refreshes_total",
    );
    let projection_refresh_runs = metric_timing_count(collector, "UiPhaseSet", "ProjectionRefresh");
    let interactions_runs = metric_timing_count(collector, "UiPhaseSet", "Interactions");
    let widget_sync_runs = metric_timing_count(collector, "UiPhaseSet", "WidgetSync");

    assert!(
        projection_refresh_runs >= u64::from(SIMULATED_SECONDS),
        "UI projection refresh phase should run at least once per simulated second, saw {projection_refresh_runs}"
    );
    assert!(
        interactions_runs >= u64::from(SIMULATED_SECONDS),
        "UI interactions phase should run at least once per simulated second, saw {interactions_runs}"
    );
    assert!(
        widget_sync_runs >= u64::from(SIMULATED_SECONDS),
        "UI widget sync phase should run at least once per simulated second, saw {widget_sync_runs}"
    );
    assert!(
        refresh_runs >= u64::from(SIMULATED_SECONDS),
        "UI frame read-model should refresh at least once per simulated second, saw {refresh_runs}"
    );
    assert!(
        noop_refreshes < refresh_runs,
        "UI read-model pressure should produce genuine section refreshes: {noop_refreshes} noops vs {refresh_runs} total runs"
    );
    assert!(
        management_refreshes >= u64::from(SIMULATED_SECONDS) / 2,
        "UI read-model pressure should refresh the management section from target and priority churn: saw {management_refreshes}"
    );
    assert!(
        management_value_refreshes >= u64::from(SIMULATED_SECONDS) / 2,
        "UI read-model pressure should refresh management values from target and priority churn: saw {management_value_refreshes}"
    );
    assert!(
        management_action_refreshes <= 2,
        "UI read-model pressure should avoid repeated management action refreshes without build-placement or unlock churn: saw {management_action_refreshes}"
    );

    PerfWorkloadRunOutput {
        cadence: snapshot_simulation_cadence(harness.world()),
        summaries: PerfRunSummaries::default(),
    }
}

fn build_sandbox_ui_projection_refresh_pressure_harness() -> (
    ScenarioPerturbationHarness,
    UiProjectionRefreshPressureFixture,
) {
    const EXTRA_CAMPFIRE_SITES: usize = 5;

    let sticks = ResourceId::from_authored_key("sticks");
    let stone = ResourceId::from_authored_key("stone");
    let wooden_harpoon = ResourceId::from_authored_key("wooden_harpoon");
    let mut settlement = Entity::PLACEHOLDER;
    let mut starter_stash = Entity::PLACEHOLDER;
    let mut site_positions = Vec::new();

    let harness = ScenarioPerturbationHarness::sandbox().with_setup(|app, player| {
        settlement = player;
        let world = app.world_mut();
        world
            .entity_mut(settlement)
            .remove::<ScenarioProgressionState>();
        starter_stash = find_player_starter_stash(world, settlement);
        let open_cells = nearby_player_open_cells(world, settlement);
        assert!(
            open_cells.len() >= EXTRA_CAMPFIRE_SITES,
            "expected enough nearby open cells to place campfire sites for UI projection pressure"
        );
        site_positions = open_cells.into_iter().take(EXTRA_CAMPFIRE_SITES).collect();
        set_inventory_stable_amount(world, starter_stash, sticks, 160);
        set_inventory_stable_amount(world, starter_stash, stone, 64);
        mark_dirty_settlement_storage_summaries(world, vec![settlement]);
    });

    (
        harness,
        UiProjectionRefreshPressureFixture {
            starter_stash,
            sticks,
            stone,
            wooden_harpoon,
            site_positions,
        },
    )
}

fn run_sandbox_ui_projection_refresh_pressure_workload(
    collector: &PerformanceCollector,
) -> PerfWorkloadRunOutput {
    const SIMULATED_SECONDS: u32 = 30;

    let _collector_session = collector.activate();
    let _workload_scope =
        PerfTimingScope::start("workload", "sandbox_ui_projection_refresh_pressure");
    let (mut harness, fixture) = build_sandbox_ui_projection_refresh_pressure_harness();
    install_performance_collection(harness.app_mut());

    let mut next_site = 0usize;
    for second in 0..SIMULATED_SECONDS {
        if second % 6 == 0 && next_site < fixture.site_positions.len() {
            harness.queue_player_construction_site(
                BuildingContentId::from("campfire"),
                fixture.site_positions[next_site],
            );
            next_site += 1;
        }

        harness
            .queue_player_resource_target(
                fixture.wooden_harpoon,
                if second % 2 == 0 { 3 } else { 5 },
            )
            .queue_player_resource_target(fixture.sticks, 80 + (second % 4) * 8)
            .queue_player_labor_priority(
                WorkCategory::Construction,
                if second % 2 == 0 { 3 } else { 2 },
            )
            .queue_inventory_edit(
                fixture.starter_stash,
                fixture.sticks,
                InventoryPerturbation::SetStable(160 + (second % 4) * 16),
            )
            .queue_inventory_edit(
                fixture.starter_stash,
                fixture.stone,
                InventoryPerturbation::SetStable(64 + (second % 3) * 8),
            )
            .advance_seconds(1);
    }

    let projection_refresh_runs = metric_timing_count(collector, "UiPhaseSet", "ProjectionRefresh");
    let interactions_runs = metric_timing_count(collector, "UiPhaseSet", "Interactions");
    let widget_sync_runs = metric_timing_count(collector, "UiPhaseSet", "WidgetSync");
    let refresh_runs = ui_frame_projection_refresh_runs(collector);
    let noop_refreshes = metric_counter(collector, "UiFrameReadModel", "noop_refreshes_total");
    let management_refreshes =
        metric_counter(collector, "UiFrameReadModel", "management_refreshes_total");
    let management_action_refreshes = metric_counter(
        collector,
        "UiFrameReadModel",
        "management_action_refreshes_total",
    );
    let management_value_refreshes = metric_counter(
        collector,
        "UiFrameReadModel",
        "management_value_refreshes_total",
    );

    assert!(
        projection_refresh_runs >= u64::from(SIMULATED_SECONDS),
        "UI projection refresh phase should run at least once per simulated second, saw {projection_refresh_runs}"
    );
    assert!(
        interactions_runs >= u64::from(SIMULATED_SECONDS),
        "UI interactions phase should run at least once per simulated second, saw {interactions_runs}"
    );
    assert!(
        widget_sync_runs >= u64::from(SIMULATED_SECONDS),
        "UI widget sync phase should run at least once per simulated second, saw {widget_sync_runs}"
    );
    assert!(
        refresh_runs >= u64::from(SIMULATED_SECONDS),
        "UI frame read-model should refresh at least once per simulated second, saw {refresh_runs}"
    );
    assert!(
        noop_refreshes < refresh_runs,
        "UI projection refresh pressure should produce genuine read-model work: {noop_refreshes} noops vs {refresh_runs} total runs"
    );
    assert!(
        management_refreshes >= u64::from(SIMULATED_SECONDS) / 2,
        "UI projection refresh pressure should refresh the management section from target and priority churn: saw {management_refreshes}"
    );
    assert!(
        management_value_refreshes >= u64::from(SIMULATED_SECONDS) / 2,
        "UI projection refresh pressure should refresh management values from target churn: saw {management_value_refreshes}"
    );
    assert!(
        management_action_refreshes <= 2,
        "UI projection refresh pressure should avoid repeated management action refreshes without build-placement or unlock churn: saw {management_action_refreshes}"
    );

    PerfWorkloadRunOutput {
        cadence: snapshot_simulation_cadence(harness.world()),
        summaries: PerfRunSummaries::default(),
    }
}

fn run_sandbox_world_exploration_pressure_workload(
    collector: &PerformanceCollector,
) -> PerfWorkloadRunOutput {
    const ACTIVE_SECONDS: u32 = 16;
    const SETTLE_AFTER_REVEAL_SECONDS: u32 = 1;
    const STEADY_STATE_SECONDS: u32 = 9;
    const STARTING_DISCOVERY_CELLS: u32 = 81;

    let _collector_session = collector.activate();
    let _workload_scope = PerfTimingScope::start("workload", "sandbox_world_exploration_pressure");
    let mut harness = configured_sandbox_world_exploration_pressure_harness();
    install_performance_collection(harness.app_mut());
    initialize_world_exploration_pressure_presentation_assets(harness.app_mut());

    harness.advance_seconds(ACTIVE_SECONDS);

    let discovered_cells_after_active = harness
        .world()
        .resource::<WorldExplorationState>()
        .discovered_cell_count();
    let visible_revision_after_active = harness
        .world()
        .resource::<WorldExplorationState>()
        .visible_revision();

    assert!(
        discovered_cells_after_active > STARTING_DISCOVERY_CELLS,
        "exploration pressure should reveal beyond the starting discovery patch, saw {discovered_cells_after_active} discovered cells"
    );
    assert!(
        metric_counter(collector, "WorldExploration", "refresh_runs_total") > 0,
        "exploration pressure should record citizen reveal refresh work"
    );
    assert!(
        metric_counter(
            collector,
            "WorldExploration",
            "newly_discovered_cells_total"
        ) > 0,
        "exploration pressure should discover new cells"
    );
    assert!(
        metric_counter(collector, "AiPlanning", "roam_frontier_plans_total") > 0,
        "exploration pressure should exercise roam frontier planning"
    );
    assert!(
        metric_counter(collector, "JobsPlanningDirtying", "runs") > 0,
        "exploration pressure should dirty jobs planning while discovery changes land"
    );
    assert!(
        metric_counter(collector, "JobsPlanningSnapshot", "refresh_runs") > 0,
        "exploration pressure should refresh jobs planning snapshots after discovery churn"
    );
    assert!(
        metric_counter(
            collector,
            "PresentationTerrain",
            "terrain_surface_dirty_total"
        ) > 0
            && metric_counter(
                collector,
                "PresentationTerrain",
                "terrain_feature_dirty_total"
            ) > 0,
        "exploration pressure should dirty both terrain surface and feature refresh lanes"
    );

    harness.mutate_player_named("reveal entire world", |app, settlement| {
        let world = app.world_mut();
        crate::gameplay::world::testing::exploration::reveal_entire_world_for_tests(world);
        let citizens = world
            .query_filtered::<(Entity, &BelongsToSettlement), With<crate::gameplay::settlement::Citizen>>()
            .iter(world)
            .filter_map(|(entity, belongs_to)| (belongs_to.settlement() == settlement).then_some(entity))
            .collect::<Vec<_>>();
        for citizen in citizens {
            world.entity_mut(citizen)
                .insert(LifeState::Dead)
                .insert(CurrentIntention::Idle)
                .remove::<CurrentActivityPlan>()
                .remove::<ActiveTimedPrimitive>()
                .remove::<MoveToTarget>()
                .remove::<NavigationRoute>();
        }
    });
    harness.advance_seconds(SETTLE_AFTER_REVEAL_SECONDS);

    let ground_sync_runs_after_reveal =
        metric_timing_count(collector, "PresentationTerrain", "sync_ground_visual");
    let terrain_sync_runs_after_reveal =
        metric_timing_count(collector, "PresentationTerrain", "sync_terrain_visuals");
    let visible_revision_after_reveal = harness
        .world()
        .resource::<WorldExplorationState>()
        .visible_revision();
    assert!(
        visible_revision_after_reveal > visible_revision_after_active,
        "revealing the whole world should advance visibility revisions"
    );
    assert!(
        metric_counter(collector, "PresentationTerrain", "exploration_dirty_total") > 0,
        "exploration pressure should record presentation dirtying from exploration changes"
    );

    harness.advance_seconds(STEADY_STATE_SECONDS);

    let ground_sync_runs_after_steady =
        metric_timing_count(collector, "PresentationTerrain", "sync_ground_visual");
    let terrain_sync_runs_after_steady =
        metric_timing_count(collector, "PresentationTerrain", "sync_terrain_visuals");
    assert_eq!(
        ground_sync_runs_after_steady, ground_sync_runs_after_reveal,
        "steady-state frames without discovery changes should not keep rebuilding the ground mesh"
    );
    assert_eq!(
        terrain_sync_runs_after_steady, terrain_sync_runs_after_reveal,
        "steady-state frames without discovery changes should not keep rebuilding terrain feature visuals"
    );
    assert!(
        metric_counter(
            collector,
            "PresentationTerrain",
            "steady_state_clean_runs_total"
        ) > 0,
        "steady-state frames should stay on the clean terrain-dirtying path"
    );

    PerfWorkloadRunOutput {
        cadence: snapshot_simulation_cadence(harness.world()),
        summaries: PerfRunSummaries::default(),
    }
}

fn run_sandbox_five_minute_soak_workload(
    collector: &PerformanceCollector,
) -> PerfWorkloadRunOutput {
    run_scenario_probe_workload(
        collector,
        "sandbox-five-minute-soak",
        ScenarioAutonomyProbeSpec::new(scenario_ids::SANDBOX, 300)
            .with_setup(configure_perf_collection_only)
            .with_diagnostic_label("sandbox-five-minute-soak"),
        expect_sandbox_soak_probe,
    )
}

fn run_scenario_probe_workload(
    collector: &PerformanceCollector,
    scope_name: &str,
    spec: ScenarioAutonomyProbeSpec,
    expectation: fn(&SettlementAutonomyReport),
) -> PerfWorkloadRunOutput {
    let _collector_session = collector.activate();
    let _workload_scope = PerfTimingScope::start("workload", scope_name);
    let probe = run_scenario_autonomy_probe(spec);
    expectation(&probe.report);
    let cadence = snapshot_simulation_cadence(probe.app.world());

    PerfWorkloadRunOutput {
        cadence,
        summaries: PerfRunSummaries {
            autonomy: Some(PerfAutonomySummary::from(&probe.report)),
        },
    }
}

#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
struct SimulationOnlyPerformanceWorkload;

fn presentation_work_enabled(sim_only: Option<Res<SimulationOnlyPerformanceWorkload>>) -> bool {
    sim_only.is_none()
}

fn disable_presentation_work(app: &mut App) {
    app.insert_resource(SimulationOnlyPerformanceWorkload);
    app.configure_sets(
        Update,
        crate::gameplay::GameplayFrameSet::Presentation.run_if(presentation_work_enabled),
    );
}

fn configure_perf_collection_only(app: &mut App, _settlement: Entity) {
    install_performance_collection(app);
}

fn configure_perf_collection_only_sim_only(app: &mut App, _settlement: Entity) {
    install_performance_collection(app);
    disable_presentation_work(app);
}

fn configure_perf_guided_progression_probe(app: &mut App, settlement: Entity) {
    install_performance_collection(app);
    configure_guided_progression_autonomy_probe(app, settlement);
}

fn configure_perf_guided_progression_probe_sim_only(app: &mut App, settlement: Entity) {
    install_performance_collection(app);
    disable_presentation_work(app);
    configure_guided_progression_autonomy_probe(app, settlement);
}

fn configure_perf_guided_soak_probe(app: &mut App, settlement: Entity) {
    install_performance_collection(app);
    configure_guided_autonomy_scenario(app, settlement);
}

fn configure_perf_sandbox_second_wave_probe(app: &mut App, settlement: Entity) {
    install_performance_collection(app);
    configure_sandbox_second_wave_autonomy_probe(app, settlement);
}

fn configure_perf_sandbox_food_preservation_probe(app: &mut App, settlement: Entity) {
    install_performance_collection(app);
    configure_sandbox_food_preservation_autonomy_probe(app, settlement);
}

fn configure_perf_sandbox_field_pressure_probe(app: &mut App, settlement: Entity) {
    install_performance_collection(app);
    configure_sandbox_field_pressure_autonomy_probe(app, settlement);
    app.world_mut()
        .resource_mut::<GameTimeConfig>()
        .seconds_per_game_hour = 0.08;
}

fn configure_perf_sandbox_small_field_profile_probe(app: &mut App, settlement: Entity) {
    install_performance_collection(app);
    configure_sandbox_small_field_profile_autonomy_probe(app, settlement);
    app.world_mut()
        .resource_mut::<GameTimeConfig>()
        .seconds_per_game_hour = 0.08;
}

fn configure_perf_sandbox_small_field_session_baseline_probe(app: &mut App, settlement: Entity) {
    configure_perf_sandbox_small_field_profile_probe(app, settlement);
    app.insert_resource(crate::gameplay::ai::WorkSessionCapPolicy {
        max_jobs: 1,
        max_field_cells: 1,
        max_carried_input_units: 1,
        max_output_units: 1,
        max_route_steps: 1,
        ..crate::gameplay::ai::WorkSessionCapPolicy::default()
    });
}

#[cfg(test)]
fn configure_perf_sandbox_max_field_profile_probe(app: &mut App, settlement: Entity) {
    install_performance_collection(app);
    configure_sandbox_max_field_profile_autonomy_probe(app, settlement);
    app.world_mut()
        .resource_mut::<GameTimeConfig>()
        .seconds_per_game_hour = 0.08;
}

fn expect_guided_soak_probe(report: &SettlementAutonomyReport) {
    report.expect_preset(SettlementAutonomyExpectationPreset::GuidedSoak);
}

fn expect_sandbox_medium_regression_probe(report: &SettlementAutonomyReport) {
    report.expect_preset(SettlementAutonomyExpectationPreset::SandboxFoodStability);
    report.expect_preset(SettlementAutonomyExpectationPreset::SandboxLiveHunt {
        completion_by_second: Some(240),
    });
    report.expect_preset(SettlementAutonomyExpectationPreset::SandboxExpansionPressure);
    report.expect_preset(SettlementAutonomyExpectationPreset::SandboxFirstWinter);
}

fn expect_sandbox_second_wave_progression_probe(report: &SettlementAutonomyReport) {
    report.expect_progression_stage_seconds(
        "second_wave",
        &[1],
        "sandbox second wave should trigger on the first simulated second after the authored starting sites clear",
    );
}

fn expect_sandbox_food_preservation_probe(report: &SettlementAutonomyReport) {
    report.expect_preset(SettlementAutonomyExpectationPreset::SandboxFoodStability);
    assert!(
        report.counters.peak_passive_unattended_workbench_slots >= 1,
        "expected unattended drying slots; observed peak_passive_unattended_workbench_slots={}",
        report.counters.peak_passive_unattended_workbench_slots
    );
    assert!(
        report
            .counters
            .peak_ready_to_unload_unattended_workbench_slots
            >= 1,
        "expected unattended drying to reach unload-ready state; observed peak_ready_to_unload_unattended_workbench_slots={}",
        report
            .counters
            .peak_ready_to_unload_unattended_workbench_slots
    );
    assert!(
        report.final_ready_food_owned > 0 || report.final_stable_food_owned > 0,
        "expected preserved food availability; observed final_ready_food_owned={}, final_stable_food_owned={}",
        report.final_ready_food_owned,
        report.final_stable_food_owned
    );
}

fn expect_sandbox_cultivated_field_rollover_pressure_probe(report: &SettlementAutonomyReport) {
    report.expect_signal(
        AutonomySignal::FieldPlowed,
        "field rollover pressure should plow cultivated fields during the first spring",
    );
    report.expect_signal(
        AutonomySignal::FieldSown,
        "field rollover pressure should sow cultivated fields after plowing them",
    );
    report.expect_signal(
        AutonomySignal::GrainThreshed,
        "field rollover pressure should drive seed-chain threshing pressure during the farming loop",
    );
    report.expect_no_deaths(
        "field rollover pressure should keep the settlement alive while the farming loop runs",
    );
}

fn expect_sandbox_cultivated_field_profile_probe(report: &SettlementAutonomyReport) {
    report.expect_signal(
        AutonomySignal::FieldPlowed,
        "field profile workloads should plow cultivated fields during the first spring",
    );
    report.expect_signal(
        AutonomySignal::FieldSown,
        "field profile workloads should sow cultivated fields after plowing them",
    );
    report.expect_no_deaths(
        "field profile workloads should keep the settlement alive during the profiling window",
    );
}

fn expect_sandbox_soak_probe(report: &SettlementAutonomyReport) {
    report.expect_preset(SettlementAutonomyExpectationPreset::SandboxSoak);
}

fn expect_procgen_runtime_activation_probe(report: &SettlementAutonomyReport) {
    report.expect_no_deaths(
        "procedural runtime activation should not kill the starter population in the first two minutes",
    );
    report.expect_signal(
        AutonomySignal::ActiveGatherOrHaulJob,
        "procedural runtime activation should enter active gather or haul work early",
    );
    report.expect_signal(
        AutonomySignal::ReadyFoodInStorage,
        "procedural runtime activation should keep ready food flowing into storage",
    );
    report.expect_signal(
        AutonomySignal::RenewableFoodHarvested,
        "procedural runtime activation should harvest renewable food during the first activation window",
    );
    report.expect_max_idle_deficit_streak(
        24,
        "procedural runtime activation should avoid extended idle food deficits during the opening window",
    );
}

fn live_loop_config(target_virtual_seconds: u64) -> LiveLoopCadenceConfig {
    LiveLoopCadenceConfig {
        speed: 1.0,
        frame_duration: Duration::from_millis(33),
        fixed_timestep: GameplayClockPolicy::FIXED_TIMESTEP,
        target_virtual_duration: Duration::from_secs(target_virtual_seconds),
        max_frames: 20_000,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        PerfWorkloadDefinition, PerfWorkloadRunOutput, available_perf_workloads,
        find_perf_workload_by_id, metric_counter, metric_group_total_ns, metric_timing_count,
        run_guided_medium_duration_regression_sim_only_workload,
        run_guided_medium_duration_regression_workload,
        run_procgen_runtime_bounded_v1_activation_workload,
        run_procgen_startup_bounded_v1_workload, run_procgen_startup_forager_shore_v1_workload,
        run_procgen_startup_ridge_push_v1_workload,
        run_sandbox_ai_plan_materialization_pressure_workload,
        run_sandbox_cultivated_field_rollover_pressure_workload,
        run_sandbox_food_preservation_throughput_workload,
        run_sandbox_jobs_construction_workstation_pressure_workload,
        run_sandbox_jobs_input_churn_workload, run_sandbox_max_field_profile_workload,
        run_sandbox_medium_duration_regression_sim_only_workload,
        run_sandbox_medium_duration_regression_workload,
        run_sandbox_navigation_blocker_pressure_workload, run_sandbox_small_field_profile_workload,
        run_sandbox_small_field_session_baseline_workload,
        run_sandbox_small_field_session_workload,
        run_sandbox_ui_projection_refresh_pressure_workload,
        run_sandbox_ui_read_model_pressure_workload,
        run_sandbox_world_exploration_pressure_workload, ui_frame_projection_refresh_runs,
    };
    use crate::gameplay::testing::performance::PerformanceCollector;
    use crate::gameplay::world::preset_ids;

    #[test]
    fn workload_catalog_exposes_stable_ids() {
        let ids = available_perf_workloads()
            .iter()
            .map(|workload| workload.id)
            .collect::<Vec<_>>();

        assert_eq!(
            ids,
            vec![
                "guided-medium-regression",
                "guided-medium-regression-sim-only",
                "guided-five-minute-soak",
                "sandbox-medium-regression",
                "sandbox-medium-regression-sim-only",
                "sandbox-second-wave-progression",
                "sandbox-food-preservation-throughput",
                "sandbox-cultivated-field-rollover-pressure",
                "sandbox-small-field-session-baseline",
                "sandbox-small-field-session-profile",
                "sandbox-navigation-blocker-pressure",
                "sandbox-ai-plan-materialization-pressure",
                "sandbox-jobs-input-churn",
                "sandbox-jobs-construction-workstation-pressure",
                "sandbox-ui-read-model-pressure",
                "sandbox-ui-projection-refresh-pressure",
                "sandbox-world-exploration-pressure",
                "sandbox-five-minute-soak",
                "guided-opening-live-loop-120s",
                "procgen-startup-bounded-v1",
                "procgen-startup-forager-shore-v1",
                "procgen-startup-ridge-push-v1",
                "procgen-runtime-bounded-v1-activation",
                "sandbox-live-loop-120s",
            ]
        );
        assert_eq!(
            find_perf_workload_by_id("sandbox-navigation-blocker-pressure")
                .expect("sandbox workload should exist")
                .simulated_seconds,
            30
        );
        assert_eq!(
            find_perf_workload_by_id("sandbox-jobs-input-churn")
                .expect("jobs churn workload should exist")
                .simulated_seconds,
            45
        );
        assert_eq!(
            find_perf_workload_by_id("sandbox-food-preservation-throughput")
                .expect("food preservation workload should exist")
                .simulated_seconds,
            180
        );
        assert_eq!(
            find_perf_workload_by_id("sandbox-ai-plan-materialization-pressure")
                .expect("AI materialization workload should exist")
                .simulated_seconds,
            22
        );
        assert_eq!(
            find_perf_workload_by_id("sandbox-jobs-construction-workstation-pressure")
                .expect("construction/workstation workload should exist")
                .simulated_seconds,
            45
        );
        assert_eq!(
            find_perf_workload_by_id("sandbox-ui-read-model-pressure")
                .expect("UI read-model pressure workload should exist")
                .simulated_seconds,
            30
        );
        assert_eq!(
            find_perf_workload_by_id("sandbox-ui-projection-refresh-pressure")
                .expect("UI projection refresh pressure workload should exist")
                .simulated_seconds,
            30
        );
        assert_eq!(
            find_perf_workload_by_id("sandbox-world-exploration-pressure")
                .expect("world exploration pressure workload should exist")
                .simulated_seconds,
            26
        );
        assert_eq!(
            find_perf_workload_by_id("procgen-startup-bounded-v1")
                .expect("procgen bounded startup workload should exist")
                .simulated_seconds,
            0
        );
    }

    fn unused_run(_: &PerformanceCollector) -> PerfWorkloadRunOutput {
        unreachable!("metadata tests do not execute the workload")
    }

    #[test]
    fn procedural_workload_metadata_captures_resolved_generation_provenance() {
        let metadata = PerfWorkloadDefinition {
            id: "procgen-provenance-smoke",
            description: "Smoke test for procedural perf metadata",
            scenario_id: None,
            start_variant_id: Some(preset_ids::BOUNDED_V1),
            seed: Some(0),
            simulated_seconds: 60,
            run: unused_run,
        }
        .metadata();

        assert_eq!(
            metadata
                .generation_request
                .as_ref()
                .map(|request| request.requested_seed()),
            Some(0)
        );
        assert!(metadata.generation_summary.as_ref().is_some_and(|summary| {
            summary.contains("resolved=[")
                && summary.contains("opening_frame[policy=topology-anchor-opening-frame-v1")
        }));
        assert_eq!(
            metadata
                .generation_provenance
                .as_ref()
                .and_then(|provenance| provenance.resolved_details.topology.as_ref())
                .map(|detail| detail.landscape_archetype_id.as_ref()),
            Some("rich_bounded_v1")
        );
        assert!(
            metadata
                .generation_provenance
                .as_ref()
                .and_then(|provenance| provenance.resolved_details.opening_frame.as_ref())
                .is_some_and(|opening_frame| !opening_frame.focus_anchors.is_empty())
        );
        assert_eq!(
            metadata.rerun_command.as_deref(),
            Some("just run-start-variant bounded_v1 0")
        );
    }

    #[test]
    fn navigation_pressure_workload_exercises_navigation_metrics() {
        let collector = PerformanceCollector::default();

        let output = run_sandbox_navigation_blocker_pressure_workload(&collector);

        assert_eq!(output.cadence.fixed_steps, 30);
        assert!(metric_counter(&collector, "AiNavigation", "blocked_route_invalidations") > 0);
        assert!(metric_counter(&collector, "Pathfinding", "calls") > 0);
    }

    #[test]
    fn world_exploration_pressure_workload_exercises_exploration_and_terrain_metrics() {
        let collector = PerformanceCollector::default();

        let output = run_sandbox_world_exploration_pressure_workload(&collector);

        assert_eq!(output.cadence.fixed_steps, 26);
        assert!(metric_counter(&collector, "WorldExploration", "refresh_runs_total") > 0);
        assert!(
            metric_counter(
                &collector,
                "WorldExploration",
                "newly_discovered_cells_total"
            ) > 0
        );
        assert!(metric_counter(&collector, "AiPlanning", "roam_frontier_plans_total") > 0);
        assert!(metric_counter(&collector, "PresentationTerrain", "exploration_dirty_total") > 0);
        assert!(
            metric_counter(
                &collector,
                "PresentationTerrain",
                "terrain_surface_dirty_total"
            ) > 0
        );
        assert!(
            metric_counter(
                &collector,
                "PresentationTerrain",
                "terrain_feature_dirty_total"
            ) > 0
        );
        assert!(
            metric_counter(
                &collector,
                "PresentationTerrain",
                "steady_state_clean_runs_total"
            ) > 0
        );
    }

    #[test]
    fn procgen_startup_workloads_capture_stage_and_bootstrap_metrics() {
        for (workload, seed) in [
            (
                run_procgen_startup_bounded_v1_workload
                    as fn(&PerformanceCollector) -> PerfWorkloadRunOutput,
                0,
            ),
            (run_procgen_startup_forager_shore_v1_workload, 7),
            (run_procgen_startup_ridge_push_v1_workload, 22),
        ] {
            let collector = PerformanceCollector::default();
            let output = workload(&collector);

            assert_eq!(output.cadence.fixed_steps, 0);
            assert_eq!(
                metric_counter(&collector, "ProceduralGenerationStartup", "attempts_total"),
                1,
                "startup perf workload should resolve procedural generation once for representative perf seed {seed}"
            );
            assert_eq!(
                metric_counter(
                    &collector,
                    "ProceduralGenerationStartup",
                    "validation_failures_total",
                ),
                0,
                "startup perf workload should keep the representative perf seed {seed} retry-free"
            );
            for timing in [
                "resolve_generated_world_manifest",
                "topology",
                "siting",
                "resources",
                "wildlife",
                "resolve_loaded_manifest",
                "validation",
                "diagnostics",
            ] {
                assert_eq!(
                    metric_timing_count(&collector, "ProceduralGenerationStartup", timing),
                    1,
                    "startup perf workload should capture `{timing}` once per startup bootstrap"
                );
            }
            for timing in [
                "resolve_start_variant_diagnostics",
                "bootstrap_updates",
                "seed_ui_frame_read_model",
            ] {
                assert_eq!(
                    metric_timing_count(&collector, "StartupBootstrap", timing),
                    1,
                    "startup perf workload should capture startup bootstrap timing `{timing}` once"
                );
            }
        }
    }

    #[test]
    fn procgen_runtime_activation_workload_emits_autonomy_summary_and_runtime_steps() {
        let collector = PerformanceCollector::default();

        let output = run_procgen_runtime_bounded_v1_activation_workload(&collector);

        assert_eq!(output.cadence.fixed_steps, 120);
        assert!(output.summaries.autonomy.is_some());
    }

    #[test]
    fn ai_plan_materialization_pressure_workload_exercises_materialization_metrics() {
        let collector = PerformanceCollector::default();

        let output = run_sandbox_ai_plan_materialization_pressure_workload(&collector);
        let materializations = metric_counter(
            &collector,
            "AiPlanning",
            "deferred_plan_materializations_total",
        );
        let validation_state_init_timings = metric_timing_count(
            &collector,
            "AiReservations",
            "reservation_validation_query_state_init",
        );

        assert_eq!(output.cadence.fixed_steps, 22);
        assert!(metric_timing_count(&collector, "AiPlanning", "queue_activity_plan_dispatch") > 0);
        assert!(
            metric_timing_count(
                &collector,
                "AiPlanning",
                "activity_plan_dispatch_command_apply"
            ) > 0
        );
        assert!(
            metric_timing_count(
                &collector,
                "AiPlanning",
                "deferred_activity_plan_materialize"
            ) > 0
        );
        assert!(metric_timing_count(&collector, "AiReservations", "reserve_plan_requests") > 0);
        assert!(metric_timing_count(&collector, "AiReservations", "try_create_reservations") > 0);
        assert!(validation_state_init_timings > 0);
        assert!(validation_state_init_timings < materializations);
    }

    #[test]
    fn jobs_input_churn_workload_exercises_jobs_metrics() {
        let collector = PerformanceCollector::default();

        let output = run_sandbox_jobs_input_churn_workload(&collector);

        assert_eq!(output.cadence.fixed_steps, 45);
        assert!(metric_counter(&collector, "JobsPlanningDirtying", "runs") > 0);
        assert!(metric_counter(&collector, "JobsPlanningSnapshot", "refresh_runs") > 0);
        assert!(
            metric_timing_count(
                &collector,
                "JobsPlanningSnapshot",
                "classify_reusable_fragments"
            ) > 0
        );
        assert!(
            metric_timing_count(
                &collector,
                "JobsPlanningSnapshot",
                "compute_invalidated_job_families"
            ) > 0
        );
        assert!(
            metric_timing_count(
                &collector,
                "JobsPlanningSnapshot",
                "sync_dirty_inputs_system"
            ) > 0
        );
        assert!(
            metric_timing_count(
                &collector,
                "JobsPlanningSnapshot",
                "planning_cache_refresh_phase"
            ) > 0
        );
        assert!(
            metric_timing_count(
                &collector,
                "JobsPlanningSnapshot",
                "refresh_dirty_snapshot_system"
            ) > 0
        );
        assert!(
            metric_timing_count(
                &collector,
                "JobsPlanningSnapshot",
                "planning_cache_refresh_residual"
            ) > 0
        );
        assert!(metric_counter(&collector, "JobsWorkstationInputSync", "created_jobs") > 0);
    }

    #[test]
    fn cultivated_field_rollover_pressure_workload_records_field_and_seed_pressure() {
        let collector = PerformanceCollector::default();

        let output = run_sandbox_cultivated_field_rollover_pressure_workload(&collector);
        let autonomy = output
            .summaries
            .autonomy
            .as_ref()
            .expect("field rollover pressure should emit autonomy summary");

        assert_eq!(output.cadence.fixed_steps, 300);
        assert!(metric_counter(&collector, "JobsFieldWorkSync", "runs") > 0);
        assert!(metric_counter(&collector, "JobsFieldWorkSync", "desired_jobs_total") >= 6);
        assert!(
            metric_counter(
                &collector,
                "JobsPlanningSnapshot",
                "fragment_seed_demand_rebuilds_total"
            ) > 0
        );
        assert!(autonomy.counters.peak_desired_field_jobs >= 6);
        assert!(autonomy.counters.peak_seed_demand_recipe_runs > 0);
        assert!(
            autonomy
                .observed_season_seconds
                .get("spring")
                .is_some_and(|seconds| seconds.len() >= 2)
        );
        assert!(
            autonomy
                .observed_season_seconds
                .get("winter")
                .is_some_and(|seconds| !seconds.is_empty())
        );
        assert!(autonomy.observed_signal_seconds.contains_key("field_sown"));
        assert!(
            autonomy
                .observed_signal_seconds
                .contains_key("grain_threshed")
        );
    }

    #[test]
    fn food_preservation_throughput_workload_records_unattended_processing_metrics() {
        let collector = PerformanceCollector::default();

        let output = run_sandbox_food_preservation_throughput_workload(&collector);
        let autonomy = output
            .summaries
            .autonomy
            .as_ref()
            .expect("food preservation throughput should emit autonomy summary");

        assert_eq!(output.cadence.fixed_steps, 180);
        assert!(metric_counter(&collector, "JobsWorkstationAllocation", "runs") > 0);
        assert!(
            metric_counter(
                &collector,
                "JobsWorkstationAllocation",
                "unattended_allocations_total"
            ) > 0
        );
        assert!(
            metric_counter(
                &collector,
                "JobsWorkstationAllocation",
                "unattended_active_process_slots_total"
            ) >= 2
        );
        assert!(
            metric_counter(
                &collector,
                "JobsWorkstationAllocation",
                "unattended_ready_to_unload_slots_total"
            ) > 0
        );
        assert!(
            metric_counter(
                &collector,
                "JobsRecipeExecutionSync",
                "unattended_start_jobs_total"
            ) > 0
        );
        assert!(
            metric_counter(
                &collector,
                "JobsRecipeExecutionSync",
                "unattended_unload_jobs_total"
            ) > 0
        );
        assert!(
            metric_counter(
                &collector,
                "CraftingUnattendedProcessTimers",
                "passive_slots_total"
            ) >= 2
        );
        assert!(
            metric_counter(
                &collector,
                "CraftingUnattendedProcessTimers",
                "completed_slots_total"
            ) > 0
        );
        assert!(
            metric_timing_count(
                &collector,
                "CraftingUnattendedProcessTimers",
                "advance_unattended_recipe_process_timers"
            ) > 0
        );
        assert!(autonomy.counters.peak_passive_unattended_workbench_slots >= 1);
        assert!(
            autonomy
                .counters
                .peak_ready_to_unload_unattended_workbench_slots
                >= 1
        );
    }

    #[test]
    fn cultivated_field_profile_workload_keeps_max_field_scaling_within_linear_budget() {
        let small_collector = PerformanceCollector::default();
        let max_collector = PerformanceCollector::default();

        let small_output = run_sandbox_small_field_profile_workload(&small_collector);
        let max_output = run_sandbox_max_field_profile_workload(&max_collector);
        let small_autonomy = small_output
            .summaries
            .autonomy
            .as_ref()
            .expect("small field profile should emit autonomy summary");
        let max_autonomy = max_output
            .summaries
            .autonomy
            .as_ref()
            .expect("max field profile should emit autonomy summary");
        let small_refresh_runs =
            metric_counter(&small_collector, "JobsPlanningSnapshot", "refresh_runs");
        let max_refresh_runs =
            metric_counter(&max_collector, "JobsPlanningSnapshot", "refresh_runs");
        let small_planning_total_ns =
            metric_group_total_ns(&small_collector, "JobsPlanningSnapshot");
        let max_planning_total_ns = metric_group_total_ns(&max_collector, "JobsPlanningSnapshot");
        let small_ui_total_ns = metric_group_total_ns(&small_collector, "UiFrameReadModel");
        let max_ui_total_ns = metric_group_total_ns(&max_collector, "UiFrameReadModel");

        assert_eq!(small_output.cadence.fixed_steps, 120);
        assert_eq!(max_output.cadence.fixed_steps, 120);
        assert_eq!(small_autonomy.counters.peak_desired_field_jobs, 4);
        assert_eq!(max_autonomy.counters.peak_desired_field_jobs, 24);
        assert!(small_refresh_runs > 0);
        assert!(max_refresh_runs > 0);
        assert!(small_planning_total_ns > 0);
        assert!(max_planning_total_ns > 0);
        assert!(
            max_planning_total_ns <= small_planning_total_ns.saturating_mul(8),
            "max field planning time should stay within a conservative 8x envelope over the 2x2 baseline"
        );
        assert!(small_ui_total_ns > 0);
        assert!(max_ui_total_ns > 0);
        assert!(
            max_ui_total_ns <= small_ui_total_ns.saturating_mul(8),
            "max field UI read-model time should stay within a conservative 8x envelope over the 2x2 baseline"
        );
    }

    #[test]
    fn small_field_session_workloads_emit_field_session_throughput_counters() {
        let baseline_collector = PerformanceCollector::default();
        let session_collector = PerformanceCollector::default();

        let baseline_output =
            run_sandbox_small_field_session_baseline_workload(&baseline_collector);
        let session_output = run_sandbox_small_field_session_workload(&session_collector);

        let baseline_plans = metric_counter(
            &baseline_collector,
            "AiPlanning",
            "field_session_plans_total",
        );
        let baseline_cells = metric_counter(
            &baseline_collector,
            "AiPlanning",
            "field_session_plan_cells_total",
        );
        let baseline_movements = metric_counter(
            &baseline_collector,
            "AiPlanning",
            "field_session_plan_movements_total",
        );
        let baseline_collection_runs = metric_counter(
            &baseline_collector,
            "AiIntentions",
            "field_session_collection_runs_total",
        );
        let baseline_cap_rejections = metric_counter(
            &baseline_collector,
            "AiIntentions",
            "field_session_cap_rejections_total",
        );
        let session_plans = metric_counter(
            &session_collector,
            "AiPlanning",
            "field_session_plans_total",
        );
        let session_cells = metric_counter(
            &session_collector,
            "AiPlanning",
            "field_session_plan_cells_total",
        );
        let session_movements = metric_counter(
            &session_collector,
            "AiPlanning",
            "field_session_plan_movements_total",
        );
        let session_collection_runs = metric_counter(
            &session_collector,
            "AiIntentions",
            "field_session_collection_runs_total",
        );

        assert_eq!(baseline_output.cadence.fixed_steps, 120);
        assert_eq!(session_output.cadence.fixed_steps, 120);
        assert!(baseline_plans > 0);
        assert_eq!(baseline_cells, baseline_plans);
        assert!(baseline_collection_runs > 0);
        assert!(baseline_cap_rejections > 0);
        assert!(session_plans > 0);
        assert!(session_cells > session_plans);
        assert!(session_collection_runs > 0);
        assert!(session_plans < baseline_plans);
        assert!(session_movements < baseline_movements);
    }

    #[test]
    fn sandbox_medium_workload_records_jobs_planning_noops() {
        let collector = PerformanceCollector::default();

        let output = run_sandbox_medium_duration_regression_workload(&collector);
        let skipped_dirty_settlements = metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "skipped_dirty_settlements_total",
        );
        let noop_settlements =
            metric_counter(&collector, "JobsPlanningSnapshot", "noop_settlements_total");
        let dirty_settlements = metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "dirty_settlements_total",
        );
        let rebuilt_settlements = metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "rebuilt_settlements_total",
        );

        assert_eq!(output.cadence.fixed_steps, 240);
        assert!(skipped_dirty_settlements + noop_settlements > 0);
        assert!(dirty_settlements + skipped_dirty_settlements > rebuilt_settlements);
    }

    #[test]
    fn sandbox_medium_workload_records_ai_subphase_metrics() {
        let collector = PerformanceCollector::default();

        let output = run_sandbox_medium_duration_regression_workload(&collector);

        assert_eq!(output.cadence.fixed_steps, 240);
        assert!(
            metric_timing_count(
                &collector,
                "AiRecovery",
                "recover_jobs_from_unavailable_workers"
            ) > 0
        );
        assert!(
            metric_timing_count(
                &collector,
                "AiPlanningCleanup",
                "cleanup_invalid_reservations"
            ) > 0
        );
        assert!(
            metric_timing_count(
                &collector,
                "AiReservations",
                "process_worker_reservation_release_runtime_requests"
            ) > 0
        );
        assert!(
            metric_timing_count(
                &collector,
                "AiIntentions",
                "evaluate_citizen_need_intentions"
            ) > 0
        );
        assert!(metric_timing_count(&collector, "AiIntentions", "find_best_open_job") > 0);
        assert!(metric_timing_count(&collector, "AiIntentions", "compare_job_candidates") > 0);
        assert!(metric_counter(&collector, "AiIntentions", "open_job_searches_total") > 0);
        assert!(
            metric_counter(
                &collector,
                "AiIntentions",
                "open_job_candidate_comparisons_total"
            ) > 0
        );
        assert!(
            metric_timing_count(&collector, "AiPlanning", "dispatch_citizen_activity_plans") > 0
        );
        assert!(metric_timing_count(&collector, "AiPlanning", "build_citizen_activity_plan") > 0);
        assert!(metric_timing_count(&collector, "AiExecution", "start_activity_movements") > 0);
        assert!(
            metric_timing_count(&collector, "AiExecution", "start_timed_activity_primitives") > 0
        );
        assert!(
            metric_timing_count(
                &collector,
                "AiExecution",
                "execute_instant_activity_primitives"
            ) > 0
        );
    }

    #[test]
    fn guided_medium_sim_only_workload_preserves_the_window_without_presentation_system_metrics() {
        let collector = PerformanceCollector::default();

        let output = run_guided_medium_duration_regression_sim_only_workload(&collector);

        assert_eq!(output.cadence.fixed_steps, 240);
        assert!(output.summaries.autonomy.is_some());
        assert_eq!(
            metric_timing_count(
                &collector,
                "PresentationAnimationSync",
                "sync_walker_animation_states"
            ),
            0
        );
        assert_eq!(
            metric_timing_count(&collector, "UiCamera", "update_rts_camera"),
            0
        );
        assert_eq!(
            metric_timing_count(
                &collector,
                "UiFrameReadModel",
                "refresh_ui_frame_active_settlement_context"
            ),
            0
        );
        assert_eq!(ui_frame_projection_refresh_runs(&collector), 0);
    }

    #[test]
    fn sandbox_medium_sim_only_workload_preserves_the_window_without_presentation_system_metrics() {
        let collector = PerformanceCollector::default();

        let output = run_sandbox_medium_duration_regression_sim_only_workload(&collector);

        assert_eq!(output.cadence.fixed_steps, 240);
        assert!(output.summaries.autonomy.is_some());
        assert_eq!(
            metric_timing_count(
                &collector,
                "PresentationAnimationSync",
                "sync_walker_animation_states"
            ),
            0
        );
        assert_eq!(
            metric_timing_count(&collector, "UiCamera", "update_rts_camera"),
            0
        );
        assert_eq!(
            metric_timing_count(
                &collector,
                "UiFrameReadModel",
                "refresh_ui_frame_active_settlement_context"
            ),
            0
        );
        assert_eq!(ui_frame_projection_refresh_runs(&collector), 0);
    }

    #[test]
    fn sandbox_medium_workload_records_presentation_subphase_metrics() {
        let collector = PerformanceCollector::default();

        let output = run_sandbox_medium_duration_regression_workload(&collector);

        assert_eq!(output.cadence.fixed_steps, 240);
        assert!(metric_timing_count(&collector, "UiPhaseSet", "Interactions") > 0);
        assert!(metric_timing_count(&collector, "UiPhaseSet", "ProjectionRefresh") > 0);
        assert!(metric_timing_count(&collector, "UiPhaseSet", "WidgetSync") > 0);
        assert!(
            metric_timing_count(
                &collector,
                "PresentationAnimationSync",
                "sync_walker_animation_states"
            ) > 0
        );
        assert!(
            metric_timing_count(
                &collector,
                "PresentationAnimationSync",
                "sync_citizen_animation_states"
            ) > 0
        );
        assert!(
            metric_timing_count(
                &collector,
                "PresentationAnimationSync",
                "sync_citizen_presentation_states"
            ) > 0
        );
        // Camera update is gated on active input; workloads without keyboard/mouse input
        // should show zero runs, confirming the gating is effective.
        assert_eq!(
            metric_timing_count(&collector, "UiCamera", "update_rts_camera"),
            0
        );
        assert!(ui_frame_projection_refresh_runs(&collector) > 0);
    }

    #[test]
    fn sandbox_medium_workload_reuses_ui_frame_sections_during_updates() {
        let collector = PerformanceCollector::default();

        let output = run_sandbox_medium_duration_regression_workload(&collector);
        let refresh_runs = ui_frame_projection_refresh_runs(&collector);
        let noop_refreshes = metric_counter(&collector, "UiFrameReadModel", "noop_refreshes_total");

        assert_eq!(output.cadence.fixed_steps, 240);
        assert!(noop_refreshes < refresh_runs);
    }

    #[test]
    fn sandbox_medium_workload_skips_steady_state_active_settlement_refreshes() {
        let collector = PerformanceCollector::default();

        let output = run_sandbox_medium_duration_regression_workload(&collector);
        let refresh_runs = ui_frame_projection_refresh_runs(&collector);
        let active_settlement_refreshes = metric_timing_count(
            &collector,
            "UiFrameReadModel",
            "refresh_ui_frame_active_settlement_context",
        );

        assert_eq!(output.cadence.fixed_steps, 240);
        assert!(active_settlement_refreshes < refresh_runs);
    }

    #[test]
    fn sandbox_medium_workload_skips_steady_state_presentation_sync_work() {
        let collector = PerformanceCollector::default();

        let output = run_sandbox_medium_duration_regression_workload(&collector);
        let frames = u64::from(output.cadence.frames);
        let fixed_steps = u64::from(output.cadence.fixed_steps);
        let walker_sync_runs = metric_timing_count(
            &collector,
            "PresentationAnimationSync",
            "sync_walker_animation_states",
        );
        let citizen_sync_runs = metric_timing_count(
            &collector,
            "PresentationAnimationSync",
            "sync_citizen_animation_states",
        );
        let citizen_presentation_sync_runs = metric_timing_count(
            &collector,
            "PresentationAnimationSync",
            "sync_citizen_presentation_states",
        );

        assert_eq!(output.cadence.fixed_steps, 240);
        assert!(frames > fixed_steps);
        assert!(walker_sync_runs <= fixed_steps.saturating_add(1));
        assert!(walker_sync_runs < frames);
        assert!(citizen_sync_runs < frames);
        assert!(citizen_presentation_sync_runs < frames);
    }

    #[test]
    fn guided_medium_workload_skips_steady_state_camera_viewport_syncs() {
        let collector = PerformanceCollector::default();

        let output = run_guided_medium_duration_regression_workload(&collector);
        let frames = u64::from(output.cadence.frames);
        let viewport_sync_runs =
            metric_timing_count(&collector, "UiCamera", "sync_world_camera_viewport");

        assert_eq!(output.cadence.fixed_steps, 240);
        assert!(viewport_sync_runs < frames);
    }

    #[test]
    fn sandbox_medium_workload_skips_steady_state_camera_viewport_syncs() {
        let collector = PerformanceCollector::default();

        let output = run_sandbox_medium_duration_regression_workload(&collector);
        let frames = u64::from(output.cadence.frames);
        let viewport_sync_runs =
            metric_timing_count(&collector, "UiCamera", "sync_world_camera_viewport");

        assert_eq!(output.cadence.fixed_steps, 240);
        assert!(viewport_sync_runs < frames);
    }

    #[test]
    fn guided_medium_workload_bounds_open_job_search_candidates() {
        let collector = PerformanceCollector::default();

        let output = run_guided_medium_duration_regression_workload(&collector);

        assert_eq!(output.cadence.fixed_steps, 240);
        assert!(
            metric_counter(
                &collector,
                "AiIntentions",
                "open_job_settlement_bucket_candidates_total"
            ) >= metric_counter(&collector, "AiIntentions", "open_job_candidates_total")
        );
    }

    #[test]
    fn sandbox_medium_workload_bounds_open_job_search_candidates() {
        let collector = PerformanceCollector::default();

        let output = run_sandbox_medium_duration_regression_workload(&collector);

        assert_eq!(output.cadence.fixed_steps, 240);
        assert!(
            metric_counter(
                &collector,
                "AiIntentions",
                "full_scan_open_job_candidates_total"
            ) >= metric_counter(
                &collector,
                "AiIntentions",
                "open_job_settlement_bucket_candidates_total"
            )
        );
        assert!(
            metric_counter(
                &collector,
                "AiIntentions",
                "open_job_settlement_bucket_candidates_total"
            ) >= metric_counter(&collector, "AiIntentions", "open_job_candidates_total")
        );
    }

    #[test]
    fn construction_workstation_pressure_workload_exercises_jobs_metrics() {
        let collector = PerformanceCollector::default();

        let output = run_sandbox_jobs_construction_workstation_pressure_workload(&collector);

        assert_eq!(output.cadence.fixed_steps, 45);
        assert!(metric_counter(&collector, "JobsConstructionSupplySync", "created_jobs") > 0);
        assert!(metric_counter(&collector, "JobsConstructionWorkSync", "created_jobs") > 0);
        assert!(metric_counter(&collector, "JobsWorkstationInputSync", "created_jobs") > 0);
        assert!(
            metric_timing_count(
                &collector,
                "JobsWorkstationAllocation",
                "plan_workstation_work_orders"
            ) > 0
        );
        assert!(metric_counter(&collector, "JobsWorkstationAllocation", "runs") > 0);
        assert!(
            metric_counter(
                &collector,
                "JobsWorkstationAllocation",
                "allocation_attempts_total"
            ) > 0
        );
        assert!(
            metric_counter(
                &collector,
                "JobsWorkstationAllocation",
                "committed_work_orders_total"
            ) > 0
        );
        assert!(
            metric_counter(
                &collector,
                "JobsWorkstationAllocation",
                "allocation_attempts_total"
            ) >= metric_counter(
                &collector,
                "JobsWorkstationAllocation",
                "committed_work_orders_total"
            )
        );
        assert!(
            metric_counter(
                &collector,
                "JobsWorkstationAllocation",
                "blocked_work_orders_total"
            ) > 0
        );
    }

    #[test]
    fn ui_read_model_pressure_workload_exercises_ui_phase_and_read_model_metrics() {
        let collector = PerformanceCollector::default();

        let output = run_sandbox_ui_read_model_pressure_workload(&collector);

        assert_eq!(output.cadence.fixed_steps, 30);
        assert!(metric_timing_count(&collector, "UiPhaseSet", "ProjectionRefresh") > 0);
        assert!(metric_timing_count(&collector, "UiPhaseSet", "Interactions") > 0);
        assert!(metric_timing_count(&collector, "UiPhaseSet", "WidgetSync") > 0);
        assert!(ui_frame_projection_refresh_runs(&collector) > 0);
        assert!(metric_counter(&collector, "UiFrameReadModel", "management_refreshes_total") > 0);
        assert!(
            metric_counter(&collector, "UiFrameReadModel", "noop_refreshes_total")
                < ui_frame_projection_refresh_runs(&collector)
        );
    }

    #[test]
    fn ui_projection_refresh_pressure_workload_exercises_management_and_phase_metrics() {
        let collector = PerformanceCollector::default();

        let output = run_sandbox_ui_projection_refresh_pressure_workload(&collector);

        assert_eq!(output.cadence.fixed_steps, 30);
        assert!(metric_timing_count(&collector, "UiPhaseSet", "ProjectionRefresh") > 0);
        assert!(metric_timing_count(&collector, "UiPhaseSet", "Interactions") > 0);
        assert!(metric_timing_count(&collector, "UiPhaseSet", "WidgetSync") > 0);
        assert!(ui_frame_projection_refresh_runs(&collector) > 0);
        assert!(metric_counter(&collector, "UiFrameReadModel", "management_refreshes_total") > 0);
    }
}
