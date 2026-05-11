// Intentionally import the shared jobs feature vocabulary from the parent module.
use super::demand::build_food_demand_snapshot;
use super::workstations::planner::{
    RecipeDemandContext, collect_workstation_recipe_demands, plan_workstation_input_batches,
};
use super::*;
use crate::gameplay::jobs::desired::workstation::WorkstationInputPlanBlocker;

const PUBLIC_STORAGE_CLEANUP_PRIORITY_DEFICIT: u32 = 0;
const PUBLIC_STORAGE_CLEANUP_CHUNK_AMOUNT: u32 = 4;
const PUBLIC_STORAGE_DEMANDED_PRIORITY_BONUS: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PublicStorageHaulDemand {
    remaining_amount: u32,
    priority_deficit: u32,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct PublicStorageHaulDemandLookup {
    by_resource: BTreeMap<ResourceId, PublicStorageHaulDemand>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DemandedPublicStorageHaul {
    amount: u32,
    priority_deficit: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PublicStorageHaulClassification {
    amount: u32,
    priority_deficit: u32,
}

impl PublicStorageHaulDemandLookup {
    fn add(&mut self, resource: ResourceId, amount: u32, priority_deficit: u32) {
        if amount == 0 || priority_deficit == 0 {
            return;
        }

        let demand = self
            .by_resource
            .entry(resource)
            .or_insert(PublicStorageHaulDemand {
                remaining_amount: 0,
                priority_deficit: 0,
            });
        demand.remaining_amount = demand.remaining_amount.saturating_add(amount);
        demand.priority_deficit = demand.priority_deficit.saturating_add(priority_deficit);
    }

    fn take(&mut self, resource: ResourceId, amount: u32) -> Option<DemandedPublicStorageHaul> {
        if amount == 0 {
            return None;
        }

        let demand = self.by_resource.get_mut(&resource)?;
        if demand.remaining_amount == 0 {
            return None;
        }

        let amount = demand.remaining_amount.min(amount);
        demand.remaining_amount = demand.remaining_amount.saturating_sub(amount);
        Some(DemandedPublicStorageHaul {
            amount,
            priority_deficit: demand.priority_deficit,
        })
    }
}

fn public_fetchable_summary(summary: &SettlementStorageSummary) -> SettlementStorageSummary {
    let mut public_summary = SettlementStorageSummary::default();
    for (resource, resource_summary) in summary.iter() {
        if resource_summary.fetchable_public == 0 {
            continue;
        }

        public_summary.set(
            resource,
            ResourceSummary {
                total_owned: resource_summary.fetchable_public,
                fetchable_public: resource_summary.fetchable_public,
                reserved_or_committed: 0,
            },
        );
    }
    public_summary
}

fn add_public_stock_demands(
    demands: &mut PublicStorageHaulDemandLookup,
    resource_targets: &SettlementResourceTargets,
    public_amounts: &BTreeMap<ResourceId, u32>,
) {
    for (resource, target) in resource_targets.iter() {
        let public_amount = public_amounts.get(&resource).copied().unwrap_or_default();
        let demand = target.saturating_sub(public_amount);
        demands.add(resource, demand, demand);
    }
}

fn add_public_food_demands(
    demands: &mut PublicStorageHaulDemandLookup,
    settlement_plan: &SettlementPlanningInput<'_>,
    economy_policy: &EconomyPolicy,
    resource_catalog: &ResourceCatalog,
    presentation_catalog: &ResourcePresentationCatalog,
    recipe_catalog: &RecipeCatalog,
) {
    let public_summary = public_fetchable_summary(settlement_plan.summary);
    let public_food_demand = build_food_demand_snapshot(
        &public_summary,
        settlement_plan.resource_targets,
        settlement_plan.living_population,
        economy_policy,
        resource_catalog,
        presentation_catalog,
        recipe_catalog,
    );

    for request in public_food_demand.procurement_requests() {
        let providers = economy_policy.expect_resource_providers(request.selector_key);
        for resource in providers.iter() {
            demands.add(resource, request.amount, request.amount);
        }
    }
}

fn add_public_construction_demands(
    demands: &mut PublicStorageHaulDemandLookup,
    settlement_plan: &SettlementPlanningInput<'_>,
) {
    let mut outstanding_by_resource = BTreeMap::<ResourceId, u32>::new();
    for (_, resource, amount) in settlement_plan.outstanding_construction {
        *outstanding_by_resource.entry(*resource).or_default() += *amount;
    }

    for (resource, outstanding) in outstanding_by_resource {
        let public_amount = settlement_plan
            .public_amounts
            .get(&resource)
            .copied()
            .unwrap_or_default();
        let demand = outstanding.saturating_sub(public_amount);
        demands.add(resource, demand, demand);
    }
}

fn add_public_workstation_input_demands(
    demands: &mut PublicStorageHaulDemandLookup,
    settlement_plan: &SettlementPlanningInput<'_>,
    recipe_catalog: &RecipeCatalog,
) {
    let workstation_snapshot = settlement_plan.workstation;
    let context = workstation_snapshot.as_context(settlement_plan);
    let mut public_amounts = settlement_plan.public_amounts.clone();

    for ws in &workstation_snapshot.sorted_workstations {
        let recipe_demands = collect_workstation_recipe_demands(
            recipe_catalog,
            &ws.building_kind,
            RecipeDemandContext {
                construction_catalog: settlement_plan.construction_catalog,
                unlock_state: context.unlock_state,
                summary: context.summary,
                resource_targets: context.resource_targets,
                target_deficits: &context.target_deficits,
                food_demand: context.food_demand,
                seed_demand: context.seed_demand,
                portable_routing: &context.portable_routing,
            },
        );
        let input_plan = plan_workstation_input_batches(
            &recipe_demands,
            &ws.capacity,
            &ws.buffers,
            &mut public_amounts,
        );

        for demand in recipe_demands {
            for input in demand.recipe.inputs {
                let Some(blocked_need) =
                    input_plan.blocked_need_for(demand.recipe_key, input.resource)
                else {
                    continue;
                };
                if blocked_need.blocker == WorkstationInputPlanBlocker::SourceDepleted {
                    demands.add(input.resource, blocked_need.amount, demand.target_deficit);
                }
            }
        }
    }
}

fn build_public_storage_haul_demand_lookup(
    settlement_plan: &SettlementPlanningInput<'_>,
    economy_policy: &EconomyPolicy,
    resource_catalog: &ResourceCatalog,
    presentation_catalog: &ResourcePresentationCatalog,
    recipe_catalog: &RecipeCatalog,
) -> PublicStorageHaulDemandLookup {
    let mut demands = PublicStorageHaulDemandLookup::default();
    add_public_stock_demands(
        &mut demands,
        settlement_plan.resource_targets,
        settlement_plan.public_amounts,
    );
    add_public_food_demands(
        &mut demands,
        settlement_plan,
        economy_policy,
        resource_catalog,
        presentation_catalog,
        recipe_catalog,
    );
    add_public_construction_demands(&mut demands, settlement_plan);
    add_public_workstation_input_demands(&mut demands, settlement_plan, recipe_catalog);
    demands
}

fn classify_public_storage_haul(
    demands: &mut PublicStorageHaulDemandLookup,
    resource: ResourceId,
    source_amount: u32,
    carry_recovery: bool,
    is_citizen: bool,
) -> PublicStorageHaulClassification {
    let max_amount = if carry_recovery && is_citizen {
        source_amount.min(1)
    } else {
        source_amount
    };

    if let Some(demanded) = demands.take(resource, max_amount) {
        return PublicStorageHaulClassification {
            amount: demanded.amount,
            priority_deficit: demanded
                .priority_deficit
                .saturating_add(PUBLIC_STORAGE_DEMANDED_PRIORITY_BONUS),
        };
    }

    PublicStorageHaulClassification {
        amount: if carry_recovery {
            max_amount
        } else {
            max_amount.min(PUBLIC_STORAGE_CLEANUP_CHUNK_AMOUNT)
        },
        priority_deficit: PUBLIC_STORAGE_CLEANUP_PRIORITY_DEFICIT,
    }
}

#[derive(QueryData)]
pub struct PublicStorageHaulSourceQuery {
    source: Entity,
    belongs_to: &'static BelongsToSettlement,
    is_citizen: Has<Citizen>,
    position: Option<&'static GridPosition>,
    inventory: &'static Inventory,
    access: &'static StorageAccess,
    building: Option<&'static crate::gameplay::construction::prelude::Building>,
    node_kind: Option<&'static ResourceNodeKind>,
    starter_stash: Option<&'static StarterStash>,
    haul_marker: Option<&'static NeedsPublicStorageHauling>,
    suppress_marker: Option<&'static SuppressPublicStorageHaulJobs>,
    name: Option<&'static Name>,
}

type ChangedPublicStorageHaulSourceQuery<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<BelongsToSettlement>,
        Or<(
            Added<Inventory>,
            Changed<Inventory>,
            Added<StorageAccess>,
            Changed<StorageAccess>,
            Added<NeedsPublicStorageHauling>,
            Added<SuppressPublicStorageHaulJobs>,
            Changed<BelongsToSettlement>,
        )>,
    ),
>;

type ChangedPublicStorageCapacityReservationQuery<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<BelongsToSettlement>,
        With<ResourceReservation>,
        Or<(
            Added<ResourceReservation>,
            Added<Reservation>,
            Changed<Reservation>,
            Added<ReservesTarget>,
            Changed<ReservesTarget>,
            Changed<BelongsToSettlement>,
        )>,
    ),
>;

type ChangedPublicStorageRouteEntityQuery<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<BelongsToSettlement>,
        With<StorageAccess>,
        Or<(Added<GridPosition>, Changed<GridPosition>)>,
    ),
