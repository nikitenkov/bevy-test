use super::*;

fn seed_frontier_for_decision_flow_tests(app: &mut App, cell: GridPosition) {
    let mut exploration = crate::gameplay::world::WorldExplorationState::default();
    exploration.initialize_map(UVec2::new(6, 4));
    assert!(exploration.set_cell_discovered(cell));
    app.world_mut().insert_resource(exploration);
}

#[test]
fn begin_citizen_intention_pipeline_skips_unchanged_idle_citizens() {
    let mut app = citizen_job_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(47), "Idle"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 0),
        ))
        .id();

    let mut schedule = Schedule::default();
    schedule.add_systems(
        (
            crate::gameplay::ai::intentions::clear_pending_job_claims,
            crate::gameplay::ai::intentions::refresh_dirty_citizen_decision_inputs,
            crate::gameplay::ai::intentions::refresh_open_job_candidate_index,
            crate::gameplay::ai::intentions::begin_citizen_intention_pipeline,
        )
            .chain(),
    );

    run_decide_gate_schedule(&mut schedule, &mut app);
    assert!(
        app.world()
            .entity(citizen)
            .get::<crate::gameplay::ai::intentions::CitizenDecisionStage>()
            == Some(&crate::gameplay::ai::intentions::CitizenDecisionStage::Recovery)
    );

    run_decide_gate_schedule(&mut schedule, &mut app);
    let citizen_ref = app.world().entity(citizen);
    assert!(
        citizen_ref
            .get::<crate::gameplay::ai::intentions::CitizenDecisionStage>()
            .is_none(),
        "unchanged idle citizens should skip the decide queue once the initial dirty add is consumed"
    );
}

#[test]
fn begin_citizen_intention_pipeline_requeues_idle_citizens_when_open_jobs_change() {
    let mut app = citizen_job_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(48), "Idle"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Bea", settlement),
            GridPosition::new(0, 0),
        ))
        .id();

    let mut schedule = Schedule::default();
    schedule.add_systems(
        (
            crate::gameplay::ai::intentions::clear_pending_job_claims,
            crate::gameplay::ai::intentions::refresh_open_job_candidate_index,
            crate::gameplay::ai::intentions::begin_citizen_intention_pipeline,
        )
            .chain(),
    );

    run_decide_gate_schedule(&mut schedule, &mut app);
    assert!(
        app.world()
            .entity(citizen)
            .get::<crate::gameplay::ai::intentions::CitizenDecisionStage>()
            .is_none()
    );

    let source = app.world_mut().spawn(GridPosition::new(2, 0)).id();
    app.world_mut().spawn((
        SettlementJobBundle::new("Harvest", settlement),
        JobKind::Harvest,
        JobLifecycle::Open,
        JobSource(JobEndpoint::Entity(source)),
        JobDestination(JobEndpoint::AnyPublicStorage),
        JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 1, 2),
    ));

    run_decide_gate_schedule(&mut schedule, &mut app);
    assert!(
        app.world()
            .entity(citizen)
            .get::<crate::gameplay::ai::intentions::CitizenDecisionStage>()
            == Some(&crate::gameplay::ai::intentions::CitizenDecisionStage::Recovery)
    );
}

#[test]
fn begin_citizen_intention_pipeline_ignores_blocked_job_changes_for_idle_citizens() {
    let mut app = citizen_job_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(50), "Blocked Idle"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Dax", settlement),
            GridPosition::new(0, 0),
        ))
        .id();

    let mut schedule = Schedule::default();
    schedule.add_systems(
        (
            crate::gameplay::ai::intentions::clear_pending_job_claims,
            crate::gameplay::ai::intentions::refresh_dirty_citizen_decision_inputs,
            crate::gameplay::ai::intentions::refresh_open_job_candidate_index,
            crate::gameplay::ai::intentions::begin_citizen_intention_pipeline,
        )
            .chain(),
    );

    run_decide_gate_schedule(&mut schedule, &mut app);
    run_decide_gate_schedule(&mut schedule, &mut app);
    assert!(
        app.world()
            .entity(citizen)
            .get::<crate::gameplay::ai::intentions::CitizenDecisionStage>()
            .is_none()
    );

    let source = app.world_mut().spawn(GridPosition::new(2, 0)).id();
    app.world_mut().spawn((
        SettlementJobBundle::new("Blocked Harvest", settlement),
        JobKind::Harvest,
        JobLifecycle::Blocked,
        JobSource(JobEndpoint::Entity(source)),
        JobDestination(JobEndpoint::AnyPublicStorage),
        JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 1, 2),
        JobBlockedBy(JobBlocker::MissingTool {
            tool: test_id("wooden_spear"),
        }),
    ));

    run_decide_gate_schedule(&mut schedule, &mut app);
    assert!(
        app.world()
            .entity(citizen)
            .get::<crate::gameplay::ai::intentions::CitizenDecisionStage>()
            .is_none(),
        "blocked-only job changes should not requeue idle citizens for open-job claiming"
    );
}

