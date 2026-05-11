use super::super::assets::PlaceholderAssets;
use super::super::configs::ResourceNodePlaceholderProfileConfig;
use super::super::shared::{child_piece_spec, u32_to_f32};
use super::super::spec::LandmarkVisualPieceSpec;
use super::transform::resource_node_ground_contact_piece_spec;
use crate::gameplay::economy::ResourceNodeStock;
use crate::prelude::*;

pub fn berry_bush_resource_node_piece_specs(
    parent: Transform,
    _stock: ResourceNodeStock,
    assets: &PlaceholderAssets,
    spec: &ResourceNodePlaceholderProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    vec![
        child_piece_spec(
            "Marker",
            assets.disk_mesh.clone(),
            assets.resource_marker_material.clone(),
            parent,
            Vec3::new(0.0, -0.34, 0.0),
            Vec3::new(1.78, 1.0, 1.46),
        ),
        resource_node_ground_contact_piece_spec(parent, spec, assets),
        child_piece_spec(
            "Trunk",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(0.0, -0.14, 0.02),
            Vec3::new(0.14, 0.34, 0.14),
        ),
        child_piece_spec(
            "CanopyNorth",
            assets.sphere_mesh.clone(),
            assets.forest_material.clone(),
            parent,
            Vec3::new(-0.16, 0.10, -0.08),
            Vec3::new(0.58, 0.40, 0.48),
        ),
        child_piece_spec(
            "CanopySouth",
            assets.sphere_mesh.clone(),
            assets.forest_material.clone(),
            parent,
            Vec3::new(0.18, 0.04, 0.12),
            Vec3::new(0.52, 0.34, 0.44),
        ),
        child_piece_spec(
            "CanopyTop",
            assets.sphere_mesh.clone(),
            assets.forest_material.clone(),
            parent,
            Vec3::new(0.02, 0.26, 0.02),
            Vec3::new(0.46, 0.28, 0.38),
        ),
        child_piece_spec(
            "BerriesNorth",
            assets.sphere_mesh.clone(),
            assets.food_node_material.clone(),
            parent,
            Vec3::new(-0.22, 0.18, 0.08),
            Vec3::new(0.12, 0.12, 0.12),
        ),
        child_piece_spec(
            "BerriesSouth",
            assets.sphere_mesh.clone(),
            assets.food_node_material.clone(),
            parent,
            Vec3::new(0.18, 0.10, -0.12),
            Vec3::new(0.12, 0.12, 0.12),
        ),
    ]
}

pub fn wild_barley_patch_resource_node_piece_specs(
    parent: Transform,
    _stock: ResourceNodeStock,
    assets: &PlaceholderAssets,
    spec: &ResourceNodePlaceholderProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    vec![
        child_piece_spec(
            "Marker",
            assets.disk_mesh.clone(),
            assets.resource_marker_material.clone(),
            parent,
            Vec3::new(0.0, -0.22, 0.0),
            Vec3::new(1.90, 1.0, 1.50),
        ),
        resource_node_ground_contact_piece_spec(parent, spec, assets),
        child_piece_spec(
            "ClumpBase",
            assets.cuboid_mesh.clone(),
            assets.material_node_material.clone(),
            parent,
            Vec3::new(0.00, -0.10, 0.02),
            Vec3::new(0.54, 0.16, 0.40),
        ),
        child_piece_spec(
            "StalkNorth",
            assets.cuboid_mesh.clone(),
            assets.material_node_material.clone(),
            parent,
            Vec3::new(-0.22, 0.04, -0.14),
            Vec3::new(0.10, 0.42, 0.08),
        ),
        child_piece_spec(
            "StalkSouth",
            assets.cuboid_mesh.clone(),
            assets.material_node_material.clone(),
            parent,
            Vec3::new(0.20, 0.02, 0.14),
            Vec3::new(0.10, 0.38, 0.08),
        ),
        child_piece_spec(
            "StalkCenter",
            assets.cuboid_mesh.clone(),
            assets.material_node_material.clone(),
            parent,
            Vec3::new(0.00, 0.08, 0.00),
            Vec3::new(0.12, 0.52, 0.10),
        ),
        child_piece_spec(
            "StalkWest",
            assets.cuboid_mesh.clone(),
            assets.material_node_material.clone(),
            parent,
            Vec3::new(-0.08, 0.00, 0.18),
            Vec3::new(0.10, 0.34, 0.08),
        ),
        child_piece_spec(
            "StalkEast",
            assets.cuboid_mesh.clone(),
            assets.material_node_material.clone(),
            parent,
            Vec3::new(0.10, 0.06, -0.20),
            Vec3::new(0.10, 0.40, 0.08),
        ),
        child_piece_spec(
            "SeedHeadNorth",
            assets.cuboid_mesh.clone(),
            assets.landmark_trim_material.clone(),
            parent,
            Vec3::new(-0.22, 0.26, -0.18),
            Vec3::new(0.16, 0.10, 0.08),
        ),
        child_piece_spec(
            "SeedHeadCenter",
            assets.cuboid_mesh.clone(),
            assets.landmark_trim_material.clone(),
            parent,
            Vec3::new(0.00, 0.34, 0.04),
            Vec3::new(0.20, 0.10, 0.10),
        ),
        child_piece_spec(
            "SeedHeadSouth",
            assets.cuboid_mesh.clone(),
            assets.landmark_trim_material.clone(),
            parent,
            Vec3::new(0.20, 0.24, 0.18),
            Vec3::new(0.16, 0.10, 0.08),
        ),
    ]
}

