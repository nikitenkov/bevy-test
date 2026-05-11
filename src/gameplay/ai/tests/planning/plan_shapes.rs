use super::*;

fn workstation_output_inventory_mut(world: &mut World, workstation: Entity) -> Mut<'_, Inventory> {
    let output = crate::gameplay::construction::workstation_buffer_entities(&*world, workstation)
        .expect("workstation should expose buffer entities")
        .output();
    world.get_mut::<Inventory>(output).unwrap()
}

#[test]
fn harvest_plan_deposits_to_nearest_construction_site_when_closer_than_storage() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(50), "Direct"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Ari", GridPosition::new(0, 1));
    // Construction site is close; public storage is far.
    let site = spawn_construction_site_with_inventory(
        &mut app,
        settlement,
        "Campfire Site",
        GridPosition::new(2, 1),
        building_kind("campfire"),
        0,
    );
    spawn_public_stash(&mut app, settlement, GridPosition::new(8, 1), 4);
    let node = spawn_resource_node_with_facets(
        &mut app,
        "Stick Scrub",
        GridPosition::new(1, 1),
        node_kinds::STICK_SCRUB,
        &[HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("sticks"), 5),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        }],
    );
    let job = spawn_claimed_harvest_job(
        &mut app,
        settlement,
        "Harvest",
        node,
        citizen,
        test_id("sticks"),
        1,
    );

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };
    let plan = materialize_plan(&mut app, citizen, plan);

    let has_construction_deposit = plan.steps().iter().any(|step| {
        step == &ActivityPrimitive::instant(DepositToConstruction {
            site,
            resource: test_id("sticks"),
            amount: 1,
        })
    });
    assert!(
        has_construction_deposit,
        "harvest plan should deposit to nearby construction site, got steps: {:?}",
        plan.steps()
    );
    // Verify the construction demand reservation was created.
    let reservations = plan.reservations();
    let has_construction_reservation = reservations.iter().any(|r| {
        app.world()
            .get::<Reservation>(*r)
            .is_some_and(|reservation| {
                reservation.purpose == test_reservation_purpose("construction_demand")
            })
    });
    assert!(
        has_construction_reservation,
        "plan should hold a ConstructionDemand reservation"
    );
}

#[test]
fn harvest_plan_prefers_nearer_storage_over_distant_construction_site() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(51), "Nearby"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Bri", GridPosition::new(0, 1));
    // Public storage is close; construction site is far.
    spawn_public_stash(&mut app, settlement, GridPosition::new(2, 1), 4);
    let _site = spawn_construction_site_with_inventory(
        &mut app,
        settlement,
        "Campfire Site",
        GridPosition::new(8, 1),
        building_kind("campfire"),
        0,
    );
    let node = spawn_resource_node_with_facets(
        &mut app,
        "Stick Scrub",
        GridPosition::new(1, 1),
        node_kinds::STICK_SCRUB,
        &[HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("sticks"), 5),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        }],
    );
    let job = spawn_claimed_harvest_job(
        &mut app,
        settlement,
        "Harvest",
        node,
        citizen,
        test_id("sticks"),
        1,
    );

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    let has_public_storage_deposit = plan.steps().iter().any(|step| {
        step.as_instant::<DepositToPublicStorage>()
            .is_some_and(|i| i.resource == test_id("sticks") && i.amount == 1)
    });
    assert!(
        has_public_storage_deposit,
        "harvest plan should prefer nearer public storage, got steps: {:?}",
        plan.steps()
    );
}

#[test]
fn harvest_delivery_actionability_for_construction_sink_uses_pinned_site_over_near_storage() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(5110), "Pinned"))
        .id();
    let storage = spawn_public_stash(&mut app, settlement, GridPosition::new(2, 1), 4);
    let site = spawn_construction_site_with_inventory(
        &mut app,
        settlement,
        "Campfire Site",
        GridPosition::new(8, 1),
        building_kind("campfire"),
        0,
    );

    let target = {
        let world = app.world_mut();
        let mut system_state =
            SystemState::<crate::gameplay::ai::queries::PlanningParams>::new(world);
        let planning = system_state.get(world);
        crate::gameplay::jobs::harvest_actionability::resolve_harvest_delivery_actionability_for_sink(
            &planning.inventory,
            &planning.construction,
            &planning.reservations,
            &planning.spatial,
            settlement,
            Some(GridPosition::new(0, 1)),
            test_id("sticks"),
            1,
            crate::gameplay::jobs::ResourceSink::Construction { site },
        )
        .expect("construction-scoped harvest delivery should resolve to the pinned site")
    };

    assert_eq!(target.entity, site);
    assert_eq!(
        target.class,
        crate::gameplay::ai::reservations::DeliveryTargetClass::ConstructionSite
    );
    assert_ne!(
        target.entity, storage,
        "construction-scoped harvest delivery should not choose nearer public storage"
    );
}

#[test]
fn harvest_plan_honors_explicit_construction_sink_even_when_storage_is_closer() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(5111), "PinnedPlan"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Cai", GridPosition::new(0, 1));
    spawn_public_stash(&mut app, settlement, GridPosition::new(2, 1), 4);
    let site = spawn_construction_site_with_inventory(
        &mut app,
        settlement,
        "Campfire Site",
        GridPosition::new(8, 1),
        building_kind("campfire"),
        0,
    );
    let node = spawn_resource_node_with_facets(
        &mut app,
        "Stick Scrub",
        GridPosition::new(1, 1),
        node_kinds::STICK_SCRUB,
        &[HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("sticks"), 5),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        }],
    );
    let job = spawn_claimed_harvest_job_with_sink(
        &mut app,
        settlement,
        "Harvest",
        node,
        citizen,
        test_id("sticks"),
        1,
        ResourceSink::Construction { site },
    );
    assert_eq!(
        app.world().entity(job).get::<JobDestination>(),
        Some(&JobDestination(JobEndpoint::AnyPublicStorage)),
        "claim-time harvest routing should come from the persisted sink, not the legacy destination"
    );

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    let deposits_to_site = plan.steps().iter().any(|step| {
        step.as_instant::<DepositToConstruction>()
            .is_some_and(|i| i.site == site && i.resource == test_id("sticks") && i.amount == 1)
    });
    let deposits_to_storage = plan
        .steps()
        .iter()
        .any(|step| step.as_instant::<DepositToPublicStorage>().is_some());

    assert!(
        deposits_to_site,
        "construction-scoped harvest jobs should keep their pinned site identity even when storage is closer, got steps: {:?}",
        plan.steps()
    );
    assert!(
        !deposits_to_storage,
        "explicit construction harvest jobs should not fall back to generic public-storage routing, got steps: {:?}",
        plan.steps()
    );
}

#[test]
fn generated_construction_harvest_job_keeps_site_sink_into_claimed_plan() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(5112),
            "GeneratedPinnedHarvest",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Dax", GridPosition::new(0, 1));
    let storage = spawn_public_stash(&mut app, settlement, GridPosition::new(2, 1), 0);
    app.world_mut()
        .entity_mut(storage)
        .insert(PublicStorageCapacity(32));
    let site = spawn_construction_site_with_inventory(
        &mut app,
        settlement,
        "Campfire Site",
        GridPosition::new(8, 1),
        building_kind("campfire"),
        0,
    );
    let _node = spawn_resource_node_with_facets(
        &mut app,
        "Stick Scrub",
        GridPosition::new(1, 1),
        node_kinds::STICK_SCRUB,
        &[HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("sticks"), 5),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        }],
    );
    {
        let mut targets = app
            .world_mut()
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement should expose resource targets");
        targets.set(test_id("sticks"), 0);
        targets.set_reserve_days(0);
    }

    crate::gameplay::jobs::seed_bootstrapped_job_planning_runtime(app.world_mut());

    let (job, harvest_amount) = {
        let world = app.world_mut();
        let mut query = world.query::<(
            Entity,
            &JobKind,
            &JobLifecycle,
            &JobDestination,
            &JobResourceAmount,
            Option<&JobHarvestDeliverySink>,
        )>();
        let jobs = query
            .iter(world)
            .filter_map(|(entity, kind, lifecycle, destination, amount, sink)| {
                (*kind == JobKind::Harvest
                    && *lifecycle == JobLifecycle::Open
                    && amount.resource == test_id("sticks")
                    && sink == Some(&JobHarvestDeliverySink(ResourceSink::Construction { site })))
                .then_some((entity, *destination, *amount))
            })
            .collect::<Vec<_>>();

        assert_eq!(
            jobs.len(),
            1,
            "construction demand should generate exactly one construction-scoped sticks harvest job"
        );
        let (job, destination, amount) = jobs[0];
        assert_eq!(
            destination,
            JobDestination(JobEndpoint::AnyPublicStorage),
            "open harvest jobs should keep the legacy destination surface while the payload carries the real sink"
        );
        assert!(
            amount.amount > 0,
            "generated construction-scoped harvest job should carry a positive amount"
        );
        (job, amount.amount)
    };

    app.world_mut()
        .entity_mut(job)
        .insert((JobLifecycle::Claimed, ClaimedByWorker(citizen)));
    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job)
            .expect("generated construction-scoped harvest job should build a claimed plan")
    };
    let plan = materialize_plan(&mut app, citizen, plan);

    let deposits_to_site = plan.steps().iter().any(|step| {
        step.as_instant::<DepositToConstruction>().is_some_and(|i| {
            i.site == site && i.resource == test_id("sticks") && i.amount == harvest_amount
        })
    });
    let deposits_to_storage = plan.steps().iter().any(|step| {
        step.as_instant::<DepositToPublicStorage>()
            .is_some_and(|i| i.resource == test_id("sticks"))
    });
    assert!(
        deposits_to_site,
        "generated construction-scoped harvest job should deliver to its requesting site, got steps: {:?}",
        plan.steps()
    );
    assert!(
        !deposits_to_storage,
        "generated construction-scoped harvest job should not deliver harvested sticks to nearer public storage, got steps: {:?}",
        plan.steps()
    );
    assert!(
        plan.reservations().iter().any(|reservation| {
            app.world()
                .get::<Reservation>(*reservation)
                .is_some_and(|reservation| {
                    reservation.resource == test_id("sticks")
                        && reservation.amount == harvest_amount
                        && reservation.kind == ReservationKind::Destination
                        && reservation.purpose == test_reservation_purpose("construction_demand")
                })
        }),
        "claimed plan should reserve the construction demand that caused the generated harvest job"
    );
}

#[derive(Debug, Clone, Copy)]
struct ConstructionHarvestJobRow {
    entity: Entity,
    lifecycle: JobLifecycle,
    destination: JobDestination,
    amount: JobResourceAmount,
}

fn construction_harvest_invalidation_test_app(
    reserve_days: u32,
    node_stock: u32,
) -> (App, Entity, Entity, Entity) {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(5113 + u64::from(reserve_days)),
            "ConstructionHarvestInvalidation",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Ivo", GridPosition::new(0, 1));
    let storage = spawn_public_stash(&mut app, settlement, GridPosition::new(2, 1), 0);
    app.world_mut()
        .entity_mut(storage)
        .insert(PublicStorageCapacity(64));
    let site = spawn_construction_site_with_inventory(
        &mut app,
        settlement,
        "Campfire Site",
        GridPosition::new(8, 1),
        building_kind("campfire"),
        0,
    );
    let _node = spawn_resource_node_with_facets(
        &mut app,
        "Stick Scrub",
        GridPosition::new(1, 1),
        node_kinds::STICK_SCRUB,
        &[HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("sticks"), node_stock),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        }],
    );
    {
        let mut targets = app
            .world_mut()
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement should expose resource targets");
        targets.set(test_id("sticks"), 0);
        targets.set_reserve_days(reserve_days);
    }

    (app, settlement, citizen, site)
}

fn construction_stick_harvest_jobs_for_site(
    app: &mut App,
    site: Entity,
) -> Vec<ConstructionHarvestJobRow> {
    let world = app.world_mut();
    let mut query = world.query::<(
        Entity,
        &JobKind,
        &JobLifecycle,
        &JobDestination,
        &JobResourceAmount,
        Option<&JobHarvestDeliverySink>,
    )>();
    query
        .iter(world)
        .filter_map(|(entity, kind, lifecycle, destination, amount, sink)| {
            (*kind == JobKind::Harvest
                && amount.resource == test_id("sticks")
                && sink == Some(&JobHarvestDeliverySink(ResourceSink::Construction { site })))
            .then_some(ConstructionHarvestJobRow {
                entity,
                lifecycle: *lifecycle,
                destination: *destination,
                amount: *amount,
            })
        })
        .collect()
}

