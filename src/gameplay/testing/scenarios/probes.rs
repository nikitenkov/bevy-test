use super::super::autonomy::{
    SettlementAutonomyExpectationPreset, SettlementAutonomyReport,
    configure_guided_autonomy_scenario, configure_guided_progression_autonomy_probe,
    configure_sandbox_cellular_field_autonomy_probe, configure_sandbox_field_autonomy_probe,
    configure_sandbox_fish_cascade_autonomy_probe,
    configure_sandbox_food_preservation_autonomy_probe,
    configure_sandbox_forest_lifecycle_autonomy_probe,
    configure_sandbox_second_wave_autonomy_probe,
};
use super::bootstrap::{
    ScenarioAutonomyArtifactCapture, ScenarioAutonomyProbeResult, ScenarioAutonomyProbeSpec,
    ScenarioAutonomySetupHook, run_scenario_autonomy_probe,
};
use crate::gameplay::testing::scenarios::guided::GuidedProbeWindow;
use crate::gameplay::world::{self, SelectedScenarioId};

const GUIDED_MEDIUM_REGRESSION_LABEL: &str = "guided-medium-regression";
const GUIDED_FIVE_MINUTE_SOAK_LABEL: &str = "guided-five-minute-soak";
const PROCEDURAL_OPENING_STABILITY_SECONDS: u32 = 60;
const SANDBOX_MEDIUM_REGRESSION_LABEL: &str = "sandbox-medium-regression";
const SANDBOX_CELLULAR_FIELD_AUTONOMY_LABEL: &str = "sandbox-cellular-field-autonomy";
const SANDBOX_CULTIVATED_FIELD_YEAR_LABEL: &str = "sandbox-cultivated-field-year";
const SANDBOX_FOREST_LIFECYCLE_RECOVERY_LABEL: &str = "sandbox-forest-lifecycle-recovery";
const SANDBOX_FIVE_MINUTE_SOAK_LABEL: &str = "sandbox-five-minute-soak";
const SANDBOX_FISH_CASCADE_LABEL: &str = "sandbox-fish-cascade";
const SANDBOX_FOOD_PRESERVATION_LABEL: &str = "sandbox-food-preservation";
const SANDBOX_SECOND_WAVE_PROGRESSION_LABEL: &str = "sandbox-second-wave-progression";
const SANDBOX_CULTIVATED_FIELD_YEAR_SECONDS: u32 = 420;
const SANDBOX_MEDIUM_DURATION_SECONDS: u32 = 240;
const SANDBOX_FOREST_LIFECYCLE_RECOVERY_SECONDS: u32 = 44;

fn run_scenario_probe_with_expectation<S>(
    scenario: S,
    seconds: u32,
    setup: Option<ScenarioAutonomySetupHook>,
    artifact_capture: ScenarioAutonomyArtifactCapture,
    diagnostic_label: &'static str,
    preset: SettlementAutonomyExpectationPreset,
) -> ScenarioAutonomyProbeResult
where
    S: Into<SelectedScenarioId>,
{
    let mut spec = ScenarioAutonomyProbeSpec::new(scenario, seconds)
        .with_artifact_capture(artifact_capture)
        .with_diagnostic_label(diagnostic_label);
    if let Some(setup) = setup {
        spec = spec.with_setup(setup);
    }
    let probe = run_scenario_autonomy_probe(spec);
    probe.report.expect_preset(preset);
    probe
}

pub fn expect_guided_food_restock_probe(report: &SettlementAutonomyReport) {
    report.expect_preset(SettlementAutonomyExpectationPreset::GuidedFoodRestock);
}

pub fn expect_guided_soak_probe(report: &SettlementAutonomyReport) {
    report.expect_preset(SettlementAutonomyExpectationPreset::GuidedSoak);
}

pub fn run_guided_food_restock_acceptance_probe(seconds: u32) -> SettlementAutonomyReport {
    let probe = run_scenario_probe_with_expectation(
        world::bootstrap::scenario_ids::GUIDED_OPENING,
        seconds,
        Some(configure_guided_progression_autonomy_probe),
        ScenarioAutonomyArtifactCapture::None,
        "guided-food-restock-acceptance",
        SettlementAutonomyExpectationPreset::GuidedFoodRestock,
    );
    probe.report
}

