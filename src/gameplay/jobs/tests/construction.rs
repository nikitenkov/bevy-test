use super::*;

fn construction_site_job_snapshots(app: &mut App, site: Entity) -> Vec<TestingJobSnapshot> {
    collect_site_job_snapshots(app.world_mut(), site)
}

#[test]
fn construction_work_jobs_wait_for_fixed_owned_refresh_after_supply_changes() {
    let mut app = bootstrapped_gameplay_app();

    {
        let world = app.world_mut();
        let site = world
            .query_filtered::<Entity, With<ConstructionSite>>()
            .single(world)
            .unwrap();
        let mut inventory = world.get_mut::<Inventory>(site).unwrap();
        inventory.add_stable(test_id("sticks"), 12);
        inventory.add_stable(test_id("stone"), 8);
    }

    run_update_step(&mut app);

    {
        let world = app.world_mut();
        let work_jobs = world
            .query::<(&JobKind, &JobLifecycle)>()
            .iter(world)
            .filter(|(kind, lifecycle)| {
                **kind == JobKind::ConstructionWork
                    && matches!(**lifecycle, JobLifecycle::Open | JobLifecycle::Claimed)
            })
            .count();
        assert_eq!(work_jobs, 0);
    }

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let world = app.world_mut();
    let work_jobs = world
        .query::<(&JobKind, &JobLifecycle)>()
        .iter(world)
        .filter(|(kind, lifecycle)| {
            **kind == JobKind::ConstructionWork
                && matches!(**lifecycle, JobLifecycle::Open | JobLifecycle::Claimed)
        })
        .count();
    assert_eq!(work_jobs, 1);
}

#[test]
fn promoted_building_blocks_lingering_construction_jobs_with_invalid_state() {
    let mut app = bootstrapped_gameplay_app();
    let (settlement, site, building) = {
        let world = app.world_mut();
        let site = world
            .query_filtered::<Entity, With<ConstructionSite>>()
            .single(world)
            .unwrap();
        let settlement = world
            .get::<BelongsToSettlement>(site)
            .expect("construction site should belong to a settlement")
            .settlement();
        let building = world
            .get::<ConstructionTarget>(site)
            .expect("construction site should expose a target")
            .0
            .clone();
        (settlement, site, building)
    };

    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Build Campfire", settlement),
            PlannerManagedJob,
            JobKind::ConstructionWork,
            JobLifecycle::Blocked,
            JobSource(JobEndpoint::Entity(site)),
            JobDestination(JobEndpoint::None),
            JobWorkAmount(5),
            JobSlotIndex(0),
            JobPriorityInputs::new(JobKind::ConstructionWork.work_category(), 1, 5),
        ))
        .id();

    app.world_mut()
        .write_message(crate::gameplay::construction::BuildingPromoted {
            entity: site,
            building,
        });

    run_work_planning_jobs_runtime(app.world_mut());

    assert_eq!(
        app.world().get::<JobLifecycle>(job),
        Some(&JobLifecycle::Blocked)
    );
}

#[test]
fn construction_supply_jobs_spawn_from_public_storage_and_site_demand() {
    let mut app = bootstrapped_gameplay_app();
    run_jobs_update(&mut app);

    let world = app.world_mut();
    let mut query = world.query::<(
        &JobKind,
        &JobLifecycle,
        &JobSource,
        &JobDestination,
        &JobResourceAmount,
        &JobPriorityInputs,
    )>();
    let jobs: Vec<_> = query
        .iter(world)
        .filter(|(kind, lifecycle, _, _, _, _)| {
            **kind == JobKind::HaulToConstruction && **lifecycle == JobLifecycle::Open
        })
        .map(
            |(kind, lifecycle, source, destination, resource_amount, priority_inputs)| {
                (
                    *kind,
                    *lifecycle,
                    *source,
                    *destination,
                    *resource_amount,
                    *priority_inputs,
                )
            },
        )
        .collect();

    assert_eq!(jobs.len(), 1);
    assert!(jobs.iter().all(
        |(_kind, _lifecycle, source, destination, _amount, priority)| {
            *source == JobSource(JobEndpoint::AnyPublicStorage)
                && matches!(destination.0, JobEndpoint::Entity(_))
                && priority.work_category == WorkCategory::Construction
        }
    ));
    assert!(jobs.iter().any(
        |(_kind, _lifecycle, _source, _destination, amount, priority)| {
            amount.resource == test_id("sticks")
                && amount.amount == 12
                && priority.target_deficit == 12
        }
    ));
}

