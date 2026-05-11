use super::super::super::runtime::{
    GameplayStepDriver, RuntimeInvariantPolicy, run_profiled_gameplay_loop_steps,
};
use super::collection::{
    AutonomyProbeRuntime, AutonomyStepState, collect_autonomy_step_state, renewable_food_trace,
    settlement_completed_recipe_count, settlement_owned_resource_amount,
    snapshot_claimed_field_work, snapshot_forest_lifecycle_stock, snapshot_huntable_wildlife,
    snapshot_renewable_food_stock, snapshot_settlement_fields, snapshot_settlement_reservations,
    snapshot_stone_pressure_stock, stone_pressure_trace,
};
use super::signals::{
    collect_autonomy_signals, next_idle_deficit_streak, record_farming_signals,
    record_food_source_signals, record_forest_lifecycle_signals, record_hunt_signals,
    record_stone_pressure_signals, reservation_churn_counts, stone_pressure_nodes_reached,
};
use super::*;
use crate::gameplay::jobs::{JobsPlanningSnapshot, desired_field_work_job_count};
use crate::gameplay::read_model::diagnostics::SettlementFoodCoverageView;
use crate::gameplay::read_model::testing::collect_settlement_diagnostics_snapshot_from_world;
use crate::gameplay::testing::performance::{
    callgrind_runtime_collection_active, profiling_trace_features_enabled,
    take_callgrind_gameplay_step_warmup_steps,
};
use crate::gameplay::world::{Season, WorldSeasonState};

struct AutonomyStepDelta<'a> {
    active_reservations: usize,
    reservation_creations: usize,
    reservation_releases: usize,
    current_idle_deficit_streak: u32,
    previous_idle_deficit_streak: u32,
    current_food_stock: &'a BTreeMap<Entity, AutonomyRenewableFoodStock>,
    current_stone_pressure_stock: &'a BTreeMap<Entity, AutonomyPressureNodeStock>,
    baseline_stone_pressure_stock: &'a BTreeMap<Entity, AutonomyPressureNodeStock>,
}

#[derive(Debug, Default, Clone, Copy)]
struct AutonomyFoodObservation {
    ready_food_owned: u32,
    total_ready_food_owned: u32,
    stranded_output_ready_owned: u32,
    pending_ready_to_unload_owned: u32,
    stable_food_owned: u32,
    potential_food_owned: u32,
    emergency_food_owned: u32,
}

pub fn run_settlement_autonomy_probe(
    app: &mut App,
    settlement: Entity,
    seconds: u32,
) -> SettlementAutonomyReport {
    run_settlement_autonomy_probe_with_options(
        app,
        settlement,
        seconds,
        AutonomyProbeOptions::default(),
    )
}

pub fn run_settlement_autonomy_probe_with_options(
    app: &mut App,
    settlement: Entity,
    seconds: u32,
    options: AutonomyProbeOptions,
) -> SettlementAutonomyReport {
    let mut report = SettlementAutonomyReport {
        seconds_simulated: seconds,
        ..SettlementAutonomyReport::default()
    };
    let mut runtime = AutonomyProbeRuntime::new(app.world_mut(), settlement);

    for second in 1..=seconds {
        run_settlement_autonomy_probe_step(
            app,
            settlement,
            second,
            &mut report,
            &mut runtime,
            options,
        );
    }

    finalize_settlement_autonomy_probe(app, settlement, &mut report);
    report
}

