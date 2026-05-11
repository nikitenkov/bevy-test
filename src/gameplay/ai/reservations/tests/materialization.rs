use super::*;
use crate::prelude::{GameTimeDuration, ResourceAmount};

#[test]
fn pending_reservation_batch_materialize_reuses_validation_state_across_source_and_destination() {
    let (mut world, settlement, owner, source_storage, destination_storage) =
        setup_storage_selection_case(4);
    let sticks = test_id("sticks");
    world
        .get_mut::<Inventory>(source_storage)
        .unwrap()
        .add_stable(sticks, 2);
    let batch = PendingReservationBatch::new(
        vec![reservation_request(
            source_storage,
            sticks,
            2,
            ReservationKind::Source,
            "public_storage_source",
        )],
        ActivityFailureReason::MissingResource,
        vec![reservation_request(
            destination_storage,
            sticks,
            2,
            ReservationKind::Destination,
            "public_storage_capacity",
        )],
        ActivityFailureReason::InvalidDestination,
    );
    let collector = PerformanceCollector::default();
    let _active = collector.activate();

    let reservations = batch.materialize(&mut world, owner, settlement).unwrap();

    assert_eq!(reservations.len(), 2);
    assert_eq!(
        reservation_perf_timing_count(&collector, "reservation_validation_query_state_init"),
        1
    );
    assert_eq!(
        reservation_perf_counter(&collector, "try_create_reservations_calls_total"),
        2
    );
    assert_eq!(
        reservation_perf_counter(&collector, "reserve_plan_request_successes_total"),
        1
    );
    assert_eq!(
        reservation_perf_counter(&collector, "reservation_spawn_resource_key_lookups_total"),
        1
    );
    assert_eq!(
        reservation_perf_counter(&collector, "reservation_spawn_purpose_label_lookups_total"),
        2
    );
    let reservation_names: Vec<_> = reservations
        .iter()
        .map(|reservation| {
            world
                .get::<Name>(*reservation)
                .expect("materialized reservation should be named")
                .as_str()
                .to_string()
        })
        .collect();
    assert_eq!(
        reservation_names,
        vec![
            "PublicStorageSource sticks x2".to_string(),
            "PublicStorageCapacity sticks x2".to_string(),
        ]
    );
    assert_eq!(reservation_entity_count(&mut world), 2);
    for reservation in &reservations {
        assert!(owner_holds(&world, owner, *reservation));
        let target = world.get::<ReservesTarget>(*reservation).unwrap().target();
        assert!(target_tracks(&world, target, *reservation));
    }
}

#[test]
fn pending_reservation_batches_reuse_runtime_context_and_purpose_metadata_across_materializations()
{
    let (mut world, settlement, owner, storage) = setup_storage_case(4);
    let sticks = test_id("sticks");
    world
        .get_mut::<Inventory>(storage)
        .unwrap()
        .add_stable(sticks, 2);
    let batch = PendingReservationBatch::new(
        vec![reservation_request(
            storage,
            sticks,
            1,
            ReservationKind::Source,
            "public_storage_source",
        )],
        ActivityFailureReason::MissingResource,
        Vec::new(),
        ActivityFailureReason::InvalidDestination,
    );
    let collector = PerformanceCollector::default();
    let _active = collector.activate();

    let first = batch
        .clone()
        .materialize(&mut world, owner, settlement)
        .unwrap();
    release_reservations(&mut world, &first);
    let second = batch.materialize(&mut world, owner, settlement).unwrap();

    assert_eq!(first.len(), 1);
    assert_eq!(second.len(), 1);
    assert_eq!(
        reservation_perf_timing_count(&collector, "reservation_validation_query_state_init"),
        1
    );
    assert_eq!(
        reservation_perf_timing_count(
            &collector,
            "reservation_validation_inventory_query_state_init"
        ),
        1
    );
    assert_eq!(
        reservation_perf_counter(&collector, "try_create_reservations_calls_total"),
        4
    );
    assert_eq!(
        reservation_perf_counter(&collector, "reservation_spawn_resource_key_lookups_total"),
        1
    );
    assert_eq!(
        reservation_perf_counter(&collector, "reservation_spawn_purpose_label_lookups_total"),
        1
    );
    assert_eq!(reservation_entity_count(&mut world), 1);
}

#[test]
fn food_source_and_public_storage_source_reservations_emit_distinct_food_access_traces() {
    let (mut world, settlement, hunger_owner, storage) = setup_storage_case(4);
    world
        .entity_mut(hunger_owner)
        .insert(Name::new("Hungry Citizen"));
    let haul_owner = world
        .spawn((
            Name::new("Output Hauler"),
            Citizen,
            BelongsToSettlement(settlement),
        ))
        .id();
    let cooked_fish = test_id("cooked_fish");
    world
        .get_mut::<Inventory>(storage)
        .unwrap()
        .add_stable(cooked_fish, 2);

    let hunger_reservation = PendingReservationBatch::new(
        vec![reservation_request(
            storage,
            cooked_fish,
            1,
            ReservationKind::Source,
            "food_source",
        )],
        ActivityFailureReason::MissingResource,
        Vec::new(),
        ActivityFailureReason::InvalidDestination,
    )
    .materialize(&mut world, hunger_owner, settlement)
    .unwrap();
    let haul_reservation = PendingReservationBatch::new(
        vec![reservation_request(
            storage,
            cooked_fish,
            1,
            ReservationKind::Source,
            "public_storage_source",
        )],
        ActivityFailureReason::MissingResource,
        Vec::new(),
        ActivityFailureReason::InvalidDestination,
    )
    .materialize(&mut world, haul_owner, settlement)
    .unwrap();

    assert_eq!(
        crate::gameplay::testing::inspectors::reservation_trace_summary(
            &world,
            hunger_reservation[0]
        ),
        "owner=Hungry Citizen family=public-meal target=Storage resource=cooked_fish amount=1 purpose=food_source"
    );
    assert_eq!(
        crate::gameplay::testing::inspectors::reservation_trace_summary(
            &world,
            haul_reservation[0]
        ),
        "owner=Output Hauler family=public-storage target=Storage resource=cooked_fish amount=1 purpose=public_storage_source"
    );
}

