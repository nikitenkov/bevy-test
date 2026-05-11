use super::{
    AllowedWorkstationRoutes, UnattendedRecipeProcess, WorkstationBufferQueries,
    WorkstationCapacity, WorkstationWorkbenchAssignment, WorkstationWorkbenchEntities,
    WorkstationWorkbenchLifecycle, WorkstationWorkbenchSlot, WorkstationWorkbenchSnapshot,
};
use crate::prelude::*;

#[derive(SystemParam)]
pub struct WorkstationWorkbenchQueries<'w, 's> {
    workstations: Query<'w, 's, &'static WorkstationWorkbenchEntities>,
    inventories: Query<'w, 's, &'static Inventory>,
    workbench_slots: Query<'w, 's, &'static WorkstationWorkbenchSlot>,
    workbench_lifecycles: Query<'w, 's, &'static WorkstationWorkbenchLifecycle>,
    workbench_assignments: Query<'w, 's, &'static WorkstationWorkbenchAssignment>,
    workbench_unattended_processes: Query<'w, 's, &'static UnattendedRecipeProcess>,
}

impl<'w, 's> WorkstationWorkbenchQueries<'w, 's> {
    pub fn entities(&self, workstation: Entity) -> Option<&WorkstationWorkbenchEntities> {
        self.workstations.get(workstation).ok()
    }

    pub fn count(&self, workstation: Entity) -> Option<usize> {
        Some(self.entities(workstation)?.len())
    }

    pub fn inventory(&self, workbench: Entity) -> Option<&Inventory> {
        self.inventories.get(workbench).ok()
    }

    pub fn unattended_process(&self, workbench: Entity) -> Option<&UnattendedRecipeProcess> {
        self.workbench_unattended_processes.get(workbench).ok()
    }

    pub fn snapshot(&self, workbench: Entity) -> Option<WorkstationWorkbenchSnapshot> {
        Some(WorkstationWorkbenchSnapshot {
            entity: workbench,
            slot: self.workbench_slots.get(workbench).ok()?.index(),
            lifecycle: *self.workbench_lifecycles.get(workbench).ok()?,
            assignment: self.workbench_assignments.get(workbench).ok().copied(),
            inventory: self.inventories.get(workbench).ok()?.clone(),
            unattended_process: self
                .workbench_unattended_processes
                .get(workbench)
                .ok()
                .cloned(),
        })
    }

    pub fn snapshots(&self, workstation: Entity) -> Option<Vec<WorkstationWorkbenchSnapshot>> {
        let mut snapshots = self
            .entities(workstation)?
            .iter()
            .map(|workbench| self.snapshot(workbench))
            .collect::<Option<Vec<_>>>()?;
        snapshots.sort_by_key(|workbench| (workbench.slot, workbench.entity.index()));
        Some(snapshots)
    }

    pub fn workbench_total_amount(&self, workbench: Entity) -> Option<u32> {
        Some(self.inventory(workbench)?.total_amount())
    }

    pub fn workbench_resource_amount(
        &self,
        workbench: Entity,
        resource: ResourceId,
    ) -> Option<u32> {
        Some(self.inventory(workbench)?.amount(resource))
    }

    pub fn workstation_total_amount(&self, workstation: Entity) -> Option<u32> {
        self.entities(workstation)?
            .iter()
            .try_fold(0u32, |total, workbench| {
                Some(total.saturating_add(self.inventory(workbench)?.total_amount()))
            })
    }

    pub fn workstation_resource_amount(
        &self,
        workstation: Entity,
        resource: ResourceId,
    ) -> Option<u32> {
        self.entities(workstation)?
            .iter()
            .try_fold(0u32, |total, workbench| {
                Some(total.saturating_add(self.inventory(workbench)?.amount(resource)))
            })
    }
}

#[derive(SystemParam)]
pub struct WorkstationSemanticsQueries<'w, 's> {
    workstation_capacities:
        Query<'w, 's, &'static WorkstationCapacity, Without<ConstructionRuntimeIssues>>,
    workstation_routes:
        Query<'w, 's, &'static AllowedWorkstationRoutes, Without<ConstructionRuntimeIssues>>,
    workstation_buffers: WorkstationBufferQueries<'w, 's>,
    workstation_workbenches: WorkstationWorkbenchQueries<'w, 's>,
}

