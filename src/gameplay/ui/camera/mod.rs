// Intentionally import the shared UI feature vocabulary from the private prelude.
use super::UiPhaseSet;
use super::prelude::*;
use super::types::OpeningCameraFrame;
use super::types::camera::{OpeningCameraTuning, RuntimeCameraTuning, UiCameraTuning};
use crate::gameplay::presentation::runtime::PresentationSyncSet;
use crate::gameplay::presentation::support::{footprint_center, grid_to_vec2};
use crate::gameplay::testing::performance::{PerfTimingScope, PerformanceCollector};
use crate::prelude::*;
use bevy::input::mouse::{AccumulatedMouseMotion, MouseWheel};
use bevy::window::PrimaryWindow;

#[cfg(test)]
use super::types::camera::default_ui_camera_tuning;

mod controller;

mod opening;

mod policy;

mod projection;

mod runtime;

mod interaction;

mod picking;

mod viewport;

pub use interaction::{
    apply_world_interaction_effects, clear_build_preview_hover, clear_field_designation_preview,
    commit_field_designation_on_release, sync_selected_entity_from_building_placement_outcomes,
    update_build_preview_state, update_field_designation_preview_state,
};
#[cfg(test)]
pub use interaction::{player_settlement_in_world, player_settlement_position_in_world};
#[cfg(test)]
pub use opening::{
    grid_cell_center, opening_river_view_point, point_bounds, procedural_opening_view_points,
};
#[cfg(test)]
pub use picking::{pick_entity_at_ground_position, pick_entity_from_mesh_hits};
#[cfg(test)]
pub use runtime::parse_startup_camera_override;
pub use runtime::{spawn_scene_cameras, startup_camera_override_from_env};
#[cfg(test)]
pub use viewport::{
    cursor_over_ui_chrome, play_viewport_logical_origin, play_viewport_logical_size,
};

#[cfg(test)]
pub fn opening_camera_frame(
    points_of_interest: &[Vec2],
    starter_clearing: Option<GridRect>,
    map_dimensions: Option<MapDimensions>,
    viewport_size: Vec2,
) -> Option<OpeningCameraFrame> {
    policy::opening_camera_frame(
        points_of_interest,
        starter_clearing,
        map_dimensions,
        viewport_size,
        default_ui_camera_tuning().opening,
    )
}

pub struct UiCameraPlugin;

fn ui_camera_perf_scope(
    perf_collector: Option<&PerformanceCollector>,
    name: &'static str,
) -> PerfTimingScope {
    PerfTimingScope::start_with_collector(perf_collector, "UiCamera", name)
}

impl Plugin for UiCameraPlugin {
    fn build(&self, app: &mut App) {
        if let Some(camera_override) = startup_camera_override_from_env() {
            app.insert_resource(camera_override);
        }

        app.add_systems(Startup, spawn_scene_cameras)
            .add_systems(
                Update,
                runtime::toggle_exploration_debug_view.in_set(GameplayFrameSet::InputCapture),
            )
            .add_systems(
                Update,
                viewport::timed_sync_world_camera_viewport
                    .after(super::UiGeometryRefreshSet)
                    .run_if(viewport::should_sync_world_camera_viewport)
                    .in_set(UiPhaseSet::Interactions),
            )
            .add_systems(
                Update,
                // Bevy's default Update schedule auto-inserts ApplyDeferred between these
                // chained systems so the staged startup targets are visible to the
                // initializer in the same frame without keeping that work in the
                // steady-state camera update path.
                (
                    runtime::timed_cache_opening_camera_targets,
                    runtime::timed_initialize_rts_camera,
                )
                    .chain()
                    .run_if(runtime::world_camera_needs_initialization)
                    .after(super::read_model::timed_refresh_ui_frame_active_settlement_context)
                    .after(viewport::timed_sync_world_camera_viewport)
                    .before(runtime::timed_update_rts_camera)
                    .in_set(UiPhaseSet::Interactions),
            )
            .add_systems(
                Update,
                runtime::timed_update_rts_camera
                    .after(runtime::timed_initialize_rts_camera)
                    .run_if(runtime::camera_input_active)
                    .in_set(UiPhaseSet::Interactions),
            )
            .add_systems(
                Update,
                clear_build_preview_hover
                    .before(super::UiGeometryRefreshSet)
                    .run_if(interaction::should_clear_build_preview_hover)
                    .in_set(UiPhaseSet::Interactions),
            )
            .add_systems(
                Update,
                clear_field_designation_preview
                    .before(super::UiGeometryRefreshSet)
                    .run_if(interaction::should_clear_field_designation_preview)
                    .in_set(UiPhaseSet::Interactions),
            )
            .add_systems(
                Update,
                update_build_preview_state
                    .after(runtime::timed_update_rts_camera)
                    .run_if(build_placement_active)
                    .in_set(UiPhaseSet::Interactions),
            )
            .add_systems(
                Update,
                update_field_designation_preview_state
                    .after(runtime::timed_update_rts_camera)
                    .run_if(field_designation_active)
                    .in_set(UiPhaseSet::Interactions),
            )
            .add_systems(
                Update,
                commit_field_designation_on_release
                    .after(clear_field_designation_preview)
                    .after(update_field_designation_preview_state)
                    .run_if(field_designation_active)
                    .in_set(UiPhaseSet::Interactions),
            )
            .add_systems(
                Update,
                // Keep world-click selection, build requests, and placement-mode teardown in
                // one explicit Update-stage effect pipeline. Because Update runs after
                // RunFixedMainLoop, queued placement requests are applied by construction on the
                // following frame's fixed loop rather than in the same frame.
                apply_world_interaction_effects
                    .after(clear_build_preview_hover)
                    .after(clear_field_designation_preview)
                    .after(update_build_preview_state)
                    .after(update_field_designation_preview_state)
                    .run_if(interaction::world_interaction_requested)
                    .in_set(UiPhaseSet::Interactions),
            )
            .add_systems(
                Update,
                // Placement outcomes can arrive even while authored UI bootstrap is still loading,
                // so keep queued-site selection outside the authored-data-ready gate.
                sync_selected_entity_from_building_placement_outcomes
                    .after(UiPhaseSet::Interactions)
                    .before(PresentationSyncSet)
                    .before(UiPhaseSet::ProjectionRefresh)
                    .in_set(GameplayFrameSet::Presentation),
            );
    }
}
