use crate::prelude::*;

fn entity_index_label(entity: Entity, prefix: &str) -> String {
    format!("{prefix} {}", entity.index())
}

pub fn construction_site_label(
    construction_catalog: &ConstructionCatalog,
    target: Option<&ConstructionTarget>,
    entity: Entity,
) -> String {
    target.map_or_else(
        || entity_index_label(entity, "Construction Site"),
        |target| match construction_catalog.definition(&target.0) {
            Some(definition) => format!("{} Site", definition.label),
            None => format!("{} Site", target.0),
        },
    )
}

#[cfg(test)]
pub fn building_entity_label(
    construction_catalog: &ConstructionCatalog,
    content_id: Option<&BuildingContentId>,
    entity: Entity,
) -> String {
    content_id.map_or_else(
        || entity_index_label(entity, "Workstation"),
        |content_id| {
            construction_catalog.definition(content_id).map_or_else(
                || content_id.to_string(),
                |definition| definition.label.to_string(),
            )
        },
    )
}

#[cfg(test)]
pub fn storage_entity_label(
    construction_catalog: &ConstructionCatalog,
    entity: Entity,
    building_content_id: Option<&BuildingContentId>,
    node_kind: Option<&ResourceNodeKind>,
    has_starter_stash: bool,
    access: Option<&StorageAccess>,
    node_catalog: &NodeCatalog,
) -> String {
    if has_starter_stash {
        return "Starter Stash".to_string();
    }
    if let Some(content_id) = building_content_id {
        return construction_catalog.definition(content_id).map_or_else(
            || content_id.to_string(),
            |definition| definition.label.to_string(),
        );
    }
    if let Some(kind) = node_kind {
        return node_catalog.display_label(*kind);
    }
    if access.is_some_and(|access| *access == StorageAccess::Public) {
        return "Public Storage".to_string();
    }

    entity_index_label(entity, "Inventory Source")
}

