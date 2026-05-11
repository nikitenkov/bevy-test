use super::*;
use crate::gameplay::construction::workstation::{
    UnattendedRecipeProcess, WorkstationWorkbenchCleanupRequested,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WorkstationInputJobDetail {
    destination: JobEndpoint,
    recipe: JobRecipe,
    resource_amount: JobResourceAmount,
    purpose: JobWorkstationInputPurpose,
    priority_inputs: JobPriorityInputs,
    lifecycle: JobLifecycle,
}

fn workstation_input_job_snapshots(app: &mut App, workstation: Entity) -> Vec<TestingJobSnapshot> {
    let workbench_entities = app
        .world()
        .entity(workstation)
        .get::<WorkstationWorkbenchEntities>()
        .map(|workbenches| workbenches.iter().collect::<Vec<_>>())
        .unwrap_or_default();
    collect_job_snapshots(app.world_mut())
        .into_iter()
        .filter(|job| {
            job.kind == JobKind::HaulToWorkstationInput
                && match job.destination {
                    JobEndpoint::Entity(destination) => {
                        destination == workstation || workbench_entities.contains(&destination)
                    }
                    _ => false,
                }
        })
        .collect()
}

fn workstation_input_job_details(
    app: &mut App,
    workstation: Entity,
) -> Vec<WorkstationInputJobDetail> {
    let workbench_entities = app
        .world()
        .entity(workstation)
        .get::<WorkstationWorkbenchEntities>()
        .map(|workbenches| workbenches.iter().collect::<Vec<_>>())
        .unwrap_or_default();
    let world = app.world_mut();
    world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &JobDestination,
            &JobResourceAmount,
            &JobRecipe,
            &JobWorkstationInputPurpose,
            &JobPriorityInputs,
        )>()
        .iter(world)
        .filter(|(kind, _, destination, _, _, _, _)| {
            **kind == JobKind::HaulToWorkstationInput
                && match destination.0 {
                    JobEndpoint::Entity(destination) => {
                        destination == workstation || workbench_entities.contains(&destination)
                    }
                    _ => false,
                }
        })
        .map(
            |(_, lifecycle, destination, resource_amount, recipe, purpose, priority_inputs)| {
                WorkstationInputJobDetail {
                    destination: destination.0,
                    recipe: *recipe,
                    resource_amount: *resource_amount,
                    purpose: *purpose,
                    priority_inputs: *priority_inputs,
                    lifecycle: *lifecycle,
                }
            },
        )
        .collect()
}

fn first_workbench(app: &App, workstation: Entity) -> Entity {
    app.world()
        .entity(workstation)
        .get::<WorkstationWorkbenchEntities>()
        .and_then(|workbenches| workbenches.iter().next())
        .expect("workstation should materialize at least one workbench")
}

fn workstation_workbenches(app: &App, workstation: Entity) -> Vec<Entity> {
    app.world()
        .entity(workstation)
        .get::<WorkstationWorkbenchEntities>()
        .map(|workbenches| workbenches.iter().collect())
        .unwrap_or_default()
}

fn drying_rack_job_test_app() -> (App, Entity, Entity, Entity) {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let stash;
    let drying_rack;
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::new(world, SettlementId::new(18), "Drying");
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

fn public_storage_haul_job_snapshots(app: &mut App, source: Entity) -> Vec<TestingJobSnapshot> {
    collect_job_snapshots(app.world_mut())
        .into_iter()
        .filter(|job| {
            job.kind == JobKind::HaulToPublicStorage && job.source == JobEndpoint::Entity(source)
        })
        .collect()
}

#[test]
fn workbench_lifecycle_stale_partial_inputs_enter_cleanup_and_open_public_storage_haul() {
    let (mut app, _settlement, stash, _campfire, crafters_hut) = workstation_job_test_app();
    let workbench = first_workbench(&app, crafters_hut);

    {
        let world = app.world_mut();
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("berries"), 80);
        let mut workbench_entity = world.entity_mut(workbench);
        let mut inventory = workbench_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("sticks"), 1);
        workbench_entity.insert((
            WorkstationWorkbenchLifecycle::AwaitingInputs,
            WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::COOK_FISH,
            },
        ));
    }

    run_jobs_update(&mut app);
    run_jobs_update(&mut app);

    let workbench_ref = app.world().entity(workbench);
    assert_eq!(
        workbench_ref.get::<WorkstationWorkbenchLifecycle>(),
        Some(&WorkstationWorkbenchLifecycle::Cleanup)
    );
    assert!(!workbench_ref.contains::<WorkstationWorkbenchAssignment>());
    assert!(workbench_ref.contains::<WorkstationWorkbenchCleanupRequested>());
    assert!(workbench_ref.contains::<NeedsPublicStorageHauling>());

    {
        let world = app.world_mut();
        let _ = world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .remove(test_id("berries"), 80);
    }

    run_jobs_update(&mut app);

    let cleanup_job = public_storage_haul_job_snapshots(&mut app, workbench)
        .into_iter()
        .find(|job| {
            job.is_open_actionable()
                && job.destination == JobEndpoint::AnyPublicStorage
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("sticks"),
                        amount: 1,
                    })
        })
        .expect("stale workbench inputs should be exposed as public storage haul cleanup jobs");
    assert_eq!(cleanup_job.source, JobEndpoint::Entity(workbench));
}

