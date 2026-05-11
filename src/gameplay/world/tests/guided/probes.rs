use super::super::support::probes::{
    GuidedProbeWindow, run_guided_five_minute_soak_probe, run_guided_food_restock_acceptance_probe,
    run_guided_medium_duration_regression_probe,
};
use crate::gameplay::testing::autonomy::AutonomySignal;

#[test]
fn guided_opening_autonomy_probe_restocks_food_without_seeded_supplies() {
    run_guided_food_restock_acceptance_probe(GuidedProbeWindow::FoodRestockAcceptance.seconds());
}

#[test]
fn guided_opening_medium_duration_regression_probe_stays_stable() {
    let probe = run_guided_medium_duration_regression_probe();

    assert_eq!(
        probe.report.seconds_simulated,
        GuidedProbeWindow::SharedSignals.seconds()
    );
    assert_eq!(
        probe.report.diagnostic_label,
        Some("guided-medium-regression")
    );
    assert!(probe.report.runtime_invariant_failure.is_none());
    assert!(probe.report.death_reasons.is_empty());
    assert!(probe.report.observed(AutonomySignal::CampfireBuilt));
    assert!(probe.report.observed(AutonomySignal::ReadyFoodInStorage));
    assert!(probe.report.observed(AutonomySignal::RenewableFoodRegrew));
}

#[test]
#[ignore = "opt-in five-minute deterministic soak for tuning runs via `just soak guided`"]
fn guided_opening_five_minute_soak_emits_autonomy_trace_artifact() {
    let probe = run_guided_five_minute_soak_probe();

    let artifact_path = probe
        .emit_requested_artifact()
        .expect("guided soak should request a trace artifact")
        .expect("guided soak should write a trace artifact");
    assert!(artifact_path.starts_with(std::env::temp_dir()));
    assert!(
        artifact_path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .contains("guided-five-minute-soak")
    );
}
