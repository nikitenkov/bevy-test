use super::*;
use crate::gameplay::construction::workstation::WorkstationBuffers;

#[test]
fn settlement_storage_summary_integration_lifecycle() {
    let mut app = storage_integration_app();

    let settlement_entity = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(1),
            "Integration Test",
        ))
        .id();

    run_storage_integration_step(&mut app);

    {
        let summary = app
            .world()
            .get::<SettlementStorageSummary>(settlement_entity)
            .unwrap();
        assert_eq!(summary.iter().count(), 0, "Initial summary should be empty");
    }

    let storage_entity = app
        .world_mut()
        .spawn((
            BelongsToSettlement(settlement_entity),
            StorageAccess::Public,
            Inventory::default(),
        ))
        .id();

    run_storage_integration_step(&mut app);

    let sticks = test_id("sticks");
    app.world_mut()
        .get_mut::<Inventory>(storage_entity)
        .unwrap()
        .add_stable(sticks, 10);

    run_storage_integration_step(&mut app);

    {
        let summary = app
            .world()
            .get::<SettlementStorageSummary>(settlement_entity)
            .unwrap();
        let sticks = summary.get(sticks).expect("Should have sticks in summary");
        assert_eq!(sticks.total_owned, 10);
        assert_eq!(sticks.fetchable_public, 10);
    }

    let worker = app
        .world_mut()
        .spawn(CitizenBundle::new("Worker", settlement_entity))
        .id();
    app.world_mut().spawn((
        ResourceReservation,
        BelongsToSettlement(settlement_entity),
        HeldByReservationOwner(worker),
        ReservesTarget(storage_entity),
        Reservation {
            resource: sticks,
            amount: 4,
            kind: ReservationKind::Source,
            purpose: test_reservation_purpose("public_storage_source"),
        },
    ));

    run_storage_integration_step(&mut app);

    {
        let summary = app
            .world()
            .get::<SettlementStorageSummary>(settlement_entity)
            .unwrap();
        let sticks_summary = summary.get(sticks).unwrap();
        assert_eq!(sticks_summary.total_owned, 10);
        assert_eq!(sticks_summary.fetchable_public, 6, "10 - 4 reserved = 6");
        assert_eq!(sticks_summary.reserved_or_committed, 4);
    }

    app.world_mut().despawn(storage_entity);

    run_storage_integration_step(&mut app);

    {
        let summary = app
            .world()
            .get::<SettlementStorageSummary>(settlement_entity)
            .unwrap();
        assert_eq!(
            summary.iter().count(),
            0,
            "Summary should be empty after storage despawned"
        );
    }
}

#[test]
fn settlement_storage_summary_follows_storage_membership_transfer() {
    let mut app = storage_integration_app();

    let alpha = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1), "Alpha"))
        .id();
    let beta = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(2), "Beta"))
        .id();

    let storage = app
        .world_mut()
        .spawn((
            BelongsToSettlement(alpha),
            StorageAccess::Public,
            Inventory::default(),
        ))
        .id();

    run_storage_integration_step(&mut app);

    let sticks = test_id("sticks");
    app.world_mut()
        .get_mut::<Inventory>(storage)
        .unwrap()
        .add_stable(sticks, 12);

    run_storage_integration_step(&mut app);

    let alpha_summary = app.world().get::<SettlementStorageSummary>(alpha).unwrap();
    assert_eq!(
        alpha_summary.get(sticks).map(|summary| summary.total_owned),
        Some(12)
    );
    assert!(
        app.world()
            .get::<SettlementStorageSummary>(beta)
            .unwrap()
            .get(sticks)
            .is_none()
    );

    app.world_mut()
        .entity_mut(storage)
        .insert(BelongsToSettlement(beta));

    run_storage_integration_step(&mut app);

    let alpha_summary = app.world().get::<SettlementStorageSummary>(alpha).unwrap();
    assert!(
        alpha_summary.get(sticks).is_none(),
        "old settlement should be invalidated after transfer"
    );

    let beta_summary = app.world().get::<SettlementStorageSummary>(beta).unwrap();
    assert_eq!(
        beta_summary.get(sticks).map(|summary| summary.total_owned),
        Some(12),
        "new settlement should rebuild from the transferred contributor"
    );
}

