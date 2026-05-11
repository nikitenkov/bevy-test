use serde::{Deserialize, Serialize};

use crate::gameplay::construction::catalog::WorkstationStationStockTarget;
use crate::prelude::*;
use strum::{Display, EnumIter, EnumString};

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
#[require(ActiveWorkstationWorkers)]
pub struct WorkstationCapacity {
    pub worker_slots: u8,
    pub workbench_slots: u8,
    pub input_buffer_capacity: u32,
    pub output_buffer_capacity: u32,
}

#[derive(
    Component, Debug, Default, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize,
)]
#[reflect(Component, Serialize, Deserialize)]
pub struct ActiveWorkstationWorkers(pub u8);

#[derive(Component, Debug, Clone, PartialEq, Eq, Reflect)]
#[reflect(Component)]
pub struct AllowedWorkstationRoutes(#[reflect(ignore)] Arc<[WorkstationRouteId]>);

impl AllowedWorkstationRoutes {
    pub fn new(routes: impl Into<Arc<[WorkstationRouteId]>>) -> Self {
        Self(routes.into())
    }

    pub fn contains(&self, route: &WorkstationRouteId) -> bool {
        self.0.contains(route)
    }

    pub fn iter(&self) -> impl Iterator<Item = &WorkstationRouteId> + '_ {
        self.0.iter()
    }
}

#[derive(Component, Debug, Default, Clone, PartialEq, Eq)]
pub struct WorkstationStationStockPolicy(Arc<[WorkstationStationStockTarget]>);

impl WorkstationStationStockPolicy {
    pub fn new(targets: impl Into<Arc<[WorkstationStationStockTarget]>>) -> Self {
        Self(targets.into())
    }

    pub fn iter(&self) -> impl Iterator<Item = &WorkstationStationStockTarget> + '_ {
        self.0.iter()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn target_amount(&self, resource: ResourceId) -> Option<u32> {
        self.iter()
            .find(|target| target.resource == resource)
            .map(|target| target.amount)
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct WorkstationBufferEntities {
    input: Entity,
    output: Entity,
}

impl WorkstationBufferEntities {
    pub const fn new(input: Entity, output: Entity) -> Self {
        Self { input, output }
    }

    pub const fn input(&self) -> Entity {
        self.input
    }

    pub const fn output(&self) -> Entity {
        self.output
    }

    pub fn snapshot(
        self,
        inventories: &Query<'_, '_, &'static Inventory>,
    ) -> Option<WorkstationBuffers> {
        Some(WorkstationBuffers::new(
            inventories.get(self.input).ok()?.clone(),
            inventories.get(self.output).ok()?.clone(),
        ))
    }
}

#[derive(SystemParam)]
pub struct WorkstationBufferQueries<'w, 's> {
    workstations: Query<'w, 's, &'static WorkstationBufferEntities>,
    inventories: Query<'w, 's, &'static Inventory>,
}

impl<'w, 's> WorkstationBufferQueries<'w, 's> {
    fn buffer_entities(&self, workstation: Entity) -> Option<WorkstationBufferEntities> {
        self.workstations.get(workstation).ok().copied()
    }

    pub fn station_stock_inventory(&self, workstation: Entity) -> Option<&Inventory> {
        let buffer_entities = self.buffer_entities(workstation)?;
        self.inventories.get(buffer_entities.input()).ok()
    }

    pub fn output_inventory(&self, workstation: Entity) -> Option<&Inventory> {
        let buffer_entities = self.buffer_entities(workstation)?;
        self.inventories.get(buffer_entities.output()).ok()
    }

    pub fn snapshot(&self, workstation: Entity) -> Option<WorkstationBuffers> {
        Some(WorkstationBuffers::new(
            self.station_stock_inventory(workstation)?.clone(),
            self.output_inventory(workstation)?.clone(),
        ))
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct WorkstationBufferOwner(pub Entity);

impl WorkstationBufferOwner {
    pub const fn workstation(self) -> Entity {
        self.0
    }
}

#[derive(
    Component, Debug, Default, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize,
)]
#[reflect(Component, Serialize, Deserialize)]
#[require(Inventory, StorageAccess = StorageAccess::CommittedDestination)]
pub struct WorkstationStationStock;

#[derive(
    Component, Debug, Default, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize,
)]
#[reflect(Component, Serialize, Deserialize)]
#[require(Inventory, StorageAccess = StorageAccess::Restricted)]
pub struct WorkstationOutputBuffer;

