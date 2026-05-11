use super::support::{
    ToolTransitPlan, harvest_source_requests, hunt_source_requests,
    infer_missing_required_policy_tool_blocker, plan_harvest_tool_transit,
    plan_required_policy_tool_transit, resolve_endpoint_entity,
};
use super::*;
use super::{carry::DeliveryStep, carry::append_delivery, delivery::reservation_batch};
use crate::gameplay::ai::planning::builders::ActivitySequenceBuilder;
use crate::gameplay::jobs::ResourceSink;
use crate::gameplay::jobs::harvest_actionability::{
    evaluate_harvest_source_actionability, harvest_blocker_activity_failure_reason,
    resolve_harvest_delivery_actionability, resolve_harvest_delivery_actionability_for_sink,
};
use crate::prelude::GameTimeConfig;
use crate::prelude::{JobActionability, JobBlocker};

pub fn hunt_target_is_valid(
    fauna: &FaunaQueries,
    spatial: &SpatialQueries,
    target: Entity,
) -> bool {
    fauna.hunt_target_is_valid(spatial, target)
}

pub fn register_job_behaviors(app: &mut App) {
    use crate::gameplay::ai::JobBehaviorAppExt;
    use crate::register_job_behavior;

    register_job_behavior!(
        app,
        JobKind::Harvest,
        "HarvestJobPlanner",
        plan_harvest_job,
        |caps| caps.can_haul_resources,
        harvest_job_failure_blocker
    );
    register_job_behavior!(
        app,
        JobKind::Hunt,
        "HuntJobPlanner",
        plan_hunt_job,
        |caps| caps.can_haul_resources,
        hunt_job_failure_blocker
    );
}

fn plan_harvest_job(
    planning: &PlanningParams,
    context: JobPlanContext,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    build_harvest_job_activity_plan(
        &planning.spatial,
        &planning.inventory,
        &planning.construction,
        &planning.harvest,
        &planning.reservations,
        context,
    )
}

fn plan_hunt_job(
    planning: &PlanningParams,
    context: JobPlanContext,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let Some(economy_policy) = planning.economy_policy.as_deref() else {
        return Err(ActivityFailureReason::MissingResource);
    };
    let game_time_config = planning.game_time_config();
    build_hunt_job_activity_plan(
        economy_policy,
        &planning.inventory,
        &planning.fauna,
        &planning.spatial,
        &planning.reservations,
        &game_time_config,
        context,
    )
}

pub fn build_harvest_job_activity_plan(
    spatial: &SpatialQueries,
    inventory: &InventoryQueries,
    construction: &ConstructionQueries,
    harvest: &HarvestQueries,
    reservations: &ReservationQueries,
    context: JobPlanContext,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let source_entity =
        resolve_endpoint_entity(context.source.0).ok_or(ActivityFailureReason::InvalidSource)?;
    let resource_amount = context.resource_amount()?;
    let source = harvest
        .harvest_source_for_resource(source_entity, resource_amount.resource)
        .ok_or(ActivityFailureReason::InvalidSource)?;
    let source_root = source.root;
    let source_facet = source.facet;
    let available = harvest
        .available_node_amount(reservations, source_facet, resource_amount.resource)
        .ok_or(ActivityFailureReason::InvalidSource)?;
    if available < resource_amount.amount {
        return Err(ActivityFailureReason::MissingResource);
    }

    let required_tool = source
        .harvest_work
        .and_then(|work| work.tool)
        .and_then(|tool| tool.required.then_some(tool.resource));
    let actionability = evaluate_harvest_source_actionability(None, required_tool, |tool| {
        inventory
            .inventory(context.citizen)
            .is_some_and(|carried| carried.amount(tool) > 0)
            || inventory
                .resolve_public_storage_tool_source(
                    reservations,
                    context.settlement,
                    context.worker_position,
                    tool,
                    1,
                )
                .is_some()
    });
    if let JobActionability::Blocked(blocker) = actionability {
        return Err(harvest_blocker_activity_failure_reason(blocker));
    }

    let delivery_sink = context
        .harvest_delivery_sink
        .map(|sink| sink.0)
        .unwrap_or(ResourceSink::PublicStock);
    let delivery_target = resolve_harvest_delivery_actionability_for_sink(
        inventory,
        construction,
        reservations,
        spatial,
        context.settlement,
        context.worker_position,
        resource_amount.resource,
        resource_amount.amount,
        delivery_sink,
    )
    .map_err(harvest_blocker_activity_failure_reason)?;
    let tool_transit: ToolTransitPlan = plan_harvest_tool_transit(
        inventory,
        harvest,
        reservations,
        context,
        source_facet,
        delivery_target.entity,
        delivery_target.class,
    )?;

    let effective_resource_amount = JobResourceAmount {
        resource: resource_amount.resource,
        amount: delivery_target.amount,
    };
    let source_requests =
        harvest_source_requests(source_facet, effective_resource_amount, &tool_transit);
    let mut destination_requests = delivery_target.reservation_requests.clone();
    destination_requests.extend(tool_transit.destination_requests());

    let mut seq = ActivitySequenceBuilder::new();
    tool_transit.prepend_pickup(&mut seq);
    seq.move_to(source_root);

    let harvest_amount = delivery_target.amount;

    if let Some(work_profile) = source.harvest_work {
        seq.perform_harvest_work(
            source_facet,
            resource_amount.resource,
            harvest_amount,
            tool_transit.is_using_tool(),
            work_profile.work_duration(tool_transit.is_using_tool()),
        );
    }

    seq.harvest_from_node(source_facet, resource_amount.resource, harvest_amount);
    append_delivery(
        &mut seq,
        &DeliveryStep::from_delivery_target(&delivery_target),
        effective_resource_amount,
    );
    tool_transit.append_return(&mut seq, Some(delivery_target.entity));

    let reservations = reservation_batch(
        source_requests,
        destination_requests,
        ActivityFailureReason::MissingResource,
        ActivityFailureReason::NoUsablePublicStorage,
    );

    Ok(seq.build_with_reservations(context.owner(), reservations))
}

