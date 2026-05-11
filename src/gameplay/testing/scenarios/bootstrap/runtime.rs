use crate::gameplay::settlement::AiControlledSettlement;
use crate::gameplay::testing::{
    autonomy::{
        SettlementAutonomyReport, player_controlled_settlement, run_settlement_autonomy_probe,
    },
    runtime::{
        bootstrapped_gameplay_app_with_procedural_preset,
        bootstrapped_gameplay_app_with_procedural_start_policy,
        bootstrapped_gameplay_app_with_start_variant, procedural_test_start_variant,
        procedural_test_start_variant_with_start_policy,
    },
};
use crate::gameplay::world::{SelectedScenarioId, SelectedStartVariant};
use crate::prelude::*;

pub type ScenarioAutonomySetupHook = fn(&mut App, Entity);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScenarioSettlements {
    pub player: Entity,
    pub outpost: Entity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScenarioAutonomyArtifactCapture {
    #[default]
    None,
    TraceArtifact,
}

#[derive(Debug, Clone)]
pub struct ScenarioAutonomyProbeSpec {
    start_variant: SelectedStartVariant,
    seconds: u32,
    setup: Option<ScenarioAutonomySetupHook>,
    artifact_capture: ScenarioAutonomyArtifactCapture,
    diagnostic_label: Option<&'static str>,
}

impl ScenarioAutonomyProbeSpec {
    pub fn new<S>(scenario: S, seconds: u32) -> Self
    where
        S: Into<SelectedScenarioId>,
    {
        Self::for_start_variant(SelectedStartVariant::from(scenario.into()), seconds)
    }

    pub fn for_start_variant<V>(start_variant: V, seconds: u32) -> Self
    where
        V: Into<SelectedStartVariant>,
    {
        Self {
            start_variant: start_variant.into(),
            seconds,
            setup: None,
            artifact_capture: ScenarioAutonomyArtifactCapture::None,
            diagnostic_label: None,
        }
    }

    pub fn for_procedural_preset(
        preset_id: impl Into<Box<str>>,
        seed: Option<u64>,
        seconds: u32,
    ) -> Self {
        Self::for_start_variant(procedural_test_start_variant(preset_id, seed), seconds)
    }

    pub fn for_procedural_preset_with_start_policy(
        preset_id: impl Into<Box<str>>,
        seed: Option<u64>,
        start_policy_id: &str,
        seconds: u32,
    ) -> Self {
        Self::for_start_variant(
            procedural_test_start_variant_with_start_policy(preset_id, seed, Some(start_policy_id)),
            seconds,
        )
    }

    pub fn with_setup(mut self, setup: ScenarioAutonomySetupHook) -> Self {
        self.setup = Some(setup);
        self
    }

    pub fn with_artifact_capture(
        mut self,
        artifact_capture: ScenarioAutonomyArtifactCapture,
    ) -> Self {
        self.artifact_capture = artifact_capture;
        self
    }

    pub fn with_diagnostic_label(mut self, diagnostic_label: &'static str) -> Self {
        self.diagnostic_label = Some(diagnostic_label);
        self
    }

    pub const fn start_variant(&self) -> &SelectedStartVariant {
        &self.start_variant
    }

    pub fn scenario(&self) -> Option<&str> {
        self.start_variant
            .as_authored_scenario_id()
            .map(SelectedScenarioId::as_str)
    }

    pub const fn seconds(&self) -> u32 {
        self.seconds
    }

    pub const fn setup(&self) -> Option<ScenarioAutonomySetupHook> {
        self.setup
    }

    pub const fn artifact_capture(&self) -> ScenarioAutonomyArtifactCapture {
        self.artifact_capture
    }

    pub const fn diagnostic_label(&self) -> Option<&'static str> {
        self.diagnostic_label
    }
}

pub struct ScenarioAutonomyProbeResult {
    pub app: App,
    #[cfg(test)]
    pub player_settlement: Entity,
    pub report: SettlementAutonomyReport,
    pub artifact_capture: ScenarioAutonomyArtifactCapture,
}

impl ScenarioAutonomyProbeResult {
    pub fn emit_requested_artifact(&self) -> Option<std::io::Result<PathBuf>> {
        match self.artifact_capture {
            ScenarioAutonomyArtifactCapture::None => None,
            ScenarioAutonomyArtifactCapture::TraceArtifact => {
                Some(self.report.emit_trace_artifact())
            }
        }
    }
}

