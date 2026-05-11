use super::opening::{OpeningCameraTargets, point_bounds, rect_center, rect_corner_points};
use super::*;

pub fn opening_camera_frame(
    points_of_interest: &[Vec2],
    starter_clearing: Option<GridRect>,
    map_dimensions: Option<MapDimensions>,
    viewport_size: Vec2,
    tuning: OpeningCameraTuning,
) -> Option<OpeningCameraFrame> {
    let use_clearing_bounds = starter_clearing.is_some()
        && points_of_interest.len() <= tuning.point_limit_for_clearing_bounds;
    let mut frame_points = points_of_interest.to_vec();
    if use_clearing_bounds && let Some(clearing) = starter_clearing {
        frame_points.extend(rect_corner_points(clearing));
    }

    let aspect_ratio = tuning.frame_aspect_ratio(viewport_size);

    if let Some((min, max)) = point_bounds(&frame_points) {
        let span = max - min;
        let target_center = (min + max) * 0.5;

        if use_clearing_bounds && let Some(clearing) = starter_clearing {
            let clearing_center = rect_center(clearing);
            let framed_span = span + tuning.clearing_bounds.frame.padding;

            return Some(OpeningCameraFrame {
                focus: target_center.lerp(clearing_center, tuning.clearing_bounds.focus_blend)
                    + tuning.clearing_bounds.focus_offset,
                distance: tuning
                    .clearing_bounds
                    .frame
                    .framed_distance(framed_span, aspect_ratio),
            });
        }

        let framed_span = span + tuning.point_cluster.frame.padding;
        let focus = Vec2::new(
            span.x.mul_add(tuning.point_cluster.focus_ratio.x, min.x),
            span.y.mul_add(tuning.point_cluster.focus_ratio.y, min.y),
        ) + tuning.point_cluster.focus_offset;

        return Some(OpeningCameraFrame {
            focus,
            distance: tuning
                .point_cluster
                .frame
                .framed_distance(framed_span, aspect_ratio),
        });
    }

    if let Some(clearing) = starter_clearing {
        let clearing_span = Vec2::new(u32_to_f32(clearing.size.x), u32_to_f32(clearing.size.y))
            + tuning.clearing_only.frame.padding;

        return Some(OpeningCameraFrame {
            focus: rect_center(clearing) + tuning.clearing_only.focus_offset,
            distance: tuning
                .clearing_only
                .frame
                .framed_distance(clearing_span, aspect_ratio),
        });
    }

    map_dimensions.map(|dimensions| OpeningCameraFrame {
        focus: Vec2::new(
            u32_to_f32(dimensions.cells.x) / 2.0,
            u32_to_f32(dimensions.cells.y) / 2.0,
        ),
        distance: u32_to_f32(dimensions.cells.x.max(dimensions.cells.y))
            * tuning.map_fallback_distance_multiplier,
    })
}

pub fn initialize_rts_camera_controller(
    controller: &mut RtsCameraController,
    startup_camera_override: Option<&StartupCameraOverride>,
    opening_targets: &OpeningCameraTargets,
    viewport_size: Vec2,
    runtime_tuning: RuntimeCameraTuning,
    tuning: OpeningCameraTuning,
) {
    if controller.initialized {
        return;
    }

    if let Some(camera_override) = startup_camera_override {
        controller.focus = camera_override.focus;
        controller.yaw = camera_override.yaw;
        controller.pitch = runtime_tuning.clamp_pitch(camera_override.pitch);
        controller.distance = runtime_tuning.clamp_distance(camera_override.distance);
    } else if let Some(frame) = opening_camera_frame(
        &opening_targets.points_of_interest,
        opening_targets.starter_clearing,
        opening_targets.map_dimensions,
        viewport_size,
        tuning,
    ) {
        controller.focus = frame.focus;
        controller.distance = runtime_tuning.clamp_distance(frame.distance);
    }
    controller.initialized = true;
}

#[cfg(test)]
#[path = "../tests/camera/policy.rs"]
mod tests;
