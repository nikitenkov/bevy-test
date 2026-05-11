use crate::gameplay::construction::prelude::{
    BuildingContentId, ConstructionState, ConstructionTarget,
};
use crate::gameplay::economy::{
    HarvestAccessRequirement, HarvestAccessRequirementId, NodeCatalog, ResourceCatalog,
    ResourceNodeKind, ResourceNodeRenewal, ResourceNodeStock, SeasonalNodeState,
};
use crate::gameplay::jobs::{JobKind, JobLifecycle};
use crate::gameplay::settlement::{Building, ConstructionSite};
use crate::gameplay::world::{
    FaunaHabitat, FaunaWaterAccess, GridPosition, GridRect, HarvestFacets, MapDimensions,
    NavigationGrid, ResourceNode, SpawnRegion, StarterClearing, TerrainFixture, Wildlife, WorldMap,
};
use crate::prelude::*;

#[derive(Debug, Clone)]
pub struct AuthoredScenarioContext {
    pub bounds: GridRect,
    pub cell_size: u16,
    pub navigation: NavigationGrid,
}

#[derive(Debug, Clone)]
pub struct NamedGridPosition {
    pub label: String,
    pub position: GridPosition,
}

#[derive(Debug, Clone)]
pub struct NamedGridRect {
    pub label: String,
    pub rect: GridRect,
}

#[derive(Debug, Clone)]
pub struct StructurePlacement {
    pub label: String,
    pub building_key: BuildingContentId,
    pub position: GridPosition,
}

#[derive(Debug, Clone)]
pub struct ResourceNodeFacetSnapshot {
    pub stock: ResourceNodeStock,
    pub access: HarvestAccessRequirement,
    pub renewal: Option<ResourceNodeRenewal>,
    pub seasonal_state: Option<SeasonalNodeState>,
}

#[derive(Debug, Clone)]
pub struct ResourceNodeSnapshot {
    pub label: String,
    pub kind: ResourceNodeKind,
    pub position: GridPosition,
    pub facets: Vec<ResourceNodeFacetSnapshot>,
}

