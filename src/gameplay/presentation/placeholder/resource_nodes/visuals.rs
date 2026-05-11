use super::super::assets::PlaceholderAssets;
use super::super::configs::PlaceholderConfigs;
use super::super::spec::PlaceholderVisualSpec;
#[cfg(test)]
use super::profile::ResolvedResourceNodePlaceholderProfile;
use super::profile::try_resource_node_placeholder_profile_spec;
use super::summary::ResourceNodeVisualSummary;
use super::transform::resource_node_visual_transform_with_spec;
use crate::gameplay::catalog::ResourceNodePresentationRegistry;
use crate::gameplay::economy::{NodeCatalog, ResourceCatalog};
use crate::prelude::*;

pub fn resource_node_placeholder_visual_spec(
    position: GridPosition,
    summary: &ResourceNodeVisualSummary,
    assets: &PlaceholderAssets,
    configs: &PlaceholderConfigs,
    resource_catalog: &ResourceCatalog,
    node_catalog: &NodeCatalog,
    presentation_registry: &ResourceNodePresentationRegistry,
) -> Option<PlaceholderVisualSpec> {
    let primary = summary.primary_stock();
    let spec = try_resource_node_placeholder_profile_spec(
        summary.kind(),
        primary.resource(),
        summary.forest_stage(),
        configs.resource_node_placeholder_catalog(),
        resource_catalog,
        node_catalog,
        presentation_registry,
    )?;
    let transform = resource_node_visual_transform_with_spec(position, primary, spec.config);
    Some(PlaceholderVisualSpec {
        root_label: spec.config.root_label.to_string().into(),
        mesh: spec.config.root_mesh_handle(assets),
        material: spec.config.material_handle(assets),
        transform,
        pieces: (spec.pieces)(transform, primary, assets, spec.config),
    })
}

#[cfg(test)]
pub fn resource_node_material(
    assets: &PlaceholderAssets,
    summary: &ResourceNodeVisualSummary,
) -> Handle<StandardMaterial> {
    let primary = summary.primary_stock();
    resource_node_placeholder_profile_spec(summary.kind(), primary.resource())
        .config
        .material_handle(assets)
}

#[cfg(test)]
pub fn resource_node_root_label(summary: &ResourceNodeVisualSummary) -> &str {
    let primary = summary.primary_stock();
    resource_node_placeholder_profile_spec(summary.kind(), primary.resource())
        .config
        .root_label
        .as_ref()
}

#[cfg(test)]
pub fn resource_node_root_mesh(
    assets: &PlaceholderAssets,
    summary: &ResourceNodeVisualSummary,
) -> Handle<Mesh> {
    let primary = summary.primary_stock();
    resource_node_placeholder_profile_spec(summary.kind(), primary.resource())
        .config
        .root_mesh_handle(assets)
}

#[cfg(test)]
pub fn resource_node_visual_transform(
    position: GridPosition,
    summary: &ResourceNodeVisualSummary,
) -> Transform {
    let primary = summary.primary_stock();
    let spec = resource_node_placeholder_profile_spec(summary.kind(), primary.resource());
    resource_node_visual_transform_with_spec(position, primary, spec.config)
}

#[cfg(test)]
fn resource_node_placeholder_profile_spec(
    kind: ResourceNodeKind,
    resource: ResourceId,
) -> ResolvedResourceNodePlaceholderProfile<'static> {
    let resource_catalog = test_resource_catalog();
    let node_catalog = crate::gameplay::economy::test_support::test_node_catalog();
    let presentation_registry =
        ResourceNodePresentationRegistry::from_policy(&test_economy_policy());
    let configs = test_placeholder_configs();

    try_resource_node_placeholder_profile_spec(
        kind,
        resource,
        None,
        configs.resource_node_placeholder_catalog(),
        &resource_catalog,
        &node_catalog,
        &presentation_registry,
    )
    .unwrap_or_else(|| {
        panic!(
            "{} placeholder visuals require their canonical stock resource, got {:?}",
            kind.label(&node_catalog),
            resource
        )
    })
}