#[test]
fn settlement_storage_summary_follows_worker_carry_membership_transfer() {
    let mut app = storage_integration_app();

    let alpha = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(11), "Alpha"))
        .id();
    let beta = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(12), "Beta"))
        .id();
    let sticks = test_id("sticks");
    let worker = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Courier", alpha),
            authored_storage_access(storage_access_role_ids::WORKER_CARRY),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(sticks, 4);
                inventory
            },
        ))
        .id();

    run_storage_integration_step(&mut app);

    let alpha_summary = app.world().get::<SettlementStorageSummary>(alpha).unwrap();
    let sticks_summary = alpha_summary.get(sticks).unwrap();
    assert_eq!(sticks_summary.total_owned, 4);
    assert_eq!(sticks_summary.fetchable_public, 0);
    assert_eq!(sticks_summary.reserved_or_committed, 4);
    assert!(
        app.world()
            .get::<SettlementStorageSummary>(beta)
            .unwrap()
            .get(sticks)
            .is_none()
    );

    app.world_mut()
        .entity_mut(worker)
        .insert(BelongsToSettlement(beta));

    run_storage_integration_step(&mut app);

    let alpha_summary = app.world().get::<SettlementStorageSummary>(alpha).unwrap();
    assert!(
        alpha_summary.get(sticks).is_none(),
        "old settlement should drop carried stock after membership transfer"
    );

    let beta_summary = app.world().get::<SettlementStorageSummary>(beta).unwrap();
    let sticks_summary = beta_summary.get(sticks).unwrap();
    assert_eq!(sticks_summary.total_owned, 4);
    assert_eq!(sticks_summary.fetchable_public, 0);
    assert_eq!(sticks_summary.reserved_or_committed, 4);
}

#[test]
fn settlement_storage_summary_clears_when_storage_membership_is_removed() {
    let mut app = storage_integration_app();

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(1),
            "Membership Removal",
        ))
        .id();
    let storage = app
        .world_mut()
        .spawn((
            BelongsToSettlement(settlement),
            StorageAccess::Public,
            Inventory::default(),
        ))
        .id();

    run_storage_integration_step(&mut app);

    let sticks = test_id("sticks");
    app.world_mut()
        .get_mut::<Inventory>(storage)
        .unwrap()
        .add_stable(sticks, 8);

    run_storage_integration_step(&mut app);

    assert_eq!(
        app.world()
            .get::<SettlementStorageSummary>(settlement)
            .unwrap()
            .get(sticks)
            .map(|summary| summary.total_owned),
        Some(8)
    );

    app.world_mut()
        .entity_mut(storage)
        .remove::<BelongsToSettlement>();

    run_storage_integration_step(&mut app);

    assert!(
        app.world()
            .get::<SettlementStorageSummary>(settlement)
            .unwrap()
            .get(sticks)
            .is_none(),
        "removing membership should invalidate the old settlement summary"
    );
}

#[test]
fn settlement_storage_summary_follows_workstation_buffer_membership_transfer() {
    let mut app = storage_integration_app();
    app.add_plugins(crate::gameplay::construction::ConstructionPlugin);

    let alpha = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1), "Alpha"))
        .id();
    let beta = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(2), "Beta"))
        .id();
    let workstation = app
        .world_mut()
        .spawn((BelongsToSettlement(alpha), Name::new("Workstation")))
        .id();
    let sticks = test_id("sticks");
    let stone = test_id("stone");
    let mut buffers = WorkstationBuffers::default();
    buffers.input_mut().add_stable(sticks, 5);
    buffers.output_mut().add_stable(stone, 3);
    install_workstation_buffer_entities(
        app.world_mut(),
        workstation,
        Some(BelongsToSettlement(alpha)),
        buffers,
    );

    run_storage_integration_step(&mut app);

    let alpha_summary = app.world().get::<SettlementStorageSummary>(alpha).unwrap();
    assert_eq!(
        alpha_summary.get(sticks).map(|summary| summary.total_owned),
        Some(5)
    );
    assert_eq!(
        alpha_summary.get(stone).map(|summary| summary.total_owned),
        Some(3)
    );

    app.world_mut()
        .entity_mut(workstation)
        .insert(BelongsToSettlement(beta));

    run_storage_integration_step(&mut app);

    let alpha_summary = app.world().get::<SettlementStorageSummary>(alpha).unwrap();
    assert!(
        alpha_summary.get(sticks).is_none(),
        "old settlement should drop transferred workstation input stock"
    );
    assert!(
        alpha_summary.get(stone).is_none(),
        "old settlement should drop transferred workstation output stock"
    );

    let beta_summary = app.world().get::<SettlementStorageSummary>(beta).unwrap();
    assert_eq!(
        beta_summary.get(sticks).map(|summary| summary.total_owned),
        Some(5)
    );
    assert_eq!(
        beta_summary.get(stone).map(|summary| summary.total_owned),
        Some(3)
    );
}

