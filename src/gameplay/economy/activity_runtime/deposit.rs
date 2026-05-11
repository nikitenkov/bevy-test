use crate::gameplay::ai::{ExecuteActivity, finish_activity_execution, reservation_purposes};
use crate::gameplay::construction::workstation::{
    WorkstationBufferEntities, WorkstationWorkbenchAssignment, WorkstationWorkbenchLifecycle,
    WorkstationWorkbenchOwner,
};
use crate::prelude::*;

use super::super::prelude::storage_access_role_ids;
use super::super::{
    ReleaseWorkerReservationsRequest, finalize_capacity_limited_delivery, finalize_worker_delivery,
    request_worker_reservation_release,
};
use super::common::{InventoryParams, WorkstationParams, require_storage_role};

pub fn observe_public_storage_deposit(
    trigger: On<ExecuteActivity<DepositToPublicStorage>>,
    mut commands: Commands,
    mut abandonment: MessageWriter<PlanAbandonment>,
    mut release_requests: MessageWriter<ReleaseWorkerReservationsRequest>,
    mut inventories: InventoryParams,
) {
    let event = &trigger.activity;
    let result = execute_public_storage_deposit_primitive(
        &mut commands,
        trigger.agent,
        event.destination,
        event.resource,
        event.amount,
        &mut inventories.citizens,
        &mut inventories.storages,
        &inventories.storage_accesses,
        &inventories.public_storage_capacities,
    );
    if result.is_ok() || matches!(result, Err(ActivityFailureReason::InvalidDestination)) {
        request_worker_reservation_release(
            &mut release_requests,
            trigger.agent,
            ReservationKind::Destination,
            event.destination,
            &[reservation_purposes::PUBLIC_STORAGE_CAPACITY],
            Some(event.resource),
        );
    }
    finish_activity_execution(&mut commands, &mut abandonment, trigger.agent, result);
}

pub fn observe_workstation_input_deposit(
    trigger: On<ExecuteActivity<DepositToWorkstationInput>>,
    mut commands: Commands,
    mut abandonment: MessageWriter<PlanAbandonment>,
    mut release_requests: MessageWriter<ReleaseWorkerReservationsRequest>,
    mut inventories: InventoryParams,
    workstations: WorkstationParams,
) {
    let event = &trigger.activity;
    let result = execute_workstation_input_deposit_primitive(
        &mut commands,
        trigger.agent,
        event.workstation,
        event.input_target,
        event.resource,
        event.amount,
        &mut inventories.citizens,
        &mut inventories.storages,
        &inventories.storage_accesses,
        &workstations.buffer_entities,
        &workstations.capacities,
        &workstations.workbench_owners,
        &workstations.workbench_states,
    );
    if result.is_ok() || matches!(result, Err(ActivityFailureReason::InvalidDestination)) {
        request_worker_reservation_release(
            &mut release_requests,
            trigger.agent,
            ReservationKind::Destination,
            event.input_target,
            &[if event.input_target == event.workstation {
                reservation_purposes::WORKSTATION_INPUT_DEMAND
            } else {
                reservation_purposes::WORKBENCH_INPUT_DEMAND
            }],
            Some(event.resource),
        );
    }
    finish_activity_execution(&mut commands, &mut abandonment, trigger.agent, result);
}