pub fn bootstrapped_start_variant_app<V>(start_variant: V) -> App
where
    V: Into<SelectedStartVariant>,
{
    bootstrapped_gameplay_app_with_start_variant(start_variant)
}

pub fn bootstrapped_procedural_preset_app(
    preset_id: impl Into<Box<str>>,
    seed: Option<u64>,
) -> App {
    bootstrapped_gameplay_app_with_procedural_preset(preset_id, seed)
}

pub fn bootstrapped_procedural_preset_app_with_start_policy(
    preset_id: impl Into<Box<str>>,
    seed: Option<u64>,
    start_policy_id: &str,
) -> App {
    bootstrapped_gameplay_app_with_procedural_start_policy(preset_id, seed, start_policy_id)
}

pub fn bootstrapped_scenario_app<S>(scenario: S) -> App
where
    S: Into<SelectedScenarioId>,
{
    bootstrapped_start_variant_app(SelectedStartVariant::from(scenario.into()))
}

/// Returns the player settlement and the authored AI outpost for a handcrafted scenario world.
pub fn scenario_settlements(world: &mut World) -> ScenarioSettlements {
    ScenarioSettlements {
        player: player_controlled_settlement(world),
        outpost: world
            .query_filtered::<Entity, With<AiControlledSettlement>>()
            .single(world)
            .expect("scenario should spawn exactly one AI-controlled outpost"),
    }
}

/// Boots a scenario and runs the shared settlement autonomy probe against the player settlement.
pub fn run_bootstrapped_scenario_autonomy_probe(
    scenario: impl Into<SelectedScenarioId>,
    seconds: u32,
) -> ScenarioAutonomyProbeResult {
    run_scenario_autonomy_probe(ScenarioAutonomyProbeSpec::new(scenario, seconds))
}

pub fn run_bootstrapped_start_variant_autonomy_probe(
    start_variant: impl Into<SelectedStartVariant>,
    seconds: u32,
) -> ScenarioAutonomyProbeResult {
    run_scenario_autonomy_probe(ScenarioAutonomyProbeSpec::for_start_variant(
        start_variant,
        seconds,
    ))
}

pub fn run_bootstrapped_procedural_preset_autonomy_probe(
    preset_id: impl Into<Box<str>>,
    seed: Option<u64>,
    seconds: u32,
) -> ScenarioAutonomyProbeResult {
    run_scenario_autonomy_probe(ScenarioAutonomyProbeSpec::for_procedural_preset(
        preset_id, seed, seconds,
    ))
}

pub fn run_bootstrapped_procedural_preset_autonomy_probe_with_start_policy(
    preset_id: impl Into<Box<str>>,
    seed: Option<u64>,
    start_policy_id: &str,
    seconds: u32,
) -> ScenarioAutonomyProbeResult {
    run_scenario_autonomy_probe(
        ScenarioAutonomyProbeSpec::for_procedural_preset_with_start_policy(
            preset_id,
            seed,
            start_policy_id,
            seconds,
        ),
    )
}

