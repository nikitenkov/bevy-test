use super::super::*;

pub fn clamp_camera_focus_to_map(
    controller: &mut RtsCameraController,
    map_dimensions: Option<MapDimensions>,
) {
    let Some(dimensions) = map_dimensions else {
        return;
    };

    controller.focus.x = controller
        .focus
        .x
        .clamp(1.0, u32_to_f32(dimensions.cells.x) - 1.0);
    controller.focus.y = controller
        .focus
        .y
        .clamp(1.0, u32_to_f32(dimensions.cells.y) - 1.0);
}

pub fn apply_camera_transform(transform: &mut Transform, controller: &RtsCameraController) {
    let focus = Vec3::new(controller.focus.x, 0.0, controller.focus.y);
    let rotation = Quat::from_euler(EulerRot::YXZ, controller.yaw, controller.pitch, 0.0);
    let offset = rotation * Vec3::new(0.0, 0.0, -controller.distance);
    transform.translation = focus + offset;
    transform.look_at(focus, Vec3::Y);
}
