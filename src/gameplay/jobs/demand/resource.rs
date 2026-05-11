use crate::gameplay::ai::{
    DeliveryRequestPublicStoragePolicy, DeliveryRequestReason, DeliveryRequestSink,
    DeliveryRequestSinkPolicy, DeliveryTargetRequest,
};
use crate::prelude::*;
use serde::{Deserialize, Serialize};

/// Identifies the destination sink type for a resource demand.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Reflect, Serialize, Deserialize,
)]
#[reflect(Serialize, Deserialize)]
pub enum ResourceSink {
    /// Public storage for general settlement stock.
    PublicStock,
    /// A specific construction site requiring materials.
    Construction { site: Entity },
    /// General workstation station-stock demand for an input resource.
    WorkstationInput {
        workstation: Entity,
        recipe: Option<RecipeId>,
    },
    /// An exact workbench input demand for a specific assigned recipe.
    WorkbenchInput {
        workstation: Entity,
        input_target: Entity,
        recipe: RecipeId,
    },
}

impl ResourceSink {
    pub const fn is_public_stock(self) -> bool {
        matches!(self, Self::PublicStock)
    }

    pub const fn request_reason(self) -> DeliveryRequestReason {
        match self {
            Self::PublicStock => DeliveryRequestReason::PublicStock,
            Self::Construction { .. } => DeliveryRequestReason::ConstructionMaterial,
            Self::WorkstationInput { .. } => DeliveryRequestReason::StationStock,
            Self::WorkbenchInput { .. } => DeliveryRequestReason::WorkbenchInput,
        }
    }

    pub const fn public_storage_policy(self) -> DeliveryRequestPublicStoragePolicy {
        match self {
            Self::PublicStock => DeliveryRequestPublicStoragePolicy::Primary,
            Self::Construction { .. }
            | Self::WorkstationInput { .. }
            | Self::WorkbenchInput { .. } => DeliveryRequestPublicStoragePolicy::FallbackOnly,
        }
    }

    pub const fn delivery_sink(self) -> Option<DeliveryRequestSink> {
        match self {
            Self::PublicStock => None,
            Self::Construction { site } => Some(DeliveryRequestSink::ConstructionSite { site }),
            Self::WorkstationInput { workstation, .. } => {
                Some(DeliveryRequestSink::WorkstationInput { workstation })
            }
            Self::WorkbenchInput {
                workstation,
                input_target,
                ..
            } => Some(DeliveryRequestSink::WorkbenchInput {
                workstation,
                input_target,
            }),
        }
    }

    pub fn to_delivery_request(self, resource: ResourceId, amount: u32) -> DeliveryTargetRequest {
        DeliveryTargetRequest {
            resource,
            amount,
            sink_policy: self.delivery_sink().map_or(
                DeliveryRequestSinkPolicy::None,
                DeliveryRequestSinkPolicy::Pin,
            ),
            public_storage_policy: self.public_storage_policy(),
            reason: self.request_reason(),
            allow_partial_delivery: true,
        }
    }
}

impl From<SinkAwareDemand> for DeliveryTargetRequest {
    fn from(demand: SinkAwareDemand) -> Self {
        demand
            .sink
            .to_delivery_request(demand.resource, demand.amount)
    }
}

/// A single demand entry specifying resource, amount, and destination sink.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SinkAwareDemand {
    pub resource: ResourceId,
    pub amount: u32,
    pub sink: ResourceSink,
}

impl SinkAwareDemand {
    pub fn to_delivery_request(self) -> DeliveryTargetRequest {
        self.into()
    }
}

/// Demand map organized by resource, preserving sink identity.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SinkAwareDemandMap {
    by_resource: BTreeMap<ResourceId, Vec<SinkAwareDemand>>,
}