fn single_open_construction_stick_harvest_job(
    app: &mut App,
    site: Entity,
) -> (Entity, JobResourceAmount) {
    let rows = construction_stick_harvest_jobs_for_site(app, site);
    let open_rows = rows
        .iter()
        .filter(|row| row.lifecycle == JobLifecycle::Open)
        .collect::<Vec<_>>();
    assert_eq!(
        open_rows.len(),
        1,
        "expected exactly one open construction-scoped sticks harvest job, got {rows:?}"
    );
    assert_eq!(
        open_rows[0].destination,
        JobDestination(JobEndpoint::AnyPublicStorage),
        "construction-scoped harvest jobs should keep the legacy destination surface"
    );
    assert!(
        open_rows[0].amount.amount > 0,
        "construction-scoped harvest job should have a positive amount"
    );
    (open_rows[0].entity, open_rows[0].amount)
}

#[test]
fn construction_harvest_claim_reservation_prevents_duplicate_replacement_job() {
    let (mut app, _settlement, citizen, site) = construction_harvest_invalidation_test_app(1, 64);
    crate::gameplay::jobs::seed_bootstrapped_job_planning_runtime(app.world_mut());
    let (job, amount) = single_open_construction_stick_harvest_job(&mut app, site);

    app.world_mut()
        .entity_mut(job)
        .insert((JobLifecycle::Claimed, ClaimedByWorker(citizen)));
    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job)
            .expect("construction-scoped harvest job should build a claimed plan")
    };
    let plan = materialize_plan(&mut app, citizen, plan);
    assert!(
        plan.reservations().iter().any(|reservation| {
            app.world()
                .get::<Reservation>(*reservation)
                .is_some_and(|reservation| {
                    reservation.resource == test_id("sticks")
                        && reservation.amount == amount.amount
                        && reservation.kind == ReservationKind::Destination
                        && reservation.purpose == test_reservation_purpose("construction_demand")
                })
        }),
        "claimed harvest plan should reserve the construction material demand"
    );

    crate::gameplay::jobs::seed_bootstrapped_job_planning_runtime(app.world_mut());

    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Claimed),
        "construction-scoped harvest claims should not be cancelled by public-stock reserve cleanup"
    );
    let rows = construction_stick_harvest_jobs_for_site(&mut app, site);
    assert!(
        rows.iter()
            .all(|row| row.entity == job || row.lifecycle != JobLifecycle::Open),
        "active construction-demand reservation should prevent duplicate open replacement harvest jobs: {rows:?}"
    );
}

#[test]
fn open_construction_harvest_job_cancels_when_site_becomes_supplied() {
    let (mut app, _settlement, _citizen, site) = construction_harvest_invalidation_test_app(0, 64);
    crate::gameplay::jobs::seed_bootstrapped_job_planning_runtime(app.world_mut());
    let (job, _amount) = single_open_construction_stick_harvest_job(&mut app, site);

    app.world_mut()
        .get_mut::<Inventory>(site)
        .expect("construction site should expose inventory")
        .add_stable(test_id("sticks"), 64);
    crate::gameplay::jobs::seed_bootstrapped_job_planning_runtime(app.world_mut());

    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Cancelled),
        "open construction-scoped harvest jobs should cancel once supplied materials remove the demand"
    );
    let rows = construction_stick_harvest_jobs_for_site(&mut app, site);
    assert!(
        rows.iter().all(
            |row| row.lifecycle != JobLifecycle::Open && row.lifecycle != JobLifecycle::Claimed
        ),
        "supplied construction materials should leave no active construction-scoped harvest jobs: {rows:?}"
    );
}

#[test]
fn harvest_plan_currently_routes_raw_fish_to_closer_public_storage_over_farther_campfire_input() {
    let navigation = NavigationGrid::new(UVec2::new(12, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(510),
            "CampfireRoutingGap",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Bex", GridPosition::new(0, 1));
    let stash = spawn_public_tool_stash(
        &mut app,
        settlement,
        "Shared Stash",
        GridPosition::new(1, 1),
        1,
    );
    let campfire = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("campfire")),
            GridPosition::new(8, 1),
        ))
        .id();
    run_update_step(&mut app);
    let node = spawn_fishing_node(&mut app, "Fishing Spot", GridPosition::new(3, 1), 1, 12, 6);
    let job = spawn_claimed_harvest_job(
        &mut app,
        settlement,
        "Catch fish",
        node,
        citizen,
        test_id("raw_fish"),
        1,
    );

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    let deposits_raw_fish_to_storage = plan.steps().iter().any(|step| {
        step.as_instant::<DepositToPublicStorage>()
            .is_some_and(|i| i.destination == stash && i.resource == test_id("raw_fish"))
    });
    let deposits_to_campfire = plan.steps().iter().any(|step| {
        step.as_instant::<DepositToWorkstationInput>()
            .is_some_and(|i| i.workstation == campfire && i.resource == test_id("raw_fish"))
    });

    assert!(
        deposits_raw_fish_to_storage,
        "requester-scoped raw-fish harvest currently routes through public storage when the campfire input is farther; future requester-first fixes in src/gameplay/ai/queries/mod.rs and src/gameplay/ai/planning/citizen/jobs/gathering.rs should flip this, got steps: {:?}",
        plan.steps()
    );
    assert!(
        !deposits_to_campfire,
        "current routing should still expose the campfire-input regression until requester intent survives harvest planning, got steps: {:?}",
        plan.steps()
    );
}

#[test]
fn harvest_plan_prefers_awaiting_drying_slot_over_closer_public_storage() {
    let navigation = NavigationGrid::new(UVec2::new(12, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(511),
            "DryingDemandPriority",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Cora", GridPosition::new(0, 1));
    let stash = spawn_public_tool_stash(
        &mut app,
        settlement,
        "Shared Stash",
        GridPosition::new(1, 1),
        1,
    );
    let node = spawn_fishing_node(&mut app, "Fishing Spot", GridPosition::new(3, 1), 1, 12, 6);
    let drying_rack = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("drying_rack")),
            GridPosition::new(8, 1),
            crate::gameplay::construction::components::WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 3,
                input_buffer_capacity: 6,
                output_buffer_capacity: 4,
            },
        ))
        .id();
    let passive_process =
        crate::gameplay::construction::workstation::UnattendedRecipeProcess::from_duration(
            crate::gameplay::crafting::DRY_FISH,
            GameTimeDuration::from_hours(12),
            vec![ResourceAmount::new(test_id("dried_fish"), 1)],
        );
    let ready_to_unload_process =
        crate::gameplay::construction::workstation::UnattendedRecipeProcess::from_duration(
            crate::gameplay::crafting::DRY_FISH,
            GameTimeDuration::from_hours(12),
            vec![ResourceAmount::new(test_id("dried_fish"), 1)],
        );
    let (_, workbenches) = crate::gameplay::construction::install_workstation_storage_entities(
        app.world_mut(),
        drying_rack,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::default(),
        [
            crate::gameplay::construction::workstation::WorkstationWorkbenchState {
                lifecycle:
                    crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::AwaitingInputs,
                assignment: Some(
                    crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                        recipe: crate::gameplay::crafting::DRY_FISH,
                    },
                ),
                inventory: Inventory::default(),
                unattended_process: None,
            },
            crate::gameplay::construction::workstation::WorkstationWorkbenchState {
                lifecycle:
                    crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::PassiveProcessing,
                assignment: Some(
                    crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                        recipe: crate::gameplay::crafting::DRY_FISH,
                    },
                ),
                inventory: {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("raw_fish"), 1);
                    inventory
                },
                unattended_process: Some(passive_process),
            },
            crate::gameplay::construction::workstation::WorkstationWorkbenchState {
                lifecycle:
                    crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::ReadyToUnload,
                assignment: Some(
                    crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                        recipe: crate::gameplay::crafting::DRY_FISH,
                    },
                ),
                inventory: {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("dried_fish"), 1);
                    inventory
                },
                unattended_process: Some(ready_to_unload_process),
            },
        ],
    );
    let awaiting_workbench = workbenches
        .as_slice()
        .first()
        .copied()
        .expect("fixture should create an awaiting drying slot");
    let job = spawn_claimed_harvest_job(
        &mut app,
        settlement,
        "Catch fish",
        node,
        citizen,
        test_id("raw_fish"),
        1,
    );

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    let deposits_to_workbench = plan.steps().iter().any(|step| {
        step.as_instant::<DepositToWorkstationInput>()
            .is_some_and(|i| {
                i.workstation == drying_rack
                    && i.input_target == awaiting_workbench
                    && i.resource == test_id("raw_fish")
                    && i.amount == 1
            })
    });
    let deposits_raw_fish_to_storage = plan.steps().iter().any(|step| {
        step.as_instant::<DepositToPublicStorage>()
            .is_some_and(|i| i.destination == stash && i.resource == test_id("raw_fish"))
    });

    assert!(
        deposits_to_workbench,
        "awaiting unattended drying demand should beat closer public storage, got steps: {:?}",
        plan.steps()
    );
    assert!(
        !deposits_raw_fish_to_storage,
        "raw fish should not fall back to public storage while an awaiting drying slot exists, got steps: {:?}",
        plan.steps()
    );
}

#[test]
fn harvest_plan_ignores_active_drying_slots_and_falls_back_to_public_storage() {
    let navigation = NavigationGrid::new(UVec2::new(12, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(512),
            "DryingActiveSlots",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Dara", GridPosition::new(0, 1));
    let stash = spawn_public_tool_stash(
        &mut app,
        settlement,
        "Shared Stash",
        GridPosition::new(1, 1),
        1,
    );
    let node = spawn_fishing_node(&mut app, "Fishing Spot", GridPosition::new(3, 1), 1, 12, 6);
    let drying_rack = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("drying_rack")),
            GridPosition::new(8, 1),
            crate::gameplay::construction::components::WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 3,
                input_buffer_capacity: 6,
                output_buffer_capacity: 4,
            },
        ))
        .id();
    let passive_process =
        crate::gameplay::construction::workstation::UnattendedRecipeProcess::from_duration(
            crate::gameplay::crafting::DRY_FISH,
            GameTimeDuration::from_hours(12),
            vec![ResourceAmount::new(test_id("dried_fish"), 1)],
        );
    let ready_to_unload_process =
        crate::gameplay::construction::workstation::UnattendedRecipeProcess::from_duration(
            crate::gameplay::crafting::DRY_FISH,
            GameTimeDuration::from_hours(12),
            vec![ResourceAmount::new(test_id("dried_fish"), 1)],
        );
    crate::gameplay::construction::install_workstation_storage_entities(
        app.world_mut(),
        drying_rack,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::default(),
        [
            crate::gameplay::construction::workstation::WorkstationWorkbenchState {
                lifecycle:
                    crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::Ready,
                assignment: Some(
                    crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                        recipe: crate::gameplay::crafting::DRY_FISH,
                    },
                ),
                inventory: {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("raw_fish"), 1);
                    inventory
                },
                unattended_process: None,
            },
            crate::gameplay::construction::workstation::WorkstationWorkbenchState {
                lifecycle:
                    crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::PassiveProcessing,
                assignment: Some(
                    crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                        recipe: crate::gameplay::crafting::DRY_FISH,
                    },
                ),
                inventory: {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("raw_fish"), 1);
                    inventory
                },
                unattended_process: Some(passive_process),
            },
            crate::gameplay::construction::workstation::WorkstationWorkbenchState {
                lifecycle:
                    crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::ReadyToUnload,
                assignment: Some(
                    crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                        recipe: crate::gameplay::crafting::DRY_FISH,
                    },
                ),
                inventory: {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("dried_fish"), 1);
                    inventory
                },
                unattended_process: Some(ready_to_unload_process),
            },
        ],
    );
    let job = spawn_claimed_harvest_job(
        &mut app,
        settlement,
        "Catch fish",
        node,
        citizen,
        test_id("raw_fish"),
        1,
    );

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    let deposits_raw_fish_to_storage = plan.steps().iter().any(|step| {
        step.as_instant::<DepositToPublicStorage>()
            .is_some_and(|i| i.destination == stash && i.resource == test_id("raw_fish"))
    });
    let deposits_to_workstation = plan.steps().iter().any(|step| {
        step.as_instant::<DepositToWorkstationInput>()
            .is_some_and(|i| i.workstation == drying_rack && i.resource == test_id("raw_fish"))
    });

    assert!(
        deposits_raw_fish_to_storage,
        "active or completed drying slots should not create exact input targets, got steps: {:?}",
        plan.steps()
    );
    assert!(
        !deposits_to_workstation,
        "raw fish should not target drying workbench or station stock while all slots are active, got steps: {:?}",
        plan.steps()
    );
}

