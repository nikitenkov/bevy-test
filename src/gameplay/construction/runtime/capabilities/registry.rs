use bevy::ecs::world::EntityRef;

use super::super::super::catalog::{
    AuthoredBuildingCapabilityAsset, BuildingCapability, BuildingCapabilityId,
    BuildingCapabilityView,
};
use super::super::*;
use super::carryover::ConstructionSitePromotionCarryover;
use super::contract::{
    AuthoredCapabilityParseContext, BuildingCapabilityHandler, BuildingDefinitionMaterialization,
};
use super::errors::ConstructionCapabilityRuntimeError;
use super::validation::AuthoredField;
use super::{declarative, public_storage, workstation};

#[derive(Resource)]
pub struct BuildingCapabilityRegistry {
    ordered_capability_ids: Vec<BuildingCapabilityId>,
    handlers: Vec<Box<dyn BuildingCapabilityHandler>>,
    by_id: HashMap<BuildingCapabilityId, usize>,
    custom_builders: HashMap<
        Box<str>,
        Box<dyn Fn(&BuildingCapabilityId) -> Box<dyn BuildingCapabilityHandler> + Send + Sync>,
    >,
}

impl BuildingCapabilityRegistry {
    pub fn empty() -> Self {
        Self {
            ordered_capability_ids: Vec::new(),
            handlers: Vec::new(),
            by_id: HashMap::new(),
            custom_builders: HashMap::new(),
        }
    }

    pub fn with_builtin_handlers() -> Self {
        let mut registry = Self::empty();
        register_builtin_capability_builders(&mut registry);
        register_builtin_building_capability_handlers(&mut registry);
        registry
    }

    pub fn register_custom_builder(
        &mut self,
        name: impl Into<Box<str>>,
        builder: impl Fn(&BuildingCapabilityId) -> Box<dyn BuildingCapabilityHandler>
        + Send
        + Sync
        + 'static,
    ) {
        self.custom_builders.insert(name.into(), Box::new(builder));
    }

    pub fn contains_handler(&self, capability_id: &BuildingCapabilityId) -> bool {
        self.by_id.contains_key(capability_id)
    }

    #[cfg(test)]
    pub fn registered_capability_ids(&self) -> &[BuildingCapabilityId] {
        &self.ordered_capability_ids
    }

    pub fn register<T>(&mut self, handler: T)
    where
        T: BuildingCapabilityHandler + 'static,
    {
        self.register_boxed(Box::new(handler));
    }

    pub fn register_boxed(&mut self, handler: Box<dyn BuildingCapabilityHandler>) {
        let capability_id = handler.capability_id();
        assert!(
            self.by_id
                .insert(capability_id.clone(), self.handlers.len())
                .is_none(),
            "duplicate building capability handler registration for `{}`",
            capability_id,
        );
        self.ordered_capability_ids.push(capability_id);
        self.handlers.push(handler);
    }

    pub fn parse_authored_capability(
        &self,
        context: &AuthoredCapabilityParseContext<'_>,
        authored: &AuthoredBuildingCapabilityAsset,
    ) -> Result<BuildingCapability, ConstructionCatalogLoadError> {
        let capability_id = BuildingCapabilityId::from(
            AuthoredField::root(context.building_id)
                .child("capabilities")
                .child("id")
                .non_empty_text(&authored.id)?
                .as_ref(),
        );
        self.lookup_handler_for_authored_capability(context, &capability_id)?
            .parse_authored(context, authored)
    }

    pub fn clear_absent_building_components<'a>(
        &self,
        entity_commands: &mut EntityCommands,
        capabilities: impl Iterator<Item = BuildingCapabilityView<'a>>,
    ) -> Result<(), ConstructionCapabilityRuntimeError> {
        let active_capability_ids = capabilities
            .map(BuildingCapabilityView::id)
            .collect::<HashSet<_>>();

        for capability_id in &self.ordered_capability_ids {
            if active_capability_ids.contains(capability_id) {
                continue;
            }
            self.handler_for_id(capability_id)?
                .clear_from_building(entity_commands);
        }
        Ok(())
    }

    pub fn clear_all_building_components(&self, entity_commands: &mut EntityCommands) {
        // This only clears capability-owned building payloads. Generic components such as Health
        // stay with the entity so later successful rematerialization can preserve damage.
        for handler in &self.handlers {
            handler.clear_from_building(entity_commands);
        }
    }

    pub fn clear_site_components(&self, entity_commands: &mut EntityCommands) {
        for handler in &self.handlers {
            handler.clear_from_site(entity_commands);
        }
    }

    pub fn materialize_on_building(
        &self,
        entity_commands: &mut EntityCommands,
        materialization: &mut BuildingDefinitionMaterialization,
        capability: BuildingCapabilityView<'_>,
    ) -> Result<(), ConstructionCapabilityRuntimeError> {
        self.handler_for_capability(capability)?
            .materialize_on_building(entity_commands, materialization, capability)
    }

    pub fn preserve_building_state(
        &self,
        entity_ref: &EntityRef<'_>,
        materialization: &mut BuildingDefinitionMaterialization,
        capability: BuildingCapabilityView<'_>,
    ) -> Result<(), ConstructionCapabilityRuntimeError> {
        self.handler_for_capability(capability)?
            .preserve_building_state(entity_ref, materialization, capability)
    }

    pub fn materialize_on_site(
        &self,
        entity_commands: &mut EntityCommands,
        capability: BuildingCapabilityView<'_>,
    ) -> Result<(), ConstructionCapabilityRuntimeError> {
        self.handler_for_capability(capability)?
            .materialize_on_site(entity_commands, capability)
    }

    pub fn carryover_on_promotion(
        &self,
        capability: BuildingCapabilityView<'_>,
        inventory: &Inventory,
        carryover: &mut ConstructionSitePromotionCarryover,
    ) -> Result<(), ConstructionCapabilityRuntimeError> {
        self.handler_for_capability(capability)?
            .carryover_on_promotion(capability, inventory, carryover)?;
        Ok(())
    }

    fn handler_for_capability(
        &self,
        capability: BuildingCapabilityView<'_>,
    ) -> Result<&dyn BuildingCapabilityHandler, ConstructionCapabilityRuntimeError> {
        self.handler_for_id(capability.id())
    }

    fn lookup_handler_for_authored_capability(
        &self,
        context: &AuthoredCapabilityParseContext<'_>,
        capability_id: &BuildingCapabilityId,
    ) -> Result<&dyn BuildingCapabilityHandler, ConstructionCatalogLoadError> {
        let Some(index) = self.by_id.get(capability_id) else {
            return Err(AuthoredField::root(context.building_id)
                .child("capabilities")
                .fail(format!("unknown building capability `{capability_id}`")));
        };
        Ok(self.handlers[*index].as_ref())
    }

    fn handler_for_id(
        &self,
        capability_id: &BuildingCapabilityId,
    ) -> Result<&dyn BuildingCapabilityHandler, ConstructionCapabilityRuntimeError> {
        let Some(index) = self.by_id.get(capability_id) else {
            return Err(ConstructionCapabilityRuntimeError::MissingHandler {
                capability_id: capability_id.clone(),
            });
        };
        Ok(self.handlers[*index].as_ref())
    }
}

