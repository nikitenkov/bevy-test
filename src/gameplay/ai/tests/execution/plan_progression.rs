use super::*;
use crate::prelude::FieldWorkStep;

fn spawn_prepared_field(app: &mut App, settlement: Entity, cells: [GridPosition; 2]) -> Entity {
    let footprint = crate::gameplay::farming::FieldFootprint::from_cells(cells);
    let mut field_cells = crate::gameplay::farming::FieldCellStates::from_footprint(
        &footprint,
        crate::gameplay::world::Season::Spring,
    );
    for cell in field_cells.iter_mut() {
        *cell.lifecycle_stage_mut() = crate::gameplay::farming::FieldLifecycleStage::Prepared;
    }
    let projection = crate::gameplay::farming::project_field_aggregate_from_cells(
        &field_cells,
        crate::gameplay::world::Season::Spring,
    );
    let field = app
        .world_mut()
        .spawn((
            crate::gameplay::farming::CultivatedField,
            BelongsToSettlement(settlement),
            crate::gameplay::farming::FieldCrop(
                crate::gameplay::farming::CropId::from_authored_key("barley"),
            ),
            footprint,
            projection.stage,
            projection.work_state,
            projection.harvest_state,
            field_cells,
        ))
        .id();
    field
}

#[test]
fn movement_completion_advances_plan_to_next_step() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(400), "Test"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Mover", GridPosition::new(0, 1));
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Test job", settlement),
            JobKind::Harvest,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let target = app
        .world_mut()
        .spawn((
            Name::new("Target"),
            BelongsToSettlement(settlement),
            GridPosition::new(3, 1),
            Inventory::default(),
            StorageAccess::Public,
        ))
        .id();

    run_update_step(&mut app);

    // Create a multi-step plan with movement followed by two instant primitives
    // (need 3 steps so advancing doesn't finish the plan)
    let plan = CurrentActivityPlan::new(
        ActivityPlanOwner::Job(job),
        vec![
            ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(target)),
            ActivityPrimitive::instant(Drink {
                need: need_ids::THIRST,
                relief: 10.0,
            }),
            ActivityPrimitive::instant(Forage {
                need: need_ids::HUNGER,
                relief: 20.0,
            }),
        ],
    );
    // Set intention first so the Replace observer fires before the plan is inserted.
    app.world_mut()
        .entity_mut(citizen)
        .insert(CurrentIntention::ExecuteSettlementJob(job));
    app.world_mut().entity_mut(citizen).insert(plan);

    // Verify plan was inserted correctly
    assert!(
        app.world()
            .entity(citizen)
            .contains::<CurrentActivityPlan>(),
        "plan should exist after insertion"
    );
    assert_eq!(
        app.world()
            .entity(citizen)
            .get::<CurrentActivityPlan>()
            .unwrap()
            .current(),
        Some(&ActivityPrimitive::Movement(
            MovementPrimitive::MoveToEntity(target)
        )),
        "current primitive should be MoveToEntity"
    );

    // Simulate movement completion
    app.world_mut()
        .resource_mut::<Messages<MovementPrimitiveCompleted>>()
        .write(MovementPrimitiveCompleted {
            agent: citizen,
            approach_cell: GridPosition::new(2, 1),
        });

    // Run the navigation result consumer (runs in FixedUpdate)
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    // Verify plan advanced to next step
    let plan = app
        .world()
        .entity(citizen)
        .get::<CurrentActivityPlan>()
        .expect("plan should exist");
    assert_eq!(
        plan.current(),
        Some(&ActivityPrimitive::instant(Drink {
            need: need_ids::THIRST,
            relief: 10.0,
        })),
        "plan should advance to Drink primitive after movement completion"
    );
}

