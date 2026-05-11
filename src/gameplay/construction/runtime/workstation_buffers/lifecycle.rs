use super::super::*;
use crate::gameplay::cleanup::{queue_remove_bundle_if_present, queue_try_despawn_all};
use crate::gameplay::construction::workstation::UnattendedRecipeProcess;
use crate::gameplay::economy::{authored_storage_access, storage_access_role_ids};

pub type WorkstationBufferLifecycleQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Option<&'static BelongsToSettlement>,
        Option<&'static InitialWorkstationBuffers>,
        Option<&'static WorkstationBufferEntities>,
        Has<WorkstationCapacity>,
    ),
    With<Building>,
>;
pub type WorkstationBufferStateQuery<'w, 's> = Query<
    'w,
    's,
    (
        Option<&'static WorkstationBufferOwner>,
        Has<WorkstationStationStock>,
        Has<WorkstationOutputBuffer>,
    ),
>;
pub type LiveWorkstationBufferQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static WorkstationBufferOwner,
        Has<WorkstationStationStock>,
        Has<WorkstationOutputBuffer>,
    ),
    Or<(With<WorkstationStationStock>, With<WorkstationOutputBuffer>)>,
>;
pub type WorkstationBufferReferenceQuery<'w, 's> =
    Query<'w, 's, Option<&'static WorkstationBufferEntities>>;
pub type ManualWorkstationBufferMirrorQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static WorkstationBufferEntities,
        Option<&'static BelongsToSettlement>,
    ),
    Without<Building>,
>;
pub type WorkstationWorkbenchLifecycleQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Option<&'static BelongsToSettlement>,
        Option<&'static WorkstationCapacity>,
        Option<&'static InitialWorkstationWorkbenches>,
        Option<&'static WorkstationWorkbenchEntities>,
    ),
    With<Building>,
>;
pub type WorkstationWorkbenchStateQuery<'w, 's> = Query<
    'w,
    's,
    (
        Option<&'static WorkstationWorkbenchOwner>,
        Option<&'static WorkstationWorkbenchSlot>,
        Has<WorkstationWorkbench>,
    ),
>;
pub type LiveWorkstationWorkbenchQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static WorkstationWorkbenchOwner,
        &'static WorkstationWorkbenchSlot,
    ),
    With<WorkstationWorkbench>,
>;
pub type WorkstationWorkbenchReferenceQuery<'w, 's> =
    Query<'w, 's, Option<&'static WorkstationWorkbenchEntities>>;
pub type ManualWorkstationWorkbenchMirrorQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static WorkstationWorkbenchEntities,
        Option<&'static BelongsToSettlement>,
    ),
    Without<Building>,
>;

#[derive(SystemParam)]
pub struct WorkstationBufferLifecycleInputs<'w, 's> {
    workstations: WorkstationBufferLifecycleQuery<'w, 's>,
    buffer_states: WorkstationBufferStateQuery<'w, 's>,
    live_buffers: LiveWorkstationBufferQuery<'w, 's>,
    owners: WorkstationBufferReferenceQuery<'w, 's>,
    manual_owners: ManualWorkstationBufferMirrorQuery<'w, 's>,
}

#[derive(SystemParam)]
pub struct WorkstationWorkbenchLifecycleInputs<'w, 's> {
    workstations: WorkstationWorkbenchLifecycleQuery<'w, 's>,
    workbench_states: WorkstationWorkbenchStateQuery<'w, 's>,
    live_workbenches: LiveWorkstationWorkbenchQuery<'w, 's>,
    owners: WorkstationWorkbenchReferenceQuery<'w, 's>,
    manual_owners: ManualWorkstationWorkbenchMirrorQuery<'w, 's>,
}

