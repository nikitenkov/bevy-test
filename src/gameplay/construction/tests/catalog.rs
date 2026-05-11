use super::super::catalog::{
    AuthoredBuildingCapabilityAsset, AuthoredBuildingSemanticsAsset, BuildingCapability,
    BuildingCapabilityId, BuildingLandmarkRoleId, BuildingPlaceholderFamilyId,
    ConstructionCapabilityRuntimeError, PublicStorageDefinition, WorkstationDefinition,
    WorkstationStationStockTarget,
};
use super::super::components::{RestQuality, ShelterCapacity};
use super::super::runtime::capabilities::{
    enterable_capability_id, public_storage_capability_id, rest_quality_capability_id,
    rest_spots_capability_id, shelter_capability_id, workstation_capability_id,
};
use super::*;

#[test]
fn building_catalog_covers_the_mvp_roster_with_explicit_capabilities() {
    let construction_catalog = test_construction_catalog();

    for content_id in building_kinds() {
        let entry = construction_catalog.entry(&content_id).unwrap();
        let definition = entry.definition();
        assert_eq!(
            construction_catalog.definition(&content_id),
            Some(definition)
        );
        assert_eq!(
            definition.label.as_ref(),
            construction_catalog
                .definition(&content_id)
                .unwrap()
                .label
                .as_ref()
        );
        assert_eq!(
            definition.compact_label.as_ref(),
            construction_catalog
                .definition(&content_id)
                .unwrap()
                .compact_label
                .as_ref()
        );
    }
    assert_eq!(
        format!("{:?}", BuildingContentId::from("hut")),
        "BuildingContentId(\"hut\")"
    );
    assert_eq!(
        format!("{:?}", WorkstationRouteId::from("cooking")),
        "WorkstationRouteId(\"cooking\")"
    );

    let tent = construction_catalog
        .definition(&BuildingContentId::from("tent"))
        .unwrap();
    assert_eq!(tent.footprint, UVec2::new(2, 2));
    assert_eq!(
        tent.try_capability(&shelter_capability_id())
            .unwrap()
            .map(|shelter| ShelterCapacity {
                occupant_capacity: shelter.occupant_capacity,
                household_capacity: shelter.household_capacity,
            }),
        Some(ShelterCapacity {
            occupant_capacity: 3,
            household_capacity: 1,
        })
    );
    assert_eq!(
        tent.try_capability(&shelter_capability_id())
            .unwrap()
            .copied(),
        Some(ShelterCapacity {
            occupant_capacity: 3,
            household_capacity: 1,
        })
    );
    assert_eq!(
        tent.try_capability(&rest_quality_capability_id())
            .unwrap()
            .copied(),
        Some(RestQuality { multiplier: 0.9 })
    );
    assert_eq!(
        construction_catalog
            .material_requirements_for_id(&BuildingContentId::from("tent"))
            .unwrap()
            .costs(),
        &[MaterialCost::new(sticks(), 12)]
    );
    assert_eq!(
        tent.try_capability(&public_storage_capability_id())
            .unwrap()
            .map(|storage| PublicStorageCapacity(storage.capacity)),
        Some(PublicStorageCapacity(8))
    );
    assert_eq!(
        tent.try_capability(&public_storage_capability_id())
            .unwrap()
            .copied(),
        Some(PublicStorageDefinition { capacity: 8 })
    );
    assert!(
        tent.try_capability(&workstation_capability_id())
            .unwrap()
            .is_none()
    );
    assert_eq!(
        tent.placeholder_family(),
        Some(&BuildingPlaceholderFamilyId::from("tent"))
    );
    assert!(tent.has_capability(&enterable_capability_id()));

    let hut = construction_catalog
        .definition(&BuildingContentId::from("hut"))
        .unwrap();
    assert_eq!(
        hut.try_capability(&shelter_capability_id())
            .unwrap()
            .map(|shelter| ShelterCapacity {
                occupant_capacity: shelter.occupant_capacity,
                household_capacity: shelter.household_capacity,
            }),
        Some(ShelterCapacity {
            occupant_capacity: 4,
            household_capacity: 1,
        })
    );
    assert_eq!(
        hut.try_capability(&rest_quality_capability_id())
            .unwrap()
            .copied(),
        Some(RestQuality { multiplier: 1.1 })
    );
    assert_eq!(
        hut.try_capability(&public_storage_capability_id())
            .unwrap()
            .map(|storage| PublicStorageCapacity(storage.capacity)),
        Some(PublicStorageCapacity(16))
    );
    assert!(hut.has_landmark_role(&BuildingLandmarkRoleId::from("opening_shelter_landmark",)));
    assert_eq!(
        hut.placeholder_family(),
        Some(&BuildingPlaceholderFamilyId::from("hut"))
    );

    let storage_hut = construction_catalog
        .definition(&BuildingContentId::from("storage_hut"))
        .unwrap();
    assert_eq!(
        storage_hut
            .try_capability(&public_storage_capability_id())
            .unwrap()
            .map(|storage| PublicStorageCapacity(storage.capacity)),
        Some(PublicStorageCapacity(80))
    );
    assert_eq!(
        storage_hut.placeholder_family(),
        Some(&BuildingPlaceholderFamilyId::from("storage_hut"))
    );
    assert_eq!(
        storage_hut.try_capability(&rest_quality_capability_id()),
        Ok(None)
    );
    assert_eq!(
        construction_catalog
            .material_requirements_for_id(&BuildingContentId::from("storage_hut"))
            .unwrap()
            .costs(),
        &[MaterialCost::new(sticks(), 24)]
    );

    let campfire = construction_catalog
        .definition(&BuildingContentId::from("campfire"))
        .unwrap();
    assert_eq!(campfire.footprint, UVec2::ONE);
    assert_eq!(
        construction_catalog
            .material_requirements_for_id(&BuildingContentId::from("campfire"))
            .unwrap()
            .costs(),
        &[
            MaterialCost::new(sticks(), 12),
            MaterialCost::new(stone(), 8)
        ]
    );
    assert_eq!(
        campfire
            .try_capability(&workstation_capability_id())
            .unwrap()
            .cloned(),
        Some(WorkstationDefinition {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 6,
            output_buffer_capacity: 4,
            allowed_routes: vec![
                WorkstationRouteId::from("cooking"),
                WorkstationRouteId::from("grain_cooking"),
            ],
            station_stock_targets: vec![],
        })
    );
    assert!(campfire.has_landmark_role(&BuildingLandmarkRoleId::from(
        "opening_workstation_landmark",
    )));
    assert_eq!(
        campfire.try_capability(&rest_quality_capability_id()),
        Ok(None)
    );
    assert_eq!(
        campfire.placeholder_family(),
        Some(&BuildingPlaceholderFamilyId::from("campfire"))
    );

    let drying_rack = construction_catalog
        .definition(&BuildingContentId::from("drying_rack"))
        .unwrap();
    assert_eq!(
        drying_rack
            .try_capability(&workstation_capability_id())
            .unwrap()
            .cloned(),
        Some(WorkstationDefinition {
            worker_slots: 1,
            workbench_slots: 6,
            input_buffer_capacity: 6,
            output_buffer_capacity: 4,
            allowed_routes: vec![WorkstationRouteId::from("food_preservation")],
            station_stock_targets: vec![
                WorkstationStationStockTarget {
                    resource: test_id("raw_fish"),
                    amount: 3,
                },
                WorkstationStationStockTarget {
                    resource: test_id("raw_meat"),
                    amount: 3,
                },
            ],
        })
    );
    assert_eq!(
        drying_rack.placeholder_family(),
        Some(&BuildingPlaceholderFamilyId::from("drying_rack"))
    );

    let crafters_hut = construction_catalog
        .definition(&BuildingContentId::from("crafters_hut"))
        .unwrap();
    assert_eq!(
        crafters_hut
            .try_capability(&workstation_capability_id())
            .unwrap()
            .cloned(),
        Some(WorkstationDefinition {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 8,
            output_buffer_capacity: 4,
            allowed_routes: vec![WorkstationRouteId::from("primitive_crafting")],
            station_stock_targets: vec![
                WorkstationStationStockTarget {
                    resource: test_id("sticks"),
                    amount: 3,
                },
                WorkstationStationStockTarget {
                    resource: test_id("stone"),
                    amount: 1,
                },
            ],
        })
    );
    assert_eq!(
        crafters_hut.placeholder_family(),
        Some(&BuildingPlaceholderFamilyId::from("crafters_hut"))
    );
    assert_eq!(
        construction_catalog.default_building_content_id_for_landmark_role(
            &BuildingLandmarkRoleId::from("opening_shelter_landmark",)
        ),
        Some(&BuildingContentId::from("hut"))
    );
    assert_eq!(
        construction_catalog.default_building_content_id_for_landmark_role(
            &BuildingLandmarkRoleId::from("opening_workstation_landmark",)
        ),
        Some(&BuildingContentId::from("campfire"))
    );
    assert_eq!(
        construction_catalog
            .building_content_ids_for_landmark_role(&BuildingLandmarkRoleId::from(
                "opening_shelter_landmark",
            ))
            .cloned()
            .collect::<Vec<_>>(),
        vec![BuildingContentId::from("hut")]
    );
}