#[test]
fn workbench_lifecycle_cleanup_jobs_block_when_public_storage_is_full() {
    let (mut app, _settlement, stash, _campfire, crafters_hut) = workstation_job_test_app();
    let workbench = first_workbench(&app, crafters_hut);

    {
        let world = app.world_mut();
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("berries"), 80);
        let mut workbench_entity = world.entity_mut(workbench);
        let mut inventory = workbench_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("sticks"), 1);
        workbench_entity.insert((
            WorkstationWorkbenchLifecycle::AwaitingInputs,
            WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::COOK_FISH,
            },
        ));
    }

    run_jobs_update(&mut app);
    run_jobs_update(&mut app);

    let blocked_job = public_storage_haul_job_snapshots(&mut app, workbench)
        .into_iter()
        .find(|job| {
            job.is_blocked()
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("sticks"),
                        amount: 1,
                    })
                && job.blocker()
                    == Some(JobBlocker::DestinationFull {
                        destination: JobEndpoint::AnyPublicStorage,
                    })
        })
        .expect("cleanup hauling should stay blocked when public storage is full");
    assert_eq!(
        blocked_job.blocker_wakeups,
        Some(JobBlockerWakeups::for_blocker(
            JobBlocker::DestinationFull {
                destination: JobEndpoint::AnyPublicStorage,
            }
        ))
    );
    assert_eq!(
        app.world()
            .entity(workbench)
            .get::<WorkstationWorkbenchLifecycle>(),
        Some(&WorkstationWorkbenchLifecycle::Cleanup)
    );
}

#[test]
fn blocked_food_cleanup_jobs_keep_same_identity_while_storage_is_full() {
    let (mut app, _settlement, stash, _campfire, crafters_hut) = workstation_job_test_app();
    let workbench = first_workbench(&app, crafters_hut);

    {
        let world = app.world_mut();
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("berries"), 80);
        let mut workbench_entity = world.entity_mut(workbench);
        let mut inventory = workbench_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("sticks"), 1);
        workbench_entity.insert((
            WorkstationWorkbenchLifecycle::AwaitingInputs,
            WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::COOK_FISH,
            },
        ));
    }

    run_jobs_update(&mut app);
    run_jobs_update(&mut app);

    let first_blocked = public_storage_haul_job_snapshots(&mut app, workbench)
        .into_iter()
        .find(|job| {
            job.is_blocked()
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("sticks"),
                        amount: 1,
                    })
                && job.blocker()
                    == Some(JobBlocker::DestinationFull {
                        destination: JobEndpoint::AnyPublicStorage,
                    })
        })
        .expect("cleanup hauling should block while storage remains full");

    run_jobs_update(&mut app);

    let second_blocked = public_storage_haul_job_snapshots(&mut app, workbench)
        .into_iter()
        .find(|job| job.entity == first_blocked.entity)
        .expect("the same blocked cleanup haul should survive repeated refreshes");

    assert_eq!(second_blocked.entity, first_blocked.entity);
    assert_eq!(second_blocked.blocker(), first_blocked.blocker());
    assert_eq!(second_blocked.lifecycle, first_blocked.lifecycle);
}

#[test]
fn stale_partial_stone_axe_workbench_enters_cleanup_and_opens_storage_return() {
    let (mut app, _settlement, stash, _campfire, crafters_hut) = workstation_job_test_app();
    let workbench = first_workbench(&app, crafters_hut);

    {
        let world = app.world_mut();
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("berries"), 80);
        let mut workbench_entity = world.entity_mut(workbench);
        workbench_entity
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("sticks"), 1);
        workbench_entity.insert((
            WorkstationWorkbenchLifecycle::AwaitingInputs,
            WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
            },
        ));
    }

    run_jobs_update(&mut app);
    run_jobs_update(&mut app);

    let blocked_cleanup = public_storage_haul_job_snapshots(&mut app, workbench)
        .into_iter()
        .find(|job| {
            job.is_blocked()
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("sticks"),
                        amount: 1,
                    })
                && job.blocker()
                    == Some(JobBlocker::DestinationFull {
                        destination: JobEndpoint::AnyPublicStorage,
                    })
        })
        .expect("stale stone-axe bench cleanup should block while storage stays full");
    assert_eq!(blocked_cleanup.source, JobEndpoint::Entity(workbench));

    {
        let world = app.world_mut();
        let _ = world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .remove(test_id("berries"), 80);
    }

    run_jobs_update(&mut app);

    let reopened_cleanup = public_storage_haul_job_snapshots(&mut app, workbench)
        .into_iter()
        .find(|job| {
            job.reopened_from(&blocked_cleanup)
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("sticks"),
                        amount: 1,
                    })
        })
        .expect("cleanup hauling should reopen once public storage has room again");
    assert_eq!(reopened_cleanup.source, JobEndpoint::Entity(workbench));
}