#[test]
fn instant_completion_advances_plan_to_next_step() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(401), "Test"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Actor", GridPosition::new(0, 1));
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Test job", settlement),
            JobKind::Harvest,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();

    run_update_step(&mut app);

    // Create a multi-step plan with multiple instant primitives
    // (need 3 steps so advancing doesn't finish the plan)
    let plan = CurrentActivityPlan::new(
        ActivityPlanOwner::Job(job),
        vec![
            ActivityPrimitive::instant(Drink {
                need: need_ids::THIRST,
                relief: 10.0,
            }),
            ActivityPrimitive::instant(Forage {
                need: need_ids::HUNGER,
                relief: 20.0,
            }),
            ActivityPrimitive::instant(Drink {
                need: need_ids::THIRST,
                relief: 30.0,
            }),
        ],
    );
    // Set intention first so the Replace observer fires before the plan is inserted.
    app.world_mut()
        .entity_mut(citizen)
        .insert(CurrentIntention::ExecuteSettlementJob(job));
    app.world_mut().entity_mut(citizen).insert(plan);

    // Run one fixed step so the instant primitive executes and emits its completion message.
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    // Verify plan advanced to next step
    let plan = app
        .world()
        .entity(citizen)
        .get::<CurrentActivityPlan>()
        .expect("plan should exist");
    assert_eq!(
        plan.current(),
        Some(&ActivityPrimitive::instant(Forage {
            need: need_ids::HUNGER,
            relief: 20.0,
        })),
        "plan should advance to Forage primitive after Drink completion"
    );
}

#[test]
fn movement_completion_finishes_plan_on_final_step() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(402), "Test"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Mover", GridPosition::new(0, 1));
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Test job", settlement),
            JobKind::Harvest,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let target = app
        .world_mut()
        .spawn((
            Name::new("Target"),
            BelongsToSettlement(settlement),
            GridPosition::new(3, 1),
            Inventory::default(),
            StorageAccess::Public,
        ))
        .id();

    run_update_step(&mut app);

    // Create a single-step movement plan owned by a job
    let plan = CurrentActivityPlan::new(
        ActivityPlanOwner::Job(job),
        vec![ActivityPrimitive::Movement(
            MovementPrimitive::MoveToEntity(target),
        )],
    );
    // Set intention first so the Replace observer fires before the plan is inserted.
    app.world_mut()
        .entity_mut(citizen)
        .insert(CurrentIntention::ExecuteSettlementJob(job));
    app.world_mut().entity_mut(citizen).insert(plan);

    // Simulate movement completion
    app.world_mut()
        .resource_mut::<Messages<MovementPrimitiveCompleted>>()
        .write(MovementPrimitiveCompleted {
            agent: citizen,
            approach_cell: GridPosition::new(2, 1),
        });

    // Run the navigation result consumer (runs in FixedUpdate)
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    // Verify plan was removed and job marked completed
    let citizen_ref = app.world().entity(citizen);
    assert!(
        !citizen_ref.contains::<CurrentActivityPlan>(),
        "plan should be removed after final step completion"
    );
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle),
        "intention should reset to Idle after plan completion"
    );
    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed),
        "job should be marked Completed"
    );
}

#[test]
fn instant_completion_finishes_plan_on_final_step() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(403), "Test"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Actor", GridPosition::new(0, 1));
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Test job", settlement),
            JobKind::Harvest,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();

    run_update_step(&mut app);

    // Create a single-step instant plan owned by a job
    let plan = CurrentActivityPlan::new(
        ActivityPlanOwner::Job(job),
        vec![ActivityPrimitive::instant(Drink {
            need: need_ids::THIRST,
            relief: 10.0,
        })],
    );
    // Set intention first so the Replace observer fires before the plan is inserted.
    app.world_mut()
        .entity_mut(citizen)
        .insert(CurrentIntention::ExecuteSettlementJob(job));
    app.world_mut().entity_mut(citizen).insert(plan);

    // Simulate instant primitive completion
    app.world_mut().trigger(ActivityStepCompleted {
        entity: citizen,
        completed_job: None,
    });

    // Run the observer (immediate) - although it might still need a step if it depends on other systems
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    // Verify plan was removed and job marked completed
    let citizen_ref = app.world().entity(citizen);
    assert!(
        !citizen_ref.contains::<CurrentActivityPlan>(),
        "plan should be removed after final step completion"
    );
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle),
        "intention should reset to Idle after plan completion"
    );
    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed),
        "job should be marked Completed"
    );
}

