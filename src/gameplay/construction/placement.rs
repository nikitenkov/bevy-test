mod commit;
mod displacement;
mod planning;
mod types;

// This crate ships as a binary, so rustc still reports facade re-exports as
// unused when no in-tree caller imports a given item directly. Keep the stable
// placement surface here even when some exports are only exercised indirectly.
#[allow(unused_imports)]
pub use self::commit::{
    ConstructionSitePlacementCommitter, RuntimeBuildingPlacementContext,
    RuntimeBuildingPlacementPlanCollector, place_regular_building_order,
    place_scripted_building_order,
};
#[cfg(test)]
// Tests that already own footprint occupants can stay pure by composing
// prepare/build without reaching through the runtime collector seam.
pub use self::planning::build_runtime_building_placement_plan;
#[allow(unused_imports)]
pub use self::planning::{
    prepare_regular_runtime_building_placement, prepare_scripted_runtime_building_placement,
    validate_anchored_building_placement,
};
#[allow(unused_imports)]
pub use self::types::{
    BuildingPlacementPolicyError, BuildingPlacementValidationError, PlacementFailureReason,
    PlannedAgentDisplacement, RuntimeBuildingPlacement, RuntimeBuildingPlacementError,
    RuntimeBuildingPlacementPlan, ScriptedBuildingPlacement, ValidatedPlacement,
    ValidatedRuntimeBuildingPlacement,
};