#[test]
fn building_capabilities_expose_stable_typed_and_generic_views() {
    let construction_catalog =
        authored_test_construction_catalog([AuthoredConstructionDefinitionBuilder::new(
            "rest_spot_hut",
            "Rest Spot Hut",
        )
        .with_placeholder_family("rest_spot_hut")
        .with_enterable()
        .with_capability(authored_capability_with_payload(
            "shelter",
            "(occupant_capacity: 4, household_capacity: 1)",
        ))
        .with_capability(authored_capability_with_payload(
            "public_storage",
            "(capacity: 16)",
        ))
        .with_capability(authored_capability_with_payload(
            "rest_quality",
            "(multiplier: 1.1)",
        ))
        .with_rest_spots(&[1.25])
        .with_material_cost("sticks", 12)
        .build()]);
    let hut = construction_catalog
        .definition(&BuildingContentId::from("rest_spot_hut"))
        .unwrap();
    let capabilities = hut.capabilities();
    let mut capability_ids = capabilities
        .iter()
        .map(|capability| capability.id().clone())
        .collect::<Vec<_>>();
    capability_ids.sort_unstable();

    assert_eq!(
        capability_ids,
        vec![
            BuildingCapabilityId::from("enterable"),
            BuildingCapabilityId::from("public_storage"),
            BuildingCapabilityId::from("rest_quality"),
            BuildingCapabilityId::from("rest_spots"),
            BuildingCapabilityId::from("shelter"),
        ]
    );
    assert!(capabilities.contains(shelter_capability_id().id()));
    assert!(capabilities.contains(rest_quality_capability_id().id()));
    assert!(capabilities.contains(rest_spots_capability_id().id()));
    assert!(capabilities.contains(public_storage_capability_id().id()));
    assert!(capabilities.contains(&enterable_capability_id()));
    assert!(!capabilities.contains(workstation_capability_id().id()));
    assert_eq!(
        capabilities
            .capability(&enterable_capability_id())
            .map(|capability| (capability.id(), capability.payload().is_none(),)),
        Some((&BuildingCapabilityId::from("enterable"), true))
    );
    assert!(
        capabilities
            .capability(shelter_capability_id().id())
            .is_some_and(|capability| capability.payload().is_some())
    );
    assert_eq!(
        capabilities
            .try_capability(&shelter_capability_id())
            .unwrap()
            .map(|shelter| ShelterCapacity {
                occupant_capacity: shelter.occupant_capacity,
                household_capacity: shelter.household_capacity,
            }),
        Some(ShelterCapacity {
            occupant_capacity: 4,
            household_capacity: 1,
        })
    );
    assert_eq!(
        capabilities
            .try_capability(&public_storage_capability_id())
            .unwrap()
            .map(|storage| PublicStorageCapacity(storage.capacity)),
        Some(PublicStorageCapacity(16))
    );
    assert_eq!(
        capabilities
            .try_capability(&rest_quality_capability_id())
            .unwrap()
            .copied(),
        Some(RestQuality { multiplier: 1.1 })
    );
    assert_eq!(
        capabilities.try_capability(&workstation_capability_id()),
        Ok(None)
    );
}

