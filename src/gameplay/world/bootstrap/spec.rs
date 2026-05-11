use crate::gameplay::ai::{LivingMaturityStage, LivingSex, Needs};
use crate::gameplay::construction::prelude::ConstructionState;
use crate::gameplay::economy::{NodeCatalog, ResourceNodeKind, StorageAccess};
use crate::gameplay::settlement::{CitizenLifeStage, CitizenSex, SettlementId, WorkCategory};
use crate::prelude::*;
use ron::value::RawValue;
use serde::{Deserialize, de::DeserializeOwned};
use strum::{AsRefStr, Display, EnumString};

#[cfg(test)]
use super::progression::ScenarioProgressionConditionScope;
use crate::gameplay::world::{
    GridPosition, GridRect, MapDimensions, Season, SettlementSpawnSlot, SpawnRegionKind,
    SpawnRegionRegistry, TerrainKind, WildlifeSpeciesId,
};

#[derive(Clone, Copy)]
pub struct TerrainFeatureSpec {
    pub name: &'static str,
    pub kind: TerrainKind,
    pub footprint: GridRect,
    pub resource_stand: Option<TerrainFeatureResourceStandSpec>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumString, AsRefStr)]
pub enum TerrainFeatureResourceStandLayoutKind {
    #[strum(serialize = "forest_cluster_grid_3x3")]
    ForestClusterGrid3x3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumString, AsRefStr, Deserialize)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum ForestStandRegenerationBias {
    Balanced,
    EdgeFavoring,
    InteriorFavoring,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerrainFeatureResourceStandRecoverySpec {
    pub stand_family_id: &'static str,
    pub target_density_per_100_cells: u16,
    pub regeneration_bias: ForestStandRegenerationBias,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerrainFeatureResourceStandSpec {
    pub node_id: &'static str,
    pub layout: TerrainFeatureResourceStandLayoutKind,
    pub initial_amount_per_node: u32,
    pub recovery: Option<TerrainFeatureResourceStandRecoverySpec>,
}

impl TerrainFeatureSpec {
    pub const fn new(name: &'static str, kind: TerrainKind, footprint: GridRect) -> Self {
        Self {
            name,
            kind,
            footprint,
            resource_stand: None,
        }
    }

    pub const fn with_resource_stand(
        mut self,
        resource_stand: TerrainFeatureResourceStandSpec,
    ) -> Self {
        self.resource_stand = Some(resource_stand);
        self
    }
}

impl TerrainFeatureResourceStandSpec {
    pub const fn new(
        node_id: &'static str,
        layout: TerrainFeatureResourceStandLayoutKind,
        initial_amount_per_node: u32,
    ) -> Self {
        Self {
            node_id,
            layout,
            initial_amount_per_node,
            recovery: None,
        }
    }

    pub const fn with_recovery(
        mut self,
        recovery: TerrainFeatureResourceStandRecoverySpec,
    ) -> Self {
        self.recovery = Some(recovery);
        self
    }
}

impl TerrainFeatureResourceStandRecoverySpec {
    pub const fn new(
        stand_family_id: &'static str,
        target_density_per_100_cells: u16,
        regeneration_bias: ForestStandRegenerationBias,
    ) -> Self {
        Self {
            stand_family_id,
            target_density_per_100_cells,
            regeneration_bias,
        }
    }
}

#[derive(Clone, Copy)]
pub struct ResourceNodeSpec {
    pub node_id: &'static str,
    pub position: GridPosition,
    pub initial_amount_override: Option<u32>,
}

impl ResourceNodeSpec {
    pub const fn new(node_id: &'static str, position: GridPosition) -> Self {
        Self {
            node_id,
            position,
            initial_amount_override: None,
        }
    }

    pub fn resolve_kind(self, node_catalog: &NodeCatalog) -> ResourceNodeKind {
        node_catalog.resolve(self.node_id).unwrap_or_else(|_| {
            panic!(
                "unknown authored resource node id `{}` in authored scenario",
                self.node_id
            )
        })
    }

    pub const fn with_amount(mut self, amount: u32) -> Self {
        self.initial_amount_override = Some(amount);
        self
    }

    pub const fn berry_bush(amount: u32, position: GridPosition) -> Self {
        Self::new("berry_bush", position).with_amount(amount)
    }

    pub const fn stick_scrub(amount: u32, position: GridPosition) -> Self {
        Self::new("stick_scrub", position).with_amount(amount)
    }

    pub const fn fallen_timber(amount: u32, position: GridPosition) -> Self {
        Self::new("fallen_timber", position).with_amount(amount)
    }

    pub const fn timber_tree(amount: u32, position: GridPosition) -> Self {
        Self::new("timber_tree", position).with_amount(amount)
    }

    pub const fn fishing_spot(amount: u32, position: GridPosition) -> Self {
        Self::new("fishing_spot", position).with_amount(amount)
    }

    pub const fn stone_outcrop_harvest(amount: u32, position: GridPosition) -> Self {
        Self::new("stone_outcrop_harvest", position).with_amount(amount)
    }

    pub const fn wild_barley_patch(amount: u32, position: GridPosition) -> Self {
        Self::new("wild_barley_patch", position).with_amount(amount)
    }

    pub const fn apple_tree(position: GridPosition) -> Self {
        Self::new("apple_tree", position)
    }
}

#[derive(Clone, Copy)]
pub struct WildlifeSpawnSpec {
    pub species: WildlifeSpeciesId,
    pub herd_key: Option<&'static str>,
    pub sex: Option<LivingSex>,
    pub maturity_stage: Option<LivingMaturityStage>,
    pub position: GridPosition,
    pub habitat: GridRect,
    pub water_access: GridRect,
    pub speed: f32,
    pub roam_start_index: u8,
}

impl WildlifeSpawnSpec {
    pub const fn new(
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

    pub const fn with_herd_key(mut self, herd_key: &'static str) -> Self {
        assert!(!herd_key.is_empty(), "wildlife herd key must not be empty");
        self.herd_key = Some(herd_key);
        self
    }

    pub const fn with_demographics(
        mut self,
        sex: Option<LivingSex>,
        maturity_stage: Option<LivingMaturityStage>,
    ) -> Self {
        self.sex = sex;
        self.maturity_stage = maturity_stage;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldRegionSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: &'static str,
    pub area: GridRect,
    pub tags: &'static [&'static str],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldRegionConnectionSpec {
    pub from_region_id: &'static str,
    pub to_region_id: &'static str,
    pub kind: &'static str,
    pub tags: &'static [&'static str],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldPointOfInterestSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: &'static str,
    pub position: GridPosition,
    pub tags: &'static [&'static str],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettlementCandidateSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub settlement_id: Option<SettlementId>,
    pub region_id: &'static str,
    pub position: GridPosition,
    pub area: GridRect,
    pub control: ScenarioSettlementControlKind,
    pub bootstrap_policy: Option<SettlementBootstrapPolicySpec>,
    pub selected_start: bool,
    pub tags: &'static [&'static str],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettlementBootstrapPolicySpec {
    pub policy_id: &'static str,
    pub policy_label: &'static str,
    pub role: SettlementBootstrapRole,
    pub population_band: SettlementPopulationBand,
    pub starter_template_id: Option<&'static str>,
    pub household_count: u16,
    pub citizen_count: u16,
    pub starter_structure_kinds: &'static [&'static str],
    pub starter_site_targets: &'static [&'static str],
    pub stock_posture: SettlementStockPosture,
    pub bootstrap_tags: &'static [&'static str],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Display, EnumString)]
