use bevy::log::trace;

use super::delivery::{public_storage_destination_requests, reservation_batch};
use super::support::{resolve_endpoint_entity, source_request};
use super::tool::{
    PlannedHarvestToolUse, PlannedToolTransit, infer_missing_required_public_tool_blocker,
    plan_required_public_tool_transit_with_preferred_return, plan_required_public_tool_use,
};
use super::*;
use crate::gameplay::ai::planning::builders::ActivitySequenceBuilder;
use crate::prelude::{FieldWorkStep, JobBlocker, ResourceId};

const FIELD_SESSION_PLAN_METRIC_GROUP: &str = "AiPlanning";

pub fn register_job_behaviors(app: &mut App) {
    use crate::gameplay::ai::JobBehaviorAppExt;
    use crate::gameplay::ai::queries::{
        JobBehaviorContinuationSpec, JobBehaviorSpec, SettlementJobPlanner,
    };

    static PLANNER: SettlementJobPlanner =
        SettlementJobPlanner::new("FieldWorkPlanner", plan_field_work_job);

    app.register_job_behavior(
        JobKind::FieldWork,
        JobBehaviorSpec {
            required_capability: |caps| caps.can_build,
            planner: &PLANNER,
            failure_blocker: field_work_job_failure_blocker,
            continuation: Some(JobBehaviorContinuationSpec::field_work()),
        },
    );
}

fn plan_field_work_job(
    planning: &PlanningParams,
    context: JobPlanContext,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let field =
        resolve_endpoint_entity(context.source.0).ok_or(ActivityFailureReason::InvalidSource)?;
    let target_cell = context
        .field_work_cell()
        .map_err(|_| ActivityFailureReason::InvalidSource)?;
    let target_area = planning
        .fields
        .interaction_area(field, target_cell)
        .ok_or(ActivityFailureReason::InvalidSource)?;
    trace_field_work_session_candidates(planning, context);
    match context.field_work_step()? {
        FieldWorkStep::Sowing => build_sowing_field_work_activity_plan(
            planning,
            context,
            field,
            target_cell,
            target_area,
        ),
        FieldWorkStep::Plowing => build_basic_field_work_activity_plan(
            planning,
            context,
            field,
            target_cell,
            FieldWorkStep::Plowing,
        ),
        FieldWorkStep::Tending => build_basic_field_work_activity_plan(
            planning,
            context,
            field,
            target_cell,
            FieldWorkStep::Tending,
        ),
        FieldWorkStep::Harvesting => build_harvest_field_work_activity_plan(
            planning,
            context,
            field,
            target_cell,
            target_area,
        ),
    }
}

fn trace_field_work_session_candidates(planning: &PlanningParams, context: JobPlanContext) {
    if !tracing::enabled!(tracing::Level::TRACE) {
        return;
    }
    let Some(open_job_index) = planning.open_job_index() else {
        return;
    };
    let JobSource(JobEndpoint::Entity(field)) = context.source else {
        return;
    };
    let Ok(target_cell) = context.field_work_cell() else {
        return;
    };
    let work_session_cap_policy = planning.need_bounded_work_session_cap_policy(context.citizen);

    let report = open_job_index.collect_field_work_session_candidates_with_diagnostics(
        crate::gameplay::ai::intentions::FieldWorkSessionSeed {
            job: context.job,
            settlement: context.settlement,
            field,
            target_cell: FieldWorkCell::new(target_cell),
            step: context
                .field_work_step
                .expect("field-work planner should have a step"),
            resource_amount: context.resource_amount,
            work_amount: context
                .work_amount
                .expect("field-work planner should have work amount"),
        },
        crate::gameplay::ai::intentions::FieldWorkSessionCollectionCtx {
            worker: context.citizen,
            pending_claims: &PendingJobClaims::default(),
            field_queries: &planning.fields,
            availability: Some(
                crate::gameplay::ai::intentions::FieldWorkSessionAvailabilityCtx {
                    inventory_queries: &planning.inventory,
                    reservations: &planning.reservations,
                },
            ),
            field_names: Some(&planning.names),
            work_session_cap_policy,
            game_time_config: planning.game_time_config(),
            perf_collector: planning.perf_collector(),
        },
    );
    crate::gameplay::ai::intentions::trace_field_work_session_collection_report(&report);

    if report.candidates.len() <= 1 {
        return;
    }

    let cells = report
        .candidates
        .iter()
        .map(|candidate| candidate.target_cell.grid_position())
        .collect::<Vec<_>>();
    trace!(
        "field work job {:?} sees session candidate cells {:?}",
        context.job, cells
    );
}

fn build_basic_field_work_activity_plan(
    planning: &PlanningParams,
    context: JobPlanContext,
    field: Entity,
    target_cell: GridPosition,
    step: FieldWorkStep,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let session =
        collect_field_work_session_candidates(planning, context, field, target_cell, step)?;
    let tool_transit = plan_field_tool_transit(planning, context, field, step, None)?;
    let source_requests = tool_transit.source_requests();
    let destination_requests = tool_transit.destination_requests();
    let reservation_requests_total = source_requests.len() + destination_requests.len();
    let reservations = reservation_batch(
        source_requests,
        destination_requests,
        ActivityFailureReason::MissingResource,
        ActivityFailureReason::InvalidDestination,
    );

    let mut seq = ActivitySequenceBuilder::new();
    tool_transit.prepend_pickup(&mut seq);
    append_basic_field_work_session_steps(&mut seq, planning, step, &session)?;
    tool_transit.append_return(&mut seq, None);
    let movement_steps_total = planned_tool_pickup_moves(&tool_transit)
        + session.len()
        + planned_tool_return_moves(&tool_transit, None);

    let owner = ActivityPlanOwner::session(session.iter().map(|candidate| candidate.job));
    let mut plan = seq.build_with_reservations(owner, reservations);
    let additional_jobs = session
        .iter()
        .skip(1)
        .map(|candidate| candidate.job)
        .collect::<Vec<_>>();
    if !additional_jobs.is_empty() {
        plan = plan.with_mutation(DeferredPlanMutation::ClaimSettlementJobs {
            jobs: additional_jobs,
        });
    }

    record_field_session_plan_metrics(
        planning.perf_collector(),
        &session,
        reservation_requests_total,
        movement_steps_total,
    );

    Ok(plan)
}

fn collect_field_work_session_candidates(
    planning: &PlanningParams,
    context: JobPlanContext,
    field: Entity,
    target_cell: GridPosition,
    step: FieldWorkStep,
) -> Result<Vec<crate::gameplay::ai::intentions::FieldWorkSessionCandidate>, ActivityFailureReason>
{
    if planning
        .fields
        .cell_matches_work_step(field, target_cell, step)
        == Some(false)
    {
        return Err(ActivityFailureReason::InvalidJob);
    }

    let seed = crate::gameplay::ai::intentions::FieldWorkSessionSeed {
        job: context.job,
        settlement: context.settlement,
        field,
        target_cell: FieldWorkCell::new(target_cell),
        step,
        resource_amount: context.resource_amount,
        work_amount: context.work_amount()?,
    };
    let Some(open_job_index) = planning.open_job_index() else {
        return Ok(vec![
            crate::gameplay::ai::intentions::FieldWorkSessionCandidate {
                job: seed.job,
                field: seed.field,
                target_cell: seed.target_cell,
                step: seed.step,
                resource_amount: seed.resource_amount,
                work_amount: seed.work_amount,
            },
        ]);
    };
    let default_pending_claims = PendingJobClaims::default();
    let pending_claims = planning
        .pending_job_claims()
        .unwrap_or(&default_pending_claims);
    let work_session_cap_policy = planning.need_bounded_work_session_cap_policy(context.citizen);
    let candidates = open_job_index.collect_field_work_session_candidates(
        seed,
        crate::gameplay::ai::intentions::FieldWorkSessionCollectionCtx {
            worker: context.citizen,
            pending_claims,
            field_queries: &planning.fields,
            availability: Some(
                crate::gameplay::ai::intentions::FieldWorkSessionAvailabilityCtx {
                    inventory_queries: &planning.inventory,
                    reservations: &planning.reservations,
                },
            ),
            field_names: Some(&planning.names),
            work_session_cap_policy,
            game_time_config: planning.game_time_config(),
            perf_collector: planning.perf_collector(),
        },
    );

    Ok(candidates
        .into_iter()
        .filter(|candidate| {
            planning.fields.cell_matches_work_step(
                candidate.field,
                candidate.target_cell.grid_position(),
                candidate.step,
            ) != Some(false)
        })
        .collect())
}

fn append_basic_field_work_session_steps(
    seq: &mut ActivitySequenceBuilder,
    planning: &PlanningParams,
    step: FieldWorkStep,
    session: &[crate::gameplay::ai::intentions::FieldWorkSessionCandidate],
) -> Result<(), ActivityFailureReason> {
    let complete_job_at_apply = session.len() > 1;
    for candidate in session {
        let target_cell = candidate.target_cell.grid_position();
        let target_area = planning
            .fields
            .interaction_area(candidate.field, target_cell)
            .ok_or(ActivityFailureReason::InvalidSource)?;
        seq.move_to_area(target_area)
            .perform_field_work(
                candidate.field,
                target_cell,
                step,
                candidate
                    .work_amount
                    .as_game_duration(&planning.game_time_config()),
            )
            .apply_field_work_with_completion(
                candidate.field,
                target_cell,
                step,
                complete_job_at_apply.then_some(candidate.job),
                None,
            );
    }
    Ok(())
}

