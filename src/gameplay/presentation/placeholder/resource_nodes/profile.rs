use super::super::assets::PlaceholderAssets;
use super::super::configs::{
    ResourceNodePieceBuilderId, ResourceNodePlaceholderCatalogConfig,
    ResourceNodePlaceholderProfileConfig,
};
use super::super::spec::LandmarkVisualPieceSpec;
use super::pieces::{
    apple_tree_resource_node_piece_specs, berry_bush_resource_node_piece_specs,
    bundled_resource_node_piece_specs, deer_carcass_resource_node_piece_specs,
    fallen_timber_resource_node_piece_specs, fishing_spot_resource_node_piece_specs,
    food_resource_node_piece_specs, stick_scrub_resource_node_piece_specs,
    stone_outcrop_resource_node_piece_specs, stone_resource_node_piece_specs,
    timber_tree_resource_node_piece_specs, timber_tree_sapling_resource_node_piece_specs,
    timber_tree_stump_resource_node_piece_specs, wild_barley_patch_resource_node_piece_specs,
    wild_pig_carcass_resource_node_piece_specs, wood_logs_resource_node_piece_specs,
};
use crate::gameplay::catalog::ResourceNodePresentationRegistry;
use crate::gameplay::economy::{
    NodeCatalog, ResourceCatalog, ResourceNodeKind, ResourceNodeStock, ResourceNodeVisualProfile,
    resource_node_visual_profile,
};
use crate::gameplay::settlement::ResourceId;
use crate::gameplay::world::ForestLifecycleStage;
use crate::prelude::*;

pub type ResourceNodePieceSpecBuilder = fn(
    Transform,
    ResourceNodeStock,
    &PlaceholderAssets,
    &ResourceNodePlaceholderProfileConfig,
) -> Vec<LandmarkVisualPieceSpec>;

pub struct ResolvedResourceNodePlaceholderProfile<'a> {
    pub config: &'a ResourceNodePlaceholderProfileConfig,
    pub pieces: ResourceNodePieceSpecBuilder,
}

pub fn has_resource_node_piece_builder(id: &ResourceNodePieceBuilderId) -> bool {
    resource_node_piece_spec_builder(id).is_some()
}

pub fn try_resource_node_placeholder_profile_spec<'a>(
    kind: ResourceNodeKind,
    resource: ResourceId,
    forest_stage: Option<ForestLifecycleStage>,
    placeholder_catalog: &'a ResourceNodePlaceholderCatalogConfig,
    resource_catalog: &ResourceCatalog,
    node_catalog: &NodeCatalog,
    presentation_registry: &ResourceNodePresentationRegistry,
) -> Option<ResolvedResourceNodePlaceholderProfile<'a>> {
    resource_node_visual_profile(kind, resource, node_catalog, resource_catalog).and_then(
        |profile| {
            resource_node_placeholder_profile_spec_for(
                profile,
                forest_stage,
                placeholder_catalog,
                presentation_registry,
            )
        },
    )
}

fn resource_node_placeholder_profile_spec_for<'a>(
    profile: ResourceNodeVisualProfile,
    forest_stage: Option<ForestLifecycleStage>,
    placeholder_catalog: &'a ResourceNodePlaceholderCatalogConfig,
    presentation_registry: &ResourceNodePresentationRegistry,
) -> Option<ResolvedResourceNodePlaceholderProfile<'a>> {
    let profile_id = presentation_registry
        .placeholder_profile_for_forest_stage(profile.presentation_family, forest_stage)?;
    let config = placeholder_catalog.resolve_profile(profile_id, profile.loose_pile_visual)?;
    let pieces = resource_node_piece_spec_builder(&config.piece_builder).expect(
        "validated placeholder configs should only reference known resource-node piece builders",
    );
    Some(ResolvedResourceNodePlaceholderProfile { config, pieces })
}

fn resource_node_piece_spec_builder(
    id: &ResourceNodePieceBuilderId,
) -> Option<ResourceNodePieceSpecBuilder> {
    match id.as_ref() {
        "apple_tree" => Some(apple_tree_resource_node_piece_specs),
        "berry_bush" => Some(berry_bush_resource_node_piece_specs),
        "bundled" => Some(bundled_resource_node_piece_specs),
        "deer_carcass" => Some(deer_carcass_resource_node_piece_specs),
        "fallen_timber" => Some(fallen_timber_resource_node_piece_specs),
        "fishing_spot" => Some(fishing_spot_resource_node_piece_specs),
        "food" => Some(food_resource_node_piece_specs),
        "stick_scrub" => Some(stick_scrub_resource_node_piece_specs),
        "stone" => Some(stone_resource_node_piece_specs),
        "stone_outcrop" => Some(stone_outcrop_resource_node_piece_specs),
        "timber_tree" => Some(timber_tree_resource_node_piece_specs),
        "timber_tree_sapling" => Some(timber_tree_sapling_resource_node_piece_specs),
        "timber_tree_stump" => Some(timber_tree_stump_resource_node_piece_specs),
        "wild_barley_patch" => Some(wild_barley_patch_resource_node_piece_specs),
        "wild_pig_carcass" => Some(wild_pig_carcass_resource_node_piece_specs),
        "wood_logs" => Some(wood_logs_resource_node_piece_specs),
        _ => None,
    }
}
