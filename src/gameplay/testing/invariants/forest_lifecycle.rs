use super::*;
use crate::gameplay::economy::{NodeCatalog, ResourceCatalog, ResourceNodeKind};
use crate::gameplay::world::{
    ForestLifecycleStage, GridPosition, HarvestFacets, PendingWholeNodeRespawn, ResourceNode,
    WholeNodeRespawnTemplate,
};

#[derive(Debug, Clone, Copy)]
struct LiveForestLifecycleNode {
    entity: Entity,
    kind: ResourceNodeKind,
    position: GridPosition,
    stage: Option<ForestLifecycleStage>,
    has_harvest_facets: bool,
    has_respawn_template: bool,
}

pub fn collect_forest_lifecycle_violations(world: &mut World, violations: &mut Vec<String>) {
    let resource_catalog = world
        .get_resource::<ResourceCatalog>()
        .cloned()
        .unwrap_or_else(|| {
            ResourceCatalog::load_from_assets()
                .expect("forest lifecycle invariants should load the resource catalog")
        });
    let node_catalog = world
        .get_resource::<NodeCatalog>()
        .cloned()
        .unwrap_or_else(|| {
            NodeCatalog::load_from_assets(&resource_catalog)
                .expect("forest lifecycle invariants should load the node catalog")
        });
    let live_nodes = snapshot_live_forest_lifecycle_nodes(world, &node_catalog);
    let live_by_entity = live_nodes
        .iter()
        .map(|node| (node.entity, *node))
        .collect::<HashMap<_, _>>();
    let live_by_slot = live_nodes
        .iter()
        .map(|node| ((node.kind, node.position), *node))
        .collect::<HashMap<_, _>>();

    collect_live_forest_lifecycle_violations(world, violations, &node_catalog, &live_nodes);
    collect_pending_forest_lifecycle_violations(
        world,
        violations,
        &node_catalog,
        &live_by_entity,
        &live_by_slot,
    );
}

fn snapshot_live_forest_lifecycle_nodes(
    world: &mut World,
    node_catalog: &NodeCatalog,
) -> Vec<LiveForestLifecycleNode> {
    world
        .query_filtered::<(
            Entity,
            &ResourceNodeKind,
            &GridPosition,
            Option<&ForestLifecycleStage>,
            Option<&HarvestFacets>,
            Option<&WholeNodeRespawnTemplate>,
        ), With<ResourceNode>>()
        .iter(world)
        .filter_map(
            |(entity, kind, position, stage, harvest_facets, whole_node_respawn)| {
                kind.definition(node_catalog)
                    .forest_lifecycle_policy()
                    .is_some()
                    .then_some(LiveForestLifecycleNode {
                        entity,
                        kind: *kind,
                        position: *position,
                        stage: stage.copied(),
                        has_harvest_facets: harvest_facets.is_some_and(|facets| !facets.is_empty()),
                        has_respawn_template: whole_node_respawn.is_some(),
                    })
            },
        )
        .collect()
}

fn collect_live_forest_lifecycle_violations(
    world: &World,
    violations: &mut Vec<String>,
    node_catalog: &NodeCatalog,
    live_nodes: &[LiveForestLifecycleNode],
) {
    let mut seen_slots = HashMap::<(ResourceNodeKind, GridPosition), Entity>::new();

    for node in live_nodes {
        if let Some(existing) = seen_slots.insert((node.kind, node.position), node.entity) {
            violations.push(format!(
                "forest lifecycle slot {} ({}, {}) has multiple live nodes: {} and {}",
                node.kind.key(node_catalog),
                node.position.0.x,
                node.position.0.y,
                describe_entity(world, existing),
                describe_entity(world, node.entity)
            ));
        }

        let Some(stage) = node.stage else {
            violations.push(format!(
                "forest lifecycle node {} is missing ForestLifecycleStage",
                describe_entity(world, node.entity)
            ));
            continue;
        };

        match stage {
            ForestLifecycleStage::Mature => {
                if !node.has_harvest_facets {
                    violations.push(format!(
                        "mature forest lifecycle node {} is missing HarvestFacets",
                        describe_entity(world, node.entity)
                    ));
                }
                if !node.has_respawn_template {
                    violations.push(format!(
                        "mature forest lifecycle node {} is missing WholeNodeRespawnTemplate",
                        describe_entity(world, node.entity)
                    ));
                }
            }
            ForestLifecycleStage::Stump | ForestLifecycleStage::Sapling => {
                if node.has_harvest_facets {
                    violations.push(format!(
                        "{stage:?} forest lifecycle node {} still exposes HarvestFacets",
                        describe_entity(world, node.entity)
                    ));
                }
                if node.has_respawn_template {
                    violations.push(format!(
                        "{stage:?} forest lifecycle node {} still carries WholeNodeRespawnTemplate",
                        describe_entity(world, node.entity)
                    ));
                }
            }
        }
    }
}

