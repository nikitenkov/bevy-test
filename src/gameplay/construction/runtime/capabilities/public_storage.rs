use bevy::ecs::world::EntityRef;

use super::super::super::catalog::{
    AuthoredPublicStorageCapabilityAsset, PublicStorageDefinition, TypedBuildingCapabilityId,
};
use super::*;

pub const PUBLIC_STORAGE_CAPABILITY_ID: &str = "public_storage";

pub fn public_storage_capability_id() -> TypedBuildingCapabilityId<PublicStorageDefinition> {
    TypedBuildingCapabilityId::new(PUBLIC_STORAGE_CAPABILITY_ID)
}

pub fn handler(capability_id: impl Into<BuildingCapabilityId>) -> impl BuildingCapabilityHandler {
    PublicStorageCapabilityHandler {
        capability_id: capability_id.into(),
    }
}

struct PublicStorageCapabilityHandler {
    capability_id: BuildingCapabilityId,
}

impl BuildingCapabilityHandler for PublicStorageCapabilityHandler {
    fn capability_id(&self) -> BuildingCapabilityId {
        self.capability_id.clone()
    }

    fn parse_authored(
        &self,
        context: &AuthoredCapabilityParseContext<'_>,
        authored: &AuthoredBuildingCapabilityAsset,
    ) -> Result<BuildingCapability, ConstructionCatalogLoadError> {
        let storage: AuthoredPublicStorageCapabilityAsset =
            required_authored_capability_payload(context, authored)?;
        AuthoredField::root(context.building_id)
            .child("public_storage")
            .child("capacity")
            .require_nonzero(storage.capacity)?;

        Ok(BuildingCapability::with_payload(
            self.capability_id(),
            authored
                .payload
                .clone()
                .expect("validated public storage payload should exist"),
            PublicStorageDefinition {
                capacity: storage.capacity,
            },
        ))
    }

    fn preserve_building_state(
        &self,
        entity_ref: &EntityRef<'_>,
        materialization: &mut BuildingDefinitionMaterialization,
        capability: BuildingCapabilityView<'_>,
    ) -> Result<(), ConstructionCapabilityRuntimeError> {
        let Some(inventory) = entity_ref.get::<Inventory>() else {
            return Ok(());
        };
        materialization.insert_preserved_state(capability, inventory.clone())
    }

    fn materialize_on_building(
        &self,
        entity_commands: &mut EntityCommands,
        materialization: &mut BuildingDefinitionMaterialization,
        capability: BuildingCapabilityView<'_>,
    ) -> Result<(), ConstructionCapabilityRuntimeError> {
        let storage = capability.try_runtime_payload::<PublicStorageDefinition>()?;
        let inventory = if let Some(inventory) =
            materialization.take_promotion_payload::<Inventory>(capability)?
        {
            inventory
        } else {
            materialization
                .take_preserved_state::<Inventory>(capability)?
                .unwrap_or_default()
        };
        entity_commands.insert((
            PublicStorageCapacity(storage.capacity),
            inventory,
            authored_storage_access(storage_access_role_ids::PUBLIC_STORAGE),
        ));
        Ok(())
    }

    fn carryover_on_promotion(
        &self,
        capability: BuildingCapabilityView<'_>,
        _inventory: &Inventory,
        carryover: &mut ConstructionSitePromotionCarryover,
    ) -> Result<(), ConstructionCapabilityRuntimeError> {
        carryover.insert_payload(capability, Inventory::default())
    }

    fn clear_from_building(&self, entity_commands: &mut EntityCommands) {
        entity_commands.remove::<(PublicStorageCapacity, Inventory, StorageAccess)>();
    }

    fn clear_from_site(&self, entity_commands: &mut EntityCommands) {
        // Only clear the public storage capacity marker. The site itself still requires an
        // Inventory and StorageAccess to receive construction materials.
        entity_commands.remove::<PublicStorageCapacity>();
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::world::CommandQueue;

    use super::*;

    #[test]
    fn clear_methods_remove_all_materialized_components() {
        let handler = handler("public_storage");
        let mut world = World::new();
        let entity = world.spawn_empty().id();

        let capability = BuildingCapability::with_runtime_payload(
            BuildingCapabilityId::from("public_storage"),
            PublicStorageDefinition { capacity: 100 },
        );
        let capabilities =
            crate::gameplay::construction::BuildingCapabilities::new(vec![capability]);
        let capability_view = capabilities
            .capability(&BuildingCapabilityId::from("public_storage"))
            .unwrap();

        // Materialize
        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &world);
            let mut entity_commands = commands.entity(entity);
            handler
                .materialize_on_building(
                    &mut entity_commands,
                    &mut BuildingDefinitionMaterialization::new(
                        BuildingContentId::from("hut"),
                        None,
                    ),
                    capability_view,
                )
                .unwrap();
        }
        queue.apply(&mut world);

        let components_after_materialize = world.entity(entity).archetype().components().to_vec();
        assert!(!components_after_materialize.is_empty());

        // Clear building
        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &world);
            let mut entity_commands = commands.entity(entity);
            handler.clear_from_building(&mut entity_commands);
        }
        queue.apply(&mut world);

        let components_after_clear = world.entity(entity).archetype().components().to_vec();
        assert!(
            components_after_clear.is_empty(),
            "handler left components behind: {components_after_clear:?}"
        );
    }
}
