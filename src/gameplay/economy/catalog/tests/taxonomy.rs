use super::*;

#[test]
fn validate_catalog_relationships_accepts_catalogs_without_vanilla_concepts() {
    let resource_catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
        resources: vec![resource_asset(
            "stone",
            "Stone",
            ResourceFamily::from_authored_key("material"),
        )],
    })
    .unwrap();
    let recipe_catalog = crate::gameplay::crafting::test_recipe_catalog();

    assert!(
        validate_catalog_relationships(&resource_catalog, &recipe_catalog).is_ok(),
        "generic catalog validation should not require vanilla resource concepts"
    );
}

#[test]
fn resource_catalog_accepts_custom_semantic_vocab_without_gameplay_taxonomy_policy() {
    let catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
        resources: vec![
            resource_asset(
                "wild_herbs",
                "Wild Herbs",
                ResourceFamily::from_authored_key("food"),
            )
            .with_semantics(&["ready_to_eat", "foraged"])
            .with_spoilage_hours(72),
        ],
    })
    .unwrap();
    let herbs = catalog.resolve("wild_herbs").unwrap();

    assert!(catalog.has_semantic(herbs, ResourceSemanticId::from_authored_key("ready_to_eat"),));
    assert!(catalog.has_semantic(herbs, ResourceSemanticId::from_authored_key("foraged"),));
}

#[test]
fn resource_catalog_accepts_non_stable_materials_and_tools_without_gameplay_policy() {
    let catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
        resources: vec![
            resource_asset(
                "wet_clay",
                "Wet Clay",
                ResourceFamily::from_authored_key("material"),
            )
            .with_spoilage_hours(24),
            resource_asset(
                "loaned_torch",
                "Loaned Torch",
                ResourceFamily::from_authored_key("tool"),
            )
            .with_spoilage_hours(12),
        ],
    })
    .unwrap();

    let wet_clay = catalog.resolve("wet_clay").unwrap();
    let loaned_torch = catalog.resolve("loaned_torch").unwrap();
    assert!(catalog.definition(wet_clay).is_perishable());
    assert!(catalog.definition(loaned_torch).is_perishable());
}

#[test]
fn gameplay_policy_enforces_required_resource_selectors() {
    let resource_catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
        resources: vec![resource_asset(
            "stone",
            "Stone",
            ResourceFamily::from_authored_key("material"),
        )],
    })
    .unwrap();
    let node_catalog =
        NodeCatalog::from_asset(NodeCatalogAsset { nodes: vec![] }, &resource_catalog).unwrap();

    assert!(
        crate::gameplay::catalog::EconomyPolicy::load_from_assets(&resource_catalog, &node_catalog)
            .is_err(),
        "economy policy loading should fail when required selectors cannot resolve"
    );
}

#[test]
fn custom_catalog_harness_reports_missing_custom_relationships_precisely() {
    let result = compile_custom_test_economy_catalogs(
        TestResourceCatalogAssetBuilder::new()
            .with_resource(resource_asset(
                "bog_clay",
                "Bog Clay",
                ResourceFamily::from_authored_key("material"),
            ))
            .build(),
        TestNodeCatalogAssetBuilder::new()
            .with_node(fixed_resource_node_asset(
                "clay_bank",
                "Clay Bank",
                "loose_pile",
                &["clay_source"],
                "missing_clay",
            ))
            .build(),
    );

    assert_eq!(
        result,
        Err(CatalogLoadError::InvalidDefinition {
            id: "clay_bank".into(),
            reason: "Unknown resource id: missing_clay".into(),
        })
    );
}

#[test]
fn install_gameplay_catalogs_returns_structured_error_for_missing_required_policy_selectors() {
    use crate::gameplay::catalog::{GameplayCatalogBootstrapError, install_gameplay_catalogs};

    let empty_catalog = ResourceCatalog::from_asset(ResourceCatalogAsset { resources: vec![] })
        .expect("empty catalog asset should build without validation errors");
    let empty_node_catalog =
        NodeCatalog::from_asset(NodeCatalogAsset { nodes: vec![] }, &empty_catalog)
            .expect("empty node catalog asset should build without validation errors");

    let mut world = World::new();
    world.insert_resource(empty_catalog);
    world.insert_resource(empty_node_catalog);

    let result = install_gameplay_catalogs(&mut world);

    assert!(
        matches!(result, Err(GameplayCatalogBootstrapError::EconomyPolicy(_))),
        "expected EconomyPolicy error for catalog missing required selectors, got: {:?}",
        result
    );
}