pub fn reconcile_workstation_buffer_lifecycles(
    mut commands: Commands,
    buffers: WorkstationBufferLifecycleInputs,
    workbenches: WorkstationWorkbenchLifecycleInputs,
) {
    let lifecycles = buffers
        .workstations
        .iter()
        .map(|lifecycle| WorkstationBufferLifecycle::from_query(lifecycle, &buffers.buffer_states))
        .collect::<Vec<_>>();
    for lifecycle in lifecycles {
        lifecycle.reconcile(&mut commands);
    }

    mirror_manual_workstation_buffer_membership(&mut commands, &buffers.manual_owners);
    cleanup_orphaned_workstation_buffers(&mut commands, &buffers.live_buffers, &buffers.owners);

    let workbench_lifecycles = workbenches
        .workstations
        .iter()
        .map(|lifecycle| {
            WorkstationWorkbenchLifecycle::from_query(lifecycle, &workbenches.workbench_states)
        })
        .collect::<Vec<_>>();
    for lifecycle in workbench_lifecycles {
        lifecycle.reconcile(&mut commands);
    }

    mirror_manual_workstation_workbench_membership(&mut commands, &workbenches.manual_owners);
    cleanup_orphaned_workstation_workbenches(
        &mut commands,
        &workbenches.live_workbenches,
        &workbenches.owners,
    );
}

// Construction runtime is the only live authority for workstation buffer entities.
// Callers should mutate workstation capabilities or pending initial payloads and let this
// reconciler create, reuse, or tear down the buffer pair.
fn sync_workstation_buffer_lifecycle(
    commands: &mut Commands,
    workstation: Entity,
    belongs_to: Option<BelongsToSettlement>,
    existing: Option<WorkstationBufferEntities>,
    pending_buffers: Option<&WorkstationBuffers>,
) {
    let (buffer_entities, created_buffers) =
        ensure_workstation_buffer_entities(commands, workstation, existing, pending_buffers);

    configure_workstation_buffer(
        commands,
        buffer_entities.input(),
        pending_buffers.map(WorkstationBuffers::input),
        workstation_station_stock_bundle(workstation),
    );
    configure_workstation_buffer(
        commands,
        buffer_entities.output(),
        pending_buffers.map(WorkstationBuffers::output),
        workstation_output_buffer_bundle(workstation),
    );
    mirror_workstation_buffer_membership(commands, buffer_entities, belongs_to);

    if created_buffers {
        commands.entity(workstation).insert(buffer_entities);
    }
    if pending_buffers.is_some() {
        queue_remove_bundle_if_present::<InitialWorkstationBuffers>(commands, workstation);
    }
}

#[derive(Clone)]
struct WorkstationBufferLifecycle {
    workstation: Entity,
    has_workstation_capacity: bool,
    belongs_to: Option<BelongsToSettlement>,
    existing: Option<WorkstationBufferEntities>,
    stale_recorded_buffers: Option<WorkstationBufferEntities>,
    pending_buffers: Option<WorkstationBuffers>,
}

impl WorkstationBufferLifecycle {
    fn from_query(
        (workstation, belongs_to, initial_buffers, buffer_entities, has_workstation_capacity): (
            Entity,
            Option<&BelongsToSettlement>,
            Option<&InitialWorkstationBuffers>,
            Option<&WorkstationBufferEntities>,
            bool,
        ),
        buffer_states: &WorkstationBufferStateQuery<'_, '_>,
    ) -> Self {
        let recorded_buffers = buffer_entities.copied();
        let existing = recorded_buffers.filter(|buffers| {
            recorded_workstation_buffers_are_valid(workstation, *buffers, buffer_states)
        });
        let stale_recorded_buffers = recorded_buffers.filter(|buffers| Some(*buffers) != existing);

        Self {
            workstation,
            has_workstation_capacity,
            belongs_to: belongs_to.copied(),
            existing,
            stale_recorded_buffers,
            pending_buffers: initial_buffers.map(|buffers| buffers.buffers().clone()),
        }
    }

    fn reconcile(self, commands: &mut Commands) {
        if self.has_workstation_capacity {
            if let Some(stale_recorded_buffers) = self.stale_recorded_buffers {
                queue_try_despawn_all(
                    commands,
                    [
                        stale_recorded_buffers.input(),
                        stale_recorded_buffers.output(),
                    ],
                );
            }
            sync_workstation_buffer_lifecycle(
                commands,
                self.workstation,
                self.belongs_to,
                self.existing,
                self.pending_buffers.as_ref(),
            );
            return;
        }

        if self.recorded_buffers().is_some() {
            cleanup_workstation_buffer_lifecycle(
                commands,
                self.workstation,
                self.recorded_buffers(),
            );
        }
    }

