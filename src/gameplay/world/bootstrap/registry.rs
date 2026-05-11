use serde::{Deserialize, Serialize};

use super::assets::load_scenarios_from_assets;
use super::generated::resolve_generated_world_manifest;
use super::loaded::{LoadedScenarioManifest, resolve_loaded_scenario_manifest};
use super::presets::ProceduralStartPresetRegistry;
use super::provenance::{
    ProceduralGenerationProvenance, ProceduralGenerationRequestContract,
    ProceduralWorldIdentitySummary, ProceduralWorldOverviewSummary, ProceduralWorldRequest,
    procedural_world_identity_summary,
};
use super::spec::ScenarioDefinition;
use super::start_policies::ProceduralStartPolicyRegistry;
use crate::gameplay::catalog::load_gameplay_catalogs_from_assets;
use crate::gameplay::world::{SpawnRegionRegistry, TerrainRegistry, WildlifeSpeciesRegistry};
use crate::prelude::*;

pub mod scenario_ids {
    pub const GUIDED_OPENING: &str = "guided_opening";
    pub const SANDBOX: &str = "sandbox";
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioMetadata {
    id: Box<str>,
    label: Box<str>,
    description: Box<str>,
}

impl ScenarioMetadata {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn description(&self) -> &str {
        &self.description
    }
}

#[derive(Clone)]
struct RegisteredScenario {
    metadata: ScenarioMetadata,
    definition: &'static ScenarioDefinition,
    loaded_manifest: LoadedScenarioManifest,
}

#[derive(Resource, Clone)]
pub struct ScenarioRegistry {
    scenarios: BTreeMap<Box<str>, RegisteredScenario>,
    ordered_ids: Box<[Box<str>]>,
}

impl ScenarioRegistry {
    pub fn shared() -> &'static Self {
        Self::try_shared()
            .unwrap_or_else(|error| panic!("failed to load authored scenarios: {error}"))
    }

    pub fn try_shared() -> Result<&'static Self, &'static super::assets::ScenarioLoadError> {
        static REGISTRY: OnceLock<Result<ScenarioRegistry, super::assets::ScenarioLoadError>> =
            OnceLock::new();
        REGISTRY.get_or_init(Self::load_from_assets).as_ref()
    }

    pub fn load_from_assets() -> Result<Self, super::assets::ScenarioLoadError> {
        let mut scenarios = BTreeMap::new();
        let catalogs = load_gameplay_catalogs_from_assets().map_err(|error| {
            super::assets::ScenarioLoadError::CatalogLoadFailed {
                message: error.to_string().into_boxed_str(),
            }
        })?;
        let wildlife_registry = WildlifeSpeciesRegistry::try_shared().map_err(|error| {
            super::assets::ScenarioLoadError::CatalogLoadFailed {
                message: format!("wildlife species registry: {error}").into_boxed_str(),
            }
        })?;
        let terrain_registry = TerrainRegistry::try_shared().map_err(|error| {
            super::assets::ScenarioLoadError::CatalogLoadFailed {
                message: format!("terrain registry: {error}").into_boxed_str(),
            }
        })?;
        let spawn_region_registry = SpawnRegionRegistry::try_shared().map_err(|error| {
            super::assets::ScenarioLoadError::CatalogLoadFailed {
                message: format!("spawn region registry: {error}").into_boxed_str(),
            }
        })?;

        for scenario in
            load_scenarios_from_assets(terrain_registry, wildlife_registry, spawn_region_registry)?
        {
            let id = scenario.id.clone();
            scenarios.insert(
                id.clone(),
                RegisteredScenario {
                    metadata: ScenarioMetadata {
                        id: id.clone(),
                        label: scenario.label,
                        description: scenario.description,
                    },
                    definition: scenario.definition,
                    loaded_manifest: resolve_loaded_scenario_manifest(
                        &id,
                        scenario.path.as_ref(),
                        scenario.definition,
                        &catalogs.resource_catalog,
                        &catalogs.node_catalog,
                    )?,
                },
            );
        }

        let ordered_ids = scenarios
            .keys()
            .cloned()
            .collect::<Vec<_>>()
            .into_boxed_slice();

        Ok(Self {
            scenarios,
            ordered_ids,
        })
    }

    pub fn contains(&self, scenario_id: &str) -> bool {
        self.scenarios.contains_key(scenario_id)
    }

