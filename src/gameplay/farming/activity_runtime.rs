use crate::gameplay::ai::{
    ApplyFieldWork, FieldWorkOutput, FieldWorkSeed, finish_activity_execution_with_completed_job,
};
use crate::gameplay::economy::stack_amount;
use crate::prelude::*;

use super::{
    CropWorkKind, CultivatedField, FieldCellState, FieldCellStates, FieldHarvestState,
    FieldLifecycleStage, FieldSeasonalWorkState, project_field_aggregate_from_cells,
};

pub fn observe_apply_field_work(
    trigger: On<ExecuteActivity<ApplyFieldWork>>,
    mut commands: Commands,
    mut abandonment: MessageWriter<PlanAbandonment>,
    mut workers: Query<&mut Inventory, With<Citizen>>,
    mut fields: Query<
        (
            &mut FieldLifecycleStage,
            &mut FieldSeasonalWorkState,
            &mut FieldHarvestState,
            &mut FieldCellStates,
        ),
        With<CultivatedField>,
    >,
) {
    let event = &trigger.activity;
    let result = execute_field_work_primitive(
        &mut commands,
        trigger.agent,
        event,
        &mut workers,
        &mut fields,
    );
    finish_activity_execution_with_completed_job(
        &mut commands,
        &mut abandonment,
        trigger.agent,
        result,
        event.completed_job,
    );
}

fn execute_field_work_primitive(
    commands: &mut Commands,
    worker: Entity,
    activity: &ApplyFieldWork,
    workers: &mut Query<&mut Inventory, With<Citizen>>,
    fields: &mut Query<
        (
            &mut FieldLifecycleStage,
            &mut FieldSeasonalWorkState,
            &mut FieldHarvestState,
            &mut FieldCellStates,
        ),
        With<CultivatedField>,
    >,
) -> Result<(), ActivityFailureReason> {
    let (mut stage, mut work_state, mut harvest_state, mut field_cells) = fields
        .get_mut(activity.field)
        .map_err(|_| ActivityFailureReason::InvalidSource)?;
    let target_cell = field_cells
        .get(activity.target_cell)
        .ok_or(ActivityFailureReason::InvalidSource)?;
    let next_stage = if activity.step == FieldWorkStep::Harvesting {
        None
    } else {
        Some(
            field_stage_after_step(target_cell.lifecycle_stage(), activity.step)
                .ok_or(ActivityFailureReason::InvalidJob)?,
        )
    };

    if let Some(seed) = activity.seed
        && (activity.step != FieldWorkStep::Sowing || seed.amount == 0)
    {
        return Err(ActivityFailureReason::InvalidJob);
    }

    if let Some(output) = activity.output
        && (activity.step != FieldWorkStep::Harvesting
            || output.amount == 0
            || output.amount
                != harvest_output_amount_for_target_cell(&field_cells, activity.target_cell))
    {
        return Err(ActivityFailureReason::InvalidJob);
    }

    if let Some(seed) = activity.seed {
        consume_worker_seed(worker, seed, workers)?;
    }

    if let Some(output) = activity.output {
        add_worker_output(worker, output, workers)?;
    }

    if activity.step == FieldWorkStep::Harvesting {
        apply_harvest_to_target_cell(
            field_cells
                .get_mut(activity.target_cell)
                .expect("validated target cell must exist"),
        );
    } else {
        apply_field_work_to_cell(
            field_cells
                .get_mut(activity.target_cell)
                .expect("validated target cell must exist"),
            activity.step,
            next_stage.expect("non-harvest field work must have a next stage"),
        );
    }

    let projection = project_field_aggregate_from_cells(&field_cells, work_state.season());
    *stage = projection.stage;
    *work_state = projection.work_state;
    *harvest_state = projection.harvest_state;
    crate::gameplay::settlement::queue_jobs_planning_inputs_dirty_entities(
        commands,
        [worker, activity.field],
    );
    Ok(())
}