#[test]
fn construction_supply_jobs_block_when_public_stock_is_missing_and_reopen_when_stock_returns() {
    let mut app = bootstrapped_gameplay_app();
    let site = {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<ConstructionSite>>()
            .single(world)
            .unwrap()
    };
    run_jobs_update(&mut app);

    let blocked_job = construction_site_job_snapshots(&mut app, site)
        .into_iter()
        .find(|job| {
            job.kind == JobKind::HaulToConstruction
                && job.is_blocked()
                && job.destination == JobEndpoint::Entity(site)
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("stone"),
                        amount: 8,
                    })
                && job.blocker()
                    == Some(JobBlocker::SourceDepleted {
                        source: JobEndpoint::AnyPublicStorage,
                    })
        })
        .expect("construction supply jobs should stay blocked while public stock is empty");
    assert_eq!(
        blocked_job.blocker_wakeups,
        Some(JobBlockerWakeups::for_blocker(JobBlocker::SourceDepleted {
            source: JobEndpoint::AnyPublicStorage,
        }))
    );

    {
        let world = app.world_mut();
        let stash = world
            .query_filtered::<Entity, With<PublicStorageCapacity>>()
            .single(world)
            .unwrap();
        let mut inventory = world
            .get_mut::<Inventory>(stash)
            .expect("public storage should expose inventory");
        inventory.add_stable(test_id("stone"), 8);
    }

    run_jobs_update(&mut app);

    let reopened_job = construction_site_job_snapshots(&mut app, site)
        .into_iter()
        .find(|job| {
            job.reopened_from(&blocked_job)
                && job.kind == JobKind::HaulToConstruction
                && job.destination == JobEndpoint::Entity(site)
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("stone"),
                        amount: 8,
                    })
        })
        .expect("construction supply jobs should reopen when stock returns");
    assert!(matches!(
        reopened_job.lifecycle,
        JobLifecycle::Open | JobLifecycle::Claimed
    ));
}

#[test]
fn construction_supply_jobs_block_when_site_capacity_is_reserved_and_reopen_when_reservation_clears()
 {
    let mut app = bootstrapped_gameplay_app();
    let (settlement, site) = {
        let world = app.world_mut();
        let site = world
            .query_filtered::<Entity, With<ConstructionSite>>()
            .single(world)
            .unwrap();
        let settlement = world
            .get::<BelongsToSettlement>(site)
            .expect("construction site should belong to a settlement")
            .settlement();
        (settlement, site)
    };
    let reservation = app
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            Reservation {
                resource: test_id("sticks"),
                amount: 12,
                kind: ReservationKind::Destination,
                purpose: reservation_purposes::CONSTRUCTION_DEMAND,
            },
            ReservationState::Active,
            ReservesTarget(site),
        ))
        .id();

    run_jobs_update(&mut app);

    let blocked_jobs = {
        let world = app.world_mut();
        world
            .query::<(
                &JobKind,
                &JobLifecycle,
                Option<&JobBlockedBy>,
                &JobDestination,
                &JobResourceAmount,
            )>()
            .iter(world)
            .filter(|(kind, lifecycle, blocker, destination, amount)| {
                **kind == JobKind::HaulToConstruction
                    && **lifecycle == JobLifecycle::Blocked
                    && *blocker
                        == Some(&JobBlockedBy(JobBlocker::DestinationFull {
                            destination: JobEndpoint::Entity(site),
                        }))
                    && **destination == JobDestination(JobEndpoint::Entity(site))
                    && **amount
                        == JobResourceAmount {
                            resource: test_id("sticks"),
                            amount: 12,
                        }
            })
            .count()
    };
    assert_eq!(blocked_jobs, 1);

    app.world_mut().entity_mut(reservation).despawn();
    run_jobs_update(&mut app);

    let open_jobs = {
        let world = app.world_mut();
        world
            .query::<(&JobKind, &JobLifecycle, &JobDestination, &JobResourceAmount)>()
            .iter(world)
            .filter(|(kind, lifecycle, destination, amount)| {
                **kind == JobKind::HaulToConstruction
                    && **lifecycle == JobLifecycle::Open
                    && **destination == JobDestination(JobEndpoint::Entity(site))
                    && **amount
                        == JobResourceAmount {
                            resource: test_id("sticks"),
                            amount: 12,
                        }
            })
            .count()
    };
    assert_eq!(open_jobs, 1);
}

