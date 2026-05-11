use std::borrow::Cow;

use serde::{Deserialize, Serialize};

pub use super::super::support::{grid_to_vec2, u32_to_f32};
use super::{LandmarkVisualPieceSpec, PlaceholderAssets};
use crate::prelude::*;

pub fn footprint_center(
    construction_catalog: &ConstructionCatalog,
    building: impl Into<BuildingContentId>,
    anchor: GridPosition,
) -> Vec2 {
    let building = building.into();
    match construction_catalog.lookup_building_footprint(&building, anchor, 1) {
        Ok(footprint) => footprint.center,
        Err(error) => {
            warn!(
                target: "construction",
                building = ?building,
                ?anchor,
                "failed to resolve placeholder footprint center: {error}"
            );
            grid_to_vec2(anchor)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChildPiecePose {
    pub offset: Vec3,
    pub scale: Vec3,
    pub pivot: Vec3,
    pub rotation: Quat,
}

impl ChildPiecePose {
    pub const fn new(offset: Vec3, scale: Vec3) -> Self {
        Self {
            offset,
            scale,
            pivot: Vec3::ZERO,
            rotation: Quat::IDENTITY,
        }
    }

    pub const fn with_pivot(mut self, pivot: Vec3) -> Self {
        self.pivot = pivot;
        self
    }

    pub const fn with_rotation(mut self, rotation: Quat) -> Self {
        self.rotation = rotation;
        self
    }

    pub fn with_pitch(self, radians: f32) -> Self {
        self.with_rotation(Quat::from_rotation_x(radians))
    }

    pub fn offset_by(mut self, delta: Vec3) -> Self {
        self.offset += delta;
        self
    }

    pub fn rotate_by(mut self, rotation: Quat) -> Self {
        self.rotation *= rotation;
        self
    }

    pub fn lerp(self, to: Self, weight: f32) -> Self {
        Self {
            offset: self.offset.lerp(to.offset, weight),
            scale: self.scale.lerp(to.scale, weight),
            pivot: self.pivot.lerp(to.pivot, weight),
            rotation: self.rotation.slerp(to.rotation, weight),
        }
    }
}

pub fn child_piece_transform(parent: Transform, pose: ChildPiecePose) -> Transform {
    let translation = pose.offset + pose.pivot - (pose.rotation * pose.pivot);
    Transform::from_translation(Vec3::new(
        translation.x / parent.scale.x,
        translation.y / parent.scale.y,
        translation.z / parent.scale.z,
    ))
    .with_rotation(pose.rotation)
    .with_scale(Vec3::new(
        pose.scale.x / parent.scale.x,
        pose.scale.y / parent.scale.y,
        pose.scale.z / parent.scale.z,
    ))
}

pub fn child_piece_spec(
    label: &'static str,
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
    parent: Transform,
    offset: Vec3,
    scale: Vec3,
) -> LandmarkVisualPieceSpec {
    posed_child_piece_spec(
        label,
        mesh,
        material,
        parent,
        ChildPiecePose::new(offset, scale),
    )
}

pub fn posed_child_piece_spec(
    label: &'static str,
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
    parent: Transform,
    pose: ChildPiecePose,
) -> LandmarkVisualPieceSpec {
    LandmarkVisualPieceSpec {
        label: Cow::Borrowed(label),
        mesh,
        material,
        transform: child_piece_transform(parent, pose),
    }
}

pub fn ground_contact_piece_spec(
    label: &'static str,
    parent: Transform,
    assets: &PlaceholderAssets,
    offset: Vec3,
    scale: Vec3,
) -> LandmarkVisualPieceSpec {
    child_piece_spec(
        label,
        assets.disk_mesh.clone(),
        assets.ground_contact_material.clone(),
        parent,
        offset,
        scale,
    )
}

pub struct PieceListBuilder<'a> {
    parent: Transform,
    assets: &'a PlaceholderAssets,
    pieces: Vec<LandmarkVisualPieceSpec>,
}

impl<'a> PieceListBuilder<'a> {
    pub fn new(parent: Transform, assets: &'a PlaceholderAssets) -> Self {
        Self {
            parent,
            assets,
            pieces: Vec::new(),
        }
    }

    pub fn cuboid(
        mut self,
        label: &'static str,
        material: Handle<StandardMaterial>,
        offset: impl Into<Vec3>,
        scale: impl Into<Vec3>,
    ) -> Self {
        self.pieces.push(child_piece_spec(
            label,
            self.assets.cuboid_mesh.clone(),
            material,
            self.parent,
            offset.into(),
            scale.into(),
        ));
        self
    }

    pub fn disk(
        mut self,
        label: &'static str,
        material: Handle<StandardMaterial>,
        offset: impl Into<Vec3>,
        scale: impl Into<Vec3>,
    ) -> Self {
        self.pieces.push(child_piece_spec(
            label,
            self.assets.disk_mesh.clone(),
            material,
            self.parent,
            offset.into(),
            scale.into(),
        ));
        self
    }

    pub fn ground_contact(
        mut self,
        label: &'static str,
        offset: impl Into<Vec3>,
        scale: impl Into<Vec3>,
    ) -> Self {
        self.pieces.push(ground_contact_piece_spec(
            label,
            self.parent,
            self.assets,
            offset.into(),
            scale.into(),
        ));
        self
    }

    pub fn build(self) -> Vec<LandmarkVisualPieceSpec> {
        self.pieces
    }
}

pub fn terrain_contact_offset_y(parent: Transform, clearance: f32) -> f32 {
    (-parent.scale.y / 2.0) + clearance
}

#[allow(clippy::cast_precision_loss)]
const fn i32_to_f32(value: i32) -> f32 {
    value as f32
}

pub const fn rect_center(rect: GridRect) -> Vec2 {
    Vec2::new(
        i32_to_f32(rect.min.x) + u32_to_f32(rect.size.x) / 2.0,
        i32_to_f32(rect.min.y) + u32_to_f32(rect.size.y) / 2.0,
    )
}

pub const fn grid_cell_center(position: GridPosition) -> Vec2 {
    grid_to_vec2(position)
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use super::*;

    fn assert_vec3_close(left: Vec3, right: Vec3) {
        assert!((left - right).length() <= 0.0001, "{left:?} != {right:?}");
    }

    fn assert_quat_close(left: Quat, right: Quat) {
        let delta = left.normalize().dot(right.normalize()).abs();
        assert!((1.0 - delta) <= 0.0001, "{left:?} != {right:?}");
    }

    #[test]
    fn posed_child_piece_transform_rotates_around_the_requested_pivot() {
        let parent = Transform::from_scale(Vec3::new(2.0, 4.0, 5.0));
        let pose = ChildPiecePose::new(Vec3::new(0.6, 0.4, -0.2), Vec3::new(0.3, 0.8, 0.4))
            .with_pivot(Vec3::new(0.0, 0.4, 0.0))
            .with_rotation(Quat::from_rotation_z(FRAC_PI_2));

        let transform = child_piece_transform(parent, pose);
        let world_transform = parent.mul_transform(transform);

        assert_vec3_close(world_transform.translation, Vec3::new(1.0, 0.8, -0.2));
        assert_vec3_close(world_transform.scale, pose.scale);
        assert_quat_close(world_transform.rotation, pose.rotation);
    }
}