#[test]
fn settlement_storage_summary_updates_for_inventory_transfers_without_manual_invalidation() {
    let mut app = storage_integration_app();

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(3),
            "Transfer Inventory Changes",
        ))
        .id();
    let sticks = test_id("sticks");
    let source = app
        .world_mut()
        .spawn((BelongsToSettlement(settlement), StorageAccess::Public, {
            let mut inventory = Inventory::default();
            inventory.add_stable(sticks, 4);
            inventory
        }))
        .id();
    let destination = app
        .world_mut()
        .spawn((
            BelongsToSettlement(settlement),
            StorageAccess::Restricted,
            Inventory::default(),
        ))
        .id();

    run_storage_integration_step(&mut app);

    {
        let summary = app
            .world()
            .get::<SettlementStorageSummary>(settlement)
            .unwrap();
        let sticks_summary = summary.get(sticks).unwrap();
        assert_eq!(sticks_summary.total_owned, 4);
        assert_eq!(sticks_summary.fetchable_public, 4);
        assert_eq!(sticks_summary.reserved_or_committed, 0);
    }

    let moved = app
        .world_mut()
        .get_mut::<Inventory>(source)
        .unwrap()
        .take(sticks, 2);
    app.world_mut()
        .get_mut::<Inventory>(destination)
        .unwrap()
        .add_stacks(sticks, moved);

    run_storage_integration_step(&mut app);

    let summary = app
        .world()
        .get::<SettlementStorageSummary>(settlement)
        .unwrap();
    let sticks_summary = summary.get(sticks).unwrap();
    assert_eq!(sticks_summary.total_owned, 4);
    assert_eq!(sticks_summary.fetchable_public, 2);
    assert_eq!(sticks_summary.reserved_or_committed, 2);
}

#[test]
fn settlement_storage_summary_updates_for_storage_access_changes_without_manual_invalidation() {
    let mut app = storage_integration_app();

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(4),
            "Access Change Summary",
        ))
        .id();
    let sticks = test_id("sticks");
    let storage = app
        .world_mut()
        .spawn((
            BelongsToSettlement(settlement),
            StorageAccess::Restricted,
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(sticks, 6);
                inventory
            },
        ))
        .id();

    run_storage_integration_step(&mut app);

    {
        let summary = app
            .world()
            .get::<SettlementStorageSummary>(settlement)
            .unwrap();
        let sticks_summary = summary.get(sticks).unwrap();
        assert_eq!(sticks_summary.total_owned, 6);
        assert_eq!(sticks_summary.fetchable_public, 0);
        assert_eq!(sticks_summary.reserved_or_committed, 6);
    }

    app.world_mut()
        .entity_mut(storage)
        .insert(StorageAccess::Public);

    run_storage_integration_step(&mut app);

    let summary = app
        .world()
        .get::<SettlementStorageSummary>(settlement)
        .unwrap();
    let sticks_summary = summary.get(sticks).unwrap();
    assert_eq!(sticks_summary.total_owned, 6);
    assert_eq!(sticks_summary.fetchable_public, 6);
    assert_eq!(sticks_summary.reserved_or_committed, 0);
}

#[test]
fn settlement_storage_summary_updates_for_spoilage_changes_without_manual_invalidation() {
    let mut app = storage_integration_app();

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(5),
            "Spoilage Summary",
        ))
        .id();
    let raw_meat = test_id("raw_meat");
    let spoilage_time = GameTime::default().advance_by_duration(GameTimeDuration::from_hours(1));
    let storage = app
        .world_mut()
        .spawn((BelongsToSettlement(settlement), StorageAccess::Public, {
            let mut inventory = Inventory::default();
            inventory.add_stack(
                raw_meat,
                InventoryStack::with_spoilage_time(3, Some(spoilage_time)),
            );
            inventory
        }))
        .id();

    run_storage_integration_step(&mut app);

    assert_eq!(
        app.world()
            .get::<SettlementStorageSummary>(settlement)
            .unwrap()
            .get(raw_meat)
            .map(|summary| summary.total_owned),
        Some(3)
    );

    app.world_mut()
        .get_mut::<Inventory>(storage)
        .unwrap()
        .remove_spoiled_by_resource(spoilage_time);

    run_storage_integration_step(&mut app);

    assert!(
        app.world()
            .get::<SettlementStorageSummary>(settlement)
            .unwrap()
            .get(raw_meat)
            .is_none(),
        "spoiled stacks should be dropped from the refreshed summary"
    );
}

