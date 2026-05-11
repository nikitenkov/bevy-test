use std::str::FromStr;

use bevy::asset::{AssetPlugin, io::file::FileAssetReader};
use ron::value::RawValue;
use serde::Deserialize;

use super::progression::{default_progression_payload, leak_progression_payload};
use super::provenance::ProceduralGenerationProvenance;
use super::spec::{
    CitizenSpec, ConstructionSiteSpec, HouseholdCoupleSpec, HouseholdSpec, LaborPrioritySpec,
    PlacedBuildingSpec, ResourceNodeSpec, ScenarioDefinition, ScenarioProgressionAction,
    ScenarioProgressionCondition, ScenarioProgressionPolicy, ScenarioProgressionStage,
    ScenarioSettlementControlKind, ScenarioSettlementDefinition, ScenarioStorageAnchorSpec,
    SpawnRegionSpec, TerrainFeatureResourceStandRecoverySpec, TerrainFeatureResourceStandSpec,
    TerrainFeatureSpec, WildlifeSpawnSpec, WorkstationBufferSeedSpec,
};
use super::starter_templates::StarterSettlementTemplateRegistry;
use crate::gameplay::ai::{
    LivingMaturityStage, LivingSex, NeedCatalog, NeedState, Needs, default_need_catalog,
};
use crate::gameplay::construction::prelude::ConstructionState;
use crate::gameplay::economy::StorageAccess;
use crate::gameplay::settlement::{CitizenLifeStage, CitizenSex, SettlementId, WorkCategory};
use crate::gameplay::world::{
    GridPosition, GridRect, MapDimensions, Season, SettlementSpawnSlot, SpawnRegionRegistry,
    SpawnRegionSlotPolicy, TerrainRegistry, WildlifeSpeciesId, WildlifeSpeciesRegistry,
};
use crate::prelude::*;

pub const SCENARIO_ASSET_DIR: &str = "data/world/scenarios";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScenarioLoadError {
    ReadDirectoryFailed {
        path: Box<str>,
        message: Box<str>,
    },
    ReadFailed {
        path: Box<str>,
        message: Box<str>,
    },
    ParseFailed {
        path: Box<str>,
        message: Box<str>,
    },
    CatalogLoadFailed {
        message: Box<str>,
    },
    InvalidDefinition {
        scenario_id: Box<str>,
        path: Box<str>,
        reason: Box<str>,
    },
    GeneratedStartValidationFailed {
        preset_id: Box<str>,
        seed: u64,
        attempts: u32,
        last_seed: u64,
        last_attempt_provenance: Box<ProceduralGenerationProvenance>,
        reason: Box<str>,
    },
    DuplicateId {
        id: Box<str>,
        first_path: Box<str>,
        duplicate_path: Box<str>,
    },
    NoScenarioAssetsFound {
        path: Box<str>,
    },
    NoProceduralPresetAssetsFound {
        path: Box<str>,
    },
    NoProceduralStartPolicyAssetsFound {
        path: Box<str>,
    },
    NoProceduralLandscapeArchetypeAssetsFound {
        path: Box<str>,
    },
    NoProceduralWorldGrammarAssetsFound {
        path: Box<str>,
    },
    NoStarterSettlementTemplateAssetsFound {
        path: Box<str>,
    },
}

impl fmt::Display for ScenarioLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReadDirectoryFailed { path, message } => {
                write!(
                    f,
                    "failed to read scenario asset directory {path}: {message}"
                )
            }
            Self::ReadFailed { path, message } => {
                write!(f, "failed to read scenario asset {path}: {message}")
            }
            Self::ParseFailed { path, message } => {
                write!(f, "failed to parse scenario asset {path}: {message}")
            }
            Self::CatalogLoadFailed { message } => {
                write!(f, "failed to load scenario catalogs: {message}")
            }
            Self::InvalidDefinition {
                scenario_id,
                path,
                reason,
            } => {
                write!(
                    f,
                    "invalid definition for scenario `{scenario_id}` in {path}: {reason}"
                )
            }
            Self::GeneratedStartValidationFailed {
                preset_id,
                seed,
                attempts,
                last_seed,
                last_attempt_provenance,
                reason,
            } => write!(
                f,
                "generated start preset `{preset_id}` failed validation after {attempts} attempt(s) starting from seed {seed} (last seed {last_seed}); provenance: {}; {reason}",
                last_attempt_provenance.summary()
            ),
            Self::DuplicateId {
                id,
                first_path,
                duplicate_path,
            } => write!(
                f,
                "duplicate scenario id `{id}` in {duplicate_path} (already declared in {first_path})"
            ),
            Self::NoScenarioAssetsFound { path } => {
                write!(f, "no scenario assets found under {path}")
            }
            Self::NoProceduralPresetAssetsFound { path } => {
                write!(f, "no procedural start preset assets found under {path}")
            }
            Self::NoProceduralStartPolicyAssetsFound { path } => {
                write!(f, "no procedural start policy assets found under {path}")
            }
            Self::NoProceduralLandscapeArchetypeAssetsFound { path } => {
                write!(
                    f,
                    "no procedural landscape archetype assets found under {path}"
                )
            }
            Self::NoProceduralWorldGrammarAssetsFound { path } => {
                write!(f, "no procedural world grammar assets found under {path}")
            }
            Self::NoStarterSettlementTemplateAssetsFound { path } => {
                write!(
                    f,
                    "no starter settlement template assets found under {path}"
                )
            }
        }
    }
}

impl std::error::Error for ScenarioLoadError {}

pub struct LoadedScenarioAsset {
    pub id: Box<str>,
    pub path: Box<str>,
    pub label: Box<str>,
    pub description: Box<str>,
    pub definition: &'static ScenarioDefinition,
}