#[strum(serialize_all = "snake_case")]
pub enum SettlementBootstrapRole {
    PrimarySettlement,
    SatelliteSettlement,
    FrontierOutpost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Display, EnumString)]
#[strum(serialize_all = "snake_case")]
pub enum SettlementPopulationBand {
    Camp,
    Hamlet,
    Village,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Display, EnumString)]
#[strum(serialize_all = "snake_case")]
pub enum SettlementStockPosture {
    Bare,
    Lean,
    Balanced,
    Provisioned,
}

impl WorldRegionSpec {
    pub const fn new(
        id: &'static str,
        name: &'static str,
        kind: &'static str,
        area: GridRect,
    ) -> Self {
        Self {
            id,
            name,
            kind,
            area,
            tags: &[],
        }
    }

    pub const fn with_tags(mut self, tags: &'static [&'static str]) -> Self {
        self.tags = tags;
        self
    }
}

impl WorldRegionConnectionSpec {
    pub const fn new(
        from_region_id: &'static str,
        to_region_id: &'static str,
        kind: &'static str,
    ) -> Self {
        Self {
            from_region_id,
            to_region_id,
            kind,
            tags: &[],
        }
    }

    pub const fn with_tags(mut self, tags: &'static [&'static str]) -> Self {
        self.tags = tags;
        self
    }
}

impl WorldPointOfInterestSpec {
    pub const fn new(
        id: &'static str,
        name: &'static str,
        kind: &'static str,
        position: GridPosition,
    ) -> Self {
        Self {
            id,
            name,
            kind,
            position,
            tags: &[],
        }
    }

    pub const fn with_tags(mut self, tags: &'static [&'static str]) -> Self {
        self.tags = tags;
        self
    }
}

impl SettlementCandidateSpec {
    pub const fn new(
        id: &'static str,
        name: &'static str,
        region_id: &'static str,
        position: GridPosition,
        area: GridRect,
        control: ScenarioSettlementControlKind,
    ) -> Self {
        Self {
            id,
            name,
            settlement_id: None,
            region_id,
            position,
            area,
            control,
            bootstrap_policy: None,
            selected_start: false,
            tags: &[],
        }
    }

    pub const fn with_settlement_id(mut self, settlement_id: SettlementId) -> Self {
        self.settlement_id = Some(settlement_id);
        self
    }

    pub const fn selected_start(mut self) -> Self {
        self.selected_start = true;
        self
    }

    pub const fn with_bootstrap_policy(
        mut self,
        bootstrap_policy: SettlementBootstrapPolicySpec,
    ) -> Self {
        self.bootstrap_policy = Some(bootstrap_policy);
        self
    }

