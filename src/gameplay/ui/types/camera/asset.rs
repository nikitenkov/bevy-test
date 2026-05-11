use bevy::reflect::TypePath;
use serde::Deserialize;

use crate::prelude::*;

pub const UI_CAMERA_TUNING_ASSET_PATH: &str = "data/ui/camera.ron";

#[derive(Asset, TypePath, Debug, Clone, PartialEq, Deserialize)]
pub struct UiCameraTuningAsset {
    pub runtime: RuntimeCameraTuningAsset,
    pub opening: OpeningCameraTuningAsset,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RuntimeCameraTuningAsset {
    pub default_yaw_degrees: f32,
    pub default_pitch_degrees: f32,
    pub default_distance: f32,
    pub edge_scroll_margin: f32,
    pub move_speed: f32,
    pub speed_boost_multiplier: f32,
    pub drag_pan_factor: f32,
    pub rotate_sensitivity: f32,
    pub zoom_factor: f32,
    pub pitch_min_degrees: f32,
    pub pitch_max_degrees: f32,
    pub distance_min: f32,
    pub distance_max: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct OpeningCameraTuningAsset {
    pub point_limit_for_clearing_bounds: usize,
    pub aspect_ratio_clamp_max: f32,
    pub clearing_bounds: OpeningCameraClearingBoundsAsset,
    pub point_cluster: OpeningCameraPointClusterAsset,
    pub clearing_only: OpeningCameraClearingOnlyAsset,
    pub map_fallback_distance_multiplier: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct OpeningCameraFrameRangeAsset {
    pub padding_x: f32,
    pub padding_y: f32,
    pub distance_multiplier: f32,
    pub distance_min: f32,
    pub distance_max: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct OpeningCameraClearingBoundsAsset {
    pub frame: OpeningCameraFrameRangeAsset,
    pub focus_blend: f32,
    pub focus_offset_x: f32,
    pub focus_offset_y: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct OpeningCameraPointClusterAsset {
    pub frame: OpeningCameraFrameRangeAsset,
    pub focus_x_ratio: f32,
    pub focus_y_ratio: f32,
    pub focus_offset_x: f32,
    pub focus_offset_y: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct OpeningCameraClearingOnlyAsset {
    pub frame: OpeningCameraFrameRangeAsset,
    pub focus_offset_x: f32,
    pub focus_offset_y: f32,
}