pub fn load_scenarios_from_assets(
    terrain_registry: &TerrainRegistry,
    wildlife_registry: &WildlifeSpeciesRegistry,
    spawn_region_registry: &SpawnRegionRegistry,
) -> Result<Vec<LoadedScenarioAsset>, ScenarioLoadError> {
    let starter_template_registry =
        StarterSettlementTemplateRegistry::try_shared().map_err(|error| error.clone())?;
    let directory = scenario_asset_directory();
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

    let mut loaded = Vec::new();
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
        let asset: ScenarioAsset =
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
        seen_ids.insert(asset.id.clone(), path_string.clone());
        loaded.push(asset.into_loaded(
            path_string.as_ref(),
            terrain_registry,
            wildlife_registry,
            spawn_region_registry,
            starter_template_registry,
        )?);
    }

    if loaded.is_empty() {
        return Err(ScenarioLoadError::NoScenarioAssetsFound {
            path: directory.display().to_string().into_boxed_str(),
        });
    }

    Ok(loaded)
}

#[derive(Debug, Deserialize)]
struct ScenarioAsset {
    id: String,
    label: String,
    description: String,
    map_name: String,
    starting_season: Season,
    dimensions: MapDimensionsAsset,
    starter_clearing_area: GridRectAsset,
    terrain_features: Vec<TerrainFeatureAsset>,
    spawn_regions: Vec<SpawnRegionAsset>,
    resource_nodes: Vec<ResourceNodeAsset>,
    wildlife_spawns: Vec<WildlifeSpawnAsset>,
    settlements: Vec<ScenarioSettlementAsset>,
}

#[derive(Debug, Deserialize)]
struct MapDimensionsAsset {
    width: u32,
    height: u32,
    cell_size: u16,
}

#[derive(Debug, Deserialize)]
struct GridPositionAsset {
    x: i32,
    y: i32,
}

#[derive(Debug, Deserialize)]
struct GridRectAsset {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

#[derive(Debug, Deserialize)]
struct ResourceAmountAsset {
    resource: String,
    amount: u32,
}

#[derive(Debug, Deserialize)]
struct TerrainFeatureAsset {
    name: String,
    kind: String,
    footprint: GridRectAsset,
    resource_stand: Option<TerrainFeatureResourceStandAsset>,
}

#[derive(Debug, Deserialize)]
struct TerrainFeatureResourceStandAsset {
    node_id: String,
    layout: String,
    initial_amount_per_node: u32,
    #[serde(default)]
    recovery: Option<TerrainFeatureResourceStandRecoveryAsset>,
}

#[derive(Debug, Deserialize)]
struct TerrainFeatureResourceStandRecoveryAsset {
    stand_family_id: String,
    target_density_per_100_cells: u16,
    regeneration_bias: super::spec::ForestStandRegenerationBias,
}

#[derive(Debug, Deserialize)]
struct ResourceNodeAsset {
    node_id: String,
    position: GridPositionAsset,
    initial_amount_override: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct WildlifeSpawnAsset {
    species: WildlifeSpeciesId,
    #[serde(default)]
    herd_key: Option<String>,
    #[serde(default)]
    sex: Option<LivingSex>,
    #[serde(default)]
    maturity_stage: Option<LivingMaturityStage>,
    position: GridPositionAsset,
    habitat: GridRectAsset,
    water_access: GridRectAsset,
    speed: f32,
    roam_start_index: u8,
}

#[derive(Debug, Deserialize)]
struct SpawnRegionAsset {
    name: String,
    kind: String,
    area: GridRectAsset,
    slot: Option<u8>,
}

#[derive(Debug, Deserialize)]
struct CitizenAsset {
    name: String,
    position: GridPositionAsset,
    life_stage: CitizenLifeStage,
    sex: CitizenSex,
    parents: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct HouseholdCoupleAsset {
    first_parent: String,
    second_parent: String,
}

#[derive(Debug, Deserialize)]
struct HouseholdAsset {
    citizens: Vec<CitizenAsset>,
    residence_building_id: Option<String>,
    birth_couple: Option<HouseholdCoupleAsset>,
}

#[derive(Debug, Deserialize)]
struct PlacedBuildingAsset {
    id: String,
    kind: String,
    position: GridPositionAsset,
}

#[derive(Debug, Deserialize)]
struct ConstructionSiteAsset {
    target: String,
    position: GridPositionAsset,
    state: String,
}

#[derive(Debug, Deserialize)]
struct NeedStateAsset {
    need: String,
    current: f32,
    max: f32,
    critical_threshold: f32,
}

#[derive(Debug, Deserialize)]
struct LaborPriorityAsset {
    category: String,
    priority: i32,
}

#[derive(Debug, Deserialize)]
struct WorkstationBufferSeedAsset {
    building_id: String,
    inputs: Vec<ResourceAmountAsset>,
}

#[derive(Debug, Deserialize)]
struct ScenarioStorageAnchorAsset {
    position: GridPositionAsset,
    access: String,
    contents: Vec<ResourceAmountAsset>,
    starter_stash: bool,
}

#[derive(Debug, Deserialize)]
enum ScenarioSettlementControlAsset {
    PlayerControlled,
    AiControlled,
}

#[derive(Debug, Deserialize)]
enum ScenarioProgressionPolicyAsset {
    Once,
    Repeatable,
}

#[derive(Debug, Deserialize)]
struct ScenarioProgressionConditionAsset {
    id: String,
    #[serde(default = "default_progression_payload")]
    payload: Box<RawValue>,
}

#[derive(Debug, Deserialize)]
struct ScenarioProgressionActionAsset {
    id: String,
    #[serde(default = "default_progression_payload")]
    payload: Box<RawValue>,
}

#[derive(Debug, Deserialize)]
struct ScenarioProgressionStageAsset {
    id: String,
    policy: ScenarioProgressionPolicyAsset,
    conditions: Vec<ScenarioProgressionConditionAsset>,
    actions: Vec<ScenarioProgressionActionAsset>,
}

#[derive(Debug, Deserialize)]
struct ScenarioSettlementAsset {
    id: u64,
    settlement_name: String,
    control: ScenarioSettlementControlAsset,
    position: GridPositionAsset,
    spawn_slot: u8,
    #[serde(default)]
    starter_template_id: Option<String>,
    households: Vec<HouseholdAsset>,
    buildings: Vec<PlacedBuildingAsset>,
    sites: Vec<ConstructionSiteAsset>,
    storage_anchors: Vec<ScenarioStorageAnchorAsset>,
    resource_targets: Vec<ResourceAmountAsset>,
    unlocks: Vec<String>,
    needs: Option<Vec<NeedStateAsset>>,
    labor_priorities: Vec<LaborPriorityAsset>,
    workstation_buffer_seeds: Vec<WorkstationBufferSeedAsset>,
    progression_stages: Vec<ScenarioProgressionStageAsset>,
}

impl ScenarioAsset {
    fn into_loaded(
        self,
        scenario_path: &str,
        terrain_registry: &TerrainRegistry,
        wildlife_registry: &WildlifeSpeciesRegistry,
        spawn_region_registry: &SpawnRegionRegistry,
        starter_template_registry: &StarterSettlementTemplateRegistry,
    ) -> Result<LoadedScenarioAsset, ScenarioLoadError> {
        self.validate(spawn_region_registry)
            .map_err(|error| error.with_path(scenario_path))?;
        let scenario_id = self.id.clone();
        let definition = ScenarioDefinition {
            map_name: leak_str(self.map_name),
            starting_season: self.starting_season,
            dimensions: self.dimensions.into_runtime(),
            starter_clearing_area: self.starter_clearing_area.into_runtime(),
            world_regions: Arc::from([]),
            region_connections: Arc::from([]),
            world_points_of_interest: Arc::from([]),
            settlement_candidates: Arc::from([]),
            world_tags: Arc::from([]),
            terrain_features: self
                .terrain_features
                .into_iter()
                .map(|feature| feature.into_runtime(&scenario_id, terrain_registry))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| error.with_path(scenario_path))?
                .into(),
            spawn_regions: self
                .spawn_regions
                .into_iter()
                .map(|region| region.into_runtime(&scenario_id, spawn_region_registry))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| error.with_path(scenario_path))?
                .into(),
            resource_nodes: self
                .resource_nodes
                .into_iter()
                .map(ResourceNodeAsset::into_runtime)
                .collect::<Vec<_>>()
                .into(),
            wildlife_spawns: self
                .wildlife_spawns
                .into_iter()
                .map(|wildlife| wildlife.into_runtime(&scenario_id, wildlife_registry))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| error.with_path(scenario_path))?
                .into(),
            settlements: self
                .settlements
                .into_iter()
                .map(|settlement| settlement.into_runtime(&scenario_id, starter_template_registry))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| error.with_path(scenario_path))?
                .into(),
        };

