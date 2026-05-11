use std::{collections::HashMap, sync::Arc};

use bevy::ecs::system::{SystemParam, SystemState};

use super::super::prelude::*;
use crate::gameplay::economy::ReservationValidationRules;
use crate::gameplay::testing::performance::PerfTimingScope;

type HarvestReservationValidationHandler = dyn for<'w, 's> Fn(&HarvestReservationValidationQueries<'w, 's>, ReservationRequest) -> bool
    + Send
    + Sync
    + 'static;
type FaunaReservationValidationHandler = dyn for<'w, 's> Fn(&FaunaReservationValidationQueries<'w, 's>, ReservationRequest) -> bool
    + Send
    + Sync
    + 'static;
type InventoryReservationValidationHandler = dyn for<'w, 's> Fn(&InventoryReservationValidationQueries<'w, 's>, ReservationRequest) -> bool
    + Send
    + Sync
    + 'static;
type ConstructionReservationValidationHandler = dyn for<'w, 's> Fn(&ConstructionReservationValidationQueries<'w, 's>, ReservationRequest) -> bool
    + Send
    + Sync
    + 'static;

#[derive(SystemParam)]
pub struct HarvestReservationValidationQueries<'w, 's> {
    harvest: HarvestQueries<'w, 's>,
    reservations: ReservationQueries<'w, 's>,
}

impl HarvestReservationValidationQueries<'_, '_> {
    pub fn available_harvest_source_amount(
        &self,
        entity: Entity,
        resource: ResourceId,
    ) -> Option<u32> {
        self.harvest
            .available_node_amount(&self.reservations, entity, resource)
    }
}

#[derive(SystemParam)]
pub struct FaunaReservationValidationQueries<'w, 's> {
    fauna: FaunaQueries<'w, 's>,
    spatial: SpatialQueries<'w, 's>,
    reservations: ReservationQueries<'w, 's>,
}

impl FaunaReservationValidationQueries<'_, '_> {
    pub fn available_hunt_target(&self, entity: Entity) -> Option<u32> {
        self.fauna
            .hunt_target_is_valid(&self.spatial, entity)
            .then(|| {
                1u32.saturating_sub(self.reservations.reserved_amount(
                    entity,
                    None,
                    ReservationKind::Source,
                    &[reservation_purposes::HUNT_TARGET],
                ))
            })
    }
}

#[derive(SystemParam)]
pub struct InventoryReservationValidationQueries<'w, 's> {
    inventory: InventoryQueries<'w, 's>,
    reservations: ReservationQueries<'w, 's>,
}

impl InventoryReservationValidationQueries<'_, '_> {
    pub fn available_inventory_amount(
        &self,
        entity: Entity,
        resource: ResourceId,
        reservation_purposes: &[ReservationPurposeId],
    ) -> Option<u32> {
        self.inventory.available_inventory_amount(
            &self.reservations,
            entity,
            resource,
            reservation_purposes,
        )
    }

    pub fn available_public_storage_capacity(&self, entity: Entity) -> Option<u32> {
        self.inventory
            .available_public_storage_capacity(&self.reservations, entity)
    }
}

#[derive(SystemParam)]
pub struct ConstructionReservationValidationQueries<'w, 's> {
    construction: ConstructionQueries<'w, 's>,
    reservations: ReservationQueries<'w, 's>,
}

impl ConstructionReservationValidationQueries<'_, '_> {
    pub fn available_workstation_input_capacity(&self, entity: Entity) -> Option<u32> {
        self.construction
            .available_workstation_input_capacity(&self.reservations, entity)
    }

    pub fn available_workstation_input_resource(
        &self,
        entity: Entity,
        resource: ResourceId,
    ) -> Option<u32> {
        self.construction
            .available_workstation_input_resource(&self.reservations, entity, resource)
    }

    pub fn available_workbench_input_demand(
        &self,
        entity: Entity,
        resource: ResourceId,
    ) -> Option<u32> {
        self.construction
            .available_workbench_input_demand(&self.reservations, entity, resource)
    }

    pub fn available_workbench_input_resource(
        &self,
        entity: Entity,
        resource: ResourceId,
    ) -> Option<u32> {
        self.construction
            .available_workbench_input_resource(&self.reservations, entity, resource)
    }

    pub fn available_completed_workbench_output_resource(
        &self,
        entity: Entity,
        resource: ResourceId,
    ) -> Option<u32> {
        self.construction
            .available_completed_workbench_output_resource(&self.reservations, entity, resource)
    }

    pub fn available_workstation_output_capacity(&self, entity: Entity) -> Option<u32> {
        self.construction
            .available_workstation_output_capacity(&self.reservations, entity)
    }

    pub fn available_work_order_output_capacity(&self, entity: Entity) -> Option<u32> {
        self.construction
            .available_work_order_output_capacity(&self.reservations, entity)
    }

