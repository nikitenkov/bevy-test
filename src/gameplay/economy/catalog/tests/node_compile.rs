use super::*;
use crate::gameplay::economy::AnnualRestockSpec;
use crate::gameplay::economy::test_support::{
    berry_bush as test_berry_bush, wild_barley_patch as test_wild_barley_patch,
};
use crate::gameplay::world::{GameTimeDuration, Season};

#[test]
fn node_catalog_from_asset_uses_explicit_resource_catalog() {
    let resource_catalog = ResourceCatalog::from_asset(
        load_ron_from_assets::<ResourceCatalogAsset>(RESOURCE_CATALOG_ASSET_PATH).unwrap(),
    )
    .unwrap();
    let asset = load_ron_from_assets::<NodeCatalogAsset>(NODE_CATALOG_ASSET_PATH).unwrap();

    let catalog = NodeCatalog::from_asset(asset, &resource_catalog).unwrap();

    let berry_bush = catalog.definition(node_kinds::BERRY_BUSH);
    let berry_facet = berry_bush
        .facets()
        .next()
        .expect("berry bush should have one authored facet");
    let berries = resource_catalog.resolve("berries").unwrap();
    assert_eq!(berry_facet.resource(), ResourceSelector::Exact(berries));
    assert_eq!(berry_facet.seasonal_profile(), Some(test_berry_bush()));
    assert!(berry_bush.has_role(test_node_role("berry_source")));
    assert_eq!(
        berry_bush.presentation_family(),
        test_node_presentation_family("berry_bush")
    );
    assert_eq!(
        catalog.role_key(test_node_role("berry_source")),
        Some("berry_source")
    );
    assert_eq!(
        catalog.resolve_role("berry_source"),
        Ok(test_node_role("berry_source"))
    );
    assert_eq!(
        catalog.presentation_family_key(test_node_presentation_family("berry_bush")),
        Some("berry_bush")
    );
    assert_eq!(
        catalog.resolve_presentation_family("berry_bush"),
        Ok(test_node_presentation_family("berry_bush"))
    );
    assert_eq!(
        catalog.resolve_role("unknown"),
        Err("Unknown resource node role: unknown".into())
    );
    assert_eq!(
        catalog.resolve_presentation_family("unknown"),
        Err("Unknown resource node presentation family: unknown".into())
    );

    let wild_barley_patch = catalog.definition(node_kinds::WILD_BARLEY_PATCH);
    let barley_facet = wild_barley_patch
        .facets()
        .next()
        .expect("wild barley patch should have one authored facet");
    let barley_sheaf = resource_catalog.resolve("barley_sheaf").unwrap();
    assert_eq!(
        barley_facet.resource(),
        ResourceSelector::Exact(barley_sheaf)
    );
    assert_eq!(
        barley_facet.seasonal_profile(),
        Some(test_wild_barley_patch())
    );
    assert_eq!(
        barley_facet.annual_restock_spec(),
        Some(AnnualRestockSpec::new(Season::Autumn, 1))
    );
    assert_eq!(
        barley_facet.harvest_work(),
        Some(HarvestWorkProfile::new(GameTimeDuration::from_hours_f32(
            1.125,
        )))
    );
    assert!(wild_barley_patch.has_role(test_node_role("grain_source")));
    assert_eq!(
        wild_barley_patch.presentation_family(),
        test_node_presentation_family("wild_barley_patch")
    );
    assert_eq!(
        catalog.role_key(test_node_role("grain_source")),
        Some("grain_source")
    );
    assert_eq!(
        catalog.resolve_role("grain_source"),
        Ok(test_node_role("grain_source"))
    );
    assert_eq!(
        catalog.presentation_family_key(test_node_presentation_family("wild_barley_patch")),
        Some("wild_barley_patch")
    );
    assert_eq!(
        catalog.resolve_presentation_family("wild_barley_patch"),
        Ok(test_node_presentation_family("wild_barley_patch"))
    );
}

