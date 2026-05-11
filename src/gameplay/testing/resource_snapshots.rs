use crate::gameplay::catalog::default_resource_taxonomy_query_service;
use crate::gameplay::economy::{Inventory, ResourceCatalog};
use crate::gameplay::settlement::ResourceId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TestingResourceAmountSnapshot {
    pub resource: ResourceId,
    pub amount: u32,
}

pub fn inventory_resource_amount_snapshots(
    inventory: &Inventory,
) -> Vec<TestingResourceAmountSnapshot> {
    let resource_catalog = ResourceCatalog::load_from_assets()
        .expect("testing resource snapshots should load the resource catalog");
    let mut contents = inventory
        .iter()
        .filter_map(|(resource, amount)| {
            (amount > 0).then_some(TestingResourceAmountSnapshot { resource, amount })
        })
        .collect::<Vec<_>>();
    contents
        .sort_unstable_by_key(|entry| resource_catalog_order(&resource_catalog, entry.resource));
    contents
}

fn resource_catalog_order(resource_catalog: &ResourceCatalog, resource: ResourceId) -> usize {
    resource_catalog
        .iter()
        .position(|candidate| candidate == resource)
        .expect("testing resource snapshots should only sort catalog-authored resources")
}

pub fn map_inventory_resource_amount_snapshots<T>(
    inventory: &Inventory,
    mut map: impl FnMut(TestingResourceAmountSnapshot) -> T,
) -> Vec<T> {
    inventory_resource_amount_snapshots(inventory)
        .into_iter()
        .map(&mut map)
        .collect()
}

pub fn snapshot_resource_amount(
    contents: &[TestingResourceAmountSnapshot],
    resource: ResourceId,
) -> u32 {
    contents
        .iter()
        .find_map(|entry| (entry.resource == resource).then_some(entry.amount))
        .unwrap_or_default()
}

pub fn snapshot_ready_food_amount(
    contents: &[TestingResourceAmountSnapshot],
    resource_catalog: &ResourceCatalog,
) -> u32 {
    let taxonomy_queries = default_resource_taxonomy_query_service();
    contents
        .iter()
        .filter(|entry| taxonomy_queries.is_immediate_edible_food(resource_catalog, entry.resource))
        .map(|entry| entry.amount)
        .sum()
}

pub fn snapshot_stable_raw_food_potential_amount(
    contents: &[TestingResourceAmountSnapshot],
    resource_catalog: &ResourceCatalog,
) -> u32 {
    let taxonomy_queries = default_resource_taxonomy_query_service();
    contents
        .iter()
        .filter(|entry| {
            taxonomy_queries.has_convertible_food_potential(resource_catalog, entry.resource)
                && !taxonomy_queries.is_directly_consumable_food(resource_catalog, entry.resource)
        })
        .map(|entry| entry.amount)
        .sum()
}

pub fn snapshot_emergency_food_amount(
    contents: &[TestingResourceAmountSnapshot],
    resource_catalog: &ResourceCatalog,
) -> u32 {
    contents
        .iter()
        .filter(|entry| {
            resource_catalog.has_semantic(
                entry.resource,
                crate::gameplay::catalog::vanilla_ids::resource_semantics::LAST_RESORT_EDIBLE,
            )
        })
        .map(|entry| entry.amount)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    #[test]
    fn inventory_resource_amount_snapshots_drop_zero_amounts_and_sort_by_resource() {
        let mut inventory = Inventory::default();
        inventory.add_stable(test_id("stone"), 3);
        inventory.add_at_time(
            test_id("apples"),
            1,
            crate::gameplay::world::GameTime::default(),
            &crate::gameplay::world::GameTimeConfig::default(),
        );
        inventory.add_stable(test_id("sticks"), 0);
        inventory.add_at_time(
            test_id("berries"),
            4,
            crate::gameplay::world::GameTime::default(),
            &crate::gameplay::world::GameTimeConfig::default(),
        );

        assert_eq!(
            inventory_resource_amount_snapshots(&inventory),
            vec![
                TestingResourceAmountSnapshot {
                    resource: test_id("berries"),
                    amount: 4,
                },
                TestingResourceAmountSnapshot {
                    resource: test_id("apples"),
                    amount: 1,
                },
                TestingResourceAmountSnapshot {
                    resource: test_id("stone"),
                    amount: 3,
                },
            ]
        );
    }

    #[test]
    fn snapshot_resource_amount_returns_zero_when_resource_is_missing() {
        let contents = vec![TestingResourceAmountSnapshot {
            resource: test_id("stone"),
            amount: 3,
        }];

        assert_eq!(snapshot_resource_amount(&contents, test_id("stone")), 3);
        assert_eq!(snapshot_resource_amount(&contents, test_id("sticks")), 0);
    }

    #[test]
    fn snapshot_ready_food_amount_totals_only_edible_resources() {
        let resource_catalog = crate::gameplay::economy::test_resource_catalog();
        let contents = vec![
            TestingResourceAmountSnapshot {
                resource: test_id("berries"),
                amount: 2,
            },
            TestingResourceAmountSnapshot {
                resource: test_id("cooked_fish"),
                amount: 4,
            },
            TestingResourceAmountSnapshot {
                resource: test_id("barley_sheaf"),
                amount: 3,
            },
            TestingResourceAmountSnapshot {
                resource: test_id("stone"),
                amount: 7,
            },
        ];

        assert_eq!(snapshot_ready_food_amount(&contents, &resource_catalog), 6);
    }

    #[test]
    fn snapshot_food_security_amounts_keep_ready_stable_raw_and_emergency_stock_distinct() {
        let resource_catalog = crate::gameplay::economy::test_resource_catalog();
        let contents = vec![
            TestingResourceAmountSnapshot {
                resource: test_id("dried_fish"),
                amount: 4,
            },
            TestingResourceAmountSnapshot {
                resource: test_id("barley_grain"),
                amount: 6,
            },
            TestingResourceAmountSnapshot {
                resource: test_id("barley_sheaf"),
                amount: 3,
            },
        ];

        assert_eq!(snapshot_ready_food_amount(&contents, &resource_catalog), 4);
        assert_eq!(
            snapshot_stable_raw_food_potential_amount(&contents, &resource_catalog),
            6
        );
        assert_eq!(
            snapshot_emergency_food_amount(&contents, &resource_catalog),
            3
        );
    }
}