#[test]
fn begin_citizen_intention_pipeline_skips_plan_refresh_waiters_until_inputs_change() {
    let mut app = citizen_job_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(49), "Plan Wait"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Cora", settlement),
            GridPosition::new(0, 0),
        ))
        .id();
    app.world_mut().entity_mut(citizen).insert((
        CurrentIntention::SatisfyNeed(need_ids::HUNGER),
        PlanRefreshState::Required,
    ));

    let mut schedule = Schedule::default();
    schedule.add_systems(
        (
            crate::gameplay::ai::intentions::clear_pending_job_claims,
            crate::gameplay::ai::intentions::refresh_dirty_citizen_decision_inputs,
            crate::gameplay::ai::intentions::refresh_open_job_candidate_index,
            crate::gameplay::ai::intentions::begin_citizen_intention_pipeline,
        )
            .chain(),
    );

    run_decide_gate_schedule(&mut schedule, &mut app);
    run_decide_gate_schedule(&mut schedule, &mut app);
    assert!(
        app.world()
            .entity(citizen)
            .get::<crate::gameplay::ai::intentions::CitizenDecisionStage>()
            .is_none(),
        "planless citizens already waiting on plan refresh should skip decide when nothing changed"
    );

    app.world_mut()
        .entity_mut(citizen)
        .get_mut::<Needs>()
        .expect("citizen should have needs")
        .get_mut(need_ids::HUNGER)
        .increase(100.0);

    run_decide_gate_schedule(&mut schedule, &mut app);
    assert!(
        app.world()
            .entity(citizen)
            .get::<crate::gameplay::ai::intentions::CitizenDecisionStage>()
            == Some(&crate::gameplay::ai::intentions::CitizenDecisionStage::Recovery)
    );
}