    pub const fn with_tags(mut self, tags: &'static [&'static str]) -> Self {
        self.tags = tags;
        self
    }
}

#[derive(Clone, Copy)]
pub struct SpawnRegionSpec {
    pub name: &'static str,
    pub kind: SpawnRegionKind,
    pub area: GridRect,
    pub slot: Option<SettlementSpawnSlot>,
}

impl SpawnRegionSpec {
    pub fn settlement(name: &'static str, area: GridRect, slot: SettlementSpawnSlot) -> Self {
        Self {
            name,
            kind: SpawnRegionRegistry::shared().settlement_start(),
            area,
            slot: Some(slot),
        }
    }

    pub fn wildlife(name: &'static str, area: GridRect) -> Self {
        Self {
            name,
            kind: SpawnRegionRegistry::shared().wildlife_habitat(),
            area,
            slot: None,
        }
    }
}

#[derive(Clone)]
pub struct CitizenSpec {
    pub name: &'static str,
    pub position: GridPosition,
    pub life_stage: CitizenLifeStage,
    pub sex: CitizenSex,
    pub parents: Arc<[&'static str]>,
}

impl CitizenSpec {
    pub fn adult(name: &'static str, position: GridPosition, sex: CitizenSex) -> Self {
        Self {
            name,
            position,
            life_stage: CitizenLifeStage::Adult,
            sex,
            parents: Arc::from([]),
        }
    }

    #[allow(dead_code)]
    pub fn child(
        name: &'static str,
        position: GridPosition,
        sex: CitizenSex,
        parents: Arc<[&'static str]>,
    ) -> Self {
        Self {
            name,
            position,
            life_stage: CitizenLifeStage::Child,
            sex,
            parents,
        }
    }
}

#[derive(Clone, Copy)]
pub struct HouseholdCoupleSpec {
    pub first_parent: &'static str,
    pub second_parent: &'static str,
}

impl HouseholdCoupleSpec {
    pub const fn new(first_parent: &'static str, second_parent: &'static str) -> Self {
        Self {
            first_parent,
            second_parent,
        }
    }
}

#[derive(Clone)]
pub struct HouseholdSpec {
    pub citizens: Arc<[CitizenSpec]>,
    pub residence_building_id: Option<&'static str>,
    pub birth_couple: Option<HouseholdCoupleSpec>,
}

impl HouseholdSpec {
    pub fn new(citizens: Arc<[CitizenSpec]>) -> Self {
        Self {
            citizens,
            residence_building_id: None,
            birth_couple: None,
        }
    }

    pub fn with_residence(mut self, residence_building_id: &'static str) -> Self {
        self.residence_building_id = Some(residence_building_id);
        self
    }

