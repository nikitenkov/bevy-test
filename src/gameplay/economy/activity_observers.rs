pub use super::activity_runtime::{
    complete_deposit_primitive, execute_harvest_primitive,
    execute_public_storage_deposit_primitive, execute_workstation_input_deposit_primitive,
    require_storage_role,
};

#[cfg(test)]
pub use super::activity_runtime::{
    HarvestExecution, InventoryParams, WorkstationParams, execute_inventory_pickup_primitive,
    execute_workstation_output_pickup_primitive, request_harvest_reservation_release,
};

#[cfg(test)]
mod tests {

    use super::*;
    use crate::gameplay::ai::queries::SpatialEntityQuery;
    use crate::gameplay::construction::workstation::{
        WorkstationBufferEntities, WorkstationWorkbenchAssignment, WorkstationWorkbenchLifecycle,
        WorkstationWorkbenchOwner,
    };
    use crate::gameplay::economy::{
        apply_worker_carry_state_request, authored_storage_access, storage_access_role_ids,
        test_economy_tuning, test_id, test_resource_catalog,
    };
    use crate::prelude::*;

    fn apply_pending_carry_request(world: &mut World, worker: Entity) {
        let Some(request) = world.get::<UpdateWorkerCarryStateRequest>(worker).copied() else {
            return;
        };
        apply_worker_carry_state_request(world, request);
        world
            .entity_mut(worker)
            .remove::<UpdateWorkerCarryStateRequest>();
    }

    fn execute_harvest_for_test(
        world: &mut World,
        worker: Entity,
        source: Entity,
        resource: ResourceId,
        amount: u32,
        current_time: GameTime,
    ) -> Result<HarvestExecution, ActivityFailureReason> {
        let config = GameTimeConfig::default();
        let catalog = test_resource_catalog();
        let tuning = test_economy_tuning();
        let mut state: SystemState<(
            Commands,
            Query<&mut Inventory, With<Citizen>>,
            Query<&mut ResourceNodeStock>,
            Query<(), With<HarvestFacet>>,
            Query<&HarvestFacets>,
            Query<(), With<ResourceNode>>,
            Query<SpatialEntityQuery>,
        )> = SystemState::new(world);
        let result = {
            let (
                mut commands,
                mut citizen_invs,
                mut stocks,
                facet_markers,
                facets_list,
                node_markers,
                spatial,
            ) = state.get_mut(world);
            execute_harvest_primitive(
                &mut commands,
                worker,
                source,
                resource,
                amount,
                current_time,
                &config,
                &catalog,
                &tuning,
                &mut citizen_invs,
                &mut stocks,
                &facet_markers,
                &facets_list,
                &node_markers,
                &spatial,
            )
        };
        state.apply(world);
        apply_pending_carry_request(world, worker);
        result
    }

