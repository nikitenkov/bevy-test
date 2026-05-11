// Intentionally import the shared UI feature vocabulary from the private prelude.

use super::super::prelude::*;
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};

pub fn mouse_wheel_delta_y(theme: &UiTheme, event: &MouseWheel) -> f32 {
    match event.unit {
        MouseScrollUnit::Line => event.y * theme.shell.hud_scroll_line_height,
        MouseScrollUnit::Pixel => event.y,
    }
}

pub fn scroll_range_y(visible_size: f32, content_size: f32, inverse_scale_factor: f32) -> f32 {
    (content_size - visible_size).max(0.0) * inverse_scale_factor
}
