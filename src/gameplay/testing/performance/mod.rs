mod artifact;
mod callgrind;
mod collector;
mod compare;
mod phase_timing;
mod runner;
mod workload;

pub use artifact::{
    PERF_ARTIFACT_SCHEMA_VERSION, PerfArtifact, PerfAutonomyCountersSummary, PerfAutonomySummary,
    PerfMetricGroupArtifact, PerfObservedMilestoneSummary, PerfRunArtifact, PerfRunSummaries,
    PerfRuntimeInvariantFailureSummary, PerfTimingSummary, PerfWallClockSummary,
    PerfWorkloadMetadata,
};
pub use callgrind::{
    ActiveCallgrindRuntimeCollection, CallgrindRuntimeCollectionConfig,
    activate_callgrind_runtime_collection, callgrind_runtime_collection_active,
    take_callgrind_gameplay_step_warmup_steps, take_callgrind_live_loop_warmup_frames,
};
pub use collector::{
    ActivePerformanceCollector, AppPerformanceCollector, PerfTimingScope,
    PerformanceCollectionConfig, PerformanceCollector, increment_perf_counter,
    install_performance_collection, profiling_trace_features_enabled, record_perf_counter,
};
pub use compare::{
    PERF_BUDGET_MANIFEST_SCHEMA_VERSION, PerfBudgetManifest, PerfComparisonReport,
    PerfComparisonTarget, PerfMetricBudget, PerfStructuralRegression, PerfWallClockComparison,
    PerfWorkloadBudget, compare_perf_artifact_to_budget, compare_perf_artifacts,
    format_perf_comparison_report, read_perf_artifact, read_perf_budget_manifest,
};
pub use runner::{
    PerfCompareMode, PerfProbeCli, PerfProbeOutcome, parse_perf_probe_cli,
    print_available_perf_workloads, run_perf_probe,
};
pub use workload::{
    PerfWorkloadDefinition, PerfWorkloadRunOutput, available_perf_workloads,
    find_perf_workload_by_id,
};
