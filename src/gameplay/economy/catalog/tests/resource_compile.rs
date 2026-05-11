use super::*;
use crate::gameplay::catalog::test_resource_taxonomy_query_service;

#[test]
fn resource_catalog_loads_expected_metadata_from_assets() {
    let catalog = ResourceCatalog::load_from_assets().unwrap();

    let berries_id = catalog.resolve("berries").unwrap();
    let berries = catalog.definition(berries_id);
    assert_eq!(berries.label, "Berries");
    assert_eq!(berries.family, ResourceFamily::from_authored_key("food"));
    assert!(berries.has_semantic(ResourceSemanticId::from_authored_key("fresh_edible")));
    assert!(berries.has_semantic(ResourceSemanticId::from_authored_key("renewable_food")));
    assert!(berries.is_perishable());
    assert!(berries.compact_label.is_none());
    assert_eq!(berries.ui.source_mix_order, Some(0));
    assert_eq!(berries.ui.icon, None);
    assert_eq!(
        berries.presentation.loose_pile_visual,
        Some(loose_pile_visuals::FOOD)
    );
    assert_eq!(catalog.key(berries_id), "berries");

    let apples_id = catalog.resolve("apples").unwrap();
    let apples = catalog.definition(apples_id);
    assert_eq!(apples.label, "Apples");
    assert_eq!(apples.family, ResourceFamily::from_authored_key("food"));
    assert!(apples.has_semantic(ResourceSemanticId::from_authored_key("fresh_edible")));
    assert!(apples.has_semantic(ResourceSemanticId::from_authored_key("renewable_food")));
    assert!(apples.is_perishable());
    assert_eq!(apples.ui.source_mix_order, Some(1));
    assert_eq!(apples.ui.icon, None);
    assert_eq!(
        apples.presentation.loose_pile_visual,
        Some(loose_pile_visuals::FOOD)
    );
    assert_eq!(catalog.key(apples_id), "apples");

    let cooked_fish_id = catalog.resolve("cooked_fish").unwrap();
    let raw_fish_id = catalog.resolve("raw_fish").unwrap();
    let raw_meat_id = catalog.resolve("raw_meat").unwrap();
    let cooked_fish = catalog.definition(cooked_fish_id);
    let harpoon_id = catalog.resolve("wooden_harpoon").unwrap();
    let wooden_harpoon = catalog.definition(harpoon_id);
    assert_eq!(wooden_harpoon.label, "Wooden Harpoon");
    assert_eq!(wooden_harpoon.compact_label(), "Harpoon");
    assert_eq!(wooden_harpoon.summary_label(), "Harpoons");
    assert_eq!(
        wooden_harpoon.family,
        ResourceFamily::from_authored_key("tool")
    );
    assert_eq!(wooden_harpoon.ui.stock_summary_order, Some(5));
    assert_eq!(wooden_harpoon.ui.icon, None);
    assert_eq!(
        wooden_harpoon.ui.target,
        Some(ResourceTargetUiPresentation {
            order: 5,
            adjustment_step: 1,
            default_amount: 2,
        })
    );
    assert_eq!(
        wooden_harpoon.ui.production_support,
        Some(ResourceProductionSupport {
            recipe_id: String::from("craft_wooden_harpoon"),
            required_building_id: Some(String::from("crafters_hut")),
            posture: Some(ProductionSupportPosture {
                activity_key: String::from("fishing"),
                activity: test_support_activity("fishing"),
                output_ready_text: String::from("fishing boost ready"),
                portable_ready_text: String::from("handcraft to boost fishing"),
                workstation_ready_text: String::from("craft to boost fishing"),
                workstation_inactive_text: None,
            }),
            progress_label: String::from("harpoon"),
        })
    );
    assert!(!wooden_harpoon.has_semantic(ResourceSemanticId::from_authored_key("raw_ingredient")));
    assert!(!wooden_harpoon.has_semantic(ResourceSemanticId::from_authored_key("fresh_edible")));
    assert!(
        !wooden_harpoon.has_semantic(ResourceSemanticId::from_authored_key("preserved_edible"))
    );

    assert_eq!(cooked_fish.label, "Cooked Fish");
    assert_eq!(cooked_fish.ui.icon, None);
    assert_eq!(cooked_fish.ui.stock_summary_order, Some(2));
    assert!(cooked_fish.has_semantic(ResourceSemanticId::from_authored_key("fresh_edible")));

    let barley_grain_id = catalog.resolve("barley_grain").unwrap();
    let barley_grain = catalog.definition(barley_grain_id);
    assert_eq!(barley_grain.label, "Barley Grain");
    assert_eq!(barley_grain.compact_label(), "Grain");
    assert_eq!(barley_grain.summary_label(), "Barley Grain");
    assert_eq!(
        barley_grain.family,
        ResourceFamily::from_authored_key("food")
    );
    assert!(barley_grain.has_semantic(ResourceSemanticId::from_authored_key("raw_ingredient")));
    assert!(!barley_grain.has_semantic(ResourceSemanticId::from_authored_key("fresh_edible")));
    assert!(!barley_grain.has_semantic(ResourceSemanticId::from_authored_key("preserved_edible")));
    assert!(
        !barley_grain.has_semantic(ResourceSemanticId::from_authored_key("last_resort_edible"))
    );
    assert!(!barley_grain.has_semantic(ResourceSemanticId::from_authored_key("renewable_food")));
    assert!(barley_grain.is_perishable());
    assert_eq!(
        barley_grain.initial_spoilage_duration(),
        Some(crate::gameplay::world::GameTimeDuration::from_hours(1440))
    );
    assert_eq!(barley_grain.ui.stock_summary_order, Some(2));
    assert_eq!(barley_grain.ui.source_mix_order, Some(6));
    assert_eq!(barley_grain.ui.icon, None);
    assert_eq!(
        barley_grain.ui.target,
        Some(ResourceTargetUiPresentation {
            order: 4,
            adjustment_step: 4,
            default_amount: 0,
        })
    );
    assert_eq!(
        barley_grain.ui.production_support,
        Some(ResourceProductionSupport {
            recipe_id: String::from("thresh_barley_sheaves"),
            required_building_id: None,
            posture: Some(ProductionSupportPosture {
                activity_key: String::from("grain_preparation"),
                activity: test_support_activity("grain_preparation"),
                output_ready_text: String::from("grain ready"),
                portable_ready_text: String::from("thresh sheaves into grain"),
                workstation_ready_text: String::from("thresh sheaves into grain"),
                workstation_inactive_text: Some(String::from("thresh sheaves into grain")),
            }),
            progress_label: String::from("threshing"),
        })
    );
    assert_eq!(
        barley_grain.presentation.loose_pile_visual,
        Some(loose_pile_visuals::FOOD)
    );

    let barley_porridge_id = catalog.resolve("barley_porridge").unwrap();
    let barley_porridge = catalog.definition(barley_porridge_id);
    assert_eq!(barley_porridge.label, "Barley Porridge");
    assert_eq!(barley_porridge.compact_label(), "Porridge");
    assert_eq!(barley_porridge.summary_label(), "Barley Porridge");
    assert_eq!(barley_porridge.ui.stock_summary_order, Some(3));
    assert_eq!(
        barley_porridge.ui.production_support,
        Some(ResourceProductionSupport {
            recipe_id: String::from("cook_barley_porridge"),
            required_building_id: Some(String::from("campfire")),
            posture: Some(ProductionSupportPosture {
                activity_key: String::from("grain_preparation"),
                activity: test_support_activity("grain_preparation"),
                output_ready_text: String::from("porridge ready"),
                portable_ready_text: String::from("cook grain into porridge"),
                workstation_ready_text: String::from("cook grain into porridge"),
                workstation_inactive_text: Some(String::from("cook grain into porridge")),
            }),
            progress_label: String::from("porridge"),
        })
    );

    let sticks_id = catalog.resolve("sticks").unwrap();
    let sticks = catalog.definition(sticks_id);
    assert_eq!(sticks.label, "Sticks");
    assert_eq!(sticks.family, ResourceFamily::from_authored_key("material"));
    assert!(sticks.has_semantic(ResourceSemanticId::from_authored_key("harvest_material")));
    assert!(!sticks.is_perishable());
    assert_eq!(sticks.ui.stock_summary_order, Some(0));
    assert_eq!(sticks.ui.source_mix_order, Some(4));
    assert_eq!(sticks.ui.icon, None);
    assert_eq!(
        sticks.presentation.loose_pile_visual,
        Some(loose_pile_visuals::MATERIAL)
    );

    let barley_id = catalog.resolve("barley_sheaf").unwrap();
    let barley = catalog.definition(barley_id);
    assert_eq!(barley.label, "Barley Sheaf");
    assert_eq!(barley.compact_label(), "Sheaf");
    assert_eq!(barley.summary_label(), "Barley Sheaf");
    assert_eq!(barley.family, ResourceFamily::from_authored_key("food"));
    assert!(barley.has_semantic(ResourceSemanticId::from_authored_key("last_resort_edible")));
    assert!(barley.has_semantic(ResourceSemanticId::from_authored_key("renewable_food")));
    assert!(barley.is_perishable());
    assert_eq!(
        barley.initial_spoilage_duration(),
        Some(crate::gameplay::world::GameTimeDuration::from_hours(1440))
    );
    assert_eq!(barley.ui.stock_summary_order, None);
    assert_eq!(barley.ui.source_mix_order, Some(7));
    assert_eq!(barley.ui.icon, None);
    assert_eq!(
        barley.ui.target,
        Some(ResourceTargetUiPresentation {
            order: 3,
            adjustment_step: 4,
            default_amount: 4,
        })
    );
    assert_eq!(
        barley.presentation.loose_pile_visual,
        Some(loose_pile_visuals::MATERIAL)
    );

    let stone_id = catalog.resolve("stone").unwrap();
    assert_eq!(catalog.definition(stone_id).ui.icon, None);
    assert_eq!(
        catalog.definition(stone_id).presentation.loose_pile_visual,
        Some(loose_pile_visuals::STONE)
    );

    let stone_axe_id = catalog.resolve("stone_axe").unwrap();
    let stone_axe = catalog.definition(stone_axe_id);
    assert_eq!(stone_axe.label, "Stone Axe");
    assert_eq!(stone_axe.compact_label(), "Axe");
    assert_eq!(stone_axe.summary_label(), "Axes");
    assert_eq!(stone_axe.family, ResourceFamily::from_authored_key("tool"));
    assert_eq!(
        stone_axe.ui.production_support,
        Some(ResourceProductionSupport {
            recipe_id: String::from("craft_stone_axe"),
            required_building_id: Some(String::from("crafters_hut")),
            posture: Some(ProductionSupportPosture {
                activity_key: String::from("woodcutting"),
                activity: test_support_activity("woodcutting"),
                output_ready_text: String::from("live-tree chopping ready"),
                portable_ready_text: String::from("handcraft to unlock live-tree chopping"),
                workstation_ready_text: String::from("craft to unlock live-tree chopping"),
                workstation_inactive_text: None,
            }),
            progress_label: String::from("axe"),
        })
    );

    let primitive_spud_id = catalog.resolve("primitive_spud").unwrap();
    let primitive_spud = catalog.definition(primitive_spud_id);
    assert_eq!(primitive_spud.label, "Primitive Spud");
    assert_eq!(primitive_spud.compact_label(), "Spud");
    assert_eq!(primitive_spud.summary_label(), "Spuds");
    assert_eq!(
        primitive_spud.family,
        ResourceFamily::from_authored_key("tool")
    );
    assert_eq!(primitive_spud.ui.icon, None);
    assert_eq!(
        primitive_spud.ui.target,
        Some(ResourceTargetUiPresentation {
            order: 9,
            adjustment_step: 1,
            default_amount: 0,
        })
    );
    assert_eq!(
        primitive_spud.ui.production_support,
        Some(ResourceProductionSupport {
            recipe_id: String::from("craft_primitive_spud"),
            required_building_id: Some(String::from("crafters_hut")),
            posture: None,
            progress_label: String::from("spud"),
        })
    );

    let wood_logs_id = catalog.resolve("wood_logs").unwrap();
    assert_eq!(
        catalog
            .definition(wood_logs_id)
            .presentation
            .loose_pile_visual,
        Some(loose_pile_visuals::WOOD_LOGS)
    );

    let presentation_catalog = ResourcePresentationCatalog::from_resource_catalog(&catalog);
    assert_eq!(
        presentation_catalog
            .source_mix_resources()
            .collect::<Vec<_>>(),
        vec![
            berries_id,
            apples_id,
            raw_fish_id,
            raw_meat_id,
            sticks_id,
            stone_id,
            barley_grain_id,
            barley_id,
        ]
    );
    assert_eq!(
        presentation_catalog
            .stock_summary_resources()
            .collect::<Vec<_>>(),
        vec![
            sticks_id,
            stone_id,
            cooked_fish_id,
            barley_grain_id,
            catalog.resolve("barley_porridge").unwrap(),
            catalog.resolve("dried_fish").unwrap(),
            harpoon_id,
        ]
    );

    assert!(catalog.resolve("berries").is_ok());
    assert_eq!(
        catalog.resolve("unknown"),
        Err("Unknown resource id: unknown".into())
    );
}

