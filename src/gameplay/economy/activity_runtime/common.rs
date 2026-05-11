use crate::gameplay::ai::queries::SpatialEntityQuery;
use crate::gameplay::construction::workstation::{
    WorkstationBufferEntities, WorkstationWorkbenchAssignment, WorkstationWorkbenchLifecycle,
    WorkstationWorkbenchOwner,
};
use crate::prelude::*;

use super::super::prelude::{StorageAccessRoleId, default_storage_access_policy_registry};

#[derive(SystemParam)]
pub struct InventoryParams<'w, 's> {
    pub citizens: Query<'w, 's, &'static mut Inventory, With<Citizen>>,
    pub storages: Query<'w, 's, &'static mut Inventory, Without<Citizen>>,
    pub storage_accesses: Query<'w, 's, &'static StorageAccess, Without<Citizen>>,
    pub public_storage_capacities: Query<'w, 's, &'static PublicStorageCapacity>,
}

#[derive(SystemParam)]
pub struct WorkstationParams<'w, 's> {
    pub buffer_entities: Query<'w, 's, &'static WorkstationBufferEntities>,
    pub capacities: Query<'w, 's, &'static WorkstationCapacity>,
    pub workbench_owners: Query<'w, 's, &'static WorkstationWorkbenchOwner>,
    pub workbench_states: Query<
        'w,
        's,
        (
            &'static WorkstationWorkbenchLifecycle,
            Option<&'static WorkstationWorkbenchAssignment>,
        ),
    >,
}

#[derive(SystemParam)]
pub struct HarvestNodeParams<'w, 's> {
    pub stocks: Query<'w, 's, &'static mut ResourceNodeStock>,
    pub facet_markers: Query<'w, 's, (), With<HarvestFacet>>,
    pub facets_list: Query<'w, 's, &'static HarvestFacets>,
    pub node_markers: Query<'w, 's, (), With<ResourceNode>>,
}

#[derive(SystemParam)]
pub struct SpatialParams<'w, 's> {
    pub entities: Query<'w, 's, SpatialEntityQuery>,
}

#[derive(Clone, Copy)]
pub struct ExecutionGameTime {
    pub current_time: GameTime,
    pub config: GameTimeConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HarvestExecution {
    pub source_facet: Entity,
    pub harvested: u32,
}

pub fn require_storage_role(
    storage_accesses: &Query<&StorageAccess, Without<Citizen>>,
    entity: Entity,
    role: StorageAccessRoleId,
    failure: ActivityFailureReason,
) -> Result<(), ActivityFailureReason> {
    let access = storage_accesses.get(entity).ok().copied();
    default_storage_access_policy_registry()
        .require_current(access, role)
        .map(|_| ())
        .map_err(|_| failure)
}

#[cfg(test)]
pub fn apply_pending_carry_request(world: &mut World, worker: Entity) {
    let Some(request) = world.get::<UpdateWorkerCarryStateRequest>(worker).copied() else {
        return;
    };
    super::super::apply_worker_carry_state_request(world, request);
    world
        .entity_mut(worker)
        .remove::<UpdateWorkerCarryStateRequest>();
}
