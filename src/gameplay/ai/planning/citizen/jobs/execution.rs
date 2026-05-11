use super::carry::{DeliveryStep, append_delivery_from_current};
use super::support::{destination_request, resolve_endpoint_entity, source_request};
use super::*;
use crate::gameplay::ai::planning::builders::{ActivitySequenceBuilder, PlannedReservations};

pub fn register_job_behaviors(app: &mut App) {
    use crate::gameplay::ai::JobBehaviorAppExt;
    use crate::gameplay::ai::queries::{
        JobBehaviorContinuationSpec, JobBehaviorSpec, SettlementJobPlanner,
    };

    static PLANNER: SettlementJobPlanner =
        SettlementJobPlanner::new("RecipeExecutionPlanner", plan_recipe_execution_job);

    app.register_job_behavior(
        JobKind::RecipeExecution,
        JobBehaviorSpec {
            required_capability: |caps| caps.can_execute_recipes,
            planner: &PLANNER,
            failure_blocker: crate::gameplay::ai::queries::generic_job_failure_blocker,
            continuation: Some(JobBehaviorContinuationSpec::with_disabled_session(
                "same_workstation_recipe_run_batches",
                "Requires workstation-local input, output, and slot accounting before safe multi-job claiming.",
            )),
        },
    );
}

fn plan_recipe_execution_job(
    planning: &PlanningParams,
    context: JobPlanContext,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    build_recipe_execution_activity_plan(planning, context)
}

pub fn build_recipe_execution_activity_plan(
    planning: &PlanningParams,
    context: JobPlanContext,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let work_amount = context.work_amount()?;
    let recipe = context.recipe()?;
    let recipe_catalog = planning
        .construction
        .recipe_catalog
        .as_deref()
        .ok_or(ActivityFailureReason::UnsupportedRecipe)?;
    let recipe_definition = recipe_definition(recipe_catalog, recipe.0)
        .ok_or(ActivityFailureReason::UnsupportedRecipe)?;
    match context.recipe_execution_context() {
        RecipeExecutionContext::Workstation => build_workstation_recipe_plan(
            planning,
            context,
            recipe.0,
            recipe_definition,
            work_amount.0,
        ),
        RecipeExecutionContext::Portable => build_portable_recipe_plan(
            &planning.inventory,
            &planning.construction,
            &planning.reservations,
            &planning.spatial,
            context,
            recipe.0,
            recipe_definition,
            work_amount.0,
        ),
    }
}