#[test]
fn resource_catalog_loads_defaulted_and_authored_consumption_profiles() {
    let catalog = ResourceCatalog::load_from_assets().unwrap();

    assert_eq!(
        catalog.consumption_profile(catalog.resolve("berries").unwrap()),
        Some(ResourceConsumptionProfile::new(
            ResourceConsumptionProfile::DEFAULT_HUNGER_RELIEF,
            ResourceConsumptionProfile::DEFAULT_MEAL_VALUE,
            crate::gameplay::world::GameTimeDuration::from_hours(0),
            FoodPreferenceTier::Fresh,
        ))
    );
    assert_eq!(
        catalog.consumption_profile(catalog.resolve("apples").unwrap()),
        Some(ResourceConsumptionProfile::new(
            ResourceConsumptionProfile::DEFAULT_HUNGER_RELIEF,
            ResourceConsumptionProfile::DEFAULT_MEAL_VALUE,
            crate::gameplay::world::GameTimeDuration::from_hours(0),
            FoodPreferenceTier::Fresh,
        ))
    );
    assert_eq!(
        catalog.consumption_profile(catalog.resolve("cooked_fish").unwrap()),
        Some(ResourceConsumptionProfile::new(
            ResourceConsumptionProfile::DEFAULT_HUNGER_RELIEF,
            ResourceConsumptionProfile::DEFAULT_MEAL_VALUE,
            crate::gameplay::world::GameTimeDuration::from_hours(0),
            FoodPreferenceTier::Fresh,
        ))
    );
    assert_eq!(
        catalog.consumption_profile(catalog.resolve("cooked_meat").unwrap()),
        Some(ResourceConsumptionProfile::new(
            ResourceConsumptionProfile::DEFAULT_HUNGER_RELIEF,
            ResourceConsumptionProfile::DEFAULT_MEAL_VALUE,
            crate::gameplay::world::GameTimeDuration::from_hours(0),
            FoodPreferenceTier::Fresh,
        ))
    );
    assert_eq!(
        catalog.consumption_profile(catalog.resolve("barley_porridge").unwrap()),
        Some(ResourceConsumptionProfile::new(
            ResourceConsumptionProfile::DEFAULT_HUNGER_RELIEF,
            ResourceConsumptionProfile::DEFAULT_MEAL_VALUE,
            crate::gameplay::world::GameTimeDuration::from_hours(0),
            FoodPreferenceTier::Fresh,
        ))
    );
    assert_eq!(
        catalog.consumption_profile(catalog.resolve("dried_fish").unwrap()),
        Some(ResourceConsumptionProfile::new(
            ResourceConsumptionProfile::DEFAULT_HUNGER_RELIEF,
            ResourceConsumptionProfile::DEFAULT_MEAL_VALUE,
            crate::gameplay::world::GameTimeDuration::from_hours(0),
            FoodPreferenceTier::Preserved,
        ))
    );
    assert_eq!(
        catalog.consumption_profile(catalog.resolve("dried_meat").unwrap()),
        Some(ResourceConsumptionProfile::new(
            ResourceConsumptionProfile::DEFAULT_HUNGER_RELIEF,
            ResourceConsumptionProfile::DEFAULT_MEAL_VALUE,
            crate::gameplay::world::GameTimeDuration::from_hours(0),
            FoodPreferenceTier::Preserved,
        ))
    );
    assert_eq!(
        catalog.consumption_profile(catalog.resolve("barley_sheaf").unwrap()),
        Some(ResourceConsumptionProfile::new(
            ResourceConsumptionProfile::DEFAULT_HUNGER_RELIEF,
            5,
            crate::gameplay::world::GameTimeDuration::from_hours_f32(2.5),
            FoodPreferenceTier::LastResort,
        ))
    );
    assert_eq!(
        catalog.consumption_profile(catalog.resolve("barley_grain").unwrap()),
        None
    );
    assert_eq!(
        catalog.consumption_profile(catalog.resolve("raw_fish").unwrap()),
        None
    );
    assert_eq!(
        catalog.consumption_profile(catalog.resolve("stone").unwrap()),
        None
    );
}

