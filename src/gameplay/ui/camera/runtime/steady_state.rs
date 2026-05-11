use super::input::RtsCameraInputParams;
use super::*;

pub fn update_rts_camera(
    mut input: RtsCameraInputParams,
    camera_world: CameraRuntimeView,
    cameras: Option<Single<(&mut Transform, &mut RtsCameraController), With<WorldCamera>>>,
) {
    let Some(cameras) = cameras else {
        return;
    };
    let (mut transform, mut controller) = cameras.into_inner();

    let primary_window = camera_world.windows.map(Single::into_inner);
    let cursor_over_ui = pointer_screen_state(primary_window, &input.chrome_geometry)
        .is_some_and(|pointer| pointer.cursor_over_ui_chrome());
    let map_dimensions = camera_world.map_dimensions.map(|map| *map.into_inner());

    let axis_input = camera_axis_input(
        &input.keys,
        primary_window,
        &input.chrome_geometry,
        *input.edge_scroll_margin,
    );
    apply_camera_pan(
        &mut controller,
        input.camera_tuning.runtime,
        axis_input,
        input.keys.pressed(KeyCode::ShiftLeft),
        input.time.delta_secs(),
    );
    apply_camera_pointer_drag(
        &mut controller,
        input.camera_tuning.runtime,
        input.mouse_buttons.pressed(MouseButton::Right),
        input.mouse_buttons.pressed(MouseButton::Middle),
        input.mouse_motion.delta,
        cursor_over_ui,
    );
    apply_camera_zoom(
        &mut controller,
        input.camera_tuning.runtime,
        input.mouse_wheel.read().map(|event| event.y).sum::<f32>(),
        cursor_over_ui,
    );
    clamp_camera_focus_to_map(&mut controller, map_dimensions);
    apply_camera_transform(&mut transform, &controller);
}

pub fn timed_update_rts_camera(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    input: RtsCameraInputParams,
    camera_world: CameraRuntimeView,
    cameras: Option<Single<(&mut Transform, &mut RtsCameraController), With<WorldCamera>>>,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ui_camera_perf_scope(perf_collector, "update_rts_camera");
    update_rts_camera(input, camera_world, cameras);
}
