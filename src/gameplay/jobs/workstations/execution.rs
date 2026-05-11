use super::planner::{
    FoodPipelinePriorityContext, FoodPipelineStage, PortableRecipeDemandContext,
    RecipeDemandContext, SortedWorkstation, WorkstationPlanningContext,
    collect_opportunistic_carried_portable_demands, collect_portable_recipe_demands,
    collect_workstation_recipe_demands, food_pipeline_priority_inputs_for_recipe,
    plan_portable_recipe_execution_batches,
};
use super::*;
use crate::gameplay::catalog::default_resource_taxonomy_query_service;
use crate::gameplay::jobs::desired::workstation::RecipeExecutionPlanBlocker;

#[allow(clippy::too_many_arguments)]
pub fn sync_recipe_execution_jobs(
    mut commands: Commands,
    dirty_jobs: Res<DirtySettlementJobFamilies>,
    planning: Res<JobsPlanningSnapshot>,
    inventory: InventoryQueries,
    construction: ConstructionQueries,
    reservations: ReservationQueries,
    spatial: SpatialQueries,
    game_time_config: Res<GameTimeConfig>,
    construction_catalog: Res<ConstructionCatalog>,
    recipe_catalog: Option<Res<RecipeCatalog>>,
    resource_catalog: Res<ResourceCatalog>,
    node_catalog: Res<NodeCatalog>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut recipe_jobs: NonTransferJobQuery<'_, '_>,
) {
    let dirty_settlements = dirty_jobs.settlements(JobsPlanningDirtyFamily::RecipeExecution);
    if dirty_settlements.is_empty() {
        return;
    }
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = jobs_perf_scope(
        perf_collector,
        JOBS_RECIPE_EXECUTION_SYNC_GROUP,
        "sync_recipe_execution_jobs",
    );

    let owned_recipe_catalog = clone_or_load_recipe_catalog(
        recipe_catalog.as_deref(),
        &resource_catalog,
        perf_collector,
        JOBS_RECIPE_EXECUTION_SYNC_GROUP,
        "workstation execution should be able to load the recipe catalog",
    );
    let mut desired_jobs =
        HashMap::<RecipeExecutionJobKeyIdentity, DesiredRecipeExecutionJob>::new();
    let taxonomy_queries = default_resource_taxonomy_query_service();

    for (_settlement, settlement_plan) in planning
        .iter_settlements(&construction_catalog)
        .filter(|(settlement, _)| dirty_settlements.contains(settlement))
    {
        let workstation_snapshot = settlement_plan.workstation;
        let context = workstation_snapshot.as_context(&settlement_plan);

        extend_workstation_recipe_execution_jobs(
            &mut desired_jobs,
            &workstation_snapshot.sorted_workstations,
            &context,
            &construction,
            &reservations,
            &spatial,
            &owned_recipe_catalog,
            &resource_catalog,
            taxonomy_queries,
            &game_time_config,
        );
        extend_portable_recipe_execution_jobs(
            &mut desired_jobs,
            &workstation_snapshot.sorted_workstations,
            &context,
            &inventory,
            &construction,
            &reservations,
            &spatial,
            &owned_recipe_catalog,
            &resource_catalog,
            taxonomy_queries,
            &game_time_config,
        );
    }
    record_jobs_perf_counter(
        perf_collector,
        JOBS_RECIPE_EXECUTION_SYNC_GROUP,
        "unattended_start_jobs_total",
        desired_jobs
            .values()
            .filter(|job| job.phase == RecipeExecutionPhase::UnattendedStart)
            .count() as u64,
    );
    record_jobs_perf_counter(
        perf_collector,
        JOBS_RECIPE_EXECUTION_SYNC_GROUP,
        "unattended_unload_jobs_total",
        desired_jobs
            .values()
            .filter(|job| job.phase == RecipeExecutionPhase::UnattendedUnload)
            .count() as u64,
    );
    record_job_sync_run(
        perf_collector,
        JOBS_RECIPE_EXECUTION_SYNC_GROUP,
        dirty_settlements.len(),
        desired_jobs.len(),
    );

    reconcile::sync_non_transfer_job_family_for_settlements::<RecipeExecutionJobFamily>(
        &mut commands,
        perf_collector,
        JOBS_RECIPE_EXECUTION_SYNC_GROUP,
        &mut recipe_jobs,
        desired_jobs,
        dirty_settlements,
        true,
        &resource_catalog,
        &node_catalog,
        &owned_recipe_catalog,
        &construction_catalog,
    );
}