#[test]
fn pending_reservation_runtime_context_tracks_new_family_initialization_across_materializations() {
    let (mut world, settlement, owner, storage) = setup_storage_case(4);
    let sticks = test_id("sticks");
    world
        .get_mut::<Inventory>(storage)
        .unwrap()
        .add_stable(sticks, 1);
    let workstation = world
        .spawn((
            Name::new("Workstation"),
            BelongsToSettlement(settlement),
            WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: 2,
                output_buffer_capacity: 2,
            },
        ))
        .id();
    install_workstation_buffer_entities(
        &mut world,
        workstation,
        Some(BelongsToSettlement(settlement)),
        WorkstationBuffers::default(),
    );
    let inventory_batch = PendingReservationBatch::new(
        vec![reservation_request(
            storage,
            sticks,
            1,
            ReservationKind::Source,
            "public_storage_source",
        )],
        ActivityFailureReason::MissingResource,
        Vec::new(),
        ActivityFailureReason::InvalidDestination,
    );
    let construction_batch = PendingReservationBatch::new(
        Vec::new(),
        ActivityFailureReason::MissingResource,
        vec![reservation_request(
            workstation,
            sticks,
            1,
            ReservationKind::Destination,
            "workstation_input_demand",
        )],
        ActivityFailureReason::InvalidDestination,
    );
    let collector = PerformanceCollector::default();
    let _active = collector.activate();

    let first = inventory_batch
        .materialize(&mut world, owner, settlement)
        .unwrap();
    release_reservations(&mut world, &first);
    let second = construction_batch
        .materialize(&mut world, owner, settlement)
        .unwrap();

    assert_eq!(first.len(), 1);
    assert_eq!(second.len(), 1);
    assert_eq!(
        reservation_perf_timing_count(&collector, "reservation_validation_query_state_init"),
        2
    );
    assert_eq!(
        reservation_perf_timing_count(
            &collector,
            "reservation_validation_inventory_query_state_init"
        ),
        1
    );
    assert_eq!(
        reservation_perf_timing_count(
            &collector,
            "reservation_validation_construction_query_state_init",
        ),
        1
    );
    assert_eq!(
        reservation_perf_counter(&collector, "reservation_spawn_resource_key_lookups_total"),
        1
    );
    assert_eq!(
        reservation_perf_counter(&collector, "reservation_spawn_purpose_label_lookups_total"),
        2
    );
}

#[test]
fn workstation_reservation_validation_initializes_only_construction_queries() {
    let (mut world, settlement, owner, workstation) = setup_workstation_case(2, 2);
    let sticks = test_id("sticks");
    workstation_station_stock_inventory_mut(&mut world, workstation).add_stable(sticks, 2);
    let batch = PendingReservationBatch::new(
        vec![reservation_request(
            workstation,
            sticks,
            2,
            ReservationKind::Source,
            "recipe_input_source",
        )],
        ActivityFailureReason::MissingResource,
        Vec::new(),
        ActivityFailureReason::InvalidDestination,
    );
    let collector = PerformanceCollector::default();
    let _active = collector.activate();

    let reservations = batch.materialize(&mut world, owner, settlement).unwrap();

    assert_eq!(reservations.len(), 1);
    assert_eq!(
        reservation_perf_timing_count(
            &collector,
            "reservation_validation_construction_query_state_init",
        ),
        1
    );
    assert_eq!(
        reservation_perf_timing_count(
            &collector,
            "reservation_validation_inventory_query_state_init"
        ),
        0
    );
    assert_eq!(
        reservation_perf_timing_count(
            &collector,
            "reservation_validation_harvest_query_state_init"
        ),
        0
    );
    assert_eq!(
        reservation_perf_timing_count(&collector, "reservation_validation_fauna_query_state_init"),
        0
    );
}