#[test]
fn harvest_plan_returns_tool_to_storage_when_output_goes_to_construction() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(52), "ToolReturn"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Cal", GridPosition::new(0, 1));
    // Storage hut near worker, construction site also near.
    let stash = spawn_public_tool_stash(
        &mut app,
        settlement,
        "Tool Stash",
        GridPosition::new(1, 1),
        1,
    );
    let _site = spawn_construction_site_with_inventory(
        &mut app,
        settlement,
        "Campfire Site",
        GridPosition::new(2, 1),
        building_kind("campfire"),
        0,
    );
    // Add sticks to stash so campfire has demand for Resource::Sticks via construction requirements.
    app.world_mut()
        .get_mut::<Inventory>(stash)
        .unwrap()
        .add_stable(test_id("sticks"), 4);
    let node = spawn_resource_node_with_facets(
        &mut app,
        "Fishing Spot",
        GridPosition::new(3, 1),
        node_kinds::FISHING_SPOT,
        &[HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("raw_fish"), 5),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: Some(HarvestWorkProfile::new(fixed_steps_duration(30)).with_tool(
                HarvestToolProfile::new(test_id("wooden_harpoon"), false, fixed_steps_duration(12)),
            )),
        }],
    );
    let job = spawn_claimed_harvest_job(
        &mut app,
        settlement,
        "Fish",
        node,
        citizen,
        test_id("raw_fish"),
        1,
    );

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    // The fish should go to public storage (since campfire doesn't need Resource::RawFish).
    // The harpoon tool should also deposit to public storage.
    let deposit_steps: Vec<_> = plan
        .steps()
        .iter()
        .filter(|step| {
            step.is_instant::<DepositToPublicStorage>()
                || step.is_instant::<DepositToConstruction>()
        })
        .collect();
    assert!(
        deposit_steps.len() >= 2,
        "should have deposits for fish and tool, got: {:?}",
        deposit_steps
    );
    let has_tool_deposit = deposit_steps.iter().any(|step| {
        step.as_instant::<DepositToPublicStorage>()
            .is_some_and(|i| i.resource == test_id("wooden_harpoon") && i.amount == 1)
    });
    assert!(
        has_tool_deposit,
        "tool should deposit to public storage, got: {:?}",
        deposit_steps
    );
}

#[test]
fn harvest_plan_falls_back_to_public_storage_when_no_construction_demand() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(53), "Fallback"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Dee", GridPosition::new(0, 1));
    spawn_public_stash(&mut app, settlement, GridPosition::new(2, 1), 4);
    let node = spawn_resource_node_with_facets(
        &mut app,
        "Stick Scrub",
        GridPosition::new(1, 1),
        node_kinds::STICK_SCRUB,
        &[HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("sticks"), 5),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        }],
    );
    let job = spawn_claimed_harvest_job(
        &mut app,
        settlement,
        "Harvest",
        node,
        citizen,
        test_id("sticks"),
        1,
    );

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    let has_public_storage_deposit = plan.steps().iter().any(|step| {
        step.as_instant::<DepositToPublicStorage>()
            .is_some_and(|i| i.resource == test_id("sticks") && i.amount == 1)
    });
    assert!(
        has_public_storage_deposit,
        "harvest plan should fall back to public storage when no construction demand, got steps: {:?}",
        plan.steps()
    );
}

// ================================================================================
// Plan Shape Tests - Lock primitive sequences for refactoring safety
// ================================================================================

#[test]
fn build_job_activity_plan_loads_job_context_once_per_dispatch() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();

    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(99), "Single Load"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Hauler", GridPosition::new(0, 1));
    let stash = spawn_public_named_tool_stash(
        &mut app,
        settlement,
        "Stash",
        GridPosition::new(2, 1),
        test_id("sticks"),
        5,
    );
    spawn_public_stash(&mut app, settlement, GridPosition::new(6, 1), 0);

    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Haul sticks", settlement),
            JobKind::HaulToPublicStorage,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(stash)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobResourceAmount {
                resource: test_id("sticks"),
                amount: 2,
            },
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Hauling, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    assert_eq!(plan.owner(), ActivityPlanOwner::Job(job));
    assert_eq!(
        ai_planning_metric_counter(&collector, "job_plan_context_loads_total"),
        1
    );
}

#[test]
fn public_storage_haul_plan_shape_is_move_pickup_move_deposit() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(100), "HaulTest"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Hauler", GridPosition::new(0, 1));
    let stash = spawn_public_named_tool_stash(
        &mut app,
        settlement,
        "Stash",
        GridPosition::new(2, 1),
        test_id("sticks"),
        5,
    );
    spawn_public_stash(&mut app, settlement, GridPosition::new(6, 1), 0);

    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Haul sticks", settlement),
            JobKind::HaulToPublicStorage,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(stash)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobResourceAmount {
                resource: test_id("sticks"),
                amount: 2,
            },
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Hauling, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(
        steps.len(),
        4,
        "expected 4 steps: move, pickup, move, deposit"
    );
    assert!(matches!(
        steps[0],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));
    assert!(
        steps[1]
            .as_instant::<PickUpFromInventory>()
            .is_some_and(|i| i.resource == test_id("sticks") && i.amount == 2)
    );
    assert!(matches!(
        steps[2],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));
    assert!(
        steps[3]
            .as_instant::<DepositToPublicStorage>()
            .is_some_and(|i| i.resource == test_id("sticks") && i.amount == 2)
    );
}

#[test]
fn public_storage_carry_recovery_plan_shape_stays_storage_first_without_recovery_target() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(101),
            "RecoveryTest",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Carrier", settlement),
            GridPosition::new(0, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 3);
                inventory
            },
            StorageAccess::InTransit,
        ))
        .id();
    spawn_public_stash(&mut app, settlement, GridPosition::new(4, 1), 0);
    let site = spawn_construction_site_with_inventory(
        &mut app,
        settlement,
        "Campfire Site",
        GridPosition::new(2, 1),
        building_kind("campfire"),
        0,
    );

    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Return sticks", settlement),
            JobKind::HaulToPublicStorage,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(citizen)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobResourceAmount {
                resource: test_id("sticks"),
                amount: 3,
            },
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Hauling, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(
        steps.len(),
        2,
        "carry recovery should have 2 steps: move, deposit (no source reservation)"
    );
    assert!(matches!(
        steps[0],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));
    assert!(
        steps[1]
            .as_instant::<DepositToPublicStorage>()
            .is_some_and(|i| i.resource == test_id("sticks") && i.amount == 3)
    );
    assert!(
        !steps.iter().any(|step| {
            step.as_instant::<DepositToConstruction>()
                .is_some_and(|i| i.site == site && i.resource == test_id("sticks"))
        }),
        "unrestricted carry recovery should still use public storage before generic requester demand"
    );
}

#[test]
fn carry_recovery_prefers_recorded_station_stock_target_over_public_storage() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(1031),
            "CarryRecoveryStationStock",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Carrier", GridPosition::new(0, 1));
    app.world_mut().entity_mut(citizen).insert((
        {
            let mut inventory = Inventory::default();
            inventory.add_stable(test_id("sticks"), 3);
            inventory
        },
        StorageAccess::InTransit,
    ));
    spawn_public_stash(&mut app, settlement, GridPosition::new(1, 1), 8);
    let workstation = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("crafters_hut")),
            GridPosition::new(6, 1),
            crate::gameplay::construction::components::AllowedWorkstationRoutes::new(vec![
                crate::gameplay::construction::catalog::WorkstationRouteId::from(
                    "primitive_crafting",
                ),
            ]),
            crate::gameplay::construction::components::WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: 8,
                output_buffer_capacity: 4,
            },
        ))
        .id();
    crate::gameplay::construction::install_workstation_buffer_entities(
        app.world_mut(),
        workstation,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::default(),
    );
    app.world_mut()
        .entity_mut(citizen)
        .insert(CarryRecoveryTarget {
            resource: test_id("sticks"),
            input_target: workstation,
        });

    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Recover sticks", settlement),
            JobKind::HaulToPublicStorage,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(citizen)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobResourceAmount {
                resource: test_id("sticks"),
                amount: 3,
            },
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Hauling, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(steps.len(), 2);
    assert!(matches!(
        steps[0],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(entity)) if *entity == workstation
    ));
    assert!(
        steps[1]
            .as_instant::<DepositToWorkstationInput>()
            .is_some_and(|i| i.workstation == workstation
                && i.input_target == workstation
                && i.resource == test_id("sticks")
                && i.amount == 3)
    );
}

#[test]
fn carry_recovery_prefers_recorded_workbench_target_over_public_storage() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(1032),
            "CarryRecoveryWorkbench",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Carrier", GridPosition::new(0, 1));
    app.world_mut().entity_mut(citizen).insert((
        {
            let mut inventory = Inventory::default();
            inventory.add_stable(test_id("stone"), 1);
            inventory
        },
        StorageAccess::InTransit,
    ));
    spawn_public_stash(&mut app, settlement, GridPosition::new(1, 1), 8);
    let workstation = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("crafters_hut")),
            GridPosition::new(6, 1),
            crate::gameplay::construction::components::AllowedWorkstationRoutes::new(vec![
                crate::gameplay::construction::catalog::WorkstationRouteId::from(
                    "primitive_crafting",
                ),
            ]),
            crate::gameplay::construction::components::WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: 8,
                output_buffer_capacity: 4,
            },
        ))
        .id();
    let (_, workbenches) = crate::gameplay::construction::install_workstation_storage_entities(
        app.world_mut(),
        workstation,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::default(),
        [crate::gameplay::construction::workstation::WorkstationWorkbenchState {
            lifecycle:
                crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::AwaitingInputs,
            assignment: Some(
                crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
                },
            ),
            inventory: {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 1);
                inventory
            },
            unattended_process: None,
        }],
    );
    let workbench = workbenches
        .iter()
        .next()
        .expect("fixture should create one workbench");
    app.world_mut()
        .entity_mut(citizen)
        .insert(CarryRecoveryTarget {
            resource: test_id("stone"),
            input_target: workbench,
        });

    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Recover stone", settlement),
            JobKind::HaulToPublicStorage,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(citizen)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobResourceAmount {
                resource: test_id("stone"),
                amount: 1,
            },
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Hauling, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(steps.len(), 2);
    assert!(matches!(
        steps[0],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(entity)) if *entity == workstation
    ));
    assert!(
        steps[1]
            .as_instant::<DepositToWorkstationInput>()
            .is_some_and(|i| i.workstation == workstation
                && i.input_target == workbench
                && i.resource == test_id("stone")
                && i.amount == 1)
    );
}

#[test]
fn carry_recovery_falls_back_to_station_stock_when_recorded_workbench_target_is_stale() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(1033),
            "CarryRecoveryFallback",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Carrier", GridPosition::new(0, 1));
    app.world_mut().entity_mut(citizen).insert((
        {
            let mut inventory = Inventory::default();
            inventory.add_stable(test_id("sticks"), 1);
            inventory
        },
        StorageAccess::InTransit,
    ));
    let _storage = spawn_public_stash(&mut app, settlement, GridPosition::new(1, 1), 8);
    let workstation = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("crafters_hut")),
            GridPosition::new(6, 1),
            crate::gameplay::construction::components::AllowedWorkstationRoutes::new(vec![
                crate::gameplay::construction::catalog::WorkstationRouteId::from(
                    "primitive_crafting",
                ),
            ]),
            crate::gameplay::construction::components::WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: 8,
                output_buffer_capacity: 4,
            },
        ))
        .id();
    let (_, workbenches) = crate::gameplay::construction::install_workstation_storage_entities(
        app.world_mut(),
        workstation,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::default(),
        [crate::gameplay::construction::workstation::WorkstationWorkbenchState {
            lifecycle:
                crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::AwaitingInputs,
            assignment: Some(
                crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::CRAFT_WOODEN_SPEAR,
                },
            ),
            inventory: {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 3);
                inventory
            },
            unattended_process: None,
        }],
    );
    let stale_target = workbenches
        .iter()
        .next()
        .expect("fixture should create one workbench");
    app.world_mut()
        .entity_mut(citizen)
        .insert(CarryRecoveryTarget {
            resource: test_id("sticks"),
            input_target: stale_target,
        });

    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Recover sticks", settlement),
            JobKind::HaulToPublicStorage,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(citizen)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobResourceAmount {
                resource: test_id("sticks"),
                amount: 1,
            },
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Hauling, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(steps.len(), 2);
    assert!(matches!(
        steps[0],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(entity)) if *entity == workstation
    ));
    assert!(
        steps[1]
            .as_instant::<DepositToWorkstationInput>()
            .is_some_and(|i| {
                i.workstation == workstation
                    && i.input_target == workstation
                    && i.resource == test_id("sticks")
                    && i.amount == 1
            })
    );
}

