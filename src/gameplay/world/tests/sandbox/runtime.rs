use std::time::Duration;

use super::super::support::bootstrap::bootstrapped_scenario_app;
use super::fixtures::{player_settlement, runtime_speed_sandbox_snapshot};
use crate::gameplay::world::Season;
use crate::gameplay::world::scenario_ids;
use crate::prelude::*;

#[test]
fn sandbox_live_loop_speed_probe_reports_16x_and_32x_outcomes() {
    let at_16x = runtime_speed_sandbox_snapshot(16.0);
    let at_32x = runtime_speed_sandbox_snapshot(32.0);

    eprintln!("sandbox runtime 16x snapshot: {at_16x:#?}");
    eprintln!("sandbox runtime 32x snapshot: {at_32x:#?}");

    assert_eq!(at_16x.season, Season::Winter);
    assert_eq!(at_32x.season, Season::Winter);
}

#[test]
fn sandbox_live_loop_speed_probe_shows_32x_runs_more_fixed_steps_per_update() {
    let at_16x = runtime_speed_sandbox_snapshot(16.0);
    let at_32x = runtime_speed_sandbox_snapshot(32.0);

    assert!(
        at_16x.fixed_steps.abs_diff(at_32x.fixed_steps) <= 1,
        "expected the same virtual duration to produce nearly identical fixed-step counts, got {} vs {}",
        at_16x.fixed_steps,
        at_32x.fixed_steps
    );
    assert!(
        at_32x.frames < at_16x.frames,
        "expected 32x to reach the same virtual duration in fewer Update passes, got {} vs {}",
        at_32x.frames,
        at_16x.frames
    );
    assert!(
        at_32x.fixed_steps * at_16x.frames > at_16x.fixed_steps * at_32x.frames,
        "expected 32x to run more fixed steps per Update, got {at_16x:#?} vs {at_32x:#?}"
    );
    assert!(
        at_32x.max_fixed_steps_per_frame > at_16x.max_fixed_steps_per_frame,
        "expected 32x to hit strictly more fixed-step pressure per Update, got {at_16x:#?} vs {at_32x:#?}"
    );
    assert!(
        at_32x.frames_with_multiple_fixed_steps > 0,
        "expected cadence diagnostics to report multi-fixed-step Updates at 32x, got {at_32x:#?}"
    );
    assert!(
        at_32x.jobs_planning_refresh_runs > 0,
        "expected cadence diagnostics to observe jobs planning refresh activity, got {at_32x:#?}"
    );

    assert!(
        at_16x.alive_citizens.abs_diff(at_32x.alive_citizens) <= 1,
        "equivalent simulated duration should keep survival outcomes nearly aligned across speeds: {at_16x:#?} vs {at_32x:#?}"
    );
    assert!(
        at_16x.edible_food_in_public_storage > 0 && at_32x.edible_food_in_public_storage > 0,
        "food pipeline should produce edible stock at both speeds: {at_16x:#?} vs {at_32x:#?}"
    );
}