fn build_workstation_recipe_plan(
    planning: &PlanningParams,
    context: JobPlanContext,
    recipe_key: crate::gameplay::crafting::RecipeId,
    recipe_definition: &crate::gameplay::crafting::RecipeDefinition,
    work_amount: u16,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let construction = &planning.construction;
    let reservations = &planning.reservations;
    let workstation =
        resolve_endpoint_entity(context.source.0).ok_or(ActivityFailureReason::InvalidSource)?;
    let legacy_buffer_execution = context.slot_index.is_none();
    let workbench = match context.slot_index {
        Some(slot_index) => construction
            .workstation_workbench_at_slot(workstation, slot_index.0)
            .ok_or(ActivityFailureReason::InvalidSource)?,
        None => workstation,
    };
    let recipe_execution_phase = context.recipe_execution_phase();
    let is_unattended_start = matches!(
        recipe_execution_phase,
        crate::gameplay::jobs::RecipeExecutionPhase::UnattendedStart
    );
    let is_unattended_unload = matches!(
        recipe_execution_phase,
        crate::gameplay::jobs::RecipeExecutionPhase::UnattendedUnload
    );
    if is_unattended_start {
        return build_unattended_start_workstation_recipe_plan(
            planning,
            context,
            workstation,
            workbench,
            recipe_key,
            work_amount,
        );
    }
    if is_unattended_unload {
        return build_unattended_unload_workstation_recipe_plan(
            planning,
            context,
            workstation,
            workbench,
            recipe_key,
            work_amount,
        );
    }
    let output_units: u32 = recipe_definition
        .outputs
        .iter()
        .map(|output| output.amount)
        .sum();

    // Collect reservations using PlannedReservations builder
    let mut reservations_batch = PlannedReservations::new();

    for input in recipe_definition.inputs {
        let available = if legacy_buffer_execution {
            construction
                .available_workstation_input_resource(reservations, workstation, input.resource)
                .unwrap_or_default()
        } else {
            construction
                .available_workbench_input_resource(reservations, workbench, input.resource)
                .unwrap_or_default()
        };
        if available < input.amount {
            return Err(ActivityFailureReason::MissingResource);
        }
        reservations_batch.add_source(source_request(
            if legacy_buffer_execution {
                workstation
            } else {
                workbench
            },
            input.resource,
            input.amount,
            if legacy_buffer_execution {
                reservation_purposes::RECIPE_INPUT_SOURCE
            } else {
                reservation_purposes::WORKBENCH_INPUT_SOURCE
            },
        ));
    }

    let use_workstation_output_buffer = legacy_buffer_execution || is_unattended_unload;
    let available_output_capacity = if use_workstation_output_buffer {
        construction
            .available_workstation_output_capacity(reservations, workstation)
            .unwrap_or_default()
    } else {
        construction
            .available_work_order_output_capacity(reservations, workbench)
            .unwrap_or_default()
    };
    if available_output_capacity < output_units {
        return Err(ActivityFailureReason::InvalidDestination);
    }
    for output in recipe_definition.outputs {
        reservations_batch.add_destination(destination_request(
            if use_workstation_output_buffer {
                workstation
            } else {
                workbench
            },
            output.resource,
            output.amount,
            if use_workstation_output_buffer {
                if is_unattended_unload {
                    reservation_purposes::WORKBENCH_UNLOAD_OUTPUT_CAPACITY
                } else {
                    reservation_purposes::RECIPE_OUTPUT_CAPACITY
                }
            } else {
                reservation_purposes::WORK_ORDER_OUTPUT_CAPACITY
            },
        ));
    }

    let reservation_entities = reservations_batch.build(
        ActivityFailureReason::MissingResource,
        ActivityFailureReason::InvalidDestination,
    );

    // Build the sequence using ActivitySequenceBuilder
    // Workstation recipe work doesn't require pickup steps - inputs are already
    // in the workstation's station stock (reserved via RecipeInputSource)
    let mut seq = ActivitySequenceBuilder::new();

    let enterable = construction.is_enterable(workstation);
    seq.wrap_with_optional_building(
        enterable,
        workstation,
        ActivityPrimitive::instant(PerformRecipeWork {
            workstation,
            workbench,
            recipe: recipe_key,
            amount: work_amount,
        }),
    );

    Ok(seq.build_with_reservations(context.owner(), reservation_entities))
}

#[derive(Debug, Clone, Copy)]
struct WorkstationRecipeSessionCandidatePlan {
    job: Entity,
    workbench: Entity,
    recipe: crate::gameplay::crafting::RecipeId,
    work_amount: u16,
}

