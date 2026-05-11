use super::*;
use crate::gameplay::jobs::JobUrgency;

#[test]
fn citizens_claim_the_nearest_valid_open_job() {
    let mut app = citizen_job_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1), "Alpha"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Cora", settlement),
            GridPosition::new(0, 0),
            PhysicalPosition(Vec2::new(0.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(0.5, 0.5)),
        ))
        .id();
    let near_source = app.world_mut().spawn(GridPosition::new(2, 0)).id();
    let far_source = app.world_mut().spawn(GridPosition::new(8, 0)).id();
    let near_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Near harvest", settlement),
            JobKind::Harvest,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(near_source)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 1, 5),
        ))
        .id();
    let far_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Far harvest", settlement),
            JobKind::Harvest,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(far_source)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 1, 5),
        ))
        .id();

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(near_job))
    );
    assert_eq!(
        app.world().entity(near_job).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(citizen))
    );
    assert_eq!(
        app.world().entity(near_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Claimed)
    );
    assert_eq!(
        app.world().entity(far_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
}

#[test]
fn tired_citizens_prefer_shorter_open_jobs_when_priority_is_equal() {
    let choose_job = |rest_current| {
        let mut app = citizen_job_test_app();
        let settlement = app
            .world_mut()
            .spawn(SettlementBundle::new(SettlementId::new(6), "Fatigue Bias"))
            .id();
        let citizen = app
            .world_mut()
            .spawn((
                CitizenBundle::new("Ari", settlement),
                GridPosition::new(0, 0),
                PhysicalPosition(Vec2::new(0.5, 0.5)),
                PreviousPhysicalPosition(Vec2::new(0.5, 0.5)),
                crate::gameplay::ai::intentions::CitizenDecisionStage::OpenJob,
            ))
            .id();
        app.world_mut()
            .get_mut::<Needs>(citizen)
            .expect("citizen should have needs")
            .get_mut(need_ids::REST)
            .current = rest_current;

        let near_source = app.world_mut().spawn(GridPosition::new(1, 0)).id();
        let far_source = app.world_mut().spawn(GridPosition::new(3, 0)).id();
        let near_long_job = spawn_open_recipe_job(
            &mut app,
            settlement,
            "Long nearby recipe",
            near_source,
            4,
            10,
            48,
        );
        let far_short_job = spawn_open_recipe_job(
            &mut app,
            settlement,
            "Short farther recipe",
            far_source,
            4,
            10,
            6,
        );

        run_open_job_stage_for(&mut app, citizen);

        let chosen_job = match app.world().entity(citizen).get::<CurrentIntention>() {
            Some(CurrentIntention::ExecuteSettlementJob(job)) => *job,
            intention => panic!("expected claimed open job intention, got {intention:?}"),
        };

        (chosen_job, near_long_job, far_short_job)
    };

    let (alert_job, alert_near_long_job, alert_far_short_job) = choose_job(0.0);
    assert_eq!(alert_job, alert_near_long_job);
    assert_ne!(alert_job, alert_far_short_job);

    let (tired_job, tired_near_long_job, tired_far_short_job) = choose_job(40.0);
    assert_eq!(tired_job, tired_far_short_job);
    assert_ne!(tired_job, tired_near_long_job);
}

#[test]
fn tired_citizens_still_take_higher_priority_emergency_work() {
    let mut app = citizen_job_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(7),
            "Fatigue Priority",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 0),
            PhysicalPosition(Vec2::new(0.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(0.5, 0.5)),
            crate::gameplay::ai::intentions::CitizenDecisionStage::OpenJob,
        ))
        .id();
    app.world_mut()
        .get_mut::<Needs>(citizen)
        .expect("citizen should have needs")
        .get_mut(need_ids::REST)
        .current = 40.0;

    let urgent_source = app.world_mut().spawn(GridPosition::new(2, 0)).id();
    let optional_source = app.world_mut().spawn(GridPosition::new(1, 0)).id();
    let urgent_job = spawn_open_recipe_job(
        &mut app,
        settlement,
        "Urgent long recipe",
        urgent_source,
        5,
        20,
        48,
    );
    let optional_job = spawn_open_recipe_job(
        &mut app,
        settlement,
        "Optional short recipe",
        optional_source,
        1,
        5,
        6,
    );

    run_open_job_stage_for(&mut app, citizen);

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(urgent_job))
    );
    assert_eq!(
        app.world().entity(urgent_job).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(citizen))
    );
    assert_eq!(
        app.world().entity(optional_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
}

#[test]
fn rejection_diagnostics_include_behavior_distance_and_bucket_skips() {
    let mut app = citizen_job_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(69),
            "Open Job Diagnostics",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Mira", settlement),
            GridPosition::new(0, 0),
            PhysicalPosition(Vec2::new(0.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(0.5, 0.5)),
        ))
        .id();
    let near_source = app.world_mut().spawn(GridPosition::new(1, 0)).id();
    let far_source = app.world_mut().spawn(GridPosition::new(3, 0)).id();
    let field_source = app.world_mut().spawn(GridPosition::new(5, 0)).id();
    let selected_job = spawn_open_recipe_job_with_urgency(
        &mut app,
        settlement,
        "Near recipe",
        near_source,
        2,
        JobUrgency::PipelineUnblocker,
        12,
        12,
    );
    let farther_same_bucket_job = spawn_open_recipe_job_with_urgency(
        &mut app,
        settlement,
        "Far recipe",
        far_source,
        2,
        JobUrgency::PipelineUnblocker,
        12,
        12,
    );
    let lower_priority_job = spawn_open_harvest_job_with_urgency(
        &mut app,
        settlement,
        "Lower harvest",
        field_source,
        2,
        JobUrgency::Normal,
        12,
    );

    let diagnostics = collect_open_job_stage_diagnostics(&mut app, settlement);
    let citizen_diagnostics = diagnostics
        .citizen_rejections
        .iter()
        .find(|diagnostic| diagnostic.citizen == citizen)
        .expect("citizen diagnostics should exist");
    let selected_candidate = citizen_diagnostics
        .candidates
        .iter()
        .find(|candidate| candidate.job == selected_job)
        .expect("selected job should be present in diagnostics");
    let farther_same_bucket_candidate = citizen_diagnostics
        .candidates
        .iter()
        .find(|candidate| candidate.job == farther_same_bucket_job)
        .expect("same-bucket loser should be present in diagnostics");
    let lower_priority_candidate = citizen_diagnostics
        .candidates
        .iter()
        .find(|candidate| candidate.job == lower_priority_job)
        .expect("lower-priority candidate should be present in diagnostics");

    assert_eq!(citizen_diagnostics.selected_job, Some(selected_job));
    assert_eq!(citizen_diagnostics.skipped_better_candidate, 1);
    assert_eq!(citizen_diagnostics.skipped_lower_priority_bucket, 1);

    assert_eq!(
        selected_candidate.behavior_key,
        job_behavior_keys::RECIPE_EXECUTION
    );
    assert_eq!(selected_candidate.lifecycle, JobLifecycle::Open);
    assert_eq!(selected_candidate.skip_reason, None);
    assert_eq!(selected_candidate.lower_priority_than_selected, false);
    assert_eq!(selected_candidate.distance_bucket, Some(1));

    assert_eq!(
        farther_same_bucket_candidate.behavior_key,
        job_behavior_keys::RECIPE_EXECUTION
    );
    assert_eq!(
        farther_same_bucket_candidate.skip_reason,
        Some("better-candidate")
    );
    assert_eq!(
        farther_same_bucket_candidate.lower_priority_than_selected,
        false
    );
    assert_eq!(farther_same_bucket_candidate.distance_bucket, Some(3));

    assert_eq!(
        lower_priority_candidate.behavior_key,
        job_behavior_keys::HARVEST
    );
    assert_eq!(
        lower_priority_candidate.skip_reason,
        Some("lower-priority-bucket")
    );
    assert!(lower_priority_candidate.lower_priority_than_selected);
    assert_eq!(lower_priority_candidate.distance_bucket, None);
}

