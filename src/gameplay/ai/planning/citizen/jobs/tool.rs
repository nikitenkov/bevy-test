use super::*;
use crate::gameplay::ai::planning::builders::ActivitySequenceBuilder;
use crate::gameplay::catalog::EconomyPolicy;
use crate::prelude::JobBlocker;
use crate::prelude::ResourceId;

use super::delivery::{public_storage_destination_requests, source_request};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlannedHarvestToolUse {
    pub resource: ResourceId,
    pub pickup_source: Option<Entity>,
}

impl PlannedHarvestToolUse {
    pub fn additional_destination_capacity(self, destination: Entity) -> u32 {
        match self.pickup_source {
            Some(source) if source == destination => 0,
            Some(_) | None => 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlannedToolTransit {
    pub tool_use: Option<PlannedHarvestToolUse>,
    pub tool_return: Option<PlannedToolReturn>,
}

/// Type alias for `PlannedToolTransit` with builder-integrated methods.
pub type ToolTransitPlan = PlannedToolTransit;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedToolReturn {
    pub destination: Entity,
    pub resource: ResourceId,
    pub reservation_requests: Vec<ReservationRequest>,
}

impl PlannedToolTransit {
    pub fn is_using_tool(&self) -> bool {
        self.tool_use.is_some()
    }

    pub fn source_requests(&self) -> Vec<ReservationRequest> {
        self.tool_use
            .and_then(|tool_use| {
                tool_use.pickup_source.map(|tool_source| {
                    source_request(
                        tool_source,
                        tool_use.resource,
                        1,
                        reservation_purposes::TOOL_SOURCE,
                    )
                })
            })
            .into_iter()
            .collect()
    }

    pub fn destination_requests(&self) -> Vec<ReservationRequest> {
        self.tool_return
            .as_ref()
            .map(|tool_return| tool_return.reservation_requests.clone())
            .unwrap_or_default()
    }

    /// Adds move + pickup steps to the sequence builder if a tool source exists.
    pub fn prepend_pickup(&self, seq: &mut ActivitySequenceBuilder) {
        if let Some(tool_use) = self.tool_use
            && let Some(tool_source) = tool_use.pickup_source
        {
            seq.move_to(tool_source)
                .pickup_inventory(tool_source, tool_use.resource, 1);
        }
    }

    /// Adds move + deposit steps to the sequence builder if tool return is needed
    /// and destination differs from current location.
    pub fn append_return(
        &self,
        seq: &mut ActivitySequenceBuilder,
        current_location: Option<Entity>,
    ) {
        let Some(tool_return) = &self.tool_return else {
            return;
        };

        if current_location != Some(tool_return.destination) {
            seq.move_to(tool_return.destination);
        }
        seq.deposit_to_public_storage(tool_return.destination, tool_return.resource, 1);
    }
}

fn worker_has_carried_resource(
    inventory: &InventoryQueries,
    worker: Entity,
    resource: ResourceId,
    amount: u32,
) -> bool {
    inventory
        .inventory(worker)
        .is_some_and(|inventory| inventory.amount(resource) >= amount)
}

fn has_worker_or_public_tool(
    inventory: &InventoryQueries,
    reservations: &ReservationQueries,
    context: JobPlanContext,
    resource: ResourceId,
) -> bool {
    worker_has_carried_resource(inventory, context.citizen, resource, 1)
        || inventory
            .resolve_public_storage_tool_source(
                reservations,
                context.settlement,
                context.worker_position,
                resource,
                1,
            )
            .is_some()
}

fn policy_selected_tool_resource(economy_policy: &EconomyPolicy, selector: &str) -> ResourceId {
    economy_policy.expect_resource(selector)
}

pub fn plan_harvest_tool_use(
    inventory: &InventoryQueries,
    harvest: &HarvestQueries,
    reservations: &ReservationQueries,
    context: JobPlanContext,
    source_entity: Entity,
) -> Result<Option<PlannedHarvestToolUse>, ActivityFailureReason> {
    let Some(work_profile) = harvest.harvest_work_profile(source_entity) else {
        return Ok(None);
    };
    let Some(tool) = work_profile.tool else {
        return Ok(None);
    };

    if worker_has_carried_resource(inventory, context.citizen, tool.resource, 1) {
        return Ok(Some(PlannedHarvestToolUse {
            resource: tool.resource,
            pickup_source: None,
        }));
    }

    let tool_source = inventory.resolve_public_storage_tool_source(
        reservations,
        context.settlement,
        context.worker_position,
        tool.resource,
        1,
    );
    match tool_source {
        Some(source) => Ok(Some(PlannedHarvestToolUse {
            resource: tool.resource,
            pickup_source: Some(source),
        })),
        None if tool.required => Err(ActivityFailureReason::MissingResource),
        None => Ok(None),
    }
}

fn plan_tool_return_to_public_storage(
    inventory: &InventoryQueries,
    reservations: &ReservationQueries,
    context: JobPlanContext,
    tool_use: PlannedHarvestToolUse,
    preferred_destination: Option<Entity>,
) -> Result<PlannedToolReturn, ActivityFailureReason> {
    let destination = match preferred_destination {
        Some(destination) => destination,
        None => inventory
            .resolve_public_storage_destination(
                reservations,
                context.settlement,
                context.worker_position,
                1,
            )
            .ok_or(ActivityFailureReason::NoUsablePublicStorage)?,
    };
    let capacity_amount = tool_use.additional_destination_capacity(destination);
    let reservation_requests = if capacity_amount > 0 {
        public_storage_destination_requests(
            inventory,
            destination,
            tool_use.resource,
            capacity_amount,
        )
    } else {
        Vec::new()
    };

    Ok(PlannedToolReturn {
        destination,
        resource: tool_use.resource,
        reservation_requests,
    })
}

pub fn plan_harvest_tool_transit(
    inventory: &InventoryQueries,
    harvest: &HarvestQueries,
    reservations: &ReservationQueries,
    context: JobPlanContext,
    source_entity: Entity,
    delivery_target: Entity,
    delivery_class: DeliveryTargetClass,
) -> Result<PlannedToolTransit, ActivityFailureReason> {
    let Some(tool_use) =
        plan_harvest_tool_use(inventory, harvest, reservations, context, source_entity)?
    else {
        return Ok(PlannedToolTransit::default());
    };
    let preferred_destination =
        (delivery_class == DeliveryTargetClass::PublicStorage).then_some(delivery_target);
    let tool_return = plan_tool_return_to_public_storage(
        inventory,
        reservations,
        context,
        tool_use,
        preferred_destination,
    )?;

    Ok(PlannedToolTransit {
        tool_use: Some(tool_use),
        tool_return: Some(tool_return),
    })
}

pub fn plan_required_public_tool_use(
    inventory: &InventoryQueries,
    reservations: &ReservationQueries,
    context: JobPlanContext,
    resource: ResourceId,
) -> Result<PlannedHarvestToolUse, ActivityFailureReason> {
    if worker_has_carried_resource(inventory, context.citizen, resource, 1) {
        return Ok(PlannedHarvestToolUse {
            resource,
            pickup_source: None,
        });
    }

    inventory
        .resolve_public_storage_tool_source(
            reservations,
            context.settlement,
            context.worker_position,
            resource,
            1,
        )
        .map(|source| PlannedHarvestToolUse {
            resource,
            pickup_source: Some(source),
        })
        .ok_or(ActivityFailureReason::MissingResource)
}

pub fn plan_required_public_tool_transit_with_preferred_return(
    inventory: &InventoryQueries,
    reservations: &ReservationQueries,
    context: JobPlanContext,
    resource: ResourceId,
    preferred_destination: Option<Entity>,
) -> Result<PlannedToolTransit, ActivityFailureReason> {
    let tool_use = plan_required_public_tool_use(inventory, reservations, context, resource)?;
    let tool_return = plan_tool_return_to_public_storage(
        inventory,
        reservations,
        context,
        tool_use,
        preferred_destination.or(tool_use.pickup_source),
    )?;

    Ok(PlannedToolTransit {
        tool_use: Some(tool_use),
        tool_return: Some(tool_return),
    })
}

pub fn plan_required_policy_tool_use(
    inventory: &InventoryQueries,
    reservations: &ReservationQueries,
    economy_policy: &EconomyPolicy,
    selector: &str,
    context: JobPlanContext,
) -> Result<PlannedHarvestToolUse, ActivityFailureReason> {
    let resource = policy_selected_tool_resource(economy_policy, selector);
    plan_required_public_tool_use(inventory, reservations, context, resource)
}

#[cfg(test)]
pub fn plan_required_public_tool_transit(
    inventory: &InventoryQueries,
    reservations: &ReservationQueries,
    context: JobPlanContext,
    resource: ResourceId,
    destination: Entity,
) -> Result<PlannedToolTransit, ActivityFailureReason> {
    let tool_use = plan_required_public_tool_use(inventory, reservations, context, resource)?;
    let tool_return = plan_tool_return_to_public_storage(
        inventory,
        reservations,
        context,
        tool_use,
        Some(destination),
    )?;

    Ok(PlannedToolTransit {
        tool_use: Some(tool_use),
        tool_return: Some(tool_return),
    })
}

pub fn plan_required_policy_tool_transit(
    inventory: &InventoryQueries,
    reservations: &ReservationQueries,
    economy_policy: &EconomyPolicy,
    selector: &str,
    context: JobPlanContext,
    destination: Entity,
) -> Result<PlannedToolTransit, ActivityFailureReason> {
    let tool_use =
        plan_required_policy_tool_use(inventory, reservations, economy_policy, selector, context)?;
    let tool_return = plan_tool_return_to_public_storage(
        inventory,
        reservations,
        context,
        tool_use,
        Some(destination),
    )?;

    Ok(PlannedToolTransit {
        tool_use: Some(tool_use),
        tool_return: Some(tool_return),
    })
}

pub fn infer_missing_required_policy_tool_blocker(
    inventory: &InventoryQueries,
    reservations: &ReservationQueries,
    economy_policy: &EconomyPolicy,
    selector: &str,
    context: JobPlanContext,
) -> Option<JobBlocker> {
    let resource = policy_selected_tool_resource(economy_policy, selector);
    (!has_worker_or_public_tool(inventory, reservations, context, resource))
        .then_some(JobBlocker::MissingTool { tool: resource })
}

pub fn infer_missing_required_public_tool_blocker(
    inventory: &InventoryQueries,
    reservations: &ReservationQueries,
    context: JobPlanContext,
    resource: ResourceId,
) -> Option<JobBlocker> {
    (!has_worker_or_public_tool(inventory, reservations, context, resource))
        .then_some(JobBlocker::MissingTool { tool: resource })
}

pub fn harvest_source_requests(
    source_entity: Entity,
    resource_amount: JobResourceAmount,
    tool_transit: &PlannedToolTransit,
) -> Vec<ReservationRequest> {
    let mut requests = vec![source_request(
        source_entity,
        resource_amount.resource,
        resource_amount.amount,
        reservation_purposes::HARVEST_SOURCE,
    )];
    requests.extend(tool_transit.source_requests());
    requests
}

pub fn hunt_source_requests(
    target: Entity,
    resource: ResourceId,
    tool_transit: &PlannedToolTransit,
) -> Vec<ReservationRequest> {
    let mut requests = vec![source_request(
        target,
        resource,
        1,
        reservation_purposes::HUNT_TARGET,
    )];
    requests.extend(tool_transit.source_requests());
    requests
}
