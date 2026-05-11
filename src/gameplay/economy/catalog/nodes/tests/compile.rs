use super::*;
use crate::gameplay::economy::AnnualRestockSpec;
use crate::gameplay::economy::test_support::{
    berry_bush as test_berry_bush, fishing_spot as test_fishing_spot, test_node_role,
    wild_barley_patch as test_wild_barley_patch,
};
use crate::gameplay::world::Season;

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "This contract test pins the authored node catalog."
)]
fn authored_resource_node_definitions_pin_shared_runtime_contracts() {
    let node_catalog = test_node_catalog();
    let resource_catalog = test_resource_catalog();
    let loose_pile = node_kinds::LOOSE_PILE.definition(&node_catalog);
    assert_eq!(loose_pile.kind(), node_kinds::LOOSE_PILE);
    assert_eq!(loose_pile.label(), "Loose Pile");
    assert_eq!(node_kinds::LOOSE_PILE.label(&node_catalog), "Loose Pile");
    assert_eq!(loose_pile.facet_count(), 1);
    assert_eq!(
        loose_pile
            .facets()
            .map(ResourceNodeFacetDefinition::resource)
            .collect::<Vec<_>>(),
        vec![ResourceSelector::Any]
    );
    assert_eq!(
        loose_pile
            .facets()
            .map(ResourceNodeFacetDefinition::access)
            .collect::<Vec<_>>(),
        vec![crate::gameplay::economy::test_harvest_access_requirement(
            "adjacent_walkable"
        )]
    );
    assert_eq!(
        loose_pile.resolve_visual_profile(wooden_harpoon(), &resource_catalog),
        Some(ResourceNodeVisualProfile {
            presentation_family: presentation_family("loose_pile"),
            loose_pile_visual: Some(loose_pile_visuals::TOOL),
        })
    );
    assert_eq!(
        loose_pile.resolve_visual_profile(stone(), &resource_catalog),
        Some(ResourceNodeVisualProfile {
            presentation_family: presentation_family("loose_pile"),
            loose_pile_visual: Some(loose_pile_visuals::STONE),
        })
    );
    assert_eq!(
        loose_pile.presentation_family(),
        presentation_family("loose_pile")
    );
    assert!(!loose_pile.occupies_cell());

    let apple_tree = node_kinds::APPLE_TREE.definition(&node_catalog);
    assert_eq!(apple_tree.kind(), node_kinds::APPLE_TREE);
    assert_eq!(apple_tree.label(), "Apple Tree");
    assert_eq!(
        apple_tree.presentation_family(),
        presentation_family("apple_tree")
    );
    assert!(apple_tree.occupies_cell());
    assert_eq!(
        apple_tree.whole_node_respawn_policy(),
        Some(WholeNodeRespawnPolicy::new(GameTimeDuration::from_hours(
            168
        )))
    );
    assert_eq!(
        apple_tree.forest_lifecycle_policy(),
        Some(ForestLifecyclePolicy::new(
            GameTimeDuration::from_hours(84),
            GameTimeDuration::from_hours(84),
        ))
    );
    assert_eq!(apple_tree.facet_count(), 2);
    assert_eq!(
        apple_tree
            .facets()
            .map(ResourceNodeFacetDefinition::resource)
            .collect::<Vec<_>>(),
        vec![
            ResourceSelector::Exact(apples()),
            ResourceSelector::Exact(sticks()),
        ]
    );
    assert_eq!(
        apple_tree
            .facets()
            .map(ResourceNodeFacetDefinition::access)
            .collect::<Vec<_>>(),
        vec![
            crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
        ]
    );
    assert_eq!(
        apple_tree.authored_stock_for(apples(), 7),
        Some(ResourceNodeStock::new(apples(), 7))
    );
    assert_eq!(
        apple_tree.authored_stock_for(sticks(), 7),
        Some(ResourceNodeStock::new(sticks(), 7))
    );
    assert_eq!(
        apple_tree.resolve_visual_profile(apples(), &resource_catalog),
        Some(ResourceNodeVisualProfile {
            presentation_family: presentation_family("apple_tree"),
            loose_pile_visual: None,
        })
    );

    let berry_bush = node_kinds::BERRY_BUSH.definition(&node_catalog);
    assert_eq!(berry_bush.kind(), node_kinds::BERRY_BUSH);
    assert_eq!(berry_bush.label(), "Berry Bush");
    assert_eq!(
        berry_bush.presentation_family(),
        presentation_family("berry_bush")
    );
    assert!(!berry_bush.occupies_cell());
    assert_eq!(berry_bush.facet_count(), 1);
    assert_eq!(
        berry_bush
            .facets()
            .map(ResourceNodeFacetDefinition::resource)
            .collect::<Vec<_>>(),
        vec![ResourceSelector::Exact(berries())]
    );
    assert_eq!(
        berry_bush
            .facets()
            .map(ResourceNodeFacetDefinition::access)
            .collect::<Vec<_>>(),
        vec![crate::gameplay::economy::test_harvest_access_requirement(
            "adjacent_walkable"
        )]
    );
    assert_eq!(
        berry_bush.authored_stock_for(berries(), 7),
        Some(ResourceNodeStock::new(berries(), 7))
    );
    assert_eq!(
        berry_bush.resolve_visual_profile(berries(), &resource_catalog),
        Some(ResourceNodeVisualProfile {
            presentation_family: presentation_family("berry_bush"),
            loose_pile_visual: None,
        })
    );

    let wild_barley_patch = node_kinds::WILD_BARLEY_PATCH.definition(&node_catalog);
    assert_eq!(wild_barley_patch.kind(), node_kinds::WILD_BARLEY_PATCH);
    assert_eq!(wild_barley_patch.label(), "Wild Barley Patch");
    assert_eq!(
        wild_barley_patch.presentation_family(),
        presentation_family("wild_barley_patch")
    );
    assert!(wild_barley_patch.has_role(test_node_role("grain_source")));
    assert!(!wild_barley_patch.occupies_cell());
    assert_eq!(wild_barley_patch.facet_count(), 1);
    assert_eq!(
        wild_barley_patch
            .facets()
            .map(ResourceNodeFacetDefinition::resource)
            .collect::<Vec<_>>(),
        vec![ResourceSelector::Exact(barley_sheaf())]
    );
    assert_eq!(
        wild_barley_patch
            .facets()
            .map(ResourceNodeFacetDefinition::access)
            .collect::<Vec<_>>(),
        vec![crate::gameplay::economy::test_harvest_access_requirement(
            "adjacent_walkable"
        )]
    );
    assert_eq!(
        wild_barley_patch.authored_stock_for(barley_sheaf(), 7),
        Some(ResourceNodeStock::new(barley_sheaf(), 7))
    );
    assert!(
        wild_barley_patch
            .authored_renewal_for(barley_sheaf())
            .is_none()
    );
    assert_eq!(
        authored_facet(wild_barley_patch, barley_sheaf()).seasonal_profile(),
        Some(test_wild_barley_patch())
    );
    assert_eq!(
        authored_facet(wild_barley_patch, barley_sheaf()).annual_restock_spec(),
        Some(AnnualRestockSpec::new(Season::Autumn, 1))
    );
    assert_eq!(
        authored_facet(wild_barley_patch, barley_sheaf()).harvest_work(),
        Some(HarvestWorkProfile::new(GameTimeDuration::from_hours_f32(
            1.125,
        )))
    );
    assert_eq!(
        wild_barley_patch.resolve_visual_profile(barley_sheaf(), &resource_catalog),
        Some(ResourceNodeVisualProfile {
            presentation_family: presentation_family("wild_barley_patch"),
            loose_pile_visual: None,
        })
    );

    let fishing_spot = node_kinds::FISHING_SPOT.definition(&node_catalog);
    assert_eq!(fishing_spot.kind(), node_kinds::FISHING_SPOT);
    assert_eq!(fishing_spot.label(), "Fishing Spot");
    assert_eq!(
        fishing_spot.presentation_family(),
        presentation_family("fishing_spot")
    );
    assert!(!fishing_spot.occupies_cell());
    assert_eq!(fishing_spot.facet_count(), 1);
    assert_eq!(
        fishing_spot
            .facets()
            .map(ResourceNodeFacetDefinition::resource)
            .collect::<Vec<_>>(),
        vec![ResourceSelector::Exact(raw_fish())]
    );
    assert_eq!(
        fishing_spot
            .facets()
            .map(ResourceNodeFacetDefinition::access)
            .collect::<Vec<_>>(),
        vec![crate::gameplay::economy::test_harvest_access_requirement(
            "shoreline_bank"
        )]
    );
    assert_eq!(
        fishing_spot.authored_stock_for(raw_fish(), 7),
        Some(ResourceNodeStock::new(raw_fish(), 7))
    );
    assert_eq!(
        fishing_spot.resolve_visual_profile(raw_fish(), &resource_catalog),
        Some(ResourceNodeVisualProfile {
            presentation_family: presentation_family("fishing_spot"),
            loose_pile_visual: None,
        })
    );

    let timber_tree = node_kinds::TIMBER_TREE.definition(&node_catalog);
    assert_eq!(timber_tree.kind(), node_kinds::TIMBER_TREE);
    assert_eq!(timber_tree.label(), "Timber Tree");
    assert_eq!(
        timber_tree.presentation_family(),
        presentation_family("timber_tree")
    );
    assert!(timber_tree.occupies_cell());
    assert!(timber_tree.has_role(test_node_role("timber_source")));
    assert!(timber_tree.has_role(test_node_role("woodcutting_source")));
    assert_eq!(
        timber_tree.whole_node_respawn_policy(),
        Some(WholeNodeRespawnPolicy::new(GameTimeDuration::from_hours(
            168
        )))
    );
    assert_eq!(
        timber_tree.forest_lifecycle_policy(),
        Some(ForestLifecyclePolicy::new(
            GameTimeDuration::from_hours(84),
            GameTimeDuration::from_hours(84),
        ))
    );
    assert_eq!(timber_tree.facet_count(), 1);
    assert_eq!(
        timber_tree
            .facets()
            .map(ResourceNodeFacetDefinition::resource)
            .collect::<Vec<_>>(),
        vec![ResourceSelector::Exact(wood_logs())]
    );
    assert_eq!(
        timber_tree
            .facets()
            .map(ResourceNodeFacetDefinition::access)
            .collect::<Vec<_>>(),
        vec![crate::gameplay::economy::test_harvest_access_requirement(
            "adjacent_walkable"
        )]
    );
    assert_eq!(
        timber_tree.authored_stock_for(wood_logs(), 7),
        Some(ResourceNodeStock::new(wood_logs(), 7))
    );
    assert_eq!(
        timber_tree.resolve_visual_profile(wood_logs(), &resource_catalog),
        Some(ResourceNodeVisualProfile {
            presentation_family: presentation_family("timber_tree"),
            loose_pile_visual: None,
        })
    );

    for (kind, label, resource, presentation_family) in [
        (
            node_kinds::STICK_SCRUB,
            "Stick Scrub",
            sticks(),
            presentation_family("stick_scrub"),
        ),
        (
            node_kinds::FALLEN_TIMBER,
            "Fallen Timber",
            wood_logs(),
            presentation_family("fallen_timber"),
        ),
        (
            node_kinds::STONE_OUTCROP_HARVEST,
            "Stone Outcrop",
            stone(),
            presentation_family("stone_outcrop"),
        ),
        (
            node_kinds::DEER_CARCASS,
            "Deer Carcass",
            raw_meat(),
            presentation_family("deer_carcass"),
        ),
        (
            node_kinds::WILD_PIG_CARCASS,
            "Wild Pig Carcass",
            raw_meat(),
            presentation_family("wild_pig_carcass"),
        ),
    ] {
        let definition = kind.definition(&node_catalog);
        assert_eq!(definition.kind(), kind);
        assert_eq!(definition.label(), label);
        assert_eq!(definition.presentation_family(), presentation_family);
        assert!(!definition.occupies_cell());
        assert_eq!(definition.facet_count(), 1);
        assert_eq!(
            definition
                .facets()
                .map(ResourceNodeFacetDefinition::resource)
                .collect::<Vec<_>>(),
            vec![ResourceSelector::Exact(resource)]
        );
        assert_eq!(
            definition
                .facets()
                .map(ResourceNodeFacetDefinition::access)
                .collect::<Vec<_>>(),
            vec![crate::gameplay::economy::test_harvest_access_requirement(
                "adjacent_walkable"
            )]
        );
        assert_eq!(
            definition.authored_stock_for(resource, 7),
            Some(ResourceNodeStock::new(resource, 7))
        );
        assert_eq!(
            definition.resolve_visual_profile(resource, &resource_catalog),
            Some(ResourceNodeVisualProfile {
                presentation_family,
                loose_pile_visual: None,
            })
        );
    }

    let apple_tree = node_kinds::APPLE_TREE.definition(&node_catalog);
    assert_eq!(
        apple_tree.authored_renewal_for(apples()),
        Some(AuthoredRenewalSpec::new(
            6,
            2,
            GameTimeDuration::from_hours(48)
        ))
    );
    assert_eq!(
        authored_facet(apple_tree, apples()).seasonal_profile(),
        Some(test_berry_bush())
    );
    assert!(!authored_facet(apple_tree, apples()).drives_forest_lifecycle());
    assert_eq!(
        authored_facet(apple_tree, sticks()).renewal_spec(),
        Some(AuthoredRenewalSpec::new(
            4,
            1,
            GameTimeDuration::from_hours(96)
        ))
    );
    assert!(
        authored_facet(apple_tree, sticks())
            .seasonal_profile()
            .is_none()
    );
    assert!(authored_facet(apple_tree, sticks()).drives_forest_lifecycle());
    assert_eq!(
        apple_tree.authored_stock_for(sticks(), 4),
        Some(ResourceNodeStock::new(sticks(), 4))
    );

    let berry_bush = node_kinds::BERRY_BUSH.definition(&node_catalog);
    assert_eq!(
        berry_bush.authored_renewal_for(berries()),
        Some(AuthoredRenewalSpec::new(
            6,
            2,
            GameTimeDuration::from_hours(48)
        ))
    );
    assert_eq!(
        authored_facet(berry_bush, berries()).seasonal_profile(),
        Some(test_berry_bush())
    );
    assert_eq!(
        authored_facet(berry_bush, berries()).harvest_work(),
        Some(
            HarvestWorkProfile::new(GameTimeDuration::from_hours_f32(1.125)).with_tool(
                HarvestToolProfile::new(
                    primitive_knife(),
                    false,
                    GameTimeDuration::from_hours_f32(0.5625),
                )
            )
        )
    );

    let fishing_spot = node_kinds::FISHING_SPOT.definition(&node_catalog);
    assert_eq!(
        fishing_spot.authored_renewal_for(raw_fish()),
        Some(AuthoredRenewalSpec::new(
            8,
            2,
            GameTimeDuration::from_hours(40)
        ))
    );
    assert_eq!(
        authored_facet(fishing_spot, raw_fish()).seasonal_profile(),
        Some(test_fishing_spot())
    );

    let stick_scrub = node_kinds::STICK_SCRUB.definition(&node_catalog);
    let fallen_timber = node_kinds::FALLEN_TIMBER.definition(&node_catalog);
    assert_eq!(
        stick_scrub.authored_renewal_for(sticks()),
        Some(AuthoredRenewalSpec::new(
            8,
            3,
            GameTimeDuration::from_hours(72)
        ))
    );
    assert!(
        authored_facet(stick_scrub, sticks())
            .seasonal_profile()
            .is_none()
    );
    assert!(berry_bush.whole_node_respawn_policy().is_none());
    assert!(fishing_spot.whole_node_respawn_policy().is_none());
    assert!(stick_scrub.whole_node_respawn_policy().is_none());
    assert!(fallen_timber.whole_node_respawn_policy().is_none());
    assert!(berry_bush.forest_lifecycle_policy().is_none());
    assert!(fishing_spot.forest_lifecycle_policy().is_none());
    assert!(stick_scrub.forest_lifecycle_policy().is_none());
    assert!(fallen_timber.forest_lifecycle_policy().is_none());
    assert_eq!(
        apple_tree
            .forest_wood_lifecycle()
            .map(|membership| (membership.family_id(), membership.layer())),
        Some((
            "orchard_tree",
            crate::gameplay::economy::catalog::nodes::ForestWoodLifecycleLayer::LivingTree,
        ))
    );
    assert_eq!(
        timber_tree
            .forest_wood_lifecycle()
            .map(|membership| (membership.family_id(), membership.layer())),
        Some((
            "temperate_woodland",
            crate::gameplay::economy::catalog::nodes::ForestWoodLifecycleLayer::LivingTree,
        ))
    );
    assert_eq!(
        fallen_timber
            .forest_wood_lifecycle()
            .map(|membership| (membership.family_id(), membership.layer())),
        Some((
            "temperate_woodland",
            crate::gameplay::economy::catalog::nodes::ForestWoodLifecycleLayer::FallenTimber,
        ))
    );
    assert_eq!(
        stick_scrub
            .forest_wood_lifecycle()
            .map(|membership| (membership.family_id(), membership.layer())),
        Some((
            "temperate_woodland",
            crate::gameplay::economy::catalog::nodes::ForestWoodLifecycleLayer::StickScrub,
        ))
    );

    assert_eq!(
        authored_facet(timber_tree, wood_logs()).harvest_work(),
        Some(
            HarvestWorkProfile::new(GameTimeDuration::from_hours_f32(2.5)).with_tool(
                HarvestToolProfile::new(
                    test_id("stone_axe"),
                    true,
                    GameTimeDuration::from_hours_f32(2.5),
                )
            )
        )
    );
    assert!(
        node_kinds::DEER_CARCASS
            .definition(&node_catalog)
            .whole_node_respawn_policy()
            .is_none()
    );
    assert!(
        node_kinds::DEER_CARCASS
            .definition(&node_catalog)
            .forest_lifecycle_policy()
            .is_none()
    );
}

