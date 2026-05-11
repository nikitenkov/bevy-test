use super::*;
use crate::gameplay::farming::{
    CultivatedField, FieldCellStates, FieldCrop, FieldFootprint, FieldHarvestState,
    FieldLifecycleStage, FieldSeasonalWorkState,
};
use crate::gameplay::jobs::{FieldWorkStep, JobBlockedBy, JobBlocker};
use crate::gameplay::settlement::BelongsToSettlement;
use crate::prelude::*;

#[test]
fn bare_field_reports_crop_footprint_season_and_future_work() {
    let mut fixture = UiInspectionFixture::new();
    let field = spawn_barley_field(
        &mut fixture,
        FieldLifecycleStage::Fallow,
        Season::Autumn,
        FieldHarvestState::default(),
    );

    let view = expect_cultivated_field_inspection(fixture.select_entity(field).inspection_view());

    assert_eq!(view.crop_label, "Barley");
    assert_eq!(view.field_label, "Barley Field");
    assert_eq!(view.stage, FieldLifecycleStage::Fallow);
    assert_eq!(view.season, Season::Autumn);
    assert_eq!(view.footprint.area, 4);
    assert_eq!(view.next_work.step, Some(FieldWorkStep::Plowing));
    assert_eq!(view.cell_progress.fallow_cells, 4);
    assert_eq!(
        view.season_status,
        FieldSeasonStatusView::Waiting {
            seasons: vec![Season::Spring]
        }
    );
    assert_eq!(
        view.next_work.status,
        FieldWorkStatusView::Blocked(FieldWorkBlockerView::Season {
            seasons: vec![Season::Spring]
        })
    );
    assert_eq!(
        view.expected_harvest,
        Some(ResourceAmountView {
            resource: resource("barley_sheaf"),
            amount: 24,
        })
    );

    let (_, body) = build_cultivated_field_inspection(fixture.world_mut(), field);
    assert!(body.contains("Crop: Barley"));
    assert!(body.contains("Footprint: 4 cells (2x2 at 2, 2)"));
    assert!(body.contains("Cell Progress: 4 fallow"));
    assert!(body.contains("Next Work: Plowing"));
    assert!(body.contains("Work Status: blocked by season; waiting for Spring"));
    assert!(body.contains("Expected Output: 24 Barley Sheaf"));
}

#[test]
fn prepared_field_reports_missing_seed_needs() {
    let mut fixture = UiInspectionFixture::new();
    fixture
        .season(Season::Spring, 0)
        .stock(resource("primitive_spud"), 1, 1);
    let field = spawn_barley_field(
        &mut fixture,
        FieldLifecycleStage::Prepared,
        Season::Spring,
        FieldHarvestState::default(),
    );

    let view = expect_cultivated_field_inspection(fixture.select_entity(field).inspection_view());

    assert_eq!(view.next_work.step, Some(FieldWorkStep::Sowing));
    assert_eq!(view.cell_progress.prepared_cells, 4);
    assert_eq!(
        view.seed_requirement,
        Some(ResourceAmountView {
            resource: resource("barley_grain"),
            amount: 4,
        })
    );
    assert_eq!(view.seed_public_amount, Some(0));
    assert_eq!(
        view.next_work.status,
        FieldWorkStatusView::Blocked(FieldWorkBlockerView::MissingSeed {
            resource: resource("barley_grain"),
            required: 4,
            public: 0,
        })
    );

    let (_, body) = build_cultivated_field_inspection(fixture.world_mut(), field);
    assert!(body.contains("Cell Progress: 4 plowed"));
    assert!(body.contains("Next Work: Sowing"));
    assert!(body.contains("Work Status: blocked by seed supply; need 4 Barley Grain, 0 public"));
    assert!(body.contains("Sowable Cells: 4 / 4"));
    assert!(body.contains("Seed Needed: 4 Barley Grain"));
    assert!(body.contains("Seed Public: 0 Barley Grain"));
}