    pub fn definition(&self, scenario_id: &str) -> Option<&'static ScenarioDefinition> {
        self.scenarios
            .get(scenario_id)
            .map(|scenario| scenario.definition)
    }

    pub fn metadata(&self, scenario_id: &str) -> Option<&ScenarioMetadata> {
        self.scenarios
            .get(scenario_id)
            .map(|scenario| &scenario.metadata)
    }

    pub fn loaded_manifest(&self, scenario_id: &str) -> Option<&LoadedScenarioManifest> {
        self.scenarios
            .get(scenario_id)
            .map(|scenario| &scenario.loaded_manifest)
    }

    pub fn ordered_ids(&self) -> impl Iterator<Item = &str> + '_ {
        self.ordered_ids
            .iter()
            .map(|scenario_id| scenario_id.as_ref())
    }

    pub fn default_id(&self) -> &str {
        self.ordered_ids
            .first()
            .map(|scenario_id| scenario_id.as_ref())
            .unwrap_or(scenario_ids::GUIDED_OPENING)
    }

    #[cfg(test)]
    pub fn from_test_definitions(
        scenarios: &[(
            &'static str,
            &'static str,
            &'static str,
            &'static ScenarioDefinition,
        )],
    ) -> Result<Self, super::assets::ScenarioLoadError> {
        let catalogs = load_gameplay_catalogs_from_assets().map_err(|error| {
            super::assets::ScenarioLoadError::CatalogLoadFailed {
                message: error.to_string().into_boxed_str(),
            }
        })?;
        let mut registered = BTreeMap::new();

        for (id, label, description, definition) in scenarios {
            let id = Box::<str>::from(*id);
            registered.insert(
                id.clone(),
                RegisteredScenario {
                    metadata: ScenarioMetadata {
                        id: id.clone(),
                        label: Box::<str>::from(*label),
                        description: Box::<str>::from(*description),
                    },
                    definition,
                    loaded_manifest: resolve_loaded_scenario_manifest(
                        &id,
                        &id,
                        definition,
                        &catalogs.resource_catalog,
                        &catalogs.node_catalog,
                    )?,
                },
            );
        }

        let ordered_ids = registered
            .keys()
            .cloned()
            .collect::<Vec<_>>()
            .into_boxed_slice();

        Ok(Self {
            scenarios: registered,
            ordered_ids,
        })
    }
}

impl Default for ScenarioRegistry {
    fn default() -> Self {
        Self::shared().clone()
    }
}

/// Typed authored-scenario identifier used by authored-only helper APIs.
///
/// Startup and runtime selection should flow through [`SelectedStartVariant`]. Keep this wrapper for
/// authored contracts and helper entry points that intentionally accept authored scenario ids, not
/// as a parallel world-start resource.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct SelectedScenarioId(Box<str>);

