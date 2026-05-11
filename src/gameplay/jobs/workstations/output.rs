use super::*;
use crate::gameplay::ai::queries::{
    ConstructionQueries, InventoryQueries, ReservationQueries, SpatialQueries,
    resolve_delivery_target, storage_distance,
};
use crate::gameplay::catalog::default_resource_taxonomy_query_service;
use crate::gameplay::jobs::workstations::planner::{
    FoodPipelinePriorityContext, FoodPipelineStage,
    food_pipeline_priority_inputs_for_output_resource,
};

#[allow(clippy::too_many_arguments)]
pub fn sync_workstation_output_jobs(
    mut commands: Commands,
    dirty_jobs: Res<DirtySettlementJobFamilies>,
    planning: Res<JobsPlanningSnapshot>,
    inventory: InventoryQueries,
    construction: ConstructionQueries,
    reservations: ReservationQueries,
    spatial: SpatialQueries,
    construction_catalog: Res<ConstructionCatalog>,
    recipe_catalog: Option<Res<RecipeCatalog>>,
    resource_catalog: Res<ResourceCatalog>,
    node_catalog: Res<NodeCatalog>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut output_jobs: TransferJobQuery<'_, '_>,
) {
    let dirty_settlements = dirty_jobs.settlements(JobsPlanningDirtyFamily::WorkstationOutput);
    if dirty_settlements.is_empty() {
        return;
    }
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = jobs_perf_scope(
        perf_collector,
        JOBS_WORKSTATION_OUTPUT_SYNC_GROUP,
        "sync_workstation_output_jobs",
    );

    let owned_recipe_catalog = clone_or_load_recipe_catalog(
        recipe_catalog.as_deref(),
        &resource_catalog,
        perf_collector,
        JOBS_WORKSTATION_OUTPUT_SYNC_GROUP,
        "workstation output sync should be able to load the recipe catalog",
    );
    let mut desired_jobs =
        HashMap::<WorkstationOutputJobIdentity, DesiredWorkstationOutputJob>::new();
    let taxonomy_queries = default_resource_taxonomy_query_service();
    for (settlement, settlement_plan) in planning
        .iter_settlements(&construction_catalog)
        .filter(|(settlement, _)| dirty_settlements.contains(settlement))
    {
        let workstation_snapshot = settlement_plan.workstation;
        if !settlement_plan.has_public_storage {
            continue;
        }

        let labor_priority = settlement_plan
            .labor_priority_for(JobKind::HaulWorkstationOutputToStorage.work_category());
        for workstation in &workstation_snapshot.sorted_workstations {
            for (resource, amount) in workstation.buffers.output().iter() {
                if amount == 0 {
                    continue;
                }
                let available_amount = construction
                    .available_workstation_output_resource(
                        &reservations,
                        workstation.workstation,
                        resource,
                    )
                    .unwrap_or(0);
                if available_amount == 0 {
                    continue;
                }
                let desired_amount =
                    if taxonomy_queries.is_immediate_edible_food(&resource_catalog, resource) {
                        bounded_immediate_edible_output_amount(
                            settlement,
                            workstation.workstation,
                            resource,
                            available_amount,
                            &inventory,
                            &reservations,
                            &spatial,
                        )
                    } else {
                        available_amount
                    };

                let priority_inputs = food_pipeline_priority_inputs_for_output_resource(
                    resource,
                    FoodPipelinePriorityContext {
                        food_demand: settlement_plan.food_demand,
                        food_chain_recipe: false,
                        resource_catalog: &resource_catalog,
                        taxonomy_queries,
                        work_category: JobKind::HaulWorkstationOutputToStorage.work_category(),
                        labor_priority,
                        stage: FoodPipelineStage::OutputUnload,
                        target_deficit: workstation_output_priority_deficit(
                            &settlement_plan,
                            &resource_catalog,
                            taxonomy_queries,
                            resource,
                            available_amount,
                        ),
                    },
                );
                desired_jobs.insert(
                    WorkstationOutputJobIdentity {
                        settlement,
                        workstation: workstation.workstation,
                        resource,
                    },
                    DesiredWorkstationOutputJob {
                        core: DesiredJobCore::new(
                            settlement,
                            priority_inputs.labor_priority,
                            priority_inputs.target_deficit,
                        ),
                        urgency: priority_inputs.urgency,
                        workstation: workstation.workstation,
                        workstation_name: workstation.name.clone(),
                        workstation_kind: workstation.building_kind.clone(),
                        resource,
                        amount: desired_amount,
                        actionability: workstation_output_actionability(
                            settlement,
                            workstation.workstation,
                            resource,
                            desired_amount,
                            &resource_catalog,
                            taxonomy_queries,
                            &inventory,
                            &construction,
                            &reservations,
                            &spatial,
                        ),
                    },
                );
            }
        }
    }
    record_job_sync_run(
        perf_collector,
        JOBS_WORKSTATION_OUTPUT_SYNC_GROUP,
        dirty_settlements.len(),
        desired_jobs.len(),
    );

    reconcile::sync_transfer_job_family_for_settlements::<WorkstationOutputJobFamily>(
        &mut commands,
        perf_collector,
        JOBS_WORKSTATION_OUTPUT_SYNC_GROUP,
        &mut output_jobs,
        desired_jobs,
        dirty_settlements,
        &resource_catalog,
        &node_catalog,
        &owned_recipe_catalog,
        &construction_catalog,
    );
}

