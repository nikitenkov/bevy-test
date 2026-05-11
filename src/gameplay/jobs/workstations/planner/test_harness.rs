use super::*;
use crate::gameplay::construction::workstation::WorkstationBuffers;
use crate::gameplay::construction::workstation::{
    UnattendedRecipeProcess, WorkstationWorkbenchAssignment, WorkstationWorkbenchLifecycle,
    WorkstationWorkbenchSnapshot, WorkstationWorkbenchState,
};
use crate::gameplay::jobs::demand::FoodDemandSnapshot;
use crate::gameplay::settlement::{
    ResourceSummary, SettlementResourceTargets, SettlementUnlockState,
};

fn add_inventory_resource(inventory: &mut Inventory, resource: ResourceId, amount: u32) {
    inventory.add_at_time(
        resource,
        amount,
        crate::gameplay::world::GameTime::default(),
        &crate::gameplay::world::GameTimeConfig::default(),
    );
}

pub fn recipe_demand(
    recipe: RecipeId,
    target_deficit: u32,
    remaining_runs: u32,
) -> WorkstationRecipeDemand<'static> {
    let recipe_catalog = crate::gameplay::crafting::test_recipe_catalog();
    WorkstationRecipeDemand {
        recipe_key: recipe,
        recipe: recipe.definition(&recipe_catalog),
        target_deficit,
        remaining_runs,
        coverage_owned: 0,
        coverage_target: target_deficit.max(1),
    }
}

pub fn summary_with(entries: &[(ResourceId, u32, u32)]) -> SettlementStorageSummary {
    let mut summary = SettlementStorageSummary::default();
    for (resource, total_owned, fetchable_public) in entries {
        summary.set(
            *resource,
            ResourceSummary {
                total_owned: *total_owned,
                fetchable_public: *fetchable_public,
                reserved_or_committed: 0,
            },
        );
    }
    summary
}

pub fn pooled_amounts_with(entries: &[(ResourceId, u32)]) -> BTreeMap<ResourceId, u32> {
    entries.iter().copied().collect()
}

pub fn targets_with(reserve_days: u32, entries: &[(ResourceId, u32)]) -> SettlementResourceTargets {
    let mut targets = SettlementResourceTargets::default();
    targets.set_reserve_days(reserve_days);
    targets.set(test_id("wooden_harpoon"), 0);
    targets.set(test_id("primitive_knife"), 0);
    for (resource, amount) in entries {
        targets.set(*resource, *amount);
    }
    targets
}

pub fn primitive_crafting_unlocks() -> SettlementUnlockState {
    let mut unlocks = SettlementUnlockState::default();
    assert!(apply_unlock(&mut unlocks, PRIMITIVE_CRAFTING));
    unlocks
}

pub fn capacity(
    worker_slots: u8,
    input_buffer_capacity: u32,
    output_buffer_capacity: u32,
) -> WorkstationCapacity {
    WorkstationCapacity {
        worker_slots,
        workbench_slots: worker_slots,
        input_buffer_capacity,
        output_buffer_capacity,
    }
}

pub fn buffers_with(
    input_entries: &[(ResourceId, u32)],
    output_entries: &[(ResourceId, u32)],
) -> WorkstationBuffers {
    let mut buffers = WorkstationBuffers::default();
    for (resource, amount) in input_entries {
        add_inventory_resource(buffers.input_mut(), *resource, *amount);
    }
    for (resource, amount) in output_entries {
        add_inventory_resource(buffers.output_mut(), *resource, *amount);
    }
    buffers
}

pub fn inventory_with(entries: &[(ResourceId, u32)]) -> Inventory {
    let mut inventory = Inventory::default();
    for (resource, amount) in entries {
        add_inventory_resource(&mut inventory, *resource, *amount);
    }
    inventory
}

fn expected_outputs(entries: &[(ResourceId, u32)]) -> Arc<[ResourceAmount]> {
    entries
        .iter()
        .map(|(resource, amount)| ResourceAmount::new(*resource, *amount))
        .collect::<Vec<_>>()
        .into()
}