#[test]
fn compile_policy_resolves_semantic_groups_to_typed_ids() {
    let resource_catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
        resources: vec![
            resource_asset(
                "berries",
                "Berries",
                ResourceFamily::from_authored_key("food"),
            )
            .with_semantics(&["fresh_edible", "renewable_food"])
            .with_spoilage_hours(24),
        ],
    })
    .unwrap();
    let berries = resource_catalog.resolve("berries").unwrap();

    let policy = compile_policy(&ResourceTaxonomyPolicyAsset {
        semantic_groups: vec![ResourceTaxonomySemanticGroupAsset {
            id: "direct_consumability".to_string(),
            semantics: vec!["fresh_edible".to_string()],
        }],
        exclusive_semantic_groups: vec![],
        required_group_combinations: vec![],
    })
    .unwrap();

    let group_id = ResourceSemanticGroupId::from_authored_key("direct_consumability");
    assert!(policy.semantic_group(group_id).is_some());
    assert!(policy.group_matches_resource(group_id, &resource_catalog, berries));
}

#[test]
fn compile_policy_rejects_unknown_required_semantic_groups() {
    let result = compile_policy(&ResourceTaxonomyPolicyAsset {
        semantic_groups: vec![ResourceTaxonomySemanticGroupAsset {
            id: "food_source_role".to_string(),
            semantics: vec!["fresh_edible".to_string()],
        }],
        exclusive_semantic_groups: vec![],
        required_group_combinations: vec![ResourceTaxonomyRequirementAsset {
            when_group: "food_source_role".to_string(),
            require_any_of_groups: vec!["direct_consumability".to_string()],
        }],
    });

    assert_eq!(
        result,
        Err(CatalogLoadError::InvalidDefinition {
            id: "direct_consumability".into(),
            reason: "unknown taxonomy semantic group".into(),
        })
    );
}

#[test]
fn compile_policy_matches_last_resort_edible_in_direct_consumability_group() {
    let resource_catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
        resources: vec![
            resource_asset(
                "emergency_barley",
                "Emergency Barley",
                ResourceFamily::from_authored_key("food"),
            )
            .with_semantics(&["last_resort_edible"])
            .with_spoilage_hours(240),
        ],
    })
    .unwrap();
    let emergency_barley = resource_catalog.resolve("emergency_barley").unwrap();

    let policy = compile_policy(&ResourceTaxonomyPolicyAsset {
        semantic_groups: vec![ResourceTaxonomySemanticGroupAsset {
            id: "direct_consumability".to_string(),
            semantics: vec!["fresh_edible".to_string(), "last_resort_edible".to_string()],
        }],
        exclusive_semantic_groups: vec![],
        required_group_combinations: vec![],
    })
    .unwrap();

    let group_id = ResourceSemanticGroupId::from_authored_key("direct_consumability");
    assert!(policy.group_matches_resource(group_id, &resource_catalog, emergency_barley));
}

#[test]
fn policy_rejects_resources_with_multiple_consumption_preference_semantics() {
    let resource_catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
        resources: vec![
            resource_asset(
                "mixed_food",
                "Mixed Food",
                ResourceFamily::from_authored_key("food"),
            )
            .with_semantics(&["fresh_edible", "last_resort_edible", "renewable_food"])
            .with_spoilage_hours(24),
        ],
    })
    .unwrap();
    let node_catalog = NodeCatalog::from_asset(
        TestNodeCatalogAssetBuilder::new().build(),
        &resource_catalog,
    )
    .unwrap();

    assert_eq!(
        crate::gameplay::catalog::EconomyPolicy::from_asset(
            crate::gameplay::catalog::economy_policy::EconomyPolicyAsset {
                required_resource_selectors: vec![],
                resource_selectors: vec![],
                production_support_activities: vec![],
                node_presentation_families: vec![],
                spoilage_loss_categories: vec![],
                food_consumption:
                    crate::gameplay::catalog::economy_policy::FoodConsumptionPolicyAsset::default(),
                resource_taxonomy: ResourceTaxonomyPolicyAsset {
                    semantic_groups: vec![
                        ResourceTaxonomySemanticGroupAsset {
                            id: String::from("consumption_preference"),
                            semantics: vec![
                                String::from("fresh_edible"),
                                String::from("last_resort_edible"),
                            ],
                        },
                        ResourceTaxonomySemanticGroupAsset {
                            id: String::from("direct_consumability"),
                            semantics: vec![
                                String::from("fresh_edible"),
                                String::from("last_resort_edible"),
                            ],
                        },
                        ResourceTaxonomySemanticGroupAsset {
                            id: String::from("food_source_role"),
                            semantics: vec![String::from("renewable_food")],
                        },
                        ResourceTaxonomySemanticGroupAsset {
                            id: String::from("recipe_input_role"),
                            semantics: vec![String::from("raw_ingredient")],
                        },
                        ResourceTaxonomySemanticGroupAsset {
                            id: String::from("storage_stability"),
                            semantics: vec![String::from("preserved_edible")],
                        },
                        ResourceTaxonomySemanticGroupAsset {
                            id: String::from("convertible_food_potential"),
                            semantics: vec![String::from("raw_ingredient")],
                        },
                        ResourceTaxonomySemanticGroupAsset {
                            id: String::from("material_source"),
                            semantics: vec![String::from("harvest_material")],
                        },
                    ],
                    exclusive_semantic_groups: vec![String::from("consumption_preference")],
                    required_group_combinations: vec![ResourceTaxonomyRequirementAsset {
                        when_group: String::from("food_source_role"),
                        require_any_of_groups: vec![String::from("direct_consumability")],
                    }],
                },
            },
            &resource_catalog,
            &node_catalog,
        ),
        Err(CatalogLoadError::InvalidDefinition {
            id: "mixed_food".into(),
            reason: "semantic group `consumption_preference` allows at most one tag per resource"
                .into(),
        })
    );
}

