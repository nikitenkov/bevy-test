use std::borrow::Cow;

use super::assets::PlaceholderAssets;
use super::configs::PlaceholderMaterialId;
use super::shared::{
    child_piece_spec, child_piece_transform, ground_contact_piece_spec, rect_center, u32_to_f32,
};
use super::spec::{LandmarkVisualPieceSpec, PlaceholderVisualSpec};
use crate::gameplay::farming::{
    CropWorkKind, FieldCellState, FieldFootprint, FieldHarvestState, FieldLifecycleStage,
    FieldSeasonalWorkState,
};
use crate::prelude::*;

const FIELD_BASE_HEIGHT: f32 = 0.08;
const FIELD_BASE_ELEVATION: f32 = FIELD_BASE_HEIGHT / 2.0;
const FIELD_PREVIEW_HEIGHT: f32 = 0.10;
const FIELD_PREVIEW_ELEVATION: f32 = 0.07;
const FIELD_ROW_ELEVATION: f32 = 0.07;
const FIELD_TALL_ROW_ELEVATION: f32 = 0.18;
const FIELD_EDGE_THICKNESS: f32 = 0.07;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CultivatedFieldVisualStage {
    Fallow,
    Plowed,
    Sown,
    Growing,
    Tended,
    ReadyToHarvest,
    Harvested,
}