pub fn unattended_process(
    recipe: RecipeId,
    duration: GameTimeDuration,
    elapsed: GameTimeDuration,
    outputs: &[(ResourceId, u32)],
) -> UnattendedRecipeProcess {
    UnattendedRecipeProcess::new(
        recipe,
        GameTimer::new(duration).with_elapsed(elapsed),
        expected_outputs(outputs),
    )
}

fn configured_workbench(
    lifecycle: WorkstationWorkbenchLifecycle,
    recipe: Option<RecipeId>,
    entries: &[(ResourceId, u32)],
    unattended_process: Option<UnattendedRecipeProcess>,
) -> WorkstationWorkbenchState {
    WorkstationWorkbenchState {
        lifecycle,
        assignment: recipe.map(|recipe| WorkstationWorkbenchAssignment { recipe }),
        inventory: inventory_with(entries),
        unattended_process,
    }
}

pub fn workbench_state(
    lifecycle: WorkstationWorkbenchLifecycle,
    recipe: Option<RecipeId>,
    entries: &[(ResourceId, u32)],
) -> WorkstationWorkbenchState {
    configured_workbench(lifecycle, recipe, entries, None)
}

pub fn unassigned_workbench() -> WorkstationWorkbenchState {
    configured_workbench(WorkstationWorkbenchLifecycle::Unassigned, None, &[], None)
}

pub fn awaiting_inputs_workbench(
    recipe: RecipeId,
    entries: &[(ResourceId, u32)],
) -> WorkstationWorkbenchState {
    configured_workbench(
        WorkstationWorkbenchLifecycle::AwaitingInputs,
        Some(recipe),
        entries,
        None,
    )
}

pub fn ready_workbench(
    recipe: RecipeId,
    entries: &[(ResourceId, u32)],
) -> WorkstationWorkbenchState {
    configured_workbench(
        WorkstationWorkbenchLifecycle::Ready,
        Some(recipe),
        entries,
        None,
    )
}

pub fn passive_processing_workbench(
    recipe: RecipeId,
    entries: &[(ResourceId, u32)],
    duration: GameTimeDuration,
    elapsed: GameTimeDuration,
    outputs: &[(ResourceId, u32)],
) -> WorkstationWorkbenchState {
    configured_workbench(
        WorkstationWorkbenchLifecycle::PassiveProcessing,
        Some(recipe),
        entries,
        Some(unattended_process(recipe, duration, elapsed, outputs)),
    )
}

pub fn ready_to_unload_workbench(
    recipe: RecipeId,
    entries: &[(ResourceId, u32)],
    duration: GameTimeDuration,
    outputs: &[(ResourceId, u32)],
) -> WorkstationWorkbenchState {
    configured_workbench(
        WorkstationWorkbenchLifecycle::ReadyToUnload,
        Some(recipe),
        entries,
        Some(unattended_process(recipe, duration, duration, outputs)),
    )
}

pub fn cleanup_workbench(entries: &[(ResourceId, u32)]) -> WorkstationWorkbenchState {
    configured_workbench(WorkstationWorkbenchLifecycle::Cleanup, None, entries, None)
}

pub fn sorted_workstation(
    workstation: Entity,
    building_kind: impl Into<BuildingContentId>,
    capacity: WorkstationCapacity,
    active_workers: u8,
    buffers: WorkstationBuffers,
    workbenches: impl IntoIterator<Item = WorkstationWorkbenchState>,
) -> SortedWorkstation {
    let workbenches = workbenches
        .into_iter()
        .enumerate()
        .map(|(slot, state)| WorkstationWorkbenchSnapshot {
            entity: Entity::from_raw_u32(slot as u32 + 1)
                .expect("small synthetic workbench ids should remain valid"),
            slot: slot as u8,
            lifecycle: state.lifecycle,
            assignment: state.assignment,
            inventory: state.inventory,
            unattended_process: state.unattended_process,
        })
        .collect();

    SortedWorkstation {
        workstation,
        building_kind: building_kind.into(),
        capacity,
        station_stock_policy: WorkstationStationStockPolicy::default(),
        active_workers: ActiveWorkstationWorkers(active_workers),
        buffers,
        workbenches,
        name: None,
    }
}

