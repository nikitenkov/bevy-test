use super::*;

#[test]
fn resource_selector_explicit_semantics() {
    use super::ResourceSelector::{Any, Exact};

    assert!(Exact(apples()).accepts(apples()));
    assert!(!Exact(apples()).accepts(sticks()));
    assert!(!Exact(apples()).accepts(berries()));

    assert!(Any.accepts(apples()));
    assert!(Any.accepts(sticks()));
    assert!(Any.accepts(berries()));
    assert!(Any.accepts(stone()));

    assert_eq!(Exact(apples()).resource(), Some(apples()));
    assert_eq!(Any.resource(), None);
}

#[test]
fn loose_pile_wildcard_accepts_any_resource() {
    let node_catalog = test_node_catalog();
    let loose_pile = node_kinds::LOOSE_PILE.definition(&node_catalog);

    assert!(loose_pile.accepts_resource(apples()));
    assert!(loose_pile.accepts_resource(sticks()));
    assert!(loose_pile.accepts_resource(stone()));
    assert!(loose_pile.accepts_resource(raw_meat()));

    assert!(loose_pile.facet_definition_for_resource(apples()).is_some());
    assert!(loose_pile.facet_definition_for_resource(sticks()).is_some());
    assert!(loose_pile.facet_definition_for_resource(stone()).is_some());

    let facet = loose_pile.facet_definition_for_resource(apples()).unwrap();
    assert!(matches!(facet.resource(), ResourceSelector::Any));
}

#[test]
fn exact_resource_nodes_only_accept_specific_resources() {
    let node_catalog = test_node_catalog();
    let berry_bush = node_kinds::BERRY_BUSH.definition(&node_catalog);

    assert!(berry_bush.accepts_resource(berries()));
    assert!(!berry_bush.accepts_resource(apples()));
    assert!(!berry_bush.accepts_resource(sticks()));

    assert!(
        berry_bush
            .facet_definition_for_resource(berries())
            .is_some()
    );
    assert!(berry_bush.facet_definition_for_resource(apples()).is_none());

    let facet = berry_bush.facet_definition_for_resource(berries()).unwrap();
    assert_eq!(facet.resource(), ResourceSelector::Exact(berries()));
}

#[test]
fn wild_barley_patch_only_accepts_barley_sheaf() {
    let node_catalog = test_node_catalog();
    let wild_barley_patch = node_kinds::WILD_BARLEY_PATCH.definition(&node_catalog);

    assert!(wild_barley_patch.accepts_resource(barley_sheaf()));
    assert!(!wild_barley_patch.accepts_resource(berries()));
    assert!(!wild_barley_patch.accepts_resource(sticks()));

    assert!(
        wild_barley_patch
            .facet_definition_for_resource(barley_sheaf())
            .is_some()
    );
    assert!(
        wild_barley_patch
            .facet_definition_for_resource(berries())
            .is_none()
    );

    let facet = wild_barley_patch
        .facet_definition_for_resource(barley_sheaf())
        .unwrap();
    assert_eq!(facet.resource(), ResourceSelector::Exact(barley_sheaf()));
}

#[test]
fn apple_tree_mixed_facets_accept_appropriate_resources() {
    let node_catalog = test_node_catalog();
    let apple_tree = node_kinds::APPLE_TREE.definition(&node_catalog);

    assert!(apple_tree.accepts_resource(apples()));
    assert!(apple_tree.accepts_resource(sticks()));
    assert!(!apple_tree.accepts_resource(berries()));

    let apples_facet = apple_tree.facet_definition_for_resource(apples()).unwrap();
    assert_eq!(apples_facet.resource(), ResourceSelector::Exact(apples()));
    assert!(apples_facet.seasonal_profile().is_some());

    let sticks_facet = apple_tree.facet_definition_for_resource(sticks()).unwrap();
    assert_eq!(sticks_facet.resource(), ResourceSelector::Exact(sticks()));
    assert!(sticks_facet.seasonal_profile().is_none());
}

#[test]
fn exact_facet_lookup_requires_exact_match() {
    let node_catalog = test_node_catalog();
    let apple_tree = node_kinds::APPLE_TREE.definition(&node_catalog);

    assert!(
        apple_tree
            .exact_facet_definition_for_resource(apples())
            .is_some()
    );
    assert!(
        apple_tree
            .exact_facet_definition_for_resource(sticks())
            .is_some()
    );
    assert!(
        apple_tree
            .exact_facet_definition_for_resource(berries())
            .is_none()
    );

    let loose_pile = node_kinds::LOOSE_PILE.definition(&node_catalog);
    assert!(
        loose_pile
            .exact_facet_definition_for_resource(apples())
            .is_none()
    );
    assert!(
        loose_pile
            .exact_facet_definition_for_resource(sticks())
            .is_none()
    );
}
