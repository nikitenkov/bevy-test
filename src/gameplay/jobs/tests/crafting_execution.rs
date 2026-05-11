use super::*;

fn workstation_output_job_snapshots(app: &mut App, workstation: Entity) -> Vec<TestingJobSnapshot> {
    collect_job_snapshots(app.world_mut())
        .into_iter()
        .filter(|job| {
            job.kind == JobKind::HaulWorkstationOutputToStorage
                && job.source == JobEndpoint::Entity(workstation)
        })
        .collect()
}

fn recipe_execution_job_snapshots(app: &mut App, workstation: Entity) -> Vec<TestingJobSnapshot> {
    collect_job_snapshots(app.world_mut())
        .into_iter()
        .filter(|job| {
            job.kind == JobKind::RecipeExecution && job.source == JobEndpoint::Entity(workstation)
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RecipeExecutionJobDetail {
    lifecycle: JobLifecycle,
    recipe: JobRecipe,
    slot: JobSlotIndex,
    phase: JobRecipeExecutionPhase,
    blocked_by: Option<JobBlockedBy>,
}

fn recipe_execution_job_details(
    app: &mut App,
    workstation: Entity,
) -> Vec<RecipeExecutionJobDetail> {
    let world = app.world_mut();
    world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &JobSource,
            &JobRecipe,
            &JobSlotIndex,
            Option<&JobRecipeExecutionPhase>,
            Option<&JobBlockedBy>,
        )>()
        .iter(world)
        .filter(|(kind, _, source, _, _, _, _)| {
            **kind == JobKind::RecipeExecution
                && **source == JobSource(JobEndpoint::Entity(workstation))
        })
        .map(
            |(_, lifecycle, _, recipe, slot, phase, blocked_by)| RecipeExecutionJobDetail {
                lifecycle: *lifecycle,
                recipe: *recipe,
                slot: *slot,
                phase: phase
                    .copied()
                    .unwrap_or(JobRecipeExecutionPhase(RecipeExecutionPhase::Attended)),
                blocked_by: blocked_by.copied(),
            },
        )
        .collect()
}

fn drying_rack_job_test_app() -> (App, Entity, Entity, Entity) {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let stash;
    let drying_rack;
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::new(world, SettlementId::new(28), "Drying");
        settlement = fixture.settlement();
        stash = fixture.public_storage(GridPosition::new(0, 0), 80);
        drying_rack = fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("drying_rack"),
            GridPosition::new(2, 0),
        );
    }

    run_jobs_update_without_invariants(&mut app);

    (app, settlement, stash, drying_rack)
}

fn workstation_workbench_entities(app: &App, workstation: Entity) -> Vec<Entity> {
    app.world()
        .entity(workstation)
        .get::<WorkstationWorkbenchEntities>()
        .map(|workbenches| workbenches.iter().collect())
        .unwrap_or_default()
}

fn workstation_station_stock_inventory_mut(
    world: &mut World,
    workstation: Entity,
) -> Mut<'_, Inventory> {
    let input = workstation_buffer_entities(&*world, workstation)
        .expect("workstation should expose buffer entities")
        .input();
    world.get_mut::<Inventory>(input).unwrap()
}

fn workstation_output_inventory_mut(world: &mut World, workstation: Entity) -> Mut<'_, Inventory> {
    let output = workstation_buffer_entities(&*world, workstation)
        .expect("workstation should expose buffer entities")
        .output();
    world.get_mut::<Inventory>(output).unwrap()
}

fn workstation_output_job_priority(
    app: &mut App,
    workstation: Entity,
    resource: ResourceId,
) -> Option<JobPriorityInputs> {
    let world = app.world_mut();
    world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &JobSource,
            &JobResourceAmount,
            &JobPriorityInputs,
        )>()
        .iter(world)
        .find_map(|(kind, lifecycle, source, amount, priority)| {
            (*kind == JobKind::HaulWorkstationOutputToStorage
                && !lifecycle.is_terminal()
                && *source == JobSource(JobEndpoint::Entity(workstation))
                && amount.resource == resource)
                .then_some(*priority)
        })
}

fn workstation_recipe_execution_priority(
    app: &mut App,
    workstation: Entity,
    recipe: crate::gameplay::crafting::RecipeId,
    phase: RecipeExecutionPhase,
) -> Option<JobPriorityInputs> {
    let world = app.world_mut();
    world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &JobSource,
            &JobRecipe,
            &JobPriorityInputs,
            Option<&JobRecipeExecutionPhase>,
        )>()
        .iter(world)
        .find_map(
            |(kind, lifecycle, source, job_recipe, priority, job_phase)| {
                (*kind == JobKind::RecipeExecution
                    && !lifecycle.is_terminal()
                    && *source == JobSource(JobEndpoint::Entity(workstation))
                    && *job_recipe == JobRecipe(recipe)
                    && job_phase
                        .copied()
                        .unwrap_or(JobRecipeExecutionPhase(RecipeExecutionPhase::Attended))
                        .0
                        == phase)
                    .then_some(*priority)
            },
        )
}

fn workstation_input_job_priority(
    app: &mut App,
    destination: Entity,
    recipe: crate::gameplay::crafting::RecipeId,
    resource: ResourceId,
) -> Option<JobPriorityInputs> {
    let world = app.world_mut();
    world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &JobDestination,
            &JobRecipe,
            &JobResourceAmount,
            &JobPriorityInputs,
        )>()
        .iter(world)
        .find_map(
            |(kind, lifecycle, job_destination, job_recipe, amount, priority)| {
                (*kind == JobKind::HaulToWorkstationInput
                    && !lifecycle.is_terminal()
                    && *job_destination == JobDestination(JobEndpoint::Entity(destination))
                    && *job_recipe == JobRecipe(recipe)
                    && amount.resource == resource)
                    .then_some(*priority)
            },
        )
}

fn run_recipe_execution_updates(app: &mut App) {
    run_fixed_steps(app, 3, Duration::from_secs(1));
}

fn execute_workstation_output_pickup_for_test(
    app: &mut App,
    citizen: Entity,
    workstation: Entity,
    resource: ResourceId,
    amount: u32,
) -> Result<(), ActivityFailureReason> {
    let world = app.world_mut();
    let mut state = SystemState::<(Commands, InventoryParams, WorkstationParams)>::new(world);
    let result = {
        let (mut commands, mut inventories, workstations) = state.get_mut(world);
        execute_workstation_output_pickup_primitive(
            &mut commands,
            citizen,
            workstation,
            resource,
            amount,
            &mut inventories,
            &workstations,
        )
    };
    state.apply(world);
    result
}

#[test]
fn ready_unattended_workbenches_emit_unattended_start_phase_recipe_execution_jobs() {
    let (mut app, _settlement, _stash, drying_rack) = drying_rack_job_test_app();
    let workbench = workstation_workbench_entities(&app, drying_rack)[0];

    {
        let world = app.world_mut();
        world.entity_mut(workbench).insert((
            WorkstationWorkbenchLifecycle::Ready,
            WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::DRY_FISH,
            },
        ));
        world
            .get_mut::<Inventory>(workbench)
            .unwrap()
            .add_stable(test_id("raw_fish"), 1);
    }

    run_recipe_execution_updates(&mut app);
    run_jobs_update(&mut app);
    run_jobs_update(&mut app);

    let jobs = recipe_execution_job_details(&mut app, drying_rack);
    assert!(
        jobs.iter().any(|job| {
            job.lifecycle == JobLifecycle::Open
                && job.recipe == JobRecipe(crate::gameplay::crafting::DRY_FISH)
                && job.slot == JobSlotIndex(0)
                && job.phase == JobRecipeExecutionPhase(RecipeExecutionPhase::UnattendedStart)
        }),
        "{jobs:?}"
    );
}

#[test]
fn ready_to_unload_workbenches_emit_unattended_unload_phase_recipe_execution_jobs() {
    let (mut app, _settlement, _stash, drying_rack) = drying_rack_job_test_app();
    let workbench = workstation_workbench_entities(&app, drying_rack)[0];

    {
        let world = app.world_mut();
        world.entity_mut(workbench).insert((
            WorkstationWorkbenchLifecycle::ReadyToUnload,
            WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::DRY_FISH,
            },
        ));
        world
            .get_mut::<Inventory>(workbench)
            .unwrap()
            .add_stable(test_id("dried_fish"), 1);
    }

    run_jobs_update(&mut app);

    assert!(
        recipe_execution_job_details(&mut app, drying_rack)
            .into_iter()
            .any(|job| {
                job.lifecycle == JobLifecycle::Open
                    && job.recipe == JobRecipe(crate::gameplay::crafting::DRY_FISH)
                    && job.slot == JobSlotIndex(0)
                    && job.phase == JobRecipeExecutionPhase(RecipeExecutionPhase::UnattendedUnload)
            })
    );
}

#[test]
fn completed_workbench_outputs_do_not_create_output_haul_jobs_before_unload() {
    let (mut app, _settlement, _stash, drying_rack) = drying_rack_job_test_app();
    let workbench = workstation_workbench_entities(&app, drying_rack)[0];

    {
        let world = app.world_mut();
        world.entity_mut(workbench).insert((
            WorkstationWorkbenchLifecycle::ReadyToUnload,
            WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::DRY_FISH,
            },
        ));
        world
            .get_mut::<Inventory>(workbench)
            .unwrap()
            .add_stable(test_id("dried_fish"), 1);
    }

    run_jobs_update(&mut app);

    assert!(
        recipe_execution_job_details(&mut app, drying_rack)
            .into_iter()
            .any(|job| {
                job.lifecycle == JobLifecycle::Open
                    && job.recipe == JobRecipe(crate::gameplay::crafting::DRY_FISH)
                    && job.slot == JobSlotIndex(0)
                    && job.phase == JobRecipeExecutionPhase(RecipeExecutionPhase::UnattendedUnload)
            })
    );
    assert!(
        workstation_output_job_snapshots(&mut app, drying_rack).is_empty(),
        "completed slot inventory should stay on unload jobs, not ordinary output-buffer haul jobs"
    );
}

#[test]
fn unload_jobs_and_output_buffer_haul_jobs_can_coexist_at_one_workstation() {
    let (mut app, _settlement, _stash, drying_rack) = drying_rack_job_test_app();
    let workbench = workstation_workbench_entities(&app, drying_rack)[0];

    {
        let world = app.world_mut();
        world.entity_mut(workbench).insert((
            WorkstationWorkbenchLifecycle::ReadyToUnload,
            WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::DRY_FISH,
            },
        ));
        world
            .get_mut::<Inventory>(workbench)
            .unwrap()
            .add_stable(test_id("dried_fish"), 1);
        workstation_output_inventory_mut(world, drying_rack).add_stable(test_id("dried_fish"), 1);
    }

    run_jobs_update(&mut app);

    let unload_jobs = recipe_execution_job_details(&mut app, drying_rack);
    assert!(
        unload_jobs.iter().any(|job| {
            job.lifecycle == JobLifecycle::Open
                && job.recipe == JobRecipe(crate::gameplay::crafting::DRY_FISH)
                && job.slot == JobSlotIndex(0)
                && job.phase == JobRecipeExecutionPhase(RecipeExecutionPhase::UnattendedUnload)
        }),
        "{unload_jobs:?}"
    );

    let haul_job = workstation_output_job_snapshots(&mut app, drying_rack)
        .into_iter()
        .find(|job| {
            job.is_open_actionable()
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("dried_fish"),
                        amount: 1,
                    })
        })
        .expect("output buffer contents should still expose ordinary workstation output haul jobs");
    assert_eq!(haul_job.source, JobEndpoint::Entity(drying_rack));
}