#[test]
fn open_job_search_keeps_normal_job_ordering_unchanged() {
    let mut app = citizen_job_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(8),
            "Normal Urgency Ordering",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 0),
            PhysicalPosition(Vec2::new(0.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(0.5, 0.5)),
            crate::gameplay::ai::intentions::CitizenDecisionStage::OpenJob,
        ))
        .id();
    let lower_deficit_source = app.world_mut().spawn(GridPosition::new(1, 0)).id();
    let higher_deficit_source = app.world_mut().spawn(GridPosition::new(6, 0)).id();
    let lower_deficit_job = spawn_open_recipe_job_with_urgency(
        &mut app,
        settlement,
        "Lower deficit recipe",
        lower_deficit_source,
        4,
        JobUrgency::Normal,
        5,
        6,
    );
    let higher_deficit_job = spawn_open_recipe_job_with_urgency(
        &mut app,
        settlement,
        "Higher deficit recipe",
        higher_deficit_source,
        4,
        JobUrgency::Normal,
        9,
        6,
    );

    run_open_job_stage_for(&mut app, citizen);

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(higher_deficit_job))
    );
    assert_eq!(
        app.world()
            .entity(higher_deficit_job)
            .get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(citizen))
    );
    assert_eq!(
        app.world().entity(lower_deficit_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
}

#[test]
fn open_job_search_prefers_urgent_processing_over_larger_normal_harvest_deficit() {
    let mut app = citizen_job_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(9),
            "Urgency Over Deficit",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 0),
            PhysicalPosition(Vec2::new(0.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(0.5, 0.5)),
            crate::gameplay::ai::intentions::CitizenDecisionStage::OpenJob,
        ))
        .id();
    let harvest_source = app.world_mut().spawn(GridPosition::new(1, 0)).id();
    let processing_source = app.world_mut().spawn(GridPosition::new(6, 0)).id();
    let harvest_job = spawn_open_harvest_job_with_urgency(
        &mut app,
        settlement,
        "Large normal harvest",
        harvest_source,
        3,
        JobUrgency::Normal,
        50,
    );
    let processing_job = spawn_open_recipe_job_with_urgency(
        &mut app,
        settlement,
        "Urgent processing",
        processing_source,
        3,
        JobUrgency::ImmediateFoodAccess,
        1,
        6,
    );

    run_open_job_stage_for(&mut app, citizen);

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(processing_job))
    );
    assert_eq!(
        app.world().entity(processing_job).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(citizen))
    );
    assert_eq!(
        app.world().entity(harvest_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
}

#[test]
fn open_job_search_keeps_higher_labor_priority_over_ordinary_urgency() {
    let mut app = citizen_job_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(10),
            "Labor Before Urgency",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 0),
            PhysicalPosition(Vec2::new(0.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(0.5, 0.5)),
            crate::gameplay::ai::intentions::CitizenDecisionStage::OpenJob,
        ))
        .id();
    let urgent_processing_source = app.world_mut().spawn(GridPosition::new(1, 0)).id();
    let higher_labor_source = app.world_mut().spawn(GridPosition::new(6, 0)).id();
    let urgent_processing_job = spawn_open_recipe_job_with_urgency(
        &mut app,
        settlement,
        "Urgent processing",
        urgent_processing_source,
        4,
        JobUrgency::ImmediateFoodAccess,
        50,
        6,
    );
    let higher_labor_job = spawn_open_harvest_job_with_urgency(
        &mut app,
        settlement,
        "Higher labor harvest",
        higher_labor_source,
        5,
        JobUrgency::Normal,
        1,
    );

    run_open_job_stage_for(&mut app, citizen);

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(higher_labor_job))
    );
    assert_eq!(
        app.world()
            .entity(higher_labor_job)
            .get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(citizen))
    );
    assert_eq!(
        app.world()
            .entity(urgent_processing_job)
            .get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
}

#[test]
fn open_job_search_only_evaluates_distance_inside_the_selected_urgency_bucket() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();

    let mut app = citizen_job_test_app();
    install_performance_collection(&mut app);

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(11),
            "Urgency Distance Bucket",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 0),
            PhysicalPosition(Vec2::new(0.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(0.5, 0.5)),
            crate::gameplay::ai::intentions::CitizenDecisionStage::OpenJob,
        ))
        .id();
    let normal_source = app.world_mut().spawn(GridPosition::new(1, 0)).id();
    let urgent_near_source = app.world_mut().spawn(GridPosition::new(2, 0)).id();
    let urgent_far_source = app.world_mut().spawn(GridPosition::new(4, 0)).id();
    let normal_job = spawn_open_harvest_job_with_urgency(
        &mut app,
        settlement,
        "Closer normal harvest",
        normal_source,
        3,
        JobUrgency::Normal,
        10,
    );
    let urgent_near_job = spawn_open_harvest_job_with_urgency(
        &mut app,
        settlement,
        "Urgent near harvest",
        urgent_near_source,
        3,
        JobUrgency::ImmediateFoodAccess,
        10,
    );
    let urgent_far_job = spawn_open_harvest_job_with_urgency(
        &mut app,
        settlement,
        "Urgent far harvest",
        urgent_far_source,
        3,
        JobUrgency::ImmediateFoodAccess,
        10,
    );

    run_open_job_stage_for(&mut app, citizen);

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(urgent_near_job))
    );
    assert_eq!(
        app.world().entity(normal_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
    assert_eq!(
        app.world().entity(urgent_far_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_distance_evaluations_total"),
        2
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_candidate_comparisons_total"),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_priority_buckets_scanned_total"),
        1
    );
}

#[test]
fn facet_backed_harvest_jobs_use_owner_position_for_job_selection_distance() {
    let mut app = citizen_job_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(20), "Gamma"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 0),
            PhysicalPosition(Vec2::new(0.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(0.5, 0.5)),
        ))
        .id();
    let near_source = app.world_mut().spawn(GridPosition::new(2, 0)).id();
    let far_root = app.world_mut().spawn(ResourceNodeRootBundle::new(
        GridPosition::new(8, 0),
        node_kinds::STICK_SCRUB,
    ));
    let far_root = far_root.id();
    {
        let world = app.world_mut();
        let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
            world,
            far_root,
            HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("sticks"), 1),
                access: crate::gameplay::economy::test_harvest_access_requirement(
                    "adjacent_walkable",
                ),
                renewal: None,
                authored_renewal_profile: None,
                seasonal_profile: None,
                seasonal_state: None,
                annual_restock: None,
                harvest_work: None,
            },
        );
    }
    let far_facet = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
        app.world_mut(),
        |resolver| resolver.harvest_source_primary_facet_entity(far_root),
    )
    .expect("primary harvest facet");
    let near_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Near harvest", settlement),
            JobKind::Harvest,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(near_source)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 1, 5),
        ))
        .id();
    let far_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Far facet harvest", settlement),
            JobKind::Harvest,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(far_facet)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 1, 5),
        ))
        .id();

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(near_job))
    );
    assert_eq!(
        app.world().entity(near_job).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(citizen))
    );
    assert_eq!(
        app.world().entity(near_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Claimed)
    );
    assert_eq!(
        app.world().entity(far_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
}

#[test]
fn field_work_jobs_use_target_cell_interaction_area_for_distance_selection() {
    let mut app = citizen_job_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(52),
            "Field Distance",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 0),
            PhysicalPosition(Vec2::new(0.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(0.5, 0.5)),
        ))
        .id();
    let footprint = crate::gameplay::farming::FieldFootprint::from_cells([
        GridPosition::new(1, 0),
        GridPosition::new(7, 0),
    ]);
    let field = app.world_mut().spawn((
        crate::gameplay::farming::CultivatedField,
        BelongsToSettlement(settlement),
        crate::gameplay::farming::FieldCrop(crate::gameplay::farming::CropId::from_authored_key(
            "barley",
        )),
        footprint.clone(),
        crate::gameplay::farming::FieldCellStates::from_footprint(
            &footprint,
            crate::gameplay::world::WORLD_CALENDAR.default_start_season(),
        ),
        crate::gameplay::farming::FieldLifecycleStage::default(),
        crate::gameplay::farming::FieldSeasonalWorkState::default(),
        crate::gameplay::farming::FieldHarvestState::default(),
    ));
    let field = field.id();
    let far_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Far field cell", settlement),
            JobKind::FieldWork,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(field)),
            JobDestination(JobEndpoint::None),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Farming, 3, 7),
            FieldWorkStep::Plowing,
            FieldWorkCell::new(GridPosition::new(7, 0)),
            JobWorkAmount(6),
        ))
        .id();
    let near_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Near field cell", settlement),
            JobKind::FieldWork,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(field)),
            JobDestination(JobEndpoint::None),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Farming, 3, 7),
            FieldWorkStep::Plowing,
            FieldWorkCell::new(GridPosition::new(1, 0)),
            JobWorkAmount(6),
        ))
        .id();

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(near_job))
    );
    assert_eq!(
        app.world().entity(near_job).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(citizen))
    );
    assert_eq!(
        app.world().entity(near_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Claimed)
    );
    assert_eq!(
        app.world().entity(far_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
}

#[test]
fn open_job_search_prefers_local_field_work_continuation_with_carried_context() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();

    let mut app = citizen_job_test_app();
    install_performance_collection(&mut app);
    crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(app.world_mut());

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(53),
            "Continuation Bias",
        ))
        .id();
    let previous_job = app.world_mut().spawn_empty().id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(4, 0),
            PhysicalPosition(Vec2::new(4.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(4.5, 0.5)),
            CurrentIntention::ExecuteSettlementJob(previous_job),
            crate::gameplay::ai::intentions::CitizenDecisionStage::OpenJob,
            {
                let mut inventory = Inventory::default();
                add_inventory_resource(&mut inventory, test_id("barley_grain"), 1);
                add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
                inventory
            },
        ))
        .id();
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [GridPosition::new(5, 0), GridPosition::new(6, 0)],
    );
    app.world_mut().entity_mut(previous_job).insert((
        SettlementJobBundle::new("Previous sowing", settlement),
        JobKind::FieldWork,
        JobLifecycle::Completed,
        JobSource(JobEndpoint::Entity(field)),
        JobDestination(JobEndpoint::None),
        JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Farming, 3, 7),
        FieldWorkStep::Sowing,
        FieldWorkCell::new(GridPosition::new(5, 0)),
        JobResourceAmount {
            resource: test_id("barley_grain"),
            amount: 1,
        },
        JobWorkAmount(6),
    ));
    let continuation_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Continue sowing", settlement),
            JobKind::FieldWork,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(field)),
            JobDestination(JobEndpoint::None),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Farming, 3, 7),
            FieldWorkStep::Sowing,
            FieldWorkCell::new(GridPosition::new(6, 0)),
            JobResourceAmount {
                resource: test_id("barley_grain"),
                amount: 1,
            },
            JobWorkAmount(6),
        ))
        .id();
    let unrelated_source = app.world_mut().spawn(GridPosition::new(3, 0)).id();
    let unrelated_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Nearby harvest", settlement),
            JobKind::Harvest,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(unrelated_source)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 3, 7),
        ))
        .id();

    run_open_job_stage_for(&mut app, citizen);

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(continuation_job))
    );
    assert_eq!(
        app.world()
            .entity(continuation_job)
            .get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(citizen))
    );
    assert_eq!(
        app.world().entity(continuation_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Claimed)
    );
    assert_eq!(
        app.world().entity(unrelated_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
    assert_eq!(
        ai_intentions_metric_counter(
            &collector,
            "open_job_continuation_candidates_considered_total"
        ),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_continuation_affinity_wins_total"),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_continuation_affinity_losses_total"),
        0
    );
    assert_eq!(
        ai_intentions_metric_counter(
            &collector,
            "open_job_continuation_skipped_higher_priority_bucket_total",
        ),
        0
    );
}