#[test]
fn authored_food_security_semantics_separate_stable_stores_from_convertible_inputs() {
    let catalog = ResourceCatalog::load_from_assets().unwrap();
    let taxonomy = test_resource_taxonomy_query_service();

    assert!(taxonomy.is_stable_food(&catalog, catalog.resolve("dried_fish").unwrap()));
    assert!(
        !taxonomy.has_convertible_food_potential(&catalog, catalog.resolve("dried_fish").unwrap())
    );

    assert!(!taxonomy.is_stable_food(&catalog, catalog.resolve("barley_porridge").unwrap()));
    assert!(
        !taxonomy
            .has_convertible_food_potential(&catalog, catalog.resolve("barley_porridge").unwrap())
    );

    assert!(!taxonomy.is_stable_food(&catalog, catalog.resolve("barley_grain").unwrap()));
    assert!(
        taxonomy.has_convertible_food_potential(&catalog, catalog.resolve("barley_grain").unwrap())
    );

    assert!(!taxonomy.is_stable_food(&catalog, catalog.resolve("barley_sheaf").unwrap()));
    assert!(
        !taxonomy
            .has_convertible_food_potential(&catalog, catalog.resolve("barley_sheaf").unwrap())
    );

    assert!(!taxonomy.is_stable_food(&catalog, catalog.resolve("raw_fish").unwrap()));
    assert!(
        taxonomy.has_convertible_food_potential(&catalog, catalog.resolve("raw_fish").unwrap())
    );

    assert!(!taxonomy.is_stable_food(&catalog, catalog.resolve("sticks").unwrap()));
    assert!(!taxonomy.has_convertible_food_potential(&catalog, catalog.resolve("sticks").unwrap()));
}

