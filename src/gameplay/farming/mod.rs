use bevy::app::RunFixedMainLoop;

use crate::gameplay::{GameplayFixedLoopSet, GameplaySimulationSet};
use crate::prelude::*;

mod activity_runtime;
pub mod catalog;
pub mod components;
pub mod interaction;
pub mod lifecycle;
pub mod prelude;
pub mod validation;

#[cfg(test)]
mod tests;

pub use self::catalog::validate_crop_catalog_relationships;
pub use self::catalog::{CropCatalog, CropDefinition, CropId, CropWorkDefinition, CropWorkKind};
pub use self::components::{
    CultivatedField, FieldCellState, FieldCellStates, FieldCrop, FieldFootprint,
    FieldFootprintKind, FieldHarvestState, FieldLifecycleStage, FieldSeasonalWorkState,
};
pub use self::interaction::{
    FieldPlacementOutcome, FieldPlacementPreview, FieldPlacementPreviewQueries, PlaceFieldRequest,
    RuntimeFieldPlacementContext, RuntimeFieldPlacementError, process_place_field_requests,
};
pub use self::lifecycle::{
    FieldAggregateProjection, expected_field_cell_harvest_units,
    field_aggregate_projection_has_meaningful_progress,
    field_cell_harvest_state_after_season_start, field_cell_stage_after_season_start,
    next_field_cell_work_step, next_field_work_step, next_pending_field_cell_work_kind,
    next_pending_field_work_kind, project_field_aggregate_from_cells,
    sync_field_lifecycle_to_season,
};
pub use self::validation::{
    FieldPlacementContext, FieldPlacementFailureReason, ProposedFieldPlacement,
    ValidatedFieldPlacement, validate_field_placement,
};

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FarmingFixedSet {
    SeasonalLifecycle,
}

pub struct FarmingPlugin;

impl Plugin for FarmingPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<PlaceFieldRequest>()
            .add_message::<FieldPlacementOutcome>()
            .configure_sets(
                FixedUpdate,
                FarmingFixedSet::SeasonalLifecycle
                    .after(crate::gameplay::world::season::sync_season_from_game_time)
                    .after(GameplaySimulationSet::Ai)
                    .before(crate::gameplay::settlement::SettlementDirtyFlagSet::PlanningInputs),
            )
            .add_systems(
                RunFixedMainLoop,
                process_place_field_requests.in_set(GameplayFixedLoopSet::SimulationIngress),
            )
            .add_systems(
                FixedUpdate,
                sync_field_lifecycle_to_season.in_set(FarmingFixedSet::SeasonalLifecycle),
            )
            .add_observer(activity_runtime::observe_apply_field_work);
    }
}
