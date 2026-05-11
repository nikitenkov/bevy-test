use super::*;

#[test]
fn summary_applies_public_source_reservation() {
    let fixture = storage_fixture();
    let mut summary = SettlementStorageSummary::default();
    SettlementStorageSummaryBuilder::add_inventory(
        &mut summary,
        &inventory_with(fixture.bundle_sticks, 100),
        StorageAccess::Public,
    );

    SettlementStorageSummaryBuilder::apply_reservation(
        &mut summary,
        fixture.bundle_sticks,
        30,
        StorageAccess::Public,
    );

    let summary =
        get_summary(&summary, fixture.bundle_sticks).expect("should have bundle_sticks summary");
    assert_eq!(summary.total_owned, 100);
    assert_eq!(summary.fetchable_public, 70);
    assert_eq!(summary.reserved_or_committed, 30);
}

#[test]
fn summary_ignores_reservation_for_non_public_target() {
    let fixture = storage_fixture();
    let mut summary = SettlementStorageSummary::default();
    SettlementStorageSummaryBuilder::add_inventory(
        &mut summary,
        &inventory_with(fixture.bundle_sticks, 100),
        StorageAccess::Public,
    );

    SettlementStorageSummaryBuilder::apply_reservation(
        &mut summary,
        fixture.bundle_sticks,
        30,
        StorageAccess::Restricted,
    );

    let summary =
        get_summary(&summary, fixture.bundle_sticks).expect("should have bundle_sticks summary");
    assert_eq!(summary.total_owned, 100);
    assert_eq!(summary.fetchable_public, 100);
    assert_eq!(summary.reserved_or_committed, 0);
}

#[test]
fn summary_reservation_capped_at_available_public() {
    let fixture = storage_fixture();
    let mut summary = SettlementStorageSummary::default();
    SettlementStorageSummaryBuilder::add_inventory(
        &mut summary,
        &inventory_with(fixture.bundle_sticks, 50),
        StorageAccess::Public,
    );

    SettlementStorageSummaryBuilder::apply_reservation(
        &mut summary,
        fixture.bundle_sticks,
        100,
        StorageAccess::Public,
    );

    let summary =
        get_summary(&summary, fixture.bundle_sticks).expect("should have bundle_sticks summary");
    assert_eq!(summary.total_owned, 50);
    assert_eq!(summary.fetchable_public, 0);
    assert_eq!(summary.reserved_or_committed, 50);
}

#[test]
fn summary_ignores_reservation_for_missing_resource() {
    let fixture = storage_fixture();
    let mut summary = SettlementStorageSummary::default();

    SettlementStorageSummaryBuilder::apply_reservation(
        &mut summary,
        fixture.bundle_sticks,
        30,
        StorageAccess::Public,
    );

    assert!(get_summary(&summary, fixture.bundle_sticks).is_none());
}

#[test]
fn summary_apply_reservations_filters_non_source() {
    let fixture = storage_fixture();
    let mut summary = SettlementStorageSummary::default();
    SettlementStorageSummaryBuilder::add_inventory(
        &mut summary,
        &inventory_with(fixture.bundle_sticks, 100),
        StorageAccess::Public,
    );

    let adjustments = vec![ReservationAdjustment {
        resource: fixture.bundle_sticks,
        amount: 30,
        kind: ReservationKind::Destination,
        target_access: StorageAccess::Public,
    }];

    SettlementStorageSummaryBuilder::apply_reservations(&mut summary, adjustments.into_iter());

    let summary =
        get_summary(&summary, fixture.bundle_sticks).expect("should have bundle_sticks summary");
    assert_eq!(summary.total_owned, 100);
    assert_eq!(summary.fetchable_public, 100);
    assert_eq!(summary.reserved_or_committed, 0);
}

#[test]
fn summary_apply_reservations_filters_non_public_target() {
    let fixture = storage_fixture();
    let mut summary = SettlementStorageSummary::default();
    SettlementStorageSummaryBuilder::add_inventory(
        &mut summary,
        &inventory_with(fixture.bundle_sticks, 100),
        StorageAccess::Public,
    );

    let adjustments = vec![
        ReservationAdjustment {
            resource: fixture.bundle_sticks,
            amount: 10,
            kind: ReservationKind::Source,
            target_access: StorageAccess::Restricted,
        },
        ReservationAdjustment {
            resource: fixture.bundle_sticks,
            amount: 10,
            kind: ReservationKind::Source,
            target_access: StorageAccess::CommittedDestination,
        },
    ];

    SettlementStorageSummaryBuilder::apply_reservations(&mut summary, adjustments.into_iter());

    let summary =
        get_summary(&summary, fixture.bundle_sticks).expect("should have bundle_sticks summary");
    assert_eq!(summary.total_owned, 100);
    assert_eq!(summary.fetchable_public, 100);
    assert_eq!(summary.reserved_or_committed, 0);
}