pub fn infer_harvest_job_failure_blocker(
    planning: &PlanningParams,
    context: JobPlanContext,
) -> Option<JobBlocker> {
    let source_entity = resolve_endpoint_entity(context.source.0)?;
    let resource_amount = context.resource_amount().ok()?;
    let source = planning
        .harvest
        .harvest_source_for_resource(source_entity, resource_amount.resource)?;

    let required_tool = source
        .harvest_work
        .and_then(|work| work.tool)
        .and_then(|tool| tool.required.then_some(tool.resource));
    let source_actionability = evaluate_harvest_source_actionability(None, required_tool, |tool| {
        planning
            .inventory
            .inventory(context.citizen)
            .is_some_and(|carried| carried.amount(tool) > 0)
            || planning
                .inventory
                .resolve_public_storage_tool_source(
                    &planning.reservations,
                    context.settlement,
                    context.worker_position,
                    tool,
                    1,
                )
                .is_some()
    });
    if let JobActionability::Blocked(blocker) = source_actionability {
        return Some(blocker);
    }

    let delivery_sink = context
        .harvest_delivery_sink
        .map(|sink| sink.0)
        .unwrap_or(ResourceSink::PublicStock);
    resolve_harvest_delivery_actionability_for_sink(
        &planning.inventory,
        &planning.construction,
        &planning.reservations,
        &planning.spatial,
        context.settlement,
        context.worker_position,
        resource_amount.resource,
        resource_amount.amount,
        delivery_sink,
    )
    .err()
}

pub fn harvest_job_failure_blocker(
    planning: &PlanningParams,
    context: JobPlanContext,
    reason: ActivityFailureReason,
) -> Option<JobBlocker> {
    match reason {
        ActivityFailureReason::MissingResource | ActivityFailureReason::NoUsablePublicStorage => {
            infer_harvest_job_failure_blocker(planning, context)
        }
        _ => None,
    }
}

pub fn build_hunt_job_activity_plan(
    economy_policy: &crate::gameplay::catalog::EconomyPolicy,
    inventory: &InventoryQueries,
    fauna: &FaunaQueries,
    spatial: &SpatialQueries,
    reservations: &ReservationQueries,
    game_time_config: &GameTimeConfig,
    context: JobPlanContext,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let target =
        resolve_endpoint_entity(context.source.0).ok_or(ActivityFailureReason::InvalidSource)?;
    if !hunt_target_is_valid(fauna, spatial, target) {
        return Err(ActivityFailureReason::InvalidSource);
    }

    let destination_entity = inventory
        .resolve_public_storage_destination(
            reservations,
            context.settlement,
            context.worker_position,
            1,
        )
        .ok_or(ActivityFailureReason::NoUsablePublicStorage)?;
    let hunt_yield = context.resource_amount()?;
    let tool_transit = plan_required_policy_tool_transit(
        inventory,
        reservations,
        economy_policy,
        crate::gameplay::catalog::economy_policy_selectors::HUNTING_TOOL,
        context,
        destination_entity,
    )?;
    let source_requests = hunt_source_requests(target, hunt_yield.resource, &tool_transit);
    let destination_requests = tool_transit.destination_requests();

    let mut seq = ActivitySequenceBuilder::new();
    tool_transit.prepend_pickup(&mut seq);
    seq.move_to(target)
        .perform_hunt_work(
            target,
            context.work_amount()?.as_game_duration(game_time_config),
        )
        .hunt_target(target);
    tool_transit.append_return(&mut seq, None);

    let reservations = reservation_batch(
        source_requests,
        destination_requests,
        ActivityFailureReason::MissingResource,
        ActivityFailureReason::NoUsablePublicStorage,
    );

    Ok(seq.build_with_reservations(context.owner(), reservations))
}

pub fn infer_hunt_job_failure_blocker(
    planning: &PlanningParams,
    context: JobPlanContext,
) -> Option<JobBlocker> {
    let economy_policy = planning.economy_policy.as_deref()?;
    let hunt_yield = context.resource_amount().ok()?;

    if let Some(blocker) = infer_missing_required_policy_tool_blocker(
        &planning.inventory,
        &planning.reservations,
        economy_policy,
        crate::gameplay::catalog::economy_policy_selectors::HUNTING_TOOL,
        context,
    ) {
        return Some(blocker);
    }

    resolve_harvest_delivery_actionability(
        &planning.inventory,
        &planning.construction,
        &planning.reservations,
        &planning.spatial,
        context.settlement,
        context.worker_position,
        hunt_yield.resource,
        hunt_yield.amount,
    )
    .err()
}

pub fn hunt_job_failure_blocker(
    planning: &PlanningParams,
    context: JobPlanContext,
    reason: ActivityFailureReason,
) -> Option<JobBlocker> {
    match reason {
        ActivityFailureReason::MissingResource | ActivityFailureReason::NoUsablePublicStorage => {
            infer_hunt_job_failure_blocker(planning, context)
        }
        _ => None,
    }
}