    fn recorded_buffers(&self) -> Option<WorkstationBufferEntities> {
        self.existing.or(self.stale_recorded_buffers)
    }
}

#[derive(Clone)]
struct WorkstationWorkbenchLifecycle {
    workstation: Entity,
    capacity: Option<WorkstationCapacity>,
    belongs_to: Option<BelongsToSettlement>,
    existing: Option<WorkstationWorkbenchEntities>,
    stale_recorded_workbenches: Option<WorkstationWorkbenchEntities>,
    pending_workbenches: Option<Arc<[WorkstationWorkbenchState]>>,
}

impl WorkstationWorkbenchLifecycle {
    fn from_query(
        (workstation, belongs_to, capacity, initial_workbenches, workbench_entities): (
            Entity,
            Option<&BelongsToSettlement>,
            Option<&WorkstationCapacity>,
            Option<&InitialWorkstationWorkbenches>,
            Option<&WorkstationWorkbenchEntities>,
        ),
        workbench_states: &WorkstationWorkbenchStateQuery<'_, '_>,
    ) -> Self {
        let recorded_workbenches = workbench_entities.cloned();
        let existing = recorded_workbenches.clone().filter(|workbenches| {
            recorded_workstation_workbenches_are_valid(
                workstation,
                capacity,
                workbenches,
                workbench_states,
            )
        });
        let stale_recorded_workbenches =
            recorded_workbenches.filter(|workbenches| Some(workbenches) != existing.as_ref());

        Self {
            workstation,
            capacity: capacity.copied(),
            belongs_to: belongs_to.copied(),
            existing,
            stale_recorded_workbenches,
            pending_workbenches: initial_workbenches.map(|workbenches| workbenches.0.clone()),
        }
    }

    fn reconcile(self, commands: &mut Commands) {
        if let Some(capacity) = self.capacity {
            if let Some(stale_recorded_workbenches) = &self.stale_recorded_workbenches {
                queue_try_despawn_all(
                    commands,
                    stale_recorded_workbenches.iter().collect::<Vec<_>>(),
                );
            }
            sync_workstation_workbench_lifecycle(
                commands,
                self.workstation,
                capacity,
                self.belongs_to,
                self.existing.clone(),
                self.pending_workbenches.as_deref(),
            );
            return;
        }

        if self.recorded_workbenches().is_some() {
            cleanup_workstation_workbench_lifecycle(
                commands,
                self.workstation,
                self.recorded_workbenches(),
            );
        }
    }

    fn recorded_workbenches(&self) -> Option<WorkstationWorkbenchEntities> {
        self.existing
            .clone()
            .or(self.stale_recorded_workbenches.clone())
    }
}

fn recorded_workstation_buffers_are_valid(
    workstation: Entity,
    buffer_entities: WorkstationBufferEntities,
    buffer_states: &WorkstationBufferStateQuery<'_, '_>,
) -> bool {
    if buffer_entities.input() == buffer_entities.output() {
        return false;
    }

    recorded_workstation_buffer_slot_is_valid(
        workstation,
        buffer_entities.input(),
        true,
        buffer_states,
    ) && recorded_workstation_buffer_slot_is_valid(
        workstation,
        buffer_entities.output(),
        false,
        buffer_states,
    )
}

fn recorded_workstation_buffer_slot_is_valid(
    workstation: Entity,
    buffer_entity: Entity,
    is_input_slot: bool,
    buffer_states: &WorkstationBufferStateQuery<'_, '_>,
) -> bool {
    let Ok((owner, has_input_marker, has_output_marker)) = buffer_states.get(buffer_entity) else {
        return false;
    };
    if owner.map(|owner| owner.workstation()) != Some(workstation) {
        return false;
    }

    matches!(
        (is_input_slot, has_input_marker, has_output_marker),
        (true, true, false) | (false, false, true)
    )
}

