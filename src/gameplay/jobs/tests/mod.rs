use std::time::Duration;

use bevy::ecs::relationship::RelationshipHookMode;

use super::*;
use crate::gameplay::SimulationCadenceDiagnostics;
use crate::gameplay::catalog::vanilla_ids::node_kinds;
use crate::gameplay::construction::components::{
    ActiveBuilderLimit, ActiveBuilders, ActiveWorkstationWorkers, PublicStorageCapacity,
    WorkstationWorkbenchAssignment, WorkstationWorkbenchEntities, WorkstationWorkbenchLifecycle,
};
use crate::gameplay::crafting::{
    CRAFT_PRIMITIVE_KNIFE, CRAFT_WOODEN_HARPOON, CRAFT_WOODEN_SPEAR, RecipeExecutionContext,
};
use crate::gameplay::economy::{
    EconomyPlugin, Inventory, InventoryParams, ResourceNodeRenewal, StorageAccess,
    WorkstationParams, execute_workstation_output_pickup_primitive,
};
use crate::gameplay::farming::{
    CropId, CultivatedField, FieldCellStates, FieldCrop, FieldFootprint, FieldHarvestState,
    FieldLifecycleStage, FieldSeasonalWorkState,
};
use crate::gameplay::settlement::{
    CitizenBundle, PlayerControlledSettlement, ResourceId, SettlementBundle, SettlementId,
    SettlementResourceTargets, SettlementSimulationDirtyFlags, SettlementSimulationDirtyReason,
    SettlementUnlockState,
};
use crate::gameplay::testing::performance::{PerformanceCollector, install_performance_collection};
use crate::gameplay::testing::runtime::GameplayStepDriver;
use crate::gameplay::world::{
    GameTimeDuration, GridPosition, GridRect, ResourceNode, Season, TerrainRegistry, WorldMap,
    WorldSeasonState,
};

mod basics;
mod construction;
mod crafting_execution;
mod crafting_inputs;
mod harvest;
mod hunting;
mod portable;
mod scenarios;
mod storage;

fn add_inventory_resource(inventory: &mut Inventory, resource: ResourceId, amount: u32) {
    inventory.add_at_time(
        resource,
        amount,
        crate::gameplay::world::GameTime::default(),
        &crate::gameplay::world::GameTimeConfig::default(),
    );
}

fn jobs_test_app() -> App {
    ScheduledAppBuilder::new()
        .with_plugins((
            crate::gameplay::settlement::SettlementPlugin,
            EconomyPlugin,
            JobsPlugin,
        ))
        .build()
}

fn crafting_jobs_test_app() -> App {
    ScheduledAppBuilder::new()
        .with_plugins((
            crate::gameplay::settlement::SettlementPlugin,
            EconomyPlugin,
            crate::gameplay::construction::ConstructionPlugin,
            crate::gameplay::crafting::CraftingPlugin,
            crate::gameplay::progression::ProgressionPlugin,
            JobsPlugin,
        ))
        .build()
}

fn field_work_ai_test_app() -> App {
    ScheduledAppBuilder::new()
        .with_plugins((
            crate::gameplay::settlement::SettlementPlugin,
            EconomyPlugin,
            crate::gameplay::construction::ConstructionPlugin,
            crate::gameplay::crafting::CraftingPlugin,
            crate::gameplay::progression::ProgressionPlugin,
            JobsPlugin,
            crate::gameplay::ai::AiPlugin,
        ))
        .configure_app(|app| {
            crate::gameplay::testing::runtime::install_spatial_index_test_runtime(app);
        })
        .with_navigation(NavigationGridBuilder::new(UVec2::new(12, 8), 1).build())
        .build()
}

fn run_jobs_update(app: &mut App) {
    if app
        .world()
        .resource::<JobsPlanningSnapshot>()
        .settlements
        .is_empty()
    {
        // The first app.update() finalizes plugin startup work. Force that once
        // before driving the standalone planning-cache runtime in tests.
        run_update_step(app);
        app.world_mut()
            .resource_mut::<JobsPlanningSnapshot>()
            .settlements
            .clear();
    }
    run_jobs_runtime_step(app);
}

fn run_jobs_update_without_invariants(app: &mut App) {
    if app
        .world()
        .resource::<JobsPlanningSnapshot>()
        .settlements
        .is_empty()
    {
        GameplayStepDriver::new(app)
            .without_runtime_invariants()
            .run_update();
        app.world_mut()
            .resource_mut::<JobsPlanningSnapshot>()
            .settlements
            .clear();
    }
    run_jobs_runtime_step_without_invariants(app);
}

fn run_jobs_runtime_step(app: &mut App) {
    crate::gameplay::economy::test_support::run_storage_summary_runtime(app.world_mut());
    run_jobs_planning_snapshot_runtime(app.world_mut());
    run_jobs_claim_consistency_runtime(app.world_mut());
    run_gathering_jobs_runtime(app.world_mut());
    run_transfer_planning_jobs_runtime(app.world_mut());
    run_work_planning_jobs_runtime(app.world_mut());
    run_update_step(app);
}

fn run_jobs_runtime_step_without_invariants(app: &mut App) {
    crate::gameplay::economy::test_support::run_storage_summary_runtime(app.world_mut());
    run_jobs_planning_snapshot_runtime(app.world_mut());
    run_jobs_claim_consistency_runtime(app.world_mut());
    run_gathering_jobs_runtime(app.world_mut());
    run_transfer_planning_jobs_runtime(app.world_mut());
    run_work_planning_jobs_runtime(app.world_mut());
    GameplayStepDriver::new(app)
        .without_runtime_invariants()
        .run_update();
}

fn run_transfer_jobs_runtime_step(app: &mut App) {
    crate::gameplay::economy::test_support::run_storage_summary_runtime(app.world_mut());
    run_jobs_planning_snapshot_runtime(app.world_mut());
    run_jobs_claim_consistency_runtime(app.world_mut());
    run_transfer_planning_jobs_runtime(app.world_mut());
}

fn install_jobs_perf_collection(app: &mut App, collector: &PerformanceCollector) {
    let _collector_session = collector.activate();
    install_performance_collection(app);
}

fn jobs_metric_counter(collector: &PerformanceCollector, group: &str, counter: &str) -> u64 {
    collector
        .snapshot()
        .into_iter()
        .find(|metric_group| metric_group.name == group)
        .and_then(|metric_group| metric_group.counters.get(counter).copied())
        .unwrap_or_default()
}

fn jobs_metric_timing_count(collector: &PerformanceCollector, group: &str, timing: &str) -> u64 {
    collector
        .snapshot()
        .into_iter()
        .find(|metric_group| metric_group.name == group)
        .and_then(|metric_group| metric_group.timings.get(timing).map(|timing| timing.count))
        .unwrap_or_default()
}

fn assert_settlement_dirty_families(
    app: &App,
    settlement: Entity,
    expected: &[JobsPlanningDirtyFamily],
) {
    let dirty_jobs = app.world().resource::<DirtySettlementJobFamilies>();
    let expected_settlements = BTreeSet::from([settlement]);
    for family in JobsPlanningDirtyFamily::iter() {
        if expected.contains(&family) {
            assert_eq!(
                dirty_jobs.settlements(family),
                &expected_settlements,
                "{family:?} should be dirty",
            );
        } else {
            assert!(
                dirty_jobs.settlements(family).is_empty(),
                "{family:?} should stay clean",
            );
        }
    }
}

#[test]
fn blocker_wakeup_matchers_cover_navigation_storage_and_entity_triggers() {
    let source = Entity::from_bits(11);
    let destination = Entity::from_bits(12);
    let workstation = Entity::from_bits(13);
    let route = JobBlockerWakeups::for_blocker(JobBlocker::RouteUnavailable {
        source: JobEndpoint::Entity(source),
        destination: JobEndpoint::Entity(destination),
    });
    assert!(route.matches_navigation_change());
    assert!(route.matches_entity_change(source));
    assert!(route.matches_entity_change(destination));
    assert!(!route.matches_storage_change(None));

    let missing_tool = JobBlockerWakeups::for_blocker(JobBlocker::MissingTool {
        tool: test_id("sticks"),
    });
    assert!(missing_tool.matches_storage_change(None));
    assert!(missing_tool.matches_storage_change(Some(test_id("sticks"))));
    assert!(!missing_tool.matches_storage_change(Some(test_id("stone"))));

    let workstation_state = JobBlockerWakeups::for_blocker(JobBlocker::WorkstationInvalid {
        workstation,
        reason: WorkstationJobBlocker::InvalidState,
    });
    assert!(workstation_state.matches_entity_change(workstation));
    assert!(!workstation_state.matches_navigation_change());
}

#[test]
fn extend_dirty_families_for_woken_blocked_jobs_marks_matching_families_only() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(880), "Wakeups"))
        .id();
    let source = world.spawn_empty().id();
    let workstation = world.spawn_empty().id();
    world.insert_resource(DirtySettlementJobFamilies::default());

    let harvest_blocker = JobBlocker::RouteUnavailable {
        source: JobEndpoint::Entity(source),
        destination: JobEndpoint::AnyPublicStorage,
    };
    world.spawn((
        SettlementJobBundle::new("Blocked harvest", settlement),
        PlannerManagedJob,
        JobKind::Harvest,
        JobLifecycle::Blocked,
        JobBlockedBy(harvest_blocker),
        JobBlockerWakeups::for_blocker(harvest_blocker),
    ));

    let workstation_blocker = JobBlocker::WorkstationInvalid {
        workstation,
        reason: WorkstationJobBlocker::InvalidState,
    };
    world.spawn((
        SettlementJobBundle::new("Blocked recipe", settlement),
        PlannerManagedJob,
        JobKind::RecipeExecution,
        JobLifecycle::Blocked,
        JobBlockedBy(workstation_blocker),
        JobBlockerWakeups::for_blocker(workstation_blocker),
    ));

    world.spawn((
        SettlementJobBundle::new("Open recipe", settlement),
        PlannerManagedJob,
        JobKind::RecipeExecution,
        JobLifecycle::Open,
        JobBlockerWakeups::for_blocker(JobBlocker::MissingTool {
            tool: test_id("sticks"),
        }),
    ));

    let mut system_state = SystemState::<(
        Query<BlockedPlannerManagedJobWakeupRow, With<SettlementJob>>,
        ResMut<DirtySettlementJobFamilies>,
    )>::new(&mut world);
    let (blocked_jobs, mut dirty_jobs) = system_state.get_mut(&mut world);

    extend_dirty_families_for_woken_blocked_jobs(&blocked_jobs, &mut dirty_jobs, |wakeups| {
        wakeups.matches_navigation_change() || wakeups.matches_entity_change(workstation)
    });

    let expected = BTreeSet::from([settlement]);
    assert_eq!(
        dirty_jobs.settlements(JobsPlanningDirtyFamily::Harvest),
        &expected
    );
    assert_eq!(
        dirty_jobs.settlements(JobsPlanningDirtyFamily::RecipeExecution),
        &expected
    );
    assert!(
        dirty_jobs
            .settlements(JobsPlanningDirtyFamily::PublicStorageHaul)
            .is_empty()
    );
    assert!(
        dirty_jobs
            .settlements(JobsPlanningDirtyFamily::ConstructionSupply)
            .is_empty()
    );
}

fn public_storage_haul_test_app() -> (App, Entity, Entity) {
    let mut app = jobs_test_app();
    let settlement;
    let storage;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(10), "Return Test");
        settlement = fixture.settlement();
        storage = fixture.public_storage(GridPosition::new(2, 1), 80);
    }
    app.world_mut()
        .entity_mut(settlement)
        .insert(GridPosition::new(1, 1));

    (app, settlement, storage)
}

fn install_catalog_resource_targets(app: &mut App, settlement: Entity) {
    app.world_mut()
        .entity_mut(settlement)
        .insert(SettlementResourceTargets::from_catalog(
            &crate::prelude::test_resource_catalog(),
        ));
}

fn workstation_job_test_app() -> (App, Entity, Entity, Entity, Entity) {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let stash;
    let campfire;
    let crafters_hut;
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::new(world, SettlementId::new(12), "Workshop");
        settlement = fixture.settlement();
        stash = fixture.public_storage(GridPosition::new(0, 0), 80);
        campfire = fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
            GridPosition::new(2, 0),
        );
        crafters_hut = fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("crafters_hut"),
            GridPosition::new(4, 0),
        );
    }

    run_jobs_update_without_invariants(&mut app);

    (app, settlement, stash, campfire, crafters_hut)
}

fn portable_recipe_job_test_app() -> (App, Entity, Entity) {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let stash;
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::new(world, SettlementId::new(44), "Portable");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        stash = fixture.public_storage(GridPosition::new(1, 0), 80);
    }

    run_jobs_update_without_invariants(&mut app);

    (app, settlement, stash)
}

fn hunting_job_test_app() -> (App, Entity, Entity, Entity, Entity) {
    let mut app = ScheduledAppBuilder::new()
        .with_plugins((
            crate::gameplay::settlement::SettlementPlugin,
            EconomyPlugin,
            crate::gameplay::construction::ConstructionPlugin,
            crate::gameplay::crafting::CraftingPlugin,
            crate::gameplay::progression::ProgressionPlugin,
            JobsPlugin,
        ))
        .with_navigation(NavigationGridBuilder::new(UVec2::new(8, 6), 1).build())
        .build();

    let settlement;
    let citizen;
    let stash;
    let prey;
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::new(world, SettlementId::new(28), "Hunters");
        fixture.player_controlled();
        settlement = fixture.settlement();
        citizen = fixture.citizen("Aster", GridPosition::new(1, 2));
        stash = fixture.public_storage(GridPosition::new(2, 2), 12);
        prey = fixture.wildlife(
            WildlifeSpeciesId::from_authored_key("deer"),
            GridPosition::new(3, 3),
        );
    }

    run_jobs_update_without_invariants(&mut app);

    (app, settlement, citizen, stash, prey)
}

fn build_jobs_planning_entry(app: &mut App, settlement: Entity) -> SettlementJobsPlanningSnapshot {
    let world = app.world_mut();
    let mut state = SystemState::<(
        ResMut<JobsPlanningInputCache>,
        JobsPlanningCatalogResources,
        JobsPlanningInputQueries,
    )>::new(world);
    let (mut cache, catalogs, queries) = state.get_mut(world);
    sync_jobs_planning_input_cache_entries(&mut cache, [settlement], &queries, None);
    let refresh_state = JobsPlanningRefreshState::from_catalogs(&catalogs, None);
    let cache_entry = cache.settlement(settlement).unwrap().clone();
    build_settlement_planning_snapshot_entry(
        &refresh_state,
        None,
        settlement,
        &cache_entry,
        None,
        None,
    )
    .1
}

fn jobs_planning_cache_entry(
    app: &App,
    settlement: Entity,
) -> SettlementJobsPlanningInputCacheEntry {
    app.world()
        .resource::<JobsPlanningInputCache>()
        .settlement(settlement)
        .unwrap()
        .clone()
}

fn jobs_planning_cache_workstation_rows_ptr(
    app: &App,
    settlement: Entity,
) -> *const SortedWorkstation {
    app.world()
        .resource::<JobsPlanningInputCache>()
        .settlement(settlement)
        .unwrap()
        .workstations
        .as_ptr()
}

fn jobs_planning_cache_construction_sites_ptr(
    app: &App,
    settlement: Entity,
) -> *const ConstructionPlanningSite {
    app.world()
        .resource::<JobsPlanningInputCache>()
        .settlement(settlement)
        .unwrap()
        .construction
        .construction_sites
        .as_ptr()
}

fn spawn_barley_field<const N: usize>(
    app: &mut App,
    settlement: Entity,
    cells: [GridPosition; N],
    lifecycle_stage: FieldLifecycleStage,
) -> Entity {
    let footprint = FieldFootprint::from_cells(cells);
    let mut field_cells =
        FieldCellStates::from_footprint(&footprint, WORLD_CALENDAR.default_start_season());
    for cell in field_cells.iter_mut() {
        *cell.lifecycle_stage_mut() = lifecycle_stage;
        if matches!(
            lifecycle_stage,
            FieldLifecycleStage::Harvestable | FieldLifecycleStage::Harvested
        ) {
            *cell.harvest_state_mut() = FieldHarvestState {
                expected_units: 6,
                harvested_units: u16::from(lifecycle_stage == FieldLifecycleStage::Harvested) * 6,
            };
        }
    }

    let harvest_state = if matches!(
        lifecycle_stage,
        FieldLifecycleStage::Harvestable | FieldLifecycleStage::Harvested
    ) {
        FieldHarvestState {
            expected_units: u16::try_from(footprint.area())
                .unwrap_or(u16::MAX)
                .saturating_mul(6),
            harvested_units: if lifecycle_stage == FieldLifecycleStage::Harvested {
                u16::try_from(footprint.area())
                    .unwrap_or(u16::MAX)
                    .saturating_mul(6)
            } else {
                0
            },
        }
    } else {
        FieldHarvestState::default()
    };

    app.world_mut()
        .spawn((
            CultivatedField,
            BelongsToSettlement(settlement),
            FieldCrop(CropId::from_authored_key("barley")),
            footprint.clone(),
            field_cells,
            lifecycle_stage,
            FieldSeasonalWorkState::default(),
            harvest_state,
        ))
        .id()
}

fn field_work_snapshot(app: &App, settlement: Entity) -> &SettlementFieldWorkSnapshot {
    &app.world()
        .resource::<JobsPlanningSnapshot>()
        .settlements
        .get(&settlement)
        .unwrap()
        .field_work
}

fn cached_field_work_rows_for_settlement(
    app: &App,
    settlement: Entity,
) -> &[CachedFieldWorkPlanningRow] {
    &app.world()
        .resource::<JobsPlanningInputCache>()
        .settlement(settlement)
        .unwrap()
        .fields
        .work_rows
}

fn test_entity(index: u32) -> Entity {
    Entity::from_raw_u32(index).expect("valid test entity")
}

fn test_field_work_row(
    field: Entity,
    target_cell: GridPosition,
    step: FieldWorkStep,
) -> FieldWorkPlanningRow {
    let lifecycle_stage = match step {
        FieldWorkStep::Plowing => FieldLifecycleStage::Fallow,
        FieldWorkStep::Sowing => FieldLifecycleStage::Prepared,
        FieldWorkStep::Tending => FieldLifecycleStage::Growing,
        FieldWorkStep::Harvesting => FieldLifecycleStage::Harvestable,
    };
    let footprint = FieldFootprint::from_cells([
        GridPosition::new(4, 0),
        GridPosition::new(5, 0),
        GridPosition::new(4, 1),
        GridPosition::new(5, 1),
    ]);

    FieldWorkPlanningRow {
        field,
        crop: CropId::from_authored_key("barley"),
        crop_label: "Barley".into(),
        field_label: "Barley Field".into(),
        target_cell,
        area: 1,
        footprint,
        lifecycle_stage,
        seasonal_work: FieldSeasonalWorkState::new(Season::Summer),
        harvest_state: if step == FieldWorkStep::Harvesting {
            FieldHarvestState {
                expected_units: 6,
                harvested_units: 0,
            }
        } else {
            FieldHarvestState::default()
        },
        seed_resource: test_id("barley_grain"),
        seed_per_cell: 1,
        seed_required: u32::from(step == FieldWorkStep::Sowing),
        seed_public_amount: 4,
        seed_food_protected_amount: 0,
        seed_reserved_amount: 0,
        harvest_resource: test_id("barley_sheaf"),
        harvest_storage_available_capacity: u32::from(step == FieldWorkStep::Harvesting) * 24,
        yield_per_cell: 6,
        next_step: Some(step),
        work_duration: Some(GameTimeDuration::from_hours_f32(0.5)),
        required_tool: Some(test_id("primitive_spud")),
        required_tool_public_amount: Some(1),
    }
}

fn test_field_work_snapshot(
    source_cell_count: usize,
    rows: Vec<FieldWorkPlanningRow>,
) -> SettlementFieldWorkSnapshot {
    SettlementFieldWorkSnapshot {
        current_season: Season::Summer,
        has_public_storage: true,
        source_cell_count,
        rows,
    }
}

fn field_work_rows_for_field<'a>(
    app: &'a App,
    settlement: Entity,
    field: Entity,
) -> Vec<&'a FieldWorkPlanningRow> {
    field_work_snapshot(app, settlement)
        .rows
        .iter()
        .filter(|row| row.field == field)
        .collect()
}

fn field_job_for_step(app: &mut App, field: Entity, step: FieldWorkStep) -> Entity {
    let mut query = app
        .world_mut()
        .query::<(Entity, &JobKind, &JobSource, &FieldWorkStep, &FieldWorkCell)>();
    let mut jobs = query
        .iter(app.world())
        .filter_map(|(entity, kind, source, job_step, cell)| {
            (*kind == JobKind::FieldWork
                && *source == JobSource(JobEndpoint::Entity(field))
                && *job_step == step)
                .then_some((entity, cell.grid_position()))
        })
        .collect::<Vec<_>>();
    assert!(!jobs.is_empty());
    jobs.sort_by_key(|(_, cell)| (cell.0.y, cell.0.x));
    jobs[0].0
}

fn field_jobs_for_step(
    app: &mut App,
    field: Entity,
    step: FieldWorkStep,
) -> Vec<(Entity, GridPosition)> {
    let mut query = app
        .world_mut()
        .query::<(Entity, &JobKind, &JobSource, &FieldWorkStep, &FieldWorkCell)>();
    let mut jobs = query
        .iter(app.world())
        .filter_map(|(entity, kind, source, job_step, cell)| {
            (*kind == JobKind::FieldWork
                && *source == JobSource(JobEndpoint::Entity(field))
                && *job_step == step)
                .then_some((entity, cell.grid_position()))
        })
        .collect::<Vec<_>>();
    jobs.sort_by_key(|(_, cell)| (cell.0.y, cell.0.x));
    jobs
}

fn field_job_for_step_and_cell(
    app: &mut App,
    field: Entity,
    step: FieldWorkStep,
    cell: GridPosition,
) -> Entity {
    let mut query = app
        .world_mut()
        .query::<(Entity, &JobKind, &JobSource, &FieldWorkStep, &FieldWorkCell)>();
    query
        .iter(app.world())
        .find_map(|(entity, kind, source, job_step, job_cell)| {
            (*kind == JobKind::FieldWork
                && *source == JobSource(JobEndpoint::Entity(field))
                && *job_step == step
                && job_cell.grid_position() == cell)
                .then_some(entity)
        })
        .expect("expected field work job for target cell")
}

