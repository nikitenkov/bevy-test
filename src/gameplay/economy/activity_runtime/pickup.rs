use crate::gameplay::ai::{ExecuteActivity, finish_activity_execution, reservation_purposes};
use crate::gameplay::construction::workstation::WorkstationBufferEntities;
use crate::prelude::*;

use super::super::prelude::storage_access_role_ids;
use super::super::{
    ReleaseWorkerReservationsRequest, finalize_worker_pickup, request_worker_reservation_release,
};
use super::common::{InventoryParams, WorkstationParams, require_storage_role};

pub fn observe_inventory_pickup(
    trigger: On<ExecuteActivity<PickUpFromInventory>>,
    mut commands: Commands,
    mut abandonment: MessageWriter<PlanAbandonment>,
    mut release_requests: MessageWriter<ReleaseWorkerReservationsRequest>,
    mut inventories: InventoryParams,
) {
    let event = &trigger.activity;
    let result = execute_inventory_pickup_primitive(
        &mut commands,
        trigger.agent,
        event.source,
        event.resource,
        event.amount,
        &mut inventories,
    );
    if result.is_ok() {
        request_worker_reservation_release(
            &mut release_requests,
            trigger.agent,
            ReservationKind::Source,
            event.source,
            &[
                reservation_purposes::PUBLIC_STORAGE_SOURCE,
                reservation_purposes::FOOD_SOURCE,
                reservation_purposes::SEED_SOURCE,
            ],
            Some(event.resource),
        );
    }
    finish_activity_execution(&mut commands, &mut abandonment, trigger.agent, result);
}

pub fn observe_workstation_output_pickup(
    trigger: On<ExecuteActivity<PickUpFromWorkstationOutput>>,
    mut commands: Commands,
    mut abandonment: MessageWriter<PlanAbandonment>,
    mut release_requests: MessageWriter<ReleaseWorkerReservationsRequest>,
    mut inventories: InventoryParams,
    workstations: WorkstationParams,
) {
    let event = &trigger.activity;
    let result = execute_workstation_output_pickup_primitive(
        &mut commands,
        trigger.agent,
        event.workstation,
        event.resource,
        event.amount,
        &mut inventories,
        &workstations,
    );
    if result.is_ok()
        && workstations
            .buffer_entities
            .get(event.workstation)
            .map(WorkstationBufferEntities::output)
            .is_ok()
    {
        request_worker_reservation_release(
            &mut release_requests,
            trigger.agent,
            ReservationKind::Source,
            event.workstation,
            &[reservation_purposes::WORKSTATION_OUTPUT_SOURCE],
            Some(event.resource),
        );
    }
    finish_activity_execution(&mut commands, &mut abandonment, trigger.agent, result);
}

pub fn execute_inventory_pickup_primitive(
    commands: &mut Commands,
    worker: Entity,
    source: Entity,
    resource: ResourceId,
    amount: u32,
    inventories: &mut InventoryParams<'_, '_>,
) -> Result<(), ActivityFailureReason> {
    require_storage_role(
        &inventories.storage_accesses,
        source,
        storage_access_role_ids::PUBLIC_STORAGE,
        ActivityFailureReason::InvalidSource,
    )?;
    let removed = {
        let mut inventory = inventories
            .storages
            .get_mut(source)
            .map_err(|_| ActivityFailureReason::InvalidSource)?;
        super::super::take_inventory_resource(&mut inventory, resource, amount)
    };
    finalize_worker_pickup(
        commands,
        worker,
        resource,
        removed,
        &mut inventories.citizens,
    )
    .map(|_| ())
}

