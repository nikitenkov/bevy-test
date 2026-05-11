use super::*;

#[test]
fn command_driven_storage_despawn_clears_summary_without_entity_command_errors() {
    let mut app = storage_integration_app();
    app.add_systems(Update, (despawn_marked_entities, transfer_marked_entities));

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(1),
            "Command Despawn",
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
        .add_stable(sticks, 6);

    run_storage_integration_step(&mut app);

    assert_eq!(
        app.world()
            .get::<SettlementStorageSummary>(settlement)
            .unwrap()
            .get(sticks)
            .map(|summary| summary.total_owned),
        Some(6)
    );

    app.world_mut().entity_mut(storage).insert(DespawnOnUpdate);

    run_storage_integration_step(&mut app);

    assert!(
        app.world()
            .get::<SettlementStorageMembers>(settlement)
            .is_none_or(|members| !members.contains(storage)),
        "command-driven despawn should remove the storage from the settlement-local index"
    );
    assert!(
        app.world()
            .get::<SettlementStorageSummary>(settlement)
            .unwrap()
            .get(sticks)
            .is_none(),
        "command-driven despawn should clear the departed storage from the summary"
    );
}

#[test]
fn command_driven_storage_membership_transfer_rebuilds_old_and_new_summaries() {
    let mut app = storage_integration_app();
    app.add_systems(Update, (despawn_marked_entities, transfer_marked_entities));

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
        .add_stable(sticks, 9);

    run_storage_integration_step(&mut app);

    assert_eq!(
        app.world()
            .get::<SettlementStorageSummary>(alpha)
            .unwrap()
            .get(sticks)
            .map(|summary| summary.total_owned),
        Some(9)
    );

    app.world_mut()
        .entity_mut(storage)
        .insert(TransferToSettlement(beta));

    run_storage_integration_step(&mut app);

    assert!(
        app.world()
            .get::<SettlementStorageSummary>(alpha)
            .unwrap()
            .get(sticks)
            .is_none(),
        "command-driven transfer should clear the old settlement summary"
    );
    assert_eq!(
        app.world()
            .get::<SettlementStorageSummary>(beta)
            .unwrap()
            .get(sticks)
            .map(|summary| summary.total_owned),
        Some(9),
        "command-driven transfer should rebuild the new settlement summary"
    );
}

#[test]
fn depleted_storage_waits_for_reservation_cleanup_then_despawns_without_command_errors() {
    let mut app = storage_integration_app();

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(3),
            "Depletable Storage",
        ))
        .id();
    let worker = app
        .world_mut()
        .spawn(CitizenBundle::new("Worker", settlement))
        .id();
    let sticks = test_id("sticks");
    let storage = app
        .world_mut()
        .spawn((
            BelongsToSettlement(settlement),
            DepletableStorage,
            StorageAccess::Public,
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(sticks, 2);
                inventory
            },
        ))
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
                amount: 1,
                kind: ReservationKind::Source,
                purpose: test_reservation_purpose("public_storage_source"),
            },
        ))
        .id();

    run_storage_integration_step(&mut app);

    app.world_mut()
        .get_mut::<Inventory>(storage)
        .unwrap()
        .remove(sticks, 2);

    run_storage_integration_step(&mut app);

    assert!(
        app.world().get_entity(storage).is_ok(),
        "targeted empty storage should survive until reservation bookkeeping clears"
    );

    app.world_mut().despawn(reservation);

    run_storage_integration_step(&mut app);

    assert!(
        app.world().get_entity(storage).is_err(),
        "empty depletable storage should despawn once reservation bookkeeping no longer targets it"
    );
    assert!(
        app.world()
            .get::<SettlementStorageMembers>(settlement)
            .is_none_or(|members| !members.contains(storage)),
        "depletable teardown should clear the settlement-local storage index"
    );
    assert!(
        app.world()
            .get::<SettlementStorageSummary>(settlement)
            .unwrap()
            .get(sticks)
            .is_none(),
        "depletable teardown should clear the departed storage from the summary"
    );
}