fn sync_workstation_workbench_lifecycle(
    commands: &mut Commands,
    workstation: Entity,
    capacity: WorkstationCapacity,
    belongs_to: Option<BelongsToSettlement>,
    existing: Option<WorkstationWorkbenchEntities>,
    pending_workbenches: Option<&[WorkstationWorkbenchState]>,
) {
    let (workbench_entities, created_workbenches) =
        ensure_workstation_workbench_entities(commands, capacity, existing);

    for (slot, workbench_entity) in workbench_entities.iter().enumerate() {
        configure_workstation_workbench_structure(
            commands,
            workbench_entity,
            workstation,
            slot as u8,
        );
        if created_workbenches || pending_workbenches.is_some() {
            configure_workstation_workbench_state(
                commands,
                workbench_entity,
                pending_workbench_state(pending_workbenches, slot),
            );
        }
    }
    mirror_workstation_workbench_membership(commands, &workbench_entities, belongs_to);

    if created_workbenches {
        commands.entity(workstation).insert(workbench_entities);
    }
    if pending_workbenches.is_some() {
        queue_remove_bundle_if_present::<InitialWorkstationWorkbenches>(commands, workstation);
    }
}

fn recorded_workstation_workbenches_are_valid(
    workstation: Entity,
    capacity: Option<&WorkstationCapacity>,
    workbench_entities: &WorkstationWorkbenchEntities,
    workbench_states: &WorkstationWorkbenchStateQuery<'_, '_>,
) -> bool {
    let Some(capacity) = capacity else {
        return false;
    };
    if workbench_entities.len() != usize::from(capacity.workbench_slots) {
        return false;
    }

    let mut seen = HashSet::with_capacity(workbench_entities.len());
    workbench_entities
        .iter()
        .enumerate()
        .all(|(slot, workbench_entity)| {
            seen.insert(workbench_entity)
                && recorded_workstation_workbench_slot_is_valid(
                    workstation,
                    workbench_entity,
                    slot as u8,
                    workbench_states,
                )
        })
}

fn recorded_workstation_workbench_slot_is_valid(
    workstation: Entity,
    workbench_entity: Entity,
    expected_slot: u8,
    workbench_states: &WorkstationWorkbenchStateQuery<'_, '_>,
) -> bool {
    let Ok((owner, slot, has_workbench_marker)) = workbench_states.get(workbench_entity) else {
        return false;
    };

    has_workbench_marker
        && owner.map(|owner| owner.workstation()) == Some(workstation)
        && slot.map(|slot| slot.index()) == Some(expected_slot)
}

fn cleanup_workstation_buffer_lifecycle(
    commands: &mut Commands,
    workstation: Entity,
    existing: Option<WorkstationBufferEntities>,
) {
    if let Some(existing) = existing {
        queue_try_despawn_all(commands, [existing.input(), existing.output()]);
    }
    queue_remove_bundle_if_present::<(WorkstationBufferEntities, InitialWorkstationBuffers)>(
        commands,
        workstation,
    );
}

fn cleanup_workstation_workbench_lifecycle(
    commands: &mut Commands,
    workstation: Entity,
    existing: Option<WorkstationWorkbenchEntities>,
) {
    if let Some(existing) = &existing {
        queue_try_despawn_all(commands, existing.iter().collect::<Vec<_>>());
    }
    queue_remove_bundle_if_present::<(WorkstationWorkbenchEntities, InitialWorkstationWorkbenches)>(
        commands,
        workstation,
    );
}

fn mirror_manual_workstation_buffer_membership(
    commands: &mut Commands,
    manual_owners: &ManualWorkstationBufferMirrorQuery<'_, '_>,
) {
    let manual_buffers = manual_owners
        .iter()
        .map(|(buffer_entities, belongs_to)| (*buffer_entities, belongs_to.copied()))
        .collect::<Vec<_>>();

    for (buffer_entities, belongs_to) in manual_buffers {
        mirror_workstation_buffer_membership(commands, buffer_entities, belongs_to);
    }
}

fn mirror_manual_workstation_workbench_membership(
    commands: &mut Commands,
    manual_owners: &ManualWorkstationWorkbenchMirrorQuery<'_, '_>,
) {
    let manual_workbenches = manual_owners
        .iter()
        .map(|(workbench_entities, belongs_to)| (workbench_entities.clone(), belongs_to.copied()))
        .collect::<Vec<_>>();

    for (workbench_entities, belongs_to) in manual_workbenches {
        mirror_workstation_workbench_membership(commands, &workbench_entities, belongs_to);
    }
}

