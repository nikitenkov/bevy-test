use super::*;

pub const EXPLORATION_DEBUG_VIEW_TOGGLE_KEY: KeyCode = KeyCode::F9;

#[derive(SystemParam)]
pub struct RtsCameraInputParams<'w, 's> {
    pub time: Res<'w, Time<Real>>,
    pub keys: Res<'w, ButtonInput<KeyCode>>,
    pub mouse_buttons: Res<'w, ButtonInput<MouseButton>>,
    pub mouse_motion: Res<'w, AccumulatedMouseMotion>,
    pub mouse_wheel: MessageReader<'w, 's, MouseWheel>,
    pub chrome_geometry: Res<'w, UiChromeGeometry>,
    pub edge_scroll_margin: Res<'w, UiEdgeScrollMargin>,
    pub camera_tuning: Res<'w, UiCameraTuning>,
}

/// Run condition for `timed_update_rts_camera`.
///
/// Returns `true` when any camera-relevant input is present: keyboard movement keys, mouse
/// right/middle buttons, accumulated mouse motion, scroll wheel events, or cursor at the edge of
/// the play viewport. Steady-state frames with no input skip the camera update entirely, which
/// also avoids marking the `Transform` as changed every frame.
pub fn camera_input_active(
    keys: Res<ButtonInput<KeyCode>>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mouse_motion: Res<AccumulatedMouseMotion>,
    mouse_wheel: MessageReader<MouseWheel>,
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    chrome_geometry: Res<UiChromeGeometry>,
    edge_scroll_margin: Res<UiEdgeScrollMargin>,
) -> bool {
    if keys.any_pressed([
        KeyCode::KeyA,
        KeyCode::KeyD,
        KeyCode::KeyW,
        KeyCode::KeyS,
        KeyCode::ArrowLeft,
        KeyCode::ArrowRight,
        KeyCode::ArrowUp,
        KeyCode::ArrowDown,
    ]) {
        return true;
    }
    if mouse_buttons.any_pressed([MouseButton::Right, MouseButton::Middle]) {
        return true;
    }
    if mouse_motion.delta != Vec2::ZERO {
        return true;
    }
    if !mouse_wheel.is_empty() {
        return true;
    }
    if let Some(window) = window {
        let window = window.into_inner();
        if let Some(cursor) = window.cursor_position()
            && !chrome_geometry.cursor_over_chrome(cursor)
        {
            let margin = edge_scroll_margin.0;
            if cursor.x <= margin
                || cursor.x >= window.width() - margin
                || cursor.y <= margin
                || cursor.y >= window.height() - margin
            {
                return true;
            }
        }
    }
    false
}

pub fn toggle_exploration_debug_view(
    keys: Res<ButtonInput<KeyCode>>,
    mut mode: ResMut<crate::gameplay::world::ExplorationPresentationMode>,
) {
    if !keys.just_pressed(EXPLORATION_DEBUG_VIEW_TOGGLE_KEY) {
        return;
    }

    mode.toggle();
}
