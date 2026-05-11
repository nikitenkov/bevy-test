use bevy::ecs::world::EntityRef;

use super::super::*;
use super::capabilities::{
    BuildingCapabilityRegistry, BuildingDefinitionMaterialization,
    ConstructionCapabilityRuntimeError, ConstructionRuntimeError,
};
use super::health_for_capability_max;
use super::issues::{
    ConstructionRuntimeIssuePhase, clear_construction_runtime_issue,
    record_construction_runtime_issue,
};
use crate::gameplay::construction::prelude::BuildingDefinitionQuery;
use crate::gameplay::economy::{authored_storage_access, storage_access_role_ids};

pub struct ConstructionDefinitionMaterializationPlugin;

impl Plugin for ConstructionDefinitionMaterializationPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(materialize_building_definition_on_building_insert)
            .add_observer(materialize_construction_site_definition_on_insert);
    }
}

#[cfg(test)]
pub fn register_building_materialization_observer_for_test(world: &mut World) {
    world.add_observer(materialize_building_definition_on_building_insert);
}

#[cfg(test)]
pub fn register_site_materialization_observer_for_test(world: &mut World) {
    world.add_observer(materialize_construction_site_definition_on_insert);
}

fn materialize_building_definition_on_building_insert(
    trigger: On<Insert, Building>,
    mut commands: Commands,
    building_definitions: BuildingDefinitionQuery,
    capability_registry: Res<BuildingCapabilityRegistry>,
    buildings: Query<EntityRef<'_>, With<Building>>,
) {
    if let Err(error) = materialize_building_definition(
        trigger.entity,
        &mut commands,
        &building_definitions,
        &capability_registry,
        &buildings,
    ) && let Ok(entity_ref) = buildings.get(trigger.entity)
    {
        {
            let mut entity_commands = commands.entity(trigger.entity);
            capability_registry.clear_all_building_components(&mut entity_commands);
        }
        let mut issues = entity_ref.get::<ConstructionRuntimeIssues>().cloned();
        record_construction_runtime_issue(
            &mut commands,
            trigger.entity,
            &mut issues,
            ConstructionRuntimeIssuePhase::BuildingMaterialization,
            error,
        );
    }
}

fn materialize_building_definition(
    entity: Entity,
    commands: &mut Commands,
    building_definitions: &BuildingDefinitionQuery,
    capability_registry: &BuildingCapabilityRegistry,
    buildings: &Query<'_, '_, EntityRef<'_>, With<Building>>,
) -> Result<(), ConstructionRuntimeError> {
    let Ok(entity_ref) = buildings.get(entity) else {
        return Ok(());
    };
    let building = entity_ref
        .get::<Building>()
        .expect("building materialization query should only return building entities");

    materialize_building_definition_state(
        commands,
        entity,
        building_definitions.catalog(),
        capability_registry,
        Some(&entity_ref),
        BuildingDefinitionMaterialization::new(
            building.content_id().clone(),
            entity_ref.get::<Health>().copied(),
        ),
    )?;
    let mut issues = entity_ref.get::<ConstructionRuntimeIssues>().cloned();
    clear_construction_runtime_issue(
        commands,
        entity,
        &mut issues,
        ConstructionRuntimeIssuePhase::BuildingMaterialization,
    );
    Ok(())
}

pub fn materialize_building_definition_state(
    commands: &mut Commands,
    entity: Entity,
    construction_catalog: &ConstructionCatalog,
    capability_registry: &BuildingCapabilityRegistry,
    entity_ref: Option<&EntityRef<'_>>,
    mut materialization: BuildingDefinitionMaterialization,
) -> Result<(), ConstructionRuntimeError> {
    let definition = construction_catalog.lookup_definition(&materialization.content_id)?;
    let mut entity_commands = commands.entity(entity);

    if let Some(entity_ref) = entity_ref {
        for capability in definition.capabilities().iter() {
            capability_registry.preserve_building_state(
                entity_ref,
                &mut materialization,
                capability,
            )?;
        }
    }

    entity_commands.insert(health_for_capability_max(
        materialization.health,
        definition.max_health,
    ));

    capability_registry
        .clear_absent_building_components(&mut entity_commands, definition.capabilities().iter())?;

    for capability in definition.capabilities().iter() {
        capability_registry.materialize_on_building(
            &mut entity_commands,
            &mut materialization,
            capability,
        )?;
    }
    if materialization.has_unconsumed_preserved_state() {
        return Err(
            ConstructionCapabilityRuntimeError::UnconsumedMaterializationState {
                content_id: materialization.content_id.clone(),
                capability_ids: materialization.unconsumed_preserved_state_capability_ids(),
            }
            .into(),
        );
    }
    if materialization.has_unconsumed_promotion_carryover() {
        return Err(
            ConstructionCapabilityRuntimeError::UnconsumedPromotionCarryover {
                content_id: materialization.content_id.clone(),
                capability_ids: materialization.unconsumed_promotion_capability_ids(),
            }
            .into(),
        );
    }

    Ok(())
}

