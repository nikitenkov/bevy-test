use super::*;
use crate::gameplay::crafting::WorkstationRecipeExecutionMode;
use crate::gameplay::jobs::desired::workstation::{
    RecipeExecutionPlanBlocker, WorkstationInputPlanBlocker,
};
use crate::gameplay::testing::performance::{PerfTimingScope, PerformanceCollector};

const JOBS_WORKSTATION_ALLOCATION_GROUP: &str = "JobsWorkstationAllocation";

fn inventory_resource_amounts(inventory: &Inventory) -> BTreeMap<ResourceId, u32> {
    inventory.iter().filter(|(_, amount)| *amount > 0).collect()
}

fn record_workstation_planning_counter(
    perf_collector: Option<&PerformanceCollector>,
    counter: &str,
    amount: u64,
) {
    if let Some(perf_collector) = perf_collector {
        perf_collector.record_counter(JOBS_WORKSTATION_ALLOCATION_GROUP, counter, amount);
    }
}

fn increment_workstation_planning_counter(
    perf_collector: Option<&PerformanceCollector>,
    counter: &str,
) {
    record_workstation_planning_counter(perf_collector, counter, 1);
}

fn consume_pooled_resource(
    pooled_amounts: &mut BTreeMap<ResourceId, u32>,
    resource: ResourceId,
    amount: u32,
) -> u32 {
    let consumed = pooled_amounts
        .get(&resource)
        .copied()
        .unwrap_or_default()
        .min(amount);
    if consumed == 0 {
        return 0;
    }

    let remaining = pooled_amounts
        .get(&resource)
        .copied()
        .unwrap_or_default()
        .saturating_sub(consumed);
    if remaining == 0 {
        pooled_amounts.remove(&resource);
    } else {
        pooled_amounts.insert(resource, remaining);
    }
    consumed
}

fn workbench_is_free(workbench: &WorkstationWorkbenchSnapshot) -> bool {
    workbench.is_free_slot()
}

fn free_workbench_slots(workbenches: &[WorkstationWorkbenchSnapshot]) -> VecDeque<u8> {
    workbenches
        .iter()
        .filter(|workbench| workbench_is_free(workbench))
        .map(|workbench| workbench.slot)
        .collect()
}

fn recipe_reserves_output_capacity_at_allocation(recipe: &RecipeDefinition) -> bool {
    recipe.workstation_execution_mode() == WorkstationRecipeExecutionMode::Attended
}

fn output_units_reserved_at_allocation(recipe: &RecipeDefinition) -> u32 {
    if recipe_reserves_output_capacity_at_allocation(recipe) {
        recipe_total_output_units(recipe)
    } else {
        0
    }
}