#[test]
fn unattended_runtime_workbenches_do_not_enter_cleanup() {
    let (mut app, _settlement, _stash, drying_rack) = drying_rack_job_test_app();
    let workbenches = workstation_workbenches(&app, drying_rack);

    {
        let world = app.world_mut();
        world.entity_mut(workbenches[0]).insert((
            WorkstationWorkbenchLifecycle::PassiveProcessing,
            WorkstationWorkbenchAssignment { recipe: DRY_FISH },
            UnattendedRecipeProcess::from_duration(
                DRY_FISH,
                GameTimeDuration::from_hours(12),
                vec![ResourceAmount::new(test_id("dried_fish"), 1)],
            ),
        ));
        world.entity_mut(workbenches[1]).insert((
            WorkstationWorkbenchLifecycle::ReadyToUnload,
            WorkstationWorkbenchAssignment { recipe: DRY_FISH },
        ));
        world
            .get_mut::<Inventory>(workbenches[1])
            .unwrap()
            .add_stable(test_id("dried_fish"), 1);
    }

    run_jobs_update(&mut app);
    run_jobs_update(&mut app);

    for (workbench, lifecycle) in [
        (
            workbenches[0],
            WorkstationWorkbenchLifecycle::PassiveProcessing,
        ),
        (workbenches[1], WorkstationWorkbenchLifecycle::ReadyToUnload),
    ] {
        let entity = app.world().entity(workbench);
        assert_eq!(
            entity.get::<WorkstationWorkbenchLifecycle>(),
            Some(&lifecycle)
        );
        assert!(
            !entity.contains::<WorkstationWorkbenchCleanupRequested>(),
            "{lifecycle:?} should not be marked for cleanup"
        );
        assert!(
            !entity.contains::<NeedsPublicStorageHauling>(),
            "{lifecycle:?} should not request public-storage cleanup hauling"
        );
        assert!(
            public_storage_haul_job_snapshots(&mut app, workbench).is_empty(),
            "{lifecycle:?} should not emit cleanup haul jobs"
        );
    }
}

#[test]
fn ready_unattended_workbench_stays_ready_without_cleanup_markers() {
    let (mut app, _settlement, _stash, drying_rack) = drying_rack_job_test_app();
    let workbench = first_workbench(&app, drying_rack);

    {
        let world = app.world_mut();
        world.entity_mut(workbench).insert((
            WorkstationWorkbenchLifecycle::Ready,
            WorkstationWorkbenchAssignment { recipe: DRY_FISH },
        ));
        world
            .get_mut::<Inventory>(workbench)
            .unwrap()
            .add_stable(test_id("raw_fish"), 1);
    }

    run_jobs_update(&mut app);
    run_jobs_update(&mut app);

    let entity = app.world().entity(workbench);
    assert_eq!(
        entity.get::<WorkstationWorkbenchLifecycle>(),
        Some(&WorkstationWorkbenchLifecycle::Ready)
    );
    assert_eq!(
        entity.get::<WorkstationWorkbenchAssignment>(),
        Some(&WorkstationWorkbenchAssignment { recipe: DRY_FISH })
    );
    assert!(!entity.contains::<WorkstationWorkbenchCleanupRequested>());
    assert!(!entity.contains::<NeedsPublicStorageHauling>());
    assert!(public_storage_haul_job_snapshots(&mut app, workbench).is_empty());
}

#[test]
fn workstation_input_jobs_follow_unlock_gated_recipe_demand() {
    let (mut app, settlement, stash, _campfire, crafters_hut) = workstation_job_test_app();
    let crafters_hut_workbench = first_workbench(&app, crafters_hut);
    install_catalog_resource_targets(&mut app, settlement);

    {
        let world = app.world_mut();
        let mut stash_entity = world.entity_mut(stash);
        let mut inventory = stash_entity.get_mut::<Inventory>().unwrap();
        inventory.add_at_time(
            test_id("raw_fish"),
            4,
            crate::gameplay::world::GameTime::default(),
            &crate::gameplay::world::GameTimeConfig::default(),
        );
        inventory.add_stable(test_id("sticks"), 4);
    }

    {
        let world = app.world_mut();
        let open_input_jobs = world
            .query::<(&JobKind, &JobLifecycle)>()
            .iter(world)
            .filter(|(kind, lifecycle)| {
                **kind == JobKind::HaulToWorkstationInput && **lifecycle == JobLifecycle::Open
            })
            .count();
        assert_eq!(open_input_jobs, 0);
    }

    {
        let world = app.world_mut();
        let mut settlement_entity = world.entity_mut(settlement);
        let mut unlocks = settlement_entity
            .get_mut::<SettlementUnlockState>()
            .unwrap();
        assert!(apply_unlock(&mut unlocks, FOOD_PREPARATION));
        assert!(apply_unlock(&mut unlocks, PRIMITIVE_CRAFTING));
    }

    run_update_step(&mut app);

    {
        let world = app.world_mut();
        let open_input_jobs = world
            .query::<(&JobKind, &JobLifecycle)>()
            .iter(world)
            .filter(|(kind, lifecycle)| {
                **kind == JobKind::HaulToWorkstationInput && **lifecycle == JobLifecycle::Open
            })
            .count();
        assert_eq!(open_input_jobs, 0);
    }

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let world = app.world_mut();
    let jobs: Vec<_> = world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &JobDestination,
            &JobResourceAmount,
            &JobRecipe,
        )>()
        .iter(world)
        .filter(|(kind, lifecycle, _, _, _)| {
            **kind == JobKind::HaulToWorkstationInput && **lifecycle == JobLifecycle::Open
        })
        .map(|(kind, lifecycle, destination, resource_amount, recipe)| {
            (*kind, *lifecycle, *destination, *resource_amount, *recipe)
        })
        .collect();

    assert!(
        jobs.iter()
            .any(|(_kind, _lifecycle, destination, amount, recipe)| {
                *destination == JobDestination(JobEndpoint::Entity(crafters_hut_workbench))
                    && *recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
                    && amount.resource == test_id("sticks")
                    && amount.amount == 2
            })
    );
}

