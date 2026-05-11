use super::super::*;

pub fn camera_axis_input(
    keys: &ButtonInput<KeyCode>,
    primary_window: Option<&Window>,
    chrome_geometry: &UiChromeGeometry,
    edge_scroll_margin: UiEdgeScrollMargin,
) -> Vec2 {
    keyboard_camera_axis_input(keys)
        + edge_scroll_camera_axis_input(primary_window, chrome_geometry, edge_scroll_margin)
}

pub fn keyboard_camera_axis_input(keys: &ButtonInput<KeyCode>) -> Vec2 {
    let mut axis_input = Vec2::ZERO;
    if keys.pressed(KeyCode::KeyA) || keys.pressed(KeyCode::ArrowLeft) {
        axis_input.x -= 1.0;
    }
    if keys.pressed(KeyCode::KeyD) || keys.pressed(KeyCode::ArrowRight) {
        axis_input.x += 1.0;
    }
    if keys.pressed(KeyCode::KeyW) || keys.pressed(KeyCode::ArrowUp) {
        axis_input.y += 1.0;
    }
    if keys.pressed(KeyCode::KeyS) || keys.pressed(KeyCode::ArrowDown) {
        axis_input.y -= 1.0;
    }
    axis_input
}

pub fn edge_scroll_camera_axis_input(
    primary_window: Option<&Window>,
    chrome_geometry: &UiChromeGeometry,
    edge_scroll_margin: UiEdgeScrollMargin,
) -> Vec2 {
    let Some(window) = primary_window else {
        return Vec2::ZERO;
    };
    let Some(cursor) = window.cursor_position() else {
        return Vec2::ZERO;
    };
    if chrome_geometry.cursor_over_chrome(cursor) {
        return Vec2::ZERO;
    }

    let mut axis_input = Vec2::ZERO;
    if cursor.x <= edge_scroll_margin.0 {
        axis_input.x -= 1.0;
    }
    if cursor.x >= window.width() - edge_scroll_margin.0 {
        axis_input.x += 1.0;
    }
    if cursor.y <= edge_scroll_margin.0 {
        axis_input.y -= 1.0;
    }
    if cursor.y >= window.height() - edge_scroll_margin.0 {
        axis_input.y += 1.0;
    }
    axis_input
}

pub fn apply_camera_pan(
    controller: &mut RtsCameraController,
    tuning: RuntimeCameraTuning,
    axis_input: Vec2,
    speed_boost_active: bool,
    delta_secs: f32,
) {
    if axis_input == Vec2::ZERO {
        return;
    }

    let speed_multiplier = if speed_boost_active {
        tuning.speed_boost_multiplier
    } else {
        1.0
    };
    let (right, forward) = camera_ground_basis(controller);
    let movement = (right * axis_input.x + forward * axis_input.y).normalize_or_zero();
    controller.focus += movement * tuning.move_speed * speed_multiplier * delta_secs;
}

pub fn apply_camera_pointer_drag(
    controller: &mut RtsCameraController,
    tuning: RuntimeCameraTuning,
    pan_active: bool,
    orbit_active: bool,
    mouse_delta: Vec2,
    cursor_over_ui: bool,
) {
    if cursor_over_ui || mouse_delta == Vec2::ZERO {
        return;
    }

    if orbit_active {
        apply_camera_orbit(controller, tuning, true, mouse_delta);
    } else if pan_active {
        apply_camera_drag_pan(controller, tuning, true, mouse_delta);
    }
}

pub fn apply_camera_drag_pan(
    controller: &mut RtsCameraController,
    tuning: RuntimeCameraTuning,
    pan_active: bool,
    mouse_delta: Vec2,
) {
    if !pan_active || mouse_delta == Vec2::ZERO {
        return;
    }

    let (right, forward) = camera_ground_basis(controller);
    let drag_scale = controller.distance * tuning.drag_pan_factor;
    controller.focus += (-right * mouse_delta.x - forward * mouse_delta.y) * drag_scale;
}

pub fn apply_camera_orbit(
    controller: &mut RtsCameraController,
    tuning: RuntimeCameraTuning,
    orbit_active: bool,
    mouse_delta: Vec2,
) {
    if !orbit_active {
        return;
    }

    controller.yaw -= mouse_delta.x * tuning.rotate_sensitivity;
    controller.pitch = tuning.clamp_pitch(
        mouse_delta
            .y
            .mul_add(-tuning.rotate_sensitivity, controller.pitch),
    );
}

pub fn apply_camera_zoom(
    controller: &mut RtsCameraController,
    tuning: RuntimeCameraTuning,
    scroll_delta: f32,
    cursor_over_ui: bool,
) {
    if cursor_over_ui || scroll_delta == 0.0 {
        return;
    }

    controller.distance =
        tuning.clamp_distance(scroll_delta.mul_add(-tuning.zoom_factor, controller.distance));
}

fn camera_ground_basis(controller: &RtsCameraController) -> (Vec2, Vec2) {
    let yaw_rotation = Quat::from_rotation_y(controller.yaw);
    let right = -yaw_rotation.mul_vec3(Vec3::X).xz().normalize_or_zero();
    let forward = yaw_rotation.mul_vec3(Vec3::Z).xz().normalize_or_zero();
    (right, forward)
}

#[cfg(test)]
#[path = "../../tests/camera/controller_input.rs"]
mod tests;
