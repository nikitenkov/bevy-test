//! Test-only prelude — re-exported behind `#[cfg(test)]` from `crate::prelude`.
//!
//! This module collects every item that should only be available under `#[cfg(test)]`.
//! Test code can either use `crate::test_prelude::*` directly or import via the main prelude.

// =============================================================================
// Construction - Test Workstation Plumbing
// =============================================================================
pub use crate::gameplay::construction::workstation::{
    workstation_buffers_snapshot, workstation_output_inventory, workstation_station_stock_inventory,
};
pub use crate::gameplay::construction::{
    building_footprint, install_workstation_buffer_entities, workstation_buffer_entities,
};

// =============================================================================
// Crafting - Test Recipes
// =============================================================================
pub use crate::gameplay::crafting::test_recipe_catalog;
pub use crate::gameplay::crafting::test_recipe_id;
pub use crate::gameplay::crafting::{
    COOK_FISH, COOK_MEAT, CRAFT_PRIMITIVE_KNIFE, CRAFT_WOODEN_HARPOON, CRAFT_WOODEN_SPEAR,
    DRY_FISH, DRY_MEAT,
};

// =============================================================================
// Economy - Test Support
// =============================================================================
pub use crate::gameplay::economy::test_support::{
    test_economy_policy, test_economy_tuning, test_id, test_reservation_purpose,
    test_resource_catalog,
};

// =============================================================================
// Management Actions - Test Registry
// =============================================================================
pub use crate::gameplay::management_actions::test_management_action_registry;

// =============================================================================
// Progression - Test Unlock Catalog
// =============================================================================
pub use crate::gameplay::progression::test_unlock_catalog;

// =============================================================================
// Testing - Family Growth Probe
// =============================================================================
pub use crate::gameplay::testing::family_growth::{
    FamilyGrowthCitizenSnapshot, FamilyGrowthProbe, FamilyGrowthProbePreset,
    FamilyGrowthProbeSnapshot, family_growth_probe,
};

// =============================================================================
// Testing - Fixtures
// =============================================================================
pub use crate::gameplay::testing::fixtures::{
    NavigationGridBuilder, OwnershipGraphBuilder, SettlementFixtureBuilder, drain_messages,
    navigation_cell_world_position, wire_household_child, wire_household_couple,
};

// =============================================================================
// Testing - Harness
// =============================================================================
pub use crate::gameplay::testing::harness::{GameplayScheduleHarness, ScheduledAppBuilder};

// =============================================================================
// Testing - Invariants
// =============================================================================
pub use crate::gameplay::testing::invariants::{
    assert_cleanup_ownership_invariants, assert_cleanup_ownership_invariants_with_context,
    assert_runtime_invariants, assert_runtime_invariants_with_context,
    assert_runtime_step_invariants_with_context, cleanup_ownership_invariant_violations,
};

// =============================================================================
// Testing - Runtime
// =============================================================================
pub use crate::gameplay::testing::runtime::{
    FaunaReproductionProbe, FaunaReproductionProbeConfig, FaunaReproductionProbeCounts,
    bootstrapped_gameplay_app, bootstrapped_gameplay_app_with_authored_start,
    enable_strict_ecs_error_handler, fixed_time_world, gameplay_test_app, run_fixed_steps,
    run_update_step, run_update_steps,
};

// =============================================================================
// Testing - Snapshot Inspectors
// =============================================================================
pub use crate::gameplay::testing::capture::{
    collect_settlement_job_snapshots, collect_site_job_snapshots,
};
pub use crate::gameplay::testing::inspectors::{TestingJobSnapshot, collect_job_snapshots};
