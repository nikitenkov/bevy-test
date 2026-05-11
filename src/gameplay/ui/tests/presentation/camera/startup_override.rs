use super::*;

#[test]
fn startup_camera_override_parser_accepts_five_comma_separated_values() {
    let override_value = parse_startup_camera_override(Some("12.5, 14.0, 30, 58, 24.5")).unwrap();

    assert_eq!(override_value.focus, Vec2::new(12.5, 14.0));
    assert!((override_value.yaw - 30.0_f32.to_radians()).abs() < f32::EPSILON);
    assert!((override_value.pitch - 58.0_f32.to_radians()).abs() < f32::EPSILON);
    assert!((override_value.distance - 24.5).abs() < f32::EPSILON);
}

#[test]
fn startup_camera_override_parser_rejects_invalid_values() {
    assert!(parse_startup_camera_override(None).is_none());
    assert!(parse_startup_camera_override(Some("")).is_none());
    assert!(parse_startup_camera_override(Some("12,14,30,58")).is_none());
    assert!(parse_startup_camera_override(Some("12,14,30,58,-1")).is_none());
    assert!(parse_startup_camera_override(Some("12,14,30,58,nope")).is_none());
}

#[test]
fn startup_camera_override_initializes_the_world_camera() {
    let mut app = gameplay_test_app();
    app.world_mut().insert_resource(StartupCameraOverride {
        focus: Vec2::new(21.5, 8.5),
        yaw: 40.0_f32.to_radians(),
        pitch: 52.0_f32.to_radians(),
        distance: 26.0,
    });

    run_until_world_camera_initialized(&mut app);

    let world = app.world_mut();
    let (_transform, controller) = world
        .query_filtered::<(&Transform, &RtsCameraController), With<WorldCamera>>()
        .single(world)
        .unwrap();

    assert_eq!(controller.focus, Vec2::new(21.5, 8.5));
    assert!((controller.yaw - 40.0_f32.to_radians()).abs() < f32::EPSILON);
    assert!((controller.pitch - 52.0_f32.to_radians()).abs() < f32::EPSILON);
    assert!((controller.distance - 26.0).abs() < f32::EPSILON);
    assert!(controller.initialized);
}