#[test]
fn completed_roam_plan_returns_worker_to_open_job_selection() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(404), "Scout"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Scout", GridPosition::new(0, 1));
    spawn_public_named_tool_stash(
        &mut app,
        settlement,
        "Shared Stash",
        GridPosition::new(5, 1),
        test_id("sticks"),
        0,
    );

    crate::gameplay::world::testing::exploration::reveal_entire_world_for_tests(app.world_mut());
    run_update_step(&mut app);

    let roam_plan = CurrentActivityPlan::new(
        ActivityPlanOwner::Roam,
        vec![ActivityPrimitive::Movement(MovementPrimitive::MoveToArea(
            GridRect::new(1, 1, 1, 1),
        ))],
    );
    app.world_mut()
        .entity_mut(citizen)
        .insert(CurrentIntention::Roam);
    app.world_mut().entity_mut(citizen).insert(roam_plan);

    app.world_mut()
        .resource_mut::<Messages<MovementPrimitiveCompleted>>()
        .write(MovementPrimitiveCompleted {
            agent: citizen,
            approach_cell: GridPosition::new(1, 1),
        });

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let citizen_ref = app.world().entity(citizen);
    assert!(!citizen_ref.contains::<CurrentActivityPlan>());
    assert!(!citizen_ref.contains::<MoveToTarget>());
    assert!(!citizen_ref.contains::<NavigationRoute>());
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );

    let node = spawn_resource_node_with_facets(
        &mut app,
        "Sticks",
        GridPosition::new(3, 1),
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
    let source = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
        app.world_mut(),
        |resolver| resolver.harvest_source_primary_facet_entity(node),
    )
    .expect("node facet should exist");
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Harvest", settlement),
            JobKind::Harvest,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(source)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobResourceAmount {
                resource: test_id("sticks"),
                amount: 3,
            },
            JobPriorityInputs::new(WorkCategory::Gathering, 1, 1),
        ))
        .id();

    for _ in 0..3 {
        run_fixed_steps(&mut app, 1, Duration::from_secs(1));
        if app.world().entity(job).get::<ClaimedByWorker>() == Some(&ClaimedByWorker(citizen)) {
            break;
        }
    }

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(job))
    );
    assert_eq!(
        app.world().entity(job).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(citizen))
    );
}

