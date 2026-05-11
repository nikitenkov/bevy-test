// Intentionally import the shared jobs feature vocabulary from the parent module.

use super::*;
use crate::gameplay::ai::INVENTORY_SOURCE_RESERVATION_PURPOSES;
use crate::gameplay::construction::lifecycle::ConstructionSiteView;

fn desired_construction_work_jobs(
    planning: &JobsPlanningSnapshot,
    construction_catalog: &ConstructionCatalog,
    construction: &ConstructionQueries,
    spatial: &SpatialQueries,
    dirty_settlements: &BTreeSet<Entity>,
) -> HashMap<ConstructionWorkJobIdentity, DesiredConstructionWorkJob> {
    let mut desired_jobs =
        HashMap::<ConstructionWorkJobIdentity, DesiredConstructionWorkJob>::new();
    for (settlement, settlement_plan) in planning
        .iter_settlements(construction_catalog)
        .filter(|(settlement, _)| dirty_settlements.contains(settlement))
    {
        let labor_priority =
            settlement_plan.labor_priority_for(JobKind::ConstructionWork.work_category());

        for site in settlement_plan.construction_sites {
            let live_site = construction.construction_site_snapshot(site.site);
            let actionability = if let Some(live_site) = live_site {
                if !matches!(
                    live_site.state(),
                    ConstructionState::Supplied | ConstructionState::UnderConstruction
                ) {
                    JobActionability::Blocked(JobBlocker::ConstructionSiteInvalid {
                        site: site.site,
                        reason: ConstructionSiteJobBlocker::MissingMaterials,
                    })
                } else if live_site.available_builder_slots() == 0 {
                    JobActionability::Blocked(JobBlocker::ConstructionSiteInvalid {
                        site: site.site,
                        reason: ConstructionSiteJobBlocker::NoBuilderCapacity,
                    })
                } else if spatial
                    .navigation_grid()
                    .zip(spatial.entity_grid_rect(site.site))
                    .is_some_and(|(navigation, rect)| navigation.interaction_cells(rect).is_empty())
                {
                    JobActionability::Blocked(JobBlocker::RouteUnavailable {
                        source: JobEndpoint::Entity(site.site),
                        destination: JobEndpoint::None,
                    })
                } else {
                    JobActionability::Actionable
                }
            } else {
                JobActionability::Blocked(JobBlocker::ConstructionSiteInvalid {
                    site: site.site,
                    reason: ConstructionSiteJobBlocker::InvalidState,
                })
            };
            let slot_count = match actionability {
                JobActionability::Actionable => site.available_builder_slots(),
                JobActionability::Blocked(_) => 1,
            };

            for slot in 0..slot_count {
                let desired = DesiredConstructionWorkJob {
                    core: DesiredJobCore::new(
                        settlement,
                        labor_priority,
                        u32::from(site.remaining_work.0),
                    ),
                    site: site.site,
                    site_name: site.name.clone(),
                    target: ConstructionTarget(site.target.clone()),
                    slot,
                    remaining_work: site.remaining_work.0,
                    actionability,
                };
                desired_jobs.insert(desired.identity(), desired);
            }
        }
    }

    desired_jobs
}

fn desired_construction_supply_jobs(
    planning: &JobsPlanningSnapshot,
    construction_catalog: &ConstructionCatalog,
    inventory: &InventoryQueries,
    construction: &ConstructionQueries,
    reservations: &ReservationQueries,
    dirty_settlements: &BTreeSet<Entity>,
) -> HashMap<ConstructionSupplyJobIdentity, DesiredConstructionSupplyJob> {
    let mut desired_jobs =
        HashMap::<ConstructionSupplyJobIdentity, DesiredConstructionSupplyJob>::new();

    for (settlement, settlement_plan) in planning
        .iter_settlements(construction_catalog)
        .filter(|(settlement, _)| dirty_settlements.contains(settlement))
    {
        let labor_priority =
            settlement_plan.labor_priority_for(JobKind::HaulToConstruction.work_category());
        let mut public_amounts = settlement_plan.public_amounts.clone();

        for site in settlement_plan.construction_sites {
            let live_site = construction.construction_site_snapshot(site.site);
            let site_anchor = live_site.as_ref().and_then(|snapshot| snapshot.position);

            for outstanding in site.outstanding_materials() {
                let resource = outstanding.resource;
                let outstanding = outstanding.amount;
                let remaining_public = public_amounts.get(&resource).copied().unwrap_or(0);
                let reserved_site_demand = reservations.reserved_amount(
                    site.site,
                    Some(resource),
                    ReservationKind::Destination,
                    &[reservation_purposes::CONSTRUCTION_DEMAND],
                );
                let available_site_demand = live_site
                    .as_ref()
                    .and_then(|snapshot| snapshot.outstanding_amount(resource))
                    .unwrap_or(0)
                    .saturating_sub(reserved_site_demand);
                let source_amount = if remaining_public == 0 {
                    0
                } else {
                    inventory
                        .resolve_public_storage_source(
                            reservations,
                            settlement,
                            site_anchor,
                            resource,
                            1,
                        )
                        .and_then(|source| {
                            inventory.available_inventory_amount(
                                reservations,
                                source,
                                resource,
                                &INVENTORY_SOURCE_RESERVATION_PURPOSES,
                            )
                        })
                        .unwrap_or(0)
                };
                let actionability = if live_site.is_none() {
                    JobActionability::Blocked(JobBlocker::ConstructionSiteInvalid {
                        site: site.site,
                        reason: ConstructionSiteJobBlocker::InvalidState,
                    })
                } else if available_site_demand == 0 {
                    JobActionability::Blocked(JobBlocker::DestinationFull {
                        destination: JobEndpoint::Entity(site.site),
                    })
                } else if source_amount == 0 {
                    JobActionability::Blocked(JobBlocker::SourceDepleted {
                        source: JobEndpoint::AnyPublicStorage,
                    })
                } else {
                    JobActionability::Actionable
                };
                let amount = match actionability {
                    JobActionability::Actionable => outstanding
                        .min(remaining_public)
                        .min(source_amount)
                        .min(available_site_demand),
                    JobActionability::Blocked(_) => outstanding,
                };

                desired_jobs.insert(
                    ConstructionSupplyJobIdentity {
                        settlement,
                        destination: site.site,
                        resource,
                    },
                    DesiredConstructionSupplyJob {
                        core: DesiredJobCore::new(settlement, labor_priority, outstanding),
                        destination: site.site,
                        site_name: site.name.clone(),
                        target: ConstructionTarget(site.target.clone()),
                        resource,
                        amount,
                        actionability,
                    },
                );
                if matches!(actionability, JobActionability::Actionable)
                    && let Some(available) = public_amounts.get_mut(&resource)
                {
                    *available = available.saturating_sub(amount);
                }
            }
        }
    }

    desired_jobs
}