#[cfg(test)]
pub fn entity_label(world: &World, entity: Entity) -> String {
    let construction_catalog = world.resource::<ConstructionCatalog>();
    let node_catalog = world.resource::<NodeCatalog>();
    if let Some(owner) = world
        .get::<crate::gameplay::world::HarvestFacetOf>(entity)
        .copied()
    {
        return entity_label(world, owner.owner());
    }
    if let Some(name) = world.get::<Name>(entity) {
        return name.to_string();
    }
    if let Some(target) = world.get::<ConstructionTarget>(entity) {
        return construction_site_label(construction_catalog, Some(target), entity);
    }
    if let Some(building) = world.get::<Building>(entity) {
        let content_id = building.content_id();
        return construction_catalog
            .definition(content_id)
            .map(|definition| definition.label.to_string())
            .unwrap_or_else(|| content_id.to_string());
    }
    if world.get::<BuildingPlaceholder>(entity).is_some() {
        return format!("Building {}", entity.index());
    }
    if world.get::<StarterStash>(entity).is_some() {
        return "Starter Stash".to_string();
    }
    if let Some(kind) = world.get::<ResourceNodeKind>(entity) {
        return node_catalog.display_label(*kind);
    }
    if world
        .get::<StorageAccess>(entity)
        .is_some_and(|access| *access == StorageAccess::Public)
    {
        return "Public Storage".to_string();
    }

    format!("Entity {}", entity.index())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::construction::test_construction_catalog;
    use crate::gameplay::economy::test_support::{test_node_catalog, test_node_kind};
    use crate::gameplay::settlement::StarterStash;
    use crate::gameplay::world::HarvestFacetOf;

    #[test]
    fn label_helpers_cover_representative_component_combinations() {
        let node_catalog = test_node_catalog();
        let construction_catalog = test_construction_catalog();
        let mut world = World::new();
        let entity = world.spawn_empty().id();
        let node_kind = test_node_kind("stick_scrub");

        assert_eq!(
            construction_site_label(&construction_catalog, None, entity),
            format!("Construction Site {}", entity.index())
        );
        assert_eq!(
            construction_site_label(
                &construction_catalog,
                Some(&ConstructionTarget(BuildingContentId::from("storage_hut"))),
                entity
            ),
            format!(
                "{} Site",
                construction_catalog
                    .definition(&BuildingContentId::from("storage_hut"))
                    .unwrap()
                    .label
            )
        );

        assert_eq!(
            building_entity_label(&construction_catalog, None, entity),
            format!("Workstation {}", entity.index())
        );
        assert_eq!(
            building_entity_label(
                &construction_catalog,
                Some(&crate::gameplay::construction::prelude::BuildingContentId::from("campfire")),
                entity
            ),
            construction_catalog
                .definition(&BuildingContentId::from("campfire"))
                .unwrap()
                .label
                .to_string()
        );

        assert_eq!(
            storage_entity_label(
                &construction_catalog,
                entity,
                Some(&crate::gameplay::construction::prelude::BuildingContentId::from("campfire")),
                Some(&node_kind),
                true,
                Some(&StorageAccess::Public),
                &node_catalog,
            ),
            "Starter Stash"
        );
        assert_eq!(
            storage_entity_label(
                &construction_catalog,
                entity,
                Some(&crate::gameplay::construction::prelude::BuildingContentId::from("campfire")),
                Some(&node_kind),
                false,
                Some(&StorageAccess::Public),
                &node_catalog,
            ),
            construction_catalog
                .definition(&BuildingContentId::from("campfire"))
                .unwrap()
                .label
                .to_string()
        );
        assert_eq!(
            storage_entity_label(
                &construction_catalog,
                entity,
                None,
                Some(&node_kind),
                false,
                Some(&StorageAccess::Public),
                &node_catalog,
            ),
            node_catalog.display_label(node_kind)
        );
        assert_eq!(
            storage_entity_label(
                &construction_catalog,
                entity,
                None,
                None,
                false,
                Some(&StorageAccess::Public),
                &node_catalog,
            ),
            "Public Storage"
        );
        assert_eq!(
            storage_entity_label(
                &construction_catalog,
                entity,
                None,
                None,
                false,
                None,
                &node_catalog
            ),
            format!("Inventory Source {}", entity.index())
        );
    }

    #[test]
    fn entity_label_prefers_specific_contexts_and_owner_resolution() {
        let mut world = World::new();
        let construction_catalog = test_construction_catalog();
        world.insert_resource(test_node_catalog());
        world.insert_resource(construction_catalog.clone());

        let named = world
            .spawn((
                Name::new("Tagged Structure"),
                ConstructionTarget(BuildingContentId::from("storage_hut")),
            ))
            .id();
        let construction_site = world
            .spawn((ConstructionTarget(BuildingContentId::from("storage_hut")),))
            .id();
        let building = world
            .spawn((crate::gameplay::construction::prelude::Building::from(
                crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
            ),))
            .id();
        let stash = world.spawn((StarterStash,)).id();
        let node_kind = test_node_kind("stick_scrub");
        let resource_node = world.spawn((node_kind,)).id();
        let public_storage = world.spawn((StorageAccess::Public,)).id();
        let plain = world.spawn_empty().id();
        let harvest_facet = world.spawn((HarvestFacetOf(resource_node),)).id();

        assert_eq!(entity_label(&world, named), "Tagged Structure");
        assert_eq!(
            entity_label(&world, construction_site),
            format!(
                "{} Site",
                construction_catalog
                    .definition(&BuildingContentId::from("storage_hut"))
                    .unwrap()
                    .label
            )
        );
        assert_eq!(
            entity_label(&world, building),
            construction_catalog
                .definition(&BuildingContentId::from("campfire"))
                .unwrap()
                .label
                .to_string()
        );
        assert_eq!(entity_label(&world, stash), "Starter Stash");
        assert_eq!(
            entity_label(&world, resource_node),
            world.resource::<NodeCatalog>().display_label(node_kind)
        );
        assert_eq!(entity_label(&world, public_storage), "Public Storage");
        assert_eq!(
            entity_label(&world, harvest_facet),
            world.resource::<NodeCatalog>().display_label(node_kind)
        );
        assert_eq!(
            entity_label(&world, plain),
            format!("Entity {}", plain.index())
        );
    }
}