fn claim_job(app: &mut App, job: Entity, worker: Entity) {
    app.world_mut()
        .entity_mut(job)
        .insert((JobLifecycle::Claimed, ClaimedByWorker(worker)));
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FieldJobCountForTest {
    field: Entity,
    cell: GridPosition,
    step: FieldWorkStep,
    lifecycle: JobLifecycle,
    claimed_by: Option<Entity>,
    count: usize,
}

fn non_terminal_field_job_counts(app: &mut App) -> Vec<FieldJobCountForTest> {
    let mut query = app.world_mut().query::<(
        &JobKind,
        &JobLifecycle,
        &JobSource,
        Option<&ClaimedByWorker>,
        Option<&FieldWorkStep>,
        Option<&FieldWorkCell>,
    )>();
    let mut counts = Vec::new();
    for (kind, lifecycle, source, claimed_by, step, cell) in query.iter(app.world()) {
        if *kind != JobKind::FieldWork || lifecycle.is_terminal() {
            continue;
        }
        let JobEndpoint::Entity(field) = source.0 else {
            continue;
        };
        let (Some(step), Some(cell)) = (step.copied(), cell.copied()) else {
            continue;
        };
        let claimed_by = claimed_by.copied().map(ClaimedByWorker::worker);
        if let Some(existing) = counts
            .iter_mut()
            .find(|existing: &&mut FieldJobCountForTest| {
                existing.field == field
                    && existing.cell == cell.grid_position()
                    && existing.step == step
                    && existing.lifecycle == *lifecycle
                    && existing.claimed_by == claimed_by
            })
        {
            existing.count += 1;
            continue;
        }
        counts.push(FieldJobCountForTest {
            field,
            cell: cell.grid_position(),
            step,
            lifecycle: *lifecycle,
            claimed_by,
            count: 1,
        });
    }
    counts.sort_by_key(|entry| {
        (
            entry.field.index(),
            entry.cell.coords().y,
            entry.cell.coords().x,
            entry.step,
            match entry.lifecycle {
                JobLifecycle::Open => 0u8,
                JobLifecycle::Claimed => 1,
                JobLifecycle::Blocked => 2,
                JobLifecycle::Suspended => 3,
                JobLifecycle::Completed => 4,
                JobLifecycle::Cancelled => 5,
            },
            entry.claimed_by.map(Entity::index),
        )
    });
    counts
}

fn insert_field_work_session_plan(
    app: &mut App,
    worker: Entity,
    jobs: [Entity; 2],
    completed_jobs: &[Entity],
) {
    let mut plan = crate::gameplay::ai::CurrentActivityPlan::new(
        crate::gameplay::ai::ActivityPlanOwner::session(jobs),
        vec![],
    );
    for completed_job in completed_jobs {
        assert!(plan.mark_job_completed(*completed_job));
    }

    app.world_mut().entity_mut(worker).insert((
        crate::gameplay::ai::CurrentIntention::ExecuteSettlementJob(jobs[0]),
        plan,
    ));
}

fn spawn_seed_source_reservation(
    app: &mut App,
    settlement: Entity,
    worker: Entity,
    storage: Entity,
    resource: ResourceId,
    amount: u32,
) -> Entity {
    app.world_mut()
        .spawn((
            ResourceReservation,
            ReservationState::Active,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(storage),
            ReservationMemberOfSettlement(settlement),
            Reservation {
                resource,
                amount,
                kind: ReservationKind::Source,
                purpose: reservation_purposes::SEED_SOURCE,
            },
        ))
        .id()
}

fn spawn_tool_source_reservation(
    app: &mut App,
    settlement: Entity,
    worker: Entity,
    storage: Entity,
    resource: ResourceId,
    amount: u32,
) -> Entity {
    app.world_mut()
        .spawn((
            ResourceReservation,
            ReservationState::Active,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(storage),
            ReservationMemberOfSettlement(settlement),
            Reservation {
                resource,
                amount,
                kind: ReservationKind::Source,
                purpose: reservation_purposes::TOOL_SOURCE,
            },
        ))
        .id()
}

fn job_lifecycle(app: &App, job: Entity) -> JobLifecycle {
    *app.world().entity(job).get::<JobLifecycle>().unwrap()
}

fn spawn_planner_managed_repair_job(
    app: &mut App,
    settlement: Entity,
    name: &str,
    kind: JobKind,
    lifecycle: JobLifecycle,
    claimed_by: Option<Entity>,
) -> Entity {
    let mut entity = app.world_mut().spawn((
        SettlementJobBundle::new(name, settlement),
        PlannerManagedJob,
        kind,
        lifecycle,
    ));
    if let Some(worker) = claimed_by {
        entity.insert(ClaimedByWorker(worker));
    }
    entity.id()
}

fn jobs_planning_cache_outstanding_construction_ptr(
    app: &App,
    settlement: Entity,
) -> *const (Entity, ResourceId, u32) {
    app.world()
        .resource::<JobsPlanningInputCache>()
        .settlement(settlement)
        .unwrap()
        .construction
        .outstanding_construction
        .as_ptr()
}

fn jobs_planning_snapshot_workstation_rows_ptr(
    app: &App,
    settlement: Entity,
) -> *const SortedWorkstation {
    app.world()
        .resource::<JobsPlanningSnapshot>()
        .settlements
        .get(&settlement)
        .unwrap()
        .workstation
        .sorted_workstations
        .as_ptr()
}

fn jobs_planning_snapshot_construction_sites_ptr(
    app: &App,
    settlement: Entity,
) -> *const ConstructionPlanningSite {
    app.world()
        .resource::<JobsPlanningSnapshot>()
        .settlements
        .get(&settlement)
        .unwrap()
        .construction_sites
        .as_ptr()
}

fn jobs_planning_snapshot_outstanding_construction_ptr(
    app: &App,
    settlement: Entity,
) -> *const (Entity, ResourceId, u32) {
    app.world()
        .resource::<JobsPlanningSnapshot>()
        .settlements
        .get(&settlement)
        .unwrap()
        .outstanding_construction
        .as_ptr()
}

fn prepared_jobs_planning_dirty_settlements(app: &App) -> Vec<Entity> {
    app.world()
        .resource::<PreparedJobsPlanningDirtySettlements>()
        .settlements
        .clone()
}

fn jobs_planning_dirty_family_fixture() -> SettlementJobsPlanningSnapshot {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let stash;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(194), "Dirty Families");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        stash = fixture.public_storage(GridPosition::new(1, 0), 80);
        let _ = fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("crafters_hut"),
            GridPosition::new(2, 0),
        );
        let _ = fixture.construction_site(
            crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
            GridPosition::new(3, 0),
        );
    }

    {
        let world = app.world_mut();
        let mut stash_entity = world.entity_mut(stash);
        let mut inventory = stash_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("sticks"), 9);
    }

    run_jobs_update_without_invariants(&mut app);

    build_jobs_planning_entry(&mut app, settlement)
}

fn supply_first_construction_site(snapshot: &mut SettlementJobsPlanningSnapshot) {
    let site = snapshot
        .construction_sites
        .first_mut()
        .expect("fixture should include a construction site");
    site.inventory = Inventory::default();
    for requirement in site.requirements.iter() {
        add_inventory_resource(
            &mut site.inventory,
            requirement.resource,
            requirement.amount,
        );
    }
    site.active_builder_limit = ActiveBuilderLimit(1);
    site.active_builders = ActiveBuilders(0);
    snapshot.outstanding_construction.clear();
}

fn stock_first_workstation_output(
    snapshot: &mut SettlementJobsPlanningSnapshot,
    resource: ResourceId,
    amount: u32,
) {
    add_inventory_resource(
        snapshot.workstation.sorted_workstations[0]
            .buffers
            .output_mut(),
        resource,
        amount,
    );
}

#[test]
fn jobs_planning_snapshot_collects_shared_settlement_inputs_once() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let stash;
    let workstation;
    let site;
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::new(world, SettlementId::new(88), "Snapshot");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        stash = fixture.public_storage(GridPosition::new(1, 0), 80);
        workstation = fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("crafters_hut"),
            GridPosition::new(2, 0),
        );
        site = fixture.construction_site(
            crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
            GridPosition::new(3, 0),
        );
    }

    {
        let world = app.world_mut();
        let mut stash_entity = world.entity_mut(stash);
        let mut inventory = stash_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("sticks"), 9);
    }

    run_jobs_update(&mut app);

    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    let construction_catalog =
        app.world()
            .resource::<crate::gameplay::construction::prelude::ConstructionCatalog>();
    let settlement_plan = snapshot.settlements.get(&settlement).unwrap();
    let planning_input = snapshot
        .for_settlement(construction_catalog, settlement)
        .unwrap();

    assert!(settlement_plan.has_public_storage);
    assert_eq!(planning_input.settlement, settlement);
    assert_eq!(planning_input.position, settlement_plan.position);
    assert_eq!(
        planning_input.food_demand.survival_target,
        settlement_plan.food_demand.survival_target
    );
    assert_eq!(planning_input.seed_demand, &settlement_plan.seed_demand);
    assert_eq!(planning_input.outstanding_construction.len(), 1);
    assert_eq!(settlement_plan.living_population, 1);
    assert_eq!(settlement_plan.living_workers, 1);
    assert!(settlement_plan.seed_demand.is_empty());
    assert_eq!(
        settlement_plan.public_amounts.get(&test_id("sticks")),
        Some(&9)
    );
    assert_eq!(
        settlement_plan
            .workstation
            .sorted_workstations
            .iter()
            .map(|workstation| workstation.workstation)
            .collect::<Vec<_>>(),
        vec![workstation]
    );
    assert_eq!(
        settlement_plan
            .construction_sites
            .iter()
            .map(|construction_site| construction_site.site)
            .collect::<Vec<_>>(),
        vec![site]
    );
    assert!(
        !settlement_plan.outstanding_construction.is_empty(),
        "expected construction material demand in the shared jobs snapshot"
    );
}

#[test]
fn jobs_planning_snapshot_subtracts_reserved_construction_demand() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let site;
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::new(world, SettlementId::new(905), "Reserved");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
        site = fixture.construction_site(
            crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
            GridPosition::new(2, 0),
        );

        world.spawn((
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
        ));
    }

    run_jobs_update(&mut app);

    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    let rows = &snapshot
        .settlements
        .get(&settlement)
        .unwrap()
        .outstanding_construction;
    assert!(
        !rows
            .iter()
            .any(|(row_site, resource, _)| *row_site == site && *resource == test_id("sticks")),
        "construction demand already covered by an active site reservation should not feed producer harvest demand: {rows:?}"
    );
    assert!(
        rows.iter().any(|(row_site, resource, amount)| {
            *row_site == site && *resource == test_id("stone") && *amount > 0
        }),
        "unreserved construction materials should remain visible: {rows:?}"
    );
}

#[test]
fn settlement_entry_builder_matches_snapshot_system_entry() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let stash;
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::new(world, SettlementId::new(91), "Builder");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        stash = fixture.public_storage(GridPosition::new(1, 0), 80);
        let _ = fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("crafters_hut"),
            GridPosition::new(2, 0),
        );
        let _ = fixture.construction_site(
            crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
            GridPosition::new(3, 0),
        );
    }

    {
        let world = app.world_mut();
        let mut stash_entity = world.entity_mut(stash);
        let mut inventory = stash_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("sticks"), 9);
    }

    run_jobs_update(&mut app);

    let rebuilt = build_jobs_planning_entry(&mut app, settlement);
    let expected = app
        .world()
        .resource::<JobsPlanningSnapshot>()
        .settlements
        .get(&settlement)
        .unwrap()
        .clone();

    assert_eq!(rebuilt.position, expected.position);
    assert_eq!(rebuilt.summary, expected.summary);
    assert_eq!(rebuilt.resource_targets, expected.resource_targets);
    assert_eq!(rebuilt.target_deficits, expected.target_deficits);
    assert_eq!(rebuilt.food_demand, expected.food_demand);
    assert_eq!(rebuilt.seed_demand, expected.seed_demand);
    assert_eq!(rebuilt.labor_priorities, expected.labor_priorities);
    assert_eq!(rebuilt.unlock_state, expected.unlock_state);
    assert_eq!(rebuilt.has_public_storage, expected.has_public_storage);
    assert_eq!(rebuilt.living_workers, expected.living_workers);
    assert_eq!(rebuilt.living_population, expected.living_population);
    assert_eq!(rebuilt.public_amounts, expected.public_amounts);
    assert_eq!(
        rebuilt.outstanding_construction,
        expected.outstanding_construction
    );
    assert_eq!(rebuilt.construction_sites, expected.construction_sites);
    assert_eq!(rebuilt.field_work, expected.field_work);
    assert_eq!(rebuilt.workstation, expected.workstation);
}

#[test]
fn jobs_planning_snapshot_collects_field_seed_demand() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::new(world, SettlementId::new(592), "Seeds");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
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

    let resource = test_id("barley_grain");
    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    let settlement_plan = snapshot.settlements.get(&settlement).unwrap();

    assert_eq!(
        settlement_plan.seed_demand.required_for_resource(resource),
        4
    );
    assert_eq!(
        settlement_plan
            .seed_demand
            .outstanding_for_resource(resource),
        4
    );
}

#[test]
fn jobs_planning_snapshot_updates_field_seed_demand_when_season_changes() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(593), "Seasonal Seeds");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Autumn);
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

    let resource = test_id("barley_grain");
    assert_eq!(
        app.world()
            .resource::<JobsPlanningSnapshot>()
            .settlements
            .get(&settlement)
            .unwrap()
            .seed_demand
            .required_for_resource(resource),
        0
    );

    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    run_jobs_planning_snapshot_runtime(app.world_mut());

    let updated = app
        .world()
        .resource::<JobsPlanningSnapshot>()
        .settlements
        .get(&settlement)
        .unwrap();
    assert_eq!(updated.seed_demand.required_for_resource(resource), 4);
    assert_eq!(updated.seed_demand.outstanding_for_resource(resource), 4);
}

#[test]
fn jobs_planning_snapshot_collects_field_work_rows_with_metadata() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(594), "Field Work Rows");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("primitive_spud"), 2);
    }
    let fallow = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Fallow,
    );
    let prepared = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(6, 0),
            GridPosition::new(7, 0),
            GridPosition::new(6, 1),
            GridPosition::new(7, 1),
        ],
        FieldLifecycleStage::Prepared,
    );

    run_jobs_update(&mut app);

    let primitive_spud = test_id("primitive_spud");
    let barley_grain = test_id("barley_grain");
    let barley_sheaf = test_id("barley_sheaf");
    let field_work = field_work_snapshot(&app, settlement);

    assert_eq!(field_work.current_season, Season::Spring);
    assert!(field_work.has_public_storage);
    assert_eq!(field_work.rows.len(), 8);
    assert!(field_work.rows.windows(2).all(|rows| {
        let left = (
            rows[0].field.index(),
            rows[0].target_cell.0.y,
            rows[0].target_cell.0.x,
        );
        let right = (
            rows[1].field.index(),
            rows[1].target_cell.0.y,
            rows[1].target_cell.0.x,
        );
        left <= right
    }));

    let plowing_rows = field_work_rows_for_field(&app, settlement, fallow);
    assert_eq!(plowing_rows.len(), 4);
    assert!(plowing_rows.iter().map(|row| row.target_cell).eq([
        GridPosition::new(4, 0),
        GridPosition::new(5, 0),
        GridPosition::new(4, 1),
        GridPosition::new(5, 1),
    ]));
    let plowing = plowing_rows[0];
    assert_eq!(plowing.crop, CropId::from_authored_key("barley"));
    assert_eq!(plowing.area, 1);
    assert_eq!(plowing.lifecycle_stage, FieldLifecycleStage::Fallow);
    assert_eq!(plowing.next_step, Some(FieldWorkStep::Plowing));
    assert_eq!(plowing.required_tool, Some(primitive_spud));
    assert_eq!(plowing.required_tool_public_amount, Some(2));
    assert_eq!(
        plowing.work_duration,
        Some(GameTimeDuration::from_hours_f32(0.5))
    );
    assert_eq!(plowing.seed_resource, barley_grain);
    assert_eq!(plowing.seed_required, 0);
    assert_eq!(plowing.seed_public_amount, 0);
    assert_eq!(plowing.seed_food_protected_amount, 0);
    assert_eq!(plowing.seed_reserved_amount, 0);
    assert_eq!(plowing.harvest_resource, barley_sheaf);
    assert_eq!(plowing.yield_per_cell, 6);

    let sowing_rows = field_work_rows_for_field(&app, settlement, prepared);
    assert_eq!(sowing_rows.len(), 4);
    let sowing = sowing_rows[0];
    assert_eq!(sowing.next_step, Some(FieldWorkStep::Sowing));
    assert_eq!(sowing.seed_required, 1);
    assert_eq!(sowing.seed_public_amount, 0);
    assert_eq!(sowing.seed_food_protected_amount, 0);
    assert_eq!(sowing.seed_reserved_amount, 0);
    assert_eq!(sowing.required_tool, Some(primitive_spud));
    assert_eq!(sowing.required_tool_public_amount, Some(2));
    assert_eq!(
        sowing.work_duration,
        Some(GameTimeDuration::from_hours_f32(0.75))
    );
}

#[test]
fn jobs_planning_snapshot_only_keeps_pending_field_cell_rows() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(611), "Mixed Cell Rows");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Fallow,
    );
    {
        let mut field_cells = app.world_mut().get_mut::<FieldCellStates>(field).unwrap();
        let mut cells = field_cells.iter_mut();
        *cells.next().unwrap().lifecycle_stage_mut() = FieldLifecycleStage::Fallow;
        *cells.next().unwrap().lifecycle_stage_mut() = FieldLifecycleStage::Prepared;
        *cells.next().unwrap().lifecycle_stage_mut() = FieldLifecycleStage::Growing;
        *cells.next().unwrap().lifecycle_stage_mut() = FieldLifecycleStage::Harvestable;
    }

    run_jobs_update(&mut app);

    let rows = field_work_rows_for_field(&app, settlement, field);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].target_cell, GridPosition::new(4, 0));
    assert_eq!(rows[0].next_step, Some(FieldWorkStep::Plowing));
    assert_eq!(rows[1].target_cell, GridPosition::new(5, 0));
    assert_eq!(rows[1].next_step, Some(FieldWorkStep::Sowing));
}

#[test]
fn field_work_refresh_spawns_spring_plowing_jobs() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(599), "Field Jobs");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
    }
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Fallow,
    );

    run_jobs_update(&mut app);

    let mut query = app.world_mut().query::<(
        &JobKind,
        &JobLifecycle,
        Option<&JobBlockedBy>,
        &JobSource,
        &JobDestination,
        &JobWorkAmount,
        &FieldWorkCell,
        &FieldWorkStep,
        &JobPriorityInputs,
    )>();
    let jobs = query
        .iter(app.world())
        .filter(|(kind, _, _, _, _, _, _, _, _)| **kind == JobKind::FieldWork)
        .collect::<Vec<_>>();

    assert_eq!(jobs.len(), 4);
    assert!(jobs.iter().all(
        |(_, lifecycle, blocker, source, destination, work_amount, _, step, priority)| {
            **lifecycle == JobLifecycle::Open
                && blocker.is_none()
                && **source == JobSource(JobEndpoint::Entity(field))
                && **destination == JobDestination(JobEndpoint::None)
                && **work_amount == JobWorkAmount(8)
                && **step == FieldWorkStep::Plowing
                && priority.work_category == WorkCategory::Farming
        }
    ));
    let mut target_cells = jobs
        .iter()
        .map(|(_, _, _, _, _, _, cell, _, _)| cell.grid_position())
        .collect::<Vec<_>>();
    target_cells.sort_by_key(|cell| (cell.0.y, cell.0.x));
    assert_eq!(
        target_cells,
        vec![
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ]
    );
}

#[test]
fn field_work_refresh_spawns_summer_tending_jobs() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(600), "Summer Fields");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Summer);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
    }
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Sown,
    );

    run_jobs_update(&mut app);

    let mut query = app.world_mut().query::<(
        &JobKind,
        &JobLifecycle,
        Option<&JobBlockedBy>,
        &JobSource,
        &JobDestination,
        &JobWorkAmount,
        &FieldWorkCell,
        &FieldWorkStep,
        &JobPriorityInputs,
    )>();
    let jobs = query
        .iter(app.world())
        .filter(|(kind, _, _, _, _, _, _, _, _)| **kind == JobKind::FieldWork)
        .collect::<Vec<_>>();

    assert_eq!(jobs.len(), 4);
    assert!(jobs.iter().all(
        |(_, lifecycle, blocker, source, destination, work_amount, _, step, priority)| {
            **lifecycle == JobLifecycle::Open
                && blocker.is_none()
                && **source == JobSource(JobEndpoint::Entity(field))
                && **destination == JobDestination(JobEndpoint::None)
                && **work_amount == JobWorkAmount(8)
                && **step == FieldWorkStep::Tending
                && priority.work_category == WorkCategory::Farming
        }
    ));
}

#[test]
fn summer_field_work_starvation_baseline_repairs_before_extra_noop_frame() {
    let mut app = field_work_ai_test_app();

    let settlement;
    let first_worker;
    let second_worker;
    let storage;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(6001), "Summer Baseline");
        settlement = fixture.settlement();
        first_worker = fixture.citizen("Aster", GridPosition::new(0, 0));
        second_worker = fixture.citizen("Bryn", GridPosition::new(0, 1));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Summer);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
    }
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Growing,
    );
    let completed_cell = GridPosition::new(4, 0);
    {
        let mut field_cells = app.world_mut().get_mut::<FieldCellStates>(field).unwrap();
        field_cells
            .get_mut(completed_cell)
            .unwrap()
            .seasonal_work_state_mut()
            .begin_step(crate::gameplay::farming::CropWorkKind::Tending);
        field_cells
            .get_mut(completed_cell)
            .unwrap()
            .seasonal_work_state_mut()
            .complete_active_step();
    }

    run_jobs_runtime_step(&mut app);

    let cache_rows = cached_field_work_rows_for_settlement(&app, settlement);
    assert_eq!(cache_rows.len(), 4);
    assert_eq!(
        cache_rows
            .iter()
            .filter(|row| {
                row.lifecycle_stage == FieldLifecycleStage::Growing
                    && !row
                        .seasonal_work
                        .is_step_complete(crate::gameplay::farming::CropWorkKind::Tending)
            })
            .count(),
        3
    );

    let baseline_snapshot = field_work_snapshot(&app, settlement);
    assert_eq!(baseline_snapshot.current_season, Season::Summer);
    assert!(baseline_snapshot.has_public_storage);
    assert_eq!(baseline_snapshot.source_cell_count, 4);
    assert_eq!(baseline_snapshot.rows.len(), 3);
    assert!(baseline_snapshot.rows.iter().all(|row| {
        row.next_step == Some(FieldWorkStep::Tending) && row.target_cell != completed_cell
    }));

    let initial_jobs = field_jobs_for_step(&mut app, field, FieldWorkStep::Tending);
    assert_eq!(initial_jobs.len(), 3);

    app.world_mut().entity_mut(first_worker).insert((
        crate::gameplay::ai::CurrentIntention::Idle,
        crate::gameplay::ai::PlanRefreshState::Clear,
    ));
    app.world_mut().entity_mut(second_worker).insert((
        crate::gameplay::ai::CurrentIntention::Idle,
        crate::gameplay::ai::PlanRefreshState::Clear,
    ));
    app.world_mut()
        .entity_mut(first_worker)
        .remove::<crate::gameplay::ai::CurrentActivityPlan>();
    app.world_mut()
        .entity_mut(second_worker)
        .remove::<crate::gameplay::ai::CurrentActivityPlan>();

    {
        let mut snapshot = app.world_mut().resource_mut::<JobsPlanningSnapshot>();
        let field_work = &mut snapshot
            .settlements
            .get_mut(&settlement)
            .unwrap()
            .field_work;
        field_work.rows.clear();
        field_work.source_cell_count = 1;
    }
    for (job, _) in initial_jobs {
        app.world_mut().despawn(job);
    }
    app.world_mut()
        .resource_mut::<SettlementSimulationDirtyFlags>()
        .mark(
            settlement,
            SettlementSimulationDirtyReason::JobsPlanningInputs,
        );
    app.world_mut()
        .insert_resource(DirtySettlementJobFamilies::default());

    run_jobs_planning_snapshot_runtime(app.world_mut());

    let repaired_snapshot = field_work_snapshot(&app, settlement);
    assert_eq!(repaired_snapshot.current_season, Season::Summer);
    assert!(repaired_snapshot.has_public_storage);
    assert_eq!(repaired_snapshot.source_cell_count, 4);
    assert_eq!(repaired_snapshot.rows.len(), 3);
    assert_eq!(
        cached_field_work_rows_for_settlement(&app, settlement).len(),
        4
    );
    assert_eq!(
        app.world()
            .resource::<DirtySettlementJobFamilies>()
            .settlements(JobsPlanningDirtyFamily::FieldWork),
        &BTreeSet::from([settlement])
    );

    let remaining_jobs = app
        .world_mut()
        .query::<(&JobKind, &JobLifecycle)>()
        .iter(app.world())
        .filter(|(kind, lifecycle)| **kind == JobKind::FieldWork && !lifecycle.is_terminal())
        .count();
    assert_eq!(remaining_jobs, 0);

    crate::gameplay::testing::runtime::run_fixed_steps(&mut app, 1, Duration::from_secs(1));
    assert_eq!(
        app.world_mut()
            .query::<(&JobKind, &JobLifecycle)>()
            .iter(app.world())
            .filter(|(kind, lifecycle)| {
                **kind == JobKind::FieldWork && !lifecycle.is_terminal()
            })
            .count(),
        3
    );
    assert!(matches!(
        app.world()
            .get::<crate::gameplay::ai::CurrentIntention>(first_worker),
        Some(
            crate::gameplay::ai::CurrentIntention::Idle
                | crate::gameplay::ai::CurrentIntention::ExecuteSettlementJob(_)
        )
    ));
    assert!(matches!(
        app.world()
            .get::<crate::gameplay::ai::CurrentIntention>(second_worker),
        Some(
            crate::gameplay::ai::CurrentIntention::Idle
                | crate::gameplay::ai::CurrentIntention::ExecuteSettlementJob(_)
        )
    ));

    crate::gameplay::testing::runtime::run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let persisted_snapshot = field_work_snapshot(&app, settlement);
    assert_eq!(persisted_snapshot.source_cell_count, 4);
    assert_eq!(persisted_snapshot.rows.len(), 3);
    let claimed_jobs = app
        .world_mut()
        .query::<(
            &JobKind,
            &JobLifecycle,
            Option<&ClaimedByWorker>,
            Option<&FieldWorkStep>,
        )>()
        .iter(app.world())
        .filter(|(kind, lifecycle, claimed_by, step)| {
            **kind == JobKind::FieldWork
                && !lifecycle.is_terminal()
                && claimed_by.is_some()
                && step == &Some(&FieldWorkStep::Tending)
        })
        .count();
    assert_eq!(
        app.world_mut()
            .query::<(&JobKind, &JobLifecycle)>()
            .iter(app.world())
            .filter(|(kind, lifecycle)| {
                **kind == JobKind::FieldWork && !lifecycle.is_terminal()
            })
            .count(),
        3
    );
    assert!(
        claimed_jobs > 0,
        "at least one adult should claim the repaired summer tending jobs within two fixed AI steps"
    );
    assert!(
        matches!(
            app.world()
                .get::<crate::gameplay::ai::CurrentIntention>(first_worker),
            Some(crate::gameplay::ai::CurrentIntention::ExecuteSettlementJob(
                _
            ))
        ) || matches!(
            app.world()
                .get::<crate::gameplay::ai::CurrentIntention>(second_worker),
            Some(crate::gameplay::ai::CurrentIntention::ExecuteSettlementJob(
                _
            ))
        )
    );
}