>;

type ChangedWorkstationRouteEntityQuery<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<BelongsToSettlement>,
        With<crate::gameplay::construction::prelude::Building>,
        Or<(Added<GridPosition>, Changed<GridPosition>)>,
    ),
>;

#[allow(clippy::too_many_arguments)]
pub fn mark_dirty_transfer_planning_from_haul_source_changes(
    planning: Res<JobsPlanningSnapshot>,
    changed_sources: ChangedPublicStorageHaulSourceQuery,
    changed_capacity_reservations: ChangedPublicStorageCapacityReservationQuery,
    changed_storage_route_entities: ChangedPublicStorageRouteEntityQuery,
    changed_workstation_route_entities: ChangedWorkstationRouteEntityQuery,
    memberships: Query<&BelongsToSettlement>,
    reservation_memberships: Query<(&BelongsToSettlement, &Reservation)>,
    blocked_jobs: BlockedPlannerManagedJobWakeupQuery<'_, '_>,
    mut dirty_jobs: ResMut<DirtySettlementJobFamilies>,
    mut removed_inventories: RemovedComponents<Inventory>,
    mut removed_storage_access: RemovedComponents<StorageAccess>,
    mut removed_needs_public_storage: RemovedComponents<NeedsPublicStorageHauling>,
    mut removed_suppress_haul: RemovedComponents<SuppressPublicStorageHaulJobs>,
    mut removed_resource_reservations: RemovedComponents<ResourceReservation>,
    mut removed_reservations: RemovedComponents<Reservation>,
    mut removed_reserve_targets: RemovedComponents<ReservesTarget>,
) {
    let changed_source_entities = changed_sources.iter().collect::<BTreeSet<_>>();
    dirty_jobs.extend(
        JobsPlanningDirtyFamily::PublicStorageHaul,
        changed_source_entities
            .iter()
            .copied()
            .filter_map(|entity| {
                memberships
                    .get(entity)
                    .ok()
                    .map(|belongs_to| belongs_to.settlement())
            }),
    );

    let changed_capacity_reservation_entities = changed_capacity_reservations
        .iter()
        .filter(|entity| {
            reservation_memberships
                .get(*entity)
                .map(|(_, reservation)| {
                    reservation.kind == ReservationKind::Destination
                        && reservation.purpose == reservation_purposes::PUBLIC_STORAGE_CAPACITY
                })
                .unwrap_or(false)
        })
        .collect::<BTreeSet<_>>();
    dirty_jobs.extend(
        JobsPlanningDirtyFamily::PublicStorageHaul,
        changed_capacity_reservation_entities
            .iter()
            .copied()
            .filter_map(|entity| {
                reservation_memberships
                    .get(entity)
                    .ok()
                    .map(|(belongs_to, _)| belongs_to.settlement())
            }),
    );

    let changed_storage_route_entities = changed_storage_route_entities
        .iter()
        .collect::<BTreeSet<_>>();
    dirty_jobs.extend(
        JobsPlanningDirtyFamily::PublicStorageHaul,
        changed_storage_route_entities
            .iter()
            .copied()
            .filter_map(|entity| {
                memberships
                    .get(entity)
                    .ok()
                    .map(|belongs_to| belongs_to.settlement())
            }),
    );

    let changed_workstation_route_entities = changed_workstation_route_entities
        .iter()
        .collect::<BTreeSet<_>>();
    dirty_jobs.extend(
        JobsPlanningDirtyFamily::PublicStorageHaul,
        changed_workstation_route_entities
            .iter()
            .copied()
            .filter_map(|entity| {
                memberships
                    .get(entity)
                    .ok()
                    .map(|belongs_to| belongs_to.settlement())
            }),
    );

    let removed_source_entities = removed_inventories
        .read()
        .chain(removed_storage_access.read())
        .chain(removed_needs_public_storage.read())
        .chain(removed_suppress_haul.read())
        .collect::<BTreeSet<_>>();
    let has_removed_sources = !removed_source_entities.is_empty();
    if has_removed_sources {
        dirty_jobs.extend(
            JobsPlanningDirtyFamily::PublicStorageHaul,
            planning.settlements.keys().copied(),
        );
    }

    let removed_capacity_reservation_entities = removed_resource_reservations
        .read()
        .chain(removed_reservations.read())
        .chain(removed_reserve_targets.read())
        .collect::<BTreeSet<_>>();
    let has_removed_capacity_reservations = !removed_capacity_reservation_entities.is_empty();
    if has_removed_capacity_reservations {
        dirty_jobs.extend(
            JobsPlanningDirtyFamily::PublicStorageHaul,
            planning.settlements.keys().copied(),
        );
    }

    if changed_source_entities.is_empty()
        && removed_source_entities.is_empty()
        && changed_capacity_reservation_entities.is_empty()
        && changed_storage_route_entities.is_empty()
        && changed_workstation_route_entities.is_empty()
        && !has_removed_capacity_reservations
    {
        return;
    }

    let mut changed_entities = changed_source_entities.clone();
    changed_entities.extend(removed_source_entities.iter().copied());
    changed_entities.extend(changed_storage_route_entities.iter().copied());
    changed_entities.extend(changed_workstation_route_entities.iter().copied());
    let has_storage_wakeups = !changed_source_entities.is_empty()
        || !removed_source_entities.is_empty()
        || !changed_storage_route_entities.is_empty()
        || !changed_capacity_reservation_entities.is_empty()
        || has_removed_capacity_reservations;
    extend_dirty_families_for_woken_blocked_jobs(&blocked_jobs, &mut dirty_jobs, |wakeups| {
        (has_storage_wakeups && wakeups.matches_storage_change(None))
            || changed_entities
                .iter()
                .copied()
                .any(|entity| wakeups.matches_entity_change(entity))
    });
}

