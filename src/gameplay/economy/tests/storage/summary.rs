use super::*;

#[test]
fn summary_adds_inventory_with_public_access() {
    let fixture = storage_fixture();
    let mut summary = SettlementStorageSummary::default();
    let inventory = inventory_with(fixture.bundle_sticks, 100);

    SettlementStorageSummaryBuilder::add_inventory(&mut summary, &inventory, StorageAccess::Public);

    let summary =
        get_summary(&summary, fixture.bundle_sticks).expect("should have bundle_sticks summary");
    assert_eq!(summary.total_owned, 100);
    assert_eq!(summary.fetchable_public, 100);
    assert_eq!(summary.reserved_or_committed, 0);
}

#[test]
fn summary_adds_inventory_with_restricted_access() {
    let fixture = storage_fixture();
    let mut summary = SettlementStorageSummary::default();
    let inventory = inventory_with(fixture.bundle_sticks, 100);

    SettlementStorageSummaryBuilder::add_inventory(
        &mut summary,
        &inventory,
        StorageAccess::Restricted,
    );

    let summary =
        get_summary(&summary, fixture.bundle_sticks).expect("should have bundle_sticks summary");
    assert_eq!(summary.total_owned, 100);
    assert_eq!(summary.fetchable_public, 0);
    assert_eq!(summary.reserved_or_committed, 100);
}

#[test]
fn summary_adds_multiple_inventories_same_resource() {
    let fixture = storage_fixture();
    let mut summary = SettlementStorageSummary::default();

    SettlementStorageSummaryBuilder::add_inventory(
        &mut summary,
        &inventory_with(fixture.bundle_sticks, 50),
        StorageAccess::Public,
    );
    SettlementStorageSummaryBuilder::add_inventory(
        &mut summary,
        &inventory_with(fixture.bundle_sticks, 30),
        StorageAccess::Restricted,
    );
    SettlementStorageSummaryBuilder::add_inventory(
        &mut summary,
        &inventory_with(fixture.bundle_sticks, 20),
        StorageAccess::Public,
    );

    let summary =
        get_summary(&summary, fixture.bundle_sticks).expect("should have bundle_sticks summary");
    assert_eq!(summary.total_owned, 100);
    assert_eq!(summary.fetchable_public, 70);
    assert_eq!(summary.reserved_or_committed, 30);
}

#[test]
fn summary_workstation_buffers_treated_correctly() {
    use crate::gameplay::construction::workstation::WorkstationBuffers;

    let fixture = storage_fixture();
    let mut summary = SettlementStorageSummary::default();
    let mut buffers = WorkstationBuffers::default();
    buffers.input_mut().add_stable(fixture.timber_bundle, 30);
    buffers.output_mut().add_stable(fixture.river_stone, 20);

    SettlementStorageSummaryBuilder::add_inventory(
        &mut summary,
        buffers.input(),
        StorageAccess::CommittedDestination,
    );
    SettlementStorageSummaryBuilder::add_inventory(
        &mut summary,
        buffers.output(),
        StorageAccess::Restricted,
    );

    let wood_summary =
        get_summary(&summary, fixture.timber_bundle).expect("should have timber_bundle summary");
    assert_eq!(wood_summary.total_owned, 30);
    assert_eq!(wood_summary.fetchable_public, 0);
    assert_eq!(wood_summary.reserved_or_committed, 30);

    let stone_summary =
        get_summary(&summary, fixture.river_stone).expect("should have river_stone summary");
    assert_eq!(stone_summary.total_owned, 20);
    assert_eq!(stone_summary.fetchable_public, 0);
    assert_eq!(stone_summary.reserved_or_committed, 20);
}

#[test]
fn settlement_storage_summary_aggregates_inventories_by_access() {
    let fixture = storage_fixture();
    let mut summary = SettlementStorageSummary::default();

    let mut public_inventory = Inventory::default();
    public_inventory.add_stable(fixture.bundle_sticks, 10);
    public_inventory.add_stable(fixture.river_stone, 5);

    let mut restricted_inventory = Inventory::default();
    restricted_inventory.add_stable(fixture.bundle_sticks, 3);
    restricted_inventory.add_stable(fixture.campfire_meal, 2);

    SettlementStorageSummaryBuilder::add_inventory(
        &mut summary,
        &public_inventory,
        StorageAccess::Public,
    );
    SettlementStorageSummaryBuilder::add_inventory(
        &mut summary,
        &restricted_inventory,
        StorageAccess::Restricted,
    );

    assert_eq!(
        get_summary(&summary, fixture.bundle_sticks),
        Some(&ResourceSummary {
            total_owned: 13,
            fetchable_public: 10,
            reserved_or_committed: 3,
        })
    );
    assert_eq!(
        get_summary(&summary, fixture.river_stone),
        Some(&ResourceSummary {
            total_owned: 5,
            fetchable_public: 5,
            reserved_or_committed: 0,
        })
    );
    assert_eq!(
        get_summary(&summary, fixture.campfire_meal),
        Some(&ResourceSummary {
            total_owned: 2,
            fetchable_public: 0,
            reserved_or_committed: 2,
        })
    );
}