fn harvest_output_amount_for_target_cell(
    field_cells: &FieldCellStates,
    target_cell: GridPosition,
) -> u32 {
    field_cells
        .get(target_cell)
        .filter(|cell| cell.lifecycle_stage() == FieldLifecycleStage::Harvestable)
        .map(|cell| u32::from(cell.harvest_state().remaining_units()))
        .unwrap_or_default()
}

fn apply_field_work_to_cell(
    cell: &mut FieldCellState,
    step: FieldWorkStep,
    next_stage: FieldLifecycleStage,
) {
    let crop_work = crop_work_kind_for_field_step(step);
    cell.seasonal_work_state_mut().begin_step(crop_work);
    cell.seasonal_work_state_mut().complete_active_step();
    *cell.lifecycle_stage_mut() = next_stage;
    *cell.harvest_state_mut() = FieldHarvestState::default();
}

fn apply_harvest_to_target_cell(cell: &mut FieldCellState) {
    let harvested_units = cell.harvest_state().expected_units;
    apply_field_work_to_cell(
        cell,
        FieldWorkStep::Harvesting,
        FieldLifecycleStage::Harvested,
    );
    *cell.harvest_state_mut() = FieldHarvestState {
        expected_units: harvested_units,
        harvested_units,
    };
}

fn consume_worker_seed(
    worker: Entity,
    seed: FieldWorkSeed,
    workers: &mut Query<&mut Inventory, With<Citizen>>,
) -> Result<(), ActivityFailureReason> {
    let mut inventory = workers
        .get_mut(worker)
        .map_err(|_| ActivityFailureReason::MissingResource)?;
    if inventory.amount(seed.resource) < seed.amount {
        return Err(ActivityFailureReason::MissingResource);
    }

    let removed = inventory.take(seed.resource, seed.amount);
    if stack_amount(&removed) == seed.amount {
        Ok(())
    } else {
        Err(ActivityFailureReason::MissingResource)
    }
}

fn add_worker_output(
    worker: Entity,
    output: FieldWorkOutput,
    workers: &mut Query<&mut Inventory, With<Citizen>>,
) -> Result<(), ActivityFailureReason> {
    let mut inventory = workers
        .get_mut(worker)
        .map_err(|_| ActivityFailureReason::MissingResource)?;
    inventory.add_stable(output.resource, output.amount);
    Ok(())
}

fn field_stage_after_step(
    stage: FieldLifecycleStage,
    step: FieldWorkStep,
) -> Option<FieldLifecycleStage> {
    match (stage, step) {
        (FieldLifecycleStage::Fallow, FieldWorkStep::Plowing) => {
            Some(FieldLifecycleStage::Prepared)
        }
        (FieldLifecycleStage::Prepared, FieldWorkStep::Sowing) => Some(FieldLifecycleStage::Sown),
        (FieldLifecycleStage::Sown | FieldLifecycleStage::Growing, FieldWorkStep::Tending) => {
            Some(stage)
        }
        (FieldLifecycleStage::Harvestable, FieldWorkStep::Harvesting) => {
            Some(FieldLifecycleStage::Harvested)
        }
        _ => None,
    }
}