#[test]
fn prepared_field_surfaces_planning_summary_and_cell_rows() {
    let mut fixture = UiInspectionFixture::new();
    fixture
        .season(Season::Spring, 0)
        .stock(resource("primitive_spud"), 1, 1);
    let field = spawn_barley_field(
        &mut fixture,
        FieldLifecycleStage::Prepared,
        Season::Spring,
        FieldHarvestState::default(),
    );
    install_missing_seed_field_work_planning(&mut fixture, field);
    for cell in missing_seed_planning_cells() {
        spawn_blocked_sowing_job_at_cell(&mut fixture, field, cell);
    }

    let view = expect_cultivated_field_inspection(fixture.select_entity(field).inspection_view());
    let planning = view
        .planning
        .expect("prepared field should surface planning summary");

    assert_eq!(planning.snapshot_rows, 4);
    assert_eq!(planning.actionable_rows, 0);
    assert_eq!(planning.blocked_rows, 4);
    assert!(!planning.settlement_dirty);
    assert!(planning.live_job_match);
    assert_eq!(view.planned_cells.len(), 4);
    assert!(
        view.planned_cells
            .iter()
            .all(|cell| cell.step == FieldWorkStep::Sowing)
    );
    assert!(view.planned_cells.iter().all(|cell| matches!(
        &cell.status,
        FieldWorkStatusView::Blocked(FieldWorkBlockerView::MissingSeed {
            resource: missing_resource,
            required: 1,
            public: 0,
        }) if *missing_resource == resource("barley_grain")
    )));

    let (_, body) = build_cultivated_field_inspection(fixture.world_mut(), field);
    assert!(body.contains("Snapshot Rows: 4 total; 0 ready, 4 blocked"));
    assert!(body.contains("Settlement Dirty: no"));
    assert!(body.contains("Live Jobs Match: yes"));
    assert!(body.contains("Cell 2, 2: Sowing"));
    assert!(body.contains("blocked by seed supply; need 1 Barley Grain, 0 public"));
    assert!(body.contains("live job Blocked"));
}

#[test]
fn prepared_field_reports_food_protected_seed_blocker_copy() {
    let mut fixture = UiInspectionFixture::new();
    fixture
        .season(Season::Spring, 0)
        .stock(resource("primitive_spud"), 1, 1);
    let field = spawn_barley_field(
        &mut fixture,
        FieldLifecycleStage::Prepared,
        Season::Spring,
        FieldHarvestState::default(),
    );
    spawn_blocked_sowing_job(
        &mut fixture,
        field,
        JobBlocker::SourceProtectedForFood {
            source: JobEndpoint::AnyPublicStorage,
            resource: resource("barley_grain"),
        },
    );

    let view = expect_cultivated_field_inspection(fixture.select_entity(field).inspection_view());

    assert_eq!(
        view.next_work.status,
        FieldWorkStatusView::Blocked(FieldWorkBlockerView::SeedProtectedForFood {
            resource: resource("barley_grain"),
        })
    );

    let (_, body) = build_cultivated_field_inspection(fixture.world_mut(), field);
    assert!(
        body.contains("Work Status: blocked by seed supply; Barley Grain is protected for food")
    );
}