#[test]
fn settlement_storage_summary_aggregates_workstation_buffers() {
    use crate::gameplay::construction::workstation::WorkstationBuffers;

    let fixture = storage_fixture();
    let mut summary = SettlementStorageSummary::default();

    let mut buffers = WorkstationBuffers::default();
    buffers.input_mut().add_stable(fixture.bundle_sticks, 4);
    buffers.input_mut().add_stable(fixture.river_stone, 2);
    buffers.output_mut().add_stable(fixture.smoked_fish, 3);

    SettlementStorageSummaryBuilder::add_inventory(
        &mut summary,
        buffers.input(),
        StorageAccess::CommittedDestination,
    );
    SettlementStorageSummaryBuilder::add_inventory(
        &mut summary,
        buffers.output(),
        StorageAccess::Restricted,
    );

    assert_eq!(
        get_summary(&summary, fixture.bundle_sticks),
        Some(&ResourceSummary {
            total_owned: 4,
            fetchable_public: 0,
            reserved_or_committed: 4,
        })
    );
    assert_eq!(
        get_summary(&summary, fixture.river_stone),
        Some(&ResourceSummary {
            total_owned: 2,
            fetchable_public: 0,
            reserved_or_committed: 2,
        })
    );

    assert_eq!(
        get_summary(&summary, fixture.smoked_fish),
        Some(&ResourceSummary {
            total_owned: 3,
            fetchable_public: 0,
            reserved_or_committed: 3,
        })
    );
}

#[test]
fn settlement_storage_summary_handles_mixed_sources() {
    use crate::gameplay::construction::workstation::WorkstationBuffers;

    let fixture = storage_fixture();
    let mut summary = SettlementStorageSummary::default();

    let mut public_inventory = Inventory::default();
    public_inventory.add_stable(fixture.bundle_sticks, 10);
    SettlementStorageSummaryBuilder::add_inventory(
        &mut summary,
        &public_inventory,
        StorageAccess::Public,
    );

    let mut committed_inventory = Inventory::default();
    committed_inventory.add_stable(fixture.bundle_sticks, 5);
    SettlementStorageSummaryBuilder::add_inventory(
        &mut summary,
        &committed_inventory,
        StorageAccess::CommittedDestination,
    );

    let mut buffers = WorkstationBuffers::default();
    buffers.input_mut().add_stable(fixture.bundle_sticks, 3);
    SettlementStorageSummaryBuilder::add_inventory(
        &mut summary,
        buffers.input(),
        StorageAccess::CommittedDestination,
    );
    SettlementStorageSummaryBuilder::add_inventory(
        &mut summary,
        buffers.output(),
        StorageAccess::Restricted,
    );

    SettlementStorageSummaryBuilder::apply_reservation(
        &mut summary,
        fixture.bundle_sticks,
        4,
        StorageAccess::Public,
    );

    assert_eq!(
        get_summary(&summary, fixture.bundle_sticks),
        Some(&ResourceSummary {
            total_owned: 18,
            fetchable_public: 6,
            reserved_or_committed: 12,
        })
    );
}

#[test]
fn settlement_storage_summary_iterates_all_resources() {
    let fixture = storage_fixture();
    let mut summary = SettlementStorageSummary::default();

    let mut inventory = Inventory::default();
    inventory.add_stable(fixture.bundle_sticks, 10);
    inventory.add_stable(fixture.river_stone, 5);
    SettlementStorageSummaryBuilder::add_inventory(&mut summary, &inventory, StorageAccess::Public);

    let collected: BTreeMap<_, _> = summary.iter().map(|(k, v)| (k, *v)).collect();

    assert_eq!(collected.len(), 2);
    assert!(collected.contains_key(&fixture.bundle_sticks));
    assert!(collected.contains_key(&fixture.river_stone));
}

#[test]
fn settlement_storage_summary_handles_empty_inventories() {
    let fixture = storage_fixture();
    let mut summary = SettlementStorageSummary::default();

    let empty_inventory = Inventory::default();
    SettlementStorageSummaryBuilder::add_inventory(
        &mut summary,
        &empty_inventory,
        StorageAccess::Public,
    );

    assert_eq!(get_summary(&summary, fixture.bundle_sticks), None);
    assert_eq!(summary.iter().count(), 0);
}