    pub fn available_workstation_output_resource(
        &self,
        entity: Entity,
        resource: ResourceId,
    ) -> Option<u32> {
        self.construction.available_workstation_output_resource(
            &self.reservations,
            entity,
            resource,
        )
    }

    pub fn outstanding_construction_demand(
        &self,
        entity: Entity,
        resource: ResourceId,
    ) -> Option<u32> {
        self.construction
            .outstanding_construction_demand(entity, resource)
    }
}

#[derive(Clone)]
pub enum ReservationValidationDispatch {
    Harvest(Arc<HarvestReservationValidationHandler>),
    Fauna(Arc<FaunaReservationValidationHandler>),
    Inventory(Arc<InventoryReservationValidationHandler>),
    Construction(Arc<ConstructionReservationValidationHandler>),
}

type HarvestReservationValidationState =
    SystemState<HarvestReservationValidationQueries<'static, 'static>>;
type FaunaReservationValidationState =
    SystemState<FaunaReservationValidationQueries<'static, 'static>>;
type InventoryReservationValidationState =
    SystemState<InventoryReservationValidationQueries<'static, 'static>>;
type ConstructionReservationValidationState =
    SystemState<ConstructionReservationValidationQueries<'static, 'static>>;

#[derive(Default)]
pub struct ReservationValidationQueryStates {
    harvest: Option<HarvestReservationValidationState>,
    fauna: Option<FaunaReservationValidationState>,
    inventory: Option<InventoryReservationValidationState>,
    construction: Option<ConstructionReservationValidationState>,
}

impl ReservationValidationQueryStates {
    fn initialize_state<'a, T: SystemParam + 'static>(
        slot: &'a mut Option<SystemState<T>>,
        initialized_any: &mut bool,
        world: &mut World,
        timing_name: &str,
    ) -> &'a mut SystemState<T> {
        if slot.is_none() {
            // Preserve the aggregate metric's once-per-materialization-call count while the
            // family-specific timings expose which query bundle initialized. With the runtime
            // context keeping slots alive across calls, later batches only emit when a new
            // family is first used in this world.
            let _scope = (!*initialized_any).then(|| {
                PerfTimingScope::start(
                    super::super::AI_RESERVATIONS_METRIC_GROUP,
                    "reservation_validation_query_state_init",
                )
            });
            let _family_scope =
                PerfTimingScope::start(super::super::AI_RESERVATIONS_METRIC_GROUP, timing_name);
            *slot = Some(SystemState::<T>::new(world));
            *initialized_any = true;
        }

        slot.as_mut()
            .expect("reservation validation query state should initialize")
    }

    pub fn harvest<'w, 's>(
        &'s mut self,
        world: &'w mut World,
        initialized_any: &mut bool,
    ) -> HarvestReservationValidationQueries<'w, 's> {
        Self::initialize_state(
            &mut self.harvest,
            initialized_any,
            world,
            "reservation_validation_harvest_query_state_init",
        )
        .get(world)
    }

    pub fn fauna<'w, 's>(
        &'s mut self,
        world: &'w mut World,
        initialized_any: &mut bool,
    ) -> FaunaReservationValidationQueries<'w, 's> {
        Self::initialize_state(
            &mut self.fauna,
            initialized_any,
            world,
            "reservation_validation_fauna_query_state_init",
        )
        .get(world)
    }

    pub fn inventory<'w, 's>(
        &'s mut self,
        world: &'w mut World,
        initialized_any: &mut bool,
    ) -> InventoryReservationValidationQueries<'w, 's> {
        Self::initialize_state(
            &mut self.inventory,
            initialized_any,
            world,
            "reservation_validation_inventory_query_state_init",
        )
        .get(world)
    }

    pub fn construction<'w, 's>(
        &'s mut self,
        world: &'w mut World,
        initialized_any: &mut bool,
    ) -> ConstructionReservationValidationQueries<'w, 's> {
        Self::initialize_state(
            &mut self.construction,
            initialized_any,
            world,
            "reservation_validation_construction_query_state_init",
        )
        .get(world)
    }
}

#[derive(Default)]
pub struct ReservationValidationRuleRegistry {
    handlers: HashMap<ReservationValidationRuleId, ReservationValidationDispatch>,
}

impl Resource for ReservationValidationRuleRegistry {}

impl ReservationValidationRuleRegistry {
    fn register_handler(&mut self, key: &str, handler: ReservationValidationDispatch) {
        self.handlers
            .insert(ReservationValidationRuleId::from_authored_key(key), handler);
    }

    pub fn register_harvest_rule<F>(&mut self, key: &str, handler: F)
    where
        F: for<'w, 's> Fn(&HarvestReservationValidationQueries<'w, 's>, ReservationRequest) -> bool
            + Send
            + Sync
            + 'static,
    {
        self.register_handler(
            key,
            ReservationValidationDispatch::Harvest(Arc::new(handler)),
        );
    }

