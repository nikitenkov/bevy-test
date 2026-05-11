use std::time::Duration;

use super::super::support::probes::{
    run_sandbox_cultivated_field_year_probe, run_sandbox_expansion_pressure_acceptance_probe,
    run_sandbox_fish_cascade_probe, run_sandbox_five_minute_soak_probe,
    run_sandbox_food_preservation_probe, run_sandbox_food_stability_acceptance_probe,
    run_sandbox_forest_lifecycle_recovery_probe, run_sandbox_live_hunt_acceptance_probe,
    run_sandbox_medium_duration_regression_probe,
};
use super::fixtures::{SANDBOX_ACCEPTANCE_SECONDS, SANDBOX_FIRST_WINTER_SECONDS};
use crate::gameplay::ai::{
    ActiveTimedPrimitive, ActivityPlanOwner, ActivityPrimitive, ApplyFieldWork,
    CurrentActivityPlan, CurrentIntention, ExecuteActivity, MoveToTarget, MovementPrimitive,
    NavigationRoute, Needs, PhysicalPosition, PickUpFromInventory, PlanRefreshState,
    WorkSessionCapPolicy, need_ids,
};
use crate::gameplay::construction::components::RemainingConstructionWork;
use crate::gameplay::economy::ResourceNodeKind;
use crate::gameplay::economy::{Inventory, ResourceId};
use crate::gameplay::farming::{CultivatedField, FieldCellStates};
use crate::gameplay::jobs::{FieldWorkStep, JobKind, JobLifecycle};
use crate::gameplay::settlement::{
    BelongsToSettlement, Building, PlayerControlledSettlement, SettlementBuildQueue, SettlementJob,
    SettlementResourceTargets, SettlementUnlockState,
};
use crate::gameplay::testing::autonomy::{
    AutonomyFieldState, AutonomySignal, AutonomyTraceEntry, FoodWorkPlanningDiagnostics,
    clear_settlement_food_stock, collect_food_work_planning_diagnostics,
    configure_sandbox_cellular_field_autonomy_probe,
    configure_sandbox_tight_storage_cellular_field_autonomy_probe,
};
use crate::gameplay::testing::capture::collect_settlement_job_snapshots;
use crate::gameplay::testing::fixtures::SettlementFixtureBuilder;
use crate::gameplay::testing::inspectors::{collect_worker_snapshots, format_worker_snapshot};
use crate::gameplay::testing::performance::{PerformanceCollector, install_performance_collection};
use crate::gameplay::testing::perturbation::ScenarioPerturbationHarness;
use crate::gameplay::testing::runtime::{
    GameplayStepDriver, bootstrapped_gameplay_app_with_authored_start,
};
use crate::gameplay::testing::scenarios::bootstrap::{
    ScenarioAutonomyProbeSpec, run_scenario_autonomy_probe,
};
use crate::gameplay::world::{
    Carcass, ForestLifecycleStage, GridPosition, GridRect, HarvestFacetOf, PendingWholeNodeRespawn,
    ResourceNode, Season, Wildlife, WorldExplorationPolicy, WorldExplorationState,
    WorldSeasonState,
    bootstrap::{ScenarioProgressionState, scenario_ids},
};
use crate::prelude::*;

fn authored_resource_id(world: &World, key: &str) -> ResourceId {
    world
        .resource::<crate::gameplay::economy::ResourceCatalog>()
        .resolve(key)
        .unwrap_or_else(|error| panic!("sandbox probe should resolve resource `{key}`: {error}"))
}

fn settlement_owned_inventory_amount(
    world: &mut World,
    settlement: Entity,
    resource: ResourceId,
) -> u32 {
    world
        .query::<(&BelongsToSettlement, &Inventory)>()
        .iter(world)
        .filter_map(|(belongs_to, inventory)| {
            (belongs_to.settlement() == settlement).then_some(inventory.amount(resource))
        })
        .sum()
}

fn sandbox_drying_rack(world: &mut World, settlement: Entity) -> Entity {
    world
        .query_filtered::<(Entity, &BelongsToSettlement, &Building), With<Building>>()
        .iter(world)
        .find_map(|(entity, belongs_to, building)| {
            (belongs_to.settlement() == settlement
                && building.content_id().as_str() == "drying_rack")
                .then_some(entity)
        })
        .expect("sandbox food preservation probe should include the authored drying rack")
}

#[derive(Debug, Clone, PartialEq)]
struct NoReadyFoodRawStockBaselineSnapshot {
    ready_food_owned: u32,
    total_ready_food_owned: u32,
    raw_fish_owned: u32,
    barley_sheaf_owned: u32,
    barley_grain_owned: u32,
    food_work: FoodWorkPlanningDiagnostics,
    open_jobs: usize,
    claimed_jobs: usize,
    blocked_jobs: usize,
    historical_completed_jobs: usize,
    historical_cancelled_jobs: usize,
    actionable_processing_jobs: usize,
    actionable_raw_procurement_jobs: usize,
    claimed_processing_jobs: usize,
    claimed_raw_procurement_jobs: usize,
    workers: Vec<String>,
    jobs: Vec<crate::gameplay::testing::inspectors::TestingJobSnapshot>,
}

fn collect_no_ready_food_raw_stock_baseline_snapshot(
    app: &mut App,
    settlement: Entity,
) -> NoReadyFoodRawStockBaselineSnapshot {
    let jobs = collect_settlement_job_snapshots(app.world_mut(), settlement);
    let workers = collect_worker_snapshots(app.world_mut(), settlement)
        .into_iter()
        .map(|snapshot| format_worker_snapshot(&snapshot))
        .collect::<Vec<_>>();
    let food_work = collect_food_work_planning_diagnostics(app, settlement);
    let raw_fish = test_id("raw_fish");
    let barley_sheaf = test_id("barley_sheaf");
    let barley_grain = test_id("barley_grain");
    let mut total_owned =
        |resource| settlement_owned_inventory_amount(app.world_mut(), settlement, resource);

    NoReadyFoodRawStockBaselineSnapshot {
        ready_food_owned: food_work.planning.food_demand.direct_edible_owned,
        total_ready_food_owned: food_work.planning.food_demand.total_direct_edible_owned,
        raw_fish_owned: total_owned(raw_fish),
        barley_sheaf_owned: total_owned(barley_sheaf),
        barley_grain_owned: total_owned(barley_grain),
        food_work,
        open_jobs: jobs
            .iter()
            .filter(|job| job.lifecycle == JobLifecycle::Open)
            .count(),
        claimed_jobs: jobs
            .iter()
            .filter(|job| job.lifecycle == JobLifecycle::Claimed)
            .count(),
        blocked_jobs: jobs
            .iter()
            .filter(|job| job.lifecycle == JobLifecycle::Blocked)
            .count(),
        historical_completed_jobs: jobs
            .iter()
            .filter(|job| job.lifecycle == JobLifecycle::Completed)
            .count(),
        historical_cancelled_jobs: jobs
            .iter()
            .filter(|job| job.lifecycle == JobLifecycle::Cancelled)
            .count(),
        actionable_processing_jobs: jobs
            .iter()
            .filter(|job| {
                job.is_open_actionable()
                    && matches!(
                        job.kind,
                        JobKind::RecipeExecution
                            | JobKind::HaulToWorkstationInput
                            | JobKind::HaulWorkstationOutputToStorage
                    )
            })
            .count(),
        actionable_raw_procurement_jobs: jobs
            .iter()
            .filter(|job| {
                job.is_open_actionable() && matches!(job.kind, JobKind::Harvest | JobKind::Hunt)
            })
            .count(),
        claimed_processing_jobs: jobs
            .iter()
            .filter(|job| {
                job.lifecycle == JobLifecycle::Claimed
                    && matches!(
                        job.kind,
                        JobKind::RecipeExecution
                            | JobKind::HaulToWorkstationInput
                            | JobKind::HaulWorkstationOutputToStorage
                    )
            })
            .count(),
        claimed_raw_procurement_jobs: jobs
            .iter()
            .filter(|job| {
                job.lifecycle == JobLifecycle::Claimed
                    && matches!(job.kind, JobKind::Harvest | JobKind::Hunt)
            })
            .count(),
        workers,
        jobs,
    }
}

fn complete_seeded_campfire(app: &mut App, settlement: Entity) {
    let campfire_site = {
        let world = app.world_mut();
        world
            .query::<(
                Entity,
                &BelongsToSettlement,
                &crate::gameplay::construction::prelude::ConstructionTarget,
            )>()
            .iter(world)
            .find_map(|(entity, belongs_to, target)| {
                (belongs_to.settlement() == settlement
                    && *target
                        == crate::gameplay::construction::prelude::ConstructionTarget(
                            crate::gameplay::construction::prelude::BuildingContentId::from(
                                "campfire",
                            ),
                        ))
                .then_some(entity)
            })
            .expect("sandbox baseline should find the seeded campfire site")
    };

    {
        let world = app.world_mut();
        let mut site = world.entity_mut(campfire_site);
        let mut inventory = site
            .get_mut::<Inventory>()
            .expect("campfire site should expose an inventory");
        inventory.add_stable(test_id("sticks"), 12);
        inventory.add_stable(test_id("stone"), 8);
        *site
            .get_mut::<RemainingConstructionWork>()
            .expect("campfire site should expose remaining work") = RemainingConstructionWork(0);
    }

    crate::gameplay::testing::runtime::run_fixed_steps(app, 1, Duration::from_secs(1));
    app.update();
}