#[test]
fn idle_workers_with_late_plan_completion_miss_existing_open_processing_jobs() {
    let mut app = citizen_job_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(66), "Late Idle"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Ivo", GridPosition::new(0, 0));
    app.world_mut().entity_mut(citizen).insert((
        CurrentIntention::Roam,
        CurrentActivityPlan::new(ActivityPlanOwner::Roam, vec![]),
    ));

    let mut schedule = Schedule::default();
    schedule.add_systems(
        (
            crate::gameplay::ai::intentions::clear_pending_job_claims,
            crate::gameplay::ai::intentions::refresh_dirty_citizen_decision_inputs,
            crate::gameplay::ai::intentions::refresh_open_job_candidate_index,
            crate::gameplay::ai::intentions::begin_citizen_intention_pipeline,
        )
            .chain(),
    );

    run_decide_gate_schedule(&mut schedule, &mut app);
    let workstation = app.world_mut().spawn(GridPosition::new(2, 0)).id();
    let recipe_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Cook", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(workstation)),
            JobDestination(JobEndpoint::None),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Processing, 2, 12),
        ))
        .id();

    run_decide_gate_schedule(&mut schedule, &mut app);

    let dirty_open_job_settlements =
        app.world()
            .resource::<crate::gameplay::ai::intentions::DirtyOpenJobCandidateSettlements>();
    assert!(
        dirty_open_job_settlements.contains(settlement),
        "the settlement should be marked dirty once the processing job becomes open"
    );
    assert!(
        app.world()
            .resource::<crate::gameplay::ai::intentions::SettlementOpenJobCandidateIndex>()
            .settlement_count()
            > 0
    );
    assert!(
        !crate::gameplay::ai::intentions::citizen_requires_decision(
            citizen,
            LifeState::Alive,
            CurrentIntention::Roam,
            settlement,
            true,
            None,
            crate::gameplay::ai::intentions::CitizenDecisionDirtyState {
                inputs: app
                    .world()
                    .resource::<crate::gameplay::ai::intentions::DirtyCitizenDecisionInputs>(),
                open_job_settlements: dirty_open_job_settlements,
            },
        ),
        "citizens holding a current plan do not enter the decision batch even when the settlement's open-job index changed"
    );
    app.world_mut()
        .entity_mut(citizen)
        .remove::<CurrentActivityPlan>()
        .insert(CurrentIntention::Idle);

    let diagnostics = crate::gameplay::ai::intentions::collect_open_job_stage_diagnostics(
        app.world_mut(),
        settlement,
    );
    let citizen_diagnostic = diagnostics
        .citizen_rejections
        .iter()
        .find(|diagnostic| diagnostic.citizen == citizen)
        .expect("diagnostics should include the idle citizen");
    assert_eq!(diagnostics.idle_fallback.idle_workers, 1);
    assert_eq!(citizen_diagnostic.settlement_open_jobs, 1);
    assert_eq!(citizen_diagnostic.pending_claims, 0);
    assert_eq!(citizen_diagnostic.skipped_pending_claim, 0);
    assert_eq!(citizen_diagnostic.skipped_assigned_worker, 0);
    assert_eq!(citizen_diagnostic.skipped_missing_capability, 0);
    assert_eq!(citizen_diagnostic.passed_all_filters, 1);
    assert!(
        citizen_diagnostic
            .candidates
            .iter()
            .any(|candidate| candidate.job == recipe_job && candidate.skip_reason.is_none()),
        "the idle citizen can perform the open processing job; the missed wake-up is in decision dirtying, not job filtering"
    );

    let empty_dirty_inputs = crate::gameplay::ai::intentions::DirtyCitizenDecisionInputs::default();
    let empty_dirty_open_job_settlements =
        crate::gameplay::ai::intentions::DirtyOpenJobCandidateSettlements::default();
    assert!(
        !crate::gameplay::ai::intentions::citizen_requires_decision(
            citizen,
            LifeState::Alive,
            CurrentIntention::Idle,
            settlement,
            false,
            None,
            crate::gameplay::ai::intentions::CitizenDecisionDirtyState {
                inputs: &empty_dirty_inputs,
                open_job_settlements: &empty_dirty_open_job_settlements,
            },
        ),
        "once the open-job dirty signal is gone, the newly idle citizen stays skipped until another change redirties the settlement"
    );
    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
}

#[test]
fn idle_citizens_claim_processing_jobs_when_blocked_work_becomes_open() {
    let mut app = citizen_job_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(67),
            "Processing Wake",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Pia", GridPosition::new(0, 0));
    let workstation = app.world_mut().spawn(GridPosition::new(2, 0)).id();
    let recipe_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Cook", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Blocked,
            JobSource(JobEndpoint::Entity(workstation)),
            JobDestination(JobEndpoint::None),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Processing, 2, 12),
            JobBlockedBy(JobBlocker::WorkstationInvalid {
                workstation,
                reason: WorkstationJobBlocker::NoExecutionSlots,
            }),
        ))
        .id();

    let mut schedule = Schedule::default();
    schedule.add_systems(
        (
            crate::gameplay::ai::intentions::clear_pending_job_claims,
            crate::gameplay::ai::intentions::refresh_dirty_citizen_decision_inputs,
            crate::gameplay::ai::intentions::refresh_open_job_candidate_index,
            crate::gameplay::ai::intentions::begin_citizen_intention_pipeline,
            crate::gameplay::ai::intentions::evaluate_citizen_recovery_intentions,
            crate::gameplay::ai::intentions::evaluate_citizen_need_intentions,
            crate::gameplay::ai::intentions::evaluate_citizen_claimed_job_intentions,
            crate::gameplay::ai::intentions::evaluate_citizen_open_job_intentions,
        )
            .chain(),
    );

    run_decide_gate_schedule(&mut schedule, &mut app);
    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
    assert!(
        app.world()
            .entity(recipe_job)
            .get::<ClaimedByWorker>()
            .is_none()
    );

    app.world_mut()
        .entity_mut(recipe_job)
        .insert(JobLifecycle::Open)
        .remove::<JobBlockedBy>();

    run_decide_gate_schedule(&mut schedule, &mut app);

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(recipe_job))
    );
    assert_eq!(
        app.world().entity(recipe_job).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(citizen))
    );
}

