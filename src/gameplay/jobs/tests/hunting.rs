use super::*;

#[test]
fn hunt_jobs_require_hunting_unlock_spear_access_and_food_deficit() {
    let (mut app, settlement, _citizen, stash, prey) = hunting_job_test_app();

    {
        let world = app.world_mut();
        let hunt_jobs = world
            .query::<(&JobKind, &JobLifecycle, Option<&JobBlockedBy>)>()
            .iter(world)
            .filter(|(kind, lifecycle, blocker)| {
                **kind == JobKind::Hunt
                    && **lifecycle == JobLifecycle::Blocked
                    && *blocker
                        == Some(&JobBlockedBy(JobBlocker::MissingTool {
                            tool: test_id("wooden_spear"),
                        }))
            })
            .count();
        assert_eq!(hunt_jobs, 0);
    }

    {
        let world = app.world_mut();
        let mut unlocks = world.get_mut::<SettlementUnlockState>(settlement).unwrap();
        assert!(apply_unlock(&mut unlocks, PRIMITIVE_CRAFTING));
        assert!(apply_unlock(&mut unlocks, HUNTING));
    }
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    {
        let world = app.world_mut();
        let hunt_jobs = world
            .query::<(&JobKind, &JobLifecycle, Option<&JobBlockedBy>)>()
            .iter(world)
            .filter(|(kind, lifecycle, blocker)| {
                **kind == JobKind::Hunt
                    && **lifecycle == JobLifecycle::Blocked
                    && *blocker
                        == Some(&JobBlockedBy(JobBlocker::MissingTool {
                            tool: test_id("wooden_spear"),
                        }))
            })
            .count();
        assert_eq!(hunt_jobs, 1);
    }

    {
        let world = app.world_mut();
        let mut inventory = world.get_mut::<Inventory>(stash).unwrap();
        inventory.add_stable(test_id("wooden_spear"), 1);
    }
    run_update_step(&mut app);

    {
        let world = app.world_mut();
        let hunt_jobs = world
            .query::<(&JobKind, &JobLifecycle)>()
            .iter(world)
            .filter(|(kind, lifecycle)| {
                **kind == JobKind::Hunt && **lifecycle == JobLifecycle::Open
            })
            .count();
        assert_eq!(hunt_jobs, 0);
    }

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let world = app.world_mut();
    let jobs: Vec<_> = world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &JobSource,
            &JobDestination,
            &JobWorkAmount,
            &JobPriorityInputs,
        )>()
        .iter(world)
        .filter(|(kind, lifecycle, _, _, _, _)| {
            **kind == JobKind::Hunt && **lifecycle == JobLifecycle::Open
        })
        .map(
            |(kind, lifecycle, source, destination, work_amount, priority)| {
                (
                    *kind,
                    *lifecycle,
                    *source,
                    *destination,
                    *work_amount,
                    *priority,
                )
            },
        )
        .collect();

    assert_eq!(jobs.len(), 1);
    assert_eq!(
        jobs[0],
        (
            JobKind::Hunt,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(prey)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobWorkAmount(HUNT_WORK_TICKS),
            JobPriorityInputs::new(JobKind::Hunt.work_category(), 1, 3),
        )
    );
}

#[test]
fn hunt_jobs_block_when_public_storage_is_full_and_reopen_when_drained() {
    let (mut app, settlement, _citizen, stash, prey) = hunting_job_test_app();

    {
        let world = app.world_mut();
        let mut unlocks = world.get_mut::<SettlementUnlockState>(settlement).unwrap();
        assert!(apply_unlock(&mut unlocks, PRIMITIVE_CRAFTING));
        assert!(apply_unlock(&mut unlocks, HUNTING));
        let mut inventory = world.get_mut::<Inventory>(stash).unwrap();
        inventory.add_stable(test_id("wooden_spear"), 1);
        inventory.add_stable(test_id("berries"), 11);
    }
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let blocked_jobs = {
        let world = app.world_mut();
        world
            .query::<(&JobKind, &JobLifecycle, &JobSource, Option<&JobBlockedBy>)>()
            .iter(world)
            .filter(|(kind, lifecycle, source, blocker)| {
                **kind == JobKind::Hunt
                    && **lifecycle == JobLifecycle::Blocked
                    && **source == JobSource(JobEndpoint::Entity(prey))
                    && *blocker
                        == Some(&JobBlockedBy(JobBlocker::DestinationFull {
                            destination: JobEndpoint::AnyPublicStorage,
                        }))
            })
            .count()
    };
    assert_eq!(blocked_jobs, 1);

    {
        let world = app.world_mut();
        let _ = world
            .get_mut::<Inventory>(stash)
            .unwrap()
            .remove(test_id("berries"), 11);
    }
    run_jobs_update(&mut app);

    let reopened_jobs = {
        let world = app.world_mut();
        world
            .query::<(&JobKind, &JobLifecycle, &JobSource)>()
            .iter(world)
            .filter(|(kind, lifecycle, source)| {
                **kind == JobKind::Hunt
                    && **lifecycle == JobLifecycle::Open
                    && **source == JobSource(JobEndpoint::Entity(prey))
            })
            .count()
    };
    assert_eq!(reopened_jobs, 1);
}