pub fn apple_tree_resource_node_piece_specs(
    parent: Transform,
    _stock: ResourceNodeStock,
    assets: &PlaceholderAssets,
    spec: &ResourceNodePlaceholderProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    vec![
        child_piece_spec(
            "Marker",
            assets.disk_mesh.clone(),
            assets.resource_marker_material.clone(),
            parent,
            Vec3::new(0.0, -0.34, 0.0),
            Vec3::new(1.92, 1.0, 1.60),
        ),
        resource_node_ground_contact_piece_spec(parent, spec, assets),
        child_piece_spec(
            "Trunk",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(0.0, -0.04, 0.0),
            Vec3::new(0.18, 0.72, 0.18),
        ),
        child_piece_spec(
            "BranchNorth",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(-0.18, 0.20, -0.08),
            Vec3::new(0.28, 0.08, 0.12),
        ),
        child_piece_spec(
            "BranchSouth",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(0.22, 0.14, 0.10),
            Vec3::new(0.30, 0.08, 0.12),
        ),
        child_piece_spec(
            "CanopyNorth",
            assets.sphere_mesh.clone(),
            assets.forest_material.clone(),
            parent,
            Vec3::new(-0.14, 0.34, -0.10),
            Vec3::new(0.56, 0.38, 0.48),
        ),
        child_piece_spec(
            "CanopySouth",
            assets.sphere_mesh.clone(),
            assets.forest_material.clone(),
            parent,
            Vec3::new(0.20, 0.28, 0.12),
            Vec3::new(0.58, 0.40, 0.50),
        ),
        child_piece_spec(
            "CanopyTop",
            assets.sphere_mesh.clone(),
            assets.forest_material.clone(),
            parent,
            Vec3::new(0.02, 0.50, 0.02),
            Vec3::new(0.54, 0.30, 0.44),
        ),
        child_piece_spec(
            "ApplesNorth",
            assets.sphere_mesh.clone(),
            assets.food_node_material.clone(),
            parent,
            Vec3::new(-0.24, 0.30, 0.06),
            Vec3::new(0.12, 0.12, 0.12),
        ),
        child_piece_spec(
            "ApplesSouth",
            assets.sphere_mesh.clone(),
            assets.food_node_material.clone(),
            parent,
            Vec3::new(0.18, 0.24, -0.10),
            Vec3::new(0.12, 0.12, 0.12),
        ),
    ]
}

