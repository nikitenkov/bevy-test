use std::fs;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::artifact::PerfArtifact;
use crate::prelude::*;

pub const PERF_BUDGET_MANIFEST_SCHEMA_VERSION: u32 = 1;
const DEFAULT_WALL_CLOCK_MEDIAN_MAX_REGRESSION_BPS: u64 = 11_500;
const DEFAULT_WALL_CLOCK_P95_MAX_REGRESSION_BPS: u64 = 12_500;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PerfBudgetManifest {
    pub schema_version: u32,
    pub name: String,
    pub workloads: Vec<PerfWorkloadBudget>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PerfWorkloadBudget {
    pub workload_id: String,
    pub metrics: Vec<PerfMetricBudget>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PerfMetricBudget {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PerfComparisonTarget {
    BaselineArtifact { workload_id: String },
    BudgetManifest { name: String },
}

impl PerfComparisonTarget {
    fn label(&self) -> String {
        match self {
            Self::BaselineArtifact { workload_id } => {
                format!("baseline artifact `{workload_id}`")
            }
            Self::BudgetManifest { name } => format!("budget manifest `{name}`"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerfStructuralRegression {
    pub path: String,
    pub baseline: u64,
    pub candidate: u64,
}

impl PerfStructuralRegression {
    pub fn delta(&self) -> u64 {
        self.candidate.saturating_sub(self.baseline)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerfBudgetViolation {
    pub path: String,
    pub candidate: Option<u64>,
    pub min: Option<u64>,
    pub max: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerfWallClockComparison {
    pub baseline_median_ns: u64,
    pub candidate_median_ns: u64,
    pub baseline_p95_ns: u64,
    pub candidate_p95_ns: u64,
    pub median_ratio_bps: u64,
    pub p95_ratio_bps: u64,
    pub median_threshold_bps: u64,
    pub p95_threshold_bps: u64,
}

impl PerfWallClockComparison {
    pub fn passed(&self) -> bool {
        self.median_ratio_bps <= self.median_threshold_bps
            && self.p95_ratio_bps <= self.p95_threshold_bps
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerfComparisonReport {
    pub candidate_workload_id: String,
    pub target: PerfComparisonTarget,
    pub compared_structural_metrics: usize,
    pub added_metric_paths: Vec<String>,
    pub removed_metric_paths: Vec<String>,
    pub structural_regressions: Vec<PerfStructuralRegression>,
    pub budget_violations: Vec<PerfBudgetViolation>,
    pub wall_clock: Option<PerfWallClockComparison>,
}

impl PerfComparisonReport {
    pub fn passed(&self) -> bool {
        self.structural_regressions.is_empty()
            && self.budget_violations.is_empty()
            && self.removed_metric_paths.is_empty()
            && self
                .wall_clock
                .as_ref()
                .is_none_or(PerfWallClockComparison::passed)
    }
}

pub fn read_perf_artifact(path: &Path) -> Result<PerfArtifact, String> {
    read_json_file(path)
}

pub fn read_perf_budget_manifest(path: &Path) -> Result<PerfBudgetManifest, String> {
    read_json_file(path)
}

pub fn compare_perf_artifacts(
    candidate: &PerfArtifact,
    baseline: &PerfArtifact,
) -> Result<PerfComparisonReport, String> {
    validate_comparable_artifacts(candidate, baseline)?;

    let candidate_metrics = structural_metrics_from_artifact(candidate);
    let baseline_metrics = structural_metrics_from_artifact(baseline);

    let mut added_metric_paths = Vec::new();
    let mut removed_metric_paths = Vec::new();
    let mut shared_metric_count = 0usize;
    let mut structural_regressions = Vec::new();

    for (path, candidate_value) in &candidate_metrics {
        match baseline_metrics.get(path) {
            Some(baseline_value) => {
                shared_metric_count += 1;
                if candidate_value > baseline_value {
                    structural_regressions.push(PerfStructuralRegression {
                        path: path.clone(),
                        baseline: *baseline_value,
                        candidate: *candidate_value,
                    });
                }
            }
            None => added_metric_paths.push(path.clone()),
        }
    }

    for path in baseline_metrics.keys() {
        if !candidate_metrics.contains_key(path) {
            removed_metric_paths.push(path.clone());
        }
    }

    structural_regressions.sort_by(|left, right| {
        right
            .delta()
            .cmp(&left.delta())
            .then_with(|| left.path.cmp(&right.path))
    });
    added_metric_paths.sort();
    removed_metric_paths.sort();

    Ok(PerfComparisonReport {
        candidate_workload_id: candidate.workload.id.clone(),
        target: PerfComparisonTarget::BaselineArtifact {
            workload_id: baseline.workload.id.clone(),
        },
        compared_structural_metrics: shared_metric_count,
        added_metric_paths,
        removed_metric_paths,
        structural_regressions,
        budget_violations: Vec::new(),
        wall_clock: Some(compare_wall_clocks(candidate, baseline)),
    })
}

pub fn compare_perf_artifact_to_budget(
    candidate: &PerfArtifact,
    manifest: &PerfBudgetManifest,
) -> Result<PerfComparisonReport, String> {
    if manifest.schema_version != PERF_BUDGET_MANIFEST_SCHEMA_VERSION {
        return Err(format!(
            "unsupported perf budget manifest schema {}; expected {}",
            manifest.schema_version, PERF_BUDGET_MANIFEST_SCHEMA_VERSION
        ));
    }

    let workload_budget = manifest
        .workloads
        .iter()
        .find(|budget| budget.workload_id == candidate.workload.id)
        .ok_or_else(|| {
            format!(
                "budget manifest `{}` does not define workload `{}`",
                manifest.name, candidate.workload.id
            )
        })?;

    let candidate_metrics = structural_metrics_from_artifact(candidate);
    let mut budget_violations = Vec::new();

    for metric in &workload_budget.metrics {
        let candidate_value = candidate_metrics.get(&metric.path).copied();
        let below_min = metric
            .min
            .is_some_and(|min| candidate_value.is_none_or(|value| value < min));
        let above_max = metric
            .max
            .is_some_and(|max| candidate_value.is_none_or(|value| value > max));
        if below_min || above_max {
            budget_violations.push(PerfBudgetViolation {
                path: metric.path.clone(),
                candidate: candidate_value,
                min: metric.min,
                max: metric.max,
            });
        }
    }

    budget_violations.sort_by(|left, right| left.path.cmp(&right.path));

    Ok(PerfComparisonReport {
        candidate_workload_id: candidate.workload.id.clone(),
        target: PerfComparisonTarget::BudgetManifest {
            name: manifest.name.clone(),
        },
        compared_structural_metrics: workload_budget.metrics.len(),
        added_metric_paths: Vec::new(),
        removed_metric_paths: Vec::new(),
        structural_regressions: Vec::new(),
        budget_violations,
        wall_clock: None,
    })
}

pub fn format_perf_comparison_report(report: &PerfComparisonReport) -> String {
    let mut lines = vec![
        format!(
            "Perf comparison for workload `{}`",
            report.candidate_workload_id
        ),
        format!("Target: {}", report.target.label()),
        format!(
            "Structural metrics checked: {}",
            report.compared_structural_metrics
        ),
    ];

    if !report.added_metric_paths.is_empty() {
        lines.push(format!(
            "Ignored added candidate metrics: {}",
            report.added_metric_paths.len()
        ));
    }
    if !report.removed_metric_paths.is_empty() {
        lines.push(String::from("Missing candidate metrics:"));
        for path in &report.removed_metric_paths {
            lines.push(format!("- {path}"));
        }
    }

    if let Some(wall_clock) = &report.wall_clock {
        lines.push(format!(
            "Wall clock (local baseline): median {} -> {} ({}) [threshold {}], p95 {} -> {} ({}) [threshold {}]",
            format_duration_ns(wall_clock.baseline_median_ns),
            format_duration_ns(wall_clock.candidate_median_ns),
            format_ratio_delta(wall_clock.median_ratio_bps),
            format_ratio_delta(wall_clock.median_threshold_bps),
            format_duration_ns(wall_clock.baseline_p95_ns),
            format_duration_ns(wall_clock.candidate_p95_ns),
            format_ratio_delta(wall_clock.p95_ratio_bps),
            format_ratio_delta(wall_clock.p95_threshold_bps),
        ));
    }

    if report.structural_regressions.is_empty() {
        lines.push(String::from("Structural regressions: none"));
    } else {
        lines.push(String::from("Structural regressions:"));
        for regression in &report.structural_regressions {
            lines.push(format!(
                "- {}: {} -> {} (+{})",
                regression.path,
                regression.baseline,
                regression.candidate,
                regression.delta()
            ));
        }
    }

    if report.budget_violations.is_empty() {
        if matches!(report.target, PerfComparisonTarget::BudgetManifest { .. }) {
            lines.push(String::from("Budget violations: none"));
        }
    } else {
        lines.push(String::from("Budget violations:"));
        for violation in &report.budget_violations {
            let candidate = violation
                .candidate
                .map(|value| value.to_string())
                .unwrap_or_else(|| String::from("missing"));
            let expected = match (violation.min, violation.max) {
                (Some(min), Some(max)) => format!("[{min}, {max}]"),
                (Some(min), None) => format!(">= {min}"),
                (None, Some(max)) => format!("<= {max}"),
                (None, None) => String::from("configured threshold"),
            };
            lines.push(format!(
                "- {}: candidate {} expected {}",
                violation.path, candidate, expected
            ));
        }
    }

    lines.push(format!(
        "Result: {}",
        if report.passed() { "PASS" } else { "FAIL" }
    ));
    lines.join("\n")
}

fn read_json_file<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
    let json = fs::read_to_string(path)
        .map_err(|error| format!("failed to read {}: {error}", path.display()))?;
    serde_json::from_str(&json)
        .map_err(|error| format!("failed to parse {} as JSON: {error}", path.display()))
}

fn validate_comparable_artifacts(
    candidate: &PerfArtifact,
    baseline: &PerfArtifact,
) -> Result<(), String> {
    if candidate.schema_version != baseline.schema_version {
        return Err(format!(
            "perf artifact schema mismatch: candidate {} vs baseline {}",
            candidate.schema_version, baseline.schema_version
        ));
    }
    if candidate.workload.id != baseline.workload.id {
        return Err(format!(
            "perf artifact workload mismatch: candidate `{}` vs baseline `{}`",
            candidate.workload.id, baseline.workload.id
        ));
    }
    if candidate.workload.simulated_seconds != baseline.workload.simulated_seconds {
        return Err(format!(
            "perf artifact simulated-seconds mismatch: candidate {} vs baseline {}",
            candidate.workload.simulated_seconds, baseline.workload.simulated_seconds
        ));
    }
    Ok(())
}

fn structural_metrics_from_artifact(artifact: &PerfArtifact) -> BTreeMap<String, u64> {
    let mut samples = BTreeMap::<String, Vec<u64>>::new();

    for run in &artifact.runs {
        push_structural_sample(
            &mut samples,
            "cadence.fixed_steps",
            u64::from(run.cadence.fixed_steps),
        );
        push_structural_sample(
            &mut samples,
            "cadence.jobs_planning_refresh_runs",
            run.cadence.jobs_planning_refresh_runs,
        );
        push_structural_sample(
            &mut samples,
            "cadence.max_jobs_planning_dirty_settlements",
            u64::from(run.cadence.max_jobs_planning_dirty_settlements),
        );
        if let Some(autonomy) = run.summaries.autonomy.as_ref() {
            push_structural_sample(
                &mut samples,
                "summary.autonomy.seconds_simulated",
                u64::from(autonomy.seconds_simulated),
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.max_consecutive_idle_deficit_seconds",
                u64::from(autonomy.max_consecutive_idle_deficit_seconds),
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.final_ready_food_owned",
                u64::from(autonomy.final_ready_food_owned),
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.final_stable_food_owned",
                u64::from(autonomy.final_stable_food_owned),
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.final_potential_food_owned",
                u64::from(autonomy.final_potential_food_owned),
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.final_emergency_food_owned",
                u64::from(autonomy.final_emergency_food_owned),
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.final_unfinished_sites",
                autonomy.final_unfinished_sites as u64,
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.final_non_terminal_jobs",
                autonomy.final_non_terminal_jobs as u64,
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.final_busy_workers",
                autonomy.final_busy_workers as u64,
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.final_active_hunt_jobs",
                autonomy.final_active_hunt_jobs as u64,
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.final_remaining_huntable_wildlife",
                autonomy.final_remaining_huntable_wildlife as u64,
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.death_reasons_total",
                autonomy.death_reasons.len() as u64,
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.runtime_invariant_failure_present",
                u64::from(autonomy.runtime_invariant_failure.is_some()),
            );
            for (signal, second) in &autonomy.observed_signal_seconds {
                push_structural_sample(
                    &mut samples,
                    format!("summary.autonomy.observed_signal_seconds.{signal}"),
                    u64::from(*second),
                );
            }
            for (season, seconds) in &autonomy.observed_season_seconds {
                push_structural_sample(
                    &mut samples,
                    format!("summary.autonomy.observed_season_first_seconds.{season}"),
                    seconds.first().copied().map_or(0, u64::from),
                );
                push_structural_sample(
                    &mut samples,
                    format!("summary.autonomy.observed_season_last_seconds.{season}"),
                    seconds.last().copied().map_or(0, u64::from),
                );
                push_structural_sample(
                    &mut samples,
                    format!("summary.autonomy.observed_season_occurrences.{season}"),
                    seconds.len() as u64,
                );
            }
            for (stage_id, seconds) in &autonomy.observed_progression_stage_seconds {
                push_structural_sample(
                    &mut samples,
                    format!("summary.autonomy.observed_progression_stage_seconds.{stage_id}"),
                    seconds.first().copied().map_or(0, u64::from),
                );
            }
            push_structural_sample(
                &mut samples,
                "summary.autonomy.counters.peak_unfinished_sites",
                autonomy.counters.peak_unfinished_sites as u64,
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.counters.peak_non_terminal_jobs",
                autonomy.counters.peak_non_terminal_jobs as u64,
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.counters.peak_busy_workers",
                autonomy.counters.peak_busy_workers as u64,
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.counters.peak_active_reservations",
                autonomy.counters.peak_active_reservations as u64,
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.counters.peak_active_hunt_jobs",
                autonomy.counters.peak_active_hunt_jobs as u64,
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.counters.peak_hunt_target_reservations",
                autonomy.counters.peak_hunt_target_reservations as u64,
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.counters.peak_carcass_nodes",
                autonomy.counters.peak_carcass_nodes as u64,
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.counters.peak_stone_pressure_nodes_reached",
                autonomy.counters.peak_stone_pressure_nodes_reached as u64,
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.counters.reservation_creations_total",
                autonomy.counters.reservation_creations_total as u64,
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.counters.reservation_releases_total",
                autonomy.counters.reservation_releases_total as u64,
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.counters.idle_deficit_windows",
                u64::from(autonomy.counters.idle_deficit_windows),
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.counters.peak_desired_field_jobs",
                autonomy.counters.peak_desired_field_jobs as u64,
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.counters.peak_seed_demand_recipe_runs",
                u64::from(autonomy.counters.peak_seed_demand_recipe_runs),
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.counters.peak_passive_unattended_workbench_slots",
                autonomy.counters.peak_passive_unattended_workbench_slots as u64,
            );
            push_structural_sample(
                &mut samples,
                "summary.autonomy.counters.peak_ready_to_unload_unattended_workbench_slots",
                autonomy
                    .counters
                    .peak_ready_to_unload_unattended_workbench_slots as u64,
            );
        }

        for group in &run.metric_groups {
            for (counter, value) in &group.counters {
                push_structural_sample(
                    &mut samples,
                    format!("metric.{}.counter.{}", group.name, counter),
                    *value,
                );
            }
            for (timing, summary) in &group.timings {
                push_structural_sample(
                    &mut samples,
                    format!("metric.{}.timing_count.{}", group.name, timing),
                    summary.count,
                );
            }
        }
    }

    samples
        .into_iter()
        .map(|(path, values)| (path, median_u64(&values)))
        .collect()
}

fn push_structural_sample(
    samples: &mut BTreeMap<String, Vec<u64>>,
    path: impl Into<String>,
    value: u64,
) {
    samples.entry(path.into()).or_default().push(value);
}

fn compare_wall_clocks(
    candidate: &PerfArtifact,
    baseline: &PerfArtifact,
) -> PerfWallClockComparison {
    let baseline_samples = baseline
        .runs
        .iter()
        .map(|run| run.wall_clock.elapsed_ns)
        .collect::<Vec<_>>();
    let candidate_samples = candidate
        .runs
        .iter()
        .map(|run| run.wall_clock.elapsed_ns)
        .collect::<Vec<_>>();

    let baseline_median_ns = median_u64(&baseline_samples);
    let candidate_median_ns = median_u64(&candidate_samples);
    let baseline_p95_ns = percentile_u64(&baseline_samples, 95);
    let candidate_p95_ns = percentile_u64(&candidate_samples, 95);

    PerfWallClockComparison {
        baseline_median_ns,
        candidate_median_ns,
        baseline_p95_ns,
        candidate_p95_ns,
        median_ratio_bps: ratio_bps(candidate_median_ns, baseline_median_ns),
        p95_ratio_bps: ratio_bps(candidate_p95_ns, baseline_p95_ns),
        median_threshold_bps: DEFAULT_WALL_CLOCK_MEDIAN_MAX_REGRESSION_BPS,
        p95_threshold_bps: DEFAULT_WALL_CLOCK_P95_MAX_REGRESSION_BPS,
    }
}

fn median_u64(values: &[u64]) -> u64 {
    if values.is_empty() {
        return 0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let upper_index = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        return sorted[upper_index];
    }
    let lower = sorted[upper_index - 1];
    let upper = sorted[upper_index];
    lower + (upper - lower) / 2
}

fn percentile_u64(values: &[u64], percentile: usize) -> u64 {
    if values.is_empty() {
        return 0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let len = sorted.len();
    let raw_index = len
        .saturating_mul(percentile)
        .saturating_add(99)
        .checked_div(100)
        .unwrap_or(0)
        .saturating_sub(1);
    sorted[raw_index.min(len - 1)]
}

fn ratio_bps(candidate: u64, baseline: u64) -> u64 {
    if baseline == 0 {
        return if candidate == 0 { 10_000 } else { u64::MAX };
    }
    candidate.saturating_mul(10_000).saturating_div(baseline)
}

fn format_duration_ns(elapsed_ns: u64) -> String {
    format!("{:.2}ms", elapsed_ns as f64 / 1_000_000.0)
}

fn format_ratio_delta(ratio_bps: u64) -> String {
    if ratio_bps == u64::MAX {
        return String::from("n/a");
    }
    let delta_percent = (ratio_bps as f64 - 10_000.0) / 100.0;
    format!("{delta_percent:+.1}%")
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::gameplay::testing::performance::{
        PerfArtifact, PerfAutonomyCountersSummary, PerfAutonomySummary, PerfMetricGroupArtifact,
        PerfObservedMilestoneSummary, PerfRunArtifact, PerfRunSummaries,
        PerfRuntimeInvariantFailureSummary, PerfTimingSummary, PerfWallClockSummary,
        PerfWorkloadMetadata, find_perf_workload_by_id,
    };
    use crate::gameplay::testing::runtime::LiveLoopCadenceSnapshot;

    fn artifact_with_metrics(
        wall_clock_samples: &[u64],
        counter_value: u64,
        timing_count: u64,
    ) -> PerfArtifact {
        PerfArtifact::new(
            42,
            PerfWorkloadMetadata {
                id: String::from("sandbox-jobs-input-churn"),
                description: String::from("Jobs churn"),
                selected_start_variant: Some(String::from("sandbox")),
                start_variant_id: Some(String::from("sandbox")),
                authored_scenario_id: Some(String::from("sandbox")),
                seed: None,
                generation_request: None,
                generation_summary: None,
                generation_provenance: None,
                rerun_command: Some(String::from("just run-start-variant sandbox")),
                scenario_id: Some(String::from("sandbox")),
                simulated_seconds: 45,
            },
            u32::try_from(wall_clock_samples.len()).unwrap_or(u32::MAX),
            wall_clock_samples
                .iter()
                .enumerate()
                .map(|(index, sample)| PerfRunArtifact {
                    run_index: u32::try_from(index + 1).unwrap_or(u32::MAX),
                    wall_clock: PerfWallClockSummary {
                        elapsed_ns: *sample,
                    },
                    cadence: LiveLoopCadenceSnapshot {
                        frames: 0,
                        fixed_steps: 45,
                        max_fixed_steps_per_frame: 1,
                        frames_with_multiple_fixed_steps: 0,
                        jobs_planning_refresh_runs: 45,
                        max_jobs_planning_dirty_settlements: 2,
                        game_time: None,
                        season: None,
                    },
                    metric_groups: vec![PerfMetricGroupArtifact {
                        name: String::from("Pathfinding"),
                        counters: BTreeMap::from([(String::from("calls"), counter_value)]),
                        timings: BTreeMap::from([(
                            String::from("find_path_to_any"),
                            PerfTimingSummary {
                                count: timing_count,
                                total_ns: 0,
                                max_ns: 0,
                            },
                        )]),
                    }],
                    summaries: PerfRunSummaries::default(),
                })
                .collect(),
        )
    }

    #[test]
    fn artifact_comparison_flags_structural_and_wall_clock_regressions() {
        let baseline = artifact_with_metrics(&[100, 110, 120], 10, 5);
        let candidate = artifact_with_metrics(&[130, 140, 150], 13, 7);

        let report =
            compare_perf_artifacts(&candidate, &baseline).expect("artifacts should compare");

        assert_eq!(
            report.target,
            PerfComparisonTarget::BaselineArtifact {
                workload_id: String::from("sandbox-jobs-input-churn")
            }
        );
        assert_eq!(report.structural_regressions.len(), 2);
        assert!(
            !report
                .wall_clock
                .as_ref()
                .expect("wall clock should exist")
                .passed()
        );
        assert!(!report.passed());
    }

    #[test]
    fn artifact_comparison_ignores_added_metrics_and_accepts_improvements() {
        let baseline = artifact_with_metrics(&[100, 100, 100], 12, 8);
        let mut candidate = artifact_with_metrics(&[95, 96, 97], 10, 8);
        candidate.runs[0].metric_groups[0]
            .counters
            .insert(String::from("expanded_nodes_total"), 99);

        let report =
            compare_perf_artifacts(&candidate, &baseline).expect("artifacts should compare");

        assert!(report.structural_regressions.is_empty());
        assert_eq!(report.added_metric_paths.len(), 1);
        assert!(report.passed());
    }

    #[test]
    fn artifact_comparison_fails_when_candidate_drops_metrics() {
        let baseline = artifact_with_metrics(&[100, 100, 100], 12, 8);
        let mut candidate = artifact_with_metrics(&[100, 100, 100], 12, 8);
        for run in &mut candidate.runs {
            run.metric_groups[0].timings.clear();
        }

        let report =
            compare_perf_artifacts(&candidate, &baseline).expect("artifacts should compare");

        assert_eq!(
            report.removed_metric_paths,
            vec![String::from(
                "metric.Pathfinding.timing_count.find_path_to_any"
            )]
        );
        assert!(!report.passed());
    }

    #[test]
    fn budget_comparison_uses_named_manifest_thresholds() {
        let candidate = artifact_with_metrics(&[100, 100, 100], 12, 8);
        let manifest = PerfBudgetManifest {
            schema_version: PERF_BUDGET_MANIFEST_SCHEMA_VERSION,
            name: String::from("strict-local"),
            workloads: vec![PerfWorkloadBudget {
                workload_id: String::from("sandbox-jobs-input-churn"),
                metrics: vec![
                    PerfMetricBudget {
                        path: String::from("metric.Pathfinding.counter.calls"),
                        min: None,
                        max: Some(11),
                    },
                    PerfMetricBudget {
                        path: String::from("metric.Pathfinding.timing_count.find_path_to_any"),
                        min: Some(8),
                        max: Some(8),
                    },
                ],
            }],
        };

        let report = compare_perf_artifact_to_budget(&candidate, &manifest)
            .expect("budget comparison should succeed");

        assert_eq!(report.budget_violations.len(), 1);
        assert!(!report.passed());
    }

    #[test]
    fn structural_metrics_include_autonomy_summary_fields_for_budgeting() {
        let mut candidate = artifact_with_metrics(&[100, 100, 100], 12, 8);
        candidate.runs[0].summaries = PerfRunSummaries {
            autonomy: Some(PerfAutonomySummary {
                diagnostic_label: Some(String::from("procgen-runtime-bounded-v1-activation")),
                seconds_simulated: 120,
                observed_signal_seconds: BTreeMap::from([(
                    String::from("ready_food_in_storage"),
                    2,
                )]),
                observed_season_seconds: BTreeMap::from([(String::from("spring"), vec![1, 121])]),
                observed_progression_stage_seconds: BTreeMap::from([(
                    String::from("second_wave"),
                    vec![4],
                )]),
                max_consecutive_idle_deficit_seconds: 3,
                final_ready_food_owned: 9,
                final_stable_food_owned: 1,
                final_potential_food_owned: 2,
                final_emergency_food_owned: 0,
                final_unfinished_sites: 0,
                final_non_terminal_jobs: 5,
                final_busy_workers: 4,
                final_active_hunt_jobs: 0,
                final_hunt_target_reservations: 0,
                final_remaining_huntable_wildlife: 2,
                final_carcass_nodes: 0,
                counters: PerfAutonomyCountersSummary {
                    peak_unfinished_sites: 1,
                    peak_non_terminal_jobs: 6,
                    peak_busy_workers: 5,
                    peak_active_reservations: 7,
                    peak_active_hunt_jobs: 0,
                    peak_hunt_target_reservations: 0,
                    peak_carcass_nodes: 0,
                    peak_stone_pressure_nodes_reached: 0,
                    reservation_creations_total: 12,
                    reservation_releases_total: 10,
                    idle_deficit_windows: 1,
                    peak_desired_field_jobs: 6,
                    peak_seed_demand_recipe_runs: 4,
                    peak_passive_unattended_workbench_slots: 2,
                    peak_ready_to_unload_unattended_workbench_slots: 1,
                },
                runtime_invariant_failure: Some(PerfRuntimeInvariantFailureSummary {
                    second: 7,
                    milestone: Some(PerfObservedMilestoneSummary {
                        signal: String::from("ready_food_in_storage"),
                        second: 2,
                    }),
                    violations: vec![String::from("example violation")],
                }),
                death_reasons: Vec::new(),
            }),
        };

        let manifest = PerfBudgetManifest {
            schema_version: PERF_BUDGET_MANIFEST_SCHEMA_VERSION,
            name: String::from("autonomy-summary-smoke"),
            workloads: vec![PerfWorkloadBudget {
                workload_id: String::from("sandbox-jobs-input-churn"),
                metrics: vec![
                    PerfMetricBudget {
                        path: String::from("summary.autonomy.seconds_simulated"),
                        min: Some(120),
                        max: Some(120),
                    },
                    PerfMetricBudget {
                        path: String::from(
                            "summary.autonomy.observed_signal_seconds.ready_food_in_storage",
                        ),
                        min: Some(2),
                        max: Some(2),
                    },
                    PerfMetricBudget {
                        path: String::from("summary.autonomy.runtime_invariant_failure_present"),
                        min: Some(1),
                        max: Some(1),
                    },
                ],
            }],
        };

        let report = compare_perf_artifact_to_budget(&candidate, &manifest)
            .expect("autonomy summary budget comparison should succeed");

        assert!(report.passed());
    }

    #[test]
    fn repo_budget_manifests_parse_and_reference_known_workloads() {
        for relative_path in [
            "docs/design/perf-budgets/runtime-hotspots-sim-only.json",
            "docs/design/perf-budgets/runtime-hotspots-full-runtime.json",
            "docs/design/perf-budgets/focused-ai-materialization.json",
            "docs/design/perf-budgets/focused-jobs-input-churn.json",
            "docs/design/perf-budgets/focused-jobs-construction-workstation.json",
            "docs/design/perf-budgets/focused-ui-presentation.json",
            "docs/design/perf-budgets/procgen-runtime-activation.json",
        ] {
            let manifest_path =
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(relative_path);
            let manifest = read_perf_budget_manifest(&manifest_path)
                .expect("committed perf budget manifest should parse");

            assert_eq!(manifest.schema_version, PERF_BUDGET_MANIFEST_SCHEMA_VERSION);
            assert!(!manifest.workloads.is_empty());
            for workload in &manifest.workloads {
                assert!(
                    find_perf_workload_by_id(&workload.workload_id).is_some(),
                    "manifest workload `{}` should exist in the perf workload catalog",
                    workload.workload_id
                );
                assert!(
                    !workload.metrics.is_empty(),
                    "manifest workload `{}` should budget at least one metric",
                    workload.workload_id
                );
            }
        }
    }

    #[test]
    fn comparison_report_formats_human_readable_summary() {
        let baseline = artifact_with_metrics(&[100, 100, 100], 10, 5);
        let candidate = artifact_with_metrics(&[100, 100, 100], 10, 5);

        let report =
            compare_perf_artifacts(&candidate, &baseline).expect("artifacts should compare");
        let summary = format_perf_comparison_report(&report);

        assert!(summary.contains("Perf comparison for workload"));
        assert!(summary.contains("Structural regressions: none"));
        assert!(summary.contains("Result: PASS"));
    }

    #[test]
    fn comparison_uses_true_median_for_even_wall_clock_samples() {
        let baseline = artifact_with_metrics(&[100, 200], 10, 5);
        let candidate = artifact_with_metrics(&[200, 400], 10, 5);

        let report =
            compare_perf_artifacts(&candidate, &baseline).expect("artifacts should compare");
        let wall_clock = report
            .wall_clock
            .expect("wall clock comparison should exist");

        assert_eq!(wall_clock.baseline_median_ns, 150);
        assert_eq!(wall_clock.candidate_median_ns, 300);
    }
}
