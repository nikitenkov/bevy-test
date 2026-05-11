use std::time::Duration;

use crate::gameplay::economy::{
    EconomyRuntimeRequestsPlugin, InvalidateSettlementStorageSummariesRequest,
    ReleaseWorkerReservationsRequest, UpdateWorkerCarryStateRequest, authored_storage_access,
    storage_access_role_ids,
    test_support::{
        EconomyRuntimeHarness, EconomyRuntimeHarnessBuilder, test_id, test_reservation_purpose,
    },
};
use crate::gameplay::settlement::{BelongsToSettlement, Citizen, SettlementBundle, SettlementId};
use crate::gameplay::testing::runtime::advance_fixed_time;
use crate::prelude::*;

fn strict_runtime_harness() -> EconomyRuntimeHarness {
    let mut harness = EconomyRuntimeHarnessBuilder::new().build_harness();
    enable_strict_ecs_error_handler(harness.app_mut());
    harness
}

fn reservation_released(world: &World, reservation: Entity) -> bool {
    !world.entities().contains(reservation)
        || world
            .get::<ReservationState>(reservation)
            .is_some_and(|state| !state.is_active())
}

#[test]
fn storage_summary_invalidation_request_is_a_noop_without_storage_runtime() {
    let mut app = App::new();
    enable_strict_ecs_error_handler(&mut app);
    app.add_plugins(EconomyRuntimeRequestsPlugin);

    let entity = app.world_mut().spawn_empty().id();
    app.world_mut()
        .write_message(InvalidateSettlementStorageSummariesRequest::new([entity]));

    app.update();
}

#[test]
fn storage_summary_invalidation_request_refreshes_summary_in_fixed_economy_phase() {
    let mut harness = strict_runtime_harness();
    let settlement = harness
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1), "Builders"))
        .id();
    let storage = harness
        .world_mut()
        .spawn((
            BelongsToSettlement(settlement),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 3);
                inventory
            },
            StorageAccess::Public,
        ))
        .id();

    harness.run_fixed_step(Duration::from_secs(1));

    harness
        .world_mut()
        .entity_mut(storage)
        .get_mut::<Inventory>()
        .unwrap()
        .add_stable(test_id("sticks"), 4);

    let summary = harness
        .world()
        .entity(settlement)
        .get::<SettlementStorageSummary>()
        .unwrap();
    assert_eq!(
        summary
            .get(test_id("sticks"))
            .map(|summary| summary.total_owned),
        Some(3)
    );

    harness.submit_request(InvalidateSettlementStorageSummariesRequest::new([storage]));
    harness.world_mut().run_schedule(Update);

    let summary = harness
        .world()
        .entity(settlement)
        .get::<SettlementStorageSummary>()
        .unwrap();
    assert_eq!(
        summary
            .get(test_id("sticks"))
            .map(|summary| summary.total_owned),
        Some(3),
        "Update alone should not advance the authoritative storage summary"
    );

    harness.run_fixed_step(Duration::from_secs(1));

    let summary = harness
        .world()
        .entity(settlement)
        .get::<SettlementStorageSummary>()
        .unwrap();
    assert_eq!(
        summary
            .get(test_id("sticks"))
            .map(|summary| summary.total_owned),
        Some(7)
    );
}

#[test]
fn reservation_release_request_despawns_matching_reservations_in_economy_phase() {
    let mut harness = strict_runtime_harness();
    let settlement = harness
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1), "Builders"))
        .id();
    let worker = harness
        .world_mut()
        .spawn((Citizen, BelongsToSettlement(settlement)))
        .id();
    let storage = harness
        .world_mut()
        .spawn((
            BelongsToSettlement(settlement),
            Inventory::default(),
            StorageAccess::Public,
        ))
        .id();
    let reservation = harness
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(storage),
            Reservation {
                resource: test_id("sticks"),
                amount: 4,
                kind: ReservationKind::Source,
                purpose: test_reservation_purpose("public_storage_source"),
            },
        ))
        .id();
    let other_storage = harness
        .world_mut()
        .spawn((
            BelongsToSettlement(settlement),
            Inventory::default(),
            StorageAccess::Public,
        ))
        .id();
    let unmatched_target = harness
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(other_storage),
            Reservation {
                resource: test_id("sticks"),
                amount: 2,
                kind: ReservationKind::Source,
                purpose: test_reservation_purpose("public_storage_source"),
            },
        ))
        .id();
    let unmatched_resource = harness
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(storage),
            Reservation {
                resource: test_id("stone"),
                amount: 1,
                kind: ReservationKind::Source,
                purpose: test_reservation_purpose("public_storage_source"),
            },
        ))
        .id();

    harness.submit_request(ReleaseWorkerReservationsRequest::new(
        worker,
        ReservationKind::Source,
        storage,
        &[test_reservation_purpose("public_storage_source")],
        Some(test_id("sticks")),
    ));
    harness.run_fixed_step(Duration::from_secs(1));

    assert!(reservation_released(harness.world(), reservation));
    assert!(!reservation_released(harness.world(), unmatched_target));
    assert!(!reservation_released(harness.world(), unmatched_resource));
}