#[test]
fn multiple_ready_to_unload_workbenches_emit_unattended_unload_jobs_per_slot() {
    let (mut app, _settlement, _stash, drying_rack) = drying_rack_job_test_app();
    let workbenches = workstation_workbench_entities(&app, drying_rack);

    {
        let world = app.world_mut();
        let mut capacity = *world.get::<WorkstationCapacity>(drying_rack).unwrap();
        capacity.worker_slots = 2;
        world.entity_mut(drying_rack).insert(capacity);
        for workbench in workbenches.iter().take(2) {
            world.entity_mut(*workbench).insert((
                WorkstationWorkbenchLifecycle::ReadyToUnload,
                WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::DRY_FISH,
                },
            ));
            world
                .get_mut::<Inventory>(*workbench)
                .unwrap()
                .add_stable(test_id("dried_fish"), 1);
        }
    }

    run_jobs_update(&mut app);

    let unload_jobs = recipe_execution_job_details(&mut app, drying_rack)
        .into_iter()
        .filter(|job| {
            job.lifecycle == JobLifecycle::Open
                && job.recipe == JobRecipe(crate::gameplay::crafting::DRY_FISH)
                && job.phase == JobRecipeExecutionPhase(RecipeExecutionPhase::UnattendedUnload)
        })
        .collect::<Vec<_>>();
    assert_eq!(unload_jobs.len(), 2);
    let mut slots = unload_jobs.iter().map(|job| job.slot.0).collect::<Vec<_>>();
    slots.sort_unstable();
    assert_eq!(slots, vec![0, 1]);
}

#[test]
fn ready_to_unload_jobs_block_when_output_buffer_is_full() {
    let (mut app, _settlement, _stash, drying_rack) = drying_rack_job_test_app();
    let workbench = workstation_workbench_entities(&app, drying_rack)[0];

    {
        let world = app.world_mut();
        world.entity_mut(workbench).insert((
            WorkstationWorkbenchLifecycle::ReadyToUnload,
            WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::DRY_FISH,
            },
        ));
        world
            .get_mut::<Inventory>(workbench)
            .unwrap()
            .add_stable(test_id("dried_fish"), 1);
        let capacity = *world.get::<WorkstationCapacity>(drying_rack).unwrap();
        workstation_output_inventory_mut(world, drying_rack)
            .add_stable(test_id("dried_fish"), capacity.output_buffer_capacity);
    }

    run_jobs_update(&mut app);

    assert!(
        recipe_execution_job_details(&mut app, drying_rack)
            .into_iter()
            .any(|job| {
                job.lifecycle == JobLifecycle::Blocked
                    && job.recipe == JobRecipe(crate::gameplay::crafting::DRY_FISH)
                    && job.slot == JobSlotIndex(0)
                    && job.phase == JobRecipeExecutionPhase(RecipeExecutionPhase::UnattendedUnload)
                    && job.blocked_by
                        == Some(JobBlockedBy(JobBlocker::WorkstationInvalid {
                            workstation: drying_rack,
                            reason: WorkstationJobBlocker::OutputBlocked,
                        }))
            })
    );
}

#[test]
fn ready_to_unload_jobs_reopen_after_citizen_pickup_frees_output_capacity() {
    let (mut app, settlement, _stash, drying_rack) = drying_rack_job_test_app();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Aster", settlement),
            GridPosition::new(0, 0),
        ))
        .id();
    let workbench = workstation_workbench_entities(&app, drying_rack)[0];

    {
        let world = app.world_mut();
        world.entity_mut(workbench).insert((
            WorkstationWorkbenchLifecycle::ReadyToUnload,
            WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::DRY_FISH,
            },
        ));
        world
            .get_mut::<Inventory>(workbench)
            .unwrap()
            .add_stable(test_id("dried_fish"), 1);
        let capacity = *world.get::<WorkstationCapacity>(drying_rack).unwrap();
        workstation_output_inventory_mut(world, drying_rack)
            .add_stable(test_id("dried_fish"), capacity.output_buffer_capacity);
    }

    run_jobs_update(&mut app);
    assert!(
        recipe_execution_job_details(&mut app, drying_rack)
            .into_iter()
            .any(|job| {
                job.lifecycle == JobLifecycle::Blocked
                    && job.recipe == JobRecipe(crate::gameplay::crafting::DRY_FISH)
                    && job.slot == JobSlotIndex(0)
                    && job.phase == JobRecipeExecutionPhase(RecipeExecutionPhase::UnattendedUnload)
                    && job.blocked_by
                        == Some(JobBlockedBy(JobBlocker::WorkstationInvalid {
                            workstation: drying_rack,
                            reason: WorkstationJobBlocker::OutputBlocked,
                        }))
            })
    );

    assert_eq!(
        execute_workstation_output_pickup_for_test(
            &mut app,
            citizen,
            drying_rack,
            test_id("dried_fish"),
            1,
        ),
        Ok(())
    );

    run_jobs_update(&mut app);

    assert!(
        recipe_execution_job_details(&mut app, drying_rack)
            .into_iter()
            .any(|job| {
                job.lifecycle == JobLifecycle::Open
                    && job.recipe == JobRecipe(crate::gameplay::crafting::DRY_FISH)
                    && job.slot == JobSlotIndex(0)
                    && job.phase == JobRecipeExecutionPhase(RecipeExecutionPhase::UnattendedUnload)
            })
    );
}

#[test]
fn passive_processing_workbenches_do_not_emit_unattended_unload_jobs() {
    let (mut app, _settlement, _stash, drying_rack) = drying_rack_job_test_app();
    let workbench = workstation_workbench_entities(&app, drying_rack)[0];

    {
        let world = app.world_mut();
        world.entity_mut(workbench).insert((
            WorkstationWorkbenchLifecycle::PassiveProcessing,
            WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::DRY_FISH,
            },
        ));
    }

    run_jobs_update(&mut app);

    assert!(!recipe_execution_job_details(&mut app, drying_rack)
        .into_iter()
        .any(|job| job.phase == JobRecipeExecutionPhase(RecipeExecutionPhase::UnattendedUnload)));
}

#[test]
fn mixed_attended_and_unattended_workstations_keep_attended_and_unload_phases_distinct() {
    let (mut app, settlement, _stash, _campfire, crafters_hut) = workstation_job_test_app();
    install_catalog_resource_targets(&mut app, settlement);

    let drying_rack = {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
        fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("drying_rack"),
            GridPosition::new(3, 0),
        )
    };
    run_jobs_update_without_invariants(&mut app);
    let drying_workbench = workstation_workbench_entities(&app, drying_rack)[0];

    {
        let world = app.world_mut();
        assert!(apply_unlock(
            &mut world
                .entity_mut(settlement)
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            PRIMITIVE_CRAFTING
        ));
        workstation_station_stock_inventory_mut(world, crafters_hut)
            .add_stable(test_id("sticks"), 2);
        world.entity_mut(drying_workbench).insert((
            WorkstationWorkbenchLifecycle::ReadyToUnload,
            WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::DRY_FISH,
            },
        ));
        world
            .get_mut::<Inventory>(drying_workbench)
            .unwrap()
            .add_stable(test_id("dried_fish"), 1);
    }

    run_recipe_execution_updates(&mut app);
    run_jobs_update(&mut app);

    let attended_jobs = recipe_execution_job_details(&mut app, crafters_hut);
    assert!(
        attended_jobs.iter().any(|job| {
            job.lifecycle == JobLifecycle::Open
                && job.recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
                && job.phase == JobRecipeExecutionPhase(RecipeExecutionPhase::Attended)
        }),
        "{attended_jobs:?}"
    );
    let unattended_jobs = recipe_execution_job_details(&mut app, drying_rack);
    assert!(
        unattended_jobs.iter().any(|job| {
            job.lifecycle == JobLifecycle::Open
                && job.recipe == JobRecipe(crate::gameplay::crafting::DRY_FISH)
                && job.phase == JobRecipeExecutionPhase(RecipeExecutionPhase::UnattendedUnload)
        }),
        "{unattended_jobs:?}"
    );
}

#[test]
fn recipe_execution_jobs_wait_for_fixed_owned_refresh_after_buffer_changes() {
    let (mut app, settlement, _stash, _campfire, crafters_hut) = workstation_job_test_app();
    install_catalog_resource_targets(&mut app, settlement);

    {
        let world = app.world_mut();
        assert!(apply_unlock(
            &mut world
                .entity_mut(settlement)
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            PRIMITIVE_CRAFTING
        ));
        workstation_station_stock_inventory_mut(world, crafters_hut)
            .add_stable(test_id("sticks"), 2);
    }

    run_update_step(&mut app);

    {
        let world = app.world_mut();
        let execution_jobs = world
            .query::<(&JobKind, &JobLifecycle, &JobSource, &JobRecipe)>()
            .iter(world)
            .filter(|(kind, lifecycle, source, recipe)| {
                **kind == JobKind::RecipeExecution
                    && **lifecycle == JobLifecycle::Open
                    && **source == JobSource(JobEndpoint::Entity(crafters_hut))
                    && **recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
            })
            .count();
        assert_eq!(execution_jobs, 0);
    }

    run_recipe_execution_updates(&mut app);
    run_jobs_update(&mut app);

    let world = app.world_mut();
    let execution_jobs = world
        .query::<(&JobKind, &JobLifecycle, &JobSource, &JobRecipe)>()
        .iter(world)
        .filter(|(kind, lifecycle, source, recipe)| {
            **kind == JobKind::RecipeExecution
                && **lifecycle == JobLifecycle::Open
                && **source == JobSource(JobEndpoint::Entity(crafters_hut))
                && **recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
        })
        .count();
    assert_eq!(execution_jobs, 1);
}