fn configure_no_ready_food_raw_stock_baseline_probe(app: &mut App, settlement: Entity) {
    complete_seeded_campfire(app, settlement);
    clear_settlement_food_stock(app, settlement);

    let world = app.world_mut();
    let raw_fish = authored_resource_id(world, "raw_fish");
    let barley_sheaf = authored_resource_id(world, "barley_sheaf");

    world
        .entity_mut(settlement)
        .insert(SettlementBuildQueue::default())
        .remove::<ScenarioProgressionState>();

    let site_entities = world
        .query_filtered::<(Entity, &BelongsToSettlement), With<crate::gameplay::settlement::ConstructionSite>>()
        .iter(world)
        .filter_map(|(entity, belongs_to)| {
            (belongs_to.settlement() == settlement).then_some(entity)
        })
        .collect::<Vec<_>>();
    for entity in site_entities {
        assert!(world.despawn(entity));
    }

    let job_entities = world
        .query_filtered::<(Entity, &BelongsToSettlement), With<SettlementJob>>()
        .iter(world)
        .filter_map(|(entity, belongs_to)| {
            (belongs_to.settlement() == settlement).then_some(entity)
        })
        .collect::<Vec<_>>();
    for entity in job_entities {
        assert!(world.despawn(entity));
    }

    let _ = apply_unlock(
        &mut world.get_mut::<SettlementUnlockState>(settlement).unwrap(),
        FOOD_PREPARATION,
    );
    let _ = apply_unlock(
        &mut world.get_mut::<SettlementUnlockState>(settlement).unwrap(),
        GRAIN_PREPARATION,
    );

    {
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("baseline probe should expose resource targets");
        let resources = targets
            .iter()
            .map(|(resource, _)| resource)
            .collect::<Vec<_>>();
        let reserve_days = targets.reserve_days();
        let birth_reserve_days = targets.birth_reserve_days();
        for resource in resources {
            targets.set(resource, 0);
        }
        targets.set_reserve_days(reserve_days.max(2));
        targets.set_birth_reserve_days(birth_reserve_days);
    }

    let public_storage = world
        .query::<(Entity, &BelongsToSettlement, &StorageAccess)>()
        .iter(world)
        .find_map(|(entity, belongs_to, access)| {
            (belongs_to.settlement() == settlement && *access == StorageAccess::Public)
                .then_some(entity)
        })
        .expect("baseline probe should expose public storage");
    world
        .get_mut::<Inventory>(public_storage)
        .expect("baseline probe public storage should expose inventory")
        .add_stable(raw_fish, 12);
    world
        .get_mut::<Inventory>(public_storage)
        .expect("baseline probe public storage should expose inventory")
        .add_stable(barley_sheaf, 6);

    let citizens = world
        .query_filtered::<Entity, With<crate::gameplay::settlement::Citizen>>()
        .iter(world)
        .filter(|entity| {
            world
                .get::<BelongsToSettlement>(*entity)
                .is_some_and(|belongs_to| belongs_to.settlement() == settlement)
        })
        .collect::<Vec<_>>();
    for citizen in citizens {
        let mut entity = world
            .get_entity_mut(citizen)
            .expect("baseline probe should keep settlement citizens alive");
        entity
            .insert(CurrentIntention::Idle)
            .insert(PlanRefreshState::Required)
            .remove::<CurrentActivityPlan>()
            .remove::<ActiveTimedPrimitive>()
            .remove::<MoveToTarget>()
            .remove::<NavigationRoute>();
        let mut needs = entity
            .get_mut::<Needs>()
            .expect("baseline probe citizens should expose needs");
        needs.get_mut(need_ids::HUNGER).max = 3_000.0;
        needs.get_mut(need_ids::HUNGER).critical_threshold = 2_400.0;
        needs.get_mut(need_ids::HUNGER).current = 0.0;
        needs.get_mut(need_ids::REST).max = 3_000.0;
        needs.get_mut(need_ids::REST).critical_threshold = 2_400.0;
        needs.get_mut(need_ids::REST).current = 0.0;
    }

    let drying_rack = sandbox_drying_rack(world, settlement);
    crate::gameplay::economy::mark_dirty_settlement_storage_summaries(world, [settlement]);
    crate::gameplay::economy::run_storage_summary_runtime(world);
    crate::gameplay::settlement::mark_jobs_planning_inputs_dirty_entities(
        world,
        [settlement, public_storage, drying_rack],
    );
}

fn trace_shows_fishing_harvest(
    report: &crate::gameplay::testing::autonomy::SettlementAutonomyReport,
) -> bool {
    let mut first_seen = BTreeMap::<String, u32>::new();
    for entry in &report.trace {
        for stock in &entry.renewable_food_stock {
            if !stock.label.contains("Fishing") {
                continue;
            }
            let baseline = first_seen
                .entry(stock.label.clone())
                .or_insert(stock.remaining);
            if stock.remaining < *baseline {
                return true;
            }
        }
    }
    false
}

fn trace_shows_ready_meal_access(
    report: &crate::gameplay::testing::autonomy::SettlementAutonomyReport,
) -> bool {
    report.trace.windows(2).any(|window| {
        let previous = &window[0];
        let current = &window[1];
        current.max_hunger < previous.max_hunger
            && (previous.ready_food_owned > 0
                || previous.stranded_output_ready_owned > 0
                || current.ready_food_owned > 0
                || current.stranded_output_ready_owned > 0)
    })
}

fn configure_sandbox_crafters_hut_deadlock_probe(app: &mut App, settlement: Entity) {
    crate::gameplay::testing::runtime::run_update_step(app);

    let world = app.world_mut();
    let sticks = authored_resource_id(world, "sticks");
    let stone = authored_resource_id(world, "stone");
    let stone_axe = authored_resource_id(world, "stone_axe");

    world
        .entity_mut(settlement)
        .insert(SettlementBuildQueue::default())
        .remove::<ScenarioProgressionState>();

    let site_entities = world
        .query_filtered::<(Entity, &BelongsToSettlement), With<crate::gameplay::settlement::ConstructionSite>>()
        .iter(world)
        .filter_map(|(entity, belongs_to)| {
            (belongs_to.settlement() == settlement).then_some(entity)
        })
        .collect::<Vec<_>>();
    for entity in site_entities {
        assert!(world.despawn(entity));
    }

    apply_unlock(
        &mut world.get_mut::<SettlementUnlockState>(settlement).unwrap(),
        STORAGE,
    );
    apply_unlock(
        &mut world.get_mut::<SettlementUnlockState>(settlement).unwrap(),
        PRIMITIVE_CRAFTING,
    );

    let mut targets = world
        .get_mut::<SettlementResourceTargets>(settlement)
        .expect("sandbox probe should have settlement targets");
    let resources = targets
        .iter()
        .map(|(resource, _)| resource)
        .collect::<Vec<_>>();
    for resource in resources {
        targets.set(resource, 0);
    }
    targets.set_reserve_days(0);
    targets.set_birth_reserve_days(0);
    targets.set(stone_axe, 1);

    let crafters_hut = world
        .query_filtered::<(Entity, &BelongsToSettlement, &Building), With<Building>>()
        .iter(world)
        .find_map(|(entity, belongs_to, building)| {
            (belongs_to.settlement() == settlement
                && building.content_id().as_str() == "crafters_hut")
                .then_some(entity)
        })
        .expect("sandbox probe should include the authored crafter's hut");
    let buffer_entities = world
        .get::<crate::gameplay::construction::workstation::WorkstationBufferEntities>(crafters_hut)
        .copied()
        .expect("sandbox crafter's hut should materialize workstation buffers");
    let input_capacity = world
        .get::<crate::gameplay::construction::components::WorkstationCapacity>(crafters_hut)
        .expect("sandbox crafter's hut should have workstation capacity")
        .input_buffer_capacity;
    {
        let mut input_inventory = world.get_mut::<Inventory>(buffer_entities.input()).unwrap();
        let existing_sticks = input_inventory.amount(sticks);
        if existing_sticks > 0 {
            let _ = input_inventory.remove(sticks, existing_sticks);
        }
        input_inventory.add_stable(sticks, input_capacity);
    }

    let public_storage_entities = world
        .query::<(Entity, &BelongsToSettlement, &StorageAccess)>()
        .iter(world)
        .filter_map(|(entity, belongs_to, access)| {
            (belongs_to.settlement() == settlement && *access == StorageAccess::Public)
                .then_some(entity)
        })
        .collect::<Vec<_>>();
    let storage = *public_storage_entities
        .first()
        .expect("sandbox probe should have public storage");
    for entity in public_storage_entities {
        let mut inventory = world.get_mut::<Inventory>(entity).unwrap();
        for resource in [sticks, stone, stone_axe] {
            let amount = inventory.amount(resource);
            if amount > 0 {
                let _ = inventory.remove(resource, amount);
            }
        }
    }
    world
        .get_mut::<Inventory>(storage)
        .unwrap()
        .add_stable(stone, 1);

    crate::gameplay::economy::mark_dirty_settlement_storage_summaries(world, [settlement]);
    crate::gameplay::settlement::mark_jobs_planning_inputs_dirty_entities(
        world,
        [settlement, storage, crafters_hut, buffer_entities.input()],
    );
}

