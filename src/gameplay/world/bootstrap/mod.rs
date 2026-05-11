mod assets;
pub mod contracts;
mod generated;
pub mod landscape_archetypes;
pub mod layout;
mod loaded;
mod navigation_grid;
mod owned;
pub mod pacing_benchmarks;
pub mod presets;
mod progression;
mod provenance;
mod registry;
mod resource_stands;
pub mod review;
mod runtime;
mod spec;
mod start_policies;
mod start_variant_registry;
mod starter_templates;
mod topology_bundles;
pub mod world_grammar;

use crate::prelude::*;

pub struct WorldBootstrapPlugin;

impl Plugin for WorldBootstrapPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ScenarioRegistry>()
            .init_resource::<landscape_archetypes::ProceduralLandscapeArchetypeRegistry>()
            .init_resource::<world_grammar::ProceduralWorldGrammarRegistry>()
            .init_resource::<start_policies::ProceduralStartPolicyRegistry>()
            .init_resource::<presets::ProceduralStartPresetRegistry>()
            .init_resource::<StartVariantRegistry>()
            .init_resource::<SelectedStartVariant>()
            .add_plugins(runtime::WorldBootstrapRuntimePlugin);
    }
}

pub use self::progression::ScenarioProgressionConditionScope;
pub use self::provenance::{
    PROCEDURAL_SEED_STREAM_CONTRACT_ID, PROCEDURAL_WORLD_IDENTITY_POLICY_ID,
    ProceduralEcologyPacingDetail, ProceduralGenerationProvenance,
    ProceduralGenerationRequestContract, ProceduralGenerationStage,
    ProceduralGenerationStageContract, ProceduralLandscapeProfileRequestContract,
    ProceduralOpeningViabilityGuardrailDetail, ProceduralResolvedWorldIdentity,
    ProceduralResourceBandPacingDetail, ProceduralStartPolicyKind, ProceduralStartPolicyRequest,
    ProceduralWildlifeFamilyPacingDetail, ProceduralWildlifeMixPacingDetail,
    ProceduralWildlifeSpeciesPacingDetail, ProceduralWorldIdentityCandidate,
    ProceduralWorldIdentityRequest, ProceduralWorldIdentitySourceKind,
    ProceduralWorldIdentitySummary, ProceduralWorldOverviewSummary, ProceduralWorldRequest,
    ProceduralWorldSelectionKind, ProceduralWorldSelectionRequest, ProvenanceGridRect,
    opening_frame_focus_points, procedural_world_identity_summary,
};
pub use self::registry::{
    ScenarioRegistry, SelectedScenarioId, SelectedStartVariant, SelectedStartVariantDiagnostics,
    scenario_ids,
};
pub use self::review::{
    ProceduralGenerationReviewDiff, ProceduralGenerationReviewSeedMatrix,
    ProceduralGenerationReviewSnapshot, ProceduralReviewCropAvailability,
    ProceduralReviewFarmingSummary, ProceduralReviewPlantableLandCapacity,
    ProceduralReviewResourceAmount, ProceduralReviewSeededField, procedural_generation_review_diff,
    procedural_generation_review_diff_with_start_policies,
    procedural_generation_review_seed_matrix,
    procedural_generation_review_seed_matrix_with_start_policies,
    procedural_generation_review_snapshot, procedural_generation_review_snapshot_with_start_policy,
    procedural_review_farming_summary_for_selected_start_variant,
};
pub use self::runtime::{ScenarioProgressionSet, ScenarioProgressionState};
pub use self::spec::ForestStandRegenerationBias;
pub use self::start_policies::{
    ProceduralStartPolicy, ProceduralStartPolicyKindSummary, ProceduralStartPolicyRegistry,
    ProceduralStartStockAmount,
};
pub use self::start_variant_registry::{
    StartVariantEntry, StartVariantKind, StartVariantRegistry, preset_ids,
};
pub use self::{
    generated::{
        resolve_generated_preset_manifest, resolve_generated_preset_manifest_with_seed,
        resolve_generated_world_manifest,
    },
    owned::OwnedScenarioDefinition,
    pacing_benchmarks::{
        PacingBenchmarks, PacingDeviationWarning, PacingMetric, authored_pacing_benchmarks,
        evaluate_generated_manifest_pacing,
    },
};

#[cfg(test)]
pub use self::registry::scenario_definition_by_id;

#[cfg(test)]
pub use self::progression::{
    NO_CONSTRUCTION_SITES_CONDITION_ID, NoConstructionSitesConditionPayload, QUEUE_SITES_ACTION_ID,
    RAISE_RESOURCE_TARGET_MINIMUMS_ACTION_ID, RaiseResourceTargetMinimumsActionPayload,
    default_progression_payload, leak_progression_payload,
};

#[cfg(test)]
pub use self::spec::{
    ConstructionSiteSpec, ScenarioDefinition, ScenarioProgressionAction,
    ScenarioProgressionCondition, ScenarioProgressionPolicy, ScenarioProgressionStage,
    ScenarioSettlementControlKind, ScenarioSettlementDefinition, ScenarioStorageAnchorSpec,
};

#[cfg(test)]
pub use self::{
    presets::ProceduralStartPresetRegistry,
    starter_templates::{StarterSettlementPlacementVariant, StarterSettlementTemplateRegistry},
};

#[cfg(test)]
pub use self::runtime::ScenarioProgressionPlugin;