    fn drain_release_requests(world: &mut World) -> Vec<ReleaseWorkerReservationsRequest> {
        world
            .resource_mut::<Messages<ReleaseWorkerReservationsRequest>>()
            .drain()
            .collect()
    }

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
                .unwrap()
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
    fn inventory_pickup_uses_transfer_executor_to_move_goods_into_worker_carry() {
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
        apply_pending_carry_request(&mut world, worker);

        assert_eq!(result, Ok(()));
        assert_eq!(
            world
                .entity(source)
                .get::<Inventory>()
                .unwrap()
                .amount(test_id("sticks")),
            1
        );
        assert_eq!(
            world
                .entity(worker)
                .get::<Inventory>()
                .unwrap()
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
    fn workstation_output_pickup_rejects_invalid_workstation_sources() {
        let mut world = World::new();
        let worker = world.spawn(Citizen).id();
        let workstation = world.spawn_empty().id();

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
    fn workstation_output_pickup_uses_transfer_executor_to_move_goods_into_worker_carry() {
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
        apply_pending_carry_request(&mut world, worker);

        assert_eq!(result, Ok(()));
        assert_eq!(
            world
                .entity(output_buffer)
                .get::<Inventory>()
                .unwrap()
                .amount(test_id("sticks")),
            1
        );
        assert_eq!(
            world
                .entity(worker)
                .get::<Inventory>()
                .unwrap()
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
        apply_pending_carry_request(&mut world, worker);

        assert_eq!(result, Err(ActivityFailureReason::InvalidDestination));
        assert_eq!(
            world
                .entity(worker)
                .get::<Inventory>()
                .unwrap()
                .amount(test_id("sticks")),
            4
        );
        assert_eq!(
            world
                .entity(destination)
                .get::<Inventory>()
                .unwrap()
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
        apply_pending_carry_request(&mut world, worker);

        assert_eq!(result, Ok(()));
        assert_eq!(
            world
                .entity(destination)
                .get::<Inventory>()
                .unwrap()
                .amount(test_id("sticks")),
            2
        );
        assert_eq!(
            world
                .entity(worker)
                .get::<Inventory>()
                .unwrap()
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
    fn workstation_input_deposit_rejects_missing_workstation_capacity() {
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
                authored_storage_access(storage_access_role_ids::WORKSTATION_INPUT_BUFFER),
            ))
            .id();
        let output_buffer = world.spawn_empty().id();
        let workstation = world
            .spawn(WorkstationBufferEntities::new(station_stock, output_buffer))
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
        apply_pending_carry_request(&mut world, worker);

        assert_eq!(result, Err(ActivityFailureReason::InvalidDestination));
        assert_eq!(
            world
                .entity(worker)
                .get::<Inventory>()
                .unwrap()
                .amount(test_id("sticks")),
            2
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
            .spawn((Inventory::default(), StorageAccess::Restricted))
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
        apply_pending_carry_request(&mut world, worker);

        assert_eq!(result, Err(ActivityFailureReason::InvalidDestination));
        assert_eq!(
            world
                .entity(worker)
                .get::<Inventory>()
                .unwrap()
                .amount(test_id("sticks")),
            2
        );
    }

    #[test]
    fn workstation_input_deposit_rejects_when_input_buffer_has_no_remaining_capacity() {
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
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("berries"), 4);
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
        apply_pending_carry_request(&mut world, worker);

        assert_eq!(result, Err(ActivityFailureReason::InvalidDestination));
        assert_eq!(
            world
                .entity(worker)
                .get::<Inventory>()
                .unwrap()
                .amount(test_id("sticks")),
            2
        );
        assert_eq!(
            world
                .entity(station_stock)
                .get::<Inventory>()
                .unwrap()
                .total_amount(),
            4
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
        apply_pending_carry_request(&mut world, worker);

        assert_eq!(result, Ok(()));
        assert_eq!(
            world
                .entity(station_stock)
                .get::<Inventory>()
                .unwrap()
                .amount(test_id("sticks")),
            2
        );
        let worker_ref = world.entity(worker);
        assert!(!worker_ref.contains::<Inventory>());
        assert!(!worker_ref.contains::<StorageAccess>());
        assert!(!worker_ref.contains::<NeedsPublicStorageHauling>());
    }

    #[test]
    fn harvest_rejects_invalid_source_resolution() {
        let mut world = World::new();
        let worker = world.spawn(Citizen).id();
        let invalid_source = world.spawn_empty().id();

        let result = execute_harvest_for_test(
            &mut world,
            worker,
            invalid_source,
            test_id("raw_fish"),
            1,
            GameTime::new(1, Season::Spring, 1, 0),
        );

        assert_eq!(result, Err(ActivityFailureReason::InvalidSource));
    }

    #[test]
    fn harvest_rejects_missing_stock() {
        let mut world = World::new();
        let worker = world.spawn(Citizen).id();
        let source_facet = world
            .spawn((HarvestFacet, ResourceNodeStock::new(test_id("raw_fish"), 0)))
            .id();

        let result = execute_harvest_for_test(
            &mut world,
            worker,
            source_facet,
            test_id("raw_fish"),
            1,
            GameTime::new(1, Season::Spring, 1, 0),
        );

        assert_eq!(result, Err(ActivityFailureReason::MissingResource));
    }

    #[test]
    fn harvest_uses_transfer_executor_to_add_fresh_inventory() {
        let mut world = World::new();
        let worker = world.spawn(Citizen).id();
        let source_facet = world
            .spawn((HarvestFacet, ResourceNodeStock::new(test_id("raw_fish"), 2)))
            .id();
        let current_time = GameTime::new(1, Season::Summer, 3, 6);

        let result = execute_harvest_for_test(
            &mut world,
            worker,
            source_facet,
            test_id("raw_fish"),
            2,
            current_time,
        );

        assert_eq!(
            result,
            Ok(HarvestExecution {
                source_facet,
                harvested: 2,
            })
        );
        let mut expected = Inventory::default();
        expected.add(
            test_id("raw_fish"),
            2,
            current_time,
            &GameTimeConfig::default(),
            &test_resource_catalog(),
            &test_economy_tuning(),
        );
        let worker_ref = world.entity(worker);
        assert_eq!(worker_ref.get::<Inventory>().unwrap(), &expected);
        assert_eq!(
            worker_ref.get::<StorageAccess>(),
            Some(&authored_storage_access(
                storage_access_role_ids::WORKER_CARRY
            ))
        );
        assert_eq!(
            world
                .entity(source_facet)
                .get::<ResourceNodeStock>()
                .unwrap()
                .remaining(),
            0
        );
    }

    #[test]
    fn harvest_releases_reservations_against_resolved_source_facet() {
        let mut world = World::new();
        world.init_resource::<Messages<ReleaseWorkerReservationsRequest>>();
        let worker = world.spawn(Citizen).id();
        let root = world.spawn(ResourceNode).id();
        let source_facet = world
            .spawn((
                HarvestFacet,
                HarvestFacetOf(root),
                ResourceNodeStock::new(test_id("raw_fish"), 1),
            ))
            .id();

        let execution = execute_harvest_for_test(
            &mut world,
            worker,
            root,
            test_id("raw_fish"),
            1,
            GameTime::new(1, Season::Autumn, 1, 0),
        )
        .unwrap();
        assert_eq!(execution.source_facet, source_facet);

        let mut state: SystemState<MessageWriter<ReleaseWorkerReservationsRequest>> =
            SystemState::new(&mut world);
        {
            let mut writer = state.get_mut(&mut world);
            request_harvest_reservation_release(
                &mut writer,
                worker,
                execution.source_facet,
                test_id("raw_fish"),
            );
        }
        state.apply(&mut world);

        assert_eq!(
            drain_release_requests(&mut world),
            vec![ReleaseWorkerReservationsRequest::new(
                worker,
                ReservationKind::Source,
                source_facet,
                &[reservation_purposes::HARVEST_SOURCE],
                Some(test_id("raw_fish")),
            )]
        );
    }
}