pub fn timber_tree_resource_node_piece_specs(
    parent: Transform,
    _stock: ResourceNodeStock,
    assets: &PlaceholderAssets,
    spec: &ResourceNodePlaceholderProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    vec![
        child_piece_spec(
            "Marker",
            assets.disk_mesh.clone(),
            assets.resource_marker_material.clone(),
            parent,
            Vec3::new(0.0, -0.34, 0.0),
            Vec3::new(2.00, 1.0, 1.66),
        ),
        resource_node_ground_contact_piece_spec(parent, spec, assets),
        child_piece_spec(
            "Trunk",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(0.0, 0.02, 0.0),
            Vec3::new(0.22, 0.94, 0.22),
        ),
        child_piece_spec(
            "RootFlare",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(0.0, -0.22, 0.0),
            Vec3::new(0.34, 0.18, 0.34),
        ),
        child_piece_spec(
            "BranchNorth",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(-0.18, 0.26, -0.10),
            Vec3::new(0.34, 0.08, 0.14),
        ),
        child_piece_spec(
            "BranchSouth",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(0.20, 0.20, 0.12),
            Vec3::new(0.36, 0.08, 0.14),
        ),
        child_piece_spec(
            "CanopyCore",
            assets.sphere_mesh.clone(),
            assets.forest_material.clone(),
            parent,
            Vec3::new(0.0, 0.38, 0.0),
            Vec3::new(0.50, 0.40, 0.44),
        ),
        child_piece_spec(
            "CanopyNorth",
            assets.sphere_mesh.clone(),
            assets.forest_material.clone(),
            parent,
            Vec3::new(-0.18, 0.30, -0.10),
            Vec3::new(0.40, 0.28, 0.34),
        ),
        child_piece_spec(
            "CanopySouth",
            assets.sphere_mesh.clone(),
            assets.forest_material.clone(),
            parent,
            Vec3::new(0.18, 0.24, 0.12),
            Vec3::new(0.42, 0.30, 0.36),
        ),
        child_piece_spec(
            "CanopyTop",
            assets.sphere_mesh.clone(),
            assets.forest_material.clone(),
            parent,
            Vec3::new(0.02, 0.62, 0.02),
            Vec3::new(0.34, 0.24, 0.30),
        ),
    ]
}

pub fn timber_tree_stump_resource_node_piece_specs(
    parent: Transform,
    _stock: ResourceNodeStock,
    assets: &PlaceholderAssets,
    spec: &ResourceNodePlaceholderProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    vec![
        child_piece_spec(
            "Marker",
            assets.disk_mesh.clone(),
            assets.resource_marker_material.clone(),
            parent,
            Vec3::new(0.0, -0.28, 0.0),
            Vec3::new(1.74, 1.0, 1.44),
        ),
        resource_node_ground_contact_piece_spec(parent, spec, assets),
        child_piece_spec(
            "Trunk",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(0.0, -0.04, 0.0),
            Vec3::new(0.34, 0.42, 0.34),
        ),
        child_piece_spec(
            "RootFlare",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(0.0, -0.20, 0.0),
            Vec3::new(0.54, 0.18, 0.54),
        ),
        child_piece_spec(
            "CutFace",
            assets.cylinder_mesh.clone(),
            assets.ash_material.clone(),
            parent,
            Vec3::new(0.0, 0.12, 0.0),
            Vec3::new(0.58, 0.10, 0.58),
        ),
        child_piece_spec(
            "MossBand",
            assets.cuboid_mesh.clone(),
            assets.forest_material.clone(),
            parent,
            Vec3::new(0.0, -0.08, 0.0),
            Vec3::new(0.60, 0.06, 0.60),
        ),
    ]
}

pub fn timber_tree_sapling_resource_node_piece_specs(
    parent: Transform,
    _stock: ResourceNodeStock,
    assets: &PlaceholderAssets,
    spec: &ResourceNodePlaceholderProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    vec![
        child_piece_spec(
            "Marker",
            assets.disk_mesh.clone(),
            assets.resource_marker_material.clone(),
            parent,
            Vec3::new(0.0, -0.32, 0.0),
            Vec3::new(1.66, 1.0, 1.38),
        ),
        resource_node_ground_contact_piece_spec(parent, spec, assets),
        child_piece_spec(
            "Stem",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(0.0, -0.02, 0.0),
            Vec3::new(0.16, 0.92, 0.16),
        ),
        child_piece_spec(
            "LeafNorth",
            assets.sphere_mesh.clone(),
            assets.forest_material.clone(),
            parent,
            Vec3::new(-0.12, 0.18, -0.08),
            Vec3::new(0.34, 0.22, 0.28),
        ),
        child_piece_spec(
            "LeafSouth",
            assets.sphere_mesh.clone(),
            assets.forest_material.clone(),
            parent,
            Vec3::new(0.12, 0.12, 0.08),
            Vec3::new(0.32, 0.20, 0.28),
        ),
        child_piece_spec(
            "LeafTop",
            assets.sphere_mesh.clone(),
            assets.forest_material.clone(),
            parent,
            Vec3::new(0.0, 0.38, 0.0),
            Vec3::new(0.26, 0.18, 0.24),
        ),
    ]
}