#[test]
fn workstation_output_jobs_wait_for_fixed_owned_refresh_after_output_buffer_changes() {
    let (mut app, _settlement, _stash, _campfire, crafters_hut) = workstation_job_test_app();

    {
        let world = app.world_mut();
        workstation_output_inventory_mut(world, crafters_hut)
            .add_stable(test_id("wooden_harpoon"), 1);
    }

    run_update_step(&mut app);

    {
        let world = app.world_mut();
        let output_jobs = world
            .query::<(&JobKind, &JobLifecycle, &JobSource, &JobResourceAmount)>()
            .iter(world)
            .filter(|(kind, lifecycle, source, amount)| {
                **kind == JobKind::HaulWorkstationOutputToStorage
                    && **lifecycle == JobLifecycle::Open
                    && **source == JobSource(JobEndpoint::Entity(crafters_hut))
                    && amount.resource == test_id("wooden_harpoon")
                    && amount.amount == 1
            })
            .count();
        assert_eq!(output_jobs, 0);
    }

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let world = app.world_mut();
    let output_jobs = world
        .query::<(&JobKind, &JobLifecycle, &JobSource, &JobResourceAmount)>()
        .iter(world)
        .filter(|(kind, lifecycle, source, amount)| {
            **kind == JobKind::HaulWorkstationOutputToStorage
                && **lifecycle == JobLifecycle::Open
                && **source == JobSource(JobEndpoint::Entity(crafters_hut))
                && amount.resource == test_id("wooden_harpoon")
                && amount.amount == 1
        })
        .count();
    assert_eq!(output_jobs, 1);
}

#[test]
fn workstation_output_jobs_block_when_public_storage_is_full_and_reopen_when_drained() {
    let (mut app, _settlement, stash, _campfire, crafters_hut) = workstation_job_test_app();

    {
        let world = app.world_mut();
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("berries"), 80);
        workstation_output_inventory_mut(world, crafters_hut)
            .add_stable(test_id("wooden_harpoon"), 1);
    }

    run_jobs_update(&mut app);

    let blocked_job = workstation_output_job_snapshots(&mut app, crafters_hut)
        .into_iter()
        .find(|job| {
            job.is_blocked()
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("wooden_harpoon"),
                        amount: 1,
                    })
                && job.blocker()
                    == Some(JobBlocker::DestinationFull {
                        destination: JobEndpoint::AnyPublicStorage,
                    })
        })
        .expect("workstation output haul jobs should stay blocked when public storage is full");
    assert_eq!(
        blocked_job.blocker_wakeups,
        Some(JobBlockerWakeups::for_blocker(
            JobBlocker::DestinationFull {
                destination: JobEndpoint::AnyPublicStorage,
            }
        ))
    );

    {
        let world = app.world_mut();
        let _ = world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .remove(test_id("berries"), 80);
    }

    run_jobs_update(&mut app);

    let reopened_job = workstation_output_job_snapshots(&mut app, crafters_hut)
        .into_iter()
        .find(|job| {
            job.reopened_from(&blocked_job)
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("wooden_harpoon"),
                        amount: 1,
                    })
        })
        .expect("workstation output haul jobs should reopen when public storage drains");
    assert!(matches!(
        reopened_job.lifecycle,
        JobLifecycle::Open | JobLifecycle::Claimed
    ));
}

#[test]
fn edible_workstation_output_jobs_block_when_public_storage_is_full() {
    let (mut app, _settlement, stash, campfire, _crafters_hut) = workstation_job_test_app();

    {
        let world = app.world_mut();
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("berries"), 80);
        workstation_output_inventory_mut(world, campfire).add_stable(test_id("cooked_fish"), 1);
    }

    run_jobs_update(&mut app);

    let blocked_job = workstation_output_job_snapshots(&mut app, campfire)
        .into_iter()
        .find(|job| {
            job.is_blocked()
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("cooked_fish"),
                        amount: 1,
                    })
                && job.blocker()
                    == Some(JobBlocker::DestinationFull {
                        destination: JobEndpoint::AnyPublicStorage,
                    })
        })
        .expect(
            "edible workstation output haul should block on DestinationFull when storage is full",
        );
    assert_eq!(
        blocked_job.blocker_wakeups,
        Some(JobBlockerWakeups::for_blocker(
            JobBlocker::DestinationFull {
                destination: JobEndpoint::AnyPublicStorage,
            }
        ))
    );
    assert_eq!(
        workstation_output_job_priority(&mut app, campfire, test_id("cooked_fish"))
            .expect("blocked cooked fish output should still expose priority")
            .urgency,
        JobUrgency::Normal
    );
}

#[test]
fn edible_workstation_output_jobs_reopen_when_public_capacity_reservation_clears() {
    let (mut app, settlement, stash, campfire, _crafters_hut) = workstation_job_test_app();

    let capacity_reservation = {
        let world = app.world_mut();
        workstation_output_inventory_mut(world, campfire).add_stable(test_id("cooked_fish"), 1);
        world
            .spawn((
                ResourceReservation,
                ReservationState::Active,
                BelongsToSettlement(settlement),
                ReservationMemberOfSettlement(settlement),
                ReservesTarget(stash),
                Reservation {
                    resource: test_id("cooked_fish"),
                    amount: 80,
                    kind: ReservationKind::Destination,
                    purpose: reservation_purposes::PUBLIC_STORAGE_CAPACITY,
                },
            ))
            .id()
    };

    run_jobs_update(&mut app);

    let blocked_job = workstation_output_job_snapshots(&mut app, campfire)
        .into_iter()
        .find(|job| {
            job.is_blocked()
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("cooked_fish"),
                        amount: 1,
                    })
                && job.blocker()
                    == Some(JobBlocker::DestinationFull {
                        destination: JobEndpoint::AnyPublicStorage,
                    })
        })
        .expect(
            "edible workstation output haul should block when public storage capacity is fully reserved",
        );

    {
        let world = app.world_mut();
        world.spawn((
            ResourceReservation,
            ReservationState::Active,
            BelongsToSettlement(settlement),
            ReservationMemberOfSettlement(settlement),
            ReservesTarget(stash),
            Reservation {
                resource: test_id("cooked_fish"),
                amount: 1,
                kind: ReservationKind::Source,
                purpose: reservation_purposes::PUBLIC_STORAGE_SOURCE,
            },
        ));
    }

    run_jobs_update(&mut app);

    assert!(
        workstation_output_job_snapshots(&mut app, campfire)
            .into_iter()
            .any(|job| {
                job.entity == blocked_job.entity
                    && job.is_blocked()
                    && job.blocker()
                        == Some(JobBlocker::DestinationFull {
                            destination: JobEndpoint::AnyPublicStorage,
                        })
            }),
        "unrelated source reservations should not reopen a capacity-blocked output haul"
    );

    app.world_mut().despawn(capacity_reservation);

    run_jobs_update(&mut app);

    let reopened_job = workstation_output_job_snapshots(&mut app, campfire)
        .into_iter()
        .find(|job| {
            job.reopened_from(&blocked_job)
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("cooked_fish"),
                        amount: 1,
                    })
        })
        .expect("output haul should reopen when the public capacity reservation clears");
    assert!(matches!(
        reopened_job.lifecycle,
        JobLifecycle::Open | JobLifecycle::Claimed
    ));
}

#[test]
fn edible_workstation_output_jobs_batch_meals_up_to_available_public_capacity() {
    let (mut app, _settlement, stash, campfire, _crafters_hut) = workstation_job_test_app();

    {
        let world = app.world_mut();
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("raw_fish"), 78);
        workstation_output_inventory_mut(world, campfire).add_stable(test_id("cooked_fish"), 3);
    }

    run_jobs_update(&mut app);

    let open_job = workstation_output_job_snapshots(&mut app, campfire)
        .into_iter()
        .find(|job| {
            job.lifecycle == JobLifecycle::Open
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("cooked_fish"),
                        amount: 2,
                    })
        })
        .expect(
            "edible workstation output haul should batch ready meals up to the free public capacity",
        );
    assert_eq!(open_job.blocker(), None);
}

#[test]
fn edible_workstation_output_jobs_fall_back_to_single_meal_when_only_one_public_slot_is_free() {
    let (mut app, _settlement, stash, campfire, _crafters_hut) = workstation_job_test_app();

    {
        let world = app.world_mut();
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("raw_fish"), 79);
        workstation_output_inventory_mut(world, campfire).add_stable(test_id("cooked_fish"), 3);
    }

    run_jobs_update(&mut app);

    let open_job = workstation_output_job_snapshots(&mut app, campfire)
        .into_iter()
        .find(|job| {
            job.lifecycle == JobLifecycle::Open
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("cooked_fish"),
                        amount: 1,
                    })
        })
        .expect(
            "edible workstation output haul should stay actionable with a single-meal job when only one public slot is free",
        );
    assert_eq!(open_job.blocker(), None);
}

#[test]
fn edible_workstation_output_jobs_skip_meals_reserved_by_hunger_claims() {
    let (mut app, settlement, _stash, campfire, _crafters_hut) = workstation_job_test_app();
    let hunger_owner = app
        .world_mut()
        .spawn((
            Name::new("Hungry Citizen"),
            Citizen,
            BelongsToSettlement(settlement),
        ))
        .id();

    {
        let world = app.world_mut();
        workstation_output_inventory_mut(world, campfire).add_stable(test_id("cooked_fish"), 1);
        world.spawn((
            ResourceReservation,
            HeldByReservationOwner(hunger_owner),
            ReservesTarget(campfire),
            Reservation {
                resource: test_id("cooked_fish"),
                amount: 1,
                kind: ReservationKind::Source,
                purpose: reservation_purposes::WORKSTATION_OUTPUT_SOURCE,
            },
            BelongsToSettlement(settlement),
        ));
    }

    run_jobs_update(&mut app);

    let reservation_trace = {
        let world = app.world_mut();
        let reservation = world
            .query::<(
                Entity,
                &HeldByReservationOwner,
                &ReservesTarget,
                &Reservation,
            )>()
            .iter(world)
            .find_map(|(entity, owner, target, reservation)| {
                (owner.owner() == hunger_owner
                    && target.target() == campfire
                    && reservation.kind == ReservationKind::Source
                    && reservation.purpose == reservation_purposes::WORKSTATION_OUTPUT_SOURCE
                    && reservation.resource == test_id("cooked_fish")
                    && reservation.amount == 1)
                    .then_some(entity)
            })
            .expect("the hunger reservation should remain visible while output hauling is blocked");
        crate::gameplay::testing::inspectors::reservation_trace_summary(world, reservation)
    };
    assert!(reservation_trace.contains("owner=Hungry Citizen"));
    assert!(reservation_trace.contains("family=workstation-output"));
    assert!(reservation_trace.contains("resource=cooked_fish"));
    assert!(reservation_trace.contains("amount=1"));
    assert!(reservation_trace.contains("purpose=workstation_output_source"));

    assert!(
        workstation_output_job_snapshots(&mut app, campfire)
            .into_iter()
            .all(|job| {
                job.resource_amount
                    != Some(JobResourceAmount {
                        resource: test_id("cooked_fish"),
                        amount: 1,
                    })
            }),
        "output-haul jobs should not claim a workstation meal that a hunger plan already reserved"
    );
}