fn build_harvest_field_work_activity_plan(
    planning: &PlanningParams,
    context: JobPlanContext,
    field: Entity,
    target_cell: GridPosition,
    _target_area: GridRect,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let requested_session = collect_field_work_session_candidates(
        planning,
        context,
        field,
        target_cell,
        FieldWorkStep::Harvesting,
    )?;
    let tool_use = plan_field_tool_use(planning, context, field, FieldWorkStep::Harvesting)?;
    let (destination, session) = select_harvest_session_destination_and_candidates(
        planning,
        context,
        tool_use,
        &requested_session,
    )?;
    let total_output = session
        .iter()
        .map(|candidate| candidate.resource_amount.map_or(0, |amount| amount.amount))
        .sum::<u32>();
    let harvest = session
        .first()
        .and_then(|candidate| candidate.resource_amount)
        .ok_or(ActivityFailureReason::InvalidJob)?;
    let tool_transit = plan_field_tool_transit(
        planning,
        context,
        field,
        FieldWorkStep::Harvesting,
        Some(destination),
    )?;
    let mut destination_requests = public_storage_destination_requests(
        &planning.inventory,
        destination,
        harvest.resource,
        total_output,
    );
    destination_requests.extend(tool_transit.destination_requests());
    let source_requests = tool_transit.source_requests();
    let reservation_requests_total = source_requests.len() + destination_requests.len();
    let reservations = reservation_batch(
        source_requests,
        destination_requests,
        ActivityFailureReason::MissingResource,
        ActivityFailureReason::InvalidDestination,
    );

    let mut seq = ActivitySequenceBuilder::new();
    tool_transit.prepend_pickup(&mut seq);
    append_harvest_field_work_session_steps(&mut seq, planning, &session)?;
    seq.move_to(destination)
        .deposit_to_public_storage(destination, harvest.resource, total_output);
    tool_transit.append_return(&mut seq, Some(destination));
    let movement_steps_total = planned_tool_pickup_moves(&tool_transit)
        + session.len()
        + 1
        + planned_tool_return_moves(&tool_transit, Some(destination));

    let owner = ActivityPlanOwner::session(session.iter().map(|candidate| candidate.job));
    let mut plan = seq.build_with_reservations(owner, reservations);
    let additional_jobs = session
        .iter()
        .skip(1)
        .map(|candidate| candidate.job)
        .collect::<Vec<_>>();
    if !additional_jobs.is_empty() {
        plan = plan.with_mutation(DeferredPlanMutation::ClaimSettlementJobs {
            jobs: additional_jobs,
        });
    }

    record_field_session_plan_metrics(
        planning.perf_collector(),
        &session,
        reservation_requests_total,
        movement_steps_total,
    );

    Ok(plan)
}

fn select_harvest_session_destination_and_candidates(
    planning: &PlanningParams,
    context: JobPlanContext,
    tool_use: Option<PlannedHarvestToolUse>,
    requested_session: &[crate::gameplay::ai::intentions::FieldWorkSessionCandidate],
) -> Result<
    (
        Entity,
        Vec<crate::gameplay::ai::intentions::FieldWorkSessionCandidate>,
    ),
    ActivityFailureReason,
> {
    for count in (1..=requested_session.len()).rev() {
        let session = requested_session[..count].to_vec();
        let total_output = session
            .iter()
            .map(|candidate| candidate.resource_amount.map_or(0, |amount| amount.amount))
            .sum::<u32>();
        let destination_anchor = session
            .last()
            .map(|candidate| candidate.target_cell.grid_position())
            .or(context.worker_position);
        if let Some(destination) = resolve_harvest_session_destination(
            planning,
            context.settlement,
            destination_anchor,
            total_output,
            tool_use,
        ) {
            return Ok((destination, session));
        }
    }

    Err(ActivityFailureReason::InvalidDestination)
}

fn resolve_harvest_session_destination(
    planning: &PlanningParams,
    settlement: Entity,
    anchor: Option<GridPosition>,
    total_output: u32,
    tool_use: Option<PlannedHarvestToolUse>,
) -> Option<Entity> {
    let general_capacity = total_output.saturating_add(u32::from(tool_use.is_some()));
    let general = planning.inventory.resolve_public_storage_destination(
        &planning.reservations,
        settlement,
        anchor,
        general_capacity,
    );
    let pickup_source = tool_use
        .and_then(|tool_use| tool_use.pickup_source)
        .filter(|source| {
            planning
                .inventory
                .available_public_storage_capacity(&planning.reservations, *source)
                .is_some_and(|available| available >= total_output)
        });

    [general, pickup_source]
        .into_iter()
        .flatten()
        .min_by_key(|entity| {
            crate::gameplay::ai::queries::storage_distance(
                anchor,
                planning.grid_position(*entity),
                *entity,
            )
        })
}

fn build_sowing_field_work_activity_plan(
    planning: &PlanningParams,
    context: JobPlanContext,
    field: Entity,
    target_cell: GridPosition,
    _target_area: GridRect,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let requested_session = collect_field_work_session_candidates(
        planning,
        context,
        field,
        target_cell,
        FieldWorkStep::Sowing,
    )?;
    let tool_transit =
        plan_field_tool_transit(planning, context, field, FieldWorkStep::Sowing, None)?;
    let seed_pickup_anchor = tool_transit
        .tool_use
        .and_then(|tool_use| tool_use.pickup_source)
        .and_then(|source| planning.grid_position(source))
        .or(context.worker_position);
    let (seed_sources, session) = select_sowing_session_sources_and_candidates(
        planning,
        context,
        seed_pickup_anchor,
        &requested_session,
    )?;
    let seed = session
        .first()
        .and_then(|candidate| candidate.resource_amount)
        .ok_or(ActivityFailureReason::InvalidJob)?;

    let mut source_requests = tool_transit.source_requests();
    source_requests.extend(seed_sources.iter().map(|source| {
        source_request(
            source.entity,
            seed.resource,
            source.amount,
            reservation_purposes::SEED_SOURCE,
        )
    }));

    let destination_requests = tool_transit.destination_requests();
    let reservation_requests_total = source_requests.len() + destination_requests.len();
    let reservations = reservation_batch(
        source_requests,
        destination_requests,
        ActivityFailureReason::MissingResource,
        ActivityFailureReason::InvalidDestination,
    );

    let mut seq = ActivitySequenceBuilder::new();
    tool_transit.prepend_pickup(&mut seq);
    append_seed_source_pickups(
        &mut seq,
        tool_transit
            .tool_use
            .and_then(|tool_use| tool_use.pickup_source),
        seed.resource,
        &seed_sources,
    );
    append_sowing_field_work_session_steps(&mut seq, planning, &session)?;
    tool_transit.append_return(&mut seq, None);
    let movement_steps_total = planned_tool_pickup_moves(&tool_transit)
        + planned_seed_pickup_moves(
            tool_transit
                .tool_use
                .and_then(|tool_use| tool_use.pickup_source),
            &seed_sources,
        )
        + session.len()
        + planned_tool_return_moves(&tool_transit, None);

    let owner = ActivityPlanOwner::session(session.iter().map(|candidate| candidate.job));
    let mut plan = seq.build_with_reservations(owner, reservations);
    let additional_jobs = session
        .iter()
        .skip(1)
        .map(|candidate| candidate.job)
        .collect::<Vec<_>>();
    if !additional_jobs.is_empty() {
        plan = plan.with_mutation(DeferredPlanMutation::ClaimSettlementJobs {
            jobs: additional_jobs,
        });
    }

    record_field_session_plan_metrics(
        planning.perf_collector(),
        &session,
        reservation_requests_total,
        movement_steps_total,
    );

    Ok(plan)
}

fn record_field_session_plan_metrics(
    perf_collector: Option<&PerformanceCollector>,
    session: &[crate::gameplay::ai::intentions::FieldWorkSessionCandidate],
    reservation_requests_total: usize,
    movement_steps_total: usize,
) {
    record_ai_perf_counter(
        perf_collector,
        FIELD_SESSION_PLAN_METRIC_GROUP,
        "field_session_plans_total",
        1,
    );
    record_ai_perf_counter(
        perf_collector,
        FIELD_SESSION_PLAN_METRIC_GROUP,
        "field_session_plan_cells_total",
        session.len() as u64,
    );
    record_ai_perf_counter(
        perf_collector,
        FIELD_SESSION_PLAN_METRIC_GROUP,
        "field_session_reservation_requests_total",
        reservation_requests_total as u64,
    );
    record_ai_perf_counter(
        perf_collector,
        FIELD_SESSION_PLAN_METRIC_GROUP,
        "field_session_plan_movements_total",
        movement_steps_total as u64,
    );
}

fn planned_tool_pickup_moves(tool_transit: &PlannedToolTransit) -> usize {
    usize::from(
        tool_transit
            .tool_use
            .and_then(|tool_use| tool_use.pickup_source)
            .is_some(),
    )
}

fn planned_tool_return_moves(
    tool_transit: &PlannedToolTransit,
    current_location: Option<Entity>,
) -> usize {
    usize::from(
        tool_transit
            .tool_return
            .as_ref()
            .is_some_and(|tool_return| current_location != Some(tool_return.destination)),
    )
}

fn planned_seed_pickup_moves(
    current_location: Option<Entity>,
    sources: &[crate::gameplay::ai::queries::ResolvedPublicStorageSource],
) -> usize {
    let mut current_location = current_location;
    let mut moves = 0;
    for source in sources {
        if current_location != Some(source.entity) {
            moves += 1;
        }
        current_location = Some(source.entity);
    }
    moves
}

fn select_sowing_session_sources_and_candidates(
    planning: &PlanningParams,
    context: JobPlanContext,
    pickup_anchor: Option<GridPosition>,
    requested_session: &[crate::gameplay::ai::intentions::FieldWorkSessionCandidate],
) -> Result<
    (
        Vec<crate::gameplay::ai::queries::ResolvedPublicStorageSource>,
        Vec<crate::gameplay::ai::intentions::FieldWorkSessionCandidate>,
    ),
    ActivityFailureReason,
> {
    let Some(seed_resource) = requested_session
        .first()
        .and_then(|candidate| candidate.resource_amount.map(|amount| amount.resource))
    else {
        return Err(ActivityFailureReason::InvalidJob);
    };
    let carried_seed_amount = planning
        .inventory(context.citizen)
        .map_or(0, |inventory| inventory.amount(seed_resource));
    let protected_seed_cap = planning
        .public_available_seed_for_settlement(context.settlement, seed_resource)
        .unwrap_or(u32::MAX);
    for count in (1..=requested_session.len()).rev() {
        let session = requested_session[..count].to_vec();
        let total_seed = session
            .iter()
            .map(|candidate| candidate.resource_amount.map_or(0, |amount| amount.amount))
            .sum::<u32>();
        let public_seed_needed = total_seed.saturating_sub(carried_seed_amount);
        if public_seed_needed > protected_seed_cap {
            continue;
        }
        if public_seed_needed == 0 {
            return Ok((Vec::new(), session));
        }
        if let Some(sources) = planning.inventory.resolve_public_storage_sources(
            &planning.reservations,
            context.settlement,
            pickup_anchor,
            seed_resource,
            public_seed_needed,
        ) {
            return Ok((sources, session));
        }
    }

    Err(ActivityFailureReason::MissingResource)
}

fn append_seed_source_pickups(
    seq: &mut ActivitySequenceBuilder,
    current_location: Option<Entity>,
    resource: ResourceId,
    sources: &[crate::gameplay::ai::queries::ResolvedPublicStorageSource],
) {
    let mut current_location = current_location;
    for source in sources {
        if current_location != Some(source.entity) {
            seq.move_to(source.entity);
        }
        seq.pickup_inventory(source.entity, resource, source.amount);
        current_location = Some(source.entity);
    }
}