#[test]
fn field_session_completes_each_job_after_its_cell_succeeds() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    app.add_plugins(crate::gameplay::farming::FarmingPlugin);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(910),
            "Field Session",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Farmer", GridPosition::new(0, 1));
    let first_cell = GridPosition::new(2, 1);
    let second_cell = GridPosition::new(3, 1);
    let field = spawn_prepared_field(&mut app, settlement, [first_cell, second_cell]);
    let first_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Sow first cell", settlement),
            JobKind::FieldWork,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let second_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Sow second cell", settlement),
            JobKind::FieldWork,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let mut inventory = Inventory::default();
    inventory.add_stable(test_id("barley_grain"), 1);
    app.world_mut().entity_mut(citizen).insert(inventory);

    let plan = CurrentActivityPlan::new(
        ActivityPlanOwner::session([first_job, second_job]),
        vec![
            ActivityPrimitive::instant(ApplyFieldWork {
                field,
                target_cell: first_cell,
                step: FieldWorkStep::Sowing,
                completed_job: Some(first_job),
                seed: Some(FieldWorkSeed {
                    resource: test_id("barley_grain"),
                    amount: 1,
                }),
                output: None,
            }),
            ActivityPrimitive::instant(ApplyFieldWork {
                field,
                target_cell: second_cell,
                step: FieldWorkStep::Sowing,
                completed_job: Some(second_job),
                seed: Some(FieldWorkSeed {
                    resource: test_id("barley_grain"),
                    amount: 1,
                }),
                output: None,
            }),
        ],
    );
    app.world_mut()
        .entity_mut(citizen)
        .insert(CurrentIntention::ExecuteSettlementJob(first_job));
    app.world_mut().entity_mut(citizen).insert(plan);

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let plan = app
        .world()
        .entity(citizen)
        .get::<CurrentActivityPlan>()
        .expect("session plan should continue after the first completed cell");
    assert_eq!(plan.completed_jobs(), &[first_job]);
    assert_eq!(
        plan.current(),
        Some(&ActivityPrimitive::instant(ApplyFieldWork {
            field,
            target_cell: second_cell,
            step: FieldWorkStep::Sowing,
            completed_job: Some(second_job),
            seed: Some(FieldWorkSeed {
                resource: test_id("barley_grain"),
                amount: 1,
            }),
            output: None,
        }))
    );
    assert_eq!(
        app.world().entity(first_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
    assert!(
        app.world()
            .entity(first_job)
            .get::<ClaimedByWorker>()
            .is_none()
    );
    assert_eq!(
        app.world().entity(second_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Claimed)
    );
    assert_eq!(
        app.world().entity(second_job).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(citizen))
    );
    let field_cells = app
        .world()
        .get::<crate::gameplay::farming::FieldCellStates>(field)
        .expect("field cells should remain on the field");
    assert_eq!(
        field_cells
            .get(first_cell)
            .expect("first cell should exist")
            .lifecycle_stage(),
        crate::gameplay::farming::FieldLifecycleStage::Sown
    );
    assert_eq!(
        field_cells
            .get(second_cell)
            .expect("second cell should exist")
            .lifecycle_stage(),
        crate::gameplay::farming::FieldLifecycleStage::Prepared
    );

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let citizen_ref = app.world().entity(citizen);
    assert!(
        !citizen_ref.contains::<CurrentActivityPlan>(),
        "the session plan should be abandoned after the second cell fails in the same session"
    );
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
    assert_eq!(
        app.world().entity(first_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed),
        "the first cell job must stay completed after later failure"
    );
    assert!(
        app.world()
            .entity(first_job)
            .get::<ClaimedByWorker>()
            .is_none()
    );
    assert_eq!(
        app.world().entity(second_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Blocked),
        "the remaining claimed job should be blocked by the failed second cell"
    );
    assert!(
        app.world()
            .entity(second_job)
            .get::<ClaimedByWorker>()
            .is_none()
    );
    let field_cells = app
        .world()
        .get::<crate::gameplay::farming::FieldCellStates>(field)
        .expect("field cells should remain on the field");
    assert_eq!(
        field_cells
            .get(first_cell)
            .expect("first cell should exist")
            .lifecycle_stage(),
        crate::gameplay::farming::FieldLifecycleStage::Sown
    );
    assert_eq!(
        field_cells
            .get(second_cell)
            .expect("second cell should exist")
            .lifecycle_stage(),
        crate::gameplay::farming::FieldLifecycleStage::Prepared
    );
}

#[test]
fn navigation_completion_messages_are_ignored_when_the_plan_is_not_on_a_movement_step() {
    let mut app = App::new();
    app.add_message::<MovementPrimitiveCompleted>().add_systems(
        FixedUpdate,
        crate::gameplay::ai::execution::consume_navigation_activity_results,
    );

    let citizen = app
        .world_mut()
        .spawn((
            LivingAgent,
            CurrentActivityPlan::new(
                ActivityPlanOwner::Need(need_ids::THIRST),
                vec![ActivityPrimitive::instant(Drink {
                    need: need_ids::THIRST,
                    relief: 10.0,
                })],
            ),
        ))
        .id();

    app.world_mut()
        .resource_mut::<Messages<MovementPrimitiveCompleted>>()
        .write(MovementPrimitiveCompleted {
            agent: citizen,
            approach_cell: GridPosition::new(1, 1),
        });

    app.world_mut().run_schedule(FixedUpdate);

    let plan = app
        .world()
        .entity(citizen)
        .get::<CurrentActivityPlan>()
        .expect("plan should remain in place");
    assert_eq!(
        plan.current(),
        Some(&ActivityPrimitive::instant(Drink {
            need: need_ids::THIRST,
            relief: 10.0,
        })),
        "stale movement completions should not advance non-movement steps"
    );
}

#[test]
fn abandonment_messages_are_ignored_after_the_agent_has_no_plan_to_abandon() {
    let navigation = NavigationGrid::new(UVec2::new(4, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(909), "Stale"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Aster", settlement),
            CurrentIntention::Idle,
        ))
        .id();
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Claimed job", settlement),
            JobKind::Harvest,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();

    app.world_mut()
        .resource_mut::<Messages<PlanAbandonment>>()
        .write(PlanAbandonment {
            agent: citizen,
            reason: ActivityFailureReason::InvalidDestination,
            lifecycle: JobLifecycle::Blocked,
        });

    let mut schedule = Schedule::default();
    schedule.add_systems(crate::gameplay::ai::recovery::consume_plan_abandonment_results);
    schedule.run(app.world_mut());

    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Claimed),
        "stale abandonment messages should not mutate unrelated claimed jobs"
    );
    assert_eq!(
        app.world().entity(job).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(citizen)),
        "stale abandonment messages should not clear an unrelated claimant"
    );
}