        Ok(LoadedScenarioAsset {
            id: self.id.into_boxed_str(),
            path: scenario_path.to_string().into_boxed_str(),
            label: self.label.into_boxed_str(),
            description: self.description.into_boxed_str(),
            // The shared registry is process-lifetime, so these authored definitions can be
            // intentionally leaked once during startup and then borrowed as static scenario data.
            definition: Box::leak(Box::new(definition)),
        })
    }

    fn validate(&self, registry: &SpawnRegionRegistry) -> Result<(), ScenarioLoadError> {
        let mut settlement_region_slots = BTreeSet::new();
        for region in &self.spawn_regions {
            let kind = registry.resolve(&region.kind).map_err(|_| {
                invalid_definition(
                    &self.id,
                    format!("unknown spawn region kind `{}`", region.kind),
                )
            })?;
            match registry.definition(kind).slot_policy() {
                SpawnRegionSlotPolicy::Required => {
                    let Some(slot) = region.slot else {
                        return Err(invalid_definition(
                            &self.id,
                            format!("spawn region `{}` must declare a spawn slot", region.name),
                        ));
                    };
                    if !settlement_region_slots.insert(slot) {
                        return Err(invalid_definition(
                            &self.id,
                            format!("duplicate settlement spawn region slot `{slot}`"),
                        ));
                    }
                }
                SpawnRegionSlotPolicy::Forbidden => {
                    if region.slot.is_some() {
                        return Err(invalid_definition(
                            &self.id,
                            format!(
                                "spawn region `{}` must not declare a settlement spawn slot",
                                region.name
                            ),
                        ));
                    }
                }
            }
        }

        let mut player_controlled_settlements = 0usize;
        let mut settlement_ids = BTreeSet::new();
        let mut settlement_slots = BTreeSet::new();
        for settlement in &self.settlements {
            if !settlement_ids.insert(settlement.id) {
                return Err(invalid_definition(
                    &self.id,
                    format!("duplicate authored settlement id `{}`", settlement.id),
                ));
            }
            if !settlement_slots.insert(settlement.spawn_slot) {
                return Err(invalid_definition(
                    &self.id,
                    format!(
                        "duplicate authored settlement spawn slot `{}`",
                        settlement.spawn_slot
                    ),
                ));
            }
            if !settlement_region_slots.contains(&settlement.spawn_slot) {
                return Err(invalid_definition(
                    &self.id,
                    format!(
                        "settlement `{}` references missing spawn region slot `{}`",
                        settlement.settlement_name, settlement.spawn_slot
                    ),
                ));
            }
            if matches!(
                settlement.control,
                ScenarioSettlementControlAsset::PlayerControlled
            ) {
                player_controlled_settlements += 1;
            }
            validate_settlement(&self.id, settlement)?;
        }

        if player_controlled_settlements != 1 {
            return Err(invalid_definition(
                &self.id,
                format!(
                    "expected exactly one player-controlled settlement, found {player_controlled_settlements}"
                ),
            ));
        }

        for slot in settlement_region_slots {
            if !settlement_slots.contains(&slot) {
                return Err(invalid_definition(
                    &self.id,
                    format!("spawn region slot `{slot}` has no authored settlement"),
                ));
            }
        }

        Ok(())
    }
}