#[test]
fn summer_tending_orphaned_claim_repairs_before_open_job_index_refresh() {
    let mut app = field_work_ai_test_app();

    let settlement;
    let worker;
    let storage;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(6002), "Orphaned Summer Claim");
        settlement = fixture.settlement();
        worker = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Summer);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
    }
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Growing,
    );
    let completed_cell = GridPosition::new(4, 0);
    {
        let mut field_cells = app.world_mut().get_mut::<FieldCellStates>(field).unwrap();
        field_cells
            .get_mut(completed_cell)
            .unwrap()
            .seasonal_work_state_mut()
            .begin_step(crate::gameplay::farming::CropWorkKind::Tending);
        field_cells
            .get_mut(completed_cell)
            .unwrap()
            .seasonal_work_state_mut()
            .complete_active_step();
    }

    run_jobs_runtime_step_without_invariants(&mut app);

    let initial_jobs = field_jobs_for_step(&mut app, field, FieldWorkStep::Tending);
    assert_eq!(initial_jobs.len(), 3);
    let (orphaned_job, orphaned_cell) = initial_jobs[0];
    claim_job(&mut app, orphaned_job, worker);
    app.world_mut()
        .entity_mut(orphaned_job)
        .remove::<ClaimedByWorker>();
    assert_eq!(job_lifecycle(&app, orphaned_job), JobLifecycle::Claimed);
    assert!(
        app.world()
            .entity(orphaned_job)
            .get::<ClaimedByWorker>()
            .is_none()
    );

    {
        let mut worker_entity = app.world_mut().entity_mut(worker);
        let mut capabilities = worker_entity.get_mut::<CitizenCapabilities>().unwrap();
        capabilities.can_claim_jobs = false;
    }

    GameplayStepDriver::new(&mut app)
        .without_runtime_invariants()
        .run_fixed_steps(1, Duration::from_secs(1));

    assert!(
        field_work_rows_for_field(&app, settlement, field)
            .iter()
            .any(|row| {
                row.target_cell == orphaned_cell && row.next_step == Some(FieldWorkStep::Tending)
            }),
        "the authoritative snapshot should still want the orphaned tending cell"
    );
    assert_eq!(
        non_terminal_field_job_counts(&mut app),
        vec![
            FieldJobCountForTest {
                field,
                cell: orphaned_cell,
                step: FieldWorkStep::Tending,
                lifecycle: JobLifecycle::Open,
                claimed_by: None,
                count: 1,
            },
            FieldJobCountForTest {
                field,
                cell: initial_jobs[1].1,
                step: FieldWorkStep::Tending,
                lifecycle: JobLifecycle::Open,
                claimed_by: None,
                count: 1,
            },
            FieldJobCountForTest {
                field,
                cell: initial_jobs[2].1,
                step: FieldWorkStep::Tending,
                lifecycle: JobLifecycle::Open,
                claimed_by: None,
                count: 1,
            },
        ]
    );

    let diagnostics =
        crate::gameplay::ai::collect_open_job_stage_diagnostics(app.world_mut(), settlement);
    let citizen_diagnostics = diagnostics
        .citizen_rejections
        .iter()
        .find(|diagnostic| diagnostic.citizen == worker)
        .expect("worker diagnostics should exist");
    assert_eq!(
        citizen_diagnostics.settlement_open_jobs, 3,
        "the repaired tending cell should return to the open-job candidate index"
    );
    assert!(
        citizen_diagnostics
            .candidates
            .iter()
            .any(|candidate| candidate.job == orphaned_job),
        "the repaired tending cell should become claimable again after revalidation"
    );
}

#[test]
fn field_work_snapshot_update_keeps_partial_progress_cells_and_source_count() {
    let field = test_entity(8001);
    let mut snapshot = jobs_planning_dirty_family_fixture();
    snapshot.field_work = test_field_work_snapshot(
        4,
        vec![
            test_field_work_row(field, GridPosition::new(4, 0), FieldWorkStep::Tending),
            test_field_work_row(field, GridPosition::new(5, 0), FieldWorkStep::Tending),
            test_field_work_row(field, GridPosition::new(4, 1), FieldWorkStep::Tending),
            test_field_work_row(field, GridPosition::new(5, 1), FieldWorkStep::Tending),
        ],
    );

    let incoming = test_field_work_snapshot(
        4,
        vec![
            test_field_work_row(field, GridPosition::new(5, 0), FieldWorkStep::Tending),
            test_field_work_row(field, GridPosition::new(4, 1), FieldWorkStep::Tending),
            test_field_work_row(field, GridPosition::new(5, 1), FieldWorkStep::Tending),
        ],
    );
    apply_settlement_planning_snapshot_update(
        &mut snapshot,
        SettlementJobsPlanningSnapshotUpdate {
            field_work: Some(incoming.clone()),
            ..SettlementJobsPlanningSnapshotUpdate::default()
        },
        None,
    );

    assert_eq!(snapshot.field_work, incoming);
}

#[test]
fn claim_consistency_repair_suspends_orphaned_claims_and_marks_dirty_family() {
    let mut app = jobs_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(6003),
            "Claim Repair",
        ))
        .id();
    let collector = PerformanceCollector::default();
    install_jobs_perf_collection(&mut app, &collector);
    let job = spawn_planner_managed_repair_job(
        &mut app,
        settlement,
        "Orphaned harvest",
        JobKind::Harvest,
        JobLifecycle::Claimed,
        None,
    );

    run_jobs_claim_consistency_runtime(app.world_mut());

    assert_eq!(job_lifecycle(&app, job), JobLifecycle::Suspended);
    assert!(app.world().entity(job).get::<ClaimedByWorker>().is_none());
    assert_settlement_dirty_families(&app, settlement, &[JobsPlanningDirtyFamily::Harvest]);
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsClaimConsistencyRepair",
            "orphaned_claims_repaired_total",
        ),
        1
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsClaimConsistencyRepair",
            "dirty_families_marked_total",
        ),
        1
    );
}

#[test]
fn claim_consistency_repair_releases_missing_and_dead_worker_claims() {
    for case in ["missing", "dead"] {
        let mut app = jobs_test_app();
        let settlement;
        let worker;
        {
            let world = app.world_mut();
            let mut fixture =
                SettlementFixtureBuilder::new(world, SettlementId::new(6004), "Claim Repair");
            settlement = fixture.settlement();
            worker = fixture.citizen("Aster", GridPosition::new(0, 0));
        }
        let collector = PerformanceCollector::default();
        install_jobs_perf_collection(&mut app, &collector);
        let job = spawn_planner_managed_repair_job(
            &mut app,
            settlement,
            "Unavailable harvest",
            JobKind::Harvest,
            JobLifecycle::Claimed,
            None,
        );
        match case {
            "missing" => {
                let missing_worker =
                    Entity::from_raw_u32(900_101).expect("valid missing worker entity");
                app.world_mut()
                    .entity_mut(job)
                    .insert_with_relationship_hook_mode(
                        ClaimedByWorker(missing_worker),
                        RelationshipHookMode::Skip,
                    );
            }
            "dead" => {
                app.world_mut().entity_mut(worker).insert(LifeState::Dead);
                app.world_mut()
                    .entity_mut(job)
                    .insert(ClaimedByWorker(worker));
            }
            _ => unreachable!(),
        }

        run_jobs_claim_consistency_runtime(app.world_mut());

        assert_eq!(job_lifecycle(&app, job), JobLifecycle::Suspended);
        assert!(app.world().entity(job).get::<ClaimedByWorker>().is_none());
        assert_settlement_dirty_families(&app, settlement, &[JobsPlanningDirtyFamily::Harvest]);
        let counter = match case {
            "missing" => "missing_worker_claims_released_total",
            "dead" => "dead_worker_claims_released_total",
            _ => unreachable!(),
        };
        assert_eq!(
            jobs_metric_counter(&collector, "JobsClaimConsistencyRepair", counter),
            1
        );
    }
}

#[test]
fn claim_consistency_repair_removes_stale_claim_relationships_from_non_claimed_jobs() {
    let mut app = jobs_test_app();
    let settlement;
    let worker;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(6005), "Claim Repair");
        settlement = fixture.settlement();
        worker = fixture.citizen("Aster", GridPosition::new(0, 0));
    }
    let collector = PerformanceCollector::default();
    install_jobs_perf_collection(&mut app, &collector);
    let jobs = [
        JobLifecycle::Open,
        JobLifecycle::Blocked,
        JobLifecycle::Suspended,
        JobLifecycle::Completed,
        JobLifecycle::Cancelled,
    ]
    .into_iter()
    .map(|lifecycle| {
        spawn_planner_managed_repair_job(
            &mut app,
            settlement,
            "Stale claim",
            JobKind::Harvest,
            lifecycle,
            Some(worker),
        )
    })
    .collect::<Vec<_>>();

    run_jobs_claim_consistency_runtime(app.world_mut());

    for (job, lifecycle) in jobs.into_iter().zip([
        JobLifecycle::Open,
        JobLifecycle::Blocked,
        JobLifecycle::Suspended,
        JobLifecycle::Completed,
        JobLifecycle::Cancelled,
    ]) {
        assert_eq!(job_lifecycle(&app, job), lifecycle);
        assert!(app.world().entity(job).get::<ClaimedByWorker>().is_none());
    }
    assert_settlement_dirty_families(&app, settlement, &[JobsPlanningDirtyFamily::Harvest]);
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsClaimConsistencyRepair",
            "stale_claim_relationships_removed_total",
        ),
        5
    );
}

#[test]
fn field_work_snapshot_update_replaces_per_cell_harvest_rows() {
    let field = test_entity(8002);
    let mut snapshot = jobs_planning_dirty_family_fixture();
    let mut previous_first =
        test_field_work_row(field, GridPosition::new(4, 0), FieldWorkStep::Harvesting);
    previous_first.harvest_state.harvested_units = 1;
    let mut previous_second =
        test_field_work_row(field, GridPosition::new(5, 0), FieldWorkStep::Harvesting);
    previous_second.harvest_state.harvested_units = 4;
    snapshot.field_work = test_field_work_snapshot(2, vec![previous_first, previous_second]);

    let mut incoming_first =
        test_field_work_row(field, GridPosition::new(4, 0), FieldWorkStep::Harvesting);
    incoming_first.harvest_state.harvested_units = 3;
    let mut incoming_second =
        test_field_work_row(field, GridPosition::new(5, 0), FieldWorkStep::Harvesting);
    incoming_second.harvest_state.harvested_units = 6;
    let incoming = test_field_work_snapshot(2, vec![incoming_first, incoming_second]);
    apply_settlement_planning_snapshot_update(
        &mut snapshot,
        SettlementJobsPlanningSnapshotUpdate {
            field_work: Some(incoming.clone()),
            ..SettlementJobsPlanningSnapshotUpdate::default()
        },
        None,
    );

    assert_eq!(snapshot.field_work, incoming);
}

#[test]
fn field_work_snapshot_update_treats_same_cell_step_changes_as_in_place_updates() {
    let field = test_entity(8005);
    let mut snapshot = jobs_planning_dirty_family_fixture();
    snapshot.field_work = test_field_work_snapshot(
        1,
        vec![test_field_work_row(
            field,
            GridPosition::new(4, 0),
            FieldWorkStep::Plowing,
        )],
    );

    let incoming = test_field_work_snapshot(
        1,
        vec![test_field_work_row(
            field,
            GridPosition::new(4, 0),
            FieldWorkStep::Sowing,
        )],
    );
    let collector = PerformanceCollector::default();
    apply_settlement_planning_snapshot_update(
        &mut snapshot,
        SettlementJobsPlanningSnapshotUpdate {
            field_work: Some(incoming.clone()),
            ..SettlementJobsPlanningSnapshotUpdate::default()
        },
        Some(&collector),
    );

    assert_eq!(snapshot.field_work, incoming);
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "snapshot_field_work_rows_updated_total",
        ),
        1
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "snapshot_field_work_rows_inserted_total",
        ),
        0
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "snapshot_field_work_rows_removed_total",
        ),
        0
    );
}

#[test]
fn field_work_snapshot_update_handles_zero_to_nonzero_transitions_and_back() {
    let field = test_entity(8003);
    let mut snapshot = jobs_planning_dirty_family_fixture();
    snapshot.field_work = SettlementFieldWorkSnapshot::default();

    let populated = test_field_work_snapshot(
        2,
        vec![
            test_field_work_row(field, GridPosition::new(4, 0), FieldWorkStep::Plowing),
            test_field_work_row(field, GridPosition::new(5, 0), FieldWorkStep::Plowing),
        ],
    );
    apply_settlement_planning_snapshot_update(
        &mut snapshot,
        SettlementJobsPlanningSnapshotUpdate {
            field_work: Some(populated.clone()),
            ..SettlementJobsPlanningSnapshotUpdate::default()
        },
        None,
    );
    assert_eq!(snapshot.field_work, populated);

    let cleared = test_field_work_snapshot(0, Vec::new());
    apply_settlement_planning_snapshot_update(
        &mut snapshot,
        SettlementJobsPlanningSnapshotUpdate {
            field_work: Some(cleared.clone()),
            ..SettlementJobsPlanningSnapshotUpdate::default()
        },
        None,
    );
    assert_eq!(snapshot.field_work, cleared);
}

#[test]
fn field_work_snapshot_update_replaces_same_count_target_cell_changes() {
    let field = test_entity(8004);
    let mut snapshot = jobs_planning_dirty_family_fixture();
    snapshot.field_work = test_field_work_snapshot(
        4,
        vec![
            test_field_work_row(field, GridPosition::new(4, 0), FieldWorkStep::Plowing),
            test_field_work_row(field, GridPosition::new(5, 0), FieldWorkStep::Sowing),
        ],
    );

    let incoming = test_field_work_snapshot(
        4,
        vec![
            test_field_work_row(field, GridPosition::new(4, 1), FieldWorkStep::Sowing),
            test_field_work_row(field, GridPosition::new(5, 1), FieldWorkStep::Plowing),
        ],
    );
    apply_settlement_planning_snapshot_update(
        &mut snapshot,
        SettlementJobsPlanningSnapshotUpdate {
            field_work: Some(incoming.clone()),
            ..SettlementJobsPlanningSnapshotUpdate::default()
        },
        None,
    );

    assert_eq!(snapshot.field_work, incoming);
}

#[test]
fn field_work_refresh_spawns_autumn_harvest_jobs_with_yield_payload() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(601), "Harvest Fields");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Autumn);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
    }
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Harvestable,
    );
    app.world_mut().entity_mut(field).insert(FieldHarvestState {
        expected_units: 18,
        harvested_units: 0,
    });
    {
        let mut field_cells = app.world_mut().get_mut::<FieldCellStates>(field).unwrap();
        for (index, cell) in field_cells.iter_mut().enumerate() {
            *cell.lifecycle_stage_mut() = FieldLifecycleStage::Harvestable;
            *cell.harvest_state_mut() = FieldHarvestState {
                expected_units: if index < 2 { 5 } else { 4 },
                harvested_units: 0,
            };
        }
    }

    run_jobs_update(&mut app);

    let barley_sheaf = test_id("barley_sheaf");
    let mut query = app.world_mut().query::<(
        &JobKind,
        &JobLifecycle,
        Option<&JobBlockedBy>,
        &JobSource,
        &JobDestination,
        &JobWorkAmount,
        &JobResourceAmount,
        &FieldWorkStep,
        &FieldWorkCell,
        &JobPriorityInputs,
    )>();
    let jobs = query
        .iter(app.world())
        .filter(|(kind, _, _, _, _, _, _, _, _, _)| **kind == JobKind::FieldWork)
        .collect::<Vec<_>>();

    assert_eq!(jobs.len(), 4);
    let mut harvested_amounts = jobs
        .iter()
        .map(
            |(
                _,
                lifecycle,
                blocker,
                source,
                destination,
                work_amount,
                resource_amount,
                step,
                cell,
                priority,
            )| {
                assert_eq!(**lifecycle, JobLifecycle::Open);
                assert_eq!(*blocker, None);
                assert_eq!(**source, JobSource(JobEndpoint::Entity(field)));
                assert_eq!(**destination, JobDestination(JobEndpoint::None));
                assert_eq!(**work_amount, JobWorkAmount(16));
                assert_eq!(**step, FieldWorkStep::Harvesting);
                assert_eq!(priority.work_category, WorkCategory::Farming);
                assert!(
                    [
                        GridPosition::new(4, 0),
                        GridPosition::new(5, 0),
                        GridPosition::new(4, 1),
                        GridPosition::new(5, 1),
                    ]
                    .contains(&cell.0)
                );
                assert_eq!(resource_amount.resource, barley_sheaf);
                resource_amount.amount
            },
        )
        .collect::<Vec<_>>();
    harvested_amounts.sort_unstable();
    assert_eq!(harvested_amounts, vec![4, 4, 5, 5]);
}

#[test]
fn field_work_missing_tool_reopens_when_tool_arrives() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(602), "Tool Wake Fields");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    let primitive_spud = test_id("primitive_spud");
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Fallow,
    );

    run_jobs_update(&mut app);

    let job = field_job_for_step(&mut app, field, FieldWorkStep::Plowing);
    let job_ref = app.world().entity(job);
    assert_eq!(job_lifecycle(&app, job), JobLifecycle::Blocked);
    assert_eq!(
        job_ref
            .get::<JobBlockedBy>()
            .copied()
            .map(JobBlockedBy::blocker),
        Some(JobBlocker::MissingTool {
            tool: primitive_spud,
        })
    );
    let wakeups = job_ref.get::<JobBlockerWakeups>().unwrap();
    assert!(wakeups.matches_storage_change(Some(primitive_spud)));
    assert!(wakeups.matches_entity_change(field));

    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, primitive_spud, 1);
    }

    run_jobs_update(&mut app);

    assert_eq!(job_lifecycle(&app, job), JobLifecycle::Open);
    assert!(app.world().entity(job).get::<JobBlockedBy>().is_none());
}

#[test]
fn field_work_missing_seed_reopens_when_seed_arrives() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(603), "Seed Wake Fields");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    let primitive_spud = test_id("primitive_spud");
    let barley_grain = test_id("barley_grain");
    let mut targets = SettlementResourceTargets::default();
    targets.set_reserve_days(0);
    app.world_mut().entity_mut(settlement).insert(targets);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, primitive_spud, 1);
    }
    let field = spawn_barley_field(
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

    let job = field_job_for_step(&mut app, field, FieldWorkStep::Sowing);
    let job_ref = app.world().entity(job);
    assert_eq!(job_lifecycle(&app, job), JobLifecycle::Blocked);
    assert_eq!(
        job_ref
            .get::<JobBlockedBy>()
            .copied()
            .map(JobBlockedBy::blocker),
        Some(JobBlocker::SourceDepleted {
            source: JobEndpoint::AnyPublicStorage,
        })
    );
    let wakeups = job_ref.get::<JobBlockerWakeups>().unwrap();
    assert!(wakeups.matches_storage_change(Some(barley_grain)));
    assert!(wakeups.matches_entity_change(field));

    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, barley_grain, 6);
    }

    run_jobs_update(&mut app);

    assert_eq!(job_lifecycle(&app, job), JobLifecycle::Open);
    assert!(app.world().entity(job).get::<JobBlockedBy>().is_none());
}

#[test]
fn field_work_allows_sowing_when_seed_pressure_protects_grain_before_food_demand() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(613), "Food First Fields");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.citizen("Beryl", GridPosition::new(0, 1));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    let primitive_spud = test_id("primitive_spud");
    let barley_grain = test_id("barley_grain");
    let mut targets = SettlementResourceTargets::default();
    targets.set_reserve_days(3);
    app.world_mut().entity_mut(settlement).insert(targets);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, primitive_spud, 1);
        add_inventory_resource(&mut inventory, barley_grain, 4);
    }
    let field = spawn_barley_field(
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

    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    let entry = snapshot.settlements.get(&settlement).unwrap();
    assert_eq!(
        entry.seed_demand.food_protected_for_resource(barley_grain),
        0
    );
    assert_eq!(entry.seed_demand.public_available_for_seed(barley_grain), 4);
    let sowing = entry
        .field_work
        .rows
        .iter()
        .find(|row| row.field == field)
        .unwrap();
    assert_eq!(sowing.seed_public_amount, 4);
    assert_eq!(sowing.seed_food_protected_amount, 0);

    let job = field_job_for_step(&mut app, field, FieldWorkStep::Sowing);
    let job_ref = app.world().entity(job);
    assert_eq!(job_lifecycle(&app, job), JobLifecycle::Open);
    assert!(job_ref.get::<JobBlockedBy>().is_none());
}

