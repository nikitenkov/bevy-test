use super::*;

fn open_portable_recipe_jobs(
    app: &mut App,
    recipe: crate::gameplay::crafting::RecipeId,
) -> Vec<(Entity, Option<JobAssignedWorker>, JobSlotIndex)> {
    let world = app.world_mut();
    let mut jobs: Vec<_> = world
        .query::<(
            Entity,
            &JobKind,
            &JobLifecycle,
            &JobRecipe,
            &JobRecipeExecutionContext,
            Option<&JobAssignedWorker>,
            &JobSlotIndex,
        )>()
        .iter(world)
        .filter(
            |(_entity, kind, lifecycle, job_recipe, execution_context, _assigned_worker, _slot)| {
                **kind == JobKind::RecipeExecution
                    && **lifecycle == JobLifecycle::Open
                    && **job_recipe == JobRecipe(recipe)
                    && execution_context.0 == RecipeExecutionContext::Portable
            },
        )
        .map(
            |(
                entity,
                _kind,
                _lifecycle,
                _job_recipe,
                _execution_context,
                assigned_worker,
                slot,
            )| { (entity, assigned_worker.copied(), *slot) },
        )
        .collect();
    jobs.sort_by_key(|(entity, _, slot)| (entity.index(), slot.0));
    jobs
}

fn open_portable_recipe_job_priorities(
    app: &mut App,
    recipe: crate::gameplay::crafting::RecipeId,
) -> Vec<JobPriorityInputs> {
    let world = app.world_mut();
    let mut priorities: Vec<_> = world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &JobRecipe,
            &JobRecipeExecutionContext,
            &JobPriorityInputs,
        )>()
        .iter(world)
        .filter(
            |(kind, lifecycle, job_recipe, execution_context, _priority_inputs)| {
                **kind == JobKind::RecipeExecution
                    && **lifecycle == JobLifecycle::Open
                    && **job_recipe == JobRecipe(recipe)
                    && execution_context.0 == RecipeExecutionContext::Portable
            },
        )
        .map(|(_, _, _, _, priority_inputs)| *priority_inputs)
        .collect();
    priorities.sort_by_key(|priority| {
        (
            priority.labor_priority,
            priority.urgency as u8,
            priority.target_deficit,
        )
    });
    priorities
}

fn settlement_recipe_worker(world: &mut World, settlement: Entity) -> Entity {
    world
        .query::<(Entity, &BelongsToSettlement, &CitizenCapabilities)>()
        .iter(world)
        .find(|(_entity, belongs_to, _capabilities)| belongs_to.settlement() == settlement)
        .map(|(entity, _belongs_to, _capabilities)| entity)
        .expect("expected a settlement citizen for portable recipe tests")
}

fn unlock_grain_preparation(world: &mut World, settlement: Entity) {
    let mut settlement_entity = world.entity_mut(settlement);
    let unlocks = &mut settlement_entity
        .get_mut::<SettlementUnlockState>()
        .unwrap();
    assert!(apply_unlock(unlocks, FOOD_PREPARATION));
    assert!(apply_unlock(unlocks, GRAIN_PREPARATION));
}

#[test]
fn portable_threshing_jobs_do_not_spawn_without_a_campfire() {
    let (mut app, settlement, stash) = portable_recipe_job_test_app();

    {
        let world = app.world_mut();
        let _ = world.spawn(CitizenBundle::new("Aster", settlement));
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("barley_sheaf"), 6);
        let mut settlement_entity = world.entity_mut(settlement);
        settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set_reserve_days(3);
        unlock_grain_preparation(world, settlement);
    }

    run_jobs_update(&mut app);
    let first_jobs =
        open_portable_recipe_jobs(&mut app, crate::gameplay::crafting::THRESH_BARLEY_SHEAVES);

    run_jobs_update(&mut app);
    let second_jobs =
        open_portable_recipe_jobs(&mut app, crate::gameplay::crafting::THRESH_BARLEY_SHEAVES);

    assert!(first_jobs.is_empty());
    assert!(second_jobs.is_empty());
}