#[test]
fn prepared_field_reports_seed_reserve_protected_blocker_copy() {
    let mut fixture = UiInspectionFixture::new();
    fixture
        .season(Season::Spring, 0)
        .stock(resource("primitive_spud"), 1, 1)
        .stock_summary(
            resource("barley_grain"),
            crate::gameplay::economy::ResourceSummary {
                total_owned: 4,
                fetchable_public: 0,
                reserved_or_committed: 4,
            },
        );
    let field = spawn_barley_field(
        &mut fixture,
        FieldLifecycleStage::Prepared,
        Season::Spring,
        FieldHarvestState::default(),
    );
    let settlement = fixture.settlement();
    let stash = fixture.public_stash(GridPosition::new(1, 1));
    fixture.world_mut().spawn((
        Name::new("Seed reservation"),
        crate::gameplay::economy::ResourceReservation,
        crate::gameplay::economy::Reservation {
            resource: resource("barley_grain"),
            amount: 4,
            kind: crate::gameplay::economy::ReservationKind::Source,
            purpose: crate::gameplay::catalog::vanilla_ids::reservation_purposes::SEED_SOURCE,
        },
        crate::gameplay::economy::ReservesTarget(stash),
        crate::gameplay::economy::ReservationMemberOfSettlement(settlement),
    ));

    let view = expect_cultivated_field_inspection(fixture.select_entity(field).inspection_view());

    assert_eq!(
        view.next_work.status,
        FieldWorkStatusView::Blocked(FieldWorkBlockerView::SeedProtectedForSeed {
            resource: resource("barley_grain"),
            reserved: 4,
        })
    );

    let (_, body) = build_cultivated_field_inspection(fixture.world_mut(), field);
    assert!(body.contains(
        "Work Status: blocked by seed supply; Barley Grain seed reserve protected (4 reserved)"
    ));
}

#[test]
fn prepared_field_reports_unrelated_reservation_seed_blocker_copy() {
    let mut fixture = UiInspectionFixture::new();
    fixture
        .season(Season::Spring, 0)
        .stock(resource("primitive_spud"), 1, 1)
        .stock_summary(
            resource("barley_grain"),
            crate::gameplay::economy::ResourceSummary {
                total_owned: 4,
                fetchable_public: 0,
                reserved_or_committed: 4,
            },
        );
    let field = spawn_barley_field(
        &mut fixture,
        FieldLifecycleStage::Prepared,
        Season::Spring,
        FieldHarvestState::default(),
    );
    let settlement = fixture.settlement();
    let stash = fixture.public_stash(GridPosition::new(1, 1));
    fixture.world_mut().spawn((
        Name::new("Harvest reservation"),
        crate::gameplay::economy::ResourceReservation,
        crate::gameplay::economy::Reservation {
            resource: resource("barley_grain"),
            amount: 4,
            kind: crate::gameplay::economy::ReservationKind::Source,
            purpose: crate::gameplay::catalog::vanilla_ids::reservation_purposes::HARVEST_SOURCE,
        },
        crate::gameplay::economy::ReservesTarget(stash),
        crate::gameplay::economy::ReservationMemberOfSettlement(settlement),
    ));

    let view = expect_cultivated_field_inspection(fixture.select_entity(field).inspection_view());

    assert_eq!(
        view.next_work.status,
        FieldWorkStatusView::Blocked(FieldWorkBlockerView::SeedReservedElsewhere {
            resource: resource("barley_grain"),
            required: 4,
            reserved: 4,
        })
    );

    let (_, body) = build_cultivated_field_inspection(fixture.world_mut(), field);
    assert!(body.contains(
        "Work Status: blocked by seed supply; need 4 Barley Grain, 4 reserved elsewhere"
    ));
}