#[test]
fn sandbox_no_ready_food_raw_stock_probe_prefers_processing_over_new_procurement() {
    let mut app = bootstrapped_gameplay_app_with_authored_start(scenario_ids::SANDBOX);
    let settlement = {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<PlayerControlledSettlement>>()
            .single(world)
            .expect("sandbox baseline should keep one player settlement")
    };
    configure_no_ready_food_raw_stock_baseline_probe(&mut app, settlement);

    let mut snapshots = Vec::new();
    for _ in 0..30 {
        GameplayStepDriver::new(&mut app).run_gameplay_loop_step(Duration::from_secs(1));
        snapshots.push(collect_no_ready_food_raw_stock_baseline_snapshot(
            &mut app, settlement,
        ));
    }
    let initial_job_set = snapshots
        .first()
        .expect("probe should record the first post-setup second");
    let baseline_context = format!("snapshots={snapshots:#?}");
    let first_processing_claim = snapshots
        .iter()
        .position(|snapshot| snapshot.claimed_processing_jobs > 0);
    let first_processing_progress = snapshots.iter().position(|snapshot| {
        snapshot.raw_fish_owned < initial_job_set.raw_fish_owned
            || snapshot.barley_sheaf_owned < initial_job_set.barley_sheaf_owned
            || snapshot.barley_grain_owned > initial_job_set.barley_grain_owned
            || snapshot.total_ready_food_owned > initial_job_set.total_ready_food_owned
    });
    assert_eq!(
        initial_job_set.ready_food_owned, 0,
        "baseline should begin with no ready meals in owned storage; {baseline_context}"
    );
    assert_eq!(
        initial_job_set.raw_fish_owned, 12,
        "baseline should keep the seeded raw fish untouched before workers start processing; {baseline_context}"
    );
    assert_eq!(
        initial_job_set.barley_sheaf_owned, 6,
        "baseline should keep the seeded barley sheaves in storage before threshing starts; {baseline_context}"
    );
    assert!(
        initial_job_set
            .food_work
            .planning
            .food_demand
            .recipe_runs
            .iter()
            .any(|recipe| recipe.recipe == "cook_fish" && recipe.runs > 0),
        "baseline should record viable cook_fish demand from stored raw fish; {baseline_context}"
    );
    assert!(
        initial_job_set
            .food_work
            .planning
            .food_demand
            .recipe_runs
            .iter()
            .any(|recipe| recipe.recipe == "thresh_barley_sheaves" && recipe.runs > 0),
        "baseline should record viable thresh_barley_sheaves demand from stored sheaves; {baseline_context}"
    );
    assert!(
        initial_job_set
            .food_work
            .planning
            .materialized_jobs
            .iter()
            .any(|job| {
                job.kind == JobKind::HaulToWorkstationInput
                    && job.recipe.as_deref() == Some("cook_fish")
            }),
        "baseline diagnostics should expose the materialized cook_fish input-haul jobs with priority inputs; {baseline_context}"
    );
    assert!(
        initial_job_set.actionable_processing_jobs > 0,
        "baseline should expose actionable processing jobs before the worker decision cycle; {baseline_context}"
    );
    assert!(
        initial_job_set.actionable_raw_procurement_jobs > 0,
        "baseline should expose raw procurement jobs competing for the same hunger pressure; {baseline_context}"
    );
    assert_eq!(
        initial_job_set.claimed_processing_jobs, 0,
        "baseline should show that the first worker-choice pass does not claim processing work yet; {baseline_context}"
    );
    assert!(
        first_processing_claim.is_some(),
        "the settlement should claim urgent food-processing work within the probe window; {baseline_context}"
    );
    assert!(
        first_processing_progress.is_some(),
        "the probe should observe owned raw food turning into intermediate or ready food; {baseline_context}"
    );
    assert!(
        snapshots
            .iter()
            .take(
                first_processing_progress
                    .unwrap_or(snapshots.len())
                    .saturating_add(1)
            )
            .all(|snapshot| {
                snapshot.claimed_raw_procurement_jobs <= snapshot.claimed_processing_jobs
            }),
        "owned raw-stock processing should stay at least as active as new fishing or hunting until food progress is visible; {baseline_context}"
    );
    assert!(
        snapshots.iter().skip(1).any(|snapshot| {
            snapshot.barley_grain_owned > initial_job_set.barley_grain_owned
                || snapshot.total_ready_food_owned > initial_job_set.total_ready_food_owned
        }),
        "the probe should show threshing or ready-food access progress, not just raw stock disappearing; {baseline_context}"
    );
    assert!(
        snapshots
            .iter()
            .skip(first_processing_claim.unwrap_or(0))
            .all(|snapshot| {
                let idle_workers = snapshot.food_work.open_job_stage.idle_fallback.idle_workers;
                idle_workers == 0
                    || snapshot.claimed_processing_jobs > 0
                    || snapshot.actionable_processing_jobs == 0
                    || snapshot.blocked_jobs > 0
            }),
        "idle workers should only persist once processing is already occupied, exhausted, or blocked; {baseline_context}"
    );
    assert!(
        snapshots.iter().all(|snapshot| {
            snapshot.blocked_jobs == 0
                || !snapshot.food_work.blocked_job_reasons.is_empty()
                || snapshot
                    .food_work
                    .food_diagnostics
                    .as_ref()
                    .is_some_and(|food| food.blocker.is_some())
        }),
        "the probe should report blocker diagnostics whenever food work cannot progress cleanly; {baseline_context}"
    );
}

#[test]
fn sandbox_no_ready_food_raw_stock_probe_keeps_terminal_job_history_separate_from_live_work() {
    let mut app = bootstrapped_gameplay_app_with_authored_start(scenario_ids::SANDBOX);
    let settlement = {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<PlayerControlledSettlement>>()
            .single(world)
            .expect("sandbox baseline should keep one player settlement")
    };
    configure_no_ready_food_raw_stock_baseline_probe(&mut app, settlement);

    let mut final_snapshot = None;
    for _ in 0..30 {
        GameplayStepDriver::new(&mut app).run_gameplay_loop_step(Duration::from_secs(1));
        final_snapshot = Some(collect_no_ready_food_raw_stock_baseline_snapshot(
            &mut app, settlement,
        ));
    }
    let final_snapshot = final_snapshot.expect("probe should collect a final baseline snapshot");
    let baseline_context = format!("final_snapshot={final_snapshot:#?}");

    assert!(
        final_snapshot.historical_completed_jobs > 0
            || final_snapshot.historical_cancelled_jobs > 0,
        "the sandbox food-work baseline should surface any terminal job history explicitly; {baseline_context}"
    );
    assert!(
        final_snapshot.open_jobs + final_snapshot.claimed_jobs + final_snapshot.blocked_jobs > 0,
        "live food-work state should still be read from non-terminal jobs, not inferred from historical terminal entities; {baseline_context}"
    );
    assert!(
        final_snapshot.blocked_jobs == 0
            || !final_snapshot.food_work.blocked_job_reasons.is_empty(),
        "when live work is blocked, the baseline should report current blocker reasons separately from historical terminal counts; {baseline_context}"
    );
}

const SANDBOX_SCOUTING_TARGET_POSITION: GridPosition = GridPosition::new(23, 11);
const SANDBOX_SCOUTING_INITIAL_DISCOVERY: GridRect = GridRect::new(10, 8, 10, 10);
const SANDBOX_SCOUTING_SECONDS: u32 = 120;
const SANDBOX_SCOUTING_RUNS: usize = 3;

