use super::contracts::ScenarioEcologyMetadata;
use super::spec::{
    ForestStandRegenerationBias, LaborPrioritySpec, ScenarioSettlementControlKind,
    SettlementBootstrapRole, SettlementPopulationBand, SettlementStockPosture,
    TerrainFeatureResourceStandLayoutKind,
};
use crate::gameplay::ai::{LivingMaturityStage, LivingSex, Needs};
use crate::gameplay::construction::prelude::ConstructionState;
use crate::gameplay::settlement::{CitizenLifeStage, CitizenSex, SettlementId};
use crate::gameplay::world::{
    GridPosition, GridRect, MapDimensions, Season, SettlementSpawnSlot, SpawnRegionKind,
    TerrainKind, WildlifeSpeciesId,
};
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedResourceAmount {
    pub resource: Box<str>,
    pub amount: u32,
}

impl OwnedResourceAmount {
    pub fn new(resource: impl Into<Box<str>>, amount: u32) -> Self {
        Self {
            resource: resource.into(),
            amount,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedTerrainFeatureResourceStandSpec {
    pub node_id: Box<str>,
    pub layout: TerrainFeatureResourceStandLayoutKind,
    pub initial_amount_per_node: u32,
    pub recovery: Option<OwnedTerrainFeatureResourceStandRecoverySpec>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedTerrainFeatureResourceStandRecoverySpec {
    pub stand_family_id: Box<str>,
    pub target_density_per_100_cells: u16,
    pub regeneration_bias: ForestStandRegenerationBias,
}

impl OwnedTerrainFeatureResourceStandSpec {
    pub fn new(
        node_id: impl Into<Box<str>>,
        layout: TerrainFeatureResourceStandLayoutKind,
        initial_amount_per_node: u32,
    ) -> Self {
        Self {
            node_id: node_id.into(),
            layout,
            initial_amount_per_node,
            recovery: None,
        }
    }

    pub fn with_recovery(mut self, recovery: OwnedTerrainFeatureResourceStandRecoverySpec) -> Self {
        self.recovery = Some(recovery);
        self
    }
}

impl OwnedTerrainFeatureResourceStandRecoverySpec {
    pub fn new(
        stand_family_id: impl Into<Box<str>>,
        target_density_per_100_cells: u16,
        regeneration_bias: ForestStandRegenerationBias,
    ) -> Self {
        Self {
            stand_family_id: stand_family_id.into(),
            target_density_per_100_cells,
            regeneration_bias,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedTerrainFeatureSpec {
    pub name: Box<str>,
    pub kind: TerrainKind,
    pub footprint: GridRect,
    pub resource_stand: Option<OwnedTerrainFeatureResourceStandSpec>,
}

impl OwnedTerrainFeatureSpec {
    pub fn new(name: impl Into<Box<str>>, kind: TerrainKind, footprint: GridRect) -> Self {
        Self {
            name: name.into(),
            kind,
            footprint,
            resource_stand: None,
        }
    }

    pub fn with_resource_stand(
        mut self,
        resource_stand: OwnedTerrainFeatureResourceStandSpec,
    ) -> Self {
        self.resource_stand = Some(resource_stand);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedResourceNodeSpec {
    pub node_id: Box<str>,
    pub position: GridPosition,
    pub initial_amount_override: Option<u32>,
}

impl OwnedResourceNodeSpec {
    pub fn new(node_id: impl Into<Box<str>>, position: GridPosition) -> Self {
        Self {
            node_id: node_id.into(),
            position,
            initial_amount_override: None,
        }
    }

    pub fn with_amount(mut self, amount: u32) -> Self {
        self.initial_amount_override = Some(amount);
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct OwnedWildlifeSpawnSpec {
    pub species: WildlifeSpeciesId,
    pub herd_key: Option<Box<str>>,
    pub sex: Option<LivingSex>,
    pub maturity_stage: Option<LivingMaturityStage>,
    pub position: GridPosition,
    pub habitat: GridRect,
    pub water_access: GridRect,
    pub speed: f32,
    pub roam_start_index: u8,
}

impl OwnedWildlifeSpawnSpec {
    pub fn new(
        species: WildlifeSpeciesId,
        position: GridPosition,
        habitat: GridRect,
        water_access: GridRect,
        speed: f32,
        roam_start_index: u8,
    ) -> Self {
        Self {
            species,
            herd_key: None,
            sex: None,
            maturity_stage: None,
            position,
            habitat,
            water_access,
            speed,
            roam_start_index,
        }
    }

    pub fn with_herd_key(mut self, herd_key: impl Into<Box<str>>) -> Self {
        let herd_key = herd_key.into();
        assert!(
            !herd_key.trim().is_empty(),
            "wildlife herd key must not be empty"
        );
        self.herd_key = Some(herd_key);
        self
    }

    pub fn with_demographics(
        mut self,
        sex: Option<LivingSex>,
        maturity_stage: Option<LivingMaturityStage>,
    ) -> Self {
        self.sex = sex;
        self.maturity_stage = maturity_stage;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedWorldRegionSpec {
    pub id: Box<str>,
    pub name: Box<str>,
    pub kind: Box<str>,
    pub area: GridRect,
    pub tags: Arc<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedWorldRegionConnectionSpec {
    pub from_region_id: Box<str>,
    pub to_region_id: Box<str>,
    pub kind: Box<str>,
    pub tags: Arc<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedWorldPointOfInterestSpec {
    pub id: Box<str>,
    pub name: Box<str>,
    pub kind: Box<str>,
    pub position: GridPosition,
    pub tags: Arc<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedSettlementCandidateSpec {
    pub id: Box<str>,
    pub name: Box<str>,
    pub settlement_id: Option<SettlementId>,
    pub region_id: Box<str>,
    pub position: GridPosition,
    pub area: GridRect,
    pub control: ScenarioSettlementControlKind,
    pub bootstrap_policy: Option<OwnedSettlementBootstrapPolicySpec>,
    pub selected_start: bool,
    pub tags: Arc<[Box<str>]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedSettlementBootstrapPolicySpec {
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

impl OwnedWorldRegionSpec {
    pub fn new(
        id: impl Into<Box<str>>,
        name: impl Into<Box<str>>,
        kind: impl Into<Box<str>>,
        area: GridRect,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind: kind.into(),
            area,
            tags: Arc::from([]),
        }
    }

    pub fn with_tags(mut self, tags: Arc<[Box<str>]>) -> Self {
        self.tags = tags;
        self
    }
}

impl OwnedWorldRegionConnectionSpec {
    pub fn new(
        from_region_id: impl Into<Box<str>>,
        to_region_id: impl Into<Box<str>>,
        kind: impl Into<Box<str>>,
    ) -> Self {
        Self {
            from_region_id: from_region_id.into(),
            to_region_id: to_region_id.into(),
            kind: kind.into(),
            tags: Arc::from([]),
        }
    }

    pub fn with_tags(mut self, tags: Arc<[Box<str>]>) -> Self {
        self.tags = tags;
        self
    }
}

impl OwnedWorldPointOfInterestSpec {
    pub fn new(
        id: impl Into<Box<str>>,
        name: impl Into<Box<str>>,
        kind: impl Into<Box<str>>,
        position: GridPosition,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind: kind.into(),
            position,
            tags: Arc::from([]),
        }
    }

    pub fn with_tags(mut self, tags: Arc<[Box<str>]>) -> Self {
        self.tags = tags;
        self
    }
}

impl OwnedSettlementCandidateSpec {
    pub fn new(
        id: impl Into<Box<str>>,
        name: impl Into<Box<str>>,
        region_id: impl Into<Box<str>>,
        position: GridPosition,
        area: GridRect,
        control: ScenarioSettlementControlKind,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            settlement_id: None,
            region_id: region_id.into(),
            position,
            area,
            control,
            bootstrap_policy: None,
            selected_start: false,
            tags: Arc::from([]),
        }
    }

    pub fn with_settlement_id(mut self, settlement_id: SettlementId) -> Self {
        self.settlement_id = Some(settlement_id);
        self
    }

    pub fn selected_start(mut self) -> Self {
        self.selected_start = true;
        self
    }

    pub fn with_bootstrap_policy(
        mut self,
        bootstrap_policy: OwnedSettlementBootstrapPolicySpec,
    ) -> Self {
        self.bootstrap_policy = Some(bootstrap_policy);
        self
    }

    pub fn with_tags(mut self, tags: Arc<[Box<str>]>) -> Self {
        self.tags = tags;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedSpawnRegionSpec {
    pub name: Box<str>,
    pub kind: SpawnRegionKind,
    pub area: GridRect,
    pub slot: Option<SettlementSpawnSlot>,
}

impl OwnedSpawnRegionSpec {
    pub fn new(
        name: impl Into<Box<str>>,
        kind: SpawnRegionKind,
        area: GridRect,
        slot: Option<SettlementSpawnSlot>,
    ) -> Self {
        Self {
            name: name.into(),
            kind,
            area,
            slot,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedCitizenSpec {
    pub name: Box<str>,
    pub position: GridPosition,
    pub life_stage: CitizenLifeStage,
    pub sex: CitizenSex,
    pub parents: Arc<[Box<str>]>,
}

impl OwnedCitizenSpec {
    pub fn adult(name: impl Into<Box<str>>, position: GridPosition, sex: CitizenSex) -> Self {
        Self {
            name: name.into(),
            position,
            life_stage: CitizenLifeStage::Adult,
            sex,
            parents: Arc::from([]),
        }
    }

    pub fn child(
        name: impl Into<Box<str>>,
        position: GridPosition,
        sex: CitizenSex,
        parents: Arc<[Box<str>]>,
    ) -> Self {
        Self {
            name: name.into(),
            position,
            life_stage: CitizenLifeStage::Child,
            sex,
            parents,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedHouseholdCoupleSpec {
    pub first_parent: Box<str>,
    pub second_parent: Box<str>,
}

impl OwnedHouseholdCoupleSpec {
    pub fn new(first_parent: impl Into<Box<str>>, second_parent: impl Into<Box<str>>) -> Self {
        Self {
            first_parent: first_parent.into(),
            second_parent: second_parent.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedHouseholdSpec {
    pub citizens: Arc<[OwnedCitizenSpec]>,
    pub residence_building_id: Option<Box<str>>,
    pub birth_couple: Option<OwnedHouseholdCoupleSpec>,
}

impl OwnedHouseholdSpec {
    pub fn new(citizens: Arc<[OwnedCitizenSpec]>) -> Self {
        Self {
            citizens,
            residence_building_id: None,
            birth_couple: None,
        }
    }

    pub fn with_residence(mut self, residence_building_id: impl Into<Box<str>>) -> Self {
        self.residence_building_id = Some(residence_building_id.into());
        self
    }

    pub fn with_couple(mut self, birth_couple: OwnedHouseholdCoupleSpec) -> Self {
        self.birth_couple = Some(birth_couple);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedPlacedBuildingSpec {
    pub id: Box<str>,
    pub kind: Box<str>,
    pub position: GridPosition,
}

impl OwnedPlacedBuildingSpec {
    pub fn new(id: impl Into<Box<str>>, kind: impl Into<Box<str>>, position: GridPosition) -> Self {
        Self {
            id: id.into(),
            kind: kind.into(),
            position,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedConstructionSiteSpec {
    pub target: Box<str>,
    pub position: GridPosition,
    pub state: ConstructionState,
}

impl OwnedConstructionSiteSpec {
    pub fn new(
        target: impl Into<Box<str>>,
        position: GridPosition,
        state: ConstructionState,
    ) -> Self {
        Self {
            target: target.into(),
            position,
            state,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedWorkstationBufferSeedSpec {
    pub building_id: Box<str>,
    pub inputs: Arc<[OwnedResourceAmount]>,
}

impl OwnedWorkstationBufferSeedSpec {
    pub fn inputs(building_id: impl Into<Box<str>>, inputs: Arc<[OwnedResourceAmount]>) -> Self {
        Self {
            building_id: building_id.into(),
            inputs,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedScenarioStorageAnchorSpec {
    pub position: GridPosition,
    pub access: crate::gameplay::economy::StorageAccess,
    pub contents: Arc<[OwnedResourceAmount]>,
    pub starter_stash: bool,
}

impl OwnedScenarioStorageAnchorSpec {
    pub fn new(
        position: GridPosition,
        access: crate::gameplay::economy::StorageAccess,
        contents: Arc<[OwnedResourceAmount]>,
        starter_stash: bool,
    ) -> Self {
        Self {
            position,
            access,
            contents,
            starter_stash,
        }
    }

    pub fn public(position: GridPosition, contents: Arc<[OwnedResourceAmount]>) -> Self {
        Self::new(
            position,
            crate::gameplay::economy::StorageAccess::Public,
            contents,
            false,
        )
    }

    pub fn starter_stash(position: GridPosition, contents: Arc<[OwnedResourceAmount]>) -> Self {
        Self::new(
            position,
            crate::gameplay::economy::StorageAccess::Public,
            contents,
            true,
        )
    }
}

#[derive(Debug, Clone)]
pub struct OwnedScenarioSettlementDefinition {
    pub id: SettlementId,
    pub settlement_name: Box<str>,
    pub control: ScenarioSettlementControlKind,
    pub bootstrap_policy: Option<OwnedSettlementBootstrapPolicySpec>,
    pub position: GridPosition,
    pub spawn_slot: SettlementSpawnSlot,
    pub households: Arc<[OwnedHouseholdSpec]>,
    pub buildings: Arc<[OwnedPlacedBuildingSpec]>,
    pub sites: Arc<[OwnedConstructionSiteSpec]>,
    pub storage_anchors: Arc<[OwnedScenarioStorageAnchorSpec]>,
    pub resource_targets: Arc<[OwnedResourceAmount]>,
    pub unlocks: Arc<[Unlock]>,
    pub needs: Option<Needs>,
    pub labor_priorities: Arc<[LaborPrioritySpec]>,
    pub workstation_buffer_seeds: Arc<[OwnedWorkstationBufferSeedSpec]>,
}

impl OwnedScenarioSettlementDefinition {
    pub fn new(
        id: SettlementId,
        settlement_name: impl Into<Box<str>>,
        control: ScenarioSettlementControlKind,
        position: GridPosition,
        spawn_slot: SettlementSpawnSlot,
    ) -> Self {
        Self {
            id,
            settlement_name: settlement_name.into(),
            control,
            bootstrap_policy: None,
            position,
            spawn_slot,
            households: Arc::from([]),
            buildings: Arc::from([]),
            sites: Arc::from([]),
            storage_anchors: Arc::from([]),
            resource_targets: Arc::from([]),
            unlocks: Arc::from([]),
            needs: None,
            labor_priorities: Arc::from([]),
            workstation_buffer_seeds: Arc::from([]),
        }
    }

    pub fn with_bootstrap_policy(
        mut self,
        bootstrap_policy: OwnedSettlementBootstrapPolicySpec,
    ) -> Self {
        self.bootstrap_policy = Some(bootstrap_policy);
        self
    }
}

#[derive(Debug, Clone)]
pub struct OwnedScenarioDefinition {
    pub map_name: Box<str>,
    pub starting_season: Season,
    pub dimensions: MapDimensions,
    pub starter_clearing_area: GridRect,
    pub ecology_metadata: Option<ScenarioEcologyMetadata>,
    pub generation_provenance: Option<super::provenance::ProceduralGenerationProvenance>,
    pub world_regions: Arc<[OwnedWorldRegionSpec]>,
    pub region_connections: Arc<[OwnedWorldRegionConnectionSpec]>,
    pub world_points_of_interest: Arc<[OwnedWorldPointOfInterestSpec]>,
    pub settlement_candidates: Arc<[OwnedSettlementCandidateSpec]>,
    pub world_tags: Arc<[Box<str>]>,
    pub terrain_features: Arc<[OwnedTerrainFeatureSpec]>,
    pub spawn_regions: Arc<[OwnedSpawnRegionSpec]>,
    pub resource_nodes: Arc<[OwnedResourceNodeSpec]>,
    pub wildlife_spawns: Arc<[OwnedWildlifeSpawnSpec]>,
    pub settlements: Arc<[OwnedScenarioSettlementDefinition]>,
}

impl OwnedScenarioDefinition {
    pub fn new(
        map_name: impl Into<Box<str>>,
        starting_season: Season,
        dimensions: MapDimensions,
        starter_clearing_area: GridRect,
    ) -> Self {
        Self {
            map_name: map_name.into(),
            starting_season,
            dimensions,
            starter_clearing_area,
            ecology_metadata: None,
            generation_provenance: None,
            world_regions: Arc::from([]),
            region_connections: Arc::from([]),
            world_points_of_interest: Arc::from([]),
            settlement_candidates: Arc::from([]),
            world_tags: Arc::from([]),
            terrain_features: Arc::from([]),
            spawn_regions: Arc::from([]),
            resource_nodes: Arc::from([]),
            wildlife_spawns: Arc::from([]),
            settlements: Arc::from([]),
        }
    }
}