#[test]
fn policy_accepts_resources_with_multiple_nonexclusive_food_axes() {
    let resource_catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
        resources: vec![
            resource_asset(
                "forager_kit",
                "Forager Kit",
                ResourceFamily::from_authored_key("food"),
            )
            .with_semantics(&["raw_ingredient", "preserved_edible", "renewable_food"])
            .with_spoilage_hours(240),
        ],
    })
    .unwrap();
    let node_catalog = NodeCatalog::from_asset(
        TestNodeCatalogAssetBuilder::new().build(),
        &resource_catalog,
    )
    .unwrap();

    assert!(
        crate::gameplay::catalog::EconomyPolicy::from_asset(
            crate::gameplay::catalog::economy_policy::EconomyPolicyAsset {
                required_resource_selectors: vec![],
                resource_selectors: vec![],
                production_support_activities: vec![],
                node_presentation_families: vec![],
                spoilage_loss_categories: vec![],
                food_consumption:
                    crate::gameplay::catalog::economy_policy::FoodConsumptionPolicyAsset::default(),
                resource_taxonomy: ResourceTaxonomyPolicyAsset {
                    semantic_groups: vec![
                        ResourceTaxonomySemanticGroupAsset {
                            id: String::from("consumption_preference"),
                            semantics: vec![
                                String::from("fresh_edible"),
                                String::from("preserved_edible"),
                                String::from("last_resort_edible"),
                            ],
                        },
                        ResourceTaxonomySemanticGroupAsset {
                            id: String::from("direct_consumability"),
                            semantics: vec![
                                String::from("fresh_edible"),
                                String::from("preserved_edible"),
                                String::from("last_resort_edible"),
                            ],
                        },
                        ResourceTaxonomySemanticGroupAsset {
                            id: String::from("food_source_role"),
                            semantics: vec![String::from("renewable_food")],
                        },
                        ResourceTaxonomySemanticGroupAsset {
                            id: String::from("recipe_input_role"),
                            semantics: vec![String::from("raw_ingredient")],
                        },
                        ResourceTaxonomySemanticGroupAsset {
                            id: String::from("storage_stability"),
                            semantics: vec![String::from("preserved_edible")],
                        },
                        ResourceTaxonomySemanticGroupAsset {
                            id: String::from("convertible_food_potential"),
                            semantics: vec![String::from("raw_ingredient")],
                        },
                        ResourceTaxonomySemanticGroupAsset {
                            id: String::from("material_source"),
                            semantics: vec![String::from("harvest_material")],
                        },
                    ],
                    exclusive_semantic_groups: vec![String::from("consumption_preference")],
                    required_group_combinations: vec![ResourceTaxonomyRequirementAsset {
                        when_group: String::from("food_source_role"),
                        require_any_of_groups: vec![
                            String::from("direct_consumability"),
                            String::from("convertible_food_potential"),
                        ],
                    }],
                },
            },
            &resource_catalog,
            &node_catalog,
        )
        .is_ok()
    );
}
