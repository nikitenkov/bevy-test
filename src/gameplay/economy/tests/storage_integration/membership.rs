use super::*;

#[test]
fn settlement_storage_members_index_tracks_insert_transfer_removal_and_despawn() {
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
    let doomed = app
        .world_mut()
        .spawn((
            BelongsToSettlement(beta),
            StorageAccess::Restricted,
            Inventory::default(),
        ))
        .id();

    run_storage_integration_step(&mut app);

    assert!(
        app.world()
            .get::<SettlementStorageMembers>(alpha)
            .unwrap()
            .contains(storage)
    );
    assert!(
        app.world()
            .get::<SettlementStorageMembers>(beta)
            .unwrap()
            .contains(doomed)
    );

    app.world_mut()
        .entity_mut(storage)
        .insert(BelongsToSettlement(beta));

    run_storage_integration_step(&mut app);

    assert!(
        app.world()
            .get::<SettlementStorageMembers>(alpha)
            .is_none_or(|members| !members.contains(storage))
    );
    assert!(
        app.world()
            .get::<SettlementStorageMembers>(beta)
            .unwrap()
            .contains(storage)
    );

    app.world_mut()
        .entity_mut(storage)
        .remove::<StorageAccess>();
    app.world_mut().despawn(doomed);

    run_storage_integration_step(&mut app);

    assert!(
        app.world()
            .get::<SettlementStorageMembers>(beta)
            .is_none_or(|members| !members.contains(storage)),
        "removing storage access should evict the storage from the settlement-local index"
    );
    assert!(
        app.world()
            .get::<SettlementStorageMembers>(beta)
            .is_none_or(|members| !members.contains(doomed)),
        "despawning a storage should remove it from the settlement-local index"
    );
}

#[test]
fn settlement_reservation_members_index_tracks_insert_transfer_and_removal() {
    let mut app = storage_integration_app();

    let alpha = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1), "Alpha"))
        .id();
    let beta = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(2), "Beta"))
        .id();
    let target = app
        .world_mut()
        .spawn((
            BelongsToSettlement(alpha),
            StorageAccess::Public,
            Inventory::default(),
        ))
        .id();
    let sticks = test_id("sticks");
    let reservation = app
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(alpha),
            ReservesTarget(target),
            Reservation {
                resource: sticks,
                amount: 2,
                kind: ReservationKind::Source,
                purpose: test_reservation_purpose("public_storage_source"),
            },
        ))
        .id();

    run_storage_integration_step(&mut app);

    assert!(
        app.world()
            .get::<SettlementReservationMembers>(alpha)
            .unwrap()
            .contains(reservation)
    );

    app.world_mut()
        .entity_mut(target)
        .insert(BelongsToSettlement(beta));
    app.world_mut()
        .entity_mut(reservation)
        .insert(BelongsToSettlement(beta));

    run_storage_integration_step(&mut app);

    assert!(
        app.world()
            .get::<SettlementReservationMembers>(alpha)
            .is_none_or(|members| !members.contains(reservation))
    );
    assert!(
        app.world()
            .get::<SettlementReservationMembers>(beta)
            .unwrap()
            .contains(reservation)
    );

    app.world_mut()
        .entity_mut(reservation)
        .remove::<ResourceReservation>();

    run_storage_integration_step(&mut app);

    assert!(
        app.world()
            .get::<SettlementReservationMembers>(beta)
            .is_none_or(|members| !members.contains(reservation)),
        "removing the reservation marker should evict the entity from the settlement-local reservation index"
    );
}

#[test]
fn reservation_membership_transfer_rebuilds_old_and_new_settlement_summaries() {
    let mut app = storage_integration_app();

    let alpha = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1), "Alpha"))
        .id();
    let beta = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(2), "Beta"))
        .id();
    let alpha_storage = app
        .world_mut()
        .spawn((
            BelongsToSettlement(alpha),
            StorageAccess::Public,
            Inventory::default(),
        ))
        .id();
    let beta_storage = app
        .world_mut()
        .spawn((
            BelongsToSettlement(beta),
            StorageAccess::Public,
            Inventory::default(),
        ))
        .id();

    run_storage_integration_step(&mut app);

    let sticks = test_id("sticks");
    app.world_mut()
        .get_mut::<Inventory>(alpha_storage)
        .unwrap()
        .add_stable(sticks, 10);
    app.world_mut()
        .get_mut::<Inventory>(beta_storage)
        .unwrap()
        .add_stable(sticks, 5);

    run_storage_integration_step(&mut app);

    let reservation = app
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(alpha),
            ReservesTarget(alpha_storage),
            Reservation {
                resource: sticks,
                amount: 4,
                kind: ReservationKind::Source,
                purpose: test_reservation_purpose("public_storage_source"),
            },
        ))
        .id();

    run_storage_integration_step(&mut app);

    let alpha_summary = app.world().get::<SettlementStorageSummary>(alpha).unwrap();
    assert_eq!(
        alpha_summary.get(sticks),
        Some(&ResourceSummary {
            total_owned: 10,
            fetchable_public: 6,
            reserved_or_committed: 4,
        })
    );
    let beta_summary = app.world().get::<SettlementStorageSummary>(beta).unwrap();
    assert_eq!(
        beta_summary.get(sticks),
        Some(&ResourceSummary {
            total_owned: 5,
            fetchable_public: 5,
            reserved_or_committed: 0,
        })
    );

    app.world_mut()
        .entity_mut(reservation)
        .insert(BelongsToSettlement(beta));

    run_storage_integration_step(&mut app);

    assert_eq!(
        app.world()
            .entity(reservation)
            .get::<ReservationMemberOfSettlement>(),
        Some(&ReservationMemberOfSettlement(beta))
    );

    let alpha_summary = app.world().get::<SettlementStorageSummary>(alpha).unwrap();
    assert_eq!(
        alpha_summary.get(sticks),
        Some(&ResourceSummary {
            total_owned: 10,
            fetchable_public: 10,
            reserved_or_committed: 0,
        })
    );
    let beta_summary = app.world().get::<SettlementStorageSummary>(beta).unwrap();
    assert_eq!(
        beta_summary.get(sticks),
        Some(&ResourceSummary {
            total_owned: 5,
            fetchable_public: 1,
            reserved_or_committed: 4,
        })
    );
}