pub fn fishing_spot_resource_node_piece_specs(
    parent: Transform,
    _stock: ResourceNodeStock,
    assets: &PlaceholderAssets,
    spec: &ResourceNodePlaceholderProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    vec![
        child_piece_spec(
            "Marker",
            assets.disk_mesh.clone(),
            assets.resource_marker_material.clone(),
            parent,
            Vec3::new(0.0, -0.22, 0.0),
            Vec3::new(1.82, 1.0, 1.42),
        ),
        resource_node_ground_contact_piece_spec(parent, spec, assets),
        child_piece_spec(
            "Crate",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(0.02, -0.04, 0.10),
            Vec3::new(0.42, 0.16, 0.26),
        ),
        child_piece_spec(
            "PostNorth",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(-0.26, 0.18, -0.16),
            Vec3::new(0.08, 0.42, 0.08),
        ),
        child_piece_spec(
            "PostSouth",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(0.28, 0.12, 0.18),
            Vec3::new(0.08, 0.32, 0.08),
        ),
        child_piece_spec(
            "Crossbar",
            assets.cuboid_mesh.clone(),
            assets.hardware_material.clone(),
            parent,
            Vec3::new(0.0, 0.20, 0.0),
            Vec3::new(0.54, 0.06, 0.06),
        ),
        child_piece_spec(
            "Net",
            assets.cuboid_mesh.clone(),
            assets.cloth_material.clone(),
            parent,
            Vec3::new(-0.04, 0.02, -0.04),
            Vec3::new(0.32, 0.08, 0.22),
        ),
        child_piece_spec(
            "Catch",
            assets.sphere_mesh.clone(),
            assets.food_node_material.clone(),
            parent,
            Vec3::new(0.12, 0.04, 0.02),
            Vec3::new(0.14, 0.08, 0.08),
        ),
    ]
}

pub fn deer_carcass_resource_node_piece_specs(
    parent: Transform,
    _stock: ResourceNodeStock,
    assets: &PlaceholderAssets,
    spec: &ResourceNodePlaceholderProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    carcass_resource_node_piece_specs(
        parent,
        assets,
        spec,
        Vec3::new(0.92, 0.18, 0.30),
        Vec3::new(0.30, 0.16, 0.14),
        Vec3::new(0.26, 0.18, -0.16),
    )
}

pub fn wild_pig_carcass_resource_node_piece_specs(
    parent: Transform,
    _stock: ResourceNodeStock,
    assets: &PlaceholderAssets,
    spec: &ResourceNodePlaceholderProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    carcass_resource_node_piece_specs(
        parent,
        assets,
        spec,
        Vec3::new(0.82, 0.22, 0.38),
        Vec3::new(0.18, 0.14, 0.16),
        Vec3::new(0.22, 0.16, 0.18),
    )
}

fn carcass_resource_node_piece_specs(
    parent: Transform,
    assets: &PlaceholderAssets,
    spec: &ResourceNodePlaceholderProfileConfig,
    body_scale: Vec3,
    head_offset: Vec3,
    hind_offset: Vec3,
) -> Vec<LandmarkVisualPieceSpec> {
    vec![
        child_piece_spec(
            "Marker",
            assets.disk_mesh.clone(),
            assets.resource_marker_material.clone(),
            parent,
            Vec3::new(0.0, -0.20, 0.0),
            Vec3::new(1.94, 1.0, 1.54),
        ),
        resource_node_ground_contact_piece_spec(parent, spec, assets),
        child_piece_spec(
            "Body",
            assets.cuboid_mesh.clone(),
            assets.dead_citizen_material.clone(),
            parent,
            Vec3::new(0.0, 0.00, 0.04),
            body_scale,
        ),
        child_piece_spec(
            "Head",
            assets.sphere_mesh.clone(),
            assets.dead_citizen_material.clone(),
            parent,
            head_offset,
            Vec3::new(0.22, 0.16, 0.16),
        ),
        child_piece_spec(
            "ForeLegs",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(0.22, -0.10, -0.08),
            Vec3::new(0.12, 0.18, 0.10),
        ),
        child_piece_spec(
            "Hindquarters",
            assets.cuboid_mesh.clone(),
            assets.dead_citizen_material.clone(),
            parent,
            hind_offset,
            Vec3::new(0.34, 0.16, 0.18),
        ),
        child_piece_spec(
            "Spill",
            assets.sphere_mesh.clone(),
            assets.food_node_material.clone(),
            parent,
            Vec3::new(-0.12, 0.02, 0.14),
            Vec3::new(0.18, 0.08, 0.12),
        ),
        child_piece_spec(
            "RibBand",
            assets.cuboid_mesh.clone(),
            assets.cloth_material.clone(),
            parent,
            Vec3::new(-0.02, 0.10, 0.00),
            Vec3::new(body_scale.x * 0.44, 0.06, body_scale.z * 0.72),
        ),
    ]
}