fn append_sowing_field_work_session_steps(
    seq: &mut ActivitySequenceBuilder,
    planning: &PlanningParams,
    session: &[crate::gameplay::ai::intentions::FieldWorkSessionCandidate],
) -> Result<(), ActivityFailureReason> {
    let complete_job_at_apply = session.len() > 1;
    for candidate in session {
        let seed = candidate
            .resource_amount
            .ok_or(ActivityFailureReason::InvalidJob)?;
        let target_cell = candidate.target_cell.grid_position();
        let target_area = planning
            .fields
            .interaction_area(candidate.field, target_cell)
            .ok_or(ActivityFailureReason::InvalidSource)?;
        seq.move_to_area(target_area)
            .perform_field_work(
                candidate.field,
                target_cell,
                FieldWorkStep::Sowing,
                candidate
                    .work_amount
                    .as_game_duration(&planning.game_time_config()),
            )
            .apply_field_work_with_completion(
                candidate.field,
                target_cell,
                FieldWorkStep::Sowing,
                complete_job_at_apply.then_some(candidate.job),
                Some(FieldWorkSeed {
                    resource: seed.resource,
                    amount: seed.amount,
                }),
            );
    }
    Ok(())
}

fn append_harvest_field_work_session_steps(
    seq: &mut ActivitySequenceBuilder,
    planning: &PlanningParams,
    session: &[crate::gameplay::ai::intentions::FieldWorkSessionCandidate],
) -> Result<(), ActivityFailureReason> {
    let complete_job_at_apply = session.len() > 1;
    for candidate in session {
        let harvest = candidate
            .resource_amount
            .ok_or(ActivityFailureReason::InvalidJob)?;
        let target_cell = candidate.target_cell.grid_position();
        let target_area = planning
            .fields
            .interaction_area(candidate.field, target_cell)
            .ok_or(ActivityFailureReason::InvalidSource)?;
        seq.move_to_area(target_area)
            .perform_field_work(
                candidate.field,
                target_cell,
                FieldWorkStep::Harvesting,
                candidate
                    .work_amount
                    .as_game_duration(&planning.game_time_config()),
            )
            .apply_field_work_output_with_completion(
                candidate.field,
                target_cell,
                FieldWorkStep::Harvesting,
                complete_job_at_apply.then_some(candidate.job),
                FieldWorkOutput {
                    resource: harvest.resource,
                    amount: harvest.amount,
                },
            );
    }
    Ok(())
}

fn plan_field_tool_transit(
    planning: &PlanningParams,
    context: JobPlanContext,
    field: Entity,
    step: FieldWorkStep,
    preferred_destination: Option<Entity>,
) -> Result<PlannedToolTransit, ActivityFailureReason> {
    let Some(required_tool) = planning.fields.required_tool(field, step) else {
        return Err(ActivityFailureReason::InvalidSource);
    };
    let Some(required_tool) = required_tool else {
        return Ok(PlannedToolTransit::default());
    };

    plan_required_public_tool_transit_with_preferred_return(
        &planning.inventory,
        &planning.reservations,
        context,
        required_tool,
        preferred_destination,
    )
}

fn plan_field_tool_use(
    planning: &PlanningParams,
    context: JobPlanContext,
    field: Entity,
    step: FieldWorkStep,
) -> Result<Option<PlannedHarvestToolUse>, ActivityFailureReason> {
    let Some(required_tool) = planning.fields.required_tool(field, step) else {
        return Err(ActivityFailureReason::InvalidSource);
    };
    let Some(required_tool) = required_tool else {
        return Ok(None);
    };

    plan_required_public_tool_use(
        &planning.inventory,
        &planning.reservations,
        context,
        required_tool,
    )
    .map(Some)
}