#[test]
fn construction_supply_plan_shape_is_move_pickup_move_deposit_to_construction() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(102),
            "ConstructionTest",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Supplier", GridPosition::new(0, 1));
    spawn_public_named_tool_stash(
        &mut app,
        settlement,
        "Stash",
        GridPosition::new(2, 1),
        test_id("sticks"),
        5,
    );
    let site = spawn_construction_site_with_inventory(
        &mut app,
        settlement,
        "Campfire Site",
        GridPosition::new(6, 1),
        building_kind("campfire"),
        0,
    );

    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Deliver sticks", settlement),
            JobKind::HaulToConstruction,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::AnyPublicStorage),
            JobDestination(JobEndpoint::Entity(site)),
            JobResourceAmount {
                resource: test_id("sticks"),
                amount: 2,
            },
            JobPriorityInputs::new(
                crate::gameplay::settlement::WorkCategory::Construction,
                1,
                1,
            ),
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(
        steps.len(),
        4,
        "expected 4 steps: move, pickup, move, deposit-to-construction"
    );
    assert!(matches!(
        steps[0],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));
    assert!(
        steps[1]
            .as_instant::<PickUpFromInventory>()
            .is_some_and(|i| i.resource == test_id("sticks") && i.amount == 2)
    );
    assert!(matches!(
        steps[2],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));
    assert!(
        steps[3]
            .as_instant::<DepositToConstruction>()
            .is_some_and(|i| i.site == site && i.resource == test_id("sticks") && i.amount == 2)
    );
}

#[test]
fn construction_work_plan_shape_is_move_perform_work_apply_work() {
    let navigation = NavigationGrid::new(UVec2::new(6, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(103), "WorkTest"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Builder", GridPosition::new(0, 1));
    let site = spawn_construction_site_with_inventory(
        &mut app,
        settlement,
        "Campfire Site",
        GridPosition::new(3, 1),
        building_kind("campfire"),
        10,
    );

    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Build campfire", settlement),
            JobKind::ConstructionWork,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(site)),
            JobDestination(JobEndpoint::None),
            JobWorkAmount(5),
            JobPriorityInputs::new(
                crate::gameplay::settlement::WorkCategory::Construction,
                1,
                1,
            ),
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(
        steps.len(),
        3,
        "expected 3 steps: move, perform-work, apply-work"
    );
    assert!(matches!(
        steps[0],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));
    assert!(steps[1].as_timed::<ConstructionWork>().is_some_and(|i| {
        i.site == site && i.amount == 5 && i.duration == fixed_steps_duration(10)
    }));
    assert!(
        steps[2]
            .as_instant::<ApplyConstructionWork>()
            .is_some_and(|i| i.site == site && i.amount == 5)
    );
}

#[test]
fn construction_work_plan_caps_each_chunk_at_ten_units() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1041), "Builders"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Builder", GridPosition::new(0, 1));
    let site = app
        .world_mut()
        .spawn((
            ConstructionSiteBundle::new(settlement),
            GridPosition::new(6, 1),
            ConstructionTarget(building_content_id("campfire")),
        ))
        .id();

    run_update_step(&mut app);

    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Build campfire", settlement),
            JobKind::ConstructionWork,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(site)),
            JobDestination(JobEndpoint::None),
            JobWorkAmount(25),
            JobPriorityInputs::new(
                crate::gameplay::settlement::WorkCategory::Construction,
                1,
                1,
            ),
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(steps.len(), 3);
    assert!(steps[1].as_timed::<ConstructionWork>().is_some_and(|i| {
        i.site == site && i.amount == 10 && i.duration == fixed_steps_duration(20)
    }));
    assert!(
        steps[2]
            .as_instant::<ApplyConstructionWork>()
            .is_some_and(|i| i.site == site && i.amount == 10)
    );
}

#[test]
fn forestry_work_plan_shape_is_move_perform_work_apply_work() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1042), "Foresters"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Tender", GridPosition::new(0, 1));
    let sapling = app
        .world_mut()
        .spawn((
            Name::new("Timber sapling"),
            ResourceNodeRootBundle::new(GridPosition::new(4, 1), test_node_kind("timber_tree")),
            ForestLifecycleStage::Sapling,
        ))
        .id();
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Tend timber sapling", settlement),
            JobKind::ForestryWork,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(sapling)),
            JobDestination(JobEndpoint::None),
            JobWorkAmount(8),
            JobPriorityInputs::new(WorkCategory::Forestry, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(steps.len(), 3);
    assert!(matches!(
        steps[0],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));
    assert!(
        steps[1]
            .as_timed::<ForestryWork>()
            .is_some_and(|work| work.sapling == sapling && work.duration == fixed_steps_duration(8))
    );
    assert!(
        steps[2]
            .as_instant::<ApplyForestryWork>()
            .is_some_and(|apply| apply.sapling == sapling)
    );
}

#[test]
fn workstation_input_haul_plan_shape_is_move_pickup_move_deposit_to_workstation() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(104),
            "WorkstationTest",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "InputHauler", GridPosition::new(0, 1));
    spawn_public_named_tool_stash(
        &mut app,
        settlement,
        "Stash",
        GridPosition::new(2, 1),
        test_id("sticks"),
        5,
    );
    let workstation = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("crafters_hut")),
            GridPosition::new(6, 1),
            // Add workstation components required for input capacity checking
            crate::gameplay::construction::components::WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: 8,
                output_buffer_capacity: 4,
            },
        ))
        .id();
    crate::gameplay::construction::install_workstation_buffer_entities(
        app.world_mut(),
        workstation,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::default(),
    );

    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Supply workstation", settlement),
            JobKind::HaulToWorkstationInput,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::AnyPublicStorage),
            JobDestination(JobEndpoint::Entity(workstation)),
            JobResourceAmount {
                resource: test_id("sticks"),
                amount: 2,
            },
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Hauling, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(
        steps.len(),
        4,
        "expected 4 steps: move, pickup, move, deposit-to-workstation"
    );
    assert!(matches!(
        steps[0],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));
    assert!(
        steps[1]
            .as_instant::<PickUpFromInventory>()
            .is_some_and(|i| i.resource == test_id("sticks") && i.amount == 2)
    );
    assert!(matches!(
        steps[2],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));
    assert!(
        steps[3]
            .as_instant::<DepositToWorkstationInput>()
            .is_some_and(|i| i.workstation == workstation
                && i.input_target == workstation
                && i.resource == test_id("sticks")
                && i.amount == 2)
    );
}

#[test]
fn workstation_output_haul_plan_shape_is_move_pickup_from_output_move_deposit() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(105), "OutputTest"))
        .id();
    let citizen = spawn_citizen_at(
        &mut app,
        settlement,
        "OutputHauler",
        GridPosition::new(0, 1),
    );
    // Create workstation with buffers containing output
    let mut buffers = crate::gameplay::construction::workstation::WorkstationBuffers::default();
    buffers.output_mut().add_stable(test_id("wooden_spear"), 3);
    let workstation = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("crafters_hut")),
            GridPosition::new(2, 1),
            crate::gameplay::construction::components::WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: 8,
                output_buffer_capacity: 4,
            },
        ))
        .id();
    crate::gameplay::construction::install_workstation_buffer_entities(
        app.world_mut(),
        workstation,
        Some(BelongsToSettlement(settlement)),
        buffers,
    );
    spawn_public_stash(&mut app, settlement, GridPosition::new(6, 1), 0);

    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Haul output", settlement),
            JobKind::HaulWorkstationOutputToStorage,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(workstation)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobResourceAmount {
                resource: test_id("wooden_spear"),
                amount: 2,
            },
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Hauling, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(
        steps.len(),
        4,
        "expected 4 steps: move-to-workstation, pickup-from-output, move, deposit"
    );
    assert!(matches!(
        steps[0],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));
    assert!(
        steps[1]
            .as_instant::<PickUpFromWorkstationOutput>()
            .is_some_and(|i| i.workstation == workstation
                && i.resource == test_id("wooden_spear")
                && i.amount == 2)
    );
    assert!(matches!(
        steps[2],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));
    assert!(
        steps[3]
            .as_instant::<DepositToPublicStorage>()
            .is_some_and(|i| i.resource == test_id("wooden_spear") && i.amount == 2)
    );
}

#[test]
fn harvest_plan_without_tool_has_no_tool_steps() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(106),
            "HarvestNoTool",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Harvester", GridPosition::new(0, 1));
    spawn_public_stash(&mut app, settlement, GridPosition::new(6, 1), 0);
    let node = spawn_resource_node_with_facets(
        &mut app,
        "Stick Scrub",
        GridPosition::new(2, 1),
        node_kinds::STICK_SCRUB,
        &[HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("sticks"), 5),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None, // No work profile = no tool needed
        }],
    );

    let job = spawn_claimed_harvest_job(
        &mut app,
        settlement,
        "Harvest",
        node,
        citizen,
        test_id("sticks"),
        1,
    );

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    // Without tool: Move -> Harvest -> Move -> Deposit
    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(steps.len(), 4, "no-tool harvest should have 4 steps");
    assert!(matches!(
        steps[0],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));
    assert!(steps[1].is_instant::<HarvestFromNode>());
    assert!(matches!(
        steps[2],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));
    assert!(steps[3].is_instant::<DepositToPublicStorage>());

    // Verify no tool-related steps
    let has_tool_step = steps.iter().any(|s| {
        s.as_instant::<PickUpFromInventory>()
            .is_some_and(|i| i.resource == test_id("wooden_harpoon"))
    });
    assert!(
        !has_tool_step,
        "should not have tool pickup step when no tool needed"
    );
}

#[test]
fn harvest_plan_with_tool_has_pickup_work_harvest_deposit_return_steps() {
    let navigation = NavigationGrid::new(UVec2::new(12, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(107),
            "HarvestWithTool",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Fisher", GridPosition::new(0, 1));
    let _stash = spawn_public_tool_stash(
        &mut app,
        settlement,
        "Tool Stash",
        GridPosition::new(1, 1),
        1,
    );
    spawn_public_stash(&mut app, settlement, GridPosition::new(8, 1), 0);
    let node = spawn_resource_node_with_facets(
        &mut app,
        "Fishing Spot",
        GridPosition::new(4, 1),
        node_kinds::FISHING_SPOT,
        &[HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("raw_fish"), 5),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: Some(HarvestWorkProfile::new(fixed_steps_duration(30)).with_tool(
                HarvestToolProfile::new(test_id("wooden_harpoon"), false, fixed_steps_duration(12)),
            )),
        }],
    );

    let job = spawn_claimed_harvest_job(
        &mut app,
        settlement,
        "Fish",
        node,
        citizen,
        test_id("raw_fish"),
        1,
    );

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    // With tool: ToolPickup (Move+Pickup) -> MoveToSource -> PerformWork -> Harvest -> MoveToStorage -> Deposit -> ToolReturn
    let steps: Vec<_> = plan.steps().iter().collect();
    assert!(
        steps.len() >= 7,
        "tool harvest should have at least 7 steps, got {:?}",
        steps
    );

    // First two steps should be tool pickup
    assert!(matches!(
        steps[0],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));
    assert!(steps[1].is_instant::<PickUpFromInventory>());

    // Then move to source
    assert!(matches!(
        steps[2],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));

    // Then perform harvest work
    assert!(steps[3].as_timed::<HarvestWork>().is_some_and(|h| {
        h.resource == test_id("raw_fish") && h.amount == 1 && h.duration == fixed_steps_duration(12)
    }));

    // Then harvest
    assert!(steps[4].is_instant::<HarvestFromNode>());

    // Then move and deposit
    assert!(matches!(
        steps[5],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));
    assert!(steps[6].is_instant::<DepositToPublicStorage>());

    // Finally tool return
    assert!(steps[7].is_instant::<DepositToPublicStorage>());
}