// ============================================================================
// Carry-Recovery Behavior Tests
// ============================================================================

#[test]
fn instant_failure_triggers_carry_recovery_with_inventory() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(404), "Test"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Actor", GridPosition::new(0, 1));
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Test job", settlement),
            JobKind::Harvest,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();

    run_update_step(&mut app);

    // Give citizen inventory
    app.world_mut().entity_mut(citizen).insert({
        let mut inv = Inventory::default();
        inv.add_at_time(
            test_id("raw_fish"),
            3,
            crate::gameplay::world::GameTime::default(),
            &crate::gameplay::world::GameTimeConfig::default(),
        );
        inv
    });

    // Create a plan
    let plan = CurrentActivityPlan::new(
        ActivityPlanOwner::Job(job),
        vec![ActivityPrimitive::instant(DepositToPublicStorage {
            destination: Entity::from_bits(999999), // Invalid destination
            resource: test_id("raw_fish"),
            amount: 3,
        })],
    );
    app.world_mut().entity_mut(citizen).insert(plan);

    // Simulate instant primitive failure
    app.world_mut()
        .resource_mut::<Messages<PlanAbandonment>>()
        .write(PlanAbandonment {
            agent: citizen,
            reason: ActivityFailureReason::InvalidDestination,
            lifecycle: JobLifecycle::Blocked,
        });

    // Run the instant result consumer (runs in FixedUpdate Ai phase), then a second step so
    // the carry state request inserted in the Ai phase is processed in the Economy phase.
    run_fixed_steps(&mut app, 2, Duration::from_secs(1));

    // Verify carry recovery was triggered
    let citizen_ref = app.world().entity(citizen);
    assert!(
        citizen_ref.contains::<NeedsPublicStorageHauling>(),
        "citizen should be marked for public storage recovery when failing with inventory"
    );
    assert_eq!(
        citizen_ref.get::<StorageAccess>(),
        Some(&StorageAccess::InTransit),
        "storage access should be InTransit for recovery"
    );
    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Blocked),
        "job should be marked Blocked after failure"
    );
}

#[test]
fn instant_failure_no_carry_recovery_without_inventory() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(405), "Test"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Actor", GridPosition::new(0, 1));
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Test job", settlement),
            JobKind::Harvest,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();

    run_update_step(&mut app);

    // No inventory for citizen

    // Create a plan
    let plan = CurrentActivityPlan::new(
        ActivityPlanOwner::Job(job),
        vec![ActivityPrimitive::instant(DepositToPublicStorage {
            destination: Entity::from_bits(999999), // Invalid destination
            resource: test_id("raw_fish"),
            amount: 3,
        })],
    );
    app.world_mut().entity_mut(citizen).insert(plan);

    // Simulate instant primitive failure
    app.world_mut()
        .resource_mut::<Messages<PlanAbandonment>>()
        .write(PlanAbandonment {
            agent: citizen,
            reason: ActivityFailureReason::InvalidDestination,
            lifecycle: JobLifecycle::Blocked,
        });

    // Run the instant result consumer (runs in FixedUpdate)
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    // Verify no carry recovery was triggered
    let citizen_ref = app.world().entity(citizen);
    assert!(
        !citizen_ref.contains::<NeedsPublicStorageHauling>(),
        "citizen should NOT be marked for recovery when failing without inventory"
    );
    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Blocked),
        "job should be marked Blocked after failure"
    );
}

