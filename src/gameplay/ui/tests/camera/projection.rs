use super::*;
use crate::gameplay::ui::geometry::bootstrap_ui_geometry;

#[test]
fn pointer_screen_state_reports_ui_chrome_eligibility() {
    let cursor_position = Vec2::new(24.0, 18.0);
    let mut window = Window::default();
    window.set_cursor_position(Some(cursor_position));
    let mut chrome_geometry = bootstrap_ui_geometry().chrome_geometry();
    chrome_geometry.top_bar = HudBounds::new(Vec2::new(0.0, 0.0), Vec2::new(80.0, 80.0));

    let state = pointer_screen_state(Some(&window), &chrome_geometry).expect("cursor should exist");

    assert_eq!(state.cursor_position(), cursor_position);
    assert!(state.cursor_over_ui_chrome());
    assert!(!state.play_viewport_eligible());
}