#[cfg(test)]
fn test_placeholder_configs() -> &'static PlaceholderConfigs {
    static CONFIGS: OnceLock<PlaceholderConfigs> = OnceLock::new();

    CONFIGS.get_or_init(|| {
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        PlaceholderConfigs::load_from_assets(&construction_catalog)
            .expect("tests should load authored placeholder configs")
    })
}

#[cfg(test)]
mod tests {
    use crate::gameplay::catalog::ResourceNodePresentationRegistry;
    use crate::gameplay::catalog::vanilla_ids::node_kinds;
    use crate::gameplay::economy::NodeCatalog;

    use super::super::super::test_support::{
        assert_has_piece, placeholder_spec_for_test, placeholder_test_world,
    };
    use super::super::super::{
        PlaceholderAssets, PlaceholderVisualResolver, ResourceNodePlaceholderVisualRequest,
        placeholder_visual_spec,
    };
    use super::*;

    use crate::gameplay::economy::{ResourceCatalog, ResourceNodeStock, test_id};

    fn apples() -> crate::gameplay::settlement::ResourceId {
        test_id("apples")
    }
    fn berries() -> crate::gameplay::settlement::ResourceId {
        test_id("berries")
    }
    fn barley_sheaf() -> crate::gameplay::settlement::ResourceId {
        test_id("barley_sheaf")
    }
    fn barley_grain() -> crate::gameplay::settlement::ResourceId {
        test_id("barley_grain")
    }
    fn raw_fish() -> crate::gameplay::settlement::ResourceId {
        test_id("raw_fish")
    }
    fn raw_meat() -> crate::gameplay::settlement::ResourceId {
        test_id("raw_meat")
    }
    fn sticks() -> crate::gameplay::settlement::ResourceId {
        test_id("sticks")
    }
    fn stone() -> crate::gameplay::settlement::ResourceId {
        test_id("stone")
    }
    fn wooden_harpoon() -> crate::gameplay::settlement::ResourceId {
        test_id("wooden_harpoon")
    }
    fn wood_logs() -> crate::gameplay::settlement::ResourceId {
        test_id("wood_logs")
    }

    #[test]
    fn placeholder_visual_spec_scales_stick_scrubs_from_stock() {
        let (world, spec) = placeholder_spec_for_test(ResourceNodePlaceholderVisualRequest {
            position: GridPosition::new(0, 0),
            summary: ResourceNodeVisualSummary::single(
                node_kinds::STICK_SCRUB,
                ResourceNodeStock::new(sticks(), 64),
            ),
        });
        let assets = world.resource::<PlaceholderAssets>();

        assert_eq!(spec.root_label, "Scrub");
        assert_eq!(spec.material, assets.forest_material);
        assert!(spec.transform.scale.y > 0.50);
        assert!(spec.transform.scale.y < 0.80);
        assert_has_piece(&spec, "GroundContact");
        assert_has_piece(&spec, "BranchNorth");
        assert_has_piece(&spec, "LeafNorth");
        assert_has_piece(&spec, "LeafSouth");
    }

    #[test]
    fn placeholder_visual_spec_gives_fallen_timber_a_split_trunk_profile() {
        let (world, spec) = placeholder_spec_for_test(ResourceNodePlaceholderVisualRequest {
            position: GridPosition::new(0, 0),
            summary: ResourceNodeVisualSummary::single(
                node_kinds::FALLEN_TIMBER,
                ResourceNodeStock::new(wood_logs(), 28),
            ),
        });
        let assets = world.resource::<PlaceholderAssets>();

        assert_eq!(spec.root_label, "Timber");
        assert_eq!(spec.material, assets.starter_stash_material);
        assert!(spec.transform.scale.x > spec.transform.scale.y);
        assert_has_piece(&spec, "GroundContact");
        assert_has_piece(&spec, "MainTrunk");
        assert_has_piece(&spec, "SplitTrunk");
        assert_has_piece(&spec, "FrontCut");
        assert_has_piece(&spec, "BarkBrace");
    }