#[test]
fn prepared_large_field_spawns_one_sowing_job_per_available_seed_cell() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(614), "Partial Sowing");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    let primitive_spud = test_id("primitive_spud");
    let barley_grain = test_id("barley_grain");
    let mut targets = SettlementResourceTargets::default();
    targets.set_reserve_days(0);
    targets.set_birth_reserve_days(0);
    app.world_mut().entity_mut(settlement).insert(targets);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, primitive_spud, 1);
        add_inventory_resource(&mut inventory, barley_grain, 5);
    }
    let field = spawn_barley_field::<24>(
        &mut app,
        settlement,
        std::array::from_fn(|index| GridPosition::new(4 + (index % 6) as i32, (index / 6) as i32)),
        FieldLifecycleStage::Prepared,
    );

    run_jobs_update(&mut app);

    let mut query = app.world_mut().query::<(
        Entity,
        &JobKind,
        &JobSource,
        &FieldWorkStep,
        &FieldWorkCell,
        Option<&JobResourceAmount>,
    )>();
    let mut sowing_jobs = query
        .iter(app.world())
        .filter_map(|(entity, kind, source, step, cell, resource_amount)| {
            (*kind == JobKind::FieldWork
                && *source == JobSource(JobEndpoint::Entity(field))
                && *step == FieldWorkStep::Sowing)
                .then_some((entity, cell.grid_position(), resource_amount.copied()))
        })
        .collect::<Vec<_>>();
    sowing_jobs.sort_by_key(|(_, cell, _)| (cell.0.y, cell.0.x));

    assert_eq!(sowing_jobs.len(), 5);
    assert!(sowing_jobs.iter().all(|(_, _, resource_amount)| {
        *resource_amount
            == Some(JobResourceAmount {
                resource: barley_grain,
                amount: 1,
            })
    }));
    let mut unique_cells = sowing_jobs
        .iter()
        .map(|(_, cell, _)| *cell)
        .collect::<Vec<_>>();
    unique_cells.sort_by_key(|cell| (cell.0.y, cell.0.x));
    unique_cells.dedup_by_key(|cell| (cell.0.y, cell.0.x));
    assert_eq!(unique_cells.len(), 5);
}

#[test]
fn field_work_harvest_reopens_when_public_storage_capacity_expands() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(604), "Capacity Wake Fields");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 0);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Autumn);
    let primitive_spud = test_id("primitive_spud");
    let barley_sheaf = test_id("barley_sheaf");
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, primitive_spud, 1);
    }
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Harvestable,
    );
    app.world_mut().entity_mut(field).insert(FieldHarvestState {
        expected_units: 18,
        harvested_units: 0,
    });

    run_jobs_update(&mut app);

    let job = field_job_for_step(&mut app, field, FieldWorkStep::Harvesting);
    let job_ref = app.world().entity(job);
    assert_eq!(job_lifecycle(&app, job), JobLifecycle::Blocked);
    assert_eq!(
        job_ref
            .get::<JobBlockedBy>()
            .copied()
            .map(JobBlockedBy::blocker),
        Some(JobBlocker::DestinationFull {
            destination: JobEndpoint::AnyPublicStorage,
        })
    );
    let wakeups = job_ref.get::<JobBlockerWakeups>().unwrap();
    assert!(wakeups.matches_storage_change(Some(barley_sheaf)));
    assert!(wakeups.matches_entity_change(field));

    app.world_mut()
        .entity_mut(storage)
        .get_mut::<PublicStorageCapacity>()
        .unwrap()
        .0 = 80;

    run_jobs_update(&mut app);

    assert_eq!(job_lifecycle(&app, job), JobLifecycle::Open);
    assert!(app.world().entity(job).get::<JobBlockedBy>().is_none());
}

#[test]
fn orphaned_field_work_claim_blocks_when_actionability_becomes_unavailable() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    let worker;
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::new(
            world,
            SettlementId::new(6041),
            "Released Harvest Fields",
        );
        settlement = fixture.settlement();
        worker = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Autumn);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
    }
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Harvestable,
    );
    app.world_mut().entity_mut(field).insert(FieldHarvestState {
        expected_units: 18,
        harvested_units: 0,
    });

    run_jobs_update(&mut app);

    let job = field_job_for_step(&mut app, field, FieldWorkStep::Harvesting);
    claim_job(&mut app, job, worker);
    app.world_mut().entity_mut(job).remove::<ClaimedByWorker>();
    app.world_mut()
        .entity_mut(storage)
        .get_mut::<PublicStorageCapacity>()
        .unwrap()
        .0 = 0;

    run_jobs_update(&mut app);

    assert_eq!(job_lifecycle(&app, job), JobLifecycle::Blocked);
    let job_ref = app.world().entity(job);
    assert!(job_ref.get::<ClaimedByWorker>().is_none());
    assert_eq!(
        job_ref
            .get::<JobBlockedBy>()
            .copied()
            .map(JobBlockedBy::blocker),
        Some(JobBlocker::DestinationFull {
            destination: JobEndpoint::AnyPublicStorage,
        })
    );
}

#[test]
fn claimed_field_work_cancels_when_field_stage_advances() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    let worker;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(605), "Stage Stale Fields");
        settlement = fixture.settlement();
        worker = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
    }
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Fallow,
    );
    run_jobs_update_without_invariants(&mut app);
    let plowing = field_job_for_step(&mut app, field, FieldWorkStep::Plowing);
    claim_job(&mut app, plowing, worker);

    *app.world_mut()
        .get_mut::<FieldLifecycleStage>(field)
        .unwrap() = FieldLifecycleStage::Prepared;
    {
        let mut field_cells = app.world_mut().get_mut::<FieldCellStates>(field).unwrap();
        for cell in field_cells.iter_mut() {
            *cell.lifecycle_stage_mut() = FieldLifecycleStage::Prepared;
        }
    }

    run_jobs_update(&mut app);

    assert_eq!(job_lifecycle(&app, plowing), JobLifecycle::Cancelled);
    assert!(
        app.world()
            .entity(plowing)
            .get::<ClaimedByWorker>()
            .is_none()
    );
    let sowing = field_job_for_step(&mut app, field, FieldWorkStep::Sowing);
    assert_ne!(sowing, plowing);
}

#[test]
fn orphaned_field_work_claim_cancels_when_field_stage_advances() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    let worker;
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::new(
            world,
            SettlementId::new(60501),
            "Released Stage Stale Fields",
        );
        settlement = fixture.settlement();
        worker = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
    }
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Fallow,
    );
    run_jobs_update_without_invariants(&mut app);
    let plowing = field_job_for_step(&mut app, field, FieldWorkStep::Plowing);
    claim_job(&mut app, plowing, worker);
    app.world_mut()
        .entity_mut(plowing)
        .remove::<ClaimedByWorker>();

    *app.world_mut()
        .get_mut::<FieldLifecycleStage>(field)
        .unwrap() = FieldLifecycleStage::Prepared;
    {
        let mut field_cells = app.world_mut().get_mut::<FieldCellStates>(field).unwrap();
        for cell in field_cells.iter_mut() {
            *cell.lifecycle_stage_mut() = FieldLifecycleStage::Prepared;
        }
    }

    run_jobs_update(&mut app);

    assert_eq!(job_lifecycle(&app, plowing), JobLifecycle::Cancelled);
    assert!(
        app.world()
            .entity(plowing)
            .get::<ClaimedByWorker>()
            .is_none()
    );
    let sowing = field_job_for_step(&mut app, field, FieldWorkStep::Sowing);
    assert_ne!(sowing, plowing);
}

#[test]
fn claimed_field_work_session_cancels_only_the_stale_cell_member() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    let worker;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(6050), "Session Cell Fields");
        settlement = fixture.settlement();
        worker = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
    }
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Fallow,
    );

    run_jobs_update_without_invariants(&mut app);

    let jobs = field_jobs_for_step(&mut app, field, FieldWorkStep::Plowing);
    let [(first_job, first_cell), (second_job, second_cell), ..] = jobs.as_slice() else {
        panic!("expected at least two plowing jobs for the test field");
    };
    claim_job(&mut app, *first_job, worker);
    claim_job(&mut app, *second_job, worker);
    insert_field_work_session_plan(&mut app, worker, [*first_job, *second_job], &[]);

    {
        let mut field_cells = app.world_mut().get_mut::<FieldCellStates>(field).unwrap();
        *field_cells
            .get_mut(*first_cell)
            .unwrap()
            .lifecycle_stage_mut() = FieldLifecycleStage::Prepared;
    }

    run_jobs_update(&mut app);

    assert_eq!(job_lifecycle(&app, *first_job), JobLifecycle::Cancelled);
    assert!(
        app.world()
            .entity(*first_job)
            .get::<ClaimedByWorker>()
            .is_none()
    );
    assert_eq!(job_lifecycle(&app, *second_job), JobLifecycle::Claimed);
    assert_eq!(
        app.world().entity(*second_job).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(worker))
    );

    let second_cell_jobs = field_jobs_for_step(&mut app, field, FieldWorkStep::Plowing)
        .into_iter()
        .filter(|(_, cell)| *cell == *second_cell)
        .collect::<Vec<_>>();
    assert_eq!(second_cell_jobs, vec![(*second_job, *second_cell)]);
    assert!(
        field_work_rows_for_field(&app, settlement, field)
            .iter()
            .any(|row| {
                row.target_cell == *first_cell && row.next_step == Some(FieldWorkStep::Sowing)
            })
    );
}

#[test]
fn claimed_field_work_session_members_stop_claiming_when_tool_blocker_appears() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    let worker;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(6051), "Session Tool Fields");
        settlement = fixture.settlement();
        worker = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
    }
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Fallow,
    );

    run_jobs_update(&mut app);

    let claimed_session_jobs = field_jobs_for_step(&mut app, field, FieldWorkStep::Plowing);

    let [first_job, second_job] = claimed_session_jobs[..2] else {
        panic!("expected at least two plowing jobs for the test field");
    };
    let first_job = first_job.0;
    let second_job = second_job.0;

    claim_job(&mut app, first_job, worker);
    claim_job(&mut app, second_job, worker);
    insert_field_work_session_plan(&mut app, worker, [first_job, second_job], &[]);

    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        let primitive_spud = test_id("primitive_spud");
        let amount = inventory.amount(primitive_spud);
        inventory.remove(primitive_spud, amount);
    }

    run_jobs_update(&mut app);

    for job in [first_job, second_job] {
        assert_eq!(job_lifecycle(&app, job), JobLifecycle::Blocked);
        assert!(app.world().entity(job).get::<ClaimedByWorker>().is_none());
        assert_eq!(
            app.world()
                .entity(job)
                .get::<JobBlockedBy>()
                .copied()
                .map(JobBlockedBy::blocker),
            Some(JobBlocker::MissingTool {
                tool: test_id("primitive_spud"),
            })
        );
    }
}

#[test]
fn claimed_field_work_session_members_stay_claimed_when_worker_carries_tool() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    let worker;
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::new(
            world,
            SettlementId::new(60515),
            "Carried Tool Session Fields",
        );
        settlement = fixture.settlement();
        worker = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    let primitive_spud = test_id("primitive_spud");
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, primitive_spud, 1);
    }
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Fallow,
    );

    run_jobs_update(&mut app);

    let claimed_session_jobs = field_jobs_for_step(&mut app, field, FieldWorkStep::Plowing);
    let [first_job, second_job] = claimed_session_jobs[..2] else {
        panic!("expected at least two plowing jobs for the test field");
    };
    let first_job = first_job.0;
    let second_job = second_job.0;

    claim_job(&mut app, first_job, worker);
    claim_job(&mut app, second_job, worker);
    insert_field_work_session_plan(&mut app, worker, [first_job, second_job], &[]);

    {
        let mut worker_entity = app.world_mut().entity_mut(worker);
        if !worker_entity.contains::<Inventory>() {
            worker_entity.insert(Inventory::default());
        }
        let mut inventory = worker_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, primitive_spud, 1);
    }
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        let amount = inventory.amount(primitive_spud);
        inventory.remove(primitive_spud, amount);
    }

    run_jobs_update(&mut app);

    for job in [first_job, second_job] {
        assert_eq!(job_lifecycle(&app, job), JobLifecycle::Claimed);
        assert_eq!(
            app.world().entity(job).get::<ClaimedByWorker>(),
            Some(&ClaimedByWorker(worker))
        );
    }
}

#[test]
fn claimed_field_work_session_members_stay_claimed_when_worker_holds_tool_reservation() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    let worker;
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::new(
            world,
            SettlementId::new(60516),
            "Reserved Tool Session Fields",
        );
        settlement = fixture.settlement();
        worker = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    let primitive_spud = test_id("primitive_spud");
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, primitive_spud, 1);
    }
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Fallow,
    );

    run_jobs_update(&mut app);

    let claimed_session_jobs = field_jobs_for_step(&mut app, field, FieldWorkStep::Plowing);
    let [first_job, second_job] = claimed_session_jobs[..2] else {
        panic!("expected at least two plowing jobs for the test field");
    };
    let first_job = first_job.0;
    let second_job = second_job.0;

    claim_job(&mut app, first_job, worker);
    claim_job(&mut app, second_job, worker);
    insert_field_work_session_plan(&mut app, worker, [first_job, second_job], &[]);
    let _tool_reservation =
        spawn_tool_source_reservation(&mut app, settlement, worker, storage, primitive_spud, 1);

    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        let amount = inventory.amount(primitive_spud);
        inventory.remove(primitive_spud, amount);
    }

    run_jobs_update(&mut app);

    for job in [first_job, second_job] {
        assert_eq!(job_lifecycle(&app, job), JobLifecycle::Claimed);
        assert_eq!(
            app.world().entity(job).get::<ClaimedByWorker>(),
            Some(&ClaimedByWorker(worker))
        );
    }
}

#[test]
fn claimed_sowing_session_members_stop_claiming_when_seed_is_removed() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    let worker;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(6052), "Session Seed Fields");
        settlement = fixture.settlement();
        worker = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    let barley_grain = test_id("barley_grain");
    let mut targets = SettlementResourceTargets::default();
    targets.set_reserve_days(0);
    targets.set_birth_reserve_days(0);
    app.world_mut().entity_mut(settlement).insert(targets);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
        add_inventory_resource(&mut inventory, barley_grain, 2);
    }
    let field = spawn_barley_field(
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

    let sowing_jobs = field_jobs_for_step(&mut app, field, FieldWorkStep::Sowing);
    let [first_job, second_job] = sowing_jobs[..2] else {
        panic!("expected at least two sowing jobs for the test field");
    };
    let first_job = first_job.0;
    let second_job = second_job.0;
    claim_job(&mut app, first_job, worker);
    claim_job(&mut app, second_job, worker);
    insert_field_work_session_plan(&mut app, worker, [first_job, second_job], &[]);

    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        let amount = inventory.amount(barley_grain);
        inventory.remove(barley_grain, amount);
    }

    run_jobs_update(&mut app);

    let lifecycles = [
        job_lifecycle(&app, first_job),
        job_lifecycle(&app, second_job),
    ];
    assert_eq!(
        lifecycles
            .iter()
            .filter(|lifecycle| **lifecycle == JobLifecycle::Blocked)
            .count(),
        1
    );
    assert_eq!(
        lifecycles
            .iter()
            .filter(|lifecycle| **lifecycle == JobLifecycle::Cancelled)
            .count(),
        1
    );
    for job in [first_job, second_job] {
        assert!(app.world().entity(job).get::<ClaimedByWorker>().is_none());
    }
}

#[test]
fn claimed_sowing_session_members_stay_claimed_when_seed_reservations_cover_them() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    let worker;
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::new(
            world,
            SettlementId::new(6053),
            "Reserved Session Seed Fields",
        );
        settlement = fixture.settlement();
        worker = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    let barley_grain = test_id("barley_grain");
    let mut targets = SettlementResourceTargets::default();
    targets.set_reserve_days(0);
    targets.set_birth_reserve_days(0);
    app.world_mut().entity_mut(settlement).insert(targets);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
        add_inventory_resource(&mut inventory, barley_grain, 2);
    }
    let field = spawn_barley_field(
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

    let sowing_jobs = field_jobs_for_step(&mut app, field, FieldWorkStep::Sowing);
    let [first_job, second_job] = sowing_jobs[..2] else {
        panic!("expected at least two sowing jobs for the test field");
    };
    let first_job = first_job.0;
    let second_job = second_job.0;
    claim_job(&mut app, first_job, worker);
    claim_job(&mut app, second_job, worker);
    insert_field_work_session_plan(&mut app, worker, [first_job, second_job], &[]);
    let _first_reservation =
        spawn_seed_source_reservation(&mut app, settlement, worker, storage, barley_grain, 1);
    let _second_reservation =
        spawn_seed_source_reservation(&mut app, settlement, worker, storage, barley_grain, 1);

    run_jobs_update(&mut app);

    assert_eq!(job_lifecycle(&app, first_job), JobLifecycle::Claimed);
    assert_eq!(job_lifecycle(&app, second_job), JobLifecycle::Claimed);
    assert_eq!(
        app.world().entity(first_job).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(worker))
    );
    assert_eq!(
        app.world().entity(second_job).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(worker))
    );
    let preserved_jobs = field_jobs_for_step(&mut app, field, FieldWorkStep::Sowing)
        .into_iter()
        .map(|(entity, _)| entity)
        .collect::<Vec<_>>();
    assert_eq!(preserved_jobs, vec![first_job, second_job]);
}

#[test]
fn completed_session_member_survives_season_rollover_while_remaining_claim_cancels() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    let worker;
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::new(
            world,
            SettlementId::new(6054),
            "Completed Session Season Fields",
        );
        settlement = fixture.settlement();
        worker = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Autumn);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
    }
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Harvestable,
    );
    app.world_mut().entity_mut(field).insert(FieldHarvestState {
        expected_units: 18,
        harvested_units: 0,
    });

    run_jobs_update(&mut app);

    let harvest_jobs = field_jobs_for_step(&mut app, field, FieldWorkStep::Harvesting);
    let [completed_job, remaining_job] = harvest_jobs[..2] else {
        panic!("expected at least two harvest jobs for the test field");
    };
    let completed_job = completed_job.0;
    let remaining_job = remaining_job.0;
    app.world_mut()
        .entity_mut(completed_job)
        .insert(JobLifecycle::Completed);
    claim_job(&mut app, remaining_job, worker);
    insert_field_work_session_plan(
        &mut app,
        worker,
        [completed_job, remaining_job],
        &[completed_job],
    );

    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Winter);

    run_jobs_update(&mut app);

    assert_eq!(job_lifecycle(&app, completed_job), JobLifecycle::Completed);
    assert_eq!(job_lifecycle(&app, remaining_job), JobLifecycle::Cancelled);
    assert!(field_work_snapshot(&app, settlement).rows.is_empty());
}

#[test]
fn claimed_field_work_cancels_when_season_rollover_invalidates_step() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    let worker;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(606), "Season Stale Fields");
        settlement = fixture.settlement();
        worker = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Autumn);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
    }
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Harvestable,
    );
    app.world_mut().entity_mut(field).insert(FieldHarvestState {
        expected_units: 18,
        harvested_units: 0,
    });
    run_jobs_update(&mut app);
    let harvest = field_job_for_step(&mut app, field, FieldWorkStep::Harvesting);
    claim_job(&mut app, harvest, worker);

    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Winter);

    run_jobs_update(&mut app);

    assert_eq!(job_lifecycle(&app, harvest), JobLifecycle::Cancelled);
    assert!(field_work_snapshot(&app, settlement).rows.is_empty());
}

#[test]
fn claimed_field_work_cancels_when_field_is_removed() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    let worker;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(607), "Removed Fields");
        settlement = fixture.settlement();
        worker = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
    }
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Fallow,
    );
    run_jobs_update(&mut app);
    let plowing = field_job_for_step(&mut app, field, FieldWorkStep::Plowing);
    claim_job(&mut app, plowing, worker);

    app.world_mut().entity_mut(field).despawn();

    run_jobs_update(&mut app);

    assert_eq!(job_lifecycle(&app, plowing), JobLifecycle::Cancelled);
    assert!(field_work_snapshot(&app, settlement).rows.is_empty());
}

#[test]
fn changed_field_cell_cancels_only_that_cells_stale_job() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    let worker;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(6071), "Cell Stale Fields");
        settlement = fixture.settlement();
        worker = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
    }
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Fallow,
    );
    run_jobs_update(&mut app);

    let changed_cell = GridPosition::new(4, 0);
    let neighbor_cell = GridPosition::new(5, 0);
    let stale_job =
        field_job_for_step_and_cell(&mut app, field, FieldWorkStep::Plowing, changed_cell);
    let neighbor_job =
        field_job_for_step_and_cell(&mut app, field, FieldWorkStep::Plowing, neighbor_cell);
    claim_job(&mut app, stale_job, worker);

    {
        let mut field_cells = app.world_mut().get_mut::<FieldCellStates>(field).unwrap();
        *field_cells
            .get_mut(changed_cell)
            .unwrap()
            .lifecycle_stage_mut() = FieldLifecycleStage::Prepared;
    }

    run_jobs_update(&mut app);

    assert_eq!(job_lifecycle(&app, stale_job), JobLifecycle::Cancelled);
    assert_eq!(job_lifecycle(&app, neighbor_job), JobLifecycle::Open);
    assert!(
        field_work_rows_for_field(&app, settlement, field)
            .iter()
            .any(|row| {
                row.target_cell == changed_cell && row.next_step == Some(FieldWorkStep::Sowing)
            })
    );
    assert!(
        field_work_rows_for_field(&app, settlement, field)
            .iter()
            .any(|row| row.target_cell == neighbor_cell
                && row.next_step == Some(FieldWorkStep::Plowing))
    );
}

#[test]
fn missing_field_work_cell_payload_cancels_stale_job() {
    let mut app = ScheduledAppBuilder::new()
        .with_plugins((
            crate::gameplay::settlement::SettlementPlugin,
            EconomyPlugin,
            crate::gameplay::construction::ConstructionPlugin,
            crate::gameplay::crafting::CraftingPlugin,
            crate::gameplay::progression::ProgressionPlugin,
            JobsPlugin,
        ))
        .without_runtime_invariants()
        .build();

    let settlement;
    let storage;
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::new(
            world,
            SettlementId::new(6072),
            "Missing Field Cell Payload",
        );
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
    }
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Fallow,
    );
    run_jobs_update_without_invariants(&mut app);

    let plowing = field_job_for_step(&mut app, field, FieldWorkStep::Plowing);
    app.world_mut()
        .entity_mut(plowing)
        .remove::<FieldWorkCell>();
    app.world_mut()
        .resource_mut::<DirtySettlementJobFamilies>()
        .settlements_mut(JobsPlanningDirtyFamily::FieldWork)
        .insert(settlement);

    run_jobs_update_without_invariants(&mut app);

    assert_eq!(job_lifecycle(&app, plowing), JobLifecycle::Cancelled);
}