fn validate_settlement(
    scenario_id: &str,
    settlement: &ScenarioSettlementAsset,
) -> Result<(), ScenarioLoadError> {
    if let Some(template_id) = settlement.starter_template_id.as_deref() {
        if template_id.trim().is_empty() {
            return Err(invalid_definition(
                scenario_id,
                format!(
                    "settlement `{}` starter template id must not be empty",
                    settlement.settlement_name
                ),
            ));
        }
        if !settlement.households.is_empty()
            || !settlement.buildings.is_empty()
            || !settlement.sites.is_empty()
            || !settlement.storage_anchors.is_empty()
            || !settlement.resource_targets.is_empty()
            || !settlement.unlocks.is_empty()
            || settlement.needs.is_some()
            || !settlement.labor_priorities.is_empty()
            || !settlement.workstation_buffer_seeds.is_empty()
        {
            return Err(invalid_definition(
                scenario_id,
                format!(
                    "settlement `{}` must not declare direct starter content alongside starter template `{template_id}`",
                    settlement.settlement_name
                ),
            ));
        }
        validate_progression_stages(scenario_id, settlement)?;
        return Ok(());
    }

    let mut building_ids = BTreeSet::new();
    for building in &settlement.buildings {
        if !building_ids.insert(building.id.as_str()) {
            return Err(invalid_definition(
                scenario_id,
                format!(
                    "settlement `{}` repeats building id `{}`",
                    settlement.settlement_name, building.id
                ),
            ));
        }
    }

    let mut citizen_names = BTreeSet::new();
    for household in &settlement.households {
        if let Some(residence_building_id) = household.residence_building_id.as_deref()
            && !building_ids.contains(residence_building_id)
        {
            return Err(invalid_definition(
                scenario_id,
                format!(
                    "a household in settlement `{}` references missing residence building `{residence_building_id}`",
                    settlement.settlement_name
                ),
            ));
        }

        for citizen in &household.citizens {
            if !citizen_names.insert(citizen.name.as_str()) {
                return Err(invalid_definition(
                    scenario_id,
                    format!(
                        "settlement `{}` repeats citizen name `{}`",
                        settlement.settlement_name, citizen.name
                    ),
                ));
            }
        }
    }

    for household in &settlement.households {
        if let Some(couple) = &household.birth_couple {
            for parent in [&couple.first_parent, &couple.second_parent] {
                if !citizen_names.contains(parent.as_str()) {
                    return Err(invalid_definition(
                        scenario_id,
                        format!(
                            "a household in settlement `{}` references unknown birth-couple citizen `{parent}`",
                            settlement.settlement_name
                        ),
                    ));
                }
            }
        }

        for citizen in &household.citizens {
            for parent in &citizen.parents {
                if !citizen_names.contains(parent.as_str()) {
                    return Err(invalid_definition(
                        scenario_id,
                        format!(
                            "citizen `{}` in settlement `{}` references unknown parent `{parent}`",
                            citizen.name, settlement.settlement_name
                        ),
                    ));
                }
            }
        }
    }

    for seed in &settlement.workstation_buffer_seeds {
        if !building_ids.contains(seed.building_id.as_str()) {
            return Err(invalid_definition(
                scenario_id,
                format!(
                    "settlement `{}` references missing workstation seed building `{}`",
                    settlement.settlement_name, seed.building_id
                ),
            ));
        }
    }

    validate_progression_stages(scenario_id, settlement)?;
    Ok(())
}

fn validate_progression_stages(
    scenario_id: &str,
    settlement: &ScenarioSettlementAsset,
) -> Result<(), ScenarioLoadError> {
    let mut stage_ids = BTreeSet::new();
    for stage in &settlement.progression_stages {
        if !stage_ids.insert(stage.id.as_str()) {
            return Err(invalid_definition(
                scenario_id,
                format!(
                    "settlement `{}` repeats progression stage id `{}`",
                    settlement.settlement_name, stage.id
                ),
            ));
        }
        if stage.conditions.is_empty() {
            return Err(invalid_definition(
                scenario_id,
                format!(
                    "progression stage `{}` in settlement `{}` must declare at least one condition",
                    stage.id, settlement.settlement_name
                ),
            ));
        }
        if stage.actions.is_empty() {
            return Err(invalid_definition(
                scenario_id,
                format!(
                    "progression stage `{}` in settlement `{}` must declare at least one action",
                    stage.id, settlement.settlement_name
                ),
            ));
        }
    }

    Ok(())
}

impl MapDimensionsAsset {
    fn into_runtime(self) -> MapDimensions {
        MapDimensions::new(self.width, self.height, self.cell_size)
    }
}

impl GridPositionAsset {
    fn into_runtime(self) -> GridPosition {
        GridPosition::new(self.x, self.y)
    }
}

impl GridRectAsset {
    fn into_runtime(self) -> GridRect {
        GridRect::new(self.x, self.y, self.width, self.height)
    }
}

impl TerrainFeatureAsset {
    fn into_runtime(
        self,
        scenario_id: &str,
        terrain_registry: &TerrainRegistry,
    ) -> Result<TerrainFeatureSpec, ScenarioLoadError> {
        let kind = terrain_registry.resolve(&self.kind).map_err(|_| {
            invalid_definition(scenario_id, format!("unknown terrain id `{}`", self.kind))
        })?;
        Ok(TerrainFeatureSpec {
            name: leak_str(self.name),
            kind,
            footprint: self.footprint.into_runtime(),
            resource_stand: self
                .resource_stand
                .map(|stand| stand.into_runtime(scenario_id))
                .transpose()?,
        })
    }
}

