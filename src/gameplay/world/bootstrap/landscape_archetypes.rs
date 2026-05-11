use std::str::FromStr;

use bevy::asset::{AssetPlugin, io::file::FileAssetReader};
use serde::Deserialize;
use strum::IntoEnumIterator;

use super::assets::ScenarioLoadError;
use super::layout::{
    GeneratedLayoutFamilyRole, GeneratedMacroLayout, GeneratedResourceBandKind,
    GeneratedWildlifeLaneRule, RectInsets, require_generated_layout_family_role,
};
use super::provenance::stable_seed_hash;
use super::spec::{ForestStandRegenerationBias, TerrainFeatureResourceStandLayoutKind};
use crate::gameplay::catalog::load_gameplay_catalogs_from_assets;
use crate::gameplay::economy::NodeCatalog;
use crate::gameplay::world::{
    GridPosition, GridRect, MapDimensions, WildlifeSpeciesId, WildlifeSpeciesRegistry,
};
use crate::prelude::*;

pub const PROCEDURAL_LANDSCAPE_ARCHETYPE_ASSET_DIR: &str =
    "data/world/procedural_landscape_archetypes";

#[derive(Resource, Clone)]
pub struct ProceduralLandscapeArchetypeRegistry {
    archetypes: BTreeMap<Box<str>, ProceduralLandscapeArchetype>,
    #[cfg_attr(not(test), allow(dead_code))]
    ordered_ids: Box<[Box<str>]>,
}

impl ProceduralLandscapeArchetypeRegistry {
    pub fn shared() -> &'static Self {
        Self::try_shared().unwrap_or_else(|error| {
            panic!("failed to load procedural landscape archetypes: {error}")
        })
    }

    pub fn try_shared() -> Result<&'static Self, &'static ScenarioLoadError> {
        static REGISTRY: OnceLock<Result<ProceduralLandscapeArchetypeRegistry, ScenarioLoadError>> =
            OnceLock::new();
        REGISTRY.get_or_init(Self::load_from_assets).as_ref()
    }

    pub fn load_from_assets() -> Result<Self, ScenarioLoadError> {
        let catalogs = load_gameplay_catalogs_from_assets().map_err(|error| {
            ScenarioLoadError::CatalogLoadFailed {
                message: error.to_string().into_boxed_str(),
            }
        })?;
        let wildlife_registry = WildlifeSpeciesRegistry::try_shared().map_err(|error| {
            ScenarioLoadError::CatalogLoadFailed {
                message: format!("wildlife species registry: {error}").into_boxed_str(),
            }
        })?;
        let directory = landscape_archetype_asset_directory();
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

        let mut archetypes = BTreeMap::new();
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
            let asset: ProceduralLandscapeArchetypeAsset =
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

            let archetype = asset.into_archetype(
                path_string.as_ref(),
                &catalogs.node_catalog,
                wildlife_registry,
            )?;
            let archetype_id = archetype.id().to_string();
            seen_ids.insert(archetype_id.clone(), path_string);
            ordered_ids.push(Box::<str>::from(archetype_id.as_str()));
            archetypes.insert(Box::<str>::from(archetype_id.as_str()), archetype);
        }

        if archetypes.is_empty() {
            return Err(
                ScenarioLoadError::NoProceduralLandscapeArchetypeAssetsFound {
                    path: directory.display().to_string().into_boxed_str(),
                },
            );
        }

        Ok(Self {
            archetypes,
            ordered_ids: ordered_ids.into_boxed_slice(),
        })
    }

    pub fn contains(&self, archetype_id: &str) -> bool {
        self.archetypes.contains_key(archetype_id)
    }

    pub fn archetype(&self, archetype_id: &str) -> Option<&ProceduralLandscapeArchetype> {
        self.archetypes.get(archetype_id)
    }

    #[cfg(test)]
    pub fn ordered_ids(&self) -> impl Iterator<Item = &str> + '_ {
        self.ordered_ids.iter().map(|id| id.as_ref())
    }

    #[cfg(test)]
    pub fn from_archetypes_for_tests(archetypes: Vec<ProceduralLandscapeArchetype>) -> Self {
        let ordered_ids = archetypes
            .iter()
            .map(|archetype| Box::<str>::from(archetype.id()))
            .collect::<Vec<_>>()
            .into_boxed_slice();
        let archetypes = archetypes
            .into_iter()
            .map(|archetype| (Box::<str>::from(archetype.id()), archetype))
            .collect();
        Self {
            archetypes,
            ordered_ids,
        }
    }
}

