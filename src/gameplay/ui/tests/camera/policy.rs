use super::*;

#[test]
fn opening_camera_frame_uses_authored_opening_tuning_defaults() {
    let tuning = default_ui_camera_tuning().opening;
    let points = [
        Vec2::new(53.0, 41.0),
        Vec2::new(55.5, 41.5),
        Vec2::new(56.5, 42.5),
        Vec2::new(58.5, 41.5),
    ];
    let frame = opening_camera_frame(
        &points,
        Some(GridRect::new(49, 37, 15, 10)),
        Some(MapDimensions::new(126, 89, 1)),
        Vec2::new(1280.0, 624.0),
        tuning,
    )
    .unwrap();

    assert!(frame.focus.x >= 53.5);
    assert!(frame.focus.x <= 59.0);
    assert!(frame.focus.y >= 41.0);
    assert!(frame.focus.y <= 43.8);
    assert!((14.5..=17.0).contains(&frame.distance));
}