fn build_unattended_start_workstation_recipe_plan(
    planning: &PlanningParams,
    context: JobPlanContext,
    workstation: Entity,
    seed_workbench: Entity,
    recipe_key: crate::gameplay::crafting::RecipeId,
    work_amount: u16,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let recipe_catalog = planning
        .construction
        .recipe_catalog
        .as_deref()
        .ok_or(ActivityFailureReason::UnsupportedRecipe)?;
    let mut session = collect_workstation_recipe_session_candidates(
        planning,
        context,
        workstation,
        seed_workbench,
        crate::gameplay::jobs::RecipeExecutionPhase::UnattendedStart,
        recipe_key,
        work_amount,
    )?;

    let mut reservations_batch = PlannedReservations::new();
    let mut planned = Vec::with_capacity(session.len());
    for candidate in session.drain(..) {
        let Some(recipe_definition) = recipe_definition(recipe_catalog, candidate.recipe) else {
            if candidate.job == context.job {
                return Err(ActivityFailureReason::UnsupportedRecipe);
            }
            continue;
        };
        let candidate_result = reserve_unattended_start_candidate(
            &mut reservations_batch,
            &planning.construction,
            &planning.reservations,
            candidate.workbench,
            recipe_definition,
        );
        match candidate_result {
            Ok(()) => planned.push(candidate),
            Err(reason) if candidate.job == context.job => return Err(reason),
            Err(_) => {}
        }
    }

    let reservation_entities = reservations_batch.build(
        ActivityFailureReason::MissingResource,
        ActivityFailureReason::InvalidDestination,
    );
    let enterable = planning.construction.is_enterable(workstation);
    let mut seq = ActivitySequenceBuilder::new();
    seq.move_to(workstation);
    if enterable {
        seq.enter_building(workstation);
    }
    let complete_per_step = planned.len() > 1;
    for candidate in &planned {
        seq.start_unattended_recipe_process(
            workstation,
            candidate.workbench,
            candidate.recipe,
            candidate.work_amount,
            complete_per_step.then_some(candidate.job),
        );
    }
    if enterable {
        seq.exit_building(workstation);
    }

    let owner = if planned.len() > 1 {
        ActivityPlanOwner::session(planned.iter().map(|candidate| candidate.job))
    } else {
        context.owner()
    };
    let mut plan = seq.build_with_reservations(owner, reservation_entities);
    let additional_jobs = planned
        .iter()
        .skip(1)
        .map(|candidate| candidate.job)
        .collect::<Vec<_>>();
    if !additional_jobs.is_empty() {
        plan = plan.with_mutation(DeferredPlanMutation::ClaimSettlementJobs {
            jobs: additional_jobs,
        });
    }
    Ok(plan)
}

fn build_unattended_unload_workstation_recipe_plan(
    planning: &PlanningParams,
    context: JobPlanContext,
    workstation: Entity,
    seed_workbench: Entity,
    recipe_key: crate::gameplay::crafting::RecipeId,
    work_amount: u16,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let recipe_catalog = planning
        .construction
        .recipe_catalog
        .as_deref()
        .ok_or(ActivityFailureReason::UnsupportedRecipe)?;
    let mut session = collect_workstation_recipe_session_candidates(
        planning,
        context,
        workstation,
        seed_workbench,
        crate::gameplay::jobs::RecipeExecutionPhase::UnattendedUnload,
        recipe_key,
        work_amount,
    )?;

    let mut reservations_batch = PlannedReservations::new();
    let mut planned = Vec::with_capacity(session.len());
    let mut reserved_output_units = 0u32;
    let available_output_capacity = planning
        .construction
        .available_workstation_output_capacity(&planning.reservations, workstation)
        .unwrap_or_default();
    for candidate in session.drain(..) {
        let Some(recipe_definition) = recipe_definition(recipe_catalog, candidate.recipe) else {
            if candidate.job == context.job {
                return Err(ActivityFailureReason::UnsupportedRecipe);
            }
            continue;
        };
        let output_units = recipe_definition
            .outputs
            .iter()
            .map(|output| output.amount)
            .sum::<u32>();
        let next_reserved_output_units = reserved_output_units.saturating_add(output_units);
        if next_reserved_output_units > available_output_capacity {
            if candidate.job == context.job {
                return Err(ActivityFailureReason::InvalidDestination);
            }
            break;
        }
        let candidate_result = reserve_unattended_unload_candidate(
            &mut reservations_batch,
            &planning.construction,
            &planning.reservations,
            workstation,
            candidate.workbench,
            recipe_definition,
        );
        match candidate_result {
            Ok(()) => {
                reserved_output_units = next_reserved_output_units;
                planned.push(candidate);
            }
            Err(reason) if candidate.job == context.job => return Err(reason),
            Err(_) => {}
        }
    }

    let reservation_entities = reservations_batch.build(
        ActivityFailureReason::MissingResource,
        ActivityFailureReason::InvalidDestination,
    );
    let enterable = planning.construction.is_enterable(workstation);
    let mut seq = ActivitySequenceBuilder::new();
    seq.move_to(workstation);
    if enterable {
        seq.enter_building(workstation);
    }
    let complete_per_step = planned.len() > 1;
    for candidate in &planned {
        let recipe_definition = recipe_definition(recipe_catalog, candidate.recipe)
            .expect("planned unload candidates should resolve their recipe definition");
        let expected_output_amount = recipe_definition
            .outputs
            .iter()
            .map(|output| output.amount)
            .sum();
        seq.unload_unattended_recipe_output(
            workstation,
            candidate.workbench,
            candidate.recipe,
            expected_output_amount,
            complete_per_step.then_some(candidate.job),
        );
    }
    if enterable {
        seq.exit_building(workstation);
    }

    let owner = if planned.len() > 1 {
        ActivityPlanOwner::session(planned.iter().map(|candidate| candidate.job))
    } else {
        context.owner()
    };
    let mut plan = seq.build_with_reservations(owner, reservation_entities);
    let additional_jobs = planned
        .iter()
        .skip(1)
        .map(|candidate| candidate.job)
        .collect::<Vec<_>>();
    if !additional_jobs.is_empty() {
        plan = plan.with_mutation(DeferredPlanMutation::ClaimSettlementJobs {
            jobs: additional_jobs,
        });
    }
    Ok(plan)
}