    #[test]
    fn placeholder_visual_spec_gives_food_nodes_a_container_and_visible_contents() {
        let (world, spec) = placeholder_spec_for_test(ResourceNodePlaceholderVisualRequest {
            position: GridPosition::new(0, 0),
            summary: ResourceNodeVisualSummary::single(
                node_kinds::LOOSE_PILE,
                ResourceNodeStock::new(raw_fish(), 24),
            ),
        });
        let assets = world.resource::<PlaceholderAssets>();

        assert_eq!(spec.root_label, "Basket");
        assert_eq!(spec.mesh, assets.cylinder_mesh);
        assert_eq!(spec.material, assets.material_node_material);
        assert_has_piece(&spec, "GroundContact");
        assert_has_piece(&spec, "RimNorth");
        assert_has_piece(&spec, "Liner");
        assert_has_piece(&spec, "ProduceCenter");
    }

    #[test]
    fn placeholder_visual_spec_gives_barley_sheaf_loose_piles_bundled_cues() {
        let (world, spec) = placeholder_spec_for_test(ResourceNodePlaceholderVisualRequest {
            position: GridPosition::new(0, 0),
            summary: ResourceNodeVisualSummary::single(
                node_kinds::LOOSE_PILE,
                ResourceNodeStock::new(barley_sheaf(), 24),
            ),
        });
        let assets = world.resource::<PlaceholderAssets>();

        assert_eq!(spec.root_label, "Pile");
        assert_eq!(spec.mesh, assets.cuboid_mesh);
        assert_eq!(spec.material, assets.material_node_material);
        assert_has_piece(&spec, "GroundContact");
        assert_has_piece(&spec, "Binding");
        assert_has_piece(&spec, "UpperBundle");
        assert_has_piece(&spec, "SouthTips");
    }

    #[test]
    fn placeholder_visual_spec_keeps_barley_grain_loose_piles_in_food_baskets() {
        let (world, spec) = placeholder_spec_for_test(ResourceNodePlaceholderVisualRequest {
            position: GridPosition::new(0, 0),
            summary: ResourceNodeVisualSummary::single(
                node_kinds::LOOSE_PILE,
                ResourceNodeStock::new(barley_grain(), 24),
            ),
        });
        let assets = world.resource::<PlaceholderAssets>();

        assert_eq!(spec.root_label, "Basket");
        assert_eq!(spec.mesh, assets.cylinder_mesh);
        assert_eq!(spec.material, assets.material_node_material);
        assert_has_piece(&spec, "GroundContact");
        assert_has_piece(&spec, "Liner");
        assert_has_piece(&spec, "ProduceCenter");
    }

    #[test]
    fn placeholder_visual_spec_gives_berry_bushes_a_canopy_and_visible_berries() {
        let (world, spec) = placeholder_spec_for_test(ResourceNodePlaceholderVisualRequest {
            position: GridPosition::new(0, 0),
            summary: ResourceNodeVisualSummary::single(
                node_kinds::BERRY_BUSH,
                ResourceNodeStock::new(berries(), 6),
            ),
        });
        let assets = world.resource::<PlaceholderAssets>();

        assert_eq!(spec.root_label, "Bush");
        assert_eq!(spec.material, assets.forest_material);
        assert_has_piece(&spec, "CanopyNorth");
        assert_has_piece(&spec, "CanopyTop");
        assert_has_piece(&spec, "BerriesSouth");
    }

