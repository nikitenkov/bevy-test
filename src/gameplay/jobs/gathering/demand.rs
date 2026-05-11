use crate::gameplay::catalog::economy_policy::ResourceProviderSet;
use crate::gameplay::jobs::demand::{
    FoodDemandSnapshot, FoodProcurementBucket, ResourceSink, SinkAwareDemand, SinkAwareDemandMap,
    derive_target_deficits,
};
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HarvestProviderPoolDemand<'a> {
    pub providers: ResourceProviderSet<'a>,
    pub amount: u32,
    pub sink: ResourceSink,
    pub bucket: FoodProcurementBucket,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HarvestDemandPlan<'a> {
    exact_demands: SinkAwareDemandMap,
    provider_pool_demands: Vec<HarvestProviderPoolDemand<'a>>,
}

impl<'a> HarvestDemandPlan<'a> {
    pub fn exact_demands_for_resource(&self, resource: ResourceId) -> &[SinkAwareDemand] {
        self.exact_demands.get(resource)
    }

    #[cfg(test)]
    pub fn get(&self, resource: ResourceId) -> &[SinkAwareDemand] {
        self.exact_demands_for_resource(resource)
    }

    pub fn provider_pool_demands(&self) -> &[HarvestProviderPoolDemand<'a>] {
        &self.provider_pool_demands
    }

    pub fn extend_exact_resources(&self, resources: &mut BTreeSet<ResourceId>) {
        resources.extend(self.exact_demands.iter_resources());
    }

    pub fn extend_resources(&self, resources: &mut BTreeSet<ResourceId>) {
        self.extend_exact_resources(resources);
        for demand in &self.provider_pool_demands {
            resources.extend(demand.providers.iter());
        }
    }

    #[cfg(test)]
    pub fn total_for_resource(&self, resource: ResourceId) -> u32 {
        self.exact_demands
            .total_for_resource(resource)
            .saturating_add(self.provider_pool_total_for_resource(resource))
    }

    pub fn exact_priority_for_demand(&self, demand: SinkAwareDemand) -> u32 {
        self.exact_demands.priority_for_demand(demand)
    }

    #[cfg(test)]
    pub fn priority_for_resource(&self, resource: ResourceId) -> u32 {
        self.exact_demands
            .priority_for_resource(resource)
            .saturating_add(self.provider_pool_total_for_resource(resource))
    }

    fn add_exact(&mut self, demand: SinkAwareDemand) {
        self.exact_demands.add(demand);
    }

    fn add_provider_pool(&mut self, demand: HarvestProviderPoolDemand<'a>) {
        if demand.amount == 0 {
            return;
        }
        self.provider_pool_demands.push(demand);
    }

    #[cfg(test)]
    fn provider_pool_total_for_resource(&self, resource: ResourceId) -> u32 {
        self.provider_pool_demands
            .iter()
            .filter(|demand| demand.providers.iter().any(|provider| provider == resource))
            .map(|demand| demand.amount)
            .fold(0_u32, u32::saturating_add)
    }
}