#[derive(Component, Debug, Clone, PartialEq, Eq, Reflect)]
#[reflect(Component)]
pub struct WorkstationWorkbenchEntities(#[reflect(ignore)] Arc<[Entity]>);

impl WorkstationWorkbenchEntities {
    pub fn new(workbenches: impl Into<Arc<[Entity]>>) -> Self {
        Self(workbenches.into())
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = Entity> + '_ {
        self.0.iter().copied()
    }

    pub fn as_slice(&self) -> &[Entity] {
        &self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct WorkstationWorkbenchOwner(pub Entity);

impl WorkstationWorkbenchOwner {
    pub const fn workstation(self) -> Entity {
        self.0
    }
}

#[derive(
    Component, Debug, Default, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize,
)]
#[reflect(Component, Serialize, Deserialize)]
pub struct WorkstationWorkbenchSlot(pub u8);

impl WorkstationWorkbenchSlot {
    pub const fn index(self) -> u8 {
        self.0
    }
}

#[derive(
    Component,
    Debug,
    Default,
    Clone,
    Copy,
    PartialEq,
    Eq,
    EnumIter,
    Display,
    EnumString,
    Reflect,
    Serialize,
    Deserialize,
)]
#[reflect(Component, Serialize, Deserialize)]
pub enum WorkstationWorkbenchLifecycle {
    #[default]
    #[strum(to_string = "Unassigned")]
    Unassigned,
    #[strum(to_string = "Awaiting Inputs")]
    AwaitingInputs,
    #[strum(to_string = "Ready")]
    Ready,
    #[strum(to_string = "In Progress")]
    #[strum(serialize = "InProgress")]
    InProgress,
    #[strum(to_string = "Passive Processing")]
    #[strum(serialize = "PassiveProcessing")]
    PassiveProcessing,
    #[strum(to_string = "Ready To Unload")]
    #[strum(serialize = "ReadyToUnload")]
    ReadyToUnload,
    #[strum(to_string = "Cleanup")]
    Cleanup,
}

impl WorkstationWorkbenchLifecycle {
    pub const fn is_unassigned(self) -> bool {
        matches!(self, Self::Unassigned)
    }

    pub const fn is_awaiting_inputs(self) -> bool {
        matches!(self, Self::AwaitingInputs)
    }

    pub const fn is_ready_for_attended_execution(self) -> bool {
        matches!(self, Self::Ready)
    }

    pub const fn is_in_progress(self) -> bool {
        matches!(self, Self::InProgress)
    }

    pub const fn is_passive_processing(self) -> bool {
        matches!(self, Self::PassiveProcessing)
    }

    pub const fn is_ready_to_unload(self) -> bool {
        matches!(self, Self::ReadyToUnload)
    }

    pub const fn is_cleanup(self) -> bool {
        matches!(self, Self::Cleanup)
    }

    pub const fn holds_runtime_process_state(self) -> bool {
        matches!(
            self,
            Self::InProgress | Self::PassiveProcessing | Self::ReadyToUnload
        )
    }

    pub const fn is_stale_work_order_state(self) -> bool {
        matches!(self, Self::AwaitingInputs | Self::Ready | Self::InProgress)
    }
}

#[derive(
    Component, Debug, Default, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize,
)]
#[reflect(Component, Serialize, Deserialize)]
#[require(
    Inventory,
    StorageAccess = StorageAccess::CommittedDestination,
    WorkstationWorkbenchLifecycle
)]
pub struct WorkstationWorkbench;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct WorkstationWorkbenchAssignment {
    pub recipe: RecipeId,
}

#[derive(
    Component, Debug, Default, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize,
)]
#[reflect(Component, Serialize, Deserialize)]
pub struct WorkstationWorkbenchCleanupRequested;

#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct UnattendedRecipeProcess {
    pub recipe: RecipeId,
    pub timer: GameTimer,
    pub expected_outputs: Arc<[ResourceAmount]>,
}

impl UnattendedRecipeProcess {
    pub fn new(
        recipe: RecipeId,
        timer: GameTimer,
        expected_outputs: impl Into<Arc<[ResourceAmount]>>,
    ) -> Self {
        Self {
            recipe,
            timer,
            expected_outputs: expected_outputs.into(),
        }
    }

    pub fn from_duration(
        recipe: RecipeId,
        duration: GameTimeDuration,
        expected_outputs: impl Into<Arc<[ResourceAmount]>>,
    ) -> Self {
        Self::new(recipe, GameTimer::new(duration), expected_outputs)
    }