#[test]
fn settlement_storage_summary_updates_for_reservation_changes_without_manual_invalidation() {
    let mut app = storage_integration_app();

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(6),
            "Reservation Change Summary",
        ))
        .id();
    let worker = app
        .world_mut()
        .spawn(CitizenBundle::new("Worker", settlement))
        .id();
    let sticks = test_id("sticks");
    let storage = app
        .world_mut()
        .spawn((BelongsToSettlement(settlement), StorageAccess::Public, {
            let mut inventory = Inventory::default();
            inventory.add_stable(sticks, 10);
            inventory
        }))
        .id();
    let reservation = app
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(storage),
            Reservation {
                resource: sticks,
                amount: 2,
                kind: ReservationKind::Source,
                purpose: test_reservation_purpose("public_storage_source"),
            },
        ))
        .id();

    run_storage_integration_step(&mut app);

    {
        let summary = app
            .world()
            .get::<SettlementStorageSummary>(settlement)
            .unwrap();
        let sticks_summary = summary.get(sticks).unwrap();
        assert_eq!(sticks_summary.total_owned, 10);
        assert_eq!(sticks_summary.fetchable_public, 8);
        assert_eq!(sticks_summary.reserved_or_committed, 2);
    }

    app.world_mut().entity_mut(reservation).insert(Reservation {
        resource: sticks,
        amount: 6,
        kind: ReservationKind::Source,
        purpose: test_reservation_purpose("public_storage_source"),
    });

    run_storage_integration_step(&mut app);

    let summary = app
        .world()
        .get::<SettlementStorageSummary>(settlement)
        .unwrap();
    let sticks_summary = summary.get(sticks).unwrap();
    assert_eq!(sticks_summary.total_owned, 10);
    assert_eq!(sticks_summary.fetchable_public, 4);
    assert_eq!(sticks_summary.reserved_or_committed, 6);
}

#[test]
fn settlement_storage_summary_saturates_overlapping_source_reservations_on_shared_storage() {
    let mut app = storage_integration_app();

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(8),
            "Overlapping Reservations",
        ))
        .id();
    let first_worker = app
        .world_mut()
        .spawn(CitizenBundle::new("First Worker", settlement))
        .id();
    let second_worker = app
        .world_mut()
        .spawn(CitizenBundle::new("Second Worker", settlement))
        .id();
    let sticks = test_id("sticks");
    let storage = app
        .world_mut()
        .spawn((BelongsToSettlement(settlement), StorageAccess::Public, {
            let mut inventory = Inventory::default();
            inventory.add_stable(sticks, 10);
            inventory
        }))
        .id();
    for (worker, amount) in [(first_worker, 7), (second_worker, 6)] {
        app.world_mut().spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(storage),
            Reservation {
                resource: sticks,
                amount,
                kind: ReservationKind::Source,
                purpose: test_reservation_purpose("public_storage_source"),
            },
        ));
    }

    run_storage_integration_step(&mut app);

    let summary = app
        .world()
        .get::<SettlementStorageSummary>(settlement)
        .unwrap();
    let sticks_summary = summary.get(sticks).unwrap();
    assert_eq!(sticks_summary.total_owned, 10);
    assert_eq!(sticks_summary.fetchable_public, 0);
    assert_eq!(sticks_summary.reserved_or_committed, 10);
}

#[test]
fn settlement_storage_summary_ignores_destination_reservation_changes_without_manual_invalidation()
{
    let mut app = storage_integration_app();

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(7),
            "Destination Reservation Summary",
        ))
        .id();
    let worker = app
        .world_mut()
        .spawn(CitizenBundle::new("Worker", settlement))
        .id();
    let sticks = test_id("sticks");
    let storage = app
        .world_mut()
        .spawn((BelongsToSettlement(settlement), StorageAccess::Public, {
            let mut inventory = Inventory::default();
            inventory.add_stable(sticks, 10);
            inventory
        }))
        .id();
    let reservation = app
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(storage),
            Reservation {
                resource: sticks,
                amount: 2,
                kind: ReservationKind::Destination,
                purpose: test_reservation_purpose("public_storage_capacity"),
            },
        ))
        .id();

    run_storage_integration_step(&mut app);

    {
        let summary = app
            .world()
            .get::<SettlementStorageSummary>(settlement)
            .unwrap();
        let sticks_summary = summary.get(sticks).unwrap();
        assert_eq!(sticks_summary.total_owned, 10);
        assert_eq!(sticks_summary.fetchable_public, 10);
        assert_eq!(sticks_summary.reserved_or_committed, 0);
    }

    app.world_mut().entity_mut(reservation).insert(Reservation {
        resource: sticks,
        amount: 5,
        kind: ReservationKind::Destination,
        purpose: test_reservation_purpose("public_storage_capacity"),
    });

    run_storage_integration_step(&mut app);

    let summary = app
        .world()
        .get::<SettlementStorageSummary>(settlement)
        .unwrap();
    let sticks_summary = summary.get(sticks).unwrap();
    assert_eq!(sticks_summary.total_owned, 10);
    assert_eq!(sticks_summary.fetchable_public, 10);
    assert_eq!(sticks_summary.reserved_or_committed, 0);
}
