mod assets;
mod buildings;
mod citizens;
pub mod configs;
mod fields;
mod resource_nodes;
mod shared;
mod sites;
mod spec;
mod starter_stash;
mod structure_assembly;
mod structure_profiles;
mod terrain;
mod walkers;
mod wildlife;

#[cfg(test)]
mod test_support;

pub use assets::{
    PlaceholderAssets, create_placeholder_stage_material, initialize_placeholder_assets,
};
// Tests that bypass runtime animation state can still ask the placeholder
// classifier for a fallback citizen pose id directly.
pub use buildings::visual_spec as building_placeholder_visual_spec;
#[cfg(test)]
pub use citizens::citizen_pose_id;
#[cfg(test)]
pub use citizens::citizen_root_transform;
#[cfg(test)]
pub use citizens::dominant_citizen_pose_id;
pub use citizens::visual_spec as citizen_placeholder_visual_spec;
pub use citizens::{ActivityMotion, CitizenVisualMotion, LocomotionMotion};
pub use configs::{CitizenPoseId, PlaceholderConfigs};
pub use fields::{
    CultivatedFieldCellVisualDescriptor, CultivatedFieldVisualDescriptor,
    CultivatedFieldVisualStage, FieldDesignationPreviewVisualDescriptor,
    cultivated_field_cell_visual_stage, cultivated_field_placeholder_visual_spec,
    cultivated_field_visual_stage, field_designation_preview_placeholder_visual_spec,
};
pub use resource_nodes::ResourceNodeVisualSummary;
pub use resource_nodes::resource_node_placeholder_visual_spec;
pub use sites::visual_spec as construction_site_placeholder_visual_spec;
pub use spec::{
    BuildPreviewPlaceholderVisualRequest, BuildingPlaceholderVisualRequest,
    CitizenPlaceholderVisualRequest, ConstructionSitePlaceholderVisualRequest,
    CultivatedFieldPlaceholderVisualRequest, FieldDesignationPreviewPlaceholderVisualRequest,
    LandmarkVisualPieceSpec, PlaceholderVisualKindResolver, PlaceholderVisualRequest,
    PlaceholderVisualResolver, PlaceholderVisualSpec, ResourceNodePlaceholderVisualRequest,
    SelectionMarkerPlaceholderVisualRequest, StarterStashPlaceholderVisualRequest,
    WildlifePlaceholderVisualRequest, placeholder_visual_spec,
};
pub use walkers::WalkerVisualMotion;
pub use wildlife::visual_spec_with_maturity as wildlife_placeholder_visual_spec;
#[cfg(test)]
pub use wildlife::wildlife_visual_transform;

#[cfg(test)]
pub use buildings::building_visual_transform;
#[cfg(test)]
pub use citizens::citizen_visual_transform;
#[cfg(test)]
pub use resource_nodes::resource_node_visual_transform;
#[cfg(test)]
pub use sites::construction_site_visual_transform;
pub use starter_stash::starter_stash_visual_transform;
pub use starter_stash::visual_spec as starter_stash_placeholder_visual_spec;
pub use structure_profiles::StructurePlaceholderProfile;
pub use terrain::{
    terrain_feature_visual_piece_specs, terrain_feature_visual_piece_specs_with_exploration,
};
#[cfg(test)]
pub use test_support::placeholder_test_world;

pub use structure_profiles::{
    apply_site_placeholder_profile, apply_structure_placeholder_profile_from_building,
    backfill_structure_placeholder_profiles,
};

#[cfg(test)]
mod tests {

    use super::test_support::placeholder_test_world;
    pub use super::*;
    use crate::gameplay::presentation::placeholder::configs::PlaceholderMaterialId;
    use crate::gameplay::world::{GridRect, TerrainRegistry};
    use crate::prelude::*;

