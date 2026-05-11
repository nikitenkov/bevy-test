use super::carry::{CarryPickup, DeliveryStep, append_carry_delivery};
use super::delivery::{
    destination_request, public_storage_destination_requests, reservation_batch, source_request,
};
use super::support::resolve_endpoint_entity;
use super::work::{chunk_work_amount, fixed_step_work_duration};
use super::*;
use crate::gameplay::ai::planning::builders::ActivitySequenceBuilder;
use crate::prelude::GameTimeConfig;

const CONSTRUCTION_WORK_CHUNK_LIMIT: u16 = 10;

pub fn register_job_behaviors(app: &mut App) {
    use crate::gameplay::ai::JobBehaviorAppExt;
    use crate::register_job_behavior;

    register_job_behavior!(
        app,
        JobKind::HaulToPublicStorage,
        "PublicStorageHaulPlanner",
        plan_public_storage_haul_job,
        |caps| caps.can_haul_resources
    );
    register_job_behavior!(
        app,
        JobKind::HaulToConstruction,
        "ConstructionSupplyPlanner",
        plan_construction_supply_job,
        |caps| caps.can_haul_resources
    );
    register_job_behavior!(
        app,
        JobKind::ConstructionWork,
        "ConstructionWorkPlanner",
        plan_construction_work_job,
        |caps| caps.can_build
    );
    register_job_behavior!(
        app,
        JobKind::HaulToWorkstationInput,
        "WorkstationInputHaulPlanner",
        plan_workstation_input_haul_job,
        |caps| caps.can_haul_resources
    );
    register_job_behavior!(
        app,
        JobKind::HaulWorkstationOutputToStorage,
        "WorkstationOutputHaulPlanner",
        plan_workstation_output_haul_job,
        |caps| caps.can_haul_resources
    );
}

fn plan_public_storage_haul_job(
    planning: &PlanningParams,
    context: JobPlanContext,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    build_public_storage_haul_activity_plan(
        &planning.inventory,
        &planning.construction,
        &planning.reservations,
        &planning.spatial,
        context,
    )
}

fn plan_construction_supply_job(
    planning: &PlanningParams,
    context: JobPlanContext,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    build_construction_supply_activity_plan(
        &planning.inventory,
        &planning.construction,
        &planning.reservations,
        context,
    )
}

fn plan_construction_work_job(
    planning: &PlanningParams,
    context: JobPlanContext,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let game_time_config = planning.game_time_config();
    build_construction_work_activity_plan(context, &planning.construction, &game_time_config)
}

fn plan_workstation_input_haul_job(
    planning: &PlanningParams,
    context: JobPlanContext,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    build_workstation_input_haul_activity_plan(
        &planning.inventory,
        &planning.construction,
        &planning.reservations,
        context,
    )
}

fn plan_workstation_output_haul_job(
    planning: &PlanningParams,
    context: JobPlanContext,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    build_workstation_output_haul_activity_plan(
        &planning.inventory,
        &planning.construction,
        &planning.reservations,
        &planning.spatial,
        context,
    )
}

fn carry_recovery_workstation_target(
    input_target: Entity,
    workstation: Entity,
    resource_amount: JobResourceAmount,
    available: u32,
) -> Option<ResolvedDeliveryTarget> {
    if available == 0 {
        return None;
    }

    let amount = available.min(resource_amount.amount);
    Some(ResolvedDeliveryTarget {
        entity: workstation,
        input_target: (input_target != workstation).then_some(input_target),
        class: if input_target == workstation {
            DeliveryTargetClass::WorkstationInput
        } else {
            DeliveryTargetClass::WorkbenchInput
        },
        resource: resource_amount.resource,
        amount,
        reservation_requests: vec![destination_request(
            input_target,
            resource_amount.resource,
            amount,
            if input_target == workstation {
                reservation_purposes::WORKSTATION_INPUT_DEMAND
            } else {
                reservation_purposes::WORKBENCH_INPUT_DEMAND
            },
        )],
    })
}