#[test]
fn resource_catalog_rejects_consumption_metadata_for_non_consumable_resources() {
    let error = ResourceCatalog::from_asset(ResourceCatalogAsset {
        resources: vec![
            resource_asset(
                "stone",
                "Stone",
                ResourceFamily::from_authored_key("material"),
            )
            .with_consumption(ResourceConsumptionProfile::new(
                10.0,
                ResourceConsumptionProfile::DEFAULT_MEAL_VALUE,
                crate::gameplay::world::GameTimeDuration::from_hours(1),
                FoodPreferenceTier::Fresh,
            )),
        ],
    })
    .expect_err("non-consumable resources should not accept consumption profiles");

    assert!(
        error
            .to_string()
            .contains("authors consumption metadata but is not a consumable food")
    );
}

#[test]
fn catalog_ui_metadata_drives_surface_queries_and_target_step_fallbacks() {
    let catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
        resources: vec![
            resource_asset(
                "stone",
                "Stone",
                ResourceFamily::from_authored_key("material"),
            )
            .with_ui(ResourceUiPresentation {
                icon: None,
                stock_summary_order: Some(1),
                source_mix_order: Some(1),
                target: Some(ResourceTargetUiPresentation {
                    order: 1,
                    adjustment_step: 4,
                    default_amount: 0,
                }),
                production_support: None,
            }),
            resource_asset(
                "clay",
                "Clay",
                ResourceFamily::from_authored_key("material"),
            )
            .with_ui(ResourceUiPresentation {
                icon: None,
                stock_summary_order: Some(0),
                source_mix_order: None,
                target: Some(ResourceTargetUiPresentation {
                    order: 0,
                    adjustment_step: 2,
                    default_amount: 0,
                }),
                production_support: None,
            }),
            resource_asset(
                "reed",
                "Reed",
                ResourceFamily::from_authored_key("material"),
            ),
            resource_asset("knife", "Knife", ResourceFamily::from_authored_key("tool")).with_ui(
                ResourceUiPresentation {
                    icon: None,
                    stock_summary_order: None,
                    source_mix_order: None,
                    target: Some(ResourceTargetUiPresentation {
                        order: 2,
                        adjustment_step: 1,
                        default_amount: 0,
                    }),
                    production_support: None,
                },
            ),
            resource_asset(
                "basket",
                "Basket",
                ResourceFamily::from_authored_key("tool"),
            )
            .with_ui(ResourceUiPresentation {
                icon: None,
                stock_summary_order: None,
                source_mix_order: None,
                target: Some(ResourceTargetUiPresentation {
                    order: 3,
                    adjustment_step: 4,
                    default_amount: 0,
                }),
                production_support: None,
            }),
        ],
    })
    .unwrap();

    let clay = catalog.resolve("clay").unwrap();
    let stone = catalog.resolve("stone").unwrap();
    let reed = catalog.resolve("reed").unwrap();
    let knife = catalog.resolve("knife").unwrap();
    let basket = catalog.resolve("basket").unwrap();
    let presentation_catalog = ResourcePresentationCatalog::from_resource_catalog(&catalog);

    assert_eq!(
        presentation_catalog
            .stock_summary_resources()
            .collect::<Vec<_>>(),
        vec![clay, stone]
    );
    assert_eq!(
        presentation_catalog
            .source_mix_resources()
            .collect::<Vec<_>>(),
        vec![stone]
    );
    assert_eq!(
        presentation_catalog.target_resources().collect::<Vec<_>>(),
        vec![clay, stone, knife, basket]
    );
    assert_eq!(catalog.target_adjustment_step(clay), 2);
    assert_eq!(catalog.target_adjustment_step(knife), 1);
    assert_eq!(catalog.target_adjustment_step(reed), 4);
}

