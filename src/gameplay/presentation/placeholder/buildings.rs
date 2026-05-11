use super::assets::PlaceholderAssets;
use super::configs::PlaceholderConfigs;
use super::shared::footprint_center;
use super::spec::PlaceholderVisualSpec;
use super::structure_assembly::{StructurePlaceholderRootSpec, structure_visual_spec};
use crate::prelude::*;

pub fn building_visual_transform(
    construction_catalog: &ConstructionCatalog,
    content_id: &BuildingContentId,
    position: GridPosition,
) -> Option<Transform> {
    let scale = construction_catalog.definition(content_id)?.visual_scale;
    let center = footprint_center(construction_catalog, content_id, position);
    Some(
        Transform::from_translation(Vec3::new(center.x, scale.y / 2.0, center.y)).with_scale(scale),
    )
}

pub fn visual_spec(
    profile: &crate::gameplay::presentation::placeholder::StructurePlaceholderProfile,
    construction_catalog: &ConstructionCatalog,
    content_id: &BuildingContentId,
    position: GridPosition,
    assets: &PlaceholderAssets,
    configs: &PlaceholderConfigs,
) -> Option<PlaceholderVisualSpec> {
    let transform = building_visual_transform(construction_catalog, content_id, position)?;
    let Some(visual) = configs.building_visual(profile.family()) else {
        warn!(
            target: "presentation",
            ?content_id,
            family = %profile.family(),
            "missing structure placeholder family manifest; building placeholder visuals will stay hidden"
        );
        return None;
    };
    Some(structure_visual_spec(
        StructurePlaceholderRootSpec::new("Body", assets.building_material.clone(), transform),
        visual,
        assets,
    ))
}

#[cfg(test)]
mod tests {
    use super::super::BuildingPlaceholderVisualRequest;
    use super::super::test_support::{
        assert_has_piece, placeholder_spec_for_test, placeholder_spec_for_test_with_catalog,
    };
    use super::*;
    use crate::gameplay::construction::{
        AuthoredConstructionDefinitionBuilder, authored_test_construction_catalog,
    };
    use crate::prelude::GridPosition;

    #[test]
    fn placeholder_visual_spec_preserves_hut_marker_pieces() {
        let (_world, spec) = placeholder_spec_for_test(BuildingPlaceholderVisualRequest {
            content_id: crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
            position: GridPosition::new(-1, -1),
        });

        assert_eq!(spec.root_label, "Body");
        assert_has_piece(&spec, "Marker");
        assert_has_piece(&spec, "GroundContact");
        assert_has_piece(&spec, "Roof");
        assert_has_piece(&spec, "RoofRidge");
        assert_has_piece(&spec, "Door");
        assert_has_piece(&spec, "Chimney");
    }

    #[test]
    fn placeholder_visual_spec_gives_tents_a_low_canvas_profile() {
        let (_world, spec) = placeholder_spec_for_test(BuildingPlaceholderVisualRequest {
            content_id: crate::gameplay::construction::prelude::BuildingContentId::from("tent"),
            position: GridPosition::new(-1, -1),
        });

        assert_eq!(spec.root_label, "Body");
        assert_has_piece(&spec, "RidgePole");
        assert_has_piece(&spec, "LeftCanvas");
        assert_has_piece(&spec, "RightCanvas");
        assert_has_piece(&spec, "EntryFlapLeft");
        assert_has_piece(&spec, "EntryFlapRight");
        assert_has_piece(&spec, "Bedroll");
    }

    #[test]
    fn placeholder_visual_spec_pushes_hut_entry_pieces_in_front_of_the_wall_plane() {
        let (_world, spec) = placeholder_spec_for_test(BuildingPlaceholderVisualRequest {
            content_id: crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
            position: GridPosition::new(-1, -1),
        });
        let wall_front = spec.transform.scale.z / -2.0;
        let threshold = spec
            .pieces
            .iter()
            .find(|piece| piece.label == "Threshold")
            .unwrap();
        let door = spec
            .pieces
            .iter()
            .find(|piece| piece.label == "Door")
            .unwrap();
        let threshold_offset = threshold.transform.translation.z * spec.transform.scale.z;
        let door_offset = door.transform.translation.z * spec.transform.scale.z;

        assert!(threshold_offset < wall_front);
        assert!(door_offset < wall_front);
    }