#[test]
fn reservation_release_request_emitted_during_activity_execution_drains_in_next_economy_phase() {
    let mut harness = strict_runtime_harness();
    let settlement = harness
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1), "Builders"))
        .id();
    let worker = harness
        .world_mut()
        .spawn((Citizen, BelongsToSettlement(settlement)))
        .id();
    let storage = harness
        .world_mut()
        .spawn((
            BelongsToSettlement(settlement),
            Inventory::default(),
            StorageAccess::Public,
        ))
        .id();
    let reservation = harness
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(storage),
            Reservation {
                resource: test_id("sticks"),
                amount: 4,
                kind: ReservationKind::Source,
                purpose: test_reservation_purpose("public_storage_source"),
            },
        ))
        .id();
    let purpose = test_reservation_purpose("public_storage_source");
    let resource = test_id("sticks");
    // Simulate emission from activity execution (Ai phase), which runs after the Economy phase
    // that drains the requests. The release should therefore not be applied until the next
    // fixed step's Economy phase.
    harness.app_mut().add_systems(
        FixedUpdate,
        (move |mut requests: MessageWriter<ReleaseWorkerReservationsRequest>,
               mut emitted: Local<bool>| {
            if *emitted {
                return;
            }
            requests.write(ReleaseWorkerReservationsRequest::new(
                worker,
                ReservationKind::Source,
                storage,
                &[purpose],
                Some(resource),
            ));
            *emitted = true;
        })
        .in_set(GameplaySimulationSet::Ai),
    );

    // First fixed step: Economy phase drains nothing (no request yet), Ai phase emits the request.
    advance_fixed_time(harness.world_mut(), Duration::from_secs(1));
    harness.world_mut().run_schedule(FixedUpdate);
    assert!(!reservation_released(harness.world(), reservation));

    // Second fixed step: Economy phase drains the emitted request.
    advance_fixed_time(harness.world_mut(), Duration::from_secs(1));
    harness.world_mut().run_schedule(FixedUpdate);
    assert!(reservation_released(harness.world(), reservation));

    harness.run_fixed_step(Duration::from_secs(1));
    assert!(reservation_released(harness.world(), reservation));
}

#[test]
fn reservation_release_request_preserves_destination_target_and_resource_filters() {
    let mut harness = strict_runtime_harness();
    let settlement = harness
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1), "Builders"))
        .id();
    let worker = harness
        .world_mut()
        .spawn((Citizen, BelongsToSettlement(settlement)))
        .id();
    let workstation = harness
        .world_mut()
        .spawn((BelongsToSettlement(settlement),))
        .id();
    let matching = harness
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(workstation),
            Reservation {
                resource: test_id("sticks"),
                amount: 4,
                kind: ReservationKind::Destination,
                purpose: test_reservation_purpose("workstation_input_demand"),
            },
        ))
        .id();
    let other_workstation = harness
        .world_mut()
        .spawn((BelongsToSettlement(settlement),))
        .id();
    let unmatched_target = harness
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(other_workstation),
            Reservation {
                resource: test_id("sticks"),
                amount: 1,
                kind: ReservationKind::Destination,
                purpose: test_reservation_purpose("workstation_input_demand"),
            },
        ))
        .id();
    let unmatched_resource = harness
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(workstation),
            Reservation {
                resource: test_id("stone"),
                amount: 1,
                kind: ReservationKind::Destination,
                purpose: test_reservation_purpose("workstation_input_demand"),
            },
        ))
        .id();

    harness.submit_request(ReleaseWorkerReservationsRequest::new(
        worker,
        ReservationKind::Destination,
        workstation,
        &[test_reservation_purpose("workstation_input_demand")],
        Some(test_id("sticks")),
    ));
    harness.run_fixed_step(Duration::from_secs(1));

    assert!(reservation_released(harness.world(), matching));
    assert!(!reservation_released(harness.world(), unmatched_target));
    assert!(!reservation_released(harness.world(), unmatched_resource));
}

