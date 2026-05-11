use super::assets::PlaceholderAssets;
use super::configs::PlaceholderConfigs;
use super::shared::{footprint_center, u32_to_f32};
use super::spec::PlaceholderVisualSpec;
use super::structure_assembly::{StructurePlaceholderRootSpec, structure_visual_spec};
use crate::prelude::*;

pub fn construction_site_visual_transform(
    construction_catalog: &ConstructionCatalog,
    target: ConstructionTarget,
    position: GridPosition,
) -> Option<Transform> {
    let definition = construction_catalog.definition(&target.0)?;
    let center = footprint_center(construction_catalog, &target.0, position);
    Some(
        Transform::from_translation(Vec3::new(center.x, 0.09, center.y)).with_scale(Vec3::new(
            u32_to_f32(definition.footprint.x) * 1.62,
            0.18,
            u32_to_f32(definition.footprint.y) * 1.62,
        )),
    )
}

pub fn visual_spec(
    profile: &crate::gameplay::presentation::placeholder::StructurePlaceholderProfile,
    construction_catalog: &ConstructionCatalog,
    target: ConstructionTarget,
    position: GridPosition,
    blocked: bool,
    assets: &PlaceholderAssets,
    configs: &PlaceholderConfigs,
) -> Option<PlaceholderVisualSpec> {
    let target_id = target.0.clone();
    let transform = construction_site_visual_transform(construction_catalog, target, position)?;
    let Some(visual) = configs.site_visual(profile.family()) else {
        warn!(
            target: "presentation",
            target = %target_id,
            family = %profile.family(),
            "missing structure placeholder family manifest; construction-site placeholder visuals will stay hidden"
        );
        return None;
    };
    let material = if blocked {
        assets.site_blocked_material.clone()
    } else {
        assets.site_material.clone()
    };
    Some(structure_visual_spec(
        StructurePlaceholderRootSpec::new("Footing", material, transform),
        visual,
        assets,
    ))
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{
        assert_has_piece, placeholder_spec_for_test, placeholder_spec_for_test_with_catalog,
    };
    use super::super::{ConstructionSitePlaceholderVisualRequest, PlaceholderAssets};
    use super::construction_site_visual_transform;
    use crate::gameplay::construction::prelude::{BuildingContentId, ConstructionTarget};
    use crate::gameplay::construction::{
        AuthoredConstructionDefinitionBuilder, authored_test_construction_catalog,
    };
    use crate::prelude::GridPosition;

    #[test]
    fn placeholder_visual_spec_uses_blocked_material_for_blocked_sites() {
        let (world, spec) = placeholder_spec_for_test(ConstructionSitePlaceholderVisualRequest {
            target: ConstructionTarget(BuildingContentId::from("campfire")),
            position: GridPosition::new(0, 0),
            blocked: true,
        });
        let assets = world.resource::<PlaceholderAssets>();

        assert_eq!(spec.root_label, "Footing");
        assert_eq!(spec.material, assets.site_blocked_material);
    }

    #[test]
    fn placeholder_visual_spec_uses_low_cuboid_footing_for_campfire_sites() {
        let (_world, spec) = placeholder_spec_for_test(ConstructionSitePlaceholderVisualRequest {
            target: ConstructionTarget(BuildingContentId::from("campfire")),
            position: GridPosition::new(0, 0),
            blocked: false,
        });

        assert_eq!(spec.root_label, "Footing");
        assert!(spec.transform.scale.y <= 0.20);
        assert_has_piece(&spec, "LogNorthEast");
        assert_has_piece(&spec, "AshBed");
        assert_has_piece(&spec, "Ember");
    }

    #[test]
    fn placeholder_visual_spec_gives_tent_sites_stakes_and_canvas_bundles() {
        let (_world, spec) = placeholder_spec_for_test(ConstructionSitePlaceholderVisualRequest {
            target: ConstructionTarget(BuildingContentId::from("tent")),
            position: GridPosition::new(-1, -1),
            blocked: false,
        });

        assert_eq!(spec.root_label, "Footing");
        assert_has_piece(&spec, "FrontPoleBlank");
        assert_has_piece(&spec, "RearPoleBlank");
        assert_has_piece(&spec, "RidgePoleBlank");
        assert_has_piece(&spec, "CanvasBundle");
        assert_has_piece(&spec, "StakeBundle");
        assert_has_piece(&spec, "EntryMat");
    }

    #[test]
    fn placeholder_visual_spec_gives_crafter_sites_workbench_and_rack_staging() {
        let (_world, spec) = placeholder_spec_for_test(ConstructionSitePlaceholderVisualRequest {
            target: ConstructionTarget(BuildingContentId::from("crafters_hut")),
            position: GridPosition::new(-1, -1),
            blocked: false,
        });

        assert_has_piece(&spec, "NorthFooting");
        assert_has_piece(&spec, "WorkbenchTop");
        assert_has_piece(&spec, "RackBeam");
        assert_has_piece(&spec, "ToolBlank");
        assert_has_piece(&spec, "PartsCrate");
    }

    #[test]
    fn placeholder_visual_spec_gives_storage_hut_sites_shared_frame_and_storage_staging() {
        let (_world, spec) = placeholder_spec_for_test(ConstructionSitePlaceholderVisualRequest {
            target: ConstructionTarget(BuildingContentId::from("storage_hut")),
            position: GridPosition::new(-1, -1),
            blocked: false,
        });

        assert_has_piece(&spec, "NorthFooting");
        assert_has_piece(&spec, "SouthEastStake");
        assert_has_piece(&spec, "DoorPlankStack");
        assert_has_piece(&spec, "CargoCrate");
        assert_has_piece(&spec, "StickBundle");
    }

    #[test]
    fn placeholder_visual_spec_reuses_placeholder_families_for_new_sites() {
        let catalog =
            authored_test_construction_catalog([AuthoredConstructionDefinitionBuilder::new(
                "signal_fire",
                "Signal Fire",
            )
            .with_placeholder_family("campfire")
            .build()]);
        let (_world, spec) = placeholder_spec_for_test_with_catalog(
            ConstructionSitePlaceholderVisualRequest {
                target: ConstructionTarget(BuildingContentId::from("signal_fire")),
                position: GridPosition::new(2, 2),
                blocked: false,
            },
            &catalog,
        );

        assert_has_piece(&spec, "Marker");
        assert_has_piece(&spec, "AshBed");
        assert_has_piece(&spec, "Ember");
    }

    #[test]
    fn construction_site_visual_transform_returns_none_for_missing_catalog_entry() {
        let catalog = authored_test_construction_catalog([]);

        assert_eq!(
            construction_site_visual_transform(
                &catalog,
                ConstructionTarget(BuildingContentId::from("unknown")),
                GridPosition::new(1, 1),
            ),
            None
        );
    }
}