#[test]
fn barley_processing_input_jobs_wait_for_grain_preparation_unlock() {
    let (mut app, settlement, stash, campfire, _crafters_hut) = workstation_job_test_app();
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
        fixture.citizen("Aster", GridPosition::new(1, 0));
    }
    {
        let world = app.world_mut();
        let mut stash_entity = world.entity_mut(stash);
        let mut inventory = stash_entity.get_mut::<Inventory>().unwrap();
        inventory.add_at_time(
            test_id("barley_grain"),
            4,
            crate::gameplay::world::GameTime::default(),
            &crate::gameplay::world::GameTimeConfig::default(),
        );
        let mut settlement_entity = world.entity_mut(settlement);
        let mut unlocks = settlement_entity
            .get_mut::<SettlementUnlockState>()
            .unwrap();
        assert!(apply_unlock(&mut unlocks, FOOD_PREPARATION));
    }

    run_jobs_update(&mut app);

    assert!(
        workstation_input_job_snapshots(&mut app, campfire)
            .into_iter()
            .all(|job| {
                job.recipe != Some(JobRecipe(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE))
            })
    );
}

#[test]
fn barley_processing_input_jobs_open_when_grain_preparation_and_campfire_exist() {
    let (mut app, settlement, stash, campfire, _crafters_hut) = workstation_job_test_app();
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
        fixture.citizen("Aster", GridPosition::new(1, 0));
    }
    {
        let world = app.world_mut();
        let mut stash_entity = world.entity_mut(stash);
        let mut inventory = stash_entity.get_mut::<Inventory>().unwrap();
        inventory.add_at_time(
            test_id("barley_grain"),
            4,
            crate::gameplay::world::GameTime::default(),
            &crate::gameplay::world::GameTimeConfig::default(),
        );
        let mut settlement_entity = world.entity_mut(settlement);
        let mut unlocks = settlement_entity
            .get_mut::<SettlementUnlockState>()
            .unwrap();
        assert!(apply_unlock(&mut unlocks, FOOD_PREPARATION));
        assert!(apply_unlock(&mut unlocks, GRAIN_PREPARATION));
    }

    run_jobs_update(&mut app);

    let jobs = workstation_input_job_snapshots(&mut app, campfire);
    assert!(
        jobs.iter().any(|job| {
            job.is_open_actionable()
                && job.recipe == Some(JobRecipe(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE))
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("barley_grain"),
                        amount: 1,
                    })
        }),
        "expected barley input haul toward campfire grain recipe, got {:?}",
        jobs
    );
}

#[test]
fn drying_rack_awaiting_input_slots_open_direct_raw_fish_jobs_for_multiple_workbenches() {
    let (mut app, settlement, stash, drying_rack) = drying_rack_job_test_app();
    install_catalog_resource_targets(&mut app, settlement);

    {
        let world = app.world_mut();
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("raw_fish"), 3);
        let mut settlement_entity = world.entity_mut(settlement);
        settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set(test_id("dried_fish"), 3);
        let mut unlocks = settlement_entity
            .get_mut::<SettlementUnlockState>()
            .unwrap();
        assert!(apply_unlock(&mut unlocks, FOOD_PREPARATION));
        assert!(apply_unlock(&mut unlocks, FOOD_PRESERVATION));
    }

    run_jobs_update(&mut app);

    let workbenches = workstation_workbenches(&app, drying_rack);
    let jobs = workstation_input_job_details(&mut app, drying_rack);
    let drying_jobs = jobs
        .into_iter()
        .filter(|job| {
            matches!(job.destination, JobEndpoint::Entity(entity) if workbenches.contains(&entity))
                && job.recipe == JobRecipe(crate::gameplay::crafting::DRY_FISH)
                && job.resource_amount
                    == JobResourceAmount {
                        resource: test_id("raw_fish"),
                        amount: 1,
                    }
                && job.purpose == JobWorkstationInputPurpose::WorkbenchInput
                && job.lifecycle == JobLifecycle::Open
        })
        .collect::<Vec<_>>();

    assert_eq!(drying_jobs.len(), 3);
    assert_eq!(
        drying_jobs
            .iter()
            .filter_map(|job| match job.destination {
                JobEndpoint::Entity(entity) => Some(entity),
                _ => None,
            })
            .collect::<BTreeSet<_>>()
            .len(),
        3
    );
}

