use crate::gameplay::ai::{
    ExecuteActivity, finish_activity_execution, finish_activity_execution_with_completed_job,
    reservation_purposes,
};
use crate::gameplay::construction::workstation::{
    UnattendedRecipeProcess, WorkstationBufferEntities, WorkstationWorkbench,
    WorkstationWorkbenchAssignment, WorkstationWorkbenchLifecycle, WorkstationWorkbenchOwner,
};
use crate::gameplay::economy::{
    FreshInventoryContext, add_worker_fresh_inventory_cmd, require_storage_role,
    take_inventory_resource, take_worker_inventory,
};
use crate::gameplay::testing::performance::{AppPerformanceCollector, PerfTimingScope};
use crate::prelude::*;

const CRAFTING_UNATTENDED_PROCESS_TIMERS_GROUP: &str = "CraftingUnattendedProcessTimers";

#[derive(SystemParam)]
struct InventoryParams<'w, 's> {
    citizens: Query<'w, 's, &'static mut Inventory, With<Citizen>>,
    storages: Query<'w, 's, &'static mut Inventory, Without<Citizen>>,
    storage_accesses: Query<'w, 's, &'static StorageAccess, Without<Citizen>>,
}

#[derive(SystemParam)]
struct WorkstationParams<'w, 's> {
    buffer_entities: Query<'w, 's, &'static WorkstationBufferEntities>,
    capacities: Query<'w, 's, &'static WorkstationCapacity>,
    workbench_assignments: Query<'w, 's, &'static WorkstationWorkbenchAssignment>,
    workbench_lifecycles: Query<'w, 's, &'static WorkstationWorkbenchLifecycle>,
    workbench_owners: Query<'w, 's, &'static WorkstationWorkbenchOwner>,
}

#[derive(Clone, Copy)]
struct ExecutionGameTime {
    current_time: GameTime,
    config: GameTimeConfig,
}

#[derive(Clone, Copy)]
struct RecipeWorkTarget {
    workstation: Entity,
    workbench: Entity,
    recipe: RecipeId,
}

#[derive(Clone, Copy)]
struct PortableRecipeWorkTarget {
    worker: Entity,
    recipe: RecipeId,
}

pub fn register_activity_observers(app: &mut App) {
    app.add_observer(observe_recipe_work)
        .add_observer(observe_start_unattended_recipe_process)
        .add_observer(observe_unload_unattended_recipe_output)
        .add_observer(observe_portable_recipe_work);
}

pub fn advance_unattended_recipe_process_timers(
    mut commands: Commands,
    tick: EconomyTickContext,
    resource_catalog: Res<ResourceCatalog>,
    economy_tuning: Option<Res<EconomyTuning>>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut workbenches: Query<
        (
            Entity,
            &mut Inventory,
            &mut WorkstationWorkbenchLifecycle,
            &WorkstationWorkbenchOwner,
            &mut UnattendedRecipeProcess,
        ),
        With<WorkstationWorkbench>,
    >,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = PerfTimingScope::start_with_collector(
        perf_collector,
        CRAFTING_UNATTENDED_PROCESS_TIMERS_GROUP,
        "advance_unattended_recipe_process_timers",
    );
    let delta = tick.game_time_delta();
    let tuning = economy_tuning
        .as_deref()
        .copied()
        .unwrap_or_else(|| *EconomyTuning::fallback());
    let freshness = FreshInventoryContext::new(
        tick.current_time(),
        tick.game_time_config(),
        &resource_catalog,
        &tuning,
    );
    let mut dirty_workstations = HashSet::new();
    let mut passive_slots = 0u64;
    let mut completed_slots = 0u64;

    for (workbench, mut inventory, mut lifecycle, owner, mut process) in &mut workbenches {
        if (*lifecycle).is_passive_processing() {
            passive_slots += 1;
            process.timer.advance(delta);
            if process.timer.is_complete() {
                completed_slots += 1;
                for output in process.expected_outputs() {
                    inventory.add(
                        output.resource,
                        output.amount,
                        freshness.current_time,
                        freshness.config,
                        freshness.catalog,
                        freshness.tuning,
                    );
                }
                *lifecycle = WorkstationWorkbenchLifecycle::ReadyToUnload;
                commands
                    .entity(workbench)
                    .remove::<UnattendedRecipeProcess>();
                dirty_workstations.insert(owner.workstation());
            }
        }
    }
    if let Some(perf_collector) = perf_collector {
        perf_collector.record_counter(CRAFTING_UNATTENDED_PROCESS_TIMERS_GROUP, "runs", 1);
        perf_collector.record_counter(
            CRAFTING_UNATTENDED_PROCESS_TIMERS_GROUP,
            "passive_slots_total",
            passive_slots,
        );
        perf_collector.record_counter(
            CRAFTING_UNATTENDED_PROCESS_TIMERS_GROUP,
            "completed_slots_total",
            completed_slots,
        );
        perf_collector.record_counter(
            CRAFTING_UNATTENDED_PROCESS_TIMERS_GROUP,
            "dirty_workstations_total",
            dirty_workstations.len() as u64,
        );
    }
    crate::gameplay::settlement::queue_jobs_planning_inputs_dirty_entities(
        &mut commands,
        dirty_workstations,
    );
}