#[test]
fn portable_threshing_jobs_require_grain_unlock_and_available_sheaves() {
    let (mut app, settlement, stash) = portable_recipe_job_test_app();

    {
        let world = app.world_mut();
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("barley_sheaf"), 6);
        world
            .entity_mut(settlement)
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set_reserve_days(3);
    }

    run_jobs_update(&mut app);
    assert!(
        open_portable_recipe_jobs(&mut app, crate::gameplay::crafting::THRESH_BARLEY_SHEAVES)
            .is_empty()
    );

    {
        let world = app.world_mut();
        let _ = world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .remove(test_id("barley_sheaf"), 6);
        unlock_grain_preparation(world, settlement);
    }

    run_jobs_update(&mut app);
    assert!(
        open_portable_recipe_jobs(&mut app, crate::gameplay::crafting::THRESH_BARLEY_SHEAVES)
            .is_empty()
    );
}

#[test]
fn portable_threshing_jobs_spawn_from_seed_demand_without_food_pressure() {
    let (mut app, settlement, stash) = portable_recipe_job_test_app();

    {
        let world = app.world_mut();
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("barley_sheaf"), 4);
        unlock_grain_preparation(world, settlement);
        *world.resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    }
    spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Prepared,
    );

    run_jobs_update(&mut app);

    let jobs =
        open_portable_recipe_jobs(&mut app, crate::gameplay::crafting::THRESH_BARLEY_SHEAVES);
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].1, None);
    assert_eq!(jobs[0].2, JobSlotIndex(0));
}

#[test]
fn portable_threshing_jobs_require_recipe_capable_living_workers() {
    let (mut app, settlement, stash) = portable_recipe_job_test_app();

    {
        let world = app.world_mut();
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("barley_sheaf"), 6);
        let mut settlement_entity = world.entity_mut(settlement);
        settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set_reserve_days(3);
        unlock_grain_preparation(world, settlement);

        let worker = settlement_recipe_worker(world, settlement);
        world
            .entity_mut(worker)
            .get_mut::<CitizenCapabilities>()
            .unwrap()
            .can_execute_recipes = false;
    }

    run_jobs_update(&mut app);
    assert!(
        open_portable_recipe_jobs(&mut app, crate::gameplay::crafting::THRESH_BARLEY_SHEAVES)
            .is_empty()
    );

    {
        let world = app.world_mut();
        let worker = settlement_recipe_worker(world, settlement);
        world
            .entity_mut(worker)
            .get_mut::<CitizenCapabilities>()
            .unwrap()
            .can_execute_recipes = true;
        *world.entity_mut(worker).get_mut::<LifeState>().unwrap() = LifeState::Dead;
    }

    run_jobs_update(&mut app);
    assert!(
        open_portable_recipe_jobs(&mut app, crate::gameplay::crafting::THRESH_BARLEY_SHEAVES)
            .is_empty()
    );
}

#[test]
fn portable_threshing_jobs_stay_closed_when_downstream_food_pressure_is_satisfied() {
    let (mut app, settlement, stash) = portable_recipe_job_test_app();

    {
        let world = app.world_mut();
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("barley_sheaf"), 6);
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("barley_porridge"), 6);
        let mut settlement_entity = world.entity_mut(settlement);
        settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set_reserve_days(3);
        unlock_grain_preparation(world, settlement);
    }

    run_jobs_update(&mut app);
    assert!(
        open_portable_recipe_jobs(&mut app, crate::gameplay::crafting::THRESH_BARLEY_SHEAVES)
            .is_empty()
    );
}

#[test]
fn portable_threshing_jobs_gain_immediate_food_access_when_porridge_pressure_is_open() {
    let (mut app, settlement, stash) = portable_recipe_job_test_app();

    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
        let _ = fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
            GridPosition::new(3, 0),
        );
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("barley_sheaf"), 6);
        world
            .entity_mut(settlement)
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set_reserve_days(3);
        unlock_grain_preparation(world, settlement);
    }

    run_jobs_update(&mut app);

    let priorities = open_portable_recipe_job_priorities(
        &mut app,
        crate::gameplay::crafting::THRESH_BARLEY_SHEAVES,
    );
    assert!(!priorities.is_empty());
    assert!(
        priorities
            .iter()
            .all(|priority| priority.urgency == JobUrgency::PipelineUnblocker),
        "{priorities:?}"
    );
}