#[test]
fn partially_sown_field_reports_remaining_seed_needs_for_unsown_cells() {
    let mut fixture = UiInspectionFixture::new();
    fixture
        .season(Season::Spring, 0)
        .stock(resource("primitive_spud"), 1, 1);
    let field = spawn_barley_field(
        &mut fixture,
        FieldLifecycleStage::Prepared,
        Season::Spring,
        FieldHarvestState::default(),
    );

    {
        let mut cells = fixture
            .world_mut()
            .get_mut::<FieldCellStates>(field)
            .unwrap();
        *cells
            .get_mut(GridPosition::new(2, 2))
            .unwrap()
            .lifecycle_stage_mut() = FieldLifecycleStage::Prepared;
        for position in [
            GridPosition::new(3, 2),
            GridPosition::new(2, 3),
            GridPosition::new(3, 3),
        ] {
            *cells.get_mut(position).unwrap().lifecycle_stage_mut() = FieldLifecycleStage::Sown;
        }
    }

    let view = expect_cultivated_field_inspection(fixture.select_entity(field).inspection_view());

    assert_eq!(view.next_work.step, Some(FieldWorkStep::Sowing));
    assert_eq!(view.cell_progress.prepared_cells, 1);
    assert_eq!(view.cell_progress.sown_cells, 3);
    assert_eq!(
        view.seed_requirement,
        Some(ResourceAmountView {
            resource: resource("barley_grain"),
            amount: 1,
        })
    );
    assert_eq!(view.seed_public_amount, Some(0));
    assert_eq!(
        view.next_work.status,
        FieldWorkStatusView::Blocked(FieldWorkBlockerView::MissingSeed {
            resource: resource("barley_grain"),
            required: 1,
            public: 0,
        })
    );

    let (_, body) = build_cultivated_field_inspection(fixture.world_mut(), field);
    assert!(body.contains("Cell Progress: 1 plowed, 3 sown"));
    assert!(body.contains("Sowable Cells: 1 / 4"));
    assert!(body.contains("Work Status: blocked by seed supply; need 1 Barley Grain, 0 public"));
    assert!(body.contains("Seed Needed: 1 Barley Grain"));
}

#[test]
fn growing_field_reports_tending_as_ready_work() {
    let mut fixture = UiInspectionFixture::new();
    fixture
        .season(Season::Summer, 0)
        .stock(resource("primitive_spud"), 1, 1);
    let field = spawn_barley_field(
        &mut fixture,
        FieldLifecycleStage::Growing,
        Season::Summer,
        FieldHarvestState::default(),
    );

    let view = expect_cultivated_field_inspection(fixture.select_entity(field).inspection_view());

    assert_eq!(view.next_work.step, Some(FieldWorkStep::Tending));
    assert_eq!(view.next_work.status, FieldWorkStatusView::Ready);
    assert_eq!(view.cell_progress.growing_cells, 4);
    assert_eq!(
        view.season_status,
        FieldSeasonStatusView::Active {
            seasons: vec![Season::Summer]
        }
    );
    assert_eq!(view.seed_requirement, None);
    assert_eq!(
        view.expected_harvest,
        Some(ResourceAmountView {
            resource: resource("barley_sheaf"),
            amount: 24,
        })
    );

    let (_, body) = build_cultivated_field_inspection(fixture.world_mut(), field);
    assert!(body.contains("Cell Progress: 4 growing"));
    assert!(body.contains("Season Status: active (Summer)"));
    assert!(body.contains("Next Work: Tending"));
    assert!(body.contains("Work Status: ready"));
}

#[test]
fn ready_to_harvest_field_reports_output_storage_blocker_and_related_jobs() {
    let mut fixture = UiInspectionFixture::new();
    fixture.season(Season::Autumn, 0);
    let field = spawn_barley_field(
        &mut fixture,
        FieldLifecycleStage::Harvestable,
        Season::Autumn,
        FieldHarvestState {
            expected_units: 18,
            harvested_units: 6,
        },
    );
    spawn_blocked_harvest_job(&mut fixture, field);

    let view = expect_cultivated_field_inspection(fixture.select_entity(field).inspection_view());

    assert_eq!(view.next_work.step, Some(FieldWorkStep::Harvesting));
    assert_eq!(
        view.next_work.status,
        FieldWorkStatusView::Blocked(FieldWorkBlockerView::StorageFull {
            resource: Some(resource("barley_sheaf"))
        })
    );
    assert_eq!(
        view.expected_harvest,
        Some(ResourceAmountView {
            resource: resource("barley_sheaf"),
            amount: 18,
        })
    );
    assert_eq!(view.expected_units, 18);
    assert_eq!(view.harvested_units, 6);
    assert_eq!(view.related_jobs.len(), 1);
    assert_eq!(view.related_jobs[0].kind, JobKind::FieldWork);
    assert_eq!(view.related_jobs[0].lifecycle, JobLifecycle::Blocked);

    let (_, body) = build_cultivated_field_inspection(fixture.world_mut(), field);
    assert!(body.contains("Next Work: Harvesting"));
    assert!(body.contains("Work Status: blocked by storage capacity for Barley Sheaf"));
    assert!(body.contains("Related Jobs: Field Work (Blocked) at (2, 2)"));
    assert!(body.contains("Expected Output: 18 Barley Sheaf"));
    assert!(body.contains("Harvest Progress: 6 / 18"));
}