#[allow(clippy::too_many_arguments)]
fn observe_recipe_work(
    trigger: On<ExecuteActivity<PerformRecipeWork>>,
    mut commands: Commands,
    mut abandonment: MessageWriter<PlanAbandonment>,
    mut release_requests: MessageWriter<ReleaseWorkerReservationsRequest>,
    game_time: Option<Res<GameTime>>,
    game_time_config: Option<Res<GameTimeConfig>>,
    economy_tuning: Option<Res<EconomyTuning>>,
    recipe_catalog: Option<Res<RecipeCatalog>>,
    resource_catalog: Res<ResourceCatalog>,
    mut inventories: InventoryParams,
    workstations: WorkstationParams,
) {
    let event = &trigger.activity;
    let timing = ExecutionGameTime {
        current_time: game_time.map(|game_time| *game_time).unwrap_or_default(),
        config: game_time_config.map(|config| *config).unwrap_or_default(),
    };
    let tuning = economy_tuning
        .as_deref()
        .copied()
        .unwrap_or_else(|| *EconomyTuning::fallback());
    let result = match recipe_catalog.as_deref() {
        Some(catalog) => execute_recipe_work_primitive(
            &mut commands,
            RecipeWorkTarget {
                workstation: event.workstation,
                workbench: event.workbench,
                recipe: event.recipe,
            },
            catalog,
            FreshInventoryContext::new(
                timing.current_time,
                &timing.config,
                &resource_catalog,
                &tuning,
            ),
            &mut inventories,
            &workstations,
        ),
        None => Err(ActivityFailureReason::UnsupportedRecipe),
    };
    if result.is_ok() {
        crate::gameplay::settlement::queue_jobs_planning_inputs_dirty_entities(
            &mut commands,
            [event.workstation],
        );
    }
    if result.is_ok() && workstations.buffer_entities.get(event.workstation).is_ok() {
        request_worker_reservation_release(
            &mut release_requests,
            trigger.agent,
            ReservationKind::Source,
            if event.workbench == event.workstation {
                event.workstation
            } else {
                event.workbench
            },
            &[if event.workbench == event.workstation {
                reservation_purposes::RECIPE_INPUT_SOURCE
            } else {
                reservation_purposes::WORKBENCH_INPUT_SOURCE
            }],
            None,
        );
        request_worker_reservation_release(
            &mut release_requests,
            trigger.agent,
            ReservationKind::Destination,
            if event.workbench == event.workstation {
                event.workstation
            } else {
                event.workbench
            },
            &[if event.workbench == event.workstation {
                reservation_purposes::RECIPE_OUTPUT_CAPACITY
            } else {
                reservation_purposes::WORK_ORDER_OUTPUT_CAPACITY
            }],
            None,
        );
    }
    finish_activity_execution(&mut commands, &mut abandonment, trigger.agent, result);
}

#[allow(clippy::too_many_arguments)]
fn observe_portable_recipe_work(
    trigger: On<ExecuteActivity<PerformPortableRecipeWork>>,
    mut commands: Commands,
    mut abandonment: MessageWriter<PlanAbandonment>,
    game_time: Option<Res<GameTime>>,
    game_time_config: Option<Res<GameTimeConfig>>,
    economy_tuning: Option<Res<EconomyTuning>>,
    recipe_catalog: Option<Res<RecipeCatalog>>,
    resource_catalog: Res<ResourceCatalog>,
    mut inventories: InventoryParams,
) {
    let event = &trigger.activity;
    let timing = ExecutionGameTime {
        current_time: game_time.map(|game_time| *game_time).unwrap_or_default(),
        config: game_time_config.map(|config| *config).unwrap_or_default(),
    };
    let tuning = economy_tuning
        .as_deref()
        .copied()
        .unwrap_or_else(|| *EconomyTuning::fallback());
    let result = match recipe_catalog.as_deref() {
        Some(catalog) => execute_portable_recipe_work_primitive(
            &mut commands,
            PortableRecipeWorkTarget {
                worker: trigger.agent,
                recipe: event.recipe,
            },
            catalog,
            FreshInventoryContext::new(
                timing.current_time,
                &timing.config,
                &resource_catalog,
                &tuning,
            ),
            &mut inventories.citizens,
        ),
        None => Err(ActivityFailureReason::UnsupportedRecipe),
    };
    finish_activity_execution(&mut commands, &mut abandonment, trigger.agent, result);
}

fn observe_start_unattended_recipe_process(
    trigger: On<ExecuteActivity<StartUnattendedRecipeProcess>>,
    mut commands: Commands,
    mut abandonment: MessageWriter<PlanAbandonment>,
    mut release_requests: MessageWriter<ReleaseWorkerReservationsRequest>,
    recipe_catalog: Option<Res<RecipeCatalog>>,
    mut inventories: InventoryParams,
    workstations: WorkstationParams,
) {
    let event = &trigger.activity;
    let result = match recipe_catalog.as_deref() {
        Some(catalog) => execute_start_unattended_recipe_process_primitive(
            &mut commands,
            RecipeWorkTarget {
                workstation: event.workstation,
                workbench: event.workbench,
                recipe: event.recipe,
            },
            catalog,
            &mut inventories,
            &workstations,
        ),
        None => Err(ActivityFailureReason::UnsupportedRecipe),
    };
    if result.is_ok() {
        crate::gameplay::settlement::queue_jobs_planning_inputs_dirty_entities(
            &mut commands,
            [event.workstation],
        );
        request_worker_reservation_release(
            &mut release_requests,
            trigger.agent,
            ReservationKind::Source,
            if event.workbench == event.workstation {
                event.workstation
            } else {
                event.workbench
            },
            &[if event.workbench == event.workstation {
                reservation_purposes::RECIPE_INPUT_SOURCE
            } else {
                reservation_purposes::WORKBENCH_INPUT_SOURCE
            }],
            None,
        );
    }
    finish_activity_execution_with_completed_job(
        &mut commands,
        &mut abandonment,
        trigger.agent,
        result,
        event.completed_job,
    );
}

fn observe_unload_unattended_recipe_output(
    trigger: On<ExecuteActivity<UnloadUnattendedRecipeOutput>>,
    mut commands: Commands,
    mut abandonment: MessageWriter<PlanAbandonment>,
    mut release_requests: MessageWriter<ReleaseWorkerReservationsRequest>,
    recipe_catalog: Option<Res<RecipeCatalog>>,
    mut inventories: InventoryParams,
    workstations: WorkstationParams,
) {
    let event = &trigger.activity;
    let result = match recipe_catalog.as_deref() {
        Some(catalog) => execute_unload_unattended_recipe_output_primitive(
            &mut commands,
            RecipeWorkTarget {
                workstation: event.workstation,
                workbench: event.workbench,
                recipe: event.recipe,
            },
            catalog,
            &mut inventories,
            &workstations,
        ),
        None => Err(ActivityFailureReason::UnsupportedRecipe),
    };
    if result.is_ok() {
        crate::gameplay::settlement::queue_jobs_planning_inputs_dirty_entities(
            &mut commands,
            [event.workstation],
        );
        request_worker_reservation_release(
            &mut release_requests,
            trigger.agent,
            ReservationKind::Source,
            event.workbench,
            &[reservation_purposes::COMPLETED_WORKBENCH_OUTPUT_SOURCE],
            None,
        );
        request_worker_reservation_release(
            &mut release_requests,
            trigger.agent,
            ReservationKind::Destination,
            event.workstation,
            &[reservation_purposes::WORKBENCH_UNLOAD_OUTPUT_CAPACITY],
            None,
        );
    }
    finish_activity_execution(&mut commands, &mut abandonment, trigger.agent, result);
}