#[test]
fn portable_harpoon_jobs_spawn_when_crafting_is_unlocked_without_a_crafter_hut() {
    let (mut app, settlement, stash) = portable_recipe_job_test_app();

    {
        let world = app.world_mut();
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

    let world = app.world_mut();
    let jobs: Vec<_> = world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &JobSource,
            &JobDestination,
            &JobWorkAmount,
            &JobRecipe,
            &JobRecipeExecutionContext,
        )>()
        .iter(world)
        .filter(|(kind, lifecycle, _, _, _, _, _)| {
            **kind == JobKind::RecipeExecution && **lifecycle == JobLifecycle::Open
        })
        .map(
            |(kind, lifecycle, source, destination, work_amount, recipe, execution_context)| {
                (
                    *kind,
                    *lifecycle,
                    *source,
                    *destination,
                    *work_amount,
                    *recipe,
                    *execution_context,
                )
            },
        )
        .collect();

    assert_eq!(jobs.len(), 1);
    assert_eq!(
        jobs[0],
        (
            JobKind::RecipeExecution,
            JobLifecycle::Open,
            JobSource(JobEndpoint::AnyPublicStorage),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobWorkAmount(60),
            JobRecipe(CRAFT_WOODEN_HARPOON),
            JobRecipeExecutionContext(RecipeExecutionContext::Portable),
        )
    );
}

#[test]
fn portable_harpoon_jobs_prefer_portable_execution_for_small_deficits_even_with_a_crafter_hut() {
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

    let world = app.world_mut();
    let portable_job_count = world
        .query::<(&JobKind, &JobLifecycle, &JobRecipeExecutionContext)>()
        .iter(world)
        .filter(|(kind, lifecycle, execution_context)| {
            **kind == JobKind::RecipeExecution
                && **lifecycle == JobLifecycle::Open
                && execution_context.0 == RecipeExecutionContext::Portable
        })
        .count();
    let workstation_input_job_count = world
        .query::<(&JobKind, &JobLifecycle, &JobRecipe, &JobResourceAmount)>()
        .iter(world)
        .filter(|(kind, lifecycle, recipe, resource_amount)| {
            **kind == JobKind::HaulToWorkstationInput
                && **lifecycle == JobLifecycle::Open
                && **recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
                && resource_amount.resource == test_id("sticks")
                && resource_amount.amount == 2
        })
        .count();

    assert_eq!(portable_job_count, 1);
    assert_eq!(workstation_input_job_count, 0);
}

#[test]
fn portable_harpoon_jobs_use_workstation_input_for_larger_deficits_with_a_crafter_hut() {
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
            .set(test_id("wooden_harpoon"), 2);
        assert!(apply_unlock(
            &mut settlement_entity
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            PRIMITIVE_CRAFTING
        ));
    }

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let portable_job_count = world
        .query::<(&JobKind, &JobLifecycle, &JobRecipeExecutionContext)>()
        .iter(world)
        .filter(|(kind, lifecycle, execution_context)| {
            **kind == JobKind::RecipeExecution
                && **lifecycle == JobLifecycle::Open
                && execution_context.0 == RecipeExecutionContext::Portable
        })
        .count();
    let workstation_input_job_count = world
        .query::<(&JobKind, &JobLifecycle, &JobRecipe, &JobResourceAmount)>()
        .iter(world)
        .filter(|(kind, lifecycle, recipe, resource_amount)| {
            **kind == JobKind::HaulToWorkstationInput
                && **lifecycle == JobLifecycle::Open
                && **recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
                && resource_amount.resource == test_id("sticks")
                && resource_amount.amount == 2
        })
        .count();

    assert_eq!(portable_job_count, 0);
    assert_eq!(workstation_input_job_count, 1);
}

