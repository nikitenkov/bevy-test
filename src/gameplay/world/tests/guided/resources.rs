use super::super::support::bootstrap::bootstrapped_scenario_app;
use super::fixtures::{setup_renewable_food_test, validate_fishing_spot, validate_fruit_node};
use crate::gameplay::catalog::vanilla_ids::node_kinds;
use crate::gameplay::world::scenario_ids;
use crate::gameplay::world::{
    ForestLifecycleStage, ResourceNode, ResourceNodeKind, WholeNodeRespawnTemplate,
};
use crate::prelude::*;

#[test]
fn guided_opening_seeds_renewable_food_nodes_with_valid_access() {
    let (mut app, navigation, mut query) = setup_renewable_food_test();
    let world = app.world_mut();
    let node_catalog = crate::gameplay::economy::test_support::test_node_catalog();

    let nodes = query
        .iter(world)
        .map(|(entity, kind, position)| (entity, *kind, *position))
        .collect::<Vec<_>>();

    let mut apple_trees = 0;
    let mut berry_bushes = 0;
    let mut fishing_spots = 0;

    for (entity, kind, position) in nodes {
        let definition = kind.definition(&node_catalog);
        if definition.has_role(node_roles::ORCHARD_SOURCE) {
            apple_trees += 1;
            validate_fruit_node(world, &navigation, entity, position, test_id("apples"));
            assert!(definition.occupies_cell());
            assert_eq!(
                world.get::<ForestLifecycleStage>(entity),
                Some(&ForestLifecycleStage::Mature)
            );
            assert!(
                world.get::<WholeNodeRespawnTemplate>(entity).is_some(),
                "apple tree should bootstrap with whole-node respawn data"
            );
        } else if definition.has_role(node_roles::BERRY_SOURCE) {
            berry_bushes += 1;
            validate_fruit_node(world, &navigation, entity, position, test_id("berries"));
        } else if definition.has_role(node_roles::FISHING_SOURCE) {
            fishing_spots += 1;
            validate_fishing_spot(world, &navigation, entity, position);
        } else if definition.has_role(node_roles::GRAIN_SOURCE) {
        } else if !(definition.has_role(node_roles::LOOSE_PILE)
            || definition.has_role(node_roles::RENEWABLE_MATERIAL_SOURCE)
            || definition.has_role(node_roles::TIMBER_SOURCE)
            || definition.has_role(node_roles::STONE_SOURCE)
            || definition.has_role(node_roles::CARCASS_SOURCE))
        {
            panic!("unexpected guided opening node kind index {}", kind.raw());
        }
    }

    assert_eq!(apple_trees, 1);
    assert_eq!(berry_bushes, 7);
    assert_eq!(fishing_spots, 6);
}

#[test]
fn guided_opening_material_nodes_use_world_fixture_kinds() {
    let mut app = bootstrapped_scenario_app(scenario_ids::GUIDED_OPENING);
    let world = app.world_mut();
    let node_catalog = crate::gameplay::economy::test_support::test_node_catalog();
    let mut stick_scrubs = 0;
    let mut fallen_timber = 0;
    let mut live_timber_trees = 0;
    let mut stone_outcrops = 0;
    let mut woodcutting_sources = 0;
    let mut wild_barley_patches = 0;
    let mut barley_sheaf_stock = 0;
    let mut query = world.query_filtered::<(Entity, &ResourceNodeKind), With<ResourceNode>>();
    let nodes = query
        .iter(world)
        .map(|(entity, kind)| (entity, *kind))
        .collect::<Vec<_>>();
    for (entity, kind) in nodes {
        if kind == node_kinds::FALLEN_TIMBER {
            fallen_timber += 1;
        }
        if kind == node_kinds::TIMBER_TREE {
            live_timber_trees += 1;
            let definition = kind.definition(&node_catalog);
            assert!(definition.occupies_cell());
        }
        let definition = kind.definition(&node_catalog);
        if definition.has_role(node_roles::RENEWABLE_MATERIAL_SOURCE) {
            let source = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
                world,
                |resolver| resolver.harvest_source_state_for_resource(entity, test_id("sticks")),
            )
            .expect("renewable material source should expose a stick facet");
            let stock = source.primary_facet().stock();
            assert_eq!(stock.resource(), test_id("sticks"));
            assert!(
                source.primary_facet().renewal().is_some(),
                "renewable material source should replenish"
            );
            stick_scrubs += 1;
        } else if definition.has_role(node_roles::TIMBER_SOURCE) {
            let source = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
                world,
                |resolver| resolver.harvest_source_state_for_resource(entity, test_id("wood_logs")),
            )
            .expect("timber source should expose a wood-log facet");
            let stock = source.primary_facet().stock();
            assert_eq!(stock.resource(), test_id("wood_logs"));
            assert!(
                source.primary_facet().renewal().is_none(),
                "timber source should be finite"
            );
            if definition.has_role(node_roles::WOODCUTTING_SOURCE) {
                let respawn_template = world
                    .entity(entity)
                    .get::<WholeNodeRespawnTemplate>()
                    .expect("live timber trees should preserve respawn templates");
                assert_eq!(
                    respawn_template.policy(),
                    crate::gameplay::economy::WholeNodeRespawnPolicy::new(
                        GameTimeDuration::from_hours(168)
                    )
                );
                assert_eq!(respawn_template.facet_templates().len(), 1);
                assert_eq!(
                    respawn_template.facet_templates()[0].stock,
                    source.primary_facet().stock()
                );
                woodcutting_sources += 1;
            }
        } else if definition.has_role(node_roles::STONE_SOURCE) {
            let source = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
                world,
                |resolver| resolver.harvest_source_state_for_resource(entity, test_id("stone")),
            )
            .expect("stone source should expose a stone facet");
            let stock = source.primary_facet().stock();
            assert_eq!(stock.resource(), test_id("stone"));
            assert!(
                source.primary_facet().renewal().is_none(),
                "stone sources should be finite"
            );
            stone_outcrops += 1;
        } else if definition.has_role(node_roles::GRAIN_SOURCE) {
            let source = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
                world,
                |resolver| {
                    resolver.harvest_source_state_for_resource(entity, test_id("barley_sheaf"))
                },
            )
            .expect("grain source should expose a barley-sheaf facet");
            let stock = source.primary_facet().stock();
            assert_eq!(stock.resource(), test_id("barley_sheaf"));
            assert!(
                source.primary_facet().renewal().is_none(),
                "grain sources should rely on annual restock rather than ordinary renewal"
            );
            wild_barley_patches += 1;
            barley_sheaf_stock += stock.remaining();
        } else if !(definition.has_role(node_roles::LOOSE_PILE)
            || definition.has_role(node_roles::ORCHARD_SOURCE)
            || definition.has_role(node_roles::BERRY_SOURCE)
            || definition.has_role(node_roles::FISHING_SOURCE)
            || definition.has_role(node_roles::CARCASS_SOURCE))
        {
            panic!("unexpected guided opening node kind index {}", kind.raw());
        }
    }

    assert_eq!(stick_scrubs, 6);
    assert_eq!(fallen_timber, 1);
    assert_eq!(live_timber_trees, 57);
    assert_eq!(stone_outcrops, 4);
    assert_eq!(woodcutting_sources, 57);
    assert_eq!(wild_barley_patches, 7);
    assert_eq!(barley_sheaf_stock, 54);
}
