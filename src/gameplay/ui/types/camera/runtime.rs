use crate::gameplay::ui::prelude::*;

use super::super::validation::{
    require_finite, require_non_negative, require_positive, validation_error,
};
use super::asset::{
    OpeningCameraClearingBoundsAsset, OpeningCameraClearingOnlyAsset, OpeningCameraFrameRangeAsset,
    OpeningCameraPointClusterAsset, RuntimeCameraTuningAsset, UiCameraTuningAsset,
};
use super::validation::UiCameraTuningLoadError;

#[derive(Resource, Debug, Clone, PartialEq)]
pub struct UiCameraTuning {
    pub runtime: RuntimeCameraTuning,
    pub opening: OpeningCameraTuning,
}

impl UiCameraTuning {
    pub fn build(asset: UiCameraTuningAsset, path: &str) -> Result<Self, UiCameraTuningLoadError> {
        let runtime = RuntimeCameraTuning::from_asset(asset.runtime, path)?;
        let opening = OpeningCameraTuning::from_asset(asset.opening, path)?;
        Ok(Self { runtime, opening })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RuntimeCameraTuning {
    pub default_yaw: f32,
    pub default_pitch: f32,
    pub default_distance: f32,
    pub edge_scroll_margin: f32,
    pub move_speed: f32,
    pub speed_boost_multiplier: f32,
    pub drag_pan_factor: f32,
    pub rotate_sensitivity: f32,
    pub zoom_factor: f32,
    pub pitch_min: f32,
    pub pitch_max: f32,
    pub distance_min: f32,
    pub distance_max: f32,
}

impl RuntimeCameraTuning {
    fn from_asset(
        asset: RuntimeCameraTuningAsset,
        path: &str,
    ) -> Result<Self, UiCameraTuningLoadError> {
        require_finite(
            path,
            "runtime.default_yaw_degrees",
            asset.default_yaw_degrees,
        )?;
        require_finite(
            path,
            "runtime.default_pitch_degrees",
            asset.default_pitch_degrees,
        )?;
        require_positive(path, "runtime.default_distance", asset.default_distance)?;
        require_non_negative(path, "runtime.edge_scroll_margin", asset.edge_scroll_margin)?;
        require_positive(path, "runtime.move_speed", asset.move_speed)?;
        require_positive(
            path,
            "runtime.speed_boost_multiplier",
            asset.speed_boost_multiplier,
        )?;
        require_positive(path, "runtime.drag_pan_factor", asset.drag_pan_factor)?;
        require_positive(path, "runtime.rotate_sensitivity", asset.rotate_sensitivity)?;
        require_positive(path, "runtime.zoom_factor", asset.zoom_factor)?;
        require_positive(path, "runtime.distance_min", asset.distance_min)?;
        require_positive(path, "runtime.distance_max", asset.distance_max)?;

        if asset.pitch_min_degrees >= asset.pitch_max_degrees {
            return Err(validation_error(
                path,
                "runtime.pitch_min_degrees must be less than runtime.pitch_max_degrees",
            ));
        }
        if asset.distance_min > asset.distance_max {
            return Err(validation_error(
                path,
                "runtime.distance_min must be less than or equal to runtime.distance_max",
            ));
        }

        let tuning = Self {
            default_yaw: asset.default_yaw_degrees.to_radians(),
            default_pitch: asset.default_pitch_degrees.to_radians(),
            default_distance: asset.default_distance,
            edge_scroll_margin: asset.edge_scroll_margin,
            move_speed: asset.move_speed,
            speed_boost_multiplier: asset.speed_boost_multiplier,
            drag_pan_factor: asset.drag_pan_factor,
            rotate_sensitivity: asset.rotate_sensitivity,
            zoom_factor: asset.zoom_factor,
            pitch_min: asset.pitch_min_degrees.to_radians(),
            pitch_max: asset.pitch_max_degrees.to_radians(),
            distance_min: asset.distance_min,
            distance_max: asset.distance_max,
        };

        if tuning.default_pitch < tuning.pitch_min || tuning.default_pitch > tuning.pitch_max {
            return Err(validation_error(
                path,
                "runtime.default_pitch_degrees must fall within the authored pitch range",
            ));
        }
        if tuning.default_distance < tuning.distance_min
            || tuning.default_distance > tuning.distance_max
        {
            return Err(validation_error(
                path,
                "runtime.default_distance must fall within the authored distance range",
            ));
        }

        Ok(tuning)
    }

    pub fn clamp_pitch(self, pitch: f32) -> f32 {
        pitch.clamp(self.pitch_min, self.pitch_max)
    }

    pub fn clamp_distance(self, distance: f32) -> f32 {
        distance.clamp(self.distance_min, self.distance_max)
    }

    pub fn default_controller(self) -> RtsCameraController {
        RtsCameraController {
            focus: Vec2::ZERO,
            yaw: self.default_yaw,
            pitch: self.default_pitch,
            distance: self.default_distance,
            initialized: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpeningCameraTuning {
    pub point_limit_for_clearing_bounds: usize,
    pub aspect_ratio_clamp_max: f32,
    pub clearing_bounds: OpeningCameraClearingBoundsTuning,
    pub point_cluster: OpeningCameraPointClusterTuning,
    pub clearing_only: OpeningCameraClearingOnlyTuning,
    pub map_fallback_distance_multiplier: f32,
}

impl OpeningCameraTuning {
    fn from_asset(
        asset: super::asset::OpeningCameraTuningAsset,
        path: &str,
    ) -> Result<Self, UiCameraTuningLoadError> {
        if asset.point_limit_for_clearing_bounds == 0 {
            return Err(validation_error(
                path,
                "opening.point_limit_for_clearing_bounds must be greater than zero",
            ));
        }
        if asset.aspect_ratio_clamp_max < 1.0 {
            return Err(validation_error(
                path,
                "opening.aspect_ratio_clamp_max must be at least 1.0",
            ));
        }
        if asset.map_fallback_distance_multiplier <= 0.0 {
            return Err(validation_error(
                path,
                "opening.map_fallback_distance_multiplier must be greater than zero",
            ));
        }

        Ok(Self {
            point_limit_for_clearing_bounds: asset.point_limit_for_clearing_bounds,
            aspect_ratio_clamp_max: asset.aspect_ratio_clamp_max,
            clearing_bounds: OpeningCameraClearingBoundsTuning::from_asset(
                asset.clearing_bounds,
                path,
            )?,
            point_cluster: OpeningCameraPointClusterTuning::from_asset(asset.point_cluster, path)?,
            clearing_only: OpeningCameraClearingOnlyTuning::from_asset(asset.clearing_only, path)?,
            map_fallback_distance_multiplier: asset.map_fallback_distance_multiplier,
        })
    }

    pub fn clamped_aspect_ratio(self, viewport_size: Vec2) -> f32 {
        viewport_size.x.max(1.0) / viewport_size.y.max(1.0).max(1.0)
    }

    pub fn frame_aspect_ratio(self, viewport_size: Vec2) -> f32 {
        self.clamped_aspect_ratio(viewport_size)
            .clamp(1.0, self.aspect_ratio_clamp_max)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpeningCameraFrameRangeTuning {
    pub padding: Vec2,
    pub distance_multiplier: f32,
    pub distance_min: f32,
    pub distance_max: f32,
}

impl OpeningCameraFrameRangeTuning {
    fn from_asset(
        asset: OpeningCameraFrameRangeAsset,
        path: &str,
        label: &str,
    ) -> Result<Self, UiCameraTuningLoadError> {
        if asset.distance_multiplier <= 0.0 {
            return Err(validation_error(
                path,
                format!("{label}.distance_multiplier must be greater than zero"),
            ));
        }
        if asset.distance_min > asset.distance_max {
            return Err(validation_error(
                path,
                format!("{label}.distance_min must be less than or equal to distance_max"),
            ));
        }

        Ok(Self {
            padding: Vec2::new(asset.padding_x, asset.padding_y),
            distance_multiplier: asset.distance_multiplier,
            distance_min: asset.distance_min,
            distance_max: asset.distance_max,
        })
    }

    pub fn framed_distance(self, span: Vec2, aspect_ratio: f32) -> f32 {
        (span.x.max(span.y * aspect_ratio) * self.distance_multiplier)
            .clamp(self.distance_min, self.distance_max)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpeningCameraClearingBoundsTuning {
    pub frame: OpeningCameraFrameRangeTuning,
    pub focus_blend: f32,
    pub focus_offset: Vec2,
}

impl OpeningCameraClearingBoundsTuning {
    fn from_asset(
        asset: OpeningCameraClearingBoundsAsset,
        path: &str,
    ) -> Result<Self, UiCameraTuningLoadError> {
        if !(0.0..=1.0).contains(&asset.focus_blend) {
            return Err(validation_error(
                path,
                "opening.clearing_bounds.focus_blend must be between 0.0 and 1.0",
            ));
        }

        Ok(Self {
            frame: OpeningCameraFrameRangeTuning::from_asset(
                asset.frame,
                path,
                "opening.clearing_bounds.frame",
            )?,
            focus_blend: asset.focus_blend,
            focus_offset: Vec2::new(asset.focus_offset_x, asset.focus_offset_y),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpeningCameraPointClusterTuning {
    pub frame: OpeningCameraFrameRangeTuning,
    pub focus_ratio: Vec2,
    pub focus_offset: Vec2,
}

impl OpeningCameraPointClusterTuning {
    fn from_asset(
        asset: OpeningCameraPointClusterAsset,
        path: &str,
    ) -> Result<Self, UiCameraTuningLoadError> {
        Ok(Self {
            frame: OpeningCameraFrameRangeTuning::from_asset(
                asset.frame,
                path,
                "opening.point_cluster.frame",
            )?,
            focus_ratio: Vec2::new(asset.focus_x_ratio, asset.focus_y_ratio),
            focus_offset: Vec2::new(asset.focus_offset_x, asset.focus_offset_y),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpeningCameraClearingOnlyTuning {
    pub frame: OpeningCameraFrameRangeTuning,
    pub focus_offset: Vec2,
}

impl OpeningCameraClearingOnlyTuning {
    fn from_asset(
        asset: OpeningCameraClearingOnlyAsset,
        path: &str,
    ) -> Result<Self, UiCameraTuningLoadError> {
        Ok(Self {
            frame: OpeningCameraFrameRangeTuning::from_asset(
                asset.frame,
                path,
                "opening.clearing_only.frame",
            )?,
            focus_offset: Vec2::new(asset.focus_offset_x, asset.focus_offset_y),
        })
    }
}

#[cfg(test)]
pub fn default_ui_camera_tuning() -> UiCameraTuning {
    crate::gameplay::ui::authored_data::test_ui_authored_data().camera_tuning
}