pub struct TestSettlementPlanningInputBuilder {
    settlement: Entity,
    position: Option<GridPosition>,
    summary: SettlementStorageSummary,
    resource_targets: SettlementResourceTargets,
    food_demand: FoodDemandSnapshot,
    seed_demand: crate::gameplay::jobs::demand::SeedDemandSnapshot,
    labor_priorities: SettlementLaborPriorities,
    unlock_state: SettlementUnlockState,
    living_population: u32,
    living_workers: u32,
    has_public_storage: bool,
    public_available_capacity: u32,
    public_amounts: BTreeMap<ResourceId, u32>,
    outstanding_construction: Vec<(Entity, ResourceId, u32)>,
    field_work: crate::gameplay::jobs::SettlementFieldWorkSnapshot,
    workstation: SettlementWorkstationSnapshot,
    construction_catalog: crate::gameplay::construction::prelude::ConstructionCatalog,
}

impl TestSettlementPlanningInputBuilder {
    pub fn new(settlement: Entity) -> Self {
        Self {
            settlement,
            position: None,
            summary: SettlementStorageSummary::default(),
            resource_targets: SettlementResourceTargets::default(),
            food_demand: FoodDemandSnapshot::default(),
            seed_demand: crate::gameplay::jobs::demand::SeedDemandSnapshot::default(),
            labor_priorities: SettlementLaborPriorities::default(),
            unlock_state: SettlementUnlockState::default(),
            living_population: 0,
            living_workers: 0,
            has_public_storage: true,
            public_available_capacity: u32::MAX,
            public_amounts: BTreeMap::new(),
            outstanding_construction: Vec::new(),
            field_work: crate::gameplay::jobs::SettlementFieldWorkSnapshot::default(),
            workstation: SettlementWorkstationSnapshot {
                sorted_workstations: Vec::new(),
                context: WorkstationPlanningContextData {
                    target_deficits: BTreeMap::new(),
                    portable_routing: PortableRecipeRouting::default(),
                    portable_recipe_workers: 0,
                    unattended_execution_workbenches: Vec::new(),
                    work_category: JobKind::HaulToWorkstationInput.work_category(),
                },
            },
            construction_catalog: crate::gameplay::construction::test_construction_catalog(),
        }
    }

    pub fn with_summary(&mut self, summary: SettlementStorageSummary) -> &mut Self {
        self.summary = summary;
        self
    }

    pub fn with_position(&mut self, position: GridPosition) -> &mut Self {
        self.position = Some(position);
        self
    }

    pub fn with_resource_targets(&mut self, targets: SettlementResourceTargets) -> &mut Self {
        self.resource_targets = targets;
        self
    }

    pub fn with_food_demand(&mut self, food_demand: FoodDemandSnapshot) -> &mut Self {
        self.food_demand = food_demand;
        self
    }

    pub fn with_unlock_state(&mut self, unlock_state: SettlementUnlockState) -> &mut Self {
        self.unlock_state = unlock_state;
        self
    }

    pub fn with_living_workers(&mut self, living_workers: u32) -> &mut Self {
        self.living_workers = living_workers;
        self
    }

    pub fn with_public_amounts(&mut self, public_amounts: BTreeMap<ResourceId, u32>) -> &mut Self {
        self.public_amounts = public_amounts;
        self
    }

    pub fn with_public_available_capacity(&mut self, capacity: u32) -> &mut Self {
        self.public_available_capacity = capacity;
        self
    }

    pub fn with_outstanding_construction<R>(
        &mut self,
        construction: Vec<(Entity, R, u32)>,
    ) -> &mut Self
    where
        R: Into<ResourceId>,
    {
        self.outstanding_construction = construction
            .into_iter()
            .map(|(entity, resource, amount)| (entity, resource.into(), amount))
            .collect();
        self
    }

    pub fn with_field_work(
        &mut self,
        field_work: crate::gameplay::jobs::SettlementFieldWorkSnapshot,
    ) -> &mut Self {
        self.field_work = field_work;
        self
    }

    pub fn with_workstations(&mut self, workstations: Vec<SortedWorkstation>) -> &mut Self {
        self.workstation.sorted_workstations = workstations;
        self
    }

