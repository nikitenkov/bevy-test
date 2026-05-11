use std::time::Duration;

use super::super::support::bootstrap::bootstrapped_scenario_app;
use super::super::support::runtime::GameplayStepDriver;
use super::super::support::snapshots::resource_nodes;
use crate::gameplay::economy::{ResourceNodeStock, SeasonalNodeStatus};
use crate::gameplay::world::scenario_ids;
use crate::gameplay::world::{
    ForestLifecycleStage, GameTime, PendingWholeNodeRespawn, ResourceNode, ResourceNodeKind,
    Season, WorldSeasonState,
};
use crate::prelude::*;

#[test]
fn guided_opening_starts_in_autumn_and_winter_dormancy_hits_berry_bushes() {
    let mut app = bootstrapped_scenario_app(scenario_ids::GUIDED_OPENING);
    assert_eq!(
        app.world().resource::<WorldSeasonState>().current(),
        Season::Autumn
    );

    GameplayStepDriver::new(&mut app).run_authoritative_fixed_steps(180, Duration::from_secs(1));

    assert_eq!(
        app.world().resource::<WorldSeasonState>().current(),
        Season::Winter
    );

    let mut berry_dormant = 0;
    let mut apple_tree_dormant = 0;
    let mut winter_fishing_stock = 0;
    let mut barley_dormant = 0;
    let world = app.world_mut();
    let node_catalog = crate::gameplay::economy::test_support::test_node_catalog();
    let mut query = world.query_filtered::<(Entity, &ResourceNodeKind), With<ResourceNode>>();
    let nodes = query
        .iter(world)
        .map(|(entity, kind)| (entity, *kind))
        .collect::<Vec<_>>();
    for (entity, kind) in nodes {
        let definition = kind.definition(&node_catalog);
        if definition.has_role(node_roles::ORCHARD_SOURCE) {
            let source = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
                world,
                |resolver| resolver.harvest_source_state_for_resource(entity, test_id("apples")),
            )
            .expect("orchard source should expose an apple facet");
            let stock = source.primary_facet().stock();
            let seasonal_state = source.primary_facet().seasonal_state();
            assert_eq!(stock.resource(), test_id("apples"));
            assert_eq!(stock.remaining(), 0);
            assert_eq!(
                seasonal_state.map(|state| state.status()),
                Some(SeasonalNodeStatus::Dormant)
            );
            apple_tree_dormant += 1;
        } else if definition.has_role(node_roles::BERRY_SOURCE) {
            let source = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
                world,
                |resolver| resolver.harvest_source_state_for_resource(entity, test_id("berries")),
            )
            .expect("berry source should expose a berry facet");
            let stock = source.primary_facet().stock();
            let seasonal_state = source.primary_facet().seasonal_state();
            assert_eq!(stock.remaining(), 0);
            assert_eq!(
                seasonal_state.map(|state| state.status()),
                Some(SeasonalNodeStatus::Dormant)
            );
            berry_dormant += 1;
        } else if definition.has_role(node_roles::FISHING_SOURCE) {
            let source = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
                world,
                |resolver| resolver.harvest_source_state_for_resource(entity, test_id("raw_fish")),
            )
            .expect("fishing source should expose a fish facet");
            let stock = source.primary_facet().stock();
            let seasonal_state = source.primary_facet().seasonal_state();
            assert_ne!(
                seasonal_state.map(|state| state.status()),
                Some(SeasonalNodeStatus::Dormant)
            );
            winter_fishing_stock += stock.remaining();
        } else if definition.has_role(node_roles::GRAIN_SOURCE) {
            let source = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
                world,
                |resolver| {
                    resolver.harvest_source_state_for_resource(entity, test_id("barley_sheaf"))
                },
            )
            .expect("grain source should expose a barley-sheaf facet");
            let stock = source.primary_facet().stock();
            let seasonal_state = source.primary_facet().seasonal_state();
            assert_eq!(stock.resource(), test_id("barley_sheaf"));
            assert_eq!(stock.remaining(), 0);
            assert_eq!(
                seasonal_state.map(|state| state.status()),
                Some(SeasonalNodeStatus::Dormant)
            );
            barley_dormant += 1;
        } else if !(definition.has_role(node_roles::LOOSE_PILE)
            || definition.has_role(node_roles::RENEWABLE_MATERIAL_SOURCE)
            || definition.has_role(node_roles::TIMBER_SOURCE)
            || definition.has_role(node_roles::STONE_SOURCE)
            || definition.has_role(node_roles::CARCASS_SOURCE))
        {
            panic!("unexpected guided opening node kind index {}", kind.raw());
        }
    }

    assert_eq!(apple_tree_dormant, 1);
    assert_eq!(berry_dormant, 7);
    assert!(winter_fishing_stock > 0);
    assert_eq!(barley_dormant, 7);
}