fn execute_recipe_work_primitive(
    commands: &mut Commands,
    target: RecipeWorkTarget,
    recipe_catalog: &RecipeCatalog,
    freshness: FreshInventoryContext<'_>,
    inventories: &mut InventoryParams<'_, '_>,
    workstations: &WorkstationParams<'_, '_>,
) -> Result<(), ActivityFailureReason> {
    let capacity = *workstations
        .capacities
        .get(target.workstation)
        .map_err(|_| ActivityFailureReason::InvalidDestination)?;
    let buffers = *workstations
        .buffer_entities
        .get(target.workstation)
        .map_err(|_| ActivityFailureReason::InvalidDestination)?;
    if target.workbench == target.workstation {
        require_storage_role(
            &inventories.storage_accesses,
            buffers.input(),
            storage_access_role_ids::WORKSTATION_INPUT_BUFFER,
            ActivityFailureReason::InvalidSource,
        )?;
        require_storage_role(
            &inventories.storage_accesses,
            buffers.output(),
            storage_access_role_ids::WORKSTATION_OUTPUT_BUFFER,
            ActivityFailureReason::InvalidDestination,
        )?;
        let [mut station_stock, mut output_buffer] = inventories
            .storages
            .get_many_mut([buffers.input(), buffers.output()])
            .map_err(|_| ActivityFailureReason::InvalidDestination)?;
        return perform_recipe_from_workstation_station_stock(
            &mut station_stock,
            &mut output_buffer,
            capacity,
            target.recipe,
            recipe_catalog,
            freshness,
        );
    }
    let assignment = workstations
        .workbench_assignments
        .get(target.workbench)
        .map_err(|_| ActivityFailureReason::InvalidSource)?;
    if assignment.recipe != target.recipe
        || workstations
            .workbench_lifecycles
            .get(target.workbench)
            .map_err(|_| ActivityFailureReason::InvalidSource)?
            != &WorkstationWorkbenchLifecycle::Ready
    {
        return Err(ActivityFailureReason::InvalidSource);
    }
    require_storage_role(
        &inventories.storage_accesses,
        target.workbench,
        storage_access_role_ids::WORKSTATION_WORKBENCH,
        ActivityFailureReason::InvalidSource,
    )?;
    require_storage_role(
        &inventories.storage_accesses,
        buffers.output(),
        storage_access_role_ids::WORKSTATION_OUTPUT_BUFFER,
        ActivityFailureReason::InvalidDestination,
    )?;
    {
        let [mut workbench_inventory, mut output_buffer] = inventories
            .storages
            .get_many_mut([target.workbench, buffers.output()])
            .map_err(|_| ActivityFailureReason::InvalidDestination)?;
        perform_recipe_at_workstation(
            commands,
            target.workbench,
            capacity,
            &mut workbench_inventory,
            &mut output_buffer,
            target.recipe,
            recipe_catalog,
            freshness,
        )?;
    }
    Ok(())
}

fn execute_start_unattended_recipe_process_primitive(
    commands: &mut Commands,
    target: RecipeWorkTarget,
    recipe_catalog: &RecipeCatalog,
    inventories: &mut InventoryParams<'_, '_>,
    workstations: &WorkstationParams<'_, '_>,
) -> Result<(), ActivityFailureReason> {
    let _ = workstations
        .buffer_entities
        .get(target.workstation)
        .map_err(|_| ActivityFailureReason::InvalidSource)?;
    let assignment = workstations
        .workbench_assignments
        .get(target.workbench)
        .map_err(|_| ActivityFailureReason::InvalidSource)?;
    if assignment.recipe != target.recipe
        || workstations
            .workbench_lifecycles
            .get(target.workbench)
            .map_err(|_| ActivityFailureReason::InvalidSource)?
            != &WorkstationWorkbenchLifecycle::Ready
    {
        return Err(ActivityFailureReason::InvalidSource);
    }
    require_storage_role(
        &inventories.storage_accesses,
        target.workbench,
        storage_access_role_ids::WORKSTATION_WORKBENCH,
        ActivityFailureReason::InvalidSource,
    )?;
    let mut workbench_inventory = inventories
        .storages
        .get_mut(target.workbench)
        .map_err(|_| ActivityFailureReason::InvalidSource)?;
    start_unattended_recipe_process_at_workbench(
        commands,
        target.workbench,
        &mut workbench_inventory,
        target.recipe,
        recipe_catalog,
    )
}

fn execute_unload_unattended_recipe_output_primitive(
    commands: &mut Commands,
    target: RecipeWorkTarget,
    recipe_catalog: &RecipeCatalog,
    inventories: &mut InventoryParams<'_, '_>,
    workstations: &WorkstationParams<'_, '_>,
) -> Result<(), ActivityFailureReason> {
    let capacity = *workstations
        .capacities
        .get(target.workstation)
        .map_err(|_| ActivityFailureReason::InvalidDestination)?;
    let buffers = *workstations
        .buffer_entities
        .get(target.workstation)
        .map_err(|_| ActivityFailureReason::InvalidDestination)?;
    let owner = workstations
        .workbench_owners
        .get(target.workbench)
        .map_err(|_| ActivityFailureReason::InvalidSource)?;
    if owner.workstation() != target.workstation {
        return Err(ActivityFailureReason::InvalidSource);
    }
    let assignment = workstations
        .workbench_assignments
        .get(target.workbench)
        .map_err(|_| ActivityFailureReason::InvalidSource)?;
    if assignment.recipe != target.recipe
        || workstations
            .workbench_lifecycles
            .get(target.workbench)
            .map_err(|_| ActivityFailureReason::InvalidSource)?
            != &WorkstationWorkbenchLifecycle::ReadyToUnload
    {
        return Err(ActivityFailureReason::InvalidSource);
    }
    require_storage_role(
        &inventories.storage_accesses,
        target.workbench,
        storage_access_role_ids::WORKSTATION_WORKBENCH,
        ActivityFailureReason::InvalidSource,
    )?;
    require_storage_role(
        &inventories.storage_accesses,
        buffers.output(),
        storage_access_role_ids::WORKSTATION_OUTPUT_BUFFER,
        ActivityFailureReason::InvalidDestination,
    )?;
    let recipe = recipe_definition(recipe_catalog, target.recipe)
        .ok_or(ActivityFailureReason::UnsupportedRecipe)?;
    let [mut workbench_inventory, mut output_buffer] = inventories
        .storages
        .get_many_mut([target.workbench, buffers.output()])
        .map_err(|_| ActivityFailureReason::InvalidDestination)?;
    for output in recipe.outputs {
        if workbench_inventory.amount(output.resource) < output.amount {
            return Err(ActivityFailureReason::MissingResource);
        }
    }
    let output_amount: u32 = recipe.outputs.iter().map(|output| output.amount).sum();
    let available_space = capacity
        .output_buffer_capacity
        .saturating_sub(output_buffer.total_amount());
    if output_amount > available_space {
        return Err(ActivityFailureReason::InvalidDestination);
    }
    for output in recipe.outputs {
        let moved =
            take_inventory_resource(&mut workbench_inventory, output.resource, output.amount);
        output_buffer.add_stacks(output.resource, moved);
    }
    commands
        .entity(target.workbench)
        .insert(WorkstationWorkbenchLifecycle::Unassigned)
        .remove::<(WorkstationWorkbenchAssignment, UnattendedRecipeProcess)>();
    Ok(())
}

