use serde::{Deserialize, Serialize};

use super::assets::ScenarioLoadError;
use super::generated::resolve_generated_world_manifest;
use super::navigation_grid::build_bootstrap_navigation_grid;
use super::presets::ProceduralStartPresetRegistry;
use super::provenance::{
    ProceduralEcologyPacingDetail, ProceduralGenerationProvenance, ProceduralOpeningFrameDetail,
    ProceduralTopologyDetail, ProceduralWildlifeDetail, ProceduralWorldContractDetail,
    ProceduralWorldIdentitySummary, ProceduralWorldOverviewSummary, ProceduralWorldRequest,
    ProvenanceGridPosition, ProvenanceGridRect, procedural_world_identity_summary,
};
use super::registry::ScenarioRegistry;
use super::spec::ScenarioSettlementControlKind;
use super::start_policies::ProceduralStartPolicyRegistry;
use crate::gameplay::catalog::load_gameplay_catalogs_from_assets;
use crate::gameplay::economy::{NodeCatalog, ResourceCatalog};
use crate::gameplay::farming::{
    CropCatalog, FieldFootprint, ProposedFieldPlacement, validate_field_placement,
};
use crate::gameplay::world::SelectedStartVariant;
use crate::gameplay::world::{
    DynamicBlocker, GridRect, SettlementSpawnSlot, TerrainRegistry, WildlifeSpeciesRegistry,
};
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProceduralReviewMapDimensions {
    pub width: u32,
    pub height: u32,
    pub cell_size: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProceduralReviewTerrainFeature {
    pub name: String,
    pub kind: String,
    pub footprint: ProvenanceGridRect,
    pub resource_stand: Option<ProceduralReviewTerrainFeatureResourceStand>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProceduralReviewTerrainFeatureResourceStand {
    pub node_id: String,
    pub layout: String,
    pub initial_amount_per_node: u32,
    pub recovery: Option<ProceduralReviewTerrainFeatureRecovery>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProceduralReviewTerrainFeatureRecovery {
    pub stand_family_id: String,
    pub target_density_per_100_cells: u16,
    pub regeneration_bias: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProceduralReviewResourceFacet {
    pub resource: String,
    pub remaining: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProceduralReviewResourceNode {
    pub kind: String,
    pub position: ProvenanceGridPosition,
    pub facets: Vec<ProceduralReviewResourceFacet>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProceduralReviewWildlifeSpawn {
    pub species: String,
    pub position: ProvenanceGridPosition,
    pub habitat: ProvenanceGridRect,
    pub water_access: ProvenanceGridRect,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProceduralReviewResourceAmount {
    pub resource: String,
    pub amount: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProceduralReviewCropAvailability {
    pub crop: String,
    pub field_label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unlock_label: Option<String>,
    pub unlocked: bool,
    pub seed_resource: String,
    pub required_tools: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProceduralReviewPlantableLandCapacity {
    pub crop: String,
    pub search_area: ProvenanceGridRect,
    pub valid_designations: u32,
    pub plantable_cells: u32,
    pub largest_designation_area: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProceduralReviewSeededField {
    pub crop: String,
    pub stage: String,
    pub area: u32,
    pub bounds: ProvenanceGridRect,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_step: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub completed_steps: Vec<String>,
    pub remaining_harvest_units: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProceduralReviewFarmingSummary {
    pub cultivation_unlock_label: String,
    pub cultivation_unlock_available: bool,
    pub crop_availability: Vec<ProceduralReviewCropAvailability>,
    pub seed_stock: Vec<ProceduralReviewResourceAmount>,
    pub cultivation_tool_stock: Vec<ProceduralReviewResourceAmount>,
    pub nearby_plantable_land: Vec<ProceduralReviewPlantableLandCapacity>,
    pub seeded_fields: Vec<ProceduralReviewSeededField>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProceduralReviewTopologyFamilies {
    pub landscape_archetype_id: String,
    pub topology_bundle_id: String,
    pub topology_bundle_source_id: String,
    pub topology_bundle_policy_id: String,
    pub topology_family_ids: Vec<String>,
    pub watercourse_family_id: String,
    pub starter_clearing_family_id: String,
    pub traversal_corridor_family_id: String,
    pub opening_anchor_policy_id: String,
    pub landmark_family_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProceduralReviewNoveltyMetric {
    pub signature: String,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProceduralReviewNoveltyMetrics {
    pub topology_bundle: ProceduralReviewNoveltyMetric,
    pub landmark_package: ProceduralReviewNoveltyMetric,
    pub resource_front_shape: ProceduralReviewNoveltyMetric,
    pub wildlife_habitat_shape: ProceduralReviewNoveltyMetric,
    pub opening_frame_identity: ProceduralReviewNoveltyMetric,
    pub structural_signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProceduralReviewNoveltyMetricDiff {
    pub metric_id: String,
    pub changed: bool,
    pub left_signature: String,
    pub right_signature: String,
    pub left_summary: String,
    pub right_summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProceduralReviewNoveltyDiffArtifact {
    pub changed_metrics: Vec<String>,
    pub unchanged_metrics: Vec<String>,
    pub metrics: Vec<ProceduralReviewNoveltyMetricDiff>,
    pub structural_signature_changed: bool,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProceduralGenerationReviewSnapshot {
    pub preset_id: String,
    pub seed: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world_request: Option<ProceduralWorldRequest>,
    pub resolved_landscape_profile_id: Option<String>,
    pub generation_attempt_index: Option<u16>,
    pub generation_attempt_seed: Option<u64>,
    pub map_name: String,
    pub starting_season: String,
    pub dimensions: ProceduralReviewMapDimensions,
    pub starter_clearing: ProvenanceGridRect,
    pub player_spawn_region: ProvenanceGridRect,
    pub player_settlement_area: ProvenanceGridRect,
    pub topology_families: Option<ProceduralReviewTopologyFamilies>,
    pub ecology_pacing: Option<ProceduralEcologyPacingDetail>,
    pub opening_frame: Option<ProceduralOpeningFrameDetail>,
    pub world_contract: Option<ProceduralWorldContractDetail>,
    pub farming: ProceduralReviewFarmingSummary,
    pub terrain_features: Vec<ProceduralReviewTerrainFeature>,
    pub resource_nodes: Vec<ProceduralReviewResourceNode>,
    pub wildlife_spawns: Vec<ProceduralReviewWildlifeSpawn>,
    pub novelty_metrics: ProceduralReviewNoveltyMetrics,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world_identity: Option<ProceduralWorldIdentitySummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world_overview: Option<ProceduralWorldOverviewSummary>,
    pub generation_summary: Option<String>,
    pub generation_provenance: Option<ProceduralGenerationProvenance>,
}

impl ProceduralGenerationReviewSnapshot {
    pub fn material_topology_signature(&self) -> String {
        format!(
            "families={} opening={} starter={} terrain=[{}]",
            self.topology_family_signature(),
            self.opening_frame_signature(),
            rect_signature(&self.starter_clearing),
            self.terrain_features
                .iter()
                .map(terrain_feature_signature)
                .collect::<Vec<_>>()
                .join(" | ")
        )
    }

    pub fn material_placement_signature(&self) -> String {
        format!(
            "attempt={} spawn={} settlement={} resources=[{}] wildlife=[{}]",
            self.generation_attempt_signature(),
            rect_signature(&self.player_spawn_region),
            rect_signature(&self.player_settlement_area),
            self.resource_nodes
                .iter()
                .map(resource_node_signature)
                .collect::<Vec<_>>()
                .join(" | "),
            self.wildlife_spawns
                .iter()
                .map(wildlife_signature)
                .collect::<Vec<_>>()
                .join(" | ")
        )
    }

    pub fn topology_family_signature(&self) -> String {
        self.topology_families.as_ref().map_or_else(
            || String::from("none"),
            |families| {
                format!(
                    "{}:{}:{}:{}:{}:{}:{}:{}:[{}]",
                    families.landscape_archetype_id,
                    families.topology_bundle_id,
                    families.topology_bundle_policy_id,
                    families.topology_family_ids.join("+"),
                    families.watercourse_family_id,
                    families.starter_clearing_family_id,
                    families.traversal_corridor_family_id,
                    families.opening_anchor_policy_id,
                    families.landmark_family_ids.join(",")
                )
            },
        )
    }

    pub fn opening_frame_signature(&self) -> String {
        self.opening_frame.as_ref().map_or_else(
            || String::from("none"),
            |opening_frame| {
                format!(
                    "{}:[{}]",
                    opening_frame.frame_policy_id,
                    opening_frame
                        .focus_anchors
                        .iter()
                        .map(|anchor| {
                            format!(
                                "{}:{}@{},{}",
                                anchor.role, anchor.name, anchor.position.x, anchor.position.y
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            },
        )
    }

    pub fn generation_attempt_signature(&self) -> String {
        format!(
            "{}:{}",
            self.generation_attempt_index
                .map_or_else(|| String::from("none"), |value| value.to_string()),
            self.generation_attempt_seed
                .map_or_else(|| String::from("none"), |value| value.to_string())
        )
    }
}

const NEARBY_PLANTABLE_LAND_RADIUS_CELLS: i32 = 8;

pub fn procedural_review_farming_summary_for_selected_start_variant(
    selected_start_variant: &SelectedStartVariant,
) -> Result<ProceduralReviewFarmingSummary, ScenarioLoadError> {
    let catalogs = load_gameplay_catalogs_from_assets().map_err(|error| {
        ScenarioLoadError::CatalogLoadFailed {
            message: error.to_string().into_boxed_str(),
        }
    })?;
    let terrain_registry =
        TerrainRegistry::try_shared().map_err(|error| ScenarioLoadError::CatalogLoadFailed {
            message: format!("terrain registry: {error}").into_boxed_str(),
        })?;

    let manifest = match selected_start_variant {
        SelectedStartVariant::AuthoredScenario(scenario_id) => ScenarioRegistry::shared()
            .loaded_manifest(scenario_id.as_str())
            .ok_or_else(|| ScenarioLoadError::CatalogLoadFailed {
                message: format!(
                    "missing loaded manifest for authored scenario `{}`",
                    scenario_id.as_str()
                )
                .into_boxed_str(),
            })?,
        SelectedStartVariant::ProceduralPreset { world_request, .. } => {
            return farming_summary_for_world_request(world_request);
        }
    };

    Ok(farming_summary_for_manifest(
        manifest,
        manifest.settlement_by_control(ScenarioSettlementControlKind::PlayerControlled),
        &catalogs.resource_catalog,
        &catalogs.crop_catalog,
        &catalogs.construction_catalog,
        terrain_registry,
    ))
}

fn farming_summary_for_world_request(
    world_request: &ProceduralWorldRequest,
) -> Result<ProceduralReviewFarmingSummary, ScenarioLoadError> {
    let catalogs = load_gameplay_catalogs_from_assets().map_err(|error| {
        ScenarioLoadError::CatalogLoadFailed {
            message: error.to_string().into_boxed_str(),
        }
    })?;
    let terrain_registry =
        TerrainRegistry::try_shared().map_err(|error| ScenarioLoadError::CatalogLoadFailed {
            message: format!("terrain registry: {error}").into_boxed_str(),
        })?;
    let manifest = resolve_generated_world_manifest(world_request)?;

    Ok(farming_summary_for_manifest(
        &manifest,
        manifest.settlement_by_control(ScenarioSettlementControlKind::PlayerControlled),
        &catalogs.resource_catalog,
        &catalogs.crop_catalog,
        &catalogs.construction_catalog,
        terrain_registry,
    ))
}

fn farming_summary_for_manifest(
    manifest: &super::loaded::LoadedScenarioManifest,
    player_settlement: &super::loaded::LoadedScenarioSettlement,
    resource_catalog: &ResourceCatalog,
    crop_catalog: &CropCatalog,
    construction_catalog: &crate::gameplay::construction::catalog::ConstructionCatalog,
    terrain_registry: &TerrainRegistry,
) -> ProceduralReviewFarmingSummary {
    let cultivation_unlock = authored_unlock("cultivation");
    let player_stock = player_storage_counts(player_settlement, resource_catalog);
    let crop_availability =
        crop_availability_summary(crop_catalog, resource_catalog, player_settlement);
    let seed_stock = seed_stock_summary(crop_catalog, resource_catalog, &player_stock);
    let cultivation_tool_stock =
        cultivation_tool_stock_summary(crop_catalog, resource_catalog, &player_stock);
    let nearby_plantable_land = nearby_plantable_land_summary(
        manifest,
        player_settlement,
        crop_catalog,
        construction_catalog,
        terrain_registry,
    );

    ProceduralReviewFarmingSummary {
        cultivation_unlock_label: unlock_label(&cultivation_unlock).to_string(),
        cultivation_unlock_available: player_settlement.unlocks.contains(&cultivation_unlock),
        crop_availability,
        seed_stock,
        cultivation_tool_stock,
        nearby_plantable_land,
        seeded_fields: Vec::new(),
    }
}

fn player_storage_counts(
    player_settlement: &super::loaded::LoadedScenarioSettlement,
    resource_catalog: &ResourceCatalog,
) -> BTreeMap<String, u32> {
    let mut stock = BTreeMap::new();
    for anchor in player_settlement.storage_anchors.iter() {
        for amount in anchor.contents.iter() {
            let resource = resource_catalog.key(amount.resource).to_string();
            *stock.entry(resource).or_default() += amount.amount;
        }
    }
    stock
}

fn crop_availability_summary(
    crop_catalog: &CropCatalog,
    resource_catalog: &ResourceCatalog,
    player_settlement: &super::loaded::LoadedScenarioSettlement,
) -> Vec<ProceduralReviewCropAvailability> {
    let mut availability = crop_catalog
        .entries()
        .map(|(crop_id, definition)| {
            let mut required_tools = definition
                .work_steps()
                .filter_map(|work| work.required_tool)
                .map(|tool| resource_catalog.key(tool).to_string())
                .collect::<Vec<_>>();
            required_tools.sort();
            required_tools.dedup();

            ProceduralReviewCropAvailability {
                crop: crop_catalog.key(crop_id).unwrap_or("<unknown>").to_string(),
                field_label: definition.field_label.to_string(),
                unlock_label: definition
                    .unlock
                    .as_ref()
                    .map(|unlock| unlock_label(unlock.clone()).to_string()),
                unlocked: definition.unlock.as_ref().is_none_or(|unlock| {
                    player_settlement
                        .unlocks
                        .iter()
                        .any(|candidate| candidate == unlock)
                }),
                seed_resource: resource_catalog.key(definition.seed_resource).to_string(),
                required_tools,
            }
        })
        .collect::<Vec<_>>();
    availability.sort_by(|left, right| left.crop.cmp(&right.crop));
    availability
}

fn seed_stock_summary(
    crop_catalog: &CropCatalog,
    resource_catalog: &ResourceCatalog,
    player_stock: &BTreeMap<String, u32>,
) -> Vec<ProceduralReviewResourceAmount> {
    let mut resources = crop_catalog
        .entries()
        .map(|(_, definition)| definition.seed_resource)
        .collect::<Vec<_>>();
    resources.sort();
    resources.dedup();

    let mut summary = resources
        .into_iter()
        .map(|resource| resource_catalog.key(resource).to_string())
        .collect::<Vec<_>>();
    summary.sort();
    summary
        .into_iter()
        .map(|resource| ProceduralReviewResourceAmount {
            amount: player_stock.get(&resource).copied().unwrap_or_default(),
            resource,
        })
        .collect()
}

fn cultivation_tool_stock_summary(
    crop_catalog: &CropCatalog,
    resource_catalog: &ResourceCatalog,
    player_stock: &BTreeMap<String, u32>,
) -> Vec<ProceduralReviewResourceAmount> {
    let mut tools = crop_catalog
        .entries()
        .flat_map(|(_, definition)| {
            definition
                .work_steps()
                .filter_map(|work| work.required_tool)
        })
        .map(|tool| resource_catalog.key(tool).to_string())
        .collect::<Vec<_>>();
    tools.sort();
    tools.dedup();
    tools
        .into_iter()
        .map(|resource| ProceduralReviewResourceAmount {
            amount: player_stock.get(&resource).copied().unwrap_or_default(),
            resource,
        })
        .collect()
}

fn nearby_plantable_land_summary(
    manifest: &super::loaded::LoadedScenarioManifest,
    player_settlement: &super::loaded::LoadedScenarioSettlement,
    crop_catalog: &CropCatalog,
    construction_catalog: &crate::gameplay::construction::catalog::ConstructionCatalog,
    terrain_registry: &TerrainRegistry,
) -> Vec<ProceduralReviewPlantableLandCapacity> {
    let mut navigation =
        build_bootstrap_navigation_grid(manifest, construction_catalog, terrain_registry);
    for resource_node in manifest.resource_nodes.iter() {
        navigation.apply_dynamic_cells(&[resource_node.position], DynamicBlocker::ResourceNode);
    }

    let search_area =
        nearby_search_area(player_settlement.occupied_area(), manifest.dimensions.cells);
    let settlements = [Entity::PLACEHOLDER];

    let mut summaries = crop_catalog
        .entries()
        .map(|(crop_id, definition)| {
            let crop_key = crop_catalog.key(crop_id).unwrap_or("<unknown>").to_string();
            let mut unique_cells = BTreeSet::new();
            let mut valid_designations = 0_u32;
            let mut largest_designation_area = 0_u32;
            let width_limit = definition.max_field_area;
            let height_limit = definition.max_field_area;

            for width in 1..=width_limit {
                for height in 1..=height_limit {
                    let area = width.saturating_mul(height);
                    if area < definition.min_field_area || area > definition.max_field_area {
                        continue;
                    }

                    let Some(max_x) = search_area
                        .max_exclusive()
                        .x
                        .checked_sub(i32::try_from(width).unwrap_or(i32::MAX))
                    else {
                        continue;
                    };
                    let Some(max_y) = search_area
                        .max_exclusive()
                        .y
                        .checked_sub(i32::try_from(height).unwrap_or(i32::MAX))
                    else {
                        continue;
                    };

                    for y in search_area.min.y..=max_y {
                        for x in search_area.min.x..=max_x {
                            let rect = GridRect::new(x, y, width, height);
                            let validated = validate_field_placement(
                                &crate::gameplay::farming::FieldPlacementContext {
                                    crop_catalog,
                                    navigation: &navigation,
                                    settlements: &settlements,
                                    existing_fields: &[],
                                },
                                ProposedFieldPlacement {
                                    settlement: Entity::PLACEHOLDER,
                                    crop: crop_id,
                                    footprint: FieldFootprint::rectangle(rect),
                                },
                            );
                            if validated.is_ok() {
                                valid_designations = valid_designations.saturating_add(1);
                                largest_designation_area = largest_designation_area.max(area);
                                for cell in rect.iter_cells() {
                                    unique_cells.insert((cell.0.x, cell.0.y));
                                }
                            }
                        }
                    }
                }
            }

            ProceduralReviewPlantableLandCapacity {
                crop: crop_key,
                search_area: ProvenanceGridRect::from(search_area),
                valid_designations,
                plantable_cells: u32::try_from(unique_cells.len()).unwrap_or(u32::MAX),
                largest_designation_area,
            }
        })
        .collect::<Vec<_>>();
    summaries.sort_by(|left, right| left.crop.cmp(&right.crop));
    summaries
}

fn nearby_search_area(player_area: GridRect, dimensions: UVec2) -> GridRect {
    GridRect::from_min_max_exclusive(
        player_area.min - IVec2::splat(NEARBY_PLANTABLE_LAND_RADIUS_CELLS),
        player_area.max_exclusive() + IVec2::splat(NEARBY_PLANTABLE_LAND_RADIUS_CELLS),
    )
    .clamped_to(dimensions)
    .unwrap_or(player_area)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProceduralGenerationReviewDiff {
    pub left_preset_id: String,
    pub left_seed: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left_world_request: Option<ProceduralWorldRequest>,
    pub left_resolved_landscape_profile_id: Option<String>,
    pub left_generation_attempt_index: Option<u16>,
    pub left_generation_attempt_seed: Option<u64>,
    pub left_topology_families: Option<ProceduralReviewTopologyFamilies>,
    pub left_ecology_pacing: Option<ProceduralEcologyPacingDetail>,
    pub left_opening_frame: Option<ProceduralOpeningFrameDetail>,
    pub left_world_contract: Option<ProceduralWorldContractDetail>,
    pub right_preset_id: String,
    pub right_seed: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub right_world_request: Option<ProceduralWorldRequest>,
    pub right_resolved_landscape_profile_id: Option<String>,
    pub right_generation_attempt_index: Option<u16>,
    pub right_generation_attempt_seed: Option<u64>,
    pub right_topology_families: Option<ProceduralReviewTopologyFamilies>,
    pub right_ecology_pacing: Option<ProceduralEcologyPacingDetail>,
    pub right_opening_frame: Option<ProceduralOpeningFrameDetail>,
    pub right_world_contract: Option<ProceduralWorldContractDetail>,
    pub resolved_landscape_profile_changed: bool,
    pub generation_attempt_changed: bool,
    pub topology_families_changed: bool,
    pub ecology_pacing_changed: bool,
    pub opening_frame_changed: bool,
    pub world_contract_changed: bool,
    pub starter_clearing_changed: bool,
    pub player_spawn_region_changed: bool,
    pub player_settlement_area_changed: bool,
    pub generation_summary_changed: bool,
    pub only_in_left_terrain_features: Vec<String>,
    pub only_in_right_terrain_features: Vec<String>,
    pub only_in_left_resource_nodes: Vec<String>,
    pub only_in_right_resource_nodes: Vec<String>,
    pub only_in_left_wildlife_spawns: Vec<String>,
    pub only_in_right_wildlife_spawns: Vec<String>,
    pub left_novelty_metrics: ProceduralReviewNoveltyMetrics,
    pub right_novelty_metrics: ProceduralReviewNoveltyMetrics,
    pub novelty_diff: ProceduralReviewNoveltyDiffArtifact,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProceduralGenerationReviewSeedMatrixEntry {
    pub seed: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world_request: Option<ProceduralWorldRequest>,
    pub resolved_landscape_profile_id: Option<String>,
    pub generation_attempt_index: Option<u16>,
    pub generation_attempt_seed: Option<u64>,
    pub world_label: Option<String>,
    pub novelty_metrics: ProceduralReviewNoveltyMetrics,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProceduralGenerationReviewSeedMatrixPairDiff {
    pub left_seed: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left_world_request: Option<ProceduralWorldRequest>,
    pub left_resolved_landscape_profile_id: Option<String>,
    pub right_seed: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub right_world_request: Option<ProceduralWorldRequest>,
    pub right_resolved_landscape_profile_id: Option<String>,
    pub novelty_diff: ProceduralReviewNoveltyDiffArtifact,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProceduralGenerationReviewSeedMatrixUniqueness {
    pub resolved_landscape_profiles: usize,
    pub topology_bundle_signatures: usize,
    pub landmark_package_signatures: usize,
    pub resource_front_shape_signatures: usize,
    pub wildlife_habitat_shape_signatures: usize,
    pub opening_frame_identity_signatures: usize,
    pub structural_signatures: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProceduralGenerationReviewSeedMatrix {
    pub preset_id: String,
    pub seeds: Vec<u64>,
    pub start_policy_ids: Vec<String>,
    pub entries: Vec<ProceduralGenerationReviewSeedMatrixEntry>,
    pub pairwise_diffs: Vec<ProceduralGenerationReviewSeedMatrixPairDiff>,
    pub uniqueness: ProceduralGenerationReviewSeedMatrixUniqueness,
}

pub fn procedural_generation_review_snapshot(
    preset_id: &str,
    seed: u64,
) -> Result<ProceduralGenerationReviewSnapshot, ScenarioLoadError> {
    procedural_generation_review_snapshot_with_start_policy(preset_id, seed, None)
}

pub fn procedural_generation_review_snapshot_with_start_policy(
    preset_id: &str,
    seed: u64,
    start_policy_id: Option<&str>,
) -> Result<ProceduralGenerationReviewSnapshot, ScenarioLoadError> {
    let world_request = review_world_request(preset_id, seed, start_policy_id)?;
    procedural_generation_review_snapshot_for_world_request(&world_request)
}

fn procedural_generation_review_snapshot_for_world_request(
    world_request: &ProceduralWorldRequest,
) -> Result<ProceduralGenerationReviewSnapshot, ScenarioLoadError> {
    let catalogs = load_gameplay_catalogs_from_assets().map_err(|error| {
        ScenarioLoadError::CatalogLoadFailed {
            message: error.to_string().into_boxed_str(),
        }
    })?;
    let terrain_registry =
        TerrainRegistry::try_shared().map_err(|error| ScenarioLoadError::CatalogLoadFailed {
            message: format!("terrain registry: {error}").into_boxed_str(),
        })?;
    let wildlife_registry = WildlifeSpeciesRegistry::try_shared().map_err(|error| {
        ScenarioLoadError::CatalogLoadFailed {
            message: format!("wildlife registry: {error}").into_boxed_str(),
        }
    })?;
    let manifest = resolve_generated_world_manifest(world_request)?;
    let generation_provenance = manifest.generation_provenance().cloned();
    let player_spawn_region = manifest
        .spawn_regions
        .iter()
        .find(|region| region.slot == Some(SettlementSpawnSlot(0)))
        .ok_or_else(|| {
            review_error(
                world_request.world_selection_id(),
                "generated manifest missing player spawn region",
            )
        })?;
    let player_settlement =
        manifest.settlement_by_control(ScenarioSettlementControlKind::PlayerControlled);
    let topology_families = topology_family_snapshot(generation_provenance.as_ref());
    let ecology_pacing = generation_provenance
        .as_ref()
        .and_then(|provenance| provenance.resolved_details.ecology_pacing.clone());
    let opening_frame = generation_provenance
        .as_ref()
        .and_then(|provenance| provenance.resolved_details.opening_frame.clone());
    let world_contract = generation_provenance
        .as_ref()
        .and_then(|provenance| provenance.resolved_details.world_contract.clone());
    let terrain_features = terrain_feature_snapshot(&manifest, terrain_registry);
    let resource_nodes = resource_node_snapshot(
        &manifest,
        &catalogs.resource_catalog,
        &catalogs.node_catalog,
    );
    let wildlife_spawns = wildlife_snapshot(&manifest, wildlife_registry);
    let player_settlement_area = ProvenanceGridRect::from(player_settlement.occupied_area());
    let farming = farming_summary_for_manifest(
        &manifest,
        player_settlement,
        &catalogs.resource_catalog,
        &catalogs.crop_catalog,
        &catalogs.construction_catalog,
        terrain_registry,
    );
    let novelty_metrics = novelty_metrics(
        topology_families.as_ref(),
        generation_provenance
            .as_ref()
            .and_then(|provenance| provenance.resolved_details.topology.as_ref()),
        generation_provenance
            .as_ref()
            .and_then(|provenance| provenance.resolved_details.wildlife.as_ref()),
        opening_frame.as_ref(),
        &player_settlement_area,
        &resource_nodes,
    );

    Ok(ProceduralGenerationReviewSnapshot {
        preset_id: world_request.world_selection_id().to_string(),
        seed: world_request.requested_seed,
        world_request: generation_provenance
            .as_ref()
            .map(|provenance| provenance.request.world_request.clone()),
        resolved_landscape_profile_id: generation_provenance
            .as_ref()
            .map(|provenance| provenance.resolved_landscape_profile_id().to_string()),
        generation_attempt_index: generation_provenance
            .as_ref()
            .map(|provenance| provenance.attempt_index),
        generation_attempt_seed: generation_provenance
            .as_ref()
            .map(|provenance| provenance.attempt_seed),
        map_name: manifest.map_name.to_string(),
        starting_season: format!("{:?}", manifest.starting_season),
        dimensions: ProceduralReviewMapDimensions {
            width: manifest.dimensions.cells.x,
            height: manifest.dimensions.cells.y,
            cell_size: manifest.dimensions.cell_size,
        },
        starter_clearing: ProvenanceGridRect::from(manifest.starter_clearing_area),
        player_spawn_region: ProvenanceGridRect::from(player_spawn_region.area),
        player_settlement_area,
        topology_families,
        ecology_pacing,
        opening_frame,
        world_contract,
        farming,
        terrain_features,
        resource_nodes,
        wildlife_spawns,
        novelty_metrics,
        world_identity: generation_provenance
            .as_ref()
            .and_then(procedural_world_identity_summary),
        world_overview: generation_provenance
            .as_ref()
            .and_then(ProceduralGenerationProvenance::world_overview_summary),
        generation_summary: generation_provenance
            .as_ref()
            .map(ProceduralGenerationProvenance::summary),
        generation_provenance,
    })
}

pub fn procedural_generation_review_diff(
    left_preset_id: &str,
    left_seed: u64,
    right_preset_id: &str,
    right_seed: u64,
) -> Result<ProceduralGenerationReviewDiff, ScenarioLoadError> {
    procedural_generation_review_diff_with_start_policies(
        left_preset_id,
        left_seed,
        None,
        right_preset_id,
        right_seed,
        None,
    )
}

pub fn procedural_generation_review_diff_with_start_policies(
    left_preset_id: &str,
    left_seed: u64,
    left_start_policy_id: Option<&str>,
    right_preset_id: &str,
    right_seed: u64,
    right_start_policy_id: Option<&str>,
) -> Result<ProceduralGenerationReviewDiff, ScenarioLoadError> {
    let left = procedural_generation_review_snapshot_with_start_policy(
        left_preset_id,
        left_seed,
        left_start_policy_id,
    )?;
    let right = procedural_generation_review_snapshot_with_start_policy(
        right_preset_id,
        right_seed,
        right_start_policy_id,
    )?;
    let novelty_diff = novelty_diff(&left.novelty_metrics, &right.novelty_metrics);

    Ok(ProceduralGenerationReviewDiff {
        left_preset_id: left.preset_id.clone(),
        left_seed: left.seed,
        left_world_request: left.world_request.clone(),
        left_resolved_landscape_profile_id: left.resolved_landscape_profile_id.clone(),
        left_generation_attempt_index: left.generation_attempt_index,
        left_generation_attempt_seed: left.generation_attempt_seed,
        left_topology_families: left.topology_families.clone(),
        left_ecology_pacing: left.ecology_pacing.clone(),
        left_opening_frame: left.opening_frame.clone(),
        left_world_contract: left.world_contract.clone(),
        right_preset_id: right.preset_id.clone(),
        right_seed: right.seed,
        right_world_request: right.world_request.clone(),
        right_resolved_landscape_profile_id: right.resolved_landscape_profile_id.clone(),
        right_generation_attempt_index: right.generation_attempt_index,
        right_generation_attempt_seed: right.generation_attempt_seed,
        right_topology_families: right.topology_families.clone(),
        right_ecology_pacing: right.ecology_pacing.clone(),
        right_opening_frame: right.opening_frame.clone(),
        right_world_contract: right.world_contract.clone(),
        resolved_landscape_profile_changed: left.resolved_landscape_profile_id
            != right.resolved_landscape_profile_id,
        generation_attempt_changed: left.generation_attempt_index != right.generation_attempt_index
            || left.generation_attempt_seed != right.generation_attempt_seed,
        topology_families_changed: left.topology_families != right.topology_families,
        ecology_pacing_changed: left.ecology_pacing != right.ecology_pacing,
        opening_frame_changed: left.opening_frame != right.opening_frame,
        world_contract_changed: left.world_contract != right.world_contract,
        starter_clearing_changed: left.starter_clearing != right.starter_clearing,
        player_spawn_region_changed: left.player_spawn_region != right.player_spawn_region,
        player_settlement_area_changed: left.player_settlement_area != right.player_settlement_area,
        generation_summary_changed: left.generation_summary != right.generation_summary,
        only_in_left_terrain_features: difference(
            left.terrain_features
                .iter()
                .map(terrain_feature_signature)
                .collect(),
            right
                .terrain_features
                .iter()
                .map(terrain_feature_signature)
                .collect(),
        ),
        only_in_right_terrain_features: difference(
            right
                .terrain_features
                .iter()
                .map(terrain_feature_signature)
                .collect(),
            left.terrain_features
                .iter()
                .map(terrain_feature_signature)
                .collect(),
        ),
        only_in_left_resource_nodes: difference(
            left.resource_nodes
                .iter()
                .map(resource_node_signature)
                .collect(),
            right
                .resource_nodes
                .iter()
                .map(resource_node_signature)
                .collect(),
        ),
        only_in_right_resource_nodes: difference(
            right
                .resource_nodes
                .iter()
                .map(resource_node_signature)
                .collect(),
            left.resource_nodes
                .iter()
                .map(resource_node_signature)
                .collect(),
        ),
        only_in_left_wildlife_spawns: difference(
            left.wildlife_spawns
                .iter()
                .map(wildlife_signature)
                .collect(),
            right
                .wildlife_spawns
                .iter()
                .map(wildlife_signature)
                .collect(),
        ),
        only_in_right_wildlife_spawns: difference(
            right
                .wildlife_spawns
                .iter()
                .map(wildlife_signature)
                .collect(),
            left.wildlife_spawns
                .iter()
                .map(wildlife_signature)
                .collect(),
        ),
        left_novelty_metrics: left.novelty_metrics.clone(),
        right_novelty_metrics: right.novelty_metrics.clone(),
        novelty_diff,
    })
}

pub fn procedural_generation_review_seed_matrix(
    preset_id: &str,
    seeds: &[u64],
) -> Result<ProceduralGenerationReviewSeedMatrix, ScenarioLoadError> {
    procedural_generation_review_seed_matrix_with_start_policies(preset_id, seeds, &[])
}

pub fn procedural_generation_review_seed_matrix_with_start_policies(
    preset_id: &str,
    seeds: &[u64],
    start_policy_ids: &[String],
) -> Result<ProceduralGenerationReviewSeedMatrix, ScenarioLoadError> {
    if seeds.len() < 2 {
        return Err(review_error(
            preset_id,
            "procedural review seed matrix requires at least two seeds",
        ));
    }

    let selected_start_policy_ids = if start_policy_ids.is_empty() {
        vec![default_review_start_policy_id(preset_id)?]
    } else {
        start_policy_ids.to_vec()
    };
    let snapshots = selected_start_policy_ids
        .iter()
        .flat_map(|start_policy_id| {
            seeds.iter().copied().map(move |seed| {
                procedural_generation_review_snapshot_with_start_policy(
                    preset_id,
                    seed,
                    Some(start_policy_id.as_str()),
                )
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    let entries = snapshots
        .iter()
        .map(|snapshot| ProceduralGenerationReviewSeedMatrixEntry {
            seed: snapshot.seed,
            world_request: snapshot.world_request.clone(),
            resolved_landscape_profile_id: snapshot.resolved_landscape_profile_id.clone(),
            generation_attempt_index: snapshot.generation_attempt_index,
            generation_attempt_seed: snapshot.generation_attempt_seed,
            world_label: snapshot
                .world_identity
                .as_ref()
                .map(|identity| identity.world_label.clone()),
            novelty_metrics: snapshot.novelty_metrics.clone(),
        })
        .collect::<Vec<_>>();

    let mut pairwise_diffs = Vec::new();
    for (left_index, left) in snapshots.iter().enumerate() {
        for right in snapshots.iter().skip(left_index + 1) {
            pairwise_diffs.push(ProceduralGenerationReviewSeedMatrixPairDiff {
                left_seed: left.seed,
                left_world_request: left.world_request.clone(),
                left_resolved_landscape_profile_id: left.resolved_landscape_profile_id.clone(),
                right_seed: right.seed,
                right_world_request: right.world_request.clone(),
                right_resolved_landscape_profile_id: right.resolved_landscape_profile_id.clone(),
                novelty_diff: novelty_diff(&left.novelty_metrics, &right.novelty_metrics),
            });
        }
    }

    Ok(ProceduralGenerationReviewSeedMatrix {
        preset_id: preset_id.to_string(),
        seeds: seeds.to_vec(),
        start_policy_ids: selected_start_policy_ids,
        entries,
        pairwise_diffs,
        uniqueness: ProceduralGenerationReviewSeedMatrixUniqueness {
            resolved_landscape_profiles: unique_count(
                snapshots
                    .iter()
                    .filter_map(|snapshot| snapshot.resolved_landscape_profile_id.as_deref()),
            ),
            topology_bundle_signatures: unique_count(
                snapshots
                    .iter()
                    .map(|snapshot| snapshot.novelty_metrics.topology_bundle.signature.as_str()),
            ),
            landmark_package_signatures: unique_count(
                snapshots
                    .iter()
                    .map(|snapshot| snapshot.novelty_metrics.landmark_package.signature.as_str()),
            ),
            resource_front_shape_signatures: unique_count(snapshots.iter().map(|snapshot| {
                snapshot
                    .novelty_metrics
                    .resource_front_shape
                    .signature
                    .as_str()
            })),
            wildlife_habitat_shape_signatures: unique_count(snapshots.iter().map(|snapshot| {
                snapshot
                    .novelty_metrics
                    .wildlife_habitat_shape
                    .signature
                    .as_str()
            })),
            opening_frame_identity_signatures: unique_count(snapshots.iter().map(|snapshot| {
                snapshot
                    .novelty_metrics
                    .opening_frame_identity
                    .signature
                    .as_str()
            })),
            structural_signatures: unique_count(
                snapshots
                    .iter()
                    .map(|snapshot| snapshot.novelty_metrics.structural_signature.as_str()),
            ),
        },
    })
}

fn review_world_request(
    preset_id: &str,
    seed: u64,
    start_policy_id: Option<&str>,
) -> Result<ProceduralWorldRequest, ScenarioLoadError> {
    let preset_registry = ProceduralStartPresetRegistry::try_shared().map_err(|error| {
        ScenarioLoadError::CatalogLoadFailed {
            message: format!("procedural start preset registry: {error}").into_boxed_str(),
        }
    })?;
    let preset = preset_registry
        .preset(preset_id)
        .ok_or_else(|| review_error(preset_id, "unknown procedural preset id"))?;
    match start_policy_id {
        Some(start_policy_id) => {
            let start_policy_registry =
                ProceduralStartPolicyRegistry::try_shared().map_err(|error| {
                    ScenarioLoadError::CatalogLoadFailed {
                        message: format!("procedural start policy registry: {error}")
                            .into_boxed_str(),
                    }
                })?;
            let start_policy = start_policy_registry
                .policy(start_policy_id)
                .ok_or_else(|| review_error(preset_id, "unknown procedural start policy id"))?;
            Ok(preset.world_request_with_start_policy(seed, start_policy))
        }
        None => Ok(preset.world_request(seed)),
    }
}

fn default_review_start_policy_id(preset_id: &str) -> Result<String, ScenarioLoadError> {
    let preset_registry = ProceduralStartPresetRegistry::try_shared().map_err(|error| {
        ScenarioLoadError::CatalogLoadFailed {
            message: format!("procedural start preset registry: {error}").into_boxed_str(),
        }
    })?;
    let preset = preset_registry
        .preset(preset_id)
        .ok_or_else(|| review_error(preset_id, "unknown procedural preset id"))?;
    Ok(preset.start_policy().id().to_string())
}

fn novelty_metrics(
    topology_families: Option<&ProceduralReviewTopologyFamilies>,
    topology_detail: Option<&ProceduralTopologyDetail>,
    wildlife_detail: Option<&ProceduralWildlifeDetail>,
    opening_frame: Option<&ProceduralOpeningFrameDetail>,
    player_settlement_area: &ProvenanceGridRect,
    resource_nodes: &[ProceduralReviewResourceNode],
) -> ProceduralReviewNoveltyMetrics {
    let topology_bundle = topology_bundle_metric(topology_families, topology_detail);
    let landmark_package = landmark_package_metric(topology_detail, player_settlement_area);
    let resource_front_shape = resource_front_shape_metric(resource_nodes, player_settlement_area);
    let wildlife_habitat_shape =
        wildlife_habitat_shape_metric(wildlife_detail, player_settlement_area);
    let opening_frame_identity =
        opening_frame_identity_metric(opening_frame, player_settlement_area);
    let structural_signature = [
        topology_bundle.signature.as_str(),
        landmark_package.signature.as_str(),
        resource_front_shape.signature.as_str(),
        wildlife_habitat_shape.signature.as_str(),
        opening_frame_identity.signature.as_str(),
    ]
    .join(" || ");

    ProceduralReviewNoveltyMetrics {
        topology_bundle,
        landmark_package,
        resource_front_shape,
        wildlife_habitat_shape,
        opening_frame_identity,
        structural_signature,
    }
}

fn topology_bundle_metric(
    topology_families: Option<&ProceduralReviewTopologyFamilies>,
    topology_detail: Option<&ProceduralTopologyDetail>,
) -> ProceduralReviewNoveltyMetric {
    let Some(families) = topology_families else {
        return novelty_metric("none", "No topology bundle detail");
    };
    let starter_variant = topology_detail
        .map(|detail| detail.starter_clearing_variant_id.as_ref())
        .unwrap_or("none");
    let watercourse_archetype = topology_detail
        .map(|detail| detail.watercourse_archetype_id.as_ref())
        .unwrap_or("none");
    let signature = format!(
        "bundle={} source={} policy={} archetype={} families=[{}] watercourse={} watercourse_archetype={} clearing={}/{} corridor={} opening_anchor_policy={}",
        families.topology_bundle_id,
        families.topology_bundle_source_id,
        families.topology_bundle_policy_id,
        families.landscape_archetype_id,
        families.topology_family_ids.join(", "),
        families.watercourse_family_id,
        watercourse_archetype,
        families.starter_clearing_family_id,
        starter_variant,
        families.traversal_corridor_family_id,
        families.opening_anchor_policy_id
    );
    let summary = format!(
        "{} via {} with {} / {} / {}",
        families.topology_bundle_id,
        families.landscape_archetype_id,
        families.watercourse_family_id,
        starter_variant,
        families.traversal_corridor_family_id
    );

    ProceduralReviewNoveltyMetric { signature, summary }
}

fn landmark_package_metric(
    topology_detail: Option<&ProceduralTopologyDetail>,
    player_settlement_area: &ProvenanceGridRect,
) -> ProceduralReviewNoveltyMetric {
    let Some(topology_detail) = topology_detail else {
        return novelty_metric("none", "No landmark package detail");
    };
    let signature = topology_detail
        .landmark_families
        .iter()
        .map(|family| {
            let mut region_signatures = family
                .regions
                .iter()
                .map(|region| relative_rect_signature(&region.footprint, player_settlement_area))
                .collect::<Vec<_>>();
            region_signatures.sort_unstable();
            let mut anchor_signatures = family
                .anchors
                .iter()
                .map(|anchor| {
                    format!(
                        "{}@{}",
                        anchor.role,
                        relative_point_signature(&anchor.position, player_settlement_area)
                    )
                })
                .collect::<Vec<_>>();
            anchor_signatures.sort_unstable();
            format!(
                "{}:{} regions=[{}] anchors=[{}]",
                family.family_id,
                family.archetype_id,
                region_signatures.join(", "),
                anchor_signatures.join(", ")
            )
        })
        .collect::<Vec<_>>()
        .join(" | ");
    let summary = topology_detail
        .landmark_families
        .iter()
        .map(|family| {
            format!(
                "{} ({} regions, {} anchors)",
                family.family_id,
                family.regions.len(),
                family.anchors.len()
            )
        })
        .collect::<Vec<_>>()
        .join("; ");

    ProceduralReviewNoveltyMetric { signature, summary }
}

fn resource_front_shape_metric(
    resource_nodes: &[ProceduralReviewResourceNode],
    player_settlement_area: &ProvenanceGridRect,
) -> ProceduralReviewNoveltyMetric {
    if resource_nodes.is_empty() {
        return novelty_metric("none", "No resource front detail");
    }

    let mut nodes_by_kind = BTreeMap::<String, Vec<&ProceduralReviewResourceNode>>::new();
    for node in resource_nodes {
        nodes_by_kind
            .entry(node.kind.clone())
            .or_default()
            .push(node);
    }

    let signature = nodes_by_kind
        .iter()
        .map(|(kind, nodes)| {
            let mut relative_points = nodes
                .iter()
                .map(|node| relative_point_signature(&node.position, player_settlement_area))
                .collect::<Vec<_>>();
            relative_points.sort_unstable();
            format!(
                "{}#{} span={} points=[{}]",
                kind,
                nodes.len(),
                relative_point_span_signature(nodes, player_settlement_area),
                relative_points.join(", ")
            )
        })
        .collect::<Vec<_>>()
        .join(" | ");
    let summary = nodes_by_kind
        .iter()
        .map(|(kind, nodes)| {
            format!(
                "{} x{} span={}",
                kind,
                nodes.len(),
                relative_point_span_signature(nodes, player_settlement_area)
            )
        })
        .collect::<Vec<_>>()
        .join("; ");

    ProceduralReviewNoveltyMetric { signature, summary }
}

fn wildlife_habitat_shape_metric(
    wildlife_detail: Option<&ProceduralWildlifeDetail>,
    player_settlement_area: &ProvenanceGridRect,
) -> ProceduralReviewNoveltyMetric {
    let Some(wildlife_detail) = wildlife_detail else {
        return novelty_metric("none", "No wildlife habitat detail");
    };

    let signature = wildlife_detail
        .habitats
        .iter()
        .map(|habitat| {
            let species = habitat
                .species
                .iter()
                .map(|species| format!("{}x{}", species.label, species.spawn_count))
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "{}:{} habitat={} lane={} water={} species=[{}]",
                habitat.family_id,
                habitat.species_mix_id,
                relative_rect_signature(&habitat.habitat_area, player_settlement_area),
                relative_rect_signature(&habitat.spawn_lane, player_settlement_area),
                relative_rect_signature(&habitat.water_access, player_settlement_area),
                species
            )
        })
        .collect::<Vec<_>>()
        .join(" | ");
    let summary = wildlife_detail
        .habitats
        .iter()
        .map(|habitat| {
            format!(
                "{}:{} habitat={}",
                habitat.family_id,
                habitat.species_mix_id,
                relative_rect_signature(&habitat.habitat_area, player_settlement_area)
            )
        })
        .collect::<Vec<_>>()
        .join("; ");

    ProceduralReviewNoveltyMetric { signature, summary }
}

fn opening_frame_identity_metric(
    opening_frame: Option<&ProceduralOpeningFrameDetail>,
    player_settlement_area: &ProvenanceGridRect,
) -> ProceduralReviewNoveltyMetric {
    let Some(opening_frame) = opening_frame else {
        return novelty_metric("none", "No opening frame detail");
    };
    let signature = format!(
        "{}:[{}]",
        opening_frame.frame_policy_id,
        opening_frame
            .focus_anchors
            .iter()
            .map(|anchor| {
                format!(
                    "{}:{}@{}",
                    anchor.role,
                    anchor.name,
                    relative_point_signature(&anchor.position, player_settlement_area)
                )
            })
            .collect::<Vec<_>>()
            .join(", ")
    );
    let summary = format!(
        "{} [{}]",
        opening_frame.frame_policy_id,
        opening_frame
            .focus_anchors
            .iter()
            .map(|anchor| anchor.role.as_ref())
            .collect::<Vec<_>>()
            .join(", ")
    );

    ProceduralReviewNoveltyMetric { signature, summary }
}

fn novelty_diff(
    left: &ProceduralReviewNoveltyMetrics,
    right: &ProceduralReviewNoveltyMetrics,
) -> ProceduralReviewNoveltyDiffArtifact {
    let metrics = [
        novelty_metric_diff(
            "topology_bundle",
            &left.topology_bundle,
            &right.topology_bundle,
        ),
        novelty_metric_diff(
            "landmark_package",
            &left.landmark_package,
            &right.landmark_package,
        ),
        novelty_metric_diff(
            "resource_front_shape",
            &left.resource_front_shape,
            &right.resource_front_shape,
        ),
        novelty_metric_diff(
            "wildlife_habitat_shape",
            &left.wildlife_habitat_shape,
            &right.wildlife_habitat_shape,
        ),
        novelty_metric_diff(
            "opening_frame_identity",
            &left.opening_frame_identity,
            &right.opening_frame_identity,
        ),
    ];
    let changed_metrics = metrics
        .iter()
        .filter(|metric| metric.changed)
        .map(|metric| metric.metric_id.clone())
        .collect::<Vec<_>>();
    let unchanged_metrics = metrics
        .iter()
        .filter(|metric| !metric.changed)
        .map(|metric| metric.metric_id.clone())
        .collect::<Vec<_>>();
    let structural_signature_changed = left.structural_signature != right.structural_signature;
    let summary = if changed_metrics.is_empty() {
        String::from("No novelty metrics changed")
    } else {
        format!("Changed novelty metrics: {}", changed_metrics.join(", "))
    };

    ProceduralReviewNoveltyDiffArtifact {
        changed_metrics,
        unchanged_metrics,
        metrics: metrics.into_iter().collect(),
        structural_signature_changed,
        summary,
    }
}

fn novelty_metric_diff(
    metric_id: &str,
    left: &ProceduralReviewNoveltyMetric,
    right: &ProceduralReviewNoveltyMetric,
) -> ProceduralReviewNoveltyMetricDiff {
    ProceduralReviewNoveltyMetricDiff {
        metric_id: metric_id.to_string(),
        changed: left.signature != right.signature,
        left_signature: left.signature.clone(),
        right_signature: right.signature.clone(),
        left_summary: left.summary.clone(),
        right_summary: right.summary.clone(),
    }
}

fn novelty_metric(
    signature: impl Into<String>,
    summary: impl Into<String>,
) -> ProceduralReviewNoveltyMetric {
    ProceduralReviewNoveltyMetric {
        signature: signature.into(),
        summary: summary.into(),
    }
}

fn relative_rect_signature(
    rect: &ProvenanceGridRect,
    player_settlement_area: &ProvenanceGridRect,
) -> String {
    format!(
        "{},{} {}x{}",
        rect.x - player_settlement_area.x,
        rect.y - player_settlement_area.y,
        rect.width,
        rect.height
    )
}

fn relative_point_signature(
    position: &ProvenanceGridPosition,
    player_settlement_area: &ProvenanceGridRect,
) -> String {
    format!(
        "{},{}",
        position.x - player_settlement_area.x,
        position.y - player_settlement_area.y
    )
}

fn relative_point_span_signature(
    nodes: &[&ProceduralReviewResourceNode],
    player_settlement_area: &ProvenanceGridRect,
) -> String {
    let min_x = nodes
        .iter()
        .map(|node| node.position.x)
        .min()
        .unwrap_or(player_settlement_area.x);
    let max_x = nodes
        .iter()
        .map(|node| node.position.x)
        .max()
        .unwrap_or(player_settlement_area.x);
    let min_y = nodes
        .iter()
        .map(|node| node.position.y)
        .min()
        .unwrap_or(player_settlement_area.y);
    let max_y = nodes
        .iter()
        .map(|node| node.position.y)
        .max()
        .unwrap_or(player_settlement_area.y);
    format!(
        "{}..{} x {}..{}",
        min_x - player_settlement_area.x,
        max_x - player_settlement_area.x,
        min_y - player_settlement_area.y,
        max_y - player_settlement_area.y
    )
}

fn unique_count<'a>(values: impl IntoIterator<Item = &'a str>) -> usize {
    values.into_iter().collect::<BTreeSet<_>>().len()
}

fn review_error(preset_id: &str, reason: &str) -> ScenarioLoadError {
    ScenarioLoadError::InvalidDefinition {
        scenario_id: preset_id.into(),
        path: format!("procedural review `{preset_id}`").into(),
        reason: reason.into(),
    }
}

fn topology_family_snapshot(
    generation_provenance: Option<&ProceduralGenerationProvenance>,
) -> Option<ProceduralReviewTopologyFamilies> {
    let topology = generation_provenance?.resolved_details.topology.as_ref()?;
    let mut landmark_family_ids = topology
        .landmark_families
        .iter()
        .map(|family| family.family_id.to_string())
        .collect::<Vec<_>>();
    landmark_family_ids.sort_unstable();

    Some(ProceduralReviewTopologyFamilies {
        landscape_archetype_id: topology.landscape_archetype_id.to_string(),
        topology_bundle_id: topology.topology_bundle_id.to_string(),
        topology_bundle_source_id: topology.topology_bundle_source_id.to_string(),
        topology_bundle_policy_id: topology.topology_bundle_policy_id.to_string(),
        topology_family_ids: topology
            .topology_family_ids
            .iter()
            .map(|family_id| family_id.to_string())
            .collect(),
        watercourse_family_id: topology.watercourse_family_id.to_string(),
        starter_clearing_family_id: topology.starter_clearing_family_id.to_string(),
        traversal_corridor_family_id: topology.traversal_corridor_family_id.to_string(),
        opening_anchor_policy_id: topology.opening_anchor_policy_id.to_string(),
        landmark_family_ids,
    })
}

fn terrain_feature_snapshot(
    manifest: &super::loaded::LoadedScenarioManifest,
    terrain_registry: &TerrainRegistry,
) -> Vec<ProceduralReviewTerrainFeature> {
    let mut terrain_features = manifest
        .terrain_features
        .iter()
        .map(|feature| ProceduralReviewTerrainFeature {
            name: feature.name.to_string(),
            kind: terrain_registry.display_key(feature.kind),
            footprint: ProvenanceGridRect::from(feature.footprint),
            resource_stand: feature.resource_stand.as_ref().map(|stand| {
                ProceduralReviewTerrainFeatureResourceStand {
                    node_id: stand.node_id.to_string(),
                    layout: stand.layout.as_ref().to_string(),
                    initial_amount_per_node: stand.initial_amount_per_node,
                    recovery: stand.recovery.as_ref().map(|recovery| {
                        ProceduralReviewTerrainFeatureRecovery {
                            stand_family_id: recovery.stand_family_id.to_string(),
                            target_density_per_100_cells: recovery.target_density_per_100_cells,
                            regeneration_bias: recovery.regeneration_bias.as_ref().to_string(),
                        }
                    }),
                }
            }),
        })
        .collect::<Vec<_>>();
    terrain_features.sort_unstable_by(|left, right| {
        left.name
            .cmp(&right.name)
            .then_with(|| left.kind.cmp(&right.kind))
            .then_with(|| left.footprint.y.cmp(&right.footprint.y))
            .then_with(|| left.footprint.x.cmp(&right.footprint.x))
    });
    terrain_features
}

fn resource_node_snapshot(
    manifest: &super::loaded::LoadedScenarioManifest,
    resource_catalog: &ResourceCatalog,
    node_catalog: &NodeCatalog,
) -> Vec<ProceduralReviewResourceNode> {
    let mut resource_nodes = manifest
        .resource_nodes
        .iter()
        .map(|node| {
            let mut facets = node
                .facet_templates
                .iter()
                .map(|facet| ProceduralReviewResourceFacet {
                    resource: resource_catalog.display_key(facet.stock.resource),
                    remaining: facet.stock.remaining,
                })
                .collect::<Vec<_>>();
            facets.sort_unstable_by(|left, right| left.resource.cmp(&right.resource));
            ProceduralReviewResourceNode {
                kind: node_catalog
                    .try_key(node.kind)
                    .map(str::to_string)
                    .unwrap_or_else(|| node_catalog.display_label(node.kind)),
                position: ProvenanceGridPosition::from(node.position),
                facets,
            }
        })
        .collect::<Vec<_>>();
    resource_nodes.sort_unstable_by(|left, right| {
        left.kind
            .cmp(&right.kind)
            .then_with(|| left.position.y.cmp(&right.position.y))
            .then_with(|| left.position.x.cmp(&right.position.x))
    });
    resource_nodes
}

fn wildlife_snapshot(
    manifest: &super::loaded::LoadedScenarioManifest,
    wildlife_registry: &WildlifeSpeciesRegistry,
) -> Vec<ProceduralReviewWildlifeSpawn> {
    let mut wildlife_spawns = manifest
        .wildlife_spawns
        .iter()
        .map(|spawn| ProceduralReviewWildlifeSpawn {
            species: wildlife_registry.label(spawn.species).to_string(),
            position: ProvenanceGridPosition::from(spawn.position),
            habitat: ProvenanceGridRect::from(spawn.habitat),
            water_access: ProvenanceGridRect::from(spawn.water_access),
        })
        .collect::<Vec<_>>();
    wildlife_spawns.sort_unstable_by(|left, right| {
        left.position
            .y
            .cmp(&right.position.y)
            .then_with(|| left.position.x.cmp(&right.position.x))
            .then_with(|| left.species.cmp(&right.species))
    });
    wildlife_spawns
}

fn terrain_feature_signature(feature: &ProceduralReviewTerrainFeature) -> String {
    let resource_stand = feature.resource_stand.as_ref().map_or_else(
        || String::from("none"),
        |stand| {
            let recovery = stand.recovery.as_ref().map_or_else(
                || String::from("none"),
                |recovery| {
                    format!(
                        "{}:{}:{}",
                        recovery.stand_family_id,
                        recovery.target_density_per_100_cells,
                        recovery.regeneration_bias
                    )
                },
            );
            format!(
                "{}:{}:{}:{}",
                stand.node_id, stand.layout, stand.initial_amount_per_node, recovery
            )
        },
    );
    format!(
        "{}:{}@{},{} {}x{} stand={}",
        feature.name,
        feature.kind,
        feature.footprint.x,
        feature.footprint.y,
        feature.footprint.width,
        feature.footprint.height,
        resource_stand
    )
}

fn rect_signature(rect: &ProvenanceGridRect) -> String {
    format!("{},{} {}x{}", rect.x, rect.y, rect.width, rect.height)
}

fn resource_node_signature(node: &ProceduralReviewResourceNode) -> String {
    format!(
        "{}@{},{} [{}]",
        node.kind,
        node.position.x,
        node.position.y,
        node.facets
            .iter()
            .map(|facet| format!("{}={}", facet.resource, facet.remaining))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

fn wildlife_signature(spawn: &ProceduralReviewWildlifeSpawn) -> String {
    format!(
        "{}@{},{}",
        spawn.species, spawn.position.x, spawn.position.y
    )
}

fn difference(left: BTreeSet<String>, right: BTreeSet<String>) -> Vec<String> {
    left.difference(&right).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::world::preset_ids;

    #[test]
    fn review_snapshot_captures_provenance_resources_and_wildlife() {
        let snapshot = procedural_generation_review_snapshot(preset_ids::BOUNDED_V1, 0)
            .expect("review snapshot should resolve");

        assert_eq!(snapshot.preset_id, preset_ids::BOUNDED_V1);
        assert_eq!(snapshot.seed, 0);
        assert!(snapshot.world_request.as_ref().is_some_and(|request| {
            request.world.selection_id.as_ref() == preset_ids::BOUNDED_V1
                && request.start_policy.policy_id.as_ref() == "seeded_camp_v1"
        }));
        assert_eq!(
            snapshot.resolved_landscape_profile_id.as_deref(),
            Some("rich_bounded_v1")
        );
        assert_eq!(snapshot.generation_attempt_index, Some(0));
        assert_eq!(snapshot.generation_attempt_seed, Some(0));
        assert!(
            snapshot
                .topology_families
                .as_ref()
                .is_some_and(|families| !families.landmark_family_ids.is_empty())
        );
        assert!(
            snapshot
                .opening_frame
                .as_ref()
                .is_some_and(|opening_frame| !opening_frame.focus_anchors.is_empty())
        );
        assert!(snapshot.world_contract.as_ref().is_some_and(|contract| {
            !contract.regions.is_empty()
                && !contract.region_connections.is_empty()
                && !contract.points_of_interest.is_empty()
                && contract
                    .points_of_interest
                    .iter()
                    .any(|point| point.kind.as_ref() == "neutral_landmark")
                && contract.settlement_candidates.iter().any(|candidate| {
                    !candidate.selected_start
                        && candidate.control.as_ref() == "AiControlled"
                        && candidate.bootstrap_policy.as_ref().is_some_and(|policy| {
                            policy.policy_id.as_ref() == "blank_start_v1"
                                && policy.role.as_ref() == "frontier_outpost"
                        })
                })
                && contract.settlement_candidates.iter().any(|candidate| {
                    candidate.selected_start
                        && candidate.bootstrap_policy.as_ref().is_some_and(|policy| {
                            policy.policy_id.as_ref() == "seeded_camp_v1"
                                && policy.role.as_ref() == "primary_settlement"
                        })
                })
        }));
        assert!(snapshot.ecology_pacing.as_ref().is_some_and(|ecology| {
            ecology
                .pacing_knob_ids
                .iter()
                .any(|id| id.as_ref() == "balanced_seeded_camp_opening_v1")
                && ecology.guardrails.nearby_food_amount >= 20
        }));
        assert!(!snapshot.terrain_features.is_empty());
        assert!(snapshot.terrain_features.iter().any(|feature| {
            feature.resource_stand.as_ref().is_some_and(|stand| {
                stand.recovery.as_ref().is_some_and(|recovery| {
                    !recovery.stand_family_id.is_empty()
                        && recovery.target_density_per_100_cells > 0
                })
            })
        }));
        assert!(!snapshot.resource_nodes.is_empty());
        assert!(!snapshot.wildlife_spawns.is_empty());
        assert!(
            snapshot
                .novelty_metrics
                .topology_bundle
                .signature
                .contains("bundle=rich_bounded_v1::")
        );
        assert!(
            snapshot
                .novelty_metrics
                .wildlife_habitat_shape
                .summary
                .contains("forest_edge_browse_v1")
        );
        assert!(
            snapshot
                .world_identity
                .as_ref()
                .is_some_and(|identity| identity.world_label == "Rich bounded landscape (v1)")
        );
        assert!(snapshot.generation_summary.as_ref().is_some_and(|summary| {
            summary.contains("resolved_world=rich_bounded_v1")
                && summary.contains("resolved_landscape_profile=rich_bounded_v1")
                && summary.contains("resolved=[")
                && summary.contains("corridors=[opening_access:opening_basin->outer_resource_front")
                && summary.contains("opening_frame[policy=topology-anchor-opening-frame-v1")
                && summary.contains("frontier_forage_front")
                && summary.contains("frontier_barley_front")
        }));
    }

    #[test]
    fn review_diff_highlights_seed_changes() {
        let diff = procedural_generation_review_diff(
            preset_ids::BOUNDED_V1,
            42,
            preset_ids::BOUNDED_V1,
            256,
        )
        .expect("review diff should resolve");

        assert!(
            diff.left_resolved_landscape_profile_id.is_some(),
            "review diffs should report the left resolved landscape profile"
        );
        assert!(
            diff.right_resolved_landscape_profile_id.is_some(),
            "review diffs should report the right resolved landscape profile"
        );
        assert!(
            diff.resolved_landscape_profile_changed
                || diff.left_resolved_landscape_profile_id
                    == diff.right_resolved_landscape_profile_id
        );
        assert!(
            diff.player_spawn_region_changed
                || diff.player_settlement_area_changed
                || !diff.only_in_left_resource_nodes.is_empty()
                || !diff.only_in_left_wildlife_spawns.is_empty()
        );
        assert!(
            diff.topology_families_changed
                || diff.ecology_pacing_changed
                || diff.opening_frame_changed
                || diff.generation_summary_changed
        );
        assert!(diff.novelty_diff.structural_signature_changed);
        assert!(!diff.novelty_diff.changed_metrics.is_empty());
    }

    #[test]
    fn review_seed_matrix_counts_metric_uniqueness_across_representative_sweep() {
        let matrix = procedural_generation_review_seed_matrix(
            preset_ids::BOUNDED_V1,
            &[0, 1, 7, 19, 42, 256],
        )
        .expect("review seed matrix should resolve");

        assert!(matrix.uniqueness.resolved_landscape_profiles > 1);
        assert!(matrix.uniqueness.topology_bundle_signatures > 1);
        assert!(matrix.uniqueness.landmark_package_signatures > 1);
        assert!(matrix.uniqueness.resource_front_shape_signatures > 1);
        assert!(matrix.uniqueness.wildlife_habitat_shape_signatures > 1);
        assert!(matrix.uniqueness.opening_frame_identity_signatures > 1);
        assert!(matrix.uniqueness.structural_signatures > 1);
        assert!(matrix.pairwise_diffs.iter().any(|pair| {
            pair.novelty_diff.changed_metrics.len() >= 3
                && pair.novelty_diff.structural_signature_changed
        }));
    }
}