pub fn stick_scrub_resource_node_piece_specs(
    parent: Transform,
    _stock: ResourceNodeStock,
    assets: &PlaceholderAssets,
    spec: &ResourceNodePlaceholderProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    vec![
        child_piece_spec(
            "Marker",
            assets.disk_mesh.clone(),
            assets.resource_marker_material.clone(),
            parent,
            Vec3::new(0.0, -0.28, 0.0),
            Vec3::new(1.84, 1.0, 1.44),
        ),
        resource_node_ground_contact_piece_spec(parent, spec, assets),
        child_piece_spec(
            "RootClump",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(0.0, -0.16, 0.02),
            Vec3::new(0.20, 0.22, 0.18),
        ),
        child_piece_spec(
            "BranchNorth",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(-0.18, 0.08, -0.10),
            Vec3::new(0.14, 0.46, 0.12),
        ),
        child_piece_spec(
            "BranchSouth",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(0.16, 0.04, 0.12),
            Vec3::new(0.14, 0.40, 0.12),
        ),
        child_piece_spec(
            "BranchEast",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(0.04, 0.16, -0.04),
            Vec3::new(0.12, 0.34, 0.12),
        ),
        child_piece_spec(
            "TwigNorth",
            assets.cuboid_mesh.clone(),
            assets.landmark_trim_material.clone(),
            parent,
            Vec3::new(-0.24, 0.26, -0.18),
            Vec3::new(0.10, 0.16, 0.08),
        ),
        child_piece_spec(
            "TwigSouth",
            assets.cuboid_mesh.clone(),
            assets.landmark_trim_material.clone(),
            parent,
            Vec3::new(0.22, 0.20, 0.22),
            Vec3::new(0.10, 0.14, 0.08),
        ),
        child_piece_spec(
            "LeafNorth",
            assets.sphere_mesh.clone(),
            assets.forest_material.clone(),
            parent,
            Vec3::new(-0.12, 0.20, -0.06),
            Vec3::new(0.42, 0.24, 0.34),
        ),
        child_piece_spec(
            "LeafSouth",
            assets.sphere_mesh.clone(),
            assets.forest_material.clone(),
            parent,
            Vec3::new(0.14, 0.14, 0.12),
            Vec3::new(0.38, 0.22, 0.32),
        ),
    ]
}

pub fn stone_resource_node_piece_specs(
    parent: Transform,
    _stock: ResourceNodeStock,
    assets: &PlaceholderAssets,
    spec: &ResourceNodePlaceholderProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    vec![
        child_piece_spec(
            "Marker",
            assets.disk_mesh.clone(),
            assets.resource_marker_material.clone(),
            parent,
            Vec3::new(0.0, -0.28, 0.0),
            Vec3::new(1.96, 1.0, 1.72),
        ),
        resource_node_ground_contact_piece_spec(parent, spec, assets),
        child_piece_spec(
            "BaseShadow",
            assets.cuboid_mesh.clone(),
            assets.ash_material.clone(),
            parent,
            Vec3::new(0.0, -0.14, 0.02),
            Vec3::new(0.94, 0.08, 0.72),
        ),
        child_piece_spec(
            "NorthRock",
            assets.sphere_mesh.clone(),
            assets.stone_material.clone(),
            parent,
            Vec3::new(-0.28, 0.10, -0.18),
            Vec3::new(0.52, 0.28, 0.42),
        ),
        child_piece_spec(
            "SouthRock",
            assets.sphere_mesh.clone(),
            assets.stone_material.clone(),
            parent,
            Vec3::new(0.32, 0.06, 0.18),
            Vec3::new(0.46, 0.22, 0.38),
        ),
        child_piece_spec(
            "RidgeRock",
            assets.sphere_mesh.clone(),
            assets.stone_material.clone(),
            parent,
            Vec3::new(0.08, 0.22, -0.02),
            Vec3::new(0.34, 0.18, 0.28),
        ),
        child_piece_spec(
            "WestChip",
            assets.cuboid_mesh.clone(),
            assets.stone_material.clone(),
            parent,
            Vec3::new(-0.48, 0.00, 0.14),
            Vec3::new(0.16, 0.10, 0.12),
        ),
        child_piece_spec(
            "EastChip",
            assets.cuboid_mesh.clone(),
            assets.stone_material.clone(),
            parent,
            Vec3::new(0.44, 0.02, -0.16),
            Vec3::new(0.14, 0.08, 0.12),
        ),
    ]
}