fn configure_sandbox_scouting_source_probe(app: &mut App, settlement: Entity) {
    crate::gameplay::testing::runtime::run_update_step(app);

    let world = app.world_mut();
    let stone = authored_resource_id(world, "stone");
    world
        .resource_mut::<WorldExplorationPolicy>()
        .citizen_reveal_radius = 1;

    world
        .entity_mut(settlement)
        .insert(SettlementBuildQueue::default())
        .remove::<ScenarioProgressionState>();

    let site_entities = world
        .query_filtered::<(Entity, &BelongsToSettlement), With<crate::gameplay::settlement::ConstructionSite>>()
        .iter(world)
        .filter_map(|(entity, belongs_to)| {
            (belongs_to.settlement() == settlement).then_some(entity)
        })
        .collect::<Vec<_>>();
    for entity in site_entities {
        assert!(world.despawn(entity));
    }

    let job_entities = world
        .query_filtered::<(Entity, &BelongsToSettlement), With<SettlementJob>>()
        .iter(world)
        .filter_map(|(entity, belongs_to)| {
            (belongs_to.settlement() == settlement).then_some(entity)
        })
        .collect::<Vec<_>>();
    for entity in job_entities {
        assert!(world.despawn(entity));
    }

    let citizens = world
        .query_filtered::<(Entity, &BelongsToSettlement), With<crate::gameplay::settlement::Citizen>>()
        .iter(world)
        .filter_map(|(entity, belongs_to)| {
            (belongs_to.settlement() == settlement).then_some(entity)
        })
        .collect::<Vec<_>>();
    for citizen in citizens {
        let mut entity = world
            .get_entity_mut(citizen)
            .expect("sandbox scouting probe should keep settlement citizens alive");
        entity
            .insert(CurrentIntention::Idle)
            .insert(PlanRefreshState::Required)
            .remove::<CurrentActivityPlan>()
            .remove::<ActiveTimedPrimitive>()
            .remove::<MoveToTarget>()
            .remove::<NavigationRoute>();
        if let Some(mut needs) = entity.get_mut::<Needs>() {
            needs.get_mut(need_ids::HUNGER).max = 3_000.0;
            needs.get_mut(need_ids::HUNGER).critical_threshold = 2_400.0;
            needs.get_mut(need_ids::HUNGER).current = 0.0;
            needs.get_mut(need_ids::REST).max = 3_000.0;
            needs.get_mut(need_ids::REST).critical_threshold = 2_400.0;
            needs.get_mut(need_ids::REST).current = 0.0;
        }
    }

    let harvest_facets = world
        .query::<(Entity, &HarvestFacetOf)>()
        .iter(world)
        .map(|(entity, owner)| (entity, owner.owner()))
        .collect::<Vec<_>>();
    let resource_nodes = world
        .query_filtered::<Entity, With<ResourceNode>>()
        .iter(world)
        .collect::<Vec<_>>();
    for (facet, owner) in harvest_facets {
        if resource_nodes.contains(&owner) {
            assert!(world.despawn(facet));
        }
    }
    for entity in resource_nodes {
        assert!(world.despawn(entity));
    }
    for entity in world
        .query_filtered::<Entity, Or<(With<Wildlife>, With<Carcass>, With<PendingWholeNodeRespawn>)>>()
        .iter(world)
        .collect::<Vec<_>>()
    {
        assert!(world.despawn(entity));
    }

    {
        let resource_catalog = world
            .resource::<crate::gameplay::economy::ResourceCatalog>()
            .clone();
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("sandbox scouting probe should expose settlement targets");
        *targets = SettlementResourceTargets::dormant_outpost(&resource_catalog);
        targets.set(stone, 12);
        targets.set_reserve_days(0);
        targets.set_birth_reserve_days(0);
    }

    let mut inventories = world.query::<(&BelongsToSettlement, &mut Inventory)>();
    for (belongs_to, mut inventory) in inventories.iter_mut(world) {
        if belongs_to.settlement() != settlement {
            continue;
        }
        let amount = inventory.amount(stone);
        if amount > 0 {
            let _ = inventory.remove(stone, amount);
        }
    }

    crate::gameplay::world::testing::exploration::reveal_rect_for_tests(
        world,
        SANDBOX_SCOUTING_INITIAL_DISCOVERY,
    );
    assert!(
        !world
            .resource::<WorldExplorationState>()
            .static_source_is_known(SANDBOX_SCOUTING_TARGET_POSITION),
        "sandbox scouting probe should begin with the stone source hidden behind fog"
    );

    let target_node = SettlementFixtureBuilder::existing(world, settlement).authored_resource_node(
        SANDBOX_SCOUTING_TARGET_POSITION,
        "stone_outcrop_harvest",
        48,
    );

    crate::gameplay::economy::mark_dirty_settlement_storage_summaries(world, [settlement]);
    crate::gameplay::economy::run_storage_summary_runtime(world);
    crate::gameplay::settlement::mark_jobs_planning_inputs_dirty_entities(
        world,
        [settlement, target_node],
    );
}

fn settlement_non_terminal_harvest_jobs(world: &mut World, settlement: Entity) -> usize {
    world
        .query::<(&BelongsToSettlement, &JobKind, &JobLifecycle)>()
        .iter(world)
        .filter(|(belongs_to, kind, lifecycle)| {
            belongs_to.settlement() == settlement
                && **kind == JobKind::Harvest
                && !matches!(
                    **lifecycle,
                    JobLifecycle::Completed | JobLifecycle::Cancelled
                )
        })
        .count()
}

fn settlement_roamers(world: &mut World, settlement: Entity) -> usize {
    world
        .query_filtered::<(
            &BelongsToSettlement,
            &CurrentIntention,
            Option<&CurrentActivityPlan>,
        ), With<crate::gameplay::settlement::Citizen>>()
        .iter(world)
        .filter(|(belongs_to, intention, plan)| {
            belongs_to.settlement() == settlement
                && (**intention == CurrentIntention::Roam
                    || plan.is_some_and(|plan| plan.owner() == ActivityPlanOwner::Roam))
        })
        .count()
}

fn settlement_citizen_positions(
    world: &mut World,
    settlement: Entity,
) -> Vec<(Entity, GridPosition)> {
    world
        .query_filtered::<(Entity, &BelongsToSettlement, &GridPosition), With<crate::gameplay::settlement::Citizen>>()
        .iter(world)
        .filter_map(|(entity, belongs_to, position)| {
            (belongs_to.settlement() == settlement).then_some((entity, *position))
        })
        .collect()
}

fn settlement_citizen_physical_positions(
    world: &mut World,
    settlement: Entity,
) -> Vec<(Entity, Vec2)> {
    world
        .query_filtered::<(Entity, &BelongsToSettlement, &PhysicalPosition), With<crate::gameplay::settlement::Citizen>>()
        .iter(world)
        .filter_map(|(entity, belongs_to, position)| {
            (belongs_to.settlement() == settlement).then_some((entity, position.0))
        })
        .collect()
}

fn any_citizen_moved_from_start(
    world: &mut World,
    starting_positions: &[(Entity, GridPosition)],
) -> bool {
    starting_positions
        .iter()
        .any(|(citizen, starting_position)| {
            world.get::<GridPosition>(*citizen).copied() != Some(*starting_position)
        })
}

fn any_citizen_moved_physically_from_start(
    world: &mut World,
    starting_positions: &[(Entity, Vec2)],
) -> bool {
    starting_positions
        .iter()
        .any(|(citizen, starting_position)| {
            world
                .get::<PhysicalPosition>(*citizen)
                .is_some_and(|current| current.0 != *starting_position)
        })
}

#[test]
fn sandbox_scenario_completes_a_live_hunt_during_the_first_two_minutes() {
    run_sandbox_live_hunt_acceptance_probe(SANDBOX_ACCEPTANCE_SECONDS);
}

#[test]
fn sandbox_scenario_reaches_far_stone_pressure_during_the_first_two_minutes() {
    run_sandbox_expansion_pressure_acceptance_probe(SANDBOX_ACCEPTANCE_SECONDS);
}

#[test]
fn sandbox_hidden_stone_source_requires_scouting_before_harvest_jobs_exist() {
    let mut first_harvest_seconds = Vec::with_capacity(SANDBOX_SCOUTING_RUNS);

    for _run in 0..SANDBOX_SCOUTING_RUNS {
        let mut app = bootstrapped_gameplay_app_with_authored_start(scenario_ids::SANDBOX);
        let settlement = {
            let world = app.world_mut();
            world
                .query_filtered::<Entity, With<PlayerControlledSettlement>>()
                .single(world)
                .expect("sandbox scouting probe should keep one player settlement")
        };
        configure_sandbox_scouting_source_probe(&mut app, settlement);

        let starting_positions = settlement_citizen_positions(app.world_mut(), settlement);
        let starting_physical_positions =
            settlement_citizen_physical_positions(app.world_mut(), settlement);
        let mut discovery_second = None;
        let mut first_harvest_second = None;
        let mut observed_roam_before_discovery = false;
        let mut observed_movement_before_discovery = false;

        for second in 1..=SANDBOX_SCOUTING_SECONDS {
            GameplayStepDriver::new(&mut app).run_gameplay_loop_step(Duration::from_secs(1));

            let source_known = app
                .world()
                .resource::<WorldExplorationState>()
                .static_source_is_known(SANDBOX_SCOUTING_TARGET_POSITION);
            let harvest_jobs = settlement_non_terminal_harvest_jobs(app.world_mut(), settlement);

            if !source_known {
                assert_eq!(
                    harvest_jobs, 0,
                    "sandbox scouting probe should not create harvest jobs before discovery (second {second})"
                );
                observed_roam_before_discovery |=
                    settlement_roamers(app.world_mut(), settlement) > 0;
                observed_movement_before_discovery |=
                    any_citizen_moved_from_start(app.world_mut(), &starting_positions)
                        || any_citizen_moved_physically_from_start(
                            app.world_mut(),
                            &starting_physical_positions,
                        );
                continue;
            }

            discovery_second.get_or_insert(second);
            if harvest_jobs > 0 {
                first_harvest_second.get_or_insert(second);
                break;
            }
        }

        let discovery_second = discovery_second
            .expect("sandbox scouting probe should discover the hidden stone source");
        let first_harvest_second = first_harvest_second.expect(
            "sandbox scouting probe should create harvest jobs after the hidden stone source is discovered",
        );
        first_harvest_seconds.push(first_harvest_second);

        assert!(
            observed_roam_before_discovery || observed_movement_before_discovery,
            "sandbox scouting probe should show roaming or movement before the hidden source is discovered"
        );
        assert!(
            first_harvest_second >= discovery_second,
            "sandbox scouting probe should not create harvest jobs before discovery"
        );
    }

    assert!(
        first_harvest_seconds
            .iter()
            .all(|second| *second <= SANDBOX_SCOUTING_SECONDS),
        "sandbox scouting probe should reach hidden-source harvest within the probe window: {first_harvest_seconds:?}"
    );
}