    #[test]
    fn placeholder_visual_spec_gives_wild_barley_patches_a_low_straw_clump_profile() {
        let (world, spec) = placeholder_spec_for_test(ResourceNodePlaceholderVisualRequest {
            position: GridPosition::new(0, 0),
            summary: ResourceNodeVisualSummary::single(
                node_kinds::WILD_BARLEY_PATCH,
                ResourceNodeStock::new(barley_sheaf(), 8),
            ),
        });
        let assets = world.resource::<PlaceholderAssets>();

        assert_eq!(spec.root_label, "Patch");
        assert_eq!(spec.material, assets.material_node_material);
        assert!(spec.transform.scale.y < spec.transform.scale.x);
        assert_has_piece(&spec, "ClumpBase");
        assert_has_piece(&spec, "StalkCenter");
        assert_has_piece(&spec, "SeedHeadCenter");
        assert!(
            spec.pieces
                .iter()
                .all(|piece| !piece.label.starts_with("Berries")),
            "wild barley should not reuse berry cues"
        );
    }

    #[test]
    fn placeholder_visual_spec_gives_apple_trees_a_tree_canopy_and_visible_apples() {
        let (world, spec) = placeholder_spec_for_test(ResourceNodePlaceholderVisualRequest {
            position: GridPosition::new(0, 0),
            summary: ResourceNodeVisualSummary::single(
                node_kinds::APPLE_TREE,
                ResourceNodeStock::new(apples(), 6),
            ),
        });
        let assets = world.resource::<PlaceholderAssets>();

        assert_eq!(spec.root_label, "Tree");
        assert_eq!(spec.mesh, assets.cylinder_mesh);
        assert_eq!(spec.material, assets.forest_material);
        assert_has_piece(&spec, "Trunk");
        assert_has_piece(&spec, "CanopyTop");
        assert_has_piece(&spec, "ApplesNorth");
        assert_has_piece(&spec, "ApplesSouth");
    }

    #[test]
    fn placeholder_visual_spec_gives_timber_trees_a_tall_canopy_without_orchard_fruit_cues() {
        let (world, spec) = placeholder_spec_for_test(ResourceNodePlaceholderVisualRequest {
            position: GridPosition::new(0, 0),
            summary: ResourceNodeVisualSummary::single(
                node_kinds::TIMBER_TREE,
                ResourceNodeStock::new(wood_logs(), 42),
            ),
        });
        let assets = world.resource::<PlaceholderAssets>();

        assert_eq!(spec.root_label, "Tree");
        assert_eq!(spec.mesh, assets.cylinder_mesh);
        assert_eq!(spec.material, assets.forest_material);
        assert!(spec.transform.scale.y > spec.transform.scale.x);
        assert_has_piece(&spec, "Trunk");
        assert_has_piece(&spec, "RootFlare");
        assert_has_piece(&spec, "CanopyCore");
        assert_has_piece(&spec, "CanopyTop");
        assert!(
            spec.pieces
                .iter()
                .all(|piece| !piece.label.starts_with("Apples")),
            "timber trees should not reuse orchard fruit cues"
        );
        assert!(
            spec.pieces.iter().all(|piece| piece.label != "MainTrunk"),
            "timber trees should not reuse fallen-timber log silhouettes"
        );
    }

    #[test]
    fn placeholder_visual_spec_gives_timber_tree_stumps_a_low_cut_profile() {
        let (world, spec) = placeholder_spec_for_test(ResourceNodePlaceholderVisualRequest {
            position: GridPosition::new(0, 0),
            summary: ResourceNodeVisualSummary::single(
                node_kinds::TIMBER_TREE,
                ResourceNodeStock::new(wood_logs(), 0),
            )
            .with_forest_stage(crate::gameplay::world::ForestLifecycleStage::Stump),
        });
        let assets = world.resource::<PlaceholderAssets>();

        assert_eq!(spec.root_label, "Stump");
        assert_eq!(spec.mesh, assets.cylinder_mesh);
        assert_eq!(spec.material, assets.starter_stash_material);
        assert!(spec.transform.scale.y < spec.transform.scale.x);
        assert_has_piece(&spec, "Trunk");
        assert_has_piece(&spec, "CutFace");
        assert_has_piece(&spec, "RootFlare");
        assert!(
            spec.pieces
                .iter()
                .all(|piece| !piece.label.starts_with("Canopy")),
            "stumps should not keep the mature tree canopy silhouette"
        );
    }