impl TerrainFeatureResourceStandAsset {
    fn into_runtime(
        self,
        scenario_id: &str,
    ) -> Result<TerrainFeatureResourceStandSpec, ScenarioLoadError> {
        Ok(TerrainFeatureResourceStandSpec {
            node_id: leak_str(self.node_id),
            layout: parse_authored_enum(scenario_id, &self.layout, "forest stand layout")?,
            initial_amount_per_node: self.initial_amount_per_node,
            recovery: self
                .recovery
                .map(|recovery| recovery.into_runtime(scenario_id))
                .transpose()?,
        })
    }
}

impl TerrainFeatureResourceStandRecoveryAsset {
    fn into_runtime(
        self,
        scenario_id: &str,
    ) -> Result<TerrainFeatureResourceStandRecoverySpec, ScenarioLoadError> {
        if self.stand_family_id.trim().is_empty() {
            return Err(invalid_definition(
                scenario_id,
                "forest stand recovery family id must not be empty",
            ));
        }
        if self.target_density_per_100_cells == 0 {
            return Err(invalid_definition(
                scenario_id,
                "forest stand recovery target density per 100 cells must be greater than zero",
            ));
        }
        Ok(TerrainFeatureResourceStandRecoverySpec::new(
            leak_str(self.stand_family_id),
            self.target_density_per_100_cells,
            self.regeneration_bias,
        ))
    }
}

impl SpawnRegionAsset {
    fn into_runtime(
        self,
        scenario_id: &str,
        registry: &SpawnRegionRegistry,
    ) -> Result<SpawnRegionSpec, ScenarioLoadError> {
        let kind = registry.resolve(&self.kind).map_err(|_| {
            invalid_definition(
                scenario_id,
                format!("unknown spawn region kind `{}`", self.kind),
            )
        })?;
        Ok(SpawnRegionSpec {
            name: leak_str(self.name),
            kind,
            area: self.area.into_runtime(),
            slot: self.slot.map(SettlementSpawnSlot),
        })
    }
}

impl ResourceNodeAsset {
    fn into_runtime(self) -> ResourceNodeSpec {
        ResourceNodeSpec {
            node_id: leak_str(self.node_id),
            position: self.position.into_runtime(),
            initial_amount_override: self.initial_amount_override,
        }
    }
}

impl WildlifeSpawnAsset {
    fn into_runtime(
        self,
        scenario_id: &str,
        wildlife_registry: &WildlifeSpeciesRegistry,
    ) -> Result<WildlifeSpawnSpec, ScenarioLoadError> {
        if !wildlife_registry.contains(self.species) {
            return Err(invalid_definition(
                scenario_id,
                format!("unknown wildlife species id `{}`", self.species.raw()),
            ));
        }
        if self
            .herd_key
            .as_deref()
            .is_some_and(|herd_key| herd_key.trim().is_empty())
        {
            return Err(invalid_definition(
                scenario_id,
                "wildlife herd_key must not be empty",
            ));
        }
        Ok(WildlifeSpawnSpec {
            species: self.species,
            herd_key: self.herd_key.map(leak_str),
            sex: self.sex,
            maturity_stage: self.maturity_stage,
            position: self.position.into_runtime(),
            habitat: self.habitat.into_runtime(),
            water_access: self.water_access.into_runtime(),
            speed: self.speed,
            roam_start_index: self.roam_start_index,
        })
    }
}

impl HouseholdAsset {
    fn into_runtime(self) -> HouseholdSpec {
        HouseholdSpec {
            citizens: self
                .citizens
                .into_iter()
                .map(CitizenAsset::into_runtime)
                .collect::<Vec<_>>()
                .into(),
            residence_building_id: self.residence_building_id.map(leak_str),
            birth_couple: self.birth_couple.map(HouseholdCoupleAsset::into_runtime),
        }
    }
}

impl CitizenAsset {
    fn into_runtime(self) -> CitizenSpec {
        CitizenSpec {
            name: leak_str(self.name),
            position: self.position.into_runtime(),
            life_stage: self.life_stage,
            sex: self.sex,
            parents: self
                .parents
                .into_iter()
                .map(leak_str)
                .collect::<Vec<_>>()
                .into(),
        }
    }
}

impl HouseholdCoupleAsset {
    fn into_runtime(self) -> HouseholdCoupleSpec {
        HouseholdCoupleSpec {
            first_parent: leak_str(self.first_parent),
            second_parent: leak_str(self.second_parent),
        }
    }
}

impl PlacedBuildingAsset {
    fn into_runtime(self, _scenario_id: &str) -> Result<PlacedBuildingSpec, ScenarioLoadError> {
        Ok(PlacedBuildingSpec {
            id: leak_str(self.id),
            kind: leak_str(self.kind),
            position: self.position.into_runtime(),
        })
    }
}

impl ConstructionSiteAsset {
    fn into_runtime(self, scenario_id: &str) -> Result<ConstructionSiteSpec, ScenarioLoadError> {
        Ok(ConstructionSiteSpec {
            target: leak_str(self.target),
            position: self.position.into_runtime(),
            state: parse_construction_state(scenario_id, &self.state)?,
        })
    }
}

impl LaborPriorityAsset {
    fn into_runtime(self, scenario_id: &str) -> Result<LaborPrioritySpec, ScenarioLoadError> {
        Ok(LaborPrioritySpec {
            category: parse_work_category(scenario_id, &self.category)?,
            priority: self.priority,
        })
    }
}