#[test]
fn sandbox_crafters_hut_probe_recovers_from_full_sticks_and_crafts_a_stone_axe() {
    let mut probe = run_scenario_autonomy_probe(
        ScenarioAutonomyProbeSpec::new(scenario_ids::SANDBOX, 120)
            .with_setup(configure_sandbox_crafters_hut_deadlock_probe)
            .with_diagnostic_label("sandbox-crafters-hut-deadlock"),
    );
    let world = probe.app.world_mut();
    let settlement = world
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(world)
        .expect("sandbox probe should keep one player settlement");
    let stone_axe = authored_resource_id(world, "stone_axe");

    assert_eq!(
        probe.report.diagnostic_label,
        Some("sandbox-crafters-hut-deadlock")
    );
    assert!(
        probe.report.runtime_invariant_failure.is_none(),
        "{}",
        probe.report.failure_message(
            "sandbox crafter's hut probe should stay stable while recovering from full sticks"
        )
    );
    assert!(
        settlement_owned_inventory_amount(world, settlement, stone_axe) > 0,
        "{}",
        probe.report.failure_message(
            "sandbox crafter's hut probe should craft and store a stone axe from the full-sticks setup"
        )
    );
}

#[test]
fn sandbox_food_preservation_probe_tracks_passive_drying_and_output_availability() {
    let mut probe = run_sandbox_food_preservation_probe();
    let report = &probe.report;
    let entry = report
        .trace
        .iter()
        .find(|entry| {
            entry.passive_unattended_workbench_slots >= 1
                && entry.active_unattended_workstation_workers == 0
                && entry.claimed_non_recipe_jobs > 0
        })
        .unwrap_or_else(|| {
            panic!(
                "{}",
                report.failure_message(
                    "sandbox food preservation probe should record unattended drying slots while workers stay busy on other claimed jobs",
                )
            )
        });

    assert_eq!(report.diagnostic_label, Some("sandbox-food-preservation"));
    assert!(
        report.runtime_invariant_failure.is_none(),
        "{}",
        report.failure_message(
            "sandbox food preservation probe should stay stable while unattended drying throughput runs",
        )
    );
    assert!(
        report
            .trace
            .iter()
            .any(|entry| entry.ready_to_unload_unattended_workbench_slots > 0),
        "{}",
        report.failure_message(
            "sandbox food preservation probe should observe unattended drying slots becoming ready to unload",
        )
    );
    assert!(
        !report
            .trace
            .iter()
            .any(|entry| entry.starvation_deaths > 0 && entry.stranded_output_ready_owned > 0),
        "{}",
        report.failure_message(
            "sandbox food preservation probe should not record starvation while ready meals remain accessible in workstation output",
        )
    );
    assert!(
        report.trace.iter().all(|entry| entry.starvation_deaths == 0),
        "{}",
        report.failure_message(
            "sandbox food preservation probe should not record starvation while the fish preservation pipeline is active",
        )
    );

    let world = probe.app.world_mut();
    let settlement = world
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(world)
        .expect("sandbox food preservation probe should keep one player settlement");
    let drying_rack = sandbox_drying_rack(world, settlement);
    let dried_fish = authored_resource_id(world, "dried_fish");
    let output_dried_fish = world
        .get::<crate::gameplay::construction::workstation::WorkstationBufferEntities>(drying_rack)
        .and_then(|buffers| world.get::<Inventory>(buffers.output()))
        .map(|inventory| inventory.amount(dried_fish))
        .unwrap_or_default();
    let public_dried_fish = world
        .query::<(&BelongsToSettlement, &Inventory, &StorageAccess)>()
        .iter(world)
        .filter(|(belongs_to, _inventory, access)| {
            belongs_to.settlement() == settlement && **access == StorageAccess::Public
        })
        .map(|(_belongs_to, inventory, _access)| inventory.amount(dried_fish))
        .sum::<u32>();

    assert!(
        output_dried_fish > 0 || public_dried_fish > 0,
        "{}",
        report.failure_message(
            "sandbox food preservation probe should leave dried fish available in output or public storage after unattended unloading",
        )
    );
    assert!(entry.ready_to_unload_unattended_workbench_slots <= 6);
}

#[test]
fn sandbox_fish_cascade_probe_covers_output_access_without_starvation() {
    let probe = run_sandbox_fish_cascade_probe();
    let report = &probe.report;

    assert_eq!(report.diagnostic_label, Some("sandbox-fish-cascade"));
    assert!(
        report.runtime_invariant_failure.is_none(),
        "{}",
        report.failure_message(
            "sandbox fish cascade probe should stay stable while hunger relief depends on workstation fish output",
        )
    );
    assert!(
        report.trace.iter().all(|entry| entry.starvation_deaths == 0),
        "{}",
        report.failure_message(
            "sandbox fish cascade probe should not record starvation while the fish cascade stays active",
        )
    );
    assert!(
        trace_shows_fishing_harvest(report),
        "{}",
        report.failure_message(
            "sandbox fish cascade probe should naturally harvest at least one fishing source",
        )
    );
    assert!(
        report
            .trace
            .iter()
            .any(|entry| entry.stranded_output_ready_owned > 0 || entry.stable_food_owned > 0),
        "{}",
        report.failure_message(
            "sandbox fish cascade probe should observe cooked or dried fish meals in workstation output or storage",
        )
    );
    assert!(
        trace_shows_ready_meal_access(report),
        "{}",
        report.failure_message(
            "sandbox fish cascade probe should observe hunger relief while ready fish meals are reachable",
        )
    );
    assert!(
        report
            .trace
            .iter()
            .all(|entry| !(entry.starvation_deaths > 0 && entry.stranded_output_ready_owned > 0)),
        "{}",
        report.failure_message(
            "sandbox fish cascade probe should not record starvation while ready meals remain accessible in workstation output",
        )
    );
    assert!(
        report.trace.iter().all(|entry| {
            entry.blocked_workstation_output_jobs == 0
                || !entry.blocked_job_reasons.is_empty()
        }),
        "{}",
        report.failure_message(
            "sandbox fish cascade probe should record blocker reasons whenever workstation output hauling stalls",
        )
    );
}

#[test]
fn sandbox_food_stability_holds_for_two_minutes() {
    run_sandbox_food_stability_acceptance_probe(SANDBOX_ACCEPTANCE_SECONDS);
}

#[test]
#[ignore = "opt-in five-minute deterministic soak for tuning runs via `just soak sandbox`"]
fn sandbox_five_minute_soak_emits_autonomy_trace_artifact() {
    let probe = run_sandbox_five_minute_soak_probe();

    if !probe.report.death_reasons.is_empty() {
        eprintln!("death_reasons: {:?}", probe.report.death_reasons);
    }

    let artifact_path = probe
        .emit_requested_artifact()
        .expect("sandbox soak should request a trace artifact")
        .expect("sandbox soak should write a trace artifact");
    assert!(artifact_path.starts_with(std::env::temp_dir()));
    assert!(
        artifact_path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .contains("sandbox-five-minute-soak")
    );
}

#[test]
fn sandbox_medium_duration_regression_probe_stays_stable_through_first_winter() {
    let probe = run_sandbox_medium_duration_regression_probe();
    let season_state = *probe.app.world().resource::<WorldSeasonState>();

    assert_eq!(probe.report.seconds_simulated, SANDBOX_FIRST_WINTER_SECONDS);
    assert_eq!(
        probe.report.diagnostic_label,
        Some("sandbox-medium-regression")
    );
    assert_eq!(season_state.current(), Season::Winter);
    assert_eq!(season_state.next_season(), Season::Spring);
    assert!(probe.report.runtime_invariant_failure.is_none());
    assert!(probe.report.observed(AutonomySignal::StonePressureReached));
    assert!(probe.report.observed(AutonomySignal::HuntCompleted));
    assert!(probe.report.final_stable_food_owned > 0);
    assert!(probe.report.counters.peak_active_hunt_jobs >= 1);
    assert!(probe.report.counters.peak_stone_pressure_nodes_reached >= 1);
}

#[test]
fn sandbox_forest_lifecycle_probe_recovers_a_depleted_apple_tree() {
    let mut probe = run_sandbox_forest_lifecycle_recovery_probe();
    let apple_tree_kind = crate::gameplay::economy::test_support::test_node_kind("apple_tree");
    assert!(
        probe
            .report
            .observed(AutonomySignal::ForestLifecycleRecoveryStarted)
    );
    assert!(
        probe
            .report
            .observed(AutonomySignal::ForestLifecycleRecovered)
    );
    assert_eq!(
        probe.report.diagnostic_label,
        Some("sandbox-forest-lifecycle-recovery")
    );
    let world = probe.app.world_mut();
    let live_stage = world
        .query::<(&ResourceNodeKind, &GridPosition, &ForestLifecycleStage)>()
        .iter(world)
        .find_map(|(kind, position, stage)| {
            (*kind == apple_tree_kind && *position == GridPosition::new(30, 16)).then_some(*stage)
        });
    let has_pending = world
        .query::<&PendingWholeNodeRespawn>()
        .iter(world)
        .any(|pending| {
            pending.kind() == apple_tree_kind && pending.position() == GridPosition::new(30, 16)
        });

    assert!(
        live_stage.is_some() || has_pending,
        "sandbox probe should leave the apple-tree lifecycle slot live or recovering"
    );
    assert!(
        !matches!(live_stage, Some(ForestLifecycleStage::Mature)) || !has_pending,
        "mature apple trees should not keep a pending forest lifecycle transition"
    );
}