fn run_settlement_autonomy_probe_step(
    app: &mut App,
    settlement: Entity,
    second: u32,
    report: &mut SettlementAutonomyReport,
    runtime: &mut AutonomyProbeRuntime,
    options: AutonomyProbeOptions,
) {
    run_autonomy_probe_runtime_second(app);
    let world = app.world_mut();

    let current_food_stock = snapshot_renewable_food_stock(world);
    let current_forest_lifecycle_stock = snapshot_forest_lifecycle_stock(world);
    let current_stone_pressure_stock = snapshot_stone_pressure_stock(world);
    let current_field_states = snapshot_settlement_fields(world, settlement);
    let claimed_field_work = snapshot_claimed_field_work(world, settlement);
    let current_huntable_wildlife = snapshot_huntable_wildlife(world);
    let current_reservations = snapshot_settlement_reservations(world, settlement);
    let current_barley_sheaf_owned =
        settlement_owned_resource_amount(world, settlement, runtime.catalog_ids().barley_sheaf);
    let current_completed_thresh_recipe_jobs = settlement_completed_recipe_count(
        world,
        settlement,
        runtime.catalog_ids().thresh_barley_sheaves,
    );
    let (reservation_creations, reservation_releases) =
        reservation_churn_counts(&runtime.reservations, &current_reservations);
    let step_state = collect_autonomy_step_state(world, settlement);
    let diagnostics = collect_settlement_diagnostics_snapshot_from_world(world, Some(settlement));
    let food_observation = autonomy_food_observation(&diagnostics);
    let progression = runtime.progression_trace(world, settlement);
    let current_season = world.resource::<WorldSeasonState>().current();
    let (desired_field_jobs, seed_demand_recipe_runs) =
        current_planning_farming_pressure(world, settlement);
    let mut step_signals = collect_autonomy_signals(
        world,
        settlement,
        &step_state,
        food_observation.ready_food_owned,
        runtime.catalog_ids(),
    );
    record_food_source_signals(
        &mut step_signals,
        &runtime.renewable_food_stock,
        &current_food_stock,
    );
    record_hunt_signals(
        &mut step_signals,
        &runtime.huntable_wildlife,
        &current_huntable_wildlife,
    );
    record_forest_lifecycle_signals(
        &mut step_signals,
        &runtime.forest_lifecycle_stock,
        &current_forest_lifecycle_stock,
    );
    record_farming_signals(
        &mut step_signals,
        &runtime.field_states,
        &current_field_states,
        runtime.barley_sheaf_owned,
        current_barley_sheaf_owned,
        runtime.completed_thresh_recipe_jobs,
        current_completed_thresh_recipe_jobs,
    );
    record_stone_pressure_signals(
        &mut step_signals,
        &runtime.stone_pressure_stock,
        &current_stone_pressure_stock,
    );
    let previous_idle_deficit_streak = runtime.idle_deficit_streak;
    runtime.idle_deficit_streak =
        next_idle_deficit_streak(previous_idle_deficit_streak, &step_state);
    report.record_step_observation(build_step_observation(
        AutonomyStepInputs {
            second,
            current_season,
            step_state,
            food_observation,
            step_signals,
            progression,
            blocked_job_families: diagnostics.blocked_jobs.families,
            blocked_job_reasons: diagnostics.blocked_jobs.top_reasons,
            desired_field_jobs,
            seed_demand_recipe_runs,
            field_states: current_field_states.values().cloned().collect(),
            claimed_field_work,
        },
        AutonomyStepDelta {
            active_reservations: current_reservations.len(),
            reservation_creations,
            reservation_releases,
            current_idle_deficit_streak: runtime.idle_deficit_streak,
            previous_idle_deficit_streak,
            current_food_stock: &current_food_stock,
            current_stone_pressure_stock: &current_stone_pressure_stock,
            baseline_stone_pressure_stock: &runtime.stone_pressure_stock,
        },
    ));
    if options.strict_runtime_invariants {
        fail_on_probe_runtime_invariants(world, second, report);
    }
    runtime.renewable_food_stock = current_food_stock;
    runtime.forest_lifecycle_stock = current_forest_lifecycle_stock;
    runtime.field_states = current_field_states;
    runtime.huntable_wildlife = current_huntable_wildlife;
    runtime.reservations = current_reservations;
    runtime.barley_sheaf_owned = current_barley_sheaf_owned;
    runtime.completed_thresh_recipe_jobs = current_completed_thresh_recipe_jobs;
}

fn current_planning_farming_pressure(world: &World, settlement: Entity) -> (usize, u32) {
    let planning = world.resource::<JobsPlanningSnapshot>();
    let construction_catalog = world.resource::<crate::prelude::ConstructionCatalog>();
    let Some(snapshot) = planning.for_settlement(construction_catalog, settlement) else {
        return (0, 0);
    };

    (
        desired_field_work_job_count(snapshot.field_work),
        snapshot.seed_demand.total_recipe_runs(),
    )
}

