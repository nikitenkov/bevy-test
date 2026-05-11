use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::gameplay::testing::autonomy::{
    RuntimeInvariantFailure, SettlementAutonomyCounters, SettlementAutonomyReport,
};
use crate::gameplay::testing::runtime::LiveLoopCadenceSnapshot;
use crate::gameplay::world::bootstrap::{
    ProceduralGenerationProvenance, ProceduralGenerationRequestContract,
};
use crate::prelude::*;

pub const PERF_ARTIFACT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PerfArtifact {
    pub schema_version: u32,
    pub generated_at_unix_seconds: u64,
    pub probe_version: String,
    pub workload: PerfWorkloadMetadata,
    pub runs_requested: u32,
    pub runs: Vec<PerfRunArtifact>,
}

impl PerfArtifact {
    pub fn new(
        generated_at_unix_seconds: u64,
        workload: PerfWorkloadMetadata,
        runs_requested: u32,
        runs: Vec<PerfRunArtifact>,
    ) -> Self {
        Self {
            schema_version: PERF_ARTIFACT_SCHEMA_VERSION,
            generated_at_unix_seconds,
            probe_version: env!("CARGO_PKG_VERSION").to_string(),
            workload,
            runs_requested,
            runs,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PerfWorkloadMetadata {
    pub id: String,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_start_variant: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_variant_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub authored_scenario_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generation_request: Option<ProceduralGenerationRequestContract>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generation_summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generation_provenance: Option<ProceduralGenerationProvenance>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rerun_command: Option<String>,
    pub scenario_id: Option<String>,
    pub simulated_seconds: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PerfRunArtifact {
    pub run_index: u32,
    pub wall_clock: PerfWallClockSummary,
    pub cadence: LiveLoopCadenceSnapshot,
    pub metric_groups: Vec<PerfMetricGroupArtifact>,
    pub summaries: PerfRunSummaries,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PerfWallClockSummary {
    pub elapsed_ns: u64,
}

impl PerfWallClockSummary {
    pub fn from_duration(duration: Duration) -> Self {
        let elapsed_ns = duration.as_nanos().min(u128::from(u64::MAX)) as u64;
        Self { elapsed_ns }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct PerfRunSummaries {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autonomy: Option<PerfAutonomySummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PerfAutonomySummary {
    pub diagnostic_label: Option<String>,
    pub seconds_simulated: u32,
    pub observed_signal_seconds: BTreeMap<String, u32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub observed_season_seconds: BTreeMap<String, Vec<u32>>,
    pub observed_progression_stage_seconds: BTreeMap<String, Vec<u32>>,
    pub max_consecutive_idle_deficit_seconds: u32,
    pub final_ready_food_owned: u32,
    pub final_stable_food_owned: u32,
    pub final_potential_food_owned: u32,
    pub final_emergency_food_owned: u32,
    pub final_unfinished_sites: usize,
    pub final_non_terminal_jobs: usize,
    pub final_busy_workers: usize,
    pub final_active_hunt_jobs: usize,
    pub final_hunt_target_reservations: usize,
    pub final_remaining_huntable_wildlife: usize,
    pub final_carcass_nodes: usize,
    pub counters: PerfAutonomyCountersSummary,
    pub runtime_invariant_failure: Option<PerfRuntimeInvariantFailureSummary>,
    pub death_reasons: Vec<String>,
}

impl From<&SettlementAutonomyReport> for PerfAutonomySummary {
    fn from(report: &SettlementAutonomyReport) -> Self {
        Self {
            diagnostic_label: report.diagnostic_label.map(str::to_string),
            seconds_simulated: report.seconds_simulated,
            observed_signal_seconds: report
                .observed_signal_seconds
                .iter()
                .map(|(signal, second)| (signal.label().to_string(), *second))
                .collect(),
            observed_season_seconds: report
                .observed_season_seconds
                .iter()
                .map(|(season, seconds)| ((*season).to_string(), seconds.clone()))
                .collect(),
            observed_progression_stage_seconds: report
                .observed_progression_stage_seconds
                .iter()
                .map(|(stage_id, seconds)| ((*stage_id).to_string(), seconds.clone()))
                .collect(),
            max_consecutive_idle_deficit_seconds: report.max_consecutive_idle_deficit_seconds,
            final_ready_food_owned: report.final_ready_food_owned,
            final_stable_food_owned: report.final_stable_food_owned,
            final_potential_food_owned: report.final_potential_food_owned,
            final_emergency_food_owned: report.final_emergency_food_owned,
            final_unfinished_sites: report.final_unfinished_sites,
            final_non_terminal_jobs: report.final_non_terminal_jobs,
            final_busy_workers: report.final_busy_workers,
            final_active_hunt_jobs: report.final_active_hunt_jobs,
            final_hunt_target_reservations: report.final_hunt_target_reservations,
            final_remaining_huntable_wildlife: report.final_remaining_huntable_wildlife,
            final_carcass_nodes: report.final_carcass_nodes,
            counters: PerfAutonomyCountersSummary::from(report.counters),
            runtime_invariant_failure: report
                .runtime_invariant_failure
                .as_ref()
                .map(PerfRuntimeInvariantFailureSummary::from),
            death_reasons: report
                .death_reasons
                .iter()
                .map(|reason| format!("{reason:?}"))
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PerfAutonomyCountersSummary {
    pub peak_unfinished_sites: usize,
    pub peak_non_terminal_jobs: usize,
    pub peak_busy_workers: usize,
    pub peak_active_reservations: usize,
    pub peak_active_hunt_jobs: usize,
    pub peak_hunt_target_reservations: usize,
    pub peak_carcass_nodes: usize,
    pub peak_stone_pressure_nodes_reached: usize,
    pub reservation_creations_total: usize,
    pub reservation_releases_total: usize,
    pub idle_deficit_windows: u32,
    #[serde(default)]
    pub peak_desired_field_jobs: usize,
    #[serde(default)]
    pub peak_seed_demand_recipe_runs: u32,
    #[serde(default)]
    pub peak_passive_unattended_workbench_slots: usize,
    #[serde(default)]
    pub peak_ready_to_unload_unattended_workbench_slots: usize,
}

impl From<SettlementAutonomyCounters> for PerfAutonomyCountersSummary {
    fn from(counters: SettlementAutonomyCounters) -> Self {
        Self {
            peak_unfinished_sites: counters.peak_unfinished_sites,
            peak_non_terminal_jobs: counters.peak_non_terminal_jobs,
            peak_busy_workers: counters.peak_busy_workers,
            peak_active_reservations: counters.peak_active_reservations,
            peak_active_hunt_jobs: counters.peak_active_hunt_jobs,
            peak_hunt_target_reservations: counters.peak_hunt_target_reservations,
            peak_carcass_nodes: counters.peak_carcass_nodes,
            peak_stone_pressure_nodes_reached: counters.peak_stone_pressure_nodes_reached,
            reservation_creations_total: counters.reservation_creations_total,
            reservation_releases_total: counters.reservation_releases_total,
            idle_deficit_windows: counters.idle_deficit_windows,
            peak_desired_field_jobs: counters.peak_desired_field_jobs,
            peak_seed_demand_recipe_runs: counters.peak_seed_demand_recipe_runs,
            peak_passive_unattended_workbench_slots: counters
                .peak_passive_unattended_workbench_slots,
            peak_ready_to_unload_unattended_workbench_slots: counters
                .peak_ready_to_unload_unattended_workbench_slots,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PerfRuntimeInvariantFailureSummary {
    pub second: u32,
    pub milestone: Option<PerfObservedMilestoneSummary>,
    pub violations: Vec<String>,
}

impl From<&RuntimeInvariantFailure> for PerfRuntimeInvariantFailureSummary {
    fn from(failure: &RuntimeInvariantFailure) -> Self {
        Self {
            second: failure.second,
            milestone: failure
                .milestone
                .map(|milestone| PerfObservedMilestoneSummary {
                    signal: milestone.signal.label().to_string(),
                    second: milestone.second,
                }),
            violations: failure.violations.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PerfObservedMilestoneSummary {
    pub signal: String,
    pub second: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct PerfMetricGroupArtifact {
    pub name: String,
    pub counters: BTreeMap<String, u64>,
    pub timings: BTreeMap<String, PerfTimingSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct PerfTimingSummary {
    pub count: u64,
    pub total_ns: u64,
    pub max_ns: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::testing::autonomy::{
        AutonomySignal, SettlementAutonomyCounters, SettlementAutonomyReport,
    };
    use crate::gameplay::testing::runtime::LiveLoopCadenceSnapshot;

    #[test]
    fn perf_artifact_schema_serializes_expected_fields() {
        let artifact = PerfArtifact::new(
            42,
            PerfWorkloadMetadata {
                id: String::from("sandbox-medium-regression"),
                description: String::from("Representative sandbox progression run"),
                selected_start_variant: Some(String::from("sandbox")),
                start_variant_id: Some(String::from("sandbox")),
                authored_scenario_id: Some(String::from("sandbox")),
                seed: None,
                generation_request: None,
                generation_summary: None,
                generation_provenance: None,
                rerun_command: Some(String::from("just run-start-variant sandbox")),
                scenario_id: Some(String::from("sandbox")),
                simulated_seconds: 240,
            },
            1,
            vec![PerfRunArtifact {
                run_index: 1,
                wall_clock: PerfWallClockSummary { elapsed_ns: 123 },
                cadence: LiveLoopCadenceSnapshot {
                    frames: 12,
                    fixed_steps: 24,
                    max_fixed_steps_per_frame: 2,
                    frames_with_multiple_fixed_steps: 3,
                    jobs_planning_refresh_runs: 4,
                    max_jobs_planning_dirty_settlements: 5,
                    game_time: None,
                    season: None,
                },
                metric_groups: vec![PerfMetricGroupArtifact {
                    name: String::from("placeholder"),
                    counters: BTreeMap::from([(String::from("count"), 7)]),
                    timings: BTreeMap::new(),
                }],
                summaries: PerfRunSummaries::default(),
            }],
        );

        let value = serde_json::to_value(&artifact).expect("artifact should serialize");
        assert_eq!(value["schema_version"], PERF_ARTIFACT_SCHEMA_VERSION);
        assert_eq!(value["workload"]["id"], "sandbox-medium-regression");
        assert_eq!(value["workload"]["selected_start_variant"], "sandbox");
        assert_eq!(value["workload"]["start_variant_id"], "sandbox");
        assert_eq!(value["workload"]["authored_scenario_id"], "sandbox");
        assert_eq!(value["runs"][0]["wall_clock"]["elapsed_ns"], 123);
        assert_eq!(value["runs"][0]["cadence"]["fixed_steps"], 24);
        assert_eq!(value["runs"][0]["metric_groups"][0]["name"], "placeholder");
    }

    #[test]
    fn autonomy_summary_converts_report_to_stable_artifact_fields() {
        let summary = PerfAutonomySummary::from(&SettlementAutonomyReport {
            diagnostic_label: Some("sandbox-medium-regression"),
            seconds_simulated: 240,
            observed_signal_seconds: BTreeMap::from([
                (AutonomySignal::RenewableFoodHarvested, 8),
                (AutonomySignal::StonePressureReached, 42),
            ]),
            observed_season_seconds: BTreeMap::from([("spring", vec![1, 241])]),
            observed_progression_stage_seconds: BTreeMap::from([("second_wave", vec![1])]),
            max_consecutive_idle_deficit_seconds: 2,
            final_ready_food_owned: 9,
            final_stable_food_owned: 3,
            final_potential_food_owned: 4,
            final_emergency_food_owned: 1,
            final_unfinished_sites: 2,
            final_non_terminal_jobs: 5,
            final_busy_workers: 4,
            final_active_hunt_jobs: 1,
            final_hunt_target_reservations: 1,
            final_remaining_huntable_wildlife: 3,
            final_carcass_nodes: 1,
            counters: SettlementAutonomyCounters {
                peak_stone_pressure_nodes_reached: 1,
                reservation_creations_total: 6,
                idle_deficit_windows: 1,
                peak_desired_field_jobs: 6,
                peak_seed_demand_recipe_runs: 4,
                peak_passive_unattended_workbench_slots: 2,
                peak_ready_to_unload_unattended_workbench_slots: 1,
                ..SettlementAutonomyCounters::default()
            },
            ..SettlementAutonomyReport::default()
        });

        assert_eq!(
            summary.diagnostic_label.as_deref(),
            Some("sandbox-medium-regression")
        );
        assert_eq!(
            summary.observed_signal_seconds["renewable_food_harvested"],
            8
        );
        assert_eq!(
            summary.observed_signal_seconds["stone_pressure_reached"],
            42
        );
        assert_eq!(summary.observed_season_seconds["spring"], vec![1, 241]);
        assert_eq!(
            summary.observed_progression_stage_seconds["second_wave"],
            vec![1]
        );
        assert_eq!(summary.counters.peak_stone_pressure_nodes_reached, 1);
        assert_eq!(summary.counters.reservation_creations_total, 6);
        assert_eq!(summary.counters.idle_deficit_windows, 1);
        assert_eq!(summary.counters.peak_desired_field_jobs, 6);
        assert_eq!(summary.counters.peak_seed_demand_recipe_runs, 4);
        assert_eq!(summary.counters.peak_passive_unattended_workbench_slots, 2);
        assert_eq!(
            summary
                .counters
                .peak_ready_to_unload_unattended_workbench_slots,
            1
        );
    }
}