#[test]
fn open_job_search_records_lower_priority_continuation_telemetry_across_urgency_buckets() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();

    let mut app = citizen_job_test_app();
    install_performance_collection(&mut app);
    crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(app.world_mut());

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(12),
            "Urgency Continuation Telemetry",
        ))
        .id();
    let previous_job = app.world_mut().spawn_empty().id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(4, 0),
            PhysicalPosition(Vec2::new(4.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(4.5, 0.5)),
            CurrentIntention::ExecuteSettlementJob(previous_job),
            crate::gameplay::ai::intentions::CitizenDecisionStage::OpenJob,
            {
                let mut inventory = Inventory::default();
                add_inventory_resource(&mut inventory, test_id("barley_grain"), 1);
                add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
                inventory
            },
        ))
        .id();
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [GridPosition::new(5, 0), GridPosition::new(6, 0)],
    );
    app.world_mut().entity_mut(previous_job).insert((
        SettlementJobBundle::new("Previous sowing", settlement),
        JobKind::FieldWork,
        JobLifecycle::Completed,
        JobSource(JobEndpoint::Entity(field)),
        JobDestination(JobEndpoint::None),
        JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Farming, 3, 7),
        FieldWorkStep::Sowing,
        FieldWorkCell::new(GridPosition::new(5, 0)),
        JobResourceAmount {
            resource: test_id("barley_grain"),
            amount: 1,
        },
        JobWorkAmount(6),
    ));
    let continuation_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Continue sowing", settlement),
            JobKind::FieldWork,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(field)),
            JobDestination(JobEndpoint::None),
            JobPriorityInputs::new_with_urgency(
                crate::gameplay::settlement::WorkCategory::Farming,
                3,
                JobUrgency::Normal,
                7,
            ),
            FieldWorkStep::Sowing,
            FieldWorkCell::new(GridPosition::new(6, 0)),
            JobResourceAmount {
                resource: test_id("barley_grain"),
                amount: 1,
            },
            JobWorkAmount(6),
        ))
        .id();
    let urgent_source = app.world_mut().spawn(GridPosition::new(12, 0)).id();
    let urgent_job = spawn_open_harvest_job_with_urgency(
        &mut app,
        settlement,
        "Urgent harvest",
        urgent_source,
        3,
        JobUrgency::ImmediateFoodAccess,
        7,
    );

    run_open_job_stage_for(&mut app, citizen);

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(urgent_job))
    );
    assert_eq!(
        app.world().entity(urgent_job).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(citizen))
    );
    assert_eq!(
        app.world().entity(continuation_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
    assert_eq!(
        ai_intentions_metric_counter(
            &collector,
            "open_job_continuation_candidates_considered_total"
        ),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_continuation_affinity_wins_total"),
        0
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_continuation_affinity_losses_total"),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(
            &collector,
            "open_job_continuation_skipped_higher_priority_bucket_total",
        ),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_candidates_total"),
        1
    );
}

#[test]
fn open_job_stage_claims_compatible_sowing_session_jobs_together() {
    let mut app = citizen_job_test_app();
    crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(app.world_mut());

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(55),
            "Session Claims",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(4, 0),
            PhysicalPosition(Vec2::new(4.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(4.5, 0.5)),
            crate::gameplay::ai::intentions::CitizenDecisionStage::OpenJob,
        ))
        .id();
    let storage = app
        .world_mut()
        .spawn((
            BelongsToSettlement(settlement),
            GridPosition::new(3, 0),
            StorageAccess::Public,
            PublicStorageCapacity(20),
            {
                let mut inventory = Inventory::default();
                add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
                add_inventory_resource(&mut inventory, test_id("barley_grain"), 4);
                inventory
            },
        ))
        .id();
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(5, 0),
            GridPosition::new(6, 0),
            GridPosition::new(7, 0),
            GridPosition::new(8, 0),
        ],
    );
    let jobs = [
        GridPosition::new(5, 0),
        GridPosition::new(6, 0),
        GridPosition::new(7, 0),
        GridPosition::new(8, 0),
    ]
    .into_iter()
    .map(|cell| {
        app.world_mut()
            .spawn((
                SettlementJobBundle::new("Sow barley", settlement),
                JobKind::FieldWork,
                JobLifecycle::Open,
                JobSource(JobEndpoint::Entity(field)),
                JobDestination(JobEndpoint::None),
                JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Farming, 3, 7),
                FieldWorkStep::Sowing,
                FieldWorkCell::new(cell),
                JobResourceAmount {
                    resource: test_id("barley_grain"),
                    amount: 1,
                },
                JobWorkAmount(6),
            ))
            .id()
    })
    .collect::<Vec<_>>();

    run_open_job_stage_for(&mut app, citizen);

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(jobs[0]))
    );
    assert_eq!(
        app.world()
            .resource::<crate::gameplay::ai::PendingJobClaims>()
            .len(),
        4
    );
    for job in &jobs {
        assert_eq!(
            app.world().entity(*job).get::<ClaimedByWorker>(),
            Some(&ClaimedByWorker(citizen))
        );
        assert_eq!(
            app.world().entity(*job).get::<JobLifecycle>(),
            Some(&JobLifecycle::Claimed)
        );
    }
    assert_eq!(
        app.world()
            .entity(storage)
            .get::<Inventory>()
            .expect("test storage should exist")
            .amount(test_id("barley_grain")),
        4
    );
}

#[test]
fn open_job_search_keeps_opt_out_job_families_on_single_job_distance_behavior() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();

    let mut app = citizen_job_test_app();
    install_performance_collection(&mut app);

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(550),
            "Single Job Harvests",
        ))
        .id();
    let previous_source = app.world_mut().spawn(GridPosition::new(5, 0)).id();
    let previous_job = app.world_mut().spawn_empty().id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(4, 0),
            PhysicalPosition(Vec2::new(4.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(4.5, 0.5)),
            CurrentIntention::ExecuteSettlementJob(previous_job),
            crate::gameplay::ai::intentions::CitizenDecisionStage::OpenJob,
        ))
        .id();
    app.world_mut().entity_mut(previous_job).insert((
        SettlementJobBundle::new("Previous harvest", settlement),
        JobKind::Harvest,
        JobLifecycle::Completed,
        JobSource(JobEndpoint::Entity(previous_source)),
        JobDestination(JobEndpoint::AnyPublicStorage),
        JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 3, 7),
    ));

    let near_source = app.world_mut().spawn(GridPosition::new(6, 0)).id();
    let near_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Nearby harvest", settlement),
            JobKind::Harvest,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(near_source)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 3, 7),
        ))
        .id();
    let far_source = app.world_mut().spawn(GridPosition::new(9, 0)).id();
    let far_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Far harvest", settlement),
            JobKind::Harvest,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(far_source)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 3, 7),
        ))
        .id();

    run_open_job_stage_for(&mut app, citizen);

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(near_job))
    );
    assert_eq!(
        app.world()
            .resource::<crate::gameplay::ai::PendingJobClaims>()
            .len(),
        1
    );
    assert_eq!(
        app.world().entity(near_job).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(citizen))
    );
    assert_eq!(
        app.world().entity(far_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
    assert_eq!(
        ai_intentions_metric_counter(
            &collector,
            "open_job_continuation_candidates_considered_total"
        ),
        0
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_continuation_affinity_wins_total"),
        0
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_continuation_affinity_losses_total"),
        0
    );
}

#[test]
fn open_job_search_keeps_much_higher_priority_work_over_field_continuation() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();

    let mut app = citizen_job_test_app();
    install_performance_collection(&mut app);
    crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(app.world_mut());

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(54),
            "Urgent Override",
        ))
        .id();
    let previous_job = app.world_mut().spawn_empty().id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(4, 0),
            PhysicalPosition(Vec2::new(4.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(4.5, 0.5)),
            CurrentIntention::ExecuteSettlementJob(previous_job),
            crate::gameplay::ai::intentions::CitizenDecisionStage::OpenJob,
            {
                let mut inventory = Inventory::default();
                add_inventory_resource(&mut inventory, test_id("barley_grain"), 1);
                add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
                inventory
            },
        ))
        .id();
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [GridPosition::new(5, 0), GridPosition::new(6, 0)],
    );
    app.world_mut().entity_mut(previous_job).insert((
        SettlementJobBundle::new("Previous sowing", settlement),
        JobKind::FieldWork,
        JobLifecycle::Completed,
        JobSource(JobEndpoint::Entity(field)),
        JobDestination(JobEndpoint::None),
        JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Farming, 3, 7),
        FieldWorkStep::Sowing,
        FieldWorkCell::new(GridPosition::new(5, 0)),
        JobResourceAmount {
            resource: test_id("barley_grain"),
            amount: 1,
        },
        JobWorkAmount(6),
    ));
    let continuation_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Continue sowing", settlement),
            JobKind::FieldWork,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(field)),
            JobDestination(JobEndpoint::None),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Farming, 3, 7),
            FieldWorkStep::Sowing,
            FieldWorkCell::new(GridPosition::new(6, 0)),
            JobResourceAmount {
                resource: test_id("barley_grain"),
                amount: 1,
            },
            JobWorkAmount(6),
        ))
        .id();
    let urgent_source = app.world_mut().spawn(GridPosition::new(12, 0)).id();
    let urgent_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Urgent harvest", settlement),
            JobKind::Harvest,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(urgent_source)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 9, 50),
        ))
        .id();

    run_open_job_stage_for(&mut app, citizen);

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(urgent_job))
    );
    assert_eq!(
        app.world().entity(urgent_job).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(citizen))
    );
    assert_eq!(
        app.world().entity(continuation_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
    assert_eq!(
        ai_intentions_metric_counter(
            &collector,
            "open_job_continuation_candidates_considered_total"
        ),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_continuation_affinity_wins_total"),
        0
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_continuation_affinity_losses_total"),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(
            &collector,
            "open_job_continuation_skipped_higher_priority_bucket_total",
        ),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_candidates_total"),
        1
    );
}