#[allow(clippy::too_many_arguments)]
pub fn execute_public_storage_deposit_primitive(
    commands: &mut Commands,
    worker: Entity,
    destination: Entity,
    resource: ResourceId,
    amount: u32,
    citizen_inventories: &mut Query<&mut Inventory, With<Citizen>>,
    storage_inventories: &mut Query<&mut Inventory, Without<Citizen>>,
    storage_accesses: &Query<&StorageAccess, Without<Citizen>>,
    public_storage_capacities: &Query<&PublicStorageCapacity>,
) -> Result<(), ActivityFailureReason> {
    let removed = {
        let mut inventory = citizen_inventories.get_mut(worker).ok();
        super::super::take_worker_inventory(inventory.as_deref_mut(), resource, amount)
    };
    if super::super::stack_amount(&removed) == 0 {
        return Err(ActivityFailureReason::MissingResource);
    }
    if require_storage_role(
        storage_accesses,
        destination,
        storage_access_role_ids::PUBLIC_STORAGE,
        ActivityFailureReason::InvalidDestination,
    )
    .is_err()
    {
        return complete_deposit_primitive(
            commands,
            worker,
            resource,
            removed,
            None,
            citizen_inventories,
        );
    }
    let Ok(mut destination_inventory) = storage_inventories.get_mut(destination) else {
        return complete_deposit_primitive(
            commands,
            worker,
            resource,
            removed,
            None,
            citizen_inventories,
        );
    };
    let remaining_capacity = public_storage_capacities
        .get(destination)
        .ok()
        .copied()
        .map_or(u32::MAX, |capacity| {
            capacity
                .0
                .saturating_sub(destination_inventory.total_amount())
        });

    finalize_capacity_limited_delivery(
        commands,
        worker,
        resource,
        removed,
        remaining_capacity,
        &mut destination_inventory,
        citizen_inventories,
    )
    .map(|_| ())
}