#[test]
fn node_catalog_ids_remain_stable_when_authored_order_changes_or_nodes_are_inserted() {
    let resource_catalog = test_resource_catalog();
    let ordered = NodeCatalog::from_asset(
        NodeCatalogAsset {
            nodes: vec![
                fixed_resource_node_asset(
                    "berry_bush",
                    "Berry Bush",
                    "berry_bush",
                    &["berry_source"],
                    "berries",
                ),
                fixed_resource_node_asset(
                    "stone_outcrop_harvest",
                    "Stone Outcrop",
                    "stone_outcrop",
                    &["stone_source"],
                    "stone",
                ),
            ],
        },
        &resource_catalog,
    )
    .unwrap();
    let reordered = NodeCatalog::from_asset(
        NodeCatalogAsset {
            nodes: vec![
                fixed_resource_node_asset(
                    "stone_outcrop_harvest",
                    "Stone Outcrop",
                    "stone_outcrop",
                    &["stone_source"],
                    "stone",
                ),
                fixed_resource_node_asset(
                    "berry_bush",
                    "Berry Bush",
                    "berry_bush",
                    &["berry_source"],
                    "berries",
                ),
            ],
        },
        &resource_catalog,
    )
    .unwrap();
    let inserted = NodeCatalog::from_asset(
        NodeCatalogAsset {
            nodes: vec![
                any_resource_node_asset("loose_pile", "Loose Pile", "loose_pile", &["loose_pile"]),
                fixed_resource_node_asset(
                    "stone_outcrop_harvest",
                    "Stone Outcrop",
                    "stone_outcrop",
                    &["stone_source"],
                    "stone",
                ),
                fixed_resource_node_asset(
                    "berry_bush",
                    "Berry Bush",
                    "berry_bush",
                    &["berry_source"],
                    "berries",
                ),
            ],
        },
        &resource_catalog,
    )
    .unwrap();

    let ordered_berry_bush = ordered.resolve("berry_bush").unwrap();
    let ordered_stone_outcrop = ordered.resolve("stone_outcrop_harvest").unwrap();

    assert_eq!(ordered_berry_bush, node_kinds::BERRY_BUSH);
    assert_eq!(ordered_stone_outcrop, node_kinds::STONE_OUTCROP_HARVEST);
    assert_eq!(ordered_berry_bush, reordered.resolve("berry_bush").unwrap());
    assert_eq!(
        ordered_stone_outcrop,
        reordered.resolve("stone_outcrop_harvest").unwrap()
    );
    assert_eq!(ordered_berry_bush, inserted.resolve("berry_bush").unwrap());
    assert_eq!(
        ordered_stone_outcrop,
        inserted.resolve("stone_outcrop_harvest").unwrap()
    );

    assert_eq!(
        ordered
            .iter()
            .map(|kind| ordered.key(kind))
            .collect::<Vec<_>>(),
        vec!["berry_bush", "stone_outcrop_harvest"]
    );
    assert_eq!(
        reordered
            .iter()
            .map(|kind| reordered.key(kind))
            .collect::<Vec<_>>(),
        vec!["stone_outcrop_harvest", "berry_bush"]
    );
    assert_eq!(
        inserted
            .iter()
            .map(|kind| inserted.key(kind))
            .collect::<Vec<_>>(),
        vec!["loose_pile", "stone_outcrop_harvest", "berry_bush"]
    );
}

#[test]
fn node_catalog_accepts_authored_node_ids_without_rust_constants() {
    let (resource_catalog, catalog) = compile_custom_test_economy_catalogs(
        TestResourceCatalogAssetBuilder::new()
            .with_resource(resource_asset(
                "mushrooms",
                "Mushrooms",
                ResourceFamily::from_authored_key("food"),
            ))
            .build(),
        TestNodeCatalogAssetBuilder::new()
            .with_node(fixed_resource_node_asset(
                "mushroom_patch",
                "Mushroom Patch",
                "mushroom_patch",
                &["foraged_food"],
                "mushrooms",
            ))
            .build(),
    )
    .unwrap();
    let mushroom_patch = catalog.resolve("mushroom_patch").unwrap();

    assert_eq!(
        mushroom_patch,
        ResourceNodeKind::from_authored_key("mushroom_patch"),
    );
    assert_eq!(catalog.key(mushroom_patch), "mushroom_patch");
    assert_eq!(catalog.iter().collect::<Vec<_>>(), vec![mushroom_patch]);

    let definition = catalog.definition(mushroom_patch);
    assert_eq!(definition.label(), "Mushroom Patch");
    assert_eq!(
        definition.primary_fixed_resource(),
        Some(resource_catalog.resolve("mushrooms").unwrap())
    );
}