#[test]
fn drying_rack_processing_and_ready_to_unload_slots_do_not_emit_input_jobs() {
    let (mut app, settlement, stash, drying_rack) = drying_rack_job_test_app();
    install_catalog_resource_targets(&mut app, settlement);
    let workbenches = workstation_workbenches(&app, drying_rack);

    {
        let world = app.world_mut();
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("raw_fish"), 2);
        let mut settlement_entity = world.entity_mut(settlement);
        settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set(test_id("dried_fish"), 2);
        let mut unlocks = settlement_entity
            .get_mut::<SettlementUnlockState>()
            .unwrap();
        assert!(apply_unlock(&mut unlocks, FOOD_PREPARATION));
        assert!(apply_unlock(&mut unlocks, FOOD_PRESERVATION));

        world.entity_mut(workbenches[0]).insert((
            WorkstationWorkbenchLifecycle::PassiveProcessing,
            WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::DRY_FISH,
            },
            crate::gameplay::construction::workstation::UnattendedRecipeProcess::from_duration(
                crate::gameplay::crafting::DRY_FISH,
                GameTimeDuration::from_hours(12),
                vec![ResourceAmount::new(test_id("dried_fish"), 1)],
            ),
        ));
        world.entity_mut(workbenches[1]).insert((
            WorkstationWorkbenchLifecycle::ReadyToUnload,
            WorkstationWorkbenchAssignment {
                recipe: crate::gameplay::crafting::DRY_FISH,
            },
            crate::gameplay::construction::workstation::UnattendedRecipeProcess::from_duration(
                crate::gameplay::crafting::DRY_FISH,
                GameTimeDuration::from_hours(12),
                vec![ResourceAmount::new(test_id("dried_fish"), 1)],
            ),
        ));
    }

    run_jobs_update(&mut app);

    let jobs = workstation_input_job_details(&mut app, drying_rack);
    assert!(!jobs.iter().any(|job| {
        matches!(job.destination, JobEndpoint::Entity(entity) if entity == workbenches[0] || entity == workbenches[1])
            && job.recipe == JobRecipe(crate::gameplay::crafting::DRY_FISH)
            && job.resource_amount
                == JobResourceAmount {
                    resource: test_id("raw_fish"),
                    amount: 1,
                }
            && job.purpose == JobWorkstationInputPurpose::WorkbenchInput
    }));
}

#[test]
fn barley_processing_input_jobs_stay_closed_without_a_campfire() {
    let (mut app, settlement, stash, campfire, _crafters_hut) = workstation_job_test_app();
    {
        let world = app.world_mut();
        world.despawn(campfire);
        let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
        fixture.citizen("Aster", GridPosition::new(1, 0));
        let mut stash_entity = world.entity_mut(stash);
        let mut inventory = stash_entity.get_mut::<Inventory>().unwrap();
        inventory.add_at_time(
            test_id("barley_grain"),
            4,
            crate::gameplay::world::GameTime::default(),
            &crate::gameplay::world::GameTimeConfig::default(),
        );
        let mut settlement_entity = world.entity_mut(settlement);
        let mut unlocks = settlement_entity
            .get_mut::<SettlementUnlockState>()
            .unwrap();
        assert!(apply_unlock(&mut unlocks, FOOD_PREPARATION));
        assert!(apply_unlock(&mut unlocks, GRAIN_PREPARATION));
    }

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let barley_jobs = world
        .query::<(&JobKind, &JobLifecycle, &JobRecipe)>()
        .iter(world)
        .filter(|(kind, lifecycle, recipe)| {
            **kind == JobKind::HaulToWorkstationInput
                && **lifecycle == JobLifecycle::Open
                && **recipe == JobRecipe(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE)
        })
        .count();
    assert_eq!(barley_jobs, 0);
}

#[test]
fn barley_processing_input_jobs_keep_requesting_grain_when_sheaves_are_also_available() {
    let (mut app, settlement, stash, campfire, _crafters_hut) = workstation_job_test_app();
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
        fixture.citizen("Aster", GridPosition::new(1, 0));
    }
    {
        let world = app.world_mut();
        let mut stash_entity = world.entity_mut(stash);
        let mut inventory = stash_entity.get_mut::<Inventory>().unwrap();
        inventory.add_at_time(
            test_id("barley_sheaf"),
            6,
            crate::gameplay::world::GameTime::default(),
            &crate::gameplay::world::GameTimeConfig::default(),
        );
        inventory.add_at_time(
            test_id("barley_grain"),
            2,
            crate::gameplay::world::GameTime::default(),
            &crate::gameplay::world::GameTimeConfig::default(),
        );
        let mut settlement_entity = world.entity_mut(settlement);
        settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set_reserve_days(3);
        let mut unlocks = settlement_entity
            .get_mut::<SettlementUnlockState>()
            .unwrap();
        assert!(apply_unlock(&mut unlocks, FOOD_PREPARATION));
        assert!(apply_unlock(&mut unlocks, GRAIN_PREPARATION));
    }

    run_jobs_update(&mut app);

    let campfire_inputs = workstation_input_job_snapshots(&mut app, campfire);

    assert!(campfire_inputs.iter().any(|job| {
        job.is_open_actionable()
            && job.recipe == Some(JobRecipe(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE))
            && job.resource_amount
                == Some(JobResourceAmount {
                    resource: test_id("barley_grain"),
                    amount: 1,
                })
    }));
    assert!(campfire_inputs.iter().all(|job| {
        job.recipe != Some(JobRecipe(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE))
            || job
                .resource_amount
                .is_none_or(|amount| amount.resource != test_id("barley_sheaf"))
    }));
}

