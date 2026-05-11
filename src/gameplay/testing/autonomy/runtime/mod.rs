use std::time::Duration;

use super::super::invariants::assert_runtime_invariants;
use super::super::invariants::{flush_post_probe_cleanup, runtime_step_invariant_violations};
use super::report::{
    AutonomyProbeOptions, AutonomyProbeStepObservation, AutonomySignal, SettlementAutonomyReport,
};
use super::trace::{
    AutonomyJobCount, AutonomyPressureNodeStock, AutonomyRenewableFoodStock,
    AutonomyResourceShortage,
};
use crate::gameplay::ai::{CurrentIntention, LifeState, MoveToTarget, Needs, need_ids};
use crate::gameplay::catalog::vanilla_ids::reservation_purposes;
use crate::gameplay::construction::prelude::ConstructionState;
use crate::gameplay::crafting::RecipeId;
use crate::gameplay::economy::{Inventory, Reservation, ResourceId, ResourceReservation};
use crate::gameplay::jobs::{JobKind, JobLifecycle, JobRecipe};
use crate::gameplay::settlement::{
    BelongsToSettlement, Building, Citizen, ConstructionSite, PlayerControlledSettlement,
    SettlementJob, SettlementLaborPriorities, SettlementResourceTargets, SettlementStorageSummary,
    SettlementUnlockState, WorkCategory, derive_food_reserve_plan,
};
use crate::gameplay::world::{Carcass, ResourceNode, Wildlife};
use crate::prelude::*;

mod fixtures;

mod probe;

mod collection;

mod signals;

#[cfg(test)]
use self::collection::collect_autonomy_step_state;
pub use self::fixtures::{
    GuidedAutonomyFixture, clear_settlement_food_stock, configure_guided_autonomy_scenario,
    configure_guided_progression_autonomy_probe, configure_sandbox_cellular_field_autonomy_probe,
    configure_sandbox_field_autonomy_probe, configure_sandbox_field_pressure_autonomy_probe,
    configure_sandbox_fish_cascade_autonomy_probe,
    configure_sandbox_food_preservation_autonomy_probe,
    configure_sandbox_forest_lifecycle_autonomy_probe,
    configure_sandbox_max_field_profile_autonomy_probe,
    configure_sandbox_second_wave_autonomy_probe,
    configure_sandbox_small_field_profile_autonomy_probe,
    configure_sandbox_tight_storage_cellular_field_autonomy_probe, player_controlled_settlement,
};
pub use self::probe::{run_settlement_autonomy_probe, run_settlement_autonomy_probe_with_options};
#[cfg(test)]
use self::signals::reservation_churn_counts;

fn resource_id(world: &World, key: &str) -> ResourceId {
    world
        .resource::<crate::gameplay::economy::ResourceCatalog>()
        .resolve(key)
        .unwrap_or_else(|error| panic!("autonomy runtime missing resource `{key}`: {error}"))
}

fn recipe_id(world: &World, key: &str) -> RecipeId {
    world
        .resource::<crate::gameplay::crafting::RecipeCatalog>()
        .resolve(key)
        .unwrap_or_else(|error| panic!("autonomy runtime missing recipe `{key}`: {error}"))
}

#[derive(Debug, Clone, Copy)]
struct AutonomyCatalogIds {
    wooden_harpoon: ResourceId,
    primitive_knife: ResourceId,
    wooden_spear: ResourceId,
    barley_sheaf: ResourceId,
    cook_fish: RecipeId,
    cook_meat: RecipeId,
    dry_fish: RecipeId,
    dry_meat: RecipeId,
    thresh_barley_sheaves: RecipeId,
    craft_wooden_harpoon: RecipeId,
    craft_primitive_knife: RecipeId,
    craft_wooden_spear: RecipeId,
}