fn collect_workstation_recipe_session_candidates(
    planning: &PlanningParams,
    context: JobPlanContext,
    workstation: Entity,
    seed_workbench: Entity,
    phase: crate::gameplay::jobs::RecipeExecutionPhase,
    recipe_key: crate::gameplay::crafting::RecipeId,
    work_amount: u16,
) -> Result<Vec<WorkstationRecipeSessionCandidatePlan>, ActivityFailureReason> {
    let mut session = vec![WorkstationRecipeSessionCandidatePlan {
        job: context.job,
        workbench: seed_workbench,
        recipe: recipe_key,
        work_amount,
    }];
    let Some(_slot_index) = context.slot_index else {
        return Ok(session);
    };
    let companions = planning.jobs.collect_workstation_recipe_session_companions(
        context.citizen,
        context.settlement,
        workstation,
        phase,
        context.job,
        JobWorkAmount(work_amount),
        planning.pending_job_claims(),
        planning.need_bounded_work_session_cap_policy(context.citizen),
        planning.game_time_config(),
    );
    for companion in companions {
        let Some(workbench) = planning
            .construction
            .workstation_workbench_at_slot(workstation, companion.slot.0)
        else {
            continue;
        };
        session.push(WorkstationRecipeSessionCandidatePlan {
            job: companion.job,
            workbench,
            recipe: companion.recipe.0,
            work_amount: companion.work_amount.0,
        });
    }
    Ok(session)
}

fn reserve_unattended_start_candidate(
    reservations_batch: &mut PlannedReservations,
    construction: &ConstructionQueries,
    reservations: &ReservationQueries,
    workbench: Entity,
    recipe_definition: &crate::gameplay::crafting::RecipeDefinition,
) -> Result<(), ActivityFailureReason> {
    for input in recipe_definition.inputs {
        let available = construction
            .available_workbench_input_resource(reservations, workbench, input.resource)
            .unwrap_or_default();
        if available < input.amount {
            return Err(ActivityFailureReason::MissingResource);
        }
        reservations_batch.add_source(source_request(
            workbench,
            input.resource,
            input.amount,
            reservation_purposes::WORKBENCH_INPUT_SOURCE,
        ));
    }
    Ok(())
}