fn field_work_job_failure_blocker(
    _planning: &PlanningParams,
    context: JobPlanContext,
    reason: ActivityFailureReason,
) -> Option<JobBlocker> {
    if reason == ActivityFailureReason::MissingResource
        && let Ok(step) = context.field_work_step()
        && let Some(field) = resolve_endpoint_entity(context.source.0)
        && let Some(Some(required_tool)) = _planning.fields.required_tool(field, step)
        && let Some(blocker) = infer_missing_required_public_tool_blocker(
            &_planning.inventory,
            &_planning.reservations,
            context,
            required_tool,
        )
    {
        return Some(blocker);
    }

    match (context.field_work_step().ok(), reason) {
        (Some(FieldWorkStep::Sowing), ActivityFailureReason::MissingResource) => {
            Some(JobBlocker::SourceDepleted {
                source: JobEndpoint::AnyPublicStorage,
            })
        }
        (Some(FieldWorkStep::Harvesting), ActivityFailureReason::InvalidDestination) => {
            Some(JobBlocker::DestinationFull {
                destination: JobEndpoint::AnyPublicStorage,
            })
        }
        (_, ActivityFailureReason::NoUsablePublicStorage) => Some(JobBlocker::DestinationFull {
            destination: JobEndpoint::AnyPublicStorage,
        }),
        _ => crate::gameplay::ai::queries::generic_job_failure_blocker(_planning, context, reason),
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;
    use crate::gameplay::construction::components::PublicStorageCapacity;
    use crate::gameplay::economy::{
        HeldByReservationOwner, HeldReservations, Reservation, ReservationKind, ReservationState,
        ReservesTarget, ResourceReservation, StorageAccess, TargetedByReservations, test_id,
    };
    use crate::gameplay::farming::{
        CropId, CropWorkKind, CultivatedField, FieldCellStates, FieldCrop, FieldFootprint,
    };
    use crate::gameplay::settlement::{
        BelongsToSettlement, Citizen, SettlementBundle, SettlementId,
    };
    use crate::gameplay::world::{GridPosition, GridRect, WildlifeSpeciesRegistry};
    use crate::prelude::GameTimeConfig;

    fn with_planning<T>(world: &mut World, f: impl FnOnce(&PlanningParams) -> T) -> T {
        world.init_resource::<WorkSessionCapPolicy>();
        world.init_resource::<PendingJobClaims>();
        world.init_resource::<crate::gameplay::ai::intentions::DirtyOpenJobCandidateSettlements>();
        world.init_resource::<crate::gameplay::ai::intentions::SettlementOpenJobCandidateIndex>();
        world.init_resource::<NeedProfiles>();
        if !world.contains_resource::<JobBehaviorRegistry>()
            || !world.contains_resource::<CitizenNeedBehaviorRegistry>()
            || !world.contains_resource::<FaunaNeedBehaviorRegistry>()
        {
            let mut app = App::new();
            app.init_resource::<JobBehaviorRegistry>();
            app.init_resource::<CitizenNeedBehaviorRegistry>();
            app.init_resource::<FaunaNeedBehaviorRegistry>();
            crate::gameplay::ai::planning::register_job_behaviors(&mut app);
            crate::gameplay::ai::planning::register_citizen_need_behaviors(&mut app);
            crate::gameplay::ai::planning::register_fauna_need_behaviors(&mut app);
            if !world.contains_resource::<JobBehaviorRegistry>() {
                let registry = app
                    .world_mut()
                    .remove_resource::<JobBehaviorRegistry>()
                    .unwrap();
                world.insert_resource(registry);
            }
            if !world.contains_resource::<CitizenNeedBehaviorRegistry>() {
                let registry = app
                    .world_mut()
                    .remove_resource::<CitizenNeedBehaviorRegistry>()
                    .unwrap();
                world.insert_resource(registry);
            }
            if !world.contains_resource::<FaunaNeedBehaviorRegistry>() {
                let registry = app
                    .world_mut()
                    .remove_resource::<FaunaNeedBehaviorRegistry>()
                    .unwrap();
                world.insert_resource(registry);
            }
        }
        crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(world);
        world.init_resource::<WildlifeSpeciesRegistry>();
        world
            .run_system_once(crate::gameplay::ai::intentions::refresh_open_job_candidate_index)
            .unwrap();
        if !world.contains_resource::<NeedCatalog>() {
            let mut catalog = NeedCatalog::default();
            catalog.register_defaults();
            world.insert_resource(catalog);
        }
        let mut system_state = SystemState::<PlanningParams>::new(world);
        let planning = system_state.get(world);
        f(&planning)
    }

    fn setup_world(grain: u32) -> (World, Entity, Entity, Entity, Entity, Entity) {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Fields"))
            .id();
        let citizen = world
            .spawn((
                Citizen,
                BelongsToSettlement(settlement),
                GridPosition::new(0, 0),
            ))
            .id();
        let storage = world
            .spawn((
                BelongsToSettlement(settlement),
                GridPosition::new(1, 0),
                StorageAccess::Public,
                PublicStorageCapacity(20),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("barley_grain"), grain);
                    inventory.add_stable(test_id("primitive_spud"), 1);
                    inventory
                },
            ))
            .id();
        let field = world
            .spawn((
                CultivatedField,
                FieldCrop(CropId::from_authored_key("barley")),
                FieldFootprint::rectangle(GridRect::new(4, 0, 2, 2)),
            ))
            .id();
        let job = world.spawn_empty().id();
        (world, settlement, citizen, storage, field, job)
    }

    fn context(
        job: Entity,
        citizen: Entity,
        settlement: Entity,
        field: Entity,
        resource: ResourceId,
    ) -> JobPlanContext {
        JobPlanContext {
            job,
            citizen,
            settlement,
            kind: JobKind::FieldWork,
            behavior_key: JobKind::FieldWork.behavior_key(),
            source: JobSource(JobEndpoint::Entity(field)),
            destination: JobDestination(JobEndpoint::None),
            resource_amount: Some(JobResourceAmount {
                resource,
                amount: 1,
            }),
            work_amount: Some(JobWorkAmount(12)),
            recipe: None,
            recipe_execution_context: None,
            recipe_execution_phase: None,
            harvest_delivery_sink: None,
            slot_index: None,
            field_work_step: Some(FieldWorkStep::Sowing),
            field_work_cell: Some(FieldWorkCell::new(GridPosition::new(5, 1))),
            worker_position: Some(GridPosition::new(0, 0)),
        }
    }

    fn plowing_context(
        job: Entity,
        citizen: Entity,
        settlement: Entity,
        field: Entity,
    ) -> JobPlanContext {
        JobPlanContext {
            job,
            citizen,
            settlement,
            kind: JobKind::FieldWork,
            behavior_key: JobKind::FieldWork.behavior_key(),
            source: JobSource(JobEndpoint::Entity(field)),
            destination: JobDestination(JobEndpoint::None),
            resource_amount: None,
            work_amount: Some(JobWorkAmount(8)),
            recipe: None,
            recipe_execution_context: None,
            recipe_execution_phase: None,
            harvest_delivery_sink: None,
            slot_index: None,
            field_work_step: Some(FieldWorkStep::Plowing),
            field_work_cell: Some(FieldWorkCell::new(GridPosition::new(5, 1))),
            worker_position: Some(GridPosition::new(0, 0)),
        }
    }

    fn plowing_context_with_work_amount(
        job: Entity,
        citizen: Entity,
        settlement: Entity,
        field: Entity,
        work_amount: u16,
    ) -> JobPlanContext {
        JobPlanContext {
            work_amount: Some(JobWorkAmount(work_amount)),
            ..plowing_context(job, citizen, settlement, field)
        }
    }

    fn tending_context(
        job: Entity,
        citizen: Entity,
        settlement: Entity,
        field: Entity,
    ) -> JobPlanContext {
        JobPlanContext {
            job,
            citizen,
            settlement,
            kind: JobKind::FieldWork,
            behavior_key: JobKind::FieldWork.behavior_key(),
            source: JobSource(JobEndpoint::Entity(field)),
            destination: JobDestination(JobEndpoint::None),
            resource_amount: None,
            work_amount: Some(JobWorkAmount(8)),
            recipe: None,
            recipe_execution_context: None,
            recipe_execution_phase: None,
            harvest_delivery_sink: None,
            slot_index: None,
            field_work_step: Some(FieldWorkStep::Tending),
            field_work_cell: Some(FieldWorkCell::new(GridPosition::new(5, 1))),
            worker_position: Some(GridPosition::new(0, 0)),
        }
    }

    fn harvest_context(
        job: Entity,
        citizen: Entity,
        settlement: Entity,
        field: Entity,
        resource: ResourceId,
    ) -> JobPlanContext {
        JobPlanContext {
            job,
            citizen,
            settlement,
            kind: JobKind::FieldWork,
            behavior_key: JobKind::FieldWork.behavior_key(),
            source: JobSource(JobEndpoint::Entity(field)),
            destination: JobDestination(JobEndpoint::None),
            resource_amount: Some(JobResourceAmount {
                resource,
                amount: 4,
            }),
            work_amount: Some(JobWorkAmount(16)),
            recipe: None,
            recipe_execution_context: None,
            recipe_execution_phase: None,
            harvest_delivery_sink: None,
            slot_index: None,
            field_work_step: Some(FieldWorkStep::Harvesting),
            field_work_cell: Some(FieldWorkCell::new(GridPosition::new(5, 1))),
            worker_position: Some(GridPosition::new(0, 0)),
        }
    }

    fn reserve_public_storage_source(
        world: &mut World,
        owner: Entity,
        target: Entity,
        resource: ResourceId,
        amount: u32,
    ) {
        world.spawn((
            ResourceReservation,
            Reservation {
                resource,
                amount,
                kind: ReservationKind::Source,
                purpose: reservation_purposes::PUBLIC_STORAGE_SOURCE,
            },
            ReservationState::Active,
            HeldByReservationOwner(owner),
            ReservesTarget(target),
        ));
    }

    fn spawn_field_work_job(
        world: &mut World,
        settlement: Entity,
        field: Entity,
        name: &str,
        step: FieldWorkStep,
        cell: GridPosition,
        lifecycle: JobLifecycle,
    ) -> Entity {
        world
            .spawn((
                crate::gameplay::settlement::SettlementJobBundle::new(name, settlement),
                JobKind::FieldWork,
                lifecycle,
                JobSource(JobEndpoint::Entity(field)),
                JobDestination(JobEndpoint::None),
                JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Farming, 3, 7),
                step,
                FieldWorkCell::new(cell),
                JobWorkAmount(8),
            ))
            .id()
    }

    fn setup_four_plowing_jobs(
        world: &mut World,
        settlement: Entity,
        citizen: Entity,
        field: Entity,
        work_amount: u16,
    ) -> [Entity; 4] {
        let seed = spawn_field_work_job(
            world,
            settlement,
            field,
            "Plow seed",
            FieldWorkStep::Plowing,
            GridPosition::new(5, 1),
            JobLifecycle::Claimed,
        );
        world.entity_mut(seed).insert(ClaimedByWorker(citizen));
        let east = spawn_field_work_job(
            world,
            settlement,
            field,
            "Plow east",
            FieldWorkStep::Plowing,
            GridPosition::new(4, 1),
            JobLifecycle::Open,
        );
        let north = spawn_field_work_job(
            world,
            settlement,
            field,
            "Plow north",
            FieldWorkStep::Plowing,
            GridPosition::new(4, 0),
            JobLifecycle::Open,
        );
        let west = spawn_field_work_job(
            world,
            settlement,
            field,
            "Plow west",
            FieldWorkStep::Plowing,
            GridPosition::new(5, 0),
            JobLifecycle::Open,
        );
        for job in [seed, east, north, west] {
            world.entity_mut(job).insert(JobWorkAmount(work_amount));
        }
        [seed, east, north, west]
    }

    fn set_need_current(world: &mut World, citizen: Entity, need: NeedId, current: f32) {
        world
            .get_mut::<Needs>(citizen)
            .expect("citizen should have needs")
            .get_mut(need)
            .current = current;
    }

    #[test]
    fn plowing_plan_fetches_required_tool_and_returns_it_to_storage() {
        let primitive_spud = test_id("primitive_spud");
        let (mut world, settlement, citizen, storage, field, job) = setup_world(0);

        let plan = with_planning(&mut world, |planning| {
            plan_field_work_job(planning, plowing_context(job, citizen, settlement, field))
        })
        .expect("plowing should plan when the required tool is available");

        assert_eq!(
            plan.steps(),
            vec![
                ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(storage)),
                ActivityPrimitive::instant(PickUpFromInventory {
                    source: storage,
                    resource: primitive_spud,
                    amount: 1,
                }),
                ActivityPrimitive::Movement(MovementPrimitive::MoveToArea(GridRect::new(
                    5, 1, 1, 1,
                ))),
                ActivityPrimitive::timed(FieldWorkActivity {
                    field,
                    target_cell: GridPosition::new(5, 1),
                    step: FieldWorkStep::Plowing,
                    duration: JobWorkAmount(8).as_game_duration(&GameTimeConfig::default()),
                }),
                ActivityPrimitive::instant(ApplyFieldWork {
                    field,
                    target_cell: GridPosition::new(5, 1),
                    step: FieldWorkStep::Plowing,
                    completed_job: None,
                    seed: None,
                    output: None,
                }),
                ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(storage)),
                ActivityPrimitive::instant(DepositToPublicStorage {
                    destination: storage,
                    resource: primitive_spud,
                    amount: 1,
                }),
            ]
        );

        let reservations = plan
            .into_runtime_parts()
            .reservations
            .expect("plowing should reserve the required tool");
        assert_eq!(
            reservations.source_requests,
            vec![ReservationRequest {
                target: storage,
                resource: primitive_spud,
                amount: 1,
                kind: ReservationKind::Source,
                purpose: reservation_purposes::TOOL_SOURCE,
            }]
        );
        assert!(reservations.destination_requests.is_empty());
    }

    #[test]
    fn plowing_session_plan_batches_multiple_cells_with_one_tool_round_trip() {
        let primitive_spud = test_id("primitive_spud");
        let (mut world, settlement, citizen, storage, field, _job) = setup_world(0);
        let seed = spawn_field_work_job(
            &mut world,
            settlement,
            field,
            "Plow seed",
            FieldWorkStep::Plowing,
            GridPosition::new(5, 1),
            JobLifecycle::Claimed,
        );
        world.entity_mut(seed).insert(ClaimedByWorker(citizen));
        let east = spawn_field_work_job(
            &mut world,
            settlement,
            field,
            "Plow east",
            FieldWorkStep::Plowing,
            GridPosition::new(4, 1),
            JobLifecycle::Open,
        );
        let north = spawn_field_work_job(
            &mut world,
            settlement,
            field,
            "Plow north",
            FieldWorkStep::Plowing,
            GridPosition::new(4, 0),
            JobLifecycle::Open,
        );

        let plan = with_planning(&mut world, |planning| {
            plan_field_work_job(planning, plowing_context(seed, citizen, settlement, field))
        })
        .expect("plowing session should plan when nearby compatible jobs are open");

        assert_eq!(
            plan.owner(),
            ActivityPlanOwner::session([seed, east, north])
        );
        assert_eq!(
            plan.steps()
                .iter()
                .filter(|step| step.is_instant::<PickUpFromInventory>())
                .count(),
            1
        );
        assert_eq!(
            plan.steps()
                .iter()
                .filter(|step| step.is_instant::<DepositToPublicStorage>())
                .count(),
            1
        );
        assert_eq!(
            plan.steps()
                .iter()
                .filter_map(|step| step.as_instant::<ApplyFieldWork>())
                .map(|apply| (apply.target_cell, apply.completed_job))
                .collect::<Vec<_>>(),
            vec![
                (GridPosition::new(5, 1), Some(seed)),
                (GridPosition::new(4, 1), Some(east)),
                (GridPosition::new(4, 0), Some(north)),
            ]
        );

        let plan = plan
            .materialize(&mut world, citizen)
            .expect("session claims should materialize alongside reservations");
        assert_eq!(
            plan.owner(),
            ActivityPlanOwner::session([seed, east, north])
        );
        assert_eq!(
            world.get::<ClaimedByWorker>(east),
            Some(&ClaimedByWorker(citizen))
        );
        assert_eq!(
            world.get::<ClaimedByWorker>(north),
            Some(&ClaimedByWorker(citizen))
        );
        assert_eq!(
            world.get::<JobLifecycle>(east),
            Some(&JobLifecycle::Claimed)
        );
        assert_eq!(
            world.get::<JobLifecycle>(north),
            Some(&JobLifecycle::Claimed)
        );
        assert_eq!(
            world
                .resource::<PendingJobClaims>()
                .reserved_jobs_for(citizen)
                .expect("session claims should reserve extra jobs")
                .iter()
                .copied()
                .collect::<BTreeSet<_>>(),
            BTreeSet::from([east, north])
        );

        let deposit = plan
            .steps()
            .iter()
            .find_map(|step| step.as_instant::<DepositToPublicStorage>())
            .expect("session should still return the shared tool");
        assert_eq!(deposit.destination, storage);
        assert_eq!(deposit.resource, primitive_spud);
    }

    #[test]
    fn plowing_session_plan_falls_back_to_claimed_job_when_hunger_is_near_critical() {
        let (mut world, settlement, citizen, _storage, field, _job) = setup_world(0);
        let seed = spawn_field_work_job(
            &mut world,
            settlement,
            field,
            "Plow seed",
            FieldWorkStep::Plowing,
            GridPosition::new(5, 1),
            JobLifecycle::Claimed,
        );
        world.entity_mut(seed).insert(ClaimedByWorker(citizen));
        let _east = spawn_field_work_job(
            &mut world,
            settlement,
            field,
            "Plow east",
            FieldWorkStep::Plowing,
            GridPosition::new(4, 1),
            JobLifecycle::Open,
        );
        let _north = spawn_field_work_job(
            &mut world,
            settlement,
            field,
            "Plow north",
            FieldWorkStep::Plowing,
            GridPosition::new(4, 0),
            JobLifecycle::Open,
        );
        set_need_current(&mut world, citizen, need_ids::HUNGER, 79.9);

        let plan = with_planning(&mut world, |planning| {
            plan_field_work_job(planning, plowing_context(seed, citizen, settlement, field))
        })
        .expect("near-critical hunger should still allow a single-job fallback field plan");

        assert_eq!(plan.owner(), ActivityPlanOwner::Job(seed));
        assert_eq!(
            plan.steps()
                .iter()
                .filter_map(|step| step.as_instant::<ApplyFieldWork>())
                .map(|apply| (apply.target_cell, apply.completed_job))
                .collect::<Vec<_>>(),
            vec![(GridPosition::new(5, 1), None)]
        );
    }

    #[test]
    fn tired_rest_reduces_field_session_batching_before_rest_becomes_critical() {
        let (mut world, settlement, citizen, _storage, field, _job) = setup_world(0);
        let [seed, _east, _north, _west] =
            setup_four_plowing_jobs(&mut world, settlement, citizen, field, 16);

        let alert_cells = with_planning(&mut world, |planning| {
            collect_field_work_session_candidates(
                planning,
                plowing_context_with_work_amount(seed, citizen, settlement, field, 16),
                field,
                GridPosition::new(5, 1),
                FieldWorkStep::Plowing,
            )
            .expect("rested worker should collect a field session")
            .into_iter()
            .map(|candidate| candidate.target_cell.grid_position())
            .collect::<Vec<_>>()
        });

        set_need_current(&mut world, citizen, need_ids::REST, 40.0);

        let tired_cells = with_planning(&mut world, |planning| {
            collect_field_work_session_candidates(
                planning,
                plowing_context_with_work_amount(seed, citizen, settlement, field, 16),
                field,
                GridPosition::new(5, 1),
                FieldWorkStep::Plowing,
            )
            .expect("tired worker should still collect a bounded field session")
            .into_iter()
            .map(|candidate| candidate.target_cell.grid_position())
            .collect::<Vec<_>>()
        });

        assert_eq!(alert_cells.len(), 4);
        assert_eq!(tired_cells.len(), 3);
        assert_eq!(tired_cells, alert_cells[..3]);
    }

    #[test]
    fn near_critical_hunger_still_overrides_tired_rest_session_shortening() {
        let (mut world, settlement, citizen, _storage, field, _job) = setup_world(0);
        let [seed, _east, _north, _west] =
            setup_four_plowing_jobs(&mut world, settlement, citizen, field, 16);
        set_need_current(&mut world, citizen, need_ids::REST, 40.0);
        set_need_current(&mut world, citizen, need_ids::HUNGER, 79.9);

        let plan = with_planning(&mut world, |planning| {
            plan_field_work_job(
                planning,
                plowing_context_with_work_amount(seed, citizen, settlement, field, 16),
            )
        })
        .expect("critical hunger should still produce a bounded fallback plan");

        assert_eq!(plan.owner(), ActivityPlanOwner::Job(seed));
        assert_eq!(
            plan.steps()
                .iter()
                .filter_map(|step| step.as_instant::<ApplyFieldWork>())
                .map(|apply| (apply.target_cell, apply.completed_job))
                .collect::<Vec<_>>(),
            vec![(GridPosition::new(5, 1), None)]
        );
    }

    #[test]
    fn plowing_plan_fails_with_missing_tool_blocker_when_spud_is_unavailable() {
        let primitive_spud = test_id("primitive_spud");
        let (mut world, settlement, citizen, storage, field, job) = setup_world(0);
        world
            .get_mut::<Inventory>(storage)
            .unwrap()
            .take(primitive_spud, 1);

        let context = plowing_context(job, citizen, settlement, field);
        let (result, blocker) = with_planning(&mut world, |planning| {
            let result = plan_field_work_job(planning, context);
            let blocker = result
                .as_ref()
                .err()
                .and_then(|reason| field_work_job_failure_blocker(planning, context, *reason));
            (result, blocker)
        });

        assert_eq!(result, Err(ActivityFailureReason::MissingResource));
        assert_eq!(
            blocker,
            Some(JobBlocker::MissingTool {
                tool: primitive_spud
            })
        );
    }

    #[test]
    fn sowing_job_reserves_seed_for_its_target_cell_and_uses_field_area() {
        let barley_grain = test_id("barley_grain");
        let primitive_spud = test_id("primitive_spud");
        let (mut world, settlement, citizen, storage, field, job) = setup_world(1);

        let plan = with_planning(&mut world, |planning| {
            plan_field_work_job(
                planning,
                context(job, citizen, settlement, field, barley_grain),
            )
        })
        .expect("sowing should plan when grain is available");

        assert_eq!(
            plan.steps(),
            vec![
                ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(storage)),
                ActivityPrimitive::instant(PickUpFromInventory {
                    source: storage,
                    resource: primitive_spud,
                    amount: 1,
                }),
                ActivityPrimitive::instant(PickUpFromInventory {
                    source: storage,
                    resource: barley_grain,
                    amount: 1,
                }),
                ActivityPrimitive::Movement(MovementPrimitive::MoveToArea(GridRect::new(
                    5, 1, 1, 1,
                ))),
                ActivityPrimitive::timed(FieldWorkActivity {
                    field,
                    target_cell: GridPosition::new(5, 1),
                    step: FieldWorkStep::Sowing,
                    duration: JobWorkAmount(12).as_game_duration(&GameTimeConfig::default()),
                }),
                ActivityPrimitive::instant(ApplyFieldWork {
                    field,
                    target_cell: GridPosition::new(5, 1),
                    step: FieldWorkStep::Sowing,
                    completed_job: None,
                    seed: Some(FieldWorkSeed {
                        resource: barley_grain,
                        amount: 1,
                    }),
                    output: None,
                }),
                ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(storage)),
                ActivityPrimitive::instant(DepositToPublicStorage {
                    destination: storage,
                    resource: primitive_spud,
                    amount: 1,
                }),
            ]
        );

        let parts = plan.into_runtime_parts();
        let reservations = parts
            .reservations
            .expect("sowing should reserve seed and tool before dispatch");
        assert_eq!(
            reservations.source_requests,
            vec![
                ReservationRequest {
                    target: storage,
                    resource: primitive_spud,
                    amount: 1,
                    kind: ReservationKind::Source,
                    purpose: reservation_purposes::TOOL_SOURCE,
                },
                ReservationRequest {
                    target: storage,
                    resource: barley_grain,
                    amount: 1,
                    kind: ReservationKind::Source,
                    purpose: reservation_purposes::SEED_SOURCE,
                }
            ]
        );
        assert!(reservations.destination_requests.is_empty());
    }

    #[test]
    fn sowing_session_reserves_and_carries_total_seed_for_multiple_cells() {
        let barley_grain = test_id("barley_grain");
        let primitive_spud = test_id("primitive_spud");
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(
                SettlementId::new(2),
                "Sowing Sessions",
            ))
            .id();
        let citizen = world
            .spawn((
                Citizen,
                BelongsToSettlement(settlement),
                GridPosition::new(0, 0),
            ))
            .id();
        let storage = world
            .spawn((
                BelongsToSettlement(settlement),
                GridPosition::new(1, 0),
                StorageAccess::Public,
                PublicStorageCapacity(20),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(barley_grain, 5);
                    inventory.add_stable(primitive_spud, 1);
                    inventory
                },
            ))
            .id();
        let field = world
            .spawn((
                CultivatedField,
                FieldCrop(CropId::from_authored_key("barley")),
                FieldFootprint::rectangle(GridRect::new(4, 0, 3, 2)),
            ))
            .id();
        let seed = spawn_field_work_job(
            &mut world,
            settlement,
            field,
            "Sow seed",
            FieldWorkStep::Sowing,
            GridPosition::new(5, 1),
            JobLifecycle::Claimed,
        );
        world.entity_mut(seed).insert((
            ClaimedByWorker(citizen),
            JobResourceAmount {
                resource: barley_grain,
                amount: 1,
            },
            JobWorkAmount(12),
        ));
        let mut open_jobs = Vec::new();
        for cell in [
            GridPosition::new(4, 1),
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(6, 0),
            GridPosition::new(6, 1),
        ] {
            let job = spawn_field_work_job(
                &mut world,
                settlement,
                field,
                "Sow companion",
                FieldWorkStep::Sowing,
                cell,
                JobLifecycle::Open,
            );
            world.entity_mut(job).insert((
                JobResourceAmount {
                    resource: barley_grain,
                    amount: 1,
                },
                JobWorkAmount(12),
            ));
            open_jobs.push(job);
        }

        let mut context = context(seed, citizen, settlement, field, barley_grain);
        context.field_work_cell = Some(FieldWorkCell::new(GridPosition::new(5, 1)));
        world.insert_resource(WorkSessionCapPolicy {
            max_jobs: 5,
            max_field_cells: 5,
            max_carried_input_units: 5,
            ..WorkSessionCapPolicy::default()
        });

        let plan = with_planning(&mut world, |planning| {
            plan_field_work_job(planning, context)
        })
        .expect("sowing session should batch as many cells as one seed stack can satisfy");

        assert_eq!(
            plan.steps()
                .iter()
                .filter_map(|step| step.as_instant::<PickUpFromInventory>())
                .map(|pickup| (pickup.source, pickup.resource, pickup.amount))
                .collect::<Vec<_>>(),
            vec![(storage, primitive_spud, 1), (storage, barley_grain, 5),]
        );
        let apply_steps = plan
            .steps()
            .iter()
            .filter_map(|step| step.as_instant::<ApplyFieldWork>())
            .collect::<Vec<_>>();
        assert_eq!(apply_steps.len(), 5);
        assert_eq!(
            apply_steps
                .iter()
                .map(|apply| apply.seed.expect("sowing steps should spend seed").amount)
                .collect::<Vec<_>>(),
            vec![1, 1, 1, 1, 1]
        );
        assert_eq!(
            apply_steps
                .iter()
                .filter(|apply| apply.completed_job.is_some())
                .count(),
            5
        );

        let parts = plan.clone().into_runtime_parts();
        let reservations = parts
            .reservations
            .expect("sowing session should reserve all seed up front");
        assert!(reservations.source_requests.contains(&ReservationRequest {
            target: storage,
            resource: barley_grain,
            amount: 5,
            kind: ReservationKind::Source,
            purpose: reservation_purposes::SEED_SOURCE,
        }));

        let plan = plan
            .materialize(&mut world, citizen)
            .expect("sowing session claims should materialize");
        assert_eq!(plan.owned_jobs().count(), 5);
        assert_eq!(
            open_jobs
                .iter()
                .filter(|job| world.get::<JobLifecycle>(**job) == Some(&JobLifecycle::Open))
                .count(),
            1
        );
    }

    #[test]
    fn sowing_session_picks_up_split_seed_sources_in_deterministic_route_order() {
        let barley_grain = test_id("barley_grain");
        let primitive_spud = test_id("primitive_spud");
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(
                SettlementId::new(1),
                "Split Sowing Sessions",
            ))
            .id();
        let citizen = world
            .spawn((
                Citizen,
                BelongsToSettlement(settlement),
                GridPosition::new(0, 0),
            ))
            .id();
        let near_storage = world
            .spawn((
                BelongsToSettlement(settlement),
                GridPosition::new(1, 0),
                StorageAccess::Public,
                PublicStorageCapacity(20),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(barley_grain, 2);
                    inventory.add_stable(primitive_spud, 1);
                    inventory
                },
            ))
            .id();
        let middle_storage = world
            .spawn((
                BelongsToSettlement(settlement),
                GridPosition::new(2, 0),
                StorageAccess::Public,
                PublicStorageCapacity(20),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(barley_grain, 2);
                    inventory
                },
            ))
            .id();
        let far_storage = world
            .spawn((
                BelongsToSettlement(settlement),
                GridPosition::new(5, 0),
                StorageAccess::Public,
                PublicStorageCapacity(20),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(barley_grain, 1);
                    inventory
                },
            ))
            .id();
        let field = world
            .spawn((
                CultivatedField,
                FieldCrop(CropId::from_authored_key("barley")),
                FieldFootprint::rectangle(GridRect::new(4, 0, 3, 2)),
            ))
            .id();
        let seed = spawn_field_work_job(
            &mut world,
            settlement,
            field,
            "Sow seed",
            FieldWorkStep::Sowing,
            GridPosition::new(5, 1),
            JobLifecycle::Claimed,
        );
        world.entity_mut(seed).insert((
            ClaimedByWorker(citizen),
            JobResourceAmount {
                resource: barley_grain,
                amount: 1,
            },
            JobWorkAmount(12),
        ));
        let mut open_jobs = Vec::new();
        for cell in [
            GridPosition::new(4, 1),
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(6, 0),
            GridPosition::new(6, 1),
        ] {
            let job = spawn_field_work_job(
                &mut world,
                settlement,
                field,
                "Sow companion",
                FieldWorkStep::Sowing,
                cell,
                JobLifecycle::Open,
            );
            world.entity_mut(job).insert((
                JobResourceAmount {
                    resource: barley_grain,
                    amount: 1,
                },
                JobWorkAmount(12),
            ));
            open_jobs.push(job);
        }

        let mut context = context(seed, citizen, settlement, field, barley_grain);
        context.field_work_cell = Some(FieldWorkCell::new(GridPosition::new(5, 1)));
        world.insert_resource(WorkSessionCapPolicy {
            max_jobs: 5,
            max_field_cells: 5,
            max_carried_input_units: 5,
            ..WorkSessionCapPolicy::default()
        });

        let plan = with_planning(&mut world, |planning| {
            plan_field_work_job(planning, context)
        })
        .expect("split seed storage should still support a five-cell sowing session");

        assert_eq!(
            plan.steps()
                .iter()
                .filter_map(|step| step.as_instant::<PickUpFromInventory>())
                .filter(|pickup| pickup.resource == barley_grain)
                .map(|pickup| (pickup.source, pickup.amount))
                .collect::<Vec<_>>(),
            vec![(near_storage, 2), (middle_storage, 2), (far_storage, 1),]
        );

        let parts = plan.clone().into_runtime_parts();
        let reservations = parts
            .reservations
            .expect("split sowing session should reserve every source up front");
        assert_eq!(
            reservations
                .source_requests
                .iter()
                .filter(|request| request.purpose == reservation_purposes::SEED_SOURCE)
                .map(|request| (request.target, request.amount))
                .collect::<Vec<_>>(),
            vec![(near_storage, 2), (middle_storage, 2), (far_storage, 1),]
        );

        let plan = plan
            .materialize(&mut world, citizen)
            .expect("split seed source reservations should materialize");
        assert_eq!(plan.owned_jobs().count(), 5);
        assert_eq!(
            open_jobs
                .iter()
                .filter(|job| world.get::<JobLifecycle>(**job) == Some(&JobLifecycle::Open))
                .count(),
            1
        );
    }

    #[test]
    fn sowing_session_uses_carried_seed_before_reserving_public_seed() {
        let barley_grain = test_id("barley_grain");
        let primitive_spud = test_id("primitive_spud");
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(
                SettlementId::new(3),
                "Carried Seed Sessions",
            ))
            .id();
        let citizen = world
            .spawn((
                Citizen,
                BelongsToSettlement(settlement),
                GridPosition::new(0, 0),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(barley_grain, 2);
                    inventory
                },
            ))
            .id();
        let storage = world
            .spawn((
                BelongsToSettlement(settlement),
                GridPosition::new(1, 0),
                StorageAccess::Public,
                PublicStorageCapacity(20),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(barley_grain, 3);
                    inventory.add_stable(primitive_spud, 1);
                    inventory
                },
            ))
            .id();
        let field = world
            .spawn((
                CultivatedField,
                FieldCrop(CropId::from_authored_key("barley")),
                FieldFootprint::rectangle(GridRect::new(4, 0, 3, 2)),
            ))
            .id();
        let seed = spawn_field_work_job(
            &mut world,
            settlement,
            field,
            "Sow seed",
            FieldWorkStep::Sowing,
            GridPosition::new(5, 1),
            JobLifecycle::Claimed,
        );
        world.entity_mut(seed).insert((
            ClaimedByWorker(citizen),
            JobResourceAmount {
                resource: barley_grain,
                amount: 1,
            },
            JobWorkAmount(12),
        ));
        let mut open_jobs = Vec::new();
        for cell in [
            GridPosition::new(4, 1),
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(6, 0),
        ] {
            let job = spawn_field_work_job(
                &mut world,
                settlement,
                field,
                "Sow companion",
                FieldWorkStep::Sowing,
                cell,
                JobLifecycle::Open,
            );
            world.entity_mut(job).insert((
                JobResourceAmount {
                    resource: barley_grain,
                    amount: 1,
                },
                JobWorkAmount(12),
            ));
            open_jobs.push(job);
        }

        let mut context = context(seed, citizen, settlement, field, barley_grain);
        context.field_work_cell = Some(FieldWorkCell::new(GridPosition::new(5, 1)));
        world.insert_resource(WorkSessionCapPolicy {
            max_jobs: 5,
            max_field_cells: 5,
            max_carried_input_units: 5,
            ..WorkSessionCapPolicy::default()
        });

        let plan = with_planning(&mut world, |planning| {
            plan_field_work_job(planning, context)
        })
        .expect("carried seed should extend the sowing session before public pickup");

        assert_eq!(
            plan.steps()
                .iter()
                .filter_map(|step| step.as_instant::<PickUpFromInventory>())
                .map(|pickup| (pickup.source, pickup.resource, pickup.amount))
                .collect::<Vec<_>>(),
            vec![(storage, primitive_spud, 1), (storage, barley_grain, 3)]
        );
        assert_eq!(
            plan.steps()
                .iter()
                .filter_map(|step| step.as_instant::<ApplyFieldWork>())
                .count(),
            5
        );

        let reservations = plan
            .into_runtime_parts()
            .reservations
            .expect("carried seed sowing session should still reserve missing public seed");
        assert!(reservations.source_requests.contains(&ReservationRequest {
            target: storage,
            resource: barley_grain,
            amount: 3,
            kind: ReservationKind::Source,
            purpose: reservation_purposes::SEED_SOURCE,
        }));
        assert!(!reservations.source_requests.contains(&ReservationRequest {
            target: storage,
            resource: barley_grain,
            amount: 5,
            kind: ReservationKind::Source,
            purpose: reservation_purposes::SEED_SOURCE,
        }));
        assert_eq!(open_jobs.len(), 4);
    }

    #[test]
    fn sowing_session_materialization_rolls_back_when_a_split_seed_source_is_depleted() {
        let barley_grain = test_id("barley_grain");
        let primitive_spud = test_id("primitive_spud");
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(
                SettlementId::new(1),
                "Depleted Split Sowing Sessions",
            ))
            .id();
        let citizen = world
            .spawn((
                Citizen,
                BelongsToSettlement(settlement),
                GridPosition::new(0, 0),
            ))
            .id();
        let near_storage = world
            .spawn((
                BelongsToSettlement(settlement),
                GridPosition::new(1, 0),
                StorageAccess::Public,
                PublicStorageCapacity(20),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(barley_grain, 2);
                    inventory.add_stable(primitive_spud, 1);
                    inventory
                },
            ))
            .id();
        let far_storage = world
            .spawn((
                BelongsToSettlement(settlement),
                GridPosition::new(4, 0),
                StorageAccess::Public,
                PublicStorageCapacity(20),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(barley_grain, 3);
                    inventory
                },
            ))
            .id();
        let field = world
            .spawn((
                CultivatedField,
                FieldCrop(CropId::from_authored_key("barley")),
                FieldFootprint::rectangle(GridRect::new(4, 0, 3, 2)),
            ))
            .id();
        let seed = spawn_field_work_job(
            &mut world,
            settlement,
            field,
            "Sow seed",
            FieldWorkStep::Sowing,
            GridPosition::new(5, 1),
            JobLifecycle::Claimed,
        );
        world.entity_mut(seed).insert((
            ClaimedByWorker(citizen),
            JobResourceAmount {
                resource: barley_grain,
                amount: 1,
            },
            JobWorkAmount(12),
        ));
        let mut open_jobs = Vec::new();
        for cell in [
            GridPosition::new(4, 1),
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(6, 0),
            GridPosition::new(6, 1),
        ] {
            let job = spawn_field_work_job(
                &mut world,
                settlement,
                field,
                "Sow companion",
                FieldWorkStep::Sowing,
                cell,
                JobLifecycle::Open,
            );
            world.entity_mut(job).insert((
                JobResourceAmount {
                    resource: barley_grain,
                    amount: 1,
                },
                JobWorkAmount(12),
            ));
            open_jobs.push(job);
        }

        let mut context = context(seed, citizen, settlement, field, barley_grain);
        context.field_work_cell = Some(FieldWorkCell::new(GridPosition::new(5, 1)));
        world.insert_resource(WorkSessionCapPolicy {
            max_jobs: 5,
            max_field_cells: 5,
            max_carried_input_units: 5,
            ..WorkSessionCapPolicy::default()
        });

        let plan = with_planning(&mut world, |planning| {
            plan_field_work_job(planning, context)
        })
        .expect("split seed plan should build before one source depletes");

        world
            .get_mut::<Inventory>(far_storage)
            .expect("far storage should exist")
            .remove(barley_grain, 3);

        let error = plan.materialize(&mut world, citizen).unwrap_err();

        assert_eq!(error, ActivityFailureReason::MissingResource);
        assert!(world.get::<HeldReservations>(citizen).is_none());
        assert!(world.get::<TargetedByReservations>(near_storage).is_none());
        assert!(world.get::<TargetedByReservations>(far_storage).is_none());
        assert_eq!(
            open_jobs
                .iter()
                .filter(|job| world.get::<JobLifecycle>(**job) == Some(&JobLifecycle::Open))
                .count(),
            5
        );
    }

    #[test]
    fn invalid_field_work_source_fails_before_planning_steps() {
        let barley_grain = test_id("barley_grain");
        let (mut world, settlement, citizen, _storage, _field, job) = setup_world(4);
        let invalid_field = world.spawn_empty().id();

        let result = with_planning(&mut world, |planning| {
            plan_field_work_job(
                planning,
                context(job, citizen, settlement, invalid_field, barley_grain),
            )
        });

        assert_eq!(result, Err(ActivityFailureReason::InvalidSource));
    }

    #[test]
    fn invalid_field_work_cell_fails_before_planning_steps() {
        let barley_grain = test_id("barley_grain");
        let (mut world, settlement, citizen, _storage, field, job) = setup_world(4);
        let mut invalid_context = context(job, citizen, settlement, field, barley_grain);
        invalid_context.field_work_cell = Some(FieldWorkCell::new(GridPosition::new(20, 20)));

        let result = with_planning(&mut world, |planning| {
            plan_field_work_job(planning, invalid_context)
        });

        assert_eq!(result, Err(ActivityFailureReason::InvalidSource));
    }

    #[test]
    fn missing_plowing_field_work_cell_fails_before_tool_planning() {
        let (mut world, settlement, citizen, _storage, field, job) = setup_world(0);
        let mut invalid_context = plowing_context(job, citizen, settlement, field);
        invalid_context.field_work_cell = None;

        let result = with_planning(&mut world, |planning| {
            plan_field_work_job(planning, invalid_context)
        });

        assert_eq!(result, Err(ActivityFailureReason::InvalidSource));
    }

    #[test]
    fn sowing_plan_respects_grain_reserved_for_recipe_input_hauling() {
        let barley_grain = test_id("barley_grain");
        let (mut world, settlement, citizen, storage, field, job) = setup_world(4);
        reserve_public_storage_source(&mut world, citizen, storage, barley_grain, 4);

        let result = with_planning(&mut world, |planning| {
            plan_field_work_job(
                planning,
                context(job, citizen, settlement, field, barley_grain),
            )
        });

        assert_eq!(result, Err(ActivityFailureReason::MissingResource));
    }

    #[test]
    fn tending_plan_moves_to_field_and_applies_field_work_with_tool_return() {
        let primitive_spud = test_id("primitive_spud");
        let (mut world, settlement, citizen, storage, field, job) = setup_world(0);

        let plan = with_planning(&mut world, |planning| {
            plan_field_work_job(planning, tending_context(job, citizen, settlement, field))
        })
        .expect("tending should plan without seed inventory");

        assert_eq!(
            plan.steps(),
            vec![
                ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(storage)),
                ActivityPrimitive::instant(PickUpFromInventory {
                    source: storage,
                    resource: primitive_spud,
                    amount: 1,
                }),
                ActivityPrimitive::Movement(MovementPrimitive::MoveToArea(GridRect::new(
                    5, 1, 1, 1,
                ))),
                ActivityPrimitive::timed(FieldWorkActivity {
                    field,
                    target_cell: GridPosition::new(5, 1),
                    step: FieldWorkStep::Tending,
                    duration: JobWorkAmount(8).as_game_duration(&GameTimeConfig::default()),
                }),
                ActivityPrimitive::instant(ApplyFieldWork {
                    field,
                    target_cell: GridPosition::new(5, 1),
                    step: FieldWorkStep::Tending,
                    completed_job: None,
                    seed: None,
                    output: None,
                }),
                ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(storage)),
                ActivityPrimitive::instant(DepositToPublicStorage {
                    destination: storage,
                    resource: primitive_spud,
                    amount: 1,
                }),
            ]
        );

        let reservations = plan
            .into_runtime_parts()
            .reservations
            .expect("tending should reserve the required tool");
        assert_eq!(
            reservations.source_requests,
            vec![ReservationRequest {
                target: storage,
                resource: primitive_spud,
                amount: 1,
                kind: ReservationKind::Source,
                purpose: reservation_purposes::TOOL_SOURCE,
            }]
        );
        assert!(reservations.destination_requests.is_empty());
    }

    #[test]
    fn tending_session_plan_batches_nearby_cells_in_session_order() {
        let (mut world, settlement, citizen, _storage, field, _job) = setup_world(0);
        let seed = spawn_field_work_job(
            &mut world,
            settlement,
            field,
            "Tend seed",
            FieldWorkStep::Tending,
            GridPosition::new(5, 1),
            JobLifecycle::Claimed,
        );
        world.entity_mut(seed).insert(ClaimedByWorker(citizen));
        let neighbor = spawn_field_work_job(
            &mut world,
            settlement,
            field,
            "Tend neighbor",
            FieldWorkStep::Tending,
            GridPosition::new(4, 1),
            JobLifecycle::Open,
        );

        let plan = with_planning(&mut world, |planning| {
            plan_field_work_job(planning, tending_context(seed, citizen, settlement, field))
        })
        .expect("tending session should plan across nearby cells");

        assert_eq!(plan.owner(), ActivityPlanOwner::session([seed, neighbor]));
        assert_eq!(
            plan.steps()
                .iter()
                .filter_map(|step| step.as_instant::<ApplyFieldWork>())
                .map(|apply| (apply.target_cell, apply.completed_job))
                .collect::<Vec<_>>(),
            vec![
                (GridPosition::new(5, 1), Some(seed)),
                (GridPosition::new(4, 1), Some(neighbor)),
            ]
        );
    }

    #[test]
    fn plowing_session_skips_stale_cells_and_falls_back_to_seed_job_plan() {
        let (mut world, settlement, citizen, _storage, field, _job) = setup_world(0);
        let seed = spawn_field_work_job(
            &mut world,
            settlement,
            field,
            "Plow seed",
            FieldWorkStep::Plowing,
            GridPosition::new(5, 1),
            JobLifecycle::Claimed,
        );
        world.entity_mut(seed).insert(ClaimedByWorker(citizen));
        let stale = spawn_field_work_job(
            &mut world,
            settlement,
            field,
            "Plow stale",
            FieldWorkStep::Plowing,
            GridPosition::new(4, 1),
            JobLifecycle::Open,
        );
        let footprint = FieldFootprint::rectangle(GridRect::new(4, 0, 2, 2));
        let mut cells =
            FieldCellStates::from_footprint(&footprint, crate::gameplay::world::Season::Spring);
        cells
            .get_mut(GridPosition::new(4, 1))
            .expect("test cell should exist")
            .seasonal_work_state_mut()
            .begin_step(CropWorkKind::Plowing);
        cells
            .get_mut(GridPosition::new(4, 1))
            .expect("test cell should exist")
            .seasonal_work_state_mut()
            .complete_active_step();
        world.entity_mut(field).insert(cells);

        let plan = with_planning(&mut world, |planning| {
            plan_field_work_job(planning, plowing_context(seed, citizen, settlement, field))
        })
        .expect("stale companion cells should be skipped instead of failing the seed job");

        assert_eq!(plan.owner(), ActivityPlanOwner::Job(seed));
        assert_eq!(
            plan.steps()
                .iter()
                .filter_map(|step| step.as_instant::<ApplyFieldWork>())
                .map(|apply| (apply.target_cell, apply.completed_job))
                .collect::<Vec<_>>(),
            vec![(GridPosition::new(5, 1), None)]
        );
        let parts = plan.into_runtime_parts();
        assert!(
            parts.mutations.into_iter().all(|mutation| !matches!(
                mutation,
                DeferredPlanMutation::ClaimSettlementJobs { .. }
            ))
        );
        assert_eq!(world.get::<JobLifecycle>(stale), Some(&JobLifecycle::Open));
    }

    #[test]
    fn harvest_plan_reserves_capacity_harvests_and_deposits_output() {
        let barley_sheaf = test_id("barley_sheaf");
        let primitive_spud = test_id("primitive_spud");
        let (mut world, settlement, citizen, storage, field, job) = setup_world(0);

        let plan = with_planning(&mut world, |planning| {
            plan_field_work_job(
                planning,
                harvest_context(job, citizen, settlement, field, barley_sheaf),
            )
        })
        .expect("harvest should plan when storage has capacity");

        assert_eq!(
            plan.steps(),
            vec![
                ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(storage)),
                ActivityPrimitive::instant(PickUpFromInventory {
                    source: storage,
                    resource: primitive_spud,
                    amount: 1,
                }),
                ActivityPrimitive::Movement(MovementPrimitive::MoveToArea(GridRect::new(
                    5, 1, 1, 1,
                ))),
                ActivityPrimitive::timed(FieldWorkActivity {
                    field,
                    target_cell: GridPosition::new(5, 1),
                    step: FieldWorkStep::Harvesting,
                    duration: JobWorkAmount(16).as_game_duration(&GameTimeConfig::default()),
                }),
                ActivityPrimitive::instant(ApplyFieldWork {
                    field,
                    target_cell: GridPosition::new(5, 1),
                    step: FieldWorkStep::Harvesting,
                    completed_job: None,
                    seed: None,
                    output: Some(FieldWorkOutput {
                        resource: barley_sheaf,
                        amount: 4,
                    }),
                }),
                ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(storage)),
                ActivityPrimitive::instant(DepositToPublicStorage {
                    destination: storage,
                    resource: barley_sheaf,
                    amount: 4,
                }),
                ActivityPrimitive::instant(DepositToPublicStorage {
                    destination: storage,
                    resource: primitive_spud,
                    amount: 1,
                }),
            ]
        );

        let reservations = plan
            .into_runtime_parts()
            .reservations
            .expect("harvest should reserve storage capacity before dispatch");
        assert_eq!(
            reservations.source_requests,
            vec![ReservationRequest {
                target: storage,
                resource: primitive_spud,
                amount: 1,
                kind: ReservationKind::Source,
                purpose: reservation_purposes::TOOL_SOURCE,
            }]
        );
        assert_eq!(
            reservations.destination_requests,
            vec![ReservationRequest {
                target: storage,
                resource: barley_sheaf,
                amount: 4,
                kind: ReservationKind::Destination,
                purpose: reservation_purposes::PUBLIC_STORAGE_CAPACITY,
            }]
        );
    }

    #[test]
    fn harvest_session_plan_batches_nearby_cells_and_deposits_total_output() {
        let barley_sheaf = test_id("barley_sheaf");
        let primitive_spud = test_id("primitive_spud");
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(
                SettlementId::new(1),
                "Harvest Sessions",
            ))
            .id();
        let citizen = world
            .spawn((
                Citizen,
                BelongsToSettlement(settlement),
                GridPosition::new(0, 0),
            ))
            .id();
        let storage = world
            .spawn((
                BelongsToSettlement(settlement),
                GridPosition::new(1, 0),
                StorageAccess::Public,
                PublicStorageCapacity(20),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(primitive_spud, 1);
                    inventory
                },
            ))
            .id();
        let field = world
            .spawn((
                CultivatedField,
                FieldCrop(CropId::from_authored_key("barley")),
                FieldFootprint::rectangle(GridRect::new(4, 0, 3, 2)),
            ))
            .id();
        let seed = spawn_field_work_job(
            &mut world,
            settlement,
            field,
            "Harvest seed",
            FieldWorkStep::Harvesting,
            GridPosition::new(5, 1),
            JobLifecycle::Claimed,
        );
        world.entity_mut(seed).insert((
            ClaimedByWorker(citizen),
            JobResourceAmount {
                resource: barley_sheaf,
                amount: 4,
            },
            JobWorkAmount(16),
        ));
        let mut open_jobs = Vec::new();
        for cell in [
            GridPosition::new(4, 1),
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(6, 0),
            GridPosition::new(6, 1),
        ] {
            let job = spawn_field_work_job(
                &mut world,
                settlement,
                field,
                "Harvest companion",
                FieldWorkStep::Harvesting,
                cell,
                JobLifecycle::Open,
            );
            world.entity_mut(job).insert((
                JobResourceAmount {
                    resource: barley_sheaf,
                    amount: 4,
                },
                JobWorkAmount(16),
            ));
            open_jobs.push(job);
        }

        let mut context = harvest_context(seed, citizen, settlement, field, barley_sheaf);
        context.field_work_cell = Some(FieldWorkCell::new(GridPosition::new(5, 1)));

        let plan = with_planning(&mut world, |planning| {
            plan_field_work_job(planning, context)
        })
        .expect("harvest session should batch nearby cells when destination capacity is available");

        let apply_steps = plan
            .steps()
            .iter()
            .filter_map(|step| step.as_instant::<ApplyFieldWork>())
            .collect::<Vec<_>>();
        assert_eq!(apply_steps.len(), 4);
        assert_eq!(
            apply_steps
                .iter()
                .map(|apply| {
                    (
                        apply.target_cell,
                        apply
                            .output
                            .expect("harvest steps should produce output")
                            .amount,
                        apply.completed_job,
                    )
                })
                .collect::<Vec<_>>(),
            vec![
                (GridPosition::new(5, 1), 4, Some(seed)),
                (GridPosition::new(5, 0), 4, Some(open_jobs[2])),
                (GridPosition::new(4, 0), 4, Some(open_jobs[1])),
                (GridPosition::new(4, 1), 4, Some(open_jobs[0])),
            ]
        );
        assert_eq!(
            plan.steps()
                .iter()
                .filter_map(|step| step.as_instant::<DepositToPublicStorage>())
                .find(|deposit| deposit.resource == barley_sheaf)
                .map(|deposit| (deposit.destination, deposit.amount)),
            Some((storage, 16))
        );

        let reservations = plan
            .clone()
            .into_runtime_parts()
            .reservations
            .expect("harvest session should reserve destination capacity");
        assert_eq!(
            reservations.destination_requests,
            vec![ReservationRequest {
                target: storage,
                resource: barley_sheaf,
                amount: 16,
                kind: ReservationKind::Destination,
                purpose: reservation_purposes::PUBLIC_STORAGE_CAPACITY,
            }]
        );

        let plan = plan
            .materialize(&mut world, citizen)
            .expect("harvest session should claim companion jobs");
        assert_eq!(plan.owned_jobs().count(), 4);
        assert_eq!(
            open_jobs
                .iter()
                .filter(|job| world.get::<JobLifecycle>(**job) == Some(&JobLifecycle::Open))
                .count(),
            2
        );
    }

    #[test]
    fn harvest_session_falls_back_when_output_and_tool_return_exceed_destination_capacity() {
        let barley_sheaf = test_id("barley_sheaf");
        let primitive_spud = test_id("primitive_spud");
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(
                SettlementId::new(1),
                "Harvest Capacity Fallback",
            ))
            .id();
        let citizen = world
            .spawn((
                Citizen,
                BelongsToSettlement(settlement),
                GridPosition::new(0, 0),
            ))
            .id();
        let tool_storage = world
            .spawn((
                BelongsToSettlement(settlement),
                GridPosition::new(0, 1),
                StorageAccess::Public,
                PublicStorageCapacity(1),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(primitive_spud, 1);
                    inventory
                },
            ))
            .id();
        let output_storage = world
            .spawn((
                BelongsToSettlement(settlement),
                GridPosition::new(1, 0),
                StorageAccess::Public,
                PublicStorageCapacity(12),
                Inventory::default(),
            ))
            .id();
        let field = world
            .spawn((
                CultivatedField,
                FieldCrop(CropId::from_authored_key("barley")),
                FieldFootprint::rectangle(GridRect::new(4, 0, 3, 2)),
            ))
            .id();
        let seed = spawn_field_work_job(
            &mut world,
            settlement,
            field,
            "Harvest seed",
            FieldWorkStep::Harvesting,
            GridPosition::new(5, 1),
            JobLifecycle::Claimed,
        );
        world.entity_mut(seed).insert((
            ClaimedByWorker(citizen),
            JobResourceAmount {
                resource: barley_sheaf,
                amount: 4,
            },
            JobWorkAmount(16),
        ));
        let mut open_jobs = Vec::new();
        for cell in [
            GridPosition::new(4, 1),
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(6, 0),
            GridPosition::new(6, 1),
        ] {
            let job = spawn_field_work_job(
                &mut world,
                settlement,
                field,
                "Harvest companion",
                FieldWorkStep::Harvesting,
                cell,
                JobLifecycle::Open,
            );
            world.entity_mut(job).insert((
                JobResourceAmount {
                    resource: barley_sheaf,
                    amount: 4,
                },
                JobWorkAmount(16),
            ));
            open_jobs.push(job);
        }

        let mut context = harvest_context(seed, citizen, settlement, field, barley_sheaf);
        context.field_work_cell = Some(FieldWorkCell::new(GridPosition::new(5, 1)));

        let plan = with_planning(&mut world, |planning| {
            plan_field_work_job(planning, context)
        })
        .expect("harvest session should shrink instead of over-reserving output capacity");

        assert_eq!(
            plan.steps()
                .iter()
                .filter_map(|step| step.as_instant::<ApplyFieldWork>())
                .count(),
            2
        );
        assert_eq!(
            plan.steps()
                .iter()
                .filter_map(|step| step.as_instant::<DepositToPublicStorage>())
                .find(|deposit| deposit.resource == barley_sheaf)
                .map(|deposit| (deposit.destination, deposit.amount)),
            Some((output_storage, 8))
        );

        let reservations = plan
            .clone()
            .into_runtime_parts()
            .reservations
            .expect("shrunken harvest session should still reserve destination capacity");
        assert_eq!(
            reservations.destination_requests,
            vec![
                ReservationRequest {
                    target: output_storage,
                    resource: barley_sheaf,
                    amount: 8,
                    kind: ReservationKind::Destination,
                    purpose: reservation_purposes::PUBLIC_STORAGE_CAPACITY,
                },
                ReservationRequest {
                    target: output_storage,
                    resource: primitive_spud,
                    amount: 1,
                    kind: ReservationKind::Destination,
                    purpose: reservation_purposes::PUBLIC_STORAGE_CAPACITY,
                },
            ]
        );

        let plan = plan
            .materialize(&mut world, citizen)
            .expect("shrunken harvest session should materialize");
        assert_eq!(plan.owned_jobs().count(), 2);
        assert_eq!(
            world
                .get::<Inventory>(tool_storage)
                .unwrap()
                .amount(primitive_spud),
            1
        );
        assert_eq!(
            open_jobs
                .iter()
                .filter(|job| world.get::<JobLifecycle>(**job) == Some(&JobLifecycle::Open))
                .count(),
            4
        );
    }

    #[test]
    fn harvest_plan_fails_when_public_storage_capacity_is_full() {
        let barley_sheaf = test_id("barley_sheaf");
        let (mut world, settlement, citizen, storage, field, job) = setup_world(0);
        world.entity_mut(storage).insert(PublicStorageCapacity(0));

        let result = with_planning(&mut world, |planning| {
            plan_field_work_job(
                planning,
                harvest_context(job, citizen, settlement, field, barley_sheaf),
            )
        });

        assert_eq!(result, Err(ActivityFailureReason::InvalidDestination));
    }

    #[test]
    fn harvest_plan_fails_with_destination_blocker_when_no_public_storage_is_available() {
        let barley_sheaf = test_id("barley_sheaf");
        let (mut world, settlement, citizen, storage, field, job) = setup_world(0);
        world.entity_mut(storage).insert(StorageAccess::Restricted);
        world.entity_mut(citizen).insert(Inventory::default());
        world
            .get_mut::<Inventory>(citizen)
            .expect("citizen inventory should exist")
            .add_stable(test_id("primitive_spud"), 1);

        let context = harvest_context(job, citizen, settlement, field, barley_sheaf);
        let (result, blocker) = with_planning(&mut world, |planning| {
            let result = plan_field_work_job(planning, context);
            let blocker = result
                .as_ref()
                .err()
                .and_then(|reason| field_work_job_failure_blocker(planning, context, *reason));
            (result, blocker)
        });

        assert_eq!(result, Err(ActivityFailureReason::InvalidDestination));
        assert_eq!(
            blocker,
            Some(JobBlocker::DestinationFull {
                destination: JobEndpoint::AnyPublicStorage,
            })
        );
    }

    #[test]
    fn sowing_plan_does_not_fall_back_to_sheaves_or_porridge() {
        let barley_grain = test_id("barley_grain");
        let (mut world, settlement, citizen, storage, field, job) = setup_world(0);
        {
            let mut inventory = world.get_mut::<Inventory>(storage).unwrap();
            inventory.add_stable(test_id("barley_sheaf"), 4);
            inventory.add_stable(test_id("barley_porridge"), 4);
        }

        let result = with_planning(&mut world, |planning| {
            plan_field_work_job(
                planning,
                context(job, citizen, settlement, field, barley_grain),
            )
        });

        assert_eq!(result, Err(ActivityFailureReason::MissingResource));
    }
}
