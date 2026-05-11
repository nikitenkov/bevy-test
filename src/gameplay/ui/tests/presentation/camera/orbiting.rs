use super::*;

#[test]
fn right_drag_pans_camera_without_changing_orbit_angles() {
    let mut app = bootstrapped_gameplay_app();
    let theme = app.world().resource::<UiTheme>().clone();
    let world_cursor = viewport_position_to_window(
        play_viewport_logical_size(primary_window_size(app.world_mut()), &theme)
            * Vec2::new(0.5, 0.55),
    );
    UiInteractionDriver::new(&mut app).set_cursor_position(world_cursor);

    let (original_focus, original_yaw, original_pitch) = {
        let world = app.world_mut();
        let (_transform, controller) = world
            .query_filtered::<(&Transform, &RtsCameraController), With<WorldCamera>>()
            .single(world)
            .unwrap();
        (controller.focus, controller.yaw, controller.pitch)
    };

    {
        let world = app.world_mut();
        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Right);
        world.resource_mut::<AccumulatedMouseMotion>().delta = Vec2::new(30.0, -18.0);
    }
    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    let (_transform, controller) = world
        .query_filtered::<(&Transform, &RtsCameraController), With<WorldCamera>>()
        .single(world)
        .unwrap();

    assert!(controller.focus.distance(original_focus) > 0.0);
    assert!((controller.yaw - original_yaw).abs() < f32::EPSILON);
    assert!((controller.pitch - original_pitch).abs() < f32::EPSILON);
}

#[test]
fn middle_drag_orbits_camera_without_panning_focus() {
    let mut app = bootstrapped_gameplay_app();
    let theme = app.world().resource::<UiTheme>().clone();
    let world_cursor = viewport_position_to_window(
        play_viewport_logical_size(primary_window_size(app.world_mut()), &theme)
            * Vec2::new(0.5, 0.55),
    );
    UiInteractionDriver::new(&mut app).set_cursor_position(world_cursor);

    let (original_focus, original_yaw, original_pitch) = {
        let world = app.world_mut();
        let (_transform, controller) = world
            .query_filtered::<(&Transform, &RtsCameraController), With<WorldCamera>>()
            .single(world)
            .unwrap();
        (controller.focus, controller.yaw, controller.pitch)
    };

    {
        let world = app.world_mut();
        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Middle);
        world.resource_mut::<AccumulatedMouseMotion>().delta = Vec2::new(30.0, -18.0);
    }
    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    let (_transform, controller) = world
        .query_filtered::<(&Transform, &RtsCameraController), With<WorldCamera>>()
        .single(world)
        .unwrap();

    assert!(controller.focus.distance(original_focus) < f32::EPSILON);
    assert!((controller.yaw - original_yaw).abs() > f32::EPSILON);
    assert!((controller.pitch - original_pitch).abs() > f32::EPSILON);
}