impl SelectedScenarioId {
    pub fn new(scenario_id: impl Into<Box<str>>) -> Self {
        Self(scenario_id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for SelectedScenarioId {
    fn default() -> Self {
        Self::new(ScenarioRegistry::shared().default_id())
    }
}

impl AsRef<str> for SelectedScenarioId {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl From<&str> for SelectedScenarioId {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

impl From<String> for SelectedScenarioId {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

/// The primary world-start selection resource.
///
/// Represents which world start should be booted. Authored scenarios and procedural presets share
/// this selection surface.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub enum SelectedStartVariant {
    /// Boot an authored scenario selected by ID.
    AuthoredScenario(SelectedScenarioId),
    /// Boot a generated world request while preserving the legacy preset-style
    /// start-variant id used to select it.
    ProceduralPreset {
        preset_id: Box<str>,
        world_request: ProceduralWorldRequest,
    },
}

impl SelectedStartVariant {
    /// Creates a variant for an authored scenario.
    pub fn authored_scenario(scenario_id: impl Into<Box<str>>) -> Self {
        Self::AuthoredScenario(SelectedScenarioId::new(scenario_id))
    }

    /// Creates a procedural variant through the compatibility preset seam.
    pub fn procedural_preset(preset_id: impl Into<Box<str>>, seed: u64) -> Self {
        let preset_id = preset_id.into();
        let preset = ProceduralStartPresetRegistry::shared()
            .preset(preset_id.as_ref())
            .unwrap_or_else(|| panic!("unknown procedural preset id `{}`", preset_id.as_ref()));
        Self::ProceduralPreset {
            preset_id,
            world_request: preset.world_request(seed),
        }
    }

    pub fn procedural_preset_with_start_policy(
        preset_id: impl Into<Box<str>>,
        seed: u64,
        start_policy_id: &str,
    ) -> Self {
        let preset_id = preset_id.into();
        let preset = ProceduralStartPresetRegistry::shared()
            .preset(preset_id.as_ref())
            .unwrap_or_else(|| panic!("unknown procedural preset id `{}`", preset_id.as_ref()));
        let start_policy = ProceduralStartPolicyRegistry::shared()
            .policy(start_policy_id)
            .unwrap_or_else(|| panic!("unknown procedural start policy id `{start_policy_id}`"));
        Self::ProceduralPreset {
            preset_id,
            world_request: preset.world_request_with_start_policy(seed, start_policy),
        }
    }

    /// Returns the authored scenario ID if this start variant resolves through the scenario
    /// registry.
    pub fn as_authored_scenario_id(&self) -> Option<&SelectedScenarioId> {
        match self {
            Self::AuthoredScenario(id) => Some(id),
            Self::ProceduralPreset { .. } => None,
        }
    }

    pub fn start_variant_id(&self) -> &str {
        match self {
            Self::AuthoredScenario(id) => id.as_str(),
            Self::ProceduralPreset { preset_id, .. } => preset_id,
        }
    }

    pub fn seed(&self) -> Option<u64> {
        match self {
            Self::AuthoredScenario(_) => None,
            Self::ProceduralPreset { world_request, .. } => Some(world_request.requested_seed),
        }
    }

    pub fn diagnostic_label(&self) -> String {
        match self {
            Self::AuthoredScenario(id) => id.as_str().to_string(),
            Self::ProceduralPreset { world_request, .. } => {
                format!(
                    "generated:{} / {} / seed {}",
                    world_request.world.label,
                    world_request.start_policy.label,
                    world_request.requested_seed
                )
            }
        }
    }

    pub fn diagnostics(&self) -> SelectedStartVariantDiagnostics {
        let world_request = self.procedural_world_request();
        let generation_provenance = self.procedural_generation_provenance();
        let resolved_landscape_profile_id = generation_provenance
            .as_ref()
            .map(|provenance| provenance.resolved_landscape_profile_id().to_string());
        let world_identity = generation_provenance
            .as_ref()
            .and_then(procedural_world_identity_summary);
        let world_overview = generation_provenance
            .as_ref()
            .and_then(ProceduralGenerationProvenance::world_overview_summary);
        SelectedStartVariantDiagnostics {
            selected_start_variant: self.diagnostic_label(),
            start_variant_id: self.start_variant_id().to_string(),
            authored_scenario_id: self
                .as_authored_scenario_id()
                .map(|scenario_id| scenario_id.as_str().to_string()),
            seed: self.seed(),
            world_request,
            resolved_landscape_profile_id,
            generation_request: self.procedural_generation_request(),
            generation_summary: generation_provenance
                .as_ref()
                .map(ProceduralGenerationProvenance::summary),
            world_identity,
            world_overview,
            generation_provenance,
            rerun_command: Some(self.rerun_command()),
        }
    }

    pub fn rerun_command(&self) -> String {
        match self {
            Self::AuthoredScenario(id) => format!("just run-start-variant {}", id.as_str()),
            Self::ProceduralPreset {
                preset_id,
                world_request,
            } => {
                let preset = ProceduralStartPresetRegistry::shared()
                    .preset(preset_id.as_ref())
                    .unwrap_or_else(|| panic!("unknown procedural preset id `{}`", preset_id));
                if world_request.start_policy.policy_id.as_ref() == preset.start_policy().id() {
                    format!(
                        "just run-start-variant {preset_id} {}",
                        world_request.requested_seed
                    )
                } else {
                    format!(
                        "just run-start-variant {preset_id} {} {}",
                        world_request.requested_seed, world_request.start_policy.policy_id
                    )
                }
            }
        }
    }

    pub fn procedural_generation_request(&self) -> Option<ProceduralGenerationRequestContract> {
        self.procedural_world_request().map(|world_request| {
            let preset_registry = ProceduralStartPresetRegistry::shared();
            let preset = preset_registry
                .preset(world_request.world_selection_id())
                .unwrap_or_else(|| {
                    panic!(
                        "unknown procedural world selection `{}`",
                        world_request.world_selection_id()
                    )
                });
            preset.generation_request_contract_from_world_request(world_request.clone())
        })
    }

    pub fn procedural_world_request(&self) -> Option<ProceduralWorldRequest> {
        match self {
            Self::AuthoredScenario(_) => None,
            Self::ProceduralPreset { world_request, .. } => Some(world_request.clone()),
        }
    }

    pub fn procedural_generation_provenance(&self) -> Option<ProceduralGenerationProvenance> {
        let world_request = self.procedural_world_request()?;
        Some(
            resolve_generated_world_manifest(&world_request)
                .unwrap_or_else(|error| {
                    panic!(
                        "failed to resolve procedural generation provenance for `{}` with seed {}: {error}",
                        world_request.start_policy.policy_id, world_request.requested_seed
                    )
                })
                .generation_provenance()
                .cloned()
                .unwrap_or_else(|| {
                    panic!(
                        "missing generation provenance for procedural start policy `{}` with seed {}",
                        world_request.start_policy.policy_id, world_request.requested_seed
                    )
                }),
        )
    }
}

#[derive(Resource, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SelectedStartVariantDiagnostics {
    pub selected_start_variant: String,
    pub start_variant_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub authored_scenario_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world_request: Option<ProceduralWorldRequest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolved_landscape_profile_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generation_request: Option<ProceduralGenerationRequestContract>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generation_summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world_identity: Option<ProceduralWorldIdentitySummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world_overview: Option<ProceduralWorldOverviewSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generation_provenance: Option<ProceduralGenerationProvenance>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rerun_command: Option<String>,
}

impl Default for SelectedStartVariant {
    fn default() -> Self {
        Self::AuthoredScenario(SelectedScenarioId::default())
    }
}

impl From<SelectedScenarioId> for SelectedStartVariant {
    fn from(id: SelectedScenarioId) -> Self {
        Self::AuthoredScenario(id)
    }
}

impl From<&str> for SelectedStartVariant {
    fn from(value: &str) -> Self {
        Self::AuthoredScenario(SelectedScenarioId::from(value))
    }
}

impl From<String> for SelectedStartVariant {
    fn from(value: String) -> Self {
        Self::AuthoredScenario(SelectedScenarioId::from(value))
    }
}

#[cfg(test)]
pub fn scenario_definition_by_id(scenario_id: &str) -> &'static ScenarioDefinition {
    ScenarioRegistry::shared()
        .definition(scenario_id)
        .unwrap_or_else(|| panic!("unknown authored scenario id `{scenario_id}`"))
}

pub fn scenario_loaded_manifest_by_id(scenario_id: &str) -> &'static LoadedScenarioManifest {
    ScenarioRegistry::shared()
        .loaded_manifest(scenario_id)
        .unwrap_or_else(|| panic!("unknown authored scenario id `{scenario_id}`"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::world::bootstrap::preset_ids;

    #[test]
    fn authored_registry_loads_guided_and_sandbox_assets() {
        let registry = ScenarioRegistry::load_from_assets().expect("scenario assets should load");

        assert_eq!(
            registry.ordered_ids().collect::<Vec<_>>(),
            vec![scenario_ids::GUIDED_OPENING, scenario_ids::SANDBOX]
        );
        assert_eq!(
            registry
                .metadata(scenario_ids::GUIDED_OPENING)
                .expect("guided metadata")
                .label(),
            "Guided opening"
        );
        assert!(
            registry
                .metadata(scenario_ids::SANDBOX)
                .expect("sandbox metadata")
                .description()
                .contains("second-wave pressure")
        );
    }

    #[test]
    fn selected_start_variant_exposes_authored_scenario_id() {
        let variant = SelectedStartVariant::authored_scenario(scenario_ids::SANDBOX);

        assert_eq!(
            variant.as_authored_scenario_id(),
            Some(&SelectedScenarioId::from(scenario_ids::SANDBOX))
        );
    }

    #[test]
    fn selected_start_variant_returns_none_for_procedural_presets() {
        let variant = SelectedStartVariant::procedural_preset(preset_ids::BOUNDED_V1, 0);

        assert_eq!(variant.as_authored_scenario_id(), None);
    }

    #[test]
    fn procedural_start_variant_diagnostics_include_generation_request_contract() {
        let variant = SelectedStartVariant::procedural_preset(preset_ids::BOUNDED_V1, 0);

        let diagnostics = variant.diagnostics();
        let world_request = diagnostics
            .world_request
            .as_ref()
            .expect("procedural variants should expose a gameplay-owned world request");
        let request = diagnostics
            .generation_request
            .expect("procedural variants should expose generation request metadata");
        assert_eq!(
            world_request.start_policy.policy_id.as_ref(),
            "seeded_camp_v1"
        );
        assert_eq!(world_request.requested_seed, 0);
        assert_eq!(
            world_request.start_policy.label.as_ref(),
            "Seeded camp opening (v1)"
        );
        assert_eq!(
            world_request.world.selection_id.as_ref(),
            preset_ids::BOUNDED_V1
        );
        assert_eq!(request.world_selection_id(), preset_ids::BOUNDED_V1);
        assert_eq!(request.start_policy_id(), "seeded_camp_v1");
        assert_eq!(request.requested_seed(), 0);
        assert_eq!(request.retry_policy_max_attempts, 3);
        assert_eq!(
            diagnostics.rerun_command.as_deref(),
            Some("just run-start-variant bounded_v1 0")
        );
        assert_eq!(
            request
                .stages()
                .iter()
                .map(|stage| stage.stage.to_string())
                .collect::<Vec<_>>(),
            vec![
                "topology",
                "siting",
                "resources",
                "wildlife",
                "validation",
                "diagnostics",
            ]
        );
        assert_eq!(
            request.landscape_profile_ids().collect::<Vec<_>>(),
            vec![
                "rich_bounded_v1",
                "shoreline_shelf_bounded_v1",
                "highland_pass_bounded_v1",
            ]
        );
        assert_eq!(
            diagnostics.resolved_landscape_profile_id.as_deref(),
            Some("rich_bounded_v1")
        );
        let world_identity = diagnostics
            .world_identity
            .as_ref()
            .expect("procedural variants should expose player-facing world identity");
        assert_eq!(
            world_identity.start_policy_label,
            "Seeded camp opening (v1)"
        );
        assert!(
            world_identity
                .world_identity_source_label
                .contains("World grammar")
        );
        assert_eq!(world_identity.world_label, "Rich bounded landscape (v1)");
        assert!(
            world_identity
                .geography_summary
                .contains("Balanced bounded river")
        );
        assert_eq!(world_identity.watercourse_read, "bounded river reach");
        assert!(
            world_identity
                .fallback_summary
                .contains("requested seed resolved on the first attempt")
        );
        assert!(
            diagnostics
                .generation_summary
                .as_ref()
                .is_some_and(|summary| {
                    summary.contains("resolved_world=rich_bounded_v1")
                        && summary.contains("resolved_landscape_profile=rich_bounded_v1")
                        && summary.contains("resolved=[")
                })
        );
        let provenance = diagnostics
            .generation_provenance
            .expect("procedural variants should expose resolved generation provenance");
        assert_eq!(provenance.attempt_seed, 0);
        assert_eq!(
            provenance.resolved_landscape_profile_id(),
            "rich_bounded_v1"
        );
        assert_eq!(
            provenance
                .resolved_details
                .topology
                .as_ref()
                .expect("topology detail")
                .landscape_archetype_id
                .as_ref(),
            "rich_bounded_v1"
        );
    }

    #[test]
    fn procedural_world_identity_copy_distinguishes_shipped_profile_families() {
        let shoreline =
            SelectedStartVariant::procedural_preset(preset_ids::FORAGER_SHORE_V1, 7).diagnostics();
        let highland =
            SelectedStartVariant::procedural_preset(preset_ids::RIDGE_PUSH_V1, 22).diagnostics();

        assert_eq!(
            shoreline
                .world_identity
                .as_ref()
                .expect("shoreline identity")
                .world_label,
            "Shoreline shelf bounded landscape (v1)"
        );
        assert!(
            shoreline
                .world_identity
                .as_ref()
                .expect("shoreline identity")
                .geography_summary
                .contains("Water-led shoreline shelf")
        );
        assert_eq!(
            highland
                .world_identity
                .as_ref()
                .expect("highland identity")
                .world_label,
            "Highland pass bounded landscape (v1)"
        );
        assert!(
            highland
                .world_identity
                .as_ref()
                .expect("highland identity")
                .geography_summary
                .contains("Highland pass with longer-haul approach lanes")
        );
    }
}