fn carry_recovery_public_storage_target(
    inventory: &InventoryQueries,
    reservations: &ReservationQueries,
    settlement: Entity,
    anchor: Option<GridPosition>,
    resource_amount: JobResourceAmount,
) -> Option<ResolvedDeliveryTarget> {
    let destination = inventory.resolve_public_storage_destination(
        reservations,
        settlement,
        anchor,
        resource_amount.amount,
    )?;
    Some(ResolvedDeliveryTarget {
        entity: destination,
        input_target: None,
        class: DeliveryTargetClass::PublicStorage,
        resource: resource_amount.resource,
        amount: resource_amount.amount,
        reservation_requests: inventory
            .maybe_public_storage_capacity_request(
                destination,
                resource_amount.resource,
                resource_amount.amount,
            )
            .into_iter()
            .collect(),
    })
}

fn resolve_preferred_carry_recovery_target(
    inventory: &InventoryQueries,
    construction: &ConstructionQueries,
    reservations: &ReservationQueries,
    worker: Entity,
    resource_amount: JobResourceAmount,
) -> Option<ResolvedDeliveryTarget> {
    let input_target = inventory.carry_recovery_target(worker, resource_amount.resource)?;
    let workstation = construction
        .workbench_owner(input_target)
        .unwrap_or(input_target);

    if input_target != workstation
        && let Some(available) = construction.available_workbench_input_demand(
            reservations,
            input_target,
            resource_amount.resource,
        )
        && let Some(target) =
            carry_recovery_workstation_target(input_target, workstation, resource_amount, available)
    {
        return Some(target);
    }

    let available = construction.available_workstation_input_demand(
        reservations,
        workstation,
        resource_amount.resource,
    )?;
    carry_recovery_workstation_target(workstation, workstation, resource_amount, available)
}

fn resolve_carry_recovery_delivery_target(
    inventory: &InventoryQueries,
    construction: &ConstructionQueries,
    reservations: &ReservationQueries,
    spatial: &SpatialQueries,
    context: JobPlanContext,
    resource_amount: JobResourceAmount,
) -> Option<ResolvedDeliveryTarget> {
    resolve_preferred_carry_recovery_target(
        inventory,
        construction,
        reservations,
        context.citizen,
        resource_amount,
    )
    .or_else(|| {
        let input_target =
            inventory.carry_recovery_target(context.citizen, resource_amount.resource)?;
        let workstation = construction.workbench_owner(input_target)?;
        let available = construction.available_workstation_input_demand(
            reservations,
            workstation,
            resource_amount.resource,
        )?;
        carry_recovery_workstation_target(workstation, workstation, resource_amount, available)
    })
    .or_else(|| {
        carry_recovery_public_storage_target(
            inventory,
            reservations,
            context.settlement,
            context.worker_position,
            resource_amount,
        )
    })
    .or_else(|| {
        crate::gameplay::ai::queries::resolve_delivery_target(
            inventory,
            construction,
            reservations,
            spatial,
            context.settlement,
            context.worker_position,
            resource_amount.resource,
            resource_amount.amount,
        )
    })
}