#[test]
fn inspection_lists_multiple_related_field_jobs() {
    let mut fixture = UiInspectionFixture::new();
    fixture.season(Season::Spring, 0);
    let field = spawn_barley_field(
        &mut fixture,
        FieldLifecycleStage::Prepared,
        Season::Spring,
        FieldHarvestState::default(),
    );
    spawn_field_job(
        &mut fixture,
        field,
        JobLifecycle::Open,
        FieldWorkStep::Sowing,
        GridPosition::new(2, 2),
        None,
    );
    spawn_field_job(
        &mut fixture,
        field,
        JobLifecycle::Blocked,
        FieldWorkStep::Sowing,
        GridPosition::new(3, 2),
        Some(JobBlockedBy(JobBlocker::SourceDepleted {
            source: JobEndpoint::AnyPublicStorage,
        })),
    );

    let view = expect_cultivated_field_inspection(fixture.select_entity(field).inspection_view());

    assert_eq!(view.related_jobs.len(), 2);

    let (_, body) = build_cultivated_field_inspection(fixture.world_mut(), field);
    assert!(
        body.contains("Related Jobs: Field Work (Open) at (2, 2), Field Work (Blocked) at (3, 2)")
    );
}

#[test]
fn inspection_projects_mixed_field_aggregates_from_cells_when_components_are_stale() {
    let mut fixture = UiInspectionFixture::new();
    fixture.season(Season::Autumn, 0);
    let field = spawn_barley_field(
        &mut fixture,
        FieldLifecycleStage::Growing,
        Season::Autumn,
        FieldHarvestState::default(),
    );
    let prepared = GridPosition::new(2, 2);
    let harvestable_a = GridPosition::new(3, 2);
    let harvestable_b = GridPosition::new(2, 3);
    let harvestable_c = GridPosition::new(3, 3);

    {
        let mut cells = fixture
            .world_mut()
            .get_mut::<FieldCellStates>(field)
            .unwrap();
        *cells.get_mut(prepared).unwrap().lifecycle_stage_mut() = FieldLifecycleStage::Prepared;
        for position in [harvestable_a, harvestable_b, harvestable_c] {
            *cells.get_mut(position).unwrap().lifecycle_stage_mut() =
                FieldLifecycleStage::Harvestable;
            *cells.get_mut(position).unwrap().harvest_state_mut() = FieldHarvestState {
                expected_units: 5,
                harvested_units: 0,
            };
        }
    }

    let view = expect_cultivated_field_inspection(fixture.select_entity(field).inspection_view());

    assert_eq!(view.stage, FieldLifecycleStage::Prepared);
    assert_eq!(view.next_work.step, Some(FieldWorkStep::Sowing));
    assert_eq!(view.cell_progress.prepared_cells, 1);
    assert_eq!(view.cell_progress.harvestable_cells, 3);
    assert_eq!(view.expected_units, 0);
    assert_eq!(view.harvested_units, 0);
    assert_eq!(
        view.expected_harvest,
        Some(ResourceAmountView {
            resource: resource("barley_sheaf"),
            amount: 24,
        })
    );

    let (_, body) = build_cultivated_field_inspection(fixture.world_mut(), field);
    assert!(body.contains("Stage: prepared"));
    assert!(body.contains("Cell Progress: 1 plowed, 3 harvest-ready"));
    assert!(body.contains("Next Work: Sowing"));
    assert!(body.contains("Sowable Cells: 1 / 4"));
    assert!(body.contains("Expected Output: 24 Barley Sheaf"));
    assert!(body.contains("Harvest Progress: 0 / 0"));
}