fn bounded_immediate_edible_output_amount(
    settlement: Entity,
    workstation: Entity,
    _resource: ResourceId,
    available_amount: u32,
    inventory: &InventoryQueries<'_, '_>,
    reservations: &ReservationQueries<'_, '_>,
    spatial: &SpatialQueries<'_, '_>,
) -> u32 {
    let batch_limit = available_amount.min(
        crate::gameplay::ai::WorkSessionCapPolicy::default()
            .max_output_units
            .max(1),
    );
    let anchor = spatial.grid_position(workstation);
    let navigation = spatial.navigation_grid();

    let mut best_reachable: Option<(u32, (u32, u64), Entity)> = None;
    let mut best_unreachable: Option<(u32, (u32, u64), Entity)> = None;

    for (entity, belongs_to, access, position, _, depletable) in inventory.storages.iter() {
        if belongs_to.settlement() != settlement || !access.is_public_fetchable() || depletable {
            continue;
        }

        let available_capacity = inventory
            .available_public_storage_capacity(reservations, entity)
            .unwrap_or_default();
        if available_capacity == 0 {
            continue;
        }

        let amount = available_capacity.min(batch_limit);
        let distance = storage_distance(anchor, position.copied(), entity);
        let reachable = navigation
            .zip(spatial.entity_grid_rect(entity))
            .is_none_or(|(navigation, rect)| !navigation.interaction_cells(rect).is_empty());
        let best_slot = if reachable {
            &mut best_reachable
        } else {
            &mut best_unreachable
        };
        if best_slot
            .as_ref()
            .is_none_or(|(best_amount, best_distance, _)| {
                amount > *best_amount || (amount == *best_amount && distance < *best_distance)
            })
        {
            *best_slot = Some((amount, distance, entity));
        }
    }

    best_reachable
        .or(best_unreachable)
        .map_or(1, |(amount, _, _)| amount.max(1))
}

#[allow(clippy::too_many_arguments)]
fn workstation_output_actionability(
    settlement: Entity,
    workstation: Entity,
    resource: ResourceId,
    amount: u32,
    resource_catalog: &ResourceCatalog,
    taxonomy_queries: &crate::gameplay::catalog::ResourceTaxonomyQueryService,
    inventory: &InventoryQueries<'_, '_>,
    construction: &ConstructionQueries<'_, '_>,
    reservations: &ReservationQueries<'_, '_>,
    spatial: &SpatialQueries<'_, '_>,
) -> JobActionability {
    if taxonomy_queries.is_immediate_edible_food(resource_catalog, resource)
        && let Some(destination) = inventory.resolve_public_storage_destination(
            reservations,
            settlement,
            spatial.grid_position(workstation),
            amount,
        )
    {
        return if spatial
            .navigation_grid()
            .zip(spatial.entity_grid_rect(destination))
            .is_some_and(|(navigation, rect)| navigation.interaction_cells(rect).is_empty())
        {
            JobActionability::Blocked(JobBlocker::RouteUnavailable {
                source: JobEndpoint::Entity(workstation),
                destination: JobEndpoint::AnyPublicStorage,
            })
        } else {
            JobActionability::Actionable
        };
    }

    let anchor = spatial.grid_position(workstation);
    match resolve_delivery_target(
        inventory,
        construction,
        reservations,
        spatial,
        settlement,
        anchor,
        resource,
        amount,
    ) {
        Some(target)
            if spatial
                .navigation_grid()
                .zip(spatial.entity_grid_rect(target.entity))
                .is_some_and(|(navigation, rect)| {
                    navigation.interaction_cells(rect).is_empty()
                }) =>
        {
            JobActionability::Blocked(JobBlocker::RouteUnavailable {
                source: JobEndpoint::Entity(workstation),
                destination: JobEndpoint::AnyPublicStorage,
            })
        }
        Some(_) => JobActionability::Actionable,
        None => JobActionability::Blocked(JobBlocker::DestinationFull {
            destination: JobEndpoint::AnyPublicStorage,
        }),
    }
}

fn workstation_output_priority_deficit(
    settlement_plan: &SettlementPlanningInput<'_>,
    resource_catalog: &ResourceCatalog,
    taxonomy_queries: &crate::gameplay::catalog::ResourceTaxonomyQueryService,
    resource: ResourceId,
    available_amount: u32,
) -> u32 {
    if !taxonomy_queries.is_immediate_edible_food(resource_catalog, resource) {
        return available_amount;
    }

    available_amount.saturating_add(settlement_plan.food_demand.direct_edible_deficit)
}