impl Default for ProceduralLandscapeArchetypeRegistry {
    fn default() -> Self {
        Self::shared().clone()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProceduralForestStandTuning {
    pub node_id: Box<str>,
    pub layout: TerrainFeatureResourceStandLayoutKind,
    pub initial_amount_per_node: u32,
    pub recovery: ProceduralForestRecoveryMetadata,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProceduralForestRecoveryMetadata {
    pub stand_family_id: Box<str>,
    pub target_density_per_100_cells: u16,
    pub regeneration_bias: ForestStandRegenerationBias,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProceduralTerrainTuning {
    pub forest_stand: ProceduralForestStandTuning,
    pub boundary_thickness: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProceduralStarterClearingPolicy {
    pub family_id: Box<str>,
    pub player_spawn_region_insets: RectInsets,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProceduralFoodClusterPolicy {
    pub cluster_count: u8,
    pub spread: u32,
    pub redundancy: u8,
}

impl ProceduralFoodClusterPolicy {
    pub fn cluster_count(self) -> usize {
        usize::from(self.cluster_count)
    }

    pub fn minimum_accessible_nodes(self) -> usize {
        usize::from(self.redundancy) + 1
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProceduralMaterialExpeditionPolicy {
    pub primary_destination_count: u8,
    pub follow_up_destination_count: u8,
}

impl ProceduralMaterialExpeditionPolicy {
    pub fn primary_destination_count(self) -> usize {
        usize::from(self.primary_destination_count)
    }

    pub fn follow_up_destination_count(self) -> usize {
        usize::from(self.follow_up_destination_count)
    }

    pub fn minimum_accessible_nodes(self) -> usize {
        self.primary_destination_count() + self.follow_up_destination_count()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProceduralLandscapeTopology {
    pub watercourse_family_id: Box<str>,
    pub starter_clearing: ProceduralStarterClearingPolicy,
    pub traversal_corridor_family_id: Box<str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProceduralResourceBand {
    pub kind: GeneratedResourceBandKind,
    pub family_id: Box<str>,
    node_id: Box<str>,
    pub amount_per_node: u32,
    food_cluster: Option<ProceduralFoodClusterPolicy>,
    material_expedition: Option<ProceduralMaterialExpeditionPolicy>,
}

impl ProceduralResourceBand {
    pub fn family_id(&self) -> &str {
        &self.family_id
    }

    pub fn node_id(&self) -> &str {
        &self.node_id
    }

    pub fn generated_positions(&self, layout: &GeneratedMacroLayout) -> Box<[GridPosition]> {
        layout
            .resource_band(self.kind)
            .unwrap_or_else(|| {
                panic!(
                    "macro-layout should provide generated positions for {:?}",
                    self.kind
                )
            })
            .positions
            .clone()
    }

    pub fn with_amount_per_node(&self, amount_per_node: u32) -> Self {
        Self {
            amount_per_node,
            ..self.clone()
        }
    }

    pub fn food_cluster_policy(&self) -> Option<ProceduralFoodClusterPolicy> {
        self.food_cluster
    }

    pub fn material_expedition_policy(&self) -> Option<ProceduralMaterialExpeditionPolicy> {
        self.material_expedition
    }

    pub fn minimum_accessible_nodes(&self) -> usize {
        if let Some(food_cluster) = self.food_cluster {
            food_cluster.minimum_accessible_nodes()
        } else if let Some(material_expedition) = self.material_expedition {
            material_expedition.minimum_accessible_nodes()
        } else {
            1
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProceduralLandscapeMetadata {
    pub biome: Box<str>,
    pub climate: Box<str>,
    pub tags: Box<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProceduralWildlifeTuning {
    pub habitat_families: Box<[ProceduralWildlifeHabitatFamilyTuning]>,
}

impl ProceduralWildlifeTuning {
    pub fn habitat_family(
        &self,
        family_id: &str,
    ) -> Option<&ProceduralWildlifeHabitatFamilyTuning> {
        self.habitat_families
            .iter()
            .find(|family| family.family_id.as_ref() == family_id)
    }

    pub fn habitat_families(&self) -> impl Iterator<Item = &ProceduralWildlifeHabitatFamilyTuning> {
        self.habitat_families.iter()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProceduralWildlifeHabitatFamilyTuning {
    pub family_id: Box<str>,
    pub lane_rule: GeneratedWildlifeLaneRule,
    pub min_distance_from_clearing: u32,
    pub min_spawn_separation: u32,
    pub species_mixes: Box<[ProceduralWildlifeSpeciesMix]>,
}

impl ProceduralWildlifeHabitatFamilyTuning {
    pub fn select_species_mix(
        &self,
        stage_seed: u64,
        habitat_index: usize,
    ) -> &ProceduralWildlifeSpeciesMix {
        let total_weight = self
            .species_mixes
            .iter()
            .map(|mix| u64::from(mix.weight))
            .sum::<u64>()
            .max(1);
        let selection_seed = splitmix64(
            stage_seed
                ^ stable_seed_hash(self.family_id.as_ref())
                ^ u64::try_from(habitat_index).unwrap_or_default(),
        );
        let mut cursor = selection_seed % total_weight;
        for mix in self.species_mixes.iter() {
            let weight = u64::from(mix.weight);
            if cursor < weight {
                return mix;
            }
            cursor = cursor.saturating_sub(weight);
        }

        self.species_mixes
            .first()
            .expect("wildlife habitat families should define at least one species mix")
    }

    pub fn generate_spawn_plan(
        &self,
        mix: &ProceduralWildlifeSpeciesMix,
        habitat_area: GridRect,
        spawn_lane: GridRect,
        seed: u64,
    ) -> Result<Box<[ProceduralWildlifeSpawnPlacement]>, Box<str>> {
        let mut available_cells = spawn_lane.iter_cells().collect::<Vec<_>>();
        if available_cells.is_empty() {
            return Err(format!(
                "wildlife mix `{}` has no candidate cells inside spawn lane",
                mix.mix_id
            )
            .into_boxed_str());
        }

        let rotation =
            usize::try_from(splitmix64(seed) % available_cells.len() as u64).unwrap_or_default();
        available_cells.rotate_left(rotation);

        let mut placements = Vec::new();
        let mut used_positions = Vec::new();
        let mut cell_cursor = 0usize;
        for (group_index, group) in mix.groups.iter().enumerate() {
            let required_count = wildlife_spawn_count(habitat_area, group.density_per_100_cells);
            for spawn_index in 0..required_count {
                let Some((selected_index, position)) = next_spawn_position(
                    &available_cells,
                    used_positions.as_slice(),
                    cell_cursor,
                    self.min_spawn_separation,
                ) else {
                    return Err(format!(
                        "wildlife mix `{}` cannot place {} `{}` spawns inside lane {:?} with minimum separation {}",
                        mix.mix_id,
                        required_count,
                        format_args!("{:?}", group.species),
                        spawn_lane,
                        self.min_spawn_separation
                    )
                    .into_boxed_str());
                };
                used_positions.push(position);
                placements.push(ProceduralWildlifeSpawnPlacement {
                    species: group.species,
                    group_index,
                    position,
                    speed: group.speed,
                    roam_start_index: group
                        .roam_start_index
                        .saturating_add(u8::try_from(spawn_index).unwrap_or(u8::MAX)),
                });
                cell_cursor = selected_index.saturating_add(1);
            }
        }

        Ok(placements.into_boxed_slice())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProceduralWildlifeSpeciesMix {
    pub mix_id: Box<str>,
    pub weight: u16,
    pub groups: Box<[ProceduralWildlifeSpeciesGroup]>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProceduralWildlifeSpeciesGroup {
    pub species: WildlifeSpeciesId,
    pub density_per_100_cells: f32,
    pub speed: f32,
    pub roam_start_index: u8,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProceduralWildlifeSpawnPlacement {
    pub species: WildlifeSpeciesId,
    pub group_index: usize,
    pub position: GridPosition,
    pub speed: f32,
    pub roam_start_index: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProceduralLandscapeArchetype {
    id: Box<str>,
    label: Box<str>,
    description: Box<str>,
    pub dimensions: MapDimensions,
    pub topology: ProceduralLandscapeTopology,
    pub terrain: ProceduralTerrainTuning,
    pub resource_bands: Box<[ProceduralResourceBand]>,
    pub wildlife: ProceduralWildlifeTuning,
    pub metadata: ProceduralLandscapeMetadata,
}

impl ProceduralLandscapeArchetype {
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

#[derive(Debug, Deserialize)]
struct ProceduralLandscapeArchetypeAsset {
    id: String,
    label: String,
    description: String,
    dimensions: MapDimensionsAsset,
    topology: LandscapeTopologyAsset,
    terrain: TerrainTuningAsset,
    resource_policies: Vec<ResourcePolicyAsset>,
    wildlife: WildlifePolicyAsset,
    metadata: LandscapeMetadataAsset,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct MapDimensionsAsset {
    width: u32,
    height: u32,
    cell_size: u16,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct RectInsetsAsset {
    left: u32,
    right: u32,
    top: u32,
    bottom: u32,
}

impl RectInsetsAsset {
    fn into_insets(self) -> RectInsets {
        RectInsets {
            left: self.left,
            right: self.right,
            top: self.top,
            bottom: self.bottom,
        }
    }
}

#[derive(Debug, Deserialize)]
struct LandscapeTopologyAsset {
    watercourse_family_id: String,
    starter_clearing: StarterClearingPolicyAsset,
    traversal_corridor_family_id: String,
}

#[derive(Debug, Deserialize)]
struct StarterClearingPolicyAsset {
    family_id: String,
    player_spawn_region_insets: RectInsetsAsset,
}

#[derive(Debug, Deserialize)]
struct TerrainTuningAsset {
    forest_stand_node_id: String,
    forest_stand_layout: String,
    forest_stand_amount_per_node: u32,
    recovery: ForestRecoveryMetadataAsset,
    boundary_thickness: u32,
}

#[derive(Debug, Deserialize)]
struct ForestRecoveryMetadataAsset {
    stand_family_id: String,
    target_density_per_100_cells: u16,
    regeneration_bias: ForestStandRegenerationBias,
}

#[derive(Debug, Deserialize)]
struct ResourcePolicyAsset {
    kind: GeneratedResourceBandKind,
    family_id: String,
    node_id: String,
    default_amount_per_node: u32,
    #[serde(default)]
    food_cluster: Option<FoodClusterPolicyAsset>,
    #[serde(default)]
    material_expedition: Option<MaterialExpeditionPolicyAsset>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
struct FoodClusterPolicyAsset {
    cluster_count: u8,
    spread: u32,
    redundancy: u8,
}

#[derive(Debug, Clone, Copy, Deserialize)]
struct MaterialExpeditionPolicyAsset {
    primary_destination_count: u8,
    follow_up_destination_count: u8,
}

#[derive(Debug, Deserialize)]
struct WildlifePolicyAsset {
    habitat_families: Vec<WildlifeHabitatPolicyAsset>,
}

#[derive(Debug, Deserialize)]
struct WildlifeHabitatPolicyAsset {
    family_id: String,
    lane_rule: GeneratedWildlifeLaneRule,
    min_distance_from_clearing: u32,
    min_spawn_separation: u32,
    species_mixes: Vec<WildlifeSpeciesMixAsset>,
}

#[derive(Debug, Deserialize)]
struct WildlifeSpeciesMixAsset {
    id: String,
    weight: u16,
    groups: Vec<WildlifeSpeciesGroupAsset>,
}

#[derive(Debug, Deserialize)]
struct WildlifeSpeciesGroupAsset {
    species: String,
    density_per_100_cells: f32,
    speed: f32,
    roam_start_index: u8,
}

#[derive(Debug, Deserialize)]
struct LandscapeMetadataAsset {
    biome: String,
    climate: String,
    #[serde(default)]
    tags: Vec<String>,
}

impl WildlifePolicyAsset {
    fn into_tuning(
        self,
        archetype_id: &str,
        path: &str,
        wildlife_registry: &WildlifeSpeciesRegistry,
    ) -> Result<ProceduralWildlifeTuning, ScenarioLoadError> {
        if self.habitat_families.is_empty() {
            return Err(invalid_archetype_definition(
                archetype_id,
                path,
                "wildlife policy must define at least one habitat family",
            ));
        }

        let habitat_families = self
            .habitat_families
            .into_iter()
            .map(|family| family.into_tuning(archetype_id, path, wildlife_registry))
            .collect::<Result<Vec<_>, _>>()?;

        Ok(ProceduralWildlifeTuning {
            habitat_families: habitat_families.into_boxed_slice(),
        })
    }
}

impl WildlifeHabitatPolicyAsset {
    fn into_tuning(
        self,
        archetype_id: &str,
        path: &str,
        wildlife_registry: &WildlifeSpeciesRegistry,
    ) -> Result<ProceduralWildlifeHabitatFamilyTuning, ScenarioLoadError> {
        validate_non_empty(
            &self.family_id,
            archetype_id,
            path,
            "wildlife habitat family id",
        )?;
        if self.min_spawn_separation == 0 {
            return Err(invalid_archetype_definition(
                archetype_id,
                path,
                format!(
                    "wildlife habitat family `{}` minimum spawn separation must be greater than zero",
                    self.family_id
                ),
            ));
        }
        if self.species_mixes.is_empty() {
            return Err(invalid_archetype_definition(
                archetype_id,
                path,
                format!(
                    "wildlife habitat family `{}` must define at least one species mix",
                    self.family_id
                ),
            ));
        }

        let species_mixes = self
            .species_mixes
            .into_iter()
            .map(|mix| mix.into_tuning(archetype_id, path, wildlife_registry))
            .collect::<Result<Vec<_>, _>>()?;

        Ok(ProceduralWildlifeHabitatFamilyTuning {
            family_id: self.family_id.into_boxed_str(),
            lane_rule: self.lane_rule,
            min_distance_from_clearing: self.min_distance_from_clearing,
            min_spawn_separation: self.min_spawn_separation,
            species_mixes: species_mixes.into_boxed_slice(),
        })
    }
}

impl WildlifeSpeciesMixAsset {
    fn into_tuning(
        self,
        archetype_id: &str,
        path: &str,
        wildlife_registry: &WildlifeSpeciesRegistry,
    ) -> Result<ProceduralWildlifeSpeciesMix, ScenarioLoadError> {
        validate_non_empty(&self.id, archetype_id, path, "wildlife species mix id")?;
        if self.weight == 0 {
            return Err(invalid_archetype_definition(
                archetype_id,
                path,
                format!(
                    "wildlife species mix `{}` must have weight greater than zero",
                    self.id
                ),
            ));
        }
        if self.groups.is_empty() {
            return Err(invalid_archetype_definition(
                archetype_id,
                path,
                format!(
                    "wildlife species mix `{}` must define at least one species group",
                    self.id
                ),
            ));
        }

        let groups = self
            .groups
            .into_iter()
            .map(|group| group.into_tuning(archetype_id, path, wildlife_registry))
            .collect::<Result<Vec<_>, _>>()?;

        Ok(ProceduralWildlifeSpeciesMix {
            mix_id: self.id.into_boxed_str(),
            weight: self.weight,
            groups: groups.into_boxed_slice(),
        })
    }
}

impl WildlifeSpeciesGroupAsset {
    fn into_tuning(
        self,
        archetype_id: &str,
        path: &str,
        wildlife_registry: &WildlifeSpeciesRegistry,
    ) -> Result<ProceduralWildlifeSpeciesGroup, ScenarioLoadError> {
        validate_non_empty(&self.species, archetype_id, path, "wildlife species id")?;
        let species = wildlife_registry.resolve(&self.species).map_err(|error| {
            invalid_archetype_definition(
                archetype_id,
                path,
                format!("unknown wildlife species `{}`: {error}", self.species),
            )
        })?;
        if !self.density_per_100_cells.is_finite() || self.density_per_100_cells <= 0.0 {
            return Err(invalid_archetype_definition(
                archetype_id,
                path,
                format!(
                    "wildlife species group `{}` density per 100 cells must be a positive finite number",
                    self.species
                ),
            ));
        }
        if self.speed <= 0.0 {
            return Err(invalid_archetype_definition(
                archetype_id,
                path,
                format!(
                    "wildlife species group `{}` speed must be greater than zero",
                    self.species
                ),
            ));
        }

        Ok(ProceduralWildlifeSpeciesGroup {
            species,
            density_per_100_cells: self.density_per_100_cells,
            speed: self.speed,
            roam_start_index: self.roam_start_index,
        })
    }
}

impl ProceduralLandscapeArchetypeAsset {
    fn into_archetype(
        self,
        path: &str,
        node_catalog: &NodeCatalog,
        wildlife_registry: &WildlifeSpeciesRegistry,
    ) -> Result<ProceduralLandscapeArchetype, ScenarioLoadError> {
        validate_non_empty(&self.id, path, path, "landscape archetype id")?;
        validate_non_empty(&self.label, &self.id, path, "landscape archetype label")?;
        validate_non_empty(
            &self.description,
            &self.id,
            path,
            "landscape archetype description",
        )?;
        validate_non_empty(
            &self.topology.watercourse_family_id,
            &self.id,
            path,
            "watercourse family id",
        )?;
        require_generated_layout_family_role(
            &self.topology.watercourse_family_id,
            GeneratedLayoutFamilyRole::Watercourse,
        )
        .map_err(|error| invalid_archetype_definition(&self.id, path, error.to_string()))?;
        validate_non_empty(
            &self.topology.traversal_corridor_family_id,
            &self.id,
            path,
            "traversal corridor family id",
        )?;
        require_generated_layout_family_role(
            &self.topology.traversal_corridor_family_id,
            GeneratedLayoutFamilyRole::TraversalCorridor,
        )
        .map_err(|error| invalid_archetype_definition(&self.id, path, error.to_string()))?;
        validate_non_empty(
            &self.topology.starter_clearing.family_id,
            &self.id,
            path,
            "starter clearing family id",
        )?;
        require_generated_layout_family_role(
            &self.topology.starter_clearing.family_id,
            GeneratedLayoutFamilyRole::StarterClearing,
        )
        .map_err(|error| invalid_archetype_definition(&self.id, path, error.to_string()))?;
        validate_non_empty(&self.metadata.biome, &self.id, path, "biome metadata")?;
        validate_non_empty(&self.metadata.climate, &self.id, path, "climate metadata")?;

        let dimensions = self.dimensions.into_dimensions(&self.id, path)?;
        let player_spawn_region_insets = self
            .topology
            .starter_clearing
            .player_spawn_region_insets
            .into_insets();
        if player_spawn_region_insets.left + player_spawn_region_insets.right >= dimensions.cells.x
            || player_spawn_region_insets.top + player_spawn_region_insets.bottom
                >= dimensions.cells.y
        {
            return Err(invalid_archetype_definition(
                &self.id,
                path,
                "player spawn region insets must leave at least one cell in map dimensions",
            ));
        }

        let forest_layout =
            TerrainFeatureResourceStandLayoutKind::from_str(&self.terrain.forest_stand_layout)
                .map_err(|_| {
                    invalid_archetype_definition(
                        &self.id,
                        path,
                        format!(
                            "unknown forest stand layout `{}`",
                            self.terrain.forest_stand_layout
                        ),
                    )
                })?;
        resolve_node_kind(
            node_catalog,
            &self.id,
            path,
            &self.terrain.forest_stand_node_id,
            "forest stand node id",
        )?;
        validate_non_empty(
            &self.terrain.recovery.stand_family_id,
            &self.id,
            path,
            "forest stand recovery family id",
        )?;
        if self.terrain.forest_stand_amount_per_node == 0 {
            return Err(invalid_archetype_definition(
                &self.id,
                path,
                "forest stand amount per node must be greater than zero",
            ));
        }
        if self.terrain.recovery.target_density_per_100_cells == 0 {
            return Err(invalid_archetype_definition(
                &self.id,
                path,
                "forest stand recovery target density per 100 cells must be greater than zero",
            ));
        }
        if self.terrain.boundary_thickness == 0 {
            return Err(invalid_archetype_definition(
                &self.id,
                path,
                "boundary thickness must be greater than zero",
            ));
        }

        let terrain = ProceduralTerrainTuning {
            forest_stand: ProceduralForestStandTuning {
                node_id: self.terrain.forest_stand_node_id.into_boxed_str(),
                layout: forest_layout,
                initial_amount_per_node: self.terrain.forest_stand_amount_per_node,
                recovery: ProceduralForestRecoveryMetadata {
                    stand_family_id: self.terrain.recovery.stand_family_id.into_boxed_str(),
                    target_density_per_100_cells: self
                        .terrain
                        .recovery
                        .target_density_per_100_cells,
                    regeneration_bias: self.terrain.recovery.regeneration_bias,
                },
            },
            boundary_thickness: self.terrain.boundary_thickness,
        };
        let resource_bands =
            resolve_resource_bands(self.resource_policies, &self.id, path, node_catalog)?;
        let wildlife = self
            .wildlife
            .into_tuning(&self.id, path, wildlife_registry)?;
        let macro_layout = crate::gameplay::world::bootstrap::layout::generate_macro_layout(
            dimensions,
            terrain.boundary_thickness,
            &self.topology.watercourse_family_id,
            &self.topology.starter_clearing.family_id,
            &self.topology.traversal_corridor_family_id,
            0,
        );
        validate_wildlife_tuning(&wildlife, &macro_layout, &self.id, path)?;

        let metadata_tags = self
            .metadata
            .tags
            .into_iter()
            .map(|tag| {
                validate_non_empty(&tag, &self.id, path, "landscape metadata tag")?;
                Ok(tag.into_boxed_str())
            })
            .collect::<Result<Vec<_>, ScenarioLoadError>>()?;

        Ok(ProceduralLandscapeArchetype {
            id: self.id.into_boxed_str(),
            label: self.label.into_boxed_str(),
            description: self.description.into_boxed_str(),
            dimensions,
            topology: ProceduralLandscapeTopology {
                watercourse_family_id: self.topology.watercourse_family_id.into_boxed_str(),
                starter_clearing: ProceduralStarterClearingPolicy {
                    family_id: self.topology.starter_clearing.family_id.into_boxed_str(),
                    player_spawn_region_insets,
                },
                traversal_corridor_family_id: self
                    .topology
                    .traversal_corridor_family_id
                    .into_boxed_str(),
            },
            terrain,
            resource_bands: resource_bands.into_boxed_slice(),
            wildlife,
            metadata: ProceduralLandscapeMetadata {
                biome: self.metadata.biome.into_boxed_str(),
                climate: self.metadata.climate.into_boxed_str(),
                tags: metadata_tags.into_boxed_slice(),
            },
        })
    }
}

impl MapDimensionsAsset {
    fn into_dimensions(
        self,
        archetype_id: &str,
        path: &str,
    ) -> Result<MapDimensions, ScenarioLoadError> {
        if self.width == 0 || self.height == 0 {
            return Err(invalid_archetype_definition(
                archetype_id,
                path,
                "map dimensions must be greater than zero",
            ));
        }
        if self.cell_size == 0 {
            return Err(invalid_archetype_definition(
                archetype_id,
                path,
                "map cell size must be greater than zero",
            ));
        }

        Ok(MapDimensions::new(self.width, self.height, self.cell_size))
    }
}

impl ResourcePolicyAsset {
    fn into_band(
        self,
        archetype_id: &str,
        path: &str,
        node_catalog: &NodeCatalog,
    ) -> Result<ProceduralResourceBand, ScenarioLoadError> {
        validate_non_empty(&self.family_id, archetype_id, path, "resource family id")?;
        if !supports_resource_band_family(self.kind, &self.family_id) {
            return Err(invalid_archetype_definition(
                archetype_id,
                path,
                format!(
                    "resource policy `{:?}` uses unsupported family id `{}`",
                    self.kind, self.family_id
                ),
            ));
        }
        validate_non_empty(&self.node_id, archetype_id, path, "resource node id")?;
        resolve_node_kind(
            node_catalog,
            archetype_id,
            path,
            &self.node_id,
            "resource node id",
        )?;
        if self.default_amount_per_node == 0 {
            return Err(invalid_archetype_definition(
                archetype_id,
                path,
                format!(
                    "resource policy `{:?}` default amount per node must be greater than zero",
                    self.kind
                ),
            ));
        }
        let food_cluster = if supports_food_cluster_policy(self.kind) {
            Some(
                self.food_cluster
                    .ok_or_else(|| {
                        invalid_archetype_definition(
                            archetype_id,
                            path,
                            format!(
                                "resource policy `{:?}` requires a food_cluster policy",
                                self.kind
                            ),
                        )
                    })?
                    .into_policy(self.kind, archetype_id, path)?,
            )
        } else {
            if self.food_cluster.is_some() {
                return Err(invalid_archetype_definition(
                    archetype_id,
                    path,
                    format!(
                        "resource policy `{:?}` does not support food_cluster tuning",
                        self.kind
                    ),
                ));
            }
            None
        };
        let material_expedition = if supports_material_expedition_policy(self.kind) {
            Some(
                self.material_expedition
                    .ok_or_else(|| {
                        invalid_archetype_definition(
                            archetype_id,
                            path,
                            format!(
                                "resource policy `{:?}` requires a material_expedition policy",
                                self.kind
                            ),
                        )
                    })?
                    .into_policy(self.kind, archetype_id, path)?,
            )
        } else {
            if self.material_expedition.is_some() {
                return Err(invalid_archetype_definition(
                    archetype_id,
                    path,
                    format!(
                        "resource policy `{:?}` does not support material_expedition tuning",
                        self.kind
                    ),
                ));
            }
            None
        };

        Ok(ProceduralResourceBand {
            kind: self.kind,
            family_id: self.family_id.into_boxed_str(),
            node_id: self.node_id.into_boxed_str(),
            amount_per_node: self.default_amount_per_node,
            food_cluster,
            material_expedition,
        })
    }
}

impl FoodClusterPolicyAsset {
    fn into_policy(
        self,
        kind: GeneratedResourceBandKind,
        archetype_id: &str,
        path: &str,
    ) -> Result<ProceduralFoodClusterPolicy, ScenarioLoadError> {
        if self.cluster_count == 0 {
            return Err(invalid_archetype_definition(
                archetype_id,
                path,
                format!(
                    "resource policy `{:?}` cluster_count must be greater than zero",
                    kind
                ),
            ));
        }
        if self.spread == 0 {
            return Err(invalid_archetype_definition(
                archetype_id,
                path,
                format!(
                    "resource policy `{:?}` spread must be greater than zero",
                    kind
                ),
            ));
        }
        if self.redundancy >= self.cluster_count {
            return Err(invalid_archetype_definition(
                archetype_id,
                path,
                format!(
                    "resource policy `{:?}` redundancy {} must be less than cluster_count {}",
                    kind, self.redundancy, self.cluster_count
                ),
            ));
        }

        Ok(ProceduralFoodClusterPolicy {
            cluster_count: self.cluster_count,
            spread: self.spread,
            redundancy: self.redundancy,
        })
    }
}

impl MaterialExpeditionPolicyAsset {
    fn into_policy(
        self,
        kind: GeneratedResourceBandKind,
        archetype_id: &str,
        path: &str,
    ) -> Result<ProceduralMaterialExpeditionPolicy, ScenarioLoadError> {
        if self.primary_destination_count == 0 {
            return Err(invalid_archetype_definition(
                archetype_id,
                path,
                format!(
                    "resource policy `{:?}` primary_destination_count must be greater than zero",
                    kind
                ),
            ));
        }
        if self.follow_up_destination_count == 0 {
            return Err(invalid_archetype_definition(
                archetype_id,
                path,
                format!(
                    "resource policy `{:?}` follow_up_destination_count must be greater than zero",
                    kind
                ),
            ));
        }

        Ok(ProceduralMaterialExpeditionPolicy {
            primary_destination_count: self.primary_destination_count,
            follow_up_destination_count: self.follow_up_destination_count,
        })
    }
}

fn supports_food_cluster_policy(kind: GeneratedResourceBandKind) -> bool {
    matches!(
        kind,
        GeneratedResourceBandKind::NearbyBerries
            | GeneratedResourceBandKind::NearbyBarley
            | GeneratedResourceBandKind::NearbyFishing
            | GeneratedResourceBandKind::FartherBerries
            | GeneratedResourceBandKind::FartherBarley
            | GeneratedResourceBandKind::FartherFishing
            | GeneratedResourceBandKind::FrontierBerries
            | GeneratedResourceBandKind::FrontierBarley
            | GeneratedResourceBandKind::FrontierFishing
    )
}

fn supports_material_expedition_policy(kind: GeneratedResourceBandKind) -> bool {
    matches!(kind, GeneratedResourceBandKind::FarStoneRidge)
}

pub fn supports_resource_band_family(kind: GeneratedResourceBandKind, family_id: &str) -> bool {
    match kind {
        GeneratedResourceBandKind::NearbySticks => family_id == "starter_salvage_sticks_v1",
        GeneratedResourceBandKind::NearbyFallenTimber => family_id == "starter_salvage_timber_v1",
        GeneratedResourceBandKind::NearbyBerries => family_id == "starter_forage_berries_v1",
        GeneratedResourceBandKind::NearbyBarley => family_id == "starter_forage_barley_v1",
        GeneratedResourceBandKind::NearbyFishing => family_id == "starter_water_food_v1",
        GeneratedResourceBandKind::FartherSticks => family_id == "midrange_salvage_sticks_v1",
        GeneratedResourceBandKind::FartherFallenTimber => family_id == "midrange_salvage_timber_v1",
        GeneratedResourceBandKind::FartherBerries => family_id == "midrange_forage_berries_v1",
        GeneratedResourceBandKind::FartherBarley => family_id == "midrange_forage_barley_v1",
        GeneratedResourceBandKind::FartherFishing => family_id == "midrange_water_food_v1",
        GeneratedResourceBandKind::FrontierFallenTimber => {
            family_id == "frontier_salvage_timber_v1"
        }
        GeneratedResourceBandKind::FrontierBerries => family_id == "frontier_forage_berries_v1",
        GeneratedResourceBandKind::FrontierBarley => family_id == "frontier_forage_barley_v1",
        GeneratedResourceBandKind::FrontierFishing => family_id == "frontier_water_food_v1",
        GeneratedResourceBandKind::FarStoneRidge => family_id == "stone_ridge_pressure_v1",
    }
}

fn resolve_resource_bands(
    resource_policies: Vec<ResourcePolicyAsset>,
    archetype_id: &str,
    path: &str,
    node_catalog: &NodeCatalog,
) -> Result<Vec<ProceduralResourceBand>, ScenarioLoadError> {
    if resource_policies.is_empty() {
        return Err(invalid_archetype_definition(
            archetype_id,
            path,
            "at least one resource policy is required",
        ));
    }

    let mut by_kind = BTreeMap::new();
    for policy in resource_policies {
        let kind = policy.kind;
        let band = policy.into_band(archetype_id, path, node_catalog)?;
        if by_kind.insert(kind, band).is_some() {
            return Err(invalid_archetype_definition(
                archetype_id,
                path,
                format!("duplicate resource policy `{kind:?}`"),
            ));
        }
    }

    let mut ordered = Vec::new();
    for kind in GeneratedResourceBandKind::iter() {
        let Some(band) = by_kind.remove(&kind) else {
            return Err(invalid_archetype_definition(
                archetype_id,
                path,
                format!("missing required resource policy `{kind:?}`"),
            ));
        };
        ordered.push(band);
    }

    Ok(ordered)
}

pub fn validate_wildlife_tuning(
    wildlife: &ProceduralWildlifeTuning,
    macro_layout: &GeneratedMacroLayout,
    archetype_id: &str,
    path: &str,
) -> Result<(), ScenarioLoadError> {
    let clearing_center = rect_center_cell(macro_layout.starter_clearing);
    let habitat_regions = macro_layout.wildlife_habitat_regions().collect::<Vec<_>>();
    if habitat_regions.is_empty() {
        return Err(invalid_archetype_definition(
            archetype_id,
            path,
            "macro-layout must define at least one wildlife habitat region",
        ));
    }

    let mut generated_spawn_count = 0usize;
    for habitat in habitat_regions {
        let family_id = habitat.wildlife_family_id().ok_or_else(|| {
            invalid_archetype_definition(
                archetype_id,
                path,
                format!("wildlife habitat `{}` is missing a family id", habitat.name),
            )
        })?;
        let family = wildlife.habitat_family(family_id).ok_or_else(|| {
            invalid_archetype_definition(
                archetype_id,
                path,
                format!(
                    "wildlife habitat family `{family_id}` is not defined for habitat `{}`",
                    habitat.name
                ),
            )
        })?;
        let placement = macro_layout.wildlife_placement_for_habitat(habitat, family.lane_rule);

        if !habitat.area.contains_rect(placement.spawn_lane) {
            return Err(invalid_archetype_definition(
                archetype_id,
                path,
                format!(
                    "wildlife habitat `{}` lane {:?} falls outside habitat {:?}",
                    habitat.name, placement.spawn_lane, habitat.area
                ),
            ));
        }
        if !macro_layout
            .water_regions()
            .any(|water_region| water_region.overlaps(placement.water_access))
        {
            return Err(invalid_archetype_definition(
                archetype_id,
                path,
                format!(
                    "wildlife habitat `{}` water access {:?} does not overlap generated water",
                    habitat.name, placement.water_access
                ),
            ));
        }

        for mix in family.species_mixes.iter() {
            let plan = family
                .generate_spawn_plan(
                    mix,
                    habitat.area,
                    placement.spawn_lane,
                    stable_seed_hash(mix.mix_id.as_ref()),
                )
                .map_err(|reason| invalid_archetype_definition(archetype_id, path, reason))?;
            generated_spawn_count += plan.len();

            for position in plan.iter().map(|placement| placement.position) {
                let distance = position.manhattan_distance(clearing_center);
                if distance < family.min_distance_from_clearing {
                    return Err(invalid_archetype_definition(
                        archetype_id,
                        path,
                        format!(
                            "wildlife mix `{}` in habitat `{}` places a spawn at distance {} which is closer than the minimum {}",
                            mix.mix_id, habitat.name, distance, family.min_distance_from_clearing
                        ),
                    ));
                }
            }
        }
    }

    if generated_spawn_count == 0 {
        return Err(invalid_archetype_definition(
            archetype_id,
            path,
            "wildlife policy must generate at least one spawn across its species mixes",
        ));
    }

    Ok(())
}

fn wildlife_spawn_count(habitat_area: GridRect, density_per_100_cells: f32) -> usize {
    let cells = habitat_area.size.x.saturating_mul(habitat_area.size.y) as f32;
    ((cells * density_per_100_cells) / 100.0).ceil().max(1.0) as usize
}

fn next_spawn_position(
    candidates: &[GridPosition],
    used_positions: &[GridPosition],
    start_index: usize,
    min_spawn_separation: u32,
) -> Option<(usize, GridPosition)> {
    if candidates.is_empty() {
        return None;
    }

    for offset in 0..candidates.len() {
        let index = start_index.saturating_add(offset) % candidates.len();
        let candidate = candidates[index];
        if used_positions
            .iter()
            .all(|used| candidate.manhattan_distance(*used) >= min_spawn_separation)
        {
            return Some((index, candidate));
        }
    }

    None
}

fn rect_center_cell(rect: GridRect) -> GridPosition {
    GridPosition::new(
        rect.min.x + i32::try_from(rect.size.x.saturating_sub(1) / 2).unwrap_or_default(),
        rect.min.y + i32::try_from(rect.size.y.saturating_sub(1) / 2).unwrap_or_default(),
    )
}

fn splitmix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

fn resolve_node_kind(
    node_catalog: &NodeCatalog,
    archetype_id: &str,
    path: &str,
    node_id: &str,
    label: &str,
) -> Result<(), ScenarioLoadError> {
    node_catalog.resolve(node_id).map(|_| ()).map_err(|error| {
        invalid_archetype_definition(
            archetype_id,
            path,
            format!("{label} `{node_id}` is invalid: {error}"),
        )
    })
}

fn validate_non_empty(
    value: &str,
    archetype_id: &str,
    path: &str,
    label: &str,
) -> Result<(), ScenarioLoadError> {
    if value.trim().is_empty() {
        return Err(invalid_archetype_definition(
            archetype_id,
            path,
            format!("{label} must not be empty"),
        ));
    }

    Ok(())
}

fn invalid_archetype_definition(
    archetype_id: &str,
    path: &str,
    reason: impl Into<Box<str>>,
) -> ScenarioLoadError {
    ScenarioLoadError::InvalidDefinition {
        scenario_id: archetype_id.into(),
        path: path.into(),
        reason: reason.into(),
    }
}

fn landscape_archetype_asset_directory() -> std::path::PathBuf {
    FileAssetReader::get_base_path()
        .join(Path::new(&AssetPlugin::default().file_path))
        .join(PROCEDURAL_LANDSCAPE_ARCHETYPE_ASSET_DIR)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_food_cluster_policy(kind: GeneratedResourceBandKind) -> Option<FoodClusterPolicyAsset> {
        supports_food_cluster_policy(kind).then_some(FoodClusterPolicyAsset {
            cluster_count: 2,
            spread: 2,
            redundancy: 1,
        })
    }

    fn test_material_expedition_policy(
        kind: GeneratedResourceBandKind,
    ) -> Option<MaterialExpeditionPolicyAsset> {
        supports_material_expedition_policy(kind).then_some(MaterialExpeditionPolicyAsset {
            primary_destination_count: 1,
            follow_up_destination_count: 1,
        })
    }

    fn test_resource_family_id(kind: GeneratedResourceBandKind) -> String {
        match kind {
            GeneratedResourceBandKind::NearbySticks => "starter_salvage_sticks_v1",
            GeneratedResourceBandKind::NearbyFallenTimber => "starter_salvage_timber_v1",
            GeneratedResourceBandKind::NearbyBerries => "starter_forage_berries_v1",
            GeneratedResourceBandKind::NearbyBarley => "starter_forage_barley_v1",
            GeneratedResourceBandKind::NearbyFishing => "starter_water_food_v1",
            GeneratedResourceBandKind::FartherSticks => "midrange_salvage_sticks_v1",
            GeneratedResourceBandKind::FartherFallenTimber => "midrange_salvage_timber_v1",
            GeneratedResourceBandKind::FartherBerries => "midrange_forage_berries_v1",
            GeneratedResourceBandKind::FartherBarley => "midrange_forage_barley_v1",
            GeneratedResourceBandKind::FartherFishing => "midrange_water_food_v1",
            GeneratedResourceBandKind::FrontierFallenTimber => "frontier_salvage_timber_v1",
            GeneratedResourceBandKind::FrontierBerries => "frontier_forage_berries_v1",
            GeneratedResourceBandKind::FrontierBarley => "frontier_forage_barley_v1",
            GeneratedResourceBandKind::FrontierFishing => "frontier_water_food_v1",
            GeneratedResourceBandKind::FarStoneRidge => "stone_ridge_pressure_v1",
        }
        .to_string()
    }

    fn test_wildlife_policy(species: &str) -> WildlifePolicyAsset {
        WildlifePolicyAsset {
            habitat_families: vec![WildlifeHabitatPolicyAsset {
                family_id: String::from("forest_edge_browse_v1"),
                lane_rule: GeneratedWildlifeLaneRule::OpenEdge,
                min_distance_from_clearing: 4,
                min_spawn_separation: 2,
                species_mixes: vec![WildlifeSpeciesMixAsset {
                    id: String::from("test_mix"),
                    weight: 1,
                    groups: vec![WildlifeSpeciesGroupAsset {
                        species: species.to_string(),
                        density_per_100_cells: 1.0,
                        speed: 1.0,
                        roam_start_index: 0,
                    }],
                }],
            }],
        }
    }

    fn test_forest_recovery() -> ForestRecoveryMetadataAsset {
        ForestRecoveryMetadataAsset {
            stand_family_id: String::from("temperate_test_stand"),
            target_density_per_100_cells: 12,
            regeneration_bias: ForestStandRegenerationBias::Balanced,
        }
    }

    #[test]
    fn registry_loads_rich_bounded_v1_from_assets() {
        let registry = ProceduralLandscapeArchetypeRegistry::load_from_assets()
            .expect("landscape archetypes should load");

        assert_eq!(
            registry.ordered_ids().collect::<Vec<_>>(),
            vec![
                "highland_pass_bounded_v1",
                "rich_bounded_v1",
                "shoreline_shelf_bounded_v1",
            ]
        );
        let archetype = registry
            .archetype("rich_bounded_v1")
            .expect("rich bounded v1 archetype should exist");
        assert_eq!(archetype.label(), "Rich bounded landscape (v1)");
        assert_eq!(archetype.metadata.biome.as_ref(), "temperate_lowland");
        assert_eq!(archetype.metadata.climate.as_ref(), "single_climate_autumn");
        assert_eq!(
            archetype
                .terrain
                .forest_stand
                .recovery
                .stand_family_id
                .as_ref(),
            "temperate_split_forest_core"
        );
        assert_eq!(
            archetype
                .terrain
                .forest_stand
                .recovery
                .target_density_per_100_cells,
            12
        );
        assert_eq!(
            archetype.terrain.forest_stand.recovery.regeneration_bias,
            ForestStandRegenerationBias::Balanced
        );
        assert_eq!(
            archetype.topology.watercourse_family_id.as_ref(),
            "bounded_watercourses_v1"
        );
        assert_eq!(
            archetype.topology.traversal_corridor_family_id.as_ref(),
            "split_forest_edges_v1"
        );
        assert_eq!(
            archetype.topology.starter_clearing.family_id.as_ref(),
            "center_left_seeded_camp_v1"
        );
        assert_eq!(archetype.resource_bands.len(), 15);
        assert_eq!(
            archetype.resource_bands[2]
                .food_cluster_policy()
                .expect("nearby berries should carry food cluster tuning")
                .cluster_count(),
            2
        );
        assert_eq!(
            archetype
                .resource_bands
                .iter()
                .find(|band| band.kind == GeneratedResourceBandKind::FarStoneRidge)
                .expect("stone ridge policy should exist")
                .material_expedition_policy()
                .expect("stone ridge should carry expedition tuning")
                .follow_up_destination_count(),
            1
        );
        assert_eq!(archetype.wildlife.habitat_families.len(), 2);
        assert_eq!(
            archetype
                .wildlife
                .habitat_families()
                .map(|family| family.family_id.as_ref())
                .collect::<Vec<_>>(),
            vec!["forest_edge_browse_v1", "watering_lane_cover_v1"]
        );
        assert_eq!(archetype.dimensions, MapDimensions::new(42, 30, 1));

        let shoreline_archetype = registry
            .archetype("shoreline_shelf_bounded_v1")
            .expect("shoreline shelf archetype should exist");
        assert_eq!(
            shoreline_archetype.topology.watercourse_family_id.as_ref(),
            "shoreline_shelf_watercourses_v1"
        );
        assert_eq!(
            shoreline_archetype
                .topology
                .starter_clearing
                .family_id
                .as_ref(),
            "shoreline_shelf_seeded_camp_v1"
        );
        assert!(
            shoreline_archetype
                .description()
                .contains("shoreline-shelf landscape policy")
        );

        let highland_archetype = registry
            .archetype("highland_pass_bounded_v1")
            .expect("highland pass archetype should exist");
        assert_eq!(
            highland_archetype
                .topology
                .traversal_corridor_family_id
                .as_ref(),
            "lateral_approach_corridors_v1"
        );
        assert!(
            highland_archetype
                .description()
                .contains("pass-shelf highland pull")
        );
    }

    #[test]
    fn unknown_resource_node_id_is_rejected() {
        let node_catalogs =
            load_gameplay_catalogs_from_assets().expect("catalogs should load from assets");
        let wildlife_registry = WildlifeSpeciesRegistry::shared();
        let asset = ProceduralLandscapeArchetypeAsset {
            id: String::from("broken"),
            label: String::from("Broken"),
            description: String::from("Broken"),
            dimensions: MapDimensionsAsset {
                width: 20,
                height: 20,
                cell_size: 1,
            },
            topology: LandscapeTopologyAsset {
                watercourse_family_id:
                    crate::gameplay::world::bootstrap::layout::BOUNDED_WATERCOURSE_FAMILY_ID
                        .to_string(),
                starter_clearing: StarterClearingPolicyAsset {
                    family_id:
                        crate::gameplay::world::bootstrap::layout::CENTER_LEFT_SEEDED_CAMP_CLEARING_FAMILY_ID
                            .to_string(),
                    player_spawn_region_insets: RectInsetsAsset {
                        left: 2,
                        right: 2,
                        top: 2,
                        bottom: 2,
                    },
                },
                traversal_corridor_family_id:
                    crate::gameplay::world::bootstrap::layout::SPLIT_FOREST_EDGES_TRAVERSAL_CORRIDOR_FAMILY_ID
                        .to_string(),
            },
            terrain: TerrainTuningAsset {
                forest_stand_node_id: String::from("timber_tree"),
                forest_stand_layout: String::from("forest_cluster_grid_3x3"),
                forest_stand_amount_per_node: 3,
                recovery: test_forest_recovery(),
                boundary_thickness: 1,
            },
            resource_policies: GeneratedResourceBandKind::iter()
                .map(|kind| ResourcePolicyAsset {
                    kind,
                    family_id: test_resource_family_id(kind),
                    node_id: if kind == GeneratedResourceBandKind::NearbySticks {
                        String::from("missing_node")
                    } else {
                        kind.node_id().to_string()
                    },
                    default_amount_per_node: 4,
                    food_cluster: test_food_cluster_policy(kind),
                    material_expedition: test_material_expedition_policy(kind),
                })
                .collect(),
            wildlife: test_wildlife_policy("deer"),
            metadata: LandscapeMetadataAsset {
                biome: String::from("temperate"),
                climate: String::from("single_climate"),
                tags: vec![],
            },
        };

        let error = asset
            .into_archetype(
                "synthetic.ron",
                &node_catalogs.node_catalog,
                wildlife_registry,
            )
            .expect_err("unknown resource node ids should fail validation");

        assert!(matches!(
            error,
            ScenarioLoadError::InvalidDefinition { reason, .. }
                if reason.as_ref().contains("resource node id `missing_node` is invalid")
        ));
    }

    #[test]
    fn unknown_wildlife_species_is_rejected() {
        let node_catalogs =
            load_gameplay_catalogs_from_assets().expect("catalogs should load from assets");
        let wildlife_registry = WildlifeSpeciesRegistry::shared();
        let asset = ProceduralLandscapeArchetypeAsset {
            id: String::from("broken"),
            label: String::from("Broken"),
            description: String::from("Broken"),
            dimensions: MapDimensionsAsset {
                width: 20,
                height: 20,
                cell_size: 1,
            },
            topology: LandscapeTopologyAsset {
                watercourse_family_id:
                    crate::gameplay::world::bootstrap::layout::BOUNDED_WATERCOURSE_FAMILY_ID
                        .to_string(),
                starter_clearing: StarterClearingPolicyAsset {
                    family_id:
                        crate::gameplay::world::bootstrap::layout::CENTER_LEFT_SEEDED_CAMP_CLEARING_FAMILY_ID
                            .to_string(),
                    player_spawn_region_insets: RectInsetsAsset {
                        left: 2,
                        right: 2,
                        top: 2,
                        bottom: 2,
                    },
                },
                traversal_corridor_family_id:
                    crate::gameplay::world::bootstrap::layout::SPLIT_FOREST_EDGES_TRAVERSAL_CORRIDOR_FAMILY_ID
                        .to_string(),
            },
            terrain: TerrainTuningAsset {
                forest_stand_node_id: String::from("timber_tree"),
                forest_stand_layout: String::from("forest_cluster_grid_3x3"),
                forest_stand_amount_per_node: 3,
                recovery: test_forest_recovery(),
                boundary_thickness: 1,
            },
            resource_policies: GeneratedResourceBandKind::iter()
                .map(|kind| ResourcePolicyAsset {
                    kind,
                    family_id: test_resource_family_id(kind),
                    node_id: kind.node_id().to_string(),
                    default_amount_per_node: 4,
                    food_cluster: test_food_cluster_policy(kind),
                    material_expedition: test_material_expedition_policy(kind),
                })
                .collect(),
            wildlife: test_wildlife_policy("gryphon"),
            metadata: LandscapeMetadataAsset {
                biome: String::from("temperate"),
                climate: String::from("single_climate"),
                tags: vec![],
            },
        };

        let error = asset
            .into_archetype(
                "synthetic.ron",
                &node_catalogs.node_catalog,
                wildlife_registry,
            )
            .expect_err("unknown wildlife species should fail validation");

        assert!(matches!(
            error,
            ScenarioLoadError::InvalidDefinition { reason, .. }
                if reason.as_ref().contains("unknown wildlife species `gryphon`")
        ));
    }

    #[test]
    fn unknown_watercourse_family_id_is_rejected() {
        let node_catalogs =
            load_gameplay_catalogs_from_assets().expect("catalogs should load from assets");
        let wildlife_registry = WildlifeSpeciesRegistry::shared();
        let asset = ProceduralLandscapeArchetypeAsset {
            id: String::from("broken"),
            label: String::from("Broken"),
            description: String::from("Broken"),
            dimensions: MapDimensionsAsset {
                width: 20,
                height: 20,
                cell_size: 1,
            },
            topology: LandscapeTopologyAsset {
                watercourse_family_id: String::from("unknown_family"),
                starter_clearing: StarterClearingPolicyAsset {
                    family_id:
                        crate::gameplay::world::bootstrap::layout::CENTER_LEFT_SEEDED_CAMP_CLEARING_FAMILY_ID
                            .to_string(),
                    player_spawn_region_insets: RectInsetsAsset {
                        left: 2,
                        right: 2,
                        top: 2,
                        bottom: 2,
                    },
                },
                traversal_corridor_family_id:
                    crate::gameplay::world::bootstrap::layout::SPLIT_FOREST_EDGES_TRAVERSAL_CORRIDOR_FAMILY_ID
                        .to_string(),
            },
            terrain: TerrainTuningAsset {
                forest_stand_node_id: String::from("timber_tree"),
                forest_stand_layout: String::from("forest_cluster_grid_3x3"),
                forest_stand_amount_per_node: 3,
                recovery: test_forest_recovery(),
                boundary_thickness: 1,
            },
            resource_policies: GeneratedResourceBandKind::iter()
                .map(|kind| ResourcePolicyAsset {
                    kind,
                    family_id: test_resource_family_id(kind),
                    node_id: kind.node_id().to_string(),
                    default_amount_per_node: 4,
                    food_cluster: test_food_cluster_policy(kind),
                    material_expedition: test_material_expedition_policy(kind),
                })
                .collect(),
            wildlife: test_wildlife_policy("deer"),
            metadata: LandscapeMetadataAsset {
                biome: String::from("temperate"),
                climate: String::from("single_climate"),
                tags: vec![],
            },
        };

        let error = asset
            .into_archetype(
                "synthetic.ron",
                &node_catalogs.node_catalog,
                wildlife_registry,
            )
            .expect_err("unknown watercourse family ids should fail validation");

        assert!(matches!(
            error,
            ScenarioLoadError::InvalidDefinition { reason, .. }
                if reason.as_ref().contains("unknown watercourse family id `unknown_family`")
        ));
    }
}
