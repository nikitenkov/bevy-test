use super::settlement_aggregation::{ReservationAdjustment, SettlementStorageContext};
use crate::prelude::*;

pub struct SettlementStorageSummaryBuilder;

impl SettlementStorageSummaryBuilder {
    /// Project one inventory into the summary using the storage access mode for its buckets.
    pub fn add_inventory(
        summary: &mut SettlementStorageSummary,
        inventory: &Inventory,
        access: StorageAccess,
    ) {
        accumulate_inventory_summary(summary, inventory, access);
    }

    /// Apply one reservation to the summary, only moving stock for public-fetchable targets.
    pub fn apply_reservation<R>(
        summary: &mut SettlementStorageSummary,
        resource: R,
        amount: u32,
        target_access: StorageAccess,
    ) where
        R: Into<ResourceId>,
    {
        if !target_access.is_public_fetchable() {
            return;
        }

        let resource = resource.into();
        let Some(entry) = summary.get_mut(resource) else {
            return;
        };

        let reserved = entry.fetchable_public.min(amount);
        if reserved == 0 {
            return;
        }

        entry.fetchable_public = entry.fetchable_public.saturating_sub(reserved);
        entry.reserved_or_committed = entry.reserved_or_committed.saturating_add(reserved);
    }

    /// Apply the reservation adjustments that affect public source availability.
    pub fn apply_reservations(
        summary: &mut SettlementStorageSummary,
        reservations: impl Iterator<Item = ReservationAdjustment>,
    ) {
        for adjustment in reservations {
            if adjustment.kind != ReservationKind::Source {
                continue;
            }

            Self::apply_reservation(
                summary,
                adjustment.resource,
                adjustment.amount,
                adjustment.target_access,
            );
        }
    }

    pub fn build(
        storage: &mut SettlementStorageContext,
        settlement: Entity,
    ) -> SettlementStorageSummary {
        let mut summary = SettlementStorageSummary::default();

        storage.for_each_inventory(settlement, |entry| {
            Self::add_inventory(&mut summary, entry.inventory, entry.access);
        });
        Self::apply_reservations(&mut summary, storage.reservation_adjustments(settlement));

        summary
    }
}