fn spawn_barley_field(
    fixture: &mut UiInspectionFixture,
    stage: FieldLifecycleStage,
    season: Season,
    harvest_state: FieldHarvestState,
) -> Entity {
    fixture.season(season, 0);
    let settlement = fixture.settlement();
    let footprint = FieldFootprint::rectangle(GridRect::new(2, 2, 2, 2));
    let mut field_cells = FieldCellStates::from_footprint(&footprint, season);
    let cell_count = u16::try_from(footprint.area()).unwrap_or(u16::MAX);
    let expected_base = if cell_count == 0 {
        0
    } else {
        harvest_state.expected_units / cell_count
    };
    let expected_remainder = if cell_count == 0 {
        0
    } else {
        harvest_state.expected_units % cell_count
    };
    let harvested_base = if cell_count == 0 {
        0
    } else {
        harvest_state.harvested_units / cell_count
    };
    let harvested_remainder = if cell_count == 0 {
        0
    } else {
        harvest_state.harvested_units % cell_count
    };
    for (index, cell) in field_cells.iter_mut().enumerate() {
        *cell.lifecycle_stage_mut() = stage;
        *cell.harvest_state_mut() = FieldHarvestState {
            expected_units: expected_base
                + u16::from(u16::try_from(index).unwrap_or(u16::MAX) < expected_remainder),
            harvested_units: harvested_base
                + u16::from(u16::try_from(index).unwrap_or(u16::MAX) < harvested_remainder),
        };
    }
    fixture
        .world_mut()
        .spawn((
            Name::new("North Barley Field"),
            CultivatedField,
            FieldCrop(CropId::from_authored_key("barley")),
            footprint.clone(),
            field_cells,
            stage,
            FieldSeasonalWorkState::new(season),
            harvest_state,
            BelongsToSettlement(settlement),
        ))
        .id()
}

fn spawn_blocked_harvest_job(fixture: &mut UiInspectionFixture, field: Entity) -> Entity {
    spawn_field_job(
        fixture,
        field,
        JobLifecycle::Blocked,
        FieldWorkStep::Harvesting,
        GridPosition::new(2, 2),
        Some(JobBlockedBy(JobBlocker::DestinationFull {
            destination: JobEndpoint::AnyPublicStorage,
        })),
    )
}

fn spawn_blocked_sowing_job(
    fixture: &mut UiInspectionFixture,
    field: Entity,
    blocker: JobBlocker,
) -> Entity {
    spawn_blocked_sowing_job_with_amount(fixture, field, GridPosition::new(2, 2), 4, blocker)
}

fn spawn_blocked_sowing_job_at_cell(
    fixture: &mut UiInspectionFixture,
    field: Entity,
    target_cell: GridPosition,
) -> Entity {
    spawn_blocked_sowing_job_with_amount(
        fixture,
        field,
        target_cell,
        1,
        JobBlocker::SourceDepleted {
            source: JobEndpoint::AnyPublicStorage,
        },
    )
}

fn spawn_blocked_sowing_job_with_amount(
    fixture: &mut UiInspectionFixture,
    field: Entity,
    target_cell: GridPosition,
    amount: u32,
    blocker: JobBlocker,
) -> Entity {
    let job = fixture.job("Field Work", JobKind::FieldWork);
    fixture.world_mut().entity_mut(job).insert((
        JobLifecycle::Blocked,
        JobSource(JobEndpoint::Entity(field)),
        JobDestination(JobEndpoint::None),
        JobWorkAmount(12),
        JobResourceAmount {
            resource: resource("barley_grain"),
            amount,
        },
        FieldWorkStep::Sowing,
        crate::gameplay::jobs::FieldWorkCell::new(target_cell),
        JobBlockedBy(blocker),
    ));
    job
}

