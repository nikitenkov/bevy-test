use super::registry::{SelectedScenarioId, scenario_loaded_manifest_by_id};
use super::spec::{
    ScenarioSettlementControlKind, SettlementBootstrapRole, SettlementPopulationBand,
    SettlementStockPosture,
};
use crate::gameplay::ai::Needs;
use crate::gameplay::construction::prelude::BuildingContentId;
use crate::gameplay::economy::{
    HarvestAccessRequirement, NodeCatalog, ResourceCatalog, StorageAccess,
};
use crate::gameplay::settlement::{SettlementId, WorkCategory};
use crate::gameplay::world::{GridPosition, GridRect, MapDimensions, WildlifeSpeciesId};
use crate::prelude::*;

pub type AuthoredScenarioSettlementControlKind = ScenarioSettlementControlKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthoredScenarioSettlement {
    pub id: SettlementId,
    pub position: GridPosition,
    pub citizen_count: usize,
    pub household_count: usize,
    pub control: AuthoredScenarioSettlementControlKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthoredResourceAmount {
    pub resource: String,
    pub amount: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthoredScenarioStorageAnchor {
    pub position: GridPosition,
    pub access: StorageAccess,
    pub contents: Vec<AuthoredResourceAmount>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthoredScenarioResourceFacet {
    pub resource: crate::gameplay::economy::ResourceId,
    pub amount: u32,
    pub access: HarvestAccessRequirement,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthoredScenarioResourceNode {
    pub kind: crate::gameplay::economy::ResourceNodeKind,
    pub position: GridPosition,
    pub facets: Vec<AuthoredScenarioResourceFacet>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthoredScenarioWildlife {
    pub species: WildlifeSpeciesId,
    pub position: GridPosition,
    pub habitat: GridRect,
    pub water_access: GridRect,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthoredTerrainFeatureResourceStandRecovery {
    pub stand_family_id: String,
    pub target_density_per_100_cells: u16,
    pub regeneration_bias: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthoredTerrainFeatureResourceStand {
    pub node_id: String,
    pub layout: String,
    pub initial_amount_per_node: u32,
    pub recovery: Option<AuthoredTerrainFeatureResourceStandRecovery>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthoredTerrainFeature {
    pub name: String,
    pub kind: String,
    pub footprint: GridRect,
    pub resource_stand: Option<AuthoredTerrainFeatureResourceStand>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthoredScenarioManifest {
    pub settlements: Vec<AuthoredScenarioSettlement>,
    pub storage_anchors: Vec<AuthoredScenarioStorageAnchor>,
    pub resource_nodes: Vec<AuthoredScenarioResourceNode>,
    pub wildlife: Vec<AuthoredScenarioWildlife>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioEcologyMetadata {
    pub biome: String,
    pub climate: String,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthoredWorldRegion {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub area: GridRect,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthoredWorldRegionConnection {
    pub from_region_id: String,
    pub to_region_id: String,
    pub kind: String,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthoredWorldPointOfInterest {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub position: GridPosition,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthoredSettlementCandidate {
    pub id: String,
    pub name: String,
    pub settlement_id: Option<SettlementId>,
    pub region_id: String,
    pub position: GridPosition,
    pub area: GridRect,
    pub control: AuthoredScenarioSettlementControlKind,
    pub bootstrap_policy: Option<AuthoredSettlementBootstrapPolicy>,
    pub selected_start: bool,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthoredSettlementBootstrapPolicy {
    pub policy_id: String,
    pub policy_label: String,
    pub role: SettlementBootstrapRole,
    pub population_band: SettlementPopulationBand,
    pub starter_template_id: Option<String>,
    pub household_count: u16,
    pub citizen_count: u16,
    pub starter_structure_kinds: Vec<String>,
    pub starter_site_targets: Vec<String>,
    pub stock_posture: SettlementStockPosture,
    pub bootstrap_tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthoredStructureCount {
    pub building: BuildingContentId,
    pub count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthoredLaborPriority {
    pub category: WorkCategory,
    pub priority: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthoredWorkstationBufferSeed {
    pub building_position: GridPosition,
    pub inputs: Vec<AuthoredResourceAmount>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AuthoredScenarioPlayerContract {
    pub settlement_id: SettlementId,
    pub settlement_position: GridPosition,
    pub stash_position: GridPosition,
    pub resource_targets: Vec<AuthoredResourceAmount>,
    pub unlocks: Vec<Unlock>,
    pub needs: Option<Needs>,
    pub labor_priorities: Vec<AuthoredLaborPriority>,
    pub workstation_buffers: Vec<AuthoredWorkstationBufferSeed>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthoredScenarioWorldContract {
    pub dimensions: MapDimensions,
    pub starter_clearing_area: GridRect,
    pub ecology_metadata: Option<ScenarioEcologyMetadata>,
    pub regions: Vec<AuthoredWorldRegion>,
    pub region_connections: Vec<AuthoredWorldRegionConnection>,
    pub points_of_interest: Vec<AuthoredWorldPointOfInterest>,
    pub settlement_candidates: Vec<AuthoredSettlementCandidate>,
    pub world_tags: Vec<String>,
    pub terrain_features: Vec<AuthoredTerrainFeature>,
    pub building_counts: Vec<AuthoredStructureCount>,
    pub site_counts: Vec<AuthoredStructureCount>,
    pub spawn_region_count: usize,
    pub resource_node_count: usize,
    pub wildlife_count: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AuthoredScenarioContract {
    pub manifest: AuthoredScenarioManifest,
    pub player: AuthoredScenarioPlayerContract,
    pub world: AuthoredScenarioWorldContract,
}

pub fn authored_scenario_manifest_from_parts(
    mut settlements: Vec<AuthoredScenarioSettlement>,
    mut storage_anchors: Vec<AuthoredScenarioStorageAnchor>,
    mut resource_nodes: Vec<AuthoredScenarioResourceNode>,
    mut wildlife: Vec<AuthoredScenarioWildlife>,
    resource_catalog: &ResourceCatalog,
    node_catalog: &NodeCatalog,
) -> AuthoredScenarioManifest {
    sort_authored_settlements(&mut settlements);
    sort_authored_storage_anchors(&mut storage_anchors, resource_catalog);
    sort_authored_resource_nodes(&mut resource_nodes, resource_catalog, node_catalog);
    sort_authored_wildlife(&mut wildlife);

    AuthoredScenarioManifest {
        settlements,
        storage_anchors,
        resource_nodes,
        wildlife,
    }
}

pub fn authored_resource_amounts(
    entries: impl IntoIterator<Item = (crate::gameplay::economy::ResourceId, u32)>,
    resource_catalog: &ResourceCatalog,
) -> Vec<AuthoredResourceAmount> {
    let mut amounts = entries
        .into_iter()
        .map(|(resource, amount)| AuthoredResourceAmount {
            resource: resource_catalog.key(resource).to_string(),
            amount,
        })
        .collect::<Vec<_>>();
    sort_authored_resource_amounts(&mut amounts, resource_catalog);
    amounts
}

pub fn authored_resource_node_facets(
    entries: impl IntoIterator<
        Item = (
            crate::gameplay::economy::ResourceId,
            u32,
            HarvestAccessRequirement,
        ),
    >,
    resource_catalog: &ResourceCatalog,
) -> Vec<AuthoredScenarioResourceFacet> {
    let mut facets = entries
        .into_iter()
        .map(|(resource, amount, access)| AuthoredScenarioResourceFacet {
            resource,
            amount,
            access,
        })
        .collect::<Vec<_>>();
    sort_authored_resource_facets(&mut facets, resource_catalog);
    facets
}

pub fn authored_structure_counts(
    entries: impl IntoIterator<Item = BuildingContentId>,
) -> Vec<AuthoredStructureCount> {
    let mut counts = Vec::new();

    for building in entries {
        if let Some(existing) = counts
            .iter_mut()
            .find(|existing: &&mut AuthoredStructureCount| existing.building == building)
        {
            existing.count += 1;
        } else {
            counts.push(AuthoredStructureCount {
                building: building.clone(),
                count: 1,
            });
        }
    }

    counts.sort_unstable_by_key(|entry| entry.building.clone());
    counts
}

pub fn sort_authored_world_regions(regions: &mut [AuthoredWorldRegion]) {
    for region in regions.iter_mut() {
        sort_authored_tags(&mut region.tags);
    }
    regions.sort_unstable_by(|left, right| {
        left.id
            .cmp(&right.id)
            .then_with(|| left.kind.cmp(&right.kind))
            .then_with(|| left.area.min.y.cmp(&right.area.min.y))
            .then_with(|| left.area.min.x.cmp(&right.area.min.x))
    });
}

pub fn sort_authored_region_connections(connections: &mut [AuthoredWorldRegionConnection]) {
    for connection in connections.iter_mut() {
        sort_authored_tags(&mut connection.tags);
        if connection.from_region_id > connection.to_region_id {
            std::mem::swap(&mut connection.from_region_id, &mut connection.to_region_id);
        }
    }
    connections.sort_unstable_by(|left, right| {
        left.from_region_id
            .cmp(&right.from_region_id)
            .then_with(|| left.to_region_id.cmp(&right.to_region_id))
            .then_with(|| left.kind.cmp(&right.kind))
    });
}

pub fn sort_authored_world_points(points: &mut [AuthoredWorldPointOfInterest]) {
    for point in points.iter_mut() {
        sort_authored_tags(&mut point.tags);
    }
    points.sort_unstable_by(|left, right| {
        left.id
            .cmp(&right.id)
            .then_with(|| left.kind.cmp(&right.kind))
            .then_with(|| left.position.0.y.cmp(&right.position.0.y))
            .then_with(|| left.position.0.x.cmp(&right.position.0.x))
    });
}

pub fn sort_authored_settlement_candidates(candidates: &mut [AuthoredSettlementCandidate]) {
    for candidate in candidates.iter_mut() {
        sort_authored_tags(&mut candidate.tags);
    }
    candidates.sort_unstable_by(|left, right| {
        left.id
            .cmp(&right.id)
            .then_with(|| left.region_id.cmp(&right.region_id))
            .then_with(|| left.position.0.y.cmp(&right.position.0.y))
            .then_with(|| left.position.0.x.cmp(&right.position.0.x))
    });
}

pub fn sort_authored_storage_anchors(
    storage_anchors: &mut [AuthoredScenarioStorageAnchor],
    resource_catalog: &ResourceCatalog,
) {
    for anchor in storage_anchors.iter_mut() {
        sort_authored_resource_amounts(&mut anchor.contents, resource_catalog);
    }
    storage_anchors.sort_unstable_by_key(|anchor| (anchor.position.0.y, anchor.position.0.x));
}

pub fn sort_authored_resource_nodes(
    resource_nodes: &mut [AuthoredScenarioResourceNode],
    resource_catalog: &ResourceCatalog,
    node_catalog: &NodeCatalog,
) {
    for node in resource_nodes.iter_mut() {
        sort_authored_resource_facets(&mut node.facets, resource_catalog);
    }
    resource_nodes.sort_unstable_by(|left, right| {
        left.kind
            .label(node_catalog)
            .cmp(right.kind.label(node_catalog))
            .then_with(|| left.position.0.y.cmp(&right.position.0.y))
            .then_with(|| left.position.0.x.cmp(&right.position.0.x))
    });
}

pub fn authored_scenario_contract<S>(scenario: S) -> AuthoredScenarioContract
where
    S: Into<SelectedScenarioId>,
{
    let scenario = scenario.into();
    scenario_loaded_manifest_by_id(scenario.as_str()).authored_contract()
}

fn sort_authored_settlements(settlements: &mut [AuthoredScenarioSettlement]) {
    settlements.sort_unstable_by_key(|settlement| settlement.id.raw());
}

fn sort_authored_wildlife(wildlife: &mut [AuthoredScenarioWildlife]) {
    wildlife.sort_unstable_by_key(|snapshot| {
        (
            snapshot.position.0.y,
            snapshot.position.0.x,
            snapshot.species.raw(),
        )
    });
}

pub fn sort_authored_tags(tags: &mut Vec<String>) {
    tags.sort_unstable();
    tags.dedup();
}

fn sort_authored_resource_amounts(
    amounts: &mut [AuthoredResourceAmount],
    resource_catalog: &ResourceCatalog,
) {
    amounts.sort_unstable_by_key(|entry| {
        resource_catalog_order_by_key(resource_catalog, &entry.resource)
    });
}

fn sort_authored_resource_facets(
    facets: &mut [AuthoredScenarioResourceFacet],
    resource_catalog: &ResourceCatalog,
) {
    facets.sort_unstable_by_key(|facet| resource_catalog_order(resource_catalog, facet.resource));
}

fn resource_catalog_order(
    resource_catalog: &ResourceCatalog,
    resource: crate::gameplay::economy::ResourceId,
) -> usize {
    resource_catalog
        .iter()
        .position(|candidate| candidate == resource)
        .expect("scenario manifest helpers should only sort catalog-authored resources")
}

fn resource_catalog_order_by_key(resource_catalog: &ResourceCatalog, key: &str) -> usize {
    let resource = resource_catalog
        .resolve(key)
        .expect("scenario manifest helpers should only reference authored resources");
    resource_catalog_order(resource_catalog, resource)
}