#[test]
fn resource_node_visual_profiles_reject_mismatched_kind_resource_pairs() {
    let node_catalog = test_node_catalog();
    let resource_catalog = test_resource_catalog();

    assert_eq!(
        node_kinds::APPLE_TREE
            .definition(&node_catalog)
            .resolve_visual_profile(apples(), &resource_catalog),
        Some(ResourceNodeVisualProfile {
            presentation_family: presentation_family("apple_tree"),
            loose_pile_visual: None
        })
    );
    assert_eq!(
        node_kinds::APPLE_TREE
            .definition(&node_catalog)
            .resolve_visual_profile(sticks(), &resource_catalog),
        Some(ResourceNodeVisualProfile {
            presentation_family: presentation_family("apple_tree"),
            loose_pile_visual: None
        })
    );
    assert_eq!(
        node_kinds::BERRY_BUSH
            .definition(&node_catalog)
            .resolve_visual_profile(berries(), &resource_catalog),
        Some(ResourceNodeVisualProfile {
            presentation_family: presentation_family("berry_bush"),
            loose_pile_visual: None
        })
    );
    assert_eq!(
        node_kinds::WILD_BARLEY_PATCH
            .definition(&node_catalog)
            .resolve_visual_profile(barley_sheaf(), &resource_catalog),
        Some(ResourceNodeVisualProfile {
            presentation_family: presentation_family("wild_barley_patch"),
            loose_pile_visual: None
        })
    );
    assert_eq!(
        node_kinds::BERRY_BUSH
            .definition(&node_catalog)
            .resolve_visual_profile(raw_fish(), &resource_catalog),
        None
    );
    assert_eq!(
        node_kinds::WILD_BARLEY_PATCH
            .definition(&node_catalog)
            .resolve_visual_profile(berries(), &resource_catalog),
        None
    );
    assert_eq!(
        node_kinds::DEER_CARCASS
            .definition(&node_catalog)
            .resolve_visual_profile(raw_meat(), &resource_catalog),
        Some(ResourceNodeVisualProfile {
            presentation_family: presentation_family("deer_carcass"),
            loose_pile_visual: None
        })
    );
    assert_eq!(
        node_kinds::WILD_PIG_CARCASS
            .definition(&node_catalog)
            .resolve_visual_profile(berries(), &resource_catalog),
        None
    );
    assert_eq!(
        node_kinds::LOOSE_PILE
            .definition(&node_catalog)
            .resolve_visual_profile(wooden_harpoon(), &resource_catalog),
        Some(ResourceNodeVisualProfile {
            presentation_family: presentation_family("loose_pile"),
            loose_pile_visual: Some(loose_pile_visuals::TOOL),
        })
    );
}

#[test]
fn harvest_access_labels_remain_stable_without_extra_enum_derives() {
    let registry = HarvestAccessRuleRegistry::default();
    let access_labels = [
        (
            crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            "Adjacent Walkable",
        ),
        (
            crate::gameplay::economy::test_harvest_access_requirement("shoreline_bank"),
            "Shoreline Bank",
        ),
    ];
    for (kind, expected) in access_labels {
        assert_eq!(registry.label(kind), expected);
    }
}