#[test]
fn catalog_resolves_authored_resource_concepts() {
    let catalog = test_resource_catalog();
    let berries = catalog.resolve("berries").unwrap();
    let apples = catalog.resolve("apples").unwrap();
    let raw_fish = catalog.resolve("raw_fish").unwrap();
    let raw_meat = catalog.resolve("raw_meat").unwrap();
    let barley_sheaf = catalog.resolve("barley_sheaf").unwrap();
    let barley_grain = catalog.resolve("barley_grain").unwrap();
    let wooden_harpoon = catalog.resolve("wooden_harpoon").unwrap();
    let wooden_spear = catalog.resolve("wooden_spear").unwrap();
    let stone_axe = catalog.resolve("stone_axe").unwrap();
    let primitive_spud = catalog.resolve("primitive_spud").unwrap();

    assert_eq!(
        catalog
            .resources_for_concept(test_resource_concept("fresh_harvest_food"))
            .collect::<Vec<_>>(),
        vec![berries, apples]
    );
    assert_eq!(
        catalog.unique_resource_for_concept(test_resource_concept("fresh_harvest_food")),
        Err(
            "resource concept `fresh_harvest_food` has 2 providers; use resources_for_concept for multi-provider lookups"
                .into()
        )
    );
    assert_eq!(
        catalog
            .resources_for_concept(test_resource_concept("renewable_raw_food"))
            .collect::<Vec<_>>(),
        vec![raw_fish]
    );
    assert_eq!(
        catalog.unique_resource_for_concept(test_resource_concept("renewable_raw_food")),
        Ok(Some(raw_fish))
    );
    assert_eq!(
        catalog
            .resources_for_concept(test_resource_concept("finite_raw_food"))
            .collect::<Vec<_>>(),
        vec![raw_meat]
    );
    assert_eq!(
        catalog.unique_resource_for_concept(test_resource_concept("finite_raw_food")),
        Ok(Some(raw_meat))
    );
    assert_eq!(
        catalog.unique_resource_for_concept(test_resource_concept("threshable_grain")),
        Ok(Some(barley_sheaf))
    );
    assert_eq!(
        catalog.unique_resource_for_concept(test_resource_concept("threshed_grain")),
        Ok(Some(barley_grain))
    );
    assert_eq!(
        catalog.unique_resource_for_concept(test_resource_concept("cookable_grain")),
        Ok(Some(barley_grain))
    );
    assert_eq!(
        catalog.unique_resource_for_concept(test_resource_concept("millable_grain")),
        Ok(Some(barley_grain))
    );
    assert_eq!(
        catalog.unique_resource_for_concept(test_resource_concept("sowable_grain")),
        Ok(Some(barley_grain))
    );
    assert_eq!(
        catalog
            .resources_for_concept(test_resource_concept("fishing_tool"))
            .collect::<Vec<_>>(),
        vec![wooden_harpoon]
    );
    assert_eq!(
        catalog.unique_resource_for_concept(test_resource_concept("fishing_tool")),
        Ok(Some(wooden_harpoon))
    );
    assert_eq!(
        catalog
            .resources_for_concept(test_resource_concept("hunting_tool"))
            .collect::<Vec<_>>(),
        vec![wooden_spear]
    );
    assert_eq!(
        catalog.unique_resource_for_concept(test_resource_concept("hunting_tool")),
        Ok(Some(wooden_spear))
    );
    assert_eq!(
        catalog.unique_resource_for_concept(test_resource_concept("cultivation_tool")),
        Ok(Some(primitive_spud))
    );
    assert_eq!(
        catalog
            .tools_for_activity(test_support_activity("woodcutting"))
            .collect::<Vec<_>>(),
        vec![stone_axe]
    );
    assert_eq!(
        catalog.unique_support_tool_for_activity(test_support_activity("woodcutting")),
        Ok(Some(stone_axe))
    );
}