#[test]
fn open_processing_jobs_beat_exploration_fallback_for_idle_citizens() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();

    let mut app = citizen_job_test_app();
    install_performance_collection(&mut app);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(68),
            "Processing Beats Exploration",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Rin", GridPosition::new(0, 0));
    seed_frontier_for_decision_flow_tests(&mut app, GridPosition::new(0, 0));
    let workstation = app.world_mut().spawn(GridPosition::new(2, 0)).id();
    let recipe_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Cook", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(workstation)),
            JobDestination(JobEndpoint::None),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Processing, 2, 12),
        ))
        .id();

    run_ai_steps(&mut app, 1);

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(recipe_job))
    );
    assert_eq!(
        app.world().entity(recipe_job).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(citizen))
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_exploration_fallbacks_total"),
        0
    );
}

#[test]
fn critical_hunger_beats_exploration_frontier_fallback() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();

    let mut app = citizen_job_test_app();
    install_performance_collection(&mut app);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(59), "Hungry Scout"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Ari", GridPosition::new(0, 1));
    seed_frontier_for_decision_flow_tests(&mut app, GridPosition::new(0, 1));
    app.world_mut()
        .get_mut::<Needs>(citizen)
        .expect("citizen should have needs")
        .get_mut(need_ids::HUNGER)
        .current = 95.0;

    run_ai_steps(&mut app, 1);

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::SatisfyNeed(need_ids::HUNGER))
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "critical_need_matches_total"),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_exploration_fallbacks_total"),
        0
    );
}

#[test]
fn critical_thirst_beats_exploration_frontier_fallback() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();

    let mut app = citizen_job_test_app();
    install_performance_collection(&mut app);
    app.world_mut()
        .resource_mut::<NeedControlPolicies>()
        .0
        .insert(
            species_ids::CITIZEN,
            NeedControlPolicy::from_entries([
                (need_ids::HUNGER, NeedControlRule::Ignore),
                (need_ids::THIRST, NeedControlRule::SatisfyWhenCritical),
                (need_ids::REST, NeedControlRule::Ignore),
            ]),
        );
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(60),
            "Thirsty Scout",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Nia", GridPosition::new(0, 1));
    seed_frontier_for_decision_flow_tests(&mut app, GridPosition::new(0, 1));
    app.world_mut()
        .get_mut::<Needs>(citizen)
        .expect("citizen should have needs")
        .get_mut(need_ids::THIRST)
        .current = 95.0;

    run_ai_steps(&mut app, 1);

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::SatisfyNeed(need_ids::THIRST))
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "critical_need_matches_total"),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_exploration_fallbacks_total"),
        0
    );
}

#[test]
fn critical_rest_beats_exploration_frontier_fallback() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();

    let mut app = citizen_job_test_app();
    install_performance_collection(&mut app);
    *app.world_mut().resource_mut::<GameTime>() = GameTime::new(1, Season::Spring, 1, 12);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(61),
            "Exhausted Scout",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Bela", GridPosition::new(0, 1));
    seed_frontier_for_decision_flow_tests(&mut app, GridPosition::new(0, 1));
    app.world_mut()
        .get_mut::<Needs>(citizen)
        .expect("citizen should have needs")
        .get_mut(need_ids::REST)
        .current = 95.0;

    run_ai_steps(&mut app, 1);

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::SatisfyNeed(need_ids::REST))
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "critical_need_matches_total"),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_exploration_fallbacks_total"),
        0
    );
}

#[test]
fn scheduled_sleep_beats_exploration_frontier_fallback() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();

    let mut app = citizen_job_test_app();
    install_performance_collection(&mut app);
    *app.world_mut().resource_mut::<GameTime>() = GameTime::new(1, Season::Spring, 1, 21);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(62), "Night Scout"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Cora", GridPosition::new(0, 1));
    seed_frontier_for_decision_flow_tests(&mut app, GridPosition::new(0, 1));
    app.world_mut()
        .get_mut::<Needs>(citizen)
        .expect("citizen should have needs")
        .get_mut(need_ids::REST)
        .current = 50.0;

    run_ai_steps(&mut app, 1);

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::SatisfyNeed(need_ids::REST))
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "scheduled_sleep_matches_total"),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_exploration_fallbacks_total"),
        0
    );
}