#[test]
fn edible_workstation_output_jobs_batch_only_unreserved_meals_when_hunger_claims_one() {
    let (mut app, settlement, stash, campfire, _crafters_hut) = workstation_job_test_app();
    let hunger_owner = app
        .world_mut()
        .spawn((
            Name::new("Hungry Citizen"),
            Citizen,
            BelongsToSettlement(settlement),
        ))
        .id();

    {
        let world = app.world_mut();
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("raw_fish"), 78);
        workstation_output_inventory_mut(world, campfire).add_stable(test_id("cooked_fish"), 3);
        world.spawn((
            ResourceReservation,
            HeldByReservationOwner(hunger_owner),
            ReservesTarget(campfire),
            Reservation {
                resource: test_id("cooked_fish"),
                amount: 1,
                kind: ReservationKind::Source,
                purpose: reservation_purposes::WORKSTATION_OUTPUT_SOURCE,
            },
            BelongsToSettlement(settlement),
        ));
    }

    run_jobs_update(&mut app);

    let open_job = workstation_output_job_snapshots(&mut app, campfire)
        .into_iter()
        .find(|job| {
            job.lifecycle == JobLifecycle::Open
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("cooked_fish"),
                        amount: 2,
                    })
        })
        .expect(
            "edible workstation output haul should batch only the unreserved meals after hunger claims one",
        );
    assert_eq!(open_job.blocker(), None);
}

#[test]
fn edible_workstation_output_jobs_keep_unreserved_meals_blocked_when_hunger_reserves_one_in_full_storage()
 {
    let (mut app, settlement, stash, campfire, _crafters_hut) = workstation_job_test_app();
    let hunger_owner = app
        .world_mut()
        .spawn((
            Name::new("Hungry Citizen"),
            Citizen,
            BelongsToSettlement(settlement),
        ))
        .id();

    {
        let world = app.world_mut();
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("raw_fish"), 80);
        workstation_output_inventory_mut(world, campfire).add_stable(test_id("cooked_fish"), 2);
        world.spawn((
            ResourceReservation,
            HeldByReservationOwner(hunger_owner),
            ReservesTarget(campfire),
            Reservation {
                resource: test_id("cooked_fish"),
                amount: 1,
                kind: ReservationKind::Source,
                purpose: reservation_purposes::WORKSTATION_OUTPUT_SOURCE,
            },
            BelongsToSettlement(settlement),
        ));
    }

    run_jobs_update(&mut app);

    let blocked_job = workstation_output_job_snapshots(&mut app, campfire)
        .into_iter()
        .find(|job| {
            job.is_blocked()
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("cooked_fish"),
                        amount: 1,
                    })
                && job.blocker()
                    == Some(JobBlocker::DestinationFull {
                        destination: JobEndpoint::AnyPublicStorage,
                    })
        })
        .expect(
            "the unreserved cooked fish should still produce a DestinationFull output-haul blocker while hunger reserves one meal",
        );
    assert_eq!(
        blocked_job.blocker_wakeups,
        Some(JobBlockerWakeups::for_blocker(
            JobBlocker::DestinationFull {
                destination: JobEndpoint::AnyPublicStorage,
            }
        ))
    );
}

#[test]
fn edible_workstation_output_jobs_gain_priority_when_public_ready_meals_are_missing() {
    let (mut app, settlement, _stash, campfire, crafters_hut) = workstation_job_test_app();

    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
        let _ = fixture.citizen("Aster", GridPosition::new(0, 1));
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement fixture should include resource targets");
        targets.set_reserve_days(3);
        workstation_output_inventory_mut(world, campfire).add_stable(test_id("cooked_fish"), 1);
        workstation_output_inventory_mut(world, crafters_hut)
            .add_stable(test_id("wooden_harpoon"), 1);
    }

    run_jobs_update(&mut app);

    let edible_priority =
        workstation_output_job_priority(&mut app, campfire, test_id("cooked_fish"))
            .expect("edible workstation output should get a haul job");
    let tool_priority =
        workstation_output_job_priority(&mut app, crafters_hut, test_id("wooden_harpoon"))
            .expect("non-food workstation output should still get a haul job");

    assert_eq!(edible_priority.work_category, tool_priority.work_category);
    assert_eq!(edible_priority.labor_priority, tool_priority.labor_priority);
    assert_eq!(edible_priority.urgency, JobUrgency::ImmediateFoodAccess);
    assert_eq!(tool_priority.urgency, JobUrgency::Normal);
}

#[test]
fn edible_workstation_output_jobs_outrank_campfire_input_hauls_when_ready_food_is_missing() {
    let (mut app, settlement, stash, campfire, _crafters_hut) = workstation_job_test_app();
    let campfire_workbench = workstation_workbench_entities(&app, campfire)[0];

    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
        let _ = fixture.citizen("Aster", GridPosition::new(0, 1));
        let _ = fixture.citizen("Bram", GridPosition::new(0, 2));
        world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement fixture should include resource targets")
            .set_reserve_days(3);
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("raw_fish"), 2);
        workstation_output_inventory_mut(world, campfire).add_stable(test_id("cooked_fish"), 1);
        assert!(apply_unlock(
            &mut world
                .entity_mut(settlement)
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            FOOD_PREPARATION
        ));
    }

    run_jobs_update(&mut app);

    let output_priority =
        workstation_output_job_priority(&mut app, campfire, test_id("cooked_fish"))
            .expect("cooked fish output should get a haul job");
    let input_priority = workstation_input_job_priority(
        &mut app,
        campfire_workbench,
        crate::gameplay::crafting::COOK_FISH,
        test_id("raw_fish"),
    )
    .expect("raw fish should still get a campfire input haul");

    assert_eq!(output_priority.urgency, JobUrgency::ImmediateFoodAccess);
    assert_eq!(input_priority.urgency, JobUrgency::PipelineUnblocker);
}

#[test]
fn edible_workstation_output_jobs_keep_base_priority_when_public_ready_meals_are_sufficient() {
    let (mut app, settlement, stash, campfire, crafters_hut) = workstation_job_test_app();

    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
        let _ = fixture.citizen("Aster", GridPosition::new(0, 1));
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement fixture should include resource targets");
        targets.set_reserve_days(3);
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("cooked_fish"), 4);
        workstation_output_inventory_mut(world, campfire).add_stable(test_id("cooked_fish"), 1);
        workstation_output_inventory_mut(world, crafters_hut)
            .add_stable(test_id("wooden_harpoon"), 1);
    }

    run_jobs_update(&mut app);

    let edible_priority =
        workstation_output_job_priority(&mut app, campfire, test_id("cooked_fish"))
            .expect("edible workstation output should get a haul job");
    let tool_priority =
        workstation_output_job_priority(&mut app, crafters_hut, test_id("wooden_harpoon"))
            .expect("non-food workstation output should still get a haul job");

    assert_eq!(edible_priority.urgency, JobUrgency::Normal);
    assert_eq!(tool_priority.urgency, JobUrgency::Normal);
}

#[test]
fn preserved_output_jobs_keep_pipeline_unblocker_urgency_when_ready_food_is_already_sufficient() {
    let (mut app, settlement, stash, drying_rack) = drying_rack_job_test_app();

    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
        let _ = fixture.citizen("Aster", GridPosition::new(0, 1));
        world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement fixture should include resource targets")
            .set_reserve_days(3);
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("cooked_fish"), 4);
        workstation_output_inventory_mut(world, drying_rack).add_stable(test_id("dried_fish"), 1);
    }

    run_jobs_update(&mut app);

    let preserved_priority =
        workstation_output_job_priority(&mut app, drying_rack, test_id("dried_fish"))
            .expect("preserved edible output should get a haul job");

    assert_eq!(preserved_priority.urgency, JobUrgency::PipelineUnblocker);
}

#[test]
fn attended_cooking_execution_jobs_gain_immediate_food_access_urgency() {
    let (mut app, settlement, stash, campfire, _crafters_hut) = workstation_job_test_app();
    let workbench = workstation_workbench_entities(&app, campfire)[0];

    {
        let world = app.world_mut();
        {
            let mut targets = world
                .get_mut::<SettlementResourceTargets>(settlement)
                .expect("settlement fixture should include resource targets");
            targets.set_reserve_days(3);
            targets.set(test_id("cooked_fish"), 1);
        }
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("raw_fish"), 2);
        assert!(apply_unlock(
            &mut world
                .entity_mut(settlement)
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            FOOD_PREPARATION
        ));
        world.entity_mut(workbench).insert((
            WorkstationWorkbenchLifecycle::Ready,
            WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::COOK_FISH,
            },
        ));
        world
            .get_mut::<Inventory>(workbench)
            .unwrap()
            .add_stable(test_id("raw_fish"), 1);
    }

    run_recipe_execution_updates(&mut app);

    let priority = workstation_recipe_execution_priority(
        &mut app,
        campfire,
        crate::gameplay::crafting::COOK_FISH,
        RecipeExecutionPhase::Attended,
    )
    .expect("cook_fish should get an attended execution job");

    assert_eq!(priority.urgency, JobUrgency::PipelineUnblocker);
}

#[test]
fn unattended_drying_execution_jobs_gain_immediate_food_access_urgency() {
    let (mut app, settlement, _stash, drying_rack) = drying_rack_job_test_app();
    let workbench = workstation_workbench_entities(&app, drying_rack)[0];

    {
        let world = app.world_mut();
        world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement fixture should include resource targets")
            .set_reserve_days(3);
        world.entity_mut(workbench).insert((
            WorkstationWorkbenchLifecycle::ReadyToUnload,
            WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::DRY_FISH,
            },
        ));
        world
            .get_mut::<Inventory>(workbench)
            .unwrap()
            .add_stable(test_id("dried_fish"), 1);
    }

    run_recipe_execution_updates(&mut app);

    let unload_priority = workstation_recipe_execution_priority(
        &mut app,
        drying_rack,
        crate::gameplay::crafting::DRY_FISH,
        RecipeExecutionPhase::UnattendedUnload,
    )
    .expect("ready-to-unload dried fish should get an unload job");

    assert_eq!(unload_priority.urgency, JobUrgency::ImmediateFoodAccess);

    {
        let world = app.world_mut();
        let _ = world
            .get_mut::<Inventory>(workbench)
            .unwrap()
            .remove(test_id("dried_fish"), 1);
        world
            .entity_mut(workbench)
            .insert(WorkstationWorkbenchLifecycle::Ready);
        world
            .get_mut::<Inventory>(workbench)
            .unwrap()
            .add_stable(test_id("raw_fish"), 1);
    }

    run_recipe_execution_updates(&mut app);

    let start_priority = workstation_recipe_execution_priority(
        &mut app,
        drying_rack,
        crate::gameplay::crafting::DRY_FISH,
        RecipeExecutionPhase::UnattendedStart,
    )
    .expect("ready dried fish workbench should get a start job");

    assert_eq!(start_priority.urgency, JobUrgency::PipelineUnblocker);
}

