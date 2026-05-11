use super::*;
use crate::gameplay::ai::planning::builders::PlannedReservations;
use crate::prelude::ResourceId;

pub fn public_storage_destination_requests(
    inventory: &InventoryQueries,
    destination: Entity,
    resource: impl Into<ResourceId>,
    amount: u32,
) -> Vec<ReservationRequest> {
    let resource = resource.into();
    inventory
        .maybe_public_storage_capacity_request(destination, resource, amount)
        .into_iter()
        .collect()
}

pub fn source_request(
    target: Entity,
    resource: impl Into<ResourceId>,
    amount: u32,
    purpose: ReservationPurposeId,
) -> ReservationRequest {
    ReservationRequest {
        target,
        resource: resource.into(),
        amount,
        kind: ReservationKind::Source,
        purpose,
    }
}

pub fn destination_request(
    target: Entity,
    resource: impl Into<ResourceId>,
    amount: u32,
    purpose: ReservationPurposeId,
) -> ReservationRequest {
    ReservationRequest {
        target,
        resource: resource.into(),
        amount,
        kind: ReservationKind::Destination,
        purpose,
    }
}

pub fn reservation_batch(
    source_requests: impl IntoIterator<Item = ReservationRequest>,
    destination_requests: impl IntoIterator<Item = ReservationRequest>,
    source_failure: ActivityFailureReason,
    destination_failure: ActivityFailureReason,
) -> PendingReservationBatch {
    let mut reservations = PlannedReservations::new();
    for request in source_requests {
        reservations.add_source(request);
    }
    for request in destination_requests {
        reservations.add_destination(request);
    }
    reservations.build(source_failure, destination_failure)
}
