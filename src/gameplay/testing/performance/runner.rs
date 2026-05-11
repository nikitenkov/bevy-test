use std::any::Any;
use std::ffi::OsString;
use std::fs;

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use super::artifact::{PerfArtifact, PerfRunArtifact, PerfWallClockSummary};
use super::callgrind::{CallgrindRuntimeCollectionConfig, activate_callgrind_runtime_collection};
use super::collector::{PerfTimingScope, PerformanceCollector, increment_perf_counter};
use super::compare::{
    compare_perf_artifact_to_budget, compare_perf_artifacts, format_perf_comparison_report,
    read_perf_artifact, read_perf_budget_manifest,
};
use super::profiling_trace_features_enabled;
use super::workload::{PerfWorkloadDefinition, available_perf_workloads, find_perf_workload_by_id};
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PerfCompareMode {
    BaselineArtifact {
        baseline_path: PathBuf,
        candidate_path: PathBuf,
    },
    BudgetManifest {
        budget_path: PathBuf,
        candidate_path: PathBuf,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerfProbeCli {
    pub workload: Option<String>,
    pub runs: u32,
    pub output_path: Option<PathBuf>,
    pub list_workloads: bool,
    pub callgrind_runtime_only: bool,
    pub compare: Option<PerfCompareMode>,
}

impl Default for PerfProbeCli {
    fn default() -> Self {
        Self {
            workload: None,
            runs: 1,
            output_path: None,
            list_workloads: false,
            callgrind_runtime_only: false,
            compare: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PerfProbeOutcome {
    ArtifactWritten(PathBuf),
    Comparison { summary: String, passed: bool },
}

pub fn parse_perf_probe_cli(
    args: impl IntoIterator<Item = OsString>,
) -> Result<PerfProbeCli, String> {
    let mut args = args.into_iter();
    let _program = args.next();
    let mut cli = PerfProbeCli::default();
    let mut positionals = Vec::new();
    let mut runs_explicitly_set = false;

    while let Some(arg) = args.next() {
        match arg.to_string_lossy().as_ref() {
            "--list" => {
                cli.list_workloads = true;
            }
            "--callgrind-runtime-only" => {
                cli.callgrind_runtime_only = true;
            }
            "--runs" => {
                let Some(raw_runs) = args.next() else {
                    return Err(String::from("missing value for --runs"));
                };
                let runs = raw_runs
                    .to_string_lossy()
                    .parse::<u32>()
                    .map_err(|_| String::from("expected --runs to be a positive integer"))?;
                if runs == 0 {
                    return Err(String::from("expected --runs to be at least 1"));
                }
                cli.runs = runs;
                runs_explicitly_set = true;
            }
            "--output" => {
                let Some(path) = args.next() else {
                    return Err(String::from("missing value for --output"));
                };
                cli.output_path = Some(PathBuf::from(path));
            }
            "--compare" => {
                let Some(path) = args.next() else {
                    return Err(String::from("missing value for --compare"));
                };
                if cli.compare.is_some() {
                    return Err(String::from(
                        "expected at most one comparison mode; choose either --compare or --compare-budget",
                    ));
                }
                cli.compare = Some(PerfCompareMode::BaselineArtifact {
                    baseline_path: PathBuf::from(path),
                    candidate_path: PathBuf::new(),
                });
            }
            "--compare-budget" => {
                let Some(path) = args.next() else {
                    return Err(String::from("missing value for --compare-budget"));
                };
                if cli.compare.is_some() {
                    return Err(String::from(
                        "expected at most one comparison mode; choose either --compare or --compare-budget",
                    ));
                }
                cli.compare = Some(PerfCompareMode::BudgetManifest {
                    budget_path: PathBuf::from(path),
                    candidate_path: PathBuf::new(),
                });
            }
            flag if flag.starts_with("--") => {
                return Err(format!(
                    "unknown argument `{flag}`; expected --list, --callgrind-runtime-only, --runs <n>, --output <path>, --compare <baseline>, --compare-budget <manifest>, or <workload>"
                ));
            }
            value => positionals.push(value.to_string()),
        }
    }

    if cli.list_workloads {
        if cli.compare.is_some()
            || cli.output_path.is_some()
            || runs_explicitly_set
            || cli.callgrind_runtime_only
            || !positionals.is_empty()
        {
            return Err(String::from(
                "`--list` does not accept workloads, comparison flags, --callgrind-runtime-only, --runs, or --output",
            ));
        }
        return Ok(cli);
    }

    if let Some(compare) = cli.compare.as_mut() {
        if cli.output_path.is_some() || runs_explicitly_set || cli.callgrind_runtime_only {
            return Err(String::from(
                "comparison mode does not accept --callgrind-runtime-only, --runs, or --output",
            ));
        }
        if positionals.len() != 1 {
            return Err(match compare {
                PerfCompareMode::BaselineArtifact { .. } => String::from(
                    "expected candidate artifact path after --compare <baseline-artifact>",
                ),
                PerfCompareMode::BudgetManifest { .. } => String::from(
                    "expected candidate artifact path after --compare-budget <budget-manifest>",
                ),
            });
        }
        let candidate_path = PathBuf::from(positionals.pop().unwrap_or_default());
        match compare {
            PerfCompareMode::BaselineArtifact {
                candidate_path: slot,
                ..
            }
            | PerfCompareMode::BudgetManifest {
                candidate_path: slot,
                ..
            } => {
                *slot = candidate_path;
            }
        }
        return Ok(cli);
    }

    if positionals.is_empty() {
        return Err(String::from(
            "missing workload id; pass --list to inspect available workloads",
        ));
    }
    if positionals.len() > 1 {
        return Err(String::from(
            "expected exactly one workload id; use --list to inspect available workloads",
        ));
    }
    cli.workload = positionals.pop();

    Ok(cli)
}

pub fn print_available_perf_workloads() {
    for workload in available_perf_workloads() {
        println!("{}\t{}", workload.id, workload.description);
    }
}

pub fn run_perf_probe(cli: &PerfProbeCli) -> Result<PerfProbeOutcome, String> {
    if let Some(compare) = &cli.compare {
        return run_perf_probe_comparison(compare);
    }

    let workload_id = cli
        .workload
        .as_deref()
        .ok_or_else(|| String::from("missing workload id"))?;
    let workload = find_perf_workload_by_id(workload_id).ok_or_else(|| {
        let known = available_perf_workloads()
            .iter()
            .map(|workload| workload.id)
            .collect::<Vec<_>>()
            .join(", ");
        format!("unknown workload `{workload_id}`; known workloads: {known}")
    })?;
    let generated_at_unix_seconds = unix_timestamp_seconds()?;
    let artifact = run_perf_probe_with_workload(
        cli.runs,
        generated_at_unix_seconds,
        workload,
        cli.callgrind_runtime_only,
    )?;
    let output_path = cli
        .output_path
        .clone()
        .unwrap_or_else(|| default_output_path(workload.id, generated_at_unix_seconds));
    write_perf_artifact(&output_path, &artifact)?;
    Ok(PerfProbeOutcome::ArtifactWritten(output_path))
}

fn run_perf_probe_comparison(compare: &PerfCompareMode) -> Result<PerfProbeOutcome, String> {
    let (candidate_path, report) = match compare {
        PerfCompareMode::BaselineArtifact {
            baseline_path,
            candidate_path,
        } => {
            let candidate = read_perf_artifact(candidate_path)?;
            let baseline = read_perf_artifact(baseline_path)?;
            (
                candidate_path,
                compare_perf_artifacts(&candidate, &baseline)?,
            )
        }
        PerfCompareMode::BudgetManifest {
            budget_path,
            candidate_path,
        } => {
            let candidate = read_perf_artifact(candidate_path)?;
            let budget = read_perf_budget_manifest(budget_path)?;
            (
                candidate_path,
                compare_perf_artifact_to_budget(&candidate, &budget)?,
            )
        }
    };

    let mut summary = format_perf_comparison_report(&report);
    summary.push_str(&format!(
        "\nCandidate artifact: {}",
        candidate_path.display()
    ));
    Ok(PerfProbeOutcome::Comparison {
        summary,
        passed: report.passed(),
    })
}

fn run_perf_probe_with_workload(
    runs: u32,
    generated_at_unix_seconds: u64,
    workload: &PerfWorkloadDefinition,
    callgrind_runtime_only: bool,
) -> Result<PerfArtifact, String> {
    let mut run_artifacts = Vec::with_capacity(runs as usize);
    for run_index in 1..=runs {
        let started = Instant::now();
        let collector = PerformanceCollector::default();
        // Keep runner-level metrics in the same collector as the workload itself.
        let _collector_session = collector.activate();
        let _callgrind_runtime_collection = callgrind_runtime_only.then(|| {
            activate_callgrind_runtime_collection(CallgrindRuntimeCollectionConfig::default())
        });
        let _trace_span = profiling_trace_features_enabled()
            .then(|| tracing::info_span!("perf_probe.run").entered());
        let output = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _workload_scope = PerfTimingScope::start("runner", "workload");
            increment_perf_counter("runner", "runs_started");
            (workload.run)(&collector)
        }))
        .map_err(|payload| {
            format!(
                "workload `{}` failed deterministic assertions on run {}: {}",
                workload.id,
                run_index,
                panic_payload_message(payload.as_ref())
            )
        })?;

        run_artifacts.push(PerfRunArtifact {
            run_index,
            wall_clock: PerfWallClockSummary::from_duration(started.elapsed()),
            cadence: output.cadence,
            metric_groups: collector.snapshot(),
            summaries: output.summaries,
        });
    }

    Ok(PerfArtifact::new(
        generated_at_unix_seconds,
        workload.metadata(),
        runs,
        run_artifacts,
    ))
}

fn write_perf_artifact(path: &Path, artifact: &PerfArtifact) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("failed to create {}: {error}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(artifact)
        .map_err(|error| format!("failed to serialize perf artifact: {error}"))?;
    fs::write(path, json).map_err(|error| format!("failed to write {}: {error}", path.display()))
}

fn default_output_path(workload_id: &str, generated_at_unix_seconds: u64) -> PathBuf {
    PathBuf::from("target")
        .join("perf-probes")
        .join(format!("{workload_id}-{generated_at_unix_seconds}.json"))
}

fn unix_timestamp_seconds() -> Result<u64, String> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .map_err(|error| format!("system clock is before unix epoch: {error}"))
}

fn panic_payload_message(payload: &(dyn Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<String>() {
        return message.clone();
    }
    if let Some(message) = payload.downcast_ref::<&'static str>() {
        return (*message).to_string();
    }
    String::from("non-string panic payload")
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::fs;

    use std::process;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;
    use crate::gameplay::testing::performance::{
        PerfArtifact, PerfRunSummaries, PerfTimingScope, PerfWorkloadDefinition,
        PerfWorkloadRunOutput, PerformanceCollector, increment_perf_counter, record_perf_counter,
    };
    use crate::gameplay::testing::runtime::LiveLoopCadenceSnapshot;

    const TEST_WORKLOAD: PerfWorkloadDefinition = PerfWorkloadDefinition {
        id: "fake-workload",
        description: "Fake workload for perf runner tests",
        scenario_id: None,
        start_variant_id: None,
        seed: None,
        simulated_seconds: 0,
        run: run_fake_workload,
    };

    const PANICKING_WORKLOAD: PerfWorkloadDefinition = PerfWorkloadDefinition {
        id: "panicking-workload",
        description: "Panicking workload for perf runner tests",
        scenario_id: None,
        start_variant_id: None,
        seed: None,
        simulated_seconds: 0,
        run: run_panicking_workload,
    };

    fn run_fake_workload(collector: &PerformanceCollector) -> PerfWorkloadRunOutput {
        let _active = collector.activate();
        record_perf_counter("fake", "calls", 2);
        increment_perf_counter("fake", "calls");
        {
            let _scope = PerfTimingScope::start("fake", "work");
        }

        PerfWorkloadRunOutput {
            cadence: LiveLoopCadenceSnapshot {
                frames: 4,
                fixed_steps: 8,
                max_fixed_steps_per_frame: 2,
                frames_with_multiple_fixed_steps: 2,
                jobs_planning_refresh_runs: 1,
                max_jobs_planning_dirty_settlements: 1,
                game_time: None,
                season: None,
            },
            summaries: PerfRunSummaries::default(),
        }
    }

    fn run_panicking_workload(_collector: &PerformanceCollector) -> PerfWorkloadRunOutput {
        panic!("deterministic expectation failed");
    }

    fn write_temp_json(name: &str, value: &PerfArtifact) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time should be after unix epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "gatherers2-perf-{name}-{}-{nonce}.json",
            process::id()
        ));
        let json = serde_json::to_string_pretty(value).expect("artifact should serialize");
        fs::write(&path, json).expect("temp artifact should write");
        path
    }

    #[test]
    fn cli_parser_accepts_named_workload_and_flags() {
        let cli = parse_perf_probe_cli([
            OsString::from("perf_probe"),
            OsString::from("sandbox-live-loop-120s"),
            OsString::from("--callgrind-runtime-only"),
            OsString::from("--runs"),
            OsString::from("3"),
            OsString::from("--output"),
            OsString::from("target/custom.json"),
        ])
        .expect("cli should parse");

        assert_eq!(
            cli,
            PerfProbeCli {
                workload: Some(String::from("sandbox-live-loop-120s")),
                runs: 3,
                output_path: Some(PathBuf::from("target/custom.json")),
                list_workloads: false,
                callgrind_runtime_only: true,
                compare: None,
            }
        );
    }

    #[test]
    fn cli_parser_accepts_artifact_compare_mode() {
        let cli = parse_perf_probe_cli([
            OsString::from("perf_probe"),
            OsString::from("--compare"),
            OsString::from("target/baseline.json"),
            OsString::from("target/candidate.json"),
        ])
        .expect("compare mode should parse");

        assert_eq!(
            cli.compare,
            Some(PerfCompareMode::BaselineArtifact {
                baseline_path: PathBuf::from("target/baseline.json"),
                candidate_path: PathBuf::from("target/candidate.json"),
            })
        );
    }

    #[test]
    fn cli_parser_rejects_runs_flag_in_compare_mode_even_when_one() {
        let error = parse_perf_probe_cli([
            OsString::from("perf_probe"),
            OsString::from("--compare"),
            OsString::from("target/baseline.json"),
            OsString::from("--callgrind-runtime-only"),
            OsString::from("--runs"),
            OsString::from("1"),
            OsString::from("target/candidate.json"),
        ])
        .expect_err("comparison mode should reject --runs even when it is one");

        assert!(error.contains(
            "comparison mode does not accept --callgrind-runtime-only, --runs, or --output"
        ));
    }

    #[test]
    fn cli_parser_requires_a_workload_unless_listing() {
        let error = parse_perf_probe_cli([OsString::from("perf_probe")])
            .expect_err("missing workload should error");

        assert!(error.contains("missing workload id"));
    }

    #[test]
    fn cli_parser_rejects_callgrind_runtime_only_in_list_mode() {
        let error = parse_perf_probe_cli([
            OsString::from("perf_probe"),
            OsString::from("--list"),
            OsString::from("--callgrind-runtime-only"),
        ])
        .expect_err("list mode should reject runtime-only profiling");

        assert!(error.contains("`--list` does not accept"));
    }

    #[test]
    fn runner_uses_target_perf_probes_for_default_output_path() {
        let path = default_output_path("sandbox-live-loop-120s", 1234);
        assert_eq!(
            path,
            PathBuf::from("target/perf-probes/sandbox-live-loop-120s-1234.json")
        );
    }

    #[test]
    fn runner_builds_artifact_for_each_requested_run() {
        let artifact: PerfArtifact = run_perf_probe_with_workload(2, 77, &TEST_WORKLOAD, false)
            .expect("workload should succeed");

        assert_eq!(artifact.generated_at_unix_seconds, 77);
        assert_eq!(artifact.runs_requested, 2);
        assert_eq!(artifact.workload.id, "fake-workload");
        assert_eq!(artifact.runs.len(), 2);
        assert_eq!(artifact.runs[0].metric_groups[0].name, "fake");
        assert_eq!(artifact.runs[0].metric_groups[0].counters["calls"], 3);
        assert_eq!(artifact.runs[0].metric_groups[0].timings["work"].count, 1);
        assert_eq!(artifact.runs[1].cadence.fixed_steps, 8);
    }

    #[test]
    fn runner_surfaces_deterministic_workload_failures_without_writing_success_output() {
        let error = run_perf_probe_with_workload(1, 77, &PANICKING_WORKLOAD, false)
            .expect_err("panic should be surfaced as an error");

        assert!(error.contains("deterministic expectation failed"));
        assert!(error.contains("panicking-workload"));
    }

    #[test]
    fn runner_returns_failed_comparison_outcome_for_structural_regressions() {
        let baseline = PerfArtifact::new(
            42,
            TEST_WORKLOAD.metadata(),
            1,
            vec![crate::gameplay::testing::performance::PerfRunArtifact {
                run_index: 1,
                wall_clock: crate::gameplay::testing::performance::PerfWallClockSummary {
                    elapsed_ns: 100,
                },
                cadence: LiveLoopCadenceSnapshot {
                    frames: 1,
                    fixed_steps: 8,
                    max_fixed_steps_per_frame: 1,
                    frames_with_multiple_fixed_steps: 0,
                    jobs_planning_refresh_runs: 1,
                    max_jobs_planning_dirty_settlements: 1,
                    game_time: None,
                    season: None,
                },
                metric_groups: vec![
                    crate::gameplay::testing::performance::PerfMetricGroupArtifact {
                        name: String::from("fake"),
                        counters: BTreeMap::from([(String::from("calls"), 3)]),
                        timings: BTreeMap::new(),
                    },
                ],
                summaries: PerfRunSummaries::default(),
            }],
        );
        let candidate = PerfArtifact::new(
            43,
            TEST_WORKLOAD.metadata(),
            1,
            vec![crate::gameplay::testing::performance::PerfRunArtifact {
                run_index: 1,
                wall_clock: crate::gameplay::testing::performance::PerfWallClockSummary {
                    elapsed_ns: 140,
                },
                cadence: LiveLoopCadenceSnapshot {
                    frames: 1,
                    fixed_steps: 8,
                    max_fixed_steps_per_frame: 1,
                    frames_with_multiple_fixed_steps: 0,
                    jobs_planning_refresh_runs: 1,
                    max_jobs_planning_dirty_settlements: 1,
                    game_time: None,
                    season: None,
                },
                metric_groups: vec![
                    crate::gameplay::testing::performance::PerfMetricGroupArtifact {
                        name: String::from("fake"),
                        counters: BTreeMap::from([(String::from("calls"), 5)]),
                        timings: BTreeMap::new(),
                    },
                ],
                summaries: PerfRunSummaries::default(),
            }],
        );

        let baseline_path = write_temp_json("baseline", &baseline);
        let candidate_path = write_temp_json("candidate", &candidate);
        let cli = PerfProbeCli {
            workload: None,
            runs: 1,
            output_path: None,
            list_workloads: false,
            callgrind_runtime_only: false,
            compare: Some(PerfCompareMode::BaselineArtifact {
                baseline_path: baseline_path.clone(),
                candidate_path: candidate_path.clone(),
            }),
        };

        let outcome = run_perf_probe(&cli).expect("comparison should return an outcome");
        assert!(matches!(
            outcome,
            PerfProbeOutcome::Comparison { passed: false, .. }
        ));

        let _ = fs::remove_file(baseline_path);
        let _ = fs::remove_file(candidate_path);
    }
}