pub fn build_public_storage_haul_activity_plan(
    inventory: &InventoryQueries,
    construction: &ConstructionQueries,
    reservations: &ReservationQueries,
    spatial: &SpatialQueries,
    context: JobPlanContext,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let source_entity =
        resolve_endpoint_entity(context.source.0).ok_or(ActivityFailureReason::InvalidSource)?;
    let resource_amount = context.resource_amount()?;
    let available = inventory
        .available_inventory_amount(
            reservations,
            source_entity,
            resource_amount.resource,
            &INVENTORY_SOURCE_RESERVATION_PURPOSES,
        )
        .ok_or(ActivityFailureReason::InvalidSource)?;
    if source_entity != context.citizen && available < resource_amount.amount {
        return Err(ActivityFailureReason::MissingResource);
    }

    let is_carry_recovery = source_entity == context.citizen;

    if is_carry_recovery {
        let delivery_target = resolve_carry_recovery_delivery_target(
            inventory,
            construction,
            reservations,
            spatial,
            context,
            resource_amount,
        )
        .ok_or(ActivityFailureReason::NoUsablePublicStorage)?;

        let reserved = reservation_batch(
            [],
            delivery_target.reservation_requests.iter().copied(),
            ActivityFailureReason::MissingResource,
            ActivityFailureReason::NoUsablePublicStorage,
        );

        let mut seq = ActivitySequenceBuilder::new();
        append_carry_delivery(
            &mut seq,
            CarryPickup::AlreadyCarrying,
            &DeliveryStep::from_delivery_target(&delivery_target),
            resource_amount,
        );

        Ok(seq.build_with_reservations(context.owner(), reserved))
    } else if let Some(destination_entity) = inventory.resolve_public_storage_destination(
        reservations,
        context.settlement,
        context.worker_position,
        resource_amount.amount,
    ) {
        let source_requests = (!is_carry_recovery).then_some(source_request(
            source_entity,
            resource_amount.resource,
            resource_amount.amount,
            reservation_purposes::PUBLIC_STORAGE_SOURCE,
        ));
        let destination_requests = public_storage_destination_requests(
            inventory,
            destination_entity,
            resource_amount.resource,
            resource_amount.amount,
        );
        let reserved = reservation_batch(
            source_requests,
            destination_requests,
            ActivityFailureReason::MissingResource,
            ActivityFailureReason::NoUsablePublicStorage,
        );

        let mut seq = ActivitySequenceBuilder::new();
        let pickup = if is_carry_recovery {
            CarryPickup::AlreadyCarrying
        } else {
            CarryPickup::Inventory(source_entity)
        };
        append_carry_delivery(
            &mut seq,
            pickup,
            &DeliveryStep::public_storage(destination_entity),
            resource_amount,
        );

        Ok(seq.build_with_reservations(context.owner(), reserved))
    } else {
        Err(ActivityFailureReason::NoUsablePublicStorage)
    }
}

pub fn build_construction_supply_activity_plan(
    inventory: &InventoryQueries,
    construction: &ConstructionQueries,
    reservations: &ReservationQueries,
    context: JobPlanContext,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let destination_entity = resolve_endpoint_entity(context.destination.0)
        .ok_or(ActivityFailureReason::InvalidDestination)?;
    let resource_amount = context.resource_amount()?;
    let source_entity = inventory
        .resolve_public_storage_source(
            reservations,
            context.settlement,
            context.worker_position,
            resource_amount.resource,
            resource_amount.amount,
        )
        .ok_or(ActivityFailureReason::NoUsablePublicStorage)?;
    let outstanding_demand = construction
        .outstanding_construction_demand(destination_entity, resource_amount.resource)
        .ok_or(ActivityFailureReason::InvalidDestination)?;
    if outstanding_demand < resource_amount.amount {
        return Err(ActivityFailureReason::InvalidDestination);
    }

    let reserved = reservation_batch(
        [source_request(
            source_entity,
            resource_amount.resource,
            resource_amount.amount,
            reservation_purposes::PUBLIC_STORAGE_SOURCE,
        )],
        [destination_request(
            destination_entity,
            resource_amount.resource,
            resource_amount.amount,
            reservation_purposes::CONSTRUCTION_DEMAND,
        )],
        ActivityFailureReason::NoUsablePublicStorage,
        ActivityFailureReason::InvalidDestination,
    );

    let mut seq = ActivitySequenceBuilder::new();
    append_carry_delivery(
        &mut seq,
        CarryPickup::Inventory(source_entity),
        &DeliveryStep::construction(destination_entity),
        resource_amount,
    );

    Ok(seq.build_with_reservations(context.owner(), reserved))
}

pub fn build_construction_work_activity_plan(
    context: JobPlanContext,
    construction: &ConstructionQueries,
    game_time_config: &GameTimeConfig,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let site =
        resolve_endpoint_entity(context.source.0).ok_or(ActivityFailureReason::InvalidSource)?;
    let work_fixed_steps_per_unit = construction
        .construction_site_snapshot(site)
        .ok_or(ActivityFailureReason::InvalidSource)?
        .definition
        .construction
        .work_fixed_steps_per_unit;
    let work_chunk = chunk_work_amount(context.work_amount()?, CONSTRUCTION_WORK_CHUNK_LIMIT);

    let mut seq = ActivitySequenceBuilder::new();
    seq.move_to(site)
        .perform_construction_work(
            site,
            work_chunk.0,
            fixed_step_work_duration(work_chunk, work_fixed_steps_per_unit, game_time_config),
        )
        .apply_construction_work(site, work_chunk.0);

    Ok(seq.build(context.owner()))
}

