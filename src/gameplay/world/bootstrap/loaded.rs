use bevy::math::IVec2;

use super::contracts::{
    AuthoredLaborPriority, AuthoredScenarioContract, AuthoredScenarioManifest,
    AuthoredScenarioPlayerContract, AuthoredScenarioResourceNode, AuthoredScenarioSettlement,
    AuthoredScenarioStorageAnchor, AuthoredScenarioWildlife, AuthoredScenarioWorldContract,
    AuthoredSettlementCandidate, AuthoredTerrainFeature, AuthoredTerrainFeatureResourceStand,
    AuthoredTerrainFeatureResourceStandRecovery, AuthoredWorkstationBufferSeed,
    AuthoredWorldPointOfInterest, AuthoredWorldRegion, AuthoredWorldRegionConnection,
    ScenarioEcologyMetadata, authored_resource_amounts, authored_resource_node_facets,
    authored_scenario_manifest_from_parts, authored_structure_counts,
    sort_authored_region_connections, sort_authored_settlement_candidates, sort_authored_tags,
    sort_authored_world_points, sort_authored_world_regions,
};
use super::owned::{
    OwnedScenarioDefinition, OwnedScenarioSettlementDefinition, OwnedWorkstationBufferSeedSpec,
};
use super::progression::{compile_progression_action, compile_progression_condition};
use super::provenance::{ProceduralGenerationProvenance, ProceduralGenerationStage};
use super::resource_stands::expand_resource_stand_layout;
use super::spec::{
    LaborPrioritySpec, ScenarioDefinition, ScenarioProgressionPolicy,
    ScenarioSettlementControlKind, SettlementBootstrapRole, SettlementPopulationBand,
    SettlementStockPosture, TerrainFeatureResourceStandLayoutKind,
};
use crate::gameplay::ai::{LivingMaturityStage, LivingSex, Needs};
use crate::gameplay::construction::prelude::{BuildingContentId, ConstructionState};
use crate::gameplay::economy::{self, AuthoredRenewalSpec, NodeCatalog, ResourceCatalog};
use crate::gameplay::settlement::{CitizenLifeStage, CitizenSex, SettlementId};
use crate::gameplay::world::{
    GridPosition, GridRect, HarvestFacetSeed, MapDimensions, Season, SettlementSpawnSlot,
    TerrainKind, TerrainRegistry,
};
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoadedScenarioResourceAmount {
    pub resource: economy::ResourceId,
    pub amount: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedScenarioStorageAnchor {
    pub position: GridPosition,
    pub access: economy::StorageAccess,
    pub contents: Arc<[LoadedScenarioResourceAmount]>,
    pub starter_stash: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedWorkstationBufferSeed {
    pub building_position: GridPosition,
    pub inputs: Arc<[LoadedScenarioResourceAmount]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedTerrainFeature {
    pub name: Box<str>,
    pub kind: TerrainKind,
    pub footprint: GridRect,
    pub resource_stand: Option<LoadedTerrainFeatureResourceStand>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedTerrainFeatureResourceStand {
    pub node_id: Box<str>,
    pub layout: TerrainFeatureResourceStandLayoutKind,
    pub initial_amount_per_node: u32,
    pub recovery: Option<LoadedTerrainFeatureResourceStandRecovery>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedTerrainFeatureResourceStandRecovery {
    pub stand_family_id: Box<str>,
    pub target_density_per_100_cells: u16,
    pub regeneration_bias: super::spec::ForestStandRegenerationBias,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedSpawnRegion {
    pub name: Box<str>,
    pub kind: crate::gameplay::world::SpawnRegionKind,
    pub area: GridRect,
    pub slot: Option<SettlementSpawnSlot>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoadedWildlifeSpawn {
    pub species: crate::gameplay::world::WildlifeSpeciesId,
    pub herd_key: Option<Box<str>>,
    pub sex: Option<LivingSex>,
    pub maturity_stage: Option<LivingMaturityStage>,
    pub position: GridPosition,
    pub habitat: GridRect,
    pub water_access: GridRect,
    pub speed: f32,
    pub roam_start_index: u8,
}

impl LoadedWildlifeSpawn {
    pub fn herd_key_or_default(&self) -> Box<str> {
        self.herd_key
            .clone()
            .unwrap_or_else(|| default_authored_wildlife_herd_key(self.species, self.habitat))
    }
}

pub fn default_authored_wildlife_herd_key(
    species: crate::gameplay::world::WildlifeSpeciesId,
    habitat: GridRect,
) -> Box<str> {
    format!(
        "authored:species-{}:habitat-{}-{}-{}-{}",
        species.raw(),
        habitat.min.x,
        habitat.min.y,
        habitat.size.x,
        habitat.size.y
    )
    .into_boxed_str()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedWorldRegion {
    pub id: Box<str>,
    pub name: Box<str>,
    pub kind: Box<str>,
    pub area: GridRect,
    pub tags: Arc<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedWorldRegionConnection {
    pub from_region_id: Box<str>,
    pub to_region_id: Box<str>,
    pub kind: Box<str>,
    pub tags: Arc<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedWorldPointOfInterest {
    pub id: Box<str>,
    pub name: Box<str>,
    pub kind: Box<str>,
    pub position: GridPosition,
    pub tags: Arc<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedSettlementCandidate {
    pub id: Box<str>,
    pub name: Box<str>,
    pub settlement_id: Option<SettlementId>,
    pub region_id: Box<str>,
    pub position: GridPosition,
    pub area: GridRect,
    pub control: ScenarioSettlementControlKind,
    pub bootstrap_policy: Option<LoadedSettlementBootstrapPolicy>,
    pub selected_start: bool,
    pub tags: Arc<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedSettlementBootstrapPolicy {
    pub policy_id: Box<str>,
    pub policy_label: Box<str>,
    pub role: SettlementBootstrapRole,
    pub population_band: SettlementPopulationBand,
    pub starter_template_id: Option<Box<str>>,
    pub household_count: u16,
    pub citizen_count: u16,
    pub starter_structure_kinds: Arc<[Box<str>]>,
    pub starter_site_targets: Arc<[Box<str>]>,
    pub stock_posture: SettlementStockPosture,
    pub bootstrap_tags: Arc<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedPlacedBuilding {
    pub kind: Box<str>,
    pub position: GridPosition,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedConstructionSite {
    pub target: Box<str>,
    pub position: GridPosition,
    pub state: ConstructionState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedScenarioCitizen {
    pub name: Box<str>,
    pub position: GridPosition,
    pub life_stage: CitizenLifeStage,
    pub sex: CitizenSex,
    pub parent_indices: [Option<usize>; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoadedHouseholdCouple {
    pub first_parent_index: usize,
    pub second_parent_index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedScenarioHousehold {
    pub citizens: Arc<[LoadedScenarioCitizen]>,
    pub residence_building_index: Option<usize>,
    pub birth_couple: Option<LoadedHouseholdCouple>,
}

#[derive(Debug, Clone)]
pub struct LoadedScenarioResourceNode {
    pub kind: economy::ResourceNodeKind,
    pub position: GridPosition,
    pub whole_node_respawn: Option<economy::WholeNodeRespawnPolicy>,
    pub facet_templates: Box<[HarvestFacetSeed]>,
}

#[derive(Clone)]
pub struct ScenarioProgressionCompiledPayload(Arc<dyn std::any::Any + Send + Sync>);

impl ScenarioProgressionCompiledPayload {
    pub fn new<T>(payload: T) -> Self
    where
        T: Send + Sync + 'static,
    {
        Self(Arc::new(payload))
    }

    pub fn downcast_ref<T>(&self) -> Option<&T>
    where
        T: 'static,
    {
        self.0.downcast_ref::<T>()
    }
}

impl fmt::Debug for ScenarioProgressionCompiledPayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ScenarioProgressionCompiledPayload(..)")
    }
}

#[derive(Clone)]
pub struct LoadedScenarioProgressionCondition {
    id: &'static str,
    payload: ScenarioProgressionCompiledPayload,
}

impl LoadedScenarioProgressionCondition {
    pub fn new<T>(id: &'static str, payload: T) -> Self
    where
        T: Send + Sync + 'static,
    {
        Self {
            id,
            payload: ScenarioProgressionCompiledPayload::new(payload),
        }
    }

    pub fn id(&self) -> &'static str {
        self.id
    }

    pub fn payload<T>(&self) -> Option<&T>
    where
        T: 'static,
    {
        self.payload.downcast_ref::<T>()
    }
}

impl fmt::Debug for LoadedScenarioProgressionCondition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoadedScenarioProgressionCondition")
            .field("id", &self.id)
            .finish()
    }
}

#[derive(Clone)]
pub struct LoadedScenarioProgressionAction {
    id: &'static str,
    payload: ScenarioProgressionCompiledPayload,
}

impl LoadedScenarioProgressionAction {
    pub fn new<T>(id: &'static str, payload: T) -> Self
    where
        T: Send + Sync + 'static,
    {
        Self {
            id,
            payload: ScenarioProgressionCompiledPayload::new(payload),
        }
    }

    pub fn id(&self) -> &'static str {
        self.id
    }

    pub fn payload<T>(&self) -> Option<&T>
    where
        T: 'static,
    {
        self.payload.downcast_ref::<T>()
    }
}

impl fmt::Debug for LoadedScenarioProgressionAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoadedScenarioProgressionAction")
            .field("id", &self.id)
            .finish()
    }
}

#[derive(Debug, Clone)]
pub struct LoadedScenarioProgressionStage {
    pub id: &'static str,
    pub policy: ScenarioProgressionPolicy,
    pub conditions: Arc<[LoadedScenarioProgressionCondition]>,
    pub actions: Arc<[LoadedScenarioProgressionAction]>,
}

#[derive(Clone)]
pub struct LoadedScenarioSettlement {
    pub id: SettlementId,
    pub settlement_name: Box<str>,
    pub control: ScenarioSettlementControlKind,
    pub bootstrap_policy: Option<LoadedSettlementBootstrapPolicy>,
    pub position: GridPosition,
    pub spawn_slot: SettlementSpawnSlot,
    pub citizen_count: usize,
    pub household_count: usize,
    pub households: Arc<[LoadedScenarioHousehold]>,
    pub buildings: Arc<[LoadedPlacedBuilding]>,
    pub sites: Arc<[LoadedConstructionSite]>,
    pub storage_anchors: Arc<[LoadedScenarioStorageAnchor]>,
    pub resource_targets: Arc<[LoadedScenarioResourceAmount]>,
    pub unlocks: Arc<[Unlock]>,
    pub needs: Option<Needs>,
    pub labor_priorities: Arc<[LaborPrioritySpec]>,
    pub workstation_buffer_seeds: Arc<[LoadedWorkstationBufferSeed]>,
    pub progression_stages: Arc<[LoadedScenarioProgressionStage]>,
}

impl LoadedScenarioSettlement {
    pub fn occupied_area(&self) -> GridRect {
        let mut min = self.position.coords();
        let mut max_exclusive = self.position.coords() + IVec2::new(1, 1);
        let mut include = |position: GridPosition| {
            let coords = position.coords();
            min.x = min.x.min(coords.x);
            min.y = min.y.min(coords.y);
            max_exclusive.x = max_exclusive.x.max(coords.x.saturating_add(1));
            max_exclusive.y = max_exclusive.y.max(coords.y.saturating_add(1));
        };

        for household in self.households.iter() {
            for citizen in household.citizens.iter() {
                include(citizen.position);
            }
        }
        for building in self.buildings.iter() {
            include(building.position);
        }
        for site in self.sites.iter() {
            include(site.position);
        }
        for anchor in self.storage_anchors.iter() {
            include(anchor.position);
        }

        GridRect::from_min_max_exclusive(min, max_exclusive)
    }
}

#[derive(Clone)]
pub struct LoadedScenarioManifest {
    authored_contract: AuthoredScenarioContract,
    generation_provenance: Option<ProceduralGenerationProvenance>,
    pub map_name: Box<str>,
    pub starting_season: Season,
    pub dimensions: MapDimensions,
    pub starter_clearing_area: GridRect,
    ecology_metadata: Option<ScenarioEcologyMetadata>,
    pub world_regions: Arc<[LoadedWorldRegion]>,
    pub region_connections: Arc<[LoadedWorldRegionConnection]>,
    pub world_points_of_interest: Arc<[LoadedWorldPointOfInterest]>,
    pub settlement_candidates: Arc<[LoadedSettlementCandidate]>,
    pub world_tags: Arc<[Box<str>]>,
    pub terrain_features: Arc<[LoadedTerrainFeature]>,
    pub spawn_regions: Arc<[LoadedSpawnRegion]>,
    pub resource_nodes: Arc<[LoadedScenarioResourceNode]>,
    pub wildlife_spawns: Arc<[LoadedWildlifeSpawn]>,
    pub settlements: Arc<[LoadedScenarioSettlement]>,
}

impl LoadedScenarioManifest {
    pub fn settlement_by_id(&self, settlement_id: SettlementId) -> &LoadedScenarioSettlement {
        self.settlements
            .iter()
            .find(|settlement| settlement.id == settlement_id)
            .unwrap_or_else(|| panic!("missing loaded settlement id {}", settlement_id.raw()))
    }

    pub fn settlement_by_control(
        &self,
        control: ScenarioSettlementControlKind,
    ) -> &LoadedScenarioSettlement {
        self.settlements
            .iter()
            .find(|settlement| settlement.control == control)
            .unwrap_or_else(|| panic!("missing loaded settlement with control {control:?}"))
    }

    pub fn authored_contract(&self) -> AuthoredScenarioContract {
        self.authored_contract.clone()
    }

    pub fn generation_provenance(&self) -> Option<&ProceduralGenerationProvenance> {
        self.generation_provenance.as_ref()
    }

    pub fn push_generation_diagnostic(
        &mut self,
        stage: ProceduralGenerationStage,
        message: impl Into<Box<str>>,
    ) {
        self.generation_provenance
            .as_mut()
            .expect("generation diagnostics should only be pushed onto procedural manifests")
            .push_diagnostic(stage, message);
    }

    pub fn ecology_metadata(&self) -> Option<&ScenarioEcologyMetadata> {
        self.ecology_metadata.as_ref()
    }
}

struct LoadedManifestParts {
    generation_provenance: Option<ProceduralGenerationProvenance>,
    map_name: Box<str>,
    starting_season: Season,
    dimensions: MapDimensions,
    starter_clearing_area: GridRect,
    ecology_metadata: Option<ScenarioEcologyMetadata>,
    world_regions: Arc<[LoadedWorldRegion]>,
    region_connections: Arc<[LoadedWorldRegionConnection]>,
    world_points_of_interest: Arc<[LoadedWorldPointOfInterest]>,
    settlement_candidates: Arc<[LoadedSettlementCandidate]>,
    world_tags: Arc<[Box<str>]>,
    terrain_features: Arc<[LoadedTerrainFeature]>,
    spawn_regions: Arc<[LoadedSpawnRegion]>,
    resource_nodes: Vec<LoadedScenarioResourceNode>,
    wildlife_spawns: Arc<[LoadedWildlifeSpawn]>,
    settlements: Vec<LoadedScenarioSettlement>,
}

struct LoadedWorldContractContext<'a> {
    dimensions: MapDimensions,
    starter_clearing_area: GridRect,
    ecology_metadata: &'a Option<ScenarioEcologyMetadata>,
    world_regions: &'a [LoadedWorldRegion],
    region_connections: &'a [LoadedWorldRegionConnection],
    world_points_of_interest: &'a [LoadedWorldPointOfInterest],
    settlement_candidates: &'a [LoadedSettlementCandidate],
    world_tags: &'a [Box<str>],
    terrain_features: &'a [LoadedTerrainFeature],
    settlements: &'a [LoadedScenarioSettlement],
    spawn_regions: &'a [LoadedSpawnRegion],
    spawn_region_count: usize,
    resource_nodes: &'a [LoadedScenarioResourceNode],
    wildlife_count: usize,
}

pub fn resolve_loaded_scenario_manifest(
    scenario_id: &str,
    scenario_path: &str,
    definition: &'static ScenarioDefinition,
    resource_catalog: &ResourceCatalog,
    node_catalog: &NodeCatalog,
) -> Result<LoadedScenarioManifest, super::assets::ScenarioLoadError> {
    let terrain_layers = definition
        .terrain_features
        .iter()
        .map(|feature| (feature.kind, feature.footprint))
        .collect::<Vec<_>>();
    let terrain_features = definition
        .terrain_features
        .iter()
        .map(|feature| LoadedTerrainFeature {
            name: feature.name.into(),
            kind: feature.kind,
            footprint: feature.footprint,
            resource_stand: feature.resource_stand.map(loaded_resource_stand_from_spec),
        })
        .collect::<Vec<_>>();
    let spawn_regions = definition
        .spawn_regions
        .iter()
        .map(|region| LoadedSpawnRegion {
            name: region.name.into(),
            kind: region.kind,
            area: region.area,
            slot: region.slot,
        })
        .collect::<Vec<_>>();
    let wildlife_spawns = definition
        .wildlife_spawns
        .iter()
        .map(|wildlife| LoadedWildlifeSpawn {
            species: wildlife.species,
            herd_key: wildlife.herd_key.map(Box::from),
            sex: wildlife.sex,
            maturity_stage: wildlife.maturity_stage,
            position: wildlife.position,
            habitat: wildlife.habitat,
            water_access: wildlife.water_access,
            speed: wildlife.speed,
            roam_start_index: wildlife.roam_start_index,
        })
        .collect::<Vec<_>>();
    let world_regions = definition
        .world_regions
        .iter()
        .map(|region| LoadedWorldRegion {
            id: region.id.into(),
            name: region.name.into(),
            kind: region.kind.into(),
            area: region.area,
            tags: region
                .tags
                .iter()
                .map(|tag| Box::<str>::from(*tag))
                .collect(),
        })
        .collect::<Vec<_>>();
    let region_connections = definition
        .region_connections
        .iter()
        .map(|connection| LoadedWorldRegionConnection {
            from_region_id: connection.from_region_id.into(),
            to_region_id: connection.to_region_id.into(),
            kind: connection.kind.into(),
            tags: connection
                .tags
                .iter()
                .map(|tag| Box::<str>::from(*tag))
                .collect(),
        })
        .collect::<Vec<_>>();
    let world_points_of_interest = definition
        .world_points_of_interest
        .iter()
        .map(|point| LoadedWorldPointOfInterest {
            id: point.id.into(),
            name: point.name.into(),
            kind: point.kind.into(),
            position: point.position,
            tags: point
                .tags
                .iter()
                .map(|tag| Box::<str>::from(*tag))
                .collect(),
        })
        .collect::<Vec<_>>();
    let settlement_candidates = definition
        .settlement_candidates
        .iter()
        .map(|candidate| LoadedSettlementCandidate {
            id: candidate.id.into(),
            name: candidate.name.into(),
            settlement_id: candidate.settlement_id,
            region_id: candidate.region_id.into(),
            position: candidate.position,
            area: candidate.area,
            control: candidate.control,
            bootstrap_policy: candidate.bootstrap_policy.map(|policy| {
                LoadedSettlementBootstrapPolicy {
                    policy_id: policy.policy_id.into(),
                    policy_label: policy.policy_label.into(),
                    role: policy.role,
                    population_band: policy.population_band,
                    starter_template_id: policy.starter_template_id.map(Into::into),
                    household_count: policy.household_count,
                    citizen_count: policy.citizen_count,
                    starter_structure_kinds: policy
                        .starter_structure_kinds
                        .iter()
                        .map(|kind| Box::<str>::from(*kind))
                        .collect(),
                    starter_site_targets: policy
                        .starter_site_targets
                        .iter()
                        .map(|target| Box::<str>::from(*target))
                        .collect(),
                    stock_posture: policy.stock_posture,
                    bootstrap_tags: policy
                        .bootstrap_tags
                        .iter()
                        .map(|tag| Box::<str>::from(*tag))
                        .collect(),
                }
            }),
            selected_start: candidate.selected_start,
            tags: candidate
                .tags
                .iter()
                .map(|tag| Box::<str>::from(*tag))
                .collect(),
        })
        .collect::<Vec<_>>();
    let settlements = definition
        .settlements
        .iter()
        .map(|settlement| {
            resolve_loaded_settlement(scenario_id, scenario_path, settlement, resource_catalog)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let resource_nodes = definition
        .resource_nodes
        .iter()
        .map(|node| resolve_loaded_resource_node(scenario_id, scenario_path, node, node_catalog))
        .chain(
            definition
                .terrain_features
                .iter()
                .filter_map(|feature| {
                    feature
                        .resource_stand
                        .map(|stand| (feature.footprint, feature.name, stand))
                })
                .flat_map(|(footprint, feature_name, stand)| {
                    expand_resource_stand_layout(footprint, stand.layout, terrain_layers.as_slice())
                        .into_iter()
                        .map(move |position| (feature_name, stand, position))
                })
                .map(|(_feature_name, stand, position)| {
                    resolve_loaded_resource_node_from_parts(
                        scenario_id,
                        scenario_path,
                        stand.node_id,
                        position,
                        Some(stand.initial_amount_per_node),
                        node_catalog,
                    )
                }),
        )
        .collect::<Result<Vec<_>, _>>()?;

    build_loaded_manifest(
        scenario_id,
        scenario_path,
        LoadedManifestParts {
            generation_provenance: None,
            map_name: definition.map_name.into(),
            starting_season: definition.starting_season,
            dimensions: definition.dimensions,
            starter_clearing_area: definition.starter_clearing_area,
            ecology_metadata: None,
            world_regions: world_regions.into(),
            region_connections: region_connections.into(),
            world_points_of_interest: world_points_of_interest.into(),
            settlement_candidates: settlement_candidates.into(),
            world_tags: definition
                .world_tags
                .iter()
                .map(|tag| Box::<str>::from(*tag))
                .collect::<Vec<_>>()
                .into(),
            terrain_features: terrain_features.into(),
            spawn_regions: spawn_regions.into(),
            resource_nodes,
            wildlife_spawns: wildlife_spawns.into(),
            settlements,
        },
        resource_catalog,
        node_catalog,
    )
}

pub fn resolve_loaded_owned_scenario_manifest(
    scenario_id: &str,
    scenario_path: &str,
    definition: OwnedScenarioDefinition,
    resource_catalog: &ResourceCatalog,
    node_catalog: &NodeCatalog,
) -> Result<LoadedScenarioManifest, super::assets::ScenarioLoadError> {
    let OwnedScenarioDefinition {
        map_name,
        starting_season,
        dimensions,
        starter_clearing_area,
        ecology_metadata,
        generation_provenance,
        world_regions,
        region_connections,
        world_points_of_interest,
        settlement_candidates,
        world_tags,
        terrain_features,
        spawn_regions,
        resource_nodes,
        wildlife_spawns,
        settlements,
    } = definition;
    let terrain_layers = terrain_features
        .iter()
        .map(|feature| (feature.kind, feature.footprint))
        .collect::<Vec<_>>();
    let loaded_terrain_features = terrain_features
        .iter()
        .map(|feature| LoadedTerrainFeature {
            name: feature.name.clone(),
            kind: feature.kind,
            footprint: feature.footprint,
            resource_stand: feature
                .resource_stand
                .as_ref()
                .map(loaded_resource_stand_from_owned),
        })
        .collect::<Vec<_>>();
    let loaded_spawn_regions = spawn_regions
        .iter()
        .map(|region| LoadedSpawnRegion {
            name: region.name.clone(),
            kind: region.kind,
            area: region.area,
            slot: region.slot,
        })
        .collect::<Vec<_>>();
    let loaded_wildlife_spawns = wildlife_spawns
        .iter()
        .map(|wildlife| LoadedWildlifeSpawn {
            species: wildlife.species,
            herd_key: wildlife.herd_key.clone(),
            sex: wildlife.sex,
            maturity_stage: wildlife.maturity_stage,
            position: wildlife.position,
            habitat: wildlife.habitat,
            water_access: wildlife.water_access,
            speed: wildlife.speed,
            roam_start_index: wildlife.roam_start_index,
        })
        .collect::<Vec<_>>();
    let loaded_settlements = settlements
        .iter()
        .map(|settlement| {
            resolve_loaded_owned_settlement(
                scenario_id,
                scenario_path,
                settlement,
                resource_catalog,
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    let resolved_resource_nodes = resource_nodes
        .iter()
        .map(|node| {
            resolve_loaded_resource_node_from_parts(
                scenario_id,
                scenario_path,
                node.node_id.as_ref(),
                node.position,
                node.initial_amount_override,
                node_catalog,
            )
        })
        .chain(
            terrain_features
                .iter()
                .filter_map(|feature| {
                    feature
                        .resource_stand
                        .as_ref()
                        .map(|stand| (feature.footprint, stand))
                })
                .flat_map(|(footprint, stand)| {
                    expand_resource_stand_layout(footprint, stand.layout, terrain_layers.as_slice())
                        .into_iter()
                        .map(move |position| (stand, position))
                })
                .map(|(stand, position)| {
                    resolve_loaded_resource_node_from_parts(
                        scenario_id,
                        scenario_path,
                        stand.node_id.as_ref(),
                        position,
                        Some(stand.initial_amount_per_node),
                        node_catalog,
                    )
                }),
        )
        .collect::<Result<Vec<_>, _>>()?;

    build_loaded_manifest(
        scenario_id,
        scenario_path,
        LoadedManifestParts {
            generation_provenance,
            map_name,
            starting_season,
            dimensions,
            starter_clearing_area,
            ecology_metadata,
            world_regions: world_regions
                .iter()
                .map(|region| LoadedWorldRegion {
                    id: region.id.clone(),
                    name: region.name.clone(),
                    kind: region.kind.clone(),
                    area: region.area,
                    tags: Arc::clone(&region.tags),
                })
                .collect::<Vec<_>>()
                .into(),
            region_connections: region_connections
                .iter()
                .map(|connection| LoadedWorldRegionConnection {
                    from_region_id: connection.from_region_id.clone(),
                    to_region_id: connection.to_region_id.clone(),
                    kind: connection.kind.clone(),
                    tags: Arc::clone(&connection.tags),
                })
                .collect::<Vec<_>>()
                .into(),
            world_points_of_interest: world_points_of_interest
                .iter()
                .map(|point| LoadedWorldPointOfInterest {
                    id: point.id.clone(),
                    name: point.name.clone(),
                    kind: point.kind.clone(),
                    position: point.position,
                    tags: Arc::clone(&point.tags),
                })
                .collect::<Vec<_>>()
                .into(),
            settlement_candidates: settlement_candidates
                .iter()
                .map(|candidate| LoadedSettlementCandidate {
                    id: candidate.id.clone(),
                    name: candidate.name.clone(),
                    settlement_id: candidate.settlement_id,
                    region_id: candidate.region_id.clone(),
                    position: candidate.position,
                    area: candidate.area,
                    control: candidate.control,
                    bootstrap_policy: candidate.bootstrap_policy.as_ref().map(|policy| {
                        LoadedSettlementBootstrapPolicy {
                            policy_id: policy.policy_id.clone(),
                            policy_label: policy.policy_label.clone(),
                            role: policy.role,
                            population_band: policy.population_band,
                            starter_template_id: policy.starter_template_id.clone(),
                            household_count: policy.household_count,
                            citizen_count: policy.citizen_count,
                            starter_structure_kinds: Arc::clone(&policy.starter_structure_kinds),
                            starter_site_targets: Arc::clone(&policy.starter_site_targets),
                            stock_posture: policy.stock_posture,
                            bootstrap_tags: Arc::clone(&policy.bootstrap_tags),
                        }
                    }),
                    selected_start: candidate.selected_start,
                    tags: Arc::clone(&candidate.tags),
                })
                .collect::<Vec<_>>()
                .into(),
            world_tags,
            terrain_features: loaded_terrain_features.into(),
            spawn_regions: loaded_spawn_regions.into(),
            resource_nodes: resolved_resource_nodes,
            wildlife_spawns: loaded_wildlife_spawns.into(),
            settlements: loaded_settlements,
        },
        resource_catalog,
        node_catalog,
    )
}

fn build_loaded_manifest(
    scenario_id: &str,
    scenario_path: &str,
    parts: LoadedManifestParts,
    resource_catalog: &ResourceCatalog,
    node_catalog: &NodeCatalog,
) -> Result<LoadedScenarioManifest, super::assets::ScenarioLoadError> {
    let LoadedManifestParts {
        generation_provenance,
        map_name,
        starting_season,
        dimensions,
        starter_clearing_area,
        ecology_metadata,
        world_regions,
        region_connections,
        world_points_of_interest,
        settlement_candidates,
        world_tags,
        terrain_features,
        spawn_regions,
        resource_nodes,
        wildlife_spawns,
        settlements,
    } = parts;
    validate_loaded_scenario(settlements.as_slice(), scenario_id, scenario_path)?;

    let authored_contract = AuthoredScenarioContract {
        manifest: authored_manifest_from_loaded(
            &settlements,
            &resource_nodes,
            wildlife_spawns.as_ref(),
            resource_catalog,
            node_catalog,
        ),
        player: authored_player_contract_from_loaded(&settlements, resource_catalog),
        world: authored_world_contract_from_loaded(LoadedWorldContractContext {
            dimensions,
            starter_clearing_area,
            ecology_metadata: &ecology_metadata,
            world_regions: world_regions.as_ref(),
            region_connections: region_connections.as_ref(),
            world_points_of_interest: world_points_of_interest.as_ref(),
            settlement_candidates: settlement_candidates.as_ref(),
            world_tags: world_tags.as_ref(),
            terrain_features: terrain_features.as_ref(),
            settlements: &settlements,
            spawn_regions: spawn_regions.as_ref(),
            spawn_region_count: spawn_regions.len(),
            resource_nodes: &resource_nodes,
            wildlife_count: wildlife_spawns.len(),
        }),
    };

    Ok(LoadedScenarioManifest {
        authored_contract,
        generation_provenance,
        map_name,
        starting_season,
        dimensions,
        starter_clearing_area,
        ecology_metadata,
        world_regions,
        region_connections,
        world_points_of_interest,
        settlement_candidates,
        world_tags,
        terrain_features,
        spawn_regions,
        resource_nodes: resource_nodes.into(),
        wildlife_spawns,
        settlements: settlements.into(),
    })
}

fn resolve_loaded_settlement(
    scenario_id: &str,
    scenario_path: &str,
    settlement: &super::spec::ScenarioSettlementDefinition,
    resource_catalog: &ResourceCatalog,
) -> Result<LoadedScenarioSettlement, super::assets::ScenarioLoadError> {
    let building_indices = settlement
        .buildings
        .iter()
        .enumerate()
        .map(|(index, building)| (building.id as &str, index))
        .collect::<BTreeMap<_, _>>();
    let building_positions = settlement
        .buildings
        .iter()
        .map(|building| (building.id as &str, building.position))
        .collect::<BTreeMap<_, _>>();

    Ok(LoadedScenarioSettlement {
        id: settlement.id,
        settlement_name: settlement.settlement_name.into(),
        control: settlement.control,
        bootstrap_policy: None,
        position: settlement.position,
        spawn_slot: settlement.spawn_slot,
        citizen_count: settlement
            .households
            .iter()
            .map(|household| household.citizens.len())
            .sum(),
        household_count: settlement.households.len(),
        households: resolve_loaded_households(
            scenario_id,
            scenario_path,
            settlement,
            &building_indices,
        )?,
        buildings: settlement
            .buildings
            .iter()
            .map(|building| LoadedPlacedBuilding {
                kind: building.kind.into(),
                position: building.position,
            })
            .collect::<Vec<_>>()
            .into(),
        sites: settlement
            .sites
            .iter()
            .map(|site| LoadedConstructionSite {
                target: site.target.into(),
                position: site.position,
                state: site.state,
            })
            .collect::<Vec<_>>()
            .into(),
        storage_anchors: settlement
            .storage_anchors
            .iter()
            .map(|anchor| {
                Ok(LoadedScenarioStorageAnchor {
                    position: anchor.position,
                    access: anchor.access,
                    contents: resolve_resource_amounts(
                        scenario_id,
                        scenario_path,
                        anchor.contents.iter().copied(),
                        resource_catalog,
                        "storage anchor contents",
                    )?,
                    starter_stash: anchor.starter_stash,
                })
            })
            .collect::<Result<Vec<_>, _>>()?
            .into(),
        resource_targets: resolve_resource_amounts(
            scenario_id,
            scenario_path,
            settlement.resource_targets.iter().copied(),
            resource_catalog,
            "settlement resource targets",
        )?,
        unlocks: Arc::clone(&settlement.unlocks),
        needs: settlement.needs.clone(),
        labor_priorities: Arc::clone(&settlement.labor_priorities),
        workstation_buffer_seeds: resolve_workstation_buffer_seeds(
            scenario_id,
            scenario_path,
            &settlement.workstation_buffer_seeds,
            &building_positions,
            resource_catalog,
        )?,
        progression_stages: resolve_progression_stages(
            scenario_id,
            scenario_path,
            &settlement.progression_stages,
            resource_catalog,
        )?,
    })
}

fn resolve_loaded_owned_settlement(
    scenario_id: &str,
    scenario_path: &str,
    settlement: &OwnedScenarioSettlementDefinition,
    resource_catalog: &ResourceCatalog,
) -> Result<LoadedScenarioSettlement, super::assets::ScenarioLoadError> {
    let building_indices = settlement
        .buildings
        .iter()
        .enumerate()
        .map(|(index, building)| (building.id.as_ref(), index))
        .collect::<BTreeMap<_, _>>();
    let building_positions = settlement
        .buildings
        .iter()
        .map(|building| (building.id.as_ref(), building.position))
        .collect::<BTreeMap<_, _>>();

    Ok(LoadedScenarioSettlement {
        id: settlement.id,
        settlement_name: settlement.settlement_name.clone(),
        control: settlement.control,
        bootstrap_policy: settlement.bootstrap_policy.as_ref().map(|policy| {
            LoadedSettlementBootstrapPolicy {
                policy_id: policy.policy_id.clone(),
                policy_label: policy.policy_label.clone(),
                role: policy.role,
                population_band: policy.population_band,
                starter_template_id: policy.starter_template_id.clone(),
                household_count: policy.household_count,
                citizen_count: policy.citizen_count,
                starter_structure_kinds: Arc::clone(&policy.starter_structure_kinds),
                starter_site_targets: Arc::clone(&policy.starter_site_targets),
                stock_posture: policy.stock_posture,
                bootstrap_tags: Arc::clone(&policy.bootstrap_tags),
            }
        }),
        position: settlement.position,
        spawn_slot: settlement.spawn_slot,
        citizen_count: settlement
            .households
            .iter()
            .map(|household| household.citizens.len())
            .sum(),
        household_count: settlement.households.len(),
        households: resolve_loaded_owned_households(
            scenario_id,
            scenario_path,
            settlement,
            &building_indices,
        )?,
        buildings: settlement
            .buildings
            .iter()
            .map(|building| LoadedPlacedBuilding {
                kind: building.kind.clone(),
                position: building.position,
            })
            .collect::<Vec<_>>()
            .into(),
        sites: settlement
            .sites
            .iter()
            .map(|site| LoadedConstructionSite {
                target: site.target.clone(),
                position: site.position,
                state: site.state,
            })
            .collect::<Vec<_>>()
            .into(),
        storage_anchors: settlement
            .storage_anchors
            .iter()
            .map(|anchor| {
                Ok(LoadedScenarioStorageAnchor {
                    position: anchor.position,
                    access: anchor.access,
                    contents: resolve_resource_amounts(
                        scenario_id,
                        scenario_path,
                        anchor
                            .contents
                            .iter()
                            .map(|entry| (entry.resource.as_ref(), entry.amount)),
                        resource_catalog,
                        "storage anchor contents",
                    )?,
                    starter_stash: anchor.starter_stash,
                })
            })
            .collect::<Result<Vec<_>, _>>()?
            .into(),
        resource_targets: resolve_resource_amounts(
            scenario_id,
            scenario_path,
            settlement
                .resource_targets
                .iter()
                .map(|entry| (entry.resource.as_ref(), entry.amount)),
            resource_catalog,
            "settlement resource targets",
        )?,
        unlocks: Arc::clone(&settlement.unlocks),
        needs: settlement.needs.clone(),
        labor_priorities: Arc::clone(&settlement.labor_priorities),
        workstation_buffer_seeds: resolve_loaded_owned_workstation_buffer_seeds(
            scenario_id,
            scenario_path,
            &settlement.workstation_buffer_seeds,
            &building_positions,
            resource_catalog,
        )?,
        progression_stages: Arc::from([]),
    })
}

fn resolve_loaded_households(
    scenario_id: &str,
    scenario_path: &str,
    settlement: &super::spec::ScenarioSettlementDefinition,
    building_indices: &BTreeMap<&str, usize>,
) -> Result<Arc<[LoadedScenarioHousehold]>, super::assets::ScenarioLoadError> {
    settlement
        .households
        .iter()
        .map(|household| {
            let citizen_indices = household
                .citizens
                .iter()
                .enumerate()
                .map(|(index, citizen)| (citizen.name as &str, index))
                .collect::<BTreeMap<_, _>>();
            let residence_building_index = household
                .residence_building_id
                .map(|building_id| {
                    building_indices.get(building_id as &str).copied().ok_or_else(|| {
                        invalid_definition(
                            scenario_id,
                            scenario_path,
                            format!(
                                "a household in settlement `{}` references missing residence building `{building_id}`",
                                settlement.settlement_name
                            ),
                        )
                    })
                })
                .transpose()?;
            let birth_couple = household
                .birth_couple
                .map(|couple| {
                    Ok(LoadedHouseholdCouple {
                        first_parent_index: household_citizen_index(
                            scenario_id,
                            scenario_path,
                            settlement.settlement_name,
                            couple.first_parent,
                            &citizen_indices,
                            "birth couple",
                        )?,
                        second_parent_index: household_citizen_index(
                            scenario_id,
                            scenario_path,
                            settlement.settlement_name,
                            couple.second_parent,
                            &citizen_indices,
                            "birth couple",
                        )?,
                    })
                })
                .transpose()?;
            let citizens = household
                .citizens
                .iter()
                .map(|citizen| {
                    resolve_loaded_citizen(
                        scenario_id,
                        scenario_path,
                        settlement.settlement_name,
                        citizen,
                        &citizen_indices,
                    )
                })
                .collect::<Result<Vec<_>, _>>()?;

            Ok(LoadedScenarioHousehold {
                citizens: citizens.into(),
                residence_building_index,
                birth_couple,
            })
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Vec::into)
}

fn resolve_loaded_owned_households(
    scenario_id: &str,
    scenario_path: &str,
    settlement: &OwnedScenarioSettlementDefinition,
    building_indices: &BTreeMap<&str, usize>,
) -> Result<Arc<[LoadedScenarioHousehold]>, super::assets::ScenarioLoadError> {
    settlement
        .households
        .iter()
        .map(|household| {
            let citizen_indices = household
                .citizens
                .iter()
                .enumerate()
                .map(|(index, citizen)| (citizen.name.as_ref(), index))
                .collect::<BTreeMap<_, _>>();
            let residence_building_index = household
                .residence_building_id
                .as_ref()
                .map(|building_id| {
                    building_indices.get(building_id.as_ref()).copied().ok_or_else(|| {
                        invalid_definition(
                            scenario_id,
                            scenario_path,
                            format!(
                                "a household in settlement `{}` references missing residence building `{building_id}`",
                                settlement.settlement_name
                            ),
                        )
                    })
                })
                .transpose()?;
            let birth_couple = household
                .birth_couple
                .as_ref()
                .map(|couple| {
                    Ok(LoadedHouseholdCouple {
                        first_parent_index: household_citizen_index(
                            scenario_id,
                            scenario_path,
                            settlement.settlement_name.as_ref(),
                            couple.first_parent.as_ref(),
                            &citizen_indices,
                            "birth couple",
                        )?,
                        second_parent_index: household_citizen_index(
                            scenario_id,
                            scenario_path,
                            settlement.settlement_name.as_ref(),
                            couple.second_parent.as_ref(),
                            &citizen_indices,
                            "birth couple",
                        )?,
                    })
                })
                .transpose()?;
            let citizens = household
                .citizens
                .iter()
                .map(|citizen| {
                    resolve_loaded_owned_citizen(
                        scenario_id,
                        scenario_path,
                        settlement.settlement_name.as_ref(),
                        citizen,
                        &citizen_indices,
                    )
                })
                .collect::<Result<Vec<_>, _>>()?;

            Ok(LoadedScenarioHousehold {
                citizens: citizens.into(),
                residence_building_index,
                birth_couple,
            })
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Vec::into)
}

fn resolve_loaded_citizen(
    scenario_id: &str,
    scenario_path: &str,
    settlement_name: &str,
    citizen: &super::spec::CitizenSpec,
    citizen_indices: &BTreeMap<&str, usize>,
) -> Result<LoadedScenarioCitizen, super::assets::ScenarioLoadError> {
    let mut parent_indices = [None, None];
    for (slot, parent_name) in citizen.parents.iter().take(2).enumerate() {
        parent_indices[slot] = Some(household_citizen_index(
            scenario_id,
            scenario_path,
            settlement_name,
            parent_name,
            citizen_indices,
            "parent",
        )?);
    }

    Ok(LoadedScenarioCitizen {
        name: citizen.name.into(),
        position: citizen.position,
        life_stage: citizen.life_stage,
        sex: citizen.sex,
        parent_indices,
    })
}

fn resolve_loaded_owned_citizen(
    scenario_id: &str,
    scenario_path: &str,
    settlement_name: &str,
    citizen: &super::owned::OwnedCitizenSpec,
    citizen_indices: &BTreeMap<&str, usize>,
) -> Result<LoadedScenarioCitizen, super::assets::ScenarioLoadError> {
    let mut parent_indices = [None, None];
    for (slot, parent_name) in citizen.parents.iter().take(2).enumerate() {
        parent_indices[slot] = Some(household_citizen_index(
            scenario_id,
            scenario_path,
            settlement_name,
            parent_name.as_ref(),
            citizen_indices,
            "parent",
        )?);
    }

    Ok(LoadedScenarioCitizen {
        name: citizen.name.clone(),
        position: citizen.position,
        life_stage: citizen.life_stage,
        sex: citizen.sex,
        parent_indices,
    })
}

fn household_citizen_index(
    scenario_id: &str,
    scenario_path: &str,
    settlement_name: &str,
    citizen_name: &str,
    citizen_indices: &BTreeMap<&str, usize>,
    reference_kind: &str,
) -> Result<usize, super::assets::ScenarioLoadError> {
    citizen_indices.get(citizen_name).copied().ok_or_else(|| {
        invalid_definition(
            scenario_id,
            scenario_path,
            format!(
                "{reference_kind} reference `{citizen_name}` in a household of settlement `{settlement_name}` must target a citizen in the same household"
            ),
        )
    })
}

fn resolve_workstation_buffer_seeds(
    scenario_id: &str,
    scenario_path: &str,
    seeds: &[super::spec::WorkstationBufferSeedSpec],
    building_positions: &BTreeMap<&str, GridPosition>,
    resource_catalog: &ResourceCatalog,
) -> Result<Arc<[LoadedWorkstationBufferSeed]>, super::assets::ScenarioLoadError> {
    Ok(seeds
        .iter()
        .map(|seed| {
            let Some(building_position) = building_positions.get(seed.building_id as &str).copied()
            else {
                return Err(invalid_definition(
                    scenario_id,
                    scenario_path,
                    format!(
                        "workstation buffer seed should reference known building id {}",
                        seed.building_id
                    ),
                ));
            };
            Ok(LoadedWorkstationBufferSeed {
                building_position,
                inputs: resolve_resource_amounts(
                    scenario_id,
                    scenario_path,
                    seed.inputs.iter().copied(),
                    resource_catalog,
                    "workstation buffer inputs",
                )?,
            })
        })
        .collect::<Result<Vec<_>, _>>()?
        .into())
}

fn resolve_loaded_owned_workstation_buffer_seeds(
    scenario_id: &str,
    scenario_path: &str,
    seeds: &[OwnedWorkstationBufferSeedSpec],
    building_positions: &BTreeMap<&str, GridPosition>,
    resource_catalog: &ResourceCatalog,
) -> Result<Arc<[LoadedWorkstationBufferSeed]>, super::assets::ScenarioLoadError> {
    Ok(seeds
        .iter()
        .map(|seed| {
            let Some(building_position) =
                building_positions.get(seed.building_id.as_ref()).copied()
            else {
                return Err(invalid_definition(
                    scenario_id,
                    scenario_path,
                    format!(
                        "workstation buffer seed should reference known building id {}",
                        seed.building_id
                    ),
                ));
            };
            Ok(LoadedWorkstationBufferSeed {
                building_position,
                inputs: resolve_resource_amounts(
                    scenario_id,
                    scenario_path,
                    seed.inputs
                        .iter()
                        .map(|entry| (entry.resource.as_ref(), entry.amount)),
                    resource_catalog,
                    "workstation buffer inputs",
                )?,
            })
        })
        .collect::<Result<Vec<_>, _>>()?
        .into())
}

fn resolve_progression_stages(
    scenario_id: &str,
    scenario_path: &str,
    stages: &[super::spec::ScenarioProgressionStage],
    resource_catalog: &ResourceCatalog,
) -> Result<Arc<[LoadedScenarioProgressionStage]>, super::assets::ScenarioLoadError> {
    Ok(stages
        .iter()
        .map(|stage| {
            let conditions = stage
                .conditions
                .iter()
                .map(|condition| {
                    compile_progression_condition(scenario_id, scenario_path, condition)
                })
                .collect::<Result<Vec<_>, _>>()?;
            let actions = stage
                .actions
                .iter()
                .map(|action| {
                    compile_progression_action(scenario_id, scenario_path, action, resource_catalog)
                })
                .collect::<Result<Vec<_>, _>>()?;

            Ok(LoadedScenarioProgressionStage {
                id: stage.id,
                policy: stage.policy,
                conditions: conditions.into(),
                actions: actions.into(),
            })
        })
        .collect::<Result<Vec<_>, _>>()?
        .into())
}

fn resolve_loaded_resource_node(
    scenario_id: &str,
    scenario_path: &str,
    node: &super::spec::ResourceNodeSpec,
    node_catalog: &NodeCatalog,
) -> Result<LoadedScenarioResourceNode, super::assets::ScenarioLoadError> {
    resolve_loaded_resource_node_from_parts(
        scenario_id,
        scenario_path,
        node.node_id,
        node.position,
        node.initial_amount_override,
        node_catalog,
    )
}

fn resolve_loaded_resource_node_from_parts(
    scenario_id: &str,
    scenario_path: &str,
    node_id: &str,
    position: GridPosition,
    initial_amount_override: Option<u32>,
    node_catalog: &NodeCatalog,
) -> Result<LoadedScenarioResourceNode, super::assets::ScenarioLoadError> {
    let node_kind = node_catalog.resolve(node_id).map_err(|error| {
        invalid_definition(
            scenario_id,
            scenario_path,
            format!("failed to resolve resource node `{}`: {error}", node_id),
        )
    })?;
    let node_definition = node_catalog.definition(node_kind);
    let facet_templates = node_definition
        .facets()
        .map(|facet| {
            debug_assert!(node_definition.accepts_access_requirement(facet.access()));
            let Some(resource_id) = facet.resource_key() else {
                return Err(invalid_definition(
                    scenario_id,
                    scenario_path,
                    format!(
                        "resource node `{}` requires fixed-stock harvest facets",
                        node_id
                    ),
                ));
            };
            debug_assert!(
                node_definition.accepts_resource(resource_id),
                "{} should use one of its declared harvest resources",
                node_kind.label(node_catalog)
            );

            let amount = initial_amount_override
                .unwrap_or_else(|| facet.renewal_spec().map_or(1, |r| r.max_ready()));

            Ok(build_harvest_facet_template(facet, amount, resource_id))
        })
        .collect::<Result<Vec<_>, _>>()?;

    if facet_templates.is_empty() {
        return Err(invalid_definition(
            scenario_id,
            scenario_path,
            format!(
                "resource node `{}` must declare at least one harvest facet",
                node_id
            ),
        ));
    }

    Ok(LoadedScenarioResourceNode {
        kind: node_kind,
        position,
        whole_node_respawn: node_definition.whole_node_respawn_policy(),
        facet_templates: facet_templates.into_boxed_slice(),
    })
}

fn build_harvest_facet_template(
    facet: economy::ResourceNodeFacetDefinition,
    amount: u32,
    resource_id: economy::ResourceId,
) -> HarvestFacetSeed {
    let renewal = facet
        .renewal_spec()
        .map(|renewal_defaults| renewal_defaults.build(amount));
    let seasonal_profile = facet.seasonal_profile();
    let authored_renewal_profile = renewal
        .filter(|_| seasonal_profile.is_some())
        .map(|renewal| {
            AuthoredRenewalSpec::new(
                renewal.max_ready(),
                renewal.regrow_amount(),
                renewal.regrow_interval(),
            )
        });
    let annual_restock = facet
        .annual_restock_spec()
        .map(|spec| economy::AnnualRestockState::new(spec, amount));

    HarvestFacetSeed {
        stock: economy::ResourceNodeStock::new(resource_id, amount),
        access: facet.access(),
        renewal,
        authored_renewal_profile,
        seasonal_profile,
        seasonal_state: None,
        annual_restock,
        harvest_work: facet.harvest_work(),
    }
}

fn authored_manifest_from_loaded(
    settlements: &[LoadedScenarioSettlement],
    resource_nodes: &[LoadedScenarioResourceNode],
    wildlife_spawns: &[LoadedWildlifeSpawn],
    resource_catalog: &ResourceCatalog,
    node_catalog: &NodeCatalog,
) -> AuthoredScenarioManifest {
    let settlement_snapshots = settlements
        .iter()
        .map(|settlement| AuthoredScenarioSettlement {
            id: settlement.id,
            position: settlement.position,
            citizen_count: settlement.citizen_count,
            household_count: settlement.household_count,
            control: settlement.control,
        })
        .collect::<Vec<_>>();

    let storage_anchors = loaded_storage_anchors_for_manifest(settlements, resource_catalog);

    let resource_nodes = resource_nodes
        .iter()
        .map(|node| AuthoredScenarioResourceNode {
            kind: node.kind,
            position: node.position,
            facets: authored_resource_node_facets(
                node.facet_templates.iter().map(|facet| {
                    (
                        facet.stock.resource(),
                        facet.stock.remaining(),
                        facet.access,
                    )
                }),
                resource_catalog,
            ),
        })
        .collect::<Vec<_>>();

    let wildlife = wildlife_spawns
        .iter()
        .map(|wildlife| AuthoredScenarioWildlife {
            species: wildlife.species,
            position: wildlife.position,
            habitat: wildlife.habitat,
            water_access: wildlife.water_access,
        })
        .collect::<Vec<_>>();

    authored_scenario_manifest_from_parts(
        settlement_snapshots,
        storage_anchors,
        resource_nodes,
        wildlife,
        resource_catalog,
        node_catalog,
    )
}

fn loaded_storage_anchors_for_manifest(
    settlements: &[LoadedScenarioSettlement],
    resource_catalog: &ResourceCatalog,
) -> Vec<AuthoredScenarioStorageAnchor> {
    let mut storage_anchors = settlements
        .iter()
        .flat_map(|settlement| {
            settlement
                .storage_anchors
                .iter()
                .map(|anchor| AuthoredScenarioStorageAnchor {
                    position: anchor.position,
                    access: anchor.access,
                    contents: authored_resource_amounts(
                        anchor
                            .contents
                            .iter()
                            .map(|entry| (entry.resource, entry.amount)),
                        resource_catalog,
                    ),
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    storage_anchors.sort_unstable_by_key(|anchor| (anchor.position.0.y, anchor.position.0.x));
    storage_anchors
}

fn authored_player_contract_from_loaded(
    settlements: &[LoadedScenarioSettlement],
    resource_catalog: &ResourceCatalog,
) -> AuthoredScenarioPlayerContract {
    let player = settlements
        .iter()
        .find(|settlement| settlement.control == ScenarioSettlementControlKind::PlayerControlled)
        .expect("loaded scenarios should keep exactly one player settlement");
    let stash_position = player
        .storage_anchors
        .iter()
        .find(|anchor| anchor.starter_stash)
        .map(|anchor| anchor.position)
        .expect("player settlement should expose one starter stash anchor");

    AuthoredScenarioPlayerContract {
        settlement_id: player.id,
        settlement_position: player.position,
        stash_position,
        resource_targets: authored_resource_amounts(
            player
                .resource_targets
                .iter()
                .map(|entry| (entry.resource, entry.amount)),
            resource_catalog,
        ),
        unlocks: player.unlocks.to_vec(),
        needs: player.needs.clone(),
        labor_priorities: player
            .labor_priorities
            .iter()
            .map(|priority| AuthoredLaborPriority {
                category: priority.category,
                priority: priority.priority,
            })
            .collect(),
        workstation_buffers: player
            .workstation_buffer_seeds
            .iter()
            .map(|seed| AuthoredWorkstationBufferSeed {
                building_position: seed.building_position,
                inputs: authored_resource_amounts(
                    seed.inputs
                        .iter()
                        .map(|entry| (entry.resource, entry.amount)),
                    resource_catalog,
                ),
            })
            .collect(),
    }
}

fn authored_terrain_features_from_loaded(
    terrain_features: &[LoadedTerrainFeature],
) -> Vec<AuthoredTerrainFeature> {
    let terrain_registry = TerrainRegistry::shared();
    let mut features = terrain_features
        .iter()
        .map(|feature| AuthoredTerrainFeature {
            name: feature.name.to_string(),
            kind: terrain_registry.display_key(feature.kind).to_string(),
            footprint: feature.footprint,
            resource_stand: feature.resource_stand.as_ref().map(|stand| {
                AuthoredTerrainFeatureResourceStand {
                    node_id: stand.node_id.to_string(),
                    layout: stand.layout.as_ref().to_string(),
                    initial_amount_per_node: stand.initial_amount_per_node,
                    recovery: stand.recovery.as_ref().map(|recovery| {
                        AuthoredTerrainFeatureResourceStandRecovery {
                            stand_family_id: recovery.stand_family_id.to_string(),
                            target_density_per_100_cells: recovery.target_density_per_100_cells,
                            regeneration_bias: recovery.regeneration_bias.as_ref().to_string(),
                        }
                    }),
                }
            }),
        })
        .collect::<Vec<_>>();
    features.sort_unstable_by(|left, right| {
        left.name
            .cmp(&right.name)
            .then_with(|| left.kind.cmp(&right.kind))
            .then_with(|| left.footprint.min.y.cmp(&right.footprint.min.y))
            .then_with(|| left.footprint.min.x.cmp(&right.footprint.min.x))
    });
    features
}

fn authored_world_regions_from_loaded(
    explicit_regions: &[LoadedWorldRegion],
    starter_clearing_area: GridRect,
    terrain_features: &[LoadedTerrainFeature],
    spawn_regions: &[LoadedSpawnRegion],
) -> Vec<AuthoredWorldRegion> {
    let mut regions = if explicit_regions.is_empty() {
        compatibility_world_regions(starter_clearing_area, terrain_features, spawn_regions)
    } else {
        explicit_regions
            .iter()
            .map(|region| AuthoredWorldRegion {
                id: region.id.to_string(),
                name: region.name.to_string(),
                kind: region.kind.to_string(),
                area: region.area,
                tags: authored_tags(region.tags.iter().map(|tag| tag.as_ref())),
            })
            .collect::<Vec<_>>()
    };
    sort_authored_world_regions(&mut regions);
    regions
}

fn authored_region_connections_from_loaded(
    explicit_connections: &[LoadedWorldRegionConnection],
    explicit_regions: &[LoadedWorldRegion],
    starter_clearing_area: GridRect,
    terrain_features: &[LoadedTerrainFeature],
    spawn_regions: &[LoadedSpawnRegion],
) -> Vec<AuthoredWorldRegionConnection> {
    let mut connections = if explicit_connections.is_empty() {
        compatibility_region_connections(
            explicit_regions,
            starter_clearing_area,
            terrain_features,
            spawn_regions,
        )
    } else {
        explicit_connections
            .iter()
            .map(|connection| AuthoredWorldRegionConnection {
                from_region_id: connection.from_region_id.to_string(),
                to_region_id: connection.to_region_id.to_string(),
                kind: connection.kind.to_string(),
                tags: authored_tags(connection.tags.iter().map(|tag| tag.as_ref())),
            })
            .collect::<Vec<_>>()
    };
    sort_authored_region_connections(&mut connections);
    connections
}

fn authored_world_points_from_loaded(
    explicit_points: &[LoadedWorldPointOfInterest],
    starter_clearing_area: GridRect,
    settlements: &[LoadedScenarioSettlement],
) -> Vec<AuthoredWorldPointOfInterest> {
    let mut points = if explicit_points.is_empty() {
        compatibility_world_points(starter_clearing_area, settlements)
    } else {
        explicit_points
            .iter()
            .map(|point| AuthoredWorldPointOfInterest {
                id: point.id.to_string(),
                name: point.name.to_string(),
                kind: point.kind.to_string(),
                position: point.position,
                tags: authored_tags(point.tags.iter().map(|tag| tag.as_ref())),
            })
            .collect::<Vec<_>>()
    };
    sort_authored_world_points(&mut points);
    points
}

fn authored_settlement_candidates_from_loaded(
    explicit_candidates: &[LoadedSettlementCandidate],
    settlements: &[LoadedScenarioSettlement],
    spawn_regions: &[LoadedSpawnRegion],
    starter_clearing_area: GridRect,
) -> Vec<AuthoredSettlementCandidate> {
    let mut candidates = if explicit_candidates.is_empty() {
        compatibility_settlement_candidates(settlements, spawn_regions, starter_clearing_area)
    } else {
        explicit_candidates
            .iter()
            .map(|candidate| AuthoredSettlementCandidate {
                id: candidate.id.to_string(),
                name: candidate.name.to_string(),
                settlement_id: candidate.settlement_id,
                region_id: candidate.region_id.to_string(),
                position: candidate.position,
                area: candidate.area,
                control: candidate.control,
                bootstrap_policy: candidate.bootstrap_policy.as_ref().map(|policy| {
                    super::contracts::AuthoredSettlementBootstrapPolicy {
                        policy_id: policy.policy_id.to_string(),
                        policy_label: policy.policy_label.to_string(),
                        role: policy.role,
                        population_band: policy.population_band,
                        starter_template_id: policy
                            .starter_template_id
                            .as_ref()
                            .map(|id| id.to_string()),
                        household_count: policy.household_count,
                        citizen_count: policy.citizen_count,
                        starter_structure_kinds: policy
                            .starter_structure_kinds
                            .iter()
                            .map(|kind| kind.to_string())
                            .collect(),
                        starter_site_targets: policy
                            .starter_site_targets
                            .iter()
                            .map(|target| target.to_string())
                            .collect(),
                        stock_posture: policy.stock_posture,
                        bootstrap_tags: authored_tags(
                            policy.bootstrap_tags.iter().map(|tag| tag.as_ref()),
                        ),
                    }
                }),
                selected_start: candidate.selected_start,
                tags: authored_tags(candidate.tags.iter().map(|tag| tag.as_ref())),
            })
            .collect::<Vec<_>>()
    };
    sort_authored_settlement_candidates(&mut candidates);
    candidates
}

fn authored_world_tags_from_loaded(
    explicit_world_tags: &[Box<str>],
    ecology_metadata: &Option<ScenarioEcologyMetadata>,
    settlements: &[LoadedScenarioSettlement],
) -> Vec<String> {
    let mut tags = authored_tags(explicit_world_tags.iter().map(|tag| tag.as_ref()));
    if tags.is_empty() {
        tags.push("bounded_start_compatible".to_string());
        if settlements.len() == 1 {
            tags.push("single_settlement_start".to_string());
        }
        if let Some(ecology) = ecology_metadata {
            tags.extend(ecology.tags.iter().cloned());
            tags.push(ecology.biome.clone());
            tags.push(ecology.climate.clone());
        }
    }
    sort_authored_tags(&mut tags);
    tags
}

fn compatibility_world_regions(
    starter_clearing_area: GridRect,
    terrain_features: &[LoadedTerrainFeature],
    spawn_regions: &[LoadedSpawnRegion],
) -> Vec<AuthoredWorldRegion> {
    let terrain_registry = TerrainRegistry::shared();
    let mut regions = vec![AuthoredWorldRegion {
        id: "starter_clearing".to_string(),
        name: "Starter Clearing".to_string(),
        kind: "starter_clearing".to_string(),
        area: starter_clearing_area,
        tags: vec!["compatibility".to_string(), "opening".to_string()],
    }];
    regions.extend(spawn_regions.iter().map(|region| AuthoredWorldRegion {
        id: spawn_region_contract_id(region),
        name: region.name.to_string(),
        kind: "spawn_region".to_string(),
        area: region.area,
        tags: spawn_region_tags(region),
    }));
    regions.extend(terrain_features.iter().map(|feature| AuthoredWorldRegion {
        id: stable_contract_id("terrain", feature.name.as_ref()),
        name: feature.name.to_string(),
        kind: terrain_registry.display_key(feature.kind),
        area: feature.footprint,
        tags: vec!["terrain".to_string(), "compatibility".to_string()],
    }));
    regions
}

fn compatibility_region_connections(
    explicit_regions: &[LoadedWorldRegion],
    starter_clearing_area: GridRect,
    terrain_features: &[LoadedTerrainFeature],
    spawn_regions: &[LoadedSpawnRegion],
) -> Vec<AuthoredWorldRegionConnection> {
    let region_ids = if explicit_regions.is_empty() {
        compatibility_world_regions(starter_clearing_area, terrain_features, spawn_regions)
            .into_iter()
            .map(|region| region.id)
            .collect::<Vec<_>>()
    } else {
        explicit_regions
            .iter()
            .map(|region| region.id.to_string())
            .collect::<Vec<_>>()
    };

    region_ids
        .into_iter()
        .filter(|region_id| region_id != "starter_clearing")
        .map(|region_id| AuthoredWorldRegionConnection {
            from_region_id: "starter_clearing".to_string(),
            to_region_id: region_id,
            kind: "bounded_start_reach".to_string(),
            tags: vec!["compatibility".to_string()],
        })
        .collect()
}

fn compatibility_world_points(
    starter_clearing_area: GridRect,
    settlements: &[LoadedScenarioSettlement],
) -> Vec<AuthoredWorldPointOfInterest> {
    let mut points = vec![AuthoredWorldPointOfInterest {
        id: "starter_clearing_center".to_string(),
        name: "Starter Clearing Center".to_string(),
        kind: "opening_anchor".to_string(),
        position: rect_center_cell(starter_clearing_area),
        tags: vec!["compatibility".to_string(), "opening".to_string()],
    }];
    points.extend(
        settlements
            .iter()
            .map(|settlement| AuthoredWorldPointOfInterest {
                id: stable_contract_id("settlement", settlement.settlement_name.as_ref()),
                name: settlement.settlement_name.to_string(),
                kind: "settlement_anchor".to_string(),
                position: settlement.position,
                tags: vec![
                    "compatibility".to_string(),
                    settlement_control_tag(settlement.control).to_string(),
                ],
            }),
    );
    points
}

fn compatibility_settlement_candidates(
    settlements: &[LoadedScenarioSettlement],
    spawn_regions: &[LoadedSpawnRegion],
    starter_clearing_area: GridRect,
) -> Vec<AuthoredSettlementCandidate> {
    settlements
        .iter()
        .map(|settlement| {
            let spawn_region = spawn_regions
                .iter()
                .find(|region| region.slot == Some(settlement.spawn_slot));
            AuthoredSettlementCandidate {
                id: stable_contract_id("settlement_candidate", settlement.settlement_name.as_ref()),
                name: settlement.settlement_name.to_string(),
                settlement_id: Some(settlement.id),
                region_id: spawn_region
                    .map(spawn_region_contract_id)
                    .unwrap_or_else(|| "starter_clearing".to_string()),
                position: settlement.position,
                area: spawn_region
                    .map(|region| region.area)
                    .unwrap_or(starter_clearing_area),
                control: settlement.control,
                bootstrap_policy: None,
                selected_start: settlement.control
                    == ScenarioSettlementControlKind::PlayerControlled,
                tags: vec![
                    "compatibility".to_string(),
                    settlement_control_tag(settlement.control).to_string(),
                ],
            }
        })
        .collect()
}

fn authored_tags<'a>(tags: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut tags = tags.into_iter().map(str::to_string).collect::<Vec<_>>();
    sort_authored_tags(&mut tags);
    tags
}

fn spawn_region_contract_id(region: &LoadedSpawnRegion) -> String {
    region.slot.map_or_else(
        || stable_contract_id("spawn_region", region.name.as_ref()),
        |slot| format!("spawn_region_slot_{}", slot.0),
    )
}

fn spawn_region_tags(region: &LoadedSpawnRegion) -> Vec<String> {
    let mut tags = vec!["spawn_region".to_string(), "compatibility".to_string()];
    if let Some(slot) = region.slot {
        tags.push(format!("settlement_slot_{}", slot.0));
    }
    sort_authored_tags(&mut tags);
    tags
}

fn settlement_control_tag(control: ScenarioSettlementControlKind) -> &'static str {
    match control {
        ScenarioSettlementControlKind::PlayerControlled => "player_controlled",
        ScenarioSettlementControlKind::AiControlled => "ai_controlled",
    }
}

fn stable_contract_id(prefix: &str, label: &str) -> String {
    let mut id = String::with_capacity(prefix.len() + label.len() + 1);
    id.push_str(prefix);
    id.push('_');
    for byte in label.bytes() {
        if byte.is_ascii_alphanumeric() {
            id.push(byte.to_ascii_lowercase() as char);
        } else if !id.ends_with('_') {
            id.push('_');
        }
    }
    id.trim_end_matches('_').to_string()
}

fn rect_center_cell(rect: GridRect) -> GridPosition {
    GridPosition::new(
        rect.min.x + i32::try_from(rect.size.x / 2).unwrap_or_default(),
        rect.min.y + i32::try_from(rect.size.y / 2).unwrap_or_default(),
    )
}

fn authored_world_contract_from_loaded(
    context: LoadedWorldContractContext<'_>,
) -> AuthoredScenarioWorldContract {
    AuthoredScenarioWorldContract {
        dimensions: context.dimensions,
        starter_clearing_area: context.starter_clearing_area,
        ecology_metadata: context.ecology_metadata.clone(),
        regions: authored_world_regions_from_loaded(
            context.world_regions,
            context.starter_clearing_area,
            context.terrain_features,
            context.spawn_regions,
        ),
        region_connections: authored_region_connections_from_loaded(
            context.region_connections,
            context.world_regions,
            context.starter_clearing_area,
            context.terrain_features,
            context.spawn_regions,
        ),
        points_of_interest: authored_world_points_from_loaded(
            context.world_points_of_interest,
            context.starter_clearing_area,
            context.settlements,
        ),
        settlement_candidates: authored_settlement_candidates_from_loaded(
            context.settlement_candidates,
            context.settlements,
            context.spawn_regions,
            context.starter_clearing_area,
        ),
        world_tags: authored_world_tags_from_loaded(
            context.world_tags,
            context.ecology_metadata,
            context.settlements,
        ),
        terrain_features: authored_terrain_features_from_loaded(context.terrain_features),
        building_counts: authored_structure_counts(context.settlements.iter().flat_map(
            |settlement| {
                settlement
                    .buildings
                    .iter()
                    .map(|building| BuildingContentId::from(building.kind.as_ref()))
            },
        )),
        site_counts: authored_structure_counts(context.settlements.iter().flat_map(|settlement| {
            settlement
                .sites
                .iter()
                .map(|site| BuildingContentId::from(site.target.as_ref()))
        })),
        spawn_region_count: context.spawn_region_count,
        resource_node_count: context.resource_nodes.len(),
        wildlife_count: context.wildlife_count,
    }
}

fn loaded_resource_stand_from_spec(
    stand: super::spec::TerrainFeatureResourceStandSpec,
) -> LoadedTerrainFeatureResourceStand {
    LoadedTerrainFeatureResourceStand {
        node_id: stand.node_id.into(),
        layout: stand.layout,
        initial_amount_per_node: stand.initial_amount_per_node,
        recovery: stand
            .recovery
            .map(|recovery| LoadedTerrainFeatureResourceStandRecovery {
                stand_family_id: recovery.stand_family_id.into(),
                target_density_per_100_cells: recovery.target_density_per_100_cells,
                regeneration_bias: recovery.regeneration_bias,
            }),
    }
}

fn loaded_resource_stand_from_owned(
    stand: &super::owned::OwnedTerrainFeatureResourceStandSpec,
) -> LoadedTerrainFeatureResourceStand {
    LoadedTerrainFeatureResourceStand {
        node_id: stand.node_id.clone(),
        layout: stand.layout,
        initial_amount_per_node: stand.initial_amount_per_node,
        recovery: stand.recovery.as_ref().map(|recovery| {
            LoadedTerrainFeatureResourceStandRecovery {
                stand_family_id: recovery.stand_family_id.clone(),
                target_density_per_100_cells: recovery.target_density_per_100_cells,
                regeneration_bias: recovery.regeneration_bias,
            }
        }),
    }
}

fn resolve_resource_amounts<'a>(
    scenario_id: &str,
    scenario_path: &str,
    entries: impl IntoIterator<Item = (&'a str, u32)>,
    resource_catalog: &ResourceCatalog,
    context: &str,
) -> Result<Arc<[LoadedScenarioResourceAmount]>, super::assets::ScenarioLoadError> {
    Ok(entries
        .into_iter()
        .map(|(resource, amount)| {
            let resource_id = resource_catalog.resolve(resource).map_err(|error| {
                invalid_definition(
                    scenario_id,
                    scenario_path,
                    format!("failed to resolve resource `{resource}` in {context}: {error}"),
                )
            })?;
            Ok(LoadedScenarioResourceAmount {
                resource: resource_id,
                amount,
            })
        })
        .collect::<Result<Vec<_>, _>>()?
        .into())
}

fn validate_loaded_scenario(
    settlements: &[LoadedScenarioSettlement],
    scenario_id: &str,
    scenario_path: &str,
) -> Result<(), super::assets::ScenarioLoadError> {
    let player_settlements = settlements
        .iter()
        .filter(|settlement| settlement.control == ScenarioSettlementControlKind::PlayerControlled)
        .collect::<Vec<_>>();
    if player_settlements.len() != 1 {
        return Err(invalid_definition(
            scenario_id,
            scenario_path,
            format!(
                "expected exactly one player-controlled settlement, found {}",
                player_settlements.len()
            ),
        ));
    }
    if player_settlements[0].spawn_slot != SettlementSpawnSlot(0) {
        return Err(invalid_definition(
            scenario_id,
            scenario_path,
            format!(
                "expected the player settlement to use spawn slot 0, found {}",
                player_settlements[0].spawn_slot.0
            ),
        ));
    }

    let duplicate_settlement_ids =
        duplicate_values(settlements.iter().map(|settlement| settlement.id.raw()));
    if !duplicate_settlement_ids.is_empty() {
        return Err(invalid_definition(
            scenario_id,
            scenario_path,
            format!(
                "duplicate settlement ids are not allowed: {:?}",
                duplicate_settlement_ids
            ),
        ));
    }

    let duplicate_spawn_slots =
        duplicate_values(settlements.iter().map(|settlement| settlement.spawn_slot.0));
    if !duplicate_spawn_slots.is_empty() {
        return Err(invalid_definition(
            scenario_id,
            scenario_path,
            format!(
                "duplicate settlement spawn slots are not allowed: {:?}",
                duplicate_spawn_slots
            ),
        ));
    }

    let total_starter_stashes = settlements
        .iter()
        .flat_map(|settlement| settlement.storage_anchors.iter())
        .filter(|anchor| anchor.starter_stash)
        .count();
    let player_starter_stashes = settlements
        .iter()
        .filter(|settlement| settlement.control == ScenarioSettlementControlKind::PlayerControlled)
        .flat_map(|settlement| settlement.storage_anchors.iter())
        .filter(|anchor| anchor.starter_stash)
        .count();
    if total_starter_stashes != 1 || player_starter_stashes != 1 {
        return Err(invalid_definition(
            scenario_id,
            scenario_path,
            format!(
                "expected exactly one starter stash anchor on the player settlement, found {total_starter_stashes} total and {player_starter_stashes} on the player settlement"
            ),
        ));
    }

    Ok(())
}

fn duplicate_values<T>(values: impl IntoIterator<Item = T>) -> Vec<T>
where
    T: Ord + Copy,
{
    let mut counts = BTreeMap::new();
    for value in values {
        *counts.entry(value).or_insert(0usize) += 1;
    }
    counts
        .into_iter()
        .filter_map(|(value, count)| (count > 1).then_some(value))
        .collect()
}

fn invalid_definition(
    scenario_id: &str,
    scenario_path: &str,
    reason: impl Into<Box<str>>,
) -> super::assets::ScenarioLoadError {
    super::assets::ScenarioLoadError::InvalidDefinition {
        scenario_id: scenario_id.to_string().into_boxed_str(),
        path: scenario_path.to_string().into_boxed_str(),
        reason: reason.into(),
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::gameplay::world::bootstrap::spec::TerrainFeatureSpec;
    use crate::gameplay::world::bootstrap::{
        ScenarioDefinition, ScenarioRegistry, ScenarioSettlementControlKind,
        ScenarioSettlementDefinition, ScenarioStorageAnchorSpec,
    };

    fn synthetic_loaded_settlement(
        id: u64,
        control: ScenarioSettlementControlKind,
        spawn_slot: u8,
        starter_stash: bool,
    ) -> LoadedScenarioSettlement {
        LoadedScenarioSettlement {
            id: SettlementId::new(id),
            settlement_name: format!("Settlement {id}").into_boxed_str(),
            control,
            bootstrap_policy: None,
            position: GridPosition::new(id as i32, id as i32),
            spawn_slot: SettlementSpawnSlot(spawn_slot),
            citizen_count: 0,
            household_count: 0,
            households: Arc::from([]),
            buildings: Arc::from([]),
            sites: Arc::from([]),
            storage_anchors: Arc::from([LoadedScenarioStorageAnchor {
                position: GridPosition::new(id as i32, id as i32),
                access: economy::StorageAccess::Public,
                contents: Arc::from([]),
                starter_stash,
            }]),
            resource_targets: Arc::from([]),
            unlocks: Arc::from([]),
            needs: None,
            labor_priorities: Arc::from([]),
            workstation_buffer_seeds: Arc::from([]),
            progression_stages: Arc::from([]),
        }
    }

    fn synthetic_forest_stand_scenario(node_id: &'static str) -> &'static ScenarioDefinition {
        Box::leak(Box::new(ScenarioDefinition {
            map_name: "Synthetic Forest Stand",
            starting_season: Season::Spring,
            dimensions: MapDimensions::new(12, 12, 1),
            starter_clearing_area: GridRect::new(0, 0, 4, 4),
            world_regions: Arc::from([]),
            region_connections: Arc::from([]),
            world_points_of_interest: Arc::from([]),
            settlement_candidates: Arc::from([]),
            world_tags: Arc::from([]),
            terrain_features: Arc::from([TerrainFeatureSpec::new(
                "Synthetic Forest",
                crate::gameplay::world::TerrainRegistry::shared().dense_forest(),
                GridRect::new(4, 4, 6, 4),
            )
            .with_resource_stand(
                super::super::spec::TerrainFeatureResourceStandSpec::new(
                    node_id,
                    TerrainFeatureResourceStandLayoutKind::ForestClusterGrid3x3,
                    5,
                ),
            )]),
            spawn_regions: Arc::from([]),
            resource_nodes: Arc::from([]),
            wildlife_spawns: Arc::from([]),
            settlements: Arc::from([ScenarioSettlementDefinition {
                id: SettlementId::new(1),
                settlement_name: "Synthetic Settlement",
                control: ScenarioSettlementControlKind::PlayerControlled,
                position: GridPosition::new(1, 1),
                spawn_slot: SettlementSpawnSlot(0),
                households: Arc::from([]),
                buildings: Arc::from([]),
                sites: Arc::from([]),
                storage_anchors: Arc::from([ScenarioStorageAnchorSpec {
                    position: GridPosition::new(1, 1),
                    access: economy::StorageAccess::Public,
                    contents: Arc::from([]),
                    starter_stash: true,
                }]),
                resource_targets: Arc::from([]),
                unlocks: Arc::from([]),
                needs: None,
                labor_priorities: Arc::from([]),
                workstation_buffer_seeds: Arc::from([]),
                progression_stages: Arc::from([]),
            }]),
        }))
    }

    #[test]
    fn registry_rejects_unknown_resource_stand_node_id() {
        let result = ScenarioRegistry::from_test_definitions(&[(
            "invalid_forest_stand",
            "Invalid Forest Stand",
            "Synthetic invalid forest stand scenario",
            synthetic_forest_stand_scenario("mystery_tree"),
        )]);

        assert!(
            matches!(
                result,
                Err(super::super::assets::ScenarioLoadError::InvalidDefinition {
                    scenario_id,
                    path,
                    reason,
                }) if scenario_id.as_ref() == "invalid_forest_stand"
                    && path.as_ref() == "invalid_forest_stand"
                    && reason.contains("failed to resolve resource node `mystery_tree`")
            ),
            "expected invalid resource stand node id to be rejected during registry load"
        );
    }

    #[test]
    fn loaded_wildlife_spawn_exposes_explicit_or_default_herd_key() {
        let species = crate::gameplay::world::WildlifeSpeciesId::from_authored_key("deer");
        let habitat = GridRect::new(10, 6, 5, 4);
        let default_key = default_authored_wildlife_herd_key(species, habitat);
        let implicit = LoadedWildlifeSpawn {
            species,
            herd_key: None,
            sex: None,
            maturity_stage: None,
            position: GridPosition::new(12, 8),
            habitat,
            water_access: GridRect::new(8, 7, 2, 3),
            speed: 2.75,
            roam_start_index: 3,
        };
        let explicit = LoadedWildlifeSpawn {
            herd_key: Some(Box::from("north_forest_deer")),
            sex: Some(LivingSex::Female),
            maturity_stage: Some(LivingMaturityStage::Juvenile),
            ..implicit.clone()
        };

        assert_eq!(implicit.herd_key_or_default(), default_key);
        assert_eq!(explicit.herd_key_or_default().as_ref(), "north_forest_deer");
        assert_eq!(explicit.sex, Some(LivingSex::Female));
        assert_eq!(explicit.maturity_stage, Some(LivingMaturityStage::Juvenile));
    }

    #[test]
    fn loaded_scenarios_require_exactly_one_player_settlement() {
        let result = validate_loaded_scenario(
            &[
                synthetic_loaded_settlement(
                    1,
                    ScenarioSettlementControlKind::PlayerControlled,
                    0,
                    true,
                ),
                synthetic_loaded_settlement(
                    2,
                    ScenarioSettlementControlKind::PlayerControlled,
                    1,
                    false,
                ),
            ],
            "synthetic",
            "synthetic",
        );

        assert!(
            matches!(
                result,
                Err(super::super::assets::ScenarioLoadError::InvalidDefinition { reason, .. })
                    if reason.contains("expected exactly one player-controlled settlement, found 2")
            ),
            "loaded scenarios should reject duplicate player settlements"
        );
    }

    #[test]
    fn loaded_scenarios_require_unique_spawn_slots() {
        let result = validate_loaded_scenario(
            &[
                synthetic_loaded_settlement(
                    1,
                    ScenarioSettlementControlKind::PlayerControlled,
                    0,
                    true,
                ),
                synthetic_loaded_settlement(
                    2,
                    ScenarioSettlementControlKind::AiControlled,
                    0,
                    false,
                ),
            ],
            "synthetic",
            "synthetic",
        );

        assert!(
            matches!(
                result,
                Err(super::super::assets::ScenarioLoadError::InvalidDefinition { reason, .. })
                    if reason.contains("duplicate settlement spawn slots are not allowed")
            ),
            "loaded scenarios should reject duplicate settlement spawn slots"
        );
    }

    #[test]
    fn loaded_scenarios_require_player_spawn_slot_zero() {
        let result = validate_loaded_scenario(
            &[synthetic_loaded_settlement(
                1,
                ScenarioSettlementControlKind::PlayerControlled,
                3,
                true,
            )],
            "synthetic",
            "synthetic",
        );

        assert!(
            matches!(
                result,
                Err(super::super::assets::ScenarioLoadError::InvalidDefinition { reason, .. })
                    if reason.contains("expected the player settlement to use spawn slot 0, found 3")
            ),
            "loaded scenarios should keep the player spawn slot pinned to zero"
        );
    }
}