#[test]
fn hunt_plan_shape_is_tool_pickup_move_work_hunt_return() {
    let navigation = NavigationGrid::new(UVec2::new(12, 6), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(108), "HuntTest"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Hunter", GridPosition::new(0, 2));
    // Hunt requires WoodenSpear tool
    spawn_public_named_tool_stash(
        &mut app,
        settlement,
        "Tool Stash",
        GridPosition::new(1, 2),
        test_id("wooden_spear"),
        1,
    );
    spawn_public_stash(&mut app, settlement, GridPosition::new(10, 2), 0);

    // Spawn huntable wildlife
    let prey = app
        .world_mut()
        .spawn((
            Name::new("Deer"),
            Wildlife,
            WildlifeSpeciesId::from_authored_key("deer"),
            CarcassDrop::for_species(WildlifeSpeciesId::from_authored_key("deer")).unwrap(),
            GridPosition::new(5, 2),
            PhysicalPosition(Vec2::new(5.5, 2.5)),
            LifeState::Alive,
        ))
        .id();

    let job = spawn_claimed_hunt_job(&mut app, settlement, "Hunt deer", prey, citizen, 30);

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    // Hunt plan: ToolPickup (Move+Pickup) -> MoveToPrey -> PerformHuntWork -> HuntTarget -> ToolReturn
    let steps: Vec<_> = plan.steps().iter().collect();
    assert!(
        steps.len() >= 5,
        "hunt plan should have at least 5 steps, got {:?}",
        steps
    );

    // First two steps: tool pickup
    assert!(matches!(
        steps[0],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));
    assert!(steps[1].is_instant::<PickUpFromInventory>());

    // Move to prey
    assert!(matches!(
        steps[2],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));

    // Perform hunt work
    assert!(
        steps[3]
            .as_timed::<HuntWork>()
            .is_some_and(|h| h.target == prey && h.duration == fixed_steps_duration(30))
    );

    // Hunt target
    assert!(
        steps[4]
            .as_instant::<HuntTarget>()
            .is_some_and(|i| i.target == prey)
    );
}

#[test]
fn portable_recipe_plan_groups_deposits_by_destination() {
    let navigation = NavigationGrid::new(UVec2::new(12, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(109),
            "PortableRecipe",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Crafter", GridPosition::new(0, 1));
    spawn_public_named_tool_stash(
        &mut app,
        settlement,
        "Stash",
        GridPosition::new(2, 1),
        test_id("sticks"),
        5,
    );
    spawn_public_stash(&mut app, settlement, GridPosition::new(8, 1), 0);

    // CRAFT_WOODEN_HARPOON takes 2 sticks and outputs 1 harpoon
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Craft harpoon", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::AnyPublicStorage),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobWorkAmount(60),
            JobRecipe(CRAFT_WOODEN_HARPOON),
            JobRecipeExecutionContext(RecipeExecutionContext::Portable),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Processing, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    let steps: Vec<_> = plan.steps().iter().collect();

    // Should have: Move -> Pickup (sticks) -> PerformPortableRecipeWork -> Move -> Deposit
    assert!(
        steps.len() >= 5,
        "portable recipe should have at least 5 steps, got {:?}",
        steps
    );

    // First two steps: ingredient pickup
    assert!(matches!(
        steps[0],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));
    assert!(steps[1].is_instant::<PickUpFromInventory>());

    // Recipe work step
    assert!(steps[2].is_instant::<PerformPortableRecipeWork>());

    // Output deposit
    assert!(matches!(
        steps[3],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));
    assert!(steps[4].is_instant::<DepositToPublicStorage>());
}

#[test]
fn start_unattended_recipe_process_plan_uses_distinct_activity_and_optional_building_wrapper() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1160), "Dryers"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Cora", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let workstation = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("crafters_hut")),
            GridPosition::new(3, 1),
            crate::gameplay::construction::components::WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: 8,
                output_buffer_capacity: 4,
            },
        ))
        .id();
    let (_, workbenches) = crate::gameplay::construction::install_workstation_storage_entities(
        app.world_mut(),
        workstation,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::new(
            Inventory::default(),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("dried_fish"), 4);
                inventory
            },
        ),
        [
            crate::gameplay::construction::workstation::WorkstationWorkbenchState {
                lifecycle:
                    crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::Ready,
                assignment: Some(
                    crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                        recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
                    },
                ),
                inventory: {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 1);
                    inventory.add_stable(test_id("stone"), 1);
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

    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Start drying", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(workstation)),
            JobDestination(JobEndpoint::None),
            JobWorkAmount(60),
            JobRecipe(crate::gameplay::crafting::CRAFT_STONE_AXE),
            JobRecipeExecutionContext(RecipeExecutionContext::Workstation),
            crate::gameplay::jobs::JobRecipeExecutionPhase(
                crate::gameplay::jobs::RecipeExecutionPhase::UnattendedStart,
            ),
            JobSlotIndex(0),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Processing, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };
    let steps: Vec<_> = plan.steps().iter().cloned().collect();
    assert_eq!(steps.len(), 4);
    assert_eq!(
        steps[0],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(workstation))
    );
    assert_eq!(
        steps[1],
        ActivityPrimitive::instant(EnterBuilding {
            building: workstation
        })
    );
    assert_eq!(
        steps[2],
        ActivityPrimitive::instant(StartUnattendedRecipeProcess {
            workstation,
            workbench,
            recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
            amount: 60,
            completed_job: None,
        })
    );
    assert_eq!(
        steps[3],
        ActivityPrimitive::instant(ExitBuilding {
            building: workstation
        })
    );
    assert_ne!(
        steps[2],
        ActivityPrimitive::instant(PerformRecipeWork {
            workstation,
            workbench,
            recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
            amount: 60,
        })
    );
}

#[test]
fn start_unattended_recipe_process_plan_batches_same_rack_slots_into_one_visit() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1161), "Dryers"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Cora", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let workstation = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("drying_rack")),
            GridPosition::new(3, 1),
            crate::gameplay::construction::components::WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 2,
                input_buffer_capacity: 8,
                output_buffer_capacity: 4,
            },
        ))
        .id();
    let (_, workbenches) = crate::gameplay::construction::install_workstation_storage_entities(
        app.world_mut(),
        workstation,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::new(
            Inventory::default(),
            Inventory::default(),
        ),
        [
            crate::gameplay::construction::workstation::WorkstationWorkbenchState {
                lifecycle:
                    crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::Ready,
                assignment: Some(
                    crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                        recipe: crate::gameplay::crafting::DRY_FISH,
                    },
                ),
                inventory: {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("raw_fish"), 1);
                    inventory
                },
                unattended_process: None,
            },
            crate::gameplay::construction::workstation::WorkstationWorkbenchState {
                lifecycle:
                    crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::Ready,
                assignment: Some(
                    crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                        recipe: crate::gameplay::crafting::DRY_FISH,
                    },
                ),
                inventory: {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("raw_fish"), 1);
                    inventory
                },
                unattended_process: None,
            },
        ],
    );
    let workbenches = workbenches.iter().collect::<Vec<_>>();
    let first_workbench = workbenches[0];
    let second_workbench = workbenches[1];
    let first_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Start first drying slot", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(workstation)),
            JobDestination(JobEndpoint::None),
            JobWorkAmount(15),
            JobRecipe(crate::gameplay::crafting::DRY_FISH),
            JobRecipeExecutionContext(RecipeExecutionContext::Workstation),
            crate::gameplay::jobs::JobRecipeExecutionPhase(
                crate::gameplay::jobs::RecipeExecutionPhase::UnattendedStart,
            ),
            JobSlotIndex(0),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Processing, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();
    let second_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Start second drying slot", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(workstation)),
            JobDestination(JobEndpoint::None),
            JobWorkAmount(15),
            JobRecipe(crate::gameplay::crafting::DRY_FISH),
            JobRecipeExecutionContext(RecipeExecutionContext::Workstation),
            crate::gameplay::jobs::JobRecipeExecutionPhase(
                crate::gameplay::jobs::RecipeExecutionPhase::UnattendedStart,
            ),
            JobSlotIndex(1),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Processing, 1, 1),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, first_job).unwrap()
    };
    assert_eq!(
        plan.owner(),
        ActivityPlanOwner::session([first_job, second_job])
    );

    let start_steps = plan
        .steps()
        .iter()
        .filter_map(|step| step.as_instant::<StartUnattendedRecipeProcess>())
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(start_steps.len(), 2);
    assert_eq!(
        start_steps
            .iter()
            .map(|step| step.completed_job)
            .collect::<Vec<_>>(),
        vec![Some(first_job), Some(second_job)]
    );
    let mut planned_workbenches = start_steps
        .iter()
        .map(|step| step.workbench.index())
        .collect::<Vec<_>>();
    planned_workbenches.sort_unstable();
    let mut expected_workbenches = vec![first_workbench.index(), second_workbench.index()];
    expected_workbenches.sort_unstable();
    assert_eq!(planned_workbenches, expected_workbenches);

    let parts = plan.into_runtime_parts();
    assert_eq!(
        parts.mutations,
        vec![DeferredPlanMutation::ClaimSettlementJobs {
            jobs: vec![second_job],
        }]
    );
}

#[test]
fn start_unattended_recipe_process_plan_falls_back_to_single_slot_when_session_cap_disallows_batching()
 {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    app.world_mut().insert_resource(WorkSessionCapPolicy {
        max_jobs: 1,
        ..WorkSessionCapPolicy::default()
    });
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1162), "Dryers"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Cora", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let workstation = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("drying_rack")),
            GridPosition::new(3, 1),
            crate::gameplay::construction::components::WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 2,
                input_buffer_capacity: 8,
                output_buffer_capacity: 4,
            },
        ))
        .id();
    let (_, workbenches) = crate::gameplay::construction::install_workstation_storage_entities(
        app.world_mut(),
        workstation,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::new(
            Inventory::default(),
            Inventory::default(),
        ),
        [
            crate::gameplay::construction::workstation::WorkstationWorkbenchState {
                lifecycle:
                    crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::Ready,
                assignment: Some(
                    crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                        recipe: crate::gameplay::crafting::DRY_FISH,
                    },
                ),
                inventory: {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("raw_fish"), 1);
                    inventory
                },
                unattended_process: None,
            },
            crate::gameplay::construction::workstation::WorkstationWorkbenchState {
                lifecycle:
                    crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::Ready,
                assignment: Some(
                    crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                        recipe: crate::gameplay::crafting::DRY_FISH,
                    },
                ),
                inventory: {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("raw_fish"), 1);
                    inventory
                },
                unattended_process: None,
            },
        ],
    );
    let workbenches = workbenches.iter().collect::<Vec<_>>();
    let first_workbench = workbenches[0];
    let first_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Start first drying slot", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(workstation)),
            JobDestination(JobEndpoint::None),
            JobWorkAmount(15),
            JobRecipe(crate::gameplay::crafting::DRY_FISH),
            JobRecipeExecutionContext(RecipeExecutionContext::Workstation),
            crate::gameplay::jobs::JobRecipeExecutionPhase(
                crate::gameplay::jobs::RecipeExecutionPhase::UnattendedStart,
            ),
            JobSlotIndex(0),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Processing, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();
    let _second_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Start second drying slot", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(workstation)),
            JobDestination(JobEndpoint::None),
            JobWorkAmount(15),
            JobRecipe(crate::gameplay::crafting::DRY_FISH),
            JobRecipeExecutionContext(RecipeExecutionContext::Workstation),
            crate::gameplay::jobs::JobRecipeExecutionPhase(
                crate::gameplay::jobs::RecipeExecutionPhase::UnattendedStart,
            ),
            JobSlotIndex(1),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Processing, 1, 1),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, first_job).unwrap()
    };
    assert_eq!(plan.owner(), ActivityPlanOwner::Job(first_job));

    let start_steps = plan
        .steps()
        .iter()
        .filter_map(|step| step.as_instant::<StartUnattendedRecipeProcess>())
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(
        start_steps,
        vec![StartUnattendedRecipeProcess {
            workstation,
            workbench: first_workbench,
            recipe: crate::gameplay::crafting::DRY_FISH,
            amount: 15,
            completed_job: None,
        }]
    );
    assert!(plan.into_runtime_parts().mutations.is_empty());
}