#[allow(clippy::too_many_arguments)]
pub fn sync_construction_supply_jobs(
    mut commands: Commands,
    dirty_jobs: Res<DirtySettlementJobFamilies>,
    planning: Res<JobsPlanningSnapshot>,
    inventory: InventoryQueries,
    construction: ConstructionQueries,
    reservations: ReservationQueries,
    construction_catalog: Res<ConstructionCatalog>,
    recipe_catalog: Option<Res<RecipeCatalog>>,
    resource_catalog: Res<ResourceCatalog>,
    node_catalog: Res<NodeCatalog>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut supply_jobs: TransferJobQuery<'_, '_>,
) {
    let dirty_settlements = dirty_jobs.settlements(JobsPlanningDirtyFamily::ConstructionSupply);
    if dirty_settlements.is_empty() {
        return;
    }
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = jobs_perf_scope(
        perf_collector,
        JOBS_CONSTRUCTION_SUPPLY_SYNC_GROUP,
        "sync_construction_supply_jobs",
    );

    let owned_recipe_catalog = clone_or_load_recipe_catalog(
        recipe_catalog.as_deref(),
        &resource_catalog,
        perf_collector,
        JOBS_CONSTRUCTION_SUPPLY_SYNC_GROUP,
        "construction supply sync should be able to load the recipe catalog",
    );
    let desired_jobs = desired_construction_supply_jobs(
        &planning,
        &construction_catalog,
        &inventory,
        &construction,
        &reservations,
        dirty_settlements,
    );
    record_job_sync_run(
        perf_collector,
        JOBS_CONSTRUCTION_SUPPLY_SYNC_GROUP,
        dirty_settlements.len(),
        desired_jobs.len(),
    );

    reconcile::sync_transfer_job_family_for_settlements::<ConstructionSupplyJobFamily>(
        &mut commands,
        perf_collector,
        JOBS_CONSTRUCTION_SUPPLY_SYNC_GROUP,
        &mut supply_jobs,
        desired_jobs,
        dirty_settlements,
        &resource_catalog,
        &node_catalog,
        &owned_recipe_catalog,
        &construction_catalog,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn sync_construction_work_jobs(
    mut commands: Commands,
    dirty_jobs: Res<DirtySettlementJobFamilies>,
    planning: Res<JobsPlanningSnapshot>,
    construction: ConstructionQueries,
    spatial: SpatialQueries,
    construction_catalog: Res<ConstructionCatalog>,
    recipe_catalog: Option<Res<RecipeCatalog>>,
    resource_catalog: Res<ResourceCatalog>,
    node_catalog: Res<NodeCatalog>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut work_jobs: NonTransferJobQuery<'_, '_>,
) {
    let dirty_settlements = dirty_jobs.settlements(JobsPlanningDirtyFamily::ConstructionWork);
    if dirty_settlements.is_empty() {
        return;
    }
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = jobs_perf_scope(
        perf_collector,
        JOBS_CONSTRUCTION_WORK_SYNC_GROUP,
        "sync_construction_work_jobs",
    );

    let owned_recipe_catalog = clone_or_load_recipe_catalog(
        recipe_catalog.as_deref(),
        &resource_catalog,
        perf_collector,
        JOBS_CONSTRUCTION_WORK_SYNC_GROUP,
        "construction work sync should be able to load the recipe catalog",
    );
    let desired_jobs = desired_construction_work_jobs(
        &planning,
        &construction_catalog,
        &construction,
        &spatial,
        dirty_settlements,
    );
    record_job_sync_run(
        perf_collector,
        JOBS_CONSTRUCTION_WORK_SYNC_GROUP,
        dirty_settlements.len(),
        desired_jobs.len(),
    );
    reconcile::sync_non_transfer_job_family_for_settlements::<ConstructionWorkJobFamily>(
        &mut commands,
        perf_collector,
        JOBS_CONSTRUCTION_WORK_SYNC_GROUP,
        &mut work_jobs,
        desired_jobs,
        dirty_settlements,
        true,
        &resource_catalog,
        &node_catalog,
        &owned_recipe_catalog,
        &construction_catalog,
    );
}