#[test]
fn barley_porridge_execution_jobs_block_on_missing_grain_inputs_while_haul_is_pending() {
    let (mut app, settlement, stash, campfire, _crafters_hut) = workstation_job_test_app();
    let campfire_workbench = first_workbench(&app, campfire);
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
        fixture.citizen("Aster", GridPosition::new(1, 0));
    }
    {
        let world = app.world_mut();
        world
            .entity_mut(stash)
            .get_mut::<Inventory>()
            .unwrap()
            .add_at_time(
                test_id("barley_grain"),
                4,
                crate::gameplay::world::GameTime::default(),
                &crate::gameplay::world::GameTimeConfig::default(),
            );
        let mut settlement_entity = world.entity_mut(settlement);
        settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set_reserve_days(3);
        let mut unlocks = settlement_entity
            .get_mut::<SettlementUnlockState>()
            .unwrap();
        assert!(apply_unlock(&mut unlocks, FOOD_PREPARATION));
        assert!(apply_unlock(&mut unlocks, GRAIN_PREPARATION));
    }

    run_jobs_update(&mut app);
    run_jobs_update(&mut app);

    let jobs = collect_job_snapshots(app.world_mut());

    assert!(jobs.iter().any(|job| {
        job.kind == JobKind::HaulToWorkstationInput
            && job.is_open_actionable()
            && job.destination == JobEndpoint::Entity(campfire_workbench)
            && job.recipe == Some(JobRecipe(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE))
            && job.resource_amount
                == Some(JobResourceAmount {
                    resource: test_id("barley_grain"),
                    amount: 1,
                })
    }));
    assert!(jobs.iter().all(|job| {
        job.kind != JobKind::RecipeExecution
            || job.recipe != Some(JobRecipe(crate::gameplay::crafting::COOK_BARLEY_PORRIDGE))
    }));
}

#[test]
fn primitive_knife_input_jobs_follow_target_demand_when_stone_and_sticks_exist() {
    let (mut app, settlement, stash, _campfire, crafters_hut) = workstation_job_test_app();
    let _crafters_hut_workbench = first_workbench(&app, crafters_hut);

    {
        let world = app.world_mut();
        let mut stash_entity = world.entity_mut(stash);
        let mut inventory = stash_entity.get_mut::<Inventory>().unwrap();
        inventory.add_stable(test_id("sticks"), 6);
        inventory.add_stable(test_id("stone"), 2);
    }
    {
        let world = app.world_mut();
        let mut settlement_entity = world.entity_mut(settlement);
        let mut targets = settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap();
        targets.set(test_id("primitive_knife"), 2);
        let mut unlocks = settlement_entity
            .get_mut::<SettlementUnlockState>()
            .unwrap();
        assert!(apply_unlock(&mut unlocks, PRIMITIVE_CRAFTING));
    }

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let jobs: Vec<_> = world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &JobDestination,
            &JobResourceAmount,
            &JobRecipe,
        )>()
        .iter(world)
        .filter(|(kind, lifecycle, _, _, _)| {
            **kind == JobKind::HaulToWorkstationInput && **lifecycle == JobLifecycle::Open
        })
        .map(|(kind, lifecycle, destination, resource_amount, recipe)| {
            (*kind, *lifecycle, *destination, *resource_amount, *recipe)
        })
        .collect();

    assert!(
        jobs.iter()
            .any(|(_kind, _lifecycle, _destination, amount, recipe)| {
                *recipe == JobRecipe(CRAFT_PRIMITIVE_KNIFE)
                    && amount.resource == test_id("sticks")
                    && amount.amount == 1
            })
    );
    assert!(
        jobs.iter()
            .any(|(_kind, _lifecycle, _destination, amount, recipe)| {
                *recipe == JobRecipe(CRAFT_PRIMITIVE_KNIFE)
                    && amount.resource == test_id("stone")
                    && amount.amount == 1
            })
    );
}

#[test]
fn wooden_spear_input_jobs_stay_gated_until_hunting_is_unlocked() {
    let (mut app, settlement, stash, _campfire, crafters_hut) = workstation_job_test_app();
    let crafters_hut_workbench = first_workbench(&app, crafters_hut);

    {
        let world = app.world_mut();
        let mut stash_entity = world.entity_mut(stash);
        let mut inventory = stash_entity.get_mut::<Inventory>().unwrap();
        inventory.add_stable(test_id("sticks"), 3);
        inventory.add_stable(test_id("stone"), 1);
    }
    {
        let world = app.world_mut();
        let mut settlement_entity = world.entity_mut(settlement);
        let mut targets = settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap();
        targets.set(test_id("wooden_spear"), 1);
        let mut unlocks = settlement_entity
            .get_mut::<SettlementUnlockState>()
            .unwrap();
        assert!(apply_unlock(&mut unlocks, PRIMITIVE_CRAFTING));
    }

    run_jobs_update(&mut app);

    {
        let world = app.world_mut();
        let spear_jobs = world
            .query::<(&JobKind, &JobLifecycle, &JobRecipe)>()
            .iter(world)
            .filter(|(kind, lifecycle, recipe)| {
                **kind == JobKind::HaulToWorkstationInput
                    && **lifecycle == JobLifecycle::Open
                    && **recipe == JobRecipe(CRAFT_WOODEN_SPEAR)
            })
            .count();
        assert_eq!(spear_jobs, 0);
    }

    {
        let world = app.world_mut();
        let mut settlement_entity = world.entity_mut(settlement);
        let mut unlocks = settlement_entity
            .get_mut::<SettlementUnlockState>()
            .unwrap();
        assert!(apply_unlock(&mut unlocks, HUNTING));
    }

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let jobs: Vec<_> = world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &JobDestination,
            &JobResourceAmount,
            &JobRecipe,
        )>()
        .iter(world)
        .filter(|(kind, lifecycle, _, _, _)| {
            **kind == JobKind::HaulToWorkstationInput && **lifecycle == JobLifecycle::Open
        })
        .map(|(kind, lifecycle, destination, resource_amount, recipe)| {
            (*kind, *lifecycle, *destination, *resource_amount, *recipe)
        })
        .collect();

    assert!(
        jobs.iter()
            .any(|(_kind, _lifecycle, destination, amount, recipe)| {
                *destination == JobDestination(JobEndpoint::Entity(crafters_hut_workbench))
                    && *recipe == JobRecipe(CRAFT_WOODEN_SPEAR)
                    && amount.resource == test_id("sticks")
                    && amount.amount == 3
            })
    );
    assert!(
        jobs.iter()
            .any(|(_kind, _lifecycle, destination, amount, recipe)| {
                *destination == JobDestination(JobEndpoint::Entity(crafters_hut_workbench))
                    && *recipe == JobRecipe(CRAFT_WOODEN_SPEAR)
                    && amount.resource == test_id("stone")
                    && amount.amount == 1
            })
    );
}