#[test]
fn unload_unattended_recipe_output_plan_uses_distinct_activity_and_optional_building_wrapper() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1161), "Dryers"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Cora", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let workstation = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("crafters_hut")),
            GridPosition::new(3, 1),
            crate::gameplay::construction::components::WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: 8,
                output_buffer_capacity: 4,
            },
        ))
        .id();
    let (_, workbenches) = crate::gameplay::construction::install_workstation_storage_entities(
        app.world_mut(),
        workstation,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::default(),
        [crate::gameplay::construction::workstation::WorkstationWorkbenchState {
            lifecycle:
                crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::ReadyToUnload,
            assignment: Some(
                crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
                },
            ),
            inventory: {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("stone_axe"), 1);
                inventory
            },
            unattended_process: None,
        }],
    );
    let workbench = workbenches
        .iter()
        .next()
        .expect("fixture should create one workbench");

    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Unload drying", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(workstation)),
            JobDestination(JobEndpoint::None),
            JobWorkAmount(30),
            JobRecipe(crate::gameplay::crafting::CRAFT_STONE_AXE),
            JobRecipeExecutionContext(RecipeExecutionContext::Workstation),
            crate::gameplay::jobs::JobRecipeExecutionPhase(
                crate::gameplay::jobs::RecipeExecutionPhase::UnattendedUnload,
            ),
            JobSlotIndex(0),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Processing, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };
    let steps: Vec<_> = plan.steps().iter().cloned().collect();
    assert_eq!(steps.len(), 4);
    assert_eq!(
        steps[0],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(workstation))
    );
    assert_eq!(
        steps[1],
        ActivityPrimitive::instant(EnterBuilding {
            building: workstation
        })
    );
    assert_eq!(
        steps[2],
        ActivityPrimitive::instant(UnloadUnattendedRecipeOutput {
            workstation,
            workbench,
            recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
            expected_output_amount: 1,
            completed_job: None,
        })
    );
    assert_eq!(
        steps[3],
        ActivityPrimitive::instant(ExitBuilding {
            building: workstation
        })
    );
    assert_ne!(
        steps[2],
        ActivityPrimitive::instant(PickUpFromWorkstationOutput {
            workstation,
            resource: test_id("stone_axe"),
            amount: 1,
        })
    );
}

#[test]
fn unload_unattended_recipe_output_plan_batches_same_rack_slots_into_one_visit() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1163), "Dryers"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Cora", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let workstation = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("drying_rack")),
            GridPosition::new(3, 1),
            crate::gameplay::construction::components::WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 2,
                input_buffer_capacity: 8,
                output_buffer_capacity: 4,
            },
        ))
        .id();
    let (_, workbenches) = crate::gameplay::construction::install_workstation_storage_entities(
        app.world_mut(),
        workstation,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::new(
            Inventory::default(),
            Inventory::default(),
        ),
        [
            crate::gameplay::construction::workstation::WorkstationWorkbenchState {
                lifecycle:
                    crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::ReadyToUnload,
                assignment: Some(
                    crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                        recipe: crate::gameplay::crafting::DRY_FISH,
                    },
                ),
                inventory: {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("dried_fish"), 1);
                    inventory
                },
                unattended_process: None,
            },
            crate::gameplay::construction::workstation::WorkstationWorkbenchState {
                lifecycle:
                    crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::ReadyToUnload,
                assignment: Some(
                    crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                        recipe: crate::gameplay::crafting::DRY_FISH,
                    },
                ),
                inventory: {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("dried_fish"), 1);
                    inventory
                },
                unattended_process: None,
            },
        ],
    );
    let workbenches = workbenches.iter().collect::<Vec<_>>();
    let first_workbench = workbenches[0];
    let second_workbench = workbenches[1];
    let first_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Unload first drying slot", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(workstation)),
            JobDestination(JobEndpoint::None),
            JobWorkAmount(15),
            JobRecipe(crate::gameplay::crafting::DRY_FISH),
            JobRecipeExecutionContext(RecipeExecutionContext::Workstation),
            crate::gameplay::jobs::JobRecipeExecutionPhase(
                crate::gameplay::jobs::RecipeExecutionPhase::UnattendedUnload,
            ),
            JobSlotIndex(0),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Processing, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();
    let second_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Unload second drying slot", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(workstation)),
            JobDestination(JobEndpoint::None),
            JobWorkAmount(15),
            JobRecipe(crate::gameplay::crafting::DRY_FISH),
            JobRecipeExecutionContext(RecipeExecutionContext::Workstation),
            crate::gameplay::jobs::JobRecipeExecutionPhase(
                crate::gameplay::jobs::RecipeExecutionPhase::UnattendedUnload,
            ),
            JobSlotIndex(1),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Processing, 1, 1),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, first_job).unwrap()
    };
    assert_eq!(
        plan.owner(),
        ActivityPlanOwner::session([first_job, second_job])
    );

    let unload_steps = plan
        .steps()
        .iter()
        .filter_map(|step| step.as_instant::<UnloadUnattendedRecipeOutput>())
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(unload_steps.len(), 2);
    assert_eq!(
        unload_steps
            .iter()
            .map(|step| step.completed_job)
            .collect::<Vec<_>>(),
        vec![Some(first_job), Some(second_job)]
    );
    let mut planned_workbenches = unload_steps
        .iter()
        .map(|step| step.workbench.index())
        .collect::<Vec<_>>();
    planned_workbenches.sort_unstable();
    let mut expected_workbenches = vec![first_workbench.index(), second_workbench.index()];
    expected_workbenches.sort_unstable();
    assert_eq!(planned_workbenches, expected_workbenches);

    let parts = plan.into_runtime_parts();
    assert_eq!(
        parts.mutations,
        vec![DeferredPlanMutation::ClaimSettlementJobs {
            jobs: vec![second_job],
        }]
    );
}

#[test]
fn unload_unattended_recipe_output_plan_blocks_when_output_buffer_has_no_capacity() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1164), "Dryers"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Cora", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let workstation = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("drying_rack")),
            GridPosition::new(3, 1),
            crate::gameplay::construction::components::WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: 8,
                output_buffer_capacity: 1,
            },
        ))
        .id();
    let (_, workbenches) = crate::gameplay::construction::install_workstation_storage_entities(
        app.world_mut(),
        workstation,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::new(
            Inventory::default(),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("dried_fish"), 4);
                inventory
            },
        ),
        [crate::gameplay::construction::workstation::WorkstationWorkbenchState {
            lifecycle:
                crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::ReadyToUnload,
            assignment: Some(
                crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::DRY_FISH,
                },
            ),
            inventory: {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("dried_fish"), 1);
                inventory
            },
            unattended_process: None,
        }],
    );
    let _workbench = workbenches
        .iter()
        .next()
        .expect("fixture should create one workbench");
    {
        let world = app.world_mut();
        let mut system_state = SystemState::<(ConstructionQueries, ReservationQueries)>::new(world);
        let (construction, reservations) = system_state.get(world);
        assert_eq!(
            construction.available_workstation_output_capacity(&reservations, workstation),
            Some(0)
        );
    }
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Unload drying slot", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(workstation)),
            JobDestination(JobEndpoint::None),
            JobWorkAmount(15),
            JobRecipe(crate::gameplay::crafting::DRY_FISH),
            JobRecipeExecutionContext(RecipeExecutionContext::Workstation),
            crate::gameplay::jobs::JobRecipeExecutionPhase(
                crate::gameplay::jobs::RecipeExecutionPhase::UnattendedUnload,
            ),
            JobSlotIndex(0),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Processing, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();

    let result = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job)
    };
    assert_eq!(result, Err(ActivityFailureReason::InvalidDestination));
}

#[test]
fn hunger_need_plan_shape_is_move_pickup_consume() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(110), "HungerTest"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Hungry", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let food_source = app
        .world_mut()
        .spawn((
            Name::new("Food Stash"),
            BelongsToSettlement(settlement),
            GridPosition::new(3, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("cooked_fish"),
                    2,
                    crate::gameplay::world::GameTime::default(),
                    &crate::gameplay::world::GameTimeConfig::default(),
                );
                inventory
            },
            StorageAccess::Public,
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::HUNGER).unwrap()
    };

    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(
        steps.len(),
        3,
        "hunger plan should have 3 steps: move, pickup, consume"
    );
    assert_eq!(
        steps[0],
        &ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(food_source))
    );
    assert_eq!(
        steps[1],
        &ActivityPrimitive::instant(PickUpFromInventory {
            source: food_source,
            resource: test_id("cooked_fish"),
            amount: 1,
        })
    );
    let consume = steps[2]
        .as_instant::<ConsumeCarriedResource>()
        .expect("final step should be instant consume");
    assert_eq!(consume.resource, test_id("cooked_fish"));
    assert_eq!(consume.amount, 1);
    assert_eq!(consume.need, need_ids::HUNGER);
    assert_eq!(consume.relief, 70.0);
}

#[test]
fn hunger_need_plan_prefers_carried_cooked_fish_without_pickup_or_reservations() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(1101),
            "CarriedMealPlan",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Hungry", settlement),
            GridPosition::new(0, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("cooked_fish"),
                    1,
                    crate::gameplay::world::GameTime::default(),
                    &crate::gameplay::world::GameTimeConfig::default(),
                );
                inventory
            },
            StorageAccess::InTransit,
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::HUNGER).unwrap()
    };

    assert_eq!(plan.steps().len(), 1);
    let consume = plan.steps()[0]
        .as_instant::<ConsumeCarriedResource>()
        .expect("carried food hunger plan should consume directly without pickup");
    assert_eq!(consume.resource, test_id("cooked_fish"));
    assert!(plan.into_runtime_parts().reservations.is_none());
}

#[test]
fn hunger_need_plan_ignores_carried_raw_fish() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(1102),
            "CarriedRawFish",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Hungry", settlement),
            GridPosition::new(0, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("raw_fish"),
                    1,
                    crate::gameplay::world::GameTime::default(),
                    &crate::gameplay::world::GameTimeConfig::default(),
                );
                inventory
            },
            StorageAccess::InTransit,
        ))
        .id();

    let result = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::HUNGER)
    };

    assert_eq!(result, Err(ActivityFailureReason::MissingResource));
}

#[test]
fn hunger_need_plan_ignores_carried_non_food() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(1103),
            "CarriedNonFood",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Hungry", settlement),
            GridPosition::new(0, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("sticks"),
                    1,
                    crate::gameplay::world::GameTime::default(),
                    &crate::gameplay::world::GameTimeConfig::default(),
                );
                inventory
            },
            StorageAccess::InTransit,
        ))
        .id();

    let result = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::HUNGER)
    };

    assert_eq!(result, Err(ActivityFailureReason::MissingResource));
}

#[test]
fn hunger_need_plan_ignores_protected_carried_edible_food() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(1104),
            "ProtectedCarry",
        ))
        .id();
    let recovery_target = app.world_mut().spawn_empty().id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Hungry", settlement),
            GridPosition::new(0, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("cooked_fish"),
                    1,
                    crate::gameplay::world::GameTime::default(),
                    &crate::gameplay::world::GameTimeConfig::default(),
                );
                inventory
            },
            StorageAccess::InTransit,
            NeedsPublicStorageHauling,
            CarryRecoveryTarget {
                resource: test_id("cooked_fish"),
                input_target: recovery_target,
            },
        ))
        .id();

    let result = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::HUNGER)
    };

    assert_eq!(result, Err(ActivityFailureReason::MissingResource));
}

#[test]
fn hunger_need_plan_ignores_raw_fish_in_public_storage() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(1105),
            "RawPublicFish",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Hungry", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    app.world_mut().spawn((
        Name::new("Fish Stash"),
        BelongsToSettlement(settlement),
        GridPosition::new(3, 1),
        {
            let mut inventory = Inventory::default();
            inventory.add_at_time(
                test_id("raw_fish"),
                1,
                crate::gameplay::world::GameTime::default(),
                &crate::gameplay::world::GameTimeConfig::default(),
            );
            inventory
        },
        StorageAccess::Public,
    ));

    let result = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::HUNGER)
    };

    assert_eq!(result, Err(ActivityFailureReason::MissingResource));
}

#[test]
fn hunger_need_plan_ignores_raw_fish_in_workstation_output() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(1106),
            "RawOutputFish",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Hungry", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let workstation = app
        .world_mut()
        .spawn((
            BelongsToSettlement(settlement),
            GridPosition::new(3, 1),
            crate::gameplay::construction::components::WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: 4,
                output_buffer_capacity: 4,
            },
        ))
        .id();
    crate::gameplay::construction::install_workstation_buffer_entities(
        app.world_mut(),
        workstation,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::new(
            Inventory::default(),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("raw_fish"), 1);
                inventory
            },
        ),
    );

    let result = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::HUNGER)
    };

    assert_eq!(result, Err(ActivityFailureReason::MissingResource));
}