#[test]
fn workstation_output_source_reservations_release_and_reopen_availability() {
    let (mut world, settlement, owner, workstation) = setup_workstation_case(2, 2);
    workstation_output_inventory_mut(&mut world, workstation).add_stable(test_id("cooked_fish"), 1);
    let batch = PendingReservationBatch::new(
        vec![reservation_request(
            workstation,
            test_id("cooked_fish"),
            1,
            ReservationKind::Source,
            "workstation_output_source",
        )],
        ActivityFailureReason::MissingResource,
        Vec::new(),
        ActivityFailureReason::InvalidDestination,
    );

    let reservations = batch
        .clone()
        .materialize(&mut world, owner, settlement)
        .unwrap();
    assert_eq!(
        crate::gameplay::ai::reservations::query::available_workstation_output_resource(
            &mut world,
            workstation,
            test_id("cooked_fish"),
        ),
        Some(0)
    );
    assert_eq!(
        batch
            .clone()
            .materialize(&mut world, owner, settlement)
            .unwrap_err(),
        ActivityFailureReason::MissingResource
    );

    release_reservations(&mut world, &reservations);

    assert_eq!(
        crate::gameplay::ai::reservations::query::available_workstation_output_resource(
            &mut world,
            workstation,
            test_id("cooked_fish"),
        ),
        Some(1)
    );
    assert_eq!(
        batch
            .materialize(&mut world, owner, settlement)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn workstation_output_source_reservations_emit_food_access_traces_and_block_other_claimants() {
    let (mut world, settlement, hunger_owner, workstation) = setup_workstation_case(2, 2);
    world
        .entity_mut(hunger_owner)
        .insert(Name::new("Hungry Citizen"));
    let haul_owner = world
        .spawn((
            Name::new("Output Hauler"),
            Citizen,
            BelongsToSettlement(settlement),
        ))
        .id();
    let cooked_fish = test_id("cooked_fish");
    workstation_output_inventory_mut(&mut world, workstation).add_stable(cooked_fish, 1);
    let batch = PendingReservationBatch::new(
        vec![reservation_request(
            workstation,
            cooked_fish,
            1,
            ReservationKind::Source,
            "workstation_output_source",
        )],
        ActivityFailureReason::MissingResource,
        Vec::new(),
        ActivityFailureReason::InvalidDestination,
    );

    let reservation = batch
        .clone()
        .materialize(&mut world, hunger_owner, settlement)
        .unwrap();

    assert_eq!(
        crate::gameplay::testing::inspectors::reservation_trace_summary(&world, reservation[0]),
        "owner=Hungry Citizen family=workstation-output target=Workstation resource=cooked_fish amount=1 purpose=workstation_output_source"
    );
    assert_eq!(
        batch.materialize(&mut world, haul_owner, settlement),
        Err(ActivityFailureReason::MissingResource)
    );
    assert_eq!(reservation_entity_count(&mut world), 1);
}

#[test]
fn workbench_reservations_materialize_with_construction_validation_and_trace_labels() {
    let (mut world, settlement, owner, _workstation, workbench) = setup_assigned_workbench_case(
        2,
        2,
        WorkstationWorkbenchLifecycle::Ready,
        &[(test_id("sticks"), 1), (test_id("stone"), 1)],
    );
    let batch = PendingReservationBatch::new(
        vec![reservation_request(
            workbench,
            test_id("sticks"),
            1,
            ReservationKind::Source,
            "workbench_input_source",
        )],
        ActivityFailureReason::MissingResource,
        vec![reservation_request(
            workbench,
            test_id("stone"),
            1,
            ReservationKind::Destination,
            "work_order_output_capacity",
        )],
        ActivityFailureReason::InvalidDestination,
    );
    let collector = PerformanceCollector::default();
    let _active = collector.activate();

    let reservations = batch.materialize(&mut world, owner, settlement).unwrap();

    assert_eq!(reservations.len(), 2);
    assert_eq!(
        reservation_perf_timing_count(
            &collector,
            "reservation_validation_construction_query_state_init",
        ),
        1
    );
    assert_eq!(
        reservation_perf_timing_count(
            &collector,
            "reservation_validation_inventory_query_state_init",
        ),
        0
    );
    assert_eq!(
        world.get::<Name>(reservations[0]).unwrap().as_str(),
        "WorkbenchInputSource sticks x1"
    );
    assert_eq!(
        world.get::<Name>(reservations[1]).unwrap().as_str(),
        "WorkOrderOutputCapacity stone x1"
    );
}

#[test]
fn completed_workbench_output_reservations_materialize_with_distinct_trace_labels() {
    let (world, settlement, owner, workstation) = setup_workstation_case(2, 3);
    let state = WorkstationWorkbenchState {
        lifecycle: WorkstationWorkbenchLifecycle::ReadyToUnload,
        assignment: Some(WorkstationWorkbenchAssignment {
            recipe: crate::gameplay::crafting::DRY_FISH,
        }),
        inventory: {
            let mut inventory = Inventory::default();
            inventory.add_stable(test_id("dried_fish"), 1);
            inventory
        },
        unattended_process: None,
    };
    let (mut world, settlement, owner, workstation, workbench) =
        setup_workbench_state_case(world, settlement, owner, workstation, state);
    let batch = PendingReservationBatch::new(
        vec![reservation_request(
            workbench,
            test_id("dried_fish"),
            1,
            ReservationKind::Source,
            "completed_workbench_output_source",
        )],
        ActivityFailureReason::MissingResource,
        vec![reservation_request(
            workstation,
            test_id("dried_fish"),
            1,
            ReservationKind::Destination,
            "workbench_unload_output_capacity",
        )],
        ActivityFailureReason::InvalidDestination,
    );

    let reservations = batch.materialize(&mut world, owner, settlement).unwrap();

    assert_eq!(reservations.len(), 2);
    assert_eq!(
        world.get::<Name>(reservations[0]).unwrap().as_str(),
        "CompletedWorkbenchOutputSource dried_fish x1"
    );
    assert_eq!(
        world.get::<Name>(reservations[1]).unwrap().as_str(),
        "WorkbenchUnloadOutputCapacity dried_fish x1"
    );
}

#[test]
fn completed_workbench_output_reservations_release_and_reopen_availability() {
    let (world, settlement, owner, workstation) = setup_workstation_case(2, 3);
    let state = WorkstationWorkbenchState {
        lifecycle: WorkstationWorkbenchLifecycle::ReadyToUnload,
        assignment: Some(WorkstationWorkbenchAssignment {
            recipe: crate::gameplay::crafting::DRY_FISH,
        }),
        inventory: {
            let mut inventory = Inventory::default();
            inventory.add_stable(test_id("dried_fish"), 1);
            inventory
        },
        unattended_process: None,
    };
    let (mut world, settlement, owner, workstation, workbench) =
        setup_workbench_state_case(world, settlement, owner, workstation, state);
    let batch = PendingReservationBatch::new(
        vec![reservation_request(
            workbench,
            test_id("dried_fish"),
            1,
            ReservationKind::Source,
            "completed_workbench_output_source",
        )],
        ActivityFailureReason::MissingResource,
        vec![reservation_request(
            workstation,
            test_id("dried_fish"),
            1,
            ReservationKind::Destination,
            "workbench_unload_output_capacity",
        )],
        ActivityFailureReason::InvalidDestination,
    );

    let reservations = batch
        .clone()
        .materialize(&mut world, owner, settlement)
        .unwrap();
    assert_eq!(
        crate::gameplay::ai::reservations::query::available_completed_workbench_output_resource(
            &mut world,
            workbench,
            test_id("dried_fish"),
        ),
        Some(0)
    );
    assert_eq!(
        crate::gameplay::ai::reservations::query::available_workstation_output_capacity(
            &mut world,
            workstation,
        ),
        Some(2)
    );

    release_reservations(&mut world, &reservations);

    assert_eq!(
        crate::gameplay::ai::reservations::query::available_completed_workbench_output_resource(
            &mut world,
            workbench,
            test_id("dried_fish"),
        ),
        Some(1)
    );
    assert_eq!(
        crate::gameplay::ai::reservations::query::available_workstation_output_capacity(
            &mut world,
            workstation,
        ),
        Some(3)
    );
    assert_eq!(
        batch
            .materialize(&mut world, owner, settlement)
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn workbench_unload_output_capacity_validation_rejects_full_output_buffers() {
    let (world, settlement, owner, workstation) = setup_workstation_case(2, 1);
    let state = WorkstationWorkbenchState {
        lifecycle: WorkstationWorkbenchLifecycle::ReadyToUnload,
        assignment: Some(WorkstationWorkbenchAssignment {
            recipe: crate::gameplay::crafting::DRY_FISH,
        }),
        inventory: {
            let mut inventory = Inventory::default();
            inventory.add_stable(test_id("dried_fish"), 1);
            inventory
        },
        unattended_process: None,
    };
    let (mut world, settlement, owner, workstation, workbench) =
        setup_workbench_state_case(world, settlement, owner, workstation, state);
    let buffer_entities = world
        .get::<crate::gameplay::construction::workstation::WorkstationBufferEntities>(workstation)
        .copied()
        .unwrap();
    world
        .get_mut::<Inventory>(buffer_entities.output())
        .unwrap()
        .add_stable(test_id("dried_fish"), 1);
    let batch = PendingReservationBatch::new(
        vec![reservation_request(
            workbench,
            test_id("dried_fish"),
            1,
            ReservationKind::Source,
            "completed_workbench_output_source",
        )],
        ActivityFailureReason::MissingResource,
        vec![reservation_request(
            workstation,
            test_id("dried_fish"),
            1,
            ReservationKind::Destination,
            "workbench_unload_output_capacity",
        )],
        ActivityFailureReason::InvalidDestination,
    );

    let error = batch
        .materialize(&mut world, owner, settlement)
        .unwrap_err();

    assert_eq!(error, ActivityFailureReason::InvalidDestination);
}

#[test]
fn workbench_input_source_validation_rejects_resources_outside_the_assigned_recipe() {
    let (mut world, settlement, owner, _workstation, workbench) = setup_assigned_workbench_case(
        2,
        2,
        WorkstationWorkbenchLifecycle::Ready,
        &[(test_id("sticks"), 1), (test_id("wood_logs"), 1)],
    );
    let batch = PendingReservationBatch::new(
        vec![reservation_request(
            workbench,
            test_id("wood_logs"),
            1,
            ReservationKind::Source,
            "workbench_input_source",
        )],
        ActivityFailureReason::MissingResource,
        Vec::new(),
        ActivityFailureReason::InvalidDestination,
    );

    let error = batch
        .materialize(&mut world, owner, settlement)
        .unwrap_err();

    assert_eq!(error, ActivityFailureReason::MissingResource);
    assert_eq!(reservation_entity_count(&mut world), 0);
}

#[test]
fn workbench_input_demand_validation_rejects_resources_outside_the_assigned_recipe() {
    let (mut world, settlement, owner, _workstation, workbench) = setup_assigned_workbench_case(
        2,
        2,
        WorkstationWorkbenchLifecycle::AwaitingInputs,
        &[(test_id("sticks"), 1)],
    );
    let batch = PendingReservationBatch::new(
        Vec::new(),
        ActivityFailureReason::MissingResource,
        vec![reservation_request(
            workbench,
            test_id("wood_logs"),
            1,
            ReservationKind::Destination,
            "workbench_input_demand",
        )],
        ActivityFailureReason::InvalidDestination,
    );

    let error = batch
        .materialize(&mut world, owner, settlement)
        .unwrap_err();

    assert_eq!(error, ActivityFailureReason::InvalidDestination);
    assert_eq!(reservation_entity_count(&mut world), 0);
}

#[test]
fn workbench_input_source_validation_rejects_non_ready_workbench_lifecycles() {
    let cases = [
        (
            WorkstationWorkbenchState {
                lifecycle: WorkstationWorkbenchLifecycle::AwaitingInputs,
                assignment: Some(WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
                }),
                inventory: {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 1);
                    inventory
                },
                unattended_process: None,
            },
            test_id("sticks"),
        ),
        (
            WorkstationWorkbenchState {
                lifecycle: WorkstationWorkbenchLifecycle::PassiveProcessing,
                assignment: Some(WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::DRY_FISH,
                }),
                inventory: {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("raw_fish"), 1);
                    inventory
                },
                unattended_process: Some(
                    crate::gameplay::construction::workstation::UnattendedRecipeProcess::from_duration(
                        crate::gameplay::crafting::DRY_FISH,
                        GameTimeDuration::from_hours(12),
                        vec![ResourceAmount::new(test_id("dried_fish"), 1)],
                    ),
                ),
            },
            test_id("raw_fish"),
        ),
        (
            WorkstationWorkbenchState {
                lifecycle: WorkstationWorkbenchLifecycle::ReadyToUnload,
                assignment: Some(WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::DRY_FISH,
                }),
                inventory: {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("dried_fish"), 1);
                    inventory
                },
                unattended_process: Some(
                    crate::gameplay::construction::workstation::UnattendedRecipeProcess::from_duration(
                        crate::gameplay::crafting::DRY_FISH,
                        GameTimeDuration::from_hours(12),
                        vec![ResourceAmount::new(test_id("dried_fish"), 1)],
                    ),
                ),
            },
            test_id("raw_fish"),
        ),
        (
            WorkstationWorkbenchState {
                lifecycle: WorkstationWorkbenchLifecycle::Cleanup,
                assignment: Some(WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
                }),
                inventory: {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 1);
                    inventory
                },
                unattended_process: None,
            },
            test_id("sticks"),
        ),
    ];

    for (state, resource) in cases {
        let (world, settlement, owner, workstation) = setup_workstation_case(2, 2);
        let (mut world, settlement, owner, _workstation, workbench) =
            setup_workbench_state_case(world, settlement, owner, workstation, state);
        let batch = PendingReservationBatch::new(
            vec![reservation_request(
                workbench,
                resource,
                1,
                ReservationKind::Source,
                "workbench_input_source",
            )],
            ActivityFailureReason::MissingResource,
            Vec::new(),
            ActivityFailureReason::InvalidDestination,
        );

        let error = batch
            .materialize(&mut world, owner, settlement)
            .unwrap_err();

        assert_eq!(error, ActivityFailureReason::MissingResource);
    }
}