#[allow(clippy::too_many_arguments)]
fn extend_workstation_recipe_execution_jobs(
    desired_jobs: &mut HashMap<RecipeExecutionJobKeyIdentity, DesiredRecipeExecutionJob>,
    settlement_workstations: &[SortedWorkstation],
    context: &WorkstationPlanningContext<'_>,
    construction: &ConstructionQueries<'_, '_>,
    reservations: &ReservationQueries<'_, '_>,
    spatial: &SpatialQueries<'_, '_>,
    recipe_catalog: &RecipeCatalog,
    resource_catalog: &ResourceCatalog,
    taxonomy_queries: &crate::gameplay::catalog::ResourceTaxonomyQueryService,
    game_time_config: &GameTimeConfig,
) {
    for ws in settlement_workstations {
        let available_slots = ws.capacity.worker_slots.saturating_sub(ws.active_workers.0);
        let recipe_demands = collect_workstation_recipe_demands(
            recipe_catalog,
            &ws.building_kind,
            RecipeDemandContext {
                construction_catalog: context.construction_catalog,
                unlock_state: context.unlock_state,
                summary: context.summary,
                resource_targets: context.resource_targets,
                target_deficits: &context.target_deficits,
                food_demand: context.food_demand,
                seed_demand: context.seed_demand,
                portable_routing: &context.portable_routing,
            },
        );
        let route_blocked = !construction.is_enterable(ws.workstation)
            && spatial
                .navigation_grid()
                .zip(spatial.entity_grid_rect(ws.workstation))
                .is_some_and(|(navigation, rect)| navigation.interaction_cells(rect).is_empty());
        let mut remaining_slots = extend_unattended_workbench_recipe_execution_jobs(
            desired_jobs,
            ws,
            context,
            construction,
            reservations,
            recipe_catalog,
            game_time_config,
            route_blocked,
            available_slots,
            resource_catalog,
            taxonomy_queries,
        );
        for demand in recipe_demands {
            if matches!(
                demand.recipe.workstation_execution_mode,
                crate::gameplay::crafting::WorkstationRecipeExecutionMode::Unattended
            ) {
                continue;
            }
            let work_amount = recipe_work_amount(
                demand.recipe,
                RecipeExecutionContext::Workstation,
                game_time_config,
            );
            let output_units: u32 = demand
                .recipe
                .outputs
                .iter()
                .map(|output| output.amount)
                .sum();
            let matching_workbenches: Vec<_> = ws
                .workbenches
                .iter()
                .filter(|workbench| {
                    workbench
                        .assignment
                        .is_some_and(|assignment| assignment.recipe == demand.recipe_key)
                })
                .collect();
            let ready_workbenches: Vec<_> = matching_workbenches
                .iter()
                .copied()
                .filter(|workbench| workbench.lifecycle.is_ready_for_attended_execution())
                .take(usize::from(remaining_slots))
                .collect();
            if ready_workbenches.is_empty() {
                if let Some(reason) = workstation_execution_blocker(
                    ws,
                    &matching_workbenches,
                    available_slots,
                    output_units,
                    construction,
                    reservations,
                ) {
                    let priority_inputs = food_pipeline_priority_inputs_for_recipe(
                        demand.recipe,
                        FoodPipelinePriorityContext {
                            food_demand: context.food_demand,
                            food_chain_recipe: context.food_demand.recipe_runs(demand.recipe_key)
                                > 0,
                            resource_catalog,
                            taxonomy_queries,
                            work_category: JobKind::RecipeExecution.work_category(),
                            labor_priority: context.labor_priority,
                            stage: FoodPipelineStage::CleanupUnblocker,
                            target_deficit: demand.target_deficit,
                        },
                    );
                    let desired = DesiredRecipeExecutionJob::workstation_blocked(
                        DesiredJobCore::new(
                            context.settlement,
                            priority_inputs.labor_priority,
                            priority_inputs.target_deficit,
                        ),
                        ws.workstation,
                        demand.recipe_key,
                        work_amount,
                    )
                    .with_urgency(priority_inputs.urgency)
                    .with_actionability(JobActionability::Blocked(JobBlocker::WorkstationInvalid {
                        workstation: ws.workstation,
                        reason,
                    }))
                    .with_workstation_metadata(ws.name.clone(), ws.building_kind.clone());
                    desired_jobs.insert(desired.identity(), desired);
                }
                continue;
            }
            for workbench in ready_workbenches {
                let actionability = if route_blocked {
                    JobActionability::Blocked(JobBlocker::RouteUnavailable {
                        source: JobEndpoint::Entity(workbench.entity),
                        destination: JobEndpoint::None,
                    })
                } else if construction
                    .available_work_order_output_capacity(reservations, workbench.entity)
                    .unwrap_or_default()
                    < output_units
                {
                    JobActionability::Blocked(JobBlocker::WorkstationInvalid {
                        workstation: ws.workstation,
                        reason: WorkstationJobBlocker::OutputBlocked,
                    })
                } else {
                    JobActionability::Actionable
                };
                let priority_inputs = food_pipeline_priority_inputs_for_recipe(
                    demand.recipe,
                    FoodPipelinePriorityContext {
                        food_demand: context.food_demand,
                        food_chain_recipe: context.food_demand.recipe_runs(demand.recipe_key) > 0,
                        resource_catalog,
                        taxonomy_queries,
                        work_category: JobKind::RecipeExecution.work_category(),
                        labor_priority: context.labor_priority,
                        stage: FoodPipelineStage::Execution,
                        target_deficit: demand.target_deficit,
                    },
                );
                let desired = DesiredRecipeExecutionJob::workstation(
                    DesiredJobCore::new(
                        context.settlement,
                        priority_inputs.labor_priority,
                        priority_inputs.target_deficit,
                    ),
                    ws.workstation,
                    workbench.entity,
                    workbench.slot,
                    demand.recipe_key,
                    work_amount,
                )
                .with_urgency(priority_inputs.urgency)
                .with_actionability(actionability)
                .with_workstation_metadata(ws.name.clone(), ws.building_kind.clone());
                desired_jobs.insert(desired.identity(), desired);
                remaining_slots = remaining_slots.saturating_sub(1);
                if remaining_slots == 0 {
                    break;
                }
            }
            if remaining_slots == 0 {
                break;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn extend_unattended_workbench_recipe_execution_jobs(
    desired_jobs: &mut HashMap<RecipeExecutionJobKeyIdentity, DesiredRecipeExecutionJob>,
    workstation: &SortedWorkstation,
    context: &WorkstationPlanningContext<'_>,
    construction: &ConstructionQueries<'_, '_>,
    reservations: &ReservationQueries<'_, '_>,
    recipe_catalog: &RecipeCatalog,
    game_time_config: &GameTimeConfig,
    route_blocked: bool,
    available_slots: u8,
    resource_catalog: &ResourceCatalog,
    taxonomy_queries: &crate::gameplay::catalog::ResourceTaxonomyQueryService,
) -> u8 {
    let mut remaining_slots = available_slots;
    for phase in [
        RecipeExecutionPhase::UnattendedUnload,
        RecipeExecutionPhase::UnattendedStart,
    ] {
        for workbench in workstation
            .workbenches
            .iter()
            .filter(|workbench| match phase {
                RecipeExecutionPhase::UnattendedUnload => workbench.lifecycle.is_ready_to_unload(),
                RecipeExecutionPhase::UnattendedStart => {
                    workbench.lifecycle.is_ready_for_attended_execution()
                }
                RecipeExecutionPhase::Attended => false,
            })
        {
            if remaining_slots == 0 {
                return 0;
            }
            let Some(assignment) = workbench.assignment else {
                continue;
            };
            let recipe = assignment.recipe.definition(recipe_catalog);
            if !matches!(
                recipe.workstation_execution_mode,
                crate::gameplay::crafting::WorkstationRecipeExecutionMode::Unattended
            ) {
                continue;
            }
            let work_amount = match phase {
                RecipeExecutionPhase::UnattendedStart => {
                    crate::gameplay::crafting::unattended_start_work_amount(
                        recipe,
                        game_time_config,
                    )
                }
                RecipeExecutionPhase::UnattendedUnload => {
                    crate::gameplay::crafting::unattended_unload_work_amount(
                        recipe,
                        game_time_config,
                    )
                }
                RecipeExecutionPhase::Attended => None,
            }
            .unwrap_or_else(|| {
                unreachable!("unattended workstation execution should have authored phase work")
            });
            let output_units: u32 = recipe.outputs.iter().map(|output| output.amount).sum();
            let actionability = if route_blocked {
                JobActionability::Blocked(JobBlocker::RouteUnavailable {
                    source: JobEndpoint::Entity(workbench.entity),
                    destination: JobEndpoint::None,
                })
            } else if matches!(phase, RecipeExecutionPhase::UnattendedUnload)
                && construction
                    .available_workstation_output_capacity(reservations, workstation.workstation)
                    .unwrap_or_default()
                    < output_units
            {
                JobActionability::Blocked(JobBlocker::WorkstationInvalid {
                    workstation: workstation.workstation,
                    reason: WorkstationJobBlocker::OutputBlocked,
                })
            } else {
                JobActionability::Actionable
            };
            let priority_inputs = food_pipeline_priority_inputs_for_recipe(
                recipe,
                FoodPipelinePriorityContext {
                    food_demand: context.food_demand,
                    food_chain_recipe: context.food_demand.recipe_runs(assignment.recipe) > 0,
                    resource_catalog,
                    taxonomy_queries,
                    work_category: JobKind::RecipeExecution.work_category(),
                    labor_priority: context.labor_priority,
                    stage: match phase {
                        RecipeExecutionPhase::UnattendedStart | RecipeExecutionPhase::Attended => {
                            FoodPipelineStage::Execution
                        }
                        RecipeExecutionPhase::UnattendedUnload => FoodPipelineStage::OutputUnload,
                    },
                    target_deficit: output_units.max(1),
                },
            );
            let desired = DesiredRecipeExecutionJob::workstation(
                DesiredJobCore::new(
                    context.settlement,
                    priority_inputs.labor_priority,
                    priority_inputs.target_deficit,
                ),
                workstation.workstation,
                workbench.entity,
                workbench.slot,
                assignment.recipe,
                work_amount,
            )
            .with_urgency(priority_inputs.urgency)
            .with_phase(phase)
            .with_actionability(actionability)
            .with_workstation_metadata(workstation.name.clone(), workstation.building_kind.clone());
            desired_jobs.insert(desired.identity(), desired);
            remaining_slots = remaining_slots.saturating_sub(1);
        }
    }
    remaining_slots
}

fn workstation_execution_blocker(
    workstation: &SortedWorkstation,
    matching_workbenches: &[&crate::gameplay::construction::workstation::WorkstationWorkbenchSnapshot],
    available_slots: u8,
    output_units: u32,
    construction: &ConstructionQueries<'_, '_>,
    reservations: &ReservationQueries<'_, '_>,
) -> Option<WorkstationJobBlocker> {
    if matching_workbenches.is_empty() {
        return workstation
            .workbenches
            .iter()
            .any(|workbench| workbench.assignment.is_some())
            .then_some(WorkstationJobBlocker::NoReadyWorkbench);
    }
    let ready_workbenches = matching_workbenches
        .iter()
        .filter(|workbench| workbench.lifecycle.is_ready_for_attended_execution())
        .count();
    if ready_workbenches > 0 && available_slots == 0 {
        return Some(WorkstationJobBlocker::NoExecutionSlots);
    }
    if matching_workbenches
        .iter()
        .any(|workbench| workbench.lifecycle.is_awaiting_inputs())
    {
        return Some(WorkstationJobBlocker::MissingWorkbenchInputs);
    }
    if construction
        .available_workstation_output_capacity(reservations, workstation.workstation)
        .unwrap_or_default()
        < output_units
    {
        return Some(WorkstationJobBlocker::OutputBlocked);
    }
    Some(WorkstationJobBlocker::NoReadyWorkbench)
}

#[allow(clippy::too_many_arguments)]
fn extend_portable_recipe_execution_jobs(
    desired_jobs: &mut HashMap<RecipeExecutionJobKeyIdentity, DesiredRecipeExecutionJob>,
    _settlement_workstations: &[SortedWorkstation],
    context: &WorkstationPlanningContext<'_>,
    inventory: &InventoryQueries<'_, '_>,
    construction: &ConstructionQueries<'_, '_>,
    reservations: &ReservationQueries<'_, '_>,
    spatial: &SpatialQueries<'_, '_>,
    recipe_catalog: &RecipeCatalog,
    resource_catalog: &ResourceCatalog,
    taxonomy_queries: &crate::gameplay::catalog::ResourceTaxonomyQueryService,
    game_time_config: &GameTimeConfig,
) {
    if !context.has_public_storage {
        return;
    }

    let portable_workers =
        u8::try_from(context.portable_recipe_workers.min(u32::from(u8::MAX))).unwrap_or(u8::MAX);
    if portable_workers == 0 {
        return;
    }

    let carried_demands = collect_opportunistic_carried_portable_demands(
        recipe_catalog,
        PortableRecipeDemandContext {
            unlock_state: context.unlock_state,
            summary: context.summary,
            resource_targets: context.resource_targets,
            food_demand: context.food_demand,
            seed_demand: context.seed_demand,
            target_deficits: &context.target_deficits,
            portable_routing: &context.portable_routing,
        },
    );
    let mut next_portable_slot = 0u8;
    for targeted_demand in carried_demands {
        let Some(actionability) = portable_recipe_execution_actionability(
            &targeted_demand.demand,
            context.settlement,
            Some(targeted_demand.worker),
            targeted_demand.demand.remaining_runs,
            None,
            inventory,
            construction,
            reservations,
            spatial,
        ) else {
            continue;
        };
        next_portable_slot = spawn_portable_recipe_execution_jobs_for_demand(
            desired_jobs,
            context,
            targeted_demand.demand,
            game_time_config,
            next_portable_slot,
            match actionability {
                JobActionability::Actionable => {
                    u8::try_from(targeted_demand.demand.remaining_runs).unwrap_or(u8::MAX)
                }
                JobActionability::Blocked(_) => 1,
            },
            Some(targeted_demand.worker),
            actionability,
            resource_catalog,
            taxonomy_queries,
        );
    }
    let targeted_workers = u8::try_from(
        context
            .portable_routing
            .opportunistic_carried_workers()
            .min(usize::from(u8::MAX)),
    )
    .unwrap_or(u8::MAX);
    let portable_slots = portable_workers.saturating_sub(targeted_workers);
    if portable_slots == 0 {
        return;
    }

    let portable_demands = collect_portable_recipe_demands(
        recipe_catalog,
        PortableRecipeDemandContext {
            unlock_state: context.unlock_state,
            summary: context.summary,
            resource_targets: context.resource_targets,
            food_demand: context.food_demand,
            seed_demand: context.seed_demand,
            target_deficits: &context.target_deficits,
            portable_routing: &context.portable_routing,
        },
    );
    let mut public_amounts = context
        .summary
        .fetchable_public_amounts()
        .into_iter()
        .collect();
    let execution_plan = plan_portable_recipe_execution_batches(
        &portable_demands,
        &mut public_amounts,
        portable_slots,
    );

    for demand in portable_demands {
        let desired_job_count = execution_plan.runs_for(demand.recipe_key);
        let Some(actionability) = portable_recipe_execution_actionability(
            &demand,
            context.settlement,
            None,
            desired_job_count,
            execution_plan.blocker_for(demand.recipe_key),
            inventory,
            construction,
            reservations,
            spatial,
        ) else {
            continue;
        };

        next_portable_slot = spawn_portable_recipe_execution_jobs_for_demand(
            desired_jobs,
            context,
            demand,
            game_time_config,
            next_portable_slot,
            match actionability {
                JobActionability::Actionable => {
                    u8::try_from(desired_job_count).unwrap_or(portable_slots)
                }
                JobActionability::Blocked(_) => 1,
            },
            None,
            actionability,
            resource_catalog,
            taxonomy_queries,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_portable_recipe_execution_jobs_for_demand(
    desired_jobs: &mut HashMap<RecipeExecutionJobKeyIdentity, DesiredRecipeExecutionJob>,
    context: &WorkstationPlanningContext<'_>,
    demand: WorkstationRecipeDemand<'static>,
    game_time_config: &GameTimeConfig,
    starting_slot: u8,
    desired_job_count: u8,
    assigned_worker: Option<Entity>,
    actionability: JobActionability,
    resource_catalog: &ResourceCatalog,
    taxonomy_queries: &crate::gameplay::catalog::ResourceTaxonomyQueryService,
) -> u8 {
    for slot_offset in 0..desired_job_count {
        let slot = starting_slot.saturating_add(slot_offset);
        let work_amount = recipe_work_amount(
            demand.recipe,
            RecipeExecutionContext::Portable,
            game_time_config,
        );
        let priority_inputs = food_pipeline_priority_inputs_for_recipe(
            demand.recipe,
            FoodPipelinePriorityContext {
                food_demand: context.food_demand,
                food_chain_recipe: context.food_demand.recipe_runs(demand.recipe_key) > 0,
                resource_catalog,
                taxonomy_queries,
                work_category: JobKind::RecipeExecution.work_category(),
                labor_priority: context.labor_priority,
                stage: FoodPipelineStage::Execution,
                target_deficit: demand.target_deficit,
            },
        );
        let desired = DesiredRecipeExecutionJob::portable(
            DesiredJobCore::new(
                context.settlement,
                priority_inputs.labor_priority,
                priority_inputs.target_deficit,
            ),
            slot,
            demand.recipe_key,
            work_amount,
            assigned_worker,
        )
        .with_urgency(priority_inputs.urgency)
        .with_actionability(actionability);
        desired_jobs.insert(desired.identity(), desired);
    }

    starting_slot.saturating_add(desired_job_count)
}

fn recipe_work_amount(
    recipe: &RecipeDefinition,
    execution_context: RecipeExecutionContext,
    game_time_config: &GameTimeConfig,
) -> u16 {
    crate::gameplay::crafting::recipe_execution_work_amount(
        recipe,
        execution_context,
        game_time_config,
    )
    .unwrap_or_else(|| unreachable!("recipe demand must support the requested execution mode"))
}

#[allow(clippy::too_many_arguments)]
fn portable_recipe_execution_actionability(
    demand: &WorkstationRecipeDemand<'_>,
    settlement: Entity,
    assigned_worker: Option<Entity>,
    desired_job_count: u32,
    planned_blocker: Option<RecipeExecutionPlanBlocker>,
    inventory: &InventoryQueries<'_, '_>,
    construction: &ConstructionQueries<'_, '_>,
    reservations: &ReservationQueries<'_, '_>,
    spatial: &SpatialQueries<'_, '_>,
) -> Option<JobActionability> {
    let anchor = assigned_worker.and_then(|worker| spatial.grid_position(worker));
    if demand.recipe.outputs.iter().any(|output| {
        resolve_delivery_target(
            inventory,
            construction,
            reservations,
            spatial,
            settlement,
            anchor,
            output.resource,
            output.amount,
        )
        .is_none()
    }) {
        return Some(JobActionability::Blocked(JobBlocker::DestinationFull {
            destination: JobEndpoint::AnyPublicStorage,
        }));
    }

    match planned_blocker {
        Some(RecipeExecutionPlanBlocker::MissingInputs) => {
            Some(JobActionability::Blocked(JobBlocker::SourceDepleted {
                source: JobEndpoint::AnyPublicStorage,
            }))
        }
        Some(RecipeExecutionPlanBlocker::OutputBlocked) => {
            Some(JobActionability::Blocked(JobBlocker::DestinationFull {
                destination: JobEndpoint::AnyPublicStorage,
            }))
        }
        Some(RecipeExecutionPlanBlocker::NoExecutionSlots) => None,
        None if desired_job_count > 0 => Some(JobActionability::Actionable),
        None => None,
    }
}

#[cfg(test)]
mod tests {

    use super::super::planner::SortedWorkstation;
    use super::*;
    use crate::gameplay::construction::test_construction_catalog;
    use crate::gameplay::construction::workstation::{
        WorkstationBuffers, WorkstationWorkbenchAssignment, WorkstationWorkbenchLifecycle,
    };
    use crate::gameplay::crafting::DRY_FISH;

    #[test]
    fn unattended_execution_uses_shared_food_pipeline_urgency() {
        let mut food_demand = crate::gameplay::jobs::demand::FoodDemandSnapshot::default();
        food_demand.stable_reserve_deficit = 2;
        let construction_catalog = test_construction_catalog();
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let resource_catalog = crate::prelude::test_resource_catalog();
        let taxonomy_queries = default_resource_taxonomy_query_service();
        let unlock_state = SettlementUnlockState::default();
        let summary = SettlementStorageSummary::default();
        let resource_targets = SettlementResourceTargets::default();
        let seed_demand = crate::gameplay::jobs::demand::SeedDemandSnapshot::default();
        let context = WorkstationPlanningContext {
            construction_catalog: &construction_catalog,
            settlement: Entity::from_raw_u32(10).unwrap(),
            unlock_state: &unlock_state,
            summary: &summary,
            resource_targets: &resource_targets,
            target_deficits: BTreeMap::new(),
            food_demand: &food_demand,
            seed_demand: &seed_demand,
            portable_routing: PortableRecipeRouting::default(),
            labor_priority: 7,
            has_public_storage: true,
            living_workers: 1,
            portable_recipe_workers: 0,
        };
        let workstation = SortedWorkstation {
            workstation: Entity::from_raw_u32(1).unwrap(),
            building_kind: BuildingContentId::from("drying_rack"),
            capacity: WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: 1,
                output_buffer_capacity: 1,
            },
            station_stock_policy: WorkstationStationStockPolicy::default(),
            active_workers: ActiveWorkstationWorkers::default(),
            buffers: WorkstationBuffers::default(),
            workbenches: vec![
                crate::gameplay::construction::workstation::WorkstationWorkbenchSnapshot {
                    entity: Entity::from_raw_u32(2).unwrap(),
                    slot: 0,
                    lifecycle: WorkstationWorkbenchLifecycle::Ready,
                    assignment: Some(WorkstationWorkbenchAssignment { recipe: DRY_FISH }),
                    inventory: Inventory::default(),
                    unattended_process: None,
                },
            ],
            name: None,
        };
        let mut desired_jobs = HashMap::new();
        let mut world = World::new();
        let mut state = SystemState::<(ConstructionQueries, ReservationQueries)>::new(&mut world);
        let (construction, reservations) = state.get(&world);

        let remaining_slots = extend_unattended_workbench_recipe_execution_jobs(
            &mut desired_jobs,
            &workstation,
            &context,
            &construction,
            &reservations,
            &recipe_catalog,
            &GameTimeConfig::default(),
            false,
            1,
            &resource_catalog,
            taxonomy_queries,
        );

        assert_eq!(remaining_slots, 0);
        let job = desired_jobs.values().next().unwrap();
        assert_eq!(job.phase, RecipeExecutionPhase::UnattendedStart);
        assert_eq!(job.urgency, JobUrgency::PipelineUnblocker);
    }
}
