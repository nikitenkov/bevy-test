use super::controller::{
    apply_camera_pan, apply_camera_pointer_drag, apply_camera_transform, apply_camera_zoom,
    camera_axis_input, clamp_camera_focus_to_map,
};
use super::opening::{
    CameraRuntimeView, OpeningCameraTargetSource, OpeningCameraTargets, opening_camera_targets,
};
use super::policy::initialize_rts_camera_controller;
use super::projection::pointer_screen_state;
use super::*;
use crate::gameplay::read_model::UiFrameReadModel;
use crate::gameplay::testing::performance::AppPerformanceCollector;

mod bootstrap;
mod input;
mod steady_state;

#[cfg(test)]
pub use self::bootstrap::{
    CachedOpeningCameraTargets, cache_opening_camera_targets, initialize_rts_camera,
    parse_startup_camera_override,
};
pub use self::bootstrap::{
    spawn_scene_cameras, startup_camera_override_from_env, timed_cache_opening_camera_targets,
    timed_initialize_rts_camera, world_camera_needs_initialization,
};
pub use self::input::{camera_input_active, toggle_exploration_debug_view};
pub use self::steady_state::timed_update_rts_camera;

#[cfg(test)]
#[path = "../tests/camera/runtime.rs"]
mod tests;
