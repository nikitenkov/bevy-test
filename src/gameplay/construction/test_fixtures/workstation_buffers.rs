use super::super::{
    InitialWorkstationBuffers, WorkstationBufferEntities, WorkstationBufferOwner,
    WorkstationBuffers, WorkstationCapacity, WorkstationOutputBuffer, WorkstationStationStock,
    WorkstationWorkbench, WorkstationWorkbenchAssignment, WorkstationWorkbenchEntities,
    WorkstationWorkbenchOwner, WorkstationWorkbenchSlot, WorkstationWorkbenchState,
    workstation_workbench_storage_access,
};
use crate::gameplay::construction::workstation::UnattendedRecipeProcess;
use crate::prelude::*;

pub fn install_workstation_buffer_entities(
    world: &mut World,
    workstation: Entity,
    belongs_to: Option<BelongsToSettlement>,
    buffers: WorkstationBuffers,
) -> WorkstationBufferEntities {
    install_workstation_storage_entities(world, workstation, belongs_to, buffers, Vec::new()).0
}

pub fn install_workstation_storage_entities(
    world: &mut World,
    workstation: Entity,
    belongs_to: Option<BelongsToSettlement>,
    buffers: WorkstationBuffers,
    workbenches: impl IntoIterator<Item = WorkstationWorkbenchState>,
) -> (WorkstationBufferEntities, WorkstationWorkbenchEntities) {
    let existing = world.get::<WorkstationBufferEntities>(workstation).copied();
    let buffer_entities = existing.unwrap_or_else(|| {
        WorkstationBufferEntities::new(world.spawn_empty().id(), world.spawn_empty().id())
    });
    world.entity_mut(workstation).insert(buffer_entities);

    let input_inventory = buffers.input().clone();
    let output_inventory = buffers.output().clone();

    let mut input = world.entity_mut(buffer_entities.input());
    input.insert((
        WorkstationStationStock,
        WorkstationBufferOwner(workstation),
        input_inventory,
        authored_storage_access(storage_access_role_ids::WORKSTATION_INPUT_BUFFER),
    ));
    if let Some(belongs_to) = belongs_to {
        input.insert(belongs_to);
    } else {
        input.remove::<BelongsToSettlement>();
    }

    let mut output = world.entity_mut(buffer_entities.output());
    output.insert((
        WorkstationOutputBuffer,
        WorkstationBufferOwner(workstation),
        output_inventory,
        authored_storage_access(storage_access_role_ids::WORKSTATION_OUTPUT_BUFFER),
    ));
    if let Some(belongs_to) = belongs_to {
        output.insert(belongs_to);
    } else {
        output.remove::<BelongsToSettlement>();
    }

    world
        .entity_mut(workstation)
        .remove::<InitialWorkstationBuffers>();

    let explicit_workbenches = workbenches.into_iter().collect::<Vec<_>>();
    let workbench_count = world
        .get::<WorkstationCapacity>(workstation)
        .map_or(explicit_workbenches.len(), |capacity| {
            usize::from(capacity.workbench_slots)
        });
    let existing_workbenches = world
        .get::<WorkstationWorkbenchEntities>(workstation)
        .cloned();
    let workbench_entities = existing_workbenches.unwrap_or_else(|| {
        WorkstationWorkbenchEntities::new(
            (0..workbench_count)
                .map(|_| world.spawn_empty().id())
                .collect::<Vec<_>>(),
        )
    });
    world
        .entity_mut(workstation)
        .insert(workbench_entities.clone());

    for (slot, workbench_entity) in workbench_entities.iter().enumerate() {
        let state = explicit_workbenches.get(slot).cloned().unwrap_or_default();
        let mut workbench = world.entity_mut(workbench_entity);
        workbench.insert((
            WorkstationWorkbench,
            WorkstationWorkbenchOwner(workstation),
            WorkstationWorkbenchSlot(slot as u8),
            state.lifecycle,
            state.inventory,
            workstation_workbench_storage_access(),
        ));
        if let Some(assignment) = state.assignment {
            workbench.insert(assignment);
        } else {
            workbench.remove::<WorkstationWorkbenchAssignment>();
        }
        if let Some(process) = state.unattended_process {
            workbench.insert(process);
        } else {
            workbench.remove::<UnattendedRecipeProcess>();
        }
        if let Some(belongs_to) = belongs_to {
            workbench.insert(belongs_to);
        } else {
            workbench.remove::<BelongsToSettlement>();
        }
    }

    (buffer_entities, workbench_entities)
}