#[allow(clippy::too_many_arguments)]
pub fn execute_workstation_input_deposit_primitive(
    commands: &mut Commands,
    worker: Entity,
    workstation: Entity,
    input_target: Entity,
    resource: ResourceId,
    amount: u32,
    citizen_inventories: &mut Query<&mut Inventory, With<Citizen>>,
    storage_inventories: &mut Query<&mut Inventory, Without<Citizen>>,
    storage_accesses: &Query<&StorageAccess, Without<Citizen>>,
    workstation_buffer_entities: &Query<&WorkstationBufferEntities>,
    workstation_capacities: &Query<&WorkstationCapacity>,
    workbench_owners: &Query<&WorkstationWorkbenchOwner>,
    workbench_states: &Query<(
        &WorkstationWorkbenchLifecycle,
        Option<&WorkstationWorkbenchAssignment>,
    )>,
) -> Result<(), ActivityFailureReason> {
    let removed = {
        let mut inventory = citizen_inventories.get_mut(worker).ok();
        super::super::take_worker_inventory(inventory.as_deref_mut(), resource, amount)
    };
    if super::super::stack_amount(&removed) == 0 {
        return Err(ActivityFailureReason::MissingResource);
    }
    if input_target != workstation {
        if workbench_owners
            .get(input_target)
            .ok()
            .map(|owner| owner.workstation())
            != Some(workstation)
        {
            return complete_deposit_primitive(
                commands,
                worker,
                resource,
                removed,
                None,
                citizen_inventories,
            );
        }
        if require_storage_role(
            storage_accesses,
            input_target,
            storage_access_role_ids::WORKSTATION_WORKBENCH,
            ActivityFailureReason::InvalidDestination,
        )
        .is_err()
        {
            return complete_deposit_primitive(
                commands,
                worker,
                resource,
                removed,
                None,
                citizen_inventories,
            );
        }
        if !workbench_states
            .get(input_target)
            .is_ok_and(|(lifecycle, assignment)| {
                lifecycle.is_awaiting_inputs() && assignment.is_some()
            })
        {
            return complete_deposit_primitive(
                commands,
                worker,
                resource,
                removed,
                None,
                citizen_inventories,
            );
        }
        let Ok(mut workbench_inventory) = storage_inventories.get_mut(input_target) else {
            return complete_deposit_primitive(
                commands,
                worker,
                resource,
                removed,
                None,
                citizen_inventories,
            );
        };
        let result = finalize_capacity_limited_delivery(
            commands,
            worker,
            resource,
            removed,
            u32::MAX,
            &mut workbench_inventory,
            citizen_inventories,
        )
        .map(|_| ());
        if result.is_ok() {
            crate::gameplay::settlement::queue_jobs_planning_inputs_dirty_entities(
                commands,
                [workstation],
            );
        }
        return result;
    }

    let Some(capacity) = workstation_capacities.get(workstation).ok().copied() else {
        return complete_deposit_primitive(
            commands,
            worker,
            resource,
            removed,
            None,
            citizen_inventories,
        );
    };
    let Some(station_stock) = workstation_buffer_entities
        .get(workstation)
        .ok()
        .map(|buffer_entities| buffer_entities.input())
    else {
        return complete_deposit_primitive(
            commands,
            worker,
            resource,
            removed,
            None,
            citizen_inventories,
        );
    };
    if require_storage_role(
        storage_accesses,
        station_stock,
        storage_access_role_ids::WORKSTATION_INPUT_BUFFER,
        ActivityFailureReason::InvalidDestination,
    )
    .is_err()
    {
        return complete_deposit_primitive(
            commands,
            worker,
            resource,
            removed,
            None,
            citizen_inventories,
        );
    }
    let Ok(mut station_stock_inventory) = storage_inventories.get_mut(station_stock) else {
        return complete_deposit_primitive(
            commands,
            worker,
            resource,
            removed,
            None,
            citizen_inventories,
        );
    };
    let remaining_capacity = capacity
        .input_buffer_capacity
        .saturating_sub(station_stock_inventory.total_amount());

    let result = finalize_capacity_limited_delivery(
        commands,
        worker,
        resource,
        removed,
        remaining_capacity,
        &mut station_stock_inventory,
        citizen_inventories,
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

#[allow(clippy::too_many_arguments)]
pub fn complete_deposit_primitive(
    commands: &mut Commands,
    worker: Entity,
    resource: ResourceId,
    removed_stacks: Vec<InventoryStack>,
    accepted: Option<(u32, Vec<InventoryStack>)>,
    citizen_inventories: &mut Query<&mut Inventory, With<Citizen>>,
) -> Result<(), ActivityFailureReason> {
    finalize_worker_delivery(
        commands,
        worker,
        resource,
        removed_stacks,
        accepted,
        citizen_inventories,
    )
    .map(|_| ())
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::gameplay::construction::workstation::{
        UnattendedRecipeProcess, WorkstationWorkbenchAssignment, WorkstationWorkbenchLifecycle,
    };
    use crate::gameplay::economy::{authored_storage_access, storage_access_role_ids, test_id};

    #[test]
    fn public_storage_deposit_reports_missing_resource_when_worker_is_empty() {
        let mut world = World::new();
        let worker = world.spawn((Citizen, StorageAccess::InTransit)).id();
        let destination = world
            .spawn((
                Inventory::default(),
                authored_storage_access(storage_access_role_ids::PUBLIC_STORAGE),
                PublicStorageCapacity(4),
            ))
            .id();

        let mut state: SystemState<(
            Commands,
            Query<&mut Inventory, With<Citizen>>,
            Query<&mut Inventory, Without<Citizen>>,
            Query<&StorageAccess, Without<Citizen>>,
            Query<&PublicStorageCapacity>,
        )> = SystemState::new(&mut world);
        let result = {
            let (mut commands, mut citizen_invs, mut storage_invs, storage_accesses, capacities) =
                state.get_mut(&mut world);
            execute_public_storage_deposit_primitive(
                &mut commands,
                worker,
                destination,
                test_id("sticks"),
                2,
                &mut citizen_invs,
                &mut storage_invs,
                &storage_accesses,
                &capacities,
            )
        };
        state.apply(&mut world);

        assert_eq!(result, Err(ActivityFailureReason::MissingResource));
        assert_eq!(
            world
                .entity(destination)
                .get::<Inventory>()
                .expect("destination should keep its inventory")
                .total_amount(),
            0
        );
    }

    #[test]
    fn public_storage_deposit_rejects_zero_capacity_destinations() {
        let mut world = World::new();
        let worker = world
            .spawn((
                Citizen,
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 4);
                    inventory
                },
                StorageAccess::InTransit,
            ))
            .id();
        let destination = world
            .spawn((
                Inventory::default(),
                authored_storage_access(storage_access_role_ids::PUBLIC_STORAGE),
                PublicStorageCapacity(0),
            ))
            .id();

        let mut state: SystemState<(
            Commands,
            Query<&mut Inventory, With<Citizen>>,
            Query<&mut Inventory, Without<Citizen>>,
            Query<&StorageAccess, Without<Citizen>>,
            Query<&PublicStorageCapacity>,
        )> = SystemState::new(&mut world);
        let result = {
            let (mut commands, mut citizen_invs, mut storage_invs, storage_accesses, capacities) =
                state.get_mut(&mut world);
            execute_public_storage_deposit_primitive(
                &mut commands,
                worker,
                destination,
                test_id("sticks"),
                4,
                &mut citizen_invs,
                &mut storage_invs,
                &storage_accesses,
                &capacities,
            )
        };
        state.apply(&mut world);
        super::super::common::apply_pending_carry_request(&mut world, worker);

        assert_eq!(result, Err(ActivityFailureReason::InvalidDestination));
        assert_eq!(
            world
                .entity(worker)
                .get::<Inventory>()
                .expect("worker should keep the rejected inventory")
                .amount(test_id("sticks")),
            4
        );
        assert_eq!(
            world
                .entity(destination)
                .get::<Inventory>()
                .expect("destination should stay empty")
                .total_amount(),
            0
        );
    }

    #[test]
    fn public_storage_deposit_keeps_leftovers_on_worker_after_partial_accept() {
        let mut world = World::new();
        let worker = world
            .spawn((
                Citizen,
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 4);
                    inventory
                },
                StorageAccess::InTransit,
                SuppressPublicStorageHaulJobs,
            ))
            .id();
        let destination = world
            .spawn((
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("berries"), 3);
                    inventory
                },
                authored_storage_access(storage_access_role_ids::PUBLIC_STORAGE),
                PublicStorageCapacity(5),
            ))
            .id();

        let mut state: SystemState<(
            Commands,
            Query<&mut Inventory, With<Citizen>>,
            Query<&mut Inventory, Without<Citizen>>,
            Query<&StorageAccess, Without<Citizen>>,
            Query<&PublicStorageCapacity>,
        )> = SystemState::new(&mut world);
        let result = {
            let (mut commands, mut citizen_invs, mut storage_invs, storage_accesses, capacities) =
                state.get_mut(&mut world);
            execute_public_storage_deposit_primitive(
                &mut commands,
                worker,
                destination,
                test_id("sticks"),
                4,
                &mut citizen_invs,
                &mut storage_invs,
                &storage_accesses,
                &capacities,
            )
        };
        state.apply(&mut world);
        super::super::common::apply_pending_carry_request(&mut world, worker);

        assert_eq!(result, Ok(()));
        assert_eq!(
            world
                .entity(destination)
                .get::<Inventory>()
                .expect("destination should receive accepted stacks")
                .amount(test_id("sticks")),
            2
        );
        assert_eq!(
            world
                .entity(worker)
                .get::<Inventory>()
                .expect("worker should keep leftover stacks")
                .amount(test_id("sticks")),
            2
        );
        let worker_ref = world.entity(worker);
        assert!(worker_ref.contains::<NeedsPublicStorageHauling>());
        assert!(!worker_ref.contains::<SuppressPublicStorageHaulJobs>());
        assert_eq!(
            worker_ref.get::<StorageAccess>(),
            Some(&authored_storage_access(
                storage_access_role_ids::WORKER_CARRY
            ))
        );
    }

    #[test]
    fn workstation_input_deposit_reports_missing_resource_when_worker_is_empty() {
        let mut world = World::new();
        let worker = world.spawn((Citizen, StorageAccess::InTransit)).id();
        let station_stock = world
            .spawn((
                Inventory::default(),
                authored_storage_access(storage_access_role_ids::WORKSTATION_INPUT_BUFFER),
            ))
            .id();
        let output_buffer = world.spawn_empty().id();
        let workstation = world
            .spawn((
                WorkstationBufferEntities::new(station_stock, output_buffer),
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 4,
                    output_buffer_capacity: 4,
                },
            ))
            .id();

        let mut state: SystemState<(
            Commands,
            Query<&mut Inventory, With<Citizen>>,
            Query<&mut Inventory, Without<Citizen>>,
            Query<&StorageAccess, Without<Citizen>>,
            Query<&WorkstationBufferEntities>,
            Query<&WorkstationCapacity>,
            Query<&WorkstationWorkbenchOwner>,
            Query<(
                &WorkstationWorkbenchLifecycle,
                Option<&WorkstationWorkbenchAssignment>,
            )>,
        )> = SystemState::new(&mut world);
        let result = {
            let (
                mut commands,
                mut citizen_invs,
                mut storage_invs,
                storage_accesses,
                buffer_entities,
                capacities,
                workbench_owners,
                workbench_states,
            ) = state.get_mut(&mut world);
            execute_workstation_input_deposit_primitive(
                &mut commands,
                worker,
                workstation,
                workstation,
                test_id("sticks"),
                2,
                &mut citizen_invs,
                &mut storage_invs,
                &storage_accesses,
                &buffer_entities,
                &capacities,
                &workbench_owners,
                &workbench_states,
            )
        };
        state.apply(&mut world);

        assert_eq!(result, Err(ActivityFailureReason::MissingResource));
        assert_eq!(
            world
                .entity(station_stock)
                .get::<Inventory>()
                .expect("station stock should stay empty")
                .total_amount(),
            0
        );
    }

    #[test]
    fn workstation_deadlock_baseline_rejects_stone_delivery_into_full_input_buffer() {
        let mut world = World::new();
        let worker = world
            .spawn((
                Citizen,
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("stone"), 1);
                    inventory
                },
                StorageAccess::InTransit,
            ))
            .id();
        let station_stock = world
            .spawn((
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 1);
                    inventory
                },
                authored_storage_access(storage_access_role_ids::WORKSTATION_INPUT_BUFFER),
            ))
            .id();
        let output_buffer = world.spawn_empty().id();
        let workstation = world
            .spawn((
                WorkstationBufferEntities::new(station_stock, output_buffer),
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 1,
                    output_buffer_capacity: 4,
                },
            ))
            .id();

        let mut state: SystemState<(
            Commands,
            Query<&mut Inventory, With<Citizen>>,
            Query<&mut Inventory, Without<Citizen>>,
            Query<&StorageAccess, Without<Citizen>>,
            Query<&WorkstationBufferEntities>,
            Query<&WorkstationCapacity>,
            Query<&WorkstationWorkbenchOwner>,
            Query<(
                &WorkstationWorkbenchLifecycle,
                Option<&WorkstationWorkbenchAssignment>,
            )>,
        )> = SystemState::new(&mut world);
        let result = {
            let (
                mut commands,
                mut citizen_invs,
                mut storage_invs,
                storage_accesses,
                buffer_entities,
                capacities,
                workbench_owners,
                workbench_states,
            ) = state.get_mut(&mut world);
            execute_workstation_input_deposit_primitive(
                &mut commands,
                worker,
                workstation,
                workstation,
                test_id("stone"),
                1,
                &mut citizen_invs,
                &mut storage_invs,
                &storage_accesses,
                &buffer_entities,
                &capacities,
                &workbench_owners,
                &workbench_states,
            )
        };
        state.apply(&mut world);
        super::super::common::apply_pending_carry_request(&mut world, worker);

        assert_eq!(result, Err(ActivityFailureReason::InvalidDestination));
        assert_eq!(
            world
                .entity(station_stock)
                .get::<Inventory>()
                .expect("full station stock should keep the pre-staged sticks")
                .amount(test_id("sticks")),
            1
        );
        assert_eq!(
            world
                .entity(station_stock)
                .get::<Inventory>()
                .expect("full station stock should reject the incoming stone")
                .amount(test_id("stone")),
            0
        );
        assert_eq!(
            world
                .entity(worker)
                .get::<Inventory>()
                .expect("worker should keep the rejected stone for recovery")
                .amount(test_id("stone")),
            1
        );
    }

    #[test]
    fn workstation_input_deposit_rejects_invalid_destination_buffer() {
        let mut world = World::new();
        let worker = world
            .spawn((
                Citizen,
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 2);
                    inventory
                },
                StorageAccess::InTransit,
            ))
            .id();
        let station_stock = world
            .spawn((
                Inventory::default(),
                authored_storage_access(storage_access_role_ids::PUBLIC_STORAGE),
            ))
            .id();
        let output_buffer = world.spawn_empty().id();
        let workstation = world
            .spawn((
                WorkstationBufferEntities::new(station_stock, output_buffer),
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 4,
                    output_buffer_capacity: 4,
                },
            ))
            .id();

        let mut state: SystemState<(
            Commands,
            Query<&mut Inventory, With<Citizen>>,
            Query<&mut Inventory, Without<Citizen>>,
            Query<&StorageAccess, Without<Citizen>>,
            Query<&WorkstationBufferEntities>,
            Query<&WorkstationCapacity>,
            Query<&WorkstationWorkbenchOwner>,
            Query<(
                &WorkstationWorkbenchLifecycle,
                Option<&WorkstationWorkbenchAssignment>,
            )>,
        )> = SystemState::new(&mut world);
        let result = {
            let (
                mut commands,
                mut citizen_invs,
                mut storage_invs,
                storage_accesses,
                buffer_entities,
                capacities,
                workbench_owners,
                workbench_states,
            ) = state.get_mut(&mut world);
            execute_workstation_input_deposit_primitive(
                &mut commands,
                worker,
                workstation,
                workstation,
                test_id("sticks"),
                2,
                &mut citizen_invs,
                &mut storage_invs,
                &storage_accesses,
                &buffer_entities,
                &capacities,
                &workbench_owners,
                &workbench_states,
            )
        };
        state.apply(&mut world);
        super::super::common::apply_pending_carry_request(&mut world, worker);

        assert_eq!(result, Err(ActivityFailureReason::InvalidDestination));
        assert_eq!(
            world
                .entity(worker)
                .get::<Inventory>()
                .expect("worker should keep rejected stacks")
                .amount(test_id("sticks")),
            2
        );
        assert_eq!(
            world
                .entity(station_stock)
                .get::<Inventory>()
                .expect("station stock should stay empty")
                .total_amount(),
            0
        );
    }

    #[test]
    fn workstation_input_deposit_delivers_into_workbench_targets_that_accept_inputs() {
        let mut world = World::new();
        let worker = world
            .spawn((
                Citizen,
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("raw_fish"), 1);
                    inventory
                },
                StorageAccess::InTransit,
                NeedsPublicStorageHauling,
            ))
            .id();
        let station_stock = world
            .spawn((
                Inventory::default(),
                authored_storage_access(storage_access_role_ids::WORKSTATION_INPUT_BUFFER),
            ))
            .id();
        let output_buffer = world.spawn_empty().id();
        let workstation = world
            .spawn((
                WorkstationBufferEntities::new(station_stock, output_buffer),
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 4,
                    output_buffer_capacity: 4,
                },
            ))
            .id();
        let workbench = world
            .spawn((
                Inventory::default(),
                authored_storage_access(storage_access_role_ids::WORKSTATION_WORKBENCH),
                WorkstationWorkbenchOwner(workstation),
                WorkstationWorkbenchLifecycle::AwaitingInputs,
                WorkstationWorkbenchAssignment { recipe: DRY_FISH },
            ))
            .id();

        let mut state: SystemState<(
            Commands,
            Query<&mut Inventory, With<Citizen>>,
            Query<&mut Inventory, Without<Citizen>>,
            Query<&StorageAccess, Without<Citizen>>,
            Query<&WorkstationBufferEntities>,
            Query<&WorkstationCapacity>,
            Query<&WorkstationWorkbenchOwner>,
            Query<(
                &WorkstationWorkbenchLifecycle,
                Option<&WorkstationWorkbenchAssignment>,
            )>,
        )> = SystemState::new(&mut world);
        let result = {
            let (
                mut commands,
                mut citizen_invs,
                mut storage_invs,
                storage_accesses,
                buffer_entities,
                capacities,
                workbench_owners,
                workbench_states,
            ) = state.get_mut(&mut world);
            execute_workstation_input_deposit_primitive(
                &mut commands,
                worker,
                workstation,
                workbench,
                test_id("raw_fish"),
                1,
                &mut citizen_invs,
                &mut storage_invs,
                &storage_accesses,
                &buffer_entities,
                &capacities,
                &workbench_owners,
                &workbench_states,
            )
        };
        state.apply(&mut world);
        super::super::common::apply_pending_carry_request(&mut world, worker);

        assert_eq!(result, Ok(()));
        assert_eq!(
            world
                .entity(workbench)
                .get::<Inventory>()
                .expect("awaiting workbench should receive recovery input")
                .amount(test_id("raw_fish")),
            1
        );
        assert_eq!(
            world
                .entity(station_stock)
                .get::<Inventory>()
                .expect("station stock should stay untouched when workbench delivery succeeds")
                .amount(test_id("raw_fish")),
            0
        );
        let worker_ref = world.entity(worker);
        assert!(
            worker_ref
                .get::<Inventory>()
                .is_none_or(Inventory::is_empty)
        );
        assert!(!worker_ref.contains::<NeedsPublicStorageHauling>());
    }

    #[test]
    fn workstation_input_deposit_rejects_workbench_targets_that_no_longer_accept_inputs() {
        let mut world = World::new();
        let worker = world
            .spawn((
                Citizen,
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("raw_fish"), 1);
                    inventory
                },
                StorageAccess::InTransit,
            ))
            .id();
        let station_stock = world
            .spawn((
                Inventory::default(),
                authored_storage_access(storage_access_role_ids::WORKSTATION_INPUT_BUFFER),
            ))
            .id();
        let output_buffer = world.spawn_empty().id();
        let workstation = world
            .spawn((
                WorkstationBufferEntities::new(station_stock, output_buffer),
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 4,
                    output_buffer_capacity: 4,
                },
            ))
            .id();
        let workbench = world
            .spawn((
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("raw_fish"), 1);
                    inventory
                },
                authored_storage_access(storage_access_role_ids::WORKSTATION_WORKBENCH),
                WorkstationWorkbenchOwner(workstation),
                WorkstationWorkbenchLifecycle::PassiveProcessing,
                WorkstationWorkbenchAssignment { recipe: DRY_FISH },
                UnattendedRecipeProcess::from_duration(
                    DRY_FISH,
                    GameTimeDuration::from_hours(12),
                    vec![ResourceAmount::new(test_id("dried_fish"), 1)],
                ),
            ))
            .id();

        let mut state: SystemState<(
            Commands,
            Query<&mut Inventory, With<Citizen>>,
            Query<&mut Inventory, Without<Citizen>>,
            Query<&StorageAccess, Without<Citizen>>,
            Query<&WorkstationBufferEntities>,
            Query<&WorkstationCapacity>,
            Query<&WorkstationWorkbenchOwner>,
            Query<(
                &WorkstationWorkbenchLifecycle,
                Option<&WorkstationWorkbenchAssignment>,
            )>,
        )> = SystemState::new(&mut world);
        let result = {
            let (
                mut commands,
                mut citizen_invs,
                mut storage_invs,
                storage_accesses,
                buffer_entities,
                capacities,
                workbench_owners,
                workbench_states,
            ) = state.get_mut(&mut world);
            execute_workstation_input_deposit_primitive(
                &mut commands,
                worker,
                workstation,
                workbench,
                test_id("raw_fish"),
                1,
                &mut citizen_invs,
                &mut storage_invs,
                &storage_accesses,
                &buffer_entities,
                &capacities,
                &workbench_owners,
                &workbench_states,
            )
        };
        state.apply(&mut world);
        super::super::common::apply_pending_carry_request(&mut world, worker);

        assert_eq!(result, Err(ActivityFailureReason::InvalidDestination));
        assert_eq!(
            world
                .entity(worker)
                .get::<Inventory>()
                .expect("worker should keep rejected stacks")
                .amount(test_id("raw_fish")),
            1
        );
        assert_eq!(
            world
                .entity(workbench)
                .get::<Inventory>()
                .expect("processing workbench should reject recovery delivery")
                .amount(test_id("raw_fish")),
            1
        );
    }

    #[test]
    fn workstation_input_deposit_uses_transfer_executor_for_successful_delivery() {
        let mut world = World::new();
        let worker = world
            .spawn((
                Citizen,
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 2);
                    inventory
                },
                StorageAccess::InTransit,
                NeedsPublicStorageHauling,
            ))
            .id();
        let station_stock = world
            .spawn((
                Inventory::default(),
                authored_storage_access(storage_access_role_ids::WORKSTATION_INPUT_BUFFER),
            ))
            .id();
        let output_buffer = world.spawn_empty().id();
        let workstation = world
            .spawn((
                WorkstationBufferEntities::new(station_stock, output_buffer),
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 4,
                    output_buffer_capacity: 4,
                },
            ))
            .id();

        let mut state: SystemState<(
            Commands,
            Query<&mut Inventory, With<Citizen>>,
            Query<&mut Inventory, Without<Citizen>>,
            Query<&StorageAccess, Without<Citizen>>,
            Query<&WorkstationBufferEntities>,
            Query<&WorkstationCapacity>,
            Query<&WorkstationWorkbenchOwner>,
            Query<(
                &WorkstationWorkbenchLifecycle,
                Option<&WorkstationWorkbenchAssignment>,
            )>,
        )> = SystemState::new(&mut world);
        let result = {
            let (
                mut commands,
                mut citizen_invs,
                mut storage_invs,
                storage_accesses,
                buffer_entities,
                capacities,
                workbench_owners,
                workbench_states,
            ) = state.get_mut(&mut world);
            execute_workstation_input_deposit_primitive(
                &mut commands,
                worker,
                workstation,
                workstation,
                test_id("sticks"),
                2,
                &mut citizen_invs,
                &mut storage_invs,
                &storage_accesses,
                &buffer_entities,
                &capacities,
                &workbench_owners,
                &workbench_states,
            )
        };
        state.apply(&mut world);
        super::super::common::apply_pending_carry_request(&mut world, worker);

        assert_eq!(result, Ok(()));
        assert_eq!(
            world
                .entity(station_stock)
                .get::<Inventory>()
                .expect("station stock should receive delivered stacks")
                .amount(test_id("sticks")),
            2
        );
        let worker_ref = world.entity(worker);
        assert!(!worker_ref.contains::<Inventory>());
        assert!(!worker_ref.contains::<StorageAccess>());
        assert!(!worker_ref.contains::<NeedsPublicStorageHauling>());
    }
}
