use std::borrow::Cow;

use super::assets::PlaceholderAssets;
use super::configs::StructureVisualConfig;
use super::shared::child_piece_transform;
use super::spec::{LandmarkVisualPieceSpec, PlaceholderVisualSpec};
use crate::prelude::*;

pub struct StructurePlaceholderRootSpec {
    label: Cow<'static, str>,
    material: Handle<StandardMaterial>,
    transform: Transform,
}

impl StructurePlaceholderRootSpec {
    pub fn new(
        label: impl Into<Cow<'static, str>>,
        material: Handle<StandardMaterial>,
        transform: Transform,
    ) -> Self {
        Self {
            label: label.into(),
            material,
            transform,
        }
    }
}

pub fn structure_visual_spec(
    root: StructurePlaceholderRootSpec,
    config: &StructureVisualConfig,
    assets: &PlaceholderAssets,
) -> PlaceholderVisualSpec {
    let transform = root.transform;
    PlaceholderVisualSpec {
        root_label: root.label,
        mesh: assets.cuboid_mesh.clone(),
        material: root.material,
        transform,
        pieces: structure_piece_specs(config, transform, assets),
    }
}

fn structure_piece_specs(
    config: &StructureVisualConfig,
    parent: Transform,
    assets: &PlaceholderAssets,
) -> Vec<LandmarkVisualPieceSpec> {
    config
        .pieces
        .iter()
        .map(|piece| LandmarkVisualPieceSpec {
            label: piece.label.clone().into(),
            mesh: piece.mesh.handle(assets),
            material: piece.material.handle(assets),
            transform: child_piece_transform(parent, piece.pose.clone().into()),
        })
        .collect()
}