pub fn run_guided_medium_duration_regression_probe() -> ScenarioAutonomyProbeResult {
    run_scenario_probe_with_expectation(
        world::bootstrap::scenario_ids::GUIDED_OPENING,
        GuidedProbeWindow::SharedSignals.seconds(),
        Some(configure_guided_progression_autonomy_probe),
        ScenarioAutonomyArtifactCapture::None,
        GUIDED_MEDIUM_REGRESSION_LABEL,
        SettlementAutonomyExpectationPreset::GuidedSoak,
    )
}

pub fn run_guided_five_minute_soak_probe() -> ScenarioAutonomyProbeResult {
    run_scenario_probe_with_expectation(
        world::bootstrap::scenario_ids::GUIDED_OPENING,
        300,
        Some(configure_guided_autonomy_scenario),
        ScenarioAutonomyArtifactCapture::TraceArtifact,
        GUIDED_FIVE_MINUTE_SOAK_LABEL,
        SettlementAutonomyExpectationPreset::GuidedSoak,
    )
}

pub fn expect_sandbox_food_stability_probe(report: &SettlementAutonomyReport) {
    report.expect_preset(SettlementAutonomyExpectationPreset::SandboxFoodStability);
}

pub fn expect_procedural_opening_stability_probe(report: &SettlementAutonomyReport) {
    report.expect_preset(SettlementAutonomyExpectationPreset::ProceduralOpeningStability);
}

pub fn expect_procedural_lean_opening_viability_probe(report: &SettlementAutonomyReport) {
    report.expect_preset(SettlementAutonomyExpectationPreset::ProceduralLeanOpeningViability);
}

pub fn run_procedural_opening_stability_probe(
    preset_id: impl Into<Box<str>>,
    seed: u64,
    diagnostic_label: &'static str,
) -> ScenarioAutonomyProbeResult {
    let probe = run_scenario_autonomy_probe(
        ScenarioAutonomyProbeSpec::for_procedural_preset(
            preset_id,
            Some(seed),
            PROCEDURAL_OPENING_STABILITY_SECONDS,
        )
        .with_diagnostic_label(diagnostic_label),
    );
    expect_procedural_opening_stability_probe(&probe.report);
    probe
}

pub fn run_procedural_opening_stability_probe_with_start_policy(
    preset_id: impl Into<Box<str>>,
    seed: u64,
    start_policy_id: &str,
    diagnostic_label: &'static str,
) -> ScenarioAutonomyProbeResult {
    let probe = run_scenario_autonomy_probe(
        ScenarioAutonomyProbeSpec::for_procedural_preset_with_start_policy(
            preset_id,
            Some(seed),
            start_policy_id,
            PROCEDURAL_OPENING_STABILITY_SECONDS,
        )
        .with_diagnostic_label(diagnostic_label),
    );
    expect_procedural_opening_stability_probe(&probe.report);
    probe
}

pub fn run_procedural_opening_viability_probe_with_start_policy(
    preset_id: impl Into<Box<str>>,
    seed: u64,
    start_policy_id: &str,
    diagnostic_label: &'static str,
) -> ScenarioAutonomyProbeResult {
    let probe = run_scenario_autonomy_probe(
        ScenarioAutonomyProbeSpec::for_procedural_preset_with_start_policy(
            preset_id,
            Some(seed),
            start_policy_id,
            PROCEDURAL_OPENING_STABILITY_SECONDS,
        )
        .with_diagnostic_label(diagnostic_label),
    );
    expect_procedural_lean_opening_viability_probe(&probe.report);
    probe
}

pub fn run_sandbox_food_stability_acceptance_probe(seconds: u32) -> ScenarioAutonomyProbeResult {
    run_scenario_probe_with_expectation(
        world::bootstrap::scenario_ids::SANDBOX,
        seconds,
        None,
        ScenarioAutonomyArtifactCapture::None,
        "sandbox-food-stability-acceptance",
        SettlementAutonomyExpectationPreset::SandboxFoodStability,
    )
}