#[allow(clippy::too_many_arguments)]
pub fn sync_public_storage_haul_jobs(
    mut commands: Commands,
    dirty_jobs: Res<DirtySettlementJobFamilies>,
    planning: Res<JobsPlanningSnapshot>,
    inventory_queries: InventoryQueries,
    construction_queries: ConstructionQueries,
    reservations: ReservationQueries,
    spatial: SpatialQueries,
    construction_catalog: Res<ConstructionCatalog>,
    recipe_catalog: Option<Res<RecipeCatalog>>,
    economy_policy: Res<EconomyPolicy>,
    resource_catalog: Res<ResourceCatalog>,
    presentation_catalog: Res<ResourcePresentationCatalog>,
    node_catalog: Res<NodeCatalog>,
    haul_sources: Query<PublicStorageHaulSourceQuery>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut haul_jobs: TransferJobQuery<'_, '_>,
) {
    let dirty_settlements = dirty_jobs.settlements(JobsPlanningDirtyFamily::PublicStorageHaul);
    if dirty_settlements.is_empty() {
        return;
    }
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = jobs_perf_scope(
        perf_collector,
        JOBS_PUBLIC_STORAGE_HAUL_SYNC_GROUP,
        "sync_public_storage_haul_jobs",
    );

    let owned_recipe_catalog = clone_or_load_recipe_catalog(
        recipe_catalog.as_deref(),
        &resource_catalog,
        perf_collector,
        JOBS_PUBLIC_STORAGE_HAUL_SYNC_GROUP,
        "public storage haul sync should be able to load the recipe catalog",
    );
    let mut demand_lookups = HashMap::<Entity, PublicStorageHaulDemandLookup>::new();
    for (settlement, settlement_plan) in planning
        .iter_settlements(&construction_catalog)
        .filter(|(settlement, _)| dirty_settlements.contains(settlement))
    {
        demand_lookups.insert(
            settlement,
            build_public_storage_haul_demand_lookup(
                &settlement_plan,
                &economy_policy,
                &resource_catalog,
                &presentation_catalog,
                &owned_recipe_catalog,
            ),
        );
    }

    let mut desired_jobs =
        HashMap::<PublicStorageHaulJobIdentity, DesiredPublicStorageHaulJob>::new();
    for source in &haul_sources {
        let settlement = source.belongs_to.settlement();
        if !dirty_settlements.contains(&settlement) {
            continue;
        }
        let Some(settlement_plan) = planning.for_settlement(&construction_catalog, settlement)
        else {
            continue;
        };
        let needs_public_storage = source.haul_marker.is_some()
            || (*source.access == StorageAccess::InTransit && source.suppress_marker.is_none());
        if !needs_public_storage || source.inventory.is_empty() {
            continue;
        }
        let labor_priority =
            settlement_plan.labor_priority_for(JobKind::HaulToPublicStorage.work_category());
        let carry_recovery = *source.access == StorageAccess::InTransit;
        let Some(demand_lookup) = demand_lookups.get_mut(&settlement) else {
            continue;
        };

        for (resource, amount) in source.inventory.iter() {
            let classification = classify_public_storage_haul(
                demand_lookup,
                resource,
                amount,
                carry_recovery,
                source.is_citizen,
            );
            let (amount, actionability) = if carry_recovery {
                match crate::gameplay::ai::queries::resolve_delivery_target(
                    &inventory_queries,
                    &construction_queries,
                    &reservations,
                    &spatial,
                    settlement,
                    source.position.copied(),
                    resource,
                    classification.amount,
                ) {
                    Some(target) => (target.amount, JobActionability::Actionable),
                    None => (
                        classification.amount,
                        JobActionability::Blocked(JobBlocker::DestinationFull {
                            destination: JobEndpoint::AnyPublicStorage,
                        }),
                    ),
                }
            } else if inventory_queries
                .resolve_public_storage_destination(
                    &reservations,
                    settlement,
                    source.position.copied(),
                    classification.amount,
                )
                .is_some()
            {
                (classification.amount, JobActionability::Actionable)
            } else {
                (
                    classification.amount,
                    JobActionability::Blocked(JobBlocker::DestinationFull {
                        destination: JobEndpoint::AnyPublicStorage,
                    }),
                )
            };
            desired_jobs.insert(
                PublicStorageHaulJobIdentity {
                    settlement,
                    source: source.source,
                    resource,
                },
                DesiredPublicStorageHaulJob {
                    core: DesiredJobCore::new(
                        settlement,
                        labor_priority,
                        classification.priority_deficit,
                    ),
                    source: source.source,
                    assigned_worker: (carry_recovery && source.is_citizen).then_some(source.source),
                    source_name: source.name.cloned(),
                    source_building_kind: source
                        .building
                        .map(|building| building.content_id().clone()),
                    source_node_kind: source.node_kind.copied(),
                    has_starter_stash: source.starter_stash.is_some(),
                    source_access: Some(*source.access),
                    resource,
                    amount,
                    actionability,
                },
            );
        }
    }
    record_job_sync_run(
        perf_collector,
        JOBS_PUBLIC_STORAGE_HAUL_SYNC_GROUP,
        dirty_settlements.len(),
        desired_jobs.len(),
    );

    reconcile::sync_transfer_job_family_for_settlements::<PublicStorageHaulJobFamily>(
        &mut commands,
        perf_collector,
        JOBS_PUBLIC_STORAGE_HAUL_SYNC_GROUP,
        &mut haul_jobs,
        desired_jobs,
        dirty_settlements,
        &resource_catalog,
        &node_catalog,
        &owned_recipe_catalog,
        &construction_catalog,
    );
}