#[test]
fn sandbox_drying_rack_processes_multiple_items_in_parallel_without_workers_on_passive_slots() {
    let mut app = bootstrapped_scenario_app(scenario_ids::SANDBOX);
    let settlement = player_settlement(app.world_mut());
    crate::gameplay::testing::autonomy::configure_sandbox_food_preservation_autonomy_probe(
        &mut app, settlement,
    );
    let drying_rack = find_sandbox_drying_rack(app.world_mut(), settlement);

    let mut max_passive_slots = 0usize;
    let mut max_ready_to_unload_slots = 0usize;
    let mut max_public_dried_fish = 0u32;
    let mut max_output_dried_fish = 0u32;
    let mut max_active_workers_on_rack = 0u8;
    let mut max_claimed_non_recipe_jobs = 0usize;
    let mut saw_parallel_passive_with_other_work = false;
    let mut saw_ready_to_unload = false;
    let mut saw_preserved_food_stored = false;
    let mut last_sample = DryingRackParallelismSample::default();

    for _ in 0..480 {
        crate::gameplay::testing::runtime::run_gameplay_loop_steps(
            &mut app,
            1,
            Duration::from_millis(500),
        );

        let sample = sample_drying_rack_parallelism(app.world_mut(), settlement, drying_rack);
        last_sample = sample;
        max_passive_slots = max_passive_slots.max(sample.passive_slots);
        max_ready_to_unload_slots = max_ready_to_unload_slots.max(sample.ready_to_unload_slots);
        max_public_dried_fish = max_public_dried_fish.max(sample.public_dried_fish);
        max_output_dried_fish = max_output_dried_fish.max(sample.output_dried_fish);
        max_active_workers_on_rack = max_active_workers_on_rack.max(sample.active_workers_on_rack);
        max_claimed_non_recipe_jobs =
            max_claimed_non_recipe_jobs.max(sample.claimed_non_recipe_jobs);
        saw_parallel_passive_with_other_work |= (sample.passive_slots >= 2
            || sample.ready_to_unload_slots >= 2)
            && sample.active_workers_on_rack == 0
            && sample.claimed_non_recipe_jobs > 0;
        saw_ready_to_unload |= sample.ready_to_unload_slots > 0;
        saw_preserved_food_stored |= sample.public_dried_fish >= 2 || sample.output_dried_fish >= 2;
    }

    assert!(
        max_passive_slots >= 2 || max_ready_to_unload_slots >= 2,
        "drying rack should sustain at least two unattended slots before unload; \
         max_passive_slots={max_passive_slots}, \
         max_ready_to_unload_slots={max_ready_to_unload_slots}, \
         max_public_dried_fish={max_public_dried_fish}, \
         max_output_dried_fish={max_output_dried_fish}, \
         max_active_workers_on_rack={max_active_workers_on_rack}, \
         max_claimed_non_recipe_jobs={max_claimed_non_recipe_jobs}, \
         last_sample={last_sample:?}"
    );
    assert!(
        saw_parallel_passive_with_other_work,
        "workers should keep doing other claimed jobs while two drying slots process passively"
    );
    assert!(
        saw_ready_to_unload,
        "at least one drying slot should finish passive processing and become ready to unload"
    );
    assert!(
        saw_preserved_food_stored,
        "completed drying outputs should eventually be available in output or public storage"
    );
}

#[derive(Debug, Clone, Copy, Default)]
struct DryingRackParallelismSample {
    passive_slots: usize,
    ready_to_unload_slots: usize,
    assigned_unattended_slots: usize,
    active_workers_on_rack: u8,
    claimed_non_recipe_jobs: usize,
    claimed_recipe_jobs: usize,
    total_recipe_jobs: usize,
    total_unattended_start_jobs: usize,
    total_unattended_unload_jobs: usize,
    total_haul_to_workstation_input_jobs: usize,
    public_dried_fish: u32,
    output_dried_fish: u32,
    public_raw_fish: u32,
    target_dried_fish_deficit: u32,
    planned_dry_fish_runs: u32,
    preserved_deficit: u32,
}

fn find_sandbox_drying_rack(world: &mut World, settlement: Entity) -> Entity {
    world
        .query::<(Entity, &BelongsToSettlement, &Building)>()
        .iter(world)
        .find_map(|(entity, belongs_to, building)| {
            (belongs_to.settlement() == settlement
                && building.content_id()
                    == &crate::gameplay::construction::prelude::BuildingContentId::from(
                        "drying_rack",
                    ))
                .then_some(entity)
        })
        .expect("sandbox scenario should start with a drying rack")
}