#[test]
fn route_blocked_field_work_reopens_when_navigation_changes() {
    let mut app = ScheduledAppBuilder::new()
        .with_plugins((
            crate::gameplay::settlement::SettlementPlugin,
            EconomyPlugin,
            crate::gameplay::construction::ConstructionPlugin,
            crate::gameplay::crafting::CraftingPlugin,
            crate::gameplay::progression::ProgressionPlugin,
            JobsPlugin,
        ))
        .with_navigation(
            NavigationGridBuilder::new(UVec2::new(8, 8), 1)
                .terrain_rect(GridRect::new(0, 0, 8, 8), TerrainRegistry::shared().water())
                .build(),
        )
        .build();

    let settlement;
    let storage;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(608), "Route Wake Fields");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
    }
    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 3),
            GridPosition::new(5, 3),
            GridPosition::new(4, 4),
            GridPosition::new(5, 4),
        ],
        FieldLifecycleStage::Fallow,
    );

    run_jobs_update(&mut app);

    let job = field_job_for_step(&mut app, field, FieldWorkStep::Plowing);
    let job_ref = app.world().entity(job);
    assert_eq!(job_lifecycle(&app, job), JobLifecycle::Blocked);
    assert_eq!(
        job_ref
            .get::<JobBlockedBy>()
            .copied()
            .map(JobBlockedBy::blocker),
        Some(JobBlocker::RouteUnavailable {
            source: JobEndpoint::Entity(field),
            destination: JobEndpoint::None,
        })
    );
    let wakeups = job_ref.get::<JobBlockerWakeups>().unwrap();
    assert!(wakeups.matches_navigation_change());
    assert!(wakeups.matches_entity_change(field));

    let map = {
        let mut query = app.world_mut().query_filtered::<Entity, With<WorldMap>>();
        query.single(app.world()).unwrap()
    };
    app.world_mut()
        .entity_mut(map)
        .insert(NavigationGridBuilder::new(UVec2::new(8, 8), 1).build());

    run_jobs_update(&mut app);

    assert_eq!(job_lifecycle(&app, job), JobLifecycle::Open);
    assert!(app.world().entity(job).get::<JobBlockedBy>().is_none());
}

#[test]
fn field_work_backstop_recreates_missing_live_jobs_without_snapshot_changes() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    let field;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(6081), "Missing Field Jobs");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
    }
    field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Fallow,
    );

    run_jobs_update(&mut app);

    for (job, _) in field_jobs_for_step(&mut app, field, FieldWorkStep::Plowing) {
        app.world_mut().despawn(job);
    }
    app.world_mut()
        .insert_resource(DirtySettlementJobFamilies::default());

    run_gathering_jobs_runtime(app.world_mut());

    let repaired_jobs = field_jobs_for_step(&mut app, field, FieldWorkStep::Plowing);
    assert_eq!(repaired_jobs.len(), 4);
    assert_eq!(
        repaired_jobs
            .into_iter()
            .filter(|(job, _)| job_lifecycle(&app, *job) == JobLifecycle::Open)
            .count(),
        4
    );
    assert!(
        app.world()
            .resource::<DirtySettlementJobFamilies>()
            .settlements(JobsPlanningDirtyFamily::FieldWork)
            .is_empty(),
        "the self-healing dirty mark should only live for the sync frame"
    );
    assert_eq!(field_work_snapshot(&app, settlement).rows.len(), 4);
}

#[test]
fn field_work_backstop_replaces_wrong_cell_jobs() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    let field;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(6082), "Wrong Cell Jobs");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
    }
    field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Fallow,
    );

    run_jobs_update(&mut app);

    let wrong_job = field_job_for_step_and_cell(
        &mut app,
        field,
        FieldWorkStep::Plowing,
        GridPosition::new(4, 0),
    );
    app.world_mut()
        .entity_mut(wrong_job)
        .insert(FieldWorkCell::new(GridPosition::new(9, 9)));
    app.world_mut()
        .insert_resource(DirtySettlementJobFamilies::default());

    run_gathering_jobs_runtime(app.world_mut());

    assert_eq!(job_lifecycle(&app, wrong_job), JobLifecycle::Cancelled);
    let repaired_jobs = field_jobs_for_step(&mut app, field, FieldWorkStep::Plowing);
    assert_eq!(
        repaired_jobs
            .iter()
            .filter(|(job, _)| !job_lifecycle(&app, *job).is_terminal())
            .count(),
        4
    );
    assert!(
        repaired_jobs
            .iter()
            .filter(|(job, _)| !job_lifecycle(&app, *job).is_terminal())
            .all(|(_, cell)| *cell != GridPosition::new(9, 9))
    );
    assert!(
        repaired_jobs
            .iter()
            .filter(|(job, _)| !job_lifecycle(&app, *job).is_terminal())
            .any(|(_, cell)| *cell == GridPosition::new(4, 0))
    );
}

#[test]
fn field_work_backstop_replaces_wrong_step_jobs() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    let field;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(60821), "Wrong Step Jobs");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
    }
    field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Fallow,
    );

    run_jobs_update(&mut app);

    let wrong_job = field_job_for_step_and_cell(
        &mut app,
        field,
        FieldWorkStep::Plowing,
        GridPosition::new(4, 0),
    );
    app.world_mut()
        .entity_mut(wrong_job)
        .insert(FieldWorkStep::Sowing);
    app.world_mut()
        .insert_resource(DirtySettlementJobFamilies::default());

    run_gathering_jobs_runtime(app.world_mut());

    assert_eq!(job_lifecycle(&app, wrong_job), JobLifecycle::Cancelled);
    let repaired_jobs = field_jobs_for_step(&mut app, field, FieldWorkStep::Plowing);
    assert_eq!(
        repaired_jobs
            .iter()
            .filter(|(job, _)| !job_lifecycle(&app, *job).is_terminal())
            .count(),
        4
    );
    assert!(
        repaired_jobs
            .iter()
            .filter(|(job, _)| !job_lifecycle(&app, *job).is_terminal())
            .any(|(_, cell)| *cell == GridPosition::new(4, 0))
    );
}

#[test]
fn field_work_backstop_ignores_completed_jobs_and_restores_missing_open_work() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    let field;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(6083), "Completed Field Jobs");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
    }
    field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Fallow,
    );

    run_jobs_update(&mut app);

    let completed_job = field_job_for_step_and_cell(
        &mut app,
        field,
        FieldWorkStep::Plowing,
        GridPosition::new(4, 0),
    );
    app.world_mut()
        .entity_mut(completed_job)
        .insert(JobLifecycle::Completed)
        .remove::<ClaimedByWorker>();
    app.world_mut()
        .insert_resource(DirtySettlementJobFamilies::default());

    run_gathering_jobs_runtime(app.world_mut());

    assert_eq!(
        field_jobs_for_step(&mut app, field, FieldWorkStep::Plowing)
            .into_iter()
            .filter(|(job, _)| !job_lifecycle(&app, *job).is_terminal())
            .count(),
        4
    );
}

#[test]
fn jobs_planning_refresh_marks_field_work_dirty_for_field_add_remove_and_stage_change() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(595), "Field Dirty");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Autumn);
    run_jobs_update(&mut app);
    app.world_mut()
        .insert_resource(DirtySettlementJobFamilies::default());

    let field = spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Harvested,
    );

    run_jobs_planning_snapshot_runtime(app.world_mut());

    assert_settlement_dirty_families(&app, settlement, &[JobsPlanningDirtyFamily::FieldWork]);
    assert!(field_work_snapshot(&app, settlement).rows.is_empty());
    app.world_mut()
        .insert_resource(DirtySettlementJobFamilies::default());

    *app.world_mut()
        .get_mut::<FieldLifecycleStage>(field)
        .unwrap() = FieldLifecycleStage::Harvestable;
    {
        let mut field_cells = app.world_mut().get_mut::<FieldCellStates>(field).unwrap();
        for cell in field_cells.iter_mut() {
            *cell.lifecycle_stage_mut() = FieldLifecycleStage::Harvestable;
            *cell.harvest_state_mut() = FieldHarvestState {
                expected_units: 6,
                harvested_units: 0,
            };
        }
    }

    run_jobs_planning_snapshot_runtime(app.world_mut());

    assert_settlement_dirty_families(&app, settlement, &[JobsPlanningDirtyFamily::FieldWork]);
    assert_eq!(field_work_snapshot(&app, settlement).rows.len(), 4);
    assert!(
        field_work_snapshot(&app, settlement)
            .rows
            .iter()
            .all(|row| row.next_step == Some(FieldWorkStep::Harvesting))
    );
    app.world_mut()
        .insert_resource(DirtySettlementJobFamilies::default());

    app.world_mut().entity_mut(field).despawn();

    run_jobs_planning_snapshot_runtime(app.world_mut());

    assert_settlement_dirty_families(&app, settlement, &[JobsPlanningDirtyFamily::FieldWork]);
    assert!(field_work_snapshot(&app, settlement).rows.is_empty());
}

#[test]
fn jobs_planning_refresh_marks_field_work_dirty_for_season_changes() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(596), "Season Field Dirty");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Summer);
    spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Harvestable,
    );
    run_jobs_update(&mut app);
    assert!(field_work_snapshot(&app, settlement).rows.is_empty());
    app.world_mut()
        .insert_resource(DirtySettlementJobFamilies::default());

    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Autumn);

    run_jobs_planning_snapshot_runtime(app.world_mut());

    assert_settlement_dirty_families(&app, settlement, &[JobsPlanningDirtyFamily::FieldWork]);
    assert_eq!(field_work_snapshot(&app, settlement).rows.len(), 4);
    assert!(
        field_work_snapshot(&app, settlement)
            .rows
            .iter()
            .all(|row| row.next_step == Some(FieldWorkStep::Harvesting))
    );
}

#[test]
fn jobs_planning_refresh_marks_field_work_dirty_for_seed_and_tool_stock_changes() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(597), "Field Stock Dirty");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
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
    app.world_mut()
        .insert_resource(DirtySettlementJobFamilies::default());

    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("primitive_spud"), 1);
    }
    crate::gameplay::economy::test_support::run_storage_summary_runtime(app.world_mut());
    run_jobs_planning_snapshot_runtime(app.world_mut());

    assert_settlement_dirty_families(
        &app,
        settlement,
        &[
            JobsPlanningDirtyFamily::Harvest,
            JobsPlanningDirtyFamily::Hunt,
            JobsPlanningDirtyFamily::FieldWork,
        ],
    );
    assert_eq!(
        field_work_snapshot(&app, settlement).rows[0].required_tool_public_amount,
        Some(1)
    );
    app.world_mut()
        .insert_resource(DirtySettlementJobFamilies::default());

    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("barley_grain"), 6);
    }
    crate::gameplay::economy::test_support::run_storage_summary_runtime(app.world_mut());
    run_jobs_planning_snapshot_runtime(app.world_mut());

    assert_settlement_dirty_families(
        &app,
        settlement,
        &[
            JobsPlanningDirtyFamily::Harvest,
            JobsPlanningDirtyFamily::Hunt,
            JobsPlanningDirtyFamily::FieldWork,
            JobsPlanningDirtyFamily::RecipeExecution,
        ],
    );
    assert_eq!(
        field_work_snapshot(&app, settlement).rows[0].seed_public_amount,
        6
    );
    app.world_mut()
        .insert_resource(DirtySettlementJobFamilies::default());

    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("stone"), 3);
    }
    crate::gameplay::economy::test_support::run_storage_summary_runtime(app.world_mut());
    run_jobs_planning_snapshot_runtime(app.world_mut());

    assert_settlement_dirty_families(
        &app,
        settlement,
        &[
            JobsPlanningDirtyFamily::Harvest,
            JobsPlanningDirtyFamily::Hunt,
        ],
    );
}

#[test]
fn jobs_planning_refresh_skips_noop_field_snapshot_dirty_marks() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(598), "Field Noop");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Fallow,
    );
    run_jobs_update(&mut app);
    let baseline_snapshot = app
        .world()
        .resource::<JobsPlanningSnapshot>()
        .settlements
        .get(&settlement)
        .unwrap()
        .clone();

    app.world_mut()
        .insert_resource(DirtySettlementJobFamilies::default());
    let collector = PerformanceCollector::default();
    install_jobs_perf_collection(&mut app, &collector);
    app.world_mut()
        .resource_mut::<SettlementSimulationDirtyFlags>()
        .mark(
            settlement,
            SettlementSimulationDirtyReason::JobsPlanningInputs,
        );

    run_jobs_planning_snapshot_runtime(app.world_mut());

    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    assert_eq!(
        snapshot.settlements.get(&settlement),
        Some(&baseline_snapshot)
    );
    let dirty_jobs = app.world().resource::<DirtySettlementJobFamilies>();
    assert!(
        JobsPlanningDirtyFamily::iter().all(|family| dirty_jobs.settlements(family).is_empty())
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "skipped_dirty_settlements_total"
        ),
        1
    );
}

#[test]
fn jobs_planning_refresh_repairs_corrupted_field_work_snapshot_before_noop_skip() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(5981), "Field Guardrail");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
    }
    *app.world_mut().resource_mut::<WorldSeasonState>() = WorldSeasonState::new(Season::Spring);
    spawn_barley_field(
        &mut app,
        settlement,
        [
            GridPosition::new(4, 0),
            GridPosition::new(5, 0),
            GridPosition::new(4, 1),
            GridPosition::new(5, 1),
        ],
        FieldLifecycleStage::Fallow,
    );
    run_jobs_update(&mut app);
    let baseline_snapshot = app
        .world()
        .resource::<JobsPlanningSnapshot>()
        .settlements
        .get(&settlement)
        .unwrap()
        .clone();

    {
        let mut planning = app.world_mut().resource_mut::<JobsPlanningSnapshot>();
        let snapshot = planning.settlements.get_mut(&settlement).unwrap();
        snapshot.field_work.source_cell_count = 99;
        snapshot.field_work.rows.reverse();
    }

    app.world_mut()
        .insert_resource(DirtySettlementJobFamilies::default());
    let collector = PerformanceCollector::default();
    install_jobs_perf_collection(&mut app, &collector);
    app.world_mut()
        .resource_mut::<SettlementSimulationDirtyFlags>()
        .mark(
            settlement,
            SettlementSimulationDirtyReason::JobsPlanningInputs,
        );

    run_jobs_planning_snapshot_runtime(app.world_mut());

    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    assert_eq!(
        snapshot.settlements.get(&settlement),
        Some(&baseline_snapshot)
    );
    let dirty_jobs = app.world().resource::<DirtySettlementJobFamilies>();
    assert_eq!(
        dirty_jobs.settlements(JobsPlanningDirtyFamily::FieldWork),
        &BTreeSet::from([settlement])
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "skipped_dirty_settlements_total"
        ),
        0
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "field_work_snapshot_repairs_total"
        ),
        1
    );
}

#[test]
fn jobs_planning_cache_refresh_counts_only_dirty_settlement_rows() {
    let mut app = crafting_jobs_test_app();

    let alpha;
    let beta;
    {
        let world = app.world_mut();
        let mut alpha_fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(401), "Alpha Cache");
        alpha = alpha_fixture.settlement();
        let _ = alpha_fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = alpha_fixture.public_storage(GridPosition::new(1, 0), 80);
        let _ = alpha_fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("crafters_hut"),
            GridPosition::new(2, 0),
        );
        let _ = alpha_fixture.construction_site(
            crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
            GridPosition::new(3, 0),
        );

        let mut beta_fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(402), "Beta Cache");
        beta = beta_fixture.settlement();
        let _ = beta_fixture.citizen("Basil", GridPosition::new(0, 2));
        let _ = beta_fixture.citizen("Cinder", GridPosition::new(1, 2));
        let _ = beta_fixture.citizen("Dune", GridPosition::new(2, 2));
        let _ = beta_fixture.public_storage(GridPosition::new(3, 2), 80);
        let _ = beta_fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
            GridPosition::new(4, 2),
        );
        let _ = beta_fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("crafters_hut"),
            GridPosition::new(5, 2),
        );
        let _ = beta_fixture.construction_site(
            crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
            GridPosition::new(6, 2),
        );
        let _ = beta_fixture.construction_site(
            crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
            GridPosition::new(7, 2),
        );
    }

    run_jobs_update(&mut app);
    let sticks = test_id("sticks");
    let beta_targets_before = app
        .world()
        .resource::<JobsPlanningSnapshot>()
        .settlements
        .get(&beta)
        .unwrap()
        .resource_targets
        .get(sticks);

    let collector = PerformanceCollector::default();
    install_jobs_perf_collection(&mut app, &collector);

    {
        let mut settlement_entity = app.world_mut().entity_mut(alpha);
        let mut targets = settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap();
        targets.set(sticks, 21);
    }

    run_jobs_planning_snapshot_runtime(app.world_mut());

    assert_eq!(
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "settlement_rows_total"),
        1
    );
    assert_eq!(
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "citizen_rows_total"),
        1
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "public_storage_settlement_rows_total"
        ),
        1
    );
    assert_eq!(
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "workstation_rows_total"),
        1
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "construction_site_rows_total"
        ),
        1
    );
    assert_eq!(
        app.world()
            .resource::<JobsPlanningSnapshot>()
            .settlements
            .get(&beta)
            .unwrap()
            .resource_targets
            .get(sticks),
        beta_targets_before
    );
}

#[test]
fn jobs_planning_refresh_skips_noop_snapshot_rebuilds_and_fanout() {
    let (mut app, settlement, _storage) = public_storage_haul_test_app();
    run_jobs_update(&mut app);
    let baseline_snapshot = app
        .world()
        .resource::<JobsPlanningSnapshot>()
        .settlements
        .get(&settlement)
        .unwrap()
        .clone();

    let collector = PerformanceCollector::default();
    install_jobs_perf_collection(&mut app, &collector);

    app.world_mut()
        .resource_mut::<SettlementSimulationDirtyFlags>()
        .mark(
            settlement,
            SettlementSimulationDirtyReason::JobsPlanningInputs,
        );

    run_jobs_planning_snapshot_runtime(app.world_mut());

    let dirty = app.world().resource::<SettlementSimulationDirtyFlags>();
    assert!(!dirty.is_dirty(
        settlement,
        SettlementSimulationDirtyReason::JobsPlanningInputs,
    ));

    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    assert_eq!(
        snapshot.settlements.get(&settlement),
        Some(&baseline_snapshot)
    );

    let dirty_jobs = app.world().resource::<DirtySettlementJobFamilies>();
    assert!(
        JobsPlanningDirtyFamily::iter().all(|family| dirty_jobs.settlements(family).is_empty())
    );
    assert!(prepared_jobs_planning_dirty_settlements(&app).is_empty());

    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "skipped_dirty_settlements_total"
        ),
        1
    );
    assert_eq!(
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "refresh_runs"),
        0
    );
    assert_eq!(
        jobs_metric_timing_count(&collector, "JobsPlanningSnapshot", "collect_inputs"),
        0
    );
    assert_eq!(
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "noop_settlements_total"),
        0
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "rebuilt_settlements_total"
        ),
        0
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "removed_settlements_total"
        ),
        0
    );
}

#[test]
fn jobs_planning_snapshot_skips_irrelevant_settlement_member_bookkeeping_noops() {
    let (mut app, settlement, _storage) = public_storage_haul_test_app();
    run_jobs_update(&mut app);
    let baseline_snapshot = app
        .world()
        .resource::<JobsPlanningSnapshot>()
        .settlements
        .get(&settlement)
        .unwrap()
        .clone();

    let collector = PerformanceCollector::default();
    install_jobs_perf_collection(&mut app, &collector);

    app.world_mut().spawn((
        Name::new("Bookkeeping Only"),
        BelongsToSettlement(settlement),
    ));

    run_jobs_planning_snapshot_runtime(app.world_mut());

    let dirty = app.world().resource::<SettlementSimulationDirtyFlags>();
    assert!(!dirty.is_dirty(
        settlement,
        SettlementSimulationDirtyReason::JobsPlanningInputs,
    ));

    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    assert_eq!(
        snapshot.settlements.get(&settlement),
        Some(&baseline_snapshot)
    );

    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "skipped_dirty_settlements_total"
        ),
        0
    );
    assert_eq!(
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "refresh_runs"),
        0
    );
    assert_eq!(
        jobs_metric_timing_count(&collector, "JobsPlanningSnapshot", "collect_inputs"),
        0
    );
    assert_eq!(
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "noop_settlements_total"),
        0
    );
}

#[test]
fn jobs_planning_refresh_skips_revision_stable_citizen_capability_noops() {
    let mut app = jobs_test_app();

    let settlement;
    let citizen;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(407), "Citizen Noop");
        settlement = fixture.settlement();
        citizen = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
    }

    run_jobs_update(&mut app);
    app.world_mut()
        .insert_resource(DirtySettlementJobFamilies::default());
    let baseline_snapshot = app
        .world()
        .resource::<JobsPlanningSnapshot>()
        .settlements
        .get(&settlement)
        .unwrap()
        .clone();
    let baseline_revisions = jobs_planning_cache_entry(&app, settlement).fragment_revisions;

    let collector = PerformanceCollector::default();
    install_jobs_perf_collection(&mut app, &collector);

    {
        let mut citizen_entity = app.world_mut().entity_mut(citizen);
        let mut capabilities = citizen_entity.get_mut::<CitizenCapabilities>().unwrap();
        capabilities.can_build = false;
    }

    run_jobs_planning_snapshot_runtime(app.world_mut());

    let dirty = app.world().resource::<SettlementSimulationDirtyFlags>();
    assert!(!dirty.is_dirty(
        settlement,
        SettlementSimulationDirtyReason::JobsPlanningInputs,
    ));

    let cache_entry = jobs_planning_cache_entry(&app, settlement);
    assert_eq!(cache_entry.fragment_revisions, baseline_revisions);

    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    assert_eq!(
        snapshot.settlements.get(&settlement),
        Some(&baseline_snapshot)
    );

    let dirty_jobs = app.world().resource::<DirtySettlementJobFamilies>();
    assert!(
        JobsPlanningDirtyFamily::iter().all(|family| dirty_jobs.settlements(family).is_empty())
    );

    assert_eq!(
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "refresh_runs"),
        1
    );
    assert_eq!(
        jobs_metric_timing_count(&collector, "JobsPlanningSnapshot", "collect_inputs"),
        1
    );
    assert_eq!(
        jobs_metric_timing_count(&collector, "JobsPlanningSnapshot", "build_settlement_entry"),
        0
    );
    assert_eq!(
        jobs_metric_timing_count(
            &collector,
            "JobsPlanningSnapshot",
            "apply_snapshot_bookkeeping"
        ),
        0
    );
    assert_eq!(
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "noop_settlements_total"),
        1
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "rebuilt_settlements_total"
        ),
        0
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "skipped_dirty_settlements_total"
        ),
        0
    );
}

#[test]
fn jobs_planning_input_cache_refreshes_citizen_and_workforce_changes() {
    let mut app = jobs_test_app();

    let settlement;
    let citizen;
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::new(world, SettlementId::new(403), "Citizen");
        settlement = fixture.settlement();
        citizen = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
    }

    run_jobs_update(&mut app);
    app.world_mut().despawn(citizen);

    run_jobs_planning_snapshot_runtime(app.world_mut());

    let cache_entry = jobs_planning_cache_entry(&app, settlement);
    assert!(cache_entry.citizens.is_empty());
    assert_eq!(cache_entry.workforce.living_population, 0);
    assert_eq!(cache_entry.workforce.living_workers, 0);
    assert!(prepared_jobs_planning_dirty_settlements(&app).is_empty());

    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    let settlement_snapshot = snapshot.settlements.get(&settlement).unwrap();
    assert_eq!(settlement_snapshot.living_population, 0);
    assert_eq!(settlement_snapshot.living_workers, 0);
}