#[test]
fn catalog_rejects_zero_target_adjustment_steps() {
    let asset = ResourceCatalogAsset {
        resources: vec![
            resource_asset(
                "stone",
                "Stone",
                ResourceFamily::from_authored_key("material"),
            )
            .with_ui(ResourceUiPresentation {
                icon: None,
                target: Some(ResourceTargetUiPresentation {
                    order: 0,
                    adjustment_step: 0,
                    default_amount: 0,
                }),
                ..default()
            }),
        ],
    };

    assert_eq!(
        ResourceCatalog::from_asset(asset),
        Err(CatalogLoadError::InvalidDefinition {
            id: "stone".into(),
            reason: "target adjustment step must be greater than zero".into(),
        })
    );
}

#[test]
fn economy_plugin_initializes_resource_catalog_resource() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.add_plugins(EconomyPlugin);

    assert!(app.world().contains_resource::<ResourceCatalog>());
}

#[test]
fn catalog_ids_remain_stable_when_authored_order_changes() {
    let ordered = ResourceCatalog::from_asset(ResourceCatalogAsset {
        resources: vec![
            resource_asset(
                "sticks",
                "Sticks",
                ResourceFamily::from_authored_key("material"),
            ),
            resource_asset(
                "stone",
                "Stone",
                ResourceFamily::from_authored_key("material"),
            ),
        ],
    })
    .unwrap();
    let reordered = ResourceCatalog::from_asset(ResourceCatalogAsset {
        resources: vec![
            resource_asset(
                "stone",
                "Stone",
                ResourceFamily::from_authored_key("material"),
            ),
            resource_asset(
                "sticks",
                "Sticks",
                ResourceFamily::from_authored_key("material"),
            ),
        ],
    })
    .unwrap();

    assert_eq!(ordered.resolve("sticks"), reordered.resolve("sticks"));
    assert_eq!(ordered.resolve("stone"), reordered.resolve("stone"));
}