impl WorkstationBufferSeedAsset {
    fn into_runtime(self) -> WorkstationBufferSeedSpec {
        WorkstationBufferSeedSpec {
            building_id: leak_str(self.building_id),
            inputs: arc_resource_amounts(self.inputs),
        }
    }
}

impl ScenarioStorageAnchorAsset {
    fn into_runtime(
        self,
        scenario_id: &str,
    ) -> Result<ScenarioStorageAnchorSpec, ScenarioLoadError> {
        Ok(ScenarioStorageAnchorSpec {
            position: self.position.into_runtime(),
            access: parse_storage_access(scenario_id, &self.access)?,
            contents: arc_resource_amounts(self.contents),
            starter_stash: self.starter_stash,
        })
    }
}

impl ScenarioSettlementAsset {
    fn into_runtime(
        self,
        scenario_id: &str,
        starter_template_registry: &StarterSettlementTemplateRegistry,
    ) -> Result<ScenarioSettlementDefinition, ScenarioLoadError> {
        let control = match self.control {
            ScenarioSettlementControlAsset::PlayerControlled => {
                ScenarioSettlementControlKind::PlayerControlled
            }
            ScenarioSettlementControlAsset::AiControlled => {
                ScenarioSettlementControlKind::AiControlled
            }
        };
        let settlement_name = leak_str(self.settlement_name);
        let position = self.position.into_runtime();
        let spawn_slot = SettlementSpawnSlot(self.spawn_slot);
        let progression_stages = self
            .progression_stages
            .into_iter()
            .map(|stage| stage.into_runtime(scenario_id))
            .collect::<Result<Vec<_>, _>>()?
            .into();

        if let Some(template_id) = self.starter_template_id {
            let template = starter_template_registry.template(&template_id).ok_or_else(|| {
                invalid_definition(
                    scenario_id,
                    format!(
                        "settlement `{settlement_name}` references unknown starter template `{template_id}`"
                    ),
                )
            })?;
            return Ok(template.instantiate_spec(
                SettlementId::new(self.id),
                settlement_name,
                control,
                position,
                spawn_slot,
                progression_stages,
            ));
        }

        Ok(ScenarioSettlementDefinition {
            id: SettlementId::new(self.id),
            settlement_name,
            control,
            position,
            spawn_slot,
            households: self
                .households
                .into_iter()
                .map(HouseholdAsset::into_runtime)
                .collect::<Vec<_>>()
                .into(),
            buildings: self
                .buildings
                .into_iter()
                .map(|building| building.into_runtime(scenario_id))
                .collect::<Result<Vec<_>, _>>()?
                .into(),
            sites: self
                .sites
                .into_iter()
                .map(|site| site.into_runtime(scenario_id))
                .collect::<Result<Vec<_>, _>>()?
                .into(),
            storage_anchors: self
                .storage_anchors
                .into_iter()
                .map(|anchor| anchor.into_runtime(scenario_id))
                .collect::<Result<Vec<_>, _>>()?
                .into(),
            resource_targets: arc_resource_amounts(self.resource_targets),
            unlocks: self
                .unlocks
                .into_iter()
                .map(|unlock| {
                    default_unlock_catalog()
                        .resolve(&unlock)
                        .map_err(|error| invalid_definition(scenario_id, error))
                })
                .collect::<Result<Vec<_>, _>>()?
                .into(),
            needs: self
                .needs
                .map(|needs| build_needs(scenario_id, needs))
                .transpose()?,
            labor_priorities: self
                .labor_priorities
                .into_iter()
                .map(|priority| priority.into_runtime(scenario_id))
                .collect::<Result<Vec<_>, _>>()?
                .into(),
            workstation_buffer_seeds: self
                .workstation_buffer_seeds
                .into_iter()
                .map(WorkstationBufferSeedAsset::into_runtime)
                .collect::<Vec<_>>()
                .into(),
            progression_stages,
        })
    }
}

impl ScenarioProgressionStageAsset {
    fn into_runtime(
        self,
        scenario_id: &str,
    ) -> Result<ScenarioProgressionStage, ScenarioLoadError> {
        Ok(ScenarioProgressionStage {
            id: leak_str(self.id),
            policy: match self.policy {
                ScenarioProgressionPolicyAsset::Once => ScenarioProgressionPolicy::Once,
                ScenarioProgressionPolicyAsset::Repeatable => ScenarioProgressionPolicy::Repeatable,
            },
            conditions: self
                .conditions
                .into_iter()
                .map(ScenarioProgressionConditionAsset::into_runtime)
                .collect::<Vec<_>>()
                .into(),
            actions: self
                .actions
                .into_iter()
                .map(|action| action.into_runtime(scenario_id))
                .collect::<Result<Vec<_>, _>>()?
                .into(),
        })
    }
}

impl ScenarioProgressionConditionAsset {
    fn into_runtime(self) -> ScenarioProgressionCondition {
        ScenarioProgressionCondition::new(leak_str(self.id), leak_progression_payload(self.payload))
    }
}

impl ScenarioProgressionActionAsset {
    fn into_runtime(
        self,
        _scenario_id: &str,
    ) -> Result<ScenarioProgressionAction, ScenarioLoadError> {
        Ok(ScenarioProgressionAction::new(
            leak_str(self.id),
            leak_progression_payload(self.payload),
        ))
    }
}

fn build_needs(
    scenario_id: &str,
    entries: Vec<NeedStateAsset>,
) -> Result<Needs, ScenarioLoadError> {
    Ok(Needs::from_entries(
        entries
            .into_iter()
            .map(|entry| {
                let need = resolve_need_id(scenario_id, &entry.need)?;
                Ok((
                    need,
                    NeedState {
                        current: entry.current,
                        max: entry.max,
                        critical_threshold: entry.critical_threshold,
                    },
                ))
            })
            .collect::<Result<Vec<_>, ScenarioLoadError>>()?,
    ))
}