#[test]
fn jobs_planning_input_cache_refreshes_citizen_inventory_changes() {
    let mut app = jobs_test_app();

    let settlement;
    let citizen;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(404), "Citizen Inventory");
        settlement = fixture.settlement();
        citizen = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
    }

    run_jobs_update(&mut app);

    let sticks = test_id("sticks");
    {
        let mut citizen_entity = app.world_mut().entity_mut(citizen);
        citizen_entity.insert(Inventory::default());
        let mut inventory = citizen_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, sticks, 5);
    }

    run_jobs_planning_snapshot_runtime(app.world_mut());

    let cache_entry = jobs_planning_cache_entry(&app, settlement);
    let cached_citizen = cache_entry
        .citizens
        .iter()
        .find(|row| row.citizen == citizen)
        .unwrap();
    assert_eq!(cached_citizen.inventory.as_ref().unwrap().amount(sticks), 5);
}

#[test]
fn jobs_planning_refresh_scopes_living_worker_revision_changes_to_hunt_and_processing() {
    let mut app = jobs_test_app();

    let settlement;
    let citizen;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(408), "Worker Revision");
        settlement = fixture.settlement();
        citizen = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
    }

    run_jobs_update(&mut app);
    app.world_mut()
        .insert_resource(DirtySettlementJobFamilies::default());
    let baseline_revisions = jobs_planning_cache_entry(&app, settlement).fragment_revisions;

    let collector = PerformanceCollector::default();
    install_jobs_perf_collection(&mut app, &collector);

    {
        let mut citizen_entity = app.world_mut().entity_mut(citizen);
        let mut capabilities = citizen_entity.get_mut::<CitizenCapabilities>().unwrap();
        capabilities.can_claim_jobs = false;
    }

    run_jobs_planning_snapshot_runtime(app.world_mut());

    let cache_entry = jobs_planning_cache_entry(&app, settlement);
    // Only the workforce fragment should have advanced; all others must be stable.
    assert!(cache_entry.fragment_revisions.workforce > baseline_revisions.workforce);
    assert_eq!(
        cache_entry.fragment_revisions.tuning,
        baseline_revisions.tuning
    );
    assert_eq!(
        cache_entry.fragment_revisions.public_storage,
        baseline_revisions.public_storage
    );
    assert_eq!(
        cache_entry.fragment_revisions.construction,
        baseline_revisions.construction
    );
    assert_eq!(
        cache_entry.fragment_revisions.workstation,
        baseline_revisions.workstation
    );

    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    assert_eq!(
        snapshot
            .settlements
            .get(&settlement)
            .unwrap()
            .living_workers,
        0
    );

    let dirty_jobs = app.world().resource::<DirtySettlementJobFamilies>();
    let expected_dirty = BTreeSet::from([settlement]);
    assert!(
        dirty_jobs
            .settlements(JobsPlanningDirtyFamily::Harvest)
            .is_empty()
    );
    assert_eq!(
        dirty_jobs.settlements(JobsPlanningDirtyFamily::Hunt),
        &expected_dirty
    );
    assert!(
        dirty_jobs
            .settlements(JobsPlanningDirtyFamily::PublicStorageHaul)
            .is_empty()
    );
    assert!(
        dirty_jobs
            .settlements(JobsPlanningDirtyFamily::ConstructionSupply)
            .is_empty()
    );
    assert!(
        dirty_jobs
            .settlements(JobsPlanningDirtyFamily::ConstructionWork)
            .is_empty()
    );
    assert!(
        dirty_jobs
            .settlements(JobsPlanningDirtyFamily::WorkstationInput)
            .is_empty()
    );
    assert_eq!(
        dirty_jobs.settlements(JobsPlanningDirtyFamily::RecipeExecution),
        &expected_dirty
    );
    assert!(
        dirty_jobs
            .settlements(JobsPlanningDirtyFamily::WorkstationOutput)
            .is_empty()
    );

    assert_eq!(
        jobs_metric_timing_count(&collector, "JobsPlanningSnapshot", "build_settlement_entry"),
        1
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "rebuilt_settlements_total"
        ),
        1
    );
    assert_eq!(
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "noop_settlements_total"),
        0
    );
}

#[test]
fn jobs_planning_input_cache_refreshes_public_storage_presence() {
    let (mut app, settlement, storage) = public_storage_haul_test_app();
    run_jobs_update(&mut app);
    app.world_mut()
        .insert_resource(DirtySettlementJobFamilies::default());

    app.world_mut().despawn(storage);

    crate::gameplay::economy::test_support::run_storage_summary_runtime(app.world_mut());
    run_jobs_planning_snapshot_runtime(app.world_mut());

    let cache_entry = jobs_planning_cache_entry(&app, settlement);
    assert!(!cache_entry.public_storage.has_public_storage);
    assert!(cache_entry.public_storage.public_amounts.is_empty());

    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    let settlement_snapshot = snapshot.settlements.get(&settlement).unwrap();
    assert!(!settlement_snapshot.has_public_storage);
    assert!(settlement_snapshot.public_amounts.is_empty());
    assert_settlement_dirty_families(
        &app,
        settlement,
        &[
            JobsPlanningDirtyFamily::Harvest,
            JobsPlanningDirtyFamily::Hunt,
            JobsPlanningDirtyFamily::PublicStorageHaul,
            JobsPlanningDirtyFamily::RecipeExecution,
        ],
    );
}

#[test]
fn jobs_planning_public_available_capacity_ignores_capacityless_public_stashes() {
    let mut app = jobs_test_app();
    let settlement;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(411), "Capacity Snapshot");
        settlement = fixture.settlement();

        let mut capacityless_inventory = Inventory::default();
        add_inventory_resource(&mut capacityless_inventory, test_id("wood_logs"), 99);
        fixture.stash(
            GridPosition::new(0, 0),
            capacityless_inventory,
            StorageAccess::Public,
            None,
        );

        let real_storage = fixture.public_storage(GridPosition::new(1, 0), 16);
        drop(fixture);

        let mut real_storage_entity = world.entity_mut(real_storage);
        let mut inventory = real_storage_entity
            .get_mut::<Inventory>()
            .expect("real public storage should expose inventory");
        add_inventory_resource(&mut inventory, test_id("sticks"), 4);
    }

    run_jobs_update(&mut app);

    let cache_entry = jobs_planning_cache_entry(&app, settlement);
    assert!(cache_entry.public_storage.has_public_storage);
    assert_eq!(cache_entry.public_storage.public_available_capacity, 12);

    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    let settlement_snapshot = snapshot.settlements.get(&settlement).unwrap();
    assert!(settlement_snapshot.has_public_storage);
    assert_eq!(settlement_snapshot.public_available_capacity, 12);
}

#[test]
fn jobs_planning_snapshot_adds_new_settlement_after_bootstrap() {
    let mut app = jobs_test_app();

    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::new(world, SettlementId::new(405), "Initial");
        let _ = fixture.settlement();
        let _ = fixture.public_storage(GridPosition::new(0, 0), 80);
    }

    run_jobs_update(&mut app);

    let new_settlement;
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::new(world, SettlementId::new(406), "New");
        new_settlement = fixture.settlement();
        let _ = fixture.citizen("Basil", GridPosition::new(2, 0));
        let _ = fixture.public_storage(GridPosition::new(3, 0), 80);
    }

    run_jobs_update(&mut app);

    let cache_entry = jobs_planning_cache_entry(&app, new_settlement);
    assert_eq!(cache_entry.workforce.living_population, 1);
    assert!(cache_entry.public_storage.has_public_storage);

    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    let settlement_snapshot = snapshot.settlements.get(&new_settlement).unwrap();
    assert_eq!(settlement_snapshot.living_population, 1);
    assert!(settlement_snapshot.has_public_storage);
}

#[test]
fn jobs_planning_input_cache_refreshes_workstation_buffer_state() {
    let (mut app, settlement, _stash, _campfire, crafters_hut) = workstation_job_test_app();
    let sticks = test_id("sticks");
    let buffer_entities = app
        .world()
        .entity(crafters_hut)
        .get::<WorkstationBufferEntities>()
        .copied()
        .unwrap();

    {
        let mut station_stock = app.world_mut().entity_mut(buffer_entities.input());
        let mut inventory = station_stock.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, sticks, 7);
    }

    run_jobs_planning_snapshot_runtime(app.world_mut());

    let cache_entry = jobs_planning_cache_entry(&app, settlement);
    let cached_workstation = cache_entry
        .workstations
        .iter()
        .find(|workstation| workstation.workstation == crafters_hut)
        .unwrap();
    assert_eq!(cached_workstation.buffers.input().amount(sticks), 7);

    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    let snapshot_workstation = snapshot
        .settlements
        .get(&settlement)
        .unwrap()
        .workstation
        .sorted_workstations
        .iter()
        .find(|workstation| workstation.workstation == crafters_hut)
        .unwrap();
    assert_eq!(snapshot_workstation.buffers.input().amount(sticks), 7);
}

#[test]
fn jobs_planning_input_cache_refreshes_workbench_state() {
    let (mut app, settlement, _stash, _campfire, crafters_hut) = workstation_job_test_app();
    let sticks = test_id("sticks");
    let workbench = app
        .world()
        .entity(crafters_hut)
        .get::<WorkstationWorkbenchEntities>()
        .unwrap()
        .as_slice()[0];

    {
        let mut workbench_entity = app.world_mut().entity_mut(workbench);
        let mut inventory = workbench_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, sticks, 2);
        workbench_entity.insert((
            WorkstationWorkbenchLifecycle::Ready,
            WorkstationWorkbenchAssignment {
                recipe: CRAFT_WOODEN_HARPOON,
            },
        ));
    }

    run_jobs_planning_snapshot_runtime(app.world_mut());

    let cache_entry = jobs_planning_cache_entry(&app, settlement);
    let cached_workstation = cache_entry
        .workstations
        .iter()
        .find(|workstation| workstation.workstation == crafters_hut)
        .unwrap();
    assert_eq!(cached_workstation.workbenches.len(), 1);
    assert_eq!(cached_workstation.workbenches[0].slot, 0);
    assert_eq!(
        cached_workstation.workbenches[0].lifecycle,
        WorkstationWorkbenchLifecycle::Ready
    );
    assert_eq!(
        cached_workstation.workbenches[0].assignment,
        Some(WorkstationWorkbenchAssignment {
            recipe: CRAFT_WOODEN_HARPOON,
        })
    );
    assert_eq!(
        cached_workstation.workbenches[0].inventory.amount(sticks),
        2
    );

    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    let snapshot_workstation = snapshot
        .settlements
        .get(&settlement)
        .unwrap()
        .workstation
        .sorted_workstations
        .iter()
        .find(|workstation| workstation.workstation == crafters_hut)
        .unwrap();
    assert_eq!(snapshot_workstation.workbenches.len(), 1);
    assert_eq!(snapshot_workstation.workbenches[0].slot, 0);
    assert_eq!(
        snapshot_workstation.workbenches[0].lifecycle,
        WorkstationWorkbenchLifecycle::Ready
    );
    assert_eq!(
        snapshot_workstation.workbenches[0].assignment,
        Some(WorkstationWorkbenchAssignment {
            recipe: CRAFT_WOODEN_HARPOON,
        })
    );
    assert_eq!(
        snapshot_workstation.workbenches[0].inventory.amount(sticks),
        2
    );
}

#[test]
fn jobs_planning_refresh_applies_workstation_buffer_diffs_in_place() {
    let (mut app, settlement, _stash, _campfire, crafters_hut) = workstation_job_test_app();
    let sticks = test_id("sticks");
    let buffer_entities = app
        .world()
        .entity(crafters_hut)
        .get::<WorkstationBufferEntities>()
        .copied()
        .unwrap();
    let cache_rows_before = jobs_planning_cache_workstation_rows_ptr(&app, settlement);
    let snapshot_rows_before = jobs_planning_snapshot_workstation_rows_ptr(&app, settlement);

    let collector = PerformanceCollector::default();
    install_jobs_perf_collection(&mut app, &collector);

    {
        let mut station_stock = app.world_mut().entity_mut(buffer_entities.input());
        let mut inventory = station_stock.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, sticks, 3);
    }

    run_jobs_planning_snapshot_runtime(app.world_mut());

    assert_eq!(
        jobs_planning_cache_workstation_rows_ptr(&app, settlement),
        cache_rows_before
    );
    assert_eq!(
        jobs_planning_snapshot_workstation_rows_ptr(&app, settlement),
        snapshot_rows_before
    );
    assert!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "cache_in_place_updates_total"
        ) >= 1
    );
    assert!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "snapshot_in_place_updates_total"
        ) >= 1
    );
    assert!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "cache_workstation_rows_updated_total"
        ) >= 1
    );
    assert!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "snapshot_workstation_rows_updated_total"
        ) >= 1
    );

    let cache_entry = jobs_planning_cache_entry(&app, settlement);
    let cached_workstation = cache_entry
        .workstations
        .iter()
        .find(|workstation| workstation.workstation == crafters_hut)
        .unwrap();
    assert_eq!(cached_workstation.buffers.input().amount(sticks), 3);

    let snapshot_workstation = app
        .world()
        .resource::<JobsPlanningSnapshot>()
        .settlements
        .get(&settlement)
        .unwrap()
        .workstation
        .sorted_workstations
        .iter()
        .find(|workstation| workstation.workstation == crafters_hut)
        .unwrap();
    assert_eq!(snapshot_workstation.buffers.input().amount(sticks), 3);
}

#[test]
fn jobs_planning_refresh_sorts_and_applies_workbench_diffs_in_place() {
    let (mut app, settlement, _stash, _campfire, crafters_hut) = workstation_job_test_app();
    let sticks = test_id("sticks");
    let stone = test_id("stone");

    {
        let world = app.world_mut();
        let mut capacity = *world
            .entity(crafters_hut)
            .get::<WorkstationCapacity>()
            .unwrap();
        capacity.workbench_slots = 2;
        world.entity_mut(crafters_hut).insert(capacity);
    }
    run_update_step(&mut app);

    let workbench_entities = app
        .world()
        .entity(crafters_hut)
        .get::<WorkstationWorkbenchEntities>()
        .cloned()
        .unwrap();
    assert_eq!(workbench_entities.len(), 2);
    let slot_zero = workbench_entities.as_slice()[0];
    let slot_one = workbench_entities.as_slice()[1];

    let cache_rows_before = jobs_planning_cache_workstation_rows_ptr(&app, settlement);
    let snapshot_rows_before = jobs_planning_snapshot_workstation_rows_ptr(&app, settlement);
    let collector = PerformanceCollector::default();
    install_jobs_perf_collection(&mut app, &collector);

    {
        let mut workbench_zero = app.world_mut().entity_mut(slot_zero);
        let mut inventory = workbench_zero.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, sticks, 1);
    }
    {
        let mut workbench_one = app.world_mut().entity_mut(slot_one);
        let mut inventory = workbench_one.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, stone, 1);
        workbench_one.insert((
            WorkstationWorkbenchLifecycle::Ready,
            WorkstationWorkbenchAssignment {
                recipe: CRAFT_WOODEN_HARPOON,
            },
        ));
    }

    run_jobs_planning_snapshot_runtime(app.world_mut());

    assert_eq!(
        jobs_planning_cache_workstation_rows_ptr(&app, settlement),
        cache_rows_before
    );
    assert_eq!(
        jobs_planning_snapshot_workstation_rows_ptr(&app, settlement),
        snapshot_rows_before
    );
    assert!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "cache_workstation_rows_updated_total"
        ) >= 1
    );
    assert!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "snapshot_workstation_rows_updated_total"
        ) >= 1
    );

    let cache_entry = jobs_planning_cache_entry(&app, settlement);
    let cached_workstation = cache_entry
        .workstations
        .iter()
        .find(|workstation| workstation.workstation == crafters_hut)
        .unwrap();
    assert_eq!(
        cached_workstation
            .workbenches
            .iter()
            .map(|workbench| workbench.slot)
            .collect::<Vec<_>>(),
        vec![0, 1]
    );
    assert_eq!(
        cached_workstation.workbenches[0].inventory.amount(sticks),
        1
    );
    assert_eq!(cached_workstation.workbenches[1].inventory.amount(stone), 1);
    assert_eq!(
        cached_workstation.workbenches[1].assignment,
        Some(WorkstationWorkbenchAssignment {
            recipe: CRAFT_WOODEN_HARPOON,
        })
    );

    let snapshot_workstation = app
        .world()
        .resource::<JobsPlanningSnapshot>()
        .settlements
        .get(&settlement)
        .unwrap()
        .workstation
        .sorted_workstations
        .iter()
        .find(|workstation| workstation.workstation == crafters_hut)
        .unwrap();
    assert_eq!(
        snapshot_workstation
            .workbenches
            .iter()
            .map(|workbench| workbench.slot)
            .collect::<Vec<_>>(),
        vec![0, 1]
    );
    assert_eq!(
        snapshot_workstation.workbenches[0].inventory.amount(sticks),
        1
    );
    assert_eq!(
        snapshot_workstation.workbenches[1].inventory.amount(stone),
        1
    );
    assert_eq!(
        snapshot_workstation.workbenches[1].assignment,
        Some(WorkstationWorkbenchAssignment {
            recipe: CRAFT_WOODEN_HARPOON,
        })
    );
}

#[test]
fn jobs_planning_refresh_applies_construction_diffs_in_place() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let site;
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::new(world, SettlementId::new(901), "Build");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
        site = fixture.construction_site(
            crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
            GridPosition::new(2, 0),
        );
    }

    run_jobs_update(&mut app);

    let outstanding_before = jobs_planning_cache_entry(&app, settlement)
        .construction
        .outstanding_construction;
    let (tracked_site, tracked_resource, tracked_amount) = outstanding_before
        .iter()
        .copied()
        .find(|(row_site, _, _)| *row_site == site)
        .unwrap();
    assert_eq!(tracked_site, site);

    let cache_sites_before = jobs_planning_cache_construction_sites_ptr(&app, settlement);
    let cache_outstanding_before =
        jobs_planning_cache_outstanding_construction_ptr(&app, settlement);
    let snapshot_sites_before = jobs_planning_snapshot_construction_sites_ptr(&app, settlement);
    let snapshot_outstanding_before =
        jobs_planning_snapshot_outstanding_construction_ptr(&app, settlement);

    let collector = PerformanceCollector::default();
    install_jobs_perf_collection(&mut app, &collector);

    {
        let mut site_entity = app.world_mut().entity_mut(site);
        let mut inventory = site_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, tracked_resource, 1);
    }

    run_jobs_planning_snapshot_runtime(app.world_mut());

    assert_eq!(
        jobs_planning_cache_construction_sites_ptr(&app, settlement),
        cache_sites_before
    );
    assert_eq!(
        jobs_planning_cache_outstanding_construction_ptr(&app, settlement),
        cache_outstanding_before
    );
    assert_eq!(
        jobs_planning_snapshot_construction_sites_ptr(&app, settlement),
        snapshot_sites_before
    );
    assert_eq!(
        jobs_planning_snapshot_outstanding_construction_ptr(&app, settlement),
        snapshot_outstanding_before
    );
    assert!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "cache_in_place_updates_total"
        ) >= 1
    );
    assert!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "snapshot_in_place_updates_total"
        ) >= 1
    );
    assert!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "cache_construction_site_rows_updated_total"
        ) >= 1
    );
    assert!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "cache_outstanding_construction_rows_updated_total"
        ) >= 1
    );
    assert!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "snapshot_construction_site_rows_updated_total"
        ) >= 1
    );
    assert!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "snapshot_outstanding_construction_rows_updated_total"
        ) >= 1
    );

    let cache_entry = jobs_planning_cache_entry(&app, settlement);
    let cached_site = cache_entry
        .construction
        .construction_sites
        .iter()
        .find(|construction_site| construction_site.site == site)
        .unwrap();
    assert_eq!(cached_site.inventory.amount(tracked_resource), 1);
    let cached_amount = cache_entry
        .construction
        .outstanding_construction
        .iter()
        .find(|(row_site, resource, _)| *row_site == site && *resource == tracked_resource)
        .map(|(_, _, amount)| *amount)
        .unwrap();
    assert!(cached_amount < tracked_amount);

    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    let snapshot_site = snapshot
        .settlements
        .get(&settlement)
        .unwrap()
        .construction_sites
        .iter()
        .find(|construction_site| construction_site.site == site)
        .unwrap();
    assert_eq!(snapshot_site.inventory.amount(tracked_resource), 1);
    let snapshot_amount = snapshot
        .settlements
        .get(&settlement)
        .unwrap()
        .outstanding_construction
        .iter()
        .find(|(row_site, resource, _)| *row_site == site && *resource == tracked_resource)
        .map(|(_, _, amount)| *amount)
        .unwrap();
    assert!(snapshot_amount < tracked_amount);
}

#[test]
fn jobs_planning_snapshot_delta_scopes_public_amount_changes_to_storage_and_hunt_families() {
    let before = jobs_planning_dirty_family_fixture();
    let mut after = before.clone();
    after.public_amounts.insert(test_id("sticks"), 17);

    let dirty_families = dirty_job_families_for_planning_change(Some(&before), Some(&after));

    // Harvest and Hunt both depend on public_amounts for required-tool fetchable availability.
    assert_eq!(
        dirty_families,
        BTreeSet::from([
            JobsPlanningDirtyFamily::Harvest,
            JobsPlanningDirtyFamily::Hunt,
            JobsPlanningDirtyFamily::PublicStorageHaul,
            JobsPlanningDirtyFamily::ConstructionSupply,
            JobsPlanningDirtyFamily::WorkstationInput,
        ])
    );
}

#[test]
fn jobs_planning_snapshot_delta_scopes_hunt_only_changes_to_hunt() {
    let before = jobs_planning_dirty_family_fixture();
    let mut after = before.clone();
    after.position = Some(GridPosition::new(99, 0));

    let dirty_families = dirty_job_families_for_planning_change(Some(&before), Some(&after));

    assert_eq!(
        dirty_families,
        BTreeSet::from([JobsPlanningDirtyFamily::Hunt])
    );
}

#[test]
fn jobs_planning_snapshot_delta_scopes_construction_changes_to_construction_families() {
    let before = jobs_planning_dirty_family_fixture();
    let mut after = before.clone();
    after.outstanding_construction.clear();
    after.construction_sites.clear();

    let dirty_families = dirty_job_families_for_planning_change(Some(&before), Some(&after));

    assert_eq!(
        dirty_families,
        BTreeSet::from([
            JobsPlanningDirtyFamily::Harvest,
            JobsPlanningDirtyFamily::PublicStorageHaul,
            JobsPlanningDirtyFamily::ConstructionSupply,
        ])
    );
}

#[test]
fn jobs_planning_snapshot_delta_scopes_workstation_changes_to_workstation_families() {
    let before = jobs_planning_dirty_family_fixture();
    let mut after = before.clone();
    after.workstation.sorted_workstations.clear();

    let dirty_families = dirty_job_families_for_planning_change(Some(&before), Some(&after));

    assert_eq!(
        dirty_families,
        BTreeSet::from([
            JobsPlanningDirtyFamily::PublicStorageHaul,
            JobsPlanningDirtyFamily::WorkstationInput,
            JobsPlanningDirtyFamily::RecipeExecution,
        ])
    );
}