#[test]
fn construction_supply_jobs_cancel_once_materials_are_delivered() {
    let mut app = bootstrapped_gameplay_app();
    run_jobs_update(&mut app);

    {
        let world = app.world_mut();
        let site = world
            .query_filtered::<Entity, With<ConstructionSite>>()
            .single(world)
            .unwrap();
        let mut site_entity = world.entity_mut(site);
        let mut inventory = site_entity.get_mut::<Inventory>().unwrap();
        inventory.add_stable(test_id("sticks"), 12);
        inventory.add_stable(test_id("stone"), 8);
    }

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let cancelled_jobs = world
        .query::<(&JobKind, &JobLifecycle)>()
        .iter(world)
        .filter(|(kind, lifecycle)| {
            **kind == JobKind::HaulToConstruction && **lifecycle == JobLifecycle::Cancelled
        })
        .count();

    assert_eq!(cancelled_jobs, 2);
}

#[test]
fn construction_work_jobs_track_supply_state_and_available_builder_slots() {
    let mut app = bootstrapped_gameplay_app();
    run_jobs_update(&mut app);

    let site = {
        let world = app.world_mut();
        let site = world
            .query_filtered::<Entity, With<ConstructionSite>>()
            .single(world)
            .unwrap();
        let mut site_entity = world.entity_mut(site);
        let mut inventory = site_entity.get_mut::<Inventory>().unwrap();
        inventory.add_stable(test_id("sticks"), 12);
        inventory.add_stable(test_id("stone"), 8);
        site
    };

    run_jobs_update(&mut app);
    run_jobs_update(&mut app);

    {
        let world = app.world_mut();
        let jobs: Vec<_> = world
            .query::<(
                &JobKind,
                &JobLifecycle,
                &JobSource,
                &JobDestination,
                &JobWorkAmount,
                &JobSlotIndex,
                &JobPriorityInputs,
            )>()
            .iter(world)
            .filter(|(kind, lifecycle, _, _, _, _, _)| {
                **kind == JobKind::ConstructionWork
                    && matches!(**lifecycle, JobLifecycle::Open | JobLifecycle::Claimed)
            })
            .map(
                |(kind, lifecycle, source, destination, work_amount, slot, priority)| {
                    (
                        *kind,
                        *lifecycle,
                        *source,
                        *destination,
                        *work_amount,
                        *slot,
                        *priority,
                    )
                },
            )
            .collect();

        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].2, JobSource(JobEndpoint::Entity(site)));
        assert_eq!(jobs[0].3, JobDestination(JobEndpoint::None));
        assert_eq!(jobs[0].4, JobWorkAmount(35));
        assert_eq!(jobs[0].5, JobSlotIndex(0));
        assert_eq!(jobs[0].6.work_category, WorkCategory::Construction);
        assert_eq!(jobs[0].6.target_deficit, 35);
    }

    {
        let world = app.world_mut();
        let mut site_entity = world.entity_mut(site);
        site_entity.insert(ActiveBuilders(1));
    }

    run_jobs_update(&mut app);
    run_jobs_update(&mut app);

    let world = app.world_mut();
    let open_jobs = world
        .query::<(&JobKind, &JobLifecycle)>()
        .iter(world)
        .filter(|(kind, lifecycle)| {
            **kind == JobKind::ConstructionWork && **lifecycle == JobLifecycle::Open
        })
        .count();
    let claimed_jobs = world
        .query::<(&JobKind, &JobLifecycle)>()
        .iter(world)
        .filter(|(kind, lifecycle)| {
            **kind == JobKind::ConstructionWork && **lifecycle == JobLifecycle::Claimed
        })
        .count();
    let cancelled_jobs = world
        .query::<(&JobKind, &JobLifecycle)>()
        .iter(world)
        .filter(|(kind, lifecycle)| {
            **kind == JobKind::ConstructionWork && **lifecycle == JobLifecycle::Cancelled
        })
        .count();
    let blocked_jobs = world
        .query::<(&JobKind, &JobLifecycle, Option<&JobBlockedBy>)>()
        .iter(world)
        .filter(|(kind, lifecycle, blocker)| {
            **kind == JobKind::ConstructionWork
                && **lifecycle == JobLifecycle::Blocked
                && *blocker
                    == Some(&JobBlockedBy(JobBlocker::ConstructionSiteInvalid {
                        site,
                        reason: ConstructionSiteJobBlocker::NoBuilderCapacity,
                    }))
        })
        .count();

    assert_eq!(open_jobs, 0);
    assert_eq!(cancelled_jobs, 0);
    assert_eq!(claimed_jobs + blocked_jobs, 1);
}