fn perform_recipe_from_workstation_station_stock(
    station_stock: &mut Inventory,
    output_buffer: &mut Inventory,
    capacity: WorkstationCapacity,
    recipe: RecipeId,
    recipe_catalog: &RecipeCatalog,
    freshness: FreshInventoryContext<'_>,
) -> Result<(), ActivityFailureReason> {
    let recipe = recipe_definition(recipe_catalog, recipe)
        .ok_or(ActivityFailureReason::UnsupportedRecipe)?;

    for input in recipe.inputs {
        if station_stock.amount(input.resource) < input.amount {
            return Err(ActivityFailureReason::MissingResource);
        }
    }

    let output_amount: u32 = recipe.outputs.iter().map(|output| output.amount).sum();
    let available_space = capacity
        .output_buffer_capacity
        .saturating_sub(output_buffer.total_amount());
    if output_amount > available_space {
        return Err(ActivityFailureReason::InvalidDestination);
    }

    for input in recipe.inputs {
        let _ = station_stock.remove(input.resource, input.amount);
    }
    for output in recipe.outputs {
        output_buffer.add(
            output.resource,
            output.amount,
            freshness.current_time,
            freshness.config,
            freshness.catalog,
            freshness.tuning,
        );
    }

    Ok(())
}

fn execute_portable_recipe_work_primitive(
    commands: &mut Commands,
    target: PortableRecipeWorkTarget,
    recipe_catalog: &RecipeCatalog,
    freshness: FreshInventoryContext<'_>,
    citizen_inventories: &mut Query<&mut Inventory, With<Citizen>>,
) -> Result<(), ActivityFailureReason> {
    let mut inventory = citizen_inventories.get_mut(target.worker).ok();
    perform_recipe_portably(
        commands,
        target.worker,
        inventory.as_deref_mut(),
        target.recipe,
        recipe_catalog,
        freshness,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn perform_recipe_at_workstation(
    commands: &mut Commands,
    workbench: Entity,
    capacity: WorkstationCapacity,
    workbench_inventory: &mut Inventory,
    output_buffer: &mut Inventory,
    recipe: RecipeId,
    recipe_catalog: &RecipeCatalog,
    freshness: FreshInventoryContext<'_>,
) -> Result<(), ActivityFailureReason> {
    let recipe = recipe_definition(recipe_catalog, recipe)
        .ok_or(ActivityFailureReason::UnsupportedRecipe)?;

    for input in recipe.inputs {
        if workbench_inventory.amount(input.resource) < input.amount {
            return Err(ActivityFailureReason::MissingResource);
        }
    }

    let output_amount: u32 = recipe.outputs.iter().map(|output| output.amount).sum();
    let available_space = capacity
        .output_buffer_capacity
        .saturating_sub(output_buffer.total_amount());
    if output_amount > available_space {
        return Err(ActivityFailureReason::InvalidDestination);
    }

    for input in recipe.inputs {
        let _ = workbench_inventory.remove(input.resource, input.amount);
    }
    for output in recipe.outputs {
        output_buffer.add(
            output.resource,
            output.amount,
            freshness.current_time,
            freshness.config,
            freshness.catalog,
            freshness.tuning,
        );
    }
    commands
        .entity(workbench)
        .insert(WorkstationWorkbenchLifecycle::Unassigned)
        .remove::<(WorkstationWorkbenchAssignment, UnattendedRecipeProcess)>();

    Ok(())
}

pub fn start_unattended_recipe_process_at_workbench(
    commands: &mut Commands,
    workbench: Entity,
    workbench_inventory: &mut Inventory,
    recipe_id: RecipeId,
    recipe_catalog: &RecipeCatalog,
) -> Result<(), ActivityFailureReason> {
    let recipe = recipe_definition(recipe_catalog, recipe_id)
        .ok_or(ActivityFailureReason::UnsupportedRecipe)?;
    let passive_duration = recipe
        .unattended_passive_work_duration()
        .ok_or(ActivityFailureReason::InvalidSource)?;

    for input in recipe.inputs {
        if workbench_inventory.amount(input.resource) < input.amount {
            return Err(ActivityFailureReason::MissingResource);
        }
    }
    for input in recipe.inputs {
        let _ = workbench_inventory.remove(input.resource, input.amount);
    }

    commands.entity(workbench).insert((
        WorkstationWorkbenchLifecycle::PassiveProcessing,
        UnattendedRecipeProcess::from_duration(
            recipe_id,
            passive_duration,
            recipe.outputs.to_vec(),
        ),
    ));

    Ok(())
}

pub fn perform_recipe_portably(
    commands: &mut Commands,
    worker: Entity,
    mut worker_inventory: Option<&mut Inventory>,
    recipe: RecipeId,
    recipe_catalog: &RecipeCatalog,
    freshness: FreshInventoryContext<'_>,
) -> Result<(), ActivityFailureReason> {
    let recipe = recipe_definition(recipe_catalog, recipe)
        .ok_or(ActivityFailureReason::UnsupportedRecipe)?;

    for input in recipe.inputs {
        let carried = worker_inventory
            .as_deref()
            .map_or(0, |inventory| inventory.amount(input.resource));
        if carried < input.amount {
            return Err(ActivityFailureReason::MissingResource);
        }
    }

    for input in recipe.inputs {
        take_worker_inventory(
            worker_inventory.as_deref_mut(),
            input.resource,
            input.amount,
        );
    }
    for output in recipe.outputs {
        add_worker_fresh_inventory_cmd(
            commands,
            worker,
            worker_inventory.as_deref_mut(),
            output.resource,
            output.amount,
            freshness,
        );
    }
    crate::gameplay::settlement::queue_jobs_planning_inputs_dirty_entities(commands, [worker]);

    Ok(())
}

#[cfg(test)]
mod tests {

    use super::*;

    fn observer_test_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<PlanAbandonment>()
            .add_message::<ReleaseWorkerReservationsRequest>()
            .insert_resource(test_recipe_catalog())
            .insert_resource(test_resource_catalog())
            .insert_resource(test_economy_tuning());
        register_activity_observers(&mut app);
        app
    }

    fn drain_release_requests(app: &mut App) -> Vec<ReleaseWorkerReservationsRequest> {
        app.world_mut()
            .resource_mut::<Messages<ReleaseWorkerReservationsRequest>>()
            .drain()
            .collect()
    }

    fn drain_abandonments(app: &mut App) -> Vec<PlanAbandonment> {
        app.world_mut()
            .resource_mut::<Messages<PlanAbandonment>>()
            .drain()
            .collect()
    }

    fn spawn_unattended_unload_fixture(
        world: &mut World,
        output_buffer_capacity: u32,
        output_buffer_inventory: Inventory,
        workbench_inventory: Inventory,
        lifecycle: WorkstationWorkbenchLifecycle,
        recipe: RecipeId,
    ) -> (Entity, Entity) {
        let workstation = world
            .spawn(WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: 4,
                output_buffer_capacity,
            })
            .id();
        let (_, workbenches) = crate::gameplay::construction::install_workstation_storage_entities(
            world,
            workstation,
            None,
            crate::gameplay::construction::workstation::WorkstationBuffers::default(),
            [
                crate::gameplay::construction::workstation::WorkstationWorkbenchState {
                    lifecycle,
                    assignment: Some(WorkstationWorkbenchAssignment { recipe }),
                    inventory: workbench_inventory,
                    unattended_process: None,
                },
            ],
        );
        let workbench = workbenches.as_slice()[0];
        let output = world
            .entity(workstation)
            .get::<WorkstationBufferEntities>()
            .expect("fixture should create workstation buffers")
            .output();
        *world
            .get_mut::<Inventory>(output)
            .expect("fixture should create output inventory") = output_buffer_inventory;
        (workstation, workbench)
    }

    #[test]
    fn recipe_work_rejects_invalid_workstation_buffer_roles() {
        let mut world = World::new();
        let input = world
            .spawn((
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("raw_fish"), 1);
                    inventory
                },
                StorageAccess::Restricted,
            ))
            .id();
        let output = world
            .spawn((Inventory::default(), StorageAccess::CommittedDestination))
            .id();
        let workstation = world
            .spawn((
                WorkstationBufferEntities::new(input, output),
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 6,
                    output_buffer_capacity: 4,
                },
            ))
            .id();

        let recipe_catalog = test_recipe_catalog();
        let resource_catalog = test_resource_catalog();
        let economy_tuning = test_economy_tuning();
        let mut state: SystemState<(Commands, InventoryParams, WorkstationParams)> =
            SystemState::new(&mut world);
        let result = {
            let (mut commands, mut inventories, workstations) = state.get_mut(&mut world);
            execute_recipe_work_primitive(
                &mut commands,
                RecipeWorkTarget {
                    workstation,
                    workbench: input,
                    recipe: COOK_FISH,
                },
                &recipe_catalog,
                FreshInventoryContext::new(
                    GameTime::default(),
                    &GameTimeConfig::default(),
                    &resource_catalog,
                    &economy_tuning,
                ),
                &mut inventories,
                &workstations,
            )
        };
        state.apply(&mut world);

        assert_eq!(result, Err(ActivityFailureReason::InvalidSource));
        assert_eq!(
            world
                .entity(input)
                .get::<Inventory>()
                .unwrap()
                .amount(test_id("raw_fish")),
            1
        );
        assert_eq!(
            world
                .entity(output)
                .get::<Inventory>()
                .unwrap()
                .total_amount(),
            0
        );
    }

    #[test]
    fn workbench_lifecycle_transient_execution_failure_keeps_ready_state_for_retry() {
        let mut world = World::new();
        let recipe_catalog = test_recipe_catalog();
        let resource_catalog = test_resource_catalog();
        let economy_tuning = test_economy_tuning();
        let workbench = world
            .spawn((
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 2);
                    inventory
                },
                WorkstationWorkbenchLifecycle::Ready,
                WorkstationWorkbenchAssignment {
                    recipe: CRAFT_WOODEN_HARPOON,
                },
            ))
            .id();
        let mut output = Inventory::default();

        let mut state = SystemState::<(Commands, Query<&mut Inventory>)>::new(&mut world);
        let result = {
            let (mut commands, mut inventories) = state.get_mut(&mut world);
            let mut workbench_inventory = inventories.get_mut(workbench).unwrap();
            perform_recipe_at_workstation(
                &mut commands,
                workbench,
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 4,
                    output_buffer_capacity: 0,
                },
                &mut workbench_inventory,
                &mut output,
                CRAFT_WOODEN_HARPOON,
                &recipe_catalog,
                FreshInventoryContext::new(
                    GameTime::default(),
                    &GameTimeConfig::default(),
                    &resource_catalog,
                    &economy_tuning,
                ),
            )
        };
        state.apply(&mut world);

        assert_eq!(result, Err(ActivityFailureReason::InvalidDestination));
        assert_eq!(
            world
                .entity(workbench)
                .get::<WorkstationWorkbenchLifecycle>(),
            Some(&WorkstationWorkbenchLifecycle::Ready)
        );
        assert_eq!(
            world
                .entity(workbench)
                .get::<WorkstationWorkbenchAssignment>(),
            Some(&WorkstationWorkbenchAssignment {
                recipe: CRAFT_WOODEN_HARPOON,
            })
        );
        assert_eq!(
            world
                .entity(workbench)
                .get::<Inventory>()
                .unwrap()
                .amount(test_id("sticks")),
            2
        );
        assert_eq!(output.total_amount(), 0);
    }

    #[test]
    fn completed_workbench_recipe_clears_unattended_process_state() {
        let mut world = World::new();
        let recipe_catalog = test_recipe_catalog();
        let resource_catalog = test_resource_catalog();
        let economy_tuning = test_economy_tuning();
        let workbench = world
            .spawn((
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("raw_fish"), 1);
                    inventory
                },
                WorkstationWorkbenchLifecycle::ReadyToUnload,
                WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::DRY_FISH,
                },
                UnattendedRecipeProcess::from_duration(
                    crate::gameplay::crafting::DRY_FISH,
                    GameTimeDuration::from_hours(12),
                    vec![ResourceAmount::new(test_id("dried_fish"), 1)],
                ),
            ))
            .id();
        let mut output = Inventory::default();

        let mut state = SystemState::<(Commands, Query<&mut Inventory>)>::new(&mut world);
        let result = {
            let (mut commands, mut inventories) = state.get_mut(&mut world);
            let mut workbench_inventory = inventories.get_mut(workbench).unwrap();
            perform_recipe_at_workstation(
                &mut commands,
                workbench,
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 4,
                    output_buffer_capacity: 4,
                },
                &mut workbench_inventory,
                &mut output,
                crate::gameplay::crafting::DRY_FISH,
                &recipe_catalog,
                FreshInventoryContext::new(
                    GameTime::default(),
                    &GameTimeConfig::default(),
                    &resource_catalog,
                    &economy_tuning,
                ),
            )
        };
        state.apply(&mut world);

        assert_eq!(result, Ok(()));
        assert!(
            world
                .entity(workbench)
                .get::<UnattendedRecipeProcess>()
                .is_none()
        );
    }

    #[test]
    fn start_unattended_recipe_process_consumes_inputs_and_marks_workbench_processing() {
        let mut world = World::new();
        let recipe_catalog = test_recipe_catalog();
        let workbench = world
            .spawn((
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("raw_fish"), 1);
                    inventory
                },
                WorkstationWorkbenchLifecycle::Ready,
                WorkstationWorkbenchAssignment { recipe: DRY_FISH },
            ))
            .id();

        let mut state = SystemState::<(Commands, Query<&mut Inventory>)>::new(&mut world);
        let result = {
            let (mut commands, mut inventories) = state.get_mut(&mut world);
            let mut workbench_inventory = inventories.get_mut(workbench).unwrap();
            start_unattended_recipe_process_at_workbench(
                &mut commands,
                workbench,
                &mut workbench_inventory,
                DRY_FISH,
                &recipe_catalog,
            )
        };
        state.apply(&mut world);

        assert_eq!(result, Ok(()));
        assert_eq!(
            world
                .entity(workbench)
                .get::<WorkstationWorkbenchLifecycle>(),
            Some(&WorkstationWorkbenchLifecycle::PassiveProcessing)
        );
        assert_eq!(
            world
                .entity(workbench)
                .get::<WorkstationWorkbenchAssignment>(),
            Some(&WorkstationWorkbenchAssignment { recipe: DRY_FISH })
        );
        assert_eq!(
            world
                .entity(workbench)
                .get::<Inventory>()
                .unwrap()
                .amount(test_id("raw_fish")),
            0
        );
        let process = world
            .entity(workbench)
            .get::<UnattendedRecipeProcess>()
            .expect("successful start should create unattended process state");
        assert_eq!(process.recipe, DRY_FISH);
        assert_eq!(
            process.expected_outputs(),
            &[ResourceAmount::new(test_id("dried_fish"), 1)]
        );
    }

    #[test]
    fn start_unattended_recipe_process_missing_inputs_keeps_ready_state() {
        let mut world = World::new();
        let recipe_catalog = test_recipe_catalog();
        let workbench = world
            .spawn((
                Inventory::default(),
                WorkstationWorkbenchLifecycle::Ready,
                WorkstationWorkbenchAssignment { recipe: DRY_FISH },
            ))
            .id();

        let mut state = SystemState::<(Commands, Query<&mut Inventory>)>::new(&mut world);
        let result = {
            let (mut commands, mut inventories) = state.get_mut(&mut world);
            let mut workbench_inventory = inventories.get_mut(workbench).unwrap();
            start_unattended_recipe_process_at_workbench(
                &mut commands,
                workbench,
                &mut workbench_inventory,
                DRY_FISH,
                &recipe_catalog,
            )
        };
        state.apply(&mut world);

        assert_eq!(result, Err(ActivityFailureReason::MissingResource));
        assert_eq!(
            world
                .entity(workbench)
                .get::<WorkstationWorkbenchLifecycle>(),
            Some(&WorkstationWorkbenchLifecycle::Ready)
        );
        assert!(
            world
                .entity(workbench)
                .get::<UnattendedRecipeProcess>()
                .is_none()
        );
    }

    #[test]
    fn start_unattended_recipe_process_rejects_wrong_recipe_assignment() {
        let mut world = World::new();
        let recipe_catalog = test_recipe_catalog();
        let input = world.spawn_empty().id();
        let output = world.spawn_empty().id();
        let workstation = world
            .spawn((
                WorkstationBufferEntities::new(input, output),
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 4,
                    output_buffer_capacity: 1,
                },
            ))
            .id();
        let workbench = world
            .spawn((
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("raw_fish"), 1);
                    inventory
                },
                authored_storage_access(storage_access_role_ids::WORKSTATION_WORKBENCH),
                WorkstationWorkbenchLifecycle::Ready,
                WorkstationWorkbenchAssignment { recipe: DRY_MEAT },
            ))
            .id();

        let mut state =
            SystemState::<(Commands, InventoryParams, WorkstationParams)>::new(&mut world);
        let result = {
            let (mut commands, mut inventories, workstations) = state.get_mut(&mut world);
            execute_start_unattended_recipe_process_primitive(
                &mut commands,
                RecipeWorkTarget {
                    workstation,
                    workbench,
                    recipe: DRY_FISH,
                },
                &recipe_catalog,
                &mut inventories,
                &workstations,
            )
        };
        state.apply(&mut world);

        assert_eq!(result, Err(ActivityFailureReason::InvalidSource));
        assert_eq!(
            world
                .entity(workbench)
                .get::<WorkstationWorkbenchLifecycle>(),
            Some(&WorkstationWorkbenchLifecycle::Ready)
        );
        assert!(
            world
                .entity(workbench)
                .get::<UnattendedRecipeProcess>()
                .is_none()
        );
    }

    #[test]
    fn start_unattended_recipe_process_rejects_wrong_lifecycle() {
        let mut world = World::new();
        let recipe_catalog = test_recipe_catalog();
        let input = world.spawn_empty().id();
        let output = world.spawn_empty().id();
        let workstation = world
            .spawn((
                WorkstationBufferEntities::new(input, output),
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 4,
                    output_buffer_capacity: 1,
                },
            ))
            .id();
        let workbench = world
            .spawn((
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("raw_fish"), 1);
                    inventory
                },
                authored_storage_access(storage_access_role_ids::WORKSTATION_WORKBENCH),
                WorkstationWorkbenchLifecycle::AwaitingInputs,
                WorkstationWorkbenchAssignment { recipe: DRY_FISH },
            ))
            .id();

        let mut state =
            SystemState::<(Commands, InventoryParams, WorkstationParams)>::new(&mut world);
        let result = {
            let (mut commands, mut inventories, workstations) = state.get_mut(&mut world);
            execute_start_unattended_recipe_process_primitive(
                &mut commands,
                RecipeWorkTarget {
                    workstation,
                    workbench,
                    recipe: DRY_FISH,
                },
                &recipe_catalog,
                &mut inventories,
                &workstations,
            )
        };
        state.apply(&mut world);

        assert_eq!(result, Err(ActivityFailureReason::InvalidSource));
        assert_eq!(
            world
                .entity(workbench)
                .get::<WorkstationWorkbenchLifecycle>(),
            Some(&WorkstationWorkbenchLifecycle::AwaitingInputs)
        );
        assert!(
            world
                .entity(workbench)
                .get::<UnattendedRecipeProcess>()
                .is_none()
        );
    }

    #[test]
    fn observer_releases_input_reservations_after_starting_unattended_process() {
        let mut app = observer_test_app();
        let settlement = app
            .world_mut()
            .spawn(SettlementBundle::new(SettlementId::new(1), "Drying"))
            .id();
        let worker = app
            .world_mut()
            .spawn((Citizen, BelongsToSettlement(settlement)))
            .id();
        let workstation = app
            .world_mut()
            .spawn((
                BelongsToSettlement(settlement),
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 4,
                    output_buffer_capacity: 1,
                },
            ))
            .id();
        let (_, workbenches) = crate::gameplay::construction::install_workstation_storage_entities(
            app.world_mut(),
            workstation,
            Some(BelongsToSettlement(settlement)),
            crate::gameplay::construction::workstation::WorkstationBuffers::default(),
            [
                crate::gameplay::construction::workstation::WorkstationWorkbenchState {
                    lifecycle: WorkstationWorkbenchLifecycle::Ready,
                    assignment: Some(WorkstationWorkbenchAssignment { recipe: DRY_FISH }),
                    inventory: {
                        let mut inventory = Inventory::default();
                        inventory.add_stable(test_id("raw_fish"), 1);
                        inventory
                    },
                    unattended_process: None,
                },
            ],
        );
        let workbench = workbenches
            .iter()
            .next()
            .expect("fixture should create one workbench");

        app.world_mut().trigger(ExecuteActivity {
            agent: worker,
            activity: StartUnattendedRecipeProcess {
                workstation,
                workbench,
                recipe: DRY_FISH,
                amount: 15,
                completed_job: None,
            },
        });
        app.world_mut().flush();

        assert!(drain_abandonments(&mut app).is_empty());
        assert_eq!(
            drain_release_requests(&mut app),
            vec![ReleaseWorkerReservationsRequest::new(
                worker,
                ReservationKind::Source,
                workbench,
                &[reservation_purposes::WORKBENCH_INPUT_SOURCE],
                None,
            )]
        );
        assert_eq!(
            app.world()
                .entity(workbench)
                .get::<WorkstationWorkbenchLifecycle>(),
            Some(&WorkstationWorkbenchLifecycle::PassiveProcessing)
        );
    }

    #[test]
    fn unload_unattended_recipe_output_moves_completed_outputs_into_output_buffer() {
        let mut world = World::new();
        let recipe_catalog = test_recipe_catalog();
        let (workstation, workbench) = spawn_unattended_unload_fixture(
            &mut world,
            4,
            Inventory::default(),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("dried_fish"), 1);
                inventory
            },
            WorkstationWorkbenchLifecycle::ReadyToUnload,
            DRY_FISH,
        );
        let output = world
            .entity(workstation)
            .get::<WorkstationBufferEntities>()
            .unwrap()
            .output();

        let mut state =
            SystemState::<(Commands, InventoryParams, WorkstationParams)>::new(&mut world);
        let result = {
            let (mut commands, mut inventories, workstations) = state.get_mut(&mut world);
            execute_unload_unattended_recipe_output_primitive(
                &mut commands,
                RecipeWorkTarget {
                    workstation,
                    workbench,
                    recipe: DRY_FISH,
                },
                &recipe_catalog,
                &mut inventories,
                &workstations,
            )
        };
        state.apply(&mut world);

        assert_eq!(result, Ok(()));
        assert_eq!(
            world
                .entity(workbench)
                .get::<WorkstationWorkbenchLifecycle>(),
            Some(&WorkstationWorkbenchLifecycle::Unassigned)
        );
        assert!(
            world
                .entity(workbench)
                .get::<WorkstationWorkbenchAssignment>()
                .is_none()
        );
        assert_eq!(
            world
                .entity(workbench)
                .get::<Inventory>()
                .unwrap()
                .amount(test_id("dried_fish")),
            0
        );
        assert_eq!(
            world
                .entity(output)
                .get::<Inventory>()
                .unwrap()
                .amount(test_id("dried_fish")),
            1
        );
    }

    #[test]
    fn unload_unattended_recipe_output_rejects_full_output_buffer_without_mutation() {
        let mut world = World::new();
        let recipe_catalog = test_recipe_catalog();
        let (workstation, workbench) = spawn_unattended_unload_fixture(
            &mut world,
            1,
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("dried_fish"), 1);
                inventory
            },
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("dried_fish"), 1);
                inventory
            },
            WorkstationWorkbenchLifecycle::ReadyToUnload,
            DRY_FISH,
        );

        let mut state =
            SystemState::<(Commands, InventoryParams, WorkstationParams)>::new(&mut world);
        let result = {
            let (mut commands, mut inventories, workstations) = state.get_mut(&mut world);
            execute_unload_unattended_recipe_output_primitive(
                &mut commands,
                RecipeWorkTarget {
                    workstation,
                    workbench,
                    recipe: DRY_FISH,
                },
                &recipe_catalog,
                &mut inventories,
                &workstations,
            )
        };
        state.apply(&mut world);

        assert_eq!(result, Err(ActivityFailureReason::InvalidDestination));
        assert_eq!(
            world
                .entity(workbench)
                .get::<WorkstationWorkbenchLifecycle>(),
            Some(&WorkstationWorkbenchLifecycle::ReadyToUnload)
        );
        assert_eq!(
            world
                .entity(workbench)
                .get::<Inventory>()
                .unwrap()
                .amount(test_id("dried_fish")),
            1
        );
    }

    #[test]
    fn unload_unattended_recipe_output_rejects_missing_completed_output_without_mutation() {
        let mut world = World::new();
        let recipe_catalog = test_recipe_catalog();
        let (workstation, workbench) = spawn_unattended_unload_fixture(
            &mut world,
            4,
            Inventory::default(),
            Inventory::default(),
            WorkstationWorkbenchLifecycle::ReadyToUnload,
            DRY_FISH,
        );

        let mut state =
            SystemState::<(Commands, InventoryParams, WorkstationParams)>::new(&mut world);
        let result = {
            let (mut commands, mut inventories, workstations) = state.get_mut(&mut world);
            execute_unload_unattended_recipe_output_primitive(
                &mut commands,
                RecipeWorkTarget {
                    workstation,
                    workbench,
                    recipe: DRY_FISH,
                },
                &recipe_catalog,
                &mut inventories,
                &workstations,
            )
        };
        state.apply(&mut world);

        assert_eq!(result, Err(ActivityFailureReason::MissingResource));
        assert_eq!(
            world
                .entity(workbench)
                .get::<WorkstationWorkbenchLifecycle>(),
            Some(&WorkstationWorkbenchLifecycle::ReadyToUnload)
        );
        assert_eq!(
            world
                .entity(workbench)
                .get::<Inventory>()
                .unwrap()
                .total_amount(),
            0
        );
    }

    #[test]
    fn unload_unattended_recipe_output_rejects_wrong_recipe_assignment() {
        let mut world = World::new();
        let recipe_catalog = test_recipe_catalog();
        let (workstation, workbench) = spawn_unattended_unload_fixture(
            &mut world,
            4,
            Inventory::default(),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("dried_fish"), 1);
                inventory
            },
            WorkstationWorkbenchLifecycle::ReadyToUnload,
            DRY_MEAT,
        );

        let mut state =
            SystemState::<(Commands, InventoryParams, WorkstationParams)>::new(&mut world);
        let result = {
            let (mut commands, mut inventories, workstations) = state.get_mut(&mut world);
            execute_unload_unattended_recipe_output_primitive(
                &mut commands,
                RecipeWorkTarget {
                    workstation,
                    workbench,
                    recipe: DRY_FISH,
                },
                &recipe_catalog,
                &mut inventories,
                &workstations,
            )
        };
        state.apply(&mut world);

        assert_eq!(result, Err(ActivityFailureReason::InvalidSource));
        assert_eq!(
            world
                .entity(workbench)
                .get::<WorkstationWorkbenchLifecycle>(),
            Some(&WorkstationWorkbenchLifecycle::ReadyToUnload)
        );
        assert_eq!(
            world
                .entity(workbench)
                .get::<Inventory>()
                .unwrap()
                .amount(test_id("dried_fish")),
            1
        );
    }

    #[test]
    fn unload_unattended_recipe_output_retries_after_transient_output_buffer_block() {
        let mut world = World::new();
        let recipe_catalog = test_recipe_catalog();
        let (workstation, workbench) = spawn_unattended_unload_fixture(
            &mut world,
            1,
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("dried_fish"), 1);
                inventory
            },
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("dried_fish"), 1);
                inventory
            },
            WorkstationWorkbenchLifecycle::ReadyToUnload,
            DRY_FISH,
        );
        let output = world
            .entity(workstation)
            .get::<WorkstationBufferEntities>()
            .unwrap()
            .output();

        let mut state =
            SystemState::<(Commands, InventoryParams, WorkstationParams)>::new(&mut world);
        let first = {
            let (mut commands, mut inventories, workstations) = state.get_mut(&mut world);
            execute_unload_unattended_recipe_output_primitive(
                &mut commands,
                RecipeWorkTarget {
                    workstation,
                    workbench,
                    recipe: DRY_FISH,
                },
                &recipe_catalog,
                &mut inventories,
                &workstations,
            )
        };
        state.apply(&mut world);
        assert_eq!(first, Err(ActivityFailureReason::InvalidDestination));

        *world.get_mut::<Inventory>(output).unwrap() = Inventory::default();

        let second = {
            let (mut commands, mut inventories, workstations) = state.get_mut(&mut world);
            execute_unload_unattended_recipe_output_primitive(
                &mut commands,
                RecipeWorkTarget {
                    workstation,
                    workbench,
                    recipe: DRY_FISH,
                },
                &recipe_catalog,
                &mut inventories,
                &workstations,
            )
        };
        state.apply(&mut world);

        assert_eq!(second, Ok(()));
        assert_eq!(
            world
                .entity(workbench)
                .get::<WorkstationWorkbenchLifecycle>(),
            Some(&WorkstationWorkbenchLifecycle::Unassigned)
        );
        assert_eq!(
            world
                .entity(output)
                .get::<Inventory>()
                .unwrap()
                .amount(test_id("dried_fish")),
            1
        );
    }

    #[test]
    fn observer_releases_unload_reservations_after_unloading_completed_outputs() {
        let mut app = observer_test_app();
        let settlement = app
            .world_mut()
            .spawn(SettlementBundle::new(SettlementId::new(1), "Drying"))
            .id();
        let worker = app
            .world_mut()
            .spawn((Citizen, BelongsToSettlement(settlement)))
            .id();
        let workstation = app
            .world_mut()
            .spawn((
                BelongsToSettlement(settlement),
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 4,
                    output_buffer_capacity: 2,
                },
            ))
            .id();
        let (_, workbenches) = crate::gameplay::construction::install_workstation_storage_entities(
            app.world_mut(),
            workstation,
            Some(BelongsToSettlement(settlement)),
            crate::gameplay::construction::workstation::WorkstationBuffers::default(),
            [
                crate::gameplay::construction::workstation::WorkstationWorkbenchState {
                    lifecycle: WorkstationWorkbenchLifecycle::ReadyToUnload,
                    assignment: Some(WorkstationWorkbenchAssignment { recipe: DRY_FISH }),
                    inventory: {
                        let mut inventory = Inventory::default();
                        inventory.add_stable(test_id("dried_fish"), 1);
                        inventory
                    },
                    unattended_process: None,
                },
            ],
        );
        let workbench = workbenches
            .iter()
            .next()
            .expect("fixture should create one workbench");

        app.world_mut().trigger(ExecuteActivity {
            agent: worker,
            activity: UnloadUnattendedRecipeOutput {
                workstation,
                workbench,
                recipe: DRY_FISH,
                expected_output_amount: 1,
                completed_job: None,
            },
        });
        app.world_mut().flush();

        assert!(drain_abandonments(&mut app).is_empty());
        assert_eq!(
            drain_release_requests(&mut app),
            vec![
                ReleaseWorkerReservationsRequest::new(
                    worker,
                    ReservationKind::Source,
                    workbench,
                    &[reservation_purposes::COMPLETED_WORKBENCH_OUTPUT_SOURCE],
                    None,
                ),
                ReleaseWorkerReservationsRequest::new(
                    worker,
                    ReservationKind::Destination,
                    workstation,
                    &[reservation_purposes::WORKBENCH_UNLOAD_OUTPUT_CAPACITY],
                    None,
                ),
            ]
        );
        assert_eq!(
            app.world()
                .entity(workbench)
                .get::<WorkstationWorkbenchLifecycle>(),
            Some(&WorkstationWorkbenchLifecycle::Unassigned)
        );
    }
}
