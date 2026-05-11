mod asset;
mod runtime;
mod validation;

pub use asset::*;
pub use runtime::*;
pub use validation::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    #[test]
    fn ui_camera_tuning_loads_authored_opening_defaults_from_assets() {
        let tuning = default_ui_camera_tuning();

        assert!((tuning.runtime.default_yaw - 6.875_f32.to_radians()).abs() < 0.000_01);
        assert!((tuning.runtime.default_pitch - 60.0_f32.to_radians()).abs() < f32::EPSILON);
        assert!((tuning.runtime.edge_scroll_margin - 18.0).abs() < f32::EPSILON);
        assert!((tuning.runtime.drag_pan_factor - 0.0025).abs() < f32::EPSILON);
        assert!((tuning.runtime.distance_max - 42.0).abs() < f32::EPSILON);
        assert_eq!(tuning.opening.point_limit_for_clearing_bounds, 5);
        assert!((tuning.opening.aspect_ratio_clamp_max - 1.2).abs() < f32::EPSILON);
        assert_eq!(
            tuning.opening.clearing_bounds.frame.padding,
            Vec2::new(4.75, 4.0)
        );
        assert_eq!(
            tuning.opening.point_cluster.focus_ratio,
            Vec2::new(0.32, 0.56)
        );
        assert_eq!(
            tuning.opening.clearing_only.focus_offset,
            Vec2::new(0.20, 0.18)
        );
        assert!((tuning.opening.map_fallback_distance_multiplier - 0.85).abs() < f32::EPSILON);
    }
}