    pub fn register_fauna_rule<F>(&mut self, key: &str, handler: F)
    where
        F: for<'w, 's> Fn(&FaunaReservationValidationQueries<'w, 's>, ReservationRequest) -> bool
            + Send
            + Sync
            + 'static,
    {
        self.register_handler(key, ReservationValidationDispatch::Fauna(Arc::new(handler)));
    }

    pub fn register_inventory_rule<F>(&mut self, key: &str, handler: F)
    where
        F: for<'w, 's> Fn(
                &InventoryReservationValidationQueries<'w, 's>,
                ReservationRequest,
            ) -> bool
            + Send
            + Sync
            + 'static,
    {
        self.register_handler(
            key,
            ReservationValidationDispatch::Inventory(Arc::new(handler)),
        );
    }

    pub fn register_construction_rule<F>(&mut self, key: &str, handler: F)
    where
        F: for<'w, 's> Fn(
                &ConstructionReservationValidationQueries<'w, 's>,
                ReservationRequest,
            ) -> bool
            + Send
            + Sync
            + 'static,
    {
        self.register_handler(
            key,
            ReservationValidationDispatch::Construction(Arc::new(handler)),
        );
    }

    pub fn contains(&self, rule_id: ReservationValidationRuleId) -> bool {
        self.handlers.contains_key(&rule_id)
    }

    fn dispatch(
        &self,
        rule_id: ReservationValidationRuleId,
    ) -> Option<ReservationValidationDispatch> {
        self.handlers.get(&rule_id).cloned()
    }

    pub fn vanilla() -> Self {
        let mut registry = Self::default();

        registry.register_harvest_rule("harvest_source", |queries, request| {
            queries
                .available_harvest_source_amount(request.target, request.resource)
                .is_some_and(|available| available >= request.amount)
        });
        registry.register_fauna_rule("hunt_target", |queries, request| {
            queries
                .available_hunt_target(request.target)
                .is_some_and(|available| available >= request.amount)
        });
        registry.register_inventory_rule("inventory_source", |queries, request| {
            queries
                .available_inventory_amount(
                    request.target,
                    request.resource,
                    &INVENTORY_SOURCE_RESERVATION_PURPOSES,
                )
                .is_some_and(|available| available >= request.amount)
        });
        registry.register_inventory_rule("public_storage_capacity", |queries, request| {
            queries
                .available_public_storage_capacity(request.target)
                .is_some_and(|available| available >= request.amount)
        });
        registry.register_construction_rule("construction_demand", |queries, request| {
            queries
                .outstanding_construction_demand(request.target, request.resource)
                .is_some_and(|outstanding| outstanding >= request.amount)
        });
        registry.register_construction_rule("workstation_input_demand", |queries, request| {
            queries
                .available_workstation_input_capacity(request.target)
                .is_some_and(|available| available >= request.amount)
        });
        registry.register_construction_rule("workbench_input_demand", |queries, request| {
            queries
                .available_workbench_input_demand(request.target, request.resource)
                .is_some_and(|available| available >= request.amount)
        });
        registry.register_construction_rule("recipe_input_source", |queries, request| {
            queries
                .available_workstation_input_resource(request.target, request.resource)
                .is_some_and(|available| available >= request.amount)
        });
        registry.register_construction_rule("workbench_input_source", |queries, request| {
            queries
                .available_workbench_input_resource(request.target, request.resource)
                .is_some_and(|available| available >= request.amount)
        });
        registry.register_construction_rule(
            "completed_workbench_output_source",
            |queries, request| {
                queries
                    .available_completed_workbench_output_resource(request.target, request.resource)
                    .is_some_and(|available| available >= request.amount)
            },
        );
        registry.register_construction_rule("recipe_output_capacity", |queries, request| {
            queries
                .available_workstation_output_capacity(request.target)
                .is_some_and(|available| available >= request.amount)
        });
        registry.register_construction_rule("work_order_output_capacity", |queries, request| {
            queries
                .available_work_order_output_capacity(request.target)
                .is_some_and(|available| available >= request.amount)
        });
        registry.register_construction_rule(
            "workbench_unload_output_capacity",
            |queries, request| {
                queries
                    .available_workstation_output_capacity(request.target)
                    .is_some_and(|available| available >= request.amount)
            },
        );
        registry.register_construction_rule("workstation_output_source", |queries, request| {
            queries
                .available_workstation_output_resource(request.target, request.resource)
                .is_some_and(|available| available >= request.amount)
        });

        registry
    }
}

impl ReservationValidationRules for ReservationValidationRuleRegistry {
    fn contains(&self, rule_id: ReservationValidationRuleId) -> bool {
        self.contains(rule_id)
    }
}

pub fn reservation_request_validation(
    purpose_registry: &ReservationPurposeRegistry,
    rule_registry: &ReservationValidationRuleRegistry,
    request: ReservationRequest,
) -> Option<ReservationValidationDispatch> {
    let descriptor = purpose_registry.lookup(request.purpose)?;
    if descriptor.kind != request.kind {
        return None;
    }

    rule_registry.dispatch(descriptor.validation_rule)
}