#[test]
fn completed_workbench_output_source_validation_rejects_non_unloadable_workbench_lifecycles() {
    let cases = [
        WorkstationWorkbenchState {
            lifecycle: WorkstationWorkbenchLifecycle::AwaitingInputs,
            assignment: Some(WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::DRY_FISH,
            }),
            inventory: {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("raw_fish"), 1);
                inventory
            },
            unattended_process: None,
        },
        WorkstationWorkbenchState {
            lifecycle: WorkstationWorkbenchLifecycle::Ready,
            assignment: Some(WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::DRY_FISH,
            }),
            inventory: {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("raw_fish"), 1);
                inventory
            },
            unattended_process: None,
        },
        WorkstationWorkbenchState {
            lifecycle: WorkstationWorkbenchLifecycle::PassiveProcessing,
            assignment: Some(WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::DRY_FISH,
            }),
            inventory: {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("raw_fish"), 1);
                inventory
            },
            unattended_process: Some(
                crate::gameplay::construction::workstation::UnattendedRecipeProcess::from_duration(
                    crate::gameplay::crafting::DRY_FISH,
                    GameTimeDuration::from_hours(12),
                    vec![ResourceAmount::new(test_id("dried_fish"), 1)],
                ),
            ),
        },
        WorkstationWorkbenchState {
            lifecycle: WorkstationWorkbenchLifecycle::Cleanup,
            assignment: Some(WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::DRY_FISH,
            }),
            inventory: {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("dried_fish"), 1);
                inventory
            },
            unattended_process: None,
        },
        WorkstationWorkbenchState {
            lifecycle: WorkstationWorkbenchLifecycle::Unassigned,
            assignment: None,
            inventory: {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("dried_fish"), 1);
                inventory
            },
            unattended_process: None,
        },
    ];

    for state in cases {
        let (world, settlement, owner, workstation) = setup_workstation_case(2, 2);
        let (mut world, settlement, owner, _workstation, workbench) =
            setup_workbench_state_case(world, settlement, owner, workstation, state);
        let batch = PendingReservationBatch::new(
            vec![reservation_request(
                workbench,
                test_id("dried_fish"),
                1,
                ReservationKind::Source,
                "completed_workbench_output_source",
            )],
            ActivityFailureReason::MissingResource,
            Vec::new(),
            ActivityFailureReason::InvalidDestination,
        );

        let error = batch
            .materialize(&mut world, owner, settlement)
            .unwrap_err();

        assert_eq!(error, ActivityFailureReason::MissingResource);
    }
}