fn spawn_field_job(
    fixture: &mut UiInspectionFixture,
    field: Entity,
    lifecycle: JobLifecycle,
    step: FieldWorkStep,
    target_cell: GridPosition,
    blocker: Option<JobBlockedBy>,
) -> Entity {
    let job = fixture.job("Field Work", JobKind::FieldWork);
    let mut entity = fixture.world_mut().entity_mut(job);
    entity.insert((
        lifecycle,
        JobSource(JobEndpoint::Entity(field)),
        JobDestination(JobEndpoint::None),
        JobWorkAmount(12),
        JobResourceAmount {
            resource: resource("barley_sheaf"),
            amount: 12,
        },
        step,
        crate::gameplay::jobs::FieldWorkCell::new(target_cell),
    ));
    if let Some(blocker) = blocker {
        entity.insert(blocker);
    }
    job
}

fn resource(id: &str) -> ResourceId {
    crate::gameplay::economy::test_resource_catalog()
        .resolve(id)
        .unwrap_or_else(|error| panic!("expected test resource {id}: {error}"))
}

fn missing_seed_planning_cells() -> [GridPosition; 4] {
    [
        GridPosition::new(2, 2),
        GridPosition::new(3, 2),
        GridPosition::new(2, 3),
        GridPosition::new(3, 3),
    ]
}

fn missing_seed_field_work_row(
    field: Entity,
    target_cell: GridPosition,
) -> crate::gameplay::jobs::FieldWorkPlanningRow {
    crate::gameplay::jobs::FieldWorkPlanningRow {
        field,
        crop: CropId::from_authored_key("barley"),
        crop_label: "Barley".into(),
        field_label: "Barley Field".into(),
        target_cell,
        area: 1,
        footprint: FieldFootprint::rectangle(GridRect::new(2, 2, 2, 2)),
        lifecycle_stage: FieldLifecycleStage::Prepared,
        seasonal_work: FieldSeasonalWorkState::new(Season::Spring),
        harvest_state: FieldHarvestState::default(),
        seed_resource: resource("barley_grain"),
        seed_per_cell: 1,
        seed_required: 1,
        seed_public_amount: 0,
        seed_food_protected_amount: 0,
        seed_reserved_amount: 0,
        harvest_resource: resource("barley_sheaf"),
        harvest_storage_available_capacity: 0,
        yield_per_cell: 6,
        next_step: Some(FieldWorkStep::Sowing),
        work_duration: Some(GameTimeDuration::from_hours_f32(0.5)),
        required_tool: Some(resource("primitive_spud")),
        required_tool_public_amount: Some(1),
    }
}

fn install_missing_seed_field_work_planning(fixture: &mut UiInspectionFixture, field: Entity) {
    let settlement = fixture.settlement();
    let (summary, resource_targets, labor_priorities, unlock_state) = {
        let world = fixture.world();
        let settlement_entity = world.entity(settlement);
        (
            settlement_entity
                .get::<SettlementStorageSummary>()
                .expect("fixture settlement should have storage summary")
                .clone(),
            settlement_entity
                .get::<SettlementResourceTargets>()
                .expect("fixture settlement should have resource targets")
                .clone(),
            settlement_entity
                .get::<SettlementLaborPriorities>()
                .expect("fixture settlement should have labor priorities")
                .clone(),
            settlement_entity
                .get::<SettlementUnlockState>()
                .expect("fixture settlement should have unlock state")
                .clone(),
        )
    };
    let mut snapshot = crate::gameplay::jobs::SettlementJobsPlanningSnapshot::empty(
        None,
        summary,
        resource_targets,
        labor_priorities,
        unlock_state,
    );
    snapshot.has_public_storage = true;
    snapshot.field_work = crate::gameplay::jobs::SettlementFieldWorkSnapshot {
        current_season: Season::Spring,
        has_public_storage: true,
        source_cell_count: missing_seed_planning_cells().len(),
        rows: missing_seed_planning_cells()
            .into_iter()
            .map(|cell| missing_seed_field_work_row(field, cell))
            .collect(),
    };
    fixture.install_jobs_planning_snapshot(snapshot);
}