impl<'w, 's> WorkstationSemanticsQueries<'w, 's> {
    // Workstation capacity marks entities that should own runtime buffer entities. Missing
    // buffers indicate incomplete runtime setup, so these helpers return `None`.
    fn workstation_capacity(&self, workstation: Entity) -> Option<&WorkstationCapacity> {
        self.workstation_capacities.get(workstation).ok()
    }

    fn workstation_routes(&self, workstation: Entity) -> Option<&AllowedWorkstationRoutes> {
        self.workstation_routes.get(workstation).ok()
    }

    pub fn remaining_input_capacity(&self, workstation: Entity) -> Option<u32> {
        let capacity = self.workstation_capacity(workstation)?;
        let station_stock = self
            .workstation_buffers
            .station_stock_inventory(workstation)?;
        Some(
            capacity
                .input_buffer_capacity
                .saturating_sub(station_stock.total_amount()),
        )
    }

    pub fn remaining_output_capacity(&self, workstation: Entity) -> Option<u32> {
        let capacity = self.workstation_capacity(workstation)?;
        let output_buffer = self.workstation_buffers.output_inventory(workstation)?;
        Some(
            capacity
                .output_buffer_capacity
                .saturating_sub(output_buffer.total_amount()),
        )
    }

    pub fn input_resource_amount(&self, workstation: Entity, resource: ResourceId) -> Option<u32> {
        self.workstation_capacity(workstation)?;
        Some(
            self.workstation_buffers
                .station_stock_inventory(workstation)?
                .amount(resource),
        )
    }

    pub fn output_resource_amount(&self, workstation: Entity, resource: ResourceId) -> Option<u32> {
        self.workstation_capacity(workstation)?;
        Some(
            self.workstation_buffers
                .output_inventory(workstation)?
                .amount(resource),
        )
    }

    pub fn output_inventory(&self, workstation: Entity) -> Option<&Inventory> {
        self.workstation_capacity(workstation)?;
        self.workstation_buffers.output_inventory(workstation)
    }

    pub fn committed_workbench_total_amount(&self, workstation: Entity) -> Option<u32> {
        self.workstation_capacity(workstation)?;
        self.workstation_workbenches
            .workstation_total_amount(workstation)
    }

    pub fn committed_workbench_resource_amount(
        &self,
        workstation: Entity,
        resource: ResourceId,
    ) -> Option<u32> {
        self.workstation_capacity(workstation)?;
        self.workstation_workbenches
            .workstation_resource_amount(workstation, resource)
    }

    pub fn workbench_snapshot(&self, workbench: Entity) -> Option<WorkstationWorkbenchSnapshot> {
        self.workstation_workbenches.snapshot(workbench)
    }

    pub fn workbench_can_accept_inputs(&self, workbench: Entity) -> Option<bool> {
        let snapshot = self.workbench_snapshot(workbench)?;
        Some(snapshot.assignment.is_some() && snapshot.lifecycle.is_awaiting_inputs())
    }

    pub fn workbench_is_unattended_processing(&self, workbench: Entity) -> Option<bool> {
        let snapshot = self.workbench_snapshot(workbench)?;
        Some(snapshot.lifecycle.is_passive_processing() && snapshot.unattended_process.is_some())
    }

    pub fn workbench_is_ready_to_unload(&self, workbench: Entity) -> Option<bool> {
        let snapshot = self.workbench_snapshot(workbench)?;
        Some(snapshot.lifecycle.is_ready_to_unload())
    }

    pub fn workbench_unattended_progress_fraction(&self, workbench: Entity) -> Option<f32> {
        Some(
            self.workbench_snapshot(workbench)?
                .unattended_process?
                .timer
                .progress_fraction(),
        )
    }

    pub fn workbench_unattended_remaining_duration(
        &self,
        workbench: Entity,
    ) -> Option<GameTimeDuration> {
        Some(
            self.workbench_snapshot(workbench)?
                .unattended_process?
                .timer
                .remaining(),
        )
    }

    pub fn ready_to_unload_workbench_resource_amount(
        &self,
        workbench: Entity,
        resource: ResourceId,
    ) -> Option<u32> {
        let snapshot = self.workbench_snapshot(workbench)?;
        if snapshot.lifecycle.is_ready_to_unload() {
            Some(snapshot.inventory.amount(resource))
        } else {
            None
        }
    }

    pub fn workbench_resource_amount(
        &self,
        workbench: Entity,
        resource: ResourceId,
    ) -> Option<u32> {
        self.workstation_workbenches
            .workbench_resource_amount(workbench, resource)
    }