#[test]
fn capability_queries_surface_runtime_payload_mismatches_without_panicking() {
    let shelter_capability = BuildingCapability::with_runtime_payload(
        shelter_capability_id().into_id(),
        PublicStorageDefinition { capacity: 16 },
    );
    let enterable_capability = BuildingCapability::without_payload(enterable_capability_id());
    let shelter_capabilities = BuildingCapabilities::new(vec![shelter_capability]);
    let enterable_capabilities = BuildingCapabilities::new(vec![enterable_capability]);

    assert_eq!(
        shelter_capabilities.try_capability(&shelter_capability_id()),
        Err(ConstructionCapabilityRuntimeError::UnexpectedPayloadType {
            capability_id: BuildingCapabilityId::from("shelter"),
            expected: std::any::type_name::<ShelterCapacity>(),
            found: std::any::type_name::<PublicStorageDefinition>(),
            building_id: None,
        })
    );
    assert_eq!(
        enterable_capabilities
            .capability(&enterable_capability_id())
            .expect("enterable capability should exist")
            .try_runtime_payload::<ShelterCapacity>(),
        Err(ConstructionCapabilityRuntimeError::MissingPayload {
            capability_id: BuildingCapabilityId::from("enterable"),
            building_id: None,
        })
    );
}

#[test]
fn construction_catalog_loads_authored_materials_from_assets() {
    let resource_catalog = test_resource_catalog();
    let recipe_catalog = test_recipe_catalog();
    let asset = load_construction_catalog_asset_from_assets()
        .expect("construction catalog asset should load from authored assets");
    let construction_catalog =
        ConstructionCatalog::from_asset_with_defaults(&asset, &resource_catalog, &recipe_catalog)
            .expect("construction catalog should compile from authored assets");
    let campfire_id = BuildingContentId::from("campfire");

    assert_eq!(
        construction_catalog
            .material_requirements_for_id(&BuildingContentId::from("hut"))
            .unwrap()
            .costs(),
        &[MaterialCost::new(wood_logs(), 10)]
    );
    assert_eq!(
        construction_catalog
            .material_requirements_for_id(&BuildingContentId::from("campfire"))
            .unwrap()
            .costs(),
        &[
            MaterialCost::new(sticks(), 12),
            MaterialCost::new(stone(), 8)
        ]
    );
    assert_eq!(
        construction_catalog
            .material_requirements_for_id(&campfire_id)
            .unwrap()
            .costs(),
        construction_catalog
            .material_requirements_for_id(&BuildingContentId::from("campfire"))
            .unwrap()
            .costs()
    );
}