pub fn stone_outcrop_resource_node_piece_specs(
    parent: Transform,
    _stock: ResourceNodeStock,
    assets: &PlaceholderAssets,
    spec: &ResourceNodePlaceholderProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    vec![
        child_piece_spec(
            "Marker",
            assets.disk_mesh.clone(),
            assets.resource_marker_material.clone(),
            parent,
            Vec3::new(0.0, -0.30, 0.0),
            Vec3::new(2.10, 1.0, 1.82),
        ),
        resource_node_ground_contact_piece_spec(parent, spec, assets),
        child_piece_spec(
            "QuarryBase",
            assets.cuboid_mesh.clone(),
            assets.ash_material.clone(),
            parent,
            Vec3::new(0.0, -0.12, 0.02),
            Vec3::new(1.10, 0.10, 0.82),
        ),
        child_piece_spec(
            "NorthFace",
            assets.cuboid_mesh.clone(),
            assets.stone_material.clone(),
            parent,
            Vec3::new(-0.22, 0.12, -0.18),
            Vec3::new(0.62, 0.38, 0.42),
        ),
        child_piece_spec(
            "SouthFace",
            assets.cuboid_mesh.clone(),
            assets.stone_material.clone(),
            parent,
            Vec3::new(0.28, 0.08, 0.18),
            Vec3::new(0.56, 0.32, 0.40),
        ),
        child_piece_spec(
            "TopShard",
            assets.cuboid_mesh.clone(),
            assets.stone_material.clone(),
            parent,
            Vec3::new(0.04, 0.30, 0.00),
            Vec3::new(0.40, 0.20, 0.26),
        ),
        child_piece_spec(
            "WestChip",
            assets.cuboid_mesh.clone(),
            assets.stone_material.clone(),
            parent,
            Vec3::new(-0.50, -0.02, 0.14),
            Vec3::new(0.18, 0.12, 0.14),
        ),
        child_piece_spec(
            "EastChip",
            assets.cuboid_mesh.clone(),
            assets.stone_material.clone(),
            parent,
            Vec3::new(0.48, 0.00, -0.18),
            Vec3::new(0.16, 0.10, 0.12),
        ),
    ]
}

pub fn bundled_resource_node_piece_specs(
    parent: Transform,
    stock: ResourceNodeStock,
    assets: &PlaceholderAssets,
    spec: &ResourceNodePlaceholderProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    let band_width = u32_to_f32(stock.remaining())
        .mul_add(0.0015, 0.84)
        .clamp(0.84, 0.98);
    vec![
        child_piece_spec(
            "Marker",
            assets.disk_mesh.clone(),
            assets.resource_marker_material.clone(),
            parent,
            Vec3::new(0.0, -0.38, 0.0),
            Vec3::new(1.72, 1.0, 1.28),
        ),
        resource_node_ground_contact_piece_spec(parent, spec, assets),
        child_piece_spec(
            "Binding",
            assets.cuboid_mesh.clone(),
            assets.hardware_material.clone(),
            parent,
            Vec3::new(-0.08, 0.00, -0.02),
            Vec3::new(band_width * 0.44, 0.10, 0.18),
        ),
        child_piece_spec(
            "UpperBundle",
            assets.cuboid_mesh.clone(),
            assets.material_node_material.clone(),
            parent,
            Vec3::new(-0.10, 0.18, -0.08),
            Vec3::new(band_width * 0.80, 0.14, 0.24),
        ),
        child_piece_spec(
            "LowerBundle",
            assets.cuboid_mesh.clone(),
            assets.material_node_material.clone(),
            parent,
            Vec3::new(0.12, -0.18, 0.12),
            Vec3::new(band_width * 0.72, 0.18, 0.20),
        ),
        child_piece_spec(
            "NorthTips",
            assets.cuboid_mesh.clone(),
            assets.landmark_trim_material.clone(),
            parent,
            Vec3::new(-0.12, 0.12, -0.34),
            Vec3::new(band_width * 0.60, 0.10, 0.10),
        ),
        child_piece_spec(
            "SouthTips",
            assets.cuboid_mesh.clone(),
            assets.landmark_trim_material.clone(),
            parent,
            Vec3::new(0.14, -0.04, 0.32),
            Vec3::new(band_width * 0.70, 0.12, 0.12),
        ),
    ]
}