#[test]
fn workstation_input_demand_reservations_cannot_overlap_across_owners() {
    let (mut world, settlement, owner, workstation) = setup_workstation_case(2, 2);
    let second_owner = world
        .spawn((
            Name::new("Second Crafter"),
            Citizen,
            BelongsToSettlement(settlement),
        ))
        .id();
    let batch = PendingReservationBatch::new(
        Vec::new(),
        ActivityFailureReason::MissingResource,
        vec![reservation_request(
            workstation,
            test_id("sticks"),
            2,
            ReservationKind::Destination,
            "workstation_input_demand",
        )],
        ActivityFailureReason::InvalidDestination,
    );

    let first = batch
        .clone()
        .materialize(&mut world, owner, settlement)
        .unwrap();
    let error = batch
        .materialize(&mut world, second_owner, settlement)
        .unwrap_err();

    assert_eq!(first.len(), 1);
    assert_eq!(error, ActivityFailureReason::InvalidDestination);
    assert_eq!(reservation_entity_count(&mut world), 1);
}

#[test]
fn same_owner_followup_workbench_input_source_reservation_uses_existing_claims() {
    let (mut world, settlement, owner, _workstation, workbench) = setup_assigned_workbench_case(
        2,
        2,
        WorkstationWorkbenchLifecycle::Ready,
        &[(test_id("sticks"), 1), (test_id("stone"), 1)],
    );
    let batch = PendingReservationBatch::new(
        vec![reservation_request(
            workbench,
            test_id("sticks"),
            1,
            ReservationKind::Source,
            "workbench_input_source",
        )],
        ActivityFailureReason::MissingResource,
        Vec::new(),
        ActivityFailureReason::InvalidDestination,
    );

    let first = batch
        .clone()
        .materialize(&mut world, owner, settlement)
        .unwrap();
    let error = batch
        .materialize(&mut world, owner, settlement)
        .unwrap_err();

    assert_eq!(first.len(), 1);
    assert_eq!(error, ActivityFailureReason::MissingResource);
    assert_eq!(reservation_entity_count(&mut world), 1);
}