#[test]
fn portable_harpoon_jobs_peel_off_one_carried_run_before_workstation_throughput() {
    let (mut app, settlement, stash, _campfire, _crafters_hut) = workstation_job_test_app();

    {
        let world = app.world_mut();
        let _ = world.spawn((
            CitizenBundle::new("Aster", settlement),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 2);
                inventory
            },
            StorageAccess::InTransit,
        ));
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("sticks"), 2);
        let mut settlement_entity = world.entity_mut(settlement);
        settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set(test_id("wooden_harpoon"), 2);
        assert!(apply_unlock(
            &mut settlement_entity
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            PRIMITIVE_CRAFTING
        ));
    }

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let portable_job_count = world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &JobRecipe,
            &JobRecipeExecutionContext,
        )>()
        .iter(world)
        .filter(|(kind, lifecycle, recipe, execution_context)| {
            **kind == JobKind::RecipeExecution
                && **lifecycle == JobLifecycle::Open
                && **recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
                && execution_context.0 == RecipeExecutionContext::Portable
        })
        .count();
    let workstation_input_job_count = world
        .query::<(&JobKind, &JobLifecycle, &JobRecipe, &JobResourceAmount)>()
        .iter(world)
        .filter(|(kind, lifecycle, recipe, resource_amount)| {
            **kind == JobKind::HaulToWorkstationInput
                && **lifecycle == JobLifecycle::Open
                && **recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
                && resource_amount.resource == test_id("sticks")
                && resource_amount.amount == 2
        })
        .count();

    assert_eq!(portable_job_count, 1);
    assert_eq!(workstation_input_job_count, 1);
}

#[test]
fn targeted_portable_recipe_execution_jobs_stay_blocked_with_assigned_worker_until_output_space_reopens()
 {
    let (mut app, settlement, stash, _campfire, _crafters_hut) = workstation_job_test_app();

    let carrier = {
        let world = app.world_mut();
        world
            .spawn((
                CitizenBundle::new("Aster", settlement),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 4);
                    inventory
                },
                StorageAccess::InTransit,
            ))
            .id()
    };

    {
        let world = app.world_mut();
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("sticks"), 2);
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("berries"), 78);
        let mut settlement_entity = world.entity_mut(settlement);
        settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set(test_id("wooden_harpoon"), 3);
        assert!(apply_unlock(
            &mut settlement_entity
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            PRIMITIVE_CRAFTING
        ));
    }

    run_jobs_update(&mut app);

    let blocked_jobs = {
        let world = app.world_mut();
        world
            .query::<(
                &JobKind,
                &JobLifecycle,
                &JobRecipe,
                &JobRecipeExecutionContext,
                Option<&JobAssignedWorker>,
                Option<&JobBlockedBy>,
            )>()
            .iter(world)
            .filter(
                |(kind, lifecycle, recipe, execution_context, assigned_worker, blocked_by)| {
                    **kind == JobKind::RecipeExecution
                        && **lifecycle == JobLifecycle::Blocked
                        && **recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
                        && execution_context.0 == RecipeExecutionContext::Portable
                        && *assigned_worker == Some(&JobAssignedWorker(carrier))
                        && *blocked_by
                            == Some(&JobBlockedBy(JobBlocker::DestinationFull {
                                destination: JobEndpoint::AnyPublicStorage,
                            }))
                },
            )
            .count()
    };
    assert_eq!(blocked_jobs, 1);

    {
        let world = app.world_mut();
        let _ = world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .remove(test_id("berries"), 78);
    }

    run_jobs_update(&mut app);

    let reopened_jobs = {
        let world = app.world_mut();
        world
            .query::<(
                &JobKind,
                &JobLifecycle,
                &JobRecipe,
                &JobRecipeExecutionContext,
                Option<&JobAssignedWorker>,
            )>()
            .iter(world)
            .filter(
                |(kind, lifecycle, recipe, execution_context, assigned_worker)| {
                    **kind == JobKind::RecipeExecution
                        && **lifecycle == JobLifecycle::Open
                        && **recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
                        && execution_context.0 == RecipeExecutionContext::Portable
                        && *assigned_worker == Some(&JobAssignedWorker(carrier))
                },
            )
            .count()
    };
    assert_eq!(reopened_jobs, 2);
}