pub fn wood_logs_resource_node_piece_specs(
    parent: Transform,
    _stock: ResourceNodeStock,
    assets: &PlaceholderAssets,
    spec: &ResourceNodePlaceholderProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    vec![
        child_piece_spec(
            "Marker",
            assets.disk_mesh.clone(),
            assets.resource_marker_material.clone(),
            parent,
            Vec3::new(0.0, -0.30, 0.0),
            Vec3::new(2.04, 1.0, 1.72),
        ),
        resource_node_ground_contact_piece_spec(parent, spec, assets),
        child_piece_spec(
            "LowerLogNorth",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(-0.04, -0.12, -0.18),
            Vec3::new(1.06, 0.16, 0.18),
        ),
        child_piece_spec(
            "LowerLogSouth",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(0.10, -0.12, 0.16),
            Vec3::new(0.94, 0.16, 0.18),
        ),
        child_piece_spec(
            "MidLog",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(-0.10, 0.06, 0.0),
            Vec3::new(0.82, 0.16, 0.18),
        ),
        child_piece_spec(
            "TopLog",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(0.12, 0.22, -0.04),
            Vec3::new(0.66, 0.14, 0.16),
        ),
        child_piece_spec(
            "FrontCutNorth",
            assets.sphere_mesh.clone(),
            assets.landmark_trim_material.clone(),
            parent,
            Vec3::new(0.56, -0.12, -0.18),
            Vec3::new(0.18, 0.18, 0.18),
        ),
        child_piece_spec(
            "FrontCutSouth",
            assets.sphere_mesh.clone(),
            assets.landmark_trim_material.clone(),
            parent,
            Vec3::new(0.54, -0.12, 0.16),
            Vec3::new(0.18, 0.18, 0.18),
        ),
        child_piece_spec(
            "FrontCutTop",
            assets.sphere_mesh.clone(),
            assets.landmark_trim_material.clone(),
            parent,
            Vec3::new(0.42, 0.22, -0.04),
            Vec3::new(0.16, 0.16, 0.16),
        ),
        child_piece_spec(
            "RearCutNorth",
            assets.sphere_mesh.clone(),
            assets.landmark_trim_material.clone(),
            parent,
            Vec3::new(-0.56, -0.12, -0.18),
            Vec3::new(0.18, 0.18, 0.18),
        ),
        child_piece_spec(
            "RearCutMid",
            assets.sphere_mesh.clone(),
            assets.landmark_trim_material.clone(),
            parent,
            Vec3::new(-0.48, 0.06, 0.0),
            Vec3::new(0.16, 0.16, 0.16),
        ),
    ]
}

