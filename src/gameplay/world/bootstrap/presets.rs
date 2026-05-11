use bevy::asset::{AssetPlugin, io::file::FileAssetReader};
use serde::Deserialize;
use strum::IntoEnumIterator;

use super::assets::ScenarioLoadError;
use super::landscape_archetypes::{
    ProceduralForestStandTuning, ProceduralLandscapeArchetypeRegistry, ProceduralLandscapeMetadata,
    ProceduralResourceBand, ProceduralTerrainTuning, ProceduralWildlifeTuning,
    validate_wildlife_tuning,
};
use super::layout::{GeneratedResourceBandKind, generate_macro_layout_from_topology_policy};
use super::provenance::{
    PROCEDURAL_WORLD_IDENTITY_POLICY_ID, ProceduralGenerationProvenance,
    ProceduralGenerationRequestContract, ProceduralGenerationStage,
    ProceduralLandscapeProfileRequestContract, ProceduralStartPolicyKind,
    ProceduralStartPolicyRequest, ProceduralWorldIdentityCandidate, ProceduralWorldIdentityRequest,
    ProceduralWorldIdentitySourceKind, ProceduralWorldRequest, ProceduralWorldSelectionKind,
    ProceduralWorldSelectionRequest, default_request_contract, default_stage_contracts,
    resolve_landscape_profile_roster_index, stable_seed_hash,
};
use super::start_policies::{ProceduralStartPolicy, ProceduralStartPolicyRegistry};
use super::topology_bundles::{
    ProceduralTopologyBundle, ProceduralTopologyBundleSynthesisInput, synthesize_topology_bundle,
};
use super::world_grammar::{
    ProceduralGrammarEcologyBand, ProceduralGrammarPacingKnob, ProceduralGrammarWildlifePacing,
    ProceduralWorldGrammar, ProceduralWorldGrammarRegistry,
};
use crate::gameplay::world::{MapDimensions, Season};
use crate::prelude::*;

pub const PROCEDURAL_START_PRESET_ASSET_DIR: &str = "data/world/procedural_start_presets";

#[derive(Resource, Clone)]
pub struct ProceduralStartPresetRegistry {
    presets: BTreeMap<Box<str>, ProceduralStartPreset>,
    ordered_ids: Box<[Box<str>]>,
}

impl ProceduralStartPresetRegistry {
    pub fn shared() -> &'static Self {
        Self::try_shared()
            .unwrap_or_else(|error| panic!("failed to load procedural start presets: {error}"))
    }

    pub fn try_shared() -> Result<&'static Self, &'static ScenarioLoadError> {
        static REGISTRY: OnceLock<Result<ProceduralStartPresetRegistry, ScenarioLoadError>> =
            OnceLock::new();
        REGISTRY.get_or_init(Self::load_from_assets).as_ref()
    }

    pub fn load_from_assets() -> Result<Self, ScenarioLoadError> {
        let landscape_archetype_registry =
            ProceduralLandscapeArchetypeRegistry::try_shared().map_err(|error| error.clone())?;
        let world_grammar_registry =
            ProceduralWorldGrammarRegistry::try_shared().map_err(|error| error.clone())?;
        let start_policy_registry =
            ProceduralStartPolicyRegistry::try_shared().map_err(|error| error.clone())?;

        let directory = preset_asset_directory();
        let mut entries = std::fs::read_dir(&directory)
            .map_err(|error| ScenarioLoadError::ReadDirectoryFailed {
                path: directory.display().to_string().into_boxed_str(),
                message: error.to_string().into_boxed_str(),
            })?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| ScenarioLoadError::ReadDirectoryFailed {
                path: directory.display().to_string().into_boxed_str(),
                message: error.to_string().into_boxed_str(),
            })?;
        entries.sort_by_key(std::fs::DirEntry::path);

        let mut presets = BTreeMap::new();
        let mut ordered_ids = Vec::new();
        let mut seen_ids = BTreeMap::<String, Box<str>>::new();

        for entry in entries {
            let path = entry.path();
            if path.extension().and_then(std::ffi::OsStr::to_str) != Some("ron") {
                continue;
            }

            let path_string = path.display().to_string().into_boxed_str();
            let content =
                std::fs::read_to_string(&path).map_err(|error| ScenarioLoadError::ReadFailed {
                    path: path_string.clone(),
                    message: error.to_string().into_boxed_str(),
                })?;
            let asset: ProceduralStartPresetAsset =
                ron::from_str(&content).map_err(|error| ScenarioLoadError::ParseFailed {
                    path: path_string.clone(),
                    message: error.to_string().into_boxed_str(),
                })?;
            if let Some(first_path) = seen_ids.get(&asset.id) {
                return Err(ScenarioLoadError::DuplicateId {
                    id: asset.id.into_boxed_str(),
                    first_path: first_path.clone(),
                    duplicate_path: path_string,
                });
            }

            let preset = asset.into_preset(
                path_string.as_ref(),
                landscape_archetype_registry,
                world_grammar_registry,
                start_policy_registry,
            )?;
            let preset_id = preset.id().to_string();
            seen_ids.insert(preset_id.clone(), path_string);
            ordered_ids.push(Box::<str>::from(preset_id.as_str()));
            presets.insert(Box::<str>::from(preset_id.as_str()), preset);
        }

        if presets.is_empty() {
            return Err(ScenarioLoadError::NoProceduralPresetAssetsFound {
                path: directory.display().to_string().into_boxed_str(),
            });
        }

        Ok(Self {
            presets,
            ordered_ids: ordered_ids.into_boxed_slice(),
        })
    }

    pub fn contains(&self, preset_id: &str) -> bool {
        self.presets.contains_key(preset_id)
    }

    pub fn preset(&self, preset_id: &str) -> Option<&ProceduralStartPreset> {
        self.presets.get(preset_id)
    }

    pub fn ordered_ids(&self) -> impl Iterator<Item = &str> + '_ {
        self.ordered_ids.iter().map(|id| id.as_ref())
    }
}