fn crop_work_kind_for_field_step(step: FieldWorkStep) -> CropWorkKind {
    match step {
        FieldWorkStep::Plowing => CropWorkKind::Plowing,
        FieldWorkStep::Sowing => CropWorkKind::Sowing,
        FieldWorkStep::Tending => CropWorkKind::Tending,
        FieldWorkStep::Harvesting => CropWorkKind::Harvesting,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    fn app_with_observer() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<PlanAbandonment>()
            .add_message::<crate::gameplay::economy::ReleaseWorkerReservationsRequest>()
            .add_plugins(crate::gameplay::economy::EconomyStoragePlugin)
            .add_plugins(crate::gameplay::economy::EconomyActivityRuntimePlugin)
            .add_observer(observe_apply_field_work);
        app
    }

    fn worker_with_seed(app: &mut App, amount: u32) -> Entity {
        app.world_mut()
            .spawn((Citizen, {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("barley_grain"), amount);
                inventory
            }))
            .id()
    }

    fn target_cell() -> GridPosition {
        GridPosition::new(0, 0)
    }

    fn neighbor_cell() -> GridPosition {
        GridPosition::new(1, 0)
    }

    fn field_with_cells(
        app: &mut App,
        season: Season,
        configure: impl FnOnce(&mut FieldCellStates),
    ) -> Entity {
        let footprint = FieldFootprint::from_cells([target_cell(), neighbor_cell()]);
        let mut field_cells = FieldCellStates::from_footprint(&footprint, season);
        configure(&mut field_cells);
        let projection = project_field_aggregate_from_cells(&field_cells, season);

        app.world_mut()
            .spawn((
                CultivatedField,
                projection.stage,
                projection.work_state,
                projection.harvest_state,
                field_cells,
            ))
            .id()
    }

    fn prepared_field(app: &mut App) -> Entity {
        field_with_cells(app, Season::Spring, |field_cells| {
            for cell in field_cells.iter_mut() {
                *cell.lifecycle_stage_mut() = FieldLifecycleStage::Prepared;
            }
        })
    }

    fn fallow_field(app: &mut App) -> Entity {
        field_with_cells(app, Season::Spring, |_| {})
    }

    fn growing_field(app: &mut App) -> Entity {
        field_with_cells(app, Season::Summer, |field_cells| {
            for cell in field_cells.iter_mut() {
                *cell.lifecycle_stage_mut() = FieldLifecycleStage::Growing;
            }
        })
    }

    fn harvestable_field(app: &mut App, expected_units: u16) -> Entity {
        field_with_cells(app, Season::Autumn, |field_cells| {
            for (index, cell) in field_cells.iter_mut().enumerate() {
                *cell.lifecycle_stage_mut() = FieldLifecycleStage::Harvestable;
                *cell.harvest_state_mut() = FieldHarvestState {
                    expected_units: expected_units / 2
                        + u16::from(index == 0) * (expected_units % 2),
                    harvested_units: 0,
                };
            }
        })
    }

    fn field_cells(app: &App, field: Entity) -> &FieldCellStates {
        app.world()
            .get::<FieldCellStates>(field)
            .expect("field should keep cell state")
    }

    #[test]
    fn sowing_consumes_seed_and_advances_the_field_to_sown() {
        let mut app = app_with_observer();
        let worker = worker_with_seed(&mut app, 1);
        let field = prepared_field(&mut app);

        app.world_mut().trigger(ExecuteActivity {
            agent: worker,
            activity: ApplyFieldWork {
                field,
                target_cell: target_cell(),
                step: FieldWorkStep::Sowing,
                completed_job: None,
                seed: Some(FieldWorkSeed {
                    resource: test_id("barley_grain"),
                    amount: 1,
                }),
                output: None,
            },
        });
        app.world_mut().flush();

        assert_eq!(
            app.world().get::<FieldLifecycleStage>(field),
            Some(&FieldLifecycleStage::Prepared)
        );
        assert_eq!(
            field_cells(&app, field)
                .get(target_cell())
                .unwrap()
                .seasonal_work_state()
                .completed_steps(),
            &[CropWorkKind::Sowing]
        );
        assert_eq!(
            field_cells(&app, field)
                .get(target_cell())
                .unwrap()
                .lifecycle_stage(),
            FieldLifecycleStage::Sown
        );
        assert_eq!(
            field_cells(&app, field)
                .get(neighbor_cell())
                .unwrap()
                .lifecycle_stage(),
            FieldLifecycleStage::Prepared
        );
        assert_eq!(
            app.world()
                .get::<Inventory>(worker)
                .unwrap()
                .amount(test_id("barley_grain")),
            0
        );
    }

    #[test]
    fn plowing_advances_the_field_to_prepared() {
        let mut app = app_with_observer();
        let worker = worker_with_seed(&mut app, 0);
        let field = fallow_field(&mut app);

        app.world_mut().trigger(ExecuteActivity {
            agent: worker,
            activity: ApplyFieldWork {
                field,
                target_cell: target_cell(),
                step: FieldWorkStep::Plowing,
                completed_job: None,
                seed: None,
                output: None,
            },
        });
        app.world_mut().flush();

        assert_eq!(
            app.world().get::<FieldLifecycleStage>(field),
            Some(&FieldLifecycleStage::Fallow)
        );
        assert_eq!(
            field_cells(&app, field)
                .get(target_cell())
                .unwrap()
                .seasonal_work_state()
                .completed_steps(),
            &[CropWorkKind::Plowing]
        );
        assert_eq!(
            field_cells(&app, field)
                .get(target_cell())
                .unwrap()
                .lifecycle_stage(),
            FieldLifecycleStage::Prepared
        );
        assert_eq!(
            field_cells(&app, field)
                .get(neighbor_cell())
                .unwrap()
                .lifecycle_stage(),
            FieldLifecycleStage::Fallow
        );
    }

    #[test]
    fn sowing_fails_without_enough_carried_seed() {
        let mut app = app_with_observer();
        let worker = worker_with_seed(&mut app, 0);
        let field = prepared_field(&mut app);

        app.world_mut().trigger(ExecuteActivity {
            agent: worker,
            activity: ApplyFieldWork {
                field,
                target_cell: target_cell(),
                step: FieldWorkStep::Sowing,
                completed_job: None,
                seed: Some(FieldWorkSeed {
                    resource: test_id("barley_grain"),
                    amount: 1,
                }),
                output: None,
            },
        });
        app.world_mut().flush();

        assert_eq!(
            app.world().get::<FieldLifecycleStage>(field),
            Some(&FieldLifecycleStage::Prepared)
        );
        assert_eq!(
            field_cells(&app, field)
                .get(target_cell())
                .unwrap()
                .lifecycle_stage(),
            FieldLifecycleStage::Prepared
        );
        assert_eq!(
            app.world()
                .get::<Inventory>(worker)
                .unwrap()
                .amount(test_id("barley_grain")),
            0
        );
        assert_eq!(
            app.world_mut()
                .resource_mut::<Messages<PlanAbandonment>>()
                .drain()
                .map(|abandonment| abandonment.reason)
                .collect::<Vec<_>>(),
            vec![ActivityFailureReason::MissingResource]
        );
    }

    #[test]
    fn invalid_field_work_output_does_not_consume_seed() {
        let mut app = app_with_observer();
        let worker = worker_with_seed(&mut app, 1);
        let field = prepared_field(&mut app);

        app.world_mut().trigger(ExecuteActivity {
            agent: worker,
            activity: ApplyFieldWork {
                field,
                target_cell: target_cell(),
                step: FieldWorkStep::Sowing,
                completed_job: None,
                seed: Some(FieldWorkSeed {
                    resource: test_id("barley_grain"),
                    amount: 1,
                }),
                output: Some(FieldWorkOutput {
                    resource: test_id("barley_sheaf"),
                    amount: 18,
                }),
            },
        });
        app.world_mut().flush();

        assert_eq!(
            app.world().get::<FieldLifecycleStage>(field),
            Some(&FieldLifecycleStage::Prepared)
        );
        assert_eq!(
            field_cells(&app, field)
                .get(target_cell())
                .unwrap()
                .lifecycle_stage(),
            FieldLifecycleStage::Prepared
        );
        assert_eq!(
            app.world()
                .get::<Inventory>(worker)
                .unwrap()
                .amount(test_id("barley_grain")),
            1
        );
        assert_eq!(
            app.world_mut()
                .resource_mut::<Messages<PlanAbandonment>>()
                .drain()
                .map(|abandonment| abandonment.reason)
                .collect::<Vec<_>>(),
            vec![ActivityFailureReason::InvalidJob]
        );
    }

    #[test]
    fn tending_records_completed_work_without_changing_growth_stage() {
        let mut app = app_with_observer();
        let worker = worker_with_seed(&mut app, 0);
        let field = growing_field(&mut app);

        app.world_mut().trigger(ExecuteActivity {
            agent: worker,
            activity: ApplyFieldWork {
                field,
                target_cell: target_cell(),
                step: FieldWorkStep::Tending,
                completed_job: None,
                seed: None,
                output: None,
            },
        });
        app.world_mut().flush();

        assert_eq!(
            app.world().get::<FieldLifecycleStage>(field),
            Some(&FieldLifecycleStage::Growing)
        );
        assert_eq!(
            field_cells(&app, field)
                .get(target_cell())
                .unwrap()
                .seasonal_work_state()
                .completed_steps(),
            &[CropWorkKind::Tending]
        );
        assert!(
            field_cells(&app, field)
                .get(neighbor_cell())
                .unwrap()
                .seasonal_work_state()
                .completed_steps()
                .is_empty()
        );
    }

    #[test]
    fn invalid_target_cell_does_not_consume_seed_or_mutate_field() {
        let mut app = app_with_observer();
        let worker = worker_with_seed(&mut app, 1);
        let field = prepared_field(&mut app);

        app.world_mut().trigger(ExecuteActivity {
            agent: worker,
            activity: ApplyFieldWork {
                field,
                target_cell: GridPosition::new(9, 9),
                step: FieldWorkStep::Sowing,
                completed_job: None,
                seed: Some(FieldWorkSeed {
                    resource: test_id("barley_grain"),
                    amount: 1,
                }),
                output: None,
            },
        });
        app.world_mut().flush();

        assert_eq!(
            field_cells(&app, field)
                .get(target_cell())
                .unwrap()
                .lifecycle_stage(),
            FieldLifecycleStage::Prepared
        );
        assert_eq!(
            app.world()
                .get::<Inventory>(worker)
                .unwrap()
                .amount(test_id("barley_grain")),
            1
        );
        assert_eq!(
            app.world_mut()
                .resource_mut::<Messages<PlanAbandonment>>()
                .drain()
                .map(|abandonment| abandonment.reason)
                .collect::<Vec<_>>(),
            vec![ActivityFailureReason::InvalidSource]
        );
    }

    #[test]
    fn invalid_step_for_target_cell_does_not_consume_seed_or_mutate_field() {
        let mut app = app_with_observer();
        let worker = worker_with_seed(&mut app, 1);
        let field = fallow_field(&mut app);

        app.world_mut().trigger(ExecuteActivity {
            agent: worker,
            activity: ApplyFieldWork {
                field,
                target_cell: target_cell(),
                step: FieldWorkStep::Sowing,
                completed_job: None,
                seed: Some(FieldWorkSeed {
                    resource: test_id("barley_grain"),
                    amount: 1,
                }),
                output: None,
            },
        });
        app.world_mut().flush();

        assert_eq!(
            field_cells(&app, field)
                .get(target_cell())
                .unwrap()
                .lifecycle_stage(),
            FieldLifecycleStage::Fallow
        );
        assert_eq!(
            app.world()
                .get::<Inventory>(worker)
                .unwrap()
                .amount(test_id("barley_grain")),
            1
        );
        assert_eq!(
            app.world_mut()
                .resource_mut::<Messages<PlanAbandonment>>()
                .drain()
                .map(|abandonment| abandonment.reason)
                .collect::<Vec<_>>(),
            vec![ActivityFailureReason::InvalidJob]
        );
    }

    #[test]
    fn plowing_clears_stale_target_harvest_state() {
        let mut app = app_with_observer();
        let worker = worker_with_seed(&mut app, 0);
        let field = field_with_cells(&mut app, Season::Spring, |field_cells| {
            let target = field_cells.get_mut(target_cell()).unwrap();
            *target.harvest_state_mut() = FieldHarvestState {
                expected_units: 9,
                harvested_units: 9,
            };
        });

        app.world_mut().trigger(ExecuteActivity {
            agent: worker,
            activity: ApplyFieldWork {
                field,
                target_cell: target_cell(),
                step: FieldWorkStep::Plowing,
                completed_job: None,
                seed: None,
                output: None,
            },
        });
        app.world_mut().flush();

        assert_eq!(
            field_cells(&app, field)
                .get(target_cell())
                .unwrap()
                .harvest_state(),
            FieldHarvestState::default()
        );
    }

    #[test]
    fn harvesting_marks_only_the_target_cell_harvested_and_delivers_its_sheaves() {
        let mut app = app_with_observer();
        let settlement = app
            .world_mut()
            .spawn(crate::gameplay::settlement::SettlementBundle::new(
                crate::gameplay::settlement::SettlementId::new(23),
                "Field Harvest",
            ))
            .id();
        let worker = worker_with_seed(&mut app, 0);
        let field = harvestable_field(&mut app, 18);
        let storage = app
            .world_mut()
            .spawn((
                BelongsToSettlement(settlement),
                Inventory::default(),
                StorageAccess::Public,
                PublicStorageCapacity(20),
            ))
            .id();

        app.world_mut().trigger(ExecuteActivity {
            agent: worker,
            activity: ApplyFieldWork {
                field,
                target_cell: GridPosition::new(0, 0),
                step: FieldWorkStep::Harvesting,
                completed_job: None,
                seed: None,
                output: Some(FieldWorkOutput {
                    resource: test_id("barley_sheaf"),
                    amount: 9,
                }),
            },
        });
        app.world_mut().flush();

        assert_eq!(
            app.world().get::<FieldLifecycleStage>(field),
            Some(&FieldLifecycleStage::Harvestable)
        );
        assert_eq!(
            app.world()
                .get::<FieldSeasonalWorkState>(field)
                .unwrap()
                .completed_steps(),
            &[]
        );
        assert_eq!(
            app.world().get::<FieldHarvestState>(field),
            Some(&FieldHarvestState {
                expected_units: 18,
                harvested_units: 9,
            })
        );
        assert_eq!(
            field_cells(&app, field)
                .get(target_cell())
                .unwrap()
                .lifecycle_stage(),
            FieldLifecycleStage::Harvested
        );
        assert_eq!(
            field_cells(&app, field)
                .get(neighbor_cell())
                .unwrap()
                .lifecycle_stage(),
            FieldLifecycleStage::Harvestable
        );
        assert_eq!(
            app.world()
                .get::<Inventory>(worker)
                .unwrap()
                .amount(test_id("barley_sheaf")),
            9
        );

        app.world_mut().trigger(ExecuteActivity {
            agent: worker,
            activity: DepositToPublicStorage {
                destination: storage,
                resource: test_id("barley_sheaf"),
                amount: 9,
            },
        });
        app.world_mut().flush();

        assert_eq!(
            app.world()
                .get::<Inventory>(storage)
                .unwrap()
                .amount(test_id("barley_sheaf")),
            9
        );
        assert_eq!(
            app.world()
                .get::<Inventory>(worker)
                .unwrap()
                .amount(test_id("barley_sheaf")),
            0
        );

        crate::gameplay::economy::test_support::run_storage_summary_runtime(app.world_mut());
        let summary = app
            .world()
            .get::<SettlementStorageSummary>(settlement)
            .unwrap();
        let sheaves = summary.get(test_id("barley_sheaf")).unwrap();
        assert_eq!(sheaves.total_owned, 9);
        assert_eq!(sheaves.fetchable_public, 9);
        assert_eq!(sheaves.reserved_or_committed, 0);
    }

    #[test]
    fn harvesting_uses_cell_harvest_state_when_aggregate_harvest_state_is_suppressed() {
        let mut app = app_with_observer();
        let worker = worker_with_seed(&mut app, 0);
        let field = field_with_cells(&mut app, Season::Autumn, |field_cells| {
            let target = field_cells.get_mut(target_cell()).unwrap();
            *target.lifecycle_stage_mut() = FieldLifecycleStage::Harvestable;
            *target.harvest_state_mut() = FieldHarvestState {
                expected_units: 6,
                harvested_units: 0,
            };

            let neighbor = field_cells.get_mut(neighbor_cell()).unwrap();
            *neighbor.lifecycle_stage_mut() = FieldLifecycleStage::Growing;
        });

        assert_eq!(
            app.world().get::<FieldHarvestState>(field),
            Some(&FieldHarvestState::default())
        );

        app.world_mut().trigger(ExecuteActivity {
            agent: worker,
            activity: ApplyFieldWork {
                field,
                target_cell: target_cell(),
                step: FieldWorkStep::Harvesting,
                completed_job: None,
                seed: None,
                output: Some(FieldWorkOutput {
                    resource: test_id("barley_sheaf"),
                    amount: 6,
                }),
            },
        });
        app.world_mut().flush();

        assert_eq!(
            field_cells(&app, field)
                .get(target_cell())
                .unwrap()
                .lifecycle_stage(),
            FieldLifecycleStage::Harvested
        );
        assert_eq!(
            field_cells(&app, field)
                .get(neighbor_cell())
                .unwrap()
                .lifecycle_stage(),
            FieldLifecycleStage::Growing
        );
        assert_eq!(
            app.world()
                .get::<Inventory>(worker)
                .unwrap()
                .amount(test_id("barley_sheaf")),
            6
        );
        assert!(
            app.world_mut()
                .resource_mut::<Messages<PlanAbandonment>>()
                .drain()
                .next()
                .is_none()
        );
    }

    #[test]
    fn rejected_harvest_delivery_keeps_output_recoverable_without_duplicates() {
        let mut app = app_with_observer();
        let worker = worker_with_seed(&mut app, 0);
        let field = harvestable_field(&mut app, 18);
        let storage = app
            .world_mut()
            .spawn((
                Inventory::default(),
                StorageAccess::Public,
                PublicStorageCapacity(0),
            ))
            .id();

        app.world_mut().trigger(ExecuteActivity {
            agent: worker,
            activity: ApplyFieldWork {
                field,
                target_cell: GridPosition::new(0, 0),
                step: FieldWorkStep::Harvesting,
                completed_job: None,
                seed: None,
                output: Some(FieldWorkOutput {
                    resource: test_id("barley_sheaf"),
                    amount: 9,
                }),
            },
        });
        app.world_mut().flush();

        app.world_mut().trigger(ExecuteActivity {
            agent: worker,
            activity: DepositToPublicStorage {
                destination: storage,
                resource: test_id("barley_sheaf"),
                amount: 9,
            },
        });
        app.world_mut().flush();

        assert_eq!(
            app.world().get::<FieldLifecycleStage>(field),
            Some(&FieldLifecycleStage::Harvestable)
        );
        assert_eq!(
            app.world().get::<FieldHarvestState>(field),
            Some(&FieldHarvestState {
                expected_units: 18,
                harvested_units: 9,
            })
        );
        assert_eq!(
            app.world()
                .get::<Inventory>(worker)
                .unwrap()
                .amount(test_id("barley_sheaf")),
            9
        );
        assert_eq!(
            app.world()
                .get::<Inventory>(storage)
                .unwrap()
                .amount(test_id("barley_sheaf")),
            0
        );
        assert_eq!(
            app.world_mut()
                .resource_mut::<Messages<PlanAbandonment>>()
                .drain()
                .map(|abandonment| abandonment.reason)
                .collect::<Vec<_>>(),
            vec![ActivityFailureReason::InvalidDestination]
        );

        app.world_mut().trigger(ExecuteActivity {
            agent: worker,
            activity: ApplyFieldWork {
                field,
                target_cell: GridPosition::new(0, 0),
                step: FieldWorkStep::Harvesting,
                completed_job: None,
                seed: None,
                output: Some(FieldWorkOutput {
                    resource: test_id("barley_sheaf"),
                    amount: 9,
                }),
            },
        });
        app.world_mut().flush();

        assert_eq!(
            app.world()
                .get::<Inventory>(worker)
                .unwrap()
                .amount(test_id("barley_sheaf")),
            9
        );
        assert_eq!(
            app.world_mut()
                .resource_mut::<Messages<PlanAbandonment>>()
                .drain()
                .map(|abandonment| abandonment.reason)
                .collect::<Vec<_>>(),
            vec![ActivityFailureReason::InvalidJob]
        );
    }

    #[test]
    fn rejected_multi_cell_harvest_delivery_keeps_combined_output_recoverable_without_duplicates() {
        let mut app = app_with_observer();
        let worker = worker_with_seed(&mut app, 0);
        let field = harvestable_field(&mut app, 18);
        let blocked_storage = app
            .world_mut()
            .spawn((
                Inventory::default(),
                StorageAccess::Public,
                PublicStorageCapacity(0),
            ))
            .id();
        let recovery_storage = app
            .world_mut()
            .spawn((
                Inventory::default(),
                StorageAccess::Public,
                PublicStorageCapacity(20),
            ))
            .id();

        for target_cell in [target_cell(), neighbor_cell()] {
            app.world_mut().trigger(ExecuteActivity {
                agent: worker,
                activity: ApplyFieldWork {
                    field,
                    target_cell,
                    step: FieldWorkStep::Harvesting,
                    completed_job: None,
                    seed: None,
                    output: Some(FieldWorkOutput {
                        resource: test_id("barley_sheaf"),
                        amount: 9,
                    }),
                },
            });
        }
        app.world_mut().flush();

        app.world_mut().trigger(ExecuteActivity {
            agent: worker,
            activity: DepositToPublicStorage {
                destination: blocked_storage,
                resource: test_id("barley_sheaf"),
                amount: 18,
            },
        });
        app.world_mut().flush();

        assert_eq!(
            app.world().get::<FieldLifecycleStage>(field),
            Some(&FieldLifecycleStage::Harvested)
        );
        assert_eq!(
            app.world().get::<FieldHarvestState>(field),
            Some(&FieldHarvestState {
                expected_units: 18,
                harvested_units: 18,
            })
        );
        assert_eq!(
            app.world()
                .get::<Inventory>(worker)
                .unwrap()
                .amount(test_id("barley_sheaf")),
            18
        );
        assert_eq!(
            app.world_mut()
                .resource_mut::<Messages<PlanAbandonment>>()
                .drain()
                .map(|abandonment| abandonment.reason)
                .collect::<Vec<_>>(),
            vec![ActivityFailureReason::InvalidDestination]
        );

        app.world_mut().trigger(ExecuteActivity {
            agent: worker,
            activity: ApplyFieldWork {
                field,
                target_cell: target_cell(),
                step: FieldWorkStep::Harvesting,
                completed_job: None,
                seed: None,
                output: Some(FieldWorkOutput {
                    resource: test_id("barley_sheaf"),
                    amount: 9,
                }),
            },
        });
        app.world_mut().flush();

        assert_eq!(
            app.world()
                .get::<Inventory>(worker)
                .unwrap()
                .amount(test_id("barley_sheaf")),
            18
        );
        assert_eq!(
            app.world_mut()
                .resource_mut::<Messages<PlanAbandonment>>()
                .drain()
                .map(|abandonment| abandonment.reason)
                .collect::<Vec<_>>(),
            vec![ActivityFailureReason::InvalidJob]
        );

        app.world_mut().trigger(ExecuteActivity {
            agent: worker,
            activity: DepositToPublicStorage {
                destination: recovery_storage,
                resource: test_id("barley_sheaf"),
                amount: 18,
            },
        });
        app.world_mut().flush();

        assert_eq!(
            app.world()
                .get::<Inventory>(worker)
                .unwrap()
                .amount(test_id("barley_sheaf")),
            0
        );
        assert_eq!(
            app.world()
                .get::<Inventory>(recovery_storage)
                .unwrap()
                .amount(test_id("barley_sheaf")),
            18
        );
    }
}