#[test]
fn destination_reservation_release_request_preserves_storage_summary_projection() {
    let mut harness = strict_runtime_harness();
    let settlement = harness
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1), "Builders"))
        .id();
    let worker = harness
        .world_mut()
        .spawn((Citizen, BelongsToSettlement(settlement)))
        .id();
    let sticks = test_id("sticks");
    let storage = harness
        .world_mut()
        .spawn((
            BelongsToSettlement(settlement),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(sticks, 10);
                inventory
            },
            StorageAccess::Public,
        ))
        .id();
    let reservation = harness
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(storage),
            Reservation {
                resource: sticks,
                amount: 3,
                kind: ReservationKind::Destination,
                purpose: test_reservation_purpose("public_storage_capacity"),
            },
        ))
        .id();

    harness.run_fixed_step(Duration::from_secs(1));

    let summary = harness
        .world()
        .get::<SettlementStorageSummary>(settlement)
        .unwrap();
    let sticks_summary = summary.get(sticks).unwrap();
    assert_eq!(sticks_summary.total_owned, 10);
    assert_eq!(sticks_summary.fetchable_public, 10);
    assert_eq!(sticks_summary.reserved_or_committed, 0);

    harness.submit_request(ReleaseWorkerReservationsRequest::new(
        worker,
        ReservationKind::Destination,
        storage,
        &[test_reservation_purpose("public_storage_capacity")],
        Some(sticks),
    ));
    // The release drains in the Economy phase of FixedUpdate.
    harness.run_fixed_step(Duration::from_secs(1));
    assert!(reservation_released(harness.world(), reservation));

    let summary = harness
        .world()
        .get::<SettlementStorageSummary>(settlement)
        .unwrap();
    let sticks_summary = summary.get(sticks).unwrap();
    assert_eq!(sticks_summary.total_owned, 10);
    assert_eq!(sticks_summary.fetchable_public, 10);
    assert_eq!(sticks_summary.reserved_or_committed, 0);
}

#[test]
fn worker_carry_state_request_applies_in_fixed_economy_phase() {
    let mut harness = strict_runtime_harness();
    let settlement = harness
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1), "Builders"))
        .id();
    let worker = harness
        .world_mut()
        .spawn((
            Citizen,
            BelongsToSettlement(settlement),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 2);
                inventory
            },
            StorageAccess::InTransit,
            NeedsPublicStorageHauling,
            SuppressPublicStorageHaulJobs,
        ))
        .id();

    harness
        .world_mut()
        .entity_mut(worker)
        .insert(UpdateWorkerCarryStateRequest::new(
            worker, None, false, false, true,
        ));
    harness.run_fixed_step(Duration::from_secs(1));

    let worker_ref = harness.world().entity(worker);
    assert!(!worker_ref.contains::<Inventory>());
    assert!(!worker_ref.contains::<StorageAccess>());
    assert!(!worker_ref.contains::<NeedsPublicStorageHauling>());
    assert!(!worker_ref.contains::<SuppressPublicStorageHaulJobs>());
    assert!(!worker_ref.contains::<UpdateWorkerCarryStateRequest>());
}

#[test]
fn worker_carry_state_request_inserted_during_ai_phase_applies_within_same_fixed_step() {
    let mut harness = strict_runtime_harness();
    let settlement = harness
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(2), "Builders"))
        .id();
    let worker = harness
        .world_mut()
        .spawn((
            Citizen,
            BelongsToSettlement(settlement),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 2);
                inventory
            },
            StorageAccess::InTransit,
            NeedsPublicStorageHauling,
            SuppressPublicStorageHaulJobs,
        ))
        .id();

    // Simulate a carry state request inserted during the Ai phase (after Economy runs).
    harness.app_mut().add_systems(
        FixedUpdate,
        (move |mut emitted: Local<bool>, mut commands: Commands| {
            if *emitted {
                return;
            }
            commands
                .entity(worker)
                .insert(UpdateWorkerCarryStateRequest::new(
                    worker, None, false, false, true,
                ));
            *emitted = true;
        })
        .in_set(crate::gameplay::ai::AiFixedSet::Decide),
    );

    // A request inserted during the Ai phase should be observed and applied before the fixed
    // step finishes.
    advance_fixed_time(harness.world_mut(), Duration::from_secs(1));
    harness.world_mut().run_schedule(FixedUpdate);

    let worker_ref = harness.world().entity(worker);
    assert!(!worker_ref.contains::<Inventory>());
    assert!(!worker_ref.contains::<StorageAccess>());
    assert!(!worker_ref.contains::<NeedsPublicStorageHauling>());
    assert!(!worker_ref.contains::<SuppressPublicStorageHaulJobs>());
    assert!(!worker_ref.contains::<UpdateWorkerCarryStateRequest>());
}