#[test]
fn unattended_drying_unload_jobs_preempt_new_start_jobs_when_ready_food_is_missing() {
    let (mut app, settlement, _stash, drying_rack) = drying_rack_job_test_app();
    let workbenches = workstation_workbench_entities(&app, drying_rack);

    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
        let _ = fixture.citizen("Aster", GridPosition::new(0, 1));
        world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement fixture should include resource targets")
            .set_reserve_days(3);
        let mut settlement_entity = world.entity_mut(settlement);
        let mut unlocks = settlement_entity
            .get_mut::<SettlementUnlockState>()
            .unwrap();
        assert!(apply_unlock(&mut unlocks, FOOD_PREPARATION));
        assert!(apply_unlock(&mut unlocks, FOOD_PRESERVATION));

        world.entity_mut(workbenches[0]).insert((
            WorkstationWorkbenchLifecycle::ReadyToUnload,
            WorkstationWorkbenchAssignment { recipe: DRY_FISH },
        ));
        world
            .get_mut::<Inventory>(workbenches[0])
            .unwrap()
            .add_stable(test_id("dried_fish"), 1);

        world.entity_mut(workbenches[1]).insert((
            WorkstationWorkbenchLifecycle::Ready,
            WorkstationWorkbenchAssignment { recipe: DRY_FISH },
        ));
        world
            .get_mut::<Inventory>(workbenches[1])
            .unwrap()
            .add_stable(test_id("raw_fish"), 1);
    }

    run_recipe_execution_updates(&mut app);

    let unload_priority = workstation_recipe_execution_priority(
        &mut app,
        drying_rack,
        crate::gameplay::crafting::DRY_FISH,
        RecipeExecutionPhase::UnattendedUnload,
    )
    .expect("ready-to-unload dried fish should get an unload job");
    assert_eq!(unload_priority.urgency, JobUrgency::ImmediateFoodAccess);
    assert!(
        workstation_recipe_execution_priority(
            &mut app,
            drying_rack,
            crate::gameplay::crafting::DRY_FISH,
            RecipeExecutionPhase::UnattendedStart,
        )
        .is_none(),
        "ready-to-unload food work should take the available drying slot before new starts"
    );
}

#[test]
fn workstation_output_jobs_reconcile_after_citizen_pickup_reduces_output_stack() {
    let (mut app, settlement, _stash, campfire, _crafters_hut) = workstation_job_test_app();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Aster", settlement),
            GridPosition::new(0, 0),
        ))
        .id();

    {
        let world = app.world_mut();
        workstation_output_inventory_mut(world, campfire).add_stable(test_id("cooked_fish"), 2);
    }

    run_jobs_update(&mut app);
    assert!(
        workstation_output_job_snapshots(&mut app, campfire)
            .into_iter()
            .any(|job| {
                job.lifecycle == JobLifecycle::Open
                    && job.resource_amount
                        == Some(JobResourceAmount {
                            resource: test_id("cooked_fish"),
                            amount: 2,
                        })
            })
    );

    assert_eq!(
        execute_workstation_output_pickup_for_test(
            &mut app,
            citizen,
            campfire,
            test_id("cooked_fish"),
            1,
        ),
        Ok(())
    );

    run_jobs_update(&mut app);

    let snapshots = workstation_output_job_snapshots(&mut app, campfire);
    assert!(
        snapshots.iter().any(|job| {
            job.lifecycle == JobLifecycle::Open
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("cooked_fish"),
                        amount: 1,
                    })
        }),
        "{snapshots:?}"
    );
}

#[test]
fn workstation_output_jobs_block_when_storage_route_is_unreachable_and_reopen_when_access_returns()
{
    let (mut app, _settlement, _stash, _campfire, crafters_hut) = workstation_job_test_app();

    {
        let world = app.world_mut();
        let navigation = NavigationGridBuilder::new(UVec2::new(8, 4), 1)
            .building_cells(&[
                GridPosition::new(0, 1),
                GridPosition::new(1, 0),
                GridPosition::new(1, 1),
            ])
            .build();
        let existing_map = world
            .query_filtered::<Entity, With<WorldMap>>()
            .iter(world)
            .next();
        if let Some(map) = existing_map {
            world.entity_mut(map).insert(navigation);
        } else {
            world.spawn((WorldMap, navigation));
        }
        workstation_output_inventory_mut(world, crafters_hut)
            .add_stable(test_id("wooden_harpoon"), 1);
    }

    run_jobs_update(&mut app);

    let blocked_jobs = {
        let world = app.world_mut();
        world
            .query::<(
                &JobKind,
                &JobLifecycle,
                &JobSource,
                &JobResourceAmount,
                Option<&JobBlockedBy>,
            )>()
            .iter(world)
            .filter(|(kind, lifecycle, source, amount, blocked_by)| {
                **kind == JobKind::HaulWorkstationOutputToStorage
                    && **lifecycle == JobLifecycle::Blocked
                    && **source == JobSource(JobEndpoint::Entity(crafters_hut))
                    && amount.resource == test_id("wooden_harpoon")
                    && amount.amount == 1
                    && *blocked_by
                        == Some(&JobBlockedBy(JobBlocker::RouteUnavailable {
                            source: JobEndpoint::Entity(crafters_hut),
                            destination: JobEndpoint::AnyPublicStorage,
                        }))
            })
            .count()
    };
    assert_eq!(blocked_jobs, 1);

    {
        let world = app.world_mut();
        let navigation = NavigationGridBuilder::new(UVec2::new(8, 4), 1).build();
        let map = world
            .query_filtered::<Entity, With<WorldMap>>()
            .iter(world)
            .next()
            .expect("workstation test app should have a world map");
        world.entity_mut(map).insert(navigation);
    }

    run_jobs_update(&mut app);

    let reopened_jobs = {
        let world = app.world_mut();
        world
            .query::<(&JobKind, &JobLifecycle, &JobSource, &JobResourceAmount)>()
            .iter(world)
            .filter(|(kind, lifecycle, source, amount)| {
                **kind == JobKind::HaulWorkstationOutputToStorage
                    && **lifecycle == JobLifecycle::Open
                    && **source == JobSource(JobEndpoint::Entity(crafters_hut))
                    && amount.resource == test_id("wooden_harpoon")
                    && amount.amount == 1
            })
            .count()
    };
    assert_eq!(reopened_jobs, 1);
}

#[test]
fn workstation_output_jobs_reopen_when_public_storage_moves_into_reach() {
    let (mut app, _settlement, stash, campfire, crafters_hut) = workstation_job_test_app();

    {
        let world = app.world_mut();
        let navigation = NavigationGridBuilder::new(UVec2::new(8, 4), 1)
            .building_cells(&[
                GridPosition::new(0, 1),
                GridPosition::new(1, 0),
                GridPosition::new(1, 1),
            ])
            .build();
        let existing_map = world
            .query_filtered::<Entity, With<WorldMap>>()
            .iter(world)
            .next();
        if let Some(map) = existing_map {
            world.entity_mut(map).insert(navigation);
        } else {
            world.spawn((WorldMap, navigation));
        }
        workstation_output_inventory_mut(world, crafters_hut)
            .add_stable(test_id("wooden_harpoon"), 1);
    }

    run_jobs_update(&mut app);

    let blocked_job = workstation_output_job_snapshots(&mut app, crafters_hut)
        .into_iter()
        .find(|job| {
            job.is_blocked()
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("wooden_harpoon"),
                        amount: 1,
                    })
                && job.blocker()
                    == Some(JobBlocker::RouteUnavailable {
                        source: JobEndpoint::Entity(crafters_hut),
                        destination: JobEndpoint::AnyPublicStorage,
                    })
        })
        .expect("output haul should start blocked while the stash approach is unreachable");

    {
        let world = app.world_mut();
        world.entity_mut(campfire).insert(GridPosition::new(2, 1));
    }

    run_jobs_update(&mut app);

    assert!(
        workstation_output_job_snapshots(&mut app, crafters_hut)
            .into_iter()
            .any(|job| {
                job.entity == blocked_job.entity
                    && job.is_blocked()
                    && job.blocker()
                        == Some(JobBlocker::RouteUnavailable {
                            source: JobEndpoint::Entity(crafters_hut),
                            destination: JobEndpoint::AnyPublicStorage,
                        })
            }),
        "moving an unrelated workstation should not reopen the blocked output haul"
    );

    {
        let world = app.world_mut();
        world.entity_mut(stash).insert(GridPosition::new(0, 2));
    }

    run_jobs_update(&mut app);

    let reopened_job = workstation_output_job_snapshots(&mut app, crafters_hut)
        .into_iter()
        .find(|job| {
            job.reopened_from(&blocked_job)
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("wooden_harpoon"),
                        amount: 1,
                    })
        })
        .expect("output haul should reopen when a public storage endpoint moves into reach");
    assert!(matches!(
        reopened_job.lifecycle,
        JobLifecycle::Open | JobLifecycle::Claimed
    ));
}

#[test]
fn workstation_recipe_execution_jobs_block_when_inputs_are_missing_and_reopen_when_buffered() {
    let (mut app, settlement, _stash, _campfire, crafters_hut) = workstation_job_test_app();
    install_catalog_resource_targets(&mut app, settlement);

    {
        let world = app.world_mut();
        assert!(apply_unlock(
            &mut world
                .entity_mut(settlement)
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            PRIMITIVE_CRAFTING
        ));
    }

    run_recipe_execution_updates(&mut app);
    assert!(
        recipe_execution_job_snapshots(&mut app, crafters_hut).is_empty(),
        "recipe execution jobs should stay absent until a workbench receives committed inputs"
    );

    {
        let world = app.world_mut();
        workstation_station_stock_inventory_mut(world, crafters_hut)
            .add_stable(test_id("sticks"), 2);
    }

    run_recipe_execution_updates(&mut app);

    let reopened_job = recipe_execution_job_snapshots(&mut app, crafters_hut)
        .into_iter()
        .find(|job| job.recipe == Some(JobRecipe(CRAFT_WOODEN_HARPOON)))
        .expect("recipe execution jobs should appear once a ready workbench is materialized");
    assert!(matches!(
        reopened_job.lifecycle,
        JobLifecycle::Open | JobLifecycle::Claimed
    ));
}

