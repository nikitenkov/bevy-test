use super::super::*;
use bevy::ecs::system::RunSystemOnce;

mod lifecycle;
use self::lifecycle::reconcile_workstation_buffer_lifecycles;

#[derive(Resource, Default)]
struct WorkstationBufferReconciliationGuard;

#[derive(Clone, Copy)]
struct WorkstationBufferObserverDescriptor {
    register_app: fn(&mut App),
    #[cfg(test)]
    component_name: &'static str,
    #[cfg(test)]
    register_world: fn(&mut World),
}

impl WorkstationBufferObserverDescriptor {
    const fn new<T: Component>(_component_name: &'static str) -> Self {
        Self {
            register_app: register_workstation_buffer_reconciliation_observer_pair_for_app::<T>,
            #[cfg(test)]
            component_name: _component_name,
            #[cfg(test)]
            register_world: register_workstation_buffer_reconciliation_observer_pair_for_world::<T>,
        }
    }
}

const WORKSTATION_BUFFER_OBSERVER_DESCRIPTORS: &[WorkstationBufferObserverDescriptor] = &[
    WorkstationBufferObserverDescriptor::new::<WorkstationCapacity>("WorkstationCapacity"),
    WorkstationBufferObserverDescriptor::new::<InitialWorkstationBuffers>(
        "InitialWorkstationBuffers",
    ),
    WorkstationBufferObserverDescriptor::new::<InitialWorkstationWorkbenches>(
        "InitialWorkstationWorkbenches",
    ),
    WorkstationBufferObserverDescriptor::new::<BelongsToSettlement>("BelongsToSettlement"),
    WorkstationBufferObserverDescriptor::new::<WorkstationBufferEntities>(
        "WorkstationBufferEntities",
    ),
    WorkstationBufferObserverDescriptor::new::<WorkstationWorkbenchEntities>(
        "WorkstationWorkbenchEntities",
    ),
    WorkstationBufferObserverDescriptor::new::<WorkstationBufferOwner>("WorkstationBufferOwner"),
    WorkstationBufferObserverDescriptor::new::<WorkstationWorkbenchOwner>(
        "WorkstationWorkbenchOwner",
    ),
    WorkstationBufferObserverDescriptor::new::<WorkstationWorkbenchSlot>(
        "WorkstationWorkbenchSlot",
    ),
    WorkstationBufferObserverDescriptor::new::<WorkstationStationStock>("WorkstationStationStock"),
    WorkstationBufferObserverDescriptor::new::<WorkstationWorkbench>("WorkstationWorkbench"),
    WorkstationBufferObserverDescriptor::new::<WorkstationOutputBuffer>("WorkstationOutputBuffer"),
];

pub struct ConstructionWorkstationBufferRuntimePlugin;

impl Plugin for ConstructionWorkstationBufferRuntimePlugin {
    fn build(&self, app: &mut App) {
        register_workstation_buffer_reconciliation_observers(app);
    }
}

fn register_workstation_buffer_reconciliation_observer_pair_for_app<T: Component>(app: &mut App) {
    app.add_observer(queue_workstation_buffer_reconciliation_on_insert::<T>)
        .add_observer(queue_workstation_buffer_reconciliation_on_remove::<T>);
}

#[cfg(test)]
fn register_workstation_buffer_reconciliation_observer_pair_for_world<T: Component>(
    world: &mut World,
) {
    world.add_observer(queue_workstation_buffer_reconciliation_on_insert::<T>);
    world.add_observer(queue_workstation_buffer_reconciliation_on_remove::<T>);
}

fn with_workstation_buffer_observer_descriptors(
    mut apply: impl FnMut(WorkstationBufferObserverDescriptor),
) {
    for descriptor in WORKSTATION_BUFFER_OBSERVER_DESCRIPTORS.iter().copied() {
        apply(descriptor);
    }
}

fn register_workstation_buffer_reconciliation_observers(app: &mut App) {
    with_workstation_buffer_observer_descriptors(|descriptor| (descriptor.register_app)(app));
}

#[cfg(test)]
pub fn register_workstation_buffer_runtime_for_test(world: &mut World) {
    with_workstation_buffer_observer_descriptors(|descriptor| (descriptor.register_world)(world));
}

fn queue_workstation_buffer_reconciliation_on_insert<T: Component>(
    _trigger: On<Insert, T>,
    mut commands: Commands,
) {
    queue_workstation_buffer_reconciliation(&mut commands);
}

fn queue_workstation_buffer_reconciliation_on_remove<T: Component>(
    _trigger: On<Remove, T>,
    mut commands: Commands,
) {
    queue_workstation_buffer_reconciliation(&mut commands);
}

fn queue_workstation_buffer_reconciliation(commands: &mut Commands) {
    commands.queue(|world: &mut World| {
        if world.contains_resource::<WorkstationBufferReconciliationGuard>() {
            return;
        }
        world.insert_resource(WorkstationBufferReconciliationGuard);
        world
            .run_system_once(reconcile_workstation_buffer_lifecycles)
            .expect("workstation buffer reconciliation should run");
        world.remove_resource::<WorkstationBufferReconciliationGuard>();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workstation_buffer_observer_registration_covers_expected_components() {
        let observed_components = WORKSTATION_BUFFER_OBSERVER_DESCRIPTORS
            .iter()
            .map(|descriptor| descriptor.component_name)
            .collect::<Vec<_>>();

        assert_eq!(
            observed_components,
            vec![
                "WorkstationCapacity",
                "InitialWorkstationBuffers",
                "InitialWorkstationWorkbenches",
                "BelongsToSettlement",
                "WorkstationBufferEntities",
                "WorkstationWorkbenchEntities",
                "WorkstationBufferOwner",
                "WorkstationWorkbenchOwner",
                "WorkstationWorkbenchSlot",
                "WorkstationStationStock",
                "WorkstationWorkbench",
                "WorkstationOutputBuffer",
            ]
        );
    }
}