    #[test]
    fn initialize_placeholder_assets_adds_textured_material_breakup_when_images_are_available() {
        let world = placeholder_test_world(true);
        let assets = world.resource::<PlaceholderAssets>().clone();
        let materials = world.resource::<Assets<StandardMaterial>>();

        assert!(
            materials
                .get(&assets.building_material)
                .and_then(|material| material.base_color_texture.clone())
                .is_some()
        );
        assert!(
            materials
                .get(
                    &assets
                        .material(&PlaceholderMaterialId::from("roof"))
                        .unwrap()
                )
                .and_then(|material| material.base_color_texture.clone())
                .is_some()
        );
        assert!(
            materials
                .get(&assets.cloth_material)
                .and_then(|material| material.base_color_texture.clone())
                .is_some()
        );
        assert!(
            materials
                .get(&assets.ash_material)
                .and_then(|material| material.base_color_texture.clone())
                .is_some()
        );
        assert!(
            materials
                .get(&assets.hardware_material)
                .and_then(|material| material.base_color_texture.clone())
                .is_some()
        );
    }

    #[test]
    fn initialize_placeholder_assets_uses_deliberate_color_accents_for_humans_and_supporting_props()
    {
        let world = placeholder_test_world(true);
        let assets = world.resource::<PlaceholderAssets>().clone();
        let materials = world.resource::<Assets<StandardMaterial>>();

        let citizen = materials.get(&assets.citizen_material).unwrap();
        let cloth = materials.get(&assets.cloth_material).unwrap();
        let hardware = materials.get(&assets.hardware_material).unwrap();
        let building = materials.get(&assets.building_material).unwrap();

        assert_eq!(citizen.base_color, Color::srgb(0.92, 0.82, 0.70));
        assert_eq!(cloth.base_color, Color::srgb(0.26, 0.56, 0.62));
        assert_eq!(hardware.base_color, Color::srgb(0.46, 0.38, 0.24));
        assert_eq!(building.base_color, Color::srgb(0.82, 0.66, 0.34));

        assert_ne!(citizen.base_color, cloth.base_color);
        assert!(
            citizen.base_color_texture.is_some(),
            "citizen accents should keep textured breakup"
        );
        assert!(
            cloth.base_color_texture.is_some(),
            "cloth accents should keep textured breakup"
        );
        assert!(
            hardware.base_color_texture.is_some(),
            "hardware accents should keep textured breakup"
        );
    }

    #[test]
    fn dense_forest_terrain_no_longer_spawns_support_pieces() {
        let world = placeholder_test_world(false);
        let assets = world.resource::<PlaceholderAssets>().clone();
        let configs = world.resource::<PlaceholderConfigs>().clone();
        let terrain_registry = TerrainRegistry::shared();

        let compact = terrain_feature_visual_piece_specs(
            terrain_registry.visual_key(terrain_registry.dense_forest()),
            GridRect::new(0, 0, 3, 3),
            &assets,
            &configs,
        );
        let broad = terrain_feature_visual_piece_specs(
            terrain_registry.visual_key(terrain_registry.dense_forest()),
            GridRect::new(0, 0, 9, 6),
            &assets,
            &configs,
        );

        assert!(compact.is_empty());
        assert!(broad.is_empty());
    }

    #[test]
    fn rocky_terrain_support_pieces_scale_with_authored_footprint() {
        let world = placeholder_test_world(false);
        let assets = world.resource::<PlaceholderAssets>().clone();
        let configs = world.resource::<PlaceholderConfigs>().clone();
        let terrain_registry = TerrainRegistry::shared();

        for terrain in [
            terrain_registry.stone_outcrop(),
            terrain_registry.ridge(),
            terrain_registry.shelf(),
            terrain_registry.boundary_bluff(),
        ] {
            let compact = terrain_feature_visual_piece_specs(
                terrain_registry.visual_key(terrain),
                GridRect::new(0, 0, 4, 3),
                &assets,
                &configs,
            );
            let broad = terrain_feature_visual_piece_specs(
                terrain_registry.visual_key(terrain),
                GridRect::new(0, 0, 8, 6),
                &assets,
                &configs,
            );

            assert_eq!(compact.len(), 1);
            assert_eq!(broad.len(), 4);
        }
    }