    #[test]
    fn placeholder_visual_spec_gives_timber_tree_saplings_a_slim_leafy_profile() {
        let (world, spec) = placeholder_spec_for_test(ResourceNodePlaceholderVisualRequest {
            position: GridPosition::new(0, 0),
            summary: ResourceNodeVisualSummary::single(
                node_kinds::TIMBER_TREE,
                ResourceNodeStock::new(wood_logs(), 0),
            )
            .with_forest_stage(crate::gameplay::world::ForestLifecycleStage::Sapling),
        });
        let assets = world.resource::<PlaceholderAssets>();

        assert_eq!(spec.root_label, "Sapling");
        assert_eq!(spec.mesh, assets.cylinder_mesh);
        assert_eq!(spec.material, assets.forest_material);
        assert!(spec.transform.scale.y > spec.transform.scale.x);
        assert_has_piece(&spec, "Stem");
        assert_has_piece(&spec, "LeafNorth");
        assert_has_piece(&spec, "LeafSouth");
        assert!(
            spec.pieces.iter().all(|piece| piece.label != "CanopyCore"),
            "saplings should stay visibly smaller than mature trees"
        );
    }

    #[test]
    fn placeholder_visual_spec_gives_fishing_spots_posts_and_catch_cues() {
        let (world, spec) = placeholder_spec_for_test(ResourceNodePlaceholderVisualRequest {
            position: GridPosition::new(0, 0),
            summary: ResourceNodeVisualSummary::single(
                node_kinds::FISHING_SPOT,
                ResourceNodeStock::new(raw_fish(), 8),
            ),
        });
        let assets = world.resource::<PlaceholderAssets>();

        assert_eq!(spec.root_label, "Marker");
        assert_eq!(spec.material, assets.starter_stash_material);
        assert_has_piece(&spec, "PostNorth");
        assert_has_piece(&spec, "Crossbar");
        assert_has_piece(&spec, "Catch");
    }

    #[test]
    fn placeholder_visual_spec_gives_carcasses_low_species_specific_profiles() {
        let world = placeholder_test_world(false);
        let assets = world.resource::<PlaceholderAssets>();
        let configs = world.resource::<super::super::super::configs::PlaceholderConfigs>();
        let resource_catalog = world.resource::<ResourceCatalog>();
        let node_catalog = world.resource::<NodeCatalog>();
        let presentation_registry = world.resource::<ResourceNodePresentationRegistry>();
        let wildlife_registry = world.resource::<crate::gameplay::world::WildlifeSpeciesRegistry>();
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let resolver = PlaceholderVisualResolver::new(
            &construction_catalog,
            assets,
            configs,
            resource_catalog,
            node_catalog,
            presentation_registry,
            wildlife_registry,
        );
        let deer = placeholder_visual_spec(
            &ResourceNodePlaceholderVisualRequest {
                position: GridPosition::new(0, 0),
                summary: ResourceNodeVisualSummary::single(
                    node_kinds::DEER_CARCASS,
                    ResourceNodeStock::new(raw_meat(), 10),
                ),
            },
            &resolver,
        )
        .unwrap();
        let pig = placeholder_visual_spec(
            &ResourceNodePlaceholderVisualRequest {
                position: GridPosition::new(0, 0),
                summary: ResourceNodeVisualSummary::single(
                    node_kinds::WILD_PIG_CARCASS,
                    ResourceNodeStock::new(raw_meat(), 12),
                ),
            },
            &resolver,
        )
        .unwrap();

        assert_eq!(deer.root_label, "Carcass");
        assert_eq!(pig.root_label, "Carcass");
        assert_eq!(deer.material, assets.dead_citizen_material);
        assert_eq!(pig.material, assets.dead_citizen_material);
        assert!(deer.transform.scale.y < 0.40);
        assert!(pig.transform.scale.y < 0.44);
        assert_has_piece(&deer, "Body");
        assert_has_piece(&deer, "Head");
        assert_has_piece(&pig, "Hindquarters");
        assert_has_piece(&pig, "Spill");
    }