    pub fn build(&self) -> SettlementPlanningInput<'_> {
        SettlementPlanningInput {
            construction_catalog: &self.construction_catalog,
            settlement: self.settlement,
            position: self.position,
            summary: &self.summary,
            resource_targets: &self.resource_targets,
            food_demand: &self.food_demand,
            seed_demand: &self.seed_demand,
            labor_priorities: &self.labor_priorities,
            unlock_state: &self.unlock_state,
            living_population: self.living_population,
            living_workers: self.living_workers,
            has_public_storage: self.has_public_storage,
            public_available_capacity: self.public_available_capacity,
            public_amounts: &self.public_amounts,
            outstanding_construction: &self.outstanding_construction,
            construction_sites: &[],
            field_work: &self.field_work,
            workstation: &self.workstation,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_workbench_helpers_cover_attended_and_unattended_states() {
        let duration = GameTimeDuration::from_hours(12);

        assert_eq!(
            unassigned_workbench().lifecycle,
            WorkstationWorkbenchLifecycle::Unassigned
        );
        assert_eq!(
            awaiting_inputs_workbench(
                crate::gameplay::crafting::CRAFT_STONE_AXE,
                &[(test_id("sticks"), 1)]
            )
            .lifecycle,
            WorkstationWorkbenchLifecycle::AwaitingInputs
        );
        assert_eq!(
            ready_workbench(
                crate::gameplay::crafting::CRAFT_STONE_AXE,
                &[(test_id("sticks"), 1), (test_id("stone"), 1)]
            )
            .lifecycle,
            WorkstationWorkbenchLifecycle::Ready
        );

        let processing = passive_processing_workbench(
            crate::gameplay::crafting::DRY_FISH,
            &[(test_id("raw_fish"), 1)],
            duration,
            GameTimeDuration::from_hours(3),
            &[(test_id("dried_fish"), 1)],
        );
        assert_eq!(
            processing.lifecycle,
            WorkstationWorkbenchLifecycle::PassiveProcessing
        );
        assert!(processing.unattended_process.is_some());

        let ready_to_unload = ready_to_unload_workbench(
            crate::gameplay::crafting::DRY_FISH,
            &[(test_id("dried_fish"), 1)],
            duration,
            &[(test_id("dried_fish"), 1)],
        );
        assert_eq!(
            ready_to_unload.lifecycle,
            WorkstationWorkbenchLifecycle::ReadyToUnload
        );
        assert!(
            ready_to_unload
                .unattended_process
                .as_ref()
                .is_some_and(|process| process.timer.is_complete())
        );

        assert_eq!(
            cleanup_workbench(&[(test_id("sticks"), 1)]).lifecycle,
            WorkstationWorkbenchLifecycle::Cleanup
        );
    }

    #[test]
    fn builder_accepts_explicit_workbench_states() {
        let settlement =
            Entity::from_raw_u32(100).expect("synthetic settlement id should be valid");
        let workstation =
            Entity::from_raw_u32(200).expect("synthetic workstation id should be valid");
        let mut builder = TestSettlementPlanningInputBuilder::new(settlement);
        builder.with_workstations(vec![sorted_workstation(
            workstation,
            "crafters_hut",
            capacity(1, 6, 4),
            0,
            buffers_with(&[(test_id("sticks"), 1)], &[(test_id("stone"), 1)]),
            [workbench_state(
                WorkstationWorkbenchLifecycle::Ready,
                Some(CRAFT_WOODEN_HARPOON),
                &[(test_id("sticks"), 1)],
            )],
        )]);

        let input = builder.build();
        let workstation = &input.workstation.sorted_workstations[0];
        assert_eq!(workstation.buffers.input().amount(test_id("sticks")), 1);
        assert_eq!(workstation.buffers.output().amount(test_id("stone")), 1);
        assert_eq!(workstation.workbenches.len(), 1);
        assert_eq!(workstation.workbenches[0].slot, 0);
        assert_eq!(
            workstation.workbenches[0].assignment,
            Some(WorkstationWorkbenchAssignment {
                recipe: CRAFT_WOODEN_HARPOON,
            })
        );
        assert_eq!(
            workstation.workbenches[0]
                .inventory
                .amount(test_id("sticks")),
            1
        );
    }
}