fn accumulate_inventory_summary(
    summary: &mut SettlementStorageSummary,
    inventory: &Inventory,
    access: StorageAccess,
) {
    for (resource, amount) in inventory.iter() {
        let entry = summary.get_or_default_mut(resource);
        entry.total_owned += amount;

        let (fetchable, reserved) = access.summary_contribution(amount);
        entry.fetchable_public += fetchable;
        entry.reserved_or_committed += reserved;
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::gameplay::economy::test_support::{
        EconomyTestContext, TestResourceCatalogAssetBuilder, resource_asset,
    };

    fn summary_fixture() -> EconomyTestContext {
        EconomyTestContext::from_resource_catalog_asset(
            TestResourceCatalogAssetBuilder::new()
                .with_resource(resource_asset(
                    "storage_bundle",
                    "Storage Bundle",
                    crate::gameplay::economy::ResourceFamily::from_authored_key("material"),
                ))
                .build(),
        )
        .expect("summary tests should compile their local economy fixture")
    }

    fn build_summary(world: &mut World, settlement: Entity) -> SettlementStorageSummary {
        let mut state = SystemState::<SettlementStorageContext>::new(world);
        let mut storage = state.get_mut(world);
        SettlementStorageSummaryBuilder::build(&mut storage, settlement)
    }

    #[test]
    fn add_inventory_projects_public_and_restricted_storage_differently() {
        let fixture = summary_fixture();
        let storage_bundle = fixture.resource("storage_bundle");
        let mut public_summary = SettlementStorageSummary::default();
        let mut restricted_summary = SettlementStorageSummary::default();
        let inventory = {
            let mut inventory = Inventory::default();
            inventory.add_stable(storage_bundle, 6);
            inventory
        };

        SettlementStorageSummaryBuilder::add_inventory(
            &mut public_summary,
            &inventory,
            StorageAccess::Public,
        );
        SettlementStorageSummaryBuilder::add_inventory(
            &mut restricted_summary,
            &inventory,
            StorageAccess::Restricted,
        );

        assert_eq!(
            public_summary.get(storage_bundle),
            Some(&ResourceSummary {
                total_owned: 6,
                fetchable_public: 6,
                reserved_or_committed: 0,
            })
        );
        assert_eq!(
            restricted_summary.get(storage_bundle),
            Some(&ResourceSummary {
                total_owned: 6,
                fetchable_public: 0,
                reserved_or_committed: 6,
            })
        );
    }

    #[test]
    fn apply_reservation_noops_for_non_public_targets() {
        let fixture = summary_fixture();
        let storage_bundle = fixture.resource("storage_bundle");
        let mut summary = SettlementStorageSummary::default();
        let mut inventory = Inventory::default();
        inventory.add_stable(storage_bundle, 8);
        SettlementStorageSummaryBuilder::add_inventory(
            &mut summary,
            &inventory,
            StorageAccess::Public,
        );

        SettlementStorageSummaryBuilder::apply_reservation(
            &mut summary,
            storage_bundle,
            3,
            StorageAccess::Restricted,
        );

        assert_eq!(
            summary.get(storage_bundle),
            Some(&ResourceSummary {
                total_owned: 8,
                fetchable_public: 8,
                reserved_or_committed: 0,
            })
        );
    }

    #[test]
    fn apply_reservations_filters_destination_adjustments() {
        let fixture = summary_fixture();
        let storage_bundle = fixture.resource("storage_bundle");
        let mut summary = SettlementStorageSummary::default();
        let mut inventory = Inventory::default();
        inventory.add_stable(storage_bundle, 10);
        SettlementStorageSummaryBuilder::add_inventory(
            &mut summary,
            &inventory,
            StorageAccess::Public,
        );

        SettlementStorageSummaryBuilder::apply_reservations(
            &mut summary,
            [
                ReservationAdjustment {
                    resource: storage_bundle,
                    amount: 2,
                    kind: ReservationKind::Destination,
                    target_access: StorageAccess::Public,
                },
                ReservationAdjustment {
                    resource: storage_bundle,
                    amount: 4,
                    kind: ReservationKind::Source,
                    target_access: StorageAccess::Public,
                },
            ]
            .into_iter(),
        );

        assert_eq!(
            summary.get(storage_bundle),
            Some(&ResourceSummary {
                total_owned: 10,
                fetchable_public: 6,
                reserved_or_committed: 4,
            })
        );
    }

    #[test]
    fn builder_aggregates_storage_and_public_reservations() {
        let fixture = summary_fixture();
        let storage_bundle = fixture.resource("storage_bundle");
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Alpha"))
            .id();
        let mut public_inventory = Inventory::default();
        public_inventory.add_stable(storage_bundle, 10);
        let public_storage = world
            .spawn((
                BelongsToSettlement(settlement),
                StorageMemberOfSettlement(settlement),
                StorageAccess::Public,
                public_inventory,
            ))
            .id();
        let mut restricted_inventory = Inventory::default();
        restricted_inventory.add_stable(storage_bundle, 4);
        world.spawn((
            BelongsToSettlement(settlement),
            StorageMemberOfSettlement(settlement),
            StorageAccess::Restricted,
            restricted_inventory,
        ));
        world.spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            ReservationMemberOfSettlement(settlement),
            ReservesTarget(public_storage),
            Reservation {
                resource: storage_bundle,
                amount: 3,
                kind: ReservationKind::Source,
                purpose: test_reservation_purpose("public_storage_source"),
            },
        ));

        let summary = build_summary(&mut world, settlement);
        let sticks = summary.get(storage_bundle).unwrap();

        assert_eq!(sticks.total_owned, 14);
        assert_eq!(sticks.fetchable_public, 7);
        assert_eq!(sticks.reserved_or_committed, 7);
    }

    #[test]
    fn builder_filters_contributors_to_the_requested_settlement() {
        let fixture = summary_fixture();
        let storage_bundle = fixture.resource("storage_bundle");
        let mut world = World::new();
        let alpha = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Alpha"))
            .id();
        let beta = world
            .spawn(SettlementBundle::new(SettlementId::new(2), "Beta"))
            .id();
        let mut alpha_inventory = Inventory::default();
        alpha_inventory.add_stable(storage_bundle, 5);
        world.spawn((
            BelongsToSettlement(alpha),
            StorageMemberOfSettlement(alpha),
            StorageAccess::Public,
            alpha_inventory,
        ));
        let mut beta_inventory = Inventory::default();
        beta_inventory.add_stable(storage_bundle, 9);
        world.spawn((
            BelongsToSettlement(beta),
            StorageMemberOfSettlement(beta),
            StorageAccess::Public,
            beta_inventory,
        ));

        let summary = build_summary(&mut world, alpha);

        assert_eq!(
            summary.get(storage_bundle).map(|sticks| sticks.total_owned),
            Some(5)
        );
    }
}