pub fn expect_sandbox_first_winter_probe(report: &SettlementAutonomyReport) {
    report.expect_preset(SettlementAutonomyExpectationPreset::SandboxFirstWinter);
}

pub fn run_sandbox_first_winter_acceptance_probe(seconds: u32) -> ScenarioAutonomyProbeResult {
    run_scenario_probe_with_expectation(
        world::bootstrap::scenario_ids::SANDBOX,
        seconds,
        None,
        ScenarioAutonomyArtifactCapture::None,
        "sandbox-first-winter-acceptance",
        SettlementAutonomyExpectationPreset::SandboxFirstWinter,
    )
}

pub fn expect_sandbox_live_hunt_probe(
    report: &SettlementAutonomyReport,
    completion_by_second: Option<u32>,
) {
    report.expect_preset(SettlementAutonomyExpectationPreset::SandboxLiveHunt {
        completion_by_second,
    });
}

pub fn run_sandbox_live_hunt_acceptance_probe(seconds: u32) -> ScenarioAutonomyProbeResult {
    run_scenario_probe_with_expectation(
        world::bootstrap::scenario_ids::SANDBOX,
        seconds,
        None,
        ScenarioAutonomyArtifactCapture::None,
        "sandbox-live-hunt-acceptance",
        SettlementAutonomyExpectationPreset::SandboxLiveHunt {
            completion_by_second: Some(seconds),
        },
    )
}

pub fn expect_sandbox_expansion_pressure_probe(report: &SettlementAutonomyReport) {
    report.expect_preset(SettlementAutonomyExpectationPreset::SandboxExpansionPressure);
}

pub fn run_sandbox_expansion_pressure_acceptance_probe(
    seconds: u32,
) -> ScenarioAutonomyProbeResult {
    run_scenario_probe_with_expectation(
        world::bootstrap::scenario_ids::SANDBOX,
        seconds,
        None,
        ScenarioAutonomyArtifactCapture::None,
        "sandbox-expansion-pressure-acceptance",
        SettlementAutonomyExpectationPreset::SandboxExpansionPressure,
    )
}

pub fn expect_sandbox_forest_lifecycle_recovery_probe(report: &SettlementAutonomyReport) {
    report.expect_preset(SettlementAutonomyExpectationPreset::SandboxForestLifecycleRecovery);
}

pub fn run_sandbox_forest_lifecycle_recovery_probe() -> ScenarioAutonomyProbeResult {
    run_scenario_probe_with_expectation(
        world::bootstrap::scenario_ids::SANDBOX,
        SANDBOX_FOREST_LIFECYCLE_RECOVERY_SECONDS,
        Some(configure_sandbox_forest_lifecycle_autonomy_probe),
        ScenarioAutonomyArtifactCapture::None,
        SANDBOX_FOREST_LIFECYCLE_RECOVERY_LABEL,
        SettlementAutonomyExpectationPreset::SandboxForestLifecycleRecovery,
    )
}

pub fn expect_sandbox_soak_probe(report: &SettlementAutonomyReport) {
    report.expect_preset(SettlementAutonomyExpectationPreset::SandboxSoak);
}

pub fn expect_sandbox_second_wave_progression_probe(report: &SettlementAutonomyReport) {
    report.expect_progression_stage_seconds(
        "second_wave",
        &[1],
        "sandbox second wave should trigger on the first simulated second after the authored starting sites clear",
    );
}

pub fn run_sandbox_medium_duration_regression_probe() -> ScenarioAutonomyProbeResult {
    let probe = run_scenario_probe_with_expectation(
        world::bootstrap::scenario_ids::SANDBOX,
        SANDBOX_MEDIUM_DURATION_SECONDS,
        None,
        ScenarioAutonomyArtifactCapture::None,
        SANDBOX_MEDIUM_REGRESSION_LABEL,
        SettlementAutonomyExpectationPreset::SandboxFoodStability,
    );
    probe
        .report
        .expect_preset(SettlementAutonomyExpectationPreset::SandboxLiveHunt {
            completion_by_second: Some(SANDBOX_MEDIUM_DURATION_SECONDS),
        });
    probe
        .report
        .expect_preset(SettlementAutonomyExpectationPreset::SandboxExpansionPressure);
    probe
        .report
        .expect_preset(SettlementAutonomyExpectationPreset::SandboxFirstWinter);
    probe
}