pub fn register_builtin_capability_builders(registry: &mut BuildingCapabilityRegistry) {
    registry.register_custom_builder(
        declarative::CUSTOM_PUBLIC_STORAGE_HANDLER,
        |capability_id| Box::new(public_storage::handler(capability_id.clone())),
    );
    registry.register_custom_builder(declarative::CUSTOM_WORKSTATION_HANDLER, |capability_id| {
        Box::new(workstation::handler(capability_id.clone()))
    });
}

pub fn register_builtin_building_capability_handlers(registry: &mut BuildingCapabilityRegistry) {
    let component_registry = declarative::DeclarativeComponentRegistry::with_builtin_adapters();
    for definition in
        declarative::default_builtin_building_capability_handler_catalog().definitions()
    {
        match definition.registration() {
            declarative::BuiltinBuildingCapabilityHandlerRegistration::Custom { handler } => {
                if let Some(builder) = registry.custom_builders.get(handler.as_ref()) {
                    registry.register_boxed(builder(definition.capability_id()));
                } else {
                    panic!("unknown custom capability handler `{handler}`")
                }
            }
            _ => registry.register(
                declarative::build_declarative_capability_handler(&component_registry, definition)
                    .unwrap_or_else(|error| {
                        panic!(
                            "built-in declarative capability `{}` should be valid: {error}",
                            definition.capability_id().as_str()
                        )
                    }),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::construction::catalog::{
        AuthoredBuildingCapabilityAsset, BuildingCapability, BuildingCapabilityId,
        BuildingCapabilityView, ConstructionCatalogLoadError,
    };
    use crate::gameplay::construction::runtime::capabilities::contract::{
        AuthoredCapabilityParseContext, BuildingCapabilityHandler,
        BuildingDefinitionMaterialization,
    };
    use crate::gameplay::construction::runtime::capabilities::errors::ConstructionCapabilityRuntimeError;

    struct DummyCapabilityHandler {
        capability_id: BuildingCapabilityId,
    }

    impl BuildingCapabilityHandler for DummyCapabilityHandler {
        fn capability_id(&self) -> BuildingCapabilityId {
            self.capability_id.clone()
        }

        fn parse_authored(
            &self,
            _context: &AuthoredCapabilityParseContext<'_>,
            _authored: &AuthoredBuildingCapabilityAsset,
        ) -> Result<BuildingCapability, ConstructionCatalogLoadError> {
            Ok(BuildingCapability::with_runtime_payload(
                self.capability_id.clone(),
                (),
            ))
        }

        fn materialize_on_building(
            &self,
            _entity_commands: &mut bevy::ecs::system::EntityCommands,
            _building_definition: &mut BuildingDefinitionMaterialization,
            _capability: BuildingCapabilityView<'_>,
        ) -> Result<(), ConstructionCapabilityRuntimeError> {
            Ok(())
        }

        fn materialize_on_site(
            &self,
            _entity_commands: &mut bevy::ecs::system::EntityCommands,
            _capability: BuildingCapabilityView<'_>,
        ) -> Result<(), ConstructionCapabilityRuntimeError> {
            Ok(())
        }

        fn clear_from_building(&self, _entity_commands: &mut bevy::ecs::system::EntityCommands) {}

        fn clear_from_site(&self, _entity_commands: &mut bevy::ecs::system::EntityCommands) {}
    }

    #[test]
    fn custom_builder_registration_flows_to_registry() {
        let mut registry = BuildingCapabilityRegistry::empty();
        registry.register_custom_builder("dummy_handler", |capability_id| {
            Box::new(DummyCapabilityHandler {
                capability_id: capability_id.clone(),
            })
        });

        let builder = registry.custom_builders.get("dummy_handler").unwrap();
        let capability_id = BuildingCapabilityId::from("dummy");
        registry.register_boxed(builder(&capability_id));

        assert!(registry.contains_handler(&capability_id));
    }
}
