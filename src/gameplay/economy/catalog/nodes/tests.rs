mod compile;
mod facets;
mod forest_lifecycle;

use super::*;
use crate::gameplay::catalog::vanilla_ids::{loose_pile_visuals, node_kinds};
use crate::gameplay::economy::test_support::{
    authored_facet, test_node_catalog, test_node_presentation_family,
};
use crate::gameplay::economy::{
    AuthoredRenewalSpec, HarvestAccessRuleRegistry, ResourceId, test_id, test_resource_catalog,
};
use crate::gameplay::world::GameTimeDuration;

fn presentation_family(key: &str) -> ResourceNodePresentationFamily {
    test_node_presentation_family(key)
}

fn apples() -> ResourceId {
    test_id("apples")
}

fn berries() -> ResourceId {
    test_id("berries")
}

fn barley_sheaf() -> ResourceId {
    test_id("barley_sheaf")
}

fn primitive_knife() -> ResourceId {
    test_id("primitive_knife")
}

fn raw_fish() -> ResourceId {
    test_id("raw_fish")
}

fn raw_meat() -> ResourceId {
    test_id("raw_meat")
}

fn sticks() -> ResourceId {
    test_id("sticks")
}

fn stone() -> ResourceId {
    test_id("stone")
}

fn wooden_harpoon() -> ResourceId {
    test_id("wooden_harpoon")
}

fn wood_logs() -> ResourceId {
    test_id("wood_logs")
}

#[test]
fn timber_tree_has_forest_lifecycle_policy_with_expected_total_duration() {
    use crate::gameplay::catalog::vanilla_ids::node_kinds;

    let catalogs = crate::gameplay::catalog::load_gameplay_catalogs_from_assets()
        .expect("catalogs should load");
    let definition = catalogs.node_catalog.definition(node_kinds::TIMBER_TREE);
    let policy = definition
        .forest_lifecycle_policy()
        .expect("timber_tree should have a forest lifecycle policy");
    let respawn = definition
        .whole_node_respawn_policy()
        .expect("timber_tree should preserve its whole-node respawn bridge");

    assert_eq!(
        policy.total_duration(),
        GameTimeDuration::from_hours(168),
        "stump + sapling durations should sum to the 168h baseline"
    );
    assert_eq!(
        policy.total_duration(),
        respawn.respawn_delay(),
        "forest lifecycle total duration should match the whole-node respawn bridge"
    );
}

#[test]
fn non_forest_nodes_do_not_have_forest_lifecycle_policy() {
    use crate::gameplay::catalog::vanilla_ids::node_kinds;

    let catalogs = crate::gameplay::catalog::load_gameplay_catalogs_from_assets()
        .expect("catalogs should load");
    let node_catalog = &catalogs.node_catalog;

    for kind in [
        node_kinds::BERRY_BUSH,
        node_kinds::WILD_BARLEY_PATCH,
        node_kinds::FISHING_SPOT,
        node_kinds::STICK_SCRUB,
    ] {
        assert!(
            node_catalog
                .definition(kind)
                .forest_lifecycle_policy()
                .is_none(),
            "{} should not have a forest lifecycle policy",
            node_catalog.key(kind)
        );
    }
}

#[test]
fn wood_family_nodes_use_explicit_forest_wood_lifecycle_membership() {
    let catalogs = crate::gameplay::catalog::load_gameplay_catalogs_from_assets()
        .expect("catalogs should load");
    let node_catalog = &catalogs.node_catalog;

    let apple_tree = node_catalog.definition(node_kinds::APPLE_TREE);
    let timber_tree = node_catalog.definition(node_kinds::TIMBER_TREE);
    let fallen_timber = node_catalog.definition(node_kinds::FALLEN_TIMBER);
    let stick_scrub = node_catalog.definition(node_kinds::STICK_SCRUB);

    assert_eq!(
        apple_tree
            .forest_wood_lifecycle()
            .map(|membership| (membership.family_id(), membership.layer())),
        Some(("orchard_tree", ForestWoodLifecycleLayer::LivingTree))
    );
    assert_eq!(
        timber_tree
            .forest_wood_lifecycle()
            .map(|membership| (membership.family_id(), membership.layer())),
        Some(("temperate_woodland", ForestWoodLifecycleLayer::LivingTree))
    );
    assert_eq!(
        fallen_timber
            .forest_wood_lifecycle()
            .map(|membership| (membership.family_id(), membership.layer())),
        Some(("temperate_woodland", ForestWoodLifecycleLayer::FallenTimber))
    );
    assert_eq!(
        stick_scrub
            .forest_wood_lifecycle()
            .map(|membership| (membership.family_id(), membership.layer())),
        Some(("temperate_woodland", ForestWoodLifecycleLayer::StickScrub))
    );
    assert!(
        fallen_timber
            .forest_wood_lifecycle()
            .is_some_and(|membership| membership.is_low_tech_salvage())
    );
    assert!(
        stick_scrub
            .forest_wood_lifecycle()
            .is_some_and(|membership| membership.is_low_tech_salvage())
    );
}