#[test]
fn citizen_capabilities_filter_specialized_job_kinds_without_professions() {
    let mut app = citizen_job_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(2), "Beta"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Bram", settlement),
            GridPosition::new(1, 1),
            PhysicalPosition(Vec2::new(1.5, 1.5)),
            PreviousPhysicalPosition(Vec2::new(1.5, 1.5)),
        ))
        .id();
    app.world_mut()
        .entity_mut(citizen)
        .insert(CitizenCapabilities {
            can_execute_recipes: false,
            ..default()
        });
    let harvest_source = app.world_mut().spawn(GridPosition::new(3, 1)).id();
    let workstation = app.world_mut().spawn(GridPosition::new(2, 1)).id();
    let harvest_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Harvest", settlement),
            JobKind::Harvest,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(harvest_source)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 1, 5),
        ))
        .id();
    let recipe_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Cook", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(workstation)),
            JobDestination(JobEndpoint::None),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Processing, 5, 20),
        ))
        .id();

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(harvest_job))
    );
    assert_eq!(
        app.world().entity(harvest_job).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(citizen))
    );
    assert!(
        app.world()
            .entity(recipe_job)
            .get::<ClaimedByWorker>()
            .is_none()
    );
    assert_eq!(
        app.world().entity(recipe_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
}

#[test]
fn citizens_ignore_open_jobs_from_other_settlements() {
    let mut app = citizen_job_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(3), "Alpha"))
        .id();
    let other_settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(4), "Beta"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Cora", settlement),
            GridPosition::new(0, 0),
            PhysicalPosition(Vec2::new(0.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(0.5, 0.5)),
        ))
        .id();
    let local_source = app.world_mut().spawn(GridPosition::new(4, 0)).id();
    let remote_source = app.world_mut().spawn(GridPosition::new(1, 0)).id();
    let local_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Local harvest", settlement),
            JobKind::Harvest,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(local_source)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 1, 5),
        ))
        .id();
    let remote_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Remote harvest", other_settlement),
            JobKind::Harvest,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(remote_source)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 9, 50),
        ))
        .id();

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(local_job))
    );
    assert_eq!(
        app.world().entity(local_job).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(citizen))
    );
    assert!(
        app.world()
            .entity(remote_job)
            .get::<ClaimedByWorker>()
            .is_none()
    );
    assert_eq!(
        app.world().entity(remote_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
}

#[test]
fn citizens_ignore_open_jobs_assigned_to_other_workers() {
    let mut app = citizen_job_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(5), "Gamma"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 0),
            PhysicalPosition(Vec2::new(0.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(0.5, 0.5)),
        ))
        .id();
    let assigned_worker = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Bea", settlement),
            GridPosition::new(5, 0),
        ))
        .id();
    let near_source = app.world_mut().spawn(GridPosition::new(1, 0)).id();
    let fallback_source = app.world_mut().spawn(GridPosition::new(4, 0)).id();
    let assigned_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Assigned harvest", settlement),
            JobKind::Harvest,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(near_source)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 9, 50),
            crate::gameplay::jobs::JobAssignedWorker(assigned_worker),
        ))
        .id();
    let fallback_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Fallback harvest", settlement),
            JobKind::Harvest,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(fallback_source)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 1, 5),
        ))
        .id();

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(fallback_job))
    );
    assert_eq!(
        app.world().entity(fallback_job).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(citizen))
    );
    assert_ne!(
        app.world().entity(assigned_job).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(citizen))
    );
}

#[test]
fn open_job_search_skips_lower_priority_buckets() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();

    let mut app = citizen_job_test_app();
    install_performance_collection(&mut app);

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(6), "Delta"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Dee", settlement),
            GridPosition::new(0, 0),
            PhysicalPosition(Vec2::new(0.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(0.5, 0.5)),
        ))
        .id();
    let high_priority_source = app.world_mut().spawn(GridPosition::new(2, 0)).id();
    let low_priority_source = app.world_mut().spawn(GridPosition::new(1, 0)).id();
    let high_priority_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("High priority harvest", settlement),
            JobKind::Harvest,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(high_priority_source)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 5, 20),
        ))
        .id();
    let low_priority_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Low priority harvest", settlement),
            JobKind::Harvest,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(low_priority_source)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 1, 5),
        ))
        .id();

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(high_priority_job))
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_settlement_bucket_candidates_total"),
        2
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_candidates_total"),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_priority_buckets_scanned_total"),
        1
    );
    assert_eq!(
        app.world().entity(low_priority_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
}

#[test]
fn open_job_search_evaluates_each_viable_candidate_distance_once() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();

    let mut app = citizen_job_test_app();
    install_performance_collection(&mut app);

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(46),
            "Distance Scan",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 0),
            PhysicalPosition(Vec2::new(0.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(0.5, 0.5)),
            crate::gameplay::ai::intentions::CitizenDecisionStage::OpenJob,
        ))
        .id();

    let job_positions = [2_i32, 4, 6];
    let jobs: Vec<_> = job_positions
        .into_iter()
        .map(|x| {
            let source = app.world_mut().spawn(GridPosition::new(x, 0)).id();
            app.world_mut()
                .spawn((
                    SettlementJobBundle::new(format!("Harvest {x}"), settlement),
                    JobKind::Harvest,
                    JobLifecycle::Open,
                    JobSource(JobEndpoint::Entity(source)),
                    JobDestination(JobEndpoint::AnyPublicStorage),
                    JobPriorityInputs::new(
                        crate::gameplay::settlement::WorkCategory::Gathering,
                        3,
                        7,
                    ),
                ))
                .id()
        })
        .collect();

    let world = app.world_mut();
    world
        .run_system_once(crate::gameplay::ai::intentions::refresh_open_job_candidate_index)
        .unwrap();
    world
        .resource_mut::<crate::gameplay::ai::intentions::OrderedCitizenIntentionBatch>()
        .set_for_test([citizen]);
    world
        .run_system_once(crate::gameplay::ai::intentions::evaluate_citizen_open_job_intentions)
        .unwrap();

    assert_eq!(
        world.entity(jobs[0]).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(citizen))
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_distance_evaluations_total"),
        3
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_candidate_comparisons_total"),
        2
    );
}

#[test]
fn open_job_stage_uses_prebuilt_ordered_citizen_batch() {
    let mut app = citizen_job_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(7), "Ordered Batch"))
        .id();
    let citizen_a = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 0),
            PhysicalPosition(Vec2::new(0.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(0.5, 0.5)),
            crate::gameplay::ai::intentions::CitizenDecisionStage::OpenJob,
        ))
        .id();
    let citizen_b = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Bea", settlement),
            GridPosition::new(0, 1),
            PhysicalPosition(Vec2::new(0.5, 1.5)),
            PreviousPhysicalPosition(Vec2::new(0.5, 1.5)),
            crate::gameplay::ai::intentions::CitizenDecisionStage::OpenJob,
        ))
        .id();
    let source = app.world_mut().spawn(GridPosition::new(2, 0)).id();
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Shared harvest", settlement),
            JobKind::Harvest,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(source)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 1, 5),
        ))
        .id();

    let world = app.world_mut();
    world
        .run_system_once(crate::gameplay::ai::intentions::refresh_open_job_candidate_index)
        .unwrap();
    world
        .resource_mut::<crate::gameplay::ai::intentions::OrderedCitizenIntentionBatch>()
        .set_for_test([citizen_b, citizen_a]);
    world
        .run_system_once(crate::gameplay::ai::intentions::evaluate_citizen_open_job_intentions)
        .unwrap();

    assert_eq!(
        world.entity(job).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(citizen_b))
    );
    assert_eq!(
        world.entity(citizen_b).get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(job))
    );
    assert_ne!(
        world.entity(job).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(citizen_a))
    );
}