fn collect_pending_forest_lifecycle_violations(
    world: &mut World,
    violations: &mut Vec<String>,
    node_catalog: &NodeCatalog,
    live_by_entity: &HashMap<Entity, LiveForestLifecycleNode>,
    live_by_slot: &HashMap<(ResourceNodeKind, GridPosition), LiveForestLifecycleNode>,
) {
    let pending_entries = world
        .query::<(Entity, &PendingWholeNodeRespawn)>()
        .iter(world)
        .filter_map(|(entity, pending)| {
            pending
                .respawn_forest_stage()
                .map(|stage| (entity, pending.clone(), stage))
        })
        .collect::<Vec<_>>();
    let mut seen_slots = HashMap::<(ResourceNodeKind, GridPosition), Entity>::new();

    for (entity, pending, next_stage) in pending_entries {
        if pending
            .kind()
            .definition(node_catalog)
            .forest_lifecycle_policy()
            .is_none()
        {
            violations.push(format!(
                "forest lifecycle pending record {} references non-lifecycle node kind {}",
                describe_entity(world, entity),
                pending.kind().key(node_catalog)
            ));
        }

        if let Some(existing) = seen_slots.insert((pending.kind(), pending.position()), entity) {
            violations.push(format!(
                "forest lifecycle slot {} ({}, {}) has multiple pending transitions: {} and {}",
                pending.kind().key(node_catalog),
                pending.position().0.x,
                pending.position().0.y,
                describe_entity(world, existing),
                describe_entity(world, entity)
            ));
        }

        let Some(predecessor) = pending.predecessor_entity() else {
            violations.push(format!(
                "forest lifecycle pending record {} is missing its predecessor entity",
                describe_entity(world, entity)
            ));
            continue;
        };

        let Some(predecessor_node) = live_by_entity.get(&predecessor).copied() else {
            violations.push(format!(
                "forest lifecycle pending record {} references missing predecessor {:?}",
                describe_entity(world, entity),
                predecessor
            ));
            continue;
        };

        if predecessor_node.kind != pending.kind()
            || predecessor_node.position != pending.position()
        {
            violations.push(format!(
                "forest lifecycle pending record {} disagrees with predecessor {} about slot ownership",
                describe_entity(world, entity),
                describe_entity(world, predecessor)
            ));
        }

        let expected_predecessor_stage = match next_stage {
            ForestLifecycleStage::Sapling => ForestLifecycleStage::Stump,
            ForestLifecycleStage::Mature => ForestLifecycleStage::Sapling,
            ForestLifecycleStage::Stump => {
                violations.push(format!(
                    "forest lifecycle pending record {} cannot target Stump",
                    describe_entity(world, entity)
                ));
                continue;
            }
        };
        if predecessor_node.stage != Some(expected_predecessor_stage) {
            violations.push(format!(
                "forest lifecycle pending record {} expects a {:?} predecessor but found {:?} on {}",
                describe_entity(world, entity),
                expected_predecessor_stage,
                predecessor_node.stage,
                describe_entity(world, predecessor)
            ));
        }

        if let Some(live_node) = live_by_slot.get(&(pending.kind(), pending.position()))
            && live_node.stage == Some(ForestLifecycleStage::Mature)
        {
            violations.push(format!(
                "forest lifecycle pending record {} overlaps mature node {} in the same slot",
                describe_entity(world, entity),
                describe_entity(world, live_node.entity)
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::economy::test_support::test_node_kind;
    use crate::gameplay::economy::{ResourceNodeStock, test_harvest_access_requirement, test_id};
    use crate::gameplay::world::runtime::spawn_resource_node;
    use crate::gameplay::world::{GameTime, HarvestFacetSeed, ResourceNodeRootBundle, Season};

    fn seed_runtime_catalogs(world: &mut World) -> NodeCatalog {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let node_catalog = NodeCatalog::load_from_assets(&resource_catalog).unwrap();
        world.insert_resource(resource_catalog);
        world.insert_resource(node_catalog.clone());
        node_catalog
    }

    fn stick_seed() -> HarvestFacetSeed {
        HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("sticks"), 4),
            access: test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        }
    }

    #[test]
    fn forest_lifecycle_invariants_accept_valid_live_and_pending_tree_states() {
        let mut world = World::new();
        let node_catalog = seed_runtime_catalogs(&mut world);
        let apple_tree = test_node_kind("apple_tree");
        let apple_tree_definition = apple_tree.definition(&node_catalog);
        let stump = world
            .spawn((
                ResourceNodeRootBundle::new(GridPosition::new(3, 3), apple_tree),
                ForestLifecycleStage::Stump,
            ))
            .id();
        world.spawn(PendingWholeNodeRespawn::new(
            GridPosition::new(3, 3),
            apple_tree,
            GameTime::default(),
            WholeNodeRespawnTemplate::new(
                apple_tree_definition.whole_node_respawn_policy().unwrap(),
                vec![stick_seed()],
            ),
            Some(stump),
            Some(ForestLifecycleStage::Sapling),
        ));
        let _ = spawn_resource_node(
            &mut world,
            GridPosition::new(8, 8),
            apple_tree,
            &[stick_seed()],
            Season::Spring,
            None,
            apple_tree_definition.whole_node_respawn_policy(),
        );

        let mut violations = Vec::new();
        collect_forest_lifecycle_violations(&mut world, &mut violations);

        assert!(
            violations.is_empty(),
            "expected valid forest lifecycle state, got {violations:?}"
        );
    }

    #[test]
    fn forest_lifecycle_invariants_flag_impossible_live_and_pending_states() {
        let mut world = World::new();
        let node_catalog = seed_runtime_catalogs(&mut world);
        let apple_tree = test_node_kind("apple_tree");
        let apple_tree_definition = apple_tree.definition(&node_catalog);
        world.spawn((
            ResourceNodeRootBundle::new(GridPosition::new(5, 5), apple_tree),
            ForestLifecycleStage::Mature,
            WholeNodeRespawnTemplate::new(
                apple_tree_definition.whole_node_respawn_policy().unwrap(),
                [stick_seed()],
            ),
        ));
        let stump = world
            .spawn((
                ResourceNodeRootBundle::new(GridPosition::new(6, 6), apple_tree),
                ForestLifecycleStage::Stump,
            ))
            .id();
        world.spawn(PendingWholeNodeRespawn::new(
            GridPosition::new(6, 6),
            apple_tree,
            GameTime::default(),
            WholeNodeRespawnTemplate::new(
                apple_tree_definition.whole_node_respawn_policy().unwrap(),
                vec![stick_seed()],
            ),
            Some(stump),
            Some(ForestLifecycleStage::Mature),
        ));

        let mut violations = Vec::new();
        collect_forest_lifecycle_violations(&mut world, &mut violations);

        assert!(
            violations.iter().any(
                |violation| violation.contains("mature forest lifecycle node")
                    && violation.contains("missing HarvestFacets")
            ),
            "expected a mature-node harvest-facet violation, got {violations:?}"
        );
        assert!(
            violations
                .iter()
                .any(|violation| violation.contains("expects a Sapling predecessor")),
            "expected a pending predecessor-stage violation, got {violations:?}"
        );
    }
}