impl Default for ProceduralStartPresetRegistry {
    fn default() -> Self {
        Self::shared().clone()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum ProceduralDefaultSeedPolicy {
    StablePresetHash,
    Fixed(u64),
}

impl ProceduralDefaultSeedPolicy {
    pub fn seed(&self, preset_id: &str) -> u64 {
        match self {
            Self::StablePresetHash => stable_seed_hash(preset_id),
            Self::Fixed(seed) => *seed,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProceduralRetryPolicy {
    max_attempts: u16,
}

impl ProceduralRetryPolicy {
    pub const fn new(max_attempts: u16) -> Self {
        Self { max_attempts }
    }

    pub const fn max_attempts(self) -> u16 {
        self.max_attempts
    }

    pub fn attempt_seed(self, base_seed: u64, attempt_index: u16) -> Option<u64> {
        base_seed.checked_add(u64::from(attempt_index))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProceduralStartPresetLandscapeProfile {
    pub id: Box<str>,
    pub label: Box<str>,
    pub geography_summary: Box<str>,
    pub dimensions: MapDimensions,
    pub topology_bundle: ProceduralTopologyBundle,
    pub terrain: ProceduralTerrainTuning,
    pub ecology_pacing_bundle: ProceduralEcologyPacingBundle,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProceduralEcologyPacingBundle {
    pub bundle_id: Box<str>,
    pub source_id: Box<str>,
    pub source_label: Box<str>,
    pub ecology_band_ids: Box<[Box<str>]>,
    pub ecology_band_labels: Box<[Box<str>]>,
    pub pacing_knob_ids: Box<[Box<str>]>,
    pub pacing_knob_labels: Box<[Box<str>]>,
    pub metadata: ProceduralLandscapeMetadata,
    pub forest_stand: ProceduralForestStandTuning,
    pub resource_bands: Box<[ProceduralResourceBand]>,
    pub wildlife: ProceduralWildlifeTuning,
    pub guardrails: ProceduralOpeningViabilityGuardrails,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProceduralOpeningViabilityGuardrails {
    pub nearby_food_nodes: u16,
    pub nearby_food_amount: u32,
    pub nearby_wood_amount: u32,
    pub material_expedition_nodes: u16,
    pub wildlife_min_distance_from_clearing: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProceduralStartPreset {
    id: Box<str>,
    label: Box<str>,
    description: Box<str>,
    world_identity_source_id: Box<str>,
    world_identity_source_label: Box<str>,
    landscape_profiles: Box<[ProceduralStartPresetLandscapeProfile]>,
    start_policy: ProceduralStartPolicy,
    pub map_name: Box<str>,
    pub starting_season: Season,
    pub default_seed_policy: ProceduralDefaultSeedPolicy,
    retry_policy: ProceduralRetryPolicy,
}

impl ProceduralStartPreset {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub fn landscape_profile_ids(&self) -> impl Iterator<Item = &str> + '_ {
        self.landscape_profiles
            .iter()
            .map(|profile| profile.id.as_ref())
    }

    pub fn resolved_landscape_profile(
        &self,
        requested_seed: u64,
        _attempt_index: u16,
    ) -> &ProceduralStartPresetLandscapeProfile {
        let profile_index = resolve_landscape_profile_roster_index(
            self.id(),
            requested_seed,
            self.landscape_profiles.len(),
        )
        .expect("preset landscape profile roster should contain at least one entry");

        &self.landscape_profiles[profile_index]
    }

    pub fn resolved_ecology_pacing_bundle(
        &self,
        requested_seed: u64,
        attempt_index: u16,
    ) -> &ProceduralEcologyPacingBundle {
        &self
            .resolved_landscape_profile(requested_seed, attempt_index)
            .ecology_pacing_bundle
    }

    #[cfg(test)]
    pub fn landscape_profiles_mut(&mut self) -> &mut [ProceduralStartPresetLandscapeProfile] {
        &mut self.landscape_profiles
    }

    pub fn starter_template_id(&self) -> &str {
        self.start_policy.starter_template_id().unwrap_or_else(|| {
            panic!(
                "start policy `{}` does not declare a starter template",
                self.start_policy.id()
            )
        })
    }

    pub fn start_policy(&self) -> &ProceduralStartPolicy {
        &self.start_policy
    }

    pub fn start_policy_request(&self) -> ProceduralStartPolicyRequest {
        ProceduralStartPolicyRequest {
            kind: ProceduralStartPolicyKind::AuthoredAsset,
            policy_id: self.start_policy.id().into(),
            label: self.start_policy.label().into(),
            description: self.start_policy.description().into(),
        }
    }

    pub fn world_selection_request(&self) -> ProceduralWorldSelectionRequest {
        ProceduralWorldSelectionRequest {
            kind: ProceduralWorldSelectionKind::Preset,
            selection_id: self.id.clone(),
            label: self.label.clone(),
            description: self.description.clone(),
        }
    }

    pub fn world_identity_request(&self) -> ProceduralWorldIdentityRequest {
        ProceduralWorldIdentityRequest {
            policy_id: PROCEDURAL_WORLD_IDENTITY_POLICY_ID.into(),
            source_kind: ProceduralWorldIdentitySourceKind::GrammarAsset,
            source_id: self.world_identity_source_id.clone(),
            source_label: self.world_identity_source_label.clone(),
            candidate_worlds: self
                .landscape_profiles
                .iter()
                .map(|profile| ProceduralWorldIdentityCandidate {
                    world_id: profile.id.clone(),
                    label: profile.label.clone(),
                    geography_summary: profile.geography_summary.clone(),
                })
                .collect::<Vec<_>>()
                .into_boxed_slice(),
            resolved_world_id: None,
        }
    }

    pub fn default_seed(&self) -> u64 {
        self.default_seed_policy.seed(self.id())
    }

    pub fn retry_policy(&self) -> ProceduralRetryPolicy {
        self.retry_policy
    }

    pub fn generation_request_contract(
        &self,
        requested_seed: u64,
    ) -> ProceduralGenerationRequestContract {
        self.generation_request_contract_from_world_request(self.world_request(requested_seed))
    }

    pub fn generation_request_contract_from_world_request(
        &self,
        world_request: ProceduralWorldRequest,
    ) -> ProceduralGenerationRequestContract {
        default_request_contract(
            world_request.clone(),
            self.retry_policy.max_attempts(),
            self.landscape_profiles
                .iter()
                .map(|profile| ProceduralLandscapeProfileRequestContract {
                    landscape_profile_id: profile.id.clone(),
                    stages: default_stage_contracts(|stage| {
                        self.stage_policy_id(
                            profile,
                            stage,
                            world_request.start_policy.policy_id.as_ref(),
                        )
                    }),
                })
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        )
    }

    pub fn world_request(&self, requested_seed: u64) -> ProceduralWorldRequest {
        self.world_request_with_start_policy(requested_seed, &self.start_policy)
    }

    pub fn world_request_with_start_policy(
        &self,
        requested_seed: u64,
        start_policy: &ProceduralStartPolicy,
    ) -> ProceduralWorldRequest {
        ProceduralWorldRequest {
            requested_seed,
            world: self.world_selection_request(),
            start_policy: ProceduralStartPolicyRequest {
                kind: ProceduralStartPolicyKind::AuthoredAsset,
                policy_id: start_policy.id().into(),
                label: start_policy.label().into(),
                description: start_policy.description().into(),
            },
            identity: self.world_identity_request(),
        }
    }

    pub fn generation_provenance(
        &self,
        requested_seed: u64,
        attempt_index: u16,
    ) -> Option<ProceduralGenerationProvenance> {
        self.generation_request_contract(requested_seed)
            .for_attempt(attempt_index)
    }

    pub fn generation_provenance_from_world_request(
        &self,
        world_request: ProceduralWorldRequest,
        attempt_index: u16,
    ) -> Option<ProceduralGenerationProvenance> {
        self.generation_request_contract_from_world_request(world_request)
            .for_attempt(attempt_index)
    }

    pub fn generate_macro_layout(
        &self,
        requested_seed: u64,
        attempt_index: u16,
        stage_seed: u64,
    ) -> crate::gameplay::world::bootstrap::layout::GeneratedMacroLayout {
        let profile = self.resolved_landscape_profile(requested_seed, attempt_index);
        generate_macro_layout_from_topology_policy(
            profile.dimensions,
            profile.terrain.boundary_thickness,
            profile.topology_bundle.layout_policy(),
            stage_seed,
        )
    }

    fn stage_policy_id(
        &self,
        profile: &ProceduralStartPresetLandscapeProfile,
        stage: ProceduralGenerationStage,
        start_policy_id: &str,
    ) -> String {
        match stage {
            ProceduralGenerationStage::Topology => format!(
                "{}::topology::{}::{}::{}",
                self.id(),
                profile.id,
                profile.topology_bundle.synthesis_policy_id,
                profile.topology_bundle.policy_signature(),
            ),
            ProceduralGenerationStage::Siting => format!(
                "{}::siting::{}::{}::{}",
                self.id(),
                profile.id,
                start_policy_id,
                profile.topology_bundle.starter_clearing.family_id,
            ),
            ProceduralGenerationStage::Resources => format!(
                "{}::resources::{}::{}",
                self.id(),
                profile.id,
                self.resource_policy_signature(&profile.ecology_pacing_bundle),
            ),
            ProceduralGenerationStage::Wildlife => format!(
                "{}::wildlife::{}::{}",
                self.id(),
                profile.id,
                self.wildlife_policy_signature(&profile.ecology_pacing_bundle),
            ),
            ProceduralGenerationStage::Validation => format!(
                "{}::validation::{}::manifest_retry_v1",
                self.id(),
                profile.id,
            ),
            ProceduralGenerationStage::Diagnostics => format!(
                "{}::diagnostics::{}::{}::{}::{}",
                self.id(),
                profile.id,
                profile.ecology_pacing_bundle.bundle_id,
                profile.ecology_pacing_bundle.metadata.biome,
                profile.ecology_pacing_bundle.metadata.climate,
            ),
        }
    }

    fn resource_policy_signature(&self, bundle: &ProceduralEcologyPacingBundle) -> String {
        bundle
            .resource_bands
            .iter()
            .map(|band| {
                format!(
                    "{}:{}:{}",
                    band.family_id.as_ref(),
                    band.node_id(),
                    band.amount_per_node
                )
            })
            .collect::<Vec<_>>()
            .join("+")
    }

    fn wildlife_policy_signature(&self, bundle: &ProceduralEcologyPacingBundle) -> String {
        bundle
            .wildlife
            .habitat_families()
            .map(|family| {
                format!(
                    "{}:{}:{}:{}:{}",
                    family.family_id,
                    family.lane_rule as u8,
                    family.min_distance_from_clearing,
                    family.min_spawn_separation,
                    family
                        .species_mixes
                        .iter()
                        .map(|mix| mix.mix_id.as_ref())
                        .collect::<Vec<_>>()
                        .join("+")
                )
            })
            .collect::<Vec<_>>()
            .join("|")
    }
}

#[derive(Debug, Deserialize)]
struct ProceduralStartPresetAsset {
    id: String,
    label: String,
    description: String,
    world_grammar: WorldGrammarSelectionAsset,
    start_policy_id: String,
    map_name: String,
    starting_season: Season,
    default_seed_policy: ProceduralDefaultSeedPolicy,
    retry_policy: RetryPolicyAsset,
}

#[derive(Debug, Clone, Deserialize)]
struct WorldGrammarSelectionAsset {
    grammar_id: String,
    selector_id: String,
}

#[derive(Debug, Clone, Copy, Deserialize)]
struct RetryPolicyAsset {
    max_attempts: u16,
}

impl ProceduralStartPresetAsset {
    fn into_preset(
        self,
        path: &str,
        landscape_archetype_registry: &ProceduralLandscapeArchetypeRegistry,
        world_grammar_registry: &ProceduralWorldGrammarRegistry,
        start_policy_registry: &ProceduralStartPolicyRegistry,
    ) -> Result<ProceduralStartPreset, ScenarioLoadError> {
        validate_non_empty(&self.id, path, path, "preset id")?;
        validate_non_empty(&self.label, &self.id, path, "preset label")?;
        validate_non_empty(&self.description, &self.id, path, "preset description")?;
        validate_non_empty(
            &self.start_policy_id,
            &self.id,
            path,
            "procedural start policy id",
        )?;
        validate_non_empty(
            &self.world_grammar.grammar_id,
            &self.id,
            path,
            "world grammar id",
        )?;
        validate_non_empty(
            &self.world_grammar.selector_id,
            &self.id,
            path,
            "world grammar selector id",
        )?;
        validate_non_empty(&self.map_name, &self.id, path, "preset map name")?;
        if !start_policy_registry.contains(&self.start_policy_id) {
            return Err(invalid_preset_definition(
                &self.id,
                path,
                format!("unknown procedural start policy `{}`", self.start_policy_id),
            ));
        }
        let start_policy = start_policy_registry
            .policy(&self.start_policy_id)
            .expect("validated procedural start policy should exist")
            .clone();
        let grammar = world_grammar_registry
            .grammar(&self.world_grammar.grammar_id)
            .ok_or_else(|| {
                invalid_preset_definition(
                    &self.id,
                    path,
                    format!("unknown world grammar `{}`", self.world_grammar.grammar_id),
                )
            })?;
        let selector = grammar
            .selector(&self.world_grammar.selector_id)
            .ok_or_else(|| {
                invalid_preset_definition(
                    &self.id,
                    path,
                    format!(
                        "unknown world grammar selector `{}` for grammar `{}`",
                        self.world_grammar.selector_id, self.world_grammar.grammar_id
                    ),
                )
            })?;
        if self.retry_policy.max_attempts == 0 {
            return Err(invalid_preset_definition(
                &self.id,
                path,
                "retry policy max attempts must be greater than zero",
            ));
        }

        let landscape_profiles = grammar
            .selected_worlds(selector)
            .into_iter()
            .map(|world| {
                let archetype = landscape_archetype_registry
                    .archetype(world.landscape_archetype_id.as_ref())
                    .ok_or_else(|| {
                        invalid_preset_definition(
                            &self.id,
                            path,
                            format!(
                                "world grammar `{}` selector `{}` references unknown landscape archetype `{}`",
                                grammar.id(),
                                selector.id,
                                world.landscape_archetype_id
                            ),
                        )
                    })?;

                compose_landscape_profile(ComposeLandscapeProfileInput {
                    preset_id: &self.id,
                    path,
                    grammar_id: grammar.id(),
                    selector,
                    world,
                    archetype,
                    grammar,
                    validation_seed: self.default_seed_policy.seed(&self.id),
                })
            })
            .collect::<Result<Vec<_>, _>>()?;

        Ok(ProceduralStartPreset {
            id: self.id.into_boxed_str(),
            label: self.label.into_boxed_str(),
            description: self.description.into_boxed_str(),
            world_identity_source_id: grammar.identity_source_id(selector),
            world_identity_source_label: grammar.identity_source_label(selector),
            landscape_profiles: landscape_profiles.into_boxed_slice(),
            start_policy,
            map_name: self.map_name.into_boxed_str(),
            starting_season: self.starting_season,
            default_seed_policy: self.default_seed_policy,
            retry_policy: ProceduralRetryPolicy::new(self.retry_policy.max_attempts),
        })
    }
}

struct ComposeLandscapeProfileInput<'a> {
    preset_id: &'a str,
    path: &'a str,
    grammar_id: &'a str,
    selector: &'a super::world_grammar::ProceduralGrammarSelector,
    world: &'a super::world_grammar::ProceduralGrammarWorld,
    archetype: &'a super::landscape_archetypes::ProceduralLandscapeArchetype,
    grammar: &'a ProceduralWorldGrammar,
    validation_seed: u64,
}

fn compose_landscape_profile(
    input: ComposeLandscapeProfileInput<'_>,
) -> Result<ProceduralStartPresetLandscapeProfile, ScenarioLoadError> {
    let terrain = input.archetype.terrain.clone();
    let topology_bundle = synthesize_topology_bundle(ProceduralTopologyBundleSynthesisInput {
        preset_id: input.preset_id,
        path: input.path,
        grammar_id: input.grammar_id,
        selector_id: input.selector.id.as_ref(),
        world: input.world,
        archetype: input.archetype,
    })?;
    let ecology_pacing_bundle =
        synthesize_ecology_pacing_bundle(SynthesizeEcologyPacingBundleInput {
            preset_id: input.preset_id,
            path: input.path,
            grammar: input.grammar,
            selector: input.selector,
            world: input.world,
            archetype: input.archetype,
        })?;
    let macro_layout = generate_macro_layout_from_topology_policy(
        input.archetype.dimensions,
        terrain.boundary_thickness,
        topology_bundle.layout_policy(),
        input.validation_seed,
    );
    validate_wildlife_tuning(
        &ecology_pacing_bundle.wildlife,
        &macro_layout,
        input.preset_id,
        input.path,
    )?;

    Ok(ProceduralStartPresetLandscapeProfile {
        id: input.archetype.id().into(),
        label: input.archetype.label().into(),
        geography_summary: input.world.geography_summary.clone(),
        dimensions: input.archetype.dimensions,
        topology_bundle,
        terrain,
        ecology_pacing_bundle,
    })
}

const MIN_OPENING_NEARBY_FOOD_NODES: u16 = 4;
const MIN_OPENING_NEARBY_FOOD_AMOUNT: u32 = 20;
const MIN_OPENING_NEARBY_WOOD_AMOUNT: u32 = 60;
const MIN_OPENING_MATERIAL_EXPEDITION_NODES: u16 = 2;
const MIN_OPENING_WILDLIFE_CLEARING_DISTANCE: u32 = 10;

#[derive(Clone, Copy)]
struct SynthesizeEcologyPacingBundleInput<'a> {
    preset_id: &'a str,
    path: &'a str,
    grammar: &'a ProceduralWorldGrammar,
    selector: &'a super::world_grammar::ProceduralGrammarSelector,
    world: &'a super::world_grammar::ProceduralGrammarWorld,
    archetype: &'a super::landscape_archetypes::ProceduralLandscapeArchetype,
}

fn synthesize_ecology_pacing_bundle(
    input: SynthesizeEcologyPacingBundleInput<'_>,
) -> Result<ProceduralEcologyPacingBundle, ScenarioLoadError> {
    let ecology_bands = selected_ecology_bands(input)?;
    let pacing_knobs = selected_pacing_knobs(input)?;
    if pacing_knobs.is_empty() {
        return Err(invalid_preset_definition(
            input.preset_id,
            input.path,
            format!(
                "world `{}` and selector `{}` must resolve at least one pacing knob",
                input.world.id, input.selector.id
            ),
        ));
    }

    let resource_overrides = pacing_knobs
        .iter()
        .flat_map(|knob| knob.resource_band_amounts.iter())
        .map(|amount| (amount.kind, amount.amount_per_node))
        .collect::<Vec<_>>();
    let resource_bands = compose_resource_bands(
        input.preset_id,
        input.path,
        input.archetype.resource_bands.as_ref(),
        resource_overrides,
    )?;
    let wildlife = compose_wildlife(
        input.archetype.wildlife.clone(),
        pacing_knobs.iter().filter_map(|knob| knob.wildlife),
    );
    let metadata = compose_metadata(
        input.preset_id,
        input.path,
        &input.archetype.metadata,
        input.world,
        ecology_bands.as_slice(),
        pacing_knobs.as_slice(),
    )?;
    let guardrails = resolve_opening_viability_guardrails(
        input.preset_id,
        input.path,
        &resource_bands,
        &wildlife,
    )?;

    let ecology_band_ids = ecology_bands
        .iter()
        .map(|band| band.id.clone())
        .collect::<Vec<_>>()
        .into_boxed_slice();
    let ecology_band_labels = ecology_bands
        .iter()
        .map(|band| band.label.clone())
        .collect::<Vec<_>>()
        .into_boxed_slice();
    let pacing_knob_ids = pacing_knobs
        .iter()
        .map(|knob| knob.id.clone())
        .collect::<Vec<_>>()
        .into_boxed_slice();
    let pacing_knob_labels = pacing_knobs
        .iter()
        .map(|knob| knob.label.clone())
        .collect::<Vec<_>>()
        .into_boxed_slice();
    let ecology_id_signature = ecology_band_ids
        .iter()
        .map(|id| id.as_ref())
        .collect::<Vec<_>>()
        .join("+");
    let pacing_id_signature = pacing_knob_ids
        .iter()
        .map(|id| id.as_ref())
        .collect::<Vec<_>>()
        .join("+");

    Ok(ProceduralEcologyPacingBundle {
        bundle_id: format!(
            "ecology_pacing::{}::{}::{}",
            input.world.id, ecology_id_signature, pacing_id_signature
        )
        .into_boxed_str(),
        source_id: format!(
            "world_grammar::{}::{}::{}::ecology_pacing",
            input.grammar.id(),
            input.selector.id,
            input.world.id
        )
        .into_boxed_str(),
        source_label: format!(
            "Ecology pacing: {} / {} / {}",
            input.grammar.label(),
            input.selector.label,
            input.world.label
        )
        .into_boxed_str(),
        ecology_band_ids,
        ecology_band_labels,
        pacing_knob_ids,
        pacing_knob_labels,
        metadata,
        forest_stand: input.archetype.terrain.forest_stand.clone(),
        resource_bands: resource_bands.into_boxed_slice(),
        wildlife,
        guardrails,
    })
}

fn selected_ecology_bands<'a>(
    input: SynthesizeEcologyPacingBundleInput<'a>,
) -> Result<Vec<&'a ProceduralGrammarEcologyBand>, ScenarioLoadError> {
    let mut selected = Vec::new();
    for ecology_band_id in input
        .world
        .ecology_band_ids
        .iter()
        .chain(input.selector.ecology_band_ids.iter())
    {
        if selected.iter().any(|band: &&ProceduralGrammarEcologyBand| {
            band.id.as_ref() == ecology_band_id.as_ref()
        }) {
            continue;
        }
        let band = input.grammar.ecology_band(ecology_band_id).ok_or_else(|| {
            invalid_preset_definition(
                input.preset_id,
                input.path,
                format!(
                    "world grammar `{}` missing ecology band `{}`",
                    input.grammar.id(),
                    ecology_band_id
                ),
            )
        })?;
        selected.push(band);
    }

    Ok(selected)
}

fn selected_pacing_knobs<'a>(
    input: SynthesizeEcologyPacingBundleInput<'a>,
) -> Result<Vec<&'a ProceduralGrammarPacingKnob>, ScenarioLoadError> {
    let mut selected = Vec::new();
    for pacing_knob_id in input
        .world
        .pacing_knob_ids
        .iter()
        .chain(input.selector.pacing_knob_ids.iter())
    {
        if selected
            .iter()
            .any(|knob: &&ProceduralGrammarPacingKnob| knob.id.as_ref() == pacing_knob_id.as_ref())
        {
            continue;
        }
        let knob = input.grammar.pacing_knob(pacing_knob_id).ok_or_else(|| {
            invalid_preset_definition(
                input.preset_id,
                input.path,
                format!(
                    "world grammar `{}` missing pacing knob `{}`",
                    input.grammar.id(),
                    pacing_knob_id
                ),
            )
        })?;
        selected.push(knob);
    }

    Ok(selected)
}

fn compose_resource_bands(
    preset_id: &str,
    path: &str,
    base_bands: &[ProceduralResourceBand],
    overrides: Vec<(GeneratedResourceBandKind, u32)>,
) -> Result<Vec<ProceduralResourceBand>, ScenarioLoadError> {
    let mut by_kind = base_bands
        .iter()
        .cloned()
        .map(|band| (band.kind, band))
        .collect::<BTreeMap<_, _>>();

    for (kind, amount_per_node) in overrides {
        if amount_per_node == 0 {
            return Err(invalid_preset_definition(
                preset_id,
                path,
                format!(
                    "resource pacing override `{:?}` amount per node must be greater than zero",
                    kind
                ),
            ));
        }
        let Some(base_band) = by_kind.get_mut(&kind) else {
            return Err(invalid_preset_definition(
                preset_id,
                path,
                format!(
                    "resource pacing override `{:?}` does not exist on landscape archetype",
                    kind
                ),
            ));
        };
        *base_band = base_band.with_amount_per_node(amount_per_node);
    }

    GeneratedResourceBandKind::iter()
        .map(|kind| {
            by_kind.remove(&kind).ok_or_else(|| {
                invalid_preset_definition(
                    preset_id,
                    path,
                    format!("landscape archetype is missing required resource policy `{kind:?}`"),
                )
            })
        })
        .collect()
}

fn compose_wildlife(
    mut wildlife: ProceduralWildlifeTuning,
    overrides: impl IntoIterator<Item = ProceduralGrammarWildlifePacing>,
) -> ProceduralWildlifeTuning {
    for override_asset in overrides {
        if let Some(density_per_100_cells) = override_asset.density_per_100_cells {
            for family in wildlife.habitat_families.iter_mut() {
                for mix in family.species_mixes.iter_mut() {
                    for group in mix.groups.iter_mut() {
                        group.density_per_100_cells = density_per_100_cells;
                    }
                }
            }
        }
        if let Some(min_distance_from_clearing) = override_asset.min_distance_from_clearing {
            for family in wildlife.habitat_families.iter_mut() {
                family.min_distance_from_clearing = min_distance_from_clearing;
            }
        }
        if let Some(speed) = override_asset.speed {
            for family in wildlife.habitat_families.iter_mut() {
                for mix in family.species_mixes.iter_mut() {
                    for group in mix.groups.iter_mut() {
                        group.speed = speed;
                    }
                }
            }
        }
        if let Some(roam_start_index) = override_asset.roam_start_index {
            for family in wildlife.habitat_families.iter_mut() {
                for mix in family.species_mixes.iter_mut() {
                    for group in mix.groups.iter_mut() {
                        group.roam_start_index = roam_start_index;
                    }
                }
            }
        }
    }

    wildlife
}

fn compose_metadata(
    preset_id: &str,
    path: &str,
    archetype_metadata: &ProceduralLandscapeMetadata,
    world: &super::world_grammar::ProceduralGrammarWorld,
    ecology_bands: &[&ProceduralGrammarEcologyBand],
    pacing_knobs: &[&ProceduralGrammarPacingKnob],
) -> Result<ProceduralLandscapeMetadata, ScenarioLoadError> {
    let primary_ecology = ecology_bands.first().ok_or_else(|| {
        invalid_preset_definition(
            preset_id,
            path,
            format!(
                "world `{}` must resolve at least one ecology band",
                world.id
            ),
        )
    })?;
    let mut tags = archetype_metadata.tags.to_vec();
    for tag in world.tags.iter() {
        push_unique_tag(&mut tags, tag.as_ref());
    }
    for ecology_band in ecology_bands {
        for tag in ecology_band.tags.iter() {
            push_unique_tag(&mut tags, tag.as_ref());
        }
    }
    for pacing_knob in pacing_knobs {
        for tag in pacing_knob.tags.iter() {
            push_unique_tag(&mut tags, tag.as_ref());
        }
    }

    Ok(ProceduralLandscapeMetadata {
        biome: primary_ecology.biome.clone(),
        climate: primary_ecology.climate.clone(),
        tags: tags.into_boxed_slice(),
    })
}

fn push_unique_tag(tags: &mut Vec<Box<str>>, tag: &str) {
    if !tags.iter().any(|existing| existing.as_ref() == tag) {
        tags.push(Box::<str>::from(tag));
    }
}

fn resolve_opening_viability_guardrails(
    preset_id: &str,
    path: &str,
    resource_bands: &[ProceduralResourceBand],
    wildlife: &ProceduralWildlifeTuning,
) -> Result<ProceduralOpeningViabilityGuardrails, ScenarioLoadError> {
    let nearby_food_nodes =
        resource_band_node_count(resource_bands, GeneratedResourceBandKind::NearbyBerries)
            + resource_band_node_count(resource_bands, GeneratedResourceBandKind::NearbyFishing);
    let nearby_food_amount =
        resource_band_accessible_amount(resource_bands, GeneratedResourceBandKind::NearbyBerries)
            + resource_band_accessible_amount(
                resource_bands,
                GeneratedResourceBandKind::NearbyFishing,
            );
    let nearby_wood_amount =
        resource_band_accessible_amount(resource_bands, GeneratedResourceBandKind::NearbySticks)
            + resource_band_accessible_amount(
                resource_bands,
                GeneratedResourceBandKind::NearbyFallenTimber,
            );
    let material_expedition_nodes =
        resource_band_node_count(resource_bands, GeneratedResourceBandKind::FarStoneRidge);
    let wildlife_min_distance_from_clearing = wildlife
        .habitat_families()
        .map(|family| family.min_distance_from_clearing)
        .min()
        .unwrap_or_default();

    let guardrails = ProceduralOpeningViabilityGuardrails {
        nearby_food_nodes,
        nearby_food_amount,
        nearby_wood_amount,
        material_expedition_nodes,
        wildlife_min_distance_from_clearing,
    };
    validate_opening_viability_guardrails(preset_id, path, guardrails)?;

    Ok(guardrails)
}

fn resource_band_node_count(
    resource_bands: &[ProceduralResourceBand],
    kind: GeneratedResourceBandKind,
) -> u16 {
    resource_bands
        .iter()
        .find(|band| band.kind == kind)
        .map(planned_node_count_for_band)
        .unwrap_or_default()
}

fn resource_band_accessible_amount(
    resource_bands: &[ProceduralResourceBand],
    kind: GeneratedResourceBandKind,
) -> u32 {
    resource_bands
        .iter()
        .find(|band| band.kind == kind)
        .map(|band| u32::from(planned_node_count_for_band(band)) * band.amount_per_node)
        .unwrap_or_default()
}

fn planned_node_count_for_band(band: &ProceduralResourceBand) -> u16 {
    if let Some(food_cluster) = band.food_cluster_policy() {
        u16::from(food_cluster.cluster_count)
    } else if let Some(material_expedition) = band.material_expedition_policy() {
        u16::from(material_expedition.primary_destination_count)
            + u16::from(material_expedition.follow_up_destination_count)
    } else {
        1
    }
}

fn validate_opening_viability_guardrails(
    preset_id: &str,
    path: &str,
    guardrails: ProceduralOpeningViabilityGuardrails,
) -> Result<(), ScenarioLoadError> {
    if guardrails.nearby_food_nodes < MIN_OPENING_NEARBY_FOOD_NODES {
        return Err(opening_viability_error(
            preset_id,
            path,
            format!(
                "nearby food nodes {} below minimum {}",
                guardrails.nearby_food_nodes, MIN_OPENING_NEARBY_FOOD_NODES
            ),
        ));
    }
    if guardrails.nearby_food_amount < MIN_OPENING_NEARBY_FOOD_AMOUNT {
        return Err(opening_viability_error(
            preset_id,
            path,
            format!(
                "nearby food amount {} below minimum {}",
                guardrails.nearby_food_amount, MIN_OPENING_NEARBY_FOOD_AMOUNT
            ),
        ));
    }
    if guardrails.nearby_wood_amount < MIN_OPENING_NEARBY_WOOD_AMOUNT {
        return Err(opening_viability_error(
            preset_id,
            path,
            format!(
                "nearby wood amount {} below minimum {}",
                guardrails.nearby_wood_amount, MIN_OPENING_NEARBY_WOOD_AMOUNT
            ),
        ));
    }
    if guardrails.material_expedition_nodes < MIN_OPENING_MATERIAL_EXPEDITION_NODES {
        return Err(opening_viability_error(
            preset_id,
            path,
            format!(
                "material expedition nodes {} below minimum {}",
                guardrails.material_expedition_nodes, MIN_OPENING_MATERIAL_EXPEDITION_NODES
            ),
        ));
    }
    if guardrails.wildlife_min_distance_from_clearing < MIN_OPENING_WILDLIFE_CLEARING_DISTANCE {
        return Err(opening_viability_error(
            preset_id,
            path,
            format!(
                "wildlife clearing distance {} below minimum {}",
                guardrails.wildlife_min_distance_from_clearing,
                MIN_OPENING_WILDLIFE_CLEARING_DISTANCE
            ),
        ));
    }

    Ok(())
}

fn opening_viability_error(
    preset_id: &str,
    path: &str,
    reason: impl Into<Box<str>>,
) -> ScenarioLoadError {
    invalid_preset_definition(
        preset_id,
        path,
        format!(
            "ecology-pacing bundle violates opening viability: {}",
            reason.into()
        ),
    )
}

fn validate_non_empty(
    value: &str,
    preset_id: &str,
    path: &str,
    label: &str,
) -> Result<(), ScenarioLoadError> {
    if value.trim().is_empty() {
        return Err(invalid_preset_definition(
            preset_id,
            path,
            format!("{label} must not be empty"),
        ));
    }

    Ok(())
}

fn invalid_preset_definition(
    preset_id: &str,
    path: &str,
    reason: impl Into<Box<str>>,
) -> ScenarioLoadError {
    ScenarioLoadError::InvalidDefinition {
        scenario_id: preset_id.into(),
        path: path.into(),
        reason: reason.into(),
    }
}

fn preset_asset_directory() -> std::path::PathBuf {
    FileAssetReader::get_base_path()
        .join(Path::new(&AssetPlugin::default().file_path))
        .join(PROCEDURAL_START_PRESET_ASSET_DIR)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::world::bootstrap::preset_ids;

    #[test]
    fn preset_registry_loads_rich_bounded_family_from_assets() {
        let registry =
            ProceduralStartPresetRegistry::load_from_assets().expect("preset assets should load");

        assert_eq!(
            registry.ordered_ids().collect::<Vec<_>>(),
            vec![
                preset_ids::BOUNDED_V1,
                preset_ids::FORAGER_SHORE_V1,
                preset_ids::RIDGE_PUSH_V1,
            ]
        );
        let preset = registry
            .preset(preset_ids::BOUNDED_V1)
            .expect("bounded v1 preset should exist");
        let landscape_profile = preset.resolved_landscape_profile(preset.default_seed(), 0);
        let macro_layout =
            preset.generate_macro_layout(preset.default_seed(), 0, preset.default_seed());
        assert_eq!(preset.label(), "Bounded start (v1)");
        assert_eq!(
            preset.landscape_profile_ids().collect::<Vec<_>>(),
            vec![
                "rich_bounded_v1",
                "shoreline_shelf_bounded_v1",
                "highland_pass_bounded_v1",
            ]
        );
        assert_eq!(preset.starter_template_id(), "seeded_camp_v1");
        assert_eq!(landscape_profile.id.as_ref(), "rich_bounded_v1");
        assert_eq!(
            landscape_profile
                .ecology_pacing_bundle
                .metadata
                .biome
                .as_ref(),
            "temperate_lowland"
        );
        assert_eq!(
            landscape_profile
                .ecology_pacing_bundle
                .metadata
                .climate
                .as_ref(),
            "single_climate_autumn"
        );
        assert_eq!(
            landscape_profile
                .topology_bundle
                .watercourse_family_id
                .as_ref(),
            "bounded_watercourses_v1"
        );
        assert_eq!(
            landscape_profile
                .topology_bundle
                .starter_clearing
                .family_id
                .as_ref(),
            "center_left_seeded_camp_v1"
        );
        assert_eq!(
            landscape_profile
                .topology_bundle
                .traversal_corridor_family_id
                .as_ref(),
            "split_forest_edges_v1"
        );
        assert_eq!(macro_layout.map_dimensions, MapDimensions::new(42, 30, 1));
        assert_eq!(
            preset.default_seed_policy,
            ProceduralDefaultSeedPolicy::Fixed(0)
        );
        assert_eq!(preset.default_seed(), 0);
        assert_eq!(preset.retry_policy().max_attempts(), 3);
        assert_eq!(
            landscape_profile.ecology_pacing_bundle.resource_bands.len(),
            15
        );
        assert_eq!(
            landscape_profile
                .ecology_pacing_bundle
                .resource_bands
                .iter()
                .map(|band| band.kind)
                .collect::<Vec<_>>(),
            GeneratedResourceBandKind::iter().collect::<Vec<_>>()
        );
        assert_eq!(
            landscape_profile.ecology_pacing_bundle.resource_bands[0]
                .family_id
                .as_ref(),
            "starter_salvage_sticks_v1"
        );
        assert_eq!(
            landscape_profile
                .ecology_pacing_bundle
                .resource_bands
                .iter()
                .find(|band| band.kind == GeneratedResourceBandKind::FarStoneRidge)
                .expect("stone ridge policy should preserve expedition tuning")
                .material_expedition_policy()
                .expect("stone ridge policy should preserve expedition tuning")
                .follow_up_destination_count(),
            1
        );
        assert_eq!(
            landscape_profile
                .ecology_pacing_bundle
                .wildlife
                .habitat_families
                .len(),
            2
        );
        assert_eq!(
            landscape_profile
                .ecology_pacing_bundle
                .wildlife
                .habitat_families()
                .map(|family| family.family_id.as_ref())
                .collect::<Vec<_>>(),
            vec!["forest_edge_browse_v1", "watering_lane_cover_v1"]
        );
        assert_eq!(
            macro_layout
                .wildlife_habitat_regions()
                .filter_map(|habitat| habitat.wildlife_family_id())
                .collect::<Vec<_>>(),
            vec![
                "forest_edge_browse_v1",
                "watering_lane_cover_v1",
                "forest_edge_browse_v1",
                "watering_lane_cover_v1"
            ]
        );
        assert_eq!(macro_layout.spawn_regions.len(), 4);

        let forager = registry
            .preset(preset_ids::FORAGER_SHORE_V1)
            .expect("forager shore preset should exist");
        let forager_profile = forager.resolved_landscape_profile(forager.default_seed(), 0);
        assert_eq!(forager_profile.id.as_ref(), "shoreline_shelf_bounded_v1");
        assert_eq!(
            forager.landscape_profile_ids().collect::<Vec<_>>(),
            vec!["shoreline_shelf_bounded_v1", "rich_bounded_v1"]
        );
        assert_eq!(forager.default_seed(), 7);
        assert_eq!(
            forager_profile
                .ecology_pacing_bundle
                .resource_bands
                .iter()
                .find(|band| band.kind == GeneratedResourceBandKind::NearbyBerries)
                .expect("nearby berry band should exist")
                .amount_per_node,
            8
        );
        assert_eq!(
            forager_profile
                .ecology_pacing_bundle
                .resource_bands
                .iter()
                .find(|band| band.kind == GeneratedResourceBandKind::NearbyFishing)
                .expect("nearby fishing band should exist")
                .amount_per_node,
            12
        );
        assert_eq!(
            forager_profile
                .topology_bundle
                .watercourse_family_id
                .as_ref(),
            "shoreline_shelf_watercourses_v1"
        );
        assert!(
            forager.description().contains("richer food opening"),
            "forager preset should communicate its pressure profile"
        );

        let ridge = registry
            .preset(preset_ids::RIDGE_PUSH_V1)
            .expect("ridge push preset should exist");
        let ridge_profile = ridge.resolved_landscape_profile(ridge.default_seed(), 0);
        assert_eq!(ridge_profile.id.as_ref(), "highland_pass_bounded_v1");
        assert_eq!(
            ridge.landscape_profile_ids().collect::<Vec<_>>(),
            vec!["rich_bounded_v1", "highland_pass_bounded_v1"]
        );
        assert_eq!(ridge.default_seed(), 22);
        assert_eq!(
            ridge_profile.ecology_pacing_bundle.resource_bands[0].amount_per_node,
            28
        );
        assert_eq!(
            ridge_profile
                .ecology_pacing_bundle
                .resource_bands
                .iter()
                .find(|band| band.kind == GeneratedResourceBandKind::FarStoneRidge)
                .expect("stone ridge band should exist")
                .amount_per_node,
            84
        );
        assert_eq!(
            ridge_profile
                .topology_bundle
                .traversal_corridor_family_id
                .as_ref(),
            "lateral_approach_corridors_v1"
        );
        assert!(
            ridge.description().contains("leaner opening"),
            "ridge preset should communicate its pressure profile"
        );
    }

    #[test]
    fn unknown_world_grammar_is_rejected() {
        let start_policy_registry = ProceduralStartPolicyRegistry::shared();
        let landscape_registry = ProceduralLandscapeArchetypeRegistry::shared();
        let world_grammar_registry = ProceduralWorldGrammarRegistry::shared();
        let asset = ProceduralStartPresetAsset {
            id: String::from("broken"),
            label: String::from("Broken"),
            description: String::from("Broken preset"),
            world_grammar: WorldGrammarSelectionAsset {
                grammar_id: String::from("missing_grammar"),
                selector_id: String::from("missing_selector"),
            },
            start_policy_id: String::from("seeded_camp_v1"),
            map_name: String::from("Broken"),
            starting_season: Season::Autumn,
            default_seed_policy: ProceduralDefaultSeedPolicy::StablePresetHash,
            retry_policy: RetryPolicyAsset { max_attempts: 2 },
        };

        let error = asset
            .into_preset(
                "synthetic.ron",
                landscape_registry,
                world_grammar_registry,
                start_policy_registry,
            )
            .expect_err("unknown grammar should fail validation");

        assert!(matches!(
            error,
            ScenarioLoadError::InvalidDefinition { reason, .. }
                if reason.as_ref().contains("unknown world grammar `missing_grammar`")
        ));
    }

    #[test]
    fn world_request_separates_start_policy_from_identity_roster() {
        let preset = ProceduralStartPresetRegistry::shared()
            .preset(preset_ids::BOUNDED_V1)
            .expect("bounded preset should exist");

        let request = preset.world_request(0);

        assert_eq!(
            request.start_policy.kind,
            ProceduralStartPolicyKind::AuthoredAsset
        );
        assert_eq!(request.world.selection_id.as_ref(), preset_ids::BOUNDED_V1);
        assert_eq!(request.start_policy.policy_id.as_ref(), "seeded_camp_v1");
        assert_eq!(
            request.start_policy.label.as_ref(),
            "Seeded camp opening (v1)"
        );
        assert_eq!(
            request.identity.source_kind,
            ProceduralWorldIdentitySourceKind::GrammarAsset
        );
        assert_eq!(
            request.identity.source_id.as_ref(),
            "world_grammar::seeded_camp_bounded_v1::all_bounded_worlds_v1"
        );
        assert_eq!(
            request
                .identity
                .candidate_worlds
                .iter()
                .map(|candidate| candidate.world_id.as_ref())
                .collect::<Vec<_>>(),
            vec![
                "rich_bounded_v1",
                "shoreline_shelf_bounded_v1",
                "highland_pass_bounded_v1",
            ]
        );
    }

    #[test]
    fn retries_keep_resolved_landscape_profile_identity_fixed_for_requested_seed() {
        let start_policy_registry = ProceduralStartPolicyRegistry::shared();
        let landscape_registry = ProceduralLandscapeArchetypeRegistry::shared();
        let world_grammar_registry = ProceduralWorldGrammarRegistry::shared();
        let asset = ProceduralStartPresetAsset {
            id: String::from("multi-profile"),
            label: String::from("Multi-profile"),
            description: String::from("Multi-profile preset"),
            world_grammar: WorldGrammarSelectionAsset {
                grammar_id: String::from("seeded_camp_bounded_v1"),
                selector_id: String::from("forager_shore_worlds_v1"),
            },
            start_policy_id: String::from("seeded_camp_v1"),
            map_name: String::from("Multi-profile"),
            starting_season: Season::Autumn,
            default_seed_policy: ProceduralDefaultSeedPolicy::Fixed(42),
            retry_policy: RetryPolicyAsset { max_attempts: 3 },
        };

        let preset = asset
            .into_preset(
                "synthetic.ron",
                landscape_registry,
                world_grammar_registry,
                start_policy_registry,
            )
            .expect("preset should compose from shared archetypes");

        let first = preset.resolved_landscape_profile(42, 0).id.clone();
        let second = preset.resolved_landscape_profile(42, 1).id.clone();
        let third = preset.resolved_landscape_profile(42, 2).id.clone();
        let request = preset.generation_request_contract(42);
        let first_attempt = request.for_attempt(0).expect("first attempt provenance");
        let second_attempt = request.for_attempt(1).expect("second attempt provenance");

        assert_eq!(first, second);
        assert_eq!(first, third);
        assert_eq!(
            first_attempt.resolved_landscape_profile_id,
            second_attempt.resolved_landscape_profile_id
        );
    }

    #[test]
    fn grammar_pacing_knobs_replace_landscape_defaults() {
        let registry = ProceduralStartPresetRegistry::shared();
        let forager = registry
            .preset(preset_ids::FORAGER_SHORE_V1)
            .expect("forager shore preset should exist");
        let profile = forager.resolved_landscape_profile(forager.default_seed(), 0);
        let bundle = &profile.ecology_pacing_bundle;

        assert_eq!(
            bundle
                .resource_bands
                .iter()
                .find(|band| band.kind == GeneratedResourceBandKind::NearbyBerries)
                .expect("nearby berry band should exist")
                .amount_per_node,
            8
        );
        assert_eq!(
            bundle
                .resource_bands
                .iter()
                .find(|band| band.kind == GeneratedResourceBandKind::NearbyFishing)
                .expect("nearby fishing band should exist")
                .amount_per_node,
            12
        );
        assert_eq!(
            bundle
                .pacing_knob_ids
                .iter()
                .map(|id| id.as_ref())
                .collect::<Vec<_>>(),
            vec!["forager_bias_opening_v1"]
        );
        for family in bundle.wildlife.habitat_families() {
            for mix in family.species_mixes.iter() {
                for group in mix.groups.iter() {
                    assert_eq!(group.density_per_100_cells, 1.4);
                }
            }
        }
        assert_eq!(profile.id.as_ref(), "shoreline_shelf_bounded_v1");
        assert!(
            bundle
                .metadata
                .tags
                .iter()
                .map(|tag| tag.as_ref())
                .collect::<Vec<_>>()
                .contains(&"forager_bias")
        );
    }

    #[test]
    fn bounded_seed_choice_changes_ecology_pacing_bundle() {
        let preset = ProceduralStartPresetRegistry::shared()
            .preset(preset_ids::BOUNDED_V1)
            .expect("bounded preset should exist");
        let balanced = preset.resolved_ecology_pacing_bundle(0, 0);
        let forager = preset.resolved_ecology_pacing_bundle(6, 0);

        assert_ne!(balanced.bundle_id, forager.bundle_id);
        assert_eq!(
            balanced
                .pacing_knob_ids
                .iter()
                .map(|id| id.as_ref())
                .collect::<Vec<_>>(),
            vec!["balanced_seeded_camp_opening_v1"]
        );
        assert_eq!(
            forager
                .pacing_knob_ids
                .iter()
                .map(|id| id.as_ref())
                .collect::<Vec<_>>(),
            vec!["forager_bias_opening_v1"]
        );
        assert!(forager.guardrails.nearby_food_amount > balanced.guardrails.nearby_food_amount);
    }
}