    pub fn workbench_entities(&self, workstation: Entity) -> Option<&WorkstationWorkbenchEntities> {
        self.workstation_workbenches.entities(workstation)
    }

    /// Returns the maximum single-recipe input amount supported by any of this workstation's routes.
    pub fn supported_input_demand(
        &self,
        recipe_catalog: &RecipeCatalog,
        workstation: Entity,
        resource: ResourceId,
    ) -> Option<u32> {
        self.workstation_routes(workstation)?
            .iter()
            .filter_map(|route| recipe_catalog.workstation_input_demand(route, resource))
            .max()
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::gameplay::construction::workstation::{
        UnattendedRecipeProcess, WorkstationBuffers, WorkstationWorkbench,
        WorkstationWorkbenchOwner,
    };
    use crate::gameplay::crafting::CRAFT_STONE_AXE;

    #[test]
    fn workstation_semantics_queries_report_buffer_and_route_state() {
        let mut world = World::default();
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        world.insert_resource(recipe_catalog.clone());
        let workstation = world
            .spawn((
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 7,
                    output_buffer_capacity: 6,
                },
                AllowedWorkstationRoutes::new(vec![WorkstationRouteId::from("cooking")]),
            ))
            .id();
        crate::gameplay::construction::install_workstation_buffer_entities(
            &mut world,
            workstation,
            None,
            WorkstationBuffers::new(
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("raw_fish"), 1);
                    inventory.add_stable(test_id("sticks"), 2);
                    inventory
                },
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("cooked_fish"), 3);
                    inventory
                },
            ),
        );

        let mut state = SystemState::<WorkstationSemanticsQueries>::new(&mut world);
        let queries = state.get(&mut world);

        assert_eq!(queries.remaining_input_capacity(workstation), Some(4));
        assert_eq!(queries.remaining_output_capacity(workstation), Some(3));
        assert_eq!(
            queries.input_resource_amount(workstation, test_id("sticks")),
            Some(2)
        );
        assert_eq!(
            queries.output_resource_amount(workstation, test_id("cooked_fish")),
            Some(3)
        );
        assert_eq!(
            queries.committed_workbench_total_amount(workstation),
            Some(0)
        );
        assert_eq!(
            queries.committed_workbench_resource_amount(workstation, test_id("sticks")),
            Some(0)
        );
        assert_eq!(
            queries.supported_input_demand(&recipe_catalog, workstation, test_id("raw_fish")),
            Some(1)
        );
        assert_eq!(
            queries.supported_input_demand(&recipe_catalog, workstation, test_id("sticks")),
            None
        );
    }

    #[test]
    fn supported_input_demand_uses_maximum_recipe_input_for_supported_routes() {
        let mut world = World::default();
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let workstation = world
            .spawn((
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 7,
                    output_buffer_capacity: 6,
                },
                AllowedWorkstationRoutes::new(vec![WorkstationRouteId::from("primitive_crafting")]),
            ))
            .id();
        crate::gameplay::construction::install_workstation_buffer_entities(
            &mut world,
            workstation,
            None,
            WorkstationBuffers::default(),
        );
        let mut state = SystemState::<WorkstationSemanticsQueries>::new(&mut world);
        let queries = state.get(&mut world);

        assert_eq!(
            queries.supported_input_demand(&recipe_catalog, workstation, test_id("sticks")),
            Some(3)
        );
        assert_eq!(
            queries.supported_input_demand(&recipe_catalog, workstation, test_id("stone")),
            Some(1)
        );
    }

    #[test]
    fn workstation_workbench_queries_report_empty_and_recipe_assigned_benches() {
        let mut world = World::default();
        let workstation = world.spawn_empty().id();
        let empty_workbench = world
            .spawn((
                WorkstationWorkbench,
                WorkstationWorkbenchOwner(workstation),
                WorkstationWorkbenchSlot(0),
                authored_storage_access(storage_access_role_ids::WORKSTATION_WORKBENCH),
            ))
            .id();
        let assigned_workbench = world
            .spawn((
                WorkstationWorkbench,
                WorkstationWorkbenchOwner(workstation),
                WorkstationWorkbenchSlot(1),
                WorkstationWorkbenchLifecycle::Ready,
                WorkstationWorkbenchAssignment {
                    recipe: CRAFT_STONE_AXE,
                },
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 1);
                    inventory.add_stable(test_id("stone"), 1);
                    inventory
                },
                UnattendedRecipeProcess::from_duration(
                    crate::gameplay::crafting::DRY_FISH,
                    GameTimeDuration::from_hours(12),
                    vec![ResourceAmount::new(test_id("dried_fish"), 1)],
                ),
                authored_storage_access(storage_access_role_ids::WORKSTATION_WORKBENCH),
            ))
            .id();
        world
            .entity_mut(workstation)
            .insert(WorkstationWorkbenchEntities::new(vec![
                empty_workbench,
                assigned_workbench,
            ]));

        let mut state = SystemState::<WorkstationWorkbenchQueries>::new(&mut world);
        let queries = state.get(&mut world);

        assert_eq!(queries.count(workstation), Some(2));
        assert_eq!(queries.workbench_total_amount(empty_workbench), Some(0));
        assert_eq!(
            queries.workbench_resource_amount(empty_workbench, test_id("sticks")),
            Some(0)
        );

        let assigned_snapshot = queries
            .snapshot(assigned_workbench)
            .expect("assigned workbench should snapshot");
        assert_eq!(assigned_snapshot.slot, 1);
        assert_eq!(
            assigned_snapshot.lifecycle,
            WorkstationWorkbenchLifecycle::Ready
        );
        assert_eq!(
            assigned_snapshot.assignment,
            Some(WorkstationWorkbenchAssignment {
                recipe: CRAFT_STONE_AXE,
            })
        );
        assert_eq!(assigned_snapshot.inventory.amount(test_id("sticks")), 1);
        assert_eq!(assigned_snapshot.inventory.amount(test_id("stone")), 1);
        assert_eq!(
            assigned_snapshot.unattended_process,
            Some(UnattendedRecipeProcess::from_duration(
                crate::gameplay::crafting::DRY_FISH,
                GameTimeDuration::from_hours(12),
                vec![ResourceAmount::new(test_id("dried_fish"), 1)],
            ))
        );

        let snapshots = queries
            .snapshots(workstation)
            .expect("workstation should expose workbench snapshots");
        assert_eq!(snapshots.len(), 2);
        assert_eq!(snapshots[0].slot, 0);
        assert_eq!(
            snapshots[0].lifecycle,
            WorkstationWorkbenchLifecycle::Unassigned
        );
        assert_eq!(snapshots[0].assignment, None);
        assert_eq!(snapshots[0].inventory.total_amount(), 0);
        assert_eq!(snapshots[0].unattended_process, None);
        assert_eq!(queries.workstation_total_amount(workstation), Some(2));
        assert_eq!(
            queries.workstation_resource_amount(workstation, test_id("sticks")),
            Some(1)
        );
        assert_eq!(
            queries.workstation_resource_amount(workstation, test_id("stone")),
            Some(1)
        );
    }

    #[test]
    fn workstation_snapshots_cover_all_lifecycle_states_and_preserve_inventories() {
        let mut world = World::default();
        let workstation = world.spawn_empty().id();
        let duration = GameTimeDuration::from_hours(12);
        let expected_outputs = vec![ResourceAmount::new(test_id("dried_fish"), 1)];
        let workbenches = [
            (
                WorkstationWorkbenchLifecycle::Unassigned,
                None,
                Inventory::default(),
                None,
            ),
            (
                WorkstationWorkbenchLifecycle::AwaitingInputs,
                Some(WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
                }),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 1);
                    inventory
                },
                None,
            ),
            (
                WorkstationWorkbenchLifecycle::Ready,
                Some(WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
                }),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 1);
                    inventory.add_stable(test_id("stone"), 1);
                    inventory
                },
                None,
            ),
            (
                WorkstationWorkbenchLifecycle::InProgress,
                Some(WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
                }),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 1);
                    inventory.add_stable(test_id("stone"), 1);
                    inventory
                },
                None,
            ),
            (
                WorkstationWorkbenchLifecycle::PassiveProcessing,
                Some(WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::DRY_FISH,
                }),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("raw_fish"), 1);
                    inventory
                },
                Some(UnattendedRecipeProcess::new(
                    crate::gameplay::crafting::DRY_FISH,
                    GameTimer::new(duration).with_elapsed(GameTimeDuration::from_hours(3)),
                    expected_outputs.clone(),
                )),
            ),
            (
                WorkstationWorkbenchLifecycle::ReadyToUnload,
                Some(WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::DRY_FISH,
                }),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("dried_fish"), 1);
                    inventory
                },
                Some(UnattendedRecipeProcess::new(
                    crate::gameplay::crafting::DRY_FISH,
                    GameTimer::new(duration).with_elapsed(duration),
                    expected_outputs,
                )),
            ),
            (
                WorkstationWorkbenchLifecycle::Cleanup,
                None,
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 1);
                    inventory
                },
                None,
            ),
        ];

        let entities = workbenches
            .into_iter()
            .enumerate()
            .map(|(slot, (lifecycle, assignment, inventory, process))| {
                let entity = world
                    .spawn((
                        WorkstationWorkbench,
                        WorkstationWorkbenchOwner(workstation),
                        WorkstationWorkbenchSlot(slot as u8),
                        lifecycle,
                        inventory,
                        authored_storage_access(storage_access_role_ids::WORKSTATION_WORKBENCH),
                    ))
                    .id();
                if let Some(assignment) = assignment {
                    world.entity_mut(entity).insert(assignment);
                }
                if let Some(process) = process {
                    world.entity_mut(entity).insert(process);
                }
                entity
            })
            .collect::<Vec<_>>();
        world
            .entity_mut(workstation)
            .insert(WorkstationWorkbenchEntities::new(entities));

        let mut state = SystemState::<WorkstationWorkbenchQueries>::new(&mut world);
        let queries = state.get(&mut world);
        let snapshots = queries.snapshots(workstation).unwrap();

        assert_eq!(
            snapshots
                .iter()
                .map(|snapshot| snapshot.lifecycle)
                .collect::<Vec<_>>(),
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
        assert_eq!(
            snapshots
                .iter()
                .map(|snapshot| snapshot.inventory.total_amount())
                .collect::<Vec<_>>(),
            vec![0, 1, 2, 2, 1, 1, 1]
        );
        assert!(snapshots[4].unattended_process.is_some());
        assert!(snapshots[5].unattended_process.is_some());
        assert!(snapshots[6].unattended_process.is_none());
    }

    #[test]
    fn workstation_semantics_queries_report_unattended_lifecycle_helpers() {
        let mut world = World::default();
        let workstation = world
            .spawn((WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 7,
                input_buffer_capacity: 7,
                output_buffer_capacity: 6,
            },))
            .id();
        let duration = GameTimeDuration::from_hours(12);
        let expected_outputs = vec![ResourceAmount::new(test_id("dried_fish"), 1)];
        let workbenches = [
            (
                WorkstationWorkbenchLifecycle::Unassigned,
                None,
                Inventory::default(),
                None,
            ),
            (
                WorkstationWorkbenchLifecycle::AwaitingInputs,
                Some(WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::DRY_FISH,
                }),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("raw_fish"), 1);
                    inventory
                },
                None,
            ),
            (
                WorkstationWorkbenchLifecycle::Ready,
                Some(WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::DRY_FISH,
                }),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("raw_fish"), 1);
                    inventory
                },
                None,
            ),
            (
                WorkstationWorkbenchLifecycle::InProgress,
                Some(WorkstationWorkbenchAssignment {
                    recipe: CRAFT_STONE_AXE,
                }),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 1);
                    inventory.add_stable(test_id("stone"), 1);
                    inventory
                },
                None,
            ),
            (
                WorkstationWorkbenchLifecycle::PassiveProcessing,
                Some(WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::DRY_FISH,
                }),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("raw_fish"), 1);
                    inventory
                },
                Some(UnattendedRecipeProcess::new(
                    crate::gameplay::crafting::DRY_FISH,
                    GameTimer::new(duration).with_elapsed(GameTimeDuration::from_hours(3)),
                    expected_outputs.clone(),
                )),
            ),
            (
                WorkstationWorkbenchLifecycle::ReadyToUnload,
                Some(WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::DRY_FISH,
                }),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("dried_fish"), 1);
                    inventory
                },
                Some(UnattendedRecipeProcess::new(
                    crate::gameplay::crafting::DRY_FISH,
                    GameTimer::new(duration).with_elapsed(duration),
                    expected_outputs,
                )),
            ),
            (
                WorkstationWorkbenchLifecycle::Cleanup,
                None,
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 1);
                    inventory
                },
                None,
            ),
        ];
        let entities = workbenches
            .into_iter()
            .enumerate()
            .map(|(slot, (lifecycle, assignment, inventory, process))| {
                let entity = world
                    .spawn((
                        WorkstationWorkbench,
                        WorkstationWorkbenchOwner(workstation),
                        WorkstationWorkbenchSlot(slot as u8),
                        lifecycle,
                        inventory,
                        authored_storage_access(storage_access_role_ids::WORKSTATION_WORKBENCH),
                    ))
                    .id();
                if let Some(assignment) = assignment {
                    world.entity_mut(entity).insert(assignment);
                }
                if let Some(process) = process {
                    world.entity_mut(entity).insert(process);
                }
                entity
            })
            .collect::<Vec<_>>();
        world
            .entity_mut(workstation)
            .insert(WorkstationWorkbenchEntities::new(entities.clone()));

        let mut state = SystemState::<WorkstationSemanticsQueries>::new(&mut world);
        let queries = state.get(&mut world);

        assert_eq!(
            queries.workbench_can_accept_inputs(entities[0]),
            Some(false)
        );
        assert_eq!(queries.workbench_can_accept_inputs(entities[1]), Some(true));
        assert_eq!(
            queries.workbench_can_accept_inputs(entities[2]),
            Some(false)
        );
        assert_eq!(
            queries.workbench_can_accept_inputs(entities[3]),
            Some(false)
        );
        assert_eq!(
            queries.workbench_can_accept_inputs(entities[4]),
            Some(false)
        );
        assert_eq!(
            queries.workbench_can_accept_inputs(entities[5]),
            Some(false)
        );
        assert_eq!(
            queries.workbench_can_accept_inputs(entities[6]),
            Some(false)
        );

        assert_eq!(
            queries.workbench_is_unattended_processing(entities[4]),
            Some(true)
        );
        assert_eq!(
            queries.workbench_is_unattended_processing(entities[5]),
            Some(false)
        );
        assert_eq!(
            queries.workbench_is_ready_to_unload(entities[5]),
            Some(true)
        );
        assert_eq!(
            queries.workbench_unattended_progress_fraction(entities[4]),
            Some(0.25)
        );
        assert_eq!(
            queries.workbench_unattended_remaining_duration(entities[4]),
            Some(GameTimeDuration::from_hours(9))
        );
        assert_eq!(
            queries.ready_to_unload_workbench_resource_amount(entities[5], test_id("dried_fish")),
            Some(1)
        );
        assert_eq!(
            queries.ready_to_unload_workbench_resource_amount(entities[4], test_id("dried_fish")),
            None
        );
    }

    #[test]
    fn workstation_semantics_queries_expose_committed_workbench_totals() {
        let mut world = World::default();
        let workstation = world
            .spawn((
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 2,
                    input_buffer_capacity: 7,
                    output_buffer_capacity: 6,
                },
                AllowedWorkstationRoutes::new(vec![WorkstationRouteId::from("primitive_crafting")]),
            ))
            .id();
        let awaiting_inputs_workbench = world
            .spawn((
                WorkstationWorkbench,
                WorkstationWorkbenchOwner(workstation),
                WorkstationWorkbenchSlot(0),
                WorkstationWorkbenchLifecycle::AwaitingInputs,
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 1);
                    inventory
                },
                authored_storage_access(storage_access_role_ids::WORKSTATION_WORKBENCH),
            ))
            .id();
        let ready_workbench = world
            .spawn((
                WorkstationWorkbench,
                WorkstationWorkbenchOwner(workstation),
                WorkstationWorkbenchSlot(1),
                WorkstationWorkbenchLifecycle::Ready,
                WorkstationWorkbenchAssignment {
                    recipe: CRAFT_STONE_AXE,
                },
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("stone"), 1);
                    inventory
                },
                authored_storage_access(storage_access_role_ids::WORKSTATION_WORKBENCH),
            ))
            .id();
        world
            .entity_mut(workstation)
            .insert(WorkstationWorkbenchEntities::new(vec![
                awaiting_inputs_workbench,
                ready_workbench,
            ]));

        let mut state = SystemState::<WorkstationSemanticsQueries>::new(&mut world);
        let queries = state.get(&mut world);

        assert_eq!(
            queries.committed_workbench_total_amount(workstation),
            Some(2)
        );
        assert_eq!(
            queries.committed_workbench_resource_amount(workstation, test_id("sticks")),
            Some(1)
        );
        assert_eq!(
            queries.committed_workbench_resource_amount(workstation, test_id("stone")),
            Some(1)
        );
    }
}