impl AutonomyCatalogIds {
    fn from_world(world: &World) -> Self {
        Self {
            wooden_harpoon: resource_id(world, "wooden_harpoon"),
            primitive_knife: resource_id(world, "primitive_knife"),
            wooden_spear: resource_id(world, "wooden_spear"),
            barley_sheaf: resource_id(world, "barley_sheaf"),
            cook_fish: recipe_id(world, "cook_fish"),
            cook_meat: recipe_id(world, "cook_meat"),
            dry_fish: recipe_id(world, "dry_fish"),
            dry_meat: recipe_id(world, "dry_meat"),
            thresh_barley_sheaves: recipe_id(world, "thresh_barley_sheaves"),
            craft_wooden_harpoon: recipe_id(world, "craft_wooden_harpoon"),
            craft_primitive_knife: recipe_id(world, "craft_primitive_knife"),
            craft_wooden_spear: recipe_id(world, "craft_wooden_spear"),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::panic::AssertUnwindSafe;

    use super::*;
    use crate::gameplay::jobs::ClaimedByWorker;
    use crate::gameplay::settlement::{
        CitizenBundle, SettlementBundle, SettlementId, SettlementJobBundle,
    };
    use crate::gameplay::testing::runtime::bootstrapped_gameplay_app;
    use crate::gameplay::world::{GridPosition, GridRect, NavigationGrid};

    fn panic_message(result: std::thread::Result<()>) -> String {
        let payload = result.expect_err("expected the operation to panic");
        if let Some(message) = payload.downcast_ref::<String>() {
            return message.clone();
        }
        if let Some(message) = payload.downcast_ref::<&'static str>() {
            return (*message).to_string();
        }
        panic!("panic payload should be a string");
    }

    #[test]
    fn collect_autonomy_step_state_tracks_citizen_job_and_navigation_counters() {
        let mut world = World::new();
        world.init_resource::<crate::gameplay::world::WildlifeSpeciesRegistry>();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Founders"))
            .id();
        let citizen = world.spawn(CitizenBundle::new("Aster", settlement)).id();
        let dead_citizen = world.spawn(CitizenBundle::new("Bryn", settlement)).id();
        let _open_job = world
            .spawn((
                SettlementJobBundle::new("Open harvest", settlement),
                JobKind::Harvest,
                JobLifecycle::Open,
            ))
            .id();
        let claimed_job = world
            .spawn((
                SettlementJobBundle::new("Claimed build", settlement),
                JobKind::ConstructionWork,
                JobLifecycle::Claimed,
                ClaimedByWorker(citizen),
            ))
            .id();
        world.spawn((
            SettlementJobBundle::new("Blocked haul", settlement),
            JobKind::HaulToConstruction,
            JobLifecycle::Blocked,
        ));
        world.spawn((
            SettlementJobBundle::new("Suspended craft", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Suspended,
        ));

        let grid = NavigationGrid::new(UVec2::new(4, 1), 1);
        let path = grid
            .find_path(GridPosition::new(0, 0), GridPosition::new(3, 0))
            .unwrap();
        world.entity_mut(citizen).insert((
            CurrentIntention::ExecuteSettlementJob(claimed_job),
            MoveToTarget::new(GridRect::new(3, 0, 1, 1)),
            crate::gameplay::ai::NavigationRoute::from_path(&path, 1),
        ));
        world.entity_mut(dead_citizen).insert(LifeState::Dead);

        let step = collect_autonomy_step_state(&mut world, settlement);

        assert_eq!(step.total_citizens, 2);
        assert_eq!(step.alive_citizens, 1);
        assert_eq!(step.busy_workers, 1);
        assert_eq!(step.citizen_move_targets, 1);
        assert_eq!(step.citizen_routes, 1);
        assert_eq!(step.non_terminal_jobs, 4);
        assert_eq!(step.open_jobs, 1);
        assert_eq!(step.claimed_jobs, 1);
        assert_eq!(step.claimed_non_recipe_jobs, 1);
        assert_eq!(step.blocked_jobs, 1);
        assert_eq!(step.blocked_workstation_output_jobs, 0);
        assert_eq!(step.suspended_jobs, 1);
        assert_eq!(step.max_hunger, 0);
        assert_eq!(step.starvation_deaths, 0);
        assert_eq!(step.passive_unattended_workbench_slots, 0);
        assert_eq!(step.ready_to_unload_unattended_workbench_slots, 0);
        assert_eq!(step.active_unattended_workstation_workers, 0);
        assert!(
            step.active_job_counts
                .iter()
                .any(|count| count.kind == JobKind::ConstructionWork && count.count == 1)
        );
        assert!(
            step.active_job_counts
                .iter()
                .any(|count| count.kind == JobKind::Harvest && count.count == 1)
        );
    }

    #[test]
    fn reservation_churn_counts_created_and_released_reservations() {
        let mut world = World::new();
        world.init_resource::<crate::gameplay::world::WildlifeSpeciesRegistry>();
        let stayed = world.spawn_empty().id();
        let released = world.spawn_empty().id();
        let created = world.spawn_empty().id();
        let previous = BTreeSet::from([stayed, released]);
        let current = BTreeSet::from([stayed, created]);

        assert_eq!(reservation_churn_counts(&previous, &current), (1, 1));
    }

    #[test]
    fn autonomy_probe_reports_the_first_invariant_failure_second() {
        let mut app = bootstrapped_gameplay_app();
        let settlement = player_controlled_settlement(app.world_mut());
        app.world_mut().spawn(Citizen);

        let message = panic_message(std::panic::catch_unwind(AssertUnwindSafe(|| {
            let _ = run_settlement_autonomy_probe(&mut app, settlement, 1);
        })));

        assert!(message.contains("runtime invariant violations at second 1"));
        assert!(message.contains("trace artifact: "));
    }
}