#[test]
fn hunger_need_plan_ignores_ready_to_unload_dried_fish() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(1107),
            "ReadyToUnloadFish",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Hungry", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let workstation = app
        .world_mut()
        .spawn((
            BelongsToSettlement(settlement),
            GridPosition::new(3, 1),
            crate::gameplay::construction::components::WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: 4,
                output_buffer_capacity: 4,
            },
        ))
        .id();
    crate::gameplay::construction::install_workstation_storage_entities(
        app.world_mut(),
        workstation,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::default(),
        [crate::gameplay::construction::workstation::WorkstationWorkbenchState {
            lifecycle:
                crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle::ReadyToUnload,
            assignment: Some(
                crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::DRY_FISH,
                },
            ),
            inventory: {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("dried_fish"), 1);
                inventory
            },
            unattended_process: Some(
                crate::gameplay::construction::workstation::UnattendedRecipeProcess::new(
                    crate::gameplay::crafting::DRY_FISH,
                    GameTimer::new(GameTimeDuration::from_hours(1))
                        .with_elapsed(GameTimeDuration::from_hours(1)),
                    vec![ResourceAmount::new(test_id("dried_fish"), 1)],
                ),
            ),
        }],
    );

    let result = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::HUNGER)
    };

    assert_eq!(result, Err(ActivityFailureReason::MissingResource));
}

#[test]
fn hunger_need_plan_ignores_station_stock_food_inputs() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(1108),
            "StationStockFish",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Hungry", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let workstation = app
        .world_mut()
        .spawn((
            BelongsToSettlement(settlement),
            GridPosition::new(3, 1),
            crate::gameplay::construction::components::WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: 4,
                output_buffer_capacity: 4,
            },
        ))
        .id();
    crate::gameplay::construction::install_workstation_buffer_entities(
        app.world_mut(),
        workstation,
        Some(BelongsToSettlement(settlement)),
        crate::gameplay::construction::workstation::WorkstationBuffers::new(
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("raw_fish"), 1);
                inventory
            },
            Inventory::default(),
        ),
    );

    let result = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::HUNGER)
    };

    assert_eq!(result, Err(ActivityFailureReason::MissingResource));
}

#[test]
fn hunger_need_plan_shape_is_move_pickup_chew_consume_for_barley() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(112),
            "BarleyHungerTest",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Hungry", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let food_source = app
        .world_mut()
        .spawn((
            Name::new("Emergency Barley"),
            BelongsToSettlement(settlement),
            GridPosition::new(3, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("barley_sheaf"),
                    2,
                    crate::gameplay::world::GameTime::default(),
                    &crate::gameplay::world::GameTimeConfig::default(),
                );
                inventory
            },
            StorageAccess::Public,
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::HUNGER).unwrap()
    };

    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(
        steps.len(),
        4,
        "barley hunger plan should have 4 steps: move, pickup, chew, consume"
    );
    assert_eq!(
        steps[0],
        &ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(food_source))
    );
    assert_eq!(
        steps[1],
        &ActivityPrimitive::instant(PickUpFromInventory {
            source: food_source,
            resource: test_id("barley_sheaf"),
            amount: 1,
        })
    );
    let chew = steps[2]
        .as_timed::<ConsumeCarriedResourceWork>()
        .expect("third step should be timed chewing work");
    assert_eq!(chew.resource, test_id("barley_sheaf"));
    assert_eq!(chew.amount, 1);
    assert_eq!(
        chew.duration,
        crate::gameplay::world::GameTimeDuration::from_hours_f32(2.5)
    );
    let consume = steps[3]
        .as_instant::<ConsumeCarriedResource>()
        .expect("final step should be instant consume");
    assert_eq!(consume.resource, test_id("barley_sheaf"));
    assert_eq!(consume.amount, 1);
    assert_eq!(consume.need, need_ids::HUNGER);
    assert_eq!(consume.relief, 70.0);
}

#[test]
fn hunger_need_plan_prefers_farther_normal_food_over_nearer_barley() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(111),
            "HungerPriorityTest",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Hungry", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let barley_source = app
        .world_mut()
        .spawn((
            Name::new("Emergency Barley"),
            BelongsToSettlement(settlement),
            GridPosition::new(1, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("barley_sheaf"),
                    2,
                    crate::gameplay::world::GameTime::default(),
                    &crate::gameplay::world::GameTimeConfig::default(),
                );
                inventory
            },
            StorageAccess::Public,
        ))
        .id();
    let preferred_source = app
        .world_mut()
        .spawn((
            Name::new("Cooked Food"),
            BelongsToSettlement(settlement),
            GridPosition::new(4, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("cooked_fish"),
                    2,
                    crate::gameplay::world::GameTime::default(),
                    &crate::gameplay::world::GameTimeConfig::default(),
                );
                inventory
            },
            StorageAccess::Public,
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::HUNGER).unwrap()
    };

    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(
        steps.len(),
        3,
        "hunger plan should have 3 steps: move, pickup, consume"
    );
    assert_eq!(
        steps[0],
        &ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(preferred_source))
    );
    assert_eq!(
        steps[1],
        &ActivityPrimitive::instant(PickUpFromInventory {
            source: preferred_source,
            resource: test_id("cooked_fish"),
            amount: 1,
        })
    );
    let consume = steps[2]
        .as_instant::<ConsumeCarriedResource>()
        .expect("final step should be instant consume");
    assert_eq!(consume.resource, test_id("cooked_fish"));
    assert_eq!(consume.amount, 1);
    assert_eq!(consume.need, need_ids::HUNGER);
    assert_eq!(consume.relief, 70.0);

    assert_ne!(preferred_source, barley_source);
}

#[test]
fn hunger_need_plan_prefers_preserved_food_over_nearer_barley_and_grain() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(113),
            "PreservedHungerPriorityTest",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Hungry", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let barley_source = app
        .world_mut()
        .spawn((
            Name::new("Emergency Barley"),
            BelongsToSettlement(settlement),
            GridPosition::new(1, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("barley_sheaf"),
                    2,
                    crate::gameplay::world::GameTime::default(),
                    &crate::gameplay::world::GameTimeConfig::default(),
                );
                inventory
            },
            StorageAccess::Public,
        ))
        .id();
    let _grain_source = app
        .world_mut()
        .spawn((
            Name::new("Loose Grain"),
            BelongsToSettlement(settlement),
            GridPosition::new(2, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("barley_grain"),
                    2,
                    crate::gameplay::world::GameTime::default(),
                    &crate::gameplay::world::GameTimeConfig::default(),
                );
                inventory
            },
            StorageAccess::Public,
        ))
        .id();
    let preserved_source = app
        .world_mut()
        .spawn((
            Name::new("Stored Dried Fish"),
            BelongsToSettlement(settlement),
            GridPosition::new(4, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("dried_fish"),
                    2,
                    crate::gameplay::world::GameTime::default(),
                    &crate::gameplay::world::GameTimeConfig::default(),
                );
                inventory
            },
            StorageAccess::Public,
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::HUNGER).unwrap()
    };

    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(steps.len(), 3);
    assert_eq!(
        steps[0],
        &ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(preserved_source))
    );
    assert_eq!(
        steps[1],
        &ActivityPrimitive::instant(PickUpFromInventory {
            source: preserved_source,
            resource: test_id("dried_fish"),
            amount: 1,
        })
    );
    let consume = steps[2]
        .as_instant::<ConsumeCarriedResource>()
        .expect("final step should be instant consume");
    assert_eq!(consume.resource, test_id("dried_fish"));

    assert_ne!(preserved_source, barley_source);
}

#[test]
fn hunger_need_plan_ignores_barley_grain_and_uses_emergency_sheaf_when_needed() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(114),
            "GrainFallbackTest",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Hungry", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let sheaf_source = app
        .world_mut()
        .spawn((
            Name::new("Emergency Barley"),
            BelongsToSettlement(settlement),
            GridPosition::new(4, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("barley_sheaf"),
                    2,
                    crate::gameplay::world::GameTime::default(),
                    &crate::gameplay::world::GameTimeConfig::default(),
                );
                inventory
            },
            StorageAccess::Public,
        ))
        .id();
    let _grain_source = app
        .world_mut()
        .spawn((
            Name::new("Loose Grain"),
            BelongsToSettlement(settlement),
            GridPosition::new(1, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("barley_grain"),
                    2,
                    crate::gameplay::world::GameTime::default(),
                    &crate::gameplay::world::GameTimeConfig::default(),
                );
                inventory
            },
            StorageAccess::Public,
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::HUNGER).unwrap()
    };

    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(steps.len(), 4);
    assert_eq!(
        steps[0],
        &ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(sheaf_source))
    );
    assert_eq!(
        steps[1],
        &ActivityPrimitive::instant(PickUpFromInventory {
            source: sheaf_source,
            resource: test_id("barley_sheaf"),
            amount: 1,
        })
    );
    let chew = steps[2]
        .as_timed::<ConsumeCarriedResourceWork>()
        .expect("third step should be timed chewing work");
    assert_eq!(chew.resource, test_id("barley_sheaf"));
    let consume = steps[3]
        .as_instant::<ConsumeCarriedResource>()
        .expect("final step should be instant consume");
    assert_eq!(consume.resource, test_id("barley_sheaf"));
}

#[test]
fn hunger_need_plan_uses_workstation_output_meals_when_authored_default_has_no_fetchable_public_ready_food()
 {
    let navigation = NavigationGrid::new(UVec2::new(12, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let citizen;
    let stash;
    let drying_rack;
    {
        let world = app.world_mut();
        let mut fixture = crate::gameplay::testing::fixtures::SettlementFixtureBuilder::new(
            world,
            SettlementId::new(115),
            "StrandedOutputBaseline",
        );
        citizen = fixture.citizen("Hungry", GridPosition::new(0, 1));
        stash = fixture.public_storage(GridPosition::new(2, 1), 80);
        drying_rack = fixture.building(building_kind("drying_rack"), GridPosition::new(6, 1));
    }
    let mut needs = Needs::default();
    let hunger = needs.get(need_ids::HUNGER);
    let non_critical_hunger = hunger.critical_threshold - 1.0;
    needs.get_mut(need_ids::HUNGER).current = non_critical_hunger;
    app.world_mut().entity_mut(citizen).insert(needs);

    run_update_step(&mut app);

    {
        let world = app.world_mut();
        world
            .get_mut::<Inventory>(stash)
            .unwrap()
            .add_stable(test_id("raw_fish"), 2);
        let drying_rack_output =
            crate::gameplay::construction::workstation_buffer_entities(&*world, drying_rack)
                .expect("drying rack should expose workstation output buffer")
                .output();
        world
            .get_mut::<Inventory>(drying_rack_output)
            .unwrap()
            .add_stable(test_id("dried_fish"), 1);
    }

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::HUNGER)
            .expect("dried workstation output should satisfy hunger")
    };
    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(steps.len(), 3);
    assert_eq!(
        steps[0],
        &ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(drying_rack))
    );
    assert_eq!(
        steps[1],
        &ActivityPrimitive::instant(PickUpFromWorkstationOutput {
            workstation: drying_rack,
            resource: test_id("dried_fish"),
            amount: 1,
        })
    );
    let consume = steps[2]
        .as_instant::<ConsumeCarriedResource>()
        .expect("final step should consume the carried workstation-output meal");
    assert_eq!(consume.resource, test_id("dried_fish"));
    let parts = plan.into_runtime_parts();
    let reservations = parts
        .reservations
        .expect("workstation output hunger plan should reserve the selected meal");
    assert_eq!(
        reservations.source_requests,
        vec![ReservationRequest {
            target: drying_rack,
            resource: test_id("dried_fish"),
            amount: 1,
            kind: ReservationKind::Source,
            purpose: reservation_purposes::WORKSTATION_OUTPUT_SOURCE,
        }]
    );
    assert_eq!(
        app.world()
            .entity(stash)
            .get::<Inventory>()
            .expect("public storage should exist")
            .amount(test_id("raw_fish")),
        2,
        "raw fish in public storage should not count as directly edible hunger food"
    );
    assert_eq!(
        crate::gameplay::construction::workstation_output_inventory(app.world(), drying_rack)
            .expect("drying rack output buffer should exist")
            .amount(test_id("dried_fish")),
        1,
        "planning should reserve workstation output without mutating the output buffer"
    );
}

