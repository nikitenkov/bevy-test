use super::super::testing::{
    building_visual_spec_from_world, construction_site_visual_spec_from_world,
};
use super::*;
use crate::gameplay::presentation::placeholder::building_visual_transform;
use crate::gameplay::settlement::{ConstructionSiteBundle, SettlementBundle, SettlementId};

#[test]
fn building_visual_spec_uses_structure_view_context_kind_and_anchor() {
    let mut world = crate::gameplay::presentation::placeholder::placeholder_test_world(false);
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(10), "Delta"))
        .id();
    let building = world
        .spawn((
            BelongsToSettlement(settlement),
            GridPosition::new(5, 6),
            Building::new(crate::gameplay::construction::prelude::BuildingContentId::from("hut")),
            crate::gameplay::presentation::placeholder::StructurePlaceholderProfile::new(
                crate::gameplay::construction::catalog::BuildingPlaceholderFamilyId::from("hut"),
            ),
        ))
        .id();

    let spec = building_visual_spec_from_world(&mut world, building).expect("building spec");
    let construction_catalog = crate::gameplay::construction::test_construction_catalog();

    assert_eq!(
        spec.transform,
        building_visual_transform(
            &construction_catalog,
            &crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
            GridPosition::new(5, 6)
        )
        .expect("hut transform")
    );
}

#[test]
fn construction_site_visual_spec_marks_planned_sites_without_supporting_jobs_as_blocked() {
    let mut world = crate::gameplay::presentation::placeholder::placeholder_test_world(false);
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(11), "Epsilon"))
        .id();
    let construction_catalog = crate::gameplay::construction::test_construction_catalog();
    let site = world
        .spawn((
            ConstructionSiteBundle::new(settlement),
            GridPosition::new(8, 9),
            ConstructionTarget(
                crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
            ),
            crate::gameplay::presentation::placeholder::StructurePlaceholderProfile::new(
                crate::gameplay::construction::catalog::BuildingPlaceholderFamilyId::from(
                    "campfire",
                ),
            ),
            construction_catalog
                .material_requirements_for_id(
                    &crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
                )
                .unwrap(),
            Inventory::default(),
            RemainingConstructionWork(
                construction_catalog
                    .definition(
                        &crate::gameplay::construction::prelude::BuildingContentId::from(
                            "campfire",
                        ),
                    )
                    .unwrap()
                    .construction
                    .required_work,
            ),
        ))
        .id();

    let spec = construction_site_visual_spec_from_world(&mut world, site).expect("site spec");

    assert_eq!(
        spec.material,
        world
            .resource::<PlaceholderAssets>()
            .site_blocked_material
            .clone()
    );
}