#[test]
fn recipe_execution_jobs_require_buffered_inputs_and_free_workstation_slots() {
    let (mut app, settlement, _stash, campfire, crafters_hut) = workstation_job_test_app();
    install_catalog_resource_targets(&mut app, settlement);

    {
        let world = app.world_mut();
        let mut settlement_entity = world.entity_mut(settlement);
        let mut unlocks = settlement_entity
            .get_mut::<SettlementUnlockState>()
            .unwrap();
        assert!(apply_unlock(&mut unlocks, FOOD_PREPARATION));
        assert!(apply_unlock(&mut unlocks, PRIMITIVE_CRAFTING));
    }
    {
        let world = app.world_mut();
        {
            workstation_station_stock_inventory_mut(world, campfire).add_at_time(
                test_id("raw_fish"),
                1,
                crate::gameplay::world::GameTime::default(),
                &crate::gameplay::world::GameTimeConfig::default(),
            );
        }
        {
            workstation_station_stock_inventory_mut(world, crafters_hut)
                .add_stable(test_id("sticks"), 2);
        }
    }

    run_recipe_execution_updates(&mut app);

    let world = app.world_mut();
    let jobs: Vec<_> = world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &JobSource,
            &JobWorkAmount,
            &JobSlotIndex,
            &JobRecipe,
        )>()
        .iter(world)
        .filter(|(kind, lifecycle, _, _, _, _)| {
            **kind == JobKind::RecipeExecution && **lifecycle == JobLifecycle::Open
        })
        .map(|(kind, lifecycle, source, work_amount, slot, recipe)| {
            (*kind, *lifecycle, *source, *work_amount, *slot, *recipe)
        })
        .collect();

    assert_eq!(jobs.len(), 1);
    assert!(
        jobs.iter()
            .any(|(_kind, _lifecycle, source, work_amount, slot, recipe)| {
                *source == JobSource(JobEndpoint::Entity(crafters_hut))
                    && *work_amount == JobWorkAmount(40)
                    && *slot == JobSlotIndex(0)
                    && *recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
            })
    );
}

#[test]
fn recipe_execution_jobs_use_the_limited_crafter_slot_for_the_largest_tool_deficit() {
    let (mut app, settlement, stash, _campfire, crafters_hut) = workstation_job_test_app();

    {
        let world = app.world_mut();
        {
            let mut stash_entity = world.entity_mut(stash);
            let mut inventory = stash_entity.get_mut::<Inventory>().unwrap();
            inventory.add_stable(test_id("wooden_harpoon"), 1);
        }
        let mut settlement_entity = world.entity_mut(settlement);
        let mut targets = settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap();
        targets.set(test_id("wooden_harpoon"), 2);
        targets.set(test_id("primitive_knife"), 2);
        let mut unlocks = settlement_entity
            .get_mut::<SettlementUnlockState>()
            .unwrap();
        assert!(apply_unlock(&mut unlocks, PRIMITIVE_CRAFTING));
    }
    {
        let world = app.world_mut();
        workstation_station_stock_inventory_mut(world, crafters_hut)
            .add_stable(test_id("sticks"), 3);
        workstation_station_stock_inventory_mut(world, crafters_hut)
            .add_stable(test_id("stone"), 1);
    }

    run_recipe_execution_updates(&mut app);

    let world = app.world_mut();
    let jobs: Vec<_> = world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &JobSource,
            &JobWorkAmount,
            &JobSlotIndex,
            &JobRecipe,
        )>()
        .iter(world)
        .filter(|(kind, lifecycle, _, _, _, _)| {
            **kind == JobKind::RecipeExecution && **lifecycle == JobLifecycle::Open
        })
        .map(|(kind, lifecycle, source, work_amount, slot, recipe)| {
            (*kind, *lifecycle, *source, *work_amount, *slot, *recipe)
        })
        .collect();

    assert_eq!(jobs.len(), 1);
    assert_eq!(
        jobs[0],
        (
            JobKind::RecipeExecution,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(crafters_hut)),
            JobWorkAmount(35),
            JobSlotIndex(0),
            JobRecipe(CRAFT_PRIMITIVE_KNIFE),
        )
    );
}

#[test]
fn recipe_execution_jobs_break_zero_coverage_ties_toward_the_smaller_tool_target() {
    let (mut app, settlement, _stash, _campfire, crafters_hut) = workstation_job_test_app();

    {
        let world = app.world_mut();
        let mut settlement_entity = world.entity_mut(settlement);
        let mut targets = settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap();
        targets.set(test_id("wooden_harpoon"), 12);
        targets.set(test_id("primitive_knife"), 6);
        let mut unlocks = settlement_entity
            .get_mut::<SettlementUnlockState>()
            .unwrap();
        assert!(apply_unlock(&mut unlocks, PRIMITIVE_CRAFTING));
    }
    {
        let world = app.world_mut();
        workstation_station_stock_inventory_mut(world, crafters_hut)
            .add_stable(test_id("sticks"), 3);
        workstation_station_stock_inventory_mut(world, crafters_hut)
            .add_stable(test_id("stone"), 1);
    }

    run_recipe_execution_updates(&mut app);

    let world = app.world_mut();
    let jobs: Vec<_> = world
        .query::<(&JobKind, &JobLifecycle, &JobSource, &JobRecipe)>()
        .iter(world)
        .filter(|(kind, lifecycle, _, _)| {
            **kind == JobKind::RecipeExecution && **lifecycle == JobLifecycle::Open
        })
        .map(|(kind, lifecycle, source, recipe)| (*kind, *lifecycle, *source, *recipe))
        .collect();

    assert_eq!(jobs.len(), 1);
    assert_eq!(
        jobs[0],
        (
            JobKind::RecipeExecution,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(crafters_hut)),
            JobRecipe(CRAFT_PRIMITIVE_KNIFE),
        )
    );
}

#[test]
fn workstation_output_jobs_move_finished_goods_back_to_public_storage() {
    let (mut app, _settlement, _stash, campfire, crafters_hut) = workstation_job_test_app();

    {
        let world = app.world_mut();
        {
            workstation_output_inventory_mut(world, campfire).add_at_time(
                test_id("cooked_fish"),
                2,
                crate::gameplay::world::GameTime::default(),
                &crate::gameplay::world::GameTimeConfig::default(),
            );
        }
        {
            workstation_output_inventory_mut(world, crafters_hut)
                .add_stable(test_id("wooden_harpoon"), 1);
        }
    }

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let jobs: Vec<_> = world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &JobSource,
            &JobDestination,
            &JobResourceAmount,
        )>()
        .iter(world)
        .filter(|(kind, lifecycle, _, _, _)| {
            **kind == JobKind::HaulWorkstationOutputToStorage && **lifecycle == JobLifecycle::Open
        })
        .map(|(kind, lifecycle, source, destination, resource_amount)| {
            (*kind, *lifecycle, *source, *destination, *resource_amount)
        })
        .collect();

    assert_eq!(jobs.len(), 2);
    assert!(jobs.iter().any(
        |(_kind, _lifecycle, source, destination, resource_amount)| {
            *source == JobSource(JobEndpoint::Entity(campfire))
                && *destination == JobDestination(JobEndpoint::AnyPublicStorage)
                && resource_amount.resource == test_id("cooked_fish")
                && resource_amount.amount == 2
        }
    ));
    assert!(jobs.iter().any(
        |(_kind, _lifecycle, source, destination, resource_amount)| {
            *source == JobSource(JobEndpoint::Entity(crafters_hut))
                && *destination == JobDestination(JobEndpoint::AnyPublicStorage)
                && resource_amount.resource == test_id("wooden_harpoon")
                && resource_amount.amount == 1
        }
    ));
}

#[test]
fn workstation_recipe_execution_jobs_fill_multiple_slots_with_distinct_assignments() {
    let (mut app, settlement, _stash, _campfire, crafters_hut) = workstation_job_test_app();

    {
        let world = app.world_mut();
        assert!(apply_unlock(
            &mut world
                .entity_mut(settlement)
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            PRIMITIVE_CRAFTING
        ));
        let mut capacity = *world
            .entity(crafters_hut)
            .get::<WorkstationCapacity>()
            .unwrap();
        capacity.worker_slots = 2;
        capacity.workbench_slots = 2;
        world.entity_mut(crafters_hut).insert(capacity);
        world
            .entity_mut(settlement)
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set(test_id("wooden_harpoon"), 2);
    }
    run_update_step(&mut app);
    assert_eq!(
        app.world()
            .entity(crafters_hut)
            .get::<WorkstationWorkbenchEntities>()
            .unwrap()
            .len(),
        2
    );
    {
        let world = app.world_mut();
        workstation_station_stock_inventory_mut(world, crafters_hut)
            .add_stable(test_id("sticks"), 4);
    }
    run_recipe_execution_updates(&mut app);

    let world = app.world_mut();
    let mut jobs: Vec<_> = world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &JobSource,
            &JobSlotIndex,
            &JobRecipe,
        )>()
        .iter(world)
        .filter(|(kind, lifecycle, source, _slot, recipe)| {
            **kind == JobKind::RecipeExecution
                && **lifecycle == JobLifecycle::Open
                && **source == JobSource(JobEndpoint::Entity(crafters_hut))
                && **recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
        })
        .map(|(kind, lifecycle, source, slot, recipe)| (*kind, *lifecycle, *source, *slot, *recipe))
        .collect();
    jobs.sort_by_key(|(_, _, _, slot, _)| slot.0);

    assert_eq!(
        jobs,
        vec![
            (
                JobKind::RecipeExecution,
                JobLifecycle::Open,
                JobSource(JobEndpoint::Entity(crafters_hut)),
                JobSlotIndex(0),
                JobRecipe(CRAFT_WOODEN_HARPOON),
            ),
            (
                JobKind::RecipeExecution,
                JobLifecycle::Open,
                JobSource(JobEndpoint::Entity(crafters_hut)),
                JobSlotIndex(1),
                JobRecipe(CRAFT_WOODEN_HARPOON),
            ),
        ]
    );
}

#[test]
fn occupied_worker_slots_block_execution_jobs_without_unassigning_ready_workbenches() {
    let (mut app, settlement, _stash, _campfire, crafters_hut) = workstation_job_test_app();

    {
        let world = app.world_mut();
        assert!(apply_unlock(
            &mut world
                .entity_mut(settlement)
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            PRIMITIVE_CRAFTING
        ));
        let mut capacity = *world
            .entity(crafters_hut)
            .get::<WorkstationCapacity>()
            .unwrap();
        capacity.worker_slots = 1;
        capacity.workbench_slots = 2;
        world.entity_mut(crafters_hut).insert(capacity);
        world
            .entity_mut(settlement)
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set(test_id("wooden_harpoon"), 2);
    }
    run_update_step(&mut app);
    {
        let world = app.world_mut();
        workstation_station_stock_inventory_mut(world, crafters_hut)
            .add_stable(test_id("sticks"), 4);
        world
            .entity_mut(crafters_hut)
            .insert(ActiveWorkstationWorkers(1));
    }

    run_recipe_execution_updates(&mut app);

    let workbenches = workstation_workbench_entities(&app, crafters_hut);
    let ready_workbenches = {
        let world = app.world();
        workbenches
            .iter()
            .filter(|workbench| {
                world
                    .entity(**workbench)
                    .get::<WorkstationWorkbenchLifecycle>()
                    == Some(&WorkstationWorkbenchLifecycle::Ready)
                    && world
                        .entity(**workbench)
                        .get::<WorkstationWorkbenchAssignment>()
                        .is_some_and(|assignment| assignment.recipe == CRAFT_WOODEN_HARPOON)
            })
            .count()
    };
    let blocked_execution_jobs = recipe_execution_job_snapshots(&mut app, crafters_hut)
        .into_iter()
        .filter(|job| {
            job.lifecycle == JobLifecycle::Blocked
                && job.recipe == Some(JobRecipe(CRAFT_WOODEN_HARPOON))
                && job.blocker()
                    == Some(JobBlocker::WorkstationInvalid {
                        workstation: crafters_hut,
                        reason: WorkstationJobBlocker::NoExecutionSlots,
                    })
        })
        .count();

    assert_eq!(ready_workbenches, 2);
    assert_eq!(blocked_execution_jobs, 1);
}