fn cleanup_orphaned_workstation_buffers(
    commands: &mut Commands,
    live_buffers: &LiveWorkstationBufferQuery<'_, '_>,
    owners: &WorkstationBufferReferenceQuery<'_, '_>,
) {
    let buffers = live_buffers
        .iter()
        .map(
            |(entity, owner, has_input_marker, has_output_marker)| OrphanableWorkstationBuffer {
                entity,
                owner: owner.workstation(),
                has_input_marker,
                has_output_marker,
            },
        )
        .collect::<Vec<_>>();

    for buffer in buffers {
        if !buffer.matches_owner_record(owners) {
            queue_try_despawn_all(commands, [buffer.entity]);
        }
    }
}

fn cleanup_orphaned_workstation_workbenches(
    commands: &mut Commands,
    live_workbenches: &LiveWorkstationWorkbenchQuery<'_, '_>,
    owners: &WorkstationWorkbenchReferenceQuery<'_, '_>,
) {
    let workbenches = live_workbenches
        .iter()
        .map(|(entity, owner, slot)| OrphanableWorkstationWorkbench {
            entity,
            owner: owner.workstation(),
            slot: slot.index(),
        })
        .collect::<Vec<_>>();

    for workbench in workbenches {
        if !workbench.matches_owner_record(owners) {
            queue_try_despawn_all(commands, [workbench.entity]);
        }
    }
}

#[derive(Clone, Copy)]
struct OrphanableWorkstationBuffer {
    entity: Entity,
    owner: Entity,
    has_input_marker: bool,
    has_output_marker: bool,
}

impl OrphanableWorkstationBuffer {
    fn matches_owner_record(self, owners: &WorkstationBufferReferenceQuery<'_, '_>) -> bool {
        if self.has_input_marker == self.has_output_marker {
            return false;
        }

        let Ok(recorded_buffers) = owners.get(self.owner) else {
            return false;
        };
        let Some(recorded_buffers) = recorded_buffers else {
            return false;
        };

        if self.has_input_marker {
            recorded_buffers.input() == self.entity
        } else {
            recorded_buffers.output() == self.entity
        }
    }
}

#[derive(Clone, Copy)]
struct OrphanableWorkstationWorkbench {
    entity: Entity,
    owner: Entity,
    slot: u8,
}

impl OrphanableWorkstationWorkbench {
    fn matches_owner_record(self, owners: &WorkstationWorkbenchReferenceQuery<'_, '_>) -> bool {
        let Ok(recorded_workbenches) = owners.get(self.owner) else {
            return false;
        };
        let Some(recorded_workbenches) = recorded_workbenches else {
            return false;
        };

        recorded_workbenches
            .as_slice()
            .get(self.slot as usize)
            .copied()
            == Some(self.entity)
    }
}

fn ensure_workstation_buffer_entities(
    commands: &mut Commands,
    workstation: Entity,
    existing: Option<WorkstationBufferEntities>,
    pending_buffers: Option<&WorkstationBuffers>,
) -> (WorkstationBufferEntities, bool) {
    if let Some(existing) = existing {
        return (existing, false);
    }

    (
        WorkstationBufferEntities::new(
            spawn_workstation_buffer(
                commands,
                pending_buffer_inventory(pending_buffers, WorkstationBuffers::input),
                workstation_station_stock_bundle(workstation),
            ),
            spawn_workstation_buffer(
                commands,
                pending_buffer_inventory(pending_buffers, WorkstationBuffers::output),
                workstation_output_buffer_bundle(workstation),
            ),
        ),
        true,
    )
}

fn configure_workstation_buffer<B: Bundle>(
    commands: &mut Commands,
    buffer_entity: Entity,
    inventory: Option<&Inventory>,
    buffer_bundle: B,
) {
    let mut buffer = commands.entity(buffer_entity);
    buffer.insert(buffer_bundle);
    if let Some(inventory) = inventory {
        buffer.insert(inventory.clone());
    }
}