#[test]
fn construction_work_jobs_block_until_materials_are_supplied() {
    let mut app = bootstrapped_gameplay_app();
    let site = {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<ConstructionSite>>()
            .single(world)
            .unwrap()
    };

    run_jobs_update(&mut app);

    let blocked_job = construction_site_job_snapshots(&mut app, site)
        .into_iter()
        .find(|job| {
            job.kind == JobKind::ConstructionWork
                && job.is_blocked()
                && job.source == JobEndpoint::Entity(site)
                && job.blocker()
                    == Some(JobBlocker::ConstructionSiteInvalid {
                        site,
                        reason: ConstructionSiteJobBlocker::MissingMaterials,
                    })
        })
        .expect("construction work jobs should stay blocked until materials are supplied");
    assert_eq!(
        blocked_job.blocker_wakeups,
        Some(JobBlockerWakeups::for_blocker(
            JobBlocker::ConstructionSiteInvalid {
                site,
                reason: ConstructionSiteJobBlocker::MissingMaterials,
            }
        ))
    );

    {
        let world = app.world_mut();
        let mut inventory = world
            .get_mut::<Inventory>(site)
            .expect("construction site should expose inventory");
        inventory.add_stable(test_id("sticks"), 12);
        inventory.add_stable(test_id("stone"), 8);
    }

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));
    run_jobs_update(&mut app);

    let reopened_job = construction_site_job_snapshots(&mut app, site)
        .into_iter()
        .find(|job| {
            job.reopened_from(&blocked_job)
                && job.kind == JobKind::ConstructionWork
                && job.source == JobEndpoint::Entity(site)
        })
        .expect("construction work jobs should reopen when site materials arrive");
    assert!(matches!(
        reopened_job.lifecycle,
        JobLifecycle::Open | JobLifecycle::Claimed
    ));
}

#[test]
fn construction_supply_jobs_converge_across_material_oscillation() {
    let mut app = bootstrapped_gameplay_app();

    let site = {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<ConstructionSite>>()
            .single(world)
            .unwrap()
    };

    {
        let world = app.world_mut();
        let mut inventory = world
            .get_mut::<Inventory>(site)
            .expect("construction site should expose inventory");
        inventory.add_stable(test_id("sticks"), 12);
        inventory.add_stable(test_id("stone"), 8);
    }

    run_jobs_update(&mut app);

    let open_stick_jobs = {
        let world = app.world_mut();
        world
            .query::<(&JobKind, &JobLifecycle, &JobDestination, &JobResourceAmount)>()
            .iter(world)
            .filter(|(kind, lifecycle, _destination, amount)| {
                **kind == JobKind::HaulToConstruction
                    && **lifecycle == JobLifecycle::Open
                    && amount.resource == test_id("sticks")
            })
            .count()
    };
    assert_eq!(open_stick_jobs, 0);

    {
        let world = app.world_mut();
        let mut inventory = world
            .get_mut::<Inventory>(site)
            .expect("construction site should expose inventory");
        let _ = inventory.remove(test_id("sticks"), 12);
    }

    run_jobs_update(&mut app);

    let open_stick_jobs = {
        let world = app.world_mut();
        world
            .query::<(&JobKind, &JobLifecycle, &JobDestination, &JobResourceAmount)>()
            .iter(world)
            .filter(|(kind, lifecycle, destination, amount)| {
                **kind == JobKind::HaulToConstruction
                    && **lifecycle == JobLifecycle::Open
                    && **destination == JobDestination(JobEndpoint::Entity(site))
                    && **amount
                        == JobResourceAmount {
                            resource: test_id("sticks"),
                            amount: 12,
                        }
            })
            .count()
    };
    assert_eq!(open_stick_jobs, 1);

    {
        let world = app.world_mut();
        let mut inventory = world
            .get_mut::<Inventory>(site)
            .expect("construction site should expose inventory");
        inventory.add_stable(test_id("sticks"), 12);
    }

    run_jobs_update(&mut app);

    let open_stick_jobs = {
        let world = app.world_mut();
        world
            .query::<(&JobKind, &JobLifecycle, &JobResourceAmount)>()
            .iter(world)
            .filter(|(kind, lifecycle, amount)| {
                **kind == JobKind::HaulToConstruction
                    && **lifecycle == JobLifecycle::Open
                    && amount.resource == test_id("sticks")
            })
            .count()
    };
    assert_eq!(open_stick_jobs, 0);
}
