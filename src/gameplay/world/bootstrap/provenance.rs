use strum::{Display, EnumIter, IntoEnumIterator};

use crate::gameplay::world::{GridPosition, GridRect};
use crate::prelude::*;

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
const SPLITMIX64_INCREMENT: u64 = 0x9e37_79b9_7f4a_7c15;
const SPLITMIX64_MIX1: u64 = 0xbf58_476d_1ce4_e5b9;
const SPLITMIX64_MIX2: u64 = 0x94d0_49bb_1331_11eb;

pub const PROCEDURAL_SEED_STREAM_CONTRACT_ID: &str = "splitmix64-stage-streams-v1";
pub const PROCEDURAL_WORLD_IDENTITY_POLICY_ID: &str = "requested-seed-fixed-world-identity-v2";

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    EnumIter,
    Display,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum ProceduralGenerationStage {
    Topology,
    Siting,
    Resources,
    Wildlife,
    Validation,
    Diagnostics,
}

impl ProceduralGenerationStage {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Topology => "topology",
            Self::Siting => "siting",
            Self::Resources => "resources",
            Self::Wildlife => "wildlife",
            Self::Validation => "validation",
            Self::Diagnostics => "diagnostics",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralGenerationStageContract {
    pub stage: ProceduralGenerationStage,
    pub policy_id: Box<str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProceduralStartPolicyKind {
    CompatibilityPreset,
    AuthoredAsset,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralStartPolicyRequest {
    pub kind: ProceduralStartPolicyKind,
    pub policy_id: Box<str>,
    pub label: Box<str>,
    pub description: Box<str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProceduralWorldSelectionKind {
    Preset,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralWorldSelectionRequest {
    pub kind: ProceduralWorldSelectionKind,
    pub selection_id: Box<str>,
    pub label: Box<str>,
    pub description: Box<str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProceduralWorldIdentitySourceKind {
    PresetLandscapeRoster,
    GrammarAsset,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralWorldIdentityCandidate {
    pub world_id: Box<str>,
    pub label: Box<str>,
    pub geography_summary: Box<str>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralWorldIdentityRequest {
    pub policy_id: Box<str>,
    pub source_kind: ProceduralWorldIdentitySourceKind,
    pub source_id: Box<str>,
    pub source_label: Box<str>,
    pub candidate_worlds: Box<[ProceduralWorldIdentityCandidate]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolved_world_id: Option<Box<str>>,
}

impl ProceduralWorldIdentityRequest {
    pub fn resolved_world(&self) -> Option<&ProceduralWorldIdentityCandidate> {
        let resolved_world_id = self.resolved_world_id.as_deref()?;
        self.candidate_worlds
            .iter()
            .find(|candidate| candidate.world_id.as_ref() == resolved_world_id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralWorldRequest {
    pub requested_seed: u64,
    pub world: ProceduralWorldSelectionRequest,
    pub start_policy: ProceduralStartPolicyRequest,
    pub identity: ProceduralWorldIdentityRequest,
}

impl ProceduralWorldRequest {
    pub fn world_selection_id(&self) -> &str {
        self.world.selection_id.as_ref()
    }

    pub fn start_policy_id(&self) -> &str {
        self.start_policy.policy_id.as_ref()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralResolvedWorldIdentity {
    pub source_kind: ProceduralWorldIdentitySourceKind,
    pub source_id: Box<str>,
    pub source_label: Box<str>,
    pub world_id: Box<str>,
    pub world_label: Box<str>,
    pub geography_summary: Box<str>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralLandscapeProfileRequestContract {
    pub landscape_profile_id: Box<str>,
    pub stages: Box<[ProceduralGenerationStageContract]>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralGenerationRequestContract {
    pub world_request: ProceduralWorldRequest,
    pub retry_policy_max_attempts: u16,
    pub seed_stream_contract_id: Box<str>,
    pub landscape_profiles: Box<[ProceduralLandscapeProfileRequestContract]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolved_landscape_profile_id: Option<Box<str>>,
}

impl ProceduralGenerationRequestContract {
    pub fn requested_seed(&self) -> u64 {
        self.world_request.requested_seed
    }

    pub fn world_selection_id(&self) -> &str {
        self.world_request.world_selection_id()
    }

    pub fn start_policy_id(&self) -> &str {
        self.world_request.start_policy_id()
    }

    pub fn world_identity_policy_id(&self) -> &str {
        self.world_request.identity.policy_id.as_ref()
    }

    pub fn landscape_profile_ids(&self) -> impl Iterator<Item = &str> + '_ {
        self.landscape_profiles
            .iter()
            .map(|profile| profile.landscape_profile_id.as_ref())
    }

    pub fn stages(&self) -> &[ProceduralGenerationStageContract] {
        self.landscape_profiles
            .first()
            .map(|profile| profile.stages.as_ref())
            .unwrap_or(&[])
    }

    pub fn for_attempt(&self, attempt_index: u16) -> Option<ProceduralGenerationProvenance> {
        let resolved_profile = self
            .resolved_landscape_profile_for_attempt(attempt_index)?
            .clone();
        let resolved_landscape_profile_id = resolved_profile.landscape_profile_id.clone();
        let attempt_seed = self
            .requested_seed()
            .checked_add(u64::from(attempt_index))?;
        let streams = resolved_profile
            .stages
            .iter()
            .map(|stage| ProceduralGenerationStageSeed {
                stage: stage.stage,
                seed: derive_stream_seed(
                    self.seed_stream_contract_id.as_ref(),
                    self.world_selection_id(),
                    attempt_seed,
                    stage.stage,
                ),
            })
            .collect::<Vec<_>>()
            .into_boxed_slice();
        let mut request = self.clone();
        request.world_request.identity.resolved_world_id =
            Some(resolved_landscape_profile_id.clone());
        request.landscape_profiles = vec![resolved_profile.clone()].into_boxed_slice();
        request.resolved_landscape_profile_id = Some(resolved_landscape_profile_id.clone());
        let resolved_world_identity = resolved_world_identity(&request.world_request)?;

        Some(ProceduralGenerationProvenance {
            request,
            attempt_index,
            attempt_seed,
            resolved_landscape_profile_id,
            resolved_world_identity,
            streams,
            diagnostics: Box::default(),
            resolved_details: ProceduralGenerationResolvedDetails::default(),
        })
    }

    fn resolved_landscape_profile_for_attempt(
        &self,
        _attempt_index: u16,
    ) -> Option<&ProceduralLandscapeProfileRequestContract> {
        let roster_len = self.landscape_profiles.len();
        let index = resolve_landscape_profile_roster_index(
            self.world_selection_id(),
            self.requested_seed(),
            roster_len,
        )?;
        self.landscape_profiles.get(index)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralGenerationStageSeed {
    pub stage: ProceduralGenerationStage,
    pub seed: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralGenerationDiagnostic {
    pub stage: ProceduralGenerationStage,
    pub message: Box<str>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProvenanceGridPosition {
    pub x: i32,
    pub y: i32,
}

impl From<GridPosition> for ProvenanceGridPosition {
    fn from(value: GridPosition) -> Self {
        Self {
            x: value.0.x,
            y: value.0.y,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProvenanceGridRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl From<GridRect> for ProvenanceGridRect {
    fn from(value: GridRect) -> Self {
        Self {
            x: value.min.x,
            y: value.min.y,
            width: value.size.x,
            height: value.size.y,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralLandmarkAnchorDetail {
    pub name: Box<str>,
    pub role: Box<str>,
    pub position: ProvenanceGridPosition,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralTopologyAnchorDetail {
    pub id: Box<str>,
    pub name: Box<str>,
    pub role: Box<str>,
    pub position: ProvenanceGridPosition,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region_id: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub related_region_id: Option<Box<str>>,
    pub tags: Box<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralTopologyRegionDetail {
    pub id: Box<str>,
    pub name: Box<str>,
    pub role: Box<str>,
    pub footprint: ProvenanceGridRect,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region_id: Option<Box<str>>,
    pub tags: Box<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralRegionCorridorDetail {
    pub id: Box<str>,
    pub name: Box<str>,
    pub kind: Box<str>,
    pub from_region_id: Box<str>,
    pub to_region_id: Box<str>,
    pub footprint: ProvenanceGridRect,
    pub chokepoint: ProvenanceGridPosition,
    pub tags: Box<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralBoundaryBarrierDetail {
    pub id: Box<str>,
    pub name: Box<str>,
    pub kind: Box<str>,
    pub region_id: Box<str>,
    pub footprint: ProvenanceGridRect,
    pub tags: Box<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralRegionGraphRegionDetail {
    pub id: Box<str>,
    pub name: Box<str>,
    pub role: Box<str>,
    pub scale_band: Box<str>,
    pub area: ProvenanceGridRect,
    pub tags: Box<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralRegionGraphConnectionDetail {
    pub from_region_id: Box<str>,
    pub to_region_id: Box<str>,
    pub intent: Box<str>,
    pub tags: Box<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralRegionGraphDetail {
    pub policy_id: Box<str>,
    pub source_world_id: Box<str>,
    pub regions: Box<[ProceduralRegionGraphRegionDetail]>,
    pub connections: Box<[ProceduralRegionGraphConnectionDetail]>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralLandmarkRegionDetail {
    pub name: Box<str>,
    pub footprint: ProvenanceGridRect,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralLandmarkFamilyDetail {
    pub family_id: Box<str>,
    pub archetype_id: Box<str>,
    pub name: Box<str>,
    pub regions: Box<[ProceduralLandmarkRegionDetail]>,
    pub anchors: Box<[ProceduralLandmarkAnchorDetail]>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralTopologyDetail {
    pub landscape_archetype_id: Box<str>,
    pub topology_bundle_id: Box<str>,
    pub topology_bundle_source_id: Box<str>,
    pub topology_bundle_source_label: Box<str>,
    pub topology_bundle_policy_id: Box<str>,
    pub topology_family_ids: Box<[Box<str>]>,
    pub watercourse_family_id: Box<str>,
    pub watercourse_archetype_id: Box<str>,
    pub starter_clearing_family_id: Box<str>,
    pub starter_clearing_variant_id: Box<str>,
    pub opening_anchor_policy_id: Box<str>,
    pub topology_selection_notes: Box<[Box<str>]>,
    pub region_graph: ProceduralRegionGraphDetail,
    pub anchors: Box<[ProceduralTopologyAnchorDetail]>,
    pub regions: Box<[ProceduralTopologyRegionDetail]>,
    pub region_corridors: Box<[ProceduralRegionCorridorDetail]>,
    pub boundary_barriers: Box<[ProceduralBoundaryBarrierDetail]>,
    pub traversal_corridor_family_id: Box<str>,
    pub landmark_families: Box<[ProceduralLandmarkFamilyDetail]>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralSitingDetail {
    pub site_candidate: Box<str>,
    pub placement_intent: Box<str>,
    pub placement_variant: Box<str>,
    pub spawn_region: ProvenanceGridRect,
    pub settlement_position: ProvenanceGridPosition,
    pub settlement_area: ProvenanceGridRect,
    pub buildability_surplus: u32,
    pub connectivity_distance: u32,
    pub nearby_resource_distance: u32,
    pub water_access_distance: u32,
    pub long_haul_pressure_distance: u32,
    pub wildlife_separation: u32,
    pub envelope_fit_margin: u32,
    pub fallback_used: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralWildlifeSpeciesDetail {
    pub label: Box<str>,
    pub spawn_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralWildlifeHabitatDetail {
    pub habitat_name: Box<str>,
    pub habitat_area: ProvenanceGridRect,
    pub spawn_lane: ProvenanceGridRect,
    pub water_access: ProvenanceGridRect,
    pub family_id: Box<str>,
    pub species_mix_id: Box<str>,
    pub species: Box<[ProceduralWildlifeSpeciesDetail]>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralWildlifeDetail {
    pub habitats: Box<[ProceduralWildlifeHabitatDetail]>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralEcologyPacingDetail {
    pub bundle_id: Box<str>,
    pub source_id: Box<str>,
    pub source_label: Box<str>,
    pub ecology_band_ids: Box<[Box<str>]>,
    pub ecology_band_labels: Box<[Box<str>]>,
    pub pacing_knob_ids: Box<[Box<str>]>,
    pub pacing_knob_labels: Box<[Box<str>]>,
    pub biome: Box<str>,
    pub climate: Box<str>,
    pub tags: Box<[Box<str>]>,
    pub resource_bands: Box<[ProceduralResourceBandPacingDetail]>,
    pub wildlife_families: Box<[ProceduralWildlifeFamilyPacingDetail]>,
    pub guardrails: ProceduralOpeningViabilityGuardrailDetail,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralResourceBandPacingDetail {
    pub kind: Box<str>,
    pub family_id: Box<str>,
    pub node_id: Box<str>,
    pub amount_per_node: u32,
    pub minimum_accessible_nodes: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralWildlifeFamilyPacingDetail {
    pub family_id: Box<str>,
    pub lane_rule: Box<str>,
    pub min_distance_from_clearing: u32,
    pub min_spawn_separation: u32,
    pub species_mixes: Box<[ProceduralWildlifeMixPacingDetail]>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralWildlifeMixPacingDetail {
    pub mix_id: Box<str>,
    pub weight: u16,
    pub species: Box<[ProceduralWildlifeSpeciesPacingDetail]>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralWildlifeSpeciesPacingDetail {
    pub label: Box<str>,
    pub density_per_100_cells: Box<str>,
    pub speed: Box<str>,
    pub roam_start_index: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralOpeningViabilityGuardrailDetail {
    pub nearby_food_nodes: u16,
    pub nearby_food_amount: u32,
    pub nearby_wood_amount: u32,
    pub material_expedition_nodes: u16,
    pub wildlife_min_distance_from_clearing: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralOpeningFrameAnchorDetail {
    pub name: Box<str>,
    pub role: Box<str>,
    pub position: ProvenanceGridPosition,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralOpeningFrameDetail {
    pub frame_policy_id: Box<str>,
    pub focus_anchors: Box<[ProceduralOpeningFrameAnchorDetail]>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralWorldRegionDetail {
    pub id: Box<str>,
    pub name: Box<str>,
    pub kind: Box<str>,
    pub area: ProvenanceGridRect,
    pub tags: Box<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralWorldRegionConnectionDetail {
    pub from_region_id: Box<str>,
    pub to_region_id: Box<str>,
    pub kind: Box<str>,
    pub tags: Box<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralWorldPointOfInterestDetail {
    pub id: Box<str>,
    pub name: Box<str>,
    pub kind: Box<str>,
    pub position: ProvenanceGridPosition,
    pub tags: Box<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralSettlementCandidateDetail {
    pub id: Box<str>,
    pub name: Box<str>,
    pub settlement_id: Option<u64>,
    pub region_id: Box<str>,
    pub position: ProvenanceGridPosition,
    pub area: ProvenanceGridRect,
    pub control: Box<str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bootstrap_policy: Option<ProceduralSettlementBootstrapPolicyDetail>,
    pub selected_start: bool,
    pub tags: Box<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralSettlementBootstrapPolicyDetail {
    pub policy_id: Box<str>,
    pub policy_label: Box<str>,
    pub role: Box<str>,
    pub population_band: Box<str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub starter_template_id: Option<Box<str>>,
    pub household_count: u16,
    pub citizen_count: u16,
    pub starter_structure_kinds: Box<[Box<str>]>,
    pub starter_site_targets: Box<[Box<str>]>,
    pub stock_posture: Box<str>,
    pub bootstrap_tags: Box<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralWorldContractDetail {
    pub regions: Box<[ProceduralWorldRegionDetail]>,
    pub region_connections: Box<[ProceduralWorldRegionConnectionDetail]>,
    pub points_of_interest: Box<[ProceduralWorldPointOfInterestDetail]>,
    pub settlement_candidates: Box<[ProceduralSettlementCandidateDetail]>,
    pub world_tags: Box<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralWorldOverviewSummary {
    pub region_count: usize,
    pub corridor_count: usize,
    pub point_of_interest_count: usize,
    pub settlement_count: usize,
    pub player_settlement_count: usize,
    pub ai_settlement_count: usize,
    pub regions_read: Box<str>,
    pub corridors_read: Box<str>,
    pub settlements_read: Box<str>,
    pub landmarks_read: Box<str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct ProceduralGenerationResolvedDetails {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub topology: Option<ProceduralTopologyDetail>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ecology_pacing: Option<ProceduralEcologyPacingDetail>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub siting: Option<ProceduralSitingDetail>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wildlife: Option<ProceduralWildlifeDetail>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opening_frame: Option<ProceduralOpeningFrameDetail>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world_contract: Option<ProceduralWorldContractDetail>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralGenerationProvenance {
    pub request: ProceduralGenerationRequestContract,
    pub attempt_index: u16,
    pub attempt_seed: u64,
    pub resolved_landscape_profile_id: Box<str>,
    pub resolved_world_identity: ProceduralResolvedWorldIdentity,
    pub streams: Box<[ProceduralGenerationStageSeed]>,
    pub diagnostics: Box<[ProceduralGenerationDiagnostic]>,
    pub resolved_details: ProceduralGenerationResolvedDetails,
}

impl ProceduralGenerationProvenance {
    pub fn stream_seed(&self, stage: ProceduralGenerationStage) -> Option<u64> {
        self.streams
            .iter()
            .find(|stream| stream.stage == stage)
            .map(|stream| stream.seed)
    }

    pub fn push_diagnostic(
        &mut self,
        stage: ProceduralGenerationStage,
        message: impl Into<Box<str>>,
    ) {
        let mut diagnostics = self.diagnostics.to_vec();
        diagnostics.push(ProceduralGenerationDiagnostic {
            stage,
            message: message.into(),
        });
        self.diagnostics = diagnostics.into_boxed_slice();
    }

    pub fn set_topology_detail(&mut self, detail: ProceduralTopologyDetail) {
        self.resolved_details.topology = Some(detail);
        self.refresh_opening_frame_detail();
    }

    pub fn set_ecology_pacing_detail(&mut self, detail: ProceduralEcologyPacingDetail) {
        self.resolved_details.ecology_pacing = Some(detail);
    }

    pub fn set_siting_detail(&mut self, detail: ProceduralSitingDetail) {
        self.resolved_details.siting = Some(detail);
        self.refresh_opening_frame_detail();
    }

    pub fn set_wildlife_detail(&mut self, detail: ProceduralWildlifeDetail) {
        self.resolved_details.wildlife = Some(detail);
    }

    pub fn set_world_contract_detail(&mut self, detail: ProceduralWorldContractDetail) {
        self.resolved_details.world_contract = Some(detail);
    }

    fn refresh_opening_frame_detail(&mut self) {
        self.resolved_details.opening_frame = derive_opening_frame_detail(
            self.resolved_details.topology.as_ref(),
            self.resolved_details.siting.as_ref(),
        );
    }

    pub fn resolved_landscape_profile_id(&self) -> &str {
        self.resolved_landscape_profile_id.as_ref()
    }

    pub fn world_overview_summary(&self) -> Option<ProceduralWorldOverviewSummary> {
        let world_contract = self.resolved_details.world_contract.as_ref()?;
        let corridor_count = self
            .resolved_details
            .topology
            .as_ref()
            .map_or(world_contract.region_connections.len(), |topology| {
                topology.region_corridors.len()
            });
        let player_settlement_count = world_contract
            .settlement_candidates
            .iter()
            .filter(|candidate| candidate.control.as_ref() == "PlayerControlled")
            .count();
        let ai_settlement_count = world_contract
            .settlement_candidates
            .len()
            .saturating_sub(player_settlement_count);

        Some(ProceduralWorldOverviewSummary {
            region_count: world_contract.regions.len(),
            corridor_count,
            point_of_interest_count: world_contract.points_of_interest.len(),
            settlement_count: world_contract.settlement_candidates.len(),
            player_settlement_count,
            ai_settlement_count,
            regions_read: format!(
                "{} regions: {}",
                world_contract.regions.len(),
                join_or_none(
                    world_contract
                        .regions
                        .iter()
                        .map(|region| format!("{} ({})", region.name, region.kind))
                )
            )
            .into_boxed_str(),
            corridors_read: format!(
                "{} corridors: {}",
                corridor_count,
                self.resolved_details.topology.as_ref().map_or_else(
                    || join_or_none(world_contract.region_connections.iter().map(|connection| {
                        format!(
                            "{}->{} ({})",
                            connection.from_region_id, connection.to_region_id, connection.kind
                        )
                    })),
                    |topology| {
                        join_or_none(topology.region_corridors.iter().map(|corridor| {
                            format!(
                                "{}->{} ({})",
                                corridor.from_region_id, corridor.to_region_id, corridor.kind
                            )
                        }))
                    }
                )
            )
            .into_boxed_str(),
            settlements_read: format!(
                "{} settlements: {} player, {} AI [{}]",
                world_contract.settlement_candidates.len(),
                player_settlement_count,
                ai_settlement_count,
                join_or_none(
                    world_contract
                        .settlement_candidates
                        .iter()
                        .map(|candidate| {
                            let policy_id = candidate.bootstrap_policy.as_ref().map_or_else(
                                || String::from("no-policy"),
                                |policy| policy.policy_id.to_string(),
                            );
                            format!(
                                "{} ({}, region {}, policy {})",
                                candidate.name, candidate.control, candidate.region_id, policy_id
                            )
                        })
                )
            )
            .into_boxed_str(),
            landmarks_read: format!(
                "{} landmarks: {}",
                world_contract.points_of_interest.len(),
                join_or_none(
                    world_contract
                        .points_of_interest
                        .iter()
                        .map(|point| format!("{} ({})", point.name, point.kind))
                )
            )
            .into_boxed_str(),
        })
    }

    pub fn summary(&self) -> String {
        let streams = self
            .streams
            .iter()
            .map(|stream| format!("{}={}", stream.stage, stream.seed))
            .collect::<Vec<_>>()
            .join(", ");
        let mut resolved = Vec::new();
        if let Some(topology) = self.resolved_details.topology.as_ref() {
            resolved.push(format!(
                "topology[bundle={} source={} policy={} archetype={} families=[{}] watercourse={} clearing={}/{} opening_anchor_policy={} anchors=[{}] regions=[{}] corridors=[{}] barriers=[{}] landmarks={} region_graph[policy={} regions=[{}] connections=[{}]]]",
                topology.topology_bundle_id,
                topology.topology_bundle_source_id,
                topology.topology_bundle_policy_id,
                topology.landscape_archetype_id,
                topology
                    .topology_family_ids
                    .iter()
                    .map(|family_id| family_id.as_ref())
                    .collect::<Vec<_>>()
                    .join(", "),
                topology.watercourse_family_id,
                topology.starter_clearing_family_id,
                topology.starter_clearing_variant_id,
                topology.opening_anchor_policy_id,
                topology
                    .anchors
                    .iter()
                    .map(|anchor| {
                        let region = anchor
                            .region_id
                            .as_deref()
                            .map_or_else(String::new, |region_id| format!(":{region_id}"));
                        let related = anchor
                            .related_region_id
                            .as_deref()
                            .map_or_else(String::new, |region_id| format!("->{region_id}"));
                        format!(
                            "{}{}{}@({}, {})",
                            anchor.role, region, related, anchor.position.x, anchor.position.y
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", "),
                topology
                    .regions
                    .iter()
                    .map(|region| {
                        let owner = region
                            .region_id
                            .as_deref()
                            .map_or_else(String::new, |region_id| format!(":{region_id}"));
                        format!(
                            "{}{}@({}, {}, {}x{})",
                            region.role,
                            owner,
                            region.footprint.x,
                            region.footprint.y,
                            region.footprint.width,
                            region.footprint.height
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", "),
                topology
                    .region_corridors
                    .iter()
                    .map(|corridor| {
                        format!(
                            "{}:{}->{}@({}, {}, {}x{}) chokepoint=({}, {})",
                            corridor.kind,
                            corridor.from_region_id,
                            corridor.to_region_id,
                            corridor.footprint.x,
                            corridor.footprint.y,
                            corridor.footprint.width,
                            corridor.footprint.height,
                            corridor.chokepoint.x,
                            corridor.chokepoint.y
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", "),
                topology
                    .boundary_barriers
                    .iter()
                    .map(|barrier| {
                        format!(
                            "{}:{}@({}, {}, {}x{})",
                            barrier.kind,
                            barrier.region_id,
                            barrier.footprint.x,
                            barrier.footprint.y,
                            barrier.footprint.width,
                            barrier.footprint.height
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", "),
                topology
                    .landmark_families
                    .iter()
                    .map(|family| family.name.as_ref())
                    .collect::<Vec<_>>()
                    .join(", "),
                topology.region_graph.policy_id,
                topology
                    .region_graph
                    .regions
                    .iter()
                    .map(|region| {
                        format!(
                            "{}:{}:{}@({}, {}, {}x{})",
                            region.id,
                            region.role,
                            region.scale_band,
                            region.area.x,
                            region.area.y,
                            region.area.width,
                            region.area.height
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", "),
                topology
                    .region_graph
                    .connections
                    .iter()
                    .map(|connection| {
                        format!(
                            "{}->{}:{}",
                            connection.from_region_id,
                            connection.to_region_id,
                            connection.intent
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if let Some(siting) = self.resolved_details.siting.as_ref() {
            resolved.push(format!(
                "siting[candidate={} intent={} variant={} settlement=({}, {}) fallback={}]",
                siting.site_candidate,
                siting.placement_intent,
                siting.placement_variant,
                siting.settlement_position.x,
                siting.settlement_position.y,
                siting.fallback_used
            ));
        }
        if let Some(ecology) = self.resolved_details.ecology_pacing.as_ref() {
            resolved.push(format!(
                "ecology_pacing[bundle={} ecology=[{}] pacing=[{}] biome={} climate={} guardrails=food_nodes:{} food_amount:{} wood_amount:{} material_nodes:{} wildlife_clearance:{}]",
                ecology.bundle_id,
                ecology
                    .ecology_band_labels
                    .iter()
                    .map(|label| label.as_ref())
                    .collect::<Vec<_>>()
                    .join(", "),
                ecology
                    .pacing_knob_labels
                    .iter()
                    .map(|label| label.as_ref())
                    .collect::<Vec<_>>()
                    .join(", "),
                ecology.biome,
                ecology.climate,
                ecology.guardrails.nearby_food_nodes,
                ecology.guardrails.nearby_food_amount,
                ecology.guardrails.nearby_wood_amount,
                ecology.guardrails.material_expedition_nodes,
                ecology.guardrails.wildlife_min_distance_from_clearing
            ));
        }
        if let Some(wildlife) = self.resolved_details.wildlife.as_ref() {
            resolved.push(format!(
                "wildlife[{}]",
                wildlife
                    .habitats
                    .iter()
                    .map(|habitat| format!("{}:{}", habitat.family_id, habitat.species_mix_id))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if let Some(opening_frame) = self.resolved_details.opening_frame.as_ref() {
            resolved.push(format!(
                "opening_frame[policy={} anchors=[{}]]",
                opening_frame.frame_policy_id,
                opening_frame
                    .focus_anchors
                    .iter()
                    .map(|anchor| {
                        format!(
                            "{}@({}, {})",
                            anchor.role, anchor.position.x, anchor.position.y
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if let Some(world_contract) = self.resolved_details.world_contract.as_ref() {
            resolved.push(format!(
                "world_contract[regions={} connections={} poi={} settlement_candidates={} tags=[{}]]",
                world_contract.regions.len(),
                world_contract.region_connections.len(),
                world_contract.points_of_interest.len(),
                world_contract.settlement_candidates.len(),
                world_contract
                    .world_tags
                    .iter()
                    .map(|tag| tag.as_ref())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        let resolved = if resolved.is_empty() {
            String::new()
        } else {
            format!(" resolved=[{}]", resolved.join(" | "))
        };
        let diagnostics = if self.diagnostics.is_empty() {
            String::new()
        } else {
            format!(
                " diagnostics=[{}]",
                self.diagnostics
                    .iter()
                    .map(|diagnostic| format!("{}: {}", diagnostic.stage, diagnostic.message))
                    .collect::<Vec<_>>()
                    .join(" | ")
            )
        };
        format!(
            "world_selection={} start_policy={} requested_seed={} attempt_index={} attempt_seed={} world_identity_source={} resolved_world={} resolved_landscape_profile={} seed_stream_contract={} streams=[{}]",
            self.request.world_selection_id(),
            self.request.start_policy_id(),
            self.request.requested_seed(),
            self.attempt_index,
            self.attempt_seed,
            self.resolved_world_identity.source_id,
            self.resolved_world_identity.world_id,
            self.resolved_landscape_profile_id,
            self.request.seed_stream_contract_id,
            streams
        ) + resolved.as_str()
            + diagnostics.as_str()
    }
}

fn join_or_none(values: impl Iterator<Item = String>) -> String {
    let values = values.collect::<Vec<_>>();
    if values.is_empty() {
        String::from("none")
    } else {
        values.join(", ")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProceduralWorldIdentitySummary {
    pub start_policy_label: String,
    pub world_identity_source_label: String,
    pub world_label: String,
    pub geography_summary: String,
    pub watercourse_read: String,
    pub landmark_read: String,
    pub ecology_read: String,
    pub pacing_read: String,
    pub fallback_summary: String,
}

pub fn procedural_world_identity_summary(
    provenance: &ProceduralGenerationProvenance,
) -> Option<ProceduralWorldIdentitySummary> {
    let topology = provenance.resolved_details.topology.as_ref()?;

    Some(ProceduralWorldIdentitySummary {
        start_policy_label: provenance
            .request
            .world_request
            .start_policy
            .label
            .to_string(),
        world_identity_source_label: provenance.resolved_world_identity.source_label.to_string(),
        world_label: provenance.resolved_world_identity.world_label.to_string(),
        geography_summary: provenance
            .resolved_world_identity
            .geography_summary
            .to_string(),
        watercourse_read: procedural_watercourse_read(topology.watercourse_family_id.as_ref())
            .to_string(),
        landmark_read: procedural_landmark_read(topology),
        ecology_read: procedural_ecology_read(provenance),
        pacing_read: procedural_pacing_read(provenance),
        fallback_summary: procedural_fallback_summary(provenance),
    })
}

pub fn opening_frame_focus_points(
    detail: &ProceduralOpeningFrameDetail,
) -> impl Iterator<Item = Vec2> + '_ {
    detail
        .focus_anchors
        .iter()
        .map(|anchor| provenance_position_center(anchor.position.x, anchor.position.y))
}

fn derive_opening_frame_detail(
    topology: Option<&ProceduralTopologyDetail>,
    siting: Option<&ProceduralSitingDetail>,
) -> Option<ProceduralOpeningFrameDetail> {
    let topology = topology?;
    let siting = siting?;
    let settlement = &siting.settlement_position;
    let mut anchors = Vec::new();

    if let Some(anchor) =
        nearest_topology_anchor_by_role(topology, "starter_siting_candidate", settlement)
    {
        anchors.push(opening_frame_anchor_detail(anchor));
    }
    if let Some(anchor) = nearest_topology_anchor_by_role(topology, "shoreline_focus", settlement) {
        anchors.push(opening_frame_anchor_detail(anchor));
    }
    if let Some(anchor) = nearest_topology_anchor_by_role(topology, "corridor_approach", settlement)
    {
        anchors.push(opening_frame_anchor_detail(anchor));
    }

    let mut landmark_anchors = topology
        .anchors
        .iter()
        .filter(|anchor| anchor.role.as_ref() == "landmark_pull")
        .collect::<Vec<_>>();
    landmark_anchors
        .sort_unstable_by_key(|anchor| provenance_manhattan_distance(&anchor.position, settlement));
    anchors.extend(
        landmark_anchors
            .into_iter()
            .take(2)
            .map(opening_frame_anchor_detail),
    );
    anchors.sort_unstable_by_key(|anchor| {
        (
            provenance_manhattan_distance(&anchor.position, settlement),
            anchor.position.y,
            anchor.position.x,
            anchor.role.as_ref().to_string(),
        )
    });
    anchors.dedup_by_key(|anchor| (anchor.position.x, anchor.position.y, anchor.role.clone()));

    Some(ProceduralOpeningFrameDetail {
        frame_policy_id: Box::from("topology-anchor-opening-frame-v1"),
        focus_anchors: anchors.into_boxed_slice(),
    })
}

fn resolved_world_identity(
    world_request: &ProceduralWorldRequest,
) -> Option<ProceduralResolvedWorldIdentity> {
    let resolved_world = world_request.identity.resolved_world()?;

    Some(ProceduralResolvedWorldIdentity {
        source_kind: world_request.identity.source_kind,
        source_id: world_request.identity.source_id.clone(),
        source_label: world_request.identity.source_label.clone(),
        world_id: resolved_world.world_id.clone(),
        world_label: resolved_world.label.clone(),
        geography_summary: resolved_world.geography_summary.clone(),
    })
}

fn procedural_watercourse_read(watercourse_family_id: &str) -> &'static str {
    if watercourse_family_id.contains("shoreline_shelf") {
        "shoreline shelf frontage"
    } else {
        "bounded river reach"
    }
}

fn procedural_landmark_read(topology: &ProceduralTopologyDetail) -> String {
    if topology.landmark_families.is_empty() {
        return "no major landmark clusters".to_string();
    }

    topology
        .landmark_families
        .iter()
        .map(|family| family.name.as_ref())
        .collect::<Vec<_>>()
        .join(", ")
}

fn procedural_ecology_read(provenance: &ProceduralGenerationProvenance) -> String {
    let Some(ecology) = provenance.resolved_details.ecology_pacing.as_ref() else {
        return "ecology pacing not resolved".to_string();
    };
    format!(
        "{} / {} via {}",
        ecology.biome,
        ecology.climate,
        ecology
            .ecology_band_labels
            .iter()
            .map(|label| label.as_ref())
            .collect::<Vec<_>>()
            .join(", ")
    )
}

fn procedural_pacing_read(provenance: &ProceduralGenerationProvenance) -> String {
    let Some(ecology) = provenance.resolved_details.ecology_pacing.as_ref() else {
        return "pacing bundle not resolved".to_string();
    };
    format!(
        "{}; opening guardrails food={} wood={} material_nodes={} wildlife_clearance={}",
        ecology
            .pacing_knob_labels
            .iter()
            .map(|label| label.as_ref())
            .collect::<Vec<_>>()
            .join(", "),
        ecology.guardrails.nearby_food_amount,
        ecology.guardrails.nearby_wood_amount,
        ecology.guardrails.material_expedition_nodes,
        ecology.guardrails.wildlife_min_distance_from_clearing
    )
}

fn procedural_fallback_summary(provenance: &ProceduralGenerationProvenance) -> String {
    if provenance.attempt_index == 0 {
        return "requested seed resolved on the first attempt".to_string();
    }

    let retry_count = provenance.attempt_index;
    let retry_label = if retry_count == 1 { "retry" } else { "retries" };
    format!(
        "requested seed needed {retry_count} {retry_label}; attempt seed {} shipped",
        provenance.attempt_seed
    )
}

fn nearest_topology_anchor_by_role<'a>(
    topology: &'a ProceduralTopologyDetail,
    role: &str,
    settlement: &ProvenanceGridPosition,
) -> Option<&'a ProceduralTopologyAnchorDetail> {
    topology
        .anchors
        .iter()
        .filter(|anchor| anchor.role.as_ref() == role)
        .min_by_key(|anchor| provenance_manhattan_distance(&anchor.position, settlement))
}

fn opening_frame_anchor_detail(
    anchor: &ProceduralTopologyAnchorDetail,
) -> ProceduralOpeningFrameAnchorDetail {
    ProceduralOpeningFrameAnchorDetail {
        name: anchor.name.clone(),
        role: anchor.role.clone(),
        position: anchor.position.clone(),
    }
}

fn provenance_manhattan_distance(
    left: &ProvenanceGridPosition,
    right: &ProvenanceGridPosition,
) -> u32 {
    left.x.abs_diff(right.x) + left.y.abs_diff(right.y)
}

#[allow(clippy::cast_precision_loss)]
fn provenance_position_center(x: i32, y: i32) -> Vec2 {
    Vec2::new(x as f32 + 0.5, y as f32 + 0.5)
}

pub fn default_stage_contracts(
    policy_id: impl Fn(ProceduralGenerationStage) -> String,
) -> Box<[ProceduralGenerationStageContract]> {
    ProceduralGenerationStage::iter()
        .map(|stage| ProceduralGenerationStageContract {
            stage,
            policy_id: policy_id(stage).into_boxed_str(),
        })
        .collect::<Vec<_>>()
        .into_boxed_slice()
}

pub fn default_request_contract(
    world_request: ProceduralWorldRequest,
    retry_policy_max_attempts: u16,
    landscape_profiles: Box<[ProceduralLandscapeProfileRequestContract]>,
) -> ProceduralGenerationRequestContract {
    ProceduralGenerationRequestContract {
        world_request,
        retry_policy_max_attempts,
        seed_stream_contract_id: PROCEDURAL_SEED_STREAM_CONTRACT_ID.into(),
        landscape_profiles,
        resolved_landscape_profile_id: None,
    }
}

pub fn stable_seed_hash(key: &str) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;
    for byte in key.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

fn derive_stream_seed(
    seed_stream_contract_id: &str,
    preset_id: &str,
    attempt_seed: u64,
    stage: ProceduralGenerationStage,
) -> u64 {
    splitmix64(
        attempt_seed
            ^ stable_seed_hash(seed_stream_contract_id)
            ^ stable_seed_hash(preset_id)
            ^ stable_seed_hash(stage.as_str()),
    )
}

pub fn resolve_landscape_profile_roster_index(
    preset_id: &str,
    requested_seed: u64,
    roster_len: usize,
) -> Option<usize> {
    if roster_len == 0 {
        return None;
    }

    let roster_seed = splitmix64(
        requested_seed
            ^ stable_seed_hash("procedural-landscape-profile-roster-v1")
            ^ stable_seed_hash(preset_id),
    );

    usize::try_from(roster_seed % u64::try_from(roster_len).ok()?).ok()
}

fn splitmix64(mut value: u64) -> u64 {
    value = value.wrapping_add(SPLITMIX64_INCREMENT);
    value = (value ^ (value >> 30)).wrapping_mul(SPLITMIX64_MIX1);
    value = (value ^ (value >> 27)).wrapping_mul(SPLITMIX64_MIX2);
    value ^ (value >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_world_request(
        world_selection_id: &str,
        world_selection_label: &str,
        start_policy_id: &str,
        start_policy_label: &str,
        requested_seed: u64,
        world_ids: &[&str],
    ) -> ProceduralWorldRequest {
        ProceduralWorldRequest {
            requested_seed,
            world: super::ProceduralWorldSelectionRequest {
                kind: super::ProceduralWorldSelectionKind::Preset,
                selection_id: world_selection_id.into(),
                label: world_selection_label.into(),
                description: "Test world selection".into(),
            },
            start_policy: super::ProceduralStartPolicyRequest {
                kind: ProceduralStartPolicyKind::AuthoredAsset,
                policy_id: start_policy_id.into(),
                label: start_policy_label.into(),
                description: "Test request".into(),
            },
            identity: ProceduralWorldIdentityRequest {
                policy_id: PROCEDURAL_WORLD_IDENTITY_POLICY_ID.into(),
                source_kind: ProceduralWorldIdentitySourceKind::PresetLandscapeRoster,
                source_id: format!("preset_landscape_roster::{start_policy_id}").into(),
                source_label: format!("{start_policy_label} roster").into(),
                candidate_worlds: world_ids
                    .iter()
                    .map(|world_id| ProceduralWorldIdentityCandidate {
                        world_id: (*world_id).into(),
                        label: format!("World {}", world_id).into(),
                        geography_summary: format!("Geography for {}", world_id).into(),
                    })
                    .collect::<Vec<_>>()
                    .into_boxed_slice(),
                resolved_world_id: None,
            },
        }
    }

    #[test]
    fn stable_seed_hash_is_deterministic() {
        assert_eq!(
            stable_seed_hash("bounded_v1"),
            stable_seed_hash("bounded_v1")
        );
        assert_ne!(stable_seed_hash("bounded_v1"), stable_seed_hash("sandbox"));
    }

    #[test]
    fn request_contract_derives_distinct_stage_streams_for_an_attempt() {
        let request = default_request_contract(
            test_world_request(
                "bounded_v1",
                "Bounded v1",
                "seeded_camp_v1",
                "Seeded camp v1",
                42,
                &["rich_bounded_v1"],
            ),
            3,
            vec![ProceduralLandscapeProfileRequestContract {
                landscape_profile_id: "rich_bounded_v1".into(),
                stages: default_stage_contracts(|stage| format!("bounded_v1::{stage}")),
            }]
            .into_boxed_slice(),
        );
        let provenance = request
            .for_attempt(0)
            .expect("attempt zero should derive provenance");

        assert_eq!(
            provenance.request.seed_stream_contract_id.as_ref(),
            PROCEDURAL_SEED_STREAM_CONTRACT_ID
        );
        assert_eq!(
            provenance.request.world_identity_policy_id(),
            PROCEDURAL_WORLD_IDENTITY_POLICY_ID
        );
        assert_eq!(
            provenance.request.resolved_landscape_profile_id.as_deref(),
            Some("rich_bounded_v1")
        );
        assert_eq!(
            provenance
                .request
                .world_request
                .identity
                .resolved_world_id
                .as_deref(),
            Some("rich_bounded_v1")
        );
        assert_eq!(
            provenance.resolved_landscape_profile_id(),
            "rich_bounded_v1"
        );
        assert_eq!(
            provenance.resolved_world_identity.world_id.as_ref(),
            "rich_bounded_v1"
        );
        assert_eq!(provenance.attempt_seed, 42);
        assert_eq!(provenance.streams.len(), 6);
        assert!(provenance.diagnostics.is_empty());
        assert!(provenance.resolved_details.topology.is_none());
        assert!(provenance.resolved_details.opening_frame.is_none());
        assert_eq!(
            provenance
                .request
                .stages()
                .iter()
                .map(|stage| stage.stage)
                .collect::<Vec<_>>(),
            vec![
                ProceduralGenerationStage::Topology,
                ProceduralGenerationStage::Siting,
                ProceduralGenerationStage::Resources,
                ProceduralGenerationStage::Wildlife,
                ProceduralGenerationStage::Validation,
                ProceduralGenerationStage::Diagnostics,
            ]
        );
        assert_eq!(
            provenance
                .streams
                .iter()
                .map(|stream| stream.stage)
                .collect::<Vec<_>>(),
            vec![
                ProceduralGenerationStage::Topology,
                ProceduralGenerationStage::Siting,
                ProceduralGenerationStage::Resources,
                ProceduralGenerationStage::Wildlife,
                ProceduralGenerationStage::Validation,
                ProceduralGenerationStage::Diagnostics,
            ]
        );
        let seeds = provenance
            .streams
            .iter()
            .map(|stream| stream.seed)
            .collect::<Vec<_>>();
        let unique = seeds.iter().copied().collect::<BTreeSet<_>>();
        assert_eq!(seeds.len(), unique.len());
    }

    #[test]
    fn later_attempts_shift_attempt_seed_and_streams() {
        let request = default_request_contract(
            test_world_request(
                "bounded_v1",
                "Bounded v1",
                "seeded_camp_v1",
                "Seeded camp v1",
                42,
                &["rich_bounded_v1"],
            ),
            3,
            vec![ProceduralLandscapeProfileRequestContract {
                landscape_profile_id: "rich_bounded_v1".into(),
                stages: default_stage_contracts(|stage| format!("bounded_v1::{stage}")),
            }]
            .into_boxed_slice(),
        );
        let first = request.for_attempt(0).expect("first attempt");
        let second = request.for_attempt(1).expect("second attempt");

        assert_eq!(second.attempt_seed, 43);
        assert_ne!(first.streams, second.streams);
    }

    #[test]
    fn request_contract_keeps_landscape_profile_identity_fixed_across_attempts() {
        let request = default_request_contract(
            test_world_request(
                "bounded_v1",
                "Bounded v1",
                "seeded_camp_v1",
                "Seeded camp v1",
                42,
                &["alpha", "beta", "gamma"],
            ),
            3,
            vec![
                ProceduralLandscapeProfileRequestContract {
                    landscape_profile_id: "alpha".into(),
                    stages: default_stage_contracts(|stage| format!("alpha::{stage}")),
                },
                ProceduralLandscapeProfileRequestContract {
                    landscape_profile_id: "beta".into(),
                    stages: default_stage_contracts(|stage| format!("beta::{stage}")),
                },
                ProceduralLandscapeProfileRequestContract {
                    landscape_profile_id: "gamma".into(),
                    stages: default_stage_contracts(|stage| format!("gamma::{stage}")),
                },
            ]
            .into_boxed_slice(),
        );

        let first = request.for_attempt(0).expect("first attempt");
        let repeated = request.for_attempt(0).expect("repeated first attempt");
        let second = request.for_attempt(1).expect("second attempt");

        assert_eq!(
            first.request.resolved_landscape_profile_id,
            repeated.request.resolved_landscape_profile_id,
            "resolving the same attempt should stay deterministic"
        );
        assert_eq!(
            first.resolved_landscape_profile_id, repeated.resolved_landscape_profile_id,
            "top-level provenance should expose the same deterministic resolved profile"
        );
        assert_eq!(first.request.landscape_profiles.len(), 1);
        assert_eq!(second.request.landscape_profiles.len(), 1);
        assert_eq!(
            first.request.resolved_landscape_profile_id,
            second.request.resolved_landscape_profile_id,
            "later attempts should keep the requested-seed landscape identity stable"
        );
        assert_eq!(
            first.request.world_request.identity.resolved_world_id,
            second.request.world_request.identity.resolved_world_id,
            "resolved world identity should remain stable across retries"
        );
        assert_eq!(
            first.resolved_landscape_profile_id, second.resolved_landscape_profile_id,
            "fallback attempts should not silently rotate to another landscape profile"
        );
    }

    #[test]
    fn siting_and_topology_details_derive_opening_frame_focus_anchors() {
        let request = default_request_contract(
            test_world_request(
                "bounded_v1",
                "Bounded v1",
                "seeded_camp_v1",
                "Seeded camp v1",
                42,
                &["rich_bounded_v1"],
            ),
            3,
            vec![ProceduralLandscapeProfileRequestContract {
                landscape_profile_id: "rich_bounded_v1".into(),
                stages: default_stage_contracts(|stage| format!("bounded_v1::{stage}")),
            }]
            .into_boxed_slice(),
        );
        let mut provenance = request
            .for_attempt(0)
            .expect("attempt zero should derive provenance");
        provenance.set_topology_detail(ProceduralTopologyDetail {
            landscape_archetype_id: "rich_bounded_v1".into(),
            topology_bundle_id: "rich_bounded_v1::shore::coastal::coastal_path::stone".into(),
            topology_bundle_source_id: "rich_bounded_v1".into(),
            topology_bundle_source_label: "Rich bounded landscape (v1)".into(),
            topology_bundle_policy_id: "grammar-topology-bundle-synthesis-v1".into(),
            topology_family_ids: vec![
                "shore".into(),
                "coastal".into(),
                "coastal_path".into(),
                "stone".into(),
            ]
            .into_boxed_slice(),
            watercourse_family_id: "shore".into(),
            watercourse_archetype_id: "lagoon".into(),
            starter_clearing_family_id: "coastal".into(),
            starter_clearing_variant_id: "coastal_a".into(),
            opening_anchor_policy_id: "macro-layout-topology-anchors-v1".into(),
            topology_selection_notes: Box::default(),
            region_graph: ProceduralRegionGraphDetail {
                policy_id: "single-region-compatibility-v1".into(),
                source_world_id: "rich_bounded_v1".into(),
                regions: vec![ProceduralRegionGraphRegionDetail {
                    id: "starter_region".into(),
                    name: "Starter Region".into(),
                    role: "starter_basin".into(),
                    scale_band: "opening".into(),
                    area: ProvenanceGridRect {
                        x: 0,
                        y: 0,
                        width: 96,
                        height: 72,
                    },
                    tags: Box::default(),
                }]
                .into_boxed_slice(),
                connections: Box::default(),
            },
            anchors: vec![
                ProceduralTopologyAnchorDetail {
                    id: "plateau_anchor".into(),
                    name: "plateau_anchor".into(),
                    role: "starter_siting_candidate".into(),
                    position: ProvenanceGridPosition { x: 46, y: 40 },
                    region_id: Some("starter_region".into()),
                    related_region_id: None,
                    tags: Box::default(),
                },
                ProceduralTopologyAnchorDetail {
                    id: "shore_anchor".into(),
                    name: "shore_anchor".into(),
                    role: "shoreline_focus".into(),
                    position: ProvenanceGridPosition { x: 44, y: 48 },
                    region_id: Some("starter_region".into()),
                    related_region_id: None,
                    tags: Box::default(),
                },
                ProceduralTopologyAnchorDetail {
                    id: "corridor_anchor".into(),
                    name: "corridor_anchor".into(),
                    role: "corridor_approach".into(),
                    position: ProvenanceGridPosition { x: 54, y: 41 },
                    region_id: Some("starter_region".into()),
                    related_region_id: None,
                    tags: Box::default(),
                },
                ProceduralTopologyAnchorDetail {
                    id: "landmark_anchor".into(),
                    name: "landmark_anchor".into(),
                    role: "landmark_pull".into(),
                    position: ProvenanceGridPosition { x: 60, y: 44 },
                    region_id: Some("starter_region".into()),
                    related_region_id: None,
                    tags: Box::default(),
                },
            ]
            .into_boxed_slice(),
            regions: Box::default(),
            region_corridors: Box::default(),
            boundary_barriers: Box::default(),
            traversal_corridor_family_id: "coastal_path".into(),
            landmark_families: Box::default(),
        });
        provenance.set_siting_detail(ProceduralSitingDetail {
            site_candidate: "plateau_anchor".into(),
            placement_intent: "seeded_structures".into(),
            placement_variant: "default".into(),
            spawn_region: ProvenanceGridRect {
                x: 42,
                y: 38,
                width: 8,
                height: 8,
            },
            settlement_position: ProvenanceGridPosition { x: 47, y: 41 },
            settlement_area: ProvenanceGridRect {
                x: 43,
                y: 39,
                width: 10,
                height: 10,
            },
            buildability_surplus: 8,
            connectivity_distance: 6,
            nearby_resource_distance: 4,
            water_access_distance: 3,
            long_haul_pressure_distance: 12,
            wildlife_separation: 8,
            envelope_fit_margin: 2,
            fallback_used: false,
        });

        let opening_frame = provenance
            .resolved_details
            .opening_frame
            .as_ref()
            .expect("topology and siting should derive opening frame detail");
        let roles = opening_frame
            .focus_anchors
            .iter()
            .map(|anchor| anchor.role.as_ref())
            .collect::<Vec<_>>();

        assert_eq!(
            opening_frame.frame_policy_id.as_ref(),
            "topology-anchor-opening-frame-v1"
        );
        assert_eq!(roles.len(), 4);
        assert!(roles.contains(&"starter_siting_candidate"));
        assert!(roles.contains(&"shoreline_focus"));
        assert!(roles.contains(&"corridor_approach"));
        assert!(roles.contains(&"landmark_pull"));
        assert!(
            provenance
                .summary()
                .contains("opening_frame[policy=topology-anchor-opening-frame-v1")
        );
    }
}