pub fn build_workstation_input_haul_activity_plan(
    inventory: &InventoryQueries,
    construction: &ConstructionQueries,
    reservations: &ReservationQueries,
    context: JobPlanContext,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let input_target = resolve_endpoint_entity(context.destination.0)
        .ok_or(ActivityFailureReason::InvalidDestination)?;
    let workstation = construction
        .workbench_owner(input_target)
        .unwrap_or(input_target);
    let resource_amount = context.resource_amount()?;
    let source_entity = inventory
        .resolve_public_storage_source(
            reservations,
            context.settlement,
            context.worker_position,
            resource_amount.resource,
            resource_amount.amount,
        )
        .ok_or(ActivityFailureReason::NoUsablePublicStorage)?;
    let available_demand = if input_target == workstation {
        construction.available_workstation_input_demand(
            reservations,
            workstation,
            resource_amount.resource,
        )
    } else {
        construction.available_workbench_input_demand(
            reservations,
            input_target,
            resource_amount.resource,
        )
    }
    .ok_or(ActivityFailureReason::InvalidDestination)?;
    if available_demand < resource_amount.amount {
        return Err(ActivityFailureReason::InvalidDestination);
    }

    let reserved = reservation_batch(
        [source_request(
            source_entity,
            resource_amount.resource,
            resource_amount.amount,
            reservation_purposes::PUBLIC_STORAGE_SOURCE,
        )],
        [destination_request(
            input_target,
            resource_amount.resource,
            resource_amount.amount,
            if input_target == workstation {
                reservation_purposes::WORKSTATION_INPUT_DEMAND
            } else {
                reservation_purposes::WORKBENCH_INPUT_DEMAND
            },
        )],
        ActivityFailureReason::NoUsablePublicStorage,
        ActivityFailureReason::InvalidDestination,
    );

    let mut seq = ActivitySequenceBuilder::new();
    let delivery = if input_target == workstation {
        DeliveryStep::workstation_input(workstation)
    } else {
        DeliveryStep::workbench_input(workstation, input_target)
    };
    append_carry_delivery(
        &mut seq,
        CarryPickup::Inventory(source_entity),
        &delivery,
        resource_amount,
    );

    Ok(seq
        .build_with_reservations(context.owner(), reserved)
        .with_mutation(DeferredPlanMutation::SetCarryRecoveryTarget {
            worker: context.citizen,
            resource: resource_amount.resource,
            input_target,
        }))
}

pub fn build_workstation_output_haul_activity_plan(
    inventory: &InventoryQueries,
    construction: &ConstructionQueries,
    reservations: &ReservationQueries,
    spatial: &SpatialQueries,
    context: JobPlanContext,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let workstation =
        resolve_endpoint_entity(context.source.0).ok_or(ActivityFailureReason::InvalidSource)?;
    let resource_amount = context.resource_amount()?;
    let available_output = construction
        .available_workstation_output_resource(reservations, workstation, resource_amount.resource)
        .ok_or(ActivityFailureReason::InvalidSource)?;
    if available_output < resource_amount.amount {
        return Err(ActivityFailureReason::MissingResource);
    }

    let delivery_target = crate::gameplay::ai::queries::resolve_delivery_target(
        inventory,
        construction,
        reservations,
        spatial,
        context.settlement,
        context.worker_position,
        resource_amount.resource,
        resource_amount.amount,
    )
    .ok_or(ActivityFailureReason::NoUsablePublicStorage)?;

    let reserved = reservation_batch(
        [source_request(
            workstation,
            resource_amount.resource,
            resource_amount.amount,
            reservation_purposes::WORKSTATION_OUTPUT_SOURCE,
        )],
        delivery_target.reservation_requests.iter().copied(),
        ActivityFailureReason::MissingResource,
        ActivityFailureReason::NoUsablePublicStorage,
    );

    let mut seq = ActivitySequenceBuilder::new();
    append_carry_delivery(
        &mut seq,
        CarryPickup::WorkstationOutput(workstation),
        &DeliveryStep::from_delivery_target(&delivery_target),
        resource_amount,
    );

    Ok(seq.build_with_reservations(context.owner(), reserved))
}