#[test]
fn open_job_search_skips_jobs_pending_in_another_workers_session() {
    let mut app = citizen_job_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(47),
            "Pending Session",
        ))
        .id();
    let reserving_worker = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(4, 0),
        ))
        .id();
    let searching_worker = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Bea", settlement),
            GridPosition::new(0, 0),
            PhysicalPosition(Vec2::new(0.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(0.5, 0.5)),
            crate::gameplay::ai::intentions::CitizenDecisionStage::OpenJob,
        ))
        .id();
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(1, 0),
            GridPosition::new(2, 0),
            GridPosition::new(3, 0),
            GridPosition::new(4, 0),
        ],
    );
    let reserved_job_a = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Reserved west cell", settlement),
            JobKind::FieldWork,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(field)),
            JobDestination(JobEndpoint::None),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Farming, 3, 7),
            FieldWorkStep::Plowing,
            FieldWorkCell::new(GridPosition::new(1, 0)),
            JobWorkAmount(6),
        ))
        .id();
    let reserved_job_b = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Reserved center cell", settlement),
            JobKind::FieldWork,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(field)),
            JobDestination(JobEndpoint::None),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Farming, 3, 7),
            FieldWorkStep::Plowing,
            FieldWorkCell::new(GridPosition::new(2, 0)),
            JobWorkAmount(6),
        ))
        .id();
    let available_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Available east cell", settlement),
            JobKind::FieldWork,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(field)),
            JobDestination(JobEndpoint::None),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Farming, 3, 7),
            FieldWorkStep::Plowing,
            FieldWorkCell::new(GridPosition::new(3, 0)),
            JobWorkAmount(6),
        ))
        .id();
    assert!(
        app.world_mut()
            .resource_mut::<crate::gameplay::ai::PendingJobClaims>()
            .reserve_jobs(reserving_worker, [reserved_job_a, reserved_job_b])
    );

    run_open_job_stage_for(&mut app, searching_worker);

    assert_eq!(
        app.world()
            .entity(searching_worker)
            .get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(available_job))
    );
    assert_eq!(
        app.world().entity(available_job).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(searching_worker))
    );
    assert!(
        app.world()
            .entity(reserved_job_a)
            .get::<ClaimedByWorker>()
            .is_none()
    );
    assert!(
        app.world()
            .entity(reserved_job_b)
            .get::<ClaimedByWorker>()
            .is_none()
    );
}

#[test]
fn open_job_idle_fallback_records_visible_blocked_work() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();

    let mut app = citizen_job_test_app();
    install_performance_collection(&mut app);

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(51),
            "Blocked Search",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 0),
            PhysicalPosition(Vec2::new(0.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(0.5, 0.5)),
            crate::gameplay::ai::intentions::CitizenDecisionStage::OpenJob,
        ))
        .id();
    let source = app.world_mut().spawn(GridPosition::new(2, 0)).id();
    app.world_mut().spawn((
        SettlementJobBundle::new("Blocked harvest", settlement),
        JobKind::Harvest,
        JobLifecycle::Blocked,
        JobSource(JobEndpoint::Entity(source)),
        JobDestination(JobEndpoint::AnyPublicStorage),
        JobPriorityInputs::new(WorkCategory::Gathering, 2, 5),
        JobBlockedBy(JobBlocker::MissingTool {
            tool: test_id("stone_axe"),
        }),
        JobBlockerWakeups::for_blocker(JobBlocker::MissingTool {
            tool: test_id("stone_axe"),
        }),
    ));

    let world = app.world_mut();
    world
        .run_system_once(crate::gameplay::ai::intentions::refresh_open_job_candidate_index)
        .unwrap();
    world
        .resource_mut::<crate::gameplay::ai::intentions::OrderedCitizenIntentionBatch>()
        .set_for_test([citizen]);
    world
        .run_system_once(crate::gameplay::ai::intentions::evaluate_citizen_open_job_intentions)
        .unwrap();

    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_idle_fallbacks_total"),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "idle_fallbacks_with_blocked_work_total"),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "idle_fallbacks_without_blocked_work_total"),
        0
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "idle_fallback_visible_blocked_jobs_total"),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(
            &collector,
            "idle_fallback_visible_blocked_jobs_family_harvest_total",
        ),
        1
    );
}

#[test]
fn open_job_frontier_fallback_sets_roam_for_adult_workers() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();

    let mut app = citizen_job_test_app();
    install_performance_collection(&mut app);

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(53), "Scout"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 0),
            PhysicalPosition(Vec2::new(0.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(0.5, 0.5)),
            crate::gameplay::ai::intentions::CitizenDecisionStage::OpenJob,
        ))
        .id();
    seed_frontier_for_open_job_tests(&mut app);

    run_open_job_stage_for(&mut app, citizen);

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::Roam)
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_exploration_fallbacks_total"),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_idle_fallbacks_total"),
        0
    );
}

#[test]
fn open_job_frontier_fallback_keeps_children_idle() {
    let mut app = citizen_job_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(54), "Children"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 0),
            PhysicalPosition(Vec2::new(0.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(0.5, 0.5)),
            crate::gameplay::ai::intentions::CitizenDecisionStage::OpenJob,
        ))
        .id();
    app.world_mut().entity_mut(citizen).insert((
        CitizenLifeStage::Child,
        CitizenCapabilities::for_life_stage(CitizenLifeStage::Child),
    ));
    seed_frontier_for_open_job_tests(&mut app);

    run_open_job_stage_for(&mut app, citizen);

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
}

#[test]
fn open_job_frontier_fallback_requires_known_frontier() {
    let mut app = citizen_job_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(55), "No Frontier"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 0),
            PhysicalPosition(Vec2::new(0.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(0.5, 0.5)),
            crate::gameplay::ai::intentions::CitizenDecisionStage::OpenJob,
        ))
        .id();
    seed_fully_discovered_open_job_world(&mut app);

    run_open_job_stage_for(&mut app, citizen);

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
}

#[test]
fn open_jobs_beat_frontier_exploration_fallback() {
    let mut app = citizen_job_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(56), "Open Work"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 0),
            PhysicalPosition(Vec2::new(0.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(0.5, 0.5)),
            crate::gameplay::ai::intentions::CitizenDecisionStage::OpenJob,
        ))
        .id();
    let source = app.world_mut().spawn(GridPosition::new(2, 0)).id();
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Harvest", settlement),
            JobKind::Harvest,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(source)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobPriorityInputs::new(WorkCategory::Gathering, 1, 1),
        ))
        .id();
    seed_frontier_for_open_job_tests(&mut app);

    run_open_job_stage_for(&mut app, citizen);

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
fn open_job_idle_fallback_records_ai_local_failure_without_blocked_work() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();

    let mut app = citizen_job_test_app();
    install_performance_collection(&mut app);

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(52), "Empty Search"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 0),
            PhysicalPosition(Vec2::new(0.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(0.5, 0.5)),
            crate::gameplay::ai::intentions::CitizenDecisionStage::OpenJob,
        ))
        .id();

    let world = app.world_mut();
    world
        .run_system_once(crate::gameplay::ai::intentions::refresh_open_job_candidate_index)
        .unwrap();
    world
        .resource_mut::<crate::gameplay::ai::intentions::OrderedCitizenIntentionBatch>()
        .set_for_test([citizen]);
    world
        .run_system_once(crate::gameplay::ai::intentions::evaluate_citizen_open_job_intentions)
        .unwrap();

    assert_eq!(
        ai_intentions_metric_counter(&collector, "open_job_idle_fallbacks_total"),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "idle_fallbacks_with_blocked_work_total"),
        0
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "idle_fallbacks_without_blocked_work_total"),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "idle_fallback_visible_blocked_jobs_total"),
        0
    );
}

#[test]
fn open_job_candidate_index_skips_unchanged_refreshes() {
    let mut app = citizen_job_test_app();

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(41), "Stable Index"))
        .id();
    let source = app.world_mut().spawn(GridPosition::new(2, 0)).id();
    app.world_mut().spawn((
        SettlementJobBundle::new("Harvest", settlement),
        JobKind::Harvest,
        JobLifecycle::Open,
        JobSource(JobEndpoint::Entity(source)),
        JobDestination(JobEndpoint::AnyPublicStorage),
        JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 1, 2),
    ));

    let mut schedule = Schedule::default();
    schedule.add_systems(crate::gameplay::ai::intentions::refresh_open_job_candidate_index);
    schedule.run(app.world_mut());

    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();
    install_performance_collection(&mut app);

    schedule.run(app.world_mut());

    let index = app
        .world()
        .resource::<crate::gameplay::ai::intentions::SettlementOpenJobCandidateIndex>();
    assert_eq!(index.total_candidates_for_test(), 1);
    assert_eq!(index.settlement_count_for_test(), 1);
    assert_eq!(index.settlement_candidate_count_for_test(settlement), 1);
    assert_eq!(
        ai_intentions_metric_counter(&collector, "refreshed_open_job_index_settlements_total"),
        0
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "removed_open_job_index_jobs_total"),
        0
    );
}