impl SinkAwareDemandMap {
    pub fn add(&mut self, demand: SinkAwareDemand) {
        if demand.amount == 0 {
            return;
        }
        let demands = self.by_resource.entry(demand.resource).or_default();
        if let Some(existing) = demands
            .iter_mut()
            .find(|existing| existing.sink == demand.sink)
        {
            existing.amount = existing.amount.saturating_add(demand.amount);
            return;
        }
        demands.push(demand);
        demands.sort_unstable_by_key(|existing| existing.sink);
    }

    pub fn get(&self, resource: ResourceId) -> &[SinkAwareDemand] {
        self.by_resource
            .get(&resource)
            .map_or(&[], |v| v.as_slice())
    }

    pub fn iter_resources(&self) -> impl Iterator<Item = ResourceId> + '_ {
        self.by_resource.keys().copied()
    }

    #[cfg(test)]
    pub fn total_for_resource(&self, resource: ResourceId) -> u32 {
        self.get(resource).iter().map(|demand| demand.amount).sum()
    }

    #[cfg(test)]
    pub fn priority_for_resource(&self, resource: ResourceId) -> u32 {
        let mut public_stock: u32 = 0;
        let mut max_requester_scoped: u32 = 0;

        for demand in self.get(resource) {
            if demand.sink.is_public_stock() {
                public_stock = public_stock.saturating_add(demand.amount);
            } else {
                max_requester_scoped = max_requester_scoped.max(demand.amount);
            }
        }

        // Parallel requester-scoped demands should increase total demand, but not linearly amplify
        // producer priority enough to suppress public-stock food collection across the settlement.
        public_stock.saturating_add(max_requester_scoped)
    }

    pub fn priority_for_demand(&self, demand: SinkAwareDemand) -> u32 {
        let demands = self.get(demand.resource);
        let public_stock_priority = demands
            .iter()
            .filter(|existing| existing.sink.is_public_stock())
            .map(|existing| existing.amount)
            .sum::<u32>();
        if demand.sink.is_public_stock() {
            return public_stock_priority;
        }

        if public_stock_priority > 0 {
            return 0;
        }

        let max_requester_amount = demands
            .iter()
            .filter(|existing| !existing.sink.is_public_stock())
            .map(|existing| existing.amount)
            .max()
            .unwrap_or_default();

        if demand.amount == max_requester_amount
            && demands
                .iter()
                .filter(|existing| !existing.sink.is_public_stock())
                .find(|existing| existing.amount == max_requester_amount)
                .is_some_and(|first_max| *first_max == demand)
        {
            max_requester_amount
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sink_aware_demand_map_groups_totals_and_priority_across_supported_sink_classes() {
        let mut map = SinkAwareDemandMap::default();
        let site_a = Entity::from_raw_u32(1).unwrap();
        let workstation = Entity::from_raw_u32(2).unwrap();
        let workbench = Entity::from_raw_u32(3).unwrap();
        let workbench_recipe = RecipeId(7);

        map.add(SinkAwareDemand {
            resource: test_id("sticks"),
            amount: 5,
            sink: ResourceSink::PublicStock,
        });
        map.add(SinkAwareDemand {
            resource: test_id("sticks"),
            amount: 3,
            sink: ResourceSink::Construction { site: site_a },
        });
        map.add(SinkAwareDemand {
            resource: test_id("sticks"),
            amount: 4,
            sink: ResourceSink::WorkstationInput {
                workstation,
                recipe: None,
            },
        });
        map.add(SinkAwareDemand {
            resource: test_id("sticks"),
            amount: 2,
            sink: ResourceSink::WorkbenchInput {
                workstation,
                input_target: workbench,
                recipe: workbench_recipe,
            },
        });
        map.add(SinkAwareDemand {
            resource: test_id("stone"),
            amount: 2,
            sink: ResourceSink::PublicStock,
        });

        assert_eq!(map.total_for_resource(test_id("sticks")), 14);
        assert_eq!(map.priority_for_resource(test_id("sticks")), 9);
        assert_eq!(map.total_for_resource(test_id("stone")), 2);
        assert_eq!(map.priority_for_resource(test_id("stone")), 2);
        assert_eq!(
            map.get(test_id("sticks")),
            &[
                SinkAwareDemand {
                    resource: test_id("sticks"),
                    amount: 5,
                    sink: ResourceSink::PublicStock,
                },
                SinkAwareDemand {
                    resource: test_id("sticks"),
                    amount: 3,
                    sink: ResourceSink::Construction { site: site_a },
                },
                SinkAwareDemand {
                    resource: test_id("sticks"),
                    amount: 4,
                    sink: ResourceSink::WorkstationInput {
                        workstation,
                        recipe: None,
                    },
                },
                SinkAwareDemand {
                    resource: test_id("sticks"),
                    amount: 2,
                    sink: ResourceSink::WorkbenchInput {
                        workstation,
                        input_target: workbench,
                        recipe: workbench_recipe,
                    },
                },
            ]
        );
        assert_eq!(map.get(test_id("stone")).len(), 1);
    }

    #[test]
    fn sink_aware_demand_map_merges_identical_sinks_and_filters_zero_amounts() {
        let mut map = SinkAwareDemandMap::default();
        let workstation = Entity::from_raw_u32(10).unwrap();

        map.add(SinkAwareDemand {
            resource: test_id("sticks"),
            amount: 0,
            sink: ResourceSink::PublicStock,
        });
        map.add(SinkAwareDemand {
            resource: test_id("sticks"),
            amount: 2,
            sink: ResourceSink::PublicStock,
        });
        map.add(SinkAwareDemand {
            resource: test_id("sticks"),
            amount: 3,
            sink: ResourceSink::PublicStock,
        });
        map.add(SinkAwareDemand {
            resource: test_id("sticks"),
            amount: 1,
            sink: ResourceSink::WorkstationInput {
                workstation,
                recipe: Some(RecipeId(4)),
            },
        });
        map.add(SinkAwareDemand {
            resource: test_id("sticks"),
            amount: 4,
            sink: ResourceSink::WorkstationInput {
                workstation,
                recipe: Some(RecipeId(4)),
            },
        });

        assert_eq!(
            map.get(test_id("sticks")),
            &[
                SinkAwareDemand {
                    resource: test_id("sticks"),
                    amount: 5,
                    sink: ResourceSink::PublicStock,
                },
                SinkAwareDemand {
                    resource: test_id("sticks"),
                    amount: 5,
                    sink: ResourceSink::WorkstationInput {
                        workstation,
                        recipe: Some(RecipeId(4)),
                    },
                },
            ]
        );
    }

    #[test]
    fn sink_aware_demand_priority_uses_largest_requester_instead_of_summing_all_requesters() {
        let mut map = SinkAwareDemandMap::default();
        let site = Entity::from_raw_u32(20).unwrap();
        let workstation = Entity::from_raw_u32(21).unwrap();
        let workbench = Entity::from_raw_u32(22).unwrap();

        map.add(SinkAwareDemand {
            resource: test_id("sticks"),
            amount: 2,
            sink: ResourceSink::PublicStock,
        });
        map.add(SinkAwareDemand {
            resource: test_id("sticks"),
            amount: 6,
            sink: ResourceSink::Construction { site },
        });
        map.add(SinkAwareDemand {
            resource: test_id("sticks"),
            amount: 7,
            sink: ResourceSink::WorkstationInput {
                workstation,
                recipe: Some(RecipeId(1)),
            },
        });
        map.add(SinkAwareDemand {
            resource: test_id("sticks"),
            amount: 5,
            sink: ResourceSink::WorkbenchInput {
                workstation,
                input_target: workbench,
                recipe: RecipeId(2),
            },
        });

        assert_eq!(
            map.total_for_resource(test_id("sticks")),
            20,
            "total demand should still include every requester"
        );
        assert_eq!(
            map.priority_for_resource(test_id("sticks")),
            9,
            "priority should use public stock plus the largest single requester-scoped demand"
        );
    }

    #[test]
    fn sink_aware_demand_priority_for_single_row_caps_parallel_requester_pressure() {
        let mut map = SinkAwareDemandMap::default();
        let site = Entity::from_raw_u32(20).unwrap();
        let workstation = Entity::from_raw_u32(21).unwrap();
        let workbench = Entity::from_raw_u32(22).unwrap();
        let public_stock = SinkAwareDemand {
            resource: test_id("sticks"),
            amount: 2,
            sink: ResourceSink::PublicStock,
        };
        let construction = SinkAwareDemand {
            resource: test_id("sticks"),
            amount: 6,
            sink: ResourceSink::Construction { site },
        };
        let station_stock = SinkAwareDemand {
            resource: test_id("sticks"),
            amount: 7,
            sink: ResourceSink::WorkstationInput {
                workstation,
                recipe: Some(RecipeId(1)),
            },
        };
        let workbench_input = SinkAwareDemand {
            resource: test_id("sticks"),
            amount: 5,
            sink: ResourceSink::WorkbenchInput {
                workstation,
                input_target: workbench,
                recipe: RecipeId(2),
            },
        };

        for demand in [public_stock, construction, station_stock, workbench_input] {
            map.add(demand);
        }

        assert_eq!(map.priority_for_demand(public_stock), 2);
        assert_eq!(map.priority_for_demand(construction), 0);
        assert_eq!(map.priority_for_demand(station_stock), 0);
        assert_eq!(map.priority_for_demand(workbench_input), 0);
    }

    #[test]
    fn sink_aware_demand_priority_for_single_row_keeps_one_requester_when_no_public_stock() {
        let mut map = SinkAwareDemandMap::default();
        let site = Entity::from_raw_u32(20).unwrap();
        let workstation = Entity::from_raw_u32(21).unwrap();
        let construction = SinkAwareDemand {
            resource: test_id("sticks"),
            amount: 6,
            sink: ResourceSink::Construction { site },
        };
        let station_stock = SinkAwareDemand {
            resource: test_id("sticks"),
            amount: 7,
            sink: ResourceSink::WorkstationInput {
                workstation,
                recipe: Some(RecipeId(1)),
            },
        };

        for demand in [construction, station_stock] {
            map.add(demand);
        }

        assert_eq!(map.priority_for_demand(construction), 0);
        assert_eq!(map.priority_for_demand(station_stock), 7);
    }

    #[test]
    fn sink_aware_demand_and_resource_sink_convert_into_delivery_requests() {
        let site = Entity::from_raw_u32(30).unwrap();
        let workstation = Entity::from_raw_u32(31).unwrap();
        let workbench = Entity::from_raw_u32(32).unwrap();
        let resource = test_id("sticks");

        assert_eq!(
            ResourceSink::PublicStock.to_delivery_request(resource, 2),
            DeliveryTargetRequest::public_stock(resource, 2)
        );
        assert_eq!(
            ResourceSink::Construction { site }.to_delivery_request(resource, 3),
            DeliveryTargetRequest::pinned_construction(resource, 3, site)
        );
        assert_eq!(
            ResourceSink::WorkstationInput {
                workstation,
                recipe: Some(RecipeId(9)),
            }
            .to_delivery_request(resource, 4),
            DeliveryTargetRequest {
                resource,
                amount: 4,
                sink_policy: DeliveryRequestSinkPolicy::Pin(
                    DeliveryRequestSink::WorkstationInput { workstation },
                ),
                public_storage_policy: DeliveryRequestPublicStoragePolicy::FallbackOnly,
                reason: DeliveryRequestReason::StationStock,
                allow_partial_delivery: true,
            }
        );
        assert_eq!(
            SinkAwareDemand {
                resource,
                amount: 5,
                sink: ResourceSink::WorkbenchInput {
                    workstation,
                    input_target: workbench,
                    recipe: RecipeId(10),
                },
            }
            .to_delivery_request(),
            DeliveryTargetRequest::pinned_workbench_input(resource, 5, workstation, workbench)
        );
    }
}