#[test]
fn catalog_accepts_any_number_of_authored_resources() {
    let catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
        resources: (0..32)
            .map(|index| {
                resource_asset(
                    &format!("resource_{index}"),
                    &format!("Resource {index}"),
                    ResourceFamily::from_authored_key("material"),
                )
            })
            .collect(),
    })
    .unwrap();

    assert_eq!(catalog.iter().count(), 32);
}

#[test]
fn catalog_iterates_resources_in_authored_file_order() {
    let catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
        resources: vec![
            resource_asset(
                "sticks",
                "Sticks",
                ResourceFamily::from_authored_key("material"),
            ),
            resource_asset(
                "stone",
                "Stone",
                ResourceFamily::from_authored_key("material"),
            ),
            resource_asset(
                "berries",
                "Berries",
                ResourceFamily::from_authored_key("food"),
            ),
        ],
    })
    .unwrap();

    assert_eq!(
        catalog.iter().map(|id| catalog.key(id)).collect::<Vec<_>>(),
        vec!["sticks", "stone", "berries"]
    );
}

#[test]
fn catalog_keys_round_trip_through_catalog_resolution() {
    let catalog = test_resource_catalog();

    for resource in catalog.iter() {
        assert_eq!(catalog.resolve(catalog.key(resource)), Ok(resource));
    }
}

#[test]
fn catalog_entries_pair_each_resource_with_its_definition() {
    let catalog = test_resource_catalog();
    let expected: Vec<_> = catalog
        .iter()
        .map(|resource| (resource, catalog.definition(resource)))
        .collect();
    let entries: Vec<_> = catalog
        .iter()
        .map(|resource| (resource, catalog.definition(resource)))
        .collect();

    assert_eq!(entries, expected);
}

#[test]
fn resource_catalog_reads_from_asset_server_root_when_cwd_changes() {
    let _guard = CWD_LOCK.get_or_init(|| Mutex::new(())).lock().unwrap();
    let original_dir = std::env::current_dir().unwrap();
    let temp_dir = std::env::temp_dir().join(format!(
        "gatherers2-resource-catalog-test-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&temp_dir).unwrap();

    std::env::set_current_dir(&temp_dir).unwrap();

    let catalog = ResourceCatalog::load_from_assets().unwrap();

    std::env::set_current_dir(original_dir).unwrap();
    std::fs::remove_dir_all(temp_dir).unwrap();

    assert!(catalog.resolve("wooden_spear").is_ok());
}