#[test]
fn workstation_recipe_execution_jobs_report_no_ready_workbench_when_capacity_is_committed_elsewhere()
 {
    let (mut app, settlement, stash, campfire, _crafters_hut) = workstation_job_test_app();
    let workbench = workstation_workbench_entities(&app, campfire)[0];

    {
        let world = app.world_mut();
        assert!(apply_unlock(
            &mut world
                .entity_mut(settlement)
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            FOOD_PREPARATION
        ));
        assert!(apply_unlock(
            &mut world
                .entity_mut(settlement)
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            GRAIN_PREPARATION
        ));
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("raw_fish"), 2);
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("barley_grain"), 1);
        let mut settlement_entity = world.entity_mut(settlement);
        let mut targets = settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap();
        targets.set(test_id("barley_porridge"), 1);
        world.entity_mut(workbench).insert((
            WorkstationWorkbenchLifecycle::Ready,
            WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::COOK_FISH,
            },
            Inventory::default(),
        ));
    }

    run_jobs_update(&mut app);

    let blocked_jobs = recipe_execution_job_snapshots(&mut app, campfire)
        .into_iter()
        .filter(|job| {
            job.lifecycle == JobLifecycle::Blocked
                && job.blocker()
                    == Some(JobBlocker::WorkstationInvalid {
                        workstation: campfire,
                        reason: WorkstationJobBlocker::NoReadyWorkbench,
                    })
        })
        .count();

    assert_eq!(blocked_jobs, 1);
}

#[test]
fn assigned_workbench_waiting_for_inputs_blocks_recipe_execution_with_input_specific_reason() {
    let (mut app, settlement, _stash, campfire, _crafters_hut) = workstation_job_test_app();
    let workbench = workstation_workbench_entities(&app, campfire)[0];

    {
        let world = app.world_mut();
        assert!(apply_unlock(
            &mut world
                .entity_mut(settlement)
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            FOOD_PREPARATION
        ));
        assert!(apply_unlock(
            &mut world
                .entity_mut(settlement)
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            GRAIN_PREPARATION
        ));
        world
            .entity_mut(settlement)
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set(test_id("barley_porridge"), 1);
        world.entity_mut(workbench).insert((
            WorkstationWorkbenchLifecycle::AwaitingInputs,
            WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::COOK_BARLEY_PORRIDGE,
            },
            Inventory::default(),
        ));
    }

    run_recipe_execution_updates(&mut app);

    let blocked_jobs = recipe_execution_job_snapshots(&mut app, campfire)
        .into_iter()
        .filter(|job| {
            job.lifecycle == JobLifecycle::Blocked
                && job.recipe == Some(JobRecipe(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE))
                && job.blocker()
                    == Some(JobBlocker::WorkstationInvalid {
                        workstation: campfire,
                        reason: WorkstationJobBlocker::MissingWorkbenchInputs,
                    })
        })
        .count();

    assert_eq!(blocked_jobs, 1);
}

#[test]
fn blocked_food_execution_jobs_keep_identity_and_update_blockers_when_state_changes() {
    let (mut app, settlement, _stash, campfire, _crafters_hut) = workstation_job_test_app();
    let workbench = workstation_workbench_entities(&app, campfire)[0];

    {
        let world = app.world_mut();
        assert!(apply_unlock(
            &mut world
                .entity_mut(settlement)
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            FOOD_PREPARATION
        ));
        assert!(apply_unlock(
            &mut world
                .entity_mut(settlement)
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            GRAIN_PREPARATION
        ));
        world
            .entity_mut(settlement)
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set(test_id("barley_porridge"), 1);
        world.entity_mut(workbench).insert((
            WorkstationWorkbenchLifecycle::AwaitingInputs,
            WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::COOK_BARLEY_PORRIDGE,
            },
            Inventory::default(),
        ));
    }

    run_recipe_execution_updates(&mut app);

    let first_blocked = recipe_execution_job_snapshots(&mut app, campfire)
        .into_iter()
        .find(|job| {
            job.lifecycle == JobLifecycle::Blocked
                && job.recipe == Some(JobRecipe(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE))
                && job.blocker()
                    == Some(JobBlocker::WorkstationInvalid {
                        workstation: campfire,
                        reason: WorkstationJobBlocker::MissingWorkbenchInputs,
                    })
        })
        .expect("barley porridge execution should block on missing workbench inputs");

    run_recipe_execution_updates(&mut app);

    let repeated_blocked = recipe_execution_job_snapshots(&mut app, campfire)
        .into_iter()
        .find(|job| job.entity == first_blocked.entity)
        .expect("equivalent blocked execution work should keep the same job identity");
    assert_eq!(repeated_blocked.blocker(), first_blocked.blocker());

    {
        let world = app.world_mut();
        world
            .entity_mut(workbench)
            .insert(WorkstationWorkbenchLifecycle::Ready);
        world
            .get_mut::<Inventory>(workbench)
            .unwrap()
            .add_stable(test_id("barley_grain"), 1);
        *world
            .entity_mut(campfire)
            .get_mut::<crate::gameplay::construction::components::ActiveWorkstationWorkers>()
            .expect("campfire should track active workstation workers") =
            crate::gameplay::construction::components::ActiveWorkstationWorkers(1);
    }

    run_recipe_execution_updates(&mut app);

    let transitioned_blocked = recipe_execution_job_snapshots(&mut app, campfire)
        .into_iter()
        .find(|job| job.entity == first_blocked.entity)
        .expect("the blocked execution job should survive when its blocker changes");
    assert_eq!(
        transitioned_blocked.blocker(),
        Some(JobBlocker::WorkstationInvalid {
            workstation: campfire,
            reason: WorkstationJobBlocker::NoExecutionSlots,
        })
    );
}

#[test]
fn full_output_buffers_block_multi_slot_execution_until_output_haul_clears_space() {
    let (mut app, settlement, _stash, _campfire, crafters_hut) = workstation_job_test_app();

    {
        let world = app.world_mut();
        assert!(apply_unlock(
            &mut world
                .entity_mut(settlement)
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            PRIMITIVE_CRAFTING
        ));
        let mut capacity = *world
            .entity(crafters_hut)
            .get::<WorkstationCapacity>()
            .unwrap();
        capacity.worker_slots = 2;
        capacity.workbench_slots = 2;
        world.entity_mut(crafters_hut).insert(capacity);
        world
            .entity_mut(settlement)
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set(test_id("wooden_harpoon"), 103);
    }

    run_update_step(&mut app);
    assert_eq!(
        app.world()
            .entity(crafters_hut)
            .get::<WorkstationWorkbenchEntities>()
            .unwrap()
            .len(),
        2
    );
    {
        let world = app.world_mut();
        workstation_station_stock_inventory_mut(world, crafters_hut)
            .add_stable(test_id("sticks"), 4);
        workstation_output_inventory_mut(world, crafters_hut)
            .add_stable(test_id("wooden_harpoon"), 99);
    }
    run_recipe_execution_updates(&mut app);

    let open_execution_jobs = {
        recipe_execution_job_snapshots(&mut app, crafters_hut)
            .into_iter()
            .filter(|job| {
                job.lifecycle == JobLifecycle::Open
                    && job.recipe == Some(JobRecipe(CRAFT_WOODEN_HARPOON))
            })
            .count()
    };
    let blocked_output_haul_jobs = {
        let world = app.world_mut();
        world
            .query::<(
                &JobKind,
                &JobLifecycle,
                &JobSource,
                &JobDestination,
                &JobResourceAmount,
                Option<&JobBlockedBy>,
            )>()
            .iter(world)
            .filter(
                |(kind, lifecycle, source, destination, resource_amount, blocked_by)| {
                    **kind == JobKind::HaulWorkstationOutputToStorage
                        && **lifecycle == JobLifecycle::Blocked
                        && **source == JobSource(JobEndpoint::Entity(crafters_hut))
                        && **destination == JobDestination(JobEndpoint::AnyPublicStorage)
                        && resource_amount.resource == test_id("wooden_harpoon")
                        && resource_amount.amount == 99
                        && *blocked_by
                            == Some(&JobBlockedBy(JobBlocker::DestinationFull {
                                destination: JobEndpoint::AnyPublicStorage,
                            }))
                },
            )
            .count()
    };
    assert_eq!(open_execution_jobs, 0);
    assert_eq!(blocked_output_haul_jobs, 1);

    {
        let world = app.world_mut();
        let _ = workstation_output_inventory_mut(world, crafters_hut)
            .remove(test_id("wooden_harpoon"), 99);
    }

    run_recipe_execution_updates(&mut app);

    let resumed_execution_jobs = {
        let world = app.world_mut();
        let mut jobs: Vec<_> = world
            .query::<(
                &JobKind,
                &JobLifecycle,
                &JobSource,
                &JobRecipe,
                &JobSlotIndex,
            )>()
            .iter(world)
            .filter(|(kind, lifecycle, source, recipe, _slot)| {
                **kind == JobKind::RecipeExecution
                    && **lifecycle == JobLifecycle::Open
                    && **source == JobSource(JobEndpoint::Entity(crafters_hut))
                    && **recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
            })
            .map(|(kind, lifecycle, source, recipe, slot)| {
                (*kind, *lifecycle, *source, *recipe, *slot)
            })
            .collect();
        jobs.sort_by_key(|(_, _, _, _, slot)| slot.0);
        jobs
    };
    assert_eq!(
        resumed_execution_jobs,
        vec![
            (
                JobKind::RecipeExecution,
                JobLifecycle::Open,
                JobSource(JobEndpoint::Entity(crafters_hut)),
                JobRecipe(CRAFT_WOODEN_HARPOON),
                JobSlotIndex(0),
            ),
            (
                JobKind::RecipeExecution,
                JobLifecycle::Open,
                JobSource(JobEndpoint::Entity(crafters_hut)),
                JobRecipe(CRAFT_WOODEN_HARPOON),
                JobSlotIndex(1),
            ),
        ]
    );
}

