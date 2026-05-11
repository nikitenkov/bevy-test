use bevy::camera::Viewport;

#[cfg(test)]
use super::super::inspection::InspectionPanelChrome;
#[cfg(test)]
use crate::gameplay::ui::geometry::UiGeometry;
#[cfg(test)]
use crate::gameplay::ui::types::camera::default_ui_camera_tuning;
#[cfg(test)]
use crate::gameplay::ui::types::theme::UiTheme;

// Intentionally import the camera family vocabulary from the thin facade module.
#[cfg(test)]
use super::projection::pointer_screen_state;
use super::*;
use crate::gameplay::testing::performance::AppPerformanceCollector;

pub fn should_sync_world_camera_viewport(
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Option<Single<Ref<Camera>, With<WorldCamera>>>,
    play_viewport: Res<UiPlayViewportGeometry>,
) -> bool {
    let Some(camera) = camera else {
        return false;
    };

    let expected = play_viewport.camera_viewport(window.into_inner());
    play_viewport.is_changed() || !camera_viewport_matches(camera.viewport.as_ref(), &expected)
}

fn camera_viewport_matches(current: Option<&Viewport>, expected: &Viewport) -> bool {
    let Some(current) = current else {
        return false;
    };

    current.physical_position == expected.physical_position
        && current.physical_size == expected.physical_size
        && current.depth == expected.depth
}

pub fn sync_world_camera_viewport(
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Option<Single<&mut Camera, With<WorldCamera>>>,
    play_viewport: Res<UiPlayViewportGeometry>,
) {
    let Some(mut camera) = camera else {
        return;
    };

    camera.viewport = Some(play_viewport.camera_viewport(window.into_inner()));
}

pub fn timed_sync_world_camera_viewport(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Option<Single<&mut Camera, With<WorldCamera>>>,
    play_viewport: Res<UiPlayViewportGeometry>,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ui_camera_perf_scope(perf_collector, "sync_world_camera_viewport");
    sync_world_camera_viewport(window, camera, play_viewport);
}

#[cfg(test)]
pub fn cursor_over_ui_chrome(
    window: &Window,
    cursor_position: Vec2,
    chrome: InspectionPanelChrome,
    management_panel: &ManagementPanelState,
    management_panels: &ManagementPanelRegistry,
    theme: &UiTheme,
) -> bool {
    let camera_tuning = default_ui_camera_tuning();
    let ui_surfaces = crate::gameplay::ui::authored_data::test_ui_authored_data().ui_surfaces;
    let chrome_geometry = UiGeometry::from_window(
        Some(window),
        chrome,
        Some(management_panel),
        Some(management_panels),
        Some(&ui_surfaces),
        theme,
        &camera_tuning,
    )
    .chrome_geometry();
    let mut window = window.clone();
    window.set_cursor_position(Some(cursor_position));
    pointer_screen_state(Some(&window), &chrome_geometry)
        .is_some_and(|pointer| pointer.cursor_over_ui_chrome())
}

#[cfg(test)]
pub fn play_viewport_logical_origin(theme: &UiTheme) -> Vec2 {
    let camera_tuning = default_ui_camera_tuning();
    UiGeometry::from_window(
        None,
        InspectionPanelChrome::Idle,
        None,
        None,
        None,
        theme,
        &camera_tuning,
    )
    .play_viewport_origin()
}

#[cfg(test)]
pub fn play_viewport_logical_size(window_size: Vec2, theme: &UiTheme) -> Vec2 {
    let camera_tuning = default_ui_camera_tuning();
    UiGeometry::from_window_size(
        window_size,
        InspectionPanelChrome::Idle,
        None,
        None,
        None,
        theme,
        &camera_tuning,
    )
    .play_viewport_size()
}

#[cfg(test)]
#[path = "../tests/camera/viewport.rs"]
mod tests;