    pub fn expected_outputs(&self) -> &[ResourceAmount] {
        &self.expected_outputs
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct WorkstationWorkbenchState {
    pub lifecycle: WorkstationWorkbenchLifecycle,
    pub assignment: Option<WorkstationWorkbenchAssignment>,
    pub inventory: Inventory,
    pub unattended_process: Option<UnattendedRecipeProcess>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WorkstationWorkbenchSnapshot {
    pub entity: Entity,
    pub slot: u8,
    pub lifecycle: WorkstationWorkbenchLifecycle,
    pub assignment: Option<WorkstationWorkbenchAssignment>,
    pub inventory: Inventory,
    pub unattended_process: Option<UnattendedRecipeProcess>,
}

impl WorkstationWorkbenchSnapshot {
    pub fn is_free_slot(&self) -> bool {
        self.lifecycle.is_unassigned()
            && self.assignment.is_none()
            && self.inventory.total_amount() == 0
            && self.unattended_process.is_none()
    }
}

#[derive(Component, Debug, Clone, PartialEq)]
pub struct InitialWorkstationWorkbenches(pub Arc<[WorkstationWorkbenchState]>);

impl InitialWorkstationWorkbenches {
    pub fn new(workbenches: impl Into<Arc<[WorkstationWorkbenchState]>>) -> Self {
        Self(workbenches.into())
    }

    pub fn workbenches(&self) -> &[WorkstationWorkbenchState] {
        &self.0
    }
}

pub fn workstation_workbench_storage_access() -> StorageAccess {
    authored_storage_access(storage_access_role_ids::WORKSTATION_WORKBENCH)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct WorkstationBuffers {
    input: Inventory,
    output: Inventory,
}

impl WorkstationBuffers {
    pub fn new(input: Inventory, output: Inventory) -> Self {
        Self { input, output }
    }

    pub const fn input(&self) -> &Inventory {
        &self.input
    }

    pub const fn input_mut(&mut self) -> &mut Inventory {
        &mut self.input
    }

    pub const fn output(&self) -> &Inventory {
        &self.output
    }

    pub const fn output_mut(&mut self) -> &mut Inventory {
        &mut self.output
    }
}

#[derive(Component, Debug, Clone, PartialEq)]
pub struct InitialWorkstationBuffers(pub WorkstationBuffers);

impl InitialWorkstationBuffers {
    pub const fn buffers(&self) -> &WorkstationBuffers {
        &self.0
    }
}

#[cfg(test)]
fn workstation_buffer_entities_in(
    world: &World,
    workstation: Entity,
) -> Option<WorkstationBufferEntities> {
    world.get::<WorkstationBufferEntities>(workstation).copied()
}

#[cfg(test)]
pub fn workstation_station_stock_inventory(
    world: &World,
    workstation: Entity,
) -> Option<&Inventory> {
    let buffer_entities = workstation_buffer_entities_in(world, workstation)?;
    world.get::<Inventory>(buffer_entities.input())
}

#[cfg(test)]
pub fn workstation_output_inventory(world: &World, workstation: Entity) -> Option<&Inventory> {
    let buffer_entities = workstation_buffer_entities_in(world, workstation)?;
    world.get::<Inventory>(buffer_entities.output())
}

#[cfg(test)]
pub fn workstation_buffers_snapshot(
    world: &World,
    workstation: Entity,
) -> Option<WorkstationBuffers> {
    Some(WorkstationBuffers::new(
        workstation_station_stock_inventory(world, workstation)?.clone(),
        workstation_output_inventory(world, workstation)?.clone(),
    ))
}

#[cfg(test)]
mod tests {

    use strum::IntoEnumIterator;

    use super::*;

    #[test]
    fn workstation_buffer_queries_read_snapshot_from_entities() {
        let mut world = World::new();
        let mut input = Inventory::default();
        input.add_stable(test_id("sticks"), 3);
        let mut output = Inventory::default();
        output.add_stable(test_id("stone"), 2);
        let input_entity = world.spawn((WorkstationStationStock, input.clone())).id();
        let output_entity = world.spawn((WorkstationOutputBuffer, output.clone())).id();
        let workstation = world
            .spawn(WorkstationBufferEntities::new(input_entity, output_entity))
            .id();
        let mut system_state = SystemState::<WorkstationBufferQueries>::new(&mut world);
        let queries = system_state.get(&mut world);

        assert_eq!(queries.station_stock_inventory(workstation), Some(&input));
        assert_eq!(queries.output_inventory(workstation), Some(&output));
        assert_eq!(
            queries.snapshot(workstation),
            Some(WorkstationBuffers::new(input, output))
        );
    }

    #[test]
    fn workstation_workbench_storage_access_role_is_committed_and_non_public() {
        let role = default_storage_access_policy_registry()
            .role(storage_access_role_ids::WORKSTATION_WORKBENCH);

        assert_eq!(role.label, "workstation workbench");
        assert_eq!(
            role.steady_state_access,
            StorageAccess::CommittedDestination
        );
        assert!(!role.steady_state_access.is_public_fetchable());
        assert_eq!(
            authored_storage_access(storage_access_role_ids::WORKSTATION_WORKBENCH),
            StorageAccess::CommittedDestination
        );
    }

    #[test]
    fn workstation_workbench_entities_preserve_order_and_length() {
        let mut world = World::new();
        let workbench_a = world.spawn_empty().id();
        let workbench_b = world.spawn_empty().id();
        let entities = WorkstationWorkbenchEntities::new(vec![workbench_a, workbench_b]);

        assert_eq!(entities.as_slice(), &[workbench_a, workbench_b]);
        assert_eq!(
            entities.iter().collect::<Vec<_>>(),
            vec![workbench_a, workbench_b]
        );
        assert_eq!(entities.len(), 2);
        assert!(!entities.is_empty());
    }

    #[test]
    fn workstation_workbench_lifecycle_covers_expected_runtime_states() {
        let states = WorkstationWorkbenchLifecycle::iter().collect::<Vec<_>>();

        assert_eq!(
            states,
            vec![
                WorkstationWorkbenchLifecycle::Unassigned,
                WorkstationWorkbenchLifecycle::AwaitingInputs,
                WorkstationWorkbenchLifecycle::Ready,
                WorkstationWorkbenchLifecycle::InProgress,
                WorkstationWorkbenchLifecycle::PassiveProcessing,
                WorkstationWorkbenchLifecycle::ReadyToUnload,
                WorkstationWorkbenchLifecycle::Cleanup,
            ]
        );
    }

    #[test]
    fn workstation_workbench_lifecycle_helpers_distinguish_unattended_states() {
        assert!(WorkstationWorkbenchLifecycle::PassiveProcessing.is_passive_processing());
        assert!(WorkstationWorkbenchLifecycle::ReadyToUnload.is_ready_to_unload());
        assert!(WorkstationWorkbenchLifecycle::PassiveProcessing.holds_runtime_process_state());
        assert!(WorkstationWorkbenchLifecycle::ReadyToUnload.holds_runtime_process_state());
        assert!(
            !WorkstationWorkbenchLifecycle::PassiveProcessing.is_ready_for_attended_execution()
        );
        assert!(!WorkstationWorkbenchLifecycle::ReadyToUnload.is_stale_work_order_state());
    }

    #[test]
    fn workstation_snapshot_free_slot_helper_rejects_unattended_states() {
        for lifecycle in [
            WorkstationWorkbenchLifecycle::PassiveProcessing,
            WorkstationWorkbenchLifecycle::ReadyToUnload,
        ] {
            let snapshot = WorkstationWorkbenchSnapshot {
                entity: Entity::from_raw_u32(1).unwrap(),
                slot: 0,
                lifecycle,
                assignment: Some(WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::DRY_FISH,
                }),
                inventory: Inventory::default(),
                unattended_process: None,
            };

            assert!(
                !snapshot.is_free_slot(),
                "{lifecycle:?} should not be a free slot"
            );
        }
    }

    #[test]
    fn unattended_recipe_process_preserves_timer_and_expected_outputs() {
        let process = UnattendedRecipeProcess::from_duration(
            crate::gameplay::crafting::DRY_FISH,
            GameTimeDuration::from_hours(6),
            vec![ResourceAmount::new(test_id("dried_fish"), 1)],
        );

        assert_eq!(process.clone(), process);
        assert_eq!(process.timer.required(), GameTimeDuration::from_hours(6));
        assert_eq!(
            process.expected_outputs().to_vec(),
            vec![ResourceAmount::new(test_id("dried_fish"), 1)]
        );
        assert!(format!("{process:?}").contains("UnattendedRecipeProcess"));
    }
}