#[test]
fn hunger_need_plan_prefers_public_ready_meals_over_output_when_authored_default_has_fetchable_public_food()
 {
    let navigation = NavigationGrid::new(UVec2::new(12, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let citizen;
    let stash;
    let drying_rack;
    {
        let world = app.world_mut();
        let mut fixture = crate::gameplay::testing::fixtures::SettlementFixtureBuilder::new(
            world,
            SettlementId::new(1150),
            "PublicReadySuppressesOutputMeals",
        );
        citizen = fixture.citizen("Hungry", GridPosition::new(0, 1));
        stash = fixture.public_storage(GridPosition::new(2, 1), 80);
        drying_rack = fixture.building(building_kind("drying_rack"), GridPosition::new(6, 1));
    }
    app.world_mut()
        .entity_mut(citizen)
        .insert(Needs::default().with_current(need_ids::HUNGER, 100.0));

    run_update_step(&mut app);

    {
        let world = app.world_mut();
        world
            .get_mut::<Inventory>(stash)
            .unwrap()
            .add_stable(test_id("dried_fish"), 1);
        workstation_output_inventory_mut(world, drying_rack).add_stable(test_id("cooked_fish"), 1);
    }

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::HUNGER)
            .expect("authored default should keep public ready meals ahead of direct output eating")
    };
    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(
        steps[0],
        &ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(stash))
    );
    assert_eq!(
        steps[1],
        &ActivityPrimitive::instant(PickUpFromInventory {
            source: stash,
            resource: test_id("dried_fish"),
            amount: 1,
        })
    );
    let consume = steps
        .last()
        .expect("hunger plan should end by consuming the carried public meal")
        .as_instant::<ConsumeCarriedResource>()
        .expect("final step should consume the carried public meal");
    assert_eq!(consume.resource, test_id("dried_fish"));
    let parts = plan.into_runtime_parts();
    let reservations = parts
        .reservations
        .expect("public hunger plan should reserve the selected public meal");
    assert_eq!(
        reservations.source_requests,
        vec![ReservationRequest {
            target: stash,
            resource: test_id("dried_fish"),
            amount: 1,
            kind: ReservationKind::Source,
            purpose: reservation_purposes::FOOD_SOURCE,
        }]
    );
}

#[test]
fn hunger_need_plan_ignores_workstation_output_meals_when_policy_disables_local_output_meals() {
    let navigation = NavigationGrid::new(UVec2::new(12, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let citizen;
    let stash;
    let drying_rack;
    {
        let world = app.world_mut();
        let mut fixture = crate::gameplay::testing::fixtures::SettlementFixtureBuilder::new(
            world,
            SettlementId::new(1151),
            "DisabledOutputMeals",
        );
        citizen = fixture.citizen("Hungry", GridPosition::new(0, 1));
        stash = fixture.public_storage(GridPosition::new(2, 1), 80);
        drying_rack = fixture.building(building_kind("drying_rack"), GridPosition::new(6, 1));
    }
    app.world_mut()
        .entity_mut(citizen)
        .insert(Needs::default().with_current(need_ids::HUNGER, 100.0));

    let mut policy_asset =
        crate::gameplay::catalog::economy_policy::load_economy_policy_asset_from_assets()
            .expect("tests should load the authored economy policy");
    policy_asset.food_consumption.local_output_meals =
        crate::gameplay::catalog::economy_policy::LocalOutputMealPolicyAsset::Disabled;
    app.world_mut().insert_resource(
        EconomyPolicy::from_asset(
            policy_asset,
            &crate::prelude::test_resource_catalog(),
            &crate::gameplay::economy::test_support::test_node_catalog(),
        )
        .expect("tests should compile the disabled local-output policy"),
    );

    run_update_step(&mut app);

    {
        let world = app.world_mut();
        world
            .get_mut::<Inventory>(stash)
            .unwrap()
            .add_stable(test_id("raw_fish"), 2);
        workstation_output_inventory_mut(world, drying_rack).add_stable(test_id("dried_fish"), 1);
    }

    let err = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::HUNGER)
            .expect_err("disabled local-output policy should refuse workstation meals")
    };
    assert_eq!(err, ActivityFailureReason::MissingResource);
}

#[test]
fn hunger_need_plan_prefers_public_cooked_fish_over_workstation_dried_fish() {
    let navigation = NavigationGrid::new(UVec2::new(12, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let citizen;
    let stash;
    let drying_rack;
    {
        let world = app.world_mut();
        let mut fixture = crate::gameplay::testing::fixtures::SettlementFixtureBuilder::new(
            world,
            SettlementId::new(116),
            "PublicCookedVsOutputDried",
        );
        citizen = fixture.citizen("Hungry", GridPosition::new(0, 1));
        stash = fixture.public_storage(GridPosition::new(2, 1), 80);
        drying_rack = fixture.building(building_kind("drying_rack"), GridPosition::new(6, 1));
    }

    run_update_step(&mut app);

    {
        let world = app.world_mut();
        world
            .get_mut::<Inventory>(stash)
            .unwrap()
            .add_stable(test_id("cooked_fish"), 1);
        workstation_output_inventory_mut(world, drying_rack).add_stable(test_id("dried_fish"), 1);
    }

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::HUNGER)
            .expect("cooked public fish should satisfy hunger")
    };
    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(
        steps[0],
        &ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(stash))
    );
    assert_eq!(
        steps[1],
        &ActivityPrimitive::instant(PickUpFromInventory {
            source: stash,
            resource: test_id("cooked_fish"),
            amount: 1,
        })
    );
}

#[test]
fn hunger_need_plan_prefers_farther_higher_preference_food_across_source_classes() {
    let navigation = NavigationGrid::new(UVec2::new(14, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let citizen;
    let stash;
    let drying_rack;
    {
        let world = app.world_mut();
        let mut fixture = crate::gameplay::testing::fixtures::SettlementFixtureBuilder::new(
            world,
            SettlementId::new(117),
            "FarCookedVsNearDried",
        );
        citizen = fixture.citizen("Hungry", GridPosition::new(0, 1));
        stash = fixture.public_storage(GridPosition::new(10, 1), 80);
        drying_rack = fixture.building(building_kind("drying_rack"), GridPosition::new(2, 1));
    }

    run_update_step(&mut app);

    {
        let world = app.world_mut();
        world
            .get_mut::<Inventory>(stash)
            .unwrap()
            .add_stable(test_id("cooked_fish"), 1);
        workstation_output_inventory_mut(world, drying_rack).add_stable(test_id("dried_fish"), 1);
    }

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::HUNGER)
            .expect("higher-preference cooked fish should win even when farther away")
    };
    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(
        steps[0],
        &ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(stash))
    );
    assert_eq!(
        steps[1],
        &ActivityPrimitive::instant(PickUpFromInventory {
            source: stash,
            resource: test_id("cooked_fish"),
            amount: 1,
        })
    );
}

#[test]
fn rest_need_plan_without_shelter_is_rest_only() {
    let navigation = NavigationGrid::new(UVec2::new(4, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(111),
            "RestNoShelter",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Tired", settlement),
            GridPosition::new(1, 1),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::REST).unwrap()
    };

    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(steps.len(), 1, "rest without shelter should have 1 step");
    assert_eq!(
        steps[0].as_timed::<RestWork>(),
        Some(&expected_citizen_rest_work(
            0.0,
            RestRecoveryContext::InPlace
        ))
    );
}

#[test]
fn rest_need_plan_with_enterable_shelter_is_move_enter_rest_exit() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(112),
            "RestWithShelter",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Tired", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let hut = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("hut")),
            GridPosition::new(3, 1),
            Enterable,
        ))
        .id();

    run_update_step(&mut app);
    let hut_quality = planned_shelter_rest_quality_for_test(&mut app, citizen, hut);

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::REST).unwrap()
    };

    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(
        steps.len(),
        4,
        "rest with enterable shelter should have 4 steps"
    );
    assert_eq!(
        steps[0],
        &ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(hut))
    );
    assert_eq!(
        steps[1],
        &ActivityPrimitive::instant(EnterBuilding { building: hut })
    );
    assert_eq!(
        steps[2].as_timed::<RestWork>(),
        Some(&expected_citizen_rest_work(
            0.0,
            RestRecoveryContext::Shelter {
                quality: hut_quality,
                residence: false,
                crowding_multiplier: 1.0,
            },
        ))
    );
    assert_eq!(
        steps[3],
        &ActivityPrimitive::instant(ExitBuilding { building: hut })
    );
}

#[test]
fn carry_recovery_falls_back_to_delivery_target_when_storage_full() {
    let navigation = NavigationGrid::new(UVec2::new(12, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(113),
            "RecoveryFallback",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Carrier", settlement),
            GridPosition::new(0, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 3);
                inventory
            },
            StorageAccess::InTransit,
        ))
        .id();
    // Create a full storage (no capacity for more sticks)
    app.world_mut().spawn((
        Name::new("Full Storage"),
        BelongsToSettlement(settlement),
        GridPosition::new(4, 1),
        Inventory::default(),
        StorageAccess::Public,
        PublicStorageCapacity(0), // Full!
    ));
    // Create a construction site that needs sticks
    let site = spawn_construction_site_with_inventory(
        &mut app,
        settlement,
        "Campfire Site",
        GridPosition::new(8, 1),
        building_kind("campfire"),
        0,
    );

    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Return sticks", settlement),
            JobKind::HaulToPublicStorage,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(citizen)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobResourceAmount {
                resource: test_id("sticks"),
                amount: 3,
            },
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Hauling, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    // Should fall back to construction site
    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(steps.len(), 2, "recovery fallback should have 2 steps");
    assert!(matches!(
        steps[0],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));
    assert_eq!(
        steps[1],
        &ActivityPrimitive::instant(DepositToConstruction {
            site,
            resource: test_id("sticks"),
            amount: 3
        })
    );
}

#[test]
fn timber_tree_woodcutting_plan_fails_without_required_stone_axe() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(114),
            "WoodcutNoAxe",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Woodcutter", GridPosition::new(0, 1));
    spawn_public_stash(&mut app, settlement, GridPosition::new(6, 1), 0);
    let node = spawn_resource_node_with_facets(
        &mut app,
        "Timber Tree",
        GridPosition::new(2, 1),
        node_kinds::TIMBER_TREE,
        &[HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("wood_logs"), 5),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: Some(HarvestWorkProfile::new(fixed_steps_duration(50)).with_tool(
                HarvestToolProfile::new(test_id("stone_axe"), true, fixed_steps_duration(50)),
            )),
        }],
    );

    let job = spawn_claimed_harvest_job(
        &mut app,
        settlement,
        "Woodcut",
        node,
        citizen,
        test_id("wood_logs"),
        1,
    );

    let result = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job)
    };

    assert_eq!(result, Err(ActivityFailureReason::MissingResource));
}

#[test]
fn timber_tree_woodcutting_plan_with_stone_axe_has_pickup_work_harvest_deposit_return_steps() {
    let navigation = NavigationGrid::new(UVec2::new(12, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(115),
            "WoodcutWithAxe",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Woodcutter", GridPosition::new(0, 1));
    let _tool_stash = spawn_public_named_tool_stash(
        &mut app,
        settlement,
        "Axe Stash",
        GridPosition::new(1, 1),
        test_id("stone_axe"),
        1,
    );
    spawn_public_stash(&mut app, settlement, GridPosition::new(8, 1), 0);
    let node = spawn_resource_node_with_facets(
        &mut app,
        "Timber Tree",
        GridPosition::new(4, 1),
        node_kinds::TIMBER_TREE,
        &[HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("wood_logs"), 5),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: Some(HarvestWorkProfile::new(fixed_steps_duration(50)).with_tool(
                HarvestToolProfile::new(test_id("stone_axe"), true, fixed_steps_duration(50)),
            )),
        }],
    );

    let job = spawn_claimed_harvest_job(
        &mut app,
        settlement,
        "Woodcut",
        node,
        citizen,
        test_id("wood_logs"),
        1,
    );

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    // With required tool: ToolPickup (Move+Pickup) -> MoveToSource -> PerformWork -> Harvest -> MoveToStorage -> Deposit -> ToolReturn
    let steps: Vec<_> = plan.steps().iter().collect();
    assert!(
        steps.len() >= 7,
        "woodcutting with stone_axe should have at least 7 steps, got {:?}",
        steps
    );

    // Tool pickup steps
    assert!(matches!(
        steps[0],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));
    assert!(
        steps[1]
            .as_instant::<PickUpFromInventory>()
            .is_some_and(|i| i.resource == test_id("stone_axe"))
    );

    // Move to source
    assert!(matches!(
        steps[2],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));

    // Perform harvest work
    assert!(steps[3].as_timed::<HarvestWork>().is_some_and(|h| {
        h.resource == test_id("wood_logs")
            && h.amount == 1
            && h.duration == fixed_steps_duration(50)
    }));

    // Harvest from node
    assert!(steps[4].is_instant::<HarvestFromNode>());

    // Move to storage and deposit wood_logs
    assert!(matches!(
        steps[5],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));
    assert!(steps[6].is_instant::<DepositToPublicStorage>());

    // Return stone_axe to storage
    assert!(steps[7].is_instant::<DepositToPublicStorage>());
}