#[test]
fn construction_catalog_load_error_messages_match_the_expected_contract() {
    assert_eq!(
        format!(
            "{}",
            ConstructionCatalogLoadError::ReadFailed {
                path: "assets/data/construction/buildings.ron".into(),
                message: "permission denied".into(),
            }
        ),
        "failed to read construction catalog at assets/data/construction/buildings.ron: permission denied"
    );
    assert_eq!(
        format!(
            "{}",
            ConstructionCatalogLoadError::ParseFailed {
                path: "assets/data/construction/buildings.ron".into(),
                message: "expected identifier".into(),
            }
        ),
        "failed to parse construction catalog at assets/data/construction/buildings.ron: expected identifier"
    );
    assert_eq!(
        format!(
            "{}",
            ConstructionCatalogLoadError::DuplicateId {
                id: "campfire".into(),
            }
        ),
        "duplicate building id `campfire`"
    );
    assert_eq!(
        format!(
            "{}",
            ConstructionCatalogLoadError::InvalidDefinition {
                id: "campfire".into(),
                reason: "worker_slots must be positive".into(),
            }
        ),
        "invalid authored construction definition for `campfire`: worker_slots must be positive"
    );
}

#[test]
fn structure_definition_view_exposes_shared_structure_metadata() {
    let construction_catalog = test_construction_catalog();
    let tent = construction_catalog
        .definition(&BuildingContentId::from("tent"))
        .unwrap();
    assert_eq!(tent.label.as_ref(), "Tent");
    assert_eq!(tent.compact_label.as_ref(), "Tent");
    assert_eq!(tent.footprint, UVec2::new(2, 2));
    assert_eq!(
        construction_catalog
            .material_requirements_for_id(&BuildingContentId::from("tent"))
            .unwrap()
            .costs(),
        &[MaterialCost::new(sticks(), 12)]
    );
    assert_eq!(tent.construction.required_work, 45);
    assert_eq!(tent.construction.active_builder_limit, 2);
    assert_eq!(tent.construction.work_fixed_steps_per_unit, 2);
    assert_eq!(
        tent.try_capability(&shelter_capability_id())
            .map(|shelter| shelter.copied()),
        Ok(Some(ShelterCapacity {
            occupant_capacity: 3,
            household_capacity: 1,
        }))
    );
    assert_eq!(
        tent.try_capability(&public_storage_capability_id())
            .map(|storage| storage.copied()),
        Ok(Some(PublicStorageDefinition { capacity: 8 }))
    );
    assert!(tent.try_capability(&workstation_capability_id()) == Ok(None));
    assert!(tent.has_capability(&enterable_capability_id()));

    let hut = construction_catalog
        .definition(&BuildingContentId::from("hut"))
        .unwrap();
    assert_eq!(hut.label.as_ref(), "Hut");
    assert_eq!(hut.compact_label.as_ref(), "Hut");
    assert_eq!(hut.footprint, UVec2::new(2, 2));
    assert_eq!(
        construction_catalog
            .material_requirements_for_id(&BuildingContentId::from("hut"))
            .unwrap()
            .costs(),
        &[MaterialCost::new(wood_logs(), 10)]
    );
    assert_eq!(hut.construction.required_work, 60);
    assert_eq!(hut.construction.active_builder_limit, 2);
    assert_eq!(hut.construction.work_fixed_steps_per_unit, 2);
    assert_eq!(
        hut.try_capability(&shelter_capability_id())
            .map(|shelter| shelter.copied()),
        Ok(Some(ShelterCapacity {
            occupant_capacity: 4,
            household_capacity: 1,
        }))
    );
    assert_eq!(
        hut.try_capability(&public_storage_capability_id())
            .map(|storage| storage.copied()),
        Ok(Some(PublicStorageDefinition { capacity: 16 }))
    );
    assert!(hut.try_capability(&workstation_capability_id()) == Ok(None));
    assert!(hut.has_capability(&enterable_capability_id()));

    let campfire = construction_catalog
        .definition(&BuildingContentId::from("campfire"))
        .unwrap();
    assert_eq!(
        construction_catalog
            .material_requirements_for_id(&BuildingContentId::from("campfire"))
            .unwrap()
            .costs(),
        &[
            MaterialCost::new(sticks(), 12),
            MaterialCost::new(stone(), 8),
        ]
    );
    assert_eq!(campfire.construction.required_work, 35);
    assert_eq!(campfire.construction.active_builder_limit, 1);
    assert_eq!(campfire.construction.work_fixed_steps_per_unit, 2);
    assert_eq!(
        campfire
            .try_capability(&workstation_capability_id())
            .map(|workstation| workstation.cloned()),
        Ok(Some(WorkstationDefinition {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 6,
            output_buffer_capacity: 4,
            allowed_routes: vec![
                WorkstationRouteId::from("cooking"),
                WorkstationRouteId::from("grain_cooking"),
            ],
            station_stock_targets: vec![],
        }))
    );
    assert!(!campfire.has_capability(&enterable_capability_id()));
}