#[test]
fn portable_harpoon_jobs_target_multiple_carried_runs_to_one_worker() {
    let (mut app, settlement, stash, _campfire, _crafters_hut) = workstation_job_test_app();

    let carrier = {
        let world = app.world_mut();
        world
            .spawn((
                CitizenBundle::new("Aster", settlement),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 4);
                    inventory
                },
                StorageAccess::InTransit,
            ))
            .id()
    };

    {
        let world = app.world_mut();
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("sticks"), 2);
        let mut settlement_entity = world.entity_mut(settlement);
        settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set(test_id("wooden_harpoon"), 3);
        assert!(apply_unlock(
            &mut settlement_entity
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            PRIMITIVE_CRAFTING
        ));
    }

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let portable_jobs: Vec<_> = world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &JobRecipe,
            &JobRecipeExecutionContext,
            Option<&JobAssignedWorker>,
        )>()
        .iter(world)
        .filter(
            |(kind, lifecycle, recipe, execution_context, _assigned_worker)| {
                **kind == JobKind::RecipeExecution
                    && **lifecycle == JobLifecycle::Open
                    && **recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
                    && execution_context.0 == RecipeExecutionContext::Portable
            },
        )
        .map(
            |(_kind, _lifecycle, _recipe, _execution_context, assigned_worker)| {
                assigned_worker.copied()
            },
        )
        .collect();
    let workstation_input_job_count = world
        .query::<(&JobKind, &JobLifecycle, &JobRecipe, &JobResourceAmount)>()
        .iter(world)
        .filter(|(kind, lifecycle, recipe, resource_amount)| {
            **kind == JobKind::HaulToWorkstationInput
                && **lifecycle == JobLifecycle::Open
                && **recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
                && resource_amount.resource == test_id("sticks")
                && resource_amount.amount == 2
        })
        .count();

    assert_eq!(portable_jobs.len(), 2);
    assert_eq!(
        portable_jobs,
        vec![
            Some(JobAssignedWorker(carrier)),
            Some(JobAssignedWorker(carrier))
        ]
    );
    assert_eq!(workstation_input_job_count, 1);
}

#[test]
fn portable_recipe_execution_jobs_remain_stable_across_repeated_updates() {
    let (mut app, settlement, stash, _campfire, _crafters_hut) = workstation_job_test_app();

    let carrier = {
        let world = app.world_mut();
        world
            .spawn((
                CitizenBundle::new("Aster", settlement),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 4);
                    inventory
                },
                StorageAccess::InTransit,
            ))
            .id()
    };

    {
        let world = app.world_mut();
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("sticks"), 2);
        let mut settlement_entity = world.entity_mut(settlement);
        settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set(test_id("wooden_harpoon"), 3);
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
                &JobRecipe,
                &JobRecipeExecutionContext,
                Option<&JobAssignedWorker>,
                &JobSlotIndex,
            )>()
            .iter(world)
            .filter(
                |(_entity, kind, lifecycle, recipe, execution_context, _assigned_worker, _slot)| {
                    **kind == JobKind::RecipeExecution
                        && **lifecycle == JobLifecycle::Open
                        && **recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
                        && execution_context.0 == RecipeExecutionContext::Portable
                },
            )
            .map(
                |(entity, _kind, _lifecycle, recipe, _execution_context, assigned_worker, slot)| {
                    (entity, *recipe, assigned_worker.copied(), *slot)
                },
            )
            .collect();
        jobs.sort_by_key(|(entity, _, _, _)| entity.index());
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
                &JobRecipe,
                &JobRecipeExecutionContext,
                Option<&JobAssignedWorker>,
                &JobSlotIndex,
            )>()
            .iter(world)
            .filter(
                |(_entity, kind, lifecycle, recipe, execution_context, _assigned_worker, _slot)| {
                    **kind == JobKind::RecipeExecution
                        && **lifecycle == JobLifecycle::Open
                        && **recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
                        && execution_context.0 == RecipeExecutionContext::Portable
                },
            )
            .map(
                |(entity, _kind, _lifecycle, recipe, _execution_context, assigned_worker, slot)| {
                    (entity, *recipe, assigned_worker.copied(), *slot)
                },
            )
            .collect();
        jobs.sort_by_key(|(entity, _, _, _)| entity.index());
        jobs
    };

    assert_eq!(
        first_jobs,
        vec![
            (
                first_jobs[0].0,
                JobRecipe(CRAFT_WOODEN_HARPOON),
                Some(JobAssignedWorker(carrier)),
                JobSlotIndex(0),
            ),
            (
                first_jobs[1].0,
                JobRecipe(CRAFT_WOODEN_HARPOON),
                Some(JobAssignedWorker(carrier)),
                JobSlotIndex(1),
            ),
        ]
    );
    assert_eq!(second_jobs, first_jobs);
}