#[test]
fn node_catalog_rejects_zero_harvest_work_durations() {
    let resource_catalog = test_resource_catalog();

    let mut zero_base_duration = fixed_resource_node_asset(
        "berry_bush",
        "Berry Bush",
        "berry_bush",
        &["berry_source"],
        "berries",
    );
    zero_base_duration.facets[0].harvest_work = Some(
        crate::gameplay::economy::catalog::assets::HarvestWorkProfileAsset {
            base_work_duration: crate::gameplay::world::GameTimeDuration::from_hours(0),
            tool: None,
        },
    );

    assert_eq!(
        NodeCatalog::from_asset(
            NodeCatalogAsset {
                nodes: vec![zero_base_duration],
            },
            &resource_catalog,
        ),
        Err(CatalogLoadError::InvalidDefinition {
            id: "berry_bush".into(),
            reason: "harvest work base duration must be greater than zero".into(),
        })
    );

    let mut zero_tool_duration = fixed_resource_node_asset(
        "fishing_spot",
        "Fishing Spot",
        "fishing_spot",
        &["fishing_source"],
        "raw_fish",
    );
    zero_tool_duration.facets[0].harvest_work = Some(
        crate::gameplay::economy::catalog::assets::HarvestWorkProfileAsset {
            base_work_duration: crate::gameplay::world::GameTimeDuration::from_hours_f32(1.875),
            tool: Some(
                crate::gameplay::economy::catalog::assets::HarvestToolProfileAsset {
                    resource: "wooden_harpoon".to_string(),
                    required: false,
                    work_duration_with_tool: crate::gameplay::world::GameTimeDuration::from_hours(
                        0,
                    ),
                },
            ),
        },
    );

    assert_eq!(
        NodeCatalog::from_asset(
            NodeCatalogAsset {
                nodes: vec![zero_tool_duration],
            },
            &resource_catalog,
        ),
        Err(CatalogLoadError::InvalidDefinition {
            id: "fishing_spot".into(),
            reason: "harvest tool work duration must be greater than zero".into(),
        })
    );
}

#[test]
fn node_catalog_rejects_zero_whole_node_respawn_delays() {
    let resource_catalog = test_resource_catalog();

    let mut zero_respawn_delay = fixed_resource_node_asset(
        "timber_tree",
        "Timber Tree",
        "timber_tree",
        &["timber_source", "woodcutting_source"],
        "wood_logs",
    );
    zero_respawn_delay.occupies_cell = true;
    zero_respawn_delay.whole_node_respawn = Some(
        crate::gameplay::economy::catalog::assets::WholeNodeRespawnPolicyAsset {
            respawn_delay: crate::gameplay::world::GameTimeDuration::from_hours(0),
        },
    );

    assert_eq!(
        NodeCatalog::from_asset(
            NodeCatalogAsset {
                nodes: vec![zero_respawn_delay],
            },
            &resource_catalog,
        ),
        Err(CatalogLoadError::InvalidDefinition {
            id: "timber_tree".into(),
            reason: "whole-node respawn delay must be greater than zero".into(),
        })
    );
}

#[test]
fn node_catalog_rejects_zero_forest_lifecycle_stage_durations() {
    let resource_catalog = test_resource_catalog();

    let mut zero_stage_duration = fixed_resource_node_asset(
        "timber_tree",
        "Timber Tree",
        "timber_tree",
        &["timber_source", "woodcutting_source"],
        "wood_logs",
    );
    zero_stage_duration.occupies_cell = true;
    zero_stage_duration.forest_lifecycle = Some(
        crate::gameplay::economy::catalog::assets::ForestLifecyclePolicyAsset {
            stump_duration: crate::gameplay::world::GameTimeDuration::from_hours(0),
            sapling_duration: crate::gameplay::world::GameTimeDuration::from_hours(84),
        },
    );

    assert_eq!(
        NodeCatalog::from_asset(
            NodeCatalogAsset {
                nodes: vec![zero_stage_duration],
            },
            &resource_catalog,
        ),
        Err(CatalogLoadError::InvalidDefinition {
            id: "timber_tree".into(),
            reason: "forest lifecycle stage durations must be greater than zero".into(),
        })
    );
}

#[test]
fn node_catalog_rejects_forest_lifecycle_without_whole_node_respawn() {
    let resource_catalog = test_resource_catalog();

    let mut staged_without_respawn = fixed_resource_node_asset(
        "timber_tree",
        "Timber Tree",
        "timber_tree",
        &["timber_source", "woodcutting_source"],
        "wood_logs",
    );
    staged_without_respawn.occupies_cell = true;
    staged_without_respawn.forest_lifecycle = Some(
        crate::gameplay::economy::catalog::assets::ForestLifecyclePolicyAsset {
            stump_duration: crate::gameplay::world::GameTimeDuration::from_hours(84),
            sapling_duration: crate::gameplay::world::GameTimeDuration::from_hours(84),
        },
    );

    assert_eq!(
        NodeCatalog::from_asset(
            NodeCatalogAsset {
                nodes: vec![staged_without_respawn],
            },
            &resource_catalog,
        ),
        Err(CatalogLoadError::InvalidDefinition {
            id: "timber_tree".into(),
            reason: "forest lifecycle requires whole-node respawn to be authored".into(),
        })
    );
}