fn mirror_workstation_buffer_membership(
    commands: &mut Commands,
    buffer_entities: WorkstationBufferEntities,
    belongs_to: Option<BelongsToSettlement>,
) {
    // Settlement membership is only a mirror of the owning workstation. The
    // workstation lifecycle above owns buffer existence; `try_remove` is used
    // because buffers may not carry membership if the workstation never joined a settlement.
    if let Some(belongs_to) = belongs_to {
        commands.entity(buffer_entities.input()).insert(belongs_to);
        commands.entity(buffer_entities.output()).insert(belongs_to);
    } else {
        commands
            .entity(buffer_entities.input())
            .try_remove::<BelongsToSettlement>();
        commands
            .entity(buffer_entities.output())
            .try_remove::<BelongsToSettlement>();
    }
}

fn pending_buffer_inventory(
    pending_buffers: Option<&WorkstationBuffers>,
    buffer_inventory: fn(&WorkstationBuffers) -> &Inventory,
) -> Inventory {
    pending_buffers.map_or_else(Inventory::default, |buffers| {
        buffer_inventory(buffers).clone()
    })
}

fn pending_workbench_state(
    pending_workbenches: Option<&[WorkstationWorkbenchState]>,
    slot: usize,
) -> WorkstationWorkbenchState {
    pending_workbenches
        .and_then(|workbenches| workbenches.get(slot))
        .cloned()
        .unwrap_or_default()
}

fn workstation_station_stock_bundle(workstation: Entity) -> impl Bundle {
    (
        WorkstationStationStock,
        WorkstationBufferOwner(workstation),
        authored_storage_access(storage_access_role_ids::WORKSTATION_INPUT_BUFFER),
    )
}

fn workstation_output_buffer_bundle(workstation: Entity) -> impl Bundle {
    (
        WorkstationOutputBuffer,
        WorkstationBufferOwner(workstation),
        authored_storage_access(storage_access_role_ids::WORKSTATION_OUTPUT_BUFFER),
    )
}

fn spawn_workstation_buffer<B: Bundle>(
    commands: &mut Commands,
    inventory: Inventory,
    buffer_bundle: B,
) -> Entity {
    commands.spawn((buffer_bundle, inventory)).id()
}

fn ensure_workstation_workbench_entities(
    commands: &mut Commands,
    capacity: WorkstationCapacity,
    existing: Option<WorkstationWorkbenchEntities>,
) -> (WorkstationWorkbenchEntities, bool) {
    if let Some(existing) = existing {
        return (existing, false);
    }

    (
        WorkstationWorkbenchEntities::new(
            (0..capacity.workbench_slots)
                .map(|_| commands.spawn_empty().id())
                .collect::<Vec<_>>(),
        ),
        true,
    )
}

fn configure_workstation_workbench_structure(
    commands: &mut Commands,
    workbench_entity: Entity,
    workstation: Entity,
    slot: u8,
) {
    commands.entity(workbench_entity).insert((
        WorkstationWorkbench,
        WorkstationWorkbenchOwner(workstation),
        WorkstationWorkbenchSlot(slot),
        workstation_workbench_storage_access(),
    ));
}

fn configure_workstation_workbench_state(
    commands: &mut Commands,
    workbench_entity: Entity,
    state: WorkstationWorkbenchState,
) {
    let mut workbench = commands.entity(workbench_entity);
    workbench.insert((state.lifecycle, state.inventory));
    if let Some(assignment) = state.assignment {
        workbench.insert(assignment);
    } else {
        workbench.try_remove::<WorkstationWorkbenchAssignment>();
    }
    if let Some(process) = state.unattended_process {
        workbench.insert(process);
    } else {
        workbench.try_remove::<UnattendedRecipeProcess>();
    }
}

fn mirror_workstation_workbench_membership(
    commands: &mut Commands,
    workbench_entities: &WorkstationWorkbenchEntities,
    belongs_to: Option<BelongsToSettlement>,
) {
    for workbench_entity in workbench_entities.iter() {
        if let Some(belongs_to) = belongs_to {
            commands.entity(workbench_entity).insert(belongs_to);
        } else {
            commands
                .entity(workbench_entity)
                .try_remove::<BelongsToSettlement>();
        }
    }
}