#[test]
fn work_order_output_capacity_validation_rejects_non_ready_workbench_lifecycles() {
    let cases = [
        WorkstationWorkbenchState {
            lifecycle: WorkstationWorkbenchLifecycle::AwaitingInputs,
            assignment: Some(WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
            }),
            inventory: {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 1);
                inventory
            },
            unattended_process: None,
        },
        WorkstationWorkbenchState {
            lifecycle: WorkstationWorkbenchLifecycle::PassiveProcessing,
            assignment: Some(WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::DRY_FISH,
            }),
            inventory: Inventory::default(),
            unattended_process: Some(
                crate::gameplay::construction::workstation::UnattendedRecipeProcess::from_duration(
                    crate::gameplay::crafting::DRY_FISH,
                    GameTimeDuration::from_hours(12),
                    vec![ResourceAmount::new(test_id("dried_fish"), 1)],
                ),
            ),
        },
        WorkstationWorkbenchState {
            lifecycle: WorkstationWorkbenchLifecycle::ReadyToUnload,
            assignment: Some(WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::DRY_FISH,
            }),
            inventory: {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("dried_fish"), 1);
                inventory
            },
            unattended_process: Some(
                crate::gameplay::construction::workstation::UnattendedRecipeProcess::from_duration(
                    crate::gameplay::crafting::DRY_FISH,
                    GameTimeDuration::from_hours(12),
                    vec![ResourceAmount::new(test_id("dried_fish"), 1)],
                ),
            ),
        },
        WorkstationWorkbenchState {
            lifecycle: WorkstationWorkbenchLifecycle::Cleanup,
            assignment: Some(WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
            }),
            inventory: Inventory::default(),
            unattended_process: None,
        },
    ];

    for state in cases {
        let (world, settlement, owner, workstation) = setup_workstation_case(2, 2);
        let (mut world, settlement, owner, _workstation, workbench) =
            setup_workbench_state_case(world, settlement, owner, workstation, state);
        let batch = PendingReservationBatch::new(
            Vec::new(),
            ActivityFailureReason::MissingResource,
            vec![reservation_request(
                workbench,
                test_id("stone"),
                1,
                ReservationKind::Destination,
                "work_order_output_capacity",
            )],
            ActivityFailureReason::InvalidDestination,
        );

        let error = batch
            .materialize(&mut world, owner, settlement)
            .unwrap_err();

        assert_eq!(error, ActivityFailureReason::InvalidDestination);
    }
}

#[test]
fn same_owner_followup_work_order_output_capacity_reservation_uses_existing_claims() {
    let (mut world, settlement, owner, _workstation, workbench) = setup_assigned_workbench_case(
        2,
        2,
        WorkstationWorkbenchLifecycle::Ready,
        &[(test_id("sticks"), 1), (test_id("stone"), 1)],
    );
    let batch = PendingReservationBatch::new(
        Vec::new(),
        ActivityFailureReason::MissingResource,
        vec![reservation_request(
            workbench,
            test_id("stone"),
            1,
            ReservationKind::Destination,
            "work_order_output_capacity",
        )],
        ActivityFailureReason::InvalidDestination,
    );
    let followup_batch = PendingReservationBatch::new(
        Vec::new(),
        ActivityFailureReason::MissingResource,
        vec![reservation_request(
            workbench,
            test_id("stone"),
            2,
            ReservationKind::Destination,
            "work_order_output_capacity",
        )],
        ActivityFailureReason::InvalidDestination,
    );

    let first = batch
        .clone()
        .materialize(&mut world, owner, settlement)
        .unwrap();
    let error = followup_batch
        .materialize(&mut world, owner, settlement)
        .unwrap_err();

    assert_eq!(first.len(), 1);
    assert_eq!(error, ActivityFailureReason::InvalidDestination);
    assert_eq!(reservation_entity_count(&mut world), 1);
}

#[test]
fn seed_source_reservations_materialize_with_distinct_trace_labels() {
    let (mut world, settlement, owner, storage) = setup_storage_case(4);
    let barley_grain = test_id("barley_grain");
    world
        .get_mut::<Inventory>(storage)
        .unwrap()
        .add_stable(barley_grain, 2);
    let batch = PendingReservationBatch::new(
        vec![reservation_request(
            storage,
            barley_grain,
            2,
            ReservationKind::Source,
            "seed_source",
        )],
        ActivityFailureReason::MissingResource,
        Vec::new(),
        ActivityFailureReason::InvalidDestination,
    );

    let reservations = batch.materialize(&mut world, owner, settlement).unwrap();

    assert_eq!(reservations.len(), 1);
    assert_eq!(
        world
            .get::<Name>(reservations[0])
            .expect("materialized reservation should be named")
            .as_str(),
        "SeedSource barley_grain x2"
    );
}