fn arc_resource_amounts(entries: Vec<ResourceAmountAsset>) -> Arc<[(&'static str, u32)]> {
    entries
        .into_iter()
        .map(|entry| (leak_str(entry.resource), entry.amount))
        .collect::<Vec<_>>()
        .into()
}

fn leak_str(value: String) -> &'static str {
    Box::leak(value.into_boxed_str())
}

fn invalid_definition(scenario_id: &str, reason: impl Into<Box<str>>) -> ScenarioLoadError {
    ScenarioLoadError::InvalidDefinition {
        scenario_id: scenario_id.to_string().into_boxed_str(),
        path: String::new().into_boxed_str(),
        reason: reason.into(),
    }
}

impl ScenarioLoadError {
    fn with_path(self, scenario_path: &str) -> Self {
        match self {
            Self::InvalidDefinition {
                scenario_id,
                path,
                reason,
            } if path.is_empty() => Self::InvalidDefinition {
                scenario_id,
                path: scenario_path.to_string().into_boxed_str(),
                reason,
            },
            other => other,
        }
    }
}

fn parse_construction_state(
    scenario_id: &str,
    value: &str,
) -> Result<ConstructionState, ScenarioLoadError> {
    parse_authored_enum(scenario_id, value, "construction state")
}

fn parse_storage_access(
    scenario_id: &str,
    value: &str,
) -> Result<StorageAccess, ScenarioLoadError> {
    StorageAccess::from_str(value)
        .map_err(|_| ())
        .or_else(|_| {
            let normalized = authored_camel_case_to_snake_case(value);
            StorageAccess::from_str(&normalized).map_err(|_| ())
        })
        .map_err(|_| invalid_definition(scenario_id, format!("unknown storage access `{value}`")))
}

fn parse_work_category(scenario_id: &str, value: &str) -> Result<WorkCategory, ScenarioLoadError> {
    WorkCategory::from_str(value)
        .map_err(|_| invalid_definition(scenario_id, format!("unknown work category `{value}`")))
}

fn resolve_need_id(
    scenario_id: &str,
    value: &str,
) -> Result<crate::gameplay::ai::NeedId, ScenarioLoadError> {
    resolve_need_id_in_catalog(default_need_catalog(), scenario_id, value)
}

fn resolve_need_id_in_catalog(
    catalog: &NeedCatalog,
    scenario_id: &str,
    value: &str,
) -> Result<crate::gameplay::ai::NeedId, ScenarioLoadError> {
    catalog
        .resolve(value)
        .ok_or_else(|| invalid_definition(scenario_id, format!("unknown need id `{value}`")))
}

fn parse_authored_enum<T>(
    scenario_id: &str,
    value: &str,
    kind: &str,
) -> Result<T, ScenarioLoadError>
where
    T: FromStr,
{
    T::from_str(value)
        .map_err(|_| invalid_definition(scenario_id, format!("unknown {kind} `{value}`")))
}

fn authored_camel_case_to_snake_case(value: &str) -> String {
    let mut normalized = String::with_capacity(value.len() + 4);
    for (index, ch) in value.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if index > 0 {
                normalized.push('_');
            }
            normalized.push(ch.to_ascii_lowercase());
        } else {
            normalized.push(ch);
        }
    }
    normalized
}