fn sample_drying_rack_parallelism(
    world: &mut World,
    settlement: Entity,
    drying_rack: Entity,
) -> DryingRackParallelismSample {
    let mut sample = DryingRackParallelismSample::default();
    let recipe_catalog = world
        .resource::<crate::gameplay::crafting::RecipeCatalog>()
        .clone();
    let dry_fish = recipe_catalog
        .resolve("dry_fish")
        .expect("sandbox runtime should resolve dry_fish");

    let Some(workbenches) = world
        .get::<crate::gameplay::construction::workstation::WorkstationWorkbenchEntities>(
            drying_rack,
        )
        .cloned()
    else {
        return sample;
    };
    for workbench in workbenches.iter() {
        let Some(lifecycle) = world
            .get::<crate::gameplay::construction::workstation::WorkstationWorkbenchLifecycle>(
                workbench,
            )
            .copied()
        else {
            continue;
        };
        let Some(assignment) = world
            .get::<crate::gameplay::construction::workstation::WorkstationWorkbenchAssignment>(
                workbench,
            )
            .copied()
        else {
            continue;
        };
        if assignment
            .recipe
            .definition(&recipe_catalog)
            .workstation_execution_mode()
            != crate::gameplay::crafting::WorkstationRecipeExecutionMode::Unattended
        {
            continue;
        }
        sample.assigned_unattended_slots += 1;
        if lifecycle.is_passive_processing() {
            sample.passive_slots += 1;
        }
        if lifecycle.is_ready_to_unload() {
            sample.ready_to_unload_slots += 1;
        }
    }

    sample.active_workers_on_rack = world
        .get::<crate::gameplay::construction::components::ActiveWorkstationWorkers>(drying_rack)
        .copied()
        .unwrap_or_default()
        .0;
    sample.claimed_non_recipe_jobs = world
        .query::<(
            &BelongsToSettlement,
            &crate::gameplay::jobs::ClaimedByWorker,
            &crate::gameplay::jobs::JobKind,
        )>()
        .iter(world)
        .filter(|(belongs_to, _claimed_by, kind)| {
            belongs_to.settlement() == settlement
                && **kind != crate::gameplay::jobs::JobKind::RecipeExecution
        })
        .count();
    sample.claimed_recipe_jobs = world
        .query::<(
            &BelongsToSettlement,
            &crate::gameplay::jobs::ClaimedByWorker,
            &crate::gameplay::jobs::JobKind,
        )>()
        .iter(world)
        .filter(|(belongs_to, _claimed_by, kind)| {
            belongs_to.settlement() == settlement
                && **kind == crate::gameplay::jobs::JobKind::RecipeExecution
        })
        .count();
    for (belongs_to, kind, phase) in world
        .query::<(
            &BelongsToSettlement,
            &crate::gameplay::jobs::JobKind,
            Option<&crate::gameplay::jobs::JobRecipeExecutionPhase>,
        )>()
        .iter(world)
    {
        if belongs_to.settlement() != settlement {
            continue;
        }
        match *kind {
            crate::gameplay::jobs::JobKind::RecipeExecution => {
                sample.total_recipe_jobs += 1;
                match phase.map(|phase| phase.0) {
                    Some(crate::gameplay::jobs::RecipeExecutionPhase::UnattendedStart) => {
                        sample.total_unattended_start_jobs += 1;
                    }
                    Some(crate::gameplay::jobs::RecipeExecutionPhase::UnattendedUnload) => {
                        sample.total_unattended_unload_jobs += 1;
                    }
                    _ => {}
                }
            }
            crate::gameplay::jobs::JobKind::HaulToWorkstationInput => {
                sample.total_haul_to_workstation_input_jobs += 1;
            }
            _ => {}
        }
    }
    sample.public_dried_fish = world
        .query::<(&BelongsToSettlement, &Inventory, &StorageAccess)>()
        .iter(world)
        .filter(|(belongs_to, _inventory, access)| {
            belongs_to.settlement() == settlement && **access == StorageAccess::Public
        })
        .map(|(_belongs_to, inventory, _access)| inventory.amount(test_id("dried_fish")))
        .sum();
    sample.public_raw_fish = world
        .query::<(&BelongsToSettlement, &Inventory, &StorageAccess)>()
        .iter(world)
        .filter(|(belongs_to, _inventory, access)| {
            belongs_to.settlement() == settlement && **access == StorageAccess::Public
        })
        .map(|(_belongs_to, inventory, _access)| inventory.amount(test_id("raw_fish")))
        .sum();
    sample.output_dried_fish = world
        .get::<crate::gameplay::construction::workstation::WorkstationBufferEntities>(drying_rack)
        .and_then(|buffers| world.get::<Inventory>(buffers.output()))
        .map(|inventory| inventory.amount(test_id("dried_fish")))
        .unwrap_or_default();
    if let Some(snapshot) = world
        .resource::<crate::gameplay::jobs::JobsPlanningSnapshot>()
        .settlements
        .get(&settlement)
    {
        sample.target_dried_fish_deficit = snapshot
            .target_deficits
            .get(&test_id("dried_fish"))
            .copied()
            .unwrap_or_default();
        sample.planned_dry_fish_runs = snapshot.food_demand.recipe_runs(dry_fish);
        sample.preserved_deficit = snapshot.food_demand.preserved_deficit;
    }
    sample
}