fn reserved_output_units_for_existing_workbenches(
    recipe_catalog: &RecipeCatalog,
    workbenches: &[WorkstationWorkbenchSnapshot],
) -> u32 {
    workbenches
        .iter()
        .filter_map(|workbench| {
            workbench
                .assignment
                .and_then(|assignment| recipe_catalog.recipe_definition(assignment.recipe))
        })
        .filter(|recipe| recipe_reserves_output_capacity_at_allocation(recipe))
        .map(recipe_total_output_units)
        .sum()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkOrderAllocation {
    pub recipe: RecipeId,
    pub workbench_slot: u8,
    pub station_stock_inputs: BTreeMap<ResourceId, u32>,
    pub public_inputs: BTreeMap<ResourceId, u32>,
    pub output_units: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkOrderAllocationBlocker {
    MissingPublicStock,
    NoWorkbenchSlot,
    NoUnattendedSlot,
    AwaitingUnattendedInputs,
    PassiveProcessing,
    ReadyToUnload,
    UnloadOutputBlocked,
    OutputBlocked,
    NoMatchingStationStock,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockedWorkOrderAllocation {
    pub blocker: WorkOrderAllocationBlocker,
    pub missing_public_inputs: BTreeMap<ResourceId, u32>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct WorkOrderAllocationPlan {
    allocations: Vec<WorkOrderAllocation>,
    blocked_runs: HashMap<RecipeId, BlockedWorkOrderAllocation>,
}

impl WorkOrderAllocationPlan {
    fn add_allocation(&mut self, allocation: WorkOrderAllocation) {
        self.allocations.push(allocation);
    }

    fn add_blocked_run(&mut self, recipe: RecipeId, blocked: BlockedWorkOrderAllocation) {
        self.blocked_runs.entry(recipe).or_insert(blocked);
    }

    pub fn allocations(&self) -> &[WorkOrderAllocation] {
        &self.allocations
    }

    #[cfg(test)]
    pub fn blocked_run_for(&self, recipe: RecipeId) -> Option<&BlockedWorkOrderAllocation> {
        self.blocked_runs.get(&recipe)
    }
}

struct WorkOrderAllocationPlanningState<'a> {
    station_stock: BTreeMap<ResourceId, u32>,
    public_amounts: &'a mut BTreeMap<ResourceId, u32>,
    remaining_output_space: u32,
    free_workbench_slots: VecDeque<u8>,
}

fn planned_input_split(
    recipe: &RecipeDefinition,
    station_stock: &BTreeMap<ResourceId, u32>,
    public_amounts: &BTreeMap<ResourceId, u32>,
) -> (
    BTreeMap<ResourceId, u32>,
    BTreeMap<ResourceId, u32>,
    BTreeMap<ResourceId, u32>,
    bool,
) {
    let mut station_inputs = BTreeMap::new();
    let mut public_inputs = BTreeMap::new();
    let mut missing_public_inputs = BTreeMap::new();
    let mut matched_station_stock = false;

    for input in recipe.inputs {
        let station_amount = station_stock
            .get(&input.resource)
            .copied()
            .unwrap_or_default()
            .min(input.amount);
        if station_amount > 0 {
            matched_station_stock = true;
            station_inputs.insert(input.resource, station_amount);
        }

        let public_amount = input.amount.saturating_sub(station_amount);
        if public_amount == 0 {
            continue;
        }

        let available_public = public_amounts
            .get(&input.resource)
            .copied()
            .unwrap_or_default();
        let committed_public = available_public.min(public_amount);
        if committed_public > 0 {
            public_inputs.insert(input.resource, committed_public);
        }
        let missing_public = public_amount.saturating_sub(committed_public);
        if missing_public > 0 {
            missing_public_inputs.insert(input.resource, missing_public);
        }
    }

    (
        station_inputs,
        public_inputs,
        missing_public_inputs,
        matched_station_stock,
    )
}

fn work_order_blocker_for(
    recipe_key: RecipeId,
    recipe: &RecipeDefinition,
    state: &WorkOrderAllocationPlanningState<'_>,
    workbenches: &[WorkstationWorkbenchSnapshot],
    missing_public_inputs: &BTreeMap<ResourceId, u32>,
    matched_station_stock: bool,
) -> WorkOrderAllocationBlocker {
    if state.free_workbench_slots.is_empty() {
        if recipe.workstation_execution_mode() == WorkstationRecipeExecutionMode::Unattended {
            unattended_work_order_blocker(
                recipe_key,
                recipe,
                state.remaining_output_space,
                workbenches,
            )
        } else {
            WorkOrderAllocationBlocker::NoWorkbenchSlot
        }
    } else if output_units_reserved_at_allocation(recipe) > state.remaining_output_space {
        WorkOrderAllocationBlocker::OutputBlocked
    } else if !missing_public_inputs.is_empty()
        && !matched_station_stock
        && !state.station_stock.is_empty()
    {
        WorkOrderAllocationBlocker::NoMatchingStationStock
    } else {
        WorkOrderAllocationBlocker::MissingPublicStock
    }
}

fn unattended_work_order_blocker(
    recipe_key: RecipeId,
    recipe: &RecipeDefinition,
    remaining_output_space: u32,
    workbenches: &[WorkstationWorkbenchSnapshot],
) -> WorkOrderAllocationBlocker {
    let matching_workbenches = workbenches.iter().filter(|workbench| {
        workbench
            .assignment
            .is_some_and(|assignment| assignment.recipe == recipe_key)
    });
    if matching_workbenches
        .clone()
        .any(|workbench| workbench.lifecycle.is_awaiting_inputs())
    {
        return WorkOrderAllocationBlocker::AwaitingUnattendedInputs;
    }

    let ready_to_unload = matching_workbenches
        .clone()
        .filter(|workbench| workbench.lifecycle.is_ready_to_unload())
        .map(|workbench| {
            let buffered_outputs = workbench.inventory.total_amount();
            if buffered_outputs > 0 {
                buffered_outputs
            } else {
                recipe.outputs.iter().map(|output| output.amount).sum()
            }
        })
        .collect::<Vec<_>>();
    if ready_to_unload
        .iter()
        .copied()
        .any(|required_output_space| required_output_space <= remaining_output_space)
    {
        return WorkOrderAllocationBlocker::ReadyToUnload;
    }
    if !ready_to_unload.is_empty() {
        return WorkOrderAllocationBlocker::UnloadOutputBlocked;
    }

    if matching_workbenches
        .clone()
        .any(|workbench| workbench.lifecycle.is_passive_processing())
    {
        return WorkOrderAllocationBlocker::PassiveProcessing;
    }

    WorkOrderAllocationBlocker::NoUnattendedSlot
}

pub fn plan_workstation_work_orders(
    recipe_catalog: &RecipeCatalog,
    demands: &[WorkstationRecipeDemand<'static>],
    capacity: &WorkstationCapacity,
    buffers: &WorkstationBuffers,
    workbenches: &[WorkstationWorkbenchSnapshot],
    perf_collector: Option<&PerformanceCollector>,
    public_amounts: &mut BTreeMap<ResourceId, u32>,
) -> WorkOrderAllocationPlan {
    let _scope = PerfTimingScope::start_with_collector(
        perf_collector,
        JOBS_WORKSTATION_ALLOCATION_GROUP,
        "plan_workstation_work_orders",
    );
    increment_workstation_planning_counter(perf_collector, "runs");
    record_workstation_planning_counter(
        perf_collector,
        "recipe_demands_total",
        u64::try_from(demands.len()).unwrap_or(u64::MAX),
    );
    record_workstation_planning_counter(
        perf_collector,
        "requested_runs_total",
        demands
            .iter()
            .map(|demand| u64::from(demand.remaining_runs))
            .sum(),
    );
    record_workstation_planning_counter(
        perf_collector,
        "unattended_active_process_slots_total",
        workbenches
            .iter()
            .filter(|workbench| workbench.lifecycle.is_passive_processing())
            .count() as u64,
    );
    record_workstation_planning_counter(
        perf_collector,
        "unattended_ready_to_unload_slots_total",
        workbenches
            .iter()
            .filter(|workbench| workbench.lifecycle.is_ready_to_unload())
            .count() as u64,
    );

    let mut state = WorkOrderAllocationPlanningState {
        station_stock: inventory_resource_amounts(buffers.input()),
        public_amounts,
        remaining_output_space: capacity.output_buffer_capacity.saturating_sub(
            buffers.output().total_amount().saturating_add(
                reserved_output_units_for_existing_workbenches(recipe_catalog, workbenches),
            ),
        ),
        free_workbench_slots: free_workbench_slots(workbenches),
    };
    let mut pending_demands = demands.to_vec();
    let mut plan = WorkOrderAllocationPlan::default();

    while !pending_demands.is_empty() {
        let mut progressed = false;

        for demand in &mut pending_demands {
            if demand.remaining_runs == 0 {
                continue;
            }

            increment_workstation_planning_counter(perf_collector, "allocation_attempts_total");

            let (station_inputs, public_inputs, missing_public_inputs, matched_station_stock) =
                planned_input_split(demand.recipe, &state.station_stock, state.public_amounts);
            let blocker = work_order_blocker_for(
                demand.recipe_key,
                demand.recipe,
                &state,
                workbenches,
                &missing_public_inputs,
                matched_station_stock,
            );
            if !matches!(
                blocker,
                WorkOrderAllocationBlocker::MissingPublicStock
                    | WorkOrderAllocationBlocker::NoMatchingStationStock
            ) {
                plan.add_blocked_run(
                    demand.recipe_key,
                    BlockedWorkOrderAllocation {
                        blocker,
                        missing_public_inputs,
                    },
                );
                continue;
            }
            if !missing_public_inputs.is_empty() {
                plan.add_blocked_run(
                    demand.recipe_key,
                    BlockedWorkOrderAllocation {
                        blocker,
                        missing_public_inputs,
                    },
                );
                continue;
            }

            let Some(workbench_slot) = state.free_workbench_slots.pop_front() else {
                plan.add_blocked_run(
                    demand.recipe_key,
                    BlockedWorkOrderAllocation {
                        blocker: if demand.recipe.workstation_execution_mode()
                            == WorkstationRecipeExecutionMode::Unattended
                        {
                            WorkOrderAllocationBlocker::NoUnattendedSlot
                        } else {
                            WorkOrderAllocationBlocker::NoWorkbenchSlot
                        },
                        missing_public_inputs: BTreeMap::new(),
                    },
                );
                continue;
            };

            for (resource, amount) in &station_inputs {
                let consumed =
                    consume_pooled_resource(&mut state.station_stock, *resource, *amount);
                debug_assert_eq!(consumed, *amount);
            }
            for (resource, amount) in &public_inputs {
                let consumed = consume_pooled_resource(state.public_amounts, *resource, *amount);
                debug_assert_eq!(consumed, *amount);
            }
            state.remaining_output_space = state
                .remaining_output_space
                .saturating_sub(output_units_reserved_at_allocation(demand.recipe));
            demand.remaining_runs -= 1;
            progressed = true;
            plan.add_allocation(WorkOrderAllocation {
                recipe: demand.recipe_key,
                workbench_slot,
                station_stock_inputs: station_inputs,
                public_inputs,
                output_units: recipe_total_output_units(demand.recipe),
            });
        }

        if !progressed {
            break;
        }
        pending_demands.retain(|demand| demand.remaining_runs > 0);
    }

    record_workstation_planning_counter(
        perf_collector,
        "committed_work_orders_total",
        u64::try_from(plan.allocations.len()).unwrap_or(u64::MAX),
    );
    record_workstation_planning_counter(
        perf_collector,
        "unattended_allocations_total",
        plan.allocations
            .iter()
            .filter(|allocation| {
                allocation
                    .recipe
                    .definition(recipe_catalog)
                    .workstation_execution_mode()
                    == WorkstationRecipeExecutionMode::Unattended
            })
            .count() as u64,
    );
    record_workstation_planning_counter(
        perf_collector,
        "blocked_work_orders_total",
        u64::try_from(plan.blocked_runs.len()).unwrap_or(u64::MAX),
    );
    for blocked in plan.blocked_runs.values() {
        let counter = match blocked.blocker {
            WorkOrderAllocationBlocker::MissingPublicStock => "blocked_missing_public_stock_total",
            WorkOrderAllocationBlocker::NoWorkbenchSlot => "blocked_no_workbench_slot_total",
            WorkOrderAllocationBlocker::NoUnattendedSlot => "blocked_no_unattended_slot_total",
            WorkOrderAllocationBlocker::AwaitingUnattendedInputs => {
                "blocked_awaiting_unattended_inputs_total"
            }
            WorkOrderAllocationBlocker::PassiveProcessing => "blocked_passive_processing_total",
            WorkOrderAllocationBlocker::ReadyToUnload => "blocked_ready_to_unload_total",
            WorkOrderAllocationBlocker::UnloadOutputBlocked => {
                "blocked_unload_output_blocked_total"
            }
            WorkOrderAllocationBlocker::OutputBlocked => "blocked_output_blocked_total",
            WorkOrderAllocationBlocker::NoMatchingStationStock => {
                "blocked_no_matching_station_stock_total"
            }
        };
        increment_workstation_planning_counter(perf_collector, counter);
    }

    plan
}

fn can_plan_workstation_input_run(
    recipe: &RecipeDefinition,
    buffered_inputs: &BTreeMap<ResourceId, u32>,
    public_amounts: &BTreeMap<ResourceId, u32>,
    remaining_input_capacity: u32,
    remaining_output_space: u32,
) -> bool {
    if recipe_total_output_units(recipe) > remaining_output_space {
        return false;
    }

    let mut required_public = 0;
    for input in recipe.inputs {
        let buffered = buffered_inputs
            .get(&input.resource)
            .copied()
            .unwrap_or_default();
        let needed_public = input.amount.saturating_sub(buffered);
        let available_public = public_amounts
            .get(&input.resource)
            .copied()
            .unwrap_or_default();
        if needed_public > available_public {
            return false;
        }
        required_public += needed_public;
    }

    required_public <= remaining_input_capacity
}

struct WorkstationInputPlanningState<'a> {
    buffered_inputs: BTreeMap<ResourceId, u32>,
    public_amounts: &'a mut BTreeMap<ResourceId, u32>,
    remaining_input_capacity: u32,
    remaining_output_space: u32,
}

#[allow(dead_code)]
struct RecipeExecutionPlanningState {
    buffered_inputs: BTreeMap<ResourceId, u32>,
    remaining_output_space: u32,
    remaining_slots: u32,
}

struct PortableRecipeExecutionPlanningState<'a> {
    public_amounts: &'a mut BTreeMap<ResourceId, u32>,
    remaining_slots: u32,
}

pub fn plan_workstation_input_batches(
    demands: &[WorkstationRecipeDemand<'static>],
    capacity: &WorkstationCapacity,
    buffers: &WorkstationBuffers,
    public_amounts: &mut BTreeMap<ResourceId, u32>,
) -> WorkstationInputBatchPlan {
    let mut state = WorkstationInputPlanningState {
        buffered_inputs: inventory_resource_amounts(buffers.input()),
        public_amounts,
        remaining_input_capacity: capacity
            .input_buffer_capacity
            .saturating_sub(buffers.input().total_amount()),
        remaining_output_space: capacity
            .output_buffer_capacity
            .saturating_sub(buffers.output().total_amount()),
    };
    let mut pending_demands = demands.to_vec();
    let mut plan = WorkstationInputBatchPlan::default();

    while !pending_demands.is_empty() {
        let mut progressed = false;

        for demand in &mut pending_demands {
            if demand.remaining_runs == 0
                || !can_plan_workstation_input_run(
                    demand.recipe,
                    &state.buffered_inputs,
                    state.public_amounts,
                    state.remaining_input_capacity,
                    state.remaining_output_space,
                )
            {
                continue;
            }

            for input in demand.recipe.inputs {
                let consumed_buffer = consume_pooled_resource(
                    &mut state.buffered_inputs,
                    input.resource,
                    input.amount,
                );
                let needed_public = input.amount.saturating_sub(consumed_buffer);
                if needed_public > 0 {
                    let consumed_public = consume_pooled_resource(
                        state.public_amounts,
                        input.resource,
                        needed_public,
                    );
                    debug_assert_eq!(consumed_public, needed_public);
                    state.remaining_input_capacity = state
                        .remaining_input_capacity
                        .saturating_sub(consumed_public);
                    plan.add_input(demand.recipe_key, input.resource, consumed_public);
                }
            }

            state.remaining_output_space = state
                .remaining_output_space
                .saturating_sub(recipe_total_output_units(demand.recipe));
            demand.remaining_runs -= 1;
            progressed = true;
        }

        if !progressed {
            record_blocked_workstation_inputs(&pending_demands, &state, &mut plan);
            break;
        }
        pending_demands.retain(|demand| demand.remaining_runs > 0);
    }

    plan
}

fn record_blocked_workstation_inputs(
    demands: &[WorkstationRecipeDemand<'static>],
    state: &WorkstationInputPlanningState<'_>,
    plan: &mut WorkstationInputBatchPlan,
) {
    for demand in demands.iter().filter(|demand| demand.remaining_runs > 0) {
        if recipe_total_output_units(demand.recipe) > state.remaining_output_space {
            continue;
        }

        let needed_public_inputs: Vec<_> = demand
            .recipe
            .inputs
            .iter()
            .filter_map(|input| {
                let buffered = state
                    .buffered_inputs
                    .get(&input.resource)
                    .copied()
                    .unwrap_or_default();
                let needed_public = input.amount.saturating_sub(buffered);
                (needed_public > 0).then_some((input.resource, needed_public))
            })
            .collect();
        if needed_public_inputs.is_empty() {
            continue;
        }

        let required_public: u32 = needed_public_inputs.iter().map(|(_, amount)| *amount).sum();
        if required_public > state.remaining_input_capacity {
            for (resource, amount) in needed_public_inputs {
                plan.add_blocked_input(
                    demand.recipe_key,
                    resource,
                    amount,
                    WorkstationInputPlanBlocker::StationStockFull,
                );
            }
            continue;
        }

        for (resource, amount) in needed_public_inputs {
            let available_public = state
                .public_amounts
                .get(&resource)
                .copied()
                .unwrap_or_default();
            if available_public < amount {
                plan.add_blocked_input(
                    demand.recipe_key,
                    resource,
                    amount,
                    WorkstationInputPlanBlocker::SourceDepleted,
                );
            }
        }
    }
}

#[allow(dead_code)]
fn can_plan_recipe_execution_run(
    recipe: &RecipeDefinition,
    buffered_inputs: &BTreeMap<ResourceId, u32>,
    remaining_output_space: u32,
) -> bool {
    if recipe_total_output_units(recipe) > remaining_output_space {
        return false;
    }

    recipe.inputs.iter().all(|input| {
        buffered_inputs
            .get(&input.resource)
            .copied()
            .unwrap_or_default()
            >= input.amount
    })
}

#[allow(dead_code)]
pub fn plan_recipe_execution_batches(
    demands: &[WorkstationRecipeDemand<'static>],
    capacity: &WorkstationCapacity,
    buffers: &WorkstationBuffers,
    available_slots: u8,
) -> RecipeExecutionBatchPlan {
    let mut state = RecipeExecutionPlanningState {
        buffered_inputs: inventory_resource_amounts(buffers.input()),
        remaining_output_space: capacity
            .output_buffer_capacity
            .saturating_sub(buffers.output().total_amount()),
        remaining_slots: u32::from(available_slots),
    };
    let mut pending_demands = demands.to_vec();
    let mut plan = RecipeExecutionBatchPlan::default();

    while !pending_demands.is_empty() {
        let mut progressed = false;

        for demand in &mut pending_demands {
            if state.remaining_slots == 0 {
                break;
            }
            if demand.remaining_runs == 0
                || !can_plan_recipe_execution_run(
                    demand.recipe,
                    &state.buffered_inputs,
                    state.remaining_output_space,
                )
            {
                continue;
            }

            for input in demand.recipe.inputs {
                let consumed = consume_pooled_resource(
                    &mut state.buffered_inputs,
                    input.resource,
                    input.amount,
                );
                debug_assert_eq!(consumed, input.amount);
            }

            state.remaining_output_space = state
                .remaining_output_space
                .saturating_sub(recipe_total_output_units(demand.recipe));
            state.remaining_slots -= 1;
            plan.add_run(demand.recipe_key);
            demand.remaining_runs -= 1;
            progressed = true;
        }

        pending_demands.retain(|demand| demand.remaining_runs > 0);
        if pending_demands.is_empty() {
            break;
        }
        if state.remaining_slots == 0 || !progressed {
            record_blocked_recipe_execution_demands(&pending_demands, &state, &mut plan);
            break;
        }
    }

    plan
}

fn can_plan_portable_recipe_run(
    recipe: &RecipeDefinition,
    public_amounts: &BTreeMap<ResourceId, u32>,
) -> bool {
    recipe.inputs.iter().all(|input| {
        public_amounts
            .get(&input.resource)
            .copied()
            .unwrap_or_default()
            >= input.amount
    })
}

pub fn plan_portable_recipe_execution_batches(
    demands: &[WorkstationRecipeDemand<'static>],
    public_amounts: &mut BTreeMap<ResourceId, u32>,
    available_slots: u8,
) -> RecipeExecutionBatchPlan {
    let mut state = PortableRecipeExecutionPlanningState {
        public_amounts,
        remaining_slots: u32::from(available_slots),
    };
    let mut pending_demands = demands.to_vec();
    let mut plan = RecipeExecutionBatchPlan::default();

    while !pending_demands.is_empty() {
        let mut progressed = false;

        for demand in &mut pending_demands {
            if state.remaining_slots == 0 {
                break;
            }
            if demand.remaining_runs == 0
                || !can_plan_portable_recipe_run(demand.recipe, state.public_amounts)
            {
                continue;
            }

            for input in demand.recipe.inputs {
                let consumed =
                    consume_pooled_resource(state.public_amounts, input.resource, input.amount);
                debug_assert_eq!(consumed, input.amount);
            }

            state.remaining_slots -= 1;
            plan.add_run(demand.recipe_key);
            demand.remaining_runs -= 1;
            progressed = true;
        }

        pending_demands.retain(|demand| demand.remaining_runs > 0);
        if pending_demands.is_empty() {
            break;
        }
        if !progressed {
            record_blocked_portable_recipe_execution_demands(&pending_demands, &state, &mut plan);
            break;
        }
        if state.remaining_slots == 0 {
            break;
        }
    }

    plan
}

#[allow(dead_code)]
fn record_blocked_recipe_execution_demands(
    demands: &[WorkstationRecipeDemand<'static>],
    state: &RecipeExecutionPlanningState,
    plan: &mut RecipeExecutionBatchPlan,
) {
    for demand in demands.iter().filter(|demand| demand.remaining_runs > 0) {
        let blocker = if state.remaining_slots == 0 {
            RecipeExecutionPlanBlocker::NoExecutionSlots
        } else if recipe_total_output_units(demand.recipe) > state.remaining_output_space {
            RecipeExecutionPlanBlocker::OutputBlocked
        } else if demand.recipe.inputs.iter().any(|input| {
            state
                .buffered_inputs
                .get(&input.resource)
                .copied()
                .unwrap_or_default()
                < input.amount
        }) {
            RecipeExecutionPlanBlocker::MissingInputs
        } else {
            continue;
        };
        plan.add_blocked_run(demand.recipe_key, blocker);
    }
}

fn record_blocked_portable_recipe_execution_demands(
    demands: &[WorkstationRecipeDemand<'static>],
    state: &PortableRecipeExecutionPlanningState<'_>,
    plan: &mut RecipeExecutionBatchPlan,
) {
    for demand in demands.iter().filter(|demand| demand.remaining_runs > 0) {
        if demand.recipe.inputs.iter().any(|input| {
            state
                .public_amounts
                .get(&input.resource)
                .copied()
                .unwrap_or_default()
                < input.amount
        }) {
            plan.add_blocked_run(demand.recipe_key, RecipeExecutionPlanBlocker::MissingInputs);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_harness::{
        buffers_with, capacity, passive_processing_workbench, pooled_amounts_with,
        ready_to_unload_workbench, recipe_demand, unassigned_workbench, workbench_state,
    };
    use super::*;
    use crate::gameplay::construction::workstation::{
        WorkstationWorkbenchLifecycle, WorkstationWorkbenchState,
    };
    use crate::gameplay::crafting::{
        COOK_FISH, CRAFT_PRIMITIVE_KNIFE, CRAFT_STONE_AXE, CRAFT_WOODEN_HARPOON, DRY_FISH,
    };
    use crate::gameplay::jobs::desired::workstation::WorkstationInputBlockedNeed;

    fn workbench_snapshot(
        slot: u8,
        lifecycle: WorkstationWorkbenchLifecycle,
        recipe: Option<RecipeId>,
        entries: &[(ResourceId, u32)],
    ) -> WorkstationWorkbenchSnapshot {
        let state = workbench_state(lifecycle, recipe, entries);
        snapshot_from_state(slot, state)
    }

    fn snapshot_from_state(
        slot: u8,
        state: WorkstationWorkbenchState,
    ) -> WorkstationWorkbenchSnapshot {
        WorkstationWorkbenchSnapshot {
            entity: Entity::from_raw_u32(u32::from(slot) + 1).unwrap(),
            slot,
            lifecycle: state.lifecycle,
            assignment: state.assignment,
            inventory: state.inventory,
            unattended_process: state.unattended_process,
        }
    }

    #[test]
    fn workstation_input_batch_planning_consumes_buffered_inputs_before_public_stock() {
        let mut public_amounts =
            pooled_amounts_with(&[(test_id("sticks"), 2), (test_id("stone"), 1)]);
        let demands = vec![
            recipe_demand(CRAFT_WOODEN_HARPOON, 2, 1),
            recipe_demand(CRAFT_PRIMITIVE_KNIFE, 1, 1),
        ];
        let capacity = capacity(1, 8, 8);
        let buffers = buffers_with(&[(test_id("sticks"), 1)], &[]);

        let plan =
            plan_workstation_input_batches(&demands, &capacity, &buffers, &mut public_amounts);

        assert_eq!(plan.amount_for(CRAFT_WOODEN_HARPOON, test_id("sticks")), 1);
        assert_eq!(plan.amount_for(CRAFT_PRIMITIVE_KNIFE, test_id("sticks")), 1);
        assert_eq!(plan.amount_for(CRAFT_PRIMITIVE_KNIFE, test_id("stone")), 1);
        assert_eq!(public_amounts.get(&test_id("sticks")), None);
        assert_eq!(public_amounts.get(&test_id("stone")), None);
    }

    #[test]
    fn workstation_input_batch_planning_sweeps_buffer_capacity_and_output_space() {
        for buffered_sticks in 0..=2 {
            for public_sticks in [0, 1, 2, 4] {
                for input_capacity in 0..=4 {
                    for output_space in 0..=2 {
                        let mut public_amounts =
                            pooled_amounts_with(&[(test_id("sticks"), public_sticks)]);
                        let demands = vec![recipe_demand(CRAFT_WOODEN_HARPOON, 2, 2)];
                        let capacity = capacity(1, buffered_sticks + input_capacity, output_space);
                        let buffers = buffers_with(&[(test_id("sticks"), buffered_sticks)], &[]);

                        let plan = plan_workstation_input_batches(
                            &demands,
                            &capacity,
                            &buffers,
                            &mut public_amounts,
                        );

                        let available_inputs =
                            buffered_sticks.saturating_add(public_sticks.min(input_capacity));
                        let expected_runs = (available_inputs / 2).min(output_space).min(2);
                        let expected_public = expected_runs
                            .saturating_mul(2)
                            .saturating_sub(buffered_sticks);
                        let context = format!(
                            "buffered={buffered_sticks}, public={public_sticks}, input_capacity={input_capacity}, output_space={output_space}"
                        );

                        assert_eq!(
                            plan.amount_for(CRAFT_WOODEN_HARPOON, test_id("sticks")),
                            expected_public,
                            "{context}"
                        );
                        assert_eq!(
                            public_amounts
                                .get(&test_id("sticks"))
                                .copied()
                                .unwrap_or_default(),
                            public_sticks.saturating_sub(expected_public),
                            "{context}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn workstation_deadlock_baseline_records_full_buffer_and_missing_input_blockers() {
        let demands = vec![recipe_demand(CRAFT_STONE_AXE, 1, 1)];
        let capacity = capacity(1, 1, 4);
        let buffers = buffers_with(&[(test_id("sticks"), 1)], &[]);
        let mut public_amounts = pooled_amounts_with(&[(test_id("stone"), 1)]);

        let input_plan =
            plan_workstation_input_batches(&demands, &capacity, &buffers, &mut public_amounts);
        let execution_plan = plan_recipe_execution_batches(&demands, &capacity, &buffers, 1);

        assert_eq!(
            input_plan.amount_for(CRAFT_STONE_AXE, test_id("stone")),
            0,
            "pre-workbench baseline should not plan direct stone delivery into full station stock"
        );
        assert_eq!(
            input_plan.blocked_need_for(CRAFT_STONE_AXE, test_id("stone")),
            Some(WorkstationInputBlockedNeed {
                amount: 1,
                blocker: WorkstationInputPlanBlocker::StationStockFull,
            })
        );
        assert_eq!(
            execution_plan.runs_for(CRAFT_STONE_AXE),
            0,
            "pre-workbench baseline should leave stone axe execution blocked when stone never enters the buffer"
        );
        assert_eq!(
            execution_plan.blocker_for(CRAFT_STONE_AXE),
            Some(RecipeExecutionPlanBlocker::MissingInputs)
        );
    }

    #[test]
    fn recipe_execution_batch_planning_respects_slots_and_buffered_inputs() {
        let demands = vec![recipe_demand(CRAFT_WOODEN_HARPOON, 2, 2)];
        let capacity = capacity(2, 8, 8);
        let buffers = buffers_with(&[(test_id("sticks"), 4)], &[]);

        let plan = plan_recipe_execution_batches(&demands, &capacity, &buffers, 1);

        assert_eq!(plan.runs_for(CRAFT_WOODEN_HARPOON), 1);
    }

    #[test]
    fn recipe_execution_batch_planning_reports_no_execution_slots_before_other_constraints() {
        let demands = vec![recipe_demand(CRAFT_WOODEN_HARPOON, 2, 1)];
        let capacity = capacity(1, 8, 1);
        let buffers = buffers_with(&[(test_id("sticks"), 2)], &[]);

        let plan = plan_recipe_execution_batches(&demands, &capacity, &buffers, 0);

        assert_eq!(plan.runs_for(CRAFT_WOODEN_HARPOON), 0);
        assert_eq!(
            plan.blocker_for(CRAFT_WOODEN_HARPOON),
            Some(RecipeExecutionPlanBlocker::NoExecutionSlots)
        );
    }

    #[test]
    fn recipe_execution_batch_planning_reports_output_blocked_when_inputs_are_ready() {
        let demands = vec![recipe_demand(CRAFT_WOODEN_HARPOON, 2, 1)];
        let capacity = capacity(1, 8, 1);
        let buffers = buffers_with(&[(test_id("sticks"), 2)], &[(test_id("wooden_harpoon"), 1)]);

        let plan = plan_recipe_execution_batches(&demands, &capacity, &buffers, 1);

        assert_eq!(plan.runs_for(CRAFT_WOODEN_HARPOON), 0);
        assert_eq!(
            plan.blocker_for(CRAFT_WOODEN_HARPOON),
            Some(RecipeExecutionPlanBlocker::OutputBlocked)
        );
    }

    #[test]
    fn recipe_execution_batch_planning_sweeps_buffered_inputs_output_space_and_slots() {
        for buffered_sticks in [0, 1, 2, 4] {
            for available_slots in 0..=2 {
                for prefilled_output in 0..=1 {
                    for output_space in 0..=2 {
                        let demands = vec![recipe_demand(CRAFT_WOODEN_HARPOON, 2, 2)];
                        let capacity = capacity(2, 8, prefilled_output + output_space);
                        let buffers = buffers_with(
                            &[(test_id("sticks"), buffered_sticks)],
                            &[(test_id("wooden_harpoon"), prefilled_output)],
                        );

                        let plan = plan_recipe_execution_batches(
                            &demands,
                            &capacity,
                            &buffers,
                            available_slots,
                        );

                        let expected_runs = (buffered_sticks / 2)
                            .min(output_space)
                            .min(u32::from(available_slots))
                            .min(2);
                        let context = format!(
                            "buffered={buffered_sticks}, slots={available_slots}, prefilled_output={prefilled_output}, output_space={output_space}"
                        );

                        assert_eq!(
                            plan.runs_for(CRAFT_WOODEN_HARPOON),
                            expected_runs,
                            "{context}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn portable_execution_batch_planning_consumes_public_stock_and_slot_budget() {
        let demands = vec![recipe_demand(CRAFT_WOODEN_HARPOON, 2, 2)];
        let mut public_amounts = pooled_amounts_with(&[(test_id("sticks"), 4)]);

        let plan = plan_portable_recipe_execution_batches(&demands, &mut public_amounts, 1);

        assert_eq!(plan.runs_for(CRAFT_WOODEN_HARPOON), 1);
        assert_eq!(public_amounts.get(&test_id("sticks")), Some(&2));
    }

    #[test]
    fn crafters_hut_full_sticks_plus_public_stone_case_still_commits_stone_axe_work_order() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let demands = vec![recipe_demand(CRAFT_STONE_AXE, 1, 1)];
        let mut public_amounts = pooled_amounts_with(&[(test_id("stone"), 1)]);

        let plan = plan_workstation_work_orders(
            &recipe_catalog,
            &demands,
            &capacity(1, 1, 4),
            &buffers_with(&[(test_id("sticks"), 1)], &[]),
            &[workbench_snapshot(
                0,
                WorkstationWorkbenchLifecycle::Unassigned,
                None,
                &[],
            )],
            None,
            &mut public_amounts,
        );

        assert_eq!(plan.allocations().len(), 1);
        assert_eq!(plan.allocations()[0].recipe, CRAFT_STONE_AXE);
        assert_eq!(plan.allocations()[0].workbench_slot, 0);
        assert_eq!(
            plan.allocations()[0]
                .station_stock_inputs
                .get(&test_id("sticks")),
            Some(&1)
        );
        assert_eq!(
            plan.allocations()[0].public_inputs.get(&test_id("stone")),
            Some(&1)
        );
        assert_eq!(public_amounts.get(&test_id("stone")), None);
    }

    #[test]
    fn work_order_allocator_round_robins_multi_run_allocations_across_free_benches() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let demands = vec![recipe_demand(CRAFT_WOODEN_HARPOON, 2, 2)];
        let mut public_amounts = pooled_amounts_with(&[(test_id("sticks"), 4)]);
        let workbenches = vec![
            workbench_snapshot(0, WorkstationWorkbenchLifecycle::Unassigned, None, &[]),
            workbench_snapshot(1, WorkstationWorkbenchLifecycle::Unassigned, None, &[]),
        ];

        let plan = plan_workstation_work_orders(
            &recipe_catalog,
            &demands,
            &capacity(1, 4, 4),
            &buffers_with(&[], &[]),
            &workbenches,
            None,
            &mut public_amounts,
        );

        assert_eq!(
            plan.allocations()
                .iter()
                .filter(|allocation| allocation.recipe == CRAFT_WOODEN_HARPOON)
                .count(),
            2
        );
        assert_eq!(
            plan.allocations()
                .iter()
                .map(|allocation| allocation.workbench_slot)
                .collect::<Vec<_>>(),
            vec![0, 1]
        );
    }

    #[test]
    fn work_order_allocator_blocks_when_existing_work_orders_occupy_all_benches() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let demands = vec![recipe_demand(CRAFT_STONE_AXE, 1, 1)];
        let mut public_amounts =
            pooled_amounts_with(&[(test_id("sticks"), 1), (test_id("stone"), 1)]);
        let occupied = workbench_snapshot(
            0,
            WorkstationWorkbenchLifecycle::Ready,
            Some(CRAFT_WOODEN_HARPOON),
            &[(test_id("sticks"), 2)],
        );

        let plan = plan_workstation_work_orders(
            &recipe_catalog,
            &demands,
            &capacity(1, 2, 4),
            &buffers_with(&[(test_id("sticks"), 1)], &[]),
            &[occupied],
            None,
            &mut public_amounts,
        );

        assert!(plan.allocations().is_empty());
        assert_eq!(
            plan.blocked_run_for(CRAFT_STONE_AXE),
            Some(&BlockedWorkOrderAllocation {
                blocker: WorkOrderAllocationBlocker::NoWorkbenchSlot,
                missing_public_inputs: BTreeMap::new(),
            })
        );
    }

    #[test]
    fn drying_rack_baseline_only_allocates_one_committed_run_with_one_workbench() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let demands = vec![recipe_demand(DRY_FISH, 6, 6)];
        let mut public_amounts = pooled_amounts_with(&[(test_id("raw_fish"), 6)]);
        let workbenches = vec![workbench_snapshot(
            0,
            WorkstationWorkbenchLifecycle::Unassigned,
            None,
            &[],
        )];

        let plan = plan_workstation_work_orders(
            &recipe_catalog,
            &demands,
            &capacity(1, 6, 6),
            &buffers_with(&[], &[]),
            &workbenches,
            None,
            &mut public_amounts,
        );

        assert_eq!(plan.allocations().len(), 1);
        assert_eq!(plan.allocations()[0].recipe, DRY_FISH);
        assert_eq!(plan.allocations()[0].workbench_slot, 0);
        assert_eq!(
            plan.allocations()[0]
                .public_inputs
                .get(&test_id("raw_fish")),
            Some(&1)
        );
        assert_eq!(public_amounts.get(&test_id("raw_fish")), Some(&5));
        assert_eq!(
            plan.blocked_run_for(DRY_FISH),
            Some(&BlockedWorkOrderAllocation {
                blocker: WorkOrderAllocationBlocker::NoUnattendedSlot,
                missing_public_inputs: BTreeMap::new(),
            })
        );
    }

    #[test]
    fn drying_rack_baseline_keeps_extra_station_stock_idle_while_the_only_bench_is_occupied() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let demands = vec![recipe_demand(DRY_FISH, 5, 5)];
        let mut public_amounts = pooled_amounts_with(&[(test_id("raw_fish"), 5)]);
        let workbenches = vec![workbench_snapshot(
            0,
            WorkstationWorkbenchLifecycle::AwaitingInputs,
            Some(DRY_FISH),
            &[],
        )];

        let plan = plan_workstation_work_orders(
            &recipe_catalog,
            &demands,
            &capacity(1, 6, 6),
            &buffers_with(&[(test_id("raw_fish"), 5)], &[]),
            &workbenches,
            None,
            &mut public_amounts,
        );

        assert!(plan.allocations().is_empty());
        assert_eq!(public_amounts.get(&test_id("raw_fish")), Some(&5));
        assert_eq!(
            plan.blocked_run_for(DRY_FISH),
            Some(&BlockedWorkOrderAllocation {
                blocker: WorkOrderAllocationBlocker::AwaitingUnattendedInputs,
                missing_public_inputs: BTreeMap::new(),
            })
        );
    }

    #[test]
    fn drying_rack_reports_passive_processing_when_the_only_bench_is_running() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let demands = vec![recipe_demand(DRY_FISH, 5, 5)];
        let mut public_amounts = pooled_amounts_with(&[(test_id("raw_fish"), 5)]);
        let workbenches = vec![snapshot_from_state(
            0,
            passive_processing_workbench(
                DRY_FISH,
                &[(test_id("raw_fish"), 1)],
                GameTimeDuration::from_hours(2),
                GameTimeDuration::from_hours(1),
                &[(test_id("dried_fish"), 1)],
            ),
        )];

        let plan = plan_workstation_work_orders(
            &recipe_catalog,
            &demands,
            &capacity(1, 6, 6),
            &buffers_with(&[(test_id("raw_fish"), 5)], &[]),
            &workbenches,
            None,
            &mut public_amounts,
        );

        assert!(plan.allocations().is_empty());
        assert_eq!(public_amounts.get(&test_id("raw_fish")), Some(&5));
        assert_eq!(
            plan.blocked_run_for(DRY_FISH),
            Some(&BlockedWorkOrderAllocation {
                blocker: WorkOrderAllocationBlocker::PassiveProcessing,
                missing_public_inputs: BTreeMap::new(),
            })
        );
    }

    #[test]
    fn drying_rack_reports_ready_to_unload_when_completed_bench_has_buffer_space() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let demands = vec![recipe_demand(DRY_FISH, 5, 5)];
        let mut public_amounts = pooled_amounts_with(&[(test_id("raw_fish"), 5)]);
        let workbenches = vec![snapshot_from_state(
            0,
            ready_to_unload_workbench(
                DRY_FISH,
                &[(test_id("dried_fish"), 1)],
                GameTimeDuration::from_hours(2),
                &[(test_id("dried_fish"), 1)],
            ),
        )];

        let plan = plan_workstation_work_orders(
            &recipe_catalog,
            &demands,
            &capacity(1, 6, 6),
            &buffers_with(&[(test_id("raw_fish"), 5)], &[]),
            &workbenches,
            None,
            &mut public_amounts,
        );

        assert!(plan.allocations().is_empty());
        assert_eq!(public_amounts.get(&test_id("raw_fish")), Some(&5));
        assert_eq!(
            plan.blocked_run_for(DRY_FISH),
            Some(&BlockedWorkOrderAllocation {
                blocker: WorkOrderAllocationBlocker::ReadyToUnload,
                missing_public_inputs: BTreeMap::new(),
            })
        );
    }

    #[test]
    fn unattended_drying_allocations_fill_all_free_slots_without_output_space() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let demands = vec![recipe_demand(DRY_FISH, 6, 6)];
        let mut public_amounts = pooled_amounts_with(&[(test_id("raw_fish"), 4)]);
        let workbenches = (0..6)
            .map(|slot| snapshot_from_state(slot, unassigned_workbench()))
            .collect::<Vec<_>>();

        let plan = plan_workstation_work_orders(
            &recipe_catalog,
            &demands,
            &WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 6,
                input_buffer_capacity: 6,
                output_buffer_capacity: 0,
            },
            &buffers_with(&[(test_id("raw_fish"), 2)], &[]),
            &workbenches,
            None,
            &mut public_amounts,
        );

        assert_eq!(plan.allocations().len(), 6);
        assert_eq!(
            plan.allocations()
                .iter()
                .map(|allocation| allocation.workbench_slot)
                .collect::<Vec<_>>(),
            vec![0, 1, 2, 3, 4, 5]
        );
        assert_eq!(
            plan.allocations()
                .iter()
                .map(|allocation| {
                    allocation
                        .station_stock_inputs
                        .get(&test_id("raw_fish"))
                        .copied()
                        .unwrap_or_default()
                })
                .sum::<u32>(),
            2
        );
        assert_eq!(
            plan.allocations()
                .iter()
                .map(|allocation| {
                    allocation
                        .public_inputs
                        .get(&test_id("raw_fish"))
                        .copied()
                        .unwrap_or_default()
                })
                .sum::<u32>(),
            4
        );
        assert_eq!(public_amounts.get(&test_id("raw_fish")), None);
        assert_eq!(plan.blocked_run_for(DRY_FISH), None);
    }

    #[test]
    fn unattended_drying_treats_processing_and_completed_slots_as_occupied() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let demands = vec![recipe_demand(DRY_FISH, 6, 6)];
        let mut public_amounts = pooled_amounts_with(&[(test_id("raw_fish"), 6)]);
        let workbenches = vec![
            snapshot_from_state(0, unassigned_workbench()),
            snapshot_from_state(1, unassigned_workbench()),
            snapshot_from_state(2, unassigned_workbench()),
            snapshot_from_state(3, unassigned_workbench()),
            snapshot_from_state(
                4,
                passive_processing_workbench(
                    DRY_FISH,
                    &[(test_id("raw_fish"), 1)],
                    GameTimeDuration::from_hours(12),
                    GameTimeDuration::from_hours(6),
                    &[(test_id("dried_fish"), 1)],
                ),
            ),
            snapshot_from_state(
                5,
                ready_to_unload_workbench(
                    DRY_FISH,
                    &[(test_id("dried_fish"), 1)],
                    GameTimeDuration::from_hours(12),
                    &[(test_id("dried_fish"), 1)],
                ),
            ),
        ];

        let plan = plan_workstation_work_orders(
            &recipe_catalog,
            &demands,
            &WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 6,
                input_buffer_capacity: 6,
                output_buffer_capacity: 0,
            },
            &buffers_with(&[], &[]),
            &workbenches,
            None,
            &mut public_amounts,
        );

        assert_eq!(plan.allocations().len(), 4);
        assert_eq!(
            plan.allocations()
                .iter()
                .map(|allocation| allocation.workbench_slot)
                .collect::<Vec<_>>(),
            vec![0, 1, 2, 3]
        );
        assert_eq!(public_amounts.get(&test_id("raw_fish")), Some(&2));
        assert_eq!(
            plan.blocked_run_for(DRY_FISH),
            Some(&BlockedWorkOrderAllocation {
                blocker: WorkOrderAllocationBlocker::UnloadOutputBlocked,
                missing_public_inputs: BTreeMap::new(),
            })
        );
    }

    #[test]
    fn work_order_allocator_preserves_competing_recipe_priority_order() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let demands = vec![
            recipe_demand(CRAFT_PRIMITIVE_KNIFE, 3, 1),
            recipe_demand(CRAFT_WOODEN_HARPOON, 2, 1),
        ];
        let mut public_amounts =
            pooled_amounts_with(&[(test_id("sticks"), 3), (test_id("stone"), 1)]);
        let workbenches = vec![
            workbench_snapshot(0, WorkstationWorkbenchLifecycle::Unassigned, None, &[]),
            workbench_snapshot(1, WorkstationWorkbenchLifecycle::Unassigned, None, &[]),
        ];

        let plan = plan_workstation_work_orders(
            &recipe_catalog,
            &demands,
            &capacity(1, 4, 4),
            &buffers_with(&[], &[]),
            &workbenches,
            None,
            &mut public_amounts,
        );

        assert_eq!(
            plan.allocations()
                .iter()
                .map(|allocation| allocation.recipe)
                .collect::<Vec<_>>(),
            vec![CRAFT_PRIMITIVE_KNIFE, CRAFT_WOODEN_HARPOON]
        );
    }

    #[test]
    fn drying_rack_reports_unload_blocked_when_completed_bench_has_no_output_space() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let demands = vec![recipe_demand(DRY_FISH, 5, 5)];
        let mut public_amounts = pooled_amounts_with(&[(test_id("raw_fish"), 5)]);
        let workbenches = vec![snapshot_from_state(
            0,
            ready_to_unload_workbench(
                DRY_FISH,
                &[(test_id("dried_fish"), 1)],
                GameTimeDuration::from_hours(2),
                &[(test_id("dried_fish"), 1)],
            ),
        )];

        let plan = plan_workstation_work_orders(
            &recipe_catalog,
            &demands,
            &capacity(1, 6, 1),
            &buffers_with(&[(test_id("raw_fish"), 5)], &[(test_id("dried_fish"), 1)]),
            &workbenches,
            None,
            &mut public_amounts,
        );

        assert!(plan.allocations().is_empty());
        assert_eq!(public_amounts.get(&test_id("raw_fish")), Some(&5));
        assert_eq!(
            plan.blocked_run_for(DRY_FISH),
            Some(&BlockedWorkOrderAllocation {
                blocker: WorkOrderAllocationBlocker::UnloadOutputBlocked,
                missing_public_inputs: BTreeMap::new(),
            })
        );
    }

    #[test]
    fn work_order_allocator_blocks_when_existing_work_orders_reserve_output_capacity() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let demands = vec![recipe_demand(CRAFT_PRIMITIVE_KNIFE, 1, 1)];
        let mut public_amounts =
            pooled_amounts_with(&[(test_id("sticks"), 1), (test_id("stone"), 1)]);
        let workbenches = vec![
            workbench_snapshot(
                0,
                WorkstationWorkbenchLifecycle::Ready,
                Some(CRAFT_WOODEN_HARPOON),
                &[(test_id("sticks"), 2)],
            ),
            workbench_snapshot(1, WorkstationWorkbenchLifecycle::Unassigned, None, &[]),
        ];

        let plan = plan_workstation_work_orders(
            &recipe_catalog,
            &demands,
            &capacity(1, 2, 1),
            &buffers_with(&[(test_id("sticks"), 1), (test_id("stone"), 1)], &[]),
            &workbenches,
            None,
            &mut public_amounts,
        );

        assert!(plan.allocations().is_empty());
        assert_eq!(
            plan.blocked_run_for(CRAFT_PRIMITIVE_KNIFE),
            Some(&BlockedWorkOrderAllocation {
                blocker: WorkOrderAllocationBlocker::OutputBlocked,
                missing_public_inputs: BTreeMap::new(),
            })
        );
    }

    #[test]
    fn work_order_allocator_distinguishes_missing_public_stock_from_irrelevant_station_stock() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let demands = vec![recipe_demand(CRAFT_STONE_AXE, 1, 1)];
        let workbenches = vec![workbench_snapshot(
            0,
            WorkstationWorkbenchLifecycle::Unassigned,
            None,
            &[],
        )];

        let mut missing_public = pooled_amounts_with(&[]);
        let missing_public_plan = plan_workstation_work_orders(
            &recipe_catalog,
            &demands,
            &capacity(1, 1, 4),
            &buffers_with(&[(test_id("sticks"), 1)], &[]),
            &workbenches,
            None,
            &mut missing_public,
        );
        assert_eq!(
            missing_public_plan.blocked_run_for(CRAFT_STONE_AXE),
            Some(&BlockedWorkOrderAllocation {
                blocker: WorkOrderAllocationBlocker::MissingPublicStock,
                missing_public_inputs: [(test_id("stone"), 1)].into_iter().collect(),
            })
        );

        let mut irrelevant_station_stock = pooled_amounts_with(&[]);
        let irrelevant_station_stock_plan = plan_workstation_work_orders(
            &recipe_catalog,
            &demands,
            &capacity(1, 1, 4),
            &buffers_with(&[(test_id("wood_logs"), 1)], &[]),
            &workbenches,
            None,
            &mut irrelevant_station_stock,
        );
        assert_eq!(
            irrelevant_station_stock_plan.blocked_run_for(CRAFT_STONE_AXE),
            Some(&BlockedWorkOrderAllocation {
                blocker: WorkOrderAllocationBlocker::NoMatchingStationStock,
                missing_public_inputs: [(test_id("sticks"), 1), (test_id("stone"), 1)]
                    .into_iter()
                    .collect(),
            })
        );
    }

    #[test]
    fn campfire_attended_work_orders_still_allocate_when_output_space_is_available() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let demands = vec![recipe_demand(COOK_FISH, 1, 1)];
        let mut public_amounts = pooled_amounts_with(&[]);

        let plan = plan_workstation_work_orders(
            &recipe_catalog,
            &demands,
            &capacity(1, 1, 1),
            &buffers_with(&[(test_id("raw_fish"), 1)], &[]),
            &[workbench_snapshot(
                0,
                WorkstationWorkbenchLifecycle::Unassigned,
                None,
                &[],
            )],
            None,
            &mut public_amounts,
        );

        assert_eq!(plan.allocations().len(), 1);
        assert_eq!(plan.allocations()[0].recipe, COOK_FISH);
        assert_eq!(plan.allocations()[0].workbench_slot, 0);
        assert_eq!(plan.allocations()[0].output_units, 1);
        assert_eq!(plan.blocked_run_for(COOK_FISH), None);
    }

    #[test]
    fn campfire_attended_work_orders_still_require_output_capacity() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let demands = vec![recipe_demand(COOK_FISH, 1, 1)];
        let mut public_amounts = pooled_amounts_with(&[]);

        let plan = plan_workstation_work_orders(
            &recipe_catalog,
            &demands,
            &capacity(1, 1, 1),
            &buffers_with(&[(test_id("raw_fish"), 1)], &[(test_id("cooked_fish"), 1)]),
            &[workbench_snapshot(
                0,
                WorkstationWorkbenchLifecycle::Unassigned,
                None,
                &[],
            )],
            None,
            &mut public_amounts,
        );

        assert!(plan.allocations().is_empty());
        assert_eq!(
            plan.blocked_run_for(COOK_FISH),
            Some(&BlockedWorkOrderAllocation {
                blocker: WorkOrderAllocationBlocker::OutputBlocked,
                missing_public_inputs: BTreeMap::new(),
            })
        );
    }

    #[test]
    fn campfire_baseline_attended_cooking_stays_limited_by_execution_slot_budget() {
        let demands = vec![recipe_demand(COOK_FISH, 6, 6)];
        let capacity = capacity(1, 6, 6);
        let buffers = buffers_with(&[(test_id("raw_fish"), 6)], &[]);

        let plan = plan_recipe_execution_batches(&demands, &capacity, &buffers, 1);

        assert_eq!(plan.runs_for(COOK_FISH), 1);
        assert_eq!(
            plan.blocker_for(COOK_FISH),
            Some(RecipeExecutionPlanBlocker::NoExecutionSlots)
        );
    }

    #[test]
    fn campfire_attended_cooking_remains_single_bench_by_design_after_drying_tuning() {
        let recipe_catalog = crate::prelude::test_recipe_catalog();
        let demands = vec![recipe_demand(COOK_FISH, 6, 6)];
        let mut public_amounts = pooled_amounts_with(&[(test_id("raw_fish"), 6)]);
        let workbenches = vec![workbench_snapshot(
            0,
            WorkstationWorkbenchLifecycle::Unassigned,
            None,
            &[],
        )];

        let plan = plan_workstation_work_orders(
            &recipe_catalog,
            &demands,
            &capacity(1, 6, 4),
            &buffers_with(&[], &[]),
            &workbenches,
            None,
            &mut public_amounts,
        );

        assert_eq!(plan.allocations().len(), 1);
        assert_eq!(plan.allocations()[0].recipe, COOK_FISH);
        assert_eq!(plan.allocations()[0].workbench_slot, 0);
        assert_eq!(
            plan.allocations()[0]
                .public_inputs
                .get(&test_id("raw_fish")),
            Some(&1)
        );
        assert_eq!(public_amounts.get(&test_id("raw_fish")), Some(&5));
        assert_eq!(
            plan.blocked_run_for(COOK_FISH),
            Some(&BlockedWorkOrderAllocation {
                blocker: WorkOrderAllocationBlocker::NoWorkbenchSlot,
                missing_public_inputs: BTreeMap::new(),
            })
        );
    }
}