pub fn run_scenario_autonomy_probe(spec: ScenarioAutonomyProbeSpec) -> ScenarioAutonomyProbeResult {
    let mut app = bootstrapped_start_variant_app(spec.start_variant().clone());
    let player_settlement = player_controlled_settlement(app.world_mut());
    if let Some(setup) = spec.setup() {
        setup(&mut app, player_settlement);
    }
    let mut report = run_settlement_autonomy_probe(&mut app, player_settlement, spec.seconds());
    report.diagnostic_label = spec.diagnostic_label();

    ScenarioAutonomyProbeResult {
        app,
        #[cfg(test)]
        player_settlement,
        report,
        artifact_capture: spec.artifact_capture(),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ScenarioAutonomyArtifactCapture, ScenarioAutonomyProbeSpec, run_scenario_autonomy_probe,
    };
    use crate::gameplay::catalog::vanilla_ids::resource_semantics;
    use crate::gameplay::settlement::SettlementStorageSummary;
    use crate::gameplay::testing::autonomy::{
        clear_settlement_food_stock, player_controlled_settlement,
    };
    use crate::gameplay::world::{SelectedStartVariant, bootstrap::scenario_ids};

    #[test]
    fn scenario_probe_spec_runs_post_bootstrap_setup_hook() {
        let probe = run_scenario_autonomy_probe(
            ScenarioAutonomyProbeSpec::new(scenario_ids::SANDBOX, 0)
                .with_setup(clear_settlement_food_stock),
        );
        let resource_catalog = probe
            .app
            .world()
            .resource::<crate::gameplay::economy::ResourceCatalog>();
        let taxonomy_queries = probe
            .app
            .world()
            .resource::<crate::prelude::ResourceTaxonomyQueryService>();

        let summary = probe
            .app
            .world()
            .get::<SettlementStorageSummary>(probe.player_settlement)
            .expect("scenario settlement should expose storage summary");
        let public_food_owned: u32 = summary
            .iter()
            .filter(|(resource, _summary)| {
                taxonomy_queries.is_consumable_food(resource_catalog, *resource)
                    || resource_catalog.has_semantic(*resource, resource_semantics::RAW_INGREDIENT)
            })
            .map(|(_resource, summary)| summary.fetchable_public)
            .sum();
        assert_eq!(public_food_owned, 0);
    }

    #[test]
    fn scenario_probe_spec_records_requested_trace_artifact_capture() {
        let probe = run_scenario_autonomy_probe(
            ScenarioAutonomyProbeSpec::new(scenario_ids::SANDBOX, 0)
                .with_artifact_capture(ScenarioAutonomyArtifactCapture::TraceArtifact),
        );

        let artifact_path = probe
            .emit_requested_artifact()
            .expect("spec should request an artifact")
            .expect("trace artifact should be emitted");
        assert!(artifact_path.starts_with(std::env::temp_dir()));
    }

    #[test]
    fn scenario_probe_spec_applies_diagnostic_labels_to_artifact_names() {
        let probe = run_scenario_autonomy_probe(
            ScenarioAutonomyProbeSpec::new(scenario_ids::SANDBOX, 0)
                .with_artifact_capture(ScenarioAutonomyArtifactCapture::TraceArtifact)
                .with_diagnostic_label("sandbox medium regression"),
        );

        let artifact_path = probe
            .emit_requested_artifact()
            .expect("spec should request an artifact")
            .expect("trace artifact should be emitted");
        assert!(
            artifact_path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .contains("sandbox-medium-regression")
        );
        std::fs::remove_file(artifact_path).unwrap();
    }

    #[test]
    fn probe_specs_can_boot_procedural_presets_with_default_seed_fallbacks() {
        let mut probe =
            run_scenario_autonomy_probe(ScenarioAutonomyProbeSpec::for_procedural_preset(
                crate::gameplay::world::preset_ids::BOUNDED_V1,
                None,
                0,
            ));
        let default_seed =
            crate::gameplay::world::bootstrap::presets::ProceduralStartPresetRegistry::shared()
                .preset(crate::gameplay::world::preset_ids::BOUNDED_V1)
                .expect("bounded_v1 preset should exist")
                .default_seed();

        assert_eq!(
            probe.app.world().resource::<SelectedStartVariant>(),
            &SelectedStartVariant::procedural_preset(
                crate::gameplay::world::preset_ids::BOUNDED_V1,
                default_seed
            )
        );
        assert_eq!(
            probe.player_settlement,
            player_controlled_settlement(probe.app.world_mut())
        );
    }

    #[test]
    fn probe_specs_can_boot_procedural_presets_with_explicit_start_policies() {
        let mut probe = run_scenario_autonomy_probe(
            ScenarioAutonomyProbeSpec::for_procedural_preset_with_start_policy(
                crate::gameplay::world::preset_ids::BOUNDED_V1,
                Some(7),
                "blank_start_v1",
                0,
            ),
        );

        assert_eq!(
            probe.app.world().resource::<SelectedStartVariant>(),
            &SelectedStartVariant::procedural_preset_with_start_policy(
                crate::gameplay::world::preset_ids::BOUNDED_V1,
                7,
                "blank_start_v1",
            )
        );
        assert_eq!(
            probe.player_settlement,
            player_controlled_settlement(probe.app.world_mut())
        );
    }
}