#[test]
fn juvenile_prey_do_not_create_hunt_jobs_by_default() {
    let (mut app, settlement, _citizen, stash, prey) = hunting_job_test_app();

    {
        let world = app.world_mut();
        world.entity_mut(prey).insert(LivingMaturityStage::Juvenile);
        let mut unlocks = world.get_mut::<SettlementUnlockState>(settlement).unwrap();
        assert!(apply_unlock(&mut unlocks, PRIMITIVE_CRAFTING));
        assert!(apply_unlock(&mut unlocks, HUNTING));
        let mut inventory = world.get_mut::<Inventory>(stash).unwrap();
        inventory.add_stable(test_id("wooden_spear"), 1);
    }
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let hunt_jobs = {
        let world = app.world_mut();
        world
            .query::<(&JobKind, &JobSource)>()
            .iter(world)
            .filter(|(kind, source)| {
                **kind == JobKind::Hunt && **source == JobSource(JobEndpoint::Entity(prey))
            })
            .count()
    };

    assert_eq!(hunt_jobs, 0);
}

#[test]
fn historically_discovered_but_currently_unseen_prey_do_not_create_hunt_jobs() {
    let (mut app, settlement, _citizen, stash, prey) = hunting_job_test_app();

    {
        let world = app.world_mut();
        crate::gameplay::world::testing::exploration::discover_cells_for_tests(
            world,
            [GridPosition::new(3, 3)],
        );
        let mut unlocks = world.get_mut::<SettlementUnlockState>(settlement).unwrap();
        assert!(apply_unlock(&mut unlocks, PRIMITIVE_CRAFTING));
        assert!(apply_unlock(&mut unlocks, HUNTING));
        let mut inventory = world.get_mut::<Inventory>(stash).unwrap();
        inventory.add_stable(test_id("wooden_spear"), 1);
    }
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let hunt_jobs = {
        let world = app.world_mut();
        world
            .query::<(&JobKind, &JobSource)>()
            .iter(world)
            .filter(|(kind, source)| {
                **kind == JobKind::Hunt && **source == JobSource(JobEndpoint::Entity(prey))
            })
            .count()
    };

    assert_eq!(hunt_jobs, 0);
}

#[test]
fn open_hunt_jobs_are_reconciled_away_when_prey_leaves_current_visibility() {
    let (mut app, settlement, _citizen, stash, prey) = hunting_job_test_app();
    {
        let world = app.world_mut();
        let mut unlocks = world.get_mut::<SettlementUnlockState>(settlement).unwrap();
        assert!(apply_unlock(&mut unlocks, PRIMITIVE_CRAFTING));
        assert!(apply_unlock(&mut unlocks, HUNTING));
    }
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    {
        let world = app.world_mut();
        let mut inventory = world.get_mut::<Inventory>(stash).unwrap();
        inventory.add_stable(test_id("wooden_spear"), 1);
    }
    run_update_step(&mut app);
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let job = {
        let world = app.world_mut();
        world
            .query::<(Entity, &JobKind, &JobLifecycle, &JobSource)>()
            .iter(world)
            .find_map(|(entity, kind, lifecycle, source)| {
                (*kind == JobKind::Hunt
                    && *lifecycle == JobLifecycle::Open
                    && *source == JobSource(JobEndpoint::Entity(prey)))
                .then_some(entity)
            })
            .expect("legacy omniscient setup should materialize an open hunt job")
    };

    crate::gameplay::world::testing::exploration::set_currently_visible_cells_for_tests(
        app.world_mut(),
        [],
    );
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(
        app.world().get::<JobLifecycle>(job),
        Some(&JobLifecycle::Cancelled)
    );
}

#[test]
fn wolves_do_not_create_settlement_hunt_jobs() {
    let (mut app, settlement, _citizen, stash, prey) = hunting_job_test_app();

    {
        let world = app.world_mut();
        world
            .entity_mut(prey)
            .insert(WildlifeSpeciesId::from_authored_key("wolf"));
        let mut unlocks = world.get_mut::<SettlementUnlockState>(settlement).unwrap();
        assert!(apply_unlock(&mut unlocks, PRIMITIVE_CRAFTING));
        assert!(apply_unlock(&mut unlocks, HUNTING));
        let mut inventory = world.get_mut::<Inventory>(stash).unwrap();
        inventory.add_stable(test_id("wooden_spear"), 1);
    }
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let hunt_jobs = {
        let world = app.world_mut();
        world
            .query::<(&JobKind, &JobSource)>()
            .iter(world)
            .filter(|(kind, source)| {
                **kind == JobKind::Hunt && **source == JobSource(JobEndpoint::Entity(prey))
            })
            .count()
    };

    assert_eq!(hunt_jobs, 0);
}