#[derive(Debug, Clone)]
pub struct WildlifeWaterAccessSnapshot {
    pub label: String,
    pub position: GridPosition,
    pub habitat: FaunaHabitat,
    pub water_access: FaunaWaterAccess,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstructionSiteSnapshot {
    pub target: ConstructionTarget,
    pub state: ConstructionState,
    pub position: GridPosition,
}

pub fn authored_scenario_context(world: &mut World) -> AuthoredScenarioContext {
    let (dimensions, navigation) = {
        let (dimensions, navigation) = world
            .query_filtered::<(&MapDimensions, &NavigationGrid), With<WorldMap>>()
            .single(world)
            .unwrap();
        (*dimensions, navigation.clone())
    };

    AuthoredScenarioContext {
        bounds: GridRect::new(0, 0, dimensions.cells.x, dimensions.cells.y),
        cell_size: dimensions.cell_size,
        navigation,
    }
}

pub fn positioned_entities(world: &mut World) -> Vec<NamedGridPosition> {
    world
        .query::<(Entity, Option<&Name>, &GridPosition)>()
        .iter(world)
        .map(|(entity, name, position)| NamedGridPosition {
            label: entity_label(entity, name),
            position: *position,
        })
        .collect()
}

pub fn authored_regions(world: &mut World) -> Vec<NamedGridRect> {
    world
        .query_filtered::<(Entity, Option<&Name>, &GridRect), Or<(
            With<TerrainFixture>,
            With<SpawnRegion>,
            With<StarterClearing>,
        )>>()
        .iter(world)
        .map(|(entity, name, rect)| NamedGridRect {
            label: entity_label(entity, name),
            rect: *rect,
        })
        .collect()
}

pub fn building_placements(world: &mut World) -> Vec<StructurePlacement> {
    world
        .query_filtered::<(Entity, Option<&Name>, &Building, &GridPosition), With<Building>>()
        .iter(world)
        .map(|(entity, name, building, position)| StructurePlacement {
            label: entity_label(entity, name),
            building_key: building.content_id().clone(),
            position: *position,
        })
        .collect()
}

pub fn construction_site_placements(world: &mut World) -> Vec<StructurePlacement> {
    world.query_filtered::<
        (Entity, Option<&Name>, &ConstructionTarget, &GridPosition),
        With<ConstructionSite>,
    >()
    .iter(world)
    .map(|(entity, name, target, position)| StructurePlacement {
        label: entity_label(entity, name),
        building_key: target.0.clone(),
        position: *position,
    })
    .collect()
}

pub fn resource_nodes(world: &mut World) -> Vec<ResourceNodeSnapshot> {
    let nodes = world
        .query_filtered::<(
            Entity,
            Option<&Name>,
            &ResourceNodeKind,
            &GridPosition,
            Option<&HarvestFacets>,
        ), With<ResourceNode>>()
        .iter(world)
        .map(|(entity, name, kind, position, facets)| {
            (
                entity,
                name.cloned(),
                *kind,
                *position,
                facets.map_or_else(Vec::new, |facets| facets.iter().collect::<Vec<_>>()),
            )
        })
        .collect::<Vec<_>>();
    let resource_catalog = world.resource::<ResourceCatalog>();
    let node_catalog = world.resource::<NodeCatalog>();

    nodes
        .into_iter()
        .map(
            |(entity, name, kind, position, facet_entities)| ResourceNodeSnapshot {
                label: name
                    .map_or_else(|| node_catalog.display_label(kind), |name| name.to_string()),
                kind,
                position,
                facets: resource_node_facets(world, entity, &facet_entities, resource_catalog),
            },
        )
        .collect()
}

pub fn wildlife_water_access(world: &mut World) -> Vec<WildlifeWaterAccessSnapshot> {
    world
        .query_filtered::<(
            Entity,
            Option<&Name>,
            &GridPosition,
            &FaunaHabitat,
            &FaunaWaterAccess,
        ), With<Wildlife>>()
        .iter(world)
        .map(
            |(entity, name, position, habitat, water_access)| WildlifeWaterAccessSnapshot {
                label: entity_label(entity, name),
                position: *position,
                habitat: *habitat,
                water_access: *water_access,
            },
        )
        .collect()
}

pub fn building_positions(world: &mut World, building_key: BuildingContentId) -> Vec<GridPosition> {
    world
        .query_filtered::<(&Building, &GridPosition), With<Building>>()
        .iter(world)
        .filter_map(|(building, position)| {
            (building.content_id() == &building_key).then_some(*position)
        })
        .collect()
}

pub fn construction_sites(world: &mut World) -> Vec<ConstructionSiteSnapshot> {
    world.query_filtered::<
        (&ConstructionTarget, &ConstructionState, &GridPosition),
        With<ConstructionSite>,
    >()
    .iter(world)
    .map(|(target, state, position)| ConstructionSiteSnapshot {
        target: target.clone(),
        state: *state,
        position: *position,
    })
    .collect()
}

pub fn open_job_count(world: &mut World, kind: JobKind) -> usize {
    world
        .query::<(&JobKind, &JobLifecycle)>()
        .iter(world)
        .filter(|(job_kind, lifecycle)| **job_kind == kind && **lifecycle == JobLifecycle::Open)
        .count()
}

fn resource_node_facets(
    world: &World,
    entity: Entity,
    facet_entities: &[Entity],
    resource_catalog: &ResourceCatalog,
) -> Vec<ResourceNodeFacetSnapshot> {
    let mut facets = facet_entities
        .iter()
        .map(|facet| {
            let entity_ref = world.entity(*facet);
            ResourceNodeFacetSnapshot {
                stock: entity_ref
                    .get::<ResourceNodeStock>()
                    .copied()
                    .unwrap_or_else(|| {
                        panic!("resource node {entity:?} facet {facet:?} should expose stock")
                    }),
                access: entity_ref
                    .get::<HarvestAccessRequirement>()
                    .copied()
                    .unwrap_or(HarvestAccessRequirementId::from_authored_key(
                        "adjacent_walkable",
                    )),
                renewal: entity_ref.get::<ResourceNodeRenewal>().copied(),
                seasonal_state: entity_ref.get::<SeasonalNodeState>().copied(),
            }
        })
        .collect::<Vec<_>>();
    facets.sort_unstable_by_key(|facet| resource_catalog.key(facet.stock.resource()));
    facets
}

fn entity_label(entity: Entity, name: Option<&Name>) -> String {
    name.map_or_else(|| format!("Entity {}", entity.index()), ToString::to_string)
}