#[test]
fn sandbox_cultivated_field_probe_completes_a_full_barley_loop_and_reseeds() {
    let probe = run_sandbox_cultivated_field_year_probe();
    let report = &probe.report;

    report.expect_signal(
        AutonomySignal::FieldPlowed,
        "sandbox field-year probe never plowed the seeded barley field",
    );
    report.expect_signal(
        AutonomySignal::FieldSown,
        "sandbox field-year probe never sowed the seeded barley field",
    );
    report.expect_signal(
        AutonomySignal::FieldHarvestReady,
        "sandbox field-year probe never reached harvest-ready barley",
    );
    report.expect_signal(
        AutonomySignal::FieldHarvested,
        "sandbox field-year probe never harvested the seeded barley field",
    );
    report.expect_signal(
        AutonomySignal::FieldSheavesStored,
        "sandbox field-year probe never stored cultivated barley sheaves",
    );
    report.expect_signal(
        AutonomySignal::GrainThreshed,
        "sandbox field-year probe never threshed barley grain",
    );
    report.expect_no_deaths(
        "sandbox field-year probe should keep the settlement alive through the seasonal loop",
    );

    assert_eq!(
        report.diagnostic_label,
        Some("sandbox-cultivated-field-year")
    );
    assert!(
        report.runtime_invariant_failure.is_none(),
        "{}",
        report.failure_message(
            "sandbox field-year probe should not trip runtime invariants while farming runs",
        )
    );

    let first_signal_second = |signal: AutonomySignal, reason: &str| {
        report
            .signal_seconds(signal)
            .into_iter()
            .next()
            .unwrap_or_else(|| panic!("{}", report.failure_message(reason)))
    };
    let later_signal_second = |signal: AutonomySignal, after_second: u32, reason: &str| {
        report
            .signal_seconds(signal)
            .into_iter()
            .find(|second| *second > after_second)
            .unwrap_or_else(|| panic!("{}", report.failure_message(reason)))
    };
    let signal_at_or_after = |signal: AutonomySignal, after_second: u32, reason: &str| {
        report
            .signal_seconds(signal)
            .into_iter()
            .find(|second| *second >= after_second)
            .unwrap_or_else(|| panic!("{}", report.failure_message(reason)))
    };

    let first_plowed = first_signal_second(
        AutonomySignal::FieldPlowed,
        "sandbox field-year probe should report the first plowing milestone",
    );
    let first_sown = first_signal_second(
        AutonomySignal::FieldSown,
        "sandbox field-year probe should report the first sowing milestone",
    );
    let first_harvest_ready = first_signal_second(
        AutonomySignal::FieldHarvestReady,
        "sandbox field-year probe should report the first harvest-ready milestone",
    );
    let first_harvested = first_signal_second(
        AutonomySignal::FieldHarvested,
        "sandbox field-year probe should report the first harvest milestone",
    );
    let first_sheaves_stored = first_signal_second(
        AutonomySignal::FieldSheavesStored,
        "sandbox field-year probe should report the first sheaf-storage milestone",
    );
    let second_sow = later_signal_second(
        AutonomySignal::FieldSown,
        first_harvested,
        "sandbox field-year probe should sow the same barley field again after the first harvest",
    );
    let thresh_after_harvest = signal_at_or_after(
        AutonomySignal::GrainThreshed,
        first_sheaves_stored,
        "sandbox field-year probe should thresh cultivated sheaves after harvest so the next sowing has seed",
    );

    assert!(
        first_plowed <= first_sown,
        "{}",
        report.failure_message(
            "sandbox field-year probe should not sow before the field is first plowed",
        )
    );
    assert!(
        first_sown <= first_harvest_ready,
        "{}",
        report.failure_message(
            "sandbox field-year probe should not reach harvest-ready barley before the first sowing completes",
        )
    );
    assert!(
        first_harvest_ready <= first_harvested,
        "{}",
        report.failure_message(
            "sandbox field-year probe should not harvest before the barley becomes harvest-ready",
        )
    );
    assert!(
        first_harvested <= first_sheaves_stored,
        "{}",
        report.failure_message(
            "sandbox field-year probe should store cultivated sheaves after harvesting them",
        )
    );
    assert!(
        first_harvested < second_sow,
        "{}",
        report.failure_message(
            "sandbox field-year probe should only reseed after the first field cycle completes",
        )
    );
    assert!(
        first_sheaves_stored <= thresh_after_harvest,
        "{}",
        report.failure_message(
            "sandbox field-year probe should thresh cultivated sheaves only after harvest storage replenishes them",
        )
    );
    assert!(
        thresh_after_harvest <= second_sow,
        "{}",
        report.failure_message(
            "sandbox field-year probe should thresh post-harvest barley before or during the second sowing pulse",
        )
    );
}

#[test]
fn sandbox_cellular_field_probe_proves_parallel_cell_work_and_partial_sowing() {
    const FIELD_LABEL: &str = "Cultivated Field 1";

    let probe = run_scenario_autonomy_probe(
        ScenarioAutonomyProbeSpec::new(scenario_ids::SANDBOX, 420)
            .with_setup(configure_sandbox_cellular_field_session_probe)
            .with_diagnostic_label("sandbox-cellular-field-autonomy"),
    );
    let report = &probe.report;
    let logged_plans = probe.app.world().resource::<LoggedPlans>().0.clone();

    report.expect_signal(
        AutonomySignal::FieldHarvested,
        "season sync failure: sandbox cellular field probe never harvested the partially sown barley field",
    );
    report.expect_signal(
        AutonomySignal::FieldSheavesStored,
        "storage deposit failure: sandbox cellular field probe never stored harvested barley sheaves",
    );
    report.expect_signal(
        AutonomySignal::GrainThreshed,
        "processing failure: sandbox cellular field probe never threshed barley grain back out of storage",
    );
    report.expect_no_deaths(
        "sandbox cellular field probe should keep the settlement alive while cellular farming runs",
    );

    assert_eq!(
        report.diagnostic_label,
        Some("sandbox-cellular-field-autonomy")
    );
    assert!(
        report.runtime_invariant_failure.is_none(),
        "{}",
        report.failure_message(
            "sandbox cellular field probe should not trip runtime invariants while cellular farming runs",
        )
    );

    logged_plans.iter().find(|plan| {
        plan.kind == LoggedPlanKind::FieldWork(FieldWorkStep::Sowing)
            && plan.owned_jobs_total >= 2
            && plan.apply_steps_total >= 2
            && plan.seed_pickups_total >= 2
            && plan.reservation_total > 0
            && plan.storage_moves_before_field_total < plan.apply_steps_total
    }).unwrap_or_else(|| {
        let sowing_plans = logged_plans
            .iter()
            .filter(|plan| plan.kind == LoggedPlanKind::FieldWork(FieldWorkStep::Sowing))
            .cloned()
            .collect::<Vec<_>>();
        panic!(
            "{}\nsowing_plans={sowing_plans:#?}",
            report.failure_message(
                "reservation materialization / movement failure: expected a sowing work session to reserve and carry multiple seed units with fewer storage trips than cells worked",
            ),
        )
    });

    let parallel_plowing = report.trace.iter().find(|entry| {
        let Some(field) = field_state(entry, FIELD_LABEL) else {
            return false;
        };
        let workers = entry
            .claimed_field_work
            .iter()
            .filter(|claim| {
                claim.field_label == FIELD_LABEL && claim.step == FieldWorkStep::Plowing
            })
            .map(|claim| claim.worker_label.as_str())
            .collect::<BTreeSet<_>>();
        let cells = entry
            .claimed_field_work
            .iter()
            .filter(|claim| {
                claim.field_label == FIELD_LABEL && claim.step == FieldWorkStep::Plowing
            })
            .map(|claim| (claim.target_cell.0.x, claim.target_cell.0.y))
            .collect::<BTreeSet<_>>();
        workers.len() >= 2 && cells.len() >= 2 && field.plowed_cells < field.total_cells
    });
    let parallel_plowing = parallel_plowing.unwrap_or_else(|| {
        panic!(
            "{}",
            report.failure_message(
                "job creation / reservation / movement failure: expected two workers to claim different plowing cells on the same field before plowing completed",
            )
        )
    });

    let partial_sowing = report.trace.iter().find(|entry| {
        field_state(entry, FIELD_LABEL).is_some_and(|field| {
            field.total_cells == 6 && field.sown_cells == 4 && field.sown_cells < field.total_cells
        })
    });
    let partial_sowing = partial_sowing.unwrap_or_else(|| {
        panic!(
            "{}",
            report.failure_message(
                "activity application / storage seed-pressure failure: limited barley grain should sow only four of six cells and leave the remainder pending",
            )
        )
    });

    let thresh_after_partial_sow = report
        .signal_seconds(AutonomySignal::GrainThreshed)
        .into_iter()
        .find(|second| *second >= partial_sowing.second)
        .unwrap_or_else(|| {
            panic!(
                "{}",
                report.failure_message(
                    "processing failure: expected the harvested cellular field output to reach threshing after the partial sow window",
                )
            )
        });

    let sowing_after_thresh = report.trace.iter().find(|entry| {
        entry.second >= thresh_after_partial_sow
            && (field_state(entry, FIELD_LABEL).is_some_and(|field| field.sown_cells > 4)
                || entry.claimed_field_work.iter().any(|claim| {
                    claim.field_label == FIELD_LABEL && claim.step == FieldWorkStep::Sowing
                }))
    });
    let sowing_after_thresh = sowing_after_thresh.unwrap_or_else(|| {
        panic!(
            "{}",
            report.failure_message(
                "season sync / storage deposit failure: harvested barley should return through storage and processing strongly enough to resume sowing pressure on the remaining cells",
            )
        )
    });

    assert!(
        parallel_plowing.second <= partial_sowing.second,
        "{}",
        report.failure_message(
            "movement / activity ordering failure: multi-worker field claims should appear before or during the limited-seed partial sow window",
        )
    );
    assert!(
        partial_sowing.second <= sowing_after_thresh.second,
        "{}",
        report.failure_message(
            "recovery failure: post-harvest sowing pressure should only appear after the limited-seed partial sow state is observed",
        )
    );
    assert!(
        parallel_plowing.second <= partial_sowing.second,
        "{}",
        report.failure_message(
            "job sync ordering failure: parallel plowing claims should appear before the probe reaches the batched sowing session",
        )
    );
}