#[test]
fn open_job_candidate_index_updates_only_changed_settlement() {
    let mut app = citizen_job_test_app();

    let alpha = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(42), "Alpha"))
        .id();
    let beta = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(43), "Beta"))
        .id();
    let alpha_source = app.world_mut().spawn(GridPosition::new(2, 0)).id();
    let beta_source = app.world_mut().spawn(GridPosition::new(2, 1)).id();
    let alpha_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Alpha Harvest", alpha),
            JobKind::Harvest,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(alpha_source)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 1, 2),
        ))
        .id();
    app.world_mut().spawn((
        SettlementJobBundle::new("Beta Harvest", beta),
        JobKind::Harvest,
        JobLifecycle::Open,
        JobSource(JobEndpoint::Entity(beta_source)),
        JobDestination(JobEndpoint::AnyPublicStorage),
        JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 1, 2),
    ));

    let mut schedule = Schedule::default();
    schedule.add_systems(crate::gameplay::ai::intentions::refresh_open_job_candidate_index);
    schedule.run(app.world_mut());
    app.world_mut()
        .entity_mut(alpha_job)
        .insert(JobPriorityInputs::new(
            crate::gameplay::settlement::WorkCategory::Gathering,
            5,
            9,
        ));

    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();
    install_performance_collection(&mut app);

    schedule.run(app.world_mut());

    let index = app
        .world()
        .resource::<crate::gameplay::ai::intentions::SettlementOpenJobCandidateIndex>();
    assert_eq!(index.total_candidates_for_test(), 2);
    assert_eq!(index.settlement_count_for_test(), 2);
    assert_eq!(index.settlement_candidate_count_for_test(alpha), 1);
    assert_eq!(index.settlement_candidate_count_for_test(beta), 1);
    assert_eq!(
        ai_intentions_metric_counter(&collector, "refreshed_open_job_index_settlements_total"),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "removed_open_job_index_jobs_total"),
        0
    );
}

#[test]
fn open_job_candidate_index_removes_despawned_jobs() {
    let mut app = citizen_job_test_app();

    let alpha = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(44), "Alpha"))
        .id();
    let beta = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(45), "Beta"))
        .id();
    let alpha_source = app.world_mut().spawn(GridPosition::new(2, 0)).id();
    let beta_source = app.world_mut().spawn(GridPosition::new(2, 1)).id();
    let alpha_job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Alpha Harvest", alpha),
            JobKind::Harvest,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(alpha_source)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 1, 2),
        ))
        .id();
    app.world_mut().spawn((
        SettlementJobBundle::new("Beta Harvest", beta),
        JobKind::Harvest,
        JobLifecycle::Open,
        JobSource(JobEndpoint::Entity(beta_source)),
        JobDestination(JobEndpoint::AnyPublicStorage),
        JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 1, 2),
    ));

    let mut schedule = Schedule::default();
    schedule.add_systems(crate::gameplay::ai::intentions::refresh_open_job_candidate_index);
    schedule.run(app.world_mut());
    assert!(app.world_mut().despawn(alpha_job));

    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();
    install_performance_collection(&mut app);

    schedule.run(app.world_mut());

    let index = app
        .world()
        .resource::<crate::gameplay::ai::intentions::SettlementOpenJobCandidateIndex>();
    assert_eq!(index.total_candidates_for_test(), 1);
    assert_eq!(index.settlement_count_for_test(), 1);
    assert_eq!(index.settlement_candidate_count_for_test(alpha), 0);
    assert_eq!(index.settlement_candidate_count_for_test(beta), 1);
    assert_eq!(
        ai_intentions_metric_counter(&collector, "removed_open_job_index_jobs_total"),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "refreshed_open_job_index_settlements_total"),
        1
    );
}

#[test]
fn open_job_candidate_index_excludes_blocked_jobs_but_keeps_worker_local_open_candidates() {
    let mut app = citizen_job_test_app();

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(46),
            "Blocked Boundary",
        ))
        .id();
    let assigned_worker = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 0),
        ))
        .id();
    let blocked_source = app.world_mut().spawn(GridPosition::new(2, 0)).id();
    let open_source = app.world_mut().spawn(GridPosition::new(3, 0)).id();
    app.world_mut().spawn((
        SettlementJobBundle::new("Blocked Harvest", settlement),
        JobKind::Harvest,
        JobLifecycle::Blocked,
        JobSource(JobEndpoint::Entity(blocked_source)),
        JobDestination(JobEndpoint::AnyPublicStorage),
        JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 5, 9),
        JobBlockedBy(JobBlocker::MissingTool {
            tool: test_id("wooden_spear"),
        }),
    ));
    app.world_mut().spawn((
        SettlementJobBundle::new("Assigned Harvest", settlement),
        JobKind::Harvest,
        JobLifecycle::Open,
        JobSource(JobEndpoint::Entity(open_source)),
        JobDestination(JobEndpoint::AnyPublicStorage),
        JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 5, 9),
        JobAssignedWorker(assigned_worker),
    ));

    let mut schedule = Schedule::default();
    schedule.add_systems(crate::gameplay::ai::intentions::refresh_open_job_candidate_index);
    schedule.run(app.world_mut());

    let index = app
        .world()
        .resource::<crate::gameplay::ai::intentions::SettlementOpenJobCandidateIndex>();
    assert_eq!(index.total_candidates_for_test(), 1);
    assert_eq!(index.settlement_candidate_count_for_test(settlement), 1);
}

#[test]
fn open_job_candidate_index_refreshes_field_work_payload_changes() {
    let mut app = citizen_job_test_app();

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(47),
            "Field Payload",
        ))
        .id();
    let field = app.world_mut().spawn(GridPosition::new(6, 3)).id();
    let resource = test_id("barley_grain");
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Sow north field", settlement),
            JobKind::FieldWork,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(field)),
            JobDestination(JobEndpoint::None),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Farming, 3, 7),
            FieldWorkStep::Sowing,
            FieldWorkCell::new(GridPosition::new(4, 5)),
            JobResourceAmount {
                resource,
                amount: 2,
            },
            JobWorkAmount(8),
        ))
        .id();

    let mut schedule = Schedule::default();
    schedule.add_systems(crate::gameplay::ai::intentions::refresh_open_job_candidate_index);
    schedule.run(app.world_mut());

    let payload = app
        .world()
        .resource::<crate::gameplay::ai::intentions::SettlementOpenJobCandidateIndex>()
        .field_work_payload_for_test(job)
        .expect("field payload should be indexed");
    assert_eq!(payload.field, field);
    assert_eq!(
        payload.target_cell,
        FieldWorkCell::new(GridPosition::new(4, 5))
    );
    assert_eq!(payload.step, FieldWorkStep::Sowing);
    assert_eq!(
        payload.resource_amount,
        Some(JobResourceAmount {
            resource,
            amount: 2,
        })
    );
    assert_eq!(payload.work_amount, JobWorkAmount(8));

    app.world_mut()
        .entity_mut(job)
        .insert(FieldWorkCell::new(GridPosition::new(5, 5)));
    schedule.run(app.world_mut());
    let payload = app
        .world()
        .resource::<crate::gameplay::ai::intentions::SettlementOpenJobCandidateIndex>()
        .field_work_payload_for_test(job)
        .expect("field payload should refresh after cell change");
    assert_eq!(
        payload.target_cell,
        FieldWorkCell::new(GridPosition::new(5, 5))
    );

    app.world_mut()
        .entity_mut(job)
        .insert(FieldWorkStep::Harvesting);
    schedule.run(app.world_mut());
    let payload = app
        .world()
        .resource::<crate::gameplay::ai::intentions::SettlementOpenJobCandidateIndex>()
        .field_work_payload_for_test(job)
        .expect("field payload should refresh after step change");
    assert_eq!(payload.step, FieldWorkStep::Harvesting);

    app.world_mut().entity_mut(job).insert(JobResourceAmount {
        resource,
        amount: 4,
    });
    schedule.run(app.world_mut());
    let payload = app
        .world()
        .resource::<crate::gameplay::ai::intentions::SettlementOpenJobCandidateIndex>()
        .field_work_payload_for_test(job)
        .expect("field payload should refresh after resource change");
    assert_eq!(
        payload.resource_amount,
        Some(JobResourceAmount {
            resource,
            amount: 4,
        })
    );

    app.world_mut().entity_mut(job).insert(JobWorkAmount(12));
    schedule.run(app.world_mut());
    let payload = app
        .world()
        .resource::<crate::gameplay::ai::intentions::SettlementOpenJobCandidateIndex>()
        .field_work_payload_for_test(job)
        .expect("field payload should refresh after work amount change");
    assert_eq!(payload.work_amount, JobWorkAmount(12));
}