#[test]
fn pre_critical_rest_beats_exploration_frontier_fallback() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();

    let mut app = citizen_job_test_app();
    install_performance_collection(&mut app);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(63),
            "Pre Critical Rest Scout",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Dax", GridPosition::new(0, 1));
    seed_frontier_for_decision_flow_tests(&mut app, GridPosition::new(0, 1));
    app.world_mut()
        .get_mut::<Needs>(citizen)
        .expect("citizen should have needs")
        .get_mut(need_ids::REST)
        .current = 60.0;
    let rest = *app
        .world()
        .get::<Needs>(citizen)
        .expect("citizen should have needs")
        .get(need_ids::REST);
    let need_catalog = app.world().resource::<NeedCatalog>();
    assert!(
        need_catalog
            .pre_critical_rest_policy()
            .should_seek_rest(rest)
    );
    assert!(!rest.is_critical());

    run_ai_steps(&mut app, 1);

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::SatisfyNeed(need_ids::REST))
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_exploration_fallbacks_total"),
        0
    );
}

#[test]
fn recovery_jobs_beat_exploration_frontier_fallback() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();

    let mut app = citizen_job_test_app();
    install_performance_collection(&mut app);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(64),
            "Recovering Scout",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Lina", GridPosition::new(0, 1));
    spawn_public_named_tool_stash(
        &mut app,
        settlement,
        "Storage",
        GridPosition::new(3, 1),
        test_id("sticks"),
        0,
    );
    seed_frontier_for_decision_flow_tests(&mut app, GridPosition::new(0, 1));
    app.world_mut().entity_mut(citizen).insert((
        {
            let mut inventory = Inventory::default();
            inventory.add_stable(test_id("sticks"), 5);
            inventory
        },
        StorageAccess::InTransit,
        NeedsPublicStorageHauling,
    ));
    let recovery_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Return sticks", settlement),
            JobKind::HaulToPublicStorage,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(citizen)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            ClaimedByWorker(citizen),
            JobResourceAmount {
                resource: test_id("sticks"),
                amount: 5,
            },
            JobPriorityInputs::new(WorkCategory::Hauling, 1, 2),
        ))
        .id();

    run_ai_steps(&mut app, 1);

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(recovery_job))
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "recovery_matches_total"),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_exploration_fallbacks_total"),
        0
    );
}

#[test]
fn claimed_jobs_beat_exploration_frontier_fallback() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();

    let mut app = citizen_job_test_app();
    install_performance_collection(&mut app);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(65), "Busy Scout"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Mira", GridPosition::new(0, 1));
    spawn_public_named_tool_stash(
        &mut app,
        settlement,
        "Storage",
        GridPosition::new(4, 1),
        test_id("sticks"),
        0,
    );
    seed_frontier_for_decision_flow_tests(&mut app, GridPosition::new(0, 1));
    let source = app.world_mut().spawn(GridPosition::new(2, 1)).id();
    let job = spawn_claimed_harvest_job(
        &mut app,
        settlement,
        "Claimed sticks",
        source,
        citizen,
        test_id("sticks"),
        1,
    );

    run_ai_steps(&mut app, 1);

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(job))
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "claimed_job_matches_total"),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_exploration_fallbacks_total"),
        0
    );
}