#[test]
fn guided_opening_apple_tree_enters_stump_recovery_when_stick_facet_is_depleted() {
    let mut app = bootstrapped_scenario_app(scenario_ids::GUIDED_OPENING);
    let world = app.world_mut();
    let current_time = *world.resource::<GameTime>();
    let apple_tree_kind = crate::gameplay::economy::test_support::test_node_kind("apple_tree");
    let apple_tree = world
        .query::<(Entity, &ResourceNodeKind)>()
        .iter(world)
        .find_map(|(entity, kind)| (*kind == apple_tree_kind).then_some(entity))
        .expect("guided opening should seed one apple tree");
    let facets =
        crate::gameplay::world::testing::harvest::with_harvest_source_resolver(world, |resolver| {
            resolver.harvest_source_facets_state(apple_tree)
        })
        .expect("apple tree should expose harvest facets");
    let stick_facet = facets
        .facets()
        .iter()
        .copied()
        .find(|facet| facet.resource() == test_id("sticks"))
        .expect("apple tree should expose a stick facet")
        .entity();
    world
        .entity_mut(stick_facet)
        .insert(ResourceNodeStock::new(test_id("sticks"), 0));

    app.update();

    let pending = {
        let world = app.world_mut();
        world
            .query::<&PendingWholeNodeRespawn>()
            .single(world)
            .cloned()
            .expect("depleted stick facet should start stump recovery")
    };
    let stump = pending
        .predecessor_stump()
        .expect("apple tree recovery should keep a stump predecessor");
    assert_eq!(
        pending.respawn_forest_stage(),
        Some(ForestLifecycleStage::Sapling)
    );
    assert_eq!(
        pending.due_time(),
        current_time.advance_by_duration(crate::gameplay::world::GameTimeDuration::from_hours(84))
    );
    assert_eq!(
        app.world().get::<ForestLifecycleStage>(stump),
        Some(&ForestLifecycleStage::Stump)
    );
    assert!(
        app.world()
            .get::<crate::gameplay::world::HarvestFacets>(stump)
            .is_none(),
        "stump should not keep mature harvest facets"
    );
}

#[test]
fn guided_opening_seasonal_nodes_leave_winter_dormancy_when_spring_returns() {
    let mut app = bootstrapped_scenario_app(scenario_ids::GUIDED_OPENING);

    GameplayStepDriver::new(&mut app).run_authoritative_fixed_steps(360, Duration::from_secs(1));

    let season_state = *app.world().resource::<WorldSeasonState>();
    assert_eq!(season_state.current(), Season::Spring);
    assert_eq!(season_state.next_season(), Season::Summer);

    let world = app.world_mut();
    let node_catalog = crate::gameplay::economy::test_support::test_node_catalog();
    let mut spring_apple_trees = 0;
    let mut spring_berry_bushes = 0;
    let mut spring_fishing_spots = 0;

    for snapshot in resource_nodes(world) {
        let definition = snapshot.kind.definition(&node_catalog);
        if definition.has_role(node_roles::ORCHARD_SOURCE) {
            let apple_facet = snapshot
                .facets
                .iter()
                .find(|facet| facet.stock.resource() == test_id("apples"))
                .expect("apple tree should expose an apple facet");
            assert_ne!(
                apple_facet.seasonal_state.map(|state| state.status()),
                Some(SeasonalNodeStatus::Dormant)
            );
            spring_apple_trees += 1;
        } else if definition.has_role(node_roles::BERRY_SOURCE) {
            let berry_facet = snapshot
                .facets
                .iter()
                .find(|facet| facet.stock.resource() == test_id("berries"))
                .expect("berry bush should expose a berry facet");
            assert_ne!(
                berry_facet.seasonal_state.map(|state| state.status()),
                Some(SeasonalNodeStatus::Dormant)
            );
            spring_berry_bushes += 1;
        } else if definition.has_role(node_roles::FISHING_SOURCE) {
            let fish_facet = snapshot
                .facets
                .iter()
                .find(|facet| facet.stock.resource() == test_id("raw_fish"))
                .expect("fishing spot should expose a raw fish facet");
            assert_ne!(
                fish_facet.seasonal_state.map(|state| state.status()),
                Some(SeasonalNodeStatus::Dormant)
            );
            spring_fishing_spots += 1;
        }
    }

    assert_eq!(spring_apple_trees, 1);
    assert_eq!(spring_berry_bushes, 7);
    assert_eq!(spring_fishing_spots, 6);
}
