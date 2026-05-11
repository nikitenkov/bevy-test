use crate::prelude::*;

use super::intentions::JobClaimStateQuery;

pub fn with_job_claim_state_query<T>(
    world: &mut World,
    read: impl for<'w, 's> FnOnce(&JobClaimStateQuery<'w, 's>) -> T,
) -> T {
    let mut system_state = SystemState::<JobClaimStateQuery>::new(world);
    let queries = system_state.get(world);
    read(&queries)
}

pub fn apply_pending_carry_state_request(world: &mut World, worker: Entity) {
    if let Some(request) = world
        .get::<crate::gameplay::economy::UpdateWorkerCarryStateRequest>(worker)
        .copied()
    {
        crate::gameplay::economy::apply_worker_carry_state_request(world, request);
        world
            .entity_mut(worker)
            .remove::<crate::gameplay::economy::UpdateWorkerCarryStateRequest>();
    }
}
