use bevy::ecs::world::EntityRef;

use super::super::super::catalog::{
    AuthoredWorkstationCapabilityAsset, TypedBuildingCapabilityId, WorkstationDefinition,
    WorkstationStationStockTarget,
};
use super::*;

pub const WORKSTATION_CAPABILITY_ID: &str = "workstation";

pub fn workstation_capability_id() -> TypedBuildingCapabilityId<WorkstationDefinition> {
    TypedBuildingCapabilityId::new(WORKSTATION_CAPABILITY_ID)
}

pub fn handler(capability_id: impl Into<BuildingCapabilityId>) -> impl BuildingCapabilityHandler {
    WorkstationCapabilityHandler {
        capability_id: capability_id.into(),
    }
}

struct WorkstationCapabilityHandler {
    capability_id: BuildingCapabilityId,
}

#[derive(Debug, Clone, PartialEq)]
struct WorkstationMaterializationState {
    active_workers: ActiveWorkstationWorkers,
    initial_buffers: Option<WorkstationBuffers>,
}

impl BuildingCapabilityHandler for WorkstationCapabilityHandler {
    fn capability_id(&self) -> BuildingCapabilityId {
        self.capability_id.clone()
    }

    fn parse_authored(
        &self,
        context: &AuthoredCapabilityParseContext<'_>,
        authored: &AuthoredBuildingCapabilityAsset,
    ) -> Result<BuildingCapability, ConstructionCatalogLoadError> {
        let workstation: AuthoredWorkstationCapabilityAsset =
            required_authored_capability_payload(context, authored)?;
        AuthoredField::new(context.building_id, "workstation.worker_slots")
            .require_nonzero(workstation.worker_slots)?;
        let workbench_slots = workstation
            .workbench_slots
            .unwrap_or(workstation.worker_slots);
        AuthoredField::new(context.building_id, "workstation.workbench_slots")
            .require_nonzero(workbench_slots)?;
        AuthoredField::new(context.building_id, "workstation.input_buffer_capacity")
            .require_nonzero(workstation.input_buffer_capacity)?;
        AuthoredField::new(context.building_id, "workstation.output_buffer_capacity")
            .require_nonzero(workstation.output_buffer_capacity)?;
        validate_authored_workstation_routes(
            context.building_id,
            &workstation.allowed_routes,
            context.recipes,
        )?;
        let station_stock_targets = validate_authored_station_stock_targets(
            context.building_id,
            &workstation.allowed_routes,
            &workstation.station_stock_targets,
            context.recipes,
            context.resources,
        )?;

        Ok(BuildingCapability::with_payload(
            self.capability_id(),
            authored
                .payload
                .clone()
                .expect("validated workstation payload should exist"),
            WorkstationDefinition {
                worker_slots: workstation.worker_slots,
                workbench_slots,
                input_buffer_capacity: workstation.input_buffer_capacity,
                output_buffer_capacity: workstation.output_buffer_capacity,
                allowed_routes: workstation.allowed_routes,
                station_stock_targets,
            },
        ))
    }

    fn preserve_building_state(
        &self,
        entity_ref: &EntityRef<'_>,
        materialization: &mut BuildingDefinitionMaterialization,
        capability: BuildingCapabilityView<'_>,
    ) -> Result<(), ConstructionCapabilityRuntimeError> {
        let active_workers = entity_ref.get::<ActiveWorkstationWorkers>().copied();
        let initial_buffers = entity_ref
            .get::<InitialWorkstationBuffers>()
            .map(|buffers| buffers.buffers().clone());
        if active_workers.is_none() && initial_buffers.is_none() {
            return Ok(());
        }

        materialization.insert_preserved_state(
            capability,
            WorkstationMaterializationState {
                active_workers: active_workers.unwrap_or_default(),
                initial_buffers,
            },
        )
    }

    fn materialize_on_building(
        &self,
        entity_commands: &mut EntityCommands,
        materialization: &mut BuildingDefinitionMaterialization,
        capability: BuildingCapabilityView<'_>,
    ) -> Result<(), ConstructionCapabilityRuntimeError> {
        let workstation = capability.try_runtime_payload::<WorkstationDefinition>()?;
        let preserved_state =
            materialization.take_preserved_state::<WorkstationMaterializationState>(capability)?;
        entity_commands.insert((
            WorkstationCapacity {
                worker_slots: workstation.worker_slots,
                workbench_slots: workstation.workbench_slots,
                input_buffer_capacity: workstation.input_buffer_capacity,
                output_buffer_capacity: workstation.output_buffer_capacity,
            },
            WorkstationStationStockPolicy::new(workstation.station_stock_targets.clone()),
            preserved_state
                .as_ref()
                .map_or_else(ActiveWorkstationWorkers::default, |state| {
                    state.active_workers
                }),
            AllowedWorkstationRoutes::new(workstation.allowed_routes.clone()),
        ));

        if let Some(initial_buffers) = materialization
            .take_promotion_payload::<WorkstationBuffers>(capability)?
            .or_else(|| preserved_state.and_then(|state| state.initial_buffers))
        {
            entity_commands.insert(InitialWorkstationBuffers(initial_buffers));
        }
        Ok(())
    }