#[test]
fn sandbox_tight_storage_cellular_field_probe_keeps_harvest_sessions_single_cell() {
    let probe = run_scenario_autonomy_probe(
        ScenarioAutonomyProbeSpec::new(scenario_ids::SANDBOX, 420)
            .with_setup(configure_sandbox_tight_storage_cellular_field_session_probe)
            .with_diagnostic_label("sandbox-cellular-field-harvest-capacity"),
    );
    let report = &probe.report;
    let logged_plans = probe.app.world().resource::<LoggedPlans>().0.clone();

    report.expect_signal(
        AutonomySignal::FieldHarvested,
        "season sync failure: tight-storage cellular field probe never reached a harvest execution window",
    );
    report.expect_signal(
        AutonomySignal::FieldSheavesStored,
        "activity execution failure: tight-storage cellular field probe never deposited harvested sheaves",
    );
    report.expect_no_deaths(
        "tight-storage cellular field probe should keep the settlement alive while harvest fallback runs",
    );

    assert!(
        report.runtime_invariant_failure.is_none(),
        "{}",
        report.failure_message(
            "tight-storage cellular field probe should not trip runtime invariants while harvest fallback runs",
        )
    );

    let harvest_plans = logged_plans
        .iter()
        .filter(|plan| plan.kind == LoggedPlanKind::FieldWork(FieldWorkStep::Harvesting))
        .collect::<Vec<_>>();
    assert!(
        !harvest_plans.is_empty(),
        "{}",
        report.failure_message(
            "job sync failure: tight-storage cellular field probe never materialized a harvest plan",
        )
    );
    assert!(
        harvest_plans.iter().any(|plan| plan.reservation_total > 0),
        "{}",
        report.failure_message(
            "reservation materialization failure: tight-storage cellular field probe never materialized destination reservations for harvest output",
        )
    );
    assert!(
        harvest_plans
            .iter()
            .all(|plan| plan.owned_jobs_total <= 1 && plan.apply_steps_total <= 1),
        "{}",
        report.failure_message(
            "recovery / capacity fallback failure: harvest sessions should stay single-cell when probe storage capacity is too tight for batching",
        )
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LoggedPlanKind {
    FieldWork(FieldWorkStep),
    OtherJob(JobKind),
    Need,
    AvoidDanger,
    Roam,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LoggedPlan {
    order: u64,
    worker: Entity,
    kind: LoggedPlanKind,
    owned_jobs_total: usize,
    reservation_total: usize,
    apply_steps_total: u32,
    field_moves_total: u32,
    storage_moves_before_field_total: u32,
    storage_moves_after_field_total: u32,
    seed_pickups_total: u32,
}

#[derive(Resource, Default, Debug, Clone)]
struct LoggedPlans(Vec<LoggedPlan>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LoggedFieldMutation {
    order: u64,
    worker: Entity,
    step: FieldWorkStep,
}

#[derive(Resource, Default, Debug, Clone)]
struct LoggedFieldMutations(Vec<LoggedFieldMutation>);

#[derive(Resource, Default, Debug, Clone, Copy)]
struct FieldBaselineEventOrder(u64);

impl FieldBaselineEventOrder {
    fn next(&mut self) -> u64 {
        let order = self.0;
        self.0 = self.0.saturating_add(1);
        order
    }
}

#[derive(Resource, Debug, Clone, Copy)]
struct FieldBaselineTargets {
    probe_storage: Entity,
    barley_grain: ResourceId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SandboxFieldContinuityBaseline {
    field_plans_total: u32,
    plowing_plans_total: u32,
    sowing_plans_total: u32,
    open_job_searches_total: u64,
    seed_pickups_total: u32,
    field_cell_mutations_total: u32,
    plowing_cell_mutations_total: u32,
    sowing_cell_mutations_total: u32,
    field_moves_total: u32,
    storage_pickup_moves_total: u32,
    storage_return_moves_total: u32,
    sowing_storage_pickup_moves_total: u32,
    sowing_storage_return_moves_total: u32,
    continued_field_work_after_cell_total: u32,
    switched_to_other_work_after_cell_total: u32,
    idled_after_cell_total: u32,
}

fn observe_baseline_plan_assignment(
    trigger: On<Add, CurrentActivityPlan>,
    plans: Query<&CurrentActivityPlan>,
    jobs: Query<(&JobKind, Option<&FieldWorkStep>), With<SettlementJob>>,
    targets: Option<Res<FieldBaselineTargets>>,
    mut order: ResMut<FieldBaselineEventOrder>,
    mut logged_plans: ResMut<LoggedPlans>,
) {
    let Ok(plan) = plans.get(trigger.entity) else {
        return;
    };

    let kind = if let Some(job) = plan.job() {
        let Ok((job_kind, step)) = jobs.get(job) else {
            return;
        };
        match (*job_kind, step.copied()) {
            (JobKind::FieldWork, Some(step)) => LoggedPlanKind::FieldWork(step),
            (job_kind, _) => LoggedPlanKind::OtherJob(job_kind),
        }
    } else {
        match plan.owner_ref() {
            ActivityPlanOwner::Need(_) => LoggedPlanKind::Need,
            ActivityPlanOwner::AvoidDanger => LoggedPlanKind::AvoidDanger,
            ActivityPlanOwner::Roam => LoggedPlanKind::Roam,
            ActivityPlanOwner::Job(_) | ActivityPlanOwner::JobSession(_) => unreachable!(),
        }
    };

    let mut saw_field_apply = false;
    let owned_jobs_total = plan.owned_jobs().count();
    let reservation_total = plan.reservations().len();
    let mut apply_steps_total = 0;
    let mut field_moves_total = 0;
    let mut storage_moves_before_field_total = 0;
    let mut storage_moves_after_field_total = 0;
    let mut seed_pickups_total = 0;

    for step in plan.steps() {
        if let (Some(targets), Some(pickup)) =
            (targets.as_deref(), step.as_instant::<PickUpFromInventory>())
            && pickup.resource == targets.barley_grain
        {
            seed_pickups_total += pickup.amount;
        }
        if step.as_instant::<ApplyFieldWork>().is_some() {
            saw_field_apply = true;
            apply_steps_total += 1;
        }

        match step {
            ActivityPrimitive::Movement(MovementPrimitive::MoveToArea(_)) => {
                field_moves_total += 1;
            }
            ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(entity))
                if targets
                    .as_deref()
                    .is_some_and(|targets| *entity == targets.probe_storage) =>
            {
                if saw_field_apply {
                    storage_moves_after_field_total += 1;
                } else {
                    storage_moves_before_field_total += 1;
                }
            }
            _ => {}
        }
    }

    logged_plans.0.push(LoggedPlan {
        order: order.next(),
        worker: trigger.entity,
        kind,
        owned_jobs_total,
        reservation_total,
        apply_steps_total,
        field_moves_total,
        storage_moves_before_field_total,
        storage_moves_after_field_total,
        seed_pickups_total,
    });
}

fn install_field_plan_logging(app: &mut App) {
    app.init_resource::<FieldBaselineEventOrder>()
        .init_resource::<LoggedPlans>()
        .init_resource::<LoggedFieldMutations>()
        .add_observer(observe_baseline_plan_assignment)
        .add_observer(observe_baseline_field_mutation);
}

fn configure_sandbox_cellular_field_session_probe(app: &mut App, settlement: Entity) {
    configure_sandbox_cellular_field_autonomy_probe(app, settlement);
    let probe_storage = probe_public_storage_entity(app.world_mut());
    let barley_grain = crate::gameplay::economy::test_support::test_id("barley_grain");
    app.insert_resource(FieldBaselineTargets {
        probe_storage,
        barley_grain,
    });
    install_field_plan_logging(app);
}

fn configure_sandbox_tight_storage_cellular_field_session_probe(app: &mut App, settlement: Entity) {
    configure_sandbox_tight_storage_cellular_field_autonomy_probe(app, settlement);
    app.insert_resource(WorkSessionCapPolicy {
        max_output_units: 1,
        ..WorkSessionCapPolicy::default()
    });
    let probe_storage = probe_public_storage_entity(app.world_mut());
    let barley_grain = crate::gameplay::economy::test_support::test_id("barley_grain");
    app.insert_resource(FieldBaselineTargets {
        probe_storage,
        barley_grain,
    });
    install_field_plan_logging(app);
}

fn observe_baseline_field_mutation(
    trigger: On<ExecuteActivity<ApplyFieldWork>>,
    mut order: ResMut<FieldBaselineEventOrder>,
    mut logged_mutations: ResMut<LoggedFieldMutations>,
) {
    if !matches!(
        trigger.activity.step,
        FieldWorkStep::Plowing | FieldWorkStep::Sowing
    ) {
        return;
    }

    logged_mutations.0.push(LoggedFieldMutation {
        order: order.next(),
        worker: trigger.agent,
        step: trigger.activity.step,
    });
}

fn metric_counter(collector: &PerformanceCollector, group: &str, counter: &str) -> u64 {
    collector
        .snapshot()
        .into_iter()
        .find(|metric_group| metric_group.name == group)
        .and_then(|metric_group| metric_group.counters.get(counter).copied())
        .unwrap_or_default()
}

fn probe_public_storage_entity(world: &mut World) -> Entity {
    world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find_map(|(entity, name)| (name.as_str() == "Probe Public Storage").then_some(entity))
        .expect("sandbox field continuity probe should create a named public storage")
}

fn probe_field_total_cells(world: &mut World, settlement: Entity) -> u32 {
    world
        .query_filtered::<(&BelongsToSettlement, &FieldCellStates), With<CultivatedField>>()
        .iter(world)
        .find_map(|(belongs_to, cells)| {
            (belongs_to.settlement() == settlement).then_some(cells.iter().len() as u32)
        })
        .expect("sandbox field continuity probe should create one settlement field")
}

fn active_plowing_or_sowing_field_plans(world: &mut World) -> usize {
    let mut jobs =
        world.query_filtered::<(&JobKind, Option<&FieldWorkStep>), With<SettlementJob>>();
    world
        .query::<&CurrentActivityPlan>()
        .iter(world)
        .filter(|plan| {
            let Some(job) = plan.job() else {
                return false;
            };
            jobs.get(world, job).is_ok_and(|(kind, step)| {
                *kind == JobKind::FieldWork
                    && matches!(
                        step.copied(),
                        Some(FieldWorkStep::Plowing | FieldWorkStep::Sowing)
                    )
            })
        })
        .count()
}

fn capture_sandbox_field_continuity_baseline() -> SandboxFieldContinuityBaseline {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();
    let mut harness = ScenarioPerturbationHarness::sandbox()
        .with_setup(configure_sandbox_cellular_field_autonomy_probe);
    crate::gameplay::world::testing::exploration::reveal_entire_world_for_tests(
        harness.world_mut(),
    );
    install_performance_collection(harness.app_mut());
    install_field_plan_logging(harness.app_mut());

    let settlement = harness.player_settlement();
    let probe_storage = probe_public_storage_entity(harness.world_mut());
    let barley_grain = test_id("barley_grain");
    let expected_plowing_cells = probe_field_total_cells(harness.world_mut(), settlement);
    let expected_sowing_cells = harness
        .world()
        .get::<Inventory>(probe_storage)
        .expect("probe storage should expose inventory")
        .amount(barley_grain);
    harness.app_mut().insert_resource(FieldBaselineTargets {
        probe_storage,
        barley_grain,
    });

    let mut window_reached = false;
    for _ in 0..120 {
        harness.advance_seconds(1);
        let (plowing_cell_mutations_total, sowing_cell_mutations_total) = {
            let logged_mutations = harness.world().resource::<LoggedFieldMutations>();
            (
                logged_mutations
                    .0
                    .iter()
                    .filter(|entry| entry.step == FieldWorkStep::Plowing)
                    .count() as u32,
                logged_mutations
                    .0
                    .iter()
                    .filter(|entry| entry.step == FieldWorkStep::Sowing)
                    .count() as u32,
            )
        };
        if plowing_cell_mutations_total == expected_plowing_cells
            && sowing_cell_mutations_total == expected_sowing_cells
            && active_plowing_or_sowing_field_plans(harness.world_mut()) == 0
        {
            window_reached = true;
            break;
        }
    }

    assert!(window_reached, "{:?}", harness.trace());

    harness.advance_seconds(2);

    let logged_plans = harness.world().resource::<LoggedPlans>().0.clone();
    let logged_mutations = harness.world().resource::<LoggedFieldMutations>().0.clone();
    let final_intentions = collect_worker_snapshots(harness.world_mut(), settlement)
        .into_iter()
        .map(|worker| (worker.entity, worker.intention))
        .collect::<BTreeMap<_, _>>();

    let field_plans = logged_plans
        .iter()
        .filter(|plan| {
            matches!(
                plan.kind,
                LoggedPlanKind::FieldWork(FieldWorkStep::Plowing | FieldWorkStep::Sowing)
            )
        })
        .cloned()
        .collect::<Vec<_>>();
    let plowing_plans_total = field_plans
        .iter()
        .filter(|plan| plan.kind == LoggedPlanKind::FieldWork(FieldWorkStep::Plowing))
        .count() as u32;
    let sowing_plans_total = field_plans
        .iter()
        .filter(|plan| plan.kind == LoggedPlanKind::FieldWork(FieldWorkStep::Sowing))
        .count() as u32;

    let mut continued_field_work_after_cell_total = 0;
    let mut switched_to_other_work_after_cell_total = 0;
    let mut idled_after_cell_total = 0;
    for mutation in &logged_mutations {
        let next_plan = logged_plans
            .iter()
            .filter(|plan| plan.worker == mutation.worker && plan.order > mutation.order)
            .min_by_key(|plan| plan.order);
        match next_plan.map(|plan| plan.kind) {
            Some(LoggedPlanKind::FieldWork(FieldWorkStep::Plowing | FieldWorkStep::Sowing)) => {
                continued_field_work_after_cell_total += 1;
            }
            Some(LoggedPlanKind::FieldWork(FieldWorkStep::Tending | FieldWorkStep::Harvesting)) => {
                switched_to_other_work_after_cell_total += 1;
            }
            Some(LoggedPlanKind::OtherJob(_)) => {
                switched_to_other_work_after_cell_total += 1;
            }
            Some(LoggedPlanKind::Need | LoggedPlanKind::AvoidDanger | LoggedPlanKind::Roam) => {
                idled_after_cell_total += 1;
            }
            None => match final_intentions.get(&mutation.worker).copied().flatten() {
                Some(CurrentIntention::ExecuteSettlementJob(_)) => {
                    switched_to_other_work_after_cell_total += 1;
                }
                _ => {
                    idled_after_cell_total += 1;
                }
            },
        }
    }

    SandboxFieldContinuityBaseline {
        field_plans_total: field_plans.len() as u32,
        plowing_plans_total,
        sowing_plans_total,
        open_job_searches_total: metric_counter(
            &collector,
            "AiIntentions",
            "open_job_searches_total",
        ),
        seed_pickups_total: field_plans.iter().map(|plan| plan.seed_pickups_total).sum(),
        field_cell_mutations_total: logged_mutations.len() as u32,
        plowing_cell_mutations_total: logged_mutations
            .iter()
            .filter(|entry| entry.step == FieldWorkStep::Plowing)
            .count() as u32,
        sowing_cell_mutations_total: logged_mutations
            .iter()
            .filter(|entry| entry.step == FieldWorkStep::Sowing)
            .count() as u32,
        field_moves_total: field_plans.iter().map(|plan| plan.field_moves_total).sum(),
        storage_pickup_moves_total: field_plans
            .iter()
            .map(|plan| plan.storage_moves_before_field_total)
            .sum(),
        storage_return_moves_total: field_plans
            .iter()
            .map(|plan| plan.storage_moves_after_field_total)
            .sum(),
        sowing_storage_pickup_moves_total: field_plans
            .iter()
            .filter(|plan| plan.kind == LoggedPlanKind::FieldWork(FieldWorkStep::Sowing))
            .map(|plan| plan.storage_moves_before_field_total)
            .sum(),
        sowing_storage_return_moves_total: field_plans
            .iter()
            .filter(|plan| plan.kind == LoggedPlanKind::FieldWork(FieldWorkStep::Sowing))
            .map(|plan| plan.storage_moves_after_field_total)
            .sum(),
        continued_field_work_after_cell_total,
        switched_to_other_work_after_cell_total,
        idled_after_cell_total,
    }
}

#[test]
fn sandbox_cellular_field_continuity_baseline_probe() {
    assert_eq!(
        capture_sandbox_field_continuity_baseline(),
        SandboxFieldContinuityBaseline {
            field_plans_total: 11,
            plowing_plans_total: 6,
            sowing_plans_total: 5,
            open_job_searches_total: 298,
            seed_pickups_total: 8,
            field_cell_mutations_total: 10,
            plowing_cell_mutations_total: 6,
            sowing_cell_mutations_total: 4,
            field_moves_total: 18,
            storage_pickup_moves_total: 7,
            storage_return_moves_total: 2,
            sowing_storage_pickup_moves_total: 5,
            sowing_storage_return_moves_total: 0,
            continued_field_work_after_cell_total: 8,
            switched_to_other_work_after_cell_total: 2,
            idled_after_cell_total: 0,
        }
    );
}

fn field_state<'a>(entry: &'a AutonomyTraceEntry, label: &str) -> Option<&'a AutonomyFieldState> {
    entry.field_states.iter().find(|field| field.label == label)
}