#[test]
fn ready_workbench_execution_jobs_block_when_output_fills_after_work_order_materializes() {
    let (mut app, settlement, _stash, _campfire, crafters_hut) = workstation_job_test_app();
    install_catalog_resource_targets(&mut app, settlement);

    {
        let world = app.world_mut();
        assert!(apply_unlock(
            &mut world
                .entity_mut(settlement)
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            PRIMITIVE_CRAFTING
        ));
        let mut capacity = *world
            .entity(crafters_hut)
            .get::<WorkstationCapacity>()
            .unwrap();
        capacity.output_buffer_capacity = 1;
        world.entity_mut(crafters_hut).insert(capacity);
        world
            .entity_mut(settlement)
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set(test_id("wooden_harpoon"), 5);
        workstation_station_stock_inventory_mut(world, crafters_hut)
            .add_stable(test_id("sticks"), 2);
    }

    run_recipe_execution_updates(&mut app);

    let initial_open_jobs = recipe_execution_job_snapshots(&mut app, crafters_hut)
        .into_iter()
        .filter(|job| {
            job.lifecycle == JobLifecycle::Open
                && job.recipe == Some(JobRecipe(CRAFT_WOODEN_HARPOON))
        })
        .count();
    assert_eq!(initial_open_jobs, 1);

    {
        let world = app.world_mut();
        workstation_output_inventory_mut(world, crafters_hut)
            .add_stable(test_id("wooden_harpoon"), 1);
    }

    run_update_step(&mut app);
    run_recipe_execution_updates(&mut app);

    let blocked_jobs = recipe_execution_job_snapshots(&mut app, crafters_hut)
        .into_iter()
        .filter(|job| {
            job.lifecycle == JobLifecycle::Blocked
                && job.recipe == Some(JobRecipe(CRAFT_WOODEN_HARPOON))
                && job.blocker()
                    == Some(JobBlocker::WorkstationInvalid {
                        workstation: crafters_hut,
                        reason: WorkstationJobBlocker::OutputBlocked,
                    })
        })
        .count();
    assert_eq!(blocked_jobs, 1);

    {
        let world = app.world_mut();
        let _ = workstation_output_inventory_mut(world, crafters_hut)
            .remove(test_id("wooden_harpoon"), 1);
    }

    run_update_step(&mut app);
    run_recipe_execution_updates(&mut app);

    let reopened_jobs = recipe_execution_job_snapshots(&mut app, crafters_hut)
        .into_iter()
        .filter(|job| {
            job.lifecycle == JobLifecycle::Open
                && job.recipe == Some(JobRecipe(CRAFT_WOODEN_HARPOON))
        })
        .count();
    assert_eq!(reopened_jobs, 1);
}

#[test]
fn workstation_recipe_execution_jobs_remain_stable_across_repeated_updates() {
    let (mut app, settlement, _stash, _campfire, crafters_hut) = workstation_job_test_app();
    install_catalog_resource_targets(&mut app, settlement);

    {
        let world = app.world_mut();
        let mut settlement_entity = world.entity_mut(settlement);
        let mut unlocks = settlement_entity
            .get_mut::<SettlementUnlockState>()
            .unwrap();
        assert!(apply_unlock(&mut unlocks, PRIMITIVE_CRAFTING));

        workstation_station_stock_inventory_mut(world, crafters_hut)
            .add_stable(test_id("sticks"), 2);
    }

    run_recipe_execution_updates(&mut app);

    let first_jobs: Vec<_> = {
        let world = app.world_mut();
        let mut jobs: Vec<_> = world
            .query::<(
                Entity,
                &JobKind,
                &JobLifecycle,
                &JobSource,
                &JobSlotIndex,
                &JobRecipe,
            )>()
            .iter(world)
            .filter(|(_entity, kind, lifecycle, _, _, _)| {
                **kind == JobKind::RecipeExecution && **lifecycle == JobLifecycle::Open
            })
            .map(|(entity, _kind, _lifecycle, source, slot, recipe)| {
                (entity, *source, *slot, *recipe)
            })
            .collect();
        jobs.sort_by_key(|(entity, _, _, _)| entity.index());
        jobs
    };

    run_recipe_execution_updates(&mut app);

    let second_jobs: Vec<_> = {
        let world = app.world_mut();
        let mut jobs: Vec<_> = world
            .query::<(
                Entity,
                &JobKind,
                &JobLifecycle,
                &JobSource,
                &JobSlotIndex,
                &JobRecipe,
            )>()
            .iter(world)
            .filter(|(_entity, kind, lifecycle, _, _, _)| {
                **kind == JobKind::RecipeExecution && **lifecycle == JobLifecycle::Open
            })
            .map(|(entity, _kind, _lifecycle, source, slot, recipe)| {
                (entity, *source, *slot, *recipe)
            })
            .collect();
        jobs.sort_by_key(|(entity, _, _, _)| entity.index());
        jobs
    };

    assert_eq!(
        first_jobs,
        vec![(
            first_jobs[0].0,
            JobSource(JobEndpoint::Entity(crafters_hut)),
            JobSlotIndex(0),
            JobRecipe(CRAFT_WOODEN_HARPOON),
        )]
    );
    assert_eq!(second_jobs, first_jobs);
}

#[test]
fn workstation_recipe_execution_jobs_pause_when_output_buffer_is_saturated_and_resume_when_drained()
{
    let (mut app, settlement, _stash, _campfire, crafters_hut) = workstation_job_test_app();
    install_catalog_resource_targets(&mut app, settlement);

    {
        let world = app.world_mut();
        assert!(apply_unlock(
            &mut world
                .entity_mut(settlement)
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            PRIMITIVE_CRAFTING
        ));
        world
            .entity_mut(settlement)
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set(test_id("wooden_harpoon"), 101);
        workstation_station_stock_inventory_mut(world, crafters_hut)
            .add_stable(test_id("sticks"), 2);
        workstation_output_inventory_mut(world, crafters_hut)
            .add_stable(test_id("wooden_harpoon"), 100);
    }

    run_recipe_execution_updates(&mut app);

    let blocked_jobs = {
        let world = app.world_mut();
        world
            .query::<(
                &JobKind,
                &JobLifecycle,
                &JobSource,
                &JobRecipe,
                Option<&JobBlockedBy>,
            )>()
            .iter(world)
            .filter(|(kind, lifecycle, source, recipe, blocked_by)| {
                **kind == JobKind::RecipeExecution
                    && **lifecycle == JobLifecycle::Blocked
                    && **source == JobSource(JobEndpoint::Entity(crafters_hut))
                    && **recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
                    && *blocked_by
                        == Some(&JobBlockedBy(JobBlocker::WorkstationInvalid {
                            workstation: crafters_hut,
                            reason: WorkstationJobBlocker::OutputBlocked,
                        }))
            })
            .count()
    };
    assert_eq!(blocked_jobs, 0);

    {
        let world = app.world_mut();
        let _ = workstation_output_inventory_mut(world, crafters_hut)
            .remove(test_id("wooden_harpoon"), 100);
    }

    run_recipe_execution_updates(&mut app);

    let resumed_jobs = {
        let world = app.world_mut();
        world
            .query::<(&JobKind, &JobLifecycle, &JobSource, &JobRecipe)>()
            .iter(world)
            .filter(|(kind, lifecycle, source, recipe)| {
                **kind == JobKind::RecipeExecution
                    && **lifecycle == JobLifecycle::Open
                    && **source == JobSource(JobEndpoint::Entity(crafters_hut))
                    && **recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
            })
            .count()
    };
    assert_eq!(resumed_jobs, 1);
}

#[test]
fn portable_recipe_execution_jobs_remain_stable_across_repeated_updates() {
    let (mut app, settlement, stash, _campfire, _crafters_hut) = workstation_job_test_app();

    {
        let world = app.world_mut();
        let _ = world.spawn(CitizenBundle::new("Aster", settlement));
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("sticks"), 2);
        let mut settlement_entity = world.entity_mut(settlement);
        settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set(test_id("wooden_harpoon"), 1);
        assert!(apply_unlock(
            &mut settlement_entity
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            PRIMITIVE_CRAFTING
        ));
    }

    run_jobs_update(&mut app);

    let first_jobs: Vec<_> = {
        let world = app.world_mut();
        let mut jobs: Vec<_> = world
            .query::<(
                Entity,
                &JobKind,
                &JobLifecycle,
                &JobSource,
                &JobDestination,
                &JobRecipe,
                &JobRecipeExecutionContext,
                Option<&JobAssignedWorker>,
                &JobSlotIndex,
            )>()
            .iter(world)
            .filter(
                |(
                    _entity,
                    kind,
                    lifecycle,
                    _source,
                    _destination,
                    recipe,
                    execution_context,
                    _assigned_worker,
                    _slot,
                )| {
                    **kind == JobKind::RecipeExecution
                        && **lifecycle == JobLifecycle::Open
                        && **recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
                        && execution_context.0 == RecipeExecutionContext::Portable
                },
            )
            .map(
                |(
                    entity,
                    _kind,
                    _lifecycle,
                    source,
                    destination,
                    recipe,
                    _execution_context,
                    assigned_worker,
                    slot,
                )| {
                    (
                        entity,
                        *source,
                        *destination,
                        *recipe,
                        assigned_worker.copied(),
                        *slot,
                    )
                },
            )
            .collect();
        jobs.sort_by_key(|(entity, _, _, _, _, _)| entity.index());
        jobs
    };

    run_jobs_update(&mut app);

    let second_jobs: Vec<_> = {
        let world = app.world_mut();
        let mut jobs: Vec<_> = world
            .query::<(
                Entity,
                &JobKind,
                &JobLifecycle,
                &JobSource,
                &JobDestination,
                &JobRecipe,
                &JobRecipeExecutionContext,
                Option<&JobAssignedWorker>,
                &JobSlotIndex,
            )>()
            .iter(world)
            .filter(
                |(
                    _entity,
                    kind,
                    lifecycle,
                    _source,
                    _destination,
                    recipe,
                    execution_context,
                    _assigned_worker,
                    _slot,
                )| {
                    **kind == JobKind::RecipeExecution
                        && **lifecycle == JobLifecycle::Open
                        && **recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
                        && execution_context.0 == RecipeExecutionContext::Portable
                },
            )
            .map(
                |(
                    entity,
                    _kind,
                    _lifecycle,
                    source,
                    destination,
                    recipe,
                    _execution_context,
                    assigned_worker,
                    slot,
                )| {
                    (
                        entity,
                        *source,
                        *destination,
                        *recipe,
                        assigned_worker.copied(),
                        *slot,
                    )
                },
            )
            .collect();
        jobs.sort_by_key(|(entity, _, _, _, _, _)| entity.index());
        jobs
    };

    assert_eq!(
        first_jobs,
        vec![(
            first_jobs[0].0,
            JobSource(JobEndpoint::AnyPublicStorage),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobRecipe(CRAFT_WOODEN_HARPOON),
            None,
            JobSlotIndex(0),
        )]
    );
    assert_eq!(second_jobs, first_jobs);
}