    #[test]
    fn placeholder_visual_spec_gives_crafters_huts_a_work_frontage() {
        let (_world, spec) = placeholder_spec_for_test(BuildingPlaceholderVisualRequest {
            content_id: crate::gameplay::construction::prelude::BuildingContentId::from(
                "crafters_hut",
            ),
            position: GridPosition::new(-1, -1),
        });

        assert_has_piece(&spec, "LeanToBody");
        assert_has_piece(&spec, "LeanToRoof");
        assert_has_piece(&spec, "WorkbenchTop");
        assert_has_piece(&spec, "ToolRackPost");
        assert_has_piece(&spec, "ToolRackBeam");
        assert_has_piece(&spec, "RackToolLeft");
        assert_has_piece(&spec, "RackToolRight");
    }

    #[test]
    fn placeholder_visual_spec_gives_completed_campfires_vertical_workstation_cues() {
        let (_world, spec) = placeholder_spec_for_test(BuildingPlaceholderVisualRequest {
            content_id: crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
            position: GridPosition::new(0, 0),
        });

        assert_eq!(spec.root_label, "Body");
        assert_has_piece(&spec, "GroundContact");
        assert_has_piece(&spec, "TripodNorth");
        assert_has_piece(&spec, "TripodSouthWest");
        assert_has_piece(&spec, "TripodSouthEast");
        assert_has_piece(&spec, "CookingBar");
        assert_has_piece(&spec, "HangingPot");
    }

    #[test]
    fn placeholder_visual_spec_covers_every_building_entry_with_non_zero_piece_scales() {
        let catalog = crate::gameplay::construction::test_construction_catalog();
        for (index, entry) in catalog.entries().enumerate() {
            let content_id = entry.id().clone();
            let (_world, spec) = placeholder_spec_for_test(BuildingPlaceholderVisualRequest {
                content_id: content_id.clone(),
                position: GridPosition::new(index as i32, -(index as i32)),
            });

            assert!(
                spec.transform.scale.cmpgt(Vec3::ZERO).all(),
                "{content_id} should use a visible root scale"
            );
            assert!(
                !spec.pieces.is_empty(),
                "{content_id} should emit at least one child piece"
            );
            assert!(
                spec.pieces
                    .iter()
                    .all(|piece| piece.transform.scale.cmpgt(Vec3::ZERO).all()),
                "{content_id} should keep every child piece visible"
            );
        }
    }

    #[test]
    fn placeholder_visual_spec_reuses_placeholder_families_for_new_buildings() {
        let catalog =
            authored_test_construction_catalog([AuthoredConstructionDefinitionBuilder::new(
                "lean_to", "Lean To",
            )
            .with_placeholder_family("hut")
            .build()]);
        let (_world, spec) = placeholder_spec_for_test_with_catalog(
            BuildingPlaceholderVisualRequest {
                content_id: crate::gameplay::construction::prelude::BuildingContentId::from(
                    "lean_to",
                ),
                position: GridPosition::new(3, -2),
            },
            &catalog,
        );

        assert_has_piece(&spec, "Marker");
        assert_has_piece(&spec, "Roof");
        assert_has_piece(&spec, "Door");
    }

    #[test]
    fn building_visual_transform_returns_none_for_missing_catalog_entry() {
        let catalog = authored_test_construction_catalog([]);

        assert_eq!(
            building_visual_transform(
                &catalog,
                &crate::gameplay::construction::prelude::BuildingContentId::from("unknown"),
                GridPosition::new(0, 0),
            ),
            None
        );
    }
}