#[test]
fn field_session_candidates_exclude_pending_claimed_assigned_and_invalid_cells() {
    let navigation = NavigationGrid::new(UVec2::new(16, 16), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();
    install_performance_collection(&mut app);
    crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(app.world_mut());

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(60),
            "Field Session Exclusions",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 0),
        ))
        .id();
    let other_worker = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Bea", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(1, 0),
            GridPosition::new(2, 0),
            GridPosition::new(3, 0),
        ],
    );

    let seed_job = spawn_field_work_job(
        &mut app,
        settlement,
        field,
        "Seed plow",
        FieldWorkStep::Plowing,
        GridPosition::new(1, 0),
        None,
        6,
    );
    let compatible_job = spawn_field_work_job(
        &mut app,
        settlement,
        field,
        "Compatible plow",
        FieldWorkStep::Plowing,
        GridPosition::new(2, 0),
        None,
        6,
    );
    let pending_claim_job = spawn_field_work_job(
        &mut app,
        settlement,
        field,
        "Pending plow",
        FieldWorkStep::Plowing,
        GridPosition::new(3, 0),
        None,
        6,
    );
    let assigned_job = spawn_field_work_job(
        &mut app,
        settlement,
        field,
        "Assigned plow",
        FieldWorkStep::Plowing,
        GridPosition::new(4, 0),
        None,
        6,
    );
    app.world_mut()
        .entity_mut(assigned_job)
        .insert(JobAssignedWorker(other_worker));
    let invalid_cell_job = spawn_field_work_job(
        &mut app,
        settlement,
        field,
        "Invalid plow",
        FieldWorkStep::Plowing,
        GridPosition::new(9, 9),
        None,
        6,
    );
    let wrong_step_job = spawn_field_work_job(
        &mut app,
        settlement,
        field,
        "Wrong step",
        FieldWorkStep::Tending,
        GridPosition::new(3, 0),
        None,
        6,
    );
    app.world_mut().spawn((
        SettlementJobBundle::new("Blocked plow", settlement),
        JobKind::FieldWork,
        JobLifecycle::Blocked,
        JobSource(JobEndpoint::Entity(field)),
        JobDestination(JobEndpoint::None),
        JobPriorityInputs::new(WorkCategory::Farming, 3, 7),
        FieldWorkStep::Plowing,
        FieldWorkCell::new(GridPosition::new(5, 0)),
        JobWorkAmount(6),
    ));

    app.world_mut()
        .resource_mut::<crate::gameplay::ai::PendingJobClaims>()
        .reserve_job(other_worker, pending_claim_job);

    refresh_open_job_index(&mut app);
    let report = collect_field_session_report(&mut app, citizen, seed_job);
    let collected = report
        .candidates
        .iter()
        .map(|candidate| (candidate.job, candidate.target_cell.grid_position()))
        .collect::<Vec<_>>();

    assert_eq!(
        field_session_job_ids(&collected),
        vec![seed_job, compatible_job]
    );
    assert!(!field_session_job_ids(&collected).contains(&pending_claim_job));
    assert!(!field_session_job_ids(&collected).contains(&assigned_job));
    assert!(!field_session_job_ids(&collected).contains(&invalid_cell_job));
    assert!(!field_session_job_ids(&collected).contains(&wrong_step_job));
    assert_eq!(report.diagnostics.seed_field_label, "Barley Field");
    assert_eq!(
        report.diagnostics.rejection_counts,
        BTreeMap::from([
            (
                crate::gameplay::ai::intentions::FieldWorkSessionCandidateRejectionKind::AssignedWorker,
                1,
            ),
            (
                crate::gameplay::ai::intentions::FieldWorkSessionCandidateRejectionKind::MissingInteractionArea,
                1,
            ),
            (
                crate::gameplay::ai::intentions::FieldWorkSessionCandidateRejectionKind::PendingClaim,
                1,
            ),
            (
                crate::gameplay::ai::intentions::FieldWorkSessionCandidateRejectionKind::WrongStep,
                1,
            ),
        ])
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "field_session_rejections_assigned_worker_total"),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(
            &collector,
            "field_session_rejections_missing_interaction_area_total"
        ),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "field_session_rejections_pending_claim_total"),
        1
    );
    assert_eq!(
        ai_intentions_metric_counter(&collector, "field_session_rejections_wrong_step_total"),
        1
    );
}

#[test]
fn field_session_candidates_cap_sowing_by_total_unreserved_seed() {
    let navigation = NavigationGrid::new(UVec2::new(16, 16), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();
    install_performance_collection(&mut app);
    crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(app.world_mut());

    let barley_grain = test_id("barley_grain");
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(61), "Seed Cap"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 0),
        ))
        .id();
    spawn_public_storage(
        &mut app,
        settlement,
        GridPosition::new(0, 1),
        12,
        &[(barley_grain, 2)],
    );
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(1, 0),
            GridPosition::new(2, 0),
            GridPosition::new(3, 0),
        ],
    );
    let seed_job = spawn_field_work_job(
        &mut app,
        settlement,
        field,
        "Seed sow",
        FieldWorkStep::Sowing,
        GridPosition::new(1, 0),
        Some(JobResourceAmount {
            resource: barley_grain,
            amount: 1,
        }),
        6,
    );
    let second_job = spawn_field_work_job(
        &mut app,
        settlement,
        field,
        "Second sow",
        FieldWorkStep::Sowing,
        GridPosition::new(2, 0),
        Some(JobResourceAmount {
            resource: barley_grain,
            amount: 1,
        }),
        6,
    );
    let third_job = spawn_field_work_job(
        &mut app,
        settlement,
        field,
        "Third sow",
        FieldWorkStep::Sowing,
        GridPosition::new(3, 0),
        Some(JobResourceAmount {
            resource: barley_grain,
            amount: 1,
        }),
        6,
    );

    refresh_open_job_index(&mut app);
    let report = collect_field_session_report(&mut app, citizen, seed_job);
    let collected = report
        .candidates
        .iter()
        .map(|candidate| (candidate.job, candidate.target_cell.grid_position()))
        .collect::<Vec<_>>();

    assert_eq!(
        field_session_job_ids(&collected),
        vec![seed_job, second_job]
    );
    assert!(!field_session_job_ids(&collected).contains(&third_job));
    assert!(report.diagnostics.rejections.iter().any(|rejection| {
        rejection.job == third_job
            && rejection.reason
                == crate::gameplay::ai::intentions::FieldWorkSessionCandidateRejectionKind::ResourceCap
            && rejection.resource == Some(barley_grain)
    }));
    assert_eq!(
        ai_intentions_metric_counter(&collector, "field_session_rejections_resource_cap_total"),
        1
    );
}

#[test]
fn field_session_candidates_report_session_cap_rejections() {
    let navigation = NavigationGrid::new(UVec2::new(16, 16), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();
    install_performance_collection(&mut app);
    crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(app.world_mut());

    app.world_mut()
        .insert_resource(crate::gameplay::ai::WorkSessionCapPolicy {
            max_jobs: 2,
            ..crate::gameplay::ai::WorkSessionCapPolicy::default()
        });

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(641),
            "Session Cap Diagnostics",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 0),
        ))
        .id();
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(1, 0),
            GridPosition::new(2, 0),
            GridPosition::new(3, 0),
        ],
    );
    let seed_job = spawn_field_work_job(
        &mut app,
        settlement,
        field,
        "Seed plow",
        FieldWorkStep::Plowing,
        GridPosition::new(1, 0),
        None,
        6,
    );
    let second_job = spawn_field_work_job(
        &mut app,
        settlement,
        field,
        "Second plow",
        FieldWorkStep::Plowing,
        GridPosition::new(2, 0),
        None,
        6,
    );
    let third_job = spawn_field_work_job(
        &mut app,
        settlement,
        field,
        "Third plow",
        FieldWorkStep::Plowing,
        GridPosition::new(3, 0),
        None,
        6,
    );

    refresh_open_job_index(&mut app);
    let report = collect_field_session_report(&mut app, citizen, seed_job);

    assert_eq!(
        report
            .candidates
            .iter()
            .map(|candidate| candidate.job)
            .collect::<Vec<_>>(),
        vec![seed_job, second_job]
    );
    assert!(report.diagnostics.rejections.iter().any(|rejection| {
        rejection.job == third_job
            && rejection.reason
                == crate::gameplay::ai::intentions::FieldWorkSessionCandidateRejectionKind::SessionCap
            && rejection.cap == Some(crate::gameplay::ai::WorkSessionCap::Jobs)
    }));
    assert_eq!(
        ai_intentions_metric_counter(&collector, "field_session_rejections_session_cap_total"),
        1
    );
}

#[test]
fn field_session_candidates_cap_harvest_by_total_public_storage_capacity() {
    let navigation = NavigationGrid::new(UVec2::new(16, 16), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(app.world_mut());

    let barley_sheaf = test_id("barley_sheaf");
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(62),
            "Harvest Capacity",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 0),
        ))
        .id();
    spawn_public_storage(&mut app, settlement, GridPosition::new(0, 1), 2, &[]);
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(1, 0),
            GridPosition::new(2, 0),
            GridPosition::new(3, 0),
        ],
    );
    let seed_job = spawn_field_work_job(
        &mut app,
        settlement,
        field,
        "Seed harvest",
        FieldWorkStep::Harvesting,
        GridPosition::new(1, 0),
        Some(JobResourceAmount {
            resource: barley_sheaf,
            amount: 1,
        }),
        6,
    );
    let second_job = spawn_field_work_job(
        &mut app,
        settlement,
        field,
        "Second harvest",
        FieldWorkStep::Harvesting,
        GridPosition::new(2, 0),
        Some(JobResourceAmount {
            resource: barley_sheaf,
            amount: 1,
        }),
        6,
    );
    let third_job = spawn_field_work_job(
        &mut app,
        settlement,
        field,
        "Third harvest",
        FieldWorkStep::Harvesting,
        GridPosition::new(3, 0),
        Some(JobResourceAmount {
            resource: barley_sheaf,
            amount: 1,
        }),
        6,
    );

    refresh_open_job_index(&mut app);
    let collected = collect_field_session_candidates(&mut app, citizen, seed_job);

    assert_eq!(
        field_session_job_ids(&collected),
        vec![seed_job, second_job]
    );
    assert!(!field_session_job_ids(&collected).contains(&third_job));
}

#[test]
fn field_session_candidates_are_deterministic_and_stop_at_job_caps() {
    let expected_cells = vec![
        GridPosition::new(1, 0),
        GridPosition::new(2, 0),
        GridPosition::new(3, 0),
        GridPosition::new(4, 0),
    ];
    let order_a = [
        GridPosition::new(1, 0),
        GridPosition::new(4, 0),
        GridPosition::new(2, 0),
        GridPosition::new(5, 0),
        GridPosition::new(3, 0),
    ];
    let order_b = [
        GridPosition::new(1, 0),
        GridPosition::new(3, 0),
        GridPosition::new(5, 0),
        GridPosition::new(2, 0),
        GridPosition::new(4, 0),
    ];

    let collected_a = collect_plowing_session_cells(order_a);
    let collected_b = collect_plowing_session_cells(order_b);

    assert_eq!(collected_a, expected_cells);
    assert_eq!(collected_b, expected_cells);
}