#[test]
fn portable_recipe_job_cascades_reconverge_when_demand_drops_to_zero_and_returns() {
    let (mut app, settlement, stash, _campfire, _crafters_hut) = workstation_job_test_app();

    let carrier = {
        let world = app.world_mut();
        world
            .spawn((
                CitizenBundle::new("Aster", settlement),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 4);
                    inventory
                },
                StorageAccess::InTransit,
            ))
            .id()
    };

    {
        let world = app.world_mut();
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("sticks"), 2);
        let mut settlement_entity = world.entity_mut(settlement);
        settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set(test_id("wooden_harpoon"), 3);
        assert!(apply_unlock(
            &mut settlement_entity
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            PRIMITIVE_CRAFTING
        ));
    }

    let collect_open_portable_jobs = |app: &mut App| {
        let world = app.world_mut();
        let mut jobs: Vec<_> = world
            .query::<(
                Entity,
                &JobKind,
                &JobLifecycle,
                &JobRecipe,
                &JobRecipeExecutionContext,
                Option<&JobAssignedWorker>,
            )>()
            .iter(world)
            .filter(
                |(_entity, kind, lifecycle, recipe, execution_context, _assigned_worker)| {
                    **kind == JobKind::RecipeExecution
                        && **lifecycle == JobLifecycle::Open
                        && **recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
                        && execution_context.0 == RecipeExecutionContext::Portable
                },
            )
            .map(
                |(entity, _kind, _lifecycle, _recipe, _execution_context, assigned_worker)| {
                    (entity, assigned_worker.copied())
                },
            )
            .collect();
        jobs.sort_by_key(|(entity, _assigned_worker)| entity.index());
        jobs
    };
    let collect_open_workstation_input_jobs = |app: &mut App| {
        let world = app.world_mut();
        let mut jobs: Vec<_> = world
            .query::<(
                Entity,
                &JobKind,
                &JobLifecycle,
                &JobRecipe,
                &JobResourceAmount,
            )>()
            .iter(world)
            .filter(|(_entity, kind, lifecycle, recipe, resource_amount)| {
                **kind == JobKind::HaulToWorkstationInput
                    && **lifecycle == JobLifecycle::Open
                    && **recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
                    && resource_amount.resource == test_id("sticks")
                    && resource_amount.amount == 2
            })
            .map(|(entity, _kind, _lifecycle, _recipe, _resource_amount)| entity)
            .collect();
        jobs.sort_by_key(|entity| entity.index());
        jobs
    };

    run_jobs_update(&mut app);

    let first_portable_jobs = collect_open_portable_jobs(&mut app);
    let first_workstation_input_jobs = collect_open_workstation_input_jobs(&mut app);
    assert_eq!(
        first_portable_jobs,
        vec![
            (first_portable_jobs[0].0, Some(JobAssignedWorker(carrier))),
            (first_portable_jobs[1].0, Some(JobAssignedWorker(carrier))),
        ]
    );
    assert_eq!(first_workstation_input_jobs.len(), 1);

    {
        let world = app.world_mut();
        world
            .entity_mut(settlement)
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set(test_id("wooden_harpoon"), 0);
    }

    run_jobs_update(&mut app);

    let cancelled_portable_jobs = {
        let world = app.world_mut();
        world
            .query::<(
                &JobKind,
                &JobLifecycle,
                &JobRecipe,
                &JobRecipeExecutionContext,
            )>()
            .iter(world)
            .filter(|(kind, lifecycle, recipe, execution_context)| {
                **kind == JobKind::RecipeExecution
                    && **lifecycle == JobLifecycle::Cancelled
                    && **recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
                    && execution_context.0 == RecipeExecutionContext::Portable
            })
            .count()
    };
    let cancelled_workstation_input_jobs = {
        let world = app.world_mut();
        world
            .query::<(&JobKind, &JobLifecycle, &JobRecipe, &JobResourceAmount)>()
            .iter(world)
            .filter(|(kind, lifecycle, recipe, resource_amount)| {
                **kind == JobKind::HaulToWorkstationInput
                    && **lifecycle == JobLifecycle::Cancelled
                    && **recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
                    && resource_amount.resource == test_id("sticks")
                    && resource_amount.amount == 2
            })
            .count()
    };
    assert_eq!(cancelled_portable_jobs, 2);
    assert_eq!(cancelled_workstation_input_jobs, 1);

    {
        let world = app.world_mut();
        world
            .entity_mut(settlement)
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set(test_id("wooden_harpoon"), 3);
    }

    run_jobs_update(&mut app);

    let reopened_portable_jobs = collect_open_portable_jobs(&mut app);
    let reopened_workstation_input_jobs = collect_open_workstation_input_jobs(&mut app);

    run_jobs_update(&mut app);

    assert_eq!(collect_open_portable_jobs(&mut app), reopened_portable_jobs);
    assert_eq!(
        collect_open_workstation_input_jobs(&mut app),
        reopened_workstation_input_jobs
    );
    assert_eq!(reopened_portable_jobs.len(), 2);
    assert_eq!(reopened_workstation_input_jobs.len(), 1);
}