#[test]
fn authored_capability_payload_parser_accepts_explicit_none() {
    let capability: AuthoredBuildingCapabilityAsset =
        ron::from_str(r#"(id: "enterable", payload: None)"#)
            .expect("explicit None payloads should deserialize cleanly");

    assert_eq!(capability.id, "enterable");
    assert!(capability.payload.is_none());
}

#[test]
fn authored_building_semantics_parser_defaults_missing_placeholder_family() {
    let semantics: AuthoredBuildingSemanticsAsset =
        ron::from_str(r#"(landmark_roles: ["opening_shelter_landmark"])"#)
            .expect("semantics should parse without an explicit placeholder_family");

    assert_eq!(
        semantics.landmark_roles,
        vec![BuildingLandmarkRoleId::from("opening_shelter_landmark")]
    );
    assert_eq!(semantics.placeholder_family, None);
}

#[test]
fn from_asset_rejects_duplicate_building_ids() {
    let mut asset = authored_asset_fixture();
    let duplicate = asset.buildings()[0].clone();
    asset.buildings_mut().push(duplicate);
    let recipe_catalog = test_recipe_catalog();

    let error = ConstructionCatalog::from_asset_with_defaults(
        &asset,
        &test_resource_catalog(),
        &recipe_catalog,
    )
    .unwrap_err();

    assert_eq!(
        error,
        ConstructionCatalogLoadError::DuplicateId { id: "tent".into() }
    );
}

#[test]
fn from_asset_accepts_missing_kind_aliases() {
    let mut asset = authored_asset_fixture();
    asset
        .buildings_mut()
        .retain(|building| building.id != "campfire");
    let recipe_catalog = test_recipe_catalog();

    let catalog = ConstructionCatalog::from_asset_with_defaults(
        &asset,
        &test_resource_catalog(),
        &recipe_catalog,
    )
    .expect(
        "catalog should load successfully even if a known built-in building id is absent from data",
    );

    assert!(
        catalog
            .entry(&BuildingContentId::from("campfire"))
            .is_none()
    );
}

#[test]
fn from_asset_accepts_content_only_buildings_without_kind_aliases() {
    let mut asset = authored_asset_fixture();
    asset
        .buildings_mut()
        .push(authored_content_only_building("kiln"));
    let recipe_catalog = test_recipe_catalog();

    let catalog = ConstructionCatalog::from_asset_with_defaults(
        &asset,
        &test_resource_catalog(),
        &recipe_catalog,
    )
    .expect("content-only buildings should load alongside known kinds");

    let kiln_id = BuildingContentId::from("kiln");
    let kiln_entry = catalog
        .entry(&kiln_id)
        .expect("content-only building should be indexed by content id");

    assert_eq!(kiln_entry.id(), &kiln_id);
    assert_eq!(catalog.definition(&kiln_id).unwrap().label.as_ref(), "Kiln");
    assert!(
        catalog
            .building_footprint(&kiln_id, GridPosition::new(4, 7), 3)
            .is_some()
    );
    assert_eq!(catalog.entries().count(), 7);
    assert_eq!(
        catalog
            .definition(&BuildingContentId::from("hut"))
            .unwrap()
            .label
            .as_ref(),
        "Hut"
    );
}

#[test]
fn lookup_helpers_return_missing_building_data_error_for_unknown_ids() {
    let catalog = test_construction_catalog();
    let missing = BuildingContentId::from("bogus_building");

    assert_eq!(
        catalog.lookup_definition(&missing),
        Err(ConstructionLookupError::MissingBuildingData {
            content_id: missing.clone(),
        })
    );
    assert_eq!(
        catalog.lookup_material_requirements(&missing),
        Err(ConstructionLookupError::MissingBuildingData {
            content_id: missing.clone(),
        })
    );
    assert_eq!(
        catalog.lookup_building_footprint(&missing, GridPosition::new(4, 7), 3),
        Err(ConstructionLookupError::MissingBuildingData {
            content_id: missing,
        })
    );
}

#[test]
fn content_only_buildings_without_unlocks_are_always_available() {
    let mut asset = authored_asset_fixture();
    asset
        .buildings_mut()
        .push(authored_content_only_building("kiln"));
    let recipe_catalog = test_recipe_catalog();

    let catalog = ConstructionCatalog::from_asset_with_defaults(
        &asset,
        &test_resource_catalog(),
        &recipe_catalog,
    )
    .expect("content-only buildings should load alongside known kinds");
    let unlock_state = SettlementUnlockState::default();
    let kiln_id = BuildingContentId::from("kiln");
    let unlocked_ids: Vec<_> = unlocked_building_content_ids(&catalog, &unlock_state).collect();

    assert!(is_building_content_unlocked_for_settlement(
        &catalog,
        &unlock_state,
        &kiln_id
    ));
    assert!(
        unlocked_ids.contains(&kiln_id),
        "unlock-less buildings should appear in the unlocked roster"
    );
    assert!(
        !unlocked_ids.contains(&BuildingContentId::from("hut")),
        "buildings with unlock requirements should still remain locked by default"
    );
}

#[test]
fn from_asset_rejects_unknown_unlock_ids() {
    let mut asset = authored_asset_fixture();
    let hut = asset
        .buildings_mut()
        .iter_mut()
        .find(|building| building.id == "hut")
        .unwrap();
    hut.unlock = Some("unknown_unlock".into());
    let recipe_catalog = test_recipe_catalog();

    let error = ConstructionCatalog::from_asset_with_defaults(
        &asset,
        &test_resource_catalog(),
        &recipe_catalog,
    )
    .unwrap_err();

    assert_eq!(
        error,
        ConstructionCatalogLoadError::InvalidDefinition {
            id: "hut".into(),
            reason: "unknown unlock id `unknown_unlock`".into(),
        }
    );
}

#[test]
fn from_asset_rejects_empty_landmark_role_ids() {
    let mut asset = authored_asset_fixture();
    let hut = asset
        .buildings_mut()
        .iter_mut()
        .find(|building| building.id == "hut")
        .unwrap();
    hut.semantics.landmark_roles = vec![BuildingLandmarkRoleId::from("   ")];
    let recipe_catalog = test_recipe_catalog();

    let error = ConstructionCatalog::from_asset_with_defaults(
        &asset,
        &test_resource_catalog(),
        &recipe_catalog,
    )
    .unwrap_err();

    assert_eq!(
        error,
        ConstructionCatalogLoadError::InvalidDefinition {
            id: "hut".into(),
            reason: "semantics.landmark_roles[0] must not be empty".into(),
        }
    );
}

#[test]
fn from_asset_rejects_duplicate_landmark_roles_within_a_building() {
    let mut asset = authored_asset_fixture();
    let hut = asset
        .buildings_mut()
        .iter_mut()
        .find(|building| building.id == "hut")
        .unwrap();
    hut.semantics.landmark_roles = vec![
        BuildingLandmarkRoleId::from("opening_shelter_landmark"),
        BuildingLandmarkRoleId::from("opening_shelter_landmark"),
    ];
    let recipe_catalog = test_recipe_catalog();

    let error = ConstructionCatalog::from_asset_with_defaults(
        &asset,
        &test_resource_catalog(),
        &recipe_catalog,
    )
    .unwrap_err();

    assert_eq!(
        error,
        ConstructionCatalogLoadError::InvalidDefinition {
            id: "hut".into(),
            reason: "duplicate landmark role `opening_shelter_landmark`".into(),
        }
    );
}

#[test]
fn from_asset_normalizes_landmark_roles_as_a_sorted_set_per_building() {
    let mut asset = authored_asset_fixture();
    let hut = asset
        .buildings_mut()
        .iter_mut()
        .find(|building| building.id == "hut")
        .unwrap();
    hut.semantics.landmark_roles = vec![
        BuildingLandmarkRoleId::from("z_role"),
        BuildingLandmarkRoleId::from("a_role"),
    ];
    let recipe_catalog = test_recipe_catalog();

    let catalog = ConstructionCatalog::from_asset_with_defaults(
        &asset,
        &test_resource_catalog(),
        &recipe_catalog,
    )
    .expect("unordered landmark roles should still compile");

    assert_eq!(
        catalog
            .definition(&BuildingContentId::from("hut"))
            .expect("hut definition")
            .landmark_roles(),
        &[
            BuildingLandmarkRoleId::from("a_role"),
            BuildingLandmarkRoleId::from("z_role"),
        ]
    );
}

#[test]
fn from_asset_keeps_ordered_landmark_role_candidates_across_buildings() {
    let mut asset = authored_asset_fixture();
    asset.buildings_mut().push(
        crate::gameplay::construction::tests::authored::AuthoredConstructionDefinitionBuilder::new(
            "spare_hut",
            "Spare Hut",
        )
        .with_landmark_role("opening_shelter_landmark")
        .build(),
    );
    let recipe_catalog = test_recipe_catalog();

    let catalog = ConstructionCatalog::from_asset_with_defaults(
        &asset,
        &test_resource_catalog(),
        &recipe_catalog,
    )
    .expect("multiple buildings should be able to share a landmark role");

    assert_eq!(
        catalog
            .building_content_ids_for_landmark_role(&BuildingLandmarkRoleId::from(
                "opening_shelter_landmark",
            ))
            .cloned()
            .collect::<Vec<_>>(),
        vec![
            BuildingContentId::from("hut"),
            BuildingContentId::from("spare_hut")
        ]
    );
    assert_eq!(
        catalog.default_building_content_id_for_landmark_role(&BuildingLandmarkRoleId::from(
            "opening_shelter_landmark",
        )),
        Some(&BuildingContentId::from("hut"))
    );
}

#[test]
fn from_asset_rejects_empty_placeholder_family_ids() {
    let mut asset = authored_asset_fixture();
    let hut = asset
        .buildings_mut()
        .iter_mut()
        .find(|building| building.id == "hut")
        .unwrap();
    hut.semantics.placeholder_family = Some(BuildingPlaceholderFamilyId::from(" "));
    let recipe_catalog = test_recipe_catalog();

    let error = ConstructionCatalog::from_asset_with_defaults(
        &asset,
        &test_resource_catalog(),
        &recipe_catalog,
    )
    .unwrap_err();

    assert_eq!(
        error,
        ConstructionCatalogLoadError::InvalidDefinition {
            id: "hut".into(),
            reason: "semantics.placeholder_family must not be empty".into(),
        }
    );
}

#[test]
fn from_asset_rejects_zero_work_fixed_steps_per_unit() {
    let mut asset = authored_asset_fixture();
    let hut = asset
        .buildings_mut()
        .iter_mut()
        .find(|building| building.id == "hut")
        .unwrap();
    hut.construction.work_fixed_steps_per_unit = 0;
    let recipe_catalog = test_recipe_catalog();

    let error = ConstructionCatalog::from_asset_with_defaults(
        &asset,
        &test_resource_catalog(),
        &recipe_catalog,
    )
    .unwrap_err();

    assert_eq!(
        error,
        ConstructionCatalogLoadError::InvalidDefinition {
            id: "hut".into(),
            reason: "construction.work_fixed_steps_per_unit must be greater than zero".into(),
        }
    );
}

#[test]
fn from_asset_rejects_duplicate_building_capabilities() {
    let mut asset = authored_asset_fixture();
    let hut = asset
        .buildings_mut()
        .iter_mut()
        .find(|building| building.id == "hut")
        .unwrap();
    hut.capabilities.push(authored_capability("enterable"));
    let recipe_catalog = test_recipe_catalog();

    let error = ConstructionCatalog::from_asset_with_defaults(
        &asset,
        &test_resource_catalog(),
        &recipe_catalog,
    )
    .unwrap_err();

    assert_eq!(
        error,
        ConstructionCatalogLoadError::InvalidDefinition {
            id: "hut".into(),
            reason: "duplicate building capability `enterable`".into(),
        }
    );
}

#[test]
fn from_asset_rejects_unknown_building_capability_ids() {
    let mut asset = authored_asset_fixture();
    let hut = asset
        .buildings_mut()
        .iter_mut()
        .find(|building| building.id == "hut")
        .unwrap();
    hut.capabilities
        .push(authored_capability("mystery_capability"));
    let recipe_catalog = test_recipe_catalog();

    let error = ConstructionCatalog::from_asset_with_defaults(
        &asset,
        &test_resource_catalog(),
        &recipe_catalog,
    )
    .unwrap_err();

    assert_eq!(
        error,
        ConstructionCatalogLoadError::InvalidDefinition {
            id: "hut".into(),
            reason: "unknown building capability `mystery_capability`".into(),
        }
    );
}

#[test]
fn from_asset_rejects_missing_workstation_capability_payloads() {
    let mut asset = authored_asset_fixture();
    let campfire = asset
        .buildings_mut()
        .iter_mut()
        .find(|building| building.id == "campfire")
        .unwrap();
    campfire.capabilities = vec![authored_capability("workstation")];
    let recipe_catalog = test_recipe_catalog();

    let error = ConstructionCatalog::from_asset_with_defaults(
        &asset,
        &test_resource_catalog(),
        &recipe_catalog,
    )
    .unwrap_err();

    assert_eq!(
        error,
        ConstructionCatalogLoadError::InvalidDefinition {
            id: "campfire".into(),
            reason: "capability `workstation` requires a payload".into(),
        }
    );
}

#[test]
fn from_asset_defaults_workbench_slots_from_worker_slots() {
    let construction_catalog = test_construction_catalog();
    let campfire = construction_catalog
        .definition(&BuildingContentId::from("campfire"))
        .unwrap();

    assert_eq!(
        campfire
            .try_capability(&workstation_capability_id())
            .map(|workstation| workstation.cloned()),
        Ok(Some(WorkstationDefinition {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 6,
            output_buffer_capacity: 4,
            allowed_routes: vec![
                WorkstationRouteId::from("cooking"),
                WorkstationRouteId::from("grain_cooking"),
            ],
            station_stock_targets: vec![],
        }))
    );
}

#[test]
fn from_asset_accepts_explicit_workbench_slots() {
    let mut asset = authored_asset_fixture();
    let campfire = asset
        .buildings_mut()
        .iter_mut()
        .find(|building| building.id == "campfire")
        .unwrap();
    campfire.capabilities = vec![authored_workstation_capability_with_workbench_slots(
        &["cooking", "grain_cooking"],
        3,
    )];
    let recipe_catalog = test_recipe_catalog();
    let construction_catalog = ConstructionCatalog::from_asset_with_defaults(
        &asset,
        &test_resource_catalog(),
        &recipe_catalog,
    )
    .expect("explicit workbench slots should load");
    let campfire = construction_catalog
        .definition(&BuildingContentId::from("campfire"))
        .unwrap();

    assert_eq!(
        campfire
            .try_capability(&workstation_capability_id())
            .map(|workstation| workstation.cloned()),
        Ok(Some(WorkstationDefinition {
            worker_slots: 1,
            workbench_slots: 3,
            input_buffer_capacity: 6,
            output_buffer_capacity: 4,
            allowed_routes: vec![
                WorkstationRouteId::from("cooking"),
                WorkstationRouteId::from("grain_cooking"),
            ],
            station_stock_targets: vec![],
        }))
    );
}

#[test]
fn from_asset_accepts_station_stock_targets() {
    let mut asset = authored_asset_fixture();
    let campfire = asset
        .buildings_mut()
        .iter_mut()
        .find(|building| building.id == "campfire")
        .unwrap();
    campfire.capabilities = vec![authored_workstation_capability_with_station_stock_targets(
        &["cooking", "grain_cooking"],
        &[("raw_fish", 2), ("barley_grain", 1)],
    )];
    let construction_catalog = ConstructionCatalog::from_asset_with_defaults(
        &asset,
        &test_resource_catalog(),
        &test_recipe_catalog(),
    )
    .expect("station stock targets should load");
    let campfire = construction_catalog
        .definition(&BuildingContentId::from("campfire"))
        .unwrap();

    assert_eq!(
        campfire
            .try_capability(&workstation_capability_id())
            .map(|workstation| workstation.cloned()),
        Ok(Some(WorkstationDefinition {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 6,
            output_buffer_capacity: 4,
            allowed_routes: vec![
                WorkstationRouteId::from("cooking"),
                WorkstationRouteId::from("grain_cooking"),
            ],
            station_stock_targets: vec![
                WorkstationStationStockTarget {
                    resource: test_id("raw_fish"),
                    amount: 2,
                },
                WorkstationStationStockTarget {
                    resource: test_id("barley_grain"),
                    amount: 1,
                },
            ],
        }))
    );
}

#[test]
fn from_asset_rejects_enterable_capability_payloads() {
    let mut asset = authored_asset_fixture();
    let hut = asset
        .buildings_mut()
        .iter_mut()
        .find(|building| building.id == "hut")
        .unwrap();
    let enterable = hut
        .capabilities
        .iter_mut()
        .find(|capability| capability.id == "enterable")
        .expect("hut fixture should expose an enterable capability");
    *enterable = authored_capability_with_payload("enterable", "(unexpected: true)");
    let recipe_catalog = test_recipe_catalog();

    let error = ConstructionCatalog::from_asset_with_defaults(
        &asset,
        &test_resource_catalog(),
        &recipe_catalog,
    )
    .unwrap_err();

    assert_eq!(
        error,
        ConstructionCatalogLoadError::InvalidDefinition {
            id: "hut".into(),
            reason: "capability `enterable` does not accept a payload".into(),
        }
    );
}

#[test]
fn from_asset_rejects_zero_workbench_slots() {
    let mut asset = authored_asset_fixture();
    let campfire = asset
        .buildings_mut()
        .iter_mut()
        .find(|building| building.id == "campfire")
        .unwrap();
    campfire.capabilities = vec![authored_workstation_capability_with_workbench_slots(
        &["cooking", "grain_cooking"],
        0,
    )];
    let recipe_catalog = test_recipe_catalog();

    let error = ConstructionCatalog::from_asset_with_defaults(
        &asset,
        &test_resource_catalog(),
        &recipe_catalog,
    )
    .unwrap_err();

    assert_eq!(
        error,
        ConstructionCatalogLoadError::InvalidDefinition {
            id: "campfire".into(),
            reason: "workstation.workbench_slots must be greater than zero".into(),
        }
    );
}

#[test]
fn from_asset_rejects_zero_station_stock_target_amounts() {
    let mut asset = authored_asset_fixture();
    let campfire = asset
        .buildings_mut()
        .iter_mut()
        .find(|building| building.id == "campfire")
        .unwrap();
    campfire.capabilities = vec![authored_capability_with_payload(
        "workstation",
        "(worker_slots: 1, input_buffer_capacity: 6, output_buffer_capacity: 4, allowed_routes: [\"cooking\"], station_stock_targets: [(resource: \"raw_fish\", amount: 0)])",
    )];

    let error = ConstructionCatalog::from_asset_with_defaults(
        &asset,
        &test_resource_catalog(),
        &test_recipe_catalog(),
    )
    .unwrap_err();

    assert_eq!(
        error,
        ConstructionCatalogLoadError::InvalidDefinition {
            id: "campfire".into(),
            reason: "workstation.station_stock_targets[0].amount must be greater than zero".into(),
        }
    );
}

#[test]
fn from_asset_rejects_station_stock_targets_for_unsupported_resources() {
    let mut asset = authored_asset_fixture();
    let campfire = asset
        .buildings_mut()
        .iter_mut()
        .find(|building| building.id == "campfire")
        .unwrap();
    campfire.capabilities = vec![authored_workstation_capability_with_station_stock_targets(
        &["cooking"],
        &[("sticks", 1)],
    )];

    let error = ConstructionCatalog::from_asset_with_defaults(
        &asset,
        &test_resource_catalog(),
        &test_recipe_catalog(),
    )
    .unwrap_err();

    assert_eq!(
        error,
        ConstructionCatalogLoadError::InvalidDefinition {
            id: "campfire".into(),
            reason: "workstation.station_stock_targets.resource `sticks` is not supported by workstation routes".into(),
        }
    );
}

#[test]
fn from_asset_rejects_unknown_workstation_routes() {
    let mut asset = authored_asset_fixture();
    let campfire = asset
        .buildings_mut()
        .iter_mut()
        .find(|building| building.id == "campfire")
        .unwrap();
    campfire.capabilities = vec![authored_workstation_capability(&["tea_brewing"])];
    let recipe_catalog = test_recipe_catalog();

    let error = ConstructionCatalog::from_asset_with_defaults(
        &asset,
        &test_resource_catalog(),
        &recipe_catalog,
    )
    .unwrap_err();

    assert_eq!(
        error,
        ConstructionCatalogLoadError::InvalidDefinition {
            id: "campfire".into(),
            reason: "unknown workstation route `tea_brewing`".into(),
        }
    );
}