#[test]
fn worker_carry_state_request_replacement_applies_latest_payload() {
    let mut harness = strict_runtime_harness();
    let settlement = harness
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(3), "Builders"))
        .id();
    let worker = harness
        .world_mut()
        .spawn((
            Citizen,
            BelongsToSettlement(settlement),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 2);
                inventory
            },
            StorageAccess::InTransit,
            NeedsPublicStorageHauling,
            SuppressPublicStorageHaulJobs,
        ))
        .id();

    harness
        .world_mut()
        .entity_mut(worker)
        .insert(UpdateWorkerCarryStateRequest::new(
            worker,
            Some(authored_storage_access(
                storage_access_role_ids::WORKER_CARRY,
            )),
            true,
            false,
            false,
        ));
    harness
        .world_mut()
        .entity_mut(worker)
        .insert(UpdateWorkerCarryStateRequest::new(
            worker, None, false, false, true,
        ));

    harness.run_fixed_step(Duration::from_secs(1));

    let worker_ref = harness.world().entity(worker);
    assert!(!worker_ref.contains::<Inventory>());
    assert!(!worker_ref.contains::<StorageAccess>());
    assert!(!worker_ref.contains::<NeedsPublicStorageHauling>());
    assert!(!worker_ref.contains::<SuppressPublicStorageHaulJobs>());
    assert!(!worker_ref.contains::<UpdateWorkerCarryStateRequest>());
}

#[test]
fn invalid_worker_carry_state_request_is_consumed_after_warning() {
    let mut app = App::new();
    enable_strict_ecs_error_handler(&mut app);
    app.add_plugins(EconomyRuntimeRequestsPlugin);

    let worker = app.world_mut().spawn((Citizen, StorageAccess::Public)).id();
    app.world_mut()
        .entity_mut(worker)
        .insert(UpdateWorkerCarryStateRequest::new(
            worker,
            Some(authored_storage_access(
                storage_access_role_ids::WORKER_CARRY,
            )),
            false,
            false,
            false,
        ));

    app.world_mut().run_schedule(FixedUpdate);

    let worker_ref = app.world().entity(worker);
    assert_eq!(
        worker_ref.get::<StorageAccess>(),
        Some(&StorageAccess::Public)
    );
    assert!(!worker_ref.contains::<UpdateWorkerCarryStateRequest>());
}

#[test]
fn stale_reservation_release_request_after_owner_despawn_is_a_noop_under_strict_handler() {
    let mut harness = strict_runtime_harness();
    let settlement = harness
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(9), "Cleanup"))
        .id();
    let worker = harness
        .world_mut()
        .spawn((Citizen, BelongsToSettlement(settlement)))
        .id();
    let storage = harness
        .world_mut()
        .spawn((
            BelongsToSettlement(settlement),
            Inventory::default(),
            StorageAccess::Public,
        ))
        .id();
    let reservation = harness
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(storage),
            Reservation {
                resource: test_id("sticks"),
                amount: 1,
                kind: ReservationKind::Source,
                purpose: test_reservation_purpose("public_storage_source"),
            },
        ))
        .id();

    harness.world_mut().despawn(worker);
    // The HeldByReservationOwner linked_spawn relationship tears the
    // reservation down synchronously inside World::despawn.
    assert!(!harness.world().entities().contains(reservation));

    harness.submit_request(ReleaseWorkerReservationsRequest::new(
        worker,
        ReservationKind::Source,
        storage,
        &[test_reservation_purpose("public_storage_source")],
        Some(test_id("sticks")),
    ));
    harness.run_fixed_step(Duration::from_secs(1));

    assert!(!harness.world().entities().contains(reservation));
    assert!(harness.world().get_entity(storage).is_ok());
}