pub fn fallen_timber_resource_node_piece_specs(
    parent: Transform,
    _stock: ResourceNodeStock,
    assets: &PlaceholderAssets,
    spec: &ResourceNodePlaceholderProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    vec![
        child_piece_spec(
            "Marker",
            assets.disk_mesh.clone(),
            assets.resource_marker_material.clone(),
            parent,
            Vec3::new(0.0, -0.26, 0.0),
            Vec3::new(2.18, 1.0, 1.40),
        ),
        resource_node_ground_contact_piece_spec(parent, spec, assets),
        child_piece_spec(
            "MainTrunk",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(0.0, -0.04, 0.00),
            Vec3::new(1.22, 0.20, 0.22),
        ),
        child_piece_spec(
            "SplitTrunk",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(-0.16, 0.12, -0.10),
            Vec3::new(0.84, 0.16, 0.18),
        ),
        child_piece_spec(
            "BranchNorth",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(0.30, 0.08, -0.18),
            Vec3::new(0.44, 0.12, 0.14),
        ),
        child_piece_spec(
            "BranchSouth",
            assets.cuboid_mesh.clone(),
            assets.starter_stash_material.clone(),
            parent,
            Vec3::new(-0.28, 0.06, 0.18),
            Vec3::new(0.38, 0.10, 0.12),
        ),
        child_piece_spec(
            "FrontCut",
            assets.sphere_mesh.clone(),
            assets.landmark_trim_material.clone(),
            parent,
            Vec3::new(0.64, -0.04, 0.00),
            Vec3::new(0.18, 0.18, 0.18),
        ),
        child_piece_spec(
            "RearCut",
            assets.sphere_mesh.clone(),
            assets.landmark_trim_material.clone(),
            parent,
            Vec3::new(-0.62, -0.04, 0.00),
            Vec3::new(0.18, 0.18, 0.18),
        ),
        child_piece_spec(
            "BarkBrace",
            assets.cuboid_mesh.clone(),
            assets.hardware_material.clone(),
            parent,
            Vec3::new(0.08, 0.02, 0.00),
            Vec3::new(0.12, 0.18, 0.26),
        ),
    ]
}

pub fn food_resource_node_piece_specs(
    parent: Transform,
    _stock: ResourceNodeStock,
    assets: &PlaceholderAssets,
    spec: &ResourceNodePlaceholderProfileConfig,
) -> Vec<LandmarkVisualPieceSpec> {
    vec![
        child_piece_spec(
            "Marker",
            assets.disk_mesh.clone(),
            assets.resource_marker_material.clone(),
            parent,
            Vec3::new(0.0, -0.26, 0.0),
            Vec3::new(1.94, 1.0, 1.58),
        ),
        resource_node_ground_contact_piece_spec(parent, spec, assets),
        child_piece_spec(
            "RimNorth",
            assets.cuboid_mesh.clone(),
            assets.landmark_trim_material.clone(),
            parent,
            Vec3::new(0.0, 0.14, -0.28),
            Vec3::new(0.86, 0.08, 0.10),
        ),
        child_piece_spec(
            "RimSouth",
            assets.cuboid_mesh.clone(),
            assets.landmark_trim_material.clone(),
            parent,
            Vec3::new(0.0, 0.14, 0.28),
            Vec3::new(0.86, 0.08, 0.10),
        ),
        child_piece_spec(
            "RimWest",
            assets.cuboid_mesh.clone(),
            assets.landmark_trim_material.clone(),
            parent,
            Vec3::new(-0.36, 0.14, 0.0),
            Vec3::new(0.10, 0.08, 0.54),
        ),
        child_piece_spec(
            "RimEast",
            assets.cuboid_mesh.clone(),
            assets.landmark_trim_material.clone(),
            parent,
            Vec3::new(0.36, 0.14, 0.0),
            Vec3::new(0.10, 0.08, 0.54),
        ),
        child_piece_spec(
            "Liner",
            assets.cuboid_mesh.clone(),
            assets.cloth_material.clone(),
            parent,
            Vec3::new(0.0, 0.04, 0.0),
            Vec3::new(0.68, 0.06, 0.42),
        ),
        child_piece_spec(
            "ProduceNorth",
            assets.sphere_mesh.clone(),
            assets.food_node_material.clone(),
            parent,
            Vec3::new(-0.18, 0.18, -0.10),
            Vec3::new(0.24, 0.18, 0.22),
        ),
        child_piece_spec(
            "ProduceCenter",
            assets.sphere_mesh.clone(),
            assets.food_node_material.clone(),
            parent,
            Vec3::new(0.06, 0.20, 0.02),
            Vec3::new(0.28, 0.20, 0.24),
        ),
        child_piece_spec(
            "ProduceSouth",
            assets.sphere_mesh.clone(),
            assets.food_node_material.clone(),
            parent,
            Vec3::new(0.20, 0.16, 0.14),
            Vec3::new(0.22, 0.16, 0.20),
        ),
    ]
}