#[test]
fn portable_knife_jobs_spawn_when_crafting_is_unlocked_without_a_crafter_hut() {
    let (mut app, settlement, stash) = portable_recipe_job_test_app();

    {
        let world = app.world_mut();
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("sticks"), 1);
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("stone"), 1);
        let mut settlement_entity = world.entity_mut(settlement);
        settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set(test_id("primitive_knife"), 1);
        assert!(apply_unlock(
            &mut settlement_entity
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            PRIMITIVE_CRAFTING
        ));
    }

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let jobs: Vec<_> = world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &JobSource,
            &JobDestination,
            &JobWorkAmount,
            &JobRecipe,
            &JobRecipeExecutionContext,
        )>()
        .iter(world)
        .filter(|(kind, lifecycle, _, _, _, _, _)| {
            **kind == JobKind::RecipeExecution && **lifecycle == JobLifecycle::Open
        })
        .map(
            |(kind, lifecycle, source, destination, work_amount, recipe, execution_context)| {
                (
                    *kind,
                    *lifecycle,
                    *source,
                    *destination,
                    *work_amount,
                    *recipe,
                    *execution_context,
                )
            },
        )
        .collect();

    assert_eq!(jobs.len(), 1);
    assert_eq!(
        jobs[0],
        (
            JobKind::RecipeExecution,
            JobLifecycle::Open,
            JobSource(JobEndpoint::AnyPublicStorage),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobWorkAmount(50),
            JobRecipe(CRAFT_PRIMITIVE_KNIFE),
            JobRecipeExecutionContext(RecipeExecutionContext::Portable),
        )
    );
}

