use super::EconomyFixedRuntimeSet;
use super::carry;
use super::prelude::*;

use crate::gameplay::ai::{AiFixedSet, WorkerReservationReleaseRuntimeRequest};
use crate::prelude::*;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EconomyRuntimeRequestSet {
    Process,
}

#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct InvalidateSettlementStorageSummariesRequest {
    pub entities: Vec<Entity>,
}

impl InvalidateSettlementStorageSummariesRequest {
    pub fn new(entities: impl IntoIterator<Item = Entity>) -> Self {
        Self {
            entities: entities.into_iter().collect(),
        }
    }
}

#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct ReleaseWorkerReservationsRequest {
    pub worker: Entity,
    pub kind: ReservationKind,
    pub target: Entity,
    pub purposes: Vec<ReservationPurposeId>,
    pub resource: Option<ResourceId>,
}

impl ReleaseWorkerReservationsRequest {
    pub fn new(
        worker: Entity,
        kind: ReservationKind,
        target: Entity,
        purposes: &[ReservationPurposeId],
        resource: Option<ResourceId>,
    ) -> Self {
        Self {
            worker,
            kind,
            target,
            purposes: purposes.to_vec(),
            resource,
        }
    }
}

pub fn request_worker_reservation_release(
    requests: &mut MessageWriter<ReleaseWorkerReservationsRequest>,
    worker: Entity,
    kind: ReservationKind,
    target: Entity,
    purposes: &[ReservationPurposeId],
    resource: Option<ResourceId>,
) {
    requests.write(ReleaseWorkerReservationsRequest::new(
        worker, kind, target, purposes, resource,
    ));
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpdateWorkerCarryStateRequest {
    pub worker: Entity,
    pub requested_access: Option<StorageAccess>,
    pub suppress_public_storage_haul_jobs: bool,
    pub needs_public_storage_hauling: bool,
    pub clear_inventory: bool,
}

impl UpdateWorkerCarryStateRequest {
    pub const fn new(
        worker: Entity,
        requested_access: Option<StorageAccess>,
        suppress_public_storage_haul_jobs: bool,
        needs_public_storage_hauling: bool,
        clear_inventory: bool,
    ) -> Self {
        Self {
            worker,
            requested_access,
            suppress_public_storage_haul_jobs,
            needs_public_storage_hauling,
            clear_inventory,
        }
    }
}

fn process_storage_summary_requests(
    mut requests: MessageReader<InvalidateSettlementStorageSummariesRequest>,
    mut dirtying: super::storage::SettlementStorageSummaryDirtying,
) {
    for request in requests.read() {
        dirtying.mark_entities_dirty(request.entities.iter().copied());
    }
}

fn forward_reservation_release_requests_to_ai(
    mut requests: MessageReader<ReleaseWorkerReservationsRequest>,
    runtime_requests: Option<MessageWriter<WorkerReservationReleaseRuntimeRequest>>,
) {
    let requests = requests.read().cloned().collect::<Vec<_>>();
    if requests.is_empty() {
        return;
    }

    let mut runtime_requests = runtime_requests
        .expect("ReleaseWorkerReservationsRequest processing requires the AI reservation runtime");
    for request in requests {
        runtime_requests.write(WorkerReservationReleaseRuntimeRequest::new(
            request.worker,
            request.kind,
            request.target,
            &request.purposes,
            request.resource,
        ));
    }
}

fn queue_worker_carry_state_request_application(
    request: UpdateWorkerCarryStateRequest,
    mut commands: Commands,
) {
    commands.queue(move |world: &mut World| {
        if let Err(error) = carry::try_apply_worker_carry_state_request(world, request) {
            warn!(
                target: "economy",
                worker = ?request.worker,
                "discarded invalid carry state request: {error}"
            );
        }
        if let Ok(mut entity) = world.get_entity_mut(request.worker) {
            entity.remove::<UpdateWorkerCarryStateRequest>();
        }
    });
}

fn process_carry_state_requests(
    pending: Query<&UpdateWorkerCarryStateRequest>,
    mut commands: Commands,
) {
    let requests: Vec<_> = pending.iter().copied().collect();
    for request in requests {
        queue_worker_carry_state_request_application(request, commands.reborrow());
    }
}

pub struct EconomyRuntimeRequestsPlugin;

impl Plugin for EconomyRuntimeRequestsPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<InvalidateSettlementStorageSummariesRequest>()
            .add_message::<ReleaseWorkerReservationsRequest>()
            .configure_sets(
                FixedUpdate,
                EconomyRuntimeRequestSet::Process
                    .after(EconomyFixedRuntimeSet::NodeRegrowth)
                    .in_set(GameplaySimulationSet::Economy),
            )
            .add_systems(
                FixedUpdate,
                (
                    process_storage_summary_requests,
                    forward_reservation_release_requests_to_ai,
                    process_carry_state_requests,
                    ApplyDeferred,
                )
                    .chain()
                    .in_set(EconomyRuntimeRequestSet::Process),
            )
            .add_systems(
                FixedUpdate,
                (process_carry_state_requests, ApplyDeferred)
                    .chain()
                    .after(AiFixedSet::Decide)
                    .before(AiFixedSet::Plan),
            );
    }
}
