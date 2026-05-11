use super::*;

#[test]
fn resource_catalog_rejects_duplicate_ids() {
    let asset = ResourceCatalogAsset {
        resources: vec![
            resource_asset(
                "berries",
                "Berries",
                ResourceFamily::from_authored_key("food"),
            ),
            resource_asset(
                "berries",
                "Also Berries",
                ResourceFamily::from_authored_key("food"),
            ),
        ],
    };

    assert_eq!(
        ResourceCatalog::from_asset(asset),
        Err(CatalogLoadError::DuplicateId {
            id: "berries".into()
        })
    );
}

#[test]
fn catalog_accepts_multiple_resources_for_same_concept() {
    let asset = ResourceCatalogAsset {
        resources: vec![
            resource_asset(
                "berries",
                "Berries",
                ResourceFamily::from_authored_key("food"),
            )
            .with_concepts(&["fresh_harvest_food"]),
            resource_asset(
                "apples",
                "Apples",
                ResourceFamily::from_authored_key("food"),
            )
            .with_concepts(&["fresh_harvest_food"]),
        ],
    };

    let catalog = ResourceCatalog::from_asset(asset)
        .expect("multiple resources sharing the same concept should be valid (multi-provider)");
    let berries = catalog.resolve("berries").unwrap();
    let apples = catalog.resolve("apples").unwrap();
    let concept = test_resource_concept("fresh_harvest_food");

    assert_eq!(
        catalog.resources_for_concept(concept).collect::<Vec<_>>(),
        vec![berries, apples],
    );
    assert_eq!(
        catalog.unique_resource_for_concept(concept),
        Err(
            "resource concept `fresh_harvest_food` has 2 providers; use resources_for_concept for multi-provider lookups"
                .into()
        )
    );
}

#[test]
fn catalog_rejects_resource_concept_id_collision_between_different_keys() {
    let asset = ResourceCatalogAsset {
        resources: vec![
            resource_asset(
                "berries",
                "Berries",
                ResourceFamily::from_authored_key("food"),
            )
            .with_concepts(&["fresh_harvest_food", "fresh_harvest_food"]),
        ],
    };

    assert_eq!(
        ResourceCatalog::from_asset(asset),
        Err(CatalogLoadError::InvalidDefinition {
            id: String::from("berries").into_boxed_str(),
            reason: "resource concept `fresh_harvest_food` is listed more than once".into(),
        })
    );
}

#[test]
fn catalog_accepts_multiple_tools_for_same_support_activity() {
    let production_support =
        |recipe_id: &str, posture: ProductionSupportPosture, progress_label: &str| {
            ResourceUiPresentation {
                icon: None,
                production_support: Some(ResourceProductionSupport {
                    recipe_id: recipe_id.to_string(),
                    required_building_id: Some(String::from("crafters_hut")),
                    posture: Some(posture),
                    progress_label: progress_label.to_string(),
                }),
                ..default()
            }
        };
    let asset = ResourceCatalogAsset {
        resources: vec![
            resource_asset(
                "wooden_harpoon",
                "Wooden Harpoon",
                ResourceFamily::from_authored_key("tool"),
            )
            .with_ui(production_support(
                "craft_wooden_harpoon",
                ProductionSupportPosture {
                    activity_key: String::from("fishing"),
                    activity: test_support_activity("fishing"),
                    output_ready_text: String::from("fishing boost ready"),
                    portable_ready_text: String::from("handcraft to boost fishing"),
                    workstation_ready_text: String::from("craft to boost fishing"),
                    workstation_inactive_text: None,
                },
                "harpoon",
            )),
            resource_asset(
                "fishing_net",
                "Fishing Net",
                ResourceFamily::from_authored_key("tool"),
            )
            .with_ui(production_support(
                "craft_fishing_net",
                ProductionSupportPosture {
                    activity_key: String::from("fishing"),
                    activity: test_support_activity("fishing"),
                    output_ready_text: String::from("fishing ready"),
                    portable_ready_text: String::from("handcraft to boost fishing"),
                    workstation_ready_text: String::from("craft to boost fishing"),
                    workstation_inactive_text: None,
                },
                "net",
            )),
        ],
    };

    let catalog = ResourceCatalog::from_asset(asset).expect(
        "multiple tools sharing the same support activity should be valid (multi-provider)",
    );
    let harpoon = catalog.resolve("wooden_harpoon").unwrap();
    let net = catalog.resolve("fishing_net").unwrap();
    let activity = test_support_activity("fishing");

    assert_eq!(
        catalog.tools_for_activity(activity).collect::<Vec<_>>(),
        vec![harpoon, net],
    );
    assert_eq!(
        catalog.unique_support_tool_for_activity(activity),
        Err(
            "production support activity `fishing` has 2 tool providers; use tools_for_activity for multi-provider lookups"
                .into()
        )
    );
    assert_eq!(catalog.support_activity_key(activity), Some("fishing"));
    assert_eq!(catalog.resolve_support_activity("fishing"), Ok(activity));
    assert_eq!(
        catalog.resolve_support_activity("unknown"),
        Err("Unknown production support activity: unknown".into())
    );
}

#[test]
fn catalog_resolves_unique_authored_support_tools() {
    let catalog = test_resource_catalog();
    let wooden_harpoon = catalog.resolve("wooden_harpoon").unwrap();

    assert_eq!(
        catalog
            .tools_for_activity(test_support_activity("fishing"))
            .collect::<Vec<_>>(),
        vec![wooden_harpoon]
    );
    assert_eq!(
        catalog.unique_support_tool_for_activity(test_support_activity("fishing")),
        Ok(Some(wooden_harpoon))
    );
}