fn materialize_construction_site_definition_on_insert(
    trigger: On<Insert, ConstructionTarget>,
    mut commands: Commands,
    construction_catalog: Res<ConstructionCatalog>,
    capability_registry: Res<BuildingCapabilityRegistry>,
    sites: Query<
        (
            &ConstructionTarget,
            Option<&Health>,
            Option<&ConstructionRuntimeIssues>,
        ),
        With<ConstructionSite>,
    >,
) {
    if let Err(error) = materialize_construction_site_definition(
        trigger.entity,
        &mut commands,
        &construction_catalog,
        &capability_registry,
        &sites,
    ) {
        let mut existing_issues = sites
            .get(trigger.entity)
            .ok()
            .and_then(|(_, _, issues)| issues)
            .cloned();
        {
            let mut entity_commands = commands.entity(trigger.entity);
            clear_site_runtime_components(&mut entity_commands, &capability_registry);
        }
        record_construction_runtime_issue(
            &mut commands,
            trigger.entity,
            &mut existing_issues,
            ConstructionRuntimeIssuePhase::SiteMaterialization,
            error,
        );
    }
}

fn materialize_construction_site_definition(
    entity: Entity,
    commands: &mut Commands,
    construction_catalog: &ConstructionCatalog,
    capability_registry: &BuildingCapabilityRegistry,
    sites: &Query<
        '_,
        '_,
        (
            &ConstructionTarget,
            Option<&Health>,
            Option<&ConstructionRuntimeIssues>,
        ),
        With<ConstructionSite>,
    >,
) -> Result<(), ConstructionRuntimeError> {
    let Ok((target, health, issues)) = sites.get(entity) else {
        return Ok(());
    };
    let definition = construction_catalog.lookup_definition(&target.0)?;

    let mut entity_commands = commands.entity(entity);
    entity_commands.insert((
        health_for_capability_max(health.copied(), definition.max_health),
        ConstructionState::Planned,
        ConstructionMaterialRequirements::new(definition.construction.material_costs.clone()),
        RemainingConstructionWork(definition.construction.required_work),
        ActiveBuilderLimit(definition.construction.active_builder_limit),
        ActiveBuilders::default(),
        Inventory::default(),
        authored_storage_access(storage_access_role_ids::CONSTRUCTION_BUFFER),
    ));

    capability_registry.clear_site_components(&mut entity_commands);
    for capability in definition.capabilities().iter() {
        capability_registry.materialize_on_site(&mut entity_commands, capability)?;
    }

    let mut issues = issues.cloned();
    clear_construction_runtime_issue(
        commands,
        entity,
        &mut issues,
        ConstructionRuntimeIssuePhase::SiteMaterialization,
    );
    Ok(())
}

fn clear_site_runtime_components(
    entity_commands: &mut EntityCommands,
    capability_registry: &BuildingCapabilityRegistry,
) {
    // Health is intentionally preserved so successful rematerialization can keep prior damage while
    // ConstructionRuntimeIssues remains the explicit validity gate for broken sites.
    entity_commands.remove::<(
        ConstructionState,
        ConstructionMaterialRequirements,
        RemainingConstructionWork,
        ActiveBuilderLimit,
        ActiveBuilders,
        Inventory,
        StorageAccess,
    )>();
    capability_registry.clear_site_components(entity_commands);
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn health_for_capability_max_uses_new_max_when_no_health_exists() {
        assert_eq!(
            super::health_for_capability_max(None, 60),
            Health::new(60.0)
        );
    }

    #[test]
    fn health_for_capability_max_preserves_existing_damage() {
        assert_eq!(
            super::health_for_capability_max(
                Some(Health {
                    current: 55.0,
                    max: 80.0,
                }),
                120,
            ),
            Health {
                current: 95.0,
                max: 120.0,
            }
        );
    }

    #[test]
    fn materialize_building_definition_state_returns_lookup_error_for_unknown_content_id() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        let entity = app.world_mut().spawn_empty().id();
        let construction_catalog = test_construction_catalog();
        let capability_registry = BuildingCapabilityRegistry::with_builtin_handlers();
        let missing = BuildingContentId::from("bogus_building");
        let mut system_state = SystemState::<Commands>::new(app.world_mut());
        let mut commands = system_state.get_mut(app.world_mut());

        let error = materialize_building_definition_state(
            &mut commands,
            entity,
            &construction_catalog,
            &capability_registry,
            None,
            BuildingDefinitionMaterialization::new(missing.clone(), None),
        )
        .unwrap_err();

        assert_eq!(
            error,
            ConstructionRuntimeError::Lookup(ConstructionLookupError::MissingBuildingData {
                content_id: missing,
            })
        );
    }
}
