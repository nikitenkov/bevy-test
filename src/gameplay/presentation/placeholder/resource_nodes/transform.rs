use super::super::assets::PlaceholderAssets;
use super::super::configs::{
    ResourceNodeAxisScaleBandConfig, ResourceNodePlaceholderProfileConfig,
    ResourceNodeScaleBandConfig,
};
use super::super::shared::{
    grid_cell_center, ground_contact_piece_spec, terrain_contact_offset_y, u32_to_f32,
};
use super::super::spec::LandmarkVisualPieceSpec;
use crate::prelude::*;

impl ResourceNodeAxisScaleBandConfig {
    fn sample(self, remaining: u32) -> f32 {
        let remaining = u32_to_f32(remaining);
        remaining
            .mul_add(self.slope, self.base)
            .clamp(self.min, self.max)
    }
}

impl ResourceNodeScaleBandConfig {
    fn dimensions(self, remaining: u32) -> Vec3 {
        let width = self.width.sample(remaining);
        let height = self.height.sample(remaining);
        Vec3::new(width, height, width * self.depth_ratio)
    }
}

impl ResourceNodePlaceholderProfileConfig {
    pub fn root_mesh_handle(&self, assets: &PlaceholderAssets) -> Handle<Mesh> {
        self.root_mesh.handle(assets)
    }

    pub fn material_handle(&self, assets: &PlaceholderAssets) -> Handle<StandardMaterial> {
        self.material.handle(assets)
    }

    pub fn dimensions(&self, remaining: u32) -> Vec3 {
        self.scale_band.dimensions(remaining)
    }
}

pub fn resource_node_visual_transform_with_spec(
    position: GridPosition,
    stock: ResourceNodeStock,
    spec: &ResourceNodePlaceholderProfileConfig,
) -> Transform {
    let center = grid_cell_center(position);
    let dimensions = spec.dimensions(stock.remaining());
    Transform::from_translation(Vec3::new(center.x, dimensions.y / 2.0, center.y))
        .with_scale(dimensions)
}

pub fn resource_node_ground_contact_piece_spec(
    parent: Transform,
    spec: &ResourceNodePlaceholderProfileConfig,
    assets: &PlaceholderAssets,
) -> LandmarkVisualPieceSpec {
    let scale = Vec3::new(
        parent.scale.x * spec.ground_contact.x_multiplier,
        1.0,
        parent.scale.z * spec.ground_contact.z_multiplier,
    );

    ground_contact_piece_spec(
        "GroundContact",
        parent,
        assets,
        Vec3::new(0.0, terrain_contact_offset_y(parent, 0.02), 0.0),
        scale,
    )
}