fn run_autonomy_probe_runtime_second(app: &mut App) {
    const DELTA: Duration = Duration::from_secs(1);

    if !callgrind_runtime_collection_active() {
        let _measured_span = profiling_trace_features_enabled()
            .then(|| tracing::info_span!("perf_probe.runtime_measured").entered());
        GameplayStepDriver::new(app)
            .without_runtime_invariants()
            .run_gameplay_loop_steps(1, DELTA);
        return;
    }

    let warmup_steps = take_callgrind_gameplay_step_warmup_steps(1);
    if warmup_steps > 0 {
        let _warmup_span = profiling_trace_features_enabled()
            .then(|| tracing::info_span!("perf_probe.runtime_warmup").entered());
        GameplayStepDriver::new(app)
            .without_runtime_invariants()
            .run_gameplay_loop_steps(warmup_steps, DELTA);
    }

    let profiled_steps = 1 - warmup_steps;
    if profiled_steps > 0 {
        let _measured_span = profiling_trace_features_enabled()
            .then(|| tracing::info_span!("perf_probe.runtime_measured").entered());
        run_profiled_gameplay_loop_steps(
            app,
            RuntimeInvariantPolicy::Ignore,
            profiled_steps,
            DELTA,
        );
    }
}

struct AutonomyStepInputs {
    second: u32,
    current_season: Season,
    step_state: AutonomyStepState,
    food_observation: AutonomyFoodObservation,
    step_signals: BTreeSet<AutonomySignal>,
    progression: Option<crate::gameplay::testing::autonomy::trace::AutonomyProgressionTrace>,
    blocked_job_families: Vec<crate::gameplay::read_model::diagnostics::BlockedJobFamilySummary>,
    blocked_job_reasons: Vec<crate::gameplay::read_model::diagnostics::BlockedJobReasonSummary>,
    desired_field_jobs: usize,
    seed_demand_recipe_runs: u32,
    field_states: Vec<crate::gameplay::testing::autonomy::trace::AutonomyFieldState>,
    claimed_field_work: Vec<crate::gameplay::testing::autonomy::trace::AutonomyClaimedFieldWork>,
}

fn build_step_observation(
    inputs: AutonomyStepInputs,
    delta: AutonomyStepDelta<'_>,
) -> AutonomyProbeStepObservation {
    AutonomyProbeStepObservation {
        second: inputs.second,
        current_season: inputs.current_season,
        signals: inputs.step_signals,
        total_citizens: inputs.step_state.total_citizens,
        alive_citizens: inputs.step_state.alive_citizens,
        citizen_move_targets: inputs.step_state.citizen_move_targets,
        citizen_routes: inputs.step_state.citizen_routes,
        ready_food_owned: inputs.food_observation.ready_food_owned,
        total_ready_food_owned: inputs.food_observation.total_ready_food_owned,
        ready_food_access_gap: inputs
            .food_observation
            .total_ready_food_owned
            .saturating_sub(inputs.food_observation.ready_food_owned),
        stranded_output_ready_owned: inputs.food_observation.stranded_output_ready_owned,
        pending_ready_to_unload_owned: inputs.food_observation.pending_ready_to_unload_owned,
        stable_food_owned: inputs.food_observation.stable_food_owned,
        potential_food_owned: inputs.food_observation.potential_food_owned,
        emergency_food_owned: inputs.food_observation.emergency_food_owned,
        max_hunger: inputs.step_state.max_hunger,
        starvation_deaths: inputs.step_state.starvation_deaths,
        shortages: inputs.step_state.shortages,
        unfinished_sites: inputs.step_state.unfinished_sites,
        non_terminal_jobs: inputs.step_state.non_terminal_jobs,
        open_jobs: inputs.step_state.open_jobs,
        claimed_jobs: inputs.step_state.claimed_jobs,
        blocked_jobs: inputs.step_state.blocked_jobs,
        blocked_workstation_output_jobs: inputs.step_state.blocked_workstation_output_jobs,
        suspended_jobs: inputs.step_state.suspended_jobs,
        active_job_counts: inputs.step_state.active_job_counts,
        active_reservations: delta.active_reservations,
        reservation_creations: delta.reservation_creations,
        reservation_releases: delta.reservation_releases,
        active_hunt_jobs: inputs.step_state.active_hunt_jobs,
        busy_workers: inputs.step_state.busy_workers,
        claimed_non_recipe_jobs: inputs.step_state.claimed_non_recipe_jobs,
        live_hunt_target_reservations: inputs.step_state.live_hunt_target_reservations,
        remaining_huntable_wildlife: inputs.step_state.remaining_huntable_wildlife,
        carcass_nodes: inputs.step_state.carcass_nodes,
        blocked_job_families: inputs.blocked_job_families,
        blocked_job_reasons: inputs.blocked_job_reasons,
        renewable_food_stock: renewable_food_trace(delta.current_food_stock),
        stone_pressure_stock: stone_pressure_trace(delta.current_stone_pressure_stock),
        idle_deficit_streak: delta.current_idle_deficit_streak,
        stone_pressure_nodes_reached: stone_pressure_nodes_reached(
            delta.baseline_stone_pressure_stock,
            delta.current_stone_pressure_stock,
        ),
        idle_deficit_window_started: delta.previous_idle_deficit_streak == 0
            && delta.current_idle_deficit_streak > 0,
        desired_field_jobs: inputs.desired_field_jobs,
        seed_demand_recipe_runs: inputs.seed_demand_recipe_runs,
        passive_unattended_workbench_slots: inputs.step_state.passive_unattended_workbench_slots,
        ready_to_unload_unattended_workbench_slots: inputs
            .step_state
            .ready_to_unload_unattended_workbench_slots,
        active_unattended_workstation_workers: inputs
            .step_state
            .active_unattended_workstation_workers,
        field_states: inputs.field_states,
        claimed_field_work: inputs.claimed_field_work,
        progression: inputs.progression,
    }
}