#[test]
fn seed_source_reservations_cannot_double_book_public_seed() {
    let (mut world, settlement, owner, storage) = setup_storage_case(4);
    let second_owner = world
        .spawn((
            Name::new("Second Owner"),
            Citizen,
            BelongsToSettlement(settlement),
        ))
        .id();
    let barley_grain = test_id("barley_grain");
    world
        .get_mut::<Inventory>(storage)
        .unwrap()
        .add_stable(barley_grain, 1);
    let batch = PendingReservationBatch::new(
        vec![reservation_request(
            storage,
            barley_grain,
            1,
            ReservationKind::Source,
            "seed_source",
        )],
        ActivityFailureReason::MissingResource,
        Vec::new(),
        ActivityFailureReason::InvalidDestination,
    );

    let first = batch
        .clone()
        .materialize(&mut world, owner, settlement)
        .unwrap();
    let error = batch
        .materialize(&mut world, second_owner, settlement)
        .unwrap_err();

    assert_eq!(first.len(), 1);
    assert_eq!(error, ActivityFailureReason::MissingResource);
    assert_eq!(reservation_entity_count(&mut world), 1);
}

#[test]
fn seed_source_reservations_reject_destination_kind_mismatches() {
    let (mut world, settlement, owner, storage) = setup_storage_case(4);
    let barley_grain = test_id("barley_grain");
    let batch = PendingReservationBatch::new(
        Vec::new(),
        ActivityFailureReason::MissingResource,
        vec![reservation_request(
            storage,
            barley_grain,
            1,
            ReservationKind::Destination,
            "seed_source",
        )],
        ActivityFailureReason::InvalidDestination,
    );

    let error = batch
        .materialize(&mut world, owner, settlement)
        .unwrap_err();

    assert_eq!(error, ActivityFailureReason::InvalidDestination);
    assert_eq!(reservation_entity_count(&mut world), 0);
}

#[test]
fn mixed_family_reservation_batch_initializes_each_family_once() {
    let mut world = World::new();
    crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(&mut world);
    ensure_reservation_validation_rules(&mut world);
    world.init_resource::<crate::gameplay::world::WildlifeSpeciesRegistry>();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(1), "Mixed Batch"))
        .id();
    let owner = world
        .spawn((Name::new("Owner"), Citizen, BelongsToSettlement(settlement)))
        .id();
    let root = world
        .spawn((crate::gameplay::world::ResourceNodeRootBundle::new(
            GridPosition::new(2, 2),
            node_kinds::LOOSE_PILE,
        ),))
        .id();
    let harvest_facet = crate::gameplay::world::runtime::spawn_harvest_facet(
        &mut world,
        root,
        crate::gameplay::world::HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("sticks"), 1),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        },
    );
    let workstation = world
        .spawn((
            Name::new("Workstation"),
            BelongsToSettlement(settlement),
            WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: 2,
                output_buffer_capacity: 2,
            },
        ))
        .id();
    install_workstation_buffer_entities(
        &mut world,
        workstation,
        Some(BelongsToSettlement(settlement)),
        WorkstationBuffers::default(),
    );
    let batch = PendingReservationBatch::new(
        vec![reservation_request(
            harvest_facet,
            test_id("sticks"),
            1,
            ReservationKind::Source,
            "harvest_source",
        )],
        ActivityFailureReason::MissingResource,
        vec![reservation_request(
            workstation,
            test_id("sticks"),
            1,
            ReservationKind::Destination,
            "workstation_input_demand",
        )],
        ActivityFailureReason::InvalidDestination,
    );
    let collector = PerformanceCollector::default();
    let _active = collector.activate();

    let reservations = batch.materialize(&mut world, owner, settlement).unwrap();

    assert_eq!(reservations.len(), 2);
    assert_eq!(
        reservation_perf_timing_count(&collector, "reservation_validation_query_state_init"),
        1
    );
    assert_eq!(
        reservation_perf_timing_count(
            &collector,
            "reservation_validation_harvest_query_state_init"
        ),
        1
    );
    assert_eq!(
        reservation_perf_timing_count(
            &collector,
            "reservation_validation_construction_query_state_init",
        ),
        1
    );
    assert_eq!(
        reservation_perf_timing_count(
            &collector,
            "reservation_validation_inventory_query_state_init"
        ),
        0
    );
    assert_eq!(
        reservation_perf_timing_count(&collector, "reservation_validation_fauna_query_state_init"),
        0
    );
}

#[test]
fn pending_reservation_batch_materialize_rolls_back_mid_batch_source_failure() {
    let (mut world, settlement, owner, source_storage, empty_storage) =
        setup_storage_selection_case(4);
    let sticks = test_id("sticks");
    world
        .get_mut::<Inventory>(source_storage)
        .unwrap()
        .add_stable(sticks, 1);
    let batch = PendingReservationBatch::new(
        vec![
            reservation_request(
                source_storage,
                sticks,
                1,
                ReservationKind::Source,
                "public_storage_source",
            ),
            reservation_request(
                empty_storage,
                sticks,
                1,
                ReservationKind::Source,
                "public_storage_source",
            ),
        ],
        ActivityFailureReason::MissingResource,
        Vec::new(),
        ActivityFailureReason::InvalidDestination,
    );

    let error = batch
        .materialize(&mut world, owner, settlement)
        .unwrap_err();

    assert_eq!(error, ActivityFailureReason::MissingResource);
    assert_eq!(reservation_entity_count(&mut world), 0);
    assert!(world.get::<HeldReservations>(owner).is_none());
    assert!(
        world
            .get::<TargetedByReservations>(source_storage)
            .is_none()
    );
    assert!(world.get::<TargetedByReservations>(empty_storage).is_none());
}

