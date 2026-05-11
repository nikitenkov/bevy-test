use bevy::ecs::system::{RunSystemOnce, SystemState};

use super::*;
use crate::gameplay::ui::types::camera::default_ui_camera_tuning;

fn geometry_test_world() -> World {
    let mut world = World::new();
    crate::gameplay::ui::testing::ensure_ui_test_bootstrap(&mut world);
    world.insert_resource(default_ui_camera_tuning());
    let ui_surfaces = crate::gameplay::ui::tests::support::authored_ui_surface_catalog(&mut world);
    world.insert_resource(ui_surfaces);
    world
}

fn refresh_split_ui_geometry(world: &mut World) {
    world
        .run_system_once(refresh_ui_chrome_geometry)
        .expect("chrome geometry refresh should run");
    world
        .run_system_once(refresh_ui_play_viewport_geometry)
        .expect("play viewport refresh should run");
    world
        .run_system_once(refresh_ui_edge_scroll_margin)
        .expect("edge scroll refresh should run");
    world.flush();
}

#[test]
fn refresh_ui_geometry_updates_only_edge_scroll_margin_when_camera_tuning_changes() {
    let mut world = geometry_test_world();
    refresh_split_ui_geometry(&mut world);
    let mut change_state = SystemState::<(
        Res<UiChromeGeometry>,
        Res<UiPlayViewportGeometry>,
        Res<UiEdgeScrollMargin>,
    )>::new(&mut world);
    let _ = change_state.get(&world);
    change_state.apply(&mut world);
    world.clear_trackers();

    world
        .resource_mut::<UiCameraTuning>()
        .runtime
        .edge_scroll_margin += 12.0;
    refresh_split_ui_geometry(&mut world);

    let (chrome, viewport, edge_scroll) = change_state.get(&world);
    assert_eq!(
        (
            chrome.is_changed(),
            viewport.is_changed(),
            edge_scroll.is_changed(),
        ),
        (false, false, true)
    );
}

#[test]
fn should_refresh_ui_geometry_runs_on_first_call() {
    let mut world = geometry_test_world();
    // `run_system_once` gives a fresh Local<bool> (seeded = false), so the condition should
    // return true unconditionally on its first execution.
    let result = world
        .run_system_once(super::super::geometry::should_refresh_ui_geometry)
        .expect("should_refresh_ui_geometry should run");
    assert!(
        result,
        "geometry refresh condition must run on its first call to seed from bootstrap"
    );
}

#[test]
fn should_refresh_ui_geometry_runs_when_ui_state_changes() {
    let mut world = geometry_test_world();
    // Register as a persistent system so Local<bool> state is retained between runs.
    let system_id = world.register_system(super::super::geometry::should_refresh_ui_geometry);

    // First run seeds the condition.
    world
        .run_system(system_id)
        .expect("first run should succeed");
    world.flush();
    world.clear_trackers();

    // No state changes → should skip.
    let result = world
        .run_system(system_id)
        .expect("second run should succeed");
    assert!(
        !result,
        "geometry refresh condition should skip when no state has changed"
    );

    // Mutate UiState to simulate a selection change (which changes the inspection chrome).
    world.resource_mut::<UiState>().selected_entity = Some(world.spawn_empty().id());
    let result = world
        .run_system(system_id)
        .expect("third run should succeed");
    assert!(
        result,
        "geometry refresh condition should run when UiState changes"
    );
}

#[test]
fn should_refresh_ui_geometry_runs_when_management_panel_changes() {
    let mut world = geometry_test_world();
    let system_id = world.register_system(super::super::geometry::should_refresh_ui_geometry);

    world
        .run_system(system_id)
        .expect("first run should succeed");
    world.flush();
    world.clear_trackers();

    world
        .run_system(system_id)
        .expect("second run should succeed");
    world.clear_trackers();

    // Mutate management panel state.
    world.resource_mut::<ManagementPanelState>().close();
    let result = world
        .run_system(system_id)
        .expect("third run should succeed");
    assert!(
        result,
        "geometry refresh condition should run when ManagementPanelState changes"
    );
}