#[test]
fn summary_apply_reservations_applies_only_public_source() {
    let fixture = storage_fixture();
    let mut summary = SettlementStorageSummary::default();
    SettlementStorageSummaryBuilder::add_inventory(
        &mut summary,
        &inventory_with(fixture.bundle_sticks, 100),
        StorageAccess::Public,
    );

    let adjustments = vec![
        ReservationAdjustment {
            resource: fixture.bundle_sticks,
            amount: 10,
            kind: ReservationKind::Source,
            target_access: StorageAccess::Restricted,
        },
        ReservationAdjustment {
            resource: fixture.bundle_sticks,
            amount: 10,
            kind: ReservationKind::Destination,
            target_access: StorageAccess::Public,
        },
        ReservationAdjustment {
            resource: fixture.bundle_sticks,
            amount: 25,
            kind: ReservationKind::Source,
            target_access: StorageAccess::Public,
        },
    ];

    SettlementStorageSummaryBuilder::apply_reservations(&mut summary, adjustments.into_iter());

    let summary =
        get_summary(&summary, fixture.bundle_sticks).expect("should have bundle_sticks summary");
    assert_eq!(summary.total_owned, 100);
    assert_eq!(summary.fetchable_public, 75);
    assert_eq!(summary.reserved_or_committed, 25);
}

#[test]
fn settlement_storage_summary_reservations_reduce_fetchable_public() {
    let fixture = storage_fixture();
    let mut summary = SettlementStorageSummary::default();

    let mut inventory = Inventory::default();
    inventory.add_stable(fixture.bundle_sticks, 10);
    SettlementStorageSummaryBuilder::add_inventory(&mut summary, &inventory, StorageAccess::Public);

    SettlementStorageSummaryBuilder::apply_reservation(
        &mut summary,
        fixture.bundle_sticks,
        4,
        StorageAccess::Public,
    );

    assert_eq!(
        get_summary(&summary, fixture.bundle_sticks),
        Some(&ResourceSummary {
            total_owned: 10,
            fetchable_public: 6,
            reserved_or_committed: 4,
        })
    );
}

#[test]
fn settlement_storage_summary_reservations_capped_at_fetchable() {
    let fixture = storage_fixture();
    let mut summary = SettlementStorageSummary::default();

    let mut inventory = Inventory::default();
    inventory.add_stable(fixture.bundle_sticks, 5);
    SettlementStorageSummaryBuilder::add_inventory(&mut summary, &inventory, StorageAccess::Public);

    SettlementStorageSummaryBuilder::apply_reservation(
        &mut summary,
        fixture.bundle_sticks,
        10,
        StorageAccess::Public,
    );

    assert_eq!(
        get_summary(&summary, fixture.bundle_sticks),
        Some(&ResourceSummary {
            total_owned: 5,
            fetchable_public: 0,
            reserved_or_committed: 5,
        })
    );
}

#[test]
fn settlement_storage_summary_reservations_ignored_for_non_public_targets() {
    let fixture = storage_fixture();
    let mut summary = SettlementStorageSummary::default();

    let mut inventory = Inventory::default();
    inventory.add_stable(fixture.bundle_sticks, 10);
    SettlementStorageSummaryBuilder::add_inventory(&mut summary, &inventory, StorageAccess::Public);

    SettlementStorageSummaryBuilder::apply_reservation(
        &mut summary,
        fixture.bundle_sticks,
        4,
        StorageAccess::Restricted,
    );
    SettlementStorageSummaryBuilder::apply_reservation(
        &mut summary,
        fixture.bundle_sticks,
        4,
        StorageAccess::CommittedDestination,
    );

    assert_eq!(
        get_summary(&summary, fixture.bundle_sticks),
        Some(&ResourceSummary {
            total_owned: 10,
            fetchable_public: 10,
            reserved_or_committed: 0,
        })
    );
}

#[test]
fn settlement_storage_summary_reservations_ignored_for_missing_resources() {
    let fixture = storage_fixture();
    let mut summary = SettlementStorageSummary::default();

    SettlementStorageSummaryBuilder::apply_reservation(
        &mut summary,
        fixture.bundle_sticks,
        4,
        StorageAccess::Public,
    );

    assert_eq!(get_summary(&summary, fixture.bundle_sticks), None);
}
