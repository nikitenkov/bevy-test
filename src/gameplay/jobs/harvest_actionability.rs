use crate::gameplay::ai::ActivityFailureReason;
use crate::gameplay::ai::ResolvedDeliveryTarget;
use crate::gameplay::jobs::ResourceSink;
use crate::prelude::*;

pub fn evaluate_harvest_source_actionability(
    source_blocker: Option<JobBlocker>,
    required_tool: Option<ResourceId>,
    has_required_tool: impl FnOnce(ResourceId) -> bool,
) -> JobActionability {
    if let Some(tool) = required_tool
        && !has_required_tool(tool)
    {
        return JobActionability::Blocked(JobBlocker::MissingTool { tool });
    }

    source_blocker.map_or(JobActionability::Actionable, JobActionability::Blocked)
}

#[allow(clippy::too_many_arguments)]
pub fn resolve_harvest_delivery_actionability(
    inventory: &InventoryQueries,
    construction: &ConstructionQueries,
    reservations: &ReservationQueries,
    spatial: &SpatialQueries,
    settlement: Entity,
    anchor: Option<GridPosition>,
    resource: ResourceId,
    amount: u32,
) -> Result<ResolvedDeliveryTarget, JobBlocker> {
    resolve_delivery_target(
        inventory,
        construction,
        reservations,
        spatial,
        settlement,
        anchor,
        resource,
        amount,
    )
    .ok_or(JobBlocker::DestinationFull {
        destination: JobEndpoint::AnyPublicStorage,
    })
}

#[allow(clippy::too_many_arguments)]
pub fn resolve_harvest_delivery_actionability_for_sink(
    inventory: &InventoryQueries,
    construction: &ConstructionQueries,
    reservations: &ReservationQueries,
    spatial: &SpatialQueries,
    settlement: Entity,
    anchor: Option<GridPosition>,
    resource: ResourceId,
    amount: u32,
    sink: ResourceSink,
) -> Result<ResolvedDeliveryTarget, JobBlocker> {
    match sink {
        ResourceSink::PublicStock => resolve_harvest_delivery_actionability(
            inventory,
            construction,
            reservations,
            spatial,
            settlement,
            anchor,
            resource,
            amount,
        ),
        ResourceSink::Construction { site } => resolve_delivery_target_for_request(
            inventory,
            construction,
            reservations,
            spatial,
            settlement,
            anchor,
            &sink.to_delivery_request(resource, amount),
        )
        .ok_or(JobBlocker::DestinationFull {
            destination: JobEndpoint::Entity(site),
        }),
        ResourceSink::WorkstationInput { .. } | ResourceSink::WorkbenchInput { .. } => {
            resolve_harvest_delivery_actionability(
                inventory,
                construction,
                reservations,
                spatial,
                settlement,
                anchor,
                resource,
                amount,
            )
        }
    }
}

pub fn harvest_blocker_activity_failure_reason(blocker: JobBlocker) -> ActivityFailureReason {
    match blocker {
        JobBlocker::MissingTool { .. }
        | JobBlocker::SourceDepleted { .. }
        | JobBlocker::SourceProtectedForFood { .. }
        | JobBlocker::SourceRegrowing { .. } => ActivityFailureReason::MissingResource,
        JobBlocker::DestinationFull { .. } => ActivityFailureReason::NoUsablePublicStorage,
        JobBlocker::RouteUnavailable { .. }
        | JobBlocker::ConstructionSiteInvalid { .. }
        | JobBlocker::WorkstationInvalid { .. } => ActivityFailureReason::InvalidSource,
    }
}