#[test]
fn node_catalog_rejects_mismatched_forest_lifecycle_total_and_respawn_delay() {
    let resource_catalog = test_resource_catalog();

    let mut mismatched_durations = fixed_resource_node_asset(
        "timber_tree",
        "Timber Tree",
        "timber_tree",
        &["timber_source", "woodcutting_source"],
        "wood_logs",
    );
    mismatched_durations.occupies_cell = true;
    mismatched_durations.whole_node_respawn = Some(
        crate::gameplay::economy::catalog::assets::WholeNodeRespawnPolicyAsset {
            respawn_delay: crate::gameplay::world::GameTimeDuration::from_hours(168),
        },
    );
    mismatched_durations.forest_lifecycle = Some(
        crate::gameplay::economy::catalog::assets::ForestLifecyclePolicyAsset {
            stump_duration: crate::gameplay::world::GameTimeDuration::from_hours(72),
            sapling_duration: crate::gameplay::world::GameTimeDuration::from_hours(84),
        },
    );

    assert_eq!(
        NodeCatalog::from_asset(
            NodeCatalogAsset {
                nodes: vec![mismatched_durations],
            },
            &resource_catalog,
        ),
        Err(CatalogLoadError::InvalidDefinition {
            id: "timber_tree".into(),
            reason: "forest lifecycle total duration must match whole-node respawn delay".into(),
        })
    );
}

#[test]
fn node_catalog_rejects_forest_wood_living_tree_without_forest_lifecycle() {
    let resource_catalog = test_resource_catalog();

    let mut tree_without_lifecycle = fixed_resource_node_asset(
        "timber_tree",
        "Timber Tree",
        "timber_tree",
        &["timber_source", "woodcutting_source"],
        "wood_logs",
    );
    tree_without_lifecycle.forest_wood_lifecycle = Some(
        crate::gameplay::economy::catalog::assets::ForestWoodLifecycleMembershipAsset {
            family_id: "temperate_woodland".into(),
            layer: "living_tree".into(),
        },
    );

    assert_eq!(
        NodeCatalog::from_asset(
            NodeCatalogAsset {
                nodes: vec![tree_without_lifecycle],
            },
            &resource_catalog,
        ),
        Err(CatalogLoadError::InvalidDefinition {
            id: "timber_tree".into(),
            reason: "forest wood lifecycle living_tree members require forest_lifecycle".into(),
        })
    );
}

#[test]
fn node_catalog_rejects_ground_wood_members_with_forest_lifecycle() {
    let resource_catalog = test_resource_catalog();

    let mut ground_wood = fixed_resource_node_asset(
        "fallen_timber",
        "Fallen Timber",
        "fallen_timber",
        &["timber_source"],
        "wood_logs",
    );
    ground_wood.forest_wood_lifecycle = Some(
        crate::gameplay::economy::catalog::assets::ForestWoodLifecycleMembershipAsset {
            family_id: "temperate_woodland".into(),
            layer: "fallen_timber".into(),
        },
    );
    ground_wood.whole_node_respawn = Some(
        crate::gameplay::economy::catalog::assets::WholeNodeRespawnPolicyAsset {
            respawn_delay: crate::gameplay::world::GameTimeDuration::from_hours(168),
        },
    );
    ground_wood.forest_lifecycle = Some(
        crate::gameplay::economy::catalog::assets::ForestLifecyclePolicyAsset {
            stump_duration: crate::gameplay::world::GameTimeDuration::from_hours(84),
            sapling_duration: crate::gameplay::world::GameTimeDuration::from_hours(84),
        },
    );

    assert_eq!(
        NodeCatalog::from_asset(
            NodeCatalogAsset {
                nodes: vec![ground_wood],
            },
            &resource_catalog,
        ),
        Err(CatalogLoadError::InvalidDefinition {
            id: "fallen_timber".into(),
            reason: "only living_tree members may author forest_lifecycle".into(),
        })
    );
}