impl CultivatedFieldVisualStage {
    pub const fn key(self) -> &'static str {
        match self {
            Self::Fallow => "fallow",
            Self::Plowed => "plowed",
            Self::Sown => "sown",
            Self::Growing => "growing",
            Self::Tended => "tended",
            Self::ReadyToHarvest => "ready_to_harvest",
            Self::Harvested => "harvested",
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Fallow => "Fallow",
            Self::Plowed => "Plowed",
            Self::Sown => "Sown",
            Self::Growing => "Growing",
            Self::Tended => "Tended",
            Self::ReadyToHarvest => "Ready",
            Self::Harvested => "Harvested",
        }
    }

    const fn base_material_id(self) -> &'static str {
        match self {
            Self::Fallow => "field_fallow",
            Self::Plowed => "field_soil",
            Self::Sown => "field_soil",
            Self::Growing => "field_soil",
            Self::Tended => "field_soil",
            Self::ReadyToHarvest => "field_ready_base",
            Self::Harvested => "field_harvested_base",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CultivatedFieldCellVisualDescriptor {
    pub position: GridPosition,
    pub stage: CultivatedFieldVisualStage,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CultivatedFieldVisualDescriptor {
    pub footprint: FieldFootprint,
    pub stage: CultivatedFieldVisualStage,
    pub cell_stages: Vec<CultivatedFieldCellVisualDescriptor>,
    pub crop_label: Option<String>,
    pub crop_presentation_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldDesignationPreviewVisualDescriptor {
    pub rect: GridRect,
    pub valid: bool,
}

pub fn cultivated_field_visual_stage(
    stage: FieldLifecycleStage,
    work_state: &FieldSeasonalWorkState,
    harvest_state: FieldHarvestState,
) -> CultivatedFieldVisualStage {
    match stage {
        FieldLifecycleStage::Fallow => CultivatedFieldVisualStage::Fallow,
        FieldLifecycleStage::Prepared => CultivatedFieldVisualStage::Plowed,
        FieldLifecycleStage::Sown => CultivatedFieldVisualStage::Sown,
        FieldLifecycleStage::Growing if work_state.is_step_complete(CropWorkKind::Tending) => {
            CultivatedFieldVisualStage::Tended
        }
        FieldLifecycleStage::Growing => CultivatedFieldVisualStage::Growing,
        FieldLifecycleStage::Harvestable if harvest_state.is_exhausted() => {
            CultivatedFieldVisualStage::Harvested
        }
        FieldLifecycleStage::Harvestable => CultivatedFieldVisualStage::ReadyToHarvest,
        FieldLifecycleStage::Harvested => CultivatedFieldVisualStage::Harvested,
    }
}

pub fn cultivated_field_cell_visual_stage(cell: &FieldCellState) -> CultivatedFieldVisualStage {
    cultivated_field_visual_stage(
        cell.lifecycle_stage(),
        cell.seasonal_work_state(),
        cell.harvest_state(),
    )
}

pub fn cultivated_field_placeholder_visual_spec(
    descriptor: &CultivatedFieldVisualDescriptor,
    assets: &PlaceholderAssets,
) -> Option<PlaceholderVisualSpec> {
    let rect = descriptor.footprint.bounds()?;
    let center = rect_center(rect);
    let dimensions = rect_dimensions(rect);
    let use_mixed_cells = !descriptor.cell_stages.is_empty()
        && descriptor
            .cell_stages
            .iter()
            .any(|cell| cell.stage != descriptor.stage);
    let root_label = descriptor.crop_label.as_deref().map_or_else(
        || {
            if use_mixed_cells {
                "Mixed Field".to_string()
            } else {
                format!("{} Field", descriptor.stage.label())
            }
        },
        |crop| {
            if use_mixed_cells {
                format!("{crop} Mixed")
            } else {
                format!("{crop} {}", descriptor.stage.label())
            }
        },
    );
    let transform =
        Transform::from_translation(Vec3::new(center.x, FIELD_BASE_ELEVATION, center.y))
            .with_scale(Vec3::new(dimensions.x, FIELD_BASE_HEIGHT, dimensions.y));
    let material_id = if use_mixed_cells {
        "field_boundary"
    } else {
        descriptor.stage.base_material_id()
    };

    Some(PlaceholderVisualSpec {
        root_label: root_label.into(),
        mesh: assets.cuboid_mesh.clone(),
        material: field_material(assets, material_id),
        transform,
        pieces: if use_mixed_cells {
            mixed_field_piece_specs(transform, rect, &descriptor.cell_stages, assets)
        } else {
            field_piece_specs(transform, rect, descriptor.stage, assets)
        },
    })
}

pub fn field_designation_preview_placeholder_visual_spec(
    descriptor: &FieldDesignationPreviewVisualDescriptor,
    assets: &PlaceholderAssets,
) -> Option<PlaceholderVisualSpec> {
    if descriptor.rect.size.x == 0 || descriptor.rect.size.y == 0 {
        return None;
    }

    let center = rect_center(descriptor.rect);
    let dimensions = rect_dimensions(descriptor.rect);
    let material = if descriptor.valid {
        assets.preview_valid_material.clone()
    } else {
        assets.preview_invalid_material.clone()
    };

    Some(PlaceholderVisualSpec {
        root_label: if descriptor.valid {
            "Valid Field Preview".into()
        } else {
            "Invalid Field Preview".into()
        },
        mesh: assets.cuboid_mesh.clone(),
        material,
        transform: Transform::from_translation(Vec3::new(
            center.x,
            FIELD_PREVIEW_ELEVATION,
            center.y,
        ))
        .with_scale(Vec3::new(dimensions.x, FIELD_PREVIEW_HEIGHT, dimensions.y)),
        pieces: preview_piece_specs(descriptor.rect, descriptor.valid, assets),
    })
}

fn field_piece_specs(
    parent: Transform,
    rect: GridRect,
    stage: CultivatedFieldVisualStage,
    assets: &PlaceholderAssets,
) -> Vec<LandmarkVisualPieceSpec> {
    let mut pieces = field_frame_piece_specs(parent, rect, assets);

    match stage {
        CultivatedFieldVisualStage::Fallow => {
            pieces.extend(row_piece_specs(
                parent,
                rect,
                assets,
                "DormantStubble",
                "field_stubble",
                Vec3::new(0.78, 0.055, 0.05),
                FIELD_ROW_ELEVATION,
            ));
        }
        CultivatedFieldVisualStage::Plowed => {
            pieces.extend(row_piece_specs(
                parent,
                rect,
                assets,
                "Furrow",
                "field_ridge",
                Vec3::new(0.88, 0.06, 0.06),
                FIELD_ROW_ELEVATION,
            ));
        }
        CultivatedFieldVisualStage::Sown => {
            pieces.extend(row_piece_specs(
                parent,
                rect,
                assets,
                "SeededFurrow",
                "field_ridge",
                Vec3::new(0.86, 0.055, 0.055),
                FIELD_ROW_ELEVATION,
            ));
            pieces.extend(seed_piece_specs(parent, rect, assets));
        }
        CultivatedFieldVisualStage::Growing => {
            pieces.extend(row_piece_specs(
                parent,
                rect,
                assets,
                "SproutRow",
                "field_sprout",
                Vec3::new(0.82, 0.18, 0.08),
                FIELD_ROW_ELEVATION + 0.05,
            ));
        }
        CultivatedFieldVisualStage::Tended => {
            pieces.extend(row_piece_specs(
                parent,
                rect,
                assets,
                "TendedRow",
                "field_tended",
                Vec3::new(0.86, 0.28, 0.10),
                FIELD_TALL_ROW_ELEVATION,
            ));
        }
        CultivatedFieldVisualStage::ReadyToHarvest => {
            pieces.extend(row_piece_specs(
                parent,
                rect,
                assets,
                "GrainRow",
                "field_ready",
                Vec3::new(0.84, 0.36, 0.09),
                FIELD_TALL_ROW_ELEVATION + 0.05,
            ));
            pieces.extend(row_piece_specs(
                parent,
                rect,
                assets,
                "SeedHead",
                "field_seed_head",
                Vec3::new(0.74, 0.08, 0.12),
                FIELD_TALL_ROW_ELEVATION + 0.25,
            ));
        }
        CultivatedFieldVisualStage::Harvested => {
            pieces.extend(row_piece_specs(
                parent,
                rect,
                assets,
                "CutStubble",
                "field_stubble",
                Vec3::new(0.82, 0.10, 0.07),
                FIELD_ROW_ELEVATION + 0.02,
            ));
        }
    }

    pieces
}

fn field_frame_piece_specs(
    parent: Transform,
    rect: GridRect,
    assets: &PlaceholderAssets,
) -> Vec<LandmarkVisualPieceSpec> {
    let dimensions = rect_dimensions(rect);

    vec![
        ground_contact_piece_spec(
            "GroundContact",
            parent,
            assets,
            Vec3::new(0.0, -0.035, 0.0),
            Vec3::new(dimensions.x * 1.02, 1.0, dimensions.y * 1.02),
        ),
        child_piece_spec(
            "NorthEdge",
            assets.cuboid_mesh.clone(),
            field_material(assets, "field_boundary"),
            parent,
            Vec3::new(0.0, 0.045, -dimensions.y / 2.0 + FIELD_EDGE_THICKNESS / 2.0),
            Vec3::new(dimensions.x, 0.055, FIELD_EDGE_THICKNESS),
        ),
        child_piece_spec(
            "SouthEdge",
            assets.cuboid_mesh.clone(),
            field_material(assets, "field_boundary"),
            parent,
            Vec3::new(0.0, 0.045, dimensions.y / 2.0 - FIELD_EDGE_THICKNESS / 2.0),
            Vec3::new(dimensions.x, 0.055, FIELD_EDGE_THICKNESS),
        ),
        child_piece_spec(
            "WestEdge",
            assets.cuboid_mesh.clone(),
            field_material(assets, "field_boundary"),
            parent,
            Vec3::new(-dimensions.x / 2.0 + FIELD_EDGE_THICKNESS / 2.0, 0.045, 0.0),
            Vec3::new(FIELD_EDGE_THICKNESS, 0.055, dimensions.y),
        ),
        child_piece_spec(
            "EastEdge",
            assets.cuboid_mesh.clone(),
            field_material(assets, "field_boundary"),
            parent,
            Vec3::new(dimensions.x / 2.0 - FIELD_EDGE_THICKNESS / 2.0, 0.045, 0.0),
            Vec3::new(FIELD_EDGE_THICKNESS, 0.055, dimensions.y),
        ),
    ]
}

fn mixed_field_piece_specs(
    parent: Transform,
    rect: GridRect,
    cell_stages: &[CultivatedFieldCellVisualDescriptor],
    assets: &PlaceholderAssets,
) -> Vec<LandmarkVisualPieceSpec> {
    let mut pieces = field_frame_piece_specs(parent, rect, assets);

    for cell in cell_stages {
        pieces.extend(field_cell_piece_specs(parent, rect, cell, assets));
    }

    pieces
}

fn field_cell_piece_specs(
    parent: Transform,
    field_rect: GridRect,
    cell: &CultivatedFieldCellVisualDescriptor,
    assets: &PlaceholderAssets,
) -> Vec<LandmarkVisualPieceSpec> {
    let center = rect_center(field_rect);
    let cell_center = Vec2::new(
        cell.position.0.x as f32 + 0.5,
        cell.position.0.y as f32 + 0.5,
    );
    let local_offset = Vec3::new(cell_center.x - center.x, 0.0, cell_center.y - center.y);
    let prefix = format!(
        "Cell{}_{}{}",
        cell.position.0.x,
        cell.position.0.y,
        cell.stage.label()
    );
    let mut pieces = vec![owned_child_piece_spec(
        format!("{prefix}Base"),
        assets.cuboid_mesh.clone(),
        field_material(assets, cell.stage.base_material_id()),
        parent,
        local_offset + Vec3::new(0.0, 0.005, 0.0),
        Vec3::new(0.92, FIELD_BASE_HEIGHT, 0.92),
    )];

    match cell.stage {
        CultivatedFieldVisualStage::Fallow => pieces.push(field_cell_marker_piece(
            &format!("{prefix}Stubble"),
            assets,
            parent,
            local_offset + Vec3::new(0.0, FIELD_ROW_ELEVATION, 0.0),
            Vec3::new(0.56, 0.08, 0.08),
            "field_stubble",
        )),
        CultivatedFieldVisualStage::Plowed => pieces.push(field_cell_marker_piece(
            &format!("{prefix}Furrow"),
            assets,
            parent,
            local_offset + Vec3::new(0.0, FIELD_ROW_ELEVATION, 0.0),
            Vec3::new(0.68, 0.09, 0.09),
            "field_ridge",
        )),
        CultivatedFieldVisualStage::Sown => {
            pieces.push(field_cell_marker_piece(
                &format!("{prefix}Furrow"),
                assets,
                parent,
                local_offset + Vec3::new(0.0, FIELD_ROW_ELEVATION, 0.0),
                Vec3::new(0.68, 0.08, 0.08),
                "field_ridge",
            ));
            pieces.push(field_cell_seed_piece(
                &format!("{prefix}SeedWest"),
                assets,
                parent,
                local_offset + Vec3::new(-0.18, FIELD_ROW_ELEVATION + 0.04, 0.0),
            ));
            pieces.push(field_cell_seed_piece(
                &format!("{prefix}SeedEast"),
                assets,
                parent,
                local_offset + Vec3::new(0.18, FIELD_ROW_ELEVATION + 0.04, 0.0),
            ));
        }
        CultivatedFieldVisualStage::Growing => pieces.push(field_cell_marker_piece(
            &format!("{prefix}Sprout"),
            assets,
            parent,
            local_offset + Vec3::new(0.0, FIELD_ROW_ELEVATION + 0.06, 0.0),
            Vec3::new(0.50, 0.18, 0.12),
            "field_sprout",
        )),
        CultivatedFieldVisualStage::Tended => pieces.push(field_cell_marker_piece(
            &format!("{prefix}Tended"),
            assets,
            parent,
            local_offset + Vec3::new(0.0, FIELD_TALL_ROW_ELEVATION, 0.0),
            Vec3::new(0.60, 0.26, 0.14),
            "field_tended",
        )),
        CultivatedFieldVisualStage::ReadyToHarvest => {
            pieces.push(field_cell_marker_piece(
                &format!("{prefix}Grain"),
                assets,
                parent,
                local_offset + Vec3::new(0.0, FIELD_TALL_ROW_ELEVATION + 0.04, 0.0),
                Vec3::new(0.58, 0.34, 0.14),
                "field_ready",
            ));
            pieces.push(field_cell_marker_piece(
                &format!("{prefix}SeedHead"),
                assets,
                parent,
                local_offset + Vec3::new(0.0, FIELD_TALL_ROW_ELEVATION + 0.22, 0.0),
                Vec3::new(0.42, 0.08, 0.14),
                "field_seed_head",
            ));
        }
        CultivatedFieldVisualStage::Harvested => pieces.push(field_cell_marker_piece(
            &format!("{prefix}Cut"),
            assets,
            parent,
            local_offset + Vec3::new(0.0, FIELD_ROW_ELEVATION + 0.02, 0.0),
            Vec3::new(0.60, 0.11, 0.11),
            "field_stubble",
        )),
    }

    pieces
}

fn field_cell_marker_piece(
    label: &str,
    assets: &PlaceholderAssets,
    parent: Transform,
    offset: Vec3,
    scale: Vec3,
    material_id: &str,
) -> LandmarkVisualPieceSpec {
    owned_child_piece_spec(
        label.to_string(),
        assets.cuboid_mesh.clone(),
        field_material(assets, material_id),
        parent,
        offset,
        scale,
    )
}

fn field_cell_seed_piece(
    label: &str,
    assets: &PlaceholderAssets,
    parent: Transform,
    offset: Vec3,
) -> LandmarkVisualPieceSpec {
    owned_child_piece_spec(
        label.to_string(),
        assets.sphere_mesh.clone(),
        field_material(assets, "field_seed"),
        parent,
        offset,
        Vec3::splat(0.09),
    )
}

fn preview_piece_specs(
    rect: GridRect,
    valid: bool,
    assets: &PlaceholderAssets,
) -> Vec<LandmarkVisualPieceSpec> {
    let dimensions = rect_dimensions(rect);
    let center = rect_center(rect);
    let parent =
        Transform::from_translation(Vec3::new(center.x, FIELD_PREVIEW_ELEVATION, center.y))
            .with_scale(Vec3::new(dimensions.x, FIELD_PREVIEW_HEIGHT, dimensions.y));
    let material = if valid {
        field_material(assets, "field_preview_valid_edge")
    } else {
        field_material(assets, "field_preview_invalid_edge")
    };

    vec![
        child_piece_spec(
            "PreviewNorthEdge",
            assets.cuboid_mesh.clone(),
            material.clone(),
            parent,
            Vec3::new(0.0, 0.07, -dimensions.y / 2.0 + FIELD_EDGE_THICKNESS / 2.0),
            Vec3::new(dimensions.x, 0.08, FIELD_EDGE_THICKNESS),
        ),
        child_piece_spec(
            "PreviewSouthEdge",
            assets.cuboid_mesh.clone(),
            material.clone(),
            parent,
            Vec3::new(0.0, 0.07, dimensions.y / 2.0 - FIELD_EDGE_THICKNESS / 2.0),
            Vec3::new(dimensions.x, 0.08, FIELD_EDGE_THICKNESS),
        ),
        child_piece_spec(
            "PreviewWestEdge",
            assets.cuboid_mesh.clone(),
            material.clone(),
            parent,
            Vec3::new(-dimensions.x / 2.0 + FIELD_EDGE_THICKNESS / 2.0, 0.07, 0.0),
            Vec3::new(FIELD_EDGE_THICKNESS, 0.08, dimensions.y),
        ),
        child_piece_spec(
            "PreviewEastEdge",
            assets.cuboid_mesh.clone(),
            material,
            parent,
            Vec3::new(dimensions.x / 2.0 - FIELD_EDGE_THICKNESS / 2.0, 0.07, 0.0),
            Vec3::new(FIELD_EDGE_THICKNESS, 0.08, dimensions.y),
        ),
    ]
}

fn row_piece_specs(
    parent: Transform,
    rect: GridRect,
    assets: &PlaceholderAssets,
    label_prefix: &'static str,
    material_id: &'static str,
    scale_factors: Vec3,
    elevation: f32,
) -> Vec<LandmarkVisualPieceSpec> {
    let dimensions = rect_dimensions(rect);
    let row_count = row_count(rect);
    let spacing = dimensions.y / (row_count as f32 + 1.0);
    let material = field_material(assets, material_id);

    (0..row_count)
        .map(|index| {
            let z = -dimensions.y / 2.0 + spacing * (index as f32 + 1.0);
            owned_child_piece_spec(
                row_label(label_prefix, index),
                assets.cuboid_mesh.clone(),
                material.clone(),
                parent,
                Vec3::new(0.0, elevation, z),
                Vec3::new(
                    dimensions.x * scale_factors.x,
                    scale_factors.y,
                    scale_factors.z,
                ),
            )
        })
        .collect()
}

fn seed_piece_specs(
    parent: Transform,
    rect: GridRect,
    assets: &PlaceholderAssets,
) -> Vec<LandmarkVisualPieceSpec> {
    let dimensions = rect_dimensions(rect);
    let row_count = row_count(rect).min(4);
    let spacing = dimensions.y / (row_count as f32 + 1.0);
    let material = field_material(assets, "field_seed");

    (0..row_count)
        .flat_map(|row| {
            let z = -dimensions.y / 2.0 + spacing * (row as f32 + 1.0);
            [
                owned_child_piece_spec(
                    row_label("SeedWest", row),
                    assets.sphere_mesh.clone(),
                    material.clone(),
                    parent,
                    Vec3::new(-dimensions.x * 0.23, FIELD_ROW_ELEVATION + 0.04, z),
                    Vec3::splat(0.09),
                ),
                owned_child_piece_spec(
                    row_label("SeedEast", row),
                    assets.sphere_mesh.clone(),
                    material.clone(),
                    parent,
                    Vec3::new(dimensions.x * 0.23, FIELD_ROW_ELEVATION + 0.04, z),
                    Vec3::splat(0.09),
                ),
            ]
        })
        .collect()
}

fn row_count(rect: GridRect) -> usize {
    usize::try_from(rect.size.y.saturating_mul(2).clamp(2, 6)).unwrap_or(6)
}

fn row_label(prefix: &'static str, index: usize) -> String {
    format!("{prefix}{index}")
}

fn owned_child_piece_spec(
    label: String,
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
    parent: Transform,
    offset: Vec3,
    scale: Vec3,
) -> LandmarkVisualPieceSpec {
    LandmarkVisualPieceSpec {
        label: Cow::Owned(label),
        mesh,
        material,
        transform: child_piece_transform(parent, super::shared::ChildPiecePose::new(offset, scale)),
    }
}

fn rect_dimensions(rect: GridRect) -> Vec2 {
    Vec2::new(u32_to_f32(rect.size.x), u32_to_f32(rect.size.y))
}

fn field_material(assets: &PlaceholderAssets, id: &str) -> Handle<StandardMaterial> {
    PlaceholderMaterialId::from(id).handle(assets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::presentation::placeholder::test_support::{
        assert_has_piece, placeholder_test_world,
    };

    fn assets_from_world() -> (World, PlaceholderAssets) {
        let world = placeholder_test_world(false);
        let assets = world.resource::<PlaceholderAssets>().clone();
        (world, assets)
    }

    fn descriptor(stage: CultivatedFieldVisualStage) -> CultivatedFieldVisualDescriptor {
        CultivatedFieldVisualDescriptor {
            footprint: FieldFootprint::rectangle(GridRect::new(2, 3, 3, 2)),
            stage,
            cell_stages: Vec::new(),
            crop_label: Some("Barley Field".to_string()),
            crop_presentation_id: Some("barley_field".to_string()),
        }
    }

    #[test]
    fn cultivated_field_visual_stage_tracks_lifecycle_and_tending() {
        let mut summer = FieldSeasonalWorkState::new(Season::Summer);
        assert_eq!(
            cultivated_field_visual_stage(
                FieldLifecycleStage::Prepared,
                &summer,
                FieldHarvestState::default(),
            ),
            CultivatedFieldVisualStage::Plowed
        );
        assert_eq!(
            cultivated_field_visual_stage(
                FieldLifecycleStage::Growing,
                &summer,
                FieldHarvestState::default(),
            ),
            CultivatedFieldVisualStage::Growing
        );

        summer.begin_step(CropWorkKind::Tending);
        summer.complete_active_step();
        assert_eq!(
            cultivated_field_visual_stage(
                FieldLifecycleStage::Growing,
                &summer,
                FieldHarvestState::default(),
            ),
            CultivatedFieldVisualStage::Tended
        );
        assert_eq!(
            cultivated_field_visual_stage(
                FieldLifecycleStage::Harvestable,
                &summer,
                FieldHarvestState {
                    expected_units: 8,
                    harvested_units: 8,
                },
            ),
            CultivatedFieldVisualStage::Harvested
        );
    }

    #[test]
    fn cultivated_field_visuals_use_field_scale_and_distinct_stage_pieces() {
        let (_world, assets) = assets_from_world();
        let plowed = cultivated_field_placeholder_visual_spec(
            &descriptor(CultivatedFieldVisualStage::Plowed),
            &assets,
        )
        .unwrap();
        let ready = cultivated_field_placeholder_visual_spec(
            &descriptor(CultivatedFieldVisualStage::ReadyToHarvest),
            &assets,
        )
        .unwrap();

        assert_eq!(plowed.root_label, "Barley Field Plowed");
        assert_eq!(
            plowed.transform.scale,
            Vec3::new(3.0, FIELD_BASE_HEIGHT, 2.0)
        );
        assert_ne!(plowed.material, assets.material_node_material);
        assert_has_piece(&plowed, "Furrow0");
        assert_has_piece(&ready, "GrainRow0");
        assert_has_piece(&ready, "SeedHead0");
    }

    #[test]
    fn cultivated_field_visuals_render_mixed_cell_state_cues() {
        let (_world, assets) = assets_from_world();
        let spec = cultivated_field_placeholder_visual_spec(
            &CultivatedFieldVisualDescriptor {
                footprint: FieldFootprint::rectangle(GridRect::new(2, 3, 2, 2)),
                stage: CultivatedFieldVisualStage::Growing,
                cell_stages: vec![
                    CultivatedFieldCellVisualDescriptor {
                        position: GridPosition::new(2, 3),
                        stage: CultivatedFieldVisualStage::Plowed,
                    },
                    CultivatedFieldCellVisualDescriptor {
                        position: GridPosition::new(3, 3),
                        stage: CultivatedFieldVisualStage::Sown,
                    },
                    CultivatedFieldCellVisualDescriptor {
                        position: GridPosition::new(2, 4),
                        stage: CultivatedFieldVisualStage::ReadyToHarvest,
                    },
                    CultivatedFieldCellVisualDescriptor {
                        position: GridPosition::new(3, 4),
                        stage: CultivatedFieldVisualStage::Harvested,
                    },
                ],
                crop_label: Some("Barley Field".to_string()),
                crop_presentation_id: Some("barley_field".to_string()),
            },
            &assets,
        )
        .unwrap();

        assert_eq!(spec.root_label, "Barley Field Mixed");
        assert_has_piece(&spec, "Cell2_3PlowedBase");
        assert_has_piece(&spec, "Cell3_3SownSeedWest");
        assert_has_piece(&spec, "Cell2_4ReadyGrain");
        assert_has_piece(&spec, "Cell3_4HarvestedCut");
    }

    #[test]
    fn field_designation_preview_visuals_switch_material_by_validity() {
        let (_world, assets) = assets_from_world();
        let rect = GridRect::new(4, 5, 2, 3);
        let valid = field_designation_preview_placeholder_visual_spec(
            &FieldDesignationPreviewVisualDescriptor { rect, valid: true },
            &assets,
        )
        .unwrap();
        let invalid = field_designation_preview_placeholder_visual_spec(
            &FieldDesignationPreviewVisualDescriptor { rect, valid: false },
            &assets,
        )
        .unwrap();

        assert_eq!(valid.material, assets.preview_valid_material);
        assert_eq!(invalid.material, assets.preview_invalid_material);
        assert_eq!(
            valid.transform.scale,
            Vec3::new(2.0, FIELD_PREVIEW_HEIGHT, 3.0)
        );
        assert_has_piece(&valid, "PreviewNorthEdge");
        assert_has_piece(&invalid, "PreviewNorthEdge");
    }
}
