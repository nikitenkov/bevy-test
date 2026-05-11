use super::planner::{
    FoodPipelinePriorityContext, FoodPipelineStage, RecipeDemandContext, WorkOrderAllocationPlan,
    collect_workstation_recipe_demands, food_pipeline_priority_inputs_for_recipe,
    plan_workstation_work_orders,
};
use super::*;
use crate::gameplay::catalog::default_resource_taxonomy_query_service;
use crate::gameplay::construction::workstation::{
    WorkstationBuffers, WorkstationStationStockPolicy, WorkstationWorkbenchAssignment,
    WorkstationWorkbenchCleanupRequested, WorkstationWorkbenchLifecycle,
    WorkstationWorkbenchSnapshot,
};
use crate::gameplay::jobs::desired::workstation::WorkstationInputPlanBlocker;

#[allow(clippy::too_many_arguments)]
pub fn sync_workstation_input_jobs(
    mut commands: Commands,
    dirty_jobs: Res<DirtySettlementJobFamilies>,
    planning: Res<JobsPlanningSnapshot>,
    construction: ConstructionQueries,
    reservations: ReservationQueries,
    spatial: SpatialQueries,
    workstation_buffers: Query<&WorkstationBufferEntities>,
    cleanup_requested: Query<(), With<WorkstationWorkbenchCleanupRequested>>,
    cleanup_haul_markers: Query<(), With<NeedsPublicStorageHauling>>,
    construction_catalog: Res<ConstructionCatalog>,
    recipe_catalog: Option<Res<RecipeCatalog>>,
    resource_catalog: Res<ResourceCatalog>,
    node_catalog: Res<NodeCatalog>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut input_jobs: TransferJobQuery<'_, '_>,
) {
    let dirty_settlements = dirty_jobs.settlements(JobsPlanningDirtyFamily::WorkstationInput);
    if dirty_settlements.is_empty() {
        return;
    }
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = jobs_perf_scope(
        perf_collector,
        JOBS_WORKSTATION_INPUT_SYNC_GROUP,
        "sync_workstation_input_jobs",
    );

    let owned_recipe_catalog = clone_or_load_recipe_catalog(
        recipe_catalog.as_deref(),
        &resource_catalog,
        perf_collector,
        JOBS_WORKSTATION_INPUT_SYNC_GROUP,
        "workstation input sync should be able to load the recipe catalog",
    );
    let mut desired_jobs =
        HashMap::<WorkstationInputJobIdentity, DesiredWorkstationInputJob>::new();
    let taxonomy_queries = default_resource_taxonomy_query_service();

    for (settlement, settlement_plan) in planning
        .iter_settlements(&construction_catalog)
        .filter(|(settlement, _)| dirty_settlements.contains(settlement))
    {
        let workstation_snapshot = settlement_plan.workstation;
        let context = workstation_snapshot.as_context(&settlement_plan);
        let mut public_amounts = settlement_plan.public_amounts.clone();

        for ws in &workstation_snapshot.sorted_workstations {
            let workstation_invalid = construction
                .available_workstation_input_capacity(&reservations, ws.workstation)
                .is_none();
            let workstation_route_blocked = spatial
                .navigation_grid()
                .zip(spatial.entity_grid_rect(ws.workstation))
                .is_some_and(|(navigation, rect)| navigation.interaction_cells(rect).is_empty());
            let recipe_demands = collect_workstation_recipe_demands(
                &owned_recipe_catalog,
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
            let (mut desired_work_orders, remaining_recipe_demands) =
                preserve_matching_work_orders(&recipe_demands, &ws.workbenches);
            commit_preserved_work_order_public_inputs(
                &mut desired_work_orders,
                &owned_recipe_catalog,
                &ws.workbenches,
                &mut public_amounts,
            );
            let work_order_plan = plan_workstation_work_orders(
                &owned_recipe_catalog,
                &remaining_recipe_demands,
                &ws.capacity,
                &ws.buffers,
                &ws.workbenches,
                perf_collector,
                &mut public_amounts,
            );
            desired_work_orders.extend(new_work_orders_from_allocations(
                &work_order_plan,
                &recipe_demands,
                &ws.workbenches,
            ));
            let materialized_work_orders = reconcile_workstation_work_orders(
                &mut commands,
                &workstation_buffers,
                &cleanup_requested,
                &cleanup_haul_markers,
                &owned_recipe_catalog,
                ws,
                &desired_work_orders,
            );
            debug_assert!(
                work_order_plan.allocations().len() <= usize::from(ws.capacity.workbench_slots)
            );
            extend_direct_workbench_input_jobs(
                &mut desired_jobs,
                settlement,
                ws,
                workstation_invalid,
                workstation_route_blocked,
                &owned_recipe_catalog,
                &resource_catalog,
                taxonomy_queries,
                context.food_demand,
                &materialized_work_orders,
                context.labor_priority,
            );
            let adjusted_buffers = workbench_remaining_station_buffers(ws, &work_order_plan);
            let uncommitted_recipe_demands =
                uncommitted_recipe_demands(&remaining_recipe_demands, &work_order_plan);
            let stock_replenishment = plan_station_stock_replenishment(
                &uncommitted_recipe_demands,
                &ws.station_stock_policy,
                &ws.capacity,
                &adjusted_buffers,
                &mut public_amounts,
            );
            extend_station_stock_input_jobs(
                &mut desired_jobs,
                settlement,
                ws,
                workstation_invalid,
                workstation_route_blocked,
                &construction,
                &reservations,
                &stock_replenishment,
                &owned_recipe_catalog,
                &resource_catalog,
                taxonomy_queries,
                context.food_demand,
                context.labor_priority,
            );
        }
    }
    record_job_sync_run(
        perf_collector,
        JOBS_WORKSTATION_INPUT_SYNC_GROUP,
        dirty_settlements.len(),
        desired_jobs.len(),
    );

    reconcile::sync_transfer_job_family_for_settlements::<WorkstationInputJobFamily>(
        &mut commands,
        perf_collector,
        JOBS_WORKSTATION_INPUT_SYNC_GROUP,
        &mut input_jobs,
        desired_jobs,
        dirty_settlements,
        &resource_catalog,
        &node_catalog,
        &owned_recipe_catalog,
        &construction_catalog,
    );
}

#[derive(Debug, Clone, PartialEq)]
struct DesiredWorkOrder {
    workbench: Entity,
    slot: u8,
    recipe: RecipeId,
    target_deficit: u32,
    station_stock_inputs: BTreeMap<ResourceId, u32>,
    committed_public_inputs: BTreeMap<ResourceId, u32>,
    preserved_lifecycle: Option<WorkstationWorkbenchLifecycle>,
}

#[derive(Debug, Clone, PartialEq)]
struct MaterializedWorkOrder {
    workbench: Entity,
    recipe: RecipeId,
    target_deficit: u32,
    lifecycle: WorkstationWorkbenchLifecycle,
    inventory: Inventory,
    committed_public_inputs: BTreeMap<ResourceId, u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StationStockReplenishmentRequest {
    recipe: RecipeId,
    resource: ResourceId,
    amount: u32,
    target_deficit: u32,
    blocker: Option<WorkstationInputPlanBlocker>,
}

fn inventory_resource_amounts(inventory: &Inventory) -> BTreeMap<ResourceId, u32> {
    inventory.iter().filter(|(_, amount)| *amount > 0).collect()
}

fn preserve_matching_work_orders(
    recipe_demands: &[WorkstationRecipeDemand<'static>],
    workbenches: &[WorkstationWorkbenchSnapshot],
) -> (Vec<DesiredWorkOrder>, Vec<WorkstationRecipeDemand<'static>>) {
    let mut remaining_recipe_demands = recipe_demands.to_vec();
    let mut desired = Vec::new();
    for workbench in workbenches {
        let Some(assignment) = workbench.assignment else {
            continue;
        };
        let Some(demand) = remaining_recipe_demands
            .iter_mut()
            .find(|demand| demand.recipe_key == assignment.recipe && demand.remaining_runs > 0)
        else {
            continue;
        };
        demand.remaining_runs -= 1;
        desired.push(DesiredWorkOrder {
            workbench: workbench.entity,
            slot: workbench.slot,
            recipe: assignment.recipe,
            target_deficit: demand.target_deficit,
            station_stock_inputs: BTreeMap::new(),
            committed_public_inputs: BTreeMap::new(),
            preserved_lifecycle: workbench
                .lifecycle
                .holds_runtime_process_state()
                .then_some(workbench.lifecycle),
        });
    }
    remaining_recipe_demands.retain(|demand| demand.remaining_runs > 0);
    (desired, remaining_recipe_demands)
}

fn commit_preserved_work_order_public_inputs(
    desired_work_orders: &mut [DesiredWorkOrder],
    recipe_catalog: &RecipeCatalog,
    workbenches: &[WorkstationWorkbenchSnapshot],
    public_amounts: &mut BTreeMap<ResourceId, u32>,
) {
    for desired in desired_work_orders {
        let Some(workbench) = workbenches
            .iter()
            .find(|workbench| workbench.entity == desired.workbench)
        else {
            continue;
        };
        let Some(recipe) = recipe_catalog.recipe_definition(desired.recipe) else {
            continue;
        };
        let missing_inputs: BTreeMap<_, _> = recipe
            .inputs
            .iter()
            .filter_map(|input| {
                let missing = input
                    .amount
                    .saturating_sub(workbench.inventory.amount(input.resource));
                (missing > 0).then_some((input.resource, missing))
            })
            .collect();
        if missing_inputs.is_empty() {
            continue;
        }
        if missing_inputs.iter().any(|(resource, amount)| {
            public_amounts.get(resource).copied().unwrap_or_default() < *amount
        }) {
            continue;
        }
        for (resource, amount) in &missing_inputs {
            consume_public_amount(public_amounts, *resource, *amount);
            desired.committed_public_inputs.insert(*resource, *amount);
        }
    }
}

fn new_work_orders_from_allocations(
    work_order_plan: &WorkOrderAllocationPlan,
    recipe_demands: &[WorkstationRecipeDemand<'static>],
    workbenches: &[WorkstationWorkbenchSnapshot],
) -> Vec<DesiredWorkOrder> {
    work_order_plan
        .allocations()
        .iter()
        .filter_map(|allocation| {
            let workbench = workbenches
                .iter()
                .find(|workbench| workbench.slot == allocation.workbench_slot)?
                .entity;
            Some(DesiredWorkOrder {
                workbench,
                slot: allocation.workbench_slot,
                recipe: allocation.recipe,
                target_deficit: recipe_demands
                    .iter()
                    .find(|demand| demand.recipe_key == allocation.recipe)
                    .map(|demand| demand.target_deficit)
                    .unwrap_or_default(),
                station_stock_inputs: allocation.station_stock_inputs.clone(),
                committed_public_inputs: allocation.public_inputs.clone(),
                preserved_lifecycle: None,
            })
        })
        .collect()
}

fn reconcile_workstation_work_orders(
    commands: &mut Commands,
    workstation_buffers: &Query<&WorkstationBufferEntities>,
    cleanup_requested: &Query<(), With<WorkstationWorkbenchCleanupRequested>>,
    cleanup_haul_markers: &Query<(), With<NeedsPublicStorageHauling>>,
    recipe_catalog: &RecipeCatalog,
    workstation: &SortedWorkstation,
    desired_work_orders: &[DesiredWorkOrder],
) -> Vec<MaterializedWorkOrder> {
    let desired_workbenches = desired_work_orders
        .iter()
        .map(|desired| desired.workbench)
        .collect::<HashSet<_>>();
    let mut next_input_buffer_inventory = workstation.buffers.input().clone();
    let mut materialized = Vec::new();

    for desired in desired_work_orders {
        let Some(snapshot) = workstation
            .workbenches
            .iter()
            .find(|workbench| workbench.entity == desired.workbench)
        else {
            continue;
        };
        let mut inventory = snapshot.inventory.clone();
        for (resource, amount) in &desired.station_stock_inputs {
            let moved = next_input_buffer_inventory.take(*resource, *amount);
            inventory.add_stacks(*resource, moved);
        }
        let lifecycle = desired.preserved_lifecycle.unwrap_or_else(|| {
            desired_work_order_lifecycle(recipe_catalog, desired.recipe, &inventory)
        });
        materialized.push(MaterializedWorkOrder {
            workbench: desired.workbench,
            recipe: desired.recipe,
            target_deficit: desired.target_deficit,
            lifecycle,
            inventory: inventory.clone(),
            committed_public_inputs: desired.committed_public_inputs.clone(),
        });
        let expected_assignment = WorkstationWorkbenchAssignment {
            recipe: desired.recipe,
        };
        let cleanup_present = cleanup_requested.get(desired.workbench).is_ok();
        let cleanup_haul_present = cleanup_haul_markers.get(desired.workbench).is_ok();
        let inventory_changed = inventory != snapshot.inventory;
        let assignment_changed = snapshot.assignment != Some(expected_assignment);
        let lifecycle_changed = snapshot.lifecycle != lifecycle;
        if inventory_changed
            || assignment_changed
            || lifecycle_changed
            || cleanup_present
            || cleanup_haul_present
        {
            let mut entity = commands.entity(desired.workbench);
            entity.insert((inventory, lifecycle, expected_assignment));
            entity.try_remove::<WorkstationWorkbenchCleanupRequested>();
            entity.try_remove::<NeedsPublicStorageHauling>();
        }
    }

    if let Ok(buffer_entities) = workstation_buffers.get(workstation.workstation)
        && next_input_buffer_inventory != workstation.buffers.input().clone()
    {
        commands
            .entity(buffer_entities.input())
            .insert(next_input_buffer_inventory);
    }

    for snapshot in &workstation.workbenches {
        if desired_workbenches.contains(&snapshot.entity) {
            continue;
        }
        let cleanup_present = cleanup_requested.get(snapshot.entity).is_ok();
        let cleanup_haul_present = cleanup_haul_markers.get(snapshot.entity).is_ok();
        if snapshot.inventory.total_amount() == 0
            && !snapshot.lifecycle.holds_runtime_process_state()
        {
            if !snapshot.lifecycle.is_unassigned()
                || snapshot.assignment.is_some()
                || cleanup_present
                || cleanup_haul_present
            {
                let mut entity = commands.entity(snapshot.entity);
                entity.insert(WorkstationWorkbenchLifecycle::Unassigned);
                entity.try_remove::<WorkstationWorkbenchAssignment>();
                entity.try_remove::<WorkstationWorkbenchCleanupRequested>();
                entity.try_remove::<NeedsPublicStorageHauling>();
            }
        } else if snapshot.lifecycle.is_in_progress() {
            if !cleanup_present {
                commands
                    .entity(snapshot.entity)
                    .insert(WorkstationWorkbenchCleanupRequested);
            }
        } else if snapshot.lifecycle.holds_runtime_process_state()
            || preserve_unattended_ready_workbench(snapshot, recipe_catalog)
        {
            continue;
        } else if snapshot.lifecycle.is_stale_work_order_state()
            || !snapshot.lifecycle.is_cleanup()
            || snapshot.assignment.is_some()
            || !cleanup_present
            || !cleanup_haul_present
        {
            commands
                .entity(snapshot.entity)
                .insert((
                    WorkstationWorkbenchLifecycle::Cleanup,
                    WorkstationWorkbenchCleanupRequested,
                    NeedsPublicStorageHauling,
                ))
                .remove::<WorkstationWorkbenchAssignment>();
        }
    }

    materialized
}

fn preserve_unattended_ready_workbench(
    snapshot: &WorkstationWorkbenchSnapshot,
    recipe_catalog: &RecipeCatalog,
) -> bool {
    let Some(assignment) = snapshot.assignment else {
        return false;
    };
    snapshot.lifecycle.is_ready_for_attended_execution()
        && matches!(
            assignment
                .recipe
                .definition(recipe_catalog)
                .workstation_execution_mode,
            crate::gameplay::crafting::WorkstationRecipeExecutionMode::Unattended
        )
}

fn desired_work_order_lifecycle(
    recipe_catalog: &RecipeCatalog,
    recipe: RecipeId,
    inventory: &Inventory,
) -> WorkstationWorkbenchLifecycle {
    let Some(recipe) = recipe_catalog.recipe_definition(recipe) else {
        return WorkstationWorkbenchLifecycle::AwaitingInputs;
    };
    if recipe
        .inputs
        .iter()
        .all(|input| inventory.amount(input.resource) >= input.amount)
    {
        WorkstationWorkbenchLifecycle::Ready
    } else {
        WorkstationWorkbenchLifecycle::AwaitingInputs
    }
}

#[allow(clippy::too_many_arguments)]
fn extend_direct_workbench_input_jobs(
    desired_jobs: &mut HashMap<WorkstationInputJobIdentity, DesiredWorkstationInputJob>,
    settlement: Entity,
    workstation: &SortedWorkstation,
    workstation_invalid: bool,
    workstation_route_blocked: bool,
    recipe_catalog: &RecipeCatalog,
    resource_catalog: &ResourceCatalog,
    taxonomy_queries: &crate::gameplay::catalog::ResourceTaxonomyQueryService,
    food_demand: &crate::gameplay::jobs::demand::FoodDemandSnapshot,
    materialized_work_orders: &[MaterializedWorkOrder],
    labor_priority: i32,
) {
    for work_order in materialized_work_orders {
        if !work_order.lifecycle.is_awaiting_inputs() {
            continue;
        }
        let Some(recipe) = recipe_catalog.recipe_definition(work_order.recipe) else {
            continue;
        };
        for input in recipe.inputs {
            let remaining_need = input
                .amount
                .saturating_sub(work_order.inventory.amount(input.resource));
            if remaining_need == 0 {
                continue;
            }
            let actionability = if workstation_invalid {
                JobActionability::Blocked(JobBlocker::WorkstationInvalid {
                    workstation: workstation.workstation,
                    reason: WorkstationJobBlocker::InvalidState,
                })
            } else if workstation_route_blocked {
                JobActionability::Blocked(JobBlocker::RouteUnavailable {
                    source: JobEndpoint::AnyPublicStorage,
                    destination: JobEndpoint::Entity(work_order.workbench),
                })
            } else if work_order
                .committed_public_inputs
                .get(&input.resource)
                .copied()
                .unwrap_or_default()
                < remaining_need
            {
                JobActionability::Blocked(JobBlocker::SourceDepleted {
                    source: JobEndpoint::AnyPublicStorage,
                })
            } else {
                JobActionability::Actionable
            };
            let priority_inputs = food_pipeline_priority_inputs_for_recipe(
                recipe,
                FoodPipelinePriorityContext {
                    food_demand,
                    food_chain_recipe: food_demand.recipe_runs(work_order.recipe) > 0,
                    resource_catalog,
                    taxonomy_queries,
                    work_category: JobKind::HaulToWorkstationInput.work_category(),
                    labor_priority,
                    stage: FoodPipelineStage::WorkbenchInput,
                    target_deficit: work_order.target_deficit,
                },
            );
            desired_jobs.insert(
                WorkstationInputJobIdentity {
                    settlement,
                    workstation: work_order.workbench,
                    input_target: work_order.workbench,
                    recipe: work_order.recipe,
                    resource: input.resource,
                },
                DesiredWorkstationInputJob {
                    core: DesiredJobCore::new(
                        settlement,
                        priority_inputs.labor_priority,
                        priority_inputs.target_deficit,
                    ),
                    urgency: priority_inputs.urgency,
                    workstation: workstation.workstation,
                    input_target: work_order.workbench,
                    purpose: JobWorkstationInputPurpose::WorkbenchInput,
                    workstation_name: workstation.name.clone(),
                    workstation_kind: workstation.building_kind.clone(),
                    recipe: work_order.recipe,
                    resource: input.resource,
                    amount: remaining_need,
                    actionability,
                },
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn extend_station_stock_input_jobs(
    desired_jobs: &mut HashMap<WorkstationInputJobIdentity, DesiredWorkstationInputJob>,
    settlement: Entity,
    workstation: &SortedWorkstation,
    workstation_invalid: bool,
    workstation_route_blocked: bool,
    construction: &ConstructionQueries<'_, '_>,
    reservations: &ReservationQueries<'_, '_>,
    stock_replenishment: &[StationStockReplenishmentRequest],
    recipe_catalog: &RecipeCatalog,
    resource_catalog: &ResourceCatalog,
    taxonomy_queries: &crate::gameplay::catalog::ResourceTaxonomyQueryService,
    food_demand: &crate::gameplay::jobs::demand::FoodDemandSnapshot,
    labor_priority: i32,
) {
    for request in stock_replenishment {
        let destination_available = construction
            .available_workstation_input_capacity(reservations, workstation.workstation);
        let actionability = if workstation_invalid || destination_available.is_none() {
            JobActionability::Blocked(JobBlocker::WorkstationInvalid {
                workstation: workstation.workstation,
                reason: WorkstationJobBlocker::InvalidState,
            })
        } else if workstation_route_blocked {
            JobActionability::Blocked(JobBlocker::RouteUnavailable {
                source: JobEndpoint::AnyPublicStorage,
                destination: JobEndpoint::Entity(workstation.workstation),
            })
        } else if request.blocker == Some(WorkstationInputPlanBlocker::StationStockFull)
            || destination_available.unwrap_or_default() < request.amount
        {
            JobActionability::Blocked(JobBlocker::WorkstationInvalid {
                workstation: workstation.workstation,
                reason: WorkstationJobBlocker::StationStockFull,
            })
        } else if request.blocker == Some(WorkstationInputPlanBlocker::SourceDepleted) {
            JobActionability::Blocked(JobBlocker::SourceDepleted {
                source: JobEndpoint::AnyPublicStorage,
            })
        } else {
            JobActionability::Actionable
        };
        let Some(recipe) = recipe_catalog.recipe_definition(request.recipe) else {
            continue;
        };
        let priority_inputs = food_pipeline_priority_inputs_for_recipe(
            recipe,
            FoodPipelinePriorityContext {
                food_demand,
                food_chain_recipe: food_demand.recipe_runs(request.recipe) > 0,
                resource_catalog,
                taxonomy_queries,
                work_category: JobKind::HaulToWorkstationInput.work_category(),
                labor_priority,
                stage: FoodPipelineStage::StationStockInput,
                target_deficit: request.target_deficit,
            },
        );
        desired_jobs.insert(
            WorkstationInputJobIdentity {
                settlement,
                workstation: workstation.workstation,
                input_target: workstation.workstation,
                recipe: request.recipe,
                resource: request.resource,
            },
            DesiredWorkstationInputJob {
                core: DesiredJobCore::new(
                    settlement,
                    priority_inputs.labor_priority,
                    priority_inputs.target_deficit,
                ),
                urgency: priority_inputs.urgency,
                workstation: workstation.workstation,
                input_target: workstation.workstation,
                purpose: JobWorkstationInputPurpose::StationStock,
                workstation_name: workstation.name.clone(),
                workstation_kind: workstation.building_kind.clone(),
                recipe: request.recipe,
                resource: request.resource,
                amount: request.amount,
                actionability,
            },
        );
    }
}

fn workbench_remaining_station_buffers(
    workstation: &SortedWorkstation,
    work_order_plan: &WorkOrderAllocationPlan,
) -> WorkstationBuffers {
    let mut buffers = workstation.buffers.clone();
    for allocation in work_order_plan.allocations() {
        for (resource, amount) in &allocation.station_stock_inputs {
            let _ = buffers.input_mut().remove(*resource, *amount);
        }
    }
    buffers
}

fn uncommitted_recipe_demands(
    remaining_recipe_demands: &[WorkstationRecipeDemand<'static>],
    work_order_plan: &WorkOrderAllocationPlan,
) -> Vec<WorkstationRecipeDemand<'static>> {
    let mut demands = remaining_recipe_demands.to_vec();
    let mut committed_runs = HashMap::<RecipeId, u32>::new();
    for allocation in work_order_plan.allocations() {
        *committed_runs.entry(allocation.recipe).or_default() += 1;
    }
    for demand in &mut demands {
        let committed = committed_runs
            .remove(&demand.recipe_key)
            .unwrap_or_default();
        demand.remaining_runs = demand.remaining_runs.saturating_sub(committed);
    }
    demands.retain(|demand| demand.remaining_runs > 0);
    demands
}

fn plan_station_stock_replenishment(
    demands: &[WorkstationRecipeDemand<'static>],
    station_stock_policy: &WorkstationStationStockPolicy,
    capacity: &WorkstationCapacity,
    buffers: &WorkstationBuffers,
    public_amounts: &mut BTreeMap<ResourceId, u32>,
) -> Vec<StationStockReplenishmentRequest> {
    let mut requests = Vec::<StationStockReplenishmentRequest>::new();
    let mut remaining_capacity = capacity
        .input_buffer_capacity
        .saturating_sub(buffers.input().total_amount());
    let mut desired_resources = Vec::<(RecipeId, ResourceId, u32, u32)>::new();
    let mut resource_index = HashMap::<ResourceId, usize>::new();
    for demand in demands {
        for input in demand.recipe.inputs {
            let target_amount = station_stock_policy
                .target_amount(input.resource)
                .unwrap_or(input.amount);
            if let Some(index) = resource_index.get(&input.resource).copied() {
                desired_resources[index].2 = desired_resources[index].2.max(target_amount);
                desired_resources[index].3 = desired_resources[index].3.max(demand.target_deficit);
            } else {
                resource_index.insert(input.resource, desired_resources.len());
                desired_resources.push((
                    demand.recipe_key,
                    input.resource,
                    target_amount,
                    demand.target_deficit,
                ));
            }
        }
    }

    let mut buffered_inputs = inventory_resource_amounts(buffers.input());
    let mut missing_resources = desired_resources
        .into_iter()
        .filter_map(|(recipe, resource, target_amount, target_deficit)| {
            let buffered = buffered_inputs.get(&resource).copied().unwrap_or_default();
            let missing = target_amount.saturating_sub(buffered);
            (missing > 0).then_some((recipe, resource, missing, target_deficit))
        })
        .collect::<Vec<_>>();

    while remaining_capacity > 0
        && missing_resources
            .iter()
            .any(|(_, _, missing, _)| *missing > 0)
    {
        let mut progressed = false;
        for (recipe, resource, missing, target_deficit) in &mut missing_resources {
            if remaining_capacity == 0 {
                break;
            }
            if *missing == 0 {
                continue;
            }
            progressed = true;

            let request_index = requests
                .iter()
                .position(|request| request.resource == *resource)
                .unwrap_or_else(|| {
                    requests.push(StationStockReplenishmentRequest {
                        recipe: *recipe,
                        resource: *resource,
                        amount: 0,
                        target_deficit: *target_deficit,
                        blocker: None,
                    });
                    requests.len() - 1
                });
            let request = &mut requests[request_index];
            let available_public = public_amounts.get(resource).copied().unwrap_or_default();
            if available_public == 0 {
                request.blocker = Some(WorkstationInputPlanBlocker::SourceDepleted);
                *missing = 0;
                continue;
            }

            *missing -= 1;
            remaining_capacity -= 1;
            consume_public_amount(public_amounts, *resource, 1);
            *buffered_inputs.entry(*resource).or_default() += 1;
            request.amount += 1;
        }
        if !progressed {
            break;
        }
    }

    for (recipe, resource, missing, target_deficit) in missing_resources {
        if missing == 0 {
            continue;
        }
        let request_index = requests
            .iter()
            .position(|request| request.resource == resource)
            .unwrap_or_else(|| {
                requests.push(StationStockReplenishmentRequest {
                    recipe,
                    resource,
                    amount: 0,
                    target_deficit,
                    blocker: None,
                });
                requests.len() - 1
            });
        let request = &mut requests[request_index];
        if request.blocker.is_none() {
            request.blocker = Some(WorkstationInputPlanBlocker::StationStockFull);
        }
        if request.amount == 0 {
            request.amount = missing;
        }
    }

    requests.retain(|request| request.amount > 0 || request.blocker.is_some());

    requests
}

fn consume_public_amount(
    public_amounts: &mut BTreeMap<ResourceId, u32>,
    resource: ResourceId,
    amount: u32,
) {
    let current = public_amounts.get(&resource).copied().unwrap_or_default();
    let remaining = current.saturating_sub(amount);
    if remaining == 0 {
        public_amounts.remove(&resource);
    } else {
        public_amounts.insert(resource, remaining);
    }
}

#[cfg(test)]
mod tests {

    use super::super::planner::SortedWorkstation;
    use super::super::planner::test_harness::{buffers_with, capacity, recipe_demand};
    use super::*;
    use crate::gameplay::construction::catalog::WorkstationStationStockTarget;
    use crate::gameplay::construction::workstation::{
        ActiveWorkstationWorkers, UnattendedRecipeProcess, WorkstationBufferEntities,
        WorkstationWorkbench, WorkstationWorkbenchAssignment, WorkstationWorkbenchEntities,
        WorkstationWorkbenchSlot, WorkstationWorkbenchState,
    };
    use crate::gameplay::crafting::{CRAFT_PRIMITIVE_KNIFE, CRAFT_WOODEN_SPEAR, DRY_FISH};

    fn spawn_sorted_workstation(
        world: &mut World,
        building_kind: &str,
        capacity: WorkstationCapacity,
        input_entries: &[(ResourceId, u32)],
        output_entries: &[(ResourceId, u32)],
        workbench_states: &[WorkstationWorkbenchState],
    ) -> SortedWorkstation {
        let input_inventory = super::super::planner::test_harness::inventory_with(input_entries);
        let output_inventory = super::super::planner::test_harness::inventory_with(output_entries);
        let input_buffer = world.spawn(input_inventory.clone()).id();
        let output_buffer = world.spawn(output_inventory.clone()).id();

        let mut workbench_entities = Vec::new();
        let mut workbenches = Vec::new();
        for (slot, state) in workbench_states.iter().cloned().enumerate() {
            let mut entity = world.spawn((
                WorkstationWorkbench,
                state.inventory.clone(),
                state.lifecycle,
                WorkstationWorkbenchSlot(slot as u8),
            ));
            if let Some(assignment) = state.assignment {
                entity.insert(assignment);
            }
            if let Some(process) = state.unattended_process.clone() {
                entity.insert(process);
            }
            let workbench = entity.id();
            workbench_entities.push(workbench);
            workbenches.push(WorkstationWorkbenchSnapshot {
                entity: workbench,
                slot: slot as u8,
                lifecycle: state.lifecycle,
                assignment: state.assignment,
                inventory: state.inventory,
                unattended_process: state.unattended_process,
            });
        }

        let workstation = world
            .spawn((
                WorkstationBufferEntities::new(input_buffer, output_buffer),
                WorkstationWorkbenchEntities::new(workbench_entities),
            ))
            .id();

        SortedWorkstation {
            workstation,
            building_kind: BuildingContentId::from(building_kind),
            capacity,
            station_stock_policy: WorkstationStationStockPolicy::default(),
            active_workers: ActiveWorkstationWorkers::default(),
            buffers: WorkstationBuffers::new(input_inventory, output_inventory),
            workbenches,
            name: None,
        }
    }

    #[test]
    fn station_stock_replenishment_plans_optional_stock_without_committed_work_orders() {
        let demands = vec![recipe_demand(CRAFT_PRIMITIVE_KNIFE, 1, 1)];
        let mut public_amounts = BTreeMap::from([(test_id("sticks"), 1), (test_id("stone"), 1)]);

        let requests = plan_station_stock_replenishment(
            &demands,
            &WorkstationStationStockPolicy::default(),
            &capacity(1, 8, 8),
            &buffers_with(&[], &[]),
            &mut public_amounts,
        );

        assert_eq!(requests.len(), 2);
        assert!(requests.contains(&StationStockReplenishmentRequest {
            recipe: CRAFT_PRIMITIVE_KNIFE,
            resource: test_id("sticks"),
            amount: 1,
            target_deficit: 1,
            blocker: None,
        }));
        assert!(requests.contains(&StationStockReplenishmentRequest {
            recipe: CRAFT_PRIMITIVE_KNIFE,
            resource: test_id("stone"),
            amount: 1,
            target_deficit: 1,
            blocker: None,
        }));
        assert!(public_amounts.is_empty());
    }

    #[test]
    fn station_stock_replenishment_round_robins_when_capacity_is_tight() {
        let demands = vec![recipe_demand(CRAFT_WOODEN_SPEAR, 1, 1)];
        let mut public_amounts = BTreeMap::from([(test_id("sticks"), 4), (test_id("stone"), 4)]);

        let requests = plan_station_stock_replenishment(
            &demands,
            &WorkstationStationStockPolicy::default(),
            &capacity(1, 2, 8),
            &buffers_with(&[], &[]),
            &mut public_amounts,
        );

        assert!(requests.contains(&StationStockReplenishmentRequest {
            recipe: CRAFT_WOODEN_SPEAR,
            resource: test_id("sticks"),
            amount: 1,
            target_deficit: 1,
            blocker: Some(WorkstationInputPlanBlocker::StationStockFull),
        }));
        assert!(requests.contains(&StationStockReplenishmentRequest {
            recipe: CRAFT_WOODEN_SPEAR,
            resource: test_id("stone"),
            amount: 1,
            target_deficit: 1,
            blocker: None,
        }));
    }

    #[test]
    fn station_stock_replenishment_uses_authored_targets_when_present() {
        let demands = vec![recipe_demand(CRAFT_PRIMITIVE_KNIFE, 1, 1)];
        let mut public_amounts = BTreeMap::from([(test_id("sticks"), 4), (test_id("stone"), 4)]);
        let policy = WorkstationStationStockPolicy::new(vec![
            WorkstationStationStockTarget {
                resource: test_id("sticks"),
                amount: 2,
            },
            WorkstationStationStockTarget {
                resource: test_id("stone"),
                amount: 1,
            },
        ]);

        let requests = plan_station_stock_replenishment(
            &demands,
            &policy,
            &capacity(1, 8, 8),
            &buffers_with(&[], &[]),
            &mut public_amounts,
        );

        assert!(requests.contains(&StationStockReplenishmentRequest {
            recipe: CRAFT_PRIMITIVE_KNIFE,
            resource: test_id("sticks"),
            amount: 2,
            target_deficit: 1,
            blocker: None,
        }));
        assert!(requests.contains(&StationStockReplenishmentRequest {
            recipe: CRAFT_PRIMITIVE_KNIFE,
            resource: test_id("stone"),
            amount: 1,
            target_deficit: 1,
            blocker: None,
        }));
    }

    #[test]
    fn station_stock_replenishment_reports_station_stock_full_when_capacity_is_exhausted() {
        let demands = vec![recipe_demand(CRAFT_PRIMITIVE_KNIFE, 1, 1)];
        let mut public_amounts = BTreeMap::from([(test_id("sticks"), 2), (test_id("stone"), 2)]);

        let requests = plan_station_stock_replenishment(
            &demands,
            &WorkstationStationStockPolicy::default(),
            &capacity(1, 0, 8),
            &buffers_with(&[], &[]),
            &mut public_amounts,
        );

        assert!(requests.contains(&StationStockReplenishmentRequest {
            recipe: CRAFT_PRIMITIVE_KNIFE,
            resource: test_id("sticks"),
            amount: 1,
            target_deficit: 1,
            blocker: Some(WorkstationInputPlanBlocker::StationStockFull),
        }));
        assert!(requests.contains(&StationStockReplenishmentRequest {
            recipe: CRAFT_PRIMITIVE_KNIFE,
            resource: test_id("stone"),
            amount: 1,
            target_deficit: 1,
            blocker: Some(WorkstationInputPlanBlocker::StationStockFull),
        }));
    }

    #[test]
    fn reconcile_materializes_multiple_unattended_slots_from_station_stock() {
        let mut world = World::new();
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let workstation = spawn_sorted_workstation(
            &mut world,
            "drying_rack",
            WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 6,
                input_buffer_capacity: 6,
                output_buffer_capacity: 4,
            },
            &[(test_id("raw_fish"), 3)],
            &[],
            &[
                WorkstationWorkbenchState {
                    lifecycle: WorkstationWorkbenchLifecycle::Unassigned,
                    assignment: None,
                    inventory: Inventory::default(),
                    unattended_process: None,
                },
                WorkstationWorkbenchState {
                    lifecycle: WorkstationWorkbenchLifecycle::Unassigned,
                    assignment: None,
                    inventory: Inventory::default(),
                    unattended_process: None,
                },
                WorkstationWorkbenchState {
                    lifecycle: WorkstationWorkbenchLifecycle::Unassigned,
                    assignment: None,
                    inventory: Inventory::default(),
                    unattended_process: None,
                },
            ],
        );
        let desired_work_orders = workstation
            .workbenches
            .iter()
            .map(|workbench| DesiredWorkOrder {
                workbench: workbench.entity,
                slot: workbench.slot,
                recipe: DRY_FISH,
                target_deficit: 3,
                station_stock_inputs: BTreeMap::from([(test_id("raw_fish"), 1)]),
                committed_public_inputs: BTreeMap::new(),
                preserved_lifecycle: None,
            })
            .collect::<Vec<_>>();

        let mut state = SystemState::<(
            Commands,
            Query<&WorkstationBufferEntities>,
            Query<(), With<WorkstationWorkbenchCleanupRequested>>,
            Query<(), With<NeedsPublicStorageHauling>>,
        )>::new(&mut world);
        {
            let (mut commands, workstation_buffers, cleanup_requested, cleanup_haul_markers) =
                state.get_mut(&mut world);
            reconcile_workstation_work_orders(
                &mut commands,
                &workstation_buffers,
                &cleanup_requested,
                &cleanup_haul_markers,
                &recipe_catalog,
                &workstation,
                &desired_work_orders,
            );
        }
        state.apply(&mut world);

        for workbench in &workstation.workbenches {
            let entity = world.entity(workbench.entity);
            assert_eq!(
                entity.get::<WorkstationWorkbenchAssignment>(),
                Some(&WorkstationWorkbenchAssignment { recipe: DRY_FISH })
            );
            assert_eq!(
                entity.get::<WorkstationWorkbenchLifecycle>(),
                Some(&WorkstationWorkbenchLifecycle::Ready)
            );
            assert_eq!(
                entity
                    .get::<Inventory>()
                    .unwrap()
                    .amount(test_id("raw_fish")),
                1
            );
        }
        let buffers = world
            .entity(workstation.workstation)
            .get::<WorkstationBufferEntities>()
            .copied()
            .unwrap();
        assert_eq!(
            world
                .entity(buffers.input())
                .get::<Inventory>()
                .unwrap()
                .total_amount(),
            0
        );
    }

    #[test]
    fn reconcile_preserves_runtime_processing_and_ready_to_unload_lifecycles() {
        let mut world = World::new();
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let passive_process = UnattendedRecipeProcess::from_duration(
            DRY_FISH,
            GameTimeDuration::from_hours(12),
            vec![ResourceAmount::new(test_id("dried_fish"), 1)],
        );
        let ready_to_unload_process = UnattendedRecipeProcess::from_duration(
            DRY_FISH,
            GameTimeDuration::from_hours(12),
            vec![ResourceAmount::new(test_id("dried_fish"), 1)],
        );
        let workstation = spawn_sorted_workstation(
            &mut world,
            "drying_rack",
            WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 2,
                input_buffer_capacity: 6,
                output_buffer_capacity: 4,
            },
            &[],
            &[],
            &[
                WorkstationWorkbenchState {
                    lifecycle: WorkstationWorkbenchLifecycle::PassiveProcessing,
                    assignment: Some(WorkstationWorkbenchAssignment { recipe: DRY_FISH }),
                    inventory: Inventory::default(),
                    unattended_process: Some(passive_process.clone()),
                },
                WorkstationWorkbenchState {
                    lifecycle: WorkstationWorkbenchLifecycle::ReadyToUnload,
                    assignment: Some(WorkstationWorkbenchAssignment { recipe: DRY_FISH }),
                    inventory: Inventory::default(),
                    unattended_process: Some(ready_to_unload_process.clone()),
                },
            ],
        );
        let (desired_work_orders, _) = preserve_matching_work_orders(
            &[recipe_demand(DRY_FISH, 2, 2)],
            &workstation.workbenches,
        );

        let mut state = SystemState::<(
            Commands,
            Query<&WorkstationBufferEntities>,
            Query<(), With<WorkstationWorkbenchCleanupRequested>>,
            Query<(), With<NeedsPublicStorageHauling>>,
        )>::new(&mut world);
        {
            let (mut commands, workstation_buffers, cleanup_requested, cleanup_haul_markers) =
                state.get_mut(&mut world);
            reconcile_workstation_work_orders(
                &mut commands,
                &workstation_buffers,
                &cleanup_requested,
                &cleanup_haul_markers,
                &recipe_catalog,
                &workstation,
                &desired_work_orders,
            );
        }
        state.apply(&mut world);

        let passive = world.entity(workstation.workbenches[0].entity);
        assert_eq!(
            passive.get::<WorkstationWorkbenchLifecycle>(),
            Some(&WorkstationWorkbenchLifecycle::PassiveProcessing)
        );
        assert_eq!(
            passive.get::<UnattendedRecipeProcess>(),
            Some(&passive_process)
        );

        let ready_to_unload = world.entity(workstation.workbenches[1].entity);
        assert_eq!(
            ready_to_unload.get::<WorkstationWorkbenchLifecycle>(),
            Some(&WorkstationWorkbenchLifecycle::ReadyToUnload)
        );
        assert_eq!(
            ready_to_unload.get::<UnattendedRecipeProcess>(),
            Some(&ready_to_unload_process)
        );
    }

    #[test]
    fn reconcile_resets_empty_undesired_workbench_to_unassigned() {
        let mut world = World::new();
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let workstation = spawn_sorted_workstation(
            &mut world,
            "crafters_hut",
            WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: 6,
                output_buffer_capacity: 4,
            },
            &[],
            &[],
            &[WorkstationWorkbenchState {
                lifecycle: WorkstationWorkbenchLifecycle::Ready,
                assignment: Some(WorkstationWorkbenchAssignment {
                    recipe: CRAFT_WOODEN_SPEAR,
                }),
                inventory: Inventory::default(),
                unattended_process: None,
            }],
        );
        let workbench = workstation.workbenches[0].entity;
        world.entity_mut(workbench).insert((
            WorkstationWorkbenchCleanupRequested,
            NeedsPublicStorageHauling,
        ));

        let mut state = SystemState::<(
            Commands,
            Query<&WorkstationBufferEntities>,
            Query<(), With<WorkstationWorkbenchCleanupRequested>>,
            Query<(), With<NeedsPublicStorageHauling>>,
        )>::new(&mut world);
        {
            let (mut commands, workstation_buffers, cleanup_requested, cleanup_haul_markers) =
                state.get_mut(&mut world);
            reconcile_workstation_work_orders(
                &mut commands,
                &workstation_buffers,
                &cleanup_requested,
                &cleanup_haul_markers,
                &recipe_catalog,
                &workstation,
                &[],
            );
        }
        state.apply(&mut world);

        let entity = world.entity(workbench);
        assert_eq!(
            entity.get::<WorkstationWorkbenchLifecycle>(),
            Some(&WorkstationWorkbenchLifecycle::Unassigned)
        );
        assert!(entity.get::<WorkstationWorkbenchAssignment>().is_none());
        assert!(!entity.contains::<WorkstationWorkbenchCleanupRequested>());
        assert!(!entity.contains::<NeedsPublicStorageHauling>());
    }

    #[test]
    fn direct_input_jobs_only_target_awaiting_unattended_workbenches() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let resource_catalog = crate::prelude::test_resource_catalog();
        let taxonomy_queries = default_resource_taxonomy_query_service();
        let mut food_demand = crate::gameplay::jobs::demand::FoodDemandSnapshot::default();
        food_demand.direct_edible_deficit = 2;
        let awaiting = Entity::from_raw_u32(2).unwrap();
        let ready = Entity::from_raw_u32(3).unwrap();
        let processing = Entity::from_raw_u32(4).unwrap();
        let ready_to_unload = Entity::from_raw_u32(5).unwrap();
        let workstation = SortedWorkstation {
            workstation: Entity::from_raw_u32(1).unwrap(),
            building_kind: BuildingContentId::from("drying_rack"),
            capacity: WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 6,
                input_buffer_capacity: 6,
                output_buffer_capacity: 4,
            },
            station_stock_policy: WorkstationStationStockPolicy::default(),
            active_workers: ActiveWorkstationWorkers::default(),
            buffers: WorkstationBuffers::default(),
            workbenches: vec![
                WorkstationWorkbenchSnapshot {
                    entity: awaiting,
                    slot: 0,
                    lifecycle: WorkstationWorkbenchLifecycle::AwaitingInputs,
                    assignment: Some(WorkstationWorkbenchAssignment { recipe: DRY_FISH }),
                    inventory: Inventory::default(),
                    unattended_process: None,
                },
                WorkstationWorkbenchSnapshot {
                    entity: ready,
                    slot: 1,
                    lifecycle: WorkstationWorkbenchLifecycle::Ready,
                    assignment: Some(WorkstationWorkbenchAssignment { recipe: DRY_FISH }),
                    inventory: super::super::planner::test_harness::inventory_with(&[(
                        test_id("raw_fish"),
                        1,
                    )]),
                    unattended_process: None,
                },
                WorkstationWorkbenchSnapshot {
                    entity: processing,
                    slot: 2,
                    lifecycle: WorkstationWorkbenchLifecycle::PassiveProcessing,
                    assignment: Some(WorkstationWorkbenchAssignment { recipe: DRY_FISH }),
                    inventory: Inventory::default(),
                    unattended_process: None,
                },
                WorkstationWorkbenchSnapshot {
                    entity: ready_to_unload,
                    slot: 3,
                    lifecycle: WorkstationWorkbenchLifecycle::ReadyToUnload,
                    assignment: Some(WorkstationWorkbenchAssignment { recipe: DRY_FISH }),
                    inventory: Inventory::default(),
                    unattended_process: None,
                },
            ],
            name: None,
        };
        let materialized_work_orders = vec![
            MaterializedWorkOrder {
                workbench: awaiting,
                recipe: DRY_FISH,
                target_deficit: 1,
                lifecycle: WorkstationWorkbenchLifecycle::AwaitingInputs,
                inventory: Inventory::default(),
                committed_public_inputs: BTreeMap::from([(test_id("raw_fish"), 1)]),
            },
            MaterializedWorkOrder {
                workbench: ready,
                recipe: DRY_FISH,
                target_deficit: 1,
                lifecycle: WorkstationWorkbenchLifecycle::Ready,
                inventory: super::super::planner::test_harness::inventory_with(&[(
                    test_id("raw_fish"),
                    1,
                )]),
                committed_public_inputs: BTreeMap::from([(test_id("raw_fish"), 1)]),
            },
            MaterializedWorkOrder {
                workbench: processing,
                recipe: DRY_FISH,
                target_deficit: 1,
                lifecycle: WorkstationWorkbenchLifecycle::PassiveProcessing,
                inventory: Inventory::default(),
                committed_public_inputs: BTreeMap::from([(test_id("raw_fish"), 1)]),
            },
            MaterializedWorkOrder {
                workbench: ready_to_unload,
                recipe: DRY_FISH,
                target_deficit: 1,
                lifecycle: WorkstationWorkbenchLifecycle::ReadyToUnload,
                inventory: Inventory::default(),
                committed_public_inputs: BTreeMap::from([(test_id("raw_fish"), 1)]),
            },
        ];
        let mut desired_jobs = HashMap::new();

        extend_direct_workbench_input_jobs(
            &mut desired_jobs,
            Entity::from_raw_u32(3).unwrap(),
            &workstation,
            false,
            false,
            &recipe_catalog,
            &resource_catalog,
            taxonomy_queries,
            &food_demand,
            &materialized_work_orders,
            7,
        );

        assert_eq!(desired_jobs.len(), 1);
        let job = desired_jobs.values().next().unwrap();
        assert_eq!(job.workstation, workstation.workstation);
        assert_eq!(job.input_target, awaiting);
        assert_eq!(job.purpose, JobWorkstationInputPurpose::WorkbenchInput);
        assert_eq!(job.recipe, DRY_FISH);
        assert_eq!(job.resource, test_id("raw_fish"));
        assert_eq!(job.amount, 1);
        assert_eq!(job.actionability, JobActionability::Actionable);
        assert_eq!(job.urgency, JobUrgency::PipelineUnblocker);
        assert_eq!(job.core.priority_deficit, 1);
    }

    #[test]
    fn direct_input_jobs_keep_preserved_food_pipeline_work_below_immediate_access() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let resource_catalog = crate::prelude::test_resource_catalog();
        let taxonomy_queries = default_resource_taxonomy_query_service();
        let mut food_demand = crate::gameplay::jobs::demand::FoodDemandSnapshot::default();
        food_demand.stable_reserve_deficit = 2;
        let awaiting = Entity::from_raw_u32(2).unwrap();
        let workstation = SortedWorkstation {
            workstation: Entity::from_raw_u32(1).unwrap(),
            building_kind: BuildingContentId::from("drying_rack"),
            capacity: WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 6,
                input_buffer_capacity: 6,
                output_buffer_capacity: 4,
            },
            station_stock_policy: WorkstationStationStockPolicy::default(),
            active_workers: ActiveWorkstationWorkers::default(),
            buffers: WorkstationBuffers::default(),
            workbenches: vec![WorkstationWorkbenchSnapshot {
                entity: awaiting,
                slot: 0,
                lifecycle: WorkstationWorkbenchLifecycle::AwaitingInputs,
                assignment: Some(WorkstationWorkbenchAssignment { recipe: DRY_FISH }),
                inventory: Inventory::default(),
                unattended_process: None,
            }],
            name: None,
        };
        let materialized_work_orders = vec![MaterializedWorkOrder {
            workbench: awaiting,
            recipe: DRY_FISH,
            target_deficit: 1,
            lifecycle: WorkstationWorkbenchLifecycle::AwaitingInputs,
            inventory: Inventory::default(),
            committed_public_inputs: BTreeMap::from([(test_id("raw_fish"), 1)]),
        }];
        let mut desired_jobs = HashMap::new();

        extend_direct_workbench_input_jobs(
            &mut desired_jobs,
            Entity::from_raw_u32(3).unwrap(),
            &workstation,
            false,
            false,
            &recipe_catalog,
            &resource_catalog,
            taxonomy_queries,
            &food_demand,
            &materialized_work_orders,
            7,
        );

        let job = desired_jobs.values().next().unwrap();
        assert_eq!(job.urgency, JobUrgency::PipelineUnblocker);
    }

    #[test]
    fn direct_input_jobs_keep_missing_immediate_food_inputs_urgent() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let resource_catalog = crate::prelude::test_resource_catalog();
        let taxonomy_queries = default_resource_taxonomy_query_service();
        let mut food_demand = crate::gameplay::jobs::demand::FoodDemandSnapshot::default();
        food_demand.direct_edible_deficit = 2;
        let awaiting = Entity::from_raw_u32(2).unwrap();
        let workstation = SortedWorkstation {
            workstation: Entity::from_raw_u32(1).unwrap(),
            building_kind: BuildingContentId::from("drying_rack"),
            capacity: WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 6,
                input_buffer_capacity: 6,
                output_buffer_capacity: 4,
            },
            station_stock_policy: WorkstationStationStockPolicy::default(),
            active_workers: ActiveWorkstationWorkers::default(),
            buffers: WorkstationBuffers::default(),
            workbenches: vec![WorkstationWorkbenchSnapshot {
                entity: awaiting,
                slot: 0,
                lifecycle: WorkstationWorkbenchLifecycle::AwaitingInputs,
                assignment: Some(WorkstationWorkbenchAssignment { recipe: DRY_FISH }),
                inventory: Inventory::default(),
                unattended_process: None,
            }],
            name: None,
        };
        let materialized_work_orders = vec![MaterializedWorkOrder {
            workbench: awaiting,
            recipe: DRY_FISH,
            target_deficit: 1,
            lifecycle: WorkstationWorkbenchLifecycle::AwaitingInputs,
            inventory: Inventory::default(),
            committed_public_inputs: BTreeMap::new(),
        }];
        let mut desired_jobs = HashMap::new();

        extend_direct_workbench_input_jobs(
            &mut desired_jobs,
            Entity::from_raw_u32(3).unwrap(),
            &workstation,
            false,
            false,
            &recipe_catalog,
            &resource_catalog,
            taxonomy_queries,
            &food_demand,
            &materialized_work_orders,
            7,
        );

        let job = desired_jobs.values().next().unwrap();
        assert_eq!(
            job.actionability,
            JobActionability::Blocked(JobBlocker::SourceDepleted {
                source: JobEndpoint::AnyPublicStorage,
            })
        );
        assert_eq!(job.urgency, JobUrgency::PipelineUnblocker);
        assert_eq!(job.core.priority_deficit, 1);
    }

    #[test]
    fn non_food_direct_input_jobs_stay_normal_without_priority_hack() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let resource_catalog = crate::prelude::test_resource_catalog();
        let taxonomy_queries = default_resource_taxonomy_query_service();
        let awaiting = Entity::from_raw_u32(2).unwrap();
        let workstation = SortedWorkstation {
            workstation: Entity::from_raw_u32(1).unwrap(),
            building_kind: BuildingContentId::from("crafters_hut"),
            capacity: WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 6,
                input_buffer_capacity: 6,
                output_buffer_capacity: 4,
            },
            station_stock_policy: WorkstationStationStockPolicy::default(),
            active_workers: ActiveWorkstationWorkers::default(),
            buffers: WorkstationBuffers::default(),
            workbenches: vec![WorkstationWorkbenchSnapshot {
                entity: awaiting,
                slot: 0,
                lifecycle: WorkstationWorkbenchLifecycle::AwaitingInputs,
                assignment: Some(WorkstationWorkbenchAssignment {
                    recipe: CRAFT_PRIMITIVE_KNIFE,
                }),
                inventory: Inventory::default(),
                unattended_process: None,
            }],
            name: None,
        };
        let materialized_work_orders = vec![MaterializedWorkOrder {
            workbench: awaiting,
            recipe: CRAFT_PRIMITIVE_KNIFE,
            target_deficit: 1,
            lifecycle: WorkstationWorkbenchLifecycle::AwaitingInputs,
            inventory: Inventory::default(),
            committed_public_inputs: BTreeMap::from([
                (test_id("sticks"), 1),
                (test_id("stone"), 1),
            ]),
        }];
        let mut desired_jobs = HashMap::new();

        extend_direct_workbench_input_jobs(
            &mut desired_jobs,
            Entity::from_raw_u32(3).unwrap(),
            &workstation,
            false,
            false,
            &recipe_catalog,
            &resource_catalog,
            taxonomy_queries,
            &crate::gameplay::jobs::demand::FoodDemandSnapshot::default(),
            &materialized_work_orders,
            7,
        );

        let mut jobs: Vec<_> = desired_jobs.values().collect();
        jobs.sort_by_key(|job| job.resource);
        assert_eq!(jobs.len(), 2);
        assert!(jobs.iter().all(|job| job.urgency == JobUrgency::Normal));
        assert!(jobs.iter().all(|job| job.core.priority_deficit == 1));
    }

    #[test]
    fn station_stock_input_jobs_are_lower_urgency_than_direct_immediate_food_inputs() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let resource_catalog = crate::prelude::test_resource_catalog();
        let taxonomy_queries = default_resource_taxonomy_query_service();
        let mut food_demand = crate::gameplay::jobs::demand::FoodDemandSnapshot::default();
        food_demand.direct_edible_deficit = 2;
        let mut world = World::new();
        let workstation = spawn_sorted_workstation(
            &mut world,
            "drying_rack",
            WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: 6,
                output_buffer_capacity: 4,
            },
            &[],
            &[],
            &[],
        );
        let requests = vec![StationStockReplenishmentRequest {
            recipe: DRY_FISH,
            resource: test_id("raw_fish"),
            amount: 1,
            target_deficit: 1,
            blocker: None,
        }];
        let mut desired_jobs = HashMap::new();
        let mut state = SystemState::<(ConstructionQueries, ReservationQueries)>::new(&mut world);
        let (construction, reservations) = state.get(&world);

        extend_station_stock_input_jobs(
            &mut desired_jobs,
            Entity::from_raw_u32(3).unwrap(),
            &workstation,
            false,
            false,
            &construction,
            &reservations,
            &requests,
            &recipe_catalog,
            &resource_catalog,
            taxonomy_queries,
            &food_demand,
            7,
        );

        let job = desired_jobs.values().next().unwrap();
        assert_eq!(job.purpose, JobWorkstationInputPurpose::StationStock);
        assert_eq!(job.urgency, JobUrgency::Normal);
        assert_eq!(job.core.priority_deficit, 1);
    }
}
