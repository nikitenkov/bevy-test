use super::regrowth::spawn_pending_whole_node_regrowth;
use crate::gameplay::world::{ForestLifecycleStage, PendingWholeNodeRespawn, spawn_forest_stump};
use crate::prelude::*;

pub fn despawn_depleted_occupying_resource_nodes(
    mut commands: Commands,
    current_time: Option<Res<GameTime>>,
    node_catalog: Res<NodeCatalog>,
    nodes: Query<
        (
            Entity,
            &crate::gameplay::economy::ResourceNodeKind,
            &GridPosition,
            Option<&HarvestFacets>,
            Option<&crate::gameplay::world::WholeNodeRespawnTemplate>,
            Option<&ChildOf>,
        ),
        With<ResourceNode>,
    >,
    facets: Query<
        (
            &crate::gameplay::economy::ResourceNodeStock,
            Option<&crate::gameplay::economy::ResourceNodeRenewal>,
        ),
        With<HarvestFacet>,
    >,
) {
    let current_time = current_time.map_or_else(GameTime::default, |time| *time);

    for (entity, kind, position, owned_facets, whole_node_respawn, parent) in &nodes {
        let definition = kind.definition(&node_catalog);
        if !definition.occupies_cell() {
            continue;
        }

        let Some(owned_facets) = owned_facets.filter(|owned_facets| !owned_facets.is_empty())
        else {
            continue;
        };

        let mut all_forest_lifecycle_facets_depleted = true;
        let mut has_forest_lifecycle_facet = false;
        let mut facet_entities = Vec::with_capacity(owned_facets.len());

        for facet in owned_facets.iter() {
            let Ok((stock, renewal)) = facets.get(facet) else {
                all_forest_lifecycle_facets_depleted = false;
                break;
            };
            facet_entities.push(facet);
            if definition
                .forest_lifecycle_facet_for_resource(stock.resource())
                .is_some()
            {
                has_forest_lifecycle_facet = true;
                all_forest_lifecycle_facets_depleted &= stock.is_depleted();
            } else if definition.forest_lifecycle_policy().is_none() {
                all_forest_lifecycle_facets_depleted &= stock.is_depleted() && renewal.is_none();
            }
        }

        if let Some(forest_policy) = definition.forest_lifecycle_policy() {
            if !has_forest_lifecycle_facet || !all_forest_lifecycle_facets_depleted {
                continue;
            }
            if let Some(whole_node_respawn) = whole_node_respawn {
                let due_time = current_time.advance_by_duration(forest_policy.stump_duration());
                let position = *position;
                let kind = *kind;
                let respawn_template = whole_node_respawn.clone();
                let map_parent = parent.map(|c| c.parent());

                for facet in &facet_entities {
                    commands.entity(*facet).despawn();
                }
                commands.entity(entity).despawn();
                commands.queue(move |world: &mut World| {
                    let stump = spawn_forest_stump(world, position, kind, map_parent);
                    let _ = spawn_pending_whole_node_regrowth(
                        world,
                        PendingWholeNodeRespawn::new(
                            position,
                            kind,
                            due_time,
                            respawn_template,
                            Some(stump),
                            Some(ForestLifecycleStage::Sapling),
                        ),
                        current_time,
                        forest_policy.stump_duration(),
                    );
                });
            } else {
                debug_assert!(
                    false,
                    "forest lifecycle node {entity:?} ({kind:?}) was depleted but has no \
                     WholeNodeRespawnTemplate; catalog validation should prevent this"
                );
            }
            continue;
        }

        if !all_forest_lifecycle_facets_depleted {
            continue;
        }

        if let Some(whole_node_respawn) = whole_node_respawn {
            let due_time =
                current_time.advance_by_duration(whole_node_respawn.policy().respawn_delay());
            commands.spawn(PendingWholeNodeRespawn::new(
                *position,
                *kind,
                due_time,
                whole_node_respawn.clone(),
                None,
                None,
            ));
        }

        for facet in facet_entities {
            commands.entity(facet).despawn();
        }
        commands.entity(entity).despawn();
    }
}