fn autonomy_food_observation(
    diagnostics: &crate::gameplay::read_model::diagnostics::SettlementDiagnosticsSnapshot,
) -> AutonomyFoodObservation {
    let Some(economy) = diagnostics.economy.as_ref() else {
        return AutonomyFoodObservation::default();
    };
    let SettlementFoodCoverageView::Coverage(food) = &economy.food else {
        return AutonomyFoodObservation::default();
    };
    AutonomyFoodObservation {
        ready_food_owned: food.fetchable_ready_owned,
        total_ready_food_owned: food.total_ready_owned,
        stranded_output_ready_owned: food.stranded_output_ready_owned,
        pending_ready_to_unload_owned: food.pending_ready_to_unload_owned,
        stable_food_owned: food.fetchable_stable_ready_owned,
        potential_food_owned: food.practical_stable_convertible_owned,
        emergency_food_owned: food.emergency_owned,
    }
}

fn fail_on_probe_runtime_invariants(
    world: &mut World,
    second: u32,
    report: &mut SettlementAutonomyReport,
) {
    let violations = runtime_step_invariant_violations(world);
    if violations.is_empty() {
        return;
    }

    report.record_runtime_invariant_failure(second, violations.clone());

    let milestone_label = report
        .runtime_invariant_failure
        .as_ref()
        .and_then(|failure| failure.milestone)
        .map_or_else(String::new, |milestone| {
            format!(" after {}@{}", milestone.signal.label(), milestone.second)
        });
    let reason = format!(
        "runtime invariant violations at second {second}{milestone_label}:\n{}",
        violations.join("\n")
    );
    panic!("{}", report.failure_message(&reason));
}

fn finalize_settlement_autonomy_probe(
    app: &mut App,
    settlement: Entity,
    report: &mut SettlementAutonomyReport,
) {
    flush_post_probe_cleanup(app);
    let world = app.world_mut();
    report.death_reasons = world
        .query::<(&BelongsToSettlement, &crate::gameplay::ai::DeathRecord)>()
        .iter(world)
        .filter(|(belongs_to, _death)| belongs_to.settlement() == settlement)
        .map(|(_belongs_to, death)| death.reason)
        .collect();
    assert_runtime_invariants(world);
}
