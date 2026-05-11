use super::*;

fn test_tuning() -> RuntimeCameraTuning {
    default_ui_camera_tuning().runtime
}

fn test_controller() -> RtsCameraController {
    let mut controller = test_tuning().default_controller();
    controller.yaw = 0.0;
    controller
}

#[test]
fn keyboard_pan_moves_forward_in_camera_facing_direction() {
    let mut controller = test_controller();

    apply_camera_pan(
        &mut controller,
        test_tuning(),
        Vec2::new(0.0, 1.0),
        false,
        1.0,
    );

    assert!(controller.focus.y > 0.0);
    assert!(controller.focus.x.abs() < f32::EPSILON);
}

#[test]
fn keyboard_pan_respects_yaw_when_moving_forward() {
    let mut controller = test_controller();
    controller.yaw = std::f32::consts::FRAC_PI_2;

    apply_camera_pan(
        &mut controller,
        test_tuning(),
        Vec2::new(0.0, 1.0),
        false,
        1.0,
    );

    assert!(controller.focus.x > 0.0);
    assert!(controller.focus.y.abs() < 0.01);
}

#[test]
fn pointer_drag_pans_focus_without_changing_angles() {
    let mut controller = test_controller();
    let original_focus = controller.focus;
    let original_yaw = controller.yaw;
    let original_pitch = controller.pitch;

    apply_camera_pointer_drag(
        &mut controller,
        test_tuning(),
        true,
        false,
        Vec2::new(24.0, -18.0),
        false,
    );

    assert!(controller.focus.x > original_focus.x);
    assert!(controller.focus.y > original_focus.y);
    assert!((controller.yaw - original_yaw).abs() < f32::EPSILON);
    assert!((controller.pitch - original_pitch).abs() < f32::EPSILON);
}

#[test]
fn pointer_drag_orbits_without_moving_focus() {
    let mut controller = test_controller();
    let original_focus = controller.focus;
    let original_yaw = controller.yaw;
    let original_pitch = controller.pitch;

    apply_camera_pointer_drag(
        &mut controller,
        test_tuning(),
        false,
        true,
        Vec2::new(20.0, -10.0),
        false,
    );

    assert!(controller.focus.distance(original_focus) < f32::EPSILON);
    assert!((controller.yaw - original_yaw).abs() > f32::EPSILON);
    assert!((controller.pitch - original_pitch).abs() > f32::EPSILON);
}

#[test]
fn pointer_drag_over_ui_does_not_move_or_rotate_camera() {
    let mut controller = test_controller();
    let original = controller;

    apply_camera_pointer_drag(
        &mut controller,
        test_tuning(),
        true,
        false,
        Vec2::new(20.0, 16.0),
        true,
    );

    assert!(controller.focus.distance(original.focus) < f32::EPSILON);
    assert!((controller.yaw - original.yaw).abs() < f32::EPSILON);
    assert!((controller.pitch - original.pitch).abs() < f32::EPSILON);
}