fn scenario_asset_directory() -> std::path::PathBuf {
    FileAssetReader::get_base_path()
        .join(Path::new(&AssetPlugin::default().file_path))
        .join(SCENARIO_ASSET_DIR)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::ai::NeedCatalog;
    use crate::gameplay::world::{SpawnRegionRegistry, TerrainKind};

    #[test]
    fn strum_enum_parsers_accept_existing_authored_strings() {
        assert_eq!(
            parse_authored_enum::<crate::gameplay::world::bootstrap::spec::TerrainFeatureResourceStandLayoutKind>(
                "scenario",
                "forest_cluster_grid_3x3",
                "forest stand layout",
            )
            .unwrap(),
            crate::gameplay::world::bootstrap::spec::TerrainFeatureResourceStandLayoutKind::ForestClusterGrid3x3
        );
        assert_eq!(
            parse_construction_state("scenario", "UnderConstruction").unwrap(),
            ConstructionState::UnderConstruction
        );
        assert_eq!(
            parse_storage_access("scenario", "CommittedDestination").unwrap(),
            StorageAccess::CommittedDestination
        );
        assert_eq!(
            parse_work_category("scenario", "gathering").unwrap(),
            WorkCategory::Gathering
        );
        assert_eq!(
            resolve_need_id("scenario", "hunger").unwrap(),
            crate::gameplay::ai::need_ids::HUNGER
        );
    }

    #[test]
    fn authored_enum_parser_preserves_unknown_variant_message() {
        assert_eq!(
            parse_work_category("sandbox", "smithing").unwrap_err(),
            invalid_definition("sandbox", "unknown work category `smithing`")
        );
        assert_eq!(
            parse_authored_enum::<
                crate::gameplay::world::bootstrap::spec::TerrainFeatureResourceStandLayoutKind,
            >("sandbox", "mystery_layout", "forest stand layout",)
            .unwrap_err(),
            invalid_definition("sandbox", "unknown forest stand layout `mystery_layout`")
        );
    }

    #[test]
    fn need_id_resolution_uses_the_catalog_instead_of_a_hardcoded_allow_list() {
        let mut catalog = NeedCatalog::default();
        catalog.register_defaults();
        let fixture = catalog.register("crafting_focus");

        assert_eq!(
            resolve_need_id_in_catalog(&catalog, "scenario", "crafting_focus").unwrap(),
            fixture
        );
        assert_eq!(
            resolve_need_id("scenario", "hunger").unwrap(),
            crate::gameplay::ai::need_ids::HUNGER
        );
    }

    #[test]
    fn existing_authored_scenario_wildlife_assets_keep_default_metadata() {
        let scenarios = load_scenarios_from_assets(
            TerrainRegistry::shared(),
            WildlifeSpeciesRegistry::shared(),
            SpawnRegionRegistry::shared(),
        )
        .expect("scenario assets should load");

        for scenario_id in ["guided_opening", "sandbox"] {
            let scenario = scenarios
                .iter()
                .find(|scenario| scenario.id.as_ref() == scenario_id)
                .unwrap_or_else(|| panic!("scenario `{scenario_id}` should be loaded"));
            assert!(!scenario.definition.wildlife_spawns.is_empty());
            assert!(scenario.definition.wildlife_spawns.iter().all(|spawn| {
                spawn.herd_key.is_none() && spawn.sex.is_none() && spawn.maturity_stage.is_none()
            }));
        }
    }

    #[test]
    fn wildlife_spawn_asset_accepts_optional_herd_and_demographic_metadata() {
        let asset = ron::from_str::<WildlifeSpawnAsset>(
            r#"
            WildlifeSpawnAsset(
                species: "deer",
                herd_key: Some("north_forest_deer"),
                sex: Some(Female),
                maturity_stage: Some(Juvenile),
                position: GridPositionAsset(x: 12, y: 8),
                habitat: GridRectAsset(x: 10, y: 6, width: 5, height: 4),
                water_access: GridRectAsset(x: 8, y: 7, width: 2, height: 3),
                speed: 2.75,
                roam_start_index: 3,
            )
            "#,
        )
        .expect("wildlife spawn asset should parse optional metadata");

        let spec = asset
            .into_runtime("fixture", WildlifeSpeciesRegistry::shared())
            .expect("wildlife spawn asset should resolve");

        assert_eq!(spec.herd_key, Some("north_forest_deer"));
        assert_eq!(spec.sex, Some(LivingSex::Female));
        assert_eq!(spec.maturity_stage, Some(LivingMaturityStage::Juvenile));
        assert_eq!(spec.position, GridPosition::new(12, 8));
        assert_eq!(spec.habitat, GridRect::new(10, 6, 5, 4));
    }

    #[test]
    fn wildlife_spawn_asset_rejects_blank_herd_keys() {
        let asset = WildlifeSpawnAsset {
            species: WildlifeSpeciesId::from_authored_key("deer"),
            herd_key: Some("   ".to_string()),
            sex: None,
            maturity_stage: None,
            position: GridPositionAsset { x: 12, y: 8 },
            habitat: GridRectAsset {
                x: 10,
                y: 6,
                width: 5,
                height: 4,
            },
            water_access: GridRectAsset {
                x: 8,
                y: 7,
                width: 2,
                height: 3,
            },
            speed: 2.75,
            roam_start_index: 3,
        };

        let error = match asset.into_runtime("fixture", WildlifeSpeciesRegistry::shared()) {
            Ok(_) => panic!("blank herd_key should be rejected"),
            Err(error) => error,
        };

        assert_eq!(
            error,
            invalid_definition("fixture", "wildlife herd_key must not be empty")
        );
    }

    #[test]
    fn fixture_spawn_region_kind_loads_into_runtime_specs_end_to_end() {
        let registry = SpawnRegionRegistry::from_asset(
            ron::from_str(
                r#"
                SpawnRegionCatalogAsset(
                    spawn_regions: [
                        SpawnRegionDescriptorAsset(
                            id: "settlement_start",
                            label: "Settlement Start",
                            slot_policy: required,
                            density: 1,
                            allowed_terrain: [],
                            adjacency_rules: [],
                            spawn_tags: ["settlement", "starter"],
                        ),
                        SpawnRegionDescriptorAsset(
                            id: "wildlife_habitat",
                            label: "Wildlife Habitat",
                            slot_policy: forbidden,
                            density: 6,
                            allowed_terrain: [],
                            adjacency_rules: [(
                                terrain: "water",
                                max_distance: 1,
                            )],
                            spawn_tags: ["wildlife", "habitat"],
                        ),
                        SpawnRegionDescriptorAsset(
                            id: "fixture_riverside_gather",
                            label: "Riverside Gather Zone",
                            slot_policy: forbidden,
                            density: 3,
                            allowed_terrain: ["dense_forest"],
                            adjacency_rules: [(
                                terrain: "water",
                                max_distance: 2,
                            )],
                            spawn_tags: ["wildlife", "gather", "fixture"],
                        ),
                    ],
                )
                "#,
            )
            .expect("fixture spawn region catalog should parse"),
        )
        .expect("fixture spawn region registry should load");
        let asset = SpawnRegionAsset {
            name: "Fixture Riverside Gather".to_string(),
            kind: "fixture_riverside_gather".to_string(),
            area: GridRectAsset {
                x: 10,
                y: 12,
                width: 5,
                height: 4,
            },
            slot: None,
        };

        let spec = asset
            .into_runtime("fixture", &registry)
            .expect("fixture spawn region kind should resolve");
        let descriptor = registry.definition(spec.kind);

        assert_eq!(spec.area, GridRect::new(10, 12, 5, 4));
        assert_eq!(descriptor.label(), "Riverside Gather Zone");
        assert_eq!(descriptor.density(), 3);
        assert_eq!(
            descriptor.allowed_terrain(),
            &[TerrainKind::from_authored_key("dense_forest")]
        );
        assert_eq!(descriptor.adjacency_rules().len(), 1);
        assert_eq!(
            descriptor.adjacency_rules()[0].terrain(),
            TerrainKind::from_authored_key("water")
        );
        assert_eq!(descriptor.adjacency_rules()[0].max_distance(), 2);
        assert!(descriptor.has_spawn_tag("fixture"));
    }
}