    pub fn with_couple(mut self, birth_couple: HouseholdCoupleSpec) -> Self {
        self.birth_couple = Some(birth_couple);
        self
    }
}

#[derive(Clone, Copy)]
pub struct PlacedBuildingSpec {
    pub id: &'static str,
    pub kind: &'static str,
    pub position: GridPosition,
}

impl PlacedBuildingSpec {
    pub const fn new(id: &'static str, kind: &'static str, position: GridPosition) -> Self {
        Self { id, kind, position }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConstructionSiteSpec {
    pub target: &'static str,
    pub position: GridPosition,
    pub state: ConstructionState,
}

impl ConstructionSiteSpec {
    pub const fn new(
        target: &'static str,
        position: GridPosition,
        state: ConstructionState,
    ) -> Self {
        Self {
            target,
            position,
            state,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct LaborPrioritySpec {
    pub category: WorkCategory,
    pub priority: i32,
}

impl LaborPrioritySpec {
    pub const fn new(category: WorkCategory, priority: i32) -> Self {
        Self { category, priority }
    }
}

#[derive(Clone)]
pub struct WorkstationBufferSeedSpec {
    pub building_id: &'static str,
    pub inputs: Arc<[(&'static str, u32)]>,
}

impl WorkstationBufferSeedSpec {
    pub fn inputs(building_id: &'static str, inputs: Arc<[(&'static str, u32)]>) -> Self {
        Self {
            building_id,
            inputs,
        }
    }
}

#[derive(Clone)]
pub struct ScenarioStorageAnchorSpec {
    pub position: GridPosition,
    pub access: StorageAccess,
    pub contents: Arc<[(&'static str, u32)]>,
    pub starter_stash: bool,
}

impl ScenarioStorageAnchorSpec {
    pub fn new(
        position: GridPosition,
        access: StorageAccess,
        contents: Arc<[(&'static str, u32)]>,
        starter_stash: bool,
    ) -> Self {
        Self {
            position,
            access,
            contents,
            starter_stash,
        }
    }

    pub fn public(position: GridPosition, contents: Arc<[(&'static str, u32)]>) -> Self {
        Self::new(position, StorageAccess::Public, contents, false)
    }

    pub fn starter_stash(position: GridPosition, contents: Arc<[(&'static str, u32)]>) -> Self {
        Self::new(position, StorageAccess::Public, contents, true)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScenarioSettlementControlKind {
    PlayerControlled,
    AiControlled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScenarioProgressionPolicy {
    Once,
    Repeatable,
}

#[derive(Clone, Copy)]
pub struct ScenarioProgressionCondition {
    id: &'static str,
    payload: &'static RawValue,
}

impl std::fmt::Debug for ScenarioProgressionCondition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScenarioProgressionCondition")
            .field("id", &self.id)
            .finish()
    }
}

impl ScenarioProgressionCondition {
    pub const fn new(id: &'static str, payload: &'static RawValue) -> Self {
        Self { id, payload }
    }

    pub fn id(&self) -> &'static str {
        self.id
    }

    pub fn payload(&self) -> &'static RawValue {
        self.payload
    }

    pub fn decode_payload<T>(&self) -> Result<T, ron::error::SpannedError>
    where
        T: DeserializeOwned,
    {
        self.payload.into_rust()
    }
}

#[derive(Clone, Copy)]
pub struct ScenarioProgressionAction {
    id: &'static str,
    payload: &'static RawValue,
}

impl std::fmt::Debug for ScenarioProgressionAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScenarioProgressionAction")
            .field("id", &self.id)
            .finish()
    }
}

impl ScenarioProgressionAction {
    pub const fn new(id: &'static str, payload: &'static RawValue) -> Self {
        Self { id, payload }
    }

    pub fn id(&self) -> &'static str {
        self.id
    }

    pub fn payload(&self) -> &'static RawValue {
        self.payload
    }

    pub fn decode_payload<T>(&self) -> Result<T, ron::error::SpannedError>
    where
        T: DeserializeOwned,
    {
        self.payload.into_rust()
    }
}

#[derive(Clone)]
pub struct ScenarioProgressionStage {
    pub id: &'static str,
    pub policy: ScenarioProgressionPolicy,
    pub conditions: Arc<[ScenarioProgressionCondition]>,
    pub actions: Arc<[ScenarioProgressionAction]>,
}

#[derive(Clone)]
pub struct ScenarioSettlementDefinition {
    pub id: SettlementId,
    pub settlement_name: &'static str,
    pub control: ScenarioSettlementControlKind,
    pub position: GridPosition,
    pub spawn_slot: SettlementSpawnSlot,
    pub households: Arc<[HouseholdSpec]>,
    pub buildings: Arc<[PlacedBuildingSpec]>,
    pub sites: Arc<[ConstructionSiteSpec]>,
    pub storage_anchors: Arc<[ScenarioStorageAnchorSpec]>,
    pub resource_targets: Arc<[(&'static str, u32)]>,
    pub unlocks: Arc<[Unlock]>,
    pub needs: Option<Needs>,
    pub labor_priorities: Arc<[LaborPrioritySpec]>,
    pub workstation_buffer_seeds: Arc<[WorkstationBufferSeedSpec]>,
    pub progression_stages: Arc<[ScenarioProgressionStage]>,
}

#[derive(Clone)]
pub struct ScenarioDefinition {
    pub map_name: &'static str,
    pub starting_season: Season,
    pub dimensions: MapDimensions,
    pub starter_clearing_area: GridRect,
    pub world_regions: Arc<[WorldRegionSpec]>,
    pub region_connections: Arc<[WorldRegionConnectionSpec]>,
    pub world_points_of_interest: Arc<[WorldPointOfInterestSpec]>,
    pub settlement_candidates: Arc<[SettlementCandidateSpec]>,
    pub world_tags: Arc<[&'static str]>,
    pub terrain_features: Arc<[TerrainFeatureSpec]>,
    pub spawn_regions: Arc<[SpawnRegionSpec]>,
    pub resource_nodes: Arc<[ResourceNodeSpec]>,
    pub wildlife_spawns: Arc<[WildlifeSpawnSpec]>,
    pub settlements: Arc<[ScenarioSettlementDefinition]>,
}

impl ScenarioDefinition {
    pub fn settlement_by_id(&self, settlement_id: SettlementId) -> &ScenarioSettlementDefinition {
        self.settlements
            .iter()
            .find(|settlement| settlement.id == settlement_id)
            .unwrap_or_else(|| panic!("missing authored settlement id {}", settlement_id.raw()))
    }

    pub fn settlement_by_control(
        &self,
        control: ScenarioSettlementControlKind,
    ) -> &ScenarioSettlementDefinition {
        self.settlements
            .iter()
            .find(|settlement| settlement.control == control)
            .unwrap_or_else(|| panic!("missing authored settlement with control {control:?}"))
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;
    use crate::gameplay::economy::test_support;
    use crate::gameplay::world::bootstrap::contracts::{
        AuthoredScenarioResourceNode, authored_scenario_contract,
    };
    use crate::gameplay::world::bootstrap::progression::{
        NO_CONSTRUCTION_SITES_CONDITION_ID, NoConstructionSitesConditionPayload,
        QUEUE_SITES_ACTION_ID, RAISE_RESOURCE_TARGET_MINIMUMS_ACTION_ID,
    };
    use crate::gameplay::world::bootstrap::{scenario_definition_by_id, scenario_ids};
    use crate::prelude::WildlifeSpeciesId;
    use crate::prelude::*;

    #[derive(Debug, Deserialize)]
    struct TestQueueSitesPayload {
        sites: Vec<ron::value::Value>,
    }

    #[derive(Debug, Deserialize)]
    struct TestRaiseResourceTargetMinimumsPayload {
        targets: Vec<ron::value::Value>,
    }

    fn rects_overlap(left: GridRect, right: GridRect) -> bool {
        let left_max = left.max_exclusive();
        let right_max = right.max_exclusive();

        left.min.x < right_max.x
            && left_max.x > right.min.x
            && left.min.y < right_max.y
            && left_max.y > right.min.y
    }

    fn settlement_region(
        definition: &ScenarioDefinition,
        slot: SettlementSpawnSlot,
    ) -> &SpawnRegionSpec {
        definition
            .spawn_regions
            .iter()
            .find(|region| region.slot == Some(slot))
            .expect("scenario should define a settlement spawn region for each slot")
    }

    fn settlement_by_control(
        definition: &ScenarioDefinition,
        control: ScenarioSettlementControlKind,
    ) -> &ScenarioSettlementDefinition {
        definition.settlement_by_control(control)
    }

    fn starter_stash(settlement: &ScenarioSettlementDefinition) -> &ScenarioStorageAnchorSpec {
        settlement
            .storage_anchors
            .iter()
            .find(|anchor| anchor.starter_stash)
            .expect("settlement should expose a starter stash")
    }

    fn assert_settlement_seed_positions(definition: &ScenarioDefinition) {
        for settlement in definition.settlements.iter() {
            let region = settlement_region(definition, settlement.spawn_slot).area;
            assert!(region.contains(settlement.position));
            for anchor in settlement.storage_anchors.iter() {
                assert!(
                    region.contains(anchor.position),
                    "storage anchor at {:?} should start inside the settlement region {:?}",
                    anchor.position,
                    region
                );
            }
            for household in settlement.households.iter() {
                for citizen in household.citizens.iter() {
                    assert!(
                        region.contains(citizen.position),
                        "settlement citizen {} should start inside the settlement region {:?}",
                        citizen.name,
                        region
                    );
                }
            }
        }
    }

    fn assert_wildlife_water_access_overlaps_authored_water(definition: &ScenarioDefinition) {
        let terrain_registry = TerrainRegistry::shared();
        let water_regions = definition
            .terrain_features
            .iter()
            .filter(|feature| terrain_registry.is_water(feature.kind))
            .map(|feature| feature.footprint)
            .collect::<Vec<_>>();
        assert!(
            !water_regions.is_empty(),
            "scenario should define at least one authored water feature"
        );

        for wildlife in definition.wildlife_spawns.iter() {
            assert!(
                water_regions
                    .iter()
                    .copied()
                    .any(|water_region| rects_overlap(wildlife.water_access, water_region)),
                "wildlife water access {:?} should overlap an authored water feature",
                wildlife.water_access
            );
        }
    }

    fn manifest_resource_nodes(scenario_id: &str) -> Vec<AuthoredScenarioResourceNode> {
        authored_scenario_contract(scenario_id)
            .manifest
            .resource_nodes
    }

    fn count_manifest_resource_nodes(
        resource_nodes: &[AuthoredScenarioResourceNode],
        node_kind: crate::gameplay::economy::ResourceNodeKind,
    ) -> usize {
        resource_nodes
            .iter()
            .filter(|node| node.kind == node_kind)
            .count()
    }

    fn manifest_resource_positions(
        resource_nodes: &[AuthoredScenarioResourceNode],
        node_kind: crate::gameplay::economy::ResourceNodeKind,
    ) -> Vec<GridPosition> {
        let mut positions = resource_nodes
            .iter()
            .filter_map(|node| (node.kind == node_kind).then_some(node.position))
            .collect::<Vec<_>>();
        positions.sort_unstable_by_key(|position| (position.0.y, position.0.x));
        positions
    }

    fn manifest_resource_total_amount(
        resource_nodes: &[AuthoredScenarioResourceNode],
        node_kind: crate::gameplay::economy::ResourceNodeKind,
        resource: crate::gameplay::economy::ResourceId,
    ) -> u32 {
        resource_nodes
            .iter()
            .filter(|node| node.kind == node_kind)
            .flat_map(|node| node.facets.iter())
            .filter_map(|facet| (facet.resource == resource).then_some(facet.amount))
            .sum()
    }

    fn guided_timber_tree_positions() -> Vec<GridPosition> {
        let mut positions = vec![
            GridPosition::new(27, 11),
            GridPosition::new(30, 11),
            GridPosition::new(24, 12),
            GridPosition::new(24, 14),
            GridPosition::new(32, 14),
            GridPosition::new(24, 17),
            GridPosition::new(27, 18),
            GridPosition::new(28, 18),
            GridPosition::new(30, 18),
            GridPosition::new(102, 23),
            GridPosition::new(105, 23),
            GridPosition::new(99, 24),
            GridPosition::new(99, 27),
            GridPosition::new(107, 27),
            GridPosition::new(99, 30),
            GridPosition::new(102, 31),
            GridPosition::new(103, 31),
            GridPosition::new(105, 31),
            GridPosition::new(67, 40),
            GridPosition::new(70, 40),
            GridPosition::new(71, 40),
            GridPosition::new(72, 40),
            GridPosition::new(73, 40),
            GridPosition::new(75, 40),
            GridPosition::new(76, 43),
            GridPosition::new(67, 43),
            GridPosition::new(67, 45),
            GridPosition::new(70, 46),
            GridPosition::new(72, 46),
            GridPosition::new(75, 46),
            GridPosition::new(66, 50),
            GridPosition::new(69, 50),
            GridPosition::new(72, 50),
            GridPosition::new(66, 53),
            GridPosition::new(74, 53),
            GridPosition::new(70, 54),
            GridPosition::new(11, 57),
            GridPosition::new(14, 57),
            GridPosition::new(8, 58),
            GridPosition::new(8, 60),
            GridPosition::new(15, 60),
            GridPosition::new(15, 61),
            GridPosition::new(75, 62),
            GridPosition::new(77, 62),
            GridPosition::new(8, 63),
            GridPosition::new(15, 63),
            GridPosition::new(72, 63),
            GridPosition::new(11, 64),
            GridPosition::new(81, 64),
            GridPosition::new(72, 66),
            GridPosition::new(81, 66),
            GridPosition::new(81, 67),
            GridPosition::new(72, 69),
            GridPosition::new(75, 70),
            GridPosition::new(76, 70),
            GridPosition::new(77, 70),
            GridPosition::new(80, 70),
        ];
        positions.sort_unstable_by_key(|position| (position.0.y, position.0.x));
        positions
    }

    fn sandbox_timber_tree_positions() -> Vec<GridPosition> {
        let mut positions = vec![
            GridPosition::new(24, 4),
            GridPosition::new(27, 4),
            GridPosition::new(28, 4),
            GridPosition::new(30, 4),
            GridPosition::new(31, 4),
            GridPosition::new(33, 4),
            GridPosition::new(24, 7),
            GridPosition::new(35, 7),
            GridPosition::new(24, 9),
            GridPosition::new(27, 10),
            GridPosition::new(30, 10),
            GridPosition::new(33, 10),
            GridPosition::new(33, 20),
            GridPosition::new(35, 20),
            GridPosition::new(36, 20),
            GridPosition::new(38, 20),
            GridPosition::new(30, 21),
            GridPosition::new(30, 23),
            GridPosition::new(39, 24),
            GridPosition::new(30, 26),
            GridPosition::new(33, 27),
            GridPosition::new(34, 27),
            GridPosition::new(35, 27),
            GridPosition::new(38, 27),
        ];
        positions.sort_unstable_by_key(|position| (position.0.y, position.0.x));
        positions
    }

    fn guided_wild_barley_patch_positions() -> Vec<GridPosition> {
        let mut positions = vec![
            GridPosition::new(49, 46),
            GridPosition::new(57, 52),
            GridPosition::new(64, 50),
            GridPosition::new(20, 27),
            GridPosition::new(95, 28),
            GridPosition::new(18, 72),
            GridPosition::new(81, 76),
        ];
        positions.sort_unstable_by_key(|position| (position.0.y, position.0.x));
        positions
    }

    fn sandbox_wild_barley_patch_positions() -> Vec<GridPosition> {
        let mut positions = vec![GridPosition::new(14, 22), GridPosition::new(9, 19)];
        positions.sort_unstable_by_key(|position| (position.0.y, position.0.x));
        positions
    }

    fn count_wildlife(definition: &ScenarioDefinition, species: WildlifeSpeciesId) -> usize {
        definition
            .wildlife_spawns
            .iter()
            .filter(|spawn| spawn.species == species)
            .count()
    }

    fn unique_water_access_regions(definition: &ScenarioDefinition) -> usize {
        let mut regions = Vec::new();
        for wildlife in definition.wildlife_spawns.iter() {
            if !regions.contains(&wildlife.water_access) {
                regions.push(wildlife.water_access);
            }
        }
        regions.len()
    }

    #[test]
    fn guided_opening_definition_preserves_seeded_content() {
        let definition = scenario_definition_by_id(scenario_ids::GUIDED_OPENING);
        let manifest_resource_nodes = manifest_resource_nodes(scenario_ids::GUIDED_OPENING);
        let player =
            settlement_by_control(definition, ScenarioSettlementControlKind::PlayerControlled);
        let outpost =
            settlement_by_control(definition, ScenarioSettlementControlKind::AiControlled);
        let timber_tree = test_support::test_node_kind("timber_tree");
        let wild_barley_patch = test_support::test_node_kind("wild_barley_patch");

        assert_settlement_seed_positions(definition);
        assert_wildlife_water_access_overlaps_authored_water(definition);

        assert_eq!(
            player
                .households
                .iter()
                .map(|household| household.citizens.len())
                .sum::<usize>(),
            4
        );
        assert_eq!(player.households.len(), 1);
        assert_eq!(player.buildings.len(), 1);
        assert_eq!(player.sites.len(), 1);
        assert_eq!(definition.starting_season, Season::Autumn);
        assert_eq!(
            outpost
                .households
                .iter()
                .map(|household| household.citizens.len())
                .sum::<usize>(),
            2
        );
        assert_eq!(outpost.households.len(), 1);
        assert_eq!(
            count_manifest_resource_nodes(
                &manifest_resource_nodes,
                test_support::test_node_kind("stick_scrub"),
            ),
            6
        );
        assert_eq!(
            count_manifest_resource_nodes(
                &manifest_resource_nodes,
                test_support::test_node_kind("fallen_timber"),
            ),
            1
        );
        assert_eq!(
            count_manifest_resource_nodes(&manifest_resource_nodes, timber_tree),
            57
        );
        assert_eq!(
            count_manifest_resource_nodes(
                &manifest_resource_nodes,
                test_support::test_node_kind("apple_tree"),
            ),
            1
        );
        assert_eq!(
            count_manifest_resource_nodes(
                &manifest_resource_nodes,
                test_support::test_node_kind("berry_bush"),
            ),
            7
        );
        assert_eq!(
            count_manifest_resource_nodes(
                &manifest_resource_nodes,
                test_support::test_node_kind("fishing_spot"),
            ),
            6
        );
        assert_eq!(
            count_manifest_resource_nodes(
                &manifest_resource_nodes,
                test_support::test_node_kind("stone_outcrop_harvest"),
            ),
            4
        );
        assert_eq!(
            count_manifest_resource_nodes(&manifest_resource_nodes, wild_barley_patch),
            7
        );
        assert_eq!(
            manifest_resource_positions(&manifest_resource_nodes, timber_tree),
            guided_timber_tree_positions()
        );
        assert_eq!(
            manifest_resource_positions(&manifest_resource_nodes, wild_barley_patch),
            guided_wild_barley_patch_positions()
        );
        assert_eq!(
            manifest_resource_total_amount(
                &manifest_resource_nodes,
                timber_tree,
                test_id("wood_logs"),
            ),
            222
        );
        assert_eq!(
            manifest_resource_total_amount(
                &manifest_resource_nodes,
                wild_barley_patch,
                test_id("barley_sheaf"),
            ),
            54
        );
        assert_eq!(
            count_wildlife(definition, WildlifeSpeciesId::from_authored_key("deer")),
            6
        );
        assert_eq!(
            count_wildlife(definition, WildlifeSpeciesId::from_authored_key("wild_pig")),
            6
        );
        assert_eq!(unique_water_access_regions(definition), 6);
        assert_eq!(
            starter_stash(player).contents.as_ref(),
            &[
                ("dried_meat", 4),
                ("dried_fish", 8),
                ("sticks", 12),
                ("wood_logs", 8),
            ]
        );
        assert_eq!(player.resource_targets.as_ref(), &[("sticks", 12)]);
        assert!(
            !starter_stash(player)
                .contents
                .iter()
                .any(|(resource, _)| matches!(
                    *resource,
                    "barley_sheaf" | "barley_grain" | "barley_porridge" | "primitive_spud"
                )),
            "guided opening starter stash should rely on preserved emergency food and nearby barley patches rather than seeded farming stock"
        );
        assert!(player.progression_stages.is_empty());
        assert!(outpost.progression_stages.is_empty());
    }

    #[test]
    fn sandbox_definition_preserves_playtest_content_and_expansion_pressure() {
        let definition = scenario_definition_by_id(scenario_ids::SANDBOX);
        let manifest_resource_nodes = manifest_resource_nodes(scenario_ids::SANDBOX);
        let player =
            settlement_by_control(definition, ScenarioSettlementControlKind::PlayerControlled);
        let outpost =
            settlement_by_control(definition, ScenarioSettlementControlKind::AiControlled);
        let timber_tree = test_support::test_node_kind("timber_tree");
        let wild_barley_patch = test_support::test_node_kind("wild_barley_patch");

        assert_settlement_seed_positions(definition);
        assert_wildlife_water_access_overlaps_authored_water(definition);

        assert_eq!(
            player
                .households
                .iter()
                .map(|household| household.citizens.len())
                .sum::<usize>(),
            8
        );
        assert_eq!(player.households.len(), 2);
        assert_eq!(player.buildings.len(), 6);
        assert_eq!(player.sites.len(), 8);
        assert_eq!(definition.starting_season, Season::Autumn);
        assert_eq!(
            outpost
                .households
                .iter()
                .map(|household| household.citizens.len())
                .sum::<usize>(),
            3
        );
        assert_eq!(outpost.households.len(), 1);
        assert_eq!(
            count_manifest_resource_nodes(
                &manifest_resource_nodes,
                test_support::test_node_kind("stick_scrub"),
            ),
            3
        );
        assert_eq!(
            count_manifest_resource_nodes(
                &manifest_resource_nodes,
                test_support::test_node_kind("fallen_timber"),
            ),
            3
        );
        assert_eq!(
            count_manifest_resource_nodes(&manifest_resource_nodes, timber_tree),
            24
        );
        assert_eq!(
            count_manifest_resource_nodes(
                &manifest_resource_nodes,
                test_support::test_node_kind("apple_tree"),
            ),
            1
        );
        assert_eq!(
            count_manifest_resource_nodes(
                &manifest_resource_nodes,
                test_support::test_node_kind("berry_bush"),
            ),
            2
        );
        assert_eq!(
            count_manifest_resource_nodes(
                &manifest_resource_nodes,
                test_support::test_node_kind("fishing_spot"),
            ),
            3
        );
        assert_eq!(
            count_manifest_resource_nodes(
                &manifest_resource_nodes,
                test_support::test_node_kind("stone_outcrop_harvest"),
            ),
            2
        );
        assert_eq!(
            count_manifest_resource_nodes(&manifest_resource_nodes, wild_barley_patch),
            2
        );
        assert_eq!(
            manifest_resource_positions(&manifest_resource_nodes, timber_tree),
            sandbox_timber_tree_positions()
        );
        assert_eq!(
            manifest_resource_positions(&manifest_resource_nodes, wild_barley_patch),
            sandbox_wild_barley_patch_positions()
        );
        assert_eq!(
            manifest_resource_total_amount(
                &manifest_resource_nodes,
                timber_tree,
                test_id("wood_logs"),
            ),
            60
        );
        assert_eq!(
            manifest_resource_total_amount(
                &manifest_resource_nodes,
                wild_barley_patch,
                test_id("barley_sheaf"),
            ),
            16
        );
        assert_eq!(
            count_wildlife(definition, WildlifeSpeciesId::from_authored_key("deer")),
            4
        );
        assert_eq!(
            count_wildlife(definition, WildlifeSpeciesId::from_authored_key("wild_pig")),
            2
        );
        assert_eq!(unique_water_access_regions(definition), 2);
        assert_eq!(
            starter_stash(player).contents.as_ref(),
            &[
                ("cooked_fish", 10),
                ("dried_fish", 18),
                ("sticks", 18),
                ("wooden_spear", 2),
            ]
        );
        assert_eq!(
            player.unlocks.as_ref(),
            &[
                BASIC_SHELTER,
                DURABLE_SHELTER,
                STORAGE,
                FOOD_PREPARATION,
                FOOD_PRESERVATION,
                GRAIN_PREPARATION,
                PRIMITIVE_CRAFTING,
                STONE_TOOLMAKING,
                CULTIVATION,
                HUNTING,
            ]
        );
        assert!(
            !starter_stash(player)
                .contents
                .iter()
                .any(|(resource, _)| matches!(
                    *resource,
                    "barley_sheaf" | "barley_grain" | "barley_porridge" | "primitive_spud"
                )),
            "sandbox starter stash should keep emergency food in cooked or preserved stock while wild barley supplies the grain chain instead of free farming stock"
        );

        assert_eq!(player.progression_stages.len(), 1);
        assert!(outpost.progression_stages.is_empty());

        let stage = &player.progression_stages[0];
        assert_eq!(stage.id, "second_wave");
        assert_eq!(stage.policy, ScenarioProgressionPolicy::Once);
        assert_eq!(stage.conditions.len(), 1);
        assert_eq!(stage.conditions[0].id(), NO_CONSTRUCTION_SITES_CONDITION_ID);
        assert_eq!(
            stage.conditions[0]
                .decode_payload::<NoConstructionSitesConditionPayload>()
                .unwrap(),
            NoConstructionSitesConditionPayload {
                scope: ScenarioProgressionConditionScope::Settlement,
            }
        );
        assert_eq!(stage.actions.len(), 2);
        assert_eq!(stage.actions[0].id(), QUEUE_SITES_ACTION_ID);
        assert_eq!(
            stage.actions[0]
                .decode_payload::<TestQueueSitesPayload>()
                .unwrap()
                .sites
                .len(),
            4
        );
        assert_eq!(
            stage.actions[1].id(),
            RAISE_RESOURCE_TARGET_MINIMUMS_ACTION_ID
        );
        assert_eq!(
            stage.actions[1]
                .decode_payload::<TestRaiseResourceTargetMinimumsPayload>()
                .unwrap()
                .targets
                .len(),
            5
        );
    }

    #[test]
    fn child_citizen_specs_preserve_life_stage_and_parent_links() {
        let child = CitizenSpec::child(
            "Mina",
            GridPosition::new(4, 5),
            CitizenSex::Female,
            Arc::from(["Aster", "Bram"]),
        );

        assert_eq!(child.name, "Mina");
        assert_eq!(child.position, GridPosition::new(4, 5));
        assert_eq!(child.life_stage, CitizenLifeStage::Child);
        assert_eq!(child.sex, CitizenSex::Female);
        assert_eq!(child.parents.as_ref(), &["Aster", "Bram"]);
    }
}