#[test]
fn workstation_input_jobs_round_robin_shared_sticks_between_tool_recipes() {
    let (mut app, settlement, stash, _campfire, crafters_hut) = workstation_job_test_app();
    let crafters_hut_workbench = first_workbench(&app, crafters_hut);

    {
        let world = app.world_mut();
        let mut stash_entity = world.entity_mut(stash);
        let mut inventory = stash_entity.get_mut::<Inventory>().unwrap();
        inventory.add_stable(test_id("sticks"), 3);
        inventory.add_stable(test_id("stone"), 2);
    }
    {
        let world = app.world_mut();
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

    run_jobs_update(&mut app);

    let jobs = workstation_input_job_details(&mut app, crafters_hut);
    let workbench_priority = jobs
        .iter()
        .find(|job| {
            job.destination == JobEndpoint::Entity(crafters_hut_workbench)
                && job.recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
                && job.resource_amount
                    == JobResourceAmount {
                        resource: test_id("sticks"),
                        amount: 2,
                    }
                && job.purpose == JobWorkstationInputPurpose::WorkbenchInput
        })
        .map(|job| job.priority_inputs)
        .expect("expected a committed bench-input haul priority");

    assert!(
        jobs.iter().any(|job| {
            job.destination == JobEndpoint::Entity(crafters_hut_workbench)
                && job.recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
                && job.resource_amount
                    == JobResourceAmount {
                        resource: test_id("sticks"),
                        amount: 2,
                    }
                && job.purpose == JobWorkstationInputPurpose::WorkbenchInput
                && job.priority_inputs == workbench_priority
        }),
        "expected a committed bench-input haul, got {:?}",
        jobs
    );
    assert!(
        jobs.iter().any(|job| {
            job.destination == JobEndpoint::Entity(crafters_hut)
                && job.resource_amount
                    == JobResourceAmount {
                        resource: test_id("sticks"),
                        amount: 1,
                    }
                && job.purpose == JobWorkstationInputPurpose::StationStock
                && job.priority_inputs.target_deficit > 0
                && (job.priority_inputs.urgency < workbench_priority.urgency
                    || (job.priority_inputs.urgency == workbench_priority.urgency
                        && job.priority_inputs.target_deficit < workbench_priority.target_deficit))
        }),
        "expected lower-priority station-stock replenishment for leftover sticks, got {:?}",
        jobs
    );
    assert!(
        jobs.iter().any(|job| {
            job.destination == JobEndpoint::Entity(crafters_hut)
                && job.resource_amount
                    == JobResourceAmount {
                        resource: test_id("stone"),
                        amount: 1,
                    }
                && job.purpose == JobWorkstationInputPurpose::StationStock
                && job.priority_inputs.target_deficit > 0
                && (job.priority_inputs.urgency < workbench_priority.urgency
                    || (job.priority_inputs.urgency == workbench_priority.urgency
                        && job.priority_inputs.target_deficit < workbench_priority.target_deficit))
        }),
        "expected lower-priority station-stock replenishment for stone, got {:?}",
        jobs
    );
}

#[test]
fn workstation_input_jobs_block_when_public_stock_is_missing_and_reopen_when_stock_returns() {
    let (mut app, settlement, stash, _campfire, crafters_hut) = workstation_job_test_app();

    {
        let world = app.world_mut();
        let mut settlement_entity = world.entity_mut(settlement);
        let mut targets = settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap();
        targets.set(test_id("wooden_harpoon"), 2);
        let mut unlocks = settlement_entity
            .get_mut::<SettlementUnlockState>()
            .unwrap();
        assert!(apply_unlock(&mut unlocks, PRIMITIVE_CRAFTING));
    }

    run_jobs_update(&mut app);

    let blocked_job = workstation_input_job_snapshots(&mut app, crafters_hut)
        .into_iter()
        .find(|job| {
            job.is_blocked()
                && job.recipe == Some(JobRecipe(CRAFT_WOODEN_HARPOON))
                && job
                    .resource_amount
                    .is_some_and(|amount| amount.resource == test_id("sticks"))
                && job.blocker()
                    == Some(JobBlocker::SourceDepleted {
                        source: JobEndpoint::AnyPublicStorage,
                    })
        })
        .expect("workstation input jobs should stay blocked while public stock is empty");
    assert_eq!(
        blocked_job.blocker_wakeups,
        Some(JobBlockerWakeups::for_blocker(JobBlocker::SourceDepleted {
            source: JobEndpoint::AnyPublicStorage,
        }))
    );

    {
        let world = app.world_mut();
        let mut stash_entity = world.entity_mut(stash);
        let mut inventory = stash_entity.get_mut::<Inventory>().unwrap();
        inventory.add_stable(test_id("sticks"), 4);
    }

    run_jobs_update(&mut app);

    let reopened_job = workstation_input_job_snapshots(&mut app, crafters_hut)
        .into_iter()
        .find(|job| {
            job.lifecycle == JobLifecycle::Open
                && job.recipe == Some(JobRecipe(CRAFT_WOODEN_HARPOON))
                && job
                    .resource_amount
                    .is_some_and(|amount| amount.resource == test_id("sticks"))
        })
        .expect("workbench input hauling should open when public stock returns");
    assert_eq!(
        reopened_job.destination,
        JobEndpoint::Entity(first_workbench(&app, crafters_hut))
    );
}

#[test]
fn committed_workbench_input_jobs_ignore_full_station_stock_buffer() {
    let (mut app, settlement, stash, _campfire, crafters_hut) = workstation_job_test_app();
    let crafters_hut_workbench = first_workbench(&app, crafters_hut);
    let buffer_entities = app
        .world()
        .entity(crafters_hut)
        .get::<crate::gameplay::construction::workstation::WorkstationBufferEntities>()
        .copied()
        .unwrap();
    let input_capacity = app
        .world()
        .entity(crafters_hut)
        .get::<crate::gameplay::construction::components::WorkstationCapacity>()
        .unwrap()
        .input_buffer_capacity;

    {
        let world = app.world_mut();
        let mut stash_entity = world.entity_mut(stash);
        let mut inventory = stash_entity.get_mut::<Inventory>().unwrap();
        inventory.add_stable(test_id("sticks"), 4);
    }
    {
        let world = app.world_mut();
        let mut station_stock = world.entity_mut(buffer_entities.input());
        let mut inventory = station_stock.get_mut::<Inventory>().unwrap();
        inventory.add_stable(test_id("raw_fish"), input_capacity);
    }
    {
        let world = app.world_mut();
        let mut settlement_entity = world.entity_mut(settlement);
        let mut targets = settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap();
        targets.set(test_id("wooden_harpoon"), 2);
        let mut unlocks = settlement_entity
            .get_mut::<SettlementUnlockState>()
            .unwrap();
        assert!(apply_unlock(&mut unlocks, PRIMITIVE_CRAFTING));
    }

    run_jobs_update(&mut app);

    let jobs = workstation_input_job_details(&mut app, crafters_hut);

    assert!(
        jobs.iter().any(|job| {
            job.destination == JobEndpoint::Entity(crafters_hut_workbench)
                && job.recipe == JobRecipe(CRAFT_WOODEN_HARPOON)
                && job.resource_amount
                    == JobResourceAmount {
                        resource: test_id("sticks"),
                        amount: 2,
                    }
                && job.purpose == JobWorkstationInputPurpose::WorkbenchInput
                && job.lifecycle == JobLifecycle::Open
        }),
        "expected committed bench hauling to stay open even when station stock is full, got {:?}",
        jobs
    );
    assert!(jobs.iter().all(|job| {
        job.purpose != JobWorkstationInputPurpose::StationStock
            || job.destination != JobEndpoint::Entity(crafters_hut)
            || job.lifecycle == JobLifecycle::Blocked
    }));
}

#[test]
fn workstation_input_jobs_block_when_workstation_is_unreachable() {
    let (mut app, settlement, stash, _campfire, crafters_hut) = workstation_job_test_app();

    {
        let world = app.world_mut();
        let navigation = NavigationGridBuilder::new(UVec2::new(8, 4), 1)
            .building_cells(&[
                GridPosition::new(3, 0),
                GridPosition::new(3, 1),
                GridPosition::new(3, 2),
                GridPosition::new(6, 0),
                GridPosition::new(6, 1),
                GridPosition::new(6, 2),
                GridPosition::new(4, 2),
                GridPosition::new(5, 2),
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
    }

    {
        let world = app.world_mut();
        let mut stash_entity = world.entity_mut(stash);
        let mut inventory = stash_entity.get_mut::<Inventory>().unwrap();
        inventory.add_stable(test_id("sticks"), 4);
    }
    {
        let world = app.world_mut();
        let mut settlement_entity = world.entity_mut(settlement);
        let mut targets = settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap();
        targets.set(test_id("wooden_harpoon"), 2);
        let mut unlocks = settlement_entity
            .get_mut::<SettlementUnlockState>()
            .unwrap();
        assert!(apply_unlock(&mut unlocks, PRIMITIVE_CRAFTING));
    }

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let blocked_jobs = world
        .query::<(
            &JobKind,
            &JobLifecycle,
            Option<&JobBlockedBy>,
            &JobDestination,
            &JobRecipe,
        )>()
        .iter(world)
        .filter(|(kind, lifecycle, blocker, destination, recipe)| {
            **kind == JobKind::HaulToWorkstationInput
                && **lifecycle == JobLifecycle::Blocked
                && *destination == &JobDestination(JobEndpoint::Entity(crafters_hut))
                && *recipe == &JobRecipe(CRAFT_WOODEN_HARPOON)
                && *blocker
                    == Some(&JobBlockedBy(JobBlocker::RouteUnavailable {
                        source: JobEndpoint::AnyPublicStorage,
                        destination: JobEndpoint::Entity(crafters_hut),
                    }))
        })
        .count();
    assert_eq!(blocked_jobs, 1);
}
