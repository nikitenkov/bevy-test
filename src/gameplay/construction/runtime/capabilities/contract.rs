use bevy::ecs::world::EntityRef;

use super::super::super::catalog::{
    AuthoredBuildingCapabilityAsset, BuildingCapability, BuildingCapabilityId,
    BuildingCapabilityView, BuildingContentId,
};
use super::super::*;
use super::carryover::ConstructionSitePromotionCarryover;
use super::errors::ConstructionCapabilityRuntimeError;
use super::materialization_state::BuildingCapabilityMaterializationState;

#[derive(Debug, Clone)]
pub struct AuthoredCapabilityParseContext<'a> {
    pub building_id: &'a str,
    pub recipes: &'a RecipeCatalog,
    pub resources: &'a ResourceCatalog,
}

impl<'a> AuthoredCapabilityParseContext<'a> {
    pub fn new(
        building_id: &'a str,
        recipes: &'a RecipeCatalog,
        resources: &'a ResourceCatalog,
    ) -> Self {
        Self {
            building_id,
            recipes,
            resources,
        }
    }
}

#[derive(Debug)]
pub struct BuildingDefinitionMaterialization {
    pub content_id: BuildingContentId,
    pub health: Option<Health>,
    preserved_state: BuildingCapabilityMaterializationState,
    promotion_carryover: ConstructionSitePromotionCarryover,
}

impl BuildingDefinitionMaterialization {
    pub fn new(content_id: BuildingContentId, health: Option<Health>) -> Self {
        Self {
            content_id,
            health,
            preserved_state: BuildingCapabilityMaterializationState::default(),
            promotion_carryover: ConstructionSitePromotionCarryover::default(),
        }
    }

    pub fn with_promotion_carryover(
        mut self,
        promotion_carryover: ConstructionSitePromotionCarryover,
    ) -> Self {
        self.promotion_carryover = promotion_carryover;
        self
    }

    pub fn insert_preserved_state<T>(
        &mut self,
        capability: BuildingCapabilityView<'_>,
        payload: T,
    ) -> Result<(), ConstructionCapabilityRuntimeError>
    where
        T: Send + Sync + 'static,
    {
        self.preserved_state.insert_payload(capability, payload)
    }

    pub fn take_preserved_state<T>(
        &mut self,
        capability: BuildingCapabilityView<'_>,
    ) -> Result<Option<T>, ConstructionCapabilityRuntimeError>
    where
        T: Send + Sync + 'static,
    {
        self.preserved_state.take_payload(capability)
    }

    pub fn take_promotion_payload<T>(
        &mut self,
        capability: BuildingCapabilityView<'_>,
    ) -> Result<Option<T>, ConstructionCapabilityRuntimeError>
    where
        T: Send + Sync + 'static,
    {
        self.promotion_carryover.take_payload(capability)
    }

    pub fn has_unconsumed_preserved_state(&self) -> bool {
        !self.preserved_state.is_empty()
    }

    pub fn unconsumed_preserved_state_capability_ids(&self) -> Vec<BuildingCapabilityId> {
        self.preserved_state.unconsumed_capability_ids()
    }

    pub fn has_unconsumed_promotion_carryover(&self) -> bool {
        !self.promotion_carryover.is_empty()
    }

    pub fn unconsumed_promotion_capability_ids(&self) -> Vec<BuildingCapabilityId> {
        self.promotion_carryover.unconsumed_capability_ids()
    }
}

pub trait BuildingCapabilityHandler: Send + Sync {
    fn capability_id(&self) -> BuildingCapabilityId;

    fn parse_authored(
        &self,
        context: &AuthoredCapabilityParseContext<'_>,
        authored: &AuthoredBuildingCapabilityAsset,
    ) -> Result<BuildingCapability, ConstructionCatalogLoadError>;

    fn preserve_building_state(
        &self,
        _entity_ref: &EntityRef<'_>,
        _materialization: &mut BuildingDefinitionMaterialization,
        _capability: BuildingCapabilityView<'_>,
    ) -> Result<(), ConstructionCapabilityRuntimeError> {
        Ok(())
    }

    fn materialize_on_building(
        &self,
        entity_commands: &mut EntityCommands,
        materialization: &mut BuildingDefinitionMaterialization,
        capability: BuildingCapabilityView<'_>,
    ) -> Result<(), ConstructionCapabilityRuntimeError>;

    fn materialize_on_site(
        &self,
        _entity_commands: &mut EntityCommands,
        _capability: BuildingCapabilityView<'_>,
    ) -> Result<(), ConstructionCapabilityRuntimeError> {
        Ok(())
    }

    fn carryover_on_promotion(
        &self,
        _capability: BuildingCapabilityView<'_>,
        _inventory: &Inventory,
        _carryover: &mut ConstructionSitePromotionCarryover,
    ) -> Result<(), ConstructionCapabilityRuntimeError> {
        Ok(())
    }

    fn clear_components(&self, _entity_commands: &mut EntityCommands) {}

    fn clear_from_building(&self, entity_commands: &mut EntityCommands);

    fn clear_from_site(&self, entity_commands: &mut EntityCommands);
}