#[test]
fn jobs_planning_snapshot_delta_scopes_input_buffer_changes_to_input_and_execution() {
    let before = jobs_planning_dirty_family_fixture();
    let mut after = before.clone();
    add_inventory_resource(
        after.workstation.sorted_workstations[0].buffers.input_mut(),
        test_id("sticks"),
        2,
    );

    let dirty_families = dirty_job_families_for_planning_change(Some(&before), Some(&after));

    assert_eq!(
        dirty_families,
        BTreeSet::from([
            JobsPlanningDirtyFamily::PublicStorageHaul,
            JobsPlanningDirtyFamily::WorkstationInput,
            JobsPlanningDirtyFamily::RecipeExecution,
        ])
    );
}

#[test]
fn jobs_planning_snapshot_delta_scopes_output_buffer_changes_to_processing_and_output() {
    let before = jobs_planning_dirty_family_fixture();
    let mut after = before.clone();
    stock_first_workstation_output(&mut after, test_id("sticks"), 2);

    let dirty_families = dirty_job_families_for_planning_change(Some(&before), Some(&after));

    assert_eq!(
        dirty_families,
        BTreeSet::from([
            JobsPlanningDirtyFamily::PublicStorageHaul,
            JobsPlanningDirtyFamily::WorkstationInput,
            JobsPlanningDirtyFamily::RecipeExecution,
            JobsPlanningDirtyFamily::WorkstationOutput,
        ])
    );
}

#[test]
fn jobs_planning_snapshot_delta_scopes_route_context_changes_to_input_and_execution() {
    let before = jobs_planning_dirty_family_fixture();
    let mut after = before.clone();
    after
        .workstation
        .context
        .portable_routing
        .opportunistic_carried_runs
        .insert(CRAFT_WOODEN_SPEAR, 3);
    assert_ne!(before.workstation.context, after.workstation.context);

    let dirty_families = dirty_job_families_for_planning_change(Some(&before), Some(&after));

    assert_eq!(
        dirty_families,
        BTreeSet::from([
            JobsPlanningDirtyFamily::PublicStorageHaul,
            JobsPlanningDirtyFamily::WorkstationInput,
            JobsPlanningDirtyFamily::RecipeExecution,
        ])
    );
}

#[test]
fn jobs_planning_snapshot_delta_scopes_active_worker_changes_to_recipe_execution() {
    let before = jobs_planning_dirty_family_fixture();
    let mut after = before.clone();
    after.workstation.sorted_workstations[0].active_workers = ActiveWorkstationWorkers(1);

    let dirty_families = dirty_job_families_for_planning_change(Some(&before), Some(&after));

    assert_eq!(
        dirty_families,
        BTreeSet::from([JobsPlanningDirtyFamily::RecipeExecution])
    );
}

#[test]
fn jobs_planning_snapshot_delta_scopes_construction_progress_changes_to_construction_work() {
    let mut before = jobs_planning_dirty_family_fixture();
    supply_first_construction_site(&mut before);
    let mut after = before.clone();
    after.construction_sites[0].remaining_work = RemainingConstructionWork(7);

    let dirty_families = dirty_job_families_for_planning_change(Some(&before), Some(&after));

    assert_eq!(
        dirty_families,
        BTreeSet::from([JobsPlanningDirtyFamily::ConstructionWork])
    );
}

#[test]
fn jobs_planning_snapshot_delta_scopes_claimed_site_removal_to_construction_work() {
    let mut before = jobs_planning_dirty_family_fixture();
    supply_first_construction_site(&mut before);
    before.construction_sites[0].active_builders = ActiveBuilders(1);
    let mut after = before.clone();
    after.construction_sites.clear();

    let dirty_families = dirty_job_families_for_planning_change(Some(&before), Some(&after));

    assert_eq!(
        dirty_families,
        BTreeSet::from([JobsPlanningDirtyFamily::ConstructionWork])
    );
}

#[test]
fn jobs_planning_snapshot_delta_skips_harvest_and_processing_for_non_target_public_amount_oscillation()
 {
    // Harvest now depends on public_amounts because required-tool availability determines whether
    // some harvest jobs are actionable at all. Processing families should still stay clean when a
    // non-targeted public amount changes.
    let before = jobs_planning_dirty_family_fixture();
    let mut after = before.clone();
    // stone has no resource target in the fixture, so changing its public amount does not alter
    // target_deficits. Harvest still needs a refresh because required-tool availability is routed
    // through public_amounts.
    after.public_amounts.insert(test_id("stone"), 12);

    assert_eq!(before.target_deficits, after.target_deficits);

    let dirty_families = dirty_job_families_for_planning_change(Some(&before), Some(&after));

    assert!(
        dirty_families.contains(&JobsPlanningDirtyFamily::Harvest),
        "Harvest must refresh when public tool availability may have changed"
    );
    assert!(
        dirty_families.contains(&JobsPlanningDirtyFamily::PublicStorageHaul),
        "PublicStorageHaul must refresh when public deficits may have changed"
    );
    assert!(
        !dirty_families.contains(&JobsPlanningDirtyFamily::RecipeExecution),
        "RecipeExecution must not be dirty when only a non-targeted resource changes"
    );
    assert!(
        !dirty_families.contains(&JobsPlanningDirtyFamily::WorkstationOutput),
        "WorkstationOutput must not be dirty when only a non-targeted resource changes"
    );
}

#[test]
fn jobs_planning_snapshot_delta_marks_harvest_and_processing_dirty_when_tracked_resource_crosses_target()
 {
    // When a tracked resource's owned amount crosses below its target, target_deficits changes
    // and Harvest plus the production-planning families must be dirtied.
    let mut before = jobs_planning_dirty_family_fixture();
    // Simulate sticks being above target (no deficit).
    before.target_deficits.clear();

    let mut after = before.clone();
    // Simulate sticks dropping below target (deficit = 3).
    after.target_deficits.insert(test_id("sticks"), 3);

    let dirty_families = dirty_job_families_for_planning_change(Some(&before), Some(&after));

    assert!(
        dirty_families.contains(&JobsPlanningDirtyFamily::Harvest),
        "Harvest must be dirty when a tracked resource crosses below its target"
    );
    assert!(
        dirty_families.contains(&JobsPlanningDirtyFamily::RecipeExecution),
        "RecipeExecution must be dirty when a tracked resource crosses below its target"
    );
    assert!(
        dirty_families.contains(&JobsPlanningDirtyFamily::WorkstationInput),
        "WorkstationInput must be dirty when a tracked resource crosses below its target"
    );
    assert!(
        dirty_families.contains(&JobsPlanningDirtyFamily::PublicStorageHaul),
        "PublicStorageHaul must be dirty when public stock demand changes"
    );
    assert!(
        !dirty_families.contains(&JobsPlanningDirtyFamily::WorkstationOutput),
        "WorkstationOutput must stay clean until buffered workstation outputs actually change"
    );
}

#[test]
fn jobs_planning_snapshot_delta_for_new_settlement_skips_unreachable_output_family() {
    let snapshot = jobs_planning_dirty_family_fixture();

    let dirty_families = dirty_job_families_for_planning_change(
        None::<&SettlementJobsPlanningSnapshot>,
        Some(&snapshot),
    );

    assert!(
        !dirty_families.contains(&JobsPlanningDirtyFamily::WorkstationOutput),
        "New settlements must not wake WorkstationOutput until a workstation actually exposes buffered outputs"
    );
    assert!(
        dirty_families.contains(&JobsPlanningDirtyFamily::Harvest),
        "New settlements should still wake core producer families"
    );
    assert!(
        dirty_families.contains(&JobsPlanningDirtyFamily::PublicStorageHaul),
        "New settlements should still wake storage hauling when public storage exists"
    );
}

#[test]
fn jobs_planning_target_deficits_fragment_is_reused_when_only_workforce_changes() {
    // target_deficits depends only on tuning (resource_targets) and public_storage (summary).
    // A workforce-only change must reuse the cached target_deficits without rebuilding.
    let mut app = jobs_test_app();

    let settlement;
    let citizen;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(411), "Deficit Reuse");
        settlement = fixture.settlement();
        citizen = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
    }

    run_jobs_update(&mut app);
    app.world_mut()
        .insert_resource(DirtySettlementJobFamilies::default());
    let baseline_workstation_rows_ptr =
        jobs_planning_snapshot_workstation_rows_ptr(&app, settlement);

    let collector = PerformanceCollector::default();
    install_jobs_perf_collection(&mut app, &collector);

    // Toggle living_workers (workforce-only change) without touching tuning or public_storage.
    {
        let mut citizen_entity = app.world_mut().entity_mut(citizen);
        let mut capabilities = citizen_entity.get_mut::<CitizenCapabilities>().unwrap();
        capabilities.can_claim_jobs = false;
    }

    run_jobs_planning_snapshot_runtime(app.world_mut());

    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "fragment_target_deficits_reuses_total"
        ),
        1,
        "target_deficits must be reused on a workforce-only change"
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "fragment_target_deficits_rebuilds_total"
        ),
        0,
        "target_deficits must not be rebuilt on a workforce-only change"
    );
    assert_eq!(
        jobs_planning_snapshot_workstation_rows_ptr(&app, settlement),
        baseline_workstation_rows_ptr,
        "workstation rows should stay in place when only context changes"
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "snapshot_workstation_rows_updated_total"
        ),
        0,
        "workstation row diffs should be skipped when only the workstation context changes"
    );
}

#[test]
fn jobs_planning_target_deficits_fragment_is_rebuilt_when_resource_targets_change() {
    // target_deficits must be rebuilt whenever the tuning fragment changes (resource_targets).
    let mut app = jobs_test_app();

    let settlement;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(412), "Deficit Rebuild");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
    }

    run_jobs_update(&mut app);

    let collector = PerformanceCollector::default();
    install_jobs_perf_collection(&mut app, &collector);

    {
        let mut settlement_entity = app.world_mut().entity_mut(settlement);
        let mut targets = settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap();
        targets.set(test_id("sticks"), 10);
    }

    run_jobs_planning_snapshot_runtime(app.world_mut());

    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "fragment_target_deficits_rebuilds_total"
        ),
        1,
        "target_deficits must be rebuilt when resource_targets change"
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "fragment_target_deficits_reuses_total"
        ),
        0,
        "target_deficits must not be reused when resource_targets change"
    );
}

#[test]
fn storage_summary_dirty_reason_clears_after_storage_summary_refresh() {
    let (mut app, settlement, storage) = public_storage_haul_test_app();
    run_jobs_update(&mut app);

    let dirty = app.world().resource::<SettlementSimulationDirtyFlags>();
    assert!(!dirty.is_dirty(settlement, SettlementSimulationDirtyReason::StorageSummary,));
    assert!(!dirty.is_dirty(
        settlement,
        SettlementSimulationDirtyReason::JobsPlanningInputs,
    ));

    crate::gameplay::economy::test_support::force_dirty_settlement_storage_summaries(
        app.world_mut(),
        [storage],
    );

    let dirty = app.world().resource::<SettlementSimulationDirtyFlags>();
    assert!(dirty.is_dirty(settlement, SettlementSimulationDirtyReason::StorageSummary,));
    assert!(dirty.is_dirty(
        settlement,
        SettlementSimulationDirtyReason::JobsPlanningInputs,
    ));

    crate::gameplay::economy::test_support::run_storage_summary_runtime(app.world_mut());

    let dirty = app.world().resource::<SettlementSimulationDirtyFlags>();
    assert!(!dirty.is_dirty(settlement, SettlementSimulationDirtyReason::StorageSummary,));
}

#[test]
fn jobs_planning_snapshot_refreshes_in_fixed_update_for_dirty_settlements() {
    let (mut app, settlement, _storage) = public_storage_haul_test_app();
    run_jobs_update(&mut app);

    let sticks = test_id("sticks");
    {
        let mut settlement_entity = app.world_mut().entity_mut(settlement);
        let mut targets = settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap();
        targets.set(sticks, 77);
    }

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let dirty = app.world().resource::<SettlementSimulationDirtyFlags>();
    assert!(!dirty.is_dirty(
        settlement,
        SettlementSimulationDirtyReason::JobsPlanningInputs,
    ));

    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    assert_eq!(
        snapshot
            .settlements
            .get(&settlement)
            .unwrap()
            .resource_targets
            .get(sticks),
        Some(77)
    );
    assert_eq!(
        jobs_planning_cache_entry(&app, settlement)
            .resource_targets
            .get(sticks),
        Some(77)
    );
}

#[test]
fn jobs_planning_refresh_records_dirty_settlement_cadence_diagnostics() {
    let (mut app, settlement, _storage) = public_storage_haul_test_app();
    run_jobs_update(&mut app);
    app.world_mut()
        .insert_resource(SimulationCadenceDiagnostics::default());

    let sticks = test_id("sticks");
    {
        let mut settlement_entity = app.world_mut().entity_mut(settlement);
        let mut targets = settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap();
        targets.set(sticks, 88);
    }

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let cadence = app.world().resource::<SimulationCadenceDiagnostics>();
    assert_eq!(cadence.jobs_planning_refresh_runs, 1);
    assert_eq!(cadence.last_jobs_planning_dirty_settlements, 1);
    assert_eq!(cadence.max_jobs_planning_dirty_settlements, 1);
    assert_eq!(cadence.total_jobs_planning_dirty_settlements, 1);
}

#[test]
fn jobs_planning_snapshot_refreshes_after_workstation_output_pickup() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let citizen;
    let workstation;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(431), "Output Pickup");
        settlement = fixture.settlement();
        citizen = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
        workstation = fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("crafters_hut"),
            GridPosition::new(3, 0),
        );
    }

    run_jobs_update(&mut app);
    app.world_mut()
        .insert_resource(DirtySettlementJobFamilies::default());

    let sticks = test_id("sticks");
    let output_buffer = app
        .world()
        .entity(workstation)
        .get::<WorkstationBufferEntities>()
        .expect("workstation should have buffer entities")
        .output();
    app.world_mut()
        .entity_mut(output_buffer)
        .get_mut::<Inventory>()
        .expect("output buffer should expose inventory")
        .add_stable(sticks, 1);
    crate::gameplay::settlement::mark_jobs_planning_inputs_dirty_entities(
        app.world_mut(),
        [workstation],
    );
    run_jobs_planning_snapshot_runtime(app.world_mut());

    assert_settlement_dirty_families(
        &app,
        settlement,
        &[
            JobsPlanningDirtyFamily::WorkstationInput,
            JobsPlanningDirtyFamily::RecipeExecution,
            JobsPlanningDirtyFamily::WorkstationOutput,
        ],
    );

    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    let settlement_snapshot = snapshot.settlements.get(&settlement).unwrap();
    assert_eq!(
        workstation_output_rows(
            settlement_snapshot.has_public_storage,
            &settlement_snapshot.workstation.sorted_workstations,
        ),
        vec![WorkstationOutputDiff {
            workstation,
            building_kind: crate::gameplay::construction::prelude::BuildingContentId::from(
                "crafters_hut",
            ),
            name: None,
            outputs: vec![(sticks, 1)],
        }]
    );

    let result = {
        let world = app.world_mut();
        let mut state = SystemState::<(Commands, InventoryParams, WorkstationParams)>::new(world);
        let result = {
            let (mut commands, mut inventories, workstations) = state.get_mut(world);
            execute_workstation_output_pickup_primitive(
                &mut commands,
                citizen,
                workstation,
                sticks,
                1,
                &mut inventories,
                &workstations,
            )
        };
        state.apply(world);
        result
    };
    assert_eq!(result, Ok(()));
    run_jobs_planning_snapshot_runtime(app.world_mut());

    let dirty = app.world().resource::<SettlementSimulationDirtyFlags>();
    assert!(!dirty.is_dirty(
        settlement,
        SettlementSimulationDirtyReason::JobsPlanningInputs,
    ));
    assert_eq!(
        app.world()
            .entity(citizen)
            .get::<Inventory>()
            .expect("worker pickup should create carried inventory")
            .amount(sticks),
        1
    );
    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    let settlement_snapshot = snapshot.settlements.get(&settlement).unwrap();
    assert!(
        workstation_output_rows(
            settlement_snapshot.has_public_storage,
            &settlement_snapshot.workstation.sorted_workstations,
        )
        .is_empty()
    );
    assert_eq!(
        jobs_planning_cache_entry(&app, settlement).citizens[0]
            .inventory
            .as_ref()
            .expect("citizen cache row should keep the carried inventory")
            .amount(sticks),
        1
    );
}

#[test]
fn jobs_planning_snapshot_refreshes_after_construction_progress_changes() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let site;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(432), "Construction Dirty");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
        site = fixture.construction_site(
            crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
            GridPosition::new(3, 0),
        );
    }

    run_jobs_update(&mut app);

    app.world_mut()
        .entity_mut(site)
        .insert(RemainingConstructionWork(1));

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let dirty = app.world().resource::<SettlementSimulationDirtyFlags>();
    assert!(!dirty.is_dirty(
        settlement,
        SettlementSimulationDirtyReason::JobsPlanningInputs,
    ));
    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    assert_eq!(
        snapshot
            .settlements
            .get(&settlement)
            .unwrap()
            .construction_sites[0]
            .remaining_work,
        RemainingConstructionWork(1)
    );
    assert_eq!(
        jobs_planning_cache_entry(&app, settlement)
            .construction
            .construction_sites[0]
            .remaining_work,
        RemainingConstructionWork(1)
    );
}

#[test]
fn jobs_perf_metrics_report_dirtying_and_snapshot_refresh_work() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(91), "Perf Snapshot");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
        let _ = fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("crafters_hut"),
            GridPosition::new(2, 0),
        );
        let _ = fixture.construction_site(
            crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
            GridPosition::new(3, 0),
        );
    }

    run_update_step(&mut app);
    app.world_mut()
        .resource_mut::<JobsPlanningSnapshot>()
        .settlements
        .clear();

    let collector = PerformanceCollector::default();
    install_jobs_perf_collection(&mut app, &collector);

    run_jobs_runtime_step(&mut app);

    assert_eq!(
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "initialize_runs"),
        1
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "initialized_settlements_total"
        ),
        1
    );
    assert_eq!(
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "settlement_rows_total"),
        1
    );
    assert_eq!(
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "citizen_rows_total"),
        1
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "public_storage_settlement_rows_total"
        ),
        1
    );
    assert_eq!(
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "workstation_rows_total"),
        1
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "construction_site_rows_total"
        ),
        1
    );
    assert_eq!(
        jobs_metric_timing_count(&collector, "JobsPlanningSnapshot", "collect_inputs"),
        1
    );
    assert_eq!(
        jobs_metric_timing_count(&collector, "JobsPlanningSnapshot", "build_settlement_entry"),
        1
    );
    assert_eq!(
        jobs_metric_timing_count(&collector, "JobsPlanningSnapshot", "initialize_snapshot"),
        1
    );
    assert_eq!(
        jobs_metric_timing_count(
            &collector,
            "JobsPlanningSnapshot",
            "materialize_dirty_settlements"
        ),
        2
    );
    let dirtying_runs_before = jobs_metric_counter(&collector, "JobsPlanningDirtying", "runs");
    let dirtying_settlements_before = jobs_metric_counter(
        &collector,
        "JobsPlanningDirtying",
        "dirty_settlements_total",
    );
    let dirtying_attempts_before =
        jobs_metric_counter(&collector, "JobsPlanningDirtying", "mark_attempts_total");
    let dirtying_new_marks_before = jobs_metric_counter(
        &collector,
        "JobsPlanningDirtying",
        "newly_dirty_settlements_total",
    );
    let dirtying_timing_before = jobs_metric_timing_count(
        &collector,
        "JobsPlanningDirtying",
        "mark_dirty_jobs_planning_inputs_from_simulation_changes",
    );
    let snapshot_refresh_runs_before =
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "refresh_runs");
    let snapshot_dirty_settlements_before = jobs_metric_counter(
        &collector,
        "JobsPlanningSnapshot",
        "dirty_settlements_total",
    );
    let settlement_rows_before =
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "settlement_rows_total");
    let citizen_rows_before =
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "citizen_rows_total");
    let public_storage_rows_before = jobs_metric_counter(
        &collector,
        "JobsPlanningSnapshot",
        "public_storage_settlement_rows_total",
    );
    let workstation_rows_before =
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "workstation_rows_total");
    let construction_rows_before = jobs_metric_counter(
        &collector,
        "JobsPlanningSnapshot",
        "construction_site_rows_total",
    );
    let collect_inputs_before =
        jobs_metric_timing_count(&collector, "JobsPlanningSnapshot", "collect_inputs");
    let build_entry_before =
        jobs_metric_timing_count(&collector, "JobsPlanningSnapshot", "build_settlement_entry");
    let materialize_dirty_before = jobs_metric_timing_count(
        &collector,
        "JobsPlanningSnapshot",
        "materialize_dirty_settlements",
    );
    let refresh_metadata_before = jobs_metric_timing_count(
        &collector,
        "JobsPlanningSnapshot",
        "record_refresh_metadata",
    );
    let refresh_snapshot_before =
        jobs_metric_timing_count(&collector, "JobsPlanningSnapshot", "refresh_snapshot");
    let refresh_entries_before = jobs_metric_timing_count(
        &collector,
        "JobsPlanningSnapshot",
        "refresh_settlement_entries",
    );
    let apply_snapshot_before = jobs_metric_timing_count(
        &collector,
        "JobsPlanningSnapshot",
        "apply_snapshot_bookkeeping",
    );
    let fanout_dirty_jobs_before =
        jobs_metric_timing_count(&collector, "JobsPlanningSnapshot", "fanout_dirty_job_sets");
    let clear_dirty_reason_before = jobs_metric_timing_count(
        &collector,
        "JobsPlanningSnapshot",
        "clear_jobs_planning_inputs_dirty_reason",
    );
    let rebuilt_settlements_before = jobs_metric_counter(
        &collector,
        "JobsPlanningSnapshot",
        "rebuilt_settlements_total",
    );
    let noop_settlements_before =
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "noop_settlements_total");
    let skipped_noop_settlements_before = jobs_metric_counter(
        &collector,
        "JobsPlanningSnapshot",
        "skipped_dirty_settlements_total",
    );
    let removed_settlements_before = jobs_metric_counter(
        &collector,
        "JobsPlanningSnapshot",
        "removed_settlements_total",
    );

    let sticks = test_id("sticks");
    {
        let mut settlement_entity = app.world_mut().entity_mut(settlement);
        let mut targets = settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap();
        targets.set(sticks, 77);
    }

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(
        jobs_metric_counter(&collector, "JobsPlanningDirtying", "runs"),
        dirtying_runs_before + 1
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningDirtying",
            "dirty_settlements_total"
        ),
        dirtying_settlements_before + 1
    );
    assert_eq!(
        jobs_metric_counter(&collector, "JobsPlanningDirtying", "mark_attempts_total"),
        dirtying_attempts_before + 1
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningDirtying",
            "newly_dirty_settlements_total"
        ),
        dirtying_new_marks_before
    );
    assert_eq!(
        jobs_metric_timing_count(
            &collector,
            "JobsPlanningDirtying",
            "mark_dirty_jobs_planning_inputs_from_simulation_changes"
        ),
        dirtying_timing_before + 1
    );
    assert_eq!(
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "refresh_runs"),
        snapshot_refresh_runs_before + 1
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "dirty_settlements_total"
        ),
        snapshot_dirty_settlements_before + 1
    );
    assert_eq!(
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "settlement_rows_total"),
        settlement_rows_before + 1
    );
    assert_eq!(
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "citizen_rows_total"),
        citizen_rows_before + 1
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "public_storage_settlement_rows_total"
        ),
        public_storage_rows_before + 1
    );
    assert_eq!(
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "workstation_rows_total"),
        workstation_rows_before + 1
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "construction_site_rows_total"
        ),
        construction_rows_before + 1
    );
    assert_eq!(
        jobs_metric_timing_count(&collector, "JobsPlanningSnapshot", "collect_inputs"),
        collect_inputs_before + 1
    );
    assert_eq!(
        jobs_metric_timing_count(&collector, "JobsPlanningSnapshot", "build_settlement_entry"),
        build_entry_before + 1
    );
    assert_eq!(
        jobs_metric_timing_count(
            &collector,
            "JobsPlanningSnapshot",
            "materialize_dirty_settlements"
        ),
        materialize_dirty_before + 2
    );
    assert_eq!(
        jobs_metric_timing_count(
            &collector,
            "JobsPlanningSnapshot",
            "record_refresh_metadata"
        ),
        refresh_metadata_before + 1
    );
    assert_eq!(
        jobs_metric_timing_count(&collector, "JobsPlanningSnapshot", "refresh_snapshot"),
        refresh_snapshot_before + 1
    );
    assert_eq!(
        jobs_metric_timing_count(
            &collector,
            "JobsPlanningSnapshot",
            "refresh_settlement_entries"
        ),
        refresh_entries_before + 1
    );
    assert_eq!(
        jobs_metric_timing_count(
            &collector,
            "JobsPlanningSnapshot",
            "apply_snapshot_bookkeeping"
        ),
        apply_snapshot_before + 1
    );
    assert_eq!(
        jobs_metric_timing_count(&collector, "JobsPlanningSnapshot", "fanout_dirty_job_sets"),
        fanout_dirty_jobs_before + 1
    );
    assert_eq!(
        jobs_metric_timing_count(
            &collector,
            "JobsPlanningSnapshot",
            "clear_jobs_planning_inputs_dirty_reason"
        ),
        clear_dirty_reason_before + 1
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "rebuilt_settlements_total"
        ),
        rebuilt_settlements_before + 1
    );
    assert_eq!(
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "noop_settlements_total"),
        noop_settlements_before
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "skipped_dirty_settlements_total"
        ),
        skipped_noop_settlements_before
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "removed_settlements_total"
        ),
        removed_settlements_before
    );
}