#[test]
fn movement_failure_triggers_carry_recovery_with_inventory() {
    let navigation = NavigationGridBuilder::new(UVec2::new(6, 5), 1)
        .terrain_rect(
            GridRect::new(2, 0, 1, 5),
            TerrainRegistry::shared().boundary(),
        )
        .build();
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(406), "Test"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Mover", GridPosition::new(0, 2));
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Test job", settlement),
            JobKind::Harvest,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let target = app
        .world_mut()
        .spawn((
            Name::new("Target"),
            BelongsToSettlement(settlement),
            GridPosition::new(4, 2),
            Inventory::default(),
            StorageAccess::Public,
        ))
        .id();

    run_update_step(&mut app);

    // Give citizen inventory
    app.world_mut().entity_mut(citizen).insert({
        let mut inv = Inventory::default();
        inv.add_at_time(
            test_id("raw_fish"),
            3,
            crate::gameplay::world::GameTime::default(),
            &crate::gameplay::world::GameTimeConfig::default(),
        );
        inv
    });

    // Create a movement plan
    let plan = CurrentActivityPlan::new(
        ActivityPlanOwner::Job(job),
        vec![ActivityPrimitive::Movement(
            MovementPrimitive::MoveToEntity(target),
        )],
    );
    app.world_mut()
        .resource_mut::<Messages<PlanAbandonment>>()
        .clear();
    app.world_mut()
        .entity_mut(citizen)
        .insert((plan, CurrentIntention::ExecuteSettlementJob(job)));

    // Run one fixed step so navigation emits a movement failure for the unreachable target.
    // A second step is needed so the carry state request inserted in the Ai phase is processed
    // in the next Economy phase.
    run_fixed_steps(&mut app, 2, Duration::from_secs(1));

    // Verify carry recovery was triggered
    let citizen_ref = app.world().entity(citizen);
    assert!(
        citizen_ref.contains::<NeedsPublicStorageHauling>(),
        "citizen should be marked for public storage recovery when movement fails with inventory"
    );
    assert_eq!(
        citizen_ref.get::<StorageAccess>(),
        Some(&StorageAccess::InTransit),
        "storage access should be InTransit for recovery"
    );
    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Blocked),
        "job should be marked Blocked after movement failure"
    );
}

#[test]
fn movement_failure_no_carry_recovery_without_inventory() {
    let navigation = NavigationGridBuilder::new(UVec2::new(6, 5), 1)
        .terrain_rect(
            GridRect::new(2, 0, 1, 5),
            TerrainRegistry::shared().boundary(),
        )
        .build();
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(407), "Test"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Mover", GridPosition::new(0, 2));
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Test job", settlement),
            JobKind::Harvest,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();
    let target = app
        .world_mut()
        .spawn((
            Name::new("Target"),
            BelongsToSettlement(settlement),
            GridPosition::new(4, 2),
            Inventory::default(),
            StorageAccess::Public,
        ))
        .id();

    run_update_step(&mut app);

    // No inventory for citizen

    // Create a movement plan
    let plan = CurrentActivityPlan::new(
        ActivityPlanOwner::Job(job),
        vec![ActivityPrimitive::Movement(
            MovementPrimitive::MoveToEntity(target),
        )],
    );
    app.world_mut()
        .resource_mut::<Messages<PlanAbandonment>>()
        .clear();
    app.world_mut()
        .entity_mut(citizen)
        .insert((plan, CurrentIntention::ExecuteSettlementJob(job)));

    // Run one fixed step so navigation emits a movement failure for the unreachable target.
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    // Verify no carry recovery was triggered
    let citizen_ref = app.world().entity(citizen);
    assert!(
        !citizen_ref.contains::<NeedsPublicStorageHauling>(),
        "citizen should NOT be marked for recovery when movement fails without inventory"
    );
    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Blocked),
        "job should be marked Blocked after movement failure"
    );
}