#[test]
fn pending_reservation_batch_materialize_rolls_back_source_when_destination_batch_fails() {
    let (mut world, settlement, owner, source_storage, destination_storage) =
        setup_storage_selection_case(1);
    let sticks = test_id("sticks");
    world
        .get_mut::<Inventory>(source_storage)
        .unwrap()
        .add_stable(sticks, 1);
    world
        .get_mut::<Inventory>(destination_storage)
        .unwrap()
        .add_stable(test_id("raw_fish"), 1);
    let batch = PendingReservationBatch::new(
        vec![reservation_request(
            source_storage,
            sticks,
            1,
            ReservationKind::Source,
            "public_storage_source",
        )],
        ActivityFailureReason::MissingResource,
        vec![reservation_request(
            destination_storage,
            sticks,
            1,
            ReservationKind::Destination,
            "public_storage_capacity",
        )],
        ActivityFailureReason::InvalidDestination,
    );

    let error = batch
        .materialize(&mut world, owner, settlement)
        .unwrap_err();

    assert_eq!(error, ActivityFailureReason::InvalidDestination);
    assert_eq!(reservation_entity_count(&mut world), 0);
    assert!(world.get::<HeldReservations>(owner).is_none());
    assert!(
        world
            .get::<TargetedByReservations>(source_storage)
            .is_none()
    );
    assert!(
        world
            .get::<TargetedByReservations>(destination_storage)
            .is_none()
    );
}

#[test]
fn mid_batch_rollback_does_not_mutate_existing_current_activity_plan() {
    // Regression guard for the fast rollback path: mid-batch failures must not
    // spuriously mutate the owner's CurrentActivityPlan even when the owner has
    // an active plan with committed reservations from a previous cycle.
    //
    // The prior reservation uses a different resource (raw_fish) so it does not
    // consume any sticks inventory and the batch can exercise the mid-batch path:
    // first source request (sticks from source_storage) passes and spawns an
    // entity; second request (sticks from empty_storage) fails and triggers
    // rollback of the first.
    let (mut world, settlement, owner, source_storage, empty_storage) =
        setup_storage_selection_case(4);
    let sticks = test_id("sticks");
    let raw_fish = test_id("raw_fish");
    world
        .get_mut::<Inventory>(source_storage)
        .unwrap()
        .add_stable(sticks, 1);
    // prior_reservation uses raw_fish so it does not reduce sticks availability.
    let prior_reservation = world
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(owner),
            ReservesTarget(source_storage),
            Reservation {
                resource: raw_fish,
                amount: 1,
                kind: ReservationKind::Source,
                purpose: test_reservation_purpose("public_storage_source"),
            },
        ))
        .id();
    world.entity_mut(owner).insert(
        CurrentActivityPlan::new(ActivityPlanOwner::Roam, Vec::new())
            .with_reservations(vec![prior_reservation]),
    );

    // Second source request targets empty storage → validation fails mid-batch.
    let batch = PendingReservationBatch::new(
        vec![
            reservation_request(
                source_storage,
                sticks,
                1,
                ReservationKind::Source,
                "public_storage_source",
            ),
            reservation_request(
                empty_storage,
                sticks,
                1,
                ReservationKind::Source,
                "public_storage_source",
            ),
        ],
        ActivityFailureReason::MissingResource,
        Vec::new(),
        ActivityFailureReason::InvalidDestination,
    );

    let error = batch
        .materialize(&mut world, owner, settlement)
        .unwrap_err();

    assert_eq!(error, ActivityFailureReason::MissingResource);
    // The mid-batch rollback must not have touched the prior plan's reservation list.
    assert_eq!(
        world
            .entity(owner)
            .get::<CurrentActivityPlan>()
            .expect("prior plan must still be present")
            .reservations(),
        &[prior_reservation],
    );
    // Only the prior_reservation entity should remain — the rolled-back batch
    // entity must have been cleaned up.
    assert_eq!(reservation_entity_count(&mut world), 1);
}

#[test]
fn destination_failure_rollback_does_not_mutate_existing_current_activity_plan() {
    // Regression guard: when source reservations are rolled back because
    // destination validation fails, the owner's existing plan must not be
    // spuriously mutated.
    //
    // The prior reservation uses a different resource (raw_fish) so it does not
    // consume sticks inventory: source batch (sticks from source_storage) passes,
    // then destination fails, triggering rollback of the source entity.
    let (mut world, settlement, owner, source_storage, destination_storage) =
        setup_storage_selection_case(1);
    let sticks = test_id("sticks");
    let raw_fish = test_id("raw_fish");
    world
        .get_mut::<Inventory>(source_storage)
        .unwrap()
        .add_stable(sticks, 1);
    // Fill the destination so the capacity check fails.
    world
        .get_mut::<Inventory>(destination_storage)
        .unwrap()
        .add_stable(raw_fish, 1);

    // prior_reservation uses raw_fish and does not interfere with sticks availability.
    let prior_reservation = world
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(owner),
            ReservesTarget(source_storage),
            Reservation {
                resource: raw_fish,
                amount: 1,
                kind: ReservationKind::Source,
                purpose: test_reservation_purpose("public_storage_source"),
            },
        ))
        .id();
    world.entity_mut(owner).insert(
        CurrentActivityPlan::new(ActivityPlanOwner::Roam, Vec::new())
            .with_reservations(vec![prior_reservation]),
    );

    let batch = PendingReservationBatch::new(
        vec![reservation_request(
            source_storage,
            sticks,
            1,
            ReservationKind::Source,
            "public_storage_source",
        )],
        ActivityFailureReason::MissingResource,
        vec![reservation_request(
            destination_storage,
            sticks,
            1,
            ReservationKind::Destination,
            "public_storage_capacity",
        )],
        ActivityFailureReason::InvalidDestination,
    );

    let error = batch
        .materialize(&mut world, owner, settlement)
        .unwrap_err();

    assert_eq!(error, ActivityFailureReason::InvalidDestination);
    // The destination-failure rollback must not have touched the prior plan's list.
    assert_eq!(
        world
            .entity(owner)
            .get::<CurrentActivityPlan>()
            .expect("prior plan must still be present")
            .reservations(),
        &[prior_reservation],
    );
    // Only the prior_reservation entity should remain.
    assert_eq!(reservation_entity_count(&mut world), 1);
}
