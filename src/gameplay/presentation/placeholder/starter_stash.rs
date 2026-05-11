use super::assets::PlaceholderAssets;
use super::shared::{PieceListBuilder, grid_cell_center};
use super::spec::{LandmarkVisualPieceSpec, PlaceholderVisualSpec};
use crate::prelude::*;

pub fn visual_spec(
    position: GridPosition,
    assets: &PlaceholderAssets,
) -> Option<PlaceholderVisualSpec> {
    let transform = starter_stash_visual_transform(position);
    Some(PlaceholderVisualSpec {
        root_label: "Crate".into(),
        mesh: assets.cuboid_mesh.clone(),
        material: assets.starter_stash_material.clone(),
        transform,
        pieces: starter_stash_visual_piece_specs(transform, assets),
    })
}

pub fn starter_stash_visual_transform(position: GridPosition) -> Transform {
    let center = grid_cell_center(position);
    Transform::from_translation(Vec3::new(center.x, 0.52, center.y))
        .with_scale(Vec3::new(1.96, 1.04, 1.56))
}

pub fn starter_stash_visual_piece_specs(
    parent: Transform,
    assets: &PlaceholderAssets,
) -> Vec<LandmarkVisualPieceSpec> {
    PieceListBuilder::new(parent, assets)
        .disk(
            "Marker",
            assets.stash_marker_material.clone(),
            (0.0, -0.48, 0.0),
            (2.98, 1.0, 2.56),
        )
        .ground_contact("GroundContact", (0.0, -0.50, 0.0), (2.24, 1.0, 1.94))
        .cuboid(
            "Lid",
            assets.material_node_material.clone(),
            (0.0, 0.64, 0.02),
            (1.76, 0.20, 1.64),
        )
        .cuboid(
            "LidLip",
            assets.landmark_trim_material.clone(),
            (0.0, 0.72, -0.66),
            (1.42, 0.08, 0.14),
        )
        .cuboid(
            "FrontBand",
            assets.material_node_material.clone(),
            (0.0, 0.12, -0.78),
            (1.48, 0.16, 0.16),
        )
        .cuboid(
            "LeftRunner",
            assets.material_node_material.clone(),
            (-0.48, -0.32, 0.0),
            (0.20, 0.20, 1.18),
        )
        .cuboid(
            "RightRunner",
            assets.material_node_material.clone(),
            (0.48, -0.32, 0.0),
            (0.20, 0.20, 1.18),
        )
        .cuboid(
            "TopBand",
            assets.hardware_material.clone(),
            (0.0, 0.72, 0.04),
            (0.20, 0.08, 1.10),
        )
        .cuboid(
            "LeftHandle",
            assets.hardware_material.clone(),
            (-0.94, 0.08, 0.0),
            (0.12, 0.36, 0.44),
        )
        .cuboid(
            "RightHandle",
            assets.hardware_material.clone(),
            (0.94, 0.08, 0.0),
            (0.12, 0.36, 0.44),
        )
        .cuboid(
            "LeftBinding",
            assets.hardware_material.clone(),
            (-0.64, 0.10, -0.72),
            (0.12, 0.62, 0.12),
        )
        .cuboid(
            "RightBinding",
            assets.hardware_material.clone(),
            (0.64, 0.10, -0.72),
            (0.12, 0.62, 0.12),
        )
        .cuboid(
            "ClaspPlate",
            assets.hardware_material.clone(),
            (0.0, 0.18, -0.78),
            (0.32, 0.42, 0.22),
        )
        .cuboid(
            "Clasp",
            assets.landmark_trim_material.clone(),
            (0.0, 0.10, -0.92),
            (0.24, 0.18, 0.10),
        )
        .build()
}

#[cfg(test)]
mod tests {
    use super::super::StarterStashPlaceholderVisualRequest;
    use super::super::test_support::{assert_has_piece, placeholder_spec_for_test};
    use crate::prelude::GridPosition;

    #[test]
    fn placeholder_visual_spec_gives_starter_stash_visible_trim_details() {
        let (_world, spec) = placeholder_spec_for_test(StarterStashPlaceholderVisualRequest {
            position: GridPosition::new(0, 0),
        });

        assert_eq!(spec.root_label, "Crate");
        assert_has_piece(&spec, "LidLip");
        assert_has_piece(&spec, "FrontBand");
        assert_has_piece(&spec, "TopBand");
        assert_has_piece(&spec, "LeftRunner");
        assert_has_piece(&spec, "RightRunner");
        assert_has_piece(&spec, "LeftHandle");
        assert_has_piece(&spec, "RightHandle");
        assert_has_piece(&spec, "ClaspPlate");
        assert_has_piece(&spec, "GroundContact");
    }
}