    #[test]
    fn terrain_feature_pieces_hide_until_their_rect_is_discovered_in_normal_mode() {
        let world = placeholder_test_world(false);
        let assets = world.resource::<PlaceholderAssets>().clone();
        let configs = world.resource::<PlaceholderConfigs>().clone();
        let terrain_registry = TerrainRegistry::shared();
        let rect = GridRect::new(0, 0, 8, 6);
        let mut exploration = crate::gameplay::world::WorldExplorationState::default();
        exploration.initialize_map(UVec2::new(8, 6));

        let pieces = terrain_feature_visual_piece_specs_with_exploration(
            terrain_registry.visual_key(terrain_registry.stone_outcrop()),
            rect,
            &assets,
            &configs,
            crate::gameplay::world::WorldExplorationRead::from_state(&exploration),
            crate::gameplay::world::ExplorationPresentationMode::Normal,
        );

        assert!(pieces.is_empty());
    }

    #[test]
    fn terrain_feature_pieces_show_once_their_rect_is_fully_discovered_in_normal_mode() {
        let world = placeholder_test_world(false);
        let assets = world.resource::<PlaceholderAssets>().clone();
        let configs = world.resource::<PlaceholderConfigs>().clone();
        let terrain_registry = TerrainRegistry::shared();
        let rect = GridRect::new(0, 0, 8, 6);
        let mut exploration = crate::gameplay::world::WorldExplorationState::default();
        exploration.initialize_map(UVec2::new(8, 6));
        for cell in rect.iter_cells() {
            exploration.set_cell_discovered(cell);
        }

        let pieces = terrain_feature_visual_piece_specs_with_exploration(
            terrain_registry.visual_key(terrain_registry.stone_outcrop()),
            rect,
            &assets,
            &configs,
            crate::gameplay::world::WorldExplorationRead::from_state(&exploration),
            crate::gameplay::world::ExplorationPresentationMode::Normal,
        );

        assert_eq!(pieces.len(), 4);
    }

    #[test]
    fn terrain_feature_pieces_stay_hidden_for_partial_discovery_in_normal_mode() {
        let world = placeholder_test_world(false);
        let assets = world.resource::<PlaceholderAssets>().clone();
        let configs = world.resource::<PlaceholderConfigs>().clone();
        let terrain_registry = TerrainRegistry::shared();
        let rect = GridRect::new(0, 0, 8, 6);
        let mut exploration = crate::gameplay::world::WorldExplorationState::default();
        exploration.initialize_map(UVec2::new(8, 6));
        for cell in GridRect::new(0, 0, 4, 3).iter_cells() {
            exploration.set_cell_discovered(cell);
        }

        let pieces = terrain_feature_visual_piece_specs_with_exploration(
            terrain_registry.visual_key(terrain_registry.stone_outcrop()),
            rect,
            &assets,
            &configs,
            crate::gameplay::world::WorldExplorationRead::from_state(&exploration),
            crate::gameplay::world::ExplorationPresentationMode::Normal,
        );

        assert!(pieces.is_empty());
    }

    #[test]
    fn terrain_feature_pieces_remain_available_in_debug_full_vision() {
        let world = placeholder_test_world(false);
        let assets = world.resource::<PlaceholderAssets>().clone();
        let configs = world.resource::<PlaceholderConfigs>().clone();
        let terrain_registry = TerrainRegistry::shared();
        let rect = GridRect::new(0, 0, 8, 6);
        let mut exploration = crate::gameplay::world::WorldExplorationState::default();
        exploration.initialize_map(UVec2::new(8, 6));

        let pieces = terrain_feature_visual_piece_specs_with_exploration(
            terrain_registry.visual_key(terrain_registry.stone_outcrop()),
            rect,
            &assets,
            &configs,
            crate::gameplay::world::WorldExplorationRead::from_state(&exploration),
            crate::gameplay::world::ExplorationPresentationMode::DebugFullVision,
        );

        assert_eq!(pieces.len(), 4);
    }
}
