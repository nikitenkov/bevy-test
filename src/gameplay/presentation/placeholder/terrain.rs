use std::borrow::Cow;

use super::assets::PlaceholderAssets;
use super::configs::{PlaceholderConfigs, TerrainFeaturePlaceholderProfileConfig};
use super::shared::{grid_to_vec2, rect_center, u32_to_f32};
use super::spec::LandmarkVisualPieceSpec;
use crate::gameplay::world::{ExplorationPresentationMode, WorldExplorationRead};
use crate::prelude::*;

pub fn terrain_feature_visual_piece_specs(
    visual_key: &str,
    rect: GridRect,
    assets: &PlaceholderAssets,
    configs: &PlaceholderConfigs,
) -> Vec<LandmarkVisualPieceSpec> {
    let Some(profile) = configs
        .terrain_feature_placeholder_catalog()
        .resolve_profile(visual_key)
    else {
        return Vec::new();
    };

    terrain_feature_visual_piece_specs_for_profile(profile, rect, assets)
}

pub fn terrain_feature_visual_piece_specs_with_exploration(
    visual_key: &str,
    rect: GridRect,
    assets: &PlaceholderAssets,
    configs: &PlaceholderConfigs,
    exploration: WorldExplorationRead<'_>,
    mode: ExplorationPresentationMode,
) -> Vec<LandmarkVisualPieceSpec> {
    if matches!(mode, ExplorationPresentationMode::Normal) && !exploration.is_rect_discovered(rect)
    {
        return Vec::new();
    }

    terrain_feature_visual_piece_specs(visual_key, rect, assets, configs)
}

fn terrain_feature_visual_piece_specs_for_profile(
    profile: &TerrainFeaturePlaceholderProfileConfig,
    rect: GridRect,
    assets: &PlaceholderAssets,
) -> Vec<LandmarkVisualPieceSpec> {
    let center = rect_center(rect);
    let cluster_origins =
        terrain_feature_cluster_origins(rect, profile.cell_width, profile.cell_height);
    let mesh = profile.mesh.handle(assets);
    let material = profile.material.handle(assets);
    let mut pieces = Vec::new();

    for (index, origin) in cluster_origins.into_iter().enumerate() {
        let relative = origin - center;
        let variant = &profile.variants[index % profile.variants.len()];
        pieces.push(terrain_feature_piece_spec(
            if index % 2 == 0 {
                profile.primary_label.as_ref()
            } else {
                profile.secondary_label.as_ref()
            },
            mesh.clone(),
            material.clone(),
            rect,
            relative,
            variant.height,
            variant.scale,
        ));
    }

    pieces
}

fn terrain_feature_cluster_origins(rect: GridRect, cell_width: u32, cell_height: u32) -> Vec<Vec2> {
    let columns = rect.size.x.div_ceil(cell_width).max(1);
    let rows = rect.size.y.div_ceil(cell_height).max(1);
    let column_spacing = u32_to_f32(rect.size.x) / u32_to_f32(columns);
    let row_spacing = u32_to_f32(rect.size.y) / u32_to_f32(rows);
    let min = grid_to_vec2(GridPosition::new(rect.min.x, rect.min.y));
    let max = grid_to_vec2(GridPosition::new(
        rect.max_exclusive().x - 1,
        rect.max_exclusive().y - 1,
    ));
    let mut origins = Vec::new();

    for row in 0..rows {
        for column in 0..columns {
            let base_x = u32_to_f32(column).mul_add(column_spacing, min.x - 0.5);
            let base_y = u32_to_f32(row).mul_add(row_spacing, min.y - 0.5);
            let offset_x = if row % 2 == 0 { 0.30 } else { 0.65 };
            let offset_y = if column % 2 == 0 { 0.38 } else { 0.70 };
            let x = (base_x + column_spacing * offset_x).clamp(min.x, max.x);
            let y = (base_y + row_spacing * offset_y).clamp(min.y, max.y);
            origins.push(Vec2::new(x, y));
        }
    }

    origins
}

fn terrain_feature_piece_spec(
    label: &str,
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
    rect: GridRect,
    offset: Vec2,
    height: f32,
    scale: Vec3,
) -> LandmarkVisualPieceSpec {
    LandmarkVisualPieceSpec {
        label: Cow::Owned(label.to_string()),
        mesh,
        material,
        transform: terrain_feature_piece_transform(rect, offset, height, scale),
    }
}

fn terrain_feature_piece_transform(
    rect: GridRect,
    offset: Vec2,
    elevation: f32,
    scale: Vec3,
) -> Transform {
    let center = rect_center(rect) + offset;
    Transform::from_translation(Vec3::new(center.x, elevation, center.y)).with_scale(scale)
}