#[test]
fn clear_invalid_activity_plans_triggers_carry_recovery_when_owner_despawned() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(408), "Test"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Worker", GridPosition::new(0, 1));

    run_update_step(&mut app);

    // Give citizen inventory
    app.world_mut().entity_mut(citizen).insert({
        let mut inv = Inventory::default();
        inv.add_at_time(
            test_id("raw_fish"),
            2,
            crate::gameplay::world::GameTime::default(),
            &crate::gameplay::world::GameTimeConfig::default(),
        );
        inv
    });

    // Create a plan with a job owner that will be despawned
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Test job", settlement),
            JobKind::Harvest,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = CurrentActivityPlan::new(ActivityPlanOwner::Job(job), vec![]);
    // Set intention first so the Replace observer fires before the plan is inserted.
    app.world_mut()
        .entity_mut(citizen)
        .insert(CurrentIntention::ExecuteSettlementJob(job));
    app.world_mut().entity_mut(citizen).insert(plan);

    // Despawn the job (owner)
    app.world_mut().despawn(job);

    // Run the fixed-step cleanup pipeline where invalid activity plans are cleared. A second
    // step is needed so the carry state request inserted in the Ai phase is processed in the
    // next Economy phase.
    run_fixed_steps(&mut app, 2, Duration::from_secs(1));

    // Verify carry recovery was triggered
    let citizen_ref = app.world().entity(citizen);
    assert!(
        citizen_ref.contains::<NeedsPublicStorageHauling>(),
        "citizen should be marked for recovery when plan's owner is despawned with inventory"
    );
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle),
        "intention should reset to Idle"
    );
    assert!(
        !citizen_ref.contains::<CurrentActivityPlan>(),
        "plan should be removed"
    );
}

// ============================================================================
// Recovery State Cleanup Tests
// ============================================================================

#[test]
fn reset_agent_activity_with_commands_removes_plan_timed_primitive_and_resets_intention() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(409), "Test"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Worker", GridPosition::new(0, 1));
    let building = app
        .world_mut()
        .spawn((
            crate::gameplay::construction::prelude::Building::from(building_kind("hut")),
            BelongsToSettlement(settlement),
            GridPosition::new(5, 1),
        ))
        .id();

    run_update_step(&mut app);

    // Set up agent with plan, timed primitive, inside building, and non-idle intention
    app.world_mut().entity_mut(citizen).insert((
        CurrentActivityPlan::new(ActivityPlanOwner::Roam, vec![]),
        ActiveTimedPrimitive {
            activity: Box::new(HuntWork {
                target: building,
                duration: fixed_steps_duration(5),
            }),
            timer: fixed_steps_timer(5),
        },
        InsideBuilding(building),
        CurrentIntention::Roam,
    ));

    // Use SystemState to get Commands and run the reset function
    {
        let mut system_state = SystemState::<Commands>::new(app.world_mut());
        let mut commands = system_state.get_mut(app.world_mut());
        crate::gameplay::ai::recovery::reset_agent_activity(
            &mut commands,
            citizen,
            true, // clear_inside_building
        );
        system_state.apply(app.world_mut());
    }

    // Verify all components are removed and intention is Idle
    let citizen_ref = app.world().entity(citizen);
    assert!(
        !citizen_ref.contains::<CurrentActivityPlan>(),
        "plan should be removed"
    );
    assert!(
        !citizen_ref.contains::<ActiveTimedPrimitive>(),
        "timed primitive should be removed"
    );
    assert!(
        !citizen_ref.contains::<InsideBuilding>(),
        "inside building should be removed"
    );
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle),
        "intention should be reset to Idle"
    );
}

#[test]
fn reset_agent_activity_removes_plan_timed_primitive_and_inside_building() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(410), "Test"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Worker", GridPosition::new(0, 1));
    let building = app
        .world_mut()
        .spawn((
            crate::gameplay::construction::prelude::Building::from(building_kind("hut")),
            BelongsToSettlement(settlement),
            GridPosition::new(5, 1),
        ))
        .id();

    run_update_step(&mut app);

    // Set up agent with plan, timed primitive, inside building, and non-idle intention
    app.world_mut().entity_mut(citizen).insert((
        CurrentActivityPlan::new(ActivityPlanOwner::Roam, vec![]),
        ActiveTimedPrimitive {
            activity: Box::new(HuntWork {
                target: building,
                duration: fixed_steps_duration(5),
            }),
            timer: fixed_steps_timer(5),
        },
        InsideBuilding(building),
        CurrentIntention::Roam,
    ));

    let mut system_state = SystemState::<Commands>::new(app.world_mut());
    {
        let mut commands = system_state.get_mut(app.world_mut());
        crate::gameplay::ai::recovery::reset_agent_activity(
            &mut commands,
            citizen,
            true, // clear_inside_building
        );
    }
    system_state.apply(app.world_mut());

    // Verify all components are removed and intention is Idle (same as Commands path)
    let citizen_ref = app.world().entity(citizen);
    assert!(
        !citizen_ref.contains::<CurrentActivityPlan>(),
        "plan should be removed"
    );
    assert!(
        !citizen_ref.contains::<ActiveTimedPrimitive>(),
        "timed primitive should be removed"
    );
    assert!(
        !citizen_ref.contains::<InsideBuilding>(),
        "inside building should be removed"
    );
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle),
        "intention should be reset to Idle"
    );
}