#[cfg(test)]
pub fn derive_harvest_resource_demands<'a>(
    summary: &SettlementStorageSummary,
    resource_targets: &SettlementResourceTargets,
    food_demand: &FoodDemandSnapshot,
    outstanding_construction: &[(Entity, ResourceId, u32)],
    economy_policy: &'a EconomyPolicy,
    resource_catalog: &ResourceCatalog,
    taxonomy_queries: &ResourceTaxonomyQueryService,
) -> HarvestDemandPlan<'a> {
    derive_harvest_resource_demands_with_public_capacity(
        summary,
        resource_targets,
        food_demand,
        outstanding_construction,
        true,
        u32::MAX,
        economy_policy,
        resource_catalog,
        taxonomy_queries,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn derive_harvest_resource_demands_with_public_capacity<'a>(
    summary: &SettlementStorageSummary,
    resource_targets: &SettlementResourceTargets,
    food_demand: &FoodDemandSnapshot,
    outstanding_construction: &[(Entity, ResourceId, u32)],
    has_public_storage: bool,
    public_available_capacity: u32,
    economy_policy: &'a EconomyPolicy,
    resource_catalog: &ResourceCatalog,
    taxonomy_queries: &ResourceTaxonomyQueryService,
) -> HarvestDemandPlan<'a> {
    let mut demands = HarvestDemandPlan::default();
    let target_deficits = derive_target_deficits(summary, resource_targets);
    let mut public_stock_exact_capacity = if !has_public_storage {
        u32::MAX
    } else if food_demand.direct_edible_deficit > 0 {
        0
    } else if public_available_capacity == 0 {
        u32::MAX
    } else {
        public_available_capacity.saturating_sub(food_demand.direct_edible_target)
    };

    // Add public stock demands from resource targets
    for (resource, deficit) in target_deficits {
        if should_defer_public_stock_target_for_last_resort_food(
            resource,
            food_demand,
            resource_catalog,
            taxonomy_queries,
        ) {
            continue;
        }
        let deficit = deficit.min(public_stock_exact_capacity);
        let accumulated = accumulate_sink_aware_demand(
            &mut demands,
            resource,
            deficit,
            ResourceSink::PublicStock,
            resource_catalog,
            taxonomy_queries,
        );
        public_stock_exact_capacity = public_stock_exact_capacity.saturating_sub(accumulated);
    }

    for request in food_demand.procurement_requests() {
        if request.amount == 0 {
            continue;
        }
        let providers = economy_policy.expect_resource_providers(request.selector_key);
        demands.add_provider_pool(HarvestProviderPoolDemand {
            providers,
            amount: request.amount,
            sink: ResourceSink::PublicStock,
            bucket: request.bucket,
        });
    }

    // Add construction demands with per-site sink identity. Site demand that is already supplied or
    // reserved is removed before this function by the planning snapshot builder.
    for (site, resource, amount) in outstanding_construction {
        accumulate_sink_aware_demand(
            &mut demands,
            *resource,
            *amount,
            ResourceSink::Construction { site: *site },
            resource_catalog,
            taxonomy_queries,
        );
    }

    demands
}

fn accumulate_sink_aware_demand(
    demands: &mut HarvestDemandPlan<'_>,
    resource: ResourceId,
    amount: u32,
    sink: ResourceSink,
    resource_catalog: &ResourceCatalog,
    taxonomy_queries: &ResourceTaxonomyQueryService,
) -> u32 {
    if amount == 0 || !taxonomy_queries.is_world_harvest(resource_catalog, resource) {
        return 0;
    }

    demands.add_exact(SinkAwareDemand {
        resource,
        amount,
        sink,
    });
    amount
}