fn spawn_barley_field(
    app: &mut App,
    settlement: Entity,
    cells: impl IntoIterator<Item = GridPosition>,
) -> Entity {
    let footprint = crate::gameplay::farming::FieldFootprint::from_cells(cells);
    app.world_mut()
        .spawn((
            Name::new("Barley Field"),
            crate::gameplay::farming::CultivatedField,
            BelongsToSettlement(settlement),
            crate::gameplay::farming::FieldCrop(
                crate::gameplay::farming::CropId::from_authored_key("barley"),
            ),
            footprint.clone(),
            crate::gameplay::farming::FieldCellStates::from_footprint(
                &footprint,
                crate::gameplay::world::WORLD_CALENDAR.default_start_season(),
            ),
            crate::gameplay::farming::FieldLifecycleStage::default(),
            crate::gameplay::farming::FieldSeasonalWorkState::default(),
            crate::gameplay::farming::FieldHarvestState::default(),
        ))
        .id()
}

fn spawn_open_recipe_job(
    app: &mut App,
    settlement: Entity,
    name: &str,
    source: Entity,
    labor_priority: i32,
    target_deficit: u32,
    work_amount: u16,
) -> Entity {
    spawn_open_recipe_job_with_urgency(
        app,
        settlement,
        name,
        source,
        labor_priority,
        JobUrgency::Normal,
        target_deficit,
        work_amount,
    )
}

fn spawn_open_recipe_job_with_urgency(
    app: &mut App,
    settlement: Entity,
    name: &str,
    source: Entity,
    labor_priority: i32,
    urgency: JobUrgency,
    target_deficit: u32,
    work_amount: u16,
) -> Entity {
    app.world_mut()
        .spawn((
            SettlementJobBundle::new(name, settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(source)),
            JobDestination(JobEndpoint::None),
            JobPriorityInputs::new_with_urgency(
                crate::gameplay::settlement::WorkCategory::Processing,
                labor_priority,
                urgency,
                target_deficit,
            ),
            JobWorkAmount(work_amount),
        ))
        .id()
}

fn spawn_open_harvest_job_with_urgency(
    app: &mut App,
    settlement: Entity,
    name: &str,
    source: Entity,
    labor_priority: i32,
    urgency: JobUrgency,
    target_deficit: u32,
) -> Entity {
    app.world_mut()
        .spawn((
            SettlementJobBundle::new(name, settlement),
            JobKind::Harvest,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(source)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobPriorityInputs::new_with_urgency(
                crate::gameplay::settlement::WorkCategory::Gathering,
                labor_priority,
                urgency,
                target_deficit,
            ),
        ))
        .id()
}

fn run_open_job_stage_for(app: &mut App, citizen: Entity) {
    let world = app.world_mut();
    world
        .run_system_once(crate::gameplay::ai::intentions::refresh_open_job_candidate_index)
        .unwrap();
    world
        .resource_mut::<crate::gameplay::ai::intentions::OrderedCitizenIntentionBatch>()
        .set_for_test([citizen]);
    world
        .run_system_once(crate::gameplay::ai::intentions::evaluate_citizen_open_job_intentions)
        .unwrap();
}

fn seed_frontier_for_open_job_tests(app: &mut App) {
    let mut exploration = crate::gameplay::world::WorldExplorationState::default();
    exploration.initialize_map(UVec2::new(4, 4));
    assert!(exploration.set_cell_discovered(GridPosition::new(0, 0)));
    app.world_mut().insert_resource(exploration);
}

fn seed_fully_discovered_open_job_world(app: &mut App) {
    let mut exploration = crate::gameplay::world::WorldExplorationState::default();
    exploration.initialize_map(UVec2::new(4, 4));
    for y in 0..4 {
        for x in 0..4 {
            assert!(exploration.set_cell_discovered(GridPosition::new(x, y)));
        }
    }
    app.world_mut().insert_resource(exploration);
}

fn refresh_open_job_index(app: &mut App) {
    app.world_mut()
        .run_system_once(crate::gameplay::ai::intentions::refresh_open_job_candidate_index)
        .unwrap();
}

fn collect_open_job_stage_diagnostics(
    app: &mut App,
    settlement: Entity,
) -> crate::gameplay::ai::intentions::SettlementOpenJobStageDiagnostics {
    refresh_open_job_index(app);
    crate::gameplay::ai::intentions::collect_open_job_stage_diagnostics(app.world_mut(), settlement)
}

fn collect_field_session_report(
    app: &mut App,
    citizen: Entity,
    seed_job: Entity,
) -> crate::gameplay::ai::intentions::FieldWorkSessionCollectionReport {
    app.world_mut()
        .run_system_once(
            move |open_job_index: Res<crate::gameplay::ai::intentions::SettlementOpenJobCandidateIndex>,
                  pending_claims: Res<crate::gameplay::ai::PendingJobClaims>,
                  settlements: Query<&BelongsToSettlement>,
                  field_queries: crate::gameplay::ai::queries::FieldQueries,
                  inventory_queries: crate::gameplay::ai::queries::InventoryQueries,
                  reservations: crate::gameplay::ai::queries::ReservationQueries,
                  field_names: Query<&'static Name>,
                  perf_collector: Option<Res<crate::gameplay::testing::performance::AppPerformanceCollector>>,
                  work_session_cap_policy: Res<crate::gameplay::ai::WorkSessionCapPolicy>| {
                let payload = open_job_index
                    .field_work_payload_for_test(seed_job)
                    .expect("seed field-work job should be indexed");
                open_job_index.collect_field_work_session_candidates_with_diagnostics(
                    crate::gameplay::ai::intentions::FieldWorkSessionSeed {
                        job: seed_job,
                        settlement: settlements
                            .get(seed_job)
                            .expect("seed job should belong to a settlement")
                            .settlement(),
                        field: payload.field,
                        target_cell: payload.target_cell,
                        step: payload.step,
                        resource_amount: payload.resource_amount,
                        work_amount: payload.work_amount,
                    },
                    crate::gameplay::ai::intentions::FieldWorkSessionCollectionCtx {
                        worker: citizen,
                        pending_claims: &pending_claims,
                        field_queries: &field_queries,
                        availability: Some(
                            crate::gameplay::ai::intentions::FieldWorkSessionAvailabilityCtx {
                                inventory_queries: &inventory_queries,
                                reservations: &reservations,
                            },
                        ),
                        field_names: Some(&field_names),
                        work_session_cap_policy: *work_session_cap_policy,
                        game_time_config: crate::prelude::GameTimeConfig::default(),
                        perf_collector: perf_collector.as_deref().map(|collector| &collector.0),
                    },
                )
            },
        )
        .unwrap()
}

fn collect_field_session_candidates(
    app: &mut App,
    citizen: Entity,
    seed_job: Entity,
) -> Vec<(Entity, GridPosition)> {
    collect_field_session_report(app, citizen, seed_job)
        .candidates
        .into_iter()
        .map(|candidate| (candidate.job, candidate.target_cell.grid_position()))
        .collect()
}

fn field_session_job_ids(candidates: &[(Entity, GridPosition)]) -> Vec<Entity> {
    candidates.iter().map(|(job, _)| *job).collect()
}

fn spawn_public_storage(
    app: &mut App,
    settlement: Entity,
    position: GridPosition,
    capacity: u32,
    resources: &[(ResourceId, u32)],
) -> Entity {
    let mut inventory = Inventory::default();
    for &(resource, amount) in resources {
        add_inventory_resource(&mut inventory, resource, amount);
    }

    app.world_mut()
        .spawn((
            BelongsToSettlement(settlement),
            position,
            StorageAccess::Public,
            PublicStorageCapacity(capacity),
            inventory,
        ))
        .id()
}

fn spawn_field_work_job(
    app: &mut App,
    settlement: Entity,
    field: Entity,
    name: &str,
    step: FieldWorkStep,
    cell: GridPosition,
    resource_amount: Option<JobResourceAmount>,
    work_amount: u16,
) -> Entity {
    let mut entity = app.world_mut().spawn((
        SettlementJobBundle::new(name, settlement),
        JobKind::FieldWork,
        JobLifecycle::Open,
        JobSource(JobEndpoint::Entity(field)),
        JobDestination(JobEndpoint::None),
        JobPriorityInputs::new(WorkCategory::Farming, 3, 7),
        step,
        FieldWorkCell::new(cell),
        JobWorkAmount(work_amount),
    ));
    if let Some(resource_amount) = resource_amount {
        entity.insert(resource_amount);
    }
    entity.id()
}

fn collect_plowing_session_cells(order: [GridPosition; 5]) -> Vec<GridPosition> {
    let navigation = NavigationGrid::new(UVec2::new(16, 16), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(app.world_mut());

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(63),
            "Deterministic Caps",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 0),
        ))
        .id();
    let field = spawn_barley_field(&mut app, settlement, order.iter().copied());

    let mut seed_job = None;
    for (index, cell) in order.into_iter().enumerate() {
        let job = spawn_field_work_job(
            &mut app,
            settlement,
            field,
            "Plow",
            FieldWorkStep::Plowing,
            cell,
            None,
            6,
        );
        if index == 0 {
            seed_job = Some(job);
        }
    }

    refresh_open_job_index(&mut app);
    collect_field_session_candidates(&mut app, citizen, seed_job.expect("seed job should exist"))
        .into_iter()
        .map(|(_, cell)| cell)
        .collect()
}