    fn carryover_on_promotion(
        &self,
        capability: BuildingCapabilityView<'_>,
        _inventory: &Inventory,
        carryover: &mut ConstructionSitePromotionCarryover,
    ) -> Result<(), ConstructionCapabilityRuntimeError> {
        carryover.insert_payload(capability, WorkstationBuffers::default())
    }

    fn clear_components(&self, entity_commands: &mut EntityCommands) {
        entity_commands.remove::<(
            WorkstationCapacity,
            ActiveWorkstationWorkers,
            AllowedWorkstationRoutes,
            WorkstationStationStockPolicy,
            InitialWorkstationBuffers,
        )>();
    }

    fn clear_from_building(&self, entity_commands: &mut EntityCommands) {
        self.clear_components(entity_commands);
    }

    fn clear_from_site(&self, entity_commands: &mut EntityCommands) {
        self.clear_components(entity_commands);
    }
}

fn validate_authored_workstation_routes(
    building_id: &str,
    routes: &[WorkstationRouteId],
    recipe_catalog: &RecipeCatalog,
) -> Result<(), ConstructionCatalogLoadError> {
    let field = AuthoredField::root(building_id)
        .child("workstation")
        .child("allowed_routes");
    field.require_non_empty(routes)?;

    field.validate_unique_items(
        routes,
        |item_field, route| {
            if route.as_str().trim().is_empty() {
                return Err(
                    item_field.fail("workstation.allowed_routes must not contain empty ids")
                );
            }
            if !recipe_catalog.supports_workstation_route(route) {
                return Err(item_field.fail(format!("unknown workstation route `{route}`")));
            }
            Ok(route.clone())
        },
        |route| route.clone(),
        |route| format!("duplicate workstation route `{route}`"),
    )?;

    Ok(())
}

fn validate_authored_station_stock_targets(
    building_id: &str,
    allowed_routes: &[WorkstationRouteId],
    targets: &[crate::gameplay::construction::catalog::AuthoredWorkstationStationStockTargetAsset],
    recipe_catalog: &RecipeCatalog,
    resource_catalog: &ResourceCatalog,
) -> Result<Vec<WorkstationStationStockTarget>, ConstructionCatalogLoadError> {
    let field = AuthoredField::root(building_id)
        .child("workstation")
        .child("station_stock_targets");
    let mut seen = HashSet::new();
    let mut resolved = Vec::with_capacity(targets.len());

    for (index, target) in targets.iter().enumerate() {
        let item_field = field.indexed(index);
        let resource_field = item_field.child("resource");
        if target.resource.trim().is_empty() {
            return Err(
                resource_field.fail("workstation.station_stock_targets.resource must not be empty")
            );
        }
        item_field.child("amount").require_nonzero(target.amount)?;
        let resource = resource_catalog
            .resolve(&target.resource)
            .map_err(|error| {
                resource_field.fail(format!(
                    "unknown workstation.station_stock_targets.resource `{}`: {error}",
                    target.resource
                ))
            })?;
        if !seen.insert(resource) {
            return Err(resource_field.fail(format!(
                "duplicate workstation.station_stock_targets.resource `{}`",
                target.resource
            )));
        }
        let supported = allowed_routes.iter().any(|route| {
            recipe_catalog
                .workstation_input_demand(route, resource)
                .is_some()
        });
        if !supported {
            return Err(resource_field.fail(format!(
                "workstation.station_stock_targets.resource `{}` is not supported by workstation routes",
                target.resource
            )));
        }
        resolved.push(WorkstationStationStockTarget {
            resource,
            amount: target.amount,
        });
    }

    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use bevy::ecs::world::CommandQueue;

    use super::*;

    #[test]
    fn clear_methods_remove_all_materialized_components() {
        let handler = handler("workstation");
        let mut world = World::new();
        let entity = world.spawn_empty().id();

        let capability = BuildingCapability::with_runtime_payload(
            BuildingCapabilityId::from("workstation"),
            WorkstationDefinition {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: 1,
                output_buffer_capacity: 1,
                allowed_routes: vec![],
                station_stock_targets: vec![],
            },
        );
        let capabilities =
            crate::gameplay::construction::BuildingCapabilities::new(vec![capability]);
        let capability_view = capabilities
            .capability(&BuildingCapabilityId::from("workstation"))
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

        // Clear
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