#[test]
fn portable_knife_jobs_prefer_portable_execution_for_small_deficits_even_with_a_crafter_hut() {
    let (mut app, settlement, stash, _campfire, _crafters_hut) = workstation_job_test_app();

    {
        let world = app.world_mut();
        let _ = world.spawn(CitizenBundle::new("Aster", settlement));
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("sticks"), 1);
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("stone"), 1);
        let mut settlement_entity = world.entity_mut(settlement);
        settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set(test_id("primitive_knife"), 1);
        assert!(apply_unlock(
            &mut settlement_entity
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            PRIMITIVE_CRAFTING
        ));
    }

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let portable_job_count = world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &JobRecipe,
            &JobRecipeExecutionContext,
        )>()
        .iter(world)
        .filter(|(kind, lifecycle, recipe, execution_context)| {
            **kind == JobKind::RecipeExecution
                && **lifecycle == JobLifecycle::Open
                && **recipe == JobRecipe(CRAFT_PRIMITIVE_KNIFE)
                && execution_context.0 == RecipeExecutionContext::Portable
        })
        .count();
    let workstation_input_job_count = world
        .query::<(&JobKind, &JobLifecycle, &JobRecipe)>()
        .iter(world)
        .filter(|(kind, lifecycle, recipe)| {
            **kind == JobKind::HaulToWorkstationInput
                && **lifecycle == JobLifecycle::Open
                && **recipe == JobRecipe(CRAFT_PRIMITIVE_KNIFE)
        })
        .count();

    assert_eq!(portable_job_count, 1);
    assert_eq!(workstation_input_job_count, 0);
}

#[test]
fn portable_knife_jobs_peel_off_one_carried_run_before_workstation_throughput() {
    let (mut app, settlement, stash, _campfire, _crafters_hut) = workstation_job_test_app();

    {
        let world = app.world_mut();
        let _ = world.spawn((
            CitizenBundle::new("Aster", settlement),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 1);
                inventory.add_stable(test_id("stone"), 1);
                inventory
            },
            StorageAccess::InTransit,
        ));
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("sticks"), 1);
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("stone"), 1);
        let mut settlement_entity = world.entity_mut(settlement);
        settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set(test_id("primitive_knife"), 2);
        assert!(apply_unlock(
            &mut settlement_entity
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            PRIMITIVE_CRAFTING
        ));
    }

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let portable_job_count = world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &JobRecipe,
            &JobRecipeExecutionContext,
        )>()
        .iter(world)
        .filter(|(kind, lifecycle, recipe, execution_context)| {
            **kind == JobKind::RecipeExecution
                && **lifecycle == JobLifecycle::Open
                && **recipe == JobRecipe(CRAFT_PRIMITIVE_KNIFE)
                && execution_context.0 == RecipeExecutionContext::Portable
        })
        .count();
    let workstation_input_job_count = world
        .query::<(&JobKind, &JobLifecycle, &JobRecipe)>()
        .iter(world)
        .filter(|(kind, lifecycle, recipe)| {
            **kind == JobKind::HaulToWorkstationInput
                && **lifecycle == JobLifecycle::Open
                && **recipe == JobRecipe(CRAFT_PRIMITIVE_KNIFE)
        })
        .count();

    assert_eq!(portable_job_count, 1);
    assert_eq!(workstation_input_job_count, 2);
}

#[test]
fn portable_jobs_do_not_double_count_one_worker_carried_inputs_across_tool_recipes() {
    let (mut app, settlement, _stash, _campfire, _crafters_hut) = workstation_job_test_app();

    {
        let world = app.world_mut();
        let _ = world.spawn((
            CitizenBundle::new("Aster", settlement),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 2);
                inventory.add_stable(test_id("stone"), 1);
                inventory
            },
            StorageAccess::InTransit,
        ));
        let mut settlement_entity = world.entity_mut(settlement);
        settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set(test_id("wooden_harpoon"), 2);
        settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set(test_id("primitive_knife"), 2);
        assert!(apply_unlock(
            &mut settlement_entity
                .get_mut::<SettlementUnlockState>()
                .unwrap(),
            PRIMITIVE_CRAFTING
        ));
    }

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let portable_jobs: Vec<_> = world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &JobRecipe,
            &JobRecipeExecutionContext,
        )>()
        .iter(world)
        .filter(|(kind, lifecycle, _, execution_context)| {
            **kind == JobKind::RecipeExecution
                && **lifecycle == JobLifecycle::Open
                && execution_context.0 == RecipeExecutionContext::Portable
        })
        .map(|(_kind, _lifecycle, recipe, _execution_context)| *recipe)
        .collect();

    assert_eq!(portable_jobs.len(), 1);
}
