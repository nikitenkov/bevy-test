use crate::gameplay::construction::prelude::ConstructionState;
use crate::gameplay::economy::{NodeCatalog, ResourceCatalog, ResourceNodeKind, StorageAccess};
use crate::gameplay::jobs::{JobKind, JobLifecycle};
use crate::gameplay::settlement::{
    AiControlledSettlement, Building, Citizen, Household, PlayerControlledSettlement,
    SettlementBuildQueue, SettlementId, SettlementMembers, StarterStash,
};
use crate::gameplay::testing::capture::collect_single_marked_storage_snapshot;
use crate::gameplay::testing::inspectors::{
    TestingQueuedBuildSnapshot, collect_queued_build_snapshots, collect_storage_snapshots,
};
use crate::gameplay::testing::queries::settlement_entity_count;
use crate::gameplay::world::bootstrap::contracts::{
    AuthoredResourceAmount, AuthoredScenarioManifest, AuthoredScenarioResourceNode,
    AuthoredScenarioSettlement, AuthoredScenarioSettlementControlKind,
    AuthoredScenarioStorageAnchor, AuthoredScenarioWildlife, authored_resource_amounts,
    authored_resource_node_facets, authored_scenario_contract,
    authored_scenario_manifest_from_parts, sort_authored_resource_nodes,
    sort_authored_storage_anchors,
};
use crate::gameplay::world::{
    FaunaHabitat, FaunaWaterAccess, GameTime, GridPosition, HarvestSourceResolver, ResourceNode,
    Wildlife, WildlifeSpeciesId,
};
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScenarioSettlementControlKind {
    PlayerControlled,
    AiControlled,
    Uncontrolled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScenarioSettlementSnapshot {
    pub entity: Entity,
    pub id: SettlementId,
    pub position: GridPosition,
    pub member_count: usize,
    pub control: ScenarioSettlementControlKind,
}

pub type ScenarioSettlementManifestSnapshot = AuthoredScenarioSettlement;
pub type ScenarioManifestSnapshot = AuthoredScenarioManifest;
pub type ScenarioStorageAnchorSnapshot = AuthoredScenarioStorageAnchor;
pub type ScenarioResourceAmountSnapshot = AuthoredResourceAmount;
pub type ScenarioResourceNodeSnapshot = AuthoredScenarioResourceNode;
pub type ScenarioWildlifeSnapshot = AuthoredScenarioWildlife;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioStarterStashSnapshot {
    pub access: StorageAccess,
    pub position: GridPosition,
    pub contents: Vec<ScenarioResourceAmountSnapshot>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioQueuedBuildSnapshot {
    pub building: crate::gameplay::construction::prelude::BuildingContentId,
    pub position: GridPosition,
    pub state: ConstructionState,
}

pub fn bootstrapped_settlement_snapshots(world: &mut World) -> Vec<ScenarioSettlementSnapshot> {
    world
        .query::<(
            Entity,
            &SettlementId,
            &GridPosition,
            &SettlementMembers,
            Has<PlayerControlledSettlement>,
            Has<AiControlledSettlement>,
        )>()
        .iter(world)
        .map(
            |(entity, id, position, members, is_player, is_ai_controlled)| {
                let control = match (is_player, is_ai_controlled) {
                    (true, false) => ScenarioSettlementControlKind::PlayerControlled,
                    (false, true) => ScenarioSettlementControlKind::AiControlled,
                    (false, false) => ScenarioSettlementControlKind::Uncontrolled,
                    (true, true) => panic!(
                    "scenario settlement {entity:?} should not be both player- and AI-controlled"
                ),
                };

                ScenarioSettlementSnapshot {
                    entity,
                    id: *id,
                    position: *position,
                    member_count: members.len(),
                    control,
                }
            },
        )
        .collect()
}

/// Returns the storage posture and seeded supplies for the unique starter stash in a scenario.
pub fn starter_stash_snapshot(world: &mut World) -> ScenarioStarterStashSnapshot {
    let snapshot =
        collect_single_marked_storage_snapshot::<StarterStash>(world, StorageAccess::Public)
            .expect("scenario should expose exactly one public starter stash");

    let catalog = world.resource::<ResourceCatalog>();
    let contents = authored_resource_amounts(
        snapshot
            .contents
            .into_iter()
            .map(|entry| (entry.resource, entry.amount)),
        catalog,
    );

    ScenarioStarterStashSnapshot {
        access: snapshot.access,
        position: snapshot
            .position
            .expect("starter stash snapshots should expose a position"),
        contents,
    }
}

pub fn settlement_queued_build_snapshots(
    world: &World,
    settlement: Entity,
) -> Vec<ScenarioQueuedBuildSnapshot> {
    if world.get::<SettlementBuildQueue>(settlement).is_none() {
        return Vec::new();
    }
    collect_queued_build_snapshots(world, settlement)
        .into_iter()
        .map(
            |snapshot: TestingQueuedBuildSnapshot| ScenarioQueuedBuildSnapshot {
                building: snapshot.building,
                position: snapshot.position,
                state: snapshot.state,
            },
        )
        .collect()
}

pub fn scenario_storage_anchor_snapshots(world: &mut World) -> Vec<ScenarioStorageAnchorSnapshot> {
    let building_entities = world
        .query_filtered::<Entity, With<Building>>()
        .iter(world)
        .collect::<Vec<_>>();
    let raw_snapshots = collect_storage_snapshots(world, |entity, access| {
        *access == StorageAccess::Public && !building_entities.contains(&entity)
    });
    let catalog = world.resource::<ResourceCatalog>();
    let mut snapshots = raw_snapshots
        .into_iter()
        .map(|snapshot| ScenarioStorageAnchorSnapshot {
            position: snapshot
                .position
                .expect("public storage anchors should expose a position"),
            access: snapshot.access,
            contents: authored_resource_amounts(
                snapshot
                    .contents
                    .into_iter()
                    .map(|entry| (entry.resource, entry.amount)),
                catalog,
            ),
        })
        .collect::<Vec<_>>();
    sort_authored_storage_anchors(&mut snapshots, catalog);
    snapshots
}

pub fn scenario_resource_node_snapshots(world: &mut World) -> Vec<ScenarioResourceNodeSnapshot> {
    let nodes = world
        .query_filtered::<(Entity, &ResourceNodeKind, &GridPosition), With<ResourceNode>>()
        .iter(world)
        .map(|(entity, kind, position)| (entity, *kind, *position))
        .collect::<Vec<_>>();
    let mut system_state = SystemState::<(
        HarvestSourceResolver,
        Res<ResourceCatalog>,
        Res<NodeCatalog>,
    )>::new(world);
    let (resolver, resource_catalog, node_catalog) = system_state.get(world);
    let mut snapshots = nodes
        .into_iter()
        .map(|(entity, kind, position)| {
            let source = resolver
                .harvest_source_facets_state(entity)
                .expect("resource node snapshots should resolve harvest facets");
            ScenarioResourceNodeSnapshot {
                kind,
                position,
                facets: authored_resource_node_facets(
                    source
                        .facets()
                        .iter()
                        .map(|facet| (facet.resource(), facet.remaining(), facet.access())),
                    &resource_catalog,
                ),
            }
        })
        .collect::<Vec<_>>();
    sort_authored_resource_nodes(&mut snapshots, &resource_catalog, &node_catalog);
    snapshots
}

pub fn scenario_wildlife_snapshots(world: &mut World) -> Vec<ScenarioWildlifeSnapshot> {
    let mut snapshots = world
        .query_filtered::<(
            &WildlifeSpeciesId,
            &GridPosition,
            &FaunaHabitat,
            &FaunaWaterAccess,
        ), With<Wildlife>>()
        .iter(world)
        .map(
            |(species, position, habitat, water_access)| ScenarioWildlifeSnapshot {
                species: *species,
                position: *position,
                habitat: habitat.0,
                water_access: water_access.0,
            },
        )
        .collect::<Vec<_>>();
    snapshots.sort_unstable_by_key(|snapshot| {
        (
            snapshot.position.0.y,
            snapshot.position.0.x,
            snapshot.species.raw(),
        )
    });
    snapshots
}

pub fn scenario_manifest_snapshot(world: &mut World) -> ScenarioManifestSnapshot {
    let mut settlements = Vec::new();
    for snapshot in bootstrapped_settlement_snapshots(world) {
        settlements.push(ScenarioSettlementManifestSnapshot {
            id: snapshot.id,
            position: snapshot.position,
            citizen_count: settlement_citizen_count(world, snapshot.entity),
            household_count: settlement_household_count(world, snapshot.entity),
            control: authored_control_kind(snapshot),
        });
    }
    let storage_anchors = scenario_storage_anchor_snapshots(world);
    let resource_nodes = scenario_resource_node_snapshots(world);
    let wildlife = scenario_wildlife_snapshots(world);
    let resource_catalog = world.resource::<ResourceCatalog>().clone();
    let node_catalog = world.resource::<NodeCatalog>().clone();

    authored_scenario_manifest_from_parts(
        settlements,
        storage_anchors,
        resource_nodes,
        wildlife,
        &resource_catalog,
        &node_catalog,
    )
}

pub fn authored_scenario_manifest(scenario_id: &str) -> ScenarioManifestSnapshot {
    authored_scenario_contract(scenario_id).manifest
}

pub fn materialize_authored_scenario_manifest_for_world_state(
    world: &World,
    mut manifest: ScenarioManifestSnapshot,
) -> ScenarioManifestSnapshot {
    let current_season = world
        .get_resource::<GameTime>()
        .copied()
        .unwrap_or_default()
        .season();
    let node_catalog = world.resource::<NodeCatalog>();

    for node in &mut manifest.resource_nodes {
        let definition = node.kind.definition(node_catalog);
        for facet in &mut node.facets {
            let Some(authored_facet) =
                definition.exact_facet_definition_for_resource(facet.resource)
            else {
                continue;
            };
            let Some(seasonal_profile) = authored_facet.seasonal_profile() else {
                continue;
            };

            let seasonal_max_ready = authored_facet
                .renewal_spec()
                .map(|authored| {
                    authored
                        .with_seasonal_modifier(seasonal_profile.modifier_for(current_season))
                        .max_ready()
                })
                .or_else(|| {
                    authored_facet.annual_restock_spec().map(|_| {
                        seasonal_profile.max_remaining_for_stock(current_season, facet.amount)
                    })
                })
                .unwrap_or(facet.amount);
            facet.amount = seasonal_profile.remaining_after_sync(
                current_season,
                facet.amount,
                seasonal_max_ready,
            );
        }
    }

    manifest
}

pub fn authored_scenario_manifest_for_world_state(
    world: &World,
    scenario_id: &str,
) -> ScenarioManifestSnapshot {
    materialize_authored_scenario_manifest_for_world_state(
        world,
        authored_scenario_manifest(scenario_id),
    )
}

pub fn settlement_citizen_count(world: &mut World, settlement_entity: Entity) -> usize {
    settlement_entity_count::<Citizen>(world, settlement_entity)
}

pub fn settlement_household_count(world: &mut World, settlement_entity: Entity) -> usize {
    settlement_entity_count::<Household>(world, settlement_entity)
}

pub fn count_open_jobs(world: &mut World, kind: JobKind) -> usize {
    world
        .query::<(&JobKind, &JobLifecycle)>()
        .iter(world)
        .filter(|(job_kind, lifecycle)| **job_kind == kind && **lifecycle == JobLifecycle::Open)
        .count()
}

fn authored_control_kind(
    snapshot: ScenarioSettlementSnapshot,
) -> AuthoredScenarioSettlementControlKind {
    match snapshot.control {
        ScenarioSettlementControlKind::PlayerControlled => {
            AuthoredScenarioSettlementControlKind::PlayerControlled
        }
        ScenarioSettlementControlKind::AiControlled => {
            AuthoredScenarioSettlementControlKind::AiControlled
        }
        ScenarioSettlementControlKind::Uncontrolled => {
            panic!(
                "bootstrapped scenario settlement {:?} should remain authored-controlled",
                snapshot.id
            )
        }
    }
}