    #[test]
    fn placeholder_visual_spec_uses_outcrop_shapes_for_stone_harvest_nodes() {
        let (world, spec) = placeholder_spec_for_test(ResourceNodePlaceholderVisualRequest {
            position: GridPosition::new(0, 0),
            summary: ResourceNodeVisualSummary::single(
                node_kinds::STONE_OUTCROP_HARVEST,
                ResourceNodeStock::new(stone(), 52),
            ),
        });
        let assets = world.resource::<PlaceholderAssets>();

        assert_eq!(spec.root_label, "Outcrop");
        assert_eq!(spec.mesh, assets.cuboid_mesh);
        assert_eq!(spec.material, assets.stone_material);
        assert_has_piece(&spec, "GroundContact");
        assert_has_piece(&spec, "QuarryBase");
        assert_has_piece(&spec, "NorthFace");
        assert_has_piece(&spec, "SouthFace");
        assert_has_piece(&spec, "TopShard");
        assert_has_piece(&spec, "WestChip");
        assert_has_piece(&spec, "EastChip");
    }

    #[test]
    fn placeholder_visual_spec_rejects_invalid_kind_resource_pairs() {
        let world = placeholder_test_world(false);
        let assets = world.resource::<PlaceholderAssets>();

        let configs = world.resource::<super::super::super::configs::PlaceholderConfigs>();
        let resource_catalog = world.resource::<ResourceCatalog>();
        let node_catalog = world.resource::<NodeCatalog>();
        let presentation_registry = world.resource::<ResourceNodePresentationRegistry>();
        let wildlife_registry = world.resource::<crate::gameplay::world::WildlifeSpeciesRegistry>();
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let resolver = PlaceholderVisualResolver::new(
            &construction_catalog,
            assets,
            configs,
            resource_catalog,
            node_catalog,
            presentation_registry,
            wildlife_registry,
        );

        let invalid = placeholder_visual_spec(
            &ResourceNodePlaceholderVisualRequest {
                position: GridPosition::new(0, 0),
                summary: ResourceNodeVisualSummary::single(
                    node_kinds::BERRY_BUSH,
                    ResourceNodeStock::new(raw_fish(), 6),
                ),
            },
            &resolver,
        );

        assert!(invalid.is_none());
    }

