mod policy;
mod reservations;
mod summary;

use crate::gameplay::economy::settlement_aggregation::ReservationAdjustment;
use crate::gameplay::economy::storage_summary_builder::SettlementStorageSummaryBuilder;
use crate::gameplay::economy::test_support::{
    EconomyTestContext, TestResourceCatalogAssetBuilder, resource_asset,
};
use crate::gameplay::economy::{
    Inventory, ReservationKind, StorageAccess, StorageAccessPolicy, StorageAccessPolicyRegistry,
    StorageAccessRole, storage_access_role_ids,
};
use crate::prelude::*;

#[derive(Debug, Clone)]
struct StorageFixture {
    bundle_sticks: ResourceId,
    river_stone: ResourceId,
    timber_bundle: ResourceId,
    campfire_meal: ResourceId,
    smoked_fish: ResourceId,
}

fn storage_fixture() -> StorageFixture {
    let context = EconomyTestContext::from_resource_catalog_asset(
        TestResourceCatalogAssetBuilder::new()
            .with_resource(resource_asset(
                "bundle_sticks",
                "Bundle Sticks",
                crate::gameplay::economy::ResourceFamily::from_authored_key("material"),
            ))
            .with_resource(resource_asset(
                "river_stone",
                "River Stone",
                crate::gameplay::economy::ResourceFamily::from_authored_key("material"),
            ))
            .with_resource(resource_asset(
                "timber_bundle",
                "Timber Bundle",
                crate::gameplay::economy::ResourceFamily::from_authored_key("material"),
            ))
            .with_resource(resource_asset(
                "campfire_meal",
                "Campfire Meal",
                crate::gameplay::economy::ResourceFamily::from_authored_key("food"),
            ))
            .with_resource(resource_asset(
                "smoked_fish",
                "Smoked Fish",
                crate::gameplay::economy::ResourceFamily::from_authored_key("food"),
            ))
            .build(),
    )
    .expect("storage tests should compile their local economy fixture");

    StorageFixture {
        bundle_sticks: context.resource("bundle_sticks"),
        river_stone: context.resource("river_stone"),
        timber_bundle: context.resource("timber_bundle"),
        campfire_meal: context.resource("campfire_meal"),
        smoked_fish: context.resource("smoked_fish"),
    }
}

fn inventory_with(resource: ResourceId, amount: u32) -> Inventory {
    let mut inventory = Inventory::default();
    inventory.add_stable(resource, amount);
    inventory
}

fn get_summary(
    summary: &SettlementStorageSummary,
    resource: ResourceId,
) -> Option<&ResourceSummary> {
    summary.get(resource)
}