#[test]
fn jobs_planning_inputs_dirty_reason_tracks_construction_site_removal() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let site;
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::new(world, SettlementId::new(89), "Dirty");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
        site = fixture.construction_site(
            crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
            GridPosition::new(3, 0),
        );
    }

    run_jobs_update(&mut app);

    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    assert_eq!(
        snapshot
            .settlements
            .get(&settlement)
            .unwrap()
            .construction_sites
            .iter()
            .map(|construction_site| construction_site.site)
            .collect::<Vec<_>>(),
        vec![site]
    );

    app.world_mut()
        .entity_mut(site)
        .remove::<crate::gameplay::construction::prelude::ConstructionSite>();

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let dirty = app.world().resource::<SettlementSimulationDirtyFlags>();
    assert!(!dirty.is_dirty(
        settlement,
        SettlementSimulationDirtyReason::JobsPlanningInputs,
    ));

    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    assert!(
        snapshot
            .settlements
            .get(&settlement)
            .unwrap()
            .construction_sites
            .is_empty()
    );
    let cache_entry = jobs_planning_cache_entry(&app, settlement);
    assert!(cache_entry.construction.construction_sites.is_empty());
    assert!(cache_entry.construction.outstanding_construction.is_empty());
}

#[test]
fn jobs_planning_inputs_dirty_reason_tracks_construction_site_despawn() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let site;
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::new(world, SettlementId::new(90), "Despawn");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
        site = fixture.construction_site(
            crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
            GridPosition::new(3, 0),
        );
    }

    run_jobs_update(&mut app);
    app.world_mut().despawn(site);

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let dirty = app.world().resource::<SettlementSimulationDirtyFlags>();
    assert!(!dirty.is_dirty(
        settlement,
        SettlementSimulationDirtyReason::JobsPlanningInputs,
    ));

    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    assert!(
        snapshot
            .settlements
            .get(&settlement)
            .unwrap()
            .construction_sites
            .is_empty()
    );
    let cache_entry = jobs_planning_cache_entry(&app, settlement);
    assert!(cache_entry.construction.construction_sites.is_empty());
    assert!(cache_entry.construction.outstanding_construction.is_empty());
}

#[test]
fn jobs_perf_metrics_report_snapshot_removal_bookkeeping() {
    let (mut app, settlement, _storage) = public_storage_haul_test_app();
    run_jobs_update(&mut app);

    let collector = PerformanceCollector::default();
    install_jobs_perf_collection(&mut app, &collector);

    let materialize_dirty_before = jobs_metric_timing_count(
        &collector,
        "JobsPlanningSnapshot",
        "materialize_dirty_settlements",
    );
    let refresh_metadata_before = jobs_metric_timing_count(
        &collector,
        "JobsPlanningSnapshot",
        "record_refresh_metadata",
    );
    let refresh_snapshot_before =
        jobs_metric_timing_count(&collector, "JobsPlanningSnapshot", "refresh_snapshot");
    let refresh_entries_before = jobs_metric_timing_count(
        &collector,
        "JobsPlanningSnapshot",
        "refresh_settlement_entries",
    );
    let build_entry_before =
        jobs_metric_timing_count(&collector, "JobsPlanningSnapshot", "build_settlement_entry");
    let apply_snapshot_before = jobs_metric_timing_count(
        &collector,
        "JobsPlanningSnapshot",
        "apply_snapshot_bookkeeping",
    );
    let fanout_dirty_jobs_before =
        jobs_metric_timing_count(&collector, "JobsPlanningSnapshot", "fanout_dirty_job_sets");
    let clear_dirty_reason_before = jobs_metric_timing_count(
        &collector,
        "JobsPlanningSnapshot",
        "clear_jobs_planning_inputs_dirty_reason",
    );
    let rebuilt_settlements_before = jobs_metric_counter(
        &collector,
        "JobsPlanningSnapshot",
        "rebuilt_settlements_total",
    );
    let noop_settlements_before =
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "noop_settlements_total");
    let removed_settlements_before = jobs_metric_counter(
        &collector,
        "JobsPlanningSnapshot",
        "removed_settlements_total",
    );

    app.world_mut().despawn(settlement);
    app.world_mut()
        .resource_mut::<SettlementSimulationDirtyFlags>()
        .mark(
            settlement,
            SettlementSimulationDirtyReason::JobsPlanningInputs,
        );

    run_jobs_planning_snapshot_runtime(app.world_mut());

    let dirty = app.world().resource::<SettlementSimulationDirtyFlags>();
    assert!(!dirty.is_dirty(
        settlement,
        SettlementSimulationDirtyReason::JobsPlanningInputs,
    ));

    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    assert!(!snapshot.settlements.contains_key(&settlement));

    assert_eq!(
        jobs_metric_timing_count(
            &collector,
            "JobsPlanningSnapshot",
            "materialize_dirty_settlements"
        ),
        materialize_dirty_before + 2
    );
    assert_eq!(
        jobs_metric_timing_count(
            &collector,
            "JobsPlanningSnapshot",
            "record_refresh_metadata"
        ),
        refresh_metadata_before + 1
    );
    assert_eq!(
        jobs_metric_timing_count(&collector, "JobsPlanningSnapshot", "refresh_snapshot"),
        refresh_snapshot_before + 1
    );
    assert_eq!(
        jobs_metric_timing_count(
            &collector,
            "JobsPlanningSnapshot",
            "refresh_settlement_entries"
        ),
        refresh_entries_before + 1
    );
    assert_eq!(
        jobs_metric_timing_count(&collector, "JobsPlanningSnapshot", "build_settlement_entry"),
        build_entry_before
    );
    assert_eq!(
        jobs_metric_timing_count(
            &collector,
            "JobsPlanningSnapshot",
            "apply_snapshot_bookkeeping"
        ),
        apply_snapshot_before + 1
    );
    assert_eq!(
        jobs_metric_timing_count(&collector, "JobsPlanningSnapshot", "fanout_dirty_job_sets"),
        fanout_dirty_jobs_before + 1
    );
    assert_eq!(
        jobs_metric_timing_count(
            &collector,
            "JobsPlanningSnapshot",
            "clear_jobs_planning_inputs_dirty_reason"
        ),
        clear_dirty_reason_before + 1
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "rebuilt_settlements_total"
        ),
        rebuilt_settlements_before
    );
    assert_eq!(
        jobs_metric_counter(&collector, "JobsPlanningSnapshot", "noop_settlements_total"),
        noop_settlements_before
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "removed_settlements_total"
        ),
        removed_settlements_before + 1
    );
}

#[test]
fn jobs_planning_snapshot_preserves_unchanged_settlement_entries_on_dirty_refresh() {
    let mut app = jobs_test_app();

    let alpha;
    let beta;
    {
        let world = app.world_mut();
        let mut alpha_fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(92), "Alpha");
        alpha = alpha_fixture.settlement();
        let _ = alpha_fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = alpha_fixture.public_storage(GridPosition::new(1, 0), 80);

        let mut beta_fixture = SettlementFixtureBuilder::new(world, SettlementId::new(93), "Beta");
        beta = beta_fixture.settlement();
        let _ = beta_fixture.citizen("Bram", GridPosition::new(5, 0));
        let _ = beta_fixture.public_storage(GridPosition::new(6, 0), 80);
    }

    run_jobs_update(&mut app);

    let baseline_snapshot = app.world().resource::<JobsPlanningSnapshot>().clone();
    let baseline_alpha = baseline_snapshot.settlements.get(&alpha).unwrap().clone();
    let baseline_beta = baseline_snapshot.settlements.get(&beta).unwrap().clone();

    let sticks = test_id("sticks");
    {
        let mut settlement_entity = app.world_mut().entity_mut(alpha);
        let mut targets = settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap();
        targets.set(sticks, 77);
    }

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let snapshot = app.world().resource::<JobsPlanningSnapshot>();
    assert_ne!(snapshot.settlements.get(&alpha).unwrap(), &baseline_alpha);
    assert_eq!(snapshot.settlements.get(&beta).unwrap(), &baseline_beta);
    assert_eq!(
        snapshot
            .settlements
            .get(&alpha)
            .unwrap()
            .resource_targets
            .get(sticks),
        Some(77)
    );
}

#[test]
fn jobs_planning_refresh_reuses_cached_construction_snapshots_when_sites_are_unchanged() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(94), "Construction Reuse");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
        let _ = fixture.construction_site(
            crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
            GridPosition::new(3, 0),
        );
    }

    run_jobs_update(&mut app);
    let baseline_construction = jobs_planning_cache_entry(&app, settlement).construction;
    let baseline_construction_sites_ptr =
        jobs_planning_cache_construction_sites_ptr(&app, settlement);
    let baseline_outstanding_ptr =
        jobs_planning_cache_outstanding_construction_ptr(&app, settlement);

    let collector = PerformanceCollector::default();
    install_jobs_perf_collection(&mut app, &collector);

    let sticks = test_id("sticks");
    {
        let mut settlement_entity = app.world_mut().entity_mut(settlement);
        let mut targets = settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap();
        targets.set(sticks, 21);
    }

    run_jobs_planning_snapshot_runtime(app.world_mut());

    let cache_entry = jobs_planning_cache_entry(&app, settlement);
    assert_eq!(cache_entry.construction, baseline_construction);
    assert_eq!(
        jobs_planning_cache_construction_sites_ptr(&app, settlement),
        baseline_construction_sites_ptr
    );
    assert_eq!(
        jobs_planning_cache_outstanding_construction_ptr(&app, settlement),
        baseline_outstanding_ptr
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "reused_construction_settlements_total"
        ),
        1
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "reused_construction_site_rows_total"
        ),
        1
    );
}

#[test]
fn jobs_planning_snapshot_reuses_workstation_fragment_when_only_public_storage_changes() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    let stash;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(501), "WS Fragment Reuse");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        stash = fixture.public_storage(GridPosition::new(1, 0), 80);
        let _ = fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("crafters_hut"),
            GridPosition::new(2, 0),
        );
    }

    run_jobs_update(&mut app);
    let baseline_revisions = jobs_planning_cache_entry(&app, settlement).fragment_revisions;
    let baseline_workstation_rows_ptr = jobs_planning_cache_workstation_rows_ptr(&app, settlement);

    let collector = PerformanceCollector::default();
    install_jobs_perf_collection(&mut app, &collector);

    // Add resources to public storage — only the public_storage fragment changes.
    {
        let world = app.world_mut();
        let mut stash_entity = world.entity_mut(stash);
        let mut inventory = stash_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("sticks"), 5);
    }

    crate::gameplay::economy::test_support::run_storage_summary_runtime(app.world_mut());
    run_jobs_planning_snapshot_runtime(app.world_mut());

    // Only public_storage fragment should have advanced.
    let cache_entry = jobs_planning_cache_entry(&app, settlement);
    assert!(cache_entry.fragment_revisions.public_storage > baseline_revisions.public_storage);
    assert_eq!(
        cache_entry.fragment_revisions.tuning,
        baseline_revisions.tuning
    );
    assert_eq!(
        cache_entry.fragment_revisions.workforce,
        baseline_revisions.workforce
    );
    assert_eq!(
        cache_entry.fragment_revisions.construction,
        baseline_revisions.construction
    );
    assert_eq!(
        cache_entry.fragment_revisions.workstation,
        baseline_revisions.workstation
    );
    assert_eq!(
        jobs_planning_cache_workstation_rows_ptr(&app, settlement),
        baseline_workstation_rows_ptr
    );

    // Workstation snapshot reused (no tuning/workforce/workstation change).
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "fragment_workstation_rebuilds_total"
        ),
        0,
        "workstation should not have been rebuilt when only public storage changed"
    );
    assert!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "fragment_workstation_reuses_total"
        ) >= 1,
        "workstation should have been reused at least once"
    );
    // food_demand DOES rebuild because it depends on the storage summary,
    // which is part of the public_storage fragment.
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "fragment_food_demand_reuses_total"
        ),
        0,
        "food_demand should have been rebuilt (not reused) when public storage/summary changed"
    );
    assert!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "fragment_food_demand_rebuilds_total"
        ) >= 1,
        "food_demand should have been rebuilt at least once"
    );
}

#[test]
fn jobs_planning_snapshot_reuses_derived_fragments_when_only_position_changes() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(503), "Position Reuse");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
        let _ = fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("crafters_hut"),
            GridPosition::new(2, 0),
        );
    }

    run_jobs_update(&mut app);
    app.world_mut()
        .insert_resource(DirtySettlementJobFamilies::default());

    let collector = PerformanceCollector::default();
    install_jobs_perf_collection(&mut app, &collector);

    app.world_mut()
        .entity_mut(settlement)
        .insert(GridPosition::new(9, 0));

    run_jobs_planning_snapshot_runtime(app.world_mut());

    let dirty_jobs = app.world().resource::<DirtySettlementJobFamilies>();
    let expected_dirty = BTreeSet::from([settlement]);
    assert!(
        dirty_jobs
            .settlements(JobsPlanningDirtyFamily::Harvest)
            .is_empty()
    );
    assert_eq!(
        dirty_jobs.settlements(JobsPlanningDirtyFamily::Hunt),
        &expected_dirty
    );
    assert!(
        dirty_jobs
            .settlements(JobsPlanningDirtyFamily::PublicStorageHaul)
            .is_empty()
    );
    assert!(
        dirty_jobs
            .settlements(JobsPlanningDirtyFamily::ConstructionSupply)
            .is_empty()
    );
    assert!(
        dirty_jobs
            .settlements(JobsPlanningDirtyFamily::WorkstationInput)
            .is_empty()
    );
    assert!(
        dirty_jobs
            .settlements(JobsPlanningDirtyFamily::ConstructionWork)
            .is_empty()
    );
    assert!(
        dirty_jobs
            .settlements(JobsPlanningDirtyFamily::RecipeExecution)
            .is_empty()
    );
    assert!(
        dirty_jobs
            .settlements(JobsPlanningDirtyFamily::WorkstationOutput)
            .is_empty()
    );

    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "fragment_target_deficits_rebuilds_total"
        ),
        0
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "fragment_target_deficits_reuses_total"
        ),
        1
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "fragment_food_demand_rebuilds_total"
        ),
        0
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "fragment_food_demand_reuses_total"
        ),
        1
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "fragment_workstation_rebuilds_total"
        ),
        0
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "fragment_workstation_reuses_total"
        ),
        1
    );
}

#[test]
fn jobs_planning_refresh_scopes_public_amount_changes_to_harvest_hunt_supply_and_workstation_input()
{
    let mut app = crafting_jobs_test_app();

    let settlement;
    let storage;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(504), "Public Amount Dirty");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        storage = fixture.public_storage(GridPosition::new(1, 0), 80);
        let _ = fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("crafters_hut"),
            GridPosition::new(2, 0),
        );
        let _ = fixture.construction_site(
            crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
            GridPosition::new(3, 0),
        );
    }

    run_jobs_update(&mut app);
    app.world_mut()
        .insert_resource(DirtySettlementJobFamilies::default());

    {
        let mut storage_entity = app.world_mut().entity_mut(storage);
        let mut inventory = storage_entity.get_mut::<Inventory>().unwrap();
        add_inventory_resource(&mut inventory, test_id("stone"), 4);
    }

    crate::gameplay::economy::test_support::run_storage_summary_runtime(app.world_mut());
    run_jobs_planning_snapshot_runtime(app.world_mut());

    assert_settlement_dirty_families(
        &app,
        settlement,
        &[
            JobsPlanningDirtyFamily::Harvest,
            JobsPlanningDirtyFamily::Hunt,
            JobsPlanningDirtyFamily::ConstructionSupply,
            JobsPlanningDirtyFamily::WorkstationInput,
        ],
    );
}

#[test]
fn jobs_planning_refresh_scopes_target_deficit_changes_to_harvest_hunt_and_processing() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(505), "Target Dirty");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
        let _ = fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("crafters_hut"),
            GridPosition::new(2, 0),
        );
    }

    run_jobs_update(&mut app);
    app.world_mut()
        .insert_resource(DirtySettlementJobFamilies::default());

    {
        let mut settlement_entity = app.world_mut().entity_mut(settlement);
        let mut targets = settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap();
        targets.set(test_id("sticks"), 7);
    }

    run_jobs_planning_snapshot_runtime(app.world_mut());

    assert_settlement_dirty_families(
        &app,
        settlement,
        &[
            JobsPlanningDirtyFamily::Harvest,
            JobsPlanningDirtyFamily::Hunt,
            JobsPlanningDirtyFamily::RecipeExecution,
            JobsPlanningDirtyFamily::WorkstationInput,
        ],
    );
}

#[test]
fn jobs_planning_refresh_scopes_unlock_state_changes_to_hunt_and_processing() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(506), "Unlock Dirty");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
        let _ = fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("crafters_hut"),
            GridPosition::new(2, 0),
        );
    }

    run_jobs_update(&mut app);
    app.world_mut()
        .insert_resource(DirtySettlementJobFamilies::default());

    {
        let mut settlement_entity = app.world_mut().entity_mut(settlement);
        let mut unlock_state = settlement_entity
            .get_mut::<SettlementUnlockState>()
            .unwrap();
        unlock_state.unlock(FOOD_PREPARATION);
    }

    run_jobs_planning_snapshot_runtime(app.world_mut());

    assert_settlement_dirty_families(
        &app,
        settlement,
        &[
            JobsPlanningDirtyFamily::Hunt,
            JobsPlanningDirtyFamily::RecipeExecution,
            JobsPlanningDirtyFamily::WorkstationInput,
        ],
    );
}

#[test]
fn jobs_planning_snapshot_skips_dirty_family_fanout_for_irrelevant_labor_priority_changes() {
    let (mut app, settlement, _storage) = public_storage_haul_test_app();
    run_jobs_update(&mut app);
    app.world_mut()
        .insert_resource(DirtySettlementJobFamilies::default());

    let collector = PerformanceCollector::default();
    install_jobs_perf_collection(&mut app, &collector);

    {
        let mut settlement_entity = app.world_mut().entity_mut(settlement);
        let mut priorities = settlement_entity
            .get_mut::<SettlementLaborPriorities>()
            .unwrap();
        priorities.set(WorkCategory::Construction, 5);
    }

    run_jobs_planning_snapshot_runtime(app.world_mut());

    let dirty_jobs = app.world().resource::<DirtySettlementJobFamilies>();
    assert!(
        JobsPlanningDirtyFamily::iter().all(|family| dirty_jobs.settlements(family).is_empty())
    );

    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "fragment_target_deficits_rebuilds_total"
        ),
        0
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "fragment_target_deficits_reuses_total"
        ),
        1
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "fragment_food_demand_rebuilds_total"
        ),
        0
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "fragment_food_demand_reuses_total"
        ),
        1
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "fragment_workstation_rebuilds_total"
        ),
        0
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "fragment_workstation_reuses_total"
        ),
        1
    );
}

#[test]
fn jobs_planning_snapshot_reuses_food_demand_fragment_when_only_construction_changes() {
    let mut app = crafting_jobs_test_app();

    let settlement;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(502), "FD Fragment Reuse");
        settlement = fixture.settlement();
        let _ = fixture.citizen("Aster", GridPosition::new(0, 0));
        let _ = fixture.public_storage(GridPosition::new(1, 0), 80);
        let _ = fixture.building(
            crate::gameplay::construction::prelude::BuildingContentId::from("crafters_hut"),
            GridPosition::new(2, 0),
        );
        let _ = fixture.construction_site(
            crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
            GridPosition::new(3, 0),
        );
    }

    run_jobs_update(&mut app);
    let baseline_revisions = jobs_planning_cache_entry(&app, settlement).fragment_revisions;
    let baseline_food_demand = app
        .world()
        .resource::<JobsPlanningSnapshot>()
        .settlements
        .get(&settlement)
        .unwrap()
        .food_demand
        .clone();

    let collector = PerformanceCollector::default();
    install_jobs_perf_collection(&mut app, &collector);

    // Add another construction site — changes only the construction fragment.
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
        let _ = fixture.construction_site(
            crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
            GridPosition::new(4, 0),
        );
    }

    run_jobs_planning_snapshot_runtime(app.world_mut());

    // Only construction fragment should have advanced.
    let cache_entry = jobs_planning_cache_entry(&app, settlement);
    assert!(cache_entry.fragment_revisions.construction > baseline_revisions.construction);
    assert_eq!(
        cache_entry.fragment_revisions.tuning,
        baseline_revisions.tuning
    );
    assert_eq!(
        cache_entry.fragment_revisions.workforce,
        baseline_revisions.workforce
    );
    assert_eq!(
        cache_entry.fragment_revisions.public_storage,
        baseline_revisions.public_storage
    );
    assert_eq!(
        cache_entry.fragment_revisions.workstation,
        baseline_revisions.workstation
    );

    // food_demand should have been reused, not rebuilt.
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "fragment_food_demand_rebuilds_total"
        ),
        0,
        "food_demand should not have been rebuilt when only construction changed"
    );
    assert!(
        jobs_metric_counter(
            &collector,
            "JobsPlanningSnapshot",
            "fragment_food_demand_reuses_total"
        ) >= 1,
        "food_demand should have been reused at least once"
    );
    // food_demand value in the snapshot must match the baseline (structurally unchanged).
    let snapshot_food_demand = app
        .world()
        .resource::<JobsPlanningSnapshot>()
        .settlements
        .get(&settlement)
        .unwrap()
        .food_demand
        .clone();
    assert_eq!(snapshot_food_demand, baseline_food_demand);
}