    #[test]
    fn placeholder_visual_spec_sweeps_all_resource_node_profiles_across_stock_bands() {
        let world = placeholder_test_world(false);
        let assets = world.resource::<PlaceholderAssets>();
        let resource_catalog = world.resource::<ResourceCatalog>();
        let node_catalog = world.resource::<NodeCatalog>();
        let presentation_registry = world.resource::<ResourceNodePresentationRegistry>();
        let wildlife_registry = world.resource::<crate::gameplay::world::WildlifeSpeciesRegistry>();
        let position = GridPosition::new(3, 5);
        let stock_bands = [1, 8, 64];
        let cases = [
            (node_kinds::LOOSE_PILE, sticks()),
            (node_kinds::LOOSE_PILE, raw_fish()),
            (node_kinds::LOOSE_PILE, stone()),
            (node_kinds::LOOSE_PILE, wood_logs()),
            (node_kinds::LOOSE_PILE, wooden_harpoon()),
            (node_kinds::APPLE_TREE, apples()),
            (node_kinds::BERRY_BUSH, berries()),
            (node_kinds::WILD_BARLEY_PATCH, barley_sheaf()),
            (node_kinds::FISHING_SPOT, raw_fish()),
            (node_kinds::STICK_SCRUB, sticks()),
            (node_kinds::FALLEN_TIMBER, wood_logs()),
            (node_kinds::TIMBER_TREE, wood_logs()),
            (node_kinds::STONE_OUTCROP_HARVEST, stone()),
            (node_kinds::DEER_CARCASS, raw_meat()),
            (node_kinds::WILD_PIG_CARCASS, raw_meat()),
        ];

        for (kind, resource) in cases {
            let mut previous_height = 0.0;

            for remaining in stock_bands {
                let stock = ResourceNodeStock::new(resource, remaining);
                let summary = ResourceNodeVisualSummary::single(kind, stock);
                let configs = world.resource::<super::super::super::configs::PlaceholderConfigs>();
                let construction_catalog =
                    crate::gameplay::construction::test_construction_catalog();
                let resolver = PlaceholderVisualResolver::new(
                    &construction_catalog,
                    assets,
                    configs,
                    resource_catalog,
                    node_catalog,
                    presentation_registry,
                    wildlife_registry,
                );
                let spec = placeholder_visual_spec(
                    &ResourceNodePlaceholderVisualRequest {
                        position,
                        summary: summary.clone(),
                    },
                    &resolver,
                )
                .expect("canonical resource-node request should resolve");
                let expected_transform = resource_node_visual_transform(position, &summary);

                assert_eq!(spec.root_label, resource_node_root_label(&summary));
                assert_eq!(spec.mesh, resource_node_root_mesh(assets, &summary));
                assert_eq!(spec.material, resource_node_material(assets, &summary));
                assert_eq!(spec.transform.translation, expected_transform.translation);
                assert_eq!(spec.transform.scale, expected_transform.scale);
                assert!(!spec.pieces.is_empty());
                assert!(spec.transform.scale.y >= previous_height);
                previous_height = spec.transform.scale.y;

                let ground_contact = spec
                    .pieces
                    .iter()
                    .find(|piece| piece.label == "GroundContact")
                    .expect("every resource-node profile should include a ground-contact helper");
                assert_eq!(ground_contact.mesh, assets.disk_mesh);
                assert_eq!(ground_contact.material, assets.ground_contact_material);
                assert!(ground_contact.transform.translation.y <= 0.05);
                assert!(ground_contact.transform.scale.x > 0.0);
                assert!(ground_contact.transform.scale.z > 0.0);
                assert!(spec.pieces.iter().all(|piece| !piece.label.is_empty()));
            }
        }
    }

    #[test]
    fn placeholder_visual_spec_uses_primary_facet_visuals_and_keeps_secondary_resources_in_metadata()
     {
        let world = placeholder_test_world(false);
        let assets = world.resource::<PlaceholderAssets>();
        let resource_catalog = world.resource::<ResourceCatalog>();
        let node_catalog = world.resource::<NodeCatalog>();
        let presentation_registry = world.resource::<ResourceNodePresentationRegistry>();
        let wildlife_registry = world.resource::<crate::gameplay::world::WildlifeSpeciesRegistry>();
        let summary = ResourceNodeVisualSummary::try_from_stocks(
            node_kinds::APPLE_TREE,
            [
                ResourceNodeStock::new(apples(), 6),
                ResourceNodeStock::new(sticks(), 4),
            ],
        )
        .unwrap();

        let configs = world.resource::<super::super::super::configs::PlaceholderConfigs>();
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let resolver = PlaceholderVisualResolver::new(
            &construction_catalog,
            assets,
            configs,
            resource_catalog,
            node_catalog,
            presentation_registry,
            wildlife_registry,
        );
        let spec = placeholder_visual_spec(
            &ResourceNodePlaceholderVisualRequest {
                position: GridPosition::new(2, 4),
                summary: summary.clone(),
            },
            &resolver,
        )
        .unwrap();

        assert_eq!(summary.resources(), vec![apples(), sticks()]);
        assert_eq!(spec.root_label, resource_node_root_label(&summary));
        assert_eq!(spec.mesh, resource_node_root_mesh(assets, &summary));
        assert_eq!(spec.material, resource_node_material(assets, &summary));
    }
}
