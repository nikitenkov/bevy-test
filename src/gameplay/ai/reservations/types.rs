use super::super::prelude::*;
use crate::gameplay::testing::performance::{
    PerfTimingScope, increment_perf_counter, record_perf_counter,
};
use crate::prelude::ResourceId;

pub const INVENTORY_SOURCE_RESERVATION_PURPOSES: [economy::ReservationPurposeId; 4] = [
    reservation_purposes::PUBLIC_STORAGE_SOURCE,
    reservation_purposes::FOOD_SOURCE,
    reservation_purposes::SEED_SOURCE,
    reservation_purposes::TOOL_SOURCE,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReservationRequest {
    pub target: Entity,
    pub resource: ResourceId,
    pub amount: u32,
    pub kind: economy::ReservationKind,
    pub purpose: economy::ReservationPurposeId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingReservationBatch {
    pub source_requests: Vec<ReservationRequest>,
    pub source_failure: ActivityFailureReason,
    pub destination_requests: Vec<ReservationRequest>,
    pub destination_failure: ActivityFailureReason,
}

impl PendingReservationBatch {
    pub fn new(
        source_requests: Vec<ReservationRequest>,
        source_failure: ActivityFailureReason,
        destination_requests: Vec<ReservationRequest>,
        destination_failure: ActivityFailureReason,
    ) -> Self {
        Self {
            source_requests,
            source_failure,
            destination_requests,
            destination_failure,
        }
    }

    pub fn materialize(
        self,
        world: &mut World,
        agent: Entity,
        settlement: Entity,
    ) -> Result<Vec<Entity>, ActivityFailureReason> {
        let _scope = PerfTimingScope::start(
            super::super::AI_RESERVATIONS_METRIC_GROUP,
            "pending_reservation_batch_materialize",
        );
        increment_perf_counter(
            super::super::AI_RESERVATIONS_METRIC_GROUP,
            "pending_reservation_batches_materialized_total",
        );
        record_perf_counter(
            super::super::AI_RESERVATIONS_METRIC_GROUP,
            "pending_reservation_source_requests_total",
            self.source_requests.len() as u64,
        );
        record_perf_counter(
            super::super::AI_RESERVATIONS_METRIC_GROUP,
            "pending_reservation_destination_requests_total",
            self.destination_requests.len() as u64,
        );
        record_perf_counter(
            super::super::AI_RESERVATIONS_METRIC_GROUP,
            "pending_reservation_requests_total",
            (self.source_requests.len() + self.destination_requests.len()) as u64,
        );

        super::reserve_plan_requests(
            world,
            agent,
            settlement,
            &self.source_requests,
            self.source_failure,
            &self.destination_requests,
            self.destination_failure,
        )
    }
}