fn reserve_unattended_unload_candidate(
    reservations_batch: &mut PlannedReservations,
    construction: &ConstructionQueries,
    reservations: &ReservationQueries,
    workstation: Entity,
    workbench: Entity,
    recipe_definition: &crate::gameplay::crafting::RecipeDefinition,
) -> Result<(), ActivityFailureReason> {
    for output in recipe_definition.outputs {
        let available = construction
            .available_completed_workbench_output_resource(reservations, workbench, output.resource)
            .unwrap_or_default();
        if available < output.amount {
            return Err(ActivityFailureReason::MissingResource);
        }
        reservations_batch.add_source(source_request(
            workbench,
            output.resource,
            output.amount,
            reservation_purposes::COMPLETED_WORKBENCH_OUTPUT_SOURCE,
        ));
        reservations_batch.add_destination(destination_request(
            workstation,
            output.resource,
            output.amount,
            reservation_purposes::WORKBENCH_UNLOAD_OUTPUT_CAPACITY,
        ));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn build_portable_recipe_plan(
    inventory: &InventoryQueries,
    construction: &ConstructionQueries,
    reservations: &ReservationQueries,
    spatial: &SpatialQueries,
    context: JobPlanContext,
    recipe_key: crate::gameplay::crafting::RecipeId,
    recipe: &crate::gameplay::crafting::RecipeDefinition,
    work_amount: u16,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let carried_inventory = inventory
        .inventory(context.citizen)
        .cloned()
        .unwrap_or_default();

    let mut reservations_batch = PlannedReservations::new();
    let mut pickup_steps = Vec::new();

    for input in recipe.inputs {
        let carried_amount = carried_inventory.amount(input.resource);
        let missing_amount = input.amount.saturating_sub(carried_amount);
        if missing_amount == 0 {
            continue;
        }

        let source = inventory
            .resolve_public_storage_source(
                reservations,
                context.settlement,
                context.worker_position,
                input.resource,
                missing_amount,
            )
            .ok_or(ActivityFailureReason::MissingResource)?;
        reservations_batch.add_source(source_request(
            source,
            input.resource,
            missing_amount,
            reservation_purposes::PUBLIC_STORAGE_SOURCE,
        ));
        pickup_steps.push((source, input.resource, missing_amount));
    }

    // Resolve delivery targets per output resource through the shared resolver so portable recipe
    // outputs can satisfy construction or workstation demand directly.
    let mut delivery_targets = Vec::new();
    for output in recipe.outputs {
        let target = crate::gameplay::ai::queries::resolve_delivery_target(
            inventory,
            construction,
            reservations,
            spatial,
            context.settlement,
            context.worker_position,
            output.resource,
            output.amount,
        )
        .ok_or(ActivityFailureReason::NoUsablePublicStorage)?;
        delivery_targets.push(target);
    }

    for target in &delivery_targets {
        for request in &target.reservation_requests {
            reservations_batch.add_destination(*request);
        }
    }

    let reservation_entities = reservations_batch.build(
        ActivityFailureReason::MissingResource,
        ActivityFailureReason::NoUsablePublicStorage,
    );

    // Build the sequence using ActivitySequenceBuilder
    let mut seq = ActivitySequenceBuilder::new();

    // Ingredient pickups
    for (source, resource, amount) in pickup_steps {
        seq.move_to(source)
            .pickup_inventory(source, resource, amount);
    }

    // Portable recipe work
    seq.perform_portable_recipe_work(recipe_key, work_amount);

    // Deposit outputs, grouping by destination entity to avoid redundant moves.
    let mut last_destination = None;
    for target in &delivery_targets {
        last_destination = Some(append_delivery_from_current(
            &mut seq,
            &DeliveryStep::from_delivery_target(target),
            JobResourceAmount {
                resource: target.resource,
                amount: target.amount,
            },
            last_destination,
        ));
    }

    Ok(seq.build_with_reservations(context.owner(), reservation_entities))
}
