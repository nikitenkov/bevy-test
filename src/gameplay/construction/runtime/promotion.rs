use super::super::*;
use super::capabilities::{
    BuildingCapabilityRegistry, BuildingDefinitionMaterialization, ConstructionRuntimeError,
    ConstructionSitePromotionCarryover,
};
use super::materialization::materialize_building_definition_state;

fn build_promotion_carryover(
    construction_catalog: &ConstructionCatalog,
    capability_registry: &BuildingCapabilityRegistry,
    building: &BuildingContentId,
    inventory: &Inventory,
) -> Result<ConstructionSitePromotionCarryover, ConstructionRuntimeError> {
    let definition = construction_catalog.lookup_definition(building)?;
    let mut carryover = ConstructionSitePromotionCarryover::default();

    for capability in definition.capabilities().iter() {
        capability_registry.carryover_on_promotion(capability, inventory, &mut carryover)?;
    }

    Ok(carryover)
}

pub fn promote_construction_site(
    commands: &mut Commands,
    construction_catalog: &ConstructionCatalog,
    capability_registry: &BuildingCapabilityRegistry,
    entity: Entity,
    building: BuildingContentId,
    health: Option<Health>,
    inventory: &Inventory,
) -> Result<(), ConstructionRuntimeError> {
    let carryover = build_promotion_carryover(
        construction_catalog,
        capability_registry,
        &building,
        inventory,
    )?;

    let mut entity_commands = commands.entity(entity);
    capability_registry.clear_site_components(&mut entity_commands);

    entity_commands.remove::<(
        ConstructionSite,
        ConstructionTarget,
        ConstructionState,
        ConstructionMaterialRequirements,
        RemainingConstructionWork,
        ActiveBuilderLimit,
        ActiveBuilders,
        Inventory,
        StorageAccess,
    )>();
    entity_commands.insert(Building::new(building.clone()));
    materialize_building_definition_state(
        commands,
        entity,
        construction_catalog,
        capability_registry,
        None,
        BuildingDefinitionMaterialization::new(building, health)
            .with_promotion_carryover(carryover),
    )?;

    Ok(())
}