pub fn execute_workstation_output_pickup_primitive(
    commands: &mut Commands,
    worker: Entity,
    workstation: Entity,
    resource: ResourceId,
    amount: u32,
    inventories: &mut InventoryParams<'_, '_>,
    workstations: &WorkstationParams<'_, '_>,
) -> Result<(), ActivityFailureReason> {
    let output_buffer = workstations
        .buffer_entities
        .get(workstation)
        .map(WorkstationBufferEntities::output)
        .map_err(|_| ActivityFailureReason::InvalidSource)?;
    require_storage_role(
        &inventories.storage_accesses,
        output_buffer,
        storage_access_role_ids::WORKSTATION_OUTPUT_BUFFER,
        ActivityFailureReason::InvalidSource,
    )?;
    let removed = {
        let mut output_inventory = inventories
            .storages
            .get_mut(output_buffer)
            .map_err(|_| ActivityFailureReason::InvalidSource)?;
        super::super::take_workstation_output_resource(&mut output_inventory, resource, amount)
    };
    let result = finalize_worker_pickup(
        commands,
        worker,
        resource,
        removed,
        &mut inventories.citizens,
    )
    .map(|_| ());
    if result.is_ok() {
        crate::gameplay::settlement::queue_jobs_planning_inputs_dirty_entities(
            commands,
            [workstation],
        );
    }
    result
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::gameplay::construction::workstation::WorkstationBufferEntities;
    use crate::gameplay::economy::{authored_storage_access, storage_access_role_ids, test_id};

    #[test]
    fn inventory_pickup_rejects_non_public_sources() {
        let mut world = World::new();
        let worker = world.spawn(Citizen).id();
        let source = world
            .spawn((
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 3);
                    inventory
                },
                StorageAccess::Restricted,
            ))
            .id();

        let mut state: SystemState<(Commands, InventoryParams)> = SystemState::new(&mut world);
        let result = {
            let (mut commands, mut inventories) = state.get_mut(&mut world);
            execute_inventory_pickup_primitive(
                &mut commands,
                worker,
                source,
                test_id("sticks"),
                2,
                &mut inventories,
            )
        };
        state.apply(&mut world);

        assert_eq!(result, Err(ActivityFailureReason::InvalidSource));
        assert_eq!(
            world
                .entity(source)
                .get::<Inventory>()
                .expect("source should keep its inventory")
                .amount(test_id("sticks")),
            3
        );
        assert!(world.entity(worker).get::<Inventory>().is_none());
    }

    #[test]
    fn inventory_pickup_reports_missing_resource_when_source_is_empty() {
        let mut world = World::new();
        let worker = world.spawn(Citizen).id();
        let source = world
            .spawn((
                Inventory::default(),
                authored_storage_access(storage_access_role_ids::PUBLIC_STORAGE),
            ))
            .id();

        let mut state: SystemState<(Commands, InventoryParams)> = SystemState::new(&mut world);
        let result = {
            let (mut commands, mut inventories) = state.get_mut(&mut world);
            execute_inventory_pickup_primitive(
                &mut commands,
                worker,
                source,
                test_id("sticks"),
                2,
                &mut inventories,
            )
        };
        state.apply(&mut world);

        assert_eq!(result, Err(ActivityFailureReason::MissingResource));
        assert!(world.entity(worker).get::<Inventory>().is_none());
    }

    #[test]
    fn inventory_pickup_moves_goods_into_worker_carry() {
        let mut world = World::new();
        let worker = world.spawn(Citizen).id();
        let source = world
            .spawn((
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 3);
                    inventory
                },
                authored_storage_access(storage_access_role_ids::PUBLIC_STORAGE),
            ))
            .id();

        let mut state: SystemState<(Commands, InventoryParams)> = SystemState::new(&mut world);
        let result = {
            let (mut commands, mut inventories) = state.get_mut(&mut world);
            execute_inventory_pickup_primitive(
                &mut commands,
                worker,
                source,
                test_id("sticks"),
                2,
                &mut inventories,
            )
        };
        state.apply(&mut world);
        super::super::common::apply_pending_carry_request(&mut world, worker);

        assert_eq!(result, Ok(()));
        assert_eq!(
            world
                .entity(source)
                .get::<Inventory>()
                .expect("source should keep its inventory")
                .amount(test_id("sticks")),
            1
        );
        assert_eq!(
            world
                .entity(worker)
                .get::<Inventory>()
                .expect("worker should carry the picked up stack")
                .amount(test_id("sticks")),
            2
        );
        assert_eq!(
            world.entity(worker).get::<StorageAccess>(),
            Some(&authored_storage_access(
                storage_access_role_ids::WORKER_CARRY
            ))
        );
    }

    #[test]
    fn workstation_output_pickup_rejects_invalid_output_roles() {
        let mut world = World::new();
        let worker = world.spawn(Citizen).id();
        let station_stock = world.spawn_empty().id();
        let output_buffer = world
            .spawn((
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 3);
                    inventory
                },
                authored_storage_access(storage_access_role_ids::PUBLIC_STORAGE),
            ))
            .id();
        let workstation = world
            .spawn(WorkstationBufferEntities::new(station_stock, output_buffer))
            .id();

        let mut state: SystemState<(Commands, InventoryParams, WorkstationParams)> =
            SystemState::new(&mut world);
        let result = {
            let (mut commands, mut inventories, workstations) = state.get_mut(&mut world);
            execute_workstation_output_pickup_primitive(
                &mut commands,
                worker,
                workstation,
                test_id("sticks"),
                2,
                &mut inventories,
                &workstations,
            )
        };
        state.apply(&mut world);

        assert_eq!(result, Err(ActivityFailureReason::InvalidSource));
        assert_eq!(
            world
                .entity(output_buffer)
                .get::<Inventory>()
                .expect("output buffer should keep its inventory")
                .amount(test_id("sticks")),
            3
        );
        assert!(world.entity(worker).get::<Inventory>().is_none());
    }

    #[test]
    fn workstation_output_pickup_reports_missing_resource_when_output_buffer_is_empty() {
        let mut world = World::new();
        let worker = world.spawn(Citizen).id();
        let station_stock = world.spawn_empty().id();
        let output_buffer = world
            .spawn((
                Inventory::default(),
                authored_storage_access(storage_access_role_ids::WORKSTATION_OUTPUT_BUFFER),
            ))
            .id();
        let workstation = world
            .spawn(WorkstationBufferEntities::new(station_stock, output_buffer))
            .id();

        let mut state: SystemState<(Commands, InventoryParams, WorkstationParams)> =
            SystemState::new(&mut world);
        let result = {
            let (mut commands, mut inventories, workstations) = state.get_mut(&mut world);
            execute_workstation_output_pickup_primitive(
                &mut commands,
                worker,
                workstation,
                test_id("sticks"),
                2,
                &mut inventories,
                &workstations,
            )
        };
        state.apply(&mut world);

        assert_eq!(result, Err(ActivityFailureReason::MissingResource));
        assert!(world.entity(worker).get::<Inventory>().is_none());
    }

    #[test]
    fn workstation_output_pickup_moves_goods_into_worker_carry() {
        let mut world = World::new();
        let worker = world.spawn(Citizen).id();
        let station_stock = world.spawn_empty().id();
        let output_buffer = world
            .spawn((
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 3);
                    inventory
                },
                authored_storage_access(storage_access_role_ids::WORKSTATION_OUTPUT_BUFFER),
            ))
            .id();
        let workstation = world
            .spawn(WorkstationBufferEntities::new(station_stock, output_buffer))
            .id();

        let mut state: SystemState<(Commands, InventoryParams, WorkstationParams)> =
            SystemState::new(&mut world);
        let result = {
            let (mut commands, mut inventories, workstations) = state.get_mut(&mut world);
            execute_workstation_output_pickup_primitive(
                &mut commands,
                worker,
                workstation,
                test_id("sticks"),
                2,
                &mut inventories,
                &workstations,
            )
        };
        state.apply(&mut world);
        super::super::common::apply_pending_carry_request(&mut world, worker);

        assert_eq!(result, Ok(()));
        assert_eq!(
            world
                .entity(output_buffer)
                .get::<Inventory>()
                .expect("output buffer should keep its inventory")
                .amount(test_id("sticks")),
            1
        );
        assert_eq!(
            world
                .entity(worker)
                .get::<Inventory>()
                .expect("worker should carry the picked up stack")
                .amount(test_id("sticks")),
            2
        );
        assert_eq!(
            world.entity(worker).get::<StorageAccess>(),
            Some(&authored_storage_access(
                storage_access_role_ids::WORKER_CARRY
            ))
        );
    }
}