pub fn run_sandbox_second_wave_progression_probe() -> ScenarioAutonomyProbeResult {
    let probe = run_scenario_autonomy_probe(
        ScenarioAutonomyProbeSpec::new(
            world::bootstrap::scenario_ids::SANDBOX,
            SANDBOX_MEDIUM_DURATION_SECONDS,
        )
        .with_setup(configure_sandbox_second_wave_autonomy_probe)
        .with_diagnostic_label(SANDBOX_SECOND_WAVE_PROGRESSION_LABEL),
    );
    expect_sandbox_second_wave_progression_probe(&probe.report);
    probe
}

pub fn run_sandbox_food_preservation_probe() -> ScenarioAutonomyProbeResult {
    run_scenario_autonomy_probe(
        ScenarioAutonomyProbeSpec::new(
            world::bootstrap::scenario_ids::SANDBOX,
            SANDBOX_MEDIUM_DURATION_SECONDS,
        )
        .with_setup(configure_sandbox_food_preservation_autonomy_probe)
        .with_diagnostic_label(SANDBOX_FOOD_PRESERVATION_LABEL),
    )
}

pub fn run_sandbox_fish_cascade_probe() -> ScenarioAutonomyProbeResult {
    run_scenario_autonomy_probe(
        ScenarioAutonomyProbeSpec::new(
            world::bootstrap::scenario_ids::SANDBOX,
            SANDBOX_MEDIUM_DURATION_SECONDS,
        )
        .with_setup(configure_sandbox_fish_cascade_autonomy_probe)
        .with_diagnostic_label(SANDBOX_FISH_CASCADE_LABEL),
    )
}

pub fn run_sandbox_cultivated_field_year_probe() -> ScenarioAutonomyProbeResult {
    run_scenario_autonomy_probe(
        ScenarioAutonomyProbeSpec::new(
            world::bootstrap::scenario_ids::SANDBOX,
            SANDBOX_CULTIVATED_FIELD_YEAR_SECONDS,
        )
        .with_setup(configure_sandbox_field_autonomy_probe)
        .with_diagnostic_label(SANDBOX_CULTIVATED_FIELD_YEAR_LABEL),
    )
}

pub fn run_sandbox_cellular_field_autonomy_probe() -> ScenarioAutonomyProbeResult {
    run_scenario_autonomy_probe(
        ScenarioAutonomyProbeSpec::new(
            world::bootstrap::scenario_ids::SANDBOX,
            SANDBOX_CULTIVATED_FIELD_YEAR_SECONDS,
        )
        .with_setup(configure_sandbox_cellular_field_autonomy_probe)
        .with_diagnostic_label(SANDBOX_CELLULAR_FIELD_AUTONOMY_LABEL),
    )
}

pub fn run_sandbox_five_minute_soak_probe() -> ScenarioAutonomyProbeResult {
    run_scenario_probe_with_expectation(
        world::bootstrap::scenario_ids::SANDBOX,
        300,
        None,
        ScenarioAutonomyArtifactCapture::TraceArtifact,
        SANDBOX_FIVE_MINUTE_SOAK_LABEL,
        SettlementAutonomyExpectationPreset::SandboxSoak,
    )
}

pub fn run_bootstrapped_scenario_soak<S>(
    scenario: S,
    seconds: u32,
    preset: SettlementAutonomyExpectationPreset,
    diagnostic_label: &'static str,
) -> ScenarioAutonomyProbeResult
where
    S: Into<SelectedScenarioId>,
{
    run_scenario_probe_with_expectation(
        scenario,
        seconds,
        None,
        ScenarioAutonomyArtifactCapture::TraceArtifact,
        diagnostic_label,
        preset,
    )
}

#[cfg(test)]
mod tests {
    use super::run_sandbox_food_stability_acceptance_probe;

    #[test]
    #[should_panic(expected = "sandbox never harvested renewable food")]
    fn acceptance_probe_applies_expectation_presets_after_execution() {
        let _ = run_sandbox_food_stability_acceptance_probe(0);
    }
}