#[test]
fn reset_agent_activity_preserves_inside_building_when_requested() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(411), "Test"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Worker", GridPosition::new(0, 1));
    let building = app
        .world_mut()
        .spawn((
            crate::gameplay::construction::prelude::Building::from(building_kind("hut")),
            BelongsToSettlement(settlement),
            GridPosition::new(5, 1),
        ))
        .id();

    run_update_step(&mut app);

    // Set up agent inside a building
    app.world_mut().entity_mut(citizen).insert((
        CurrentActivityPlan::new(ActivityPlanOwner::Roam, vec![]),
        ActiveTimedPrimitive {
            activity: Box::new(HuntWork {
                target: building,
                duration: fixed_steps_duration(5),
            }),
            timer: fixed_steps_timer(5),
        },
        InsideBuilding(building),
        CurrentIntention::Roam,
    ));

    let mut system_state = SystemState::<Commands>::new(app.world_mut());
    {
        let mut commands = system_state.get_mut(app.world_mut());
        crate::gameplay::ai::recovery::reset_agent_activity(
            &mut commands,
            citizen,
            false, // do NOT clear inside building
        );
    }
    system_state.apply(app.world_mut());

    // Verify inside building is preserved
    let citizen_ref = app.world().entity(citizen);
    assert!(
        !citizen_ref.contains::<CurrentActivityPlan>(),
        "plan should be removed"
    );
    assert!(
        !citizen_ref.contains::<ActiveTimedPrimitive>(),
        "timed primitive should be removed"
    );
    assert_eq!(
        citizen_ref.get::<InsideBuilding>(),
        Some(&InsideBuilding(building)),
        "inside building should be preserved"
    );
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle),
        "intention should be reset to Idle"
    );
}

#[test]
fn clear_invalid_plans_triggers_carry_recovery_when_plan_owner_despawned() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(412), "Test"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Worker", GridPosition::new(0, 1));

    run_update_step(&mut app);

    // Give citizen inventory
    app.world_mut().entity_mut(citizen).insert({
        let mut inv = Inventory::default();
        inv.add_at_time(
            test_id("raw_fish"),
            2,
            crate::gameplay::world::GameTime::default(),
            &crate::gameplay::world::GameTimeConfig::default(),
        );
        inv
    });

    // Create a plan with a specific job owner
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Test job", settlement),
            JobKind::Harvest,
            JobLifecycle::Claimed,
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = CurrentActivityPlan::new(ActivityPlanOwner::Job(job), vec![]);
    // Set intention first so the Replace observer fires before the plan is inserted.
    app.world_mut()
        .entity_mut(citizen)
        .insert(CurrentIntention::ExecuteSettlementJob(job));
    app.world_mut().entity_mut(citizen).insert(plan);

    // Despawn the job entity (this makes the plan invalid)
    app.world_mut().despawn(job);

    // Run the fixed-step cleanup pipeline where invalid activity plans are cleared. A second
    // step is needed so the carry state request inserted in the Ai phase is processed in the
    // next Economy phase.
    run_fixed_steps(&mut app, 2, Duration::from_secs(1));

    // Verify carry recovery was triggered and state was reset
    let citizen_ref = app.world().entity(citizen);
    assert!(
        citizen_ref.contains::<NeedsPublicStorageHauling>(),
        "citizen with inventory should be marked for recovery when plan owner despawned"
    );
    assert_eq!(
        citizen_ref.get::<StorageAccess>(),
        Some(&StorageAccess::InTransit),
        "storage access should be InTransit"
    );
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle),
        "intention should reset to Idle"
    );
    assert!(
        !citizen_ref.contains::<CurrentActivityPlan>(),
        "plan should be removed"
    );
}