#[test]
fn failed_carry_recovery_plan_suppresses_future_recovery_attempts() {
    let navigation = NavigationGrid::new(UVec2::new(4, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(40), "Suppress"))
        .id();
    // Worker carrying sticks with no public storage available — recovery plan will fail.
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Lina", settlement),
            GridPosition::new(1, 1),
            PhysicalPosition(Vec2::new(1.5, 1.5)),
            PreviousPhysicalPosition(Vec2::new(1.5, 1.5)),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 5);
                inventory
            },
            StorageAccess::InTransit,
            NeedsPublicStorageHauling,
        ))
        .id();
    let recovery_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Return sticks", settlement),
            JobKind::HaulToPublicStorage,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(citizen)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            ClaimedByWorker(citizen),
            JobResourceAmount {
                resource: test_id("sticks"),
                amount: 5,
            },
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Hauling, 1, 2),
        ))
        .id();
    app.world_mut()
        .entity_mut(citizen)
        .insert(CurrentIntention::ExecuteSettlementJob(recovery_job));

    // Run one fixed step — planning will attempt to build the recovery plan, fail
    // (no public storage), and should suppress future recovery attempts.
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let citizen_ref = app.world().entity(citizen);
    assert!(
        citizen_ref.contains::<SuppressPublicStorageHaulJobs>(),
        "Worker should be suppressed after failed recovery plan"
    );
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
    assert!(!citizen_ref.contains::<CurrentActivityPlan>());
    // Worker still has carried inventory and needs hauling marker.
    assert!(
        citizen_ref
            .get::<Inventory>()
            .is_some_and(|inv| !inv.is_empty())
    );
    assert!(citizen_ref.contains::<NeedsPublicStorageHauling>());

    let blocked_job = app.world().entity(recovery_job);
    assert_eq!(
        blocked_job.get::<JobLifecycle>(),
        Some(&JobLifecycle::Blocked)
    );
    assert_eq!(
        blocked_job.get::<JobBlockedBy>(),
        Some(&JobBlockedBy(JobBlocker::DestinationFull {
            destination: JobEndpoint::AnyPublicStorage,
        }))
    );
    assert_eq!(
        blocked_job.get::<JobBlockerWakeups>(),
        Some(&JobBlockerWakeups::for_blocker(
            JobBlocker::DestinationFull {
                destination: JobEndpoint::AnyPublicStorage,
            }
        ))
    );

    app.world_mut().spawn((
        Name::new("Storage"),
        BelongsToSettlement(settlement),
        GridPosition::new(3, 1),
        Inventory::default(),
        StorageAccess::Public,
        PublicStorageCapacity(10),
    ));

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let reopened_job = app.world().entity(recovery_job);
    assert_eq!(
        reopened_job.get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
    assert!(!reopened_job.contains::<JobBlockedBy>());
    assert!(!reopened_job.contains::<JobBlockerWakeups>());
}

#[test]
fn plan_dispatch_skips_unchanged_planless_hunger_until_navigation_input_changes() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();

    let navigation = NavigationGrid::new(UVec2::new(6, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    install_performance_collection(&mut app);

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(42),
            "Hunger Refresh",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 1),
            {
                let mut needs = Needs::default();
                needs.get_mut(need_ids::HUNGER).current = needs.get(need_ids::HUNGER).max;
                needs
            },
        ))
        .id();

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::SatisfyNeed(need_ids::HUNGER))
    );
    assert!(
        !app.world()
            .entity(citizen)
            .contains::<CurrentActivityPlan>()
    );
    assert!(
        app.world().entity(citizen).get::<PlanRefreshState>() == Some(&PlanRefreshState::Clear)
    );
    assert_eq!(
        ai_planning_metric_counter(&collector, "citizen_dispatches_total"),
        1
    );

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(
        ai_planning_metric_counter(&collector, "citizen_dispatches_total"),
        1
    );
    assert!(
        !app.world()
            .entity(citizen)
            .contains::<CurrentActivityPlan>()
    );

    let moved_grid = GridPosition::new(1, 1);
    let moved_world = navigation_cell_world_position(app.world_mut(), moved_grid);
    app.world_mut().entity_mut(citizen).insert((
        moved_grid,
        PhysicalPosition(moved_world),
        PreviousPhysicalPosition(moved_world),
    ));

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    // No food exists in the settlement, so the moved citizen still cannot materialize a plan.
    // This assertion is about the navigation input change re-triggering dispatch.
    assert_eq!(
        ai_planning_metric_counter(&collector, "citizen_dispatches_total"),
        2
    );
    assert!(
        !app.world()
            .entity(citizen)
            .contains::<CurrentActivityPlan>()
    );
}