fn should_defer_public_stock_target_for_last_resort_food(
    resource: ResourceId,
    food_demand: &FoodDemandSnapshot,
    resource_catalog: &ResourceCatalog,
    taxonomy_queries: &ResourceTaxonomyQueryService,
) -> bool {
    food_demand.direct_edible_target > 0
        && taxonomy_queries.is_directly_consumable_food(resource_catalog, resource)
        && !taxonomy_queries.is_immediate_edible_food(resource_catalog, resource)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derive_harvest_resource_demands_preserves_sink_aware_construction_identity() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let mut summary = SettlementStorageSummary::default();
        summary.set(
            test_id("sticks"),
            ResourceSummary {
                total_owned: 3,
                ..ResourceSummary::default()
            },
        );
        summary.set(
            test_id("berries"),
            ResourceSummary {
                total_owned: 1,
                ..ResourceSummary::default()
            },
        );
        summary.set(
            test_id("raw_fish"),
            ResourceSummary {
                total_owned: 2,
                ..ResourceSummary::default()
            },
        );
        summary.set(
            test_id("raw_meat"),
            ResourceSummary {
                total_owned: 1,
                ..ResourceSummary::default()
            },
        );

        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(4);
        targets.set(test_id("sticks"), 5);
        targets.set(test_id("stone"), 0);
        targets.set(test_id("wooden_harpoon"), 2);

        let site_a = Entity::from_raw_u32(100).unwrap();
        let site_b = Entity::from_raw_u32(101).unwrap();
        let construction = vec![
            (site_a, test_id("sticks"), 4),
            (site_b, test_id("sticks"), 3),
            (site_a, test_id("stone"), 7),
        ];

        let food_demand = FoodDemandSnapshot::default();
        let demands = derive_harvest_resource_demands(
            &summary,
            &targets,
            &food_demand,
            &construction,
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );

        // Total sticks demand: 2 for stock (5 target - 3 owned) + 4 for site_a + 3 for site_b = 9
        assert_eq!(demands.total_for_resource(test_id("sticks")), 9);
        assert_eq!(demands.priority_for_resource(test_id("sticks")), 6);
        // Total stone demand: 7 for site_a (no stock target, so only construction)
        assert_eq!(demands.total_for_resource(test_id("stone")), 7);
        assert_eq!(demands.priority_for_resource(test_id("stone")), 7);

        // Verify sink identity is preserved
        let sticks_demands = demands.get(test_id("sticks"));
        let public_stock_count = sticks_demands
            .iter()
            .filter(|d| matches!(d.sink, ResourceSink::PublicStock))
            .map(|d| d.amount)
            .sum::<u32>();
        let construction_a_count = sticks_demands
            .iter()
            .filter(|d| matches!(d.sink, ResourceSink::Construction { site } if site == site_a))
            .map(|d| d.amount)
            .sum::<u32>();
        let construction_b_count = sticks_demands
            .iter()
            .filter(|d| matches!(d.sink, ResourceSink::Construction { site } if site == site_b))
            .map(|d| d.amount)
            .sum::<u32>();

        assert_eq!(
            public_stock_count, 2,
            "public stock deficit should be 5 - 3 = 2"
        );
        assert_eq!(
            construction_a_count, 4,
            "site_a construction demand should be 4"
        );
        assert_eq!(
            construction_b_count, 3,
            "site_b construction demand should be 3"
        );

        // Verify site identity is preserved for stone
        let stone_demands = demands.get(test_id("stone"));
        assert_eq!(stone_demands.len(), 1);
        assert!(matches!(
            stone_demands[0].sink,
            ResourceSink::Construction { site } if site == site_a
        ));
        assert_eq!(stone_demands[0].amount, 7);
    }

    #[test]
    fn derive_harvest_resource_demands_preserves_construction_pressure_with_public_stock() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let mut summary = SettlementStorageSummary::default();
        summary.set(
            test_id("sticks"),
            ResourceSummary {
                total_owned: 5,
                fetchable_public: 5,
                ..ResourceSummary::default()
            },
        );
        let targets = SettlementResourceTargets::default();
        let food_demand = FoodDemandSnapshot::default();
        let site_a = Entity::from_raw_u32(100).unwrap();
        let site_b = Entity::from_raw_u32(101).unwrap();

        let demands = derive_harvest_resource_demands(
            &summary,
            &targets,
            &food_demand,
            &[
                (site_a, test_id("sticks"), 4),
                (site_b, test_id("sticks"), 3),
            ],
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );

        assert_eq!(
            demands.get(test_id("sticks")),
            &[
                SinkAwareDemand {
                    resource: test_id("sticks"),
                    amount: 3,
                    sink: ResourceSink::Construction { site: site_b },
                },
                SinkAwareDemand {
                    resource: test_id("sticks"),
                    amount: 4,
                    sink: ResourceSink::Construction { site: site_a },
                },
            ],
            "fetchable public stock should not erase construction requester identity"
        );
    }

    #[test]
    fn derive_harvest_resource_demands_keeps_targeted_public_stock_separate_from_construction() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let mut summary = SettlementStorageSummary::default();
        summary.set(
            test_id("sticks"),
            ResourceSummary {
                total_owned: 5,
                fetchable_public: 5,
                ..ResourceSummary::default()
            },
        );
        let mut targets = SettlementResourceTargets::default();
        targets.set(test_id("sticks"), 5);
        let food_demand = FoodDemandSnapshot::default();
        let site = Entity::from_raw_u32(100).unwrap();

        let demands = derive_harvest_resource_demands(
            &summary,
            &targets,
            &food_demand,
            &[(site, test_id("sticks"), 4)],
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );

        assert_eq!(
            demands.get(test_id("sticks")),
            &[SinkAwareDemand {
                resource: test_id("sticks"),
                amount: 4,
                sink: ResourceSink::Construction { site },
            }],
            "public stock protected by a resource target should not hide direct construction demand"
        );
    }

    #[test]
    fn derive_harvest_resource_demands_includes_food_and_stock_targets() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let mut summary = SettlementStorageSummary::default();
        summary.set(
            test_id("sticks"),
            ResourceSummary {
                total_owned: 3,
                ..ResourceSummary::default()
            },
        );

        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(4);
        targets.set(test_id("sticks"), 5);

        let food_demand = crate::gameplay::jobs::demand::build_food_demand_snapshot(
            &summary,
            &targets,
            2,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &crate::gameplay::crafting::test_recipe_catalog(),
        );
        let demands = derive_harvest_resource_demands(
            &summary,
            &targets,
            &food_demand,
            &[],
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );

        // Food demands should be present with PublicStock sink
        assert!(
            demands.total_for_resource(test_id("berries")) > 0,
            "berries demand should exist"
        );
        assert!(
            demands.total_for_resource(test_id("raw_fish")) > 0,
            "raw_fish demand should exist"
        );
        assert!(
            demands.total_for_resource(test_id("raw_meat")) > 0,
            "raw_meat demand should exist"
        );
        assert!(
            demands.total_for_resource(test_id("barley_sheaf")) > 0,
            "barley_sheaf demand should exist"
        );

        // All food demands should go to PublicStock
        for resource in [
            test_id("berries"),
            test_id("raw_fish"),
            test_id("raw_meat"),
            test_id("barley_sheaf"),
        ] {
            let resource_demands = demands.get(resource);
            assert!(
                resource_demands
                    .iter()
                    .all(|d| matches!(d.sink, ResourceSink::PublicStock)),
                "all {resource:?} demands should be for PublicStock"
            );
        }
    }

    #[test]
    fn derive_harvest_resource_demands_defers_last_resort_public_stock_targets() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let summary = SettlementStorageSummary::default();
        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(2);
        targets.set(test_id("barley_sheaf"), 4);
        targets.set(test_id("sticks"), 4);

        let mut food_demand = FoodDemandSnapshot::default();
        food_demand.direct_edible_target = 1;
        let demands = derive_harvest_resource_demands(
            &summary,
            &targets,
            &food_demand,
            &[],
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );

        assert!(
            demands.get(test_id("barley_sheaf")).is_empty(),
            "last-resort food targets should not exact-harvest into scarce public storage"
        );
        assert_eq!(
            demands.get(test_id("sticks")),
            &[SinkAwareDemand {
                resource: test_id("sticks"),
                amount: 4,
                sink: ResourceSink::PublicStock,
            }]
        );
    }

    #[test]
    fn derive_harvest_resource_demands_reserves_public_capacity_for_direct_food() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let summary = SettlementStorageSummary::default();
        let mut targets = SettlementResourceTargets::default();
        targets.set(test_id("sticks"), 12);
        targets.set(test_id("stone"), 8);
        let mut food_demand = FoodDemandSnapshot::default();
        food_demand.direct_edible_target = 8;
        food_demand.direct_edible_deficit = 8;

        let demands = derive_harvest_resource_demands_with_public_capacity(
            &summary,
            &targets,
            &food_demand,
            &[],
            true,
            16,
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );

        let public_stock_exact_amount = [test_id("sticks"), test_id("stone")]
            .into_iter()
            .flat_map(|resource| demands.get(resource))
            .filter(|demand| demand.sink == ResourceSink::PublicStock)
            .map(|demand| demand.amount)
            .sum::<u32>();

        assert_eq!(
            public_stock_exact_amount, 0,
            "public-stock exact harvest should not race direct edible demand for storage capacity"
        );
        assert!(
            demands
                .provider_pool_demands()
                .iter()
                .any(|demand| demand.bucket == FoodProcurementBucket::DirectEdibleHarvest),
            "direct edible procurement remains visible even while exact target demand is capped"
        );
    }

    #[test]
    fn derive_harvest_resource_demands_keeps_headroom_for_satisfied_direct_food_target() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let summary = SettlementStorageSummary::default();
        let mut targets = SettlementResourceTargets::default();
        targets.set(test_id("sticks"), 12);
        targets.set(test_id("stone"), 8);
        let mut food_demand = FoodDemandSnapshot::default();
        food_demand.direct_edible_target = 8;

        let demands = derive_harvest_resource_demands_with_public_capacity(
            &summary,
            &targets,
            &food_demand,
            &[],
            true,
            16,
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );

        let public_stock_exact_amount = [test_id("sticks"), test_id("stone")]
            .into_iter()
            .flat_map(|resource| demands.get(resource))
            .filter(|demand| demand.sink == ResourceSink::PublicStock)
            .map(|demand| demand.amount)
            .sum::<u32>();

        assert_eq!(
            public_stock_exact_amount, 8,
            "target stock harvests should leave public storage headroom for direct edible food"
        );
    }

    #[test]
    fn derive_harvest_resource_demands_keeps_full_storage_target_blockers_visible() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let summary = SettlementStorageSummary::default();
        let mut targets = SettlementResourceTargets::default();
        targets.set(test_id("sticks"), 4);
        let food_demand = FoodDemandSnapshot::default();

        let demands = derive_harvest_resource_demands_with_public_capacity(
            &summary,
            &targets,
            &food_demand,
            &[],
            true,
            0,
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );

        assert_eq!(
            demands.get(test_id("sticks")),
            &[SinkAwareDemand {
                resource: test_id("sticks"),
                amount: 4,
                sink: ResourceSink::PublicStock,
            }],
            "full storage should still leave a visible blocked exact harvest demand"
        );
    }

    #[test]
    fn derive_harvest_resource_demands_keeps_food_procurement_public_stock_with_competing_construction()
     {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let mut summary = SettlementStorageSummary::default();
        summary.set(
            test_id("sticks"),
            ResourceSummary {
                total_owned: 3,
                ..ResourceSummary::default()
            },
        );
        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(4);
        targets.set(test_id("sticks"), 5);

        let food_demand = crate::gameplay::jobs::demand::build_food_demand_snapshot(
            &summary,
            &targets,
            2,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &crate::gameplay::crafting::test_recipe_catalog(),
        );
        let site = Entity::from_raw_u32(77).unwrap();
        let demands = derive_harvest_resource_demands(
            &summary,
            &targets,
            &food_demand,
            &[(site, test_id("sticks"), 4)],
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );

        let expected_food_buckets = food_demand
            .procurement_requests()
            .into_iter()
            .filter(|request| request.amount > 0)
            .map(|request| request.bucket)
            .collect::<Vec<_>>();
        let actual_food_demands = demands.provider_pool_demands();

        assert_eq!(
            actual_food_demands.len(),
            expected_food_buckets.len(),
            "competing construction should not suppress food procurement provider pools"
        );
        for demand in actual_food_demands {
            assert!(
                matches!(demand.sink, ResourceSink::PublicStock),
                "food procurement should remain public stock even when construction also needs harvestable goods"
            );
            assert!(
                expected_food_buckets.contains(&demand.bucket),
                "unexpected food procurement bucket {:?} should not appear",
                demand.bucket
            );
        }

        assert!(
            demands
                .get(test_id("sticks"))
                .iter()
                .any(|d| matches!(d.sink, ResourceSink::Construction { site: demand_site } if demand_site == site)),
            "competing construction demand should keep its requester-scoped sink identity"
        );
    }

    #[test]
    fn derive_harvest_resource_demands_skips_zero_and_non_world_resources() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let mut summary = SettlementStorageSummary::default();
        summary.set(
            test_id("sticks"),
            ResourceSummary {
                total_owned: 10,
                ..ResourceSummary::default()
            },
        );
        summary.set(
            test_id("berries"),
            ResourceSummary {
                total_owned: 2,
                fetchable_public: 2,
                ..ResourceSummary::default()
            },
        );
        summary.set(
            test_id("raw_fish"),
            ResourceSummary {
                total_owned: 3,
                ..ResourceSummary::default()
            },
        );

        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(1);
        targets.set(test_id("sticks"), 5);
        targets.set(test_id("wooden_harpoon"), 4);
        let food_demand = crate::gameplay::jobs::demand::build_food_demand_snapshot(
            &summary,
            &targets,
            1,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &crate::gameplay::crafting::test_recipe_catalog(),
        );

        let demands = derive_harvest_resource_demands(
            &summary,
            &targets,
            &food_demand,
            &[],
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );

        assert_eq!(demands.total_for_resource(test_id("berries")), 0);
        assert_eq!(demands.total_for_resource(test_id("raw_fish")), 0);
        assert_eq!(demands.total_for_resource(test_id("raw_meat")), 0);
        assert_eq!(demands.total_for_resource(test_id("sticks")), 0);
        assert_eq!(demands.total_for_resource(test_id("wooden_harpoon")), 0);
    }

    #[test]
    fn derive_harvest_resource_demands_skips_raw_food_when_cooked_reserves_cover_outputs() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let mut summary = SettlementStorageSummary::default();
        summary.set(
            test_id("cooked_fish"),
            ResourceSummary {
                total_owned: 4,
                fetchable_public: 4,
                ..ResourceSummary::default()
            },
        );
        summary.set(
            test_id("dried_meat"),
            ResourceSummary {
                total_owned: 2,
                fetchable_public: 2,
                ..ResourceSummary::default()
            },
        );

        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(3);
        let food_demand = crate::gameplay::jobs::demand::build_food_demand_snapshot(
            &summary,
            &targets,
            2,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &crate::gameplay::crafting::test_recipe_catalog(),
        );

        let demands = derive_harvest_resource_demands(
            &summary,
            &targets,
            &food_demand,
            &[],
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );

        assert_eq!(food_demand.fresh_deficit, 0);
        assert_eq!(food_demand.preserved_deficit, 0);
        assert_eq!(food_demand.survival_deficit, 0);
        assert_eq!(demands.total_for_resource(test_id("raw_fish")), 0);
        assert_eq!(demands.total_for_resource(test_id("raw_meat")), 0);
    }

    #[test]
    fn derive_harvest_resource_demands_keeps_direct_harvest_visible_when_owned_raw_fish_can_be_processed()
     {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let mut summary = SettlementStorageSummary::default();
        summary.set(
            test_id("raw_fish"),
            ResourceSummary {
                total_owned: 6,
                ..ResourceSummary::default()
            },
        );

        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(3);
        let food_demand = crate::gameplay::jobs::demand::build_food_demand_snapshot(
            &summary,
            &targets,
            2,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &crate::gameplay::crafting::test_recipe_catalog(),
        );

        let demands = derive_harvest_resource_demands(
            &summary,
            &targets,
            &food_demand,
            &[],
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );

        assert_eq!(demands.total_for_resource(test_id("berries")), 4);
        assert_eq!(demands.total_for_resource(test_id("raw_fish")), 0);
        assert_eq!(demands.total_for_resource(test_id("raw_meat")), 0);
    }

    #[test]
    fn derive_harvest_resource_demands_keeps_partial_raw_food_procurement_for_uncovered_need() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let mut summary = SettlementStorageSummary::default();
        summary.set(
            test_id("raw_fish"),
            ResourceSummary {
                total_owned: 5,
                ..ResourceSummary::default()
            },
        );

        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(3);
        let food_demand = crate::gameplay::jobs::demand::build_food_demand_snapshot(
            &summary,
            &targets,
            2,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &crate::gameplay::crafting::test_recipe_catalog(),
        );

        let demands = derive_harvest_resource_demands(
            &summary,
            &targets,
            &food_demand,
            &[],
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );

        assert_eq!(demands.total_for_resource(test_id("berries")), 4);
        assert_eq!(demands.total_for_resource(test_id("raw_fish")), 1);
        assert_eq!(demands.total_for_resource(test_id("raw_meat")), 1);
    }

    #[test]
    fn derive_harvest_resource_demands_includes_barley_target_as_public_stock() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let summary = SettlementStorageSummary::default();
        let mut targets = SettlementResourceTargets::from_catalog(&resource_catalog);
        targets.set_reserve_days(0);

        let food_demand = crate::gameplay::jobs::demand::build_food_demand_snapshot(
            &summary,
            &targets,
            0,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &crate::gameplay::crafting::test_recipe_catalog(),
        );
        let demands = derive_harvest_resource_demands(
            &summary,
            &targets,
            &food_demand,
            &[],
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );

        let barley_demands = demands.get(test_id("barley_sheaf"));
        assert_eq!(barley_demands.len(), 1);
        assert_eq!(barley_demands[0].amount, 4);
        assert_eq!(barley_demands[0].sink, ResourceSink::PublicStock);
    }

    #[test]
    fn derive_harvest_resource_demands_keeps_normal_food_shortages_visible_with_emergency_barley() {
        let resource_catalog = test_resource_catalog();
        let economy_policy = test_economy_policy();
        let taxonomy_queries = crate::gameplay::catalog::test_resource_taxonomy_query_service();
        let mut summary = SettlementStorageSummary::default();
        summary.set(
            test_id("barley_sheaf"),
            ResourceSummary {
                total_owned: 6,
                ..ResourceSummary::default()
            },
        );
        let mut targets = SettlementResourceTargets::default();
        targets.set_reserve_days(3);

        let food_demand = crate::gameplay::jobs::demand::build_food_demand_snapshot(
            &summary,
            &targets,
            2,
            &economy_policy,
            &resource_catalog,
            &ResourcePresentationCatalog::from_resource_catalog(&resource_catalog),
            &crate::gameplay::crafting::test_recipe_catalog(),
        );
        let demands = derive_harvest_resource_demands(
            &summary,
            &targets,
            &food_demand,
            &[],
            &economy_policy,
            &resource_catalog,
            &taxonomy_queries,
        );

        assert_eq!(demands.total_for_resource(test_id("berries")), 4);
        assert_eq!(demands.total_for_resource(test_id("raw_fish")), 2);
        assert_eq!(demands.total_for_resource(test_id("raw_meat")), 2);
        assert_eq!(demands.total_for_resource(test_id("barley_sheaf")), 0);
    }
}