#[test]
fn plan_dispatch_retries_planless_hunger_after_storage_summary_change() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();

    let navigation = NavigationGrid::new(UVec2::new(6, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    install_performance_collection(&mut app);

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(43),
            "Storage Summary Refresh",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Bea", settlement),
            GridPosition::new(0, 1),
            {
                let mut needs = Needs::default();
                needs.get_mut(need_ids::HUNGER).current = needs.get(need_ids::HUNGER).max;
                needs
            },
        ))
        .id();

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::SatisfyNeed(need_ids::HUNGER))
    );
    assert!(
        !app.world()
            .entity(citizen)
            .contains::<CurrentActivityPlan>()
    );
    assert_eq!(
        ai_planning_metric_counter(&collector, "citizen_dispatches_total"),
        1
    );

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(
        ai_planning_metric_counter(&collector, "citizen_dispatches_total"),
        1
    );

    app.world_mut().spawn((
        Name::new("Food Stash"),
        BelongsToSettlement(settlement),
        GridPosition::new(3, 1),
        {
            let mut inventory = Inventory::default();
            add_inventory_resource(&mut inventory, test_id("cooked_fish"), 1);
            inventory
        },
        StorageAccess::Public,
    ));

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(
        ai_planning_metric_counter(&collector, "citizen_dispatches_total"),
        2
    );
    assert!(
        app.world()
            .entity(citizen)
            .contains::<CurrentActivityPlan>()
    );
}

#[test]
fn removed_plan_marks_citizen_for_rebuild_without_intention_change() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();

    let navigation = NavigationGrid::new(UVec2::new(6, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    install_performance_collection(&mut app);

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(44), "Removed Plan"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Bea", settlement),
            GridPosition::new(0, 1),
            {
                let mut needs = Needs::default();
                needs.get_mut(need_ids::HUNGER).current = needs.get(need_ids::HUNGER).max;
                needs
            },
        ))
        .id();
    app.world_mut().spawn((
        Name::new("Food Stash"),
        BelongsToSettlement(settlement),
        GridPosition::new(3, 1),
        {
            let mut inventory = Inventory::default();
            add_inventory_resource(&mut inventory, test_id("cooked_fish"), 1);
            inventory
        },
        StorageAccess::Public,
    ));

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert!(
        app.world()
            .entity(citizen)
            .contains::<CurrentActivityPlan>()
    );
    assert_eq!(
        ai_planning_metric_counter(&collector, "citizen_dispatches_total"),
        1
    );

    let reservations = app
        .world()
        .entity(citizen)
        .get::<CurrentActivityPlan>()
        .unwrap()
        .reservations()
        .to_vec();
    crate::gameplay::ai::release_reservations(app.world_mut(), &reservations);
    app.world_mut().entity_mut(citizen).remove::<(
        CurrentActivityPlan,
        MoveToTarget,
        NavigationRoute,
        ActiveTimedPrimitive,
    )>();

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::SatisfyNeed(need_ids::HUNGER))
    );
    assert_eq!(
        ai_planning_metric_counter(&collector, "citizen_dispatches_total"),
        2
    );
    assert!(
        app.world()
            .entity(citizen)
            .contains::<CurrentActivityPlan>()
    );
}

#[test]
fn critical_hunger_preempts_non_food_carry_recovery() {
    let navigation = NavigationGrid::new(UVec2::new(6, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(41),
            "Recovery First",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Lina", settlement),
            GridPosition::new(1, 1),
            {
                let mut needs = Needs::default();
                needs.get_mut(need_ids::HUNGER).current = needs.get(need_ids::HUNGER).max;
                needs
            },
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 3);
                inventory
            },
            StorageAccess::InTransit,
            NeedsPublicStorageHauling,
        ))
        .id();
    app.world_mut().spawn((
        Name::new("Storage"),
        BelongsToSettlement(settlement),
        GridPosition::new(3, 1),
        Inventory::default(),
        StorageAccess::Public,
        PublicStorageCapacity(10),
    ));
    let recovery_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Return sticks", settlement),
            JobKind::HaulToPublicStorage,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(citizen)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobResourceAmount {
                resource: test_id("sticks"),
                amount: 3,
            },
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Hauling, 1, 1),
        ))
        .id();

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let citizen_ref = app.world().entity(citizen);
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::SatisfyNeed(need_ids::HUNGER))
    );
    assert!(citizen_ref.contains::<NeedsPublicStorageHauling>());
    assert!(
        app.world()
            .entity(recovery_job)
            .get::<ClaimedByWorker>()
            .is_none()
    );
}
