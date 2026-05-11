use std::time::Duration;

use bevy::time::Fixed;

use crate::gameplay::catalog::test_resource_taxonomy_query_service;
use crate::gameplay::catalog::vanilla_ids::{node_kinds, resource_semantics};
use crate::gameplay::configure_gameplay_schedule;
use crate::gameplay::construction::install_workstation_buffer_entities;
use crate::gameplay::construction::workstation::{
    WorkstationBuffers, workstation_buffers_snapshot,
};
use crate::gameplay::economy::catalog::nodes::ForestLifecyclePolicy;
use crate::gameplay::economy::test_support::{
    ResourceCatalogAsset, ResourceDefinitionAssetTestExt, authored_facet,
    berry_bush as test_berry_bush, fishing_spot as test_fishing_spot, resource_asset,
    test_node_catalog,
};
use crate::gameplay::economy::*;
use crate::gameplay::settlement::{
    BelongsToSettlement, ResourceSummary, SettlementId, SettlementStorageSummary,
};
use crate::gameplay::testing::fixtures::OwnershipGraphBuilder;
use crate::gameplay::testing::runtime::{advance_fixed_time, run_update_step};
use crate::gameplay::world::{self, GameTime, GameTimeConfig, GameTimeDuration};
use crate::prelude::ResourceAmount;

fn is_consumable_food(catalog: &ResourceCatalog, resource: ResourceId) -> bool {
    test_resource_taxonomy_query_service().is_consumable_food(catalog, resource)
}

fn is_directly_consumable_food(catalog: &ResourceCatalog, resource: ResourceId) -> bool {
    test_resource_taxonomy_query_service().is_directly_consumable_food(catalog, resource)
}

fn is_immediate_edible_food(catalog: &ResourceCatalog, resource: ResourceId) -> bool {
    test_resource_taxonomy_query_service().is_immediate_edible_food(catalog, resource)
}

fn is_food_source(catalog: &ResourceCatalog, resource: ResourceId) -> bool {
    test_resource_taxonomy_query_service().is_food_source(catalog, resource)
}

fn has_food_source_role(catalog: &ResourceCatalog, resource: ResourceId) -> bool {
    test_resource_taxonomy_query_service().has_food_source_role(catalog, resource)
}

fn is_world_harvest(catalog: &ResourceCatalog, resource: ResourceId) -> bool {
    test_resource_taxonomy_query_service().is_world_harvest(catalog, resource)
}

fn is_stable_food(catalog: &ResourceCatalog, resource: ResourceId) -> bool {
    test_resource_taxonomy_query_service().is_stable_food(catalog, resource)
}

fn has_convertible_food_potential(catalog: &ResourceCatalog, resource: ResourceId) -> bool {
    test_resource_taxonomy_query_service().has_convertible_food_potential(catalog, resource)
}

#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
struct ObservedEconomyTick {
    time: GameTime,
    season: world::Season,
}

fn observe_economy_tick(tick: EconomyTickContext, mut observed: ResMut<ObservedEconomyTick>) {
    *observed = ObservedEconomyTick {
        time: tick.current_time(),
        season: tick.current_season(),
    };
}

#[test]
fn resource_catalog_exposes_tier_one_food_families_and_food_semantics() {
    let catalog = test_resource_catalog();

    for resource in catalog.iter() {
        let definition = catalog.definition(resource);
        assert_eq!(catalog.label(resource), definition.label);
        assert_eq!(catalog.compact_label(resource), definition.compact_label());
        assert_eq!(catalog.summary_label(resource), definition.summary_label());
        assert_eq!(catalog.resolve(catalog.key(resource)), Ok(resource));
    }

    assert_eq!(
        catalog.family(test_id("raw_fish")),
        ResourceFamily::from_authored_key("food")
    );
    assert!(!is_consumable_food(&catalog, test_id("raw_fish")));
    assert_eq!(
        catalog.family(test_id("dried_meat")),
        ResourceFamily::from_authored_key("food")
    );
    assert!(is_consumable_food(&catalog, test_id("dried_meat")));
    assert!(catalog.has_semantic(test_id("dried_meat"), resource_semantics::PRESERVED_EDIBLE));
    assert!(catalog.has_semantic(test_id("berries"), resource_semantics::FRESH_EDIBLE));
    assert_eq!(
        catalog.family(test_id("wooden_harpoon")),
        ResourceFamily::from_authored_key("tool")
    );
    assert_eq!(
        catalog.family(test_id("barley_sheaf")),
        ResourceFamily::from_authored_key("food")
    );
    assert!(is_consumable_food(&catalog, test_id("barley_sheaf")));
    assert!(is_directly_consumable_food(
        &catalog,
        test_id("barley_sheaf")
    ));
    assert!(!is_immediate_edible_food(&catalog, test_id("barley_sheaf")));
    assert!(catalog.has_semantic(
        test_id("barley_sheaf"),
        resource_semantics::LAST_RESORT_EDIBLE
    ));
    assert!(!catalog.has_semantic(test_id("barley_sheaf"), resource_semantics::RAW_INGREDIENT));
}

#[test]
fn economy_tick_context_uses_game_time_when_available() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.init_resource::<Time<Fixed>>();
    app.init_resource::<GameTimeConfig>();
    app.insert_resource(GameTime::new(3, world::Season::Summer, 12, 6));
    app.insert_resource(world::WorldSeasonState::new(world::Season::Summer));
    app.insert_resource(ObservedEconomyTick {
        time: GameTime::default(),
        season: world::Season::Autumn,
    });
    app.add_systems(FixedUpdate, observe_economy_tick);

    advance_fixed_time(app.world_mut(), Duration::from_secs(2));
    app.world_mut().run_schedule(FixedUpdate);

    assert_eq!(
        app.world().resource::<ObservedEconomyTick>(),
        &ObservedEconomyTick {
            time: GameTime::new(3, world::Season::Summer, 12, 6),
            season: world::Season::Summer,
        }
    );
}

#[test]
fn economy_tick_context_reads_inserted_default_game_time_with_world_season_state() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.init_resource::<Time<Fixed>>();
    app.init_resource::<GameTimeConfig>();
    app.insert_resource(GameTime::default());
    app.insert_resource(world::WorldSeasonState::new(world::Season::Autumn));
    app.insert_resource(ObservedEconomyTick {
        time: GameTime::default(),
        season: world::Season::Spring,
    });
    app.add_systems(FixedUpdate, observe_economy_tick);

    advance_fixed_time(app.world_mut(), Duration::from_secs(2));
    app.world_mut().run_schedule(FixedUpdate);

    assert_eq!(
        app.world().resource::<ObservedEconomyTick>(),
        &ObservedEconomyTick {
            time: GameTime::default(),
            season: world::Season::Autumn,
        }
    );
}

#[test]
fn economy_tick_context_derives_season_from_game_time_not_cached_world_season_state() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.init_resource::<Time<Fixed>>();
    app.init_resource::<GameTimeConfig>();
    app.insert_resource(GameTime::new(2, world::Season::Winter, 5, 8));
    app.insert_resource(world::WorldSeasonState::new(world::Season::Autumn));
    app.insert_resource(ObservedEconomyTick {
        time: GameTime::default(),
        season: world::Season::Spring,
    });
    app.add_systems(FixedUpdate, observe_economy_tick);

    advance_fixed_time(app.world_mut(), Duration::from_secs(2));
    app.world_mut().run_schedule(FixedUpdate);

    assert_eq!(
        app.world().resource::<ObservedEconomyTick>(),
        &ObservedEconomyTick {
            time: GameTime::new(2, world::Season::Winter, 5, 8),
            season: world::Season::Winter,
        }
    );
}

#[test]
fn authored_resource_node_definitions_pin_shared_runtime_contracts() {
    let node_catalog = test_node_catalog();
    let apple_tree = node_kinds::APPLE_TREE.definition(&node_catalog);
    let apples = authored_facet(apple_tree, test_id("apples"));
    let sticks = authored_facet(apple_tree, test_id("sticks"));
    assert_eq!(apple_tree.facet_count(), 2);
    assert_eq!(
        apples.access(),
        crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable")
    );
    assert_eq!(
        apples.renewal_spec().map(|spec| spec.build(6)),
        Some(ResourceNodeRenewal::new(
            6,
            2,
            GameTimeDuration::from_hours(48)
        ))
    );
    assert_eq!(apples.seasonal_profile(), Some(test_berry_bush()));
    assert_eq!(
        sticks.renewal_spec().map(|spec| spec.build(4)),
        Some(ResourceNodeRenewal::new(
            4,
            1,
            GameTimeDuration::from_hours(96)
        ))
    );
    assert!(sticks.seasonal_profile().is_none());
    assert!(sticks.drives_forest_lifecycle());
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

    let berry_bush = node_kinds::BERRY_BUSH.definition(&node_catalog);
    let berries = authored_facet(berry_bush, test_id("berries"));
    assert_eq!(
        berries.access(),
        crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable")
    );
    assert_eq!(
        berries.renewal_spec().map(|spec| spec.build(6)),
        Some(ResourceNodeRenewal::new(
            6,
            2,
            GameTimeDuration::from_hours(48)
        ))
    );
    assert_eq!(berries.seasonal_profile(), Some(test_berry_bush()));
    assert_eq!(
        berries.harvest_work(),
        Some(
            HarvestWorkProfile::new(GameTimeDuration::from_hours_f32(1.125)).with_tool(
                HarvestToolProfile::new(
                    test_id("primitive_knife"),
                    false,
                    GameTimeDuration::from_hours_f32(0.5625),
                )
            )
        )
    );

    let fishing_spot = node_kinds::FISHING_SPOT.definition(&node_catalog);
    let fish = authored_facet(fishing_spot, test_id("raw_fish"));
    assert_eq!(
        fish.access(),
        crate::gameplay::economy::test_harvest_access_requirement("shoreline_bank")
    );
    assert_eq!(
        fish.renewal_spec().map(|spec| spec.build(8)),
        Some(ResourceNodeRenewal::new(
            8,
            2,
            GameTimeDuration::from_hours(40)
        ))
    );
    assert_eq!(fish.seasonal_profile(), Some(test_fishing_spot()));

    let stick_scrub = node_kinds::STICK_SCRUB.definition(&node_catalog);
    let sticks = authored_facet(stick_scrub, test_id("sticks"));
    assert_eq!(
        sticks.access(),
        crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable")
    );
    assert_eq!(
        sticks.renewal_spec().map(|spec| spec.build(8)),
        Some(ResourceNodeRenewal::new(
            8,
            3,
            GameTimeDuration::from_hours(72)
        ))
    );
    assert!(sticks.seasonal_profile().is_none());

    let timber_tree = node_kinds::TIMBER_TREE.definition(&node_catalog);
    assert_eq!(
        timber_tree.whole_node_respawn_policy(),
        Some(WholeNodeRespawnPolicy::new(GameTimeDuration::from_hours(
            168
        )))
    );

    let deer_carcass = node_kinds::DEER_CARCASS.definition(&node_catalog);
    let raw_meat = authored_facet(deer_carcass, test_id("raw_meat"));
    assert_eq!(
        raw_meat.access(),
        crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable")
    );
    assert!(raw_meat.renewal_spec().is_none());
    assert!(raw_meat.seasonal_profile().is_none());
    assert!(raw_meat.harvest_work().is_none());
}

#[test]
fn resource_taxonomy_iterators_expose_shared_food_and_harvest_roles() {
    let catalog = test_resource_catalog();
    assert_eq!(
        catalog
            .iter()
            .filter(|r| is_world_harvest(&catalog, *r))
            .collect::<Vec<_>>(),
        vec![
            test_id("berries"),
            test_id("apples"),
            test_id("raw_fish"),
            test_id("raw_meat"),
            test_id("sticks"),
            test_id("wood_logs"),
            test_id("barley_sheaf"),
            test_id("stone"),
        ]
    );
    assert_eq!(
        catalog
            .iter()
            .filter(|r| is_food_source(&catalog, *r))
            .collect::<Vec<_>>(),
        vec![
            test_id("berries"),
            test_id("apples"),
            test_id("raw_fish"),
            test_id("raw_meat"),
            test_id("barley_sheaf")
        ]
    );
    assert_eq!(
        catalog
            .iter()
            .filter(|r| catalog.has_semantic(*r, resource_semantics::RENEWABLE_FOOD))
            .collect::<Vec<_>>(),
        vec![
            test_id("berries"),
            test_id("apples"),
            test_id("raw_fish"),
            test_id("barley_sheaf")
        ]
    );
    assert_eq!(
        catalog
            .iter()
            .filter(|r| catalog.has_semantic(*r, resource_semantics::RAW_INGREDIENT))
            .collect::<Vec<_>>(),
        vec![
            test_id("raw_fish"),
            test_id("raw_meat"),
            test_id("barley_grain")
        ]
    );
    assert_eq!(
        catalog
            .iter()
            .filter(|r| catalog.has_semantic(*r, resource_semantics::FRESH_EDIBLE))
            .collect::<Vec<_>>(),
        vec![
            test_id("berries"),
            test_id("apples"),
            test_id("cooked_fish"),
            test_id("cooked_meat"),
            test_id("barley_porridge")
        ]
    );
    assert_eq!(
        catalog
            .iter()
            .filter(|r| catalog.has_semantic(*r, resource_semantics::PRESERVED_EDIBLE))
            .collect::<Vec<_>>(),
        vec![test_id("dried_fish"), test_id("dried_meat")]
    );
    assert_eq!(
        catalog
            .iter()
            .filter(|r| catalog.has_semantic(*r, resource_semantics::LAST_RESORT_EDIBLE))
            .collect::<Vec<_>>(),
        vec![test_id("barley_sheaf")]
    );

    assert!(is_world_harvest(&catalog, test_id("sticks")));
    assert!(!is_world_harvest(&catalog, test_id("cooked_fish")));
    assert!(is_food_source(&catalog, test_id("raw_meat")));
    assert!(!is_food_source(&catalog, test_id("stone")));
    assert!(catalog.has_semantic(test_id("berries"), resource_semantics::RENEWABLE_FOOD));
    assert!(!catalog.has_semantic(test_id("raw_meat"), resource_semantics::RENEWABLE_FOOD));
}

#[test]
fn resource_definition_semantic_methods_pin_tier_one_semantics() {
    let catalog = test_resource_catalog();
    let raw_meat = catalog.definition(test_id("raw_meat"));
    assert!(raw_meat.is_perishable());
    assert_eq!(
        raw_meat.initial_spoilage_duration(),
        Some(GameTimeDuration::from_hours(240))
    );

    let dried_meat = catalog.definition(test_id("dried_meat"));
    assert!(!dried_meat.is_perishable());
    assert_eq!(dried_meat.initial_spoilage_duration(), None);

    let berries = catalog.definition(test_id("berries"));
    assert!(berries.is_perishable());
    assert_eq!(
        berries.initial_spoilage_duration(),
        Some(GameTimeDuration::from_hours(120))
    );

    let cooked_fish = catalog.definition(test_id("cooked_fish"));
    assert_eq!(
        cooked_fish.initial_spoilage_duration(),
        Some(GameTimeDuration::from_hours(720))
    );

    assert!(is_world_harvest(&catalog, test_id("berries")));
    assert!(is_food_source(&catalog, test_id("berries")));
    assert!(catalog.has_semantic(test_id("berries"), resource_semantics::RENEWABLE_FOOD));

    assert!(is_world_harvest(&catalog, test_id("raw_fish")));
    assert!(is_food_source(&catalog, test_id("raw_fish")));
    assert!(catalog.has_semantic(test_id("raw_fish"), resource_semantics::RENEWABLE_FOOD));

    assert!(is_world_harvest(&catalog, test_id("sticks")));
    assert!(!is_food_source(&catalog, test_id("sticks")));
    assert!(!catalog.has_semantic(test_id("sticks"), resource_semantics::RENEWABLE_FOOD));
    assert!(catalog.has_semantic(test_id("sticks"), resource_semantics::HARVEST_MATERIAL));

    assert!(is_world_harvest(&catalog, test_id("barley_sheaf")));
    assert!(is_food_source(&catalog, test_id("barley_sheaf")));
    assert!(catalog.has_semantic(test_id("barley_sheaf"), resource_semantics::RENEWABLE_FOOD));
    assert!(catalog.has_semantic(
        test_id("barley_sheaf"),
        resource_semantics::LAST_RESORT_EDIBLE
    ));
    assert!(!catalog.has_semantic(test_id("barley_sheaf"), resource_semantics::RAW_INGREDIENT));
    assert!(!catalog.has_semantic(test_id("barley_sheaf"), resource_semantics::FRESH_EDIBLE));
    assert!(!catalog.has_semantic(
        test_id("barley_sheaf"),
        resource_semantics::PRESERVED_EDIBLE
    ));
    assert!(catalog.has_semantic(test_id("sticks"), resource_semantics::HARVEST_MATERIAL));
    assert_eq!(
        catalog
            .definition(test_id("barley_sheaf"))
            .initial_spoilage_duration(),
        Some(GameTimeDuration::from_hours(1440))
    );
    assert!(is_consumable_food(&catalog, test_id("barley_sheaf")));

    assert!(!is_world_harvest(&catalog, test_id("barley_grain")));
    assert!(!is_food_source(&catalog, test_id("barley_grain")));
    assert!(!catalog.has_semantic(test_id("barley_grain"), resource_semantics::RENEWABLE_FOOD));
    assert!(catalog.has_semantic(test_id("barley_grain"), resource_semantics::RAW_INGREDIENT));
    assert!(!catalog.has_semantic(test_id("barley_grain"), resource_semantics::FRESH_EDIBLE));
    assert!(!catalog.has_semantic(
        test_id("barley_grain"),
        resource_semantics::PRESERVED_EDIBLE
    ));
    assert!(!catalog.has_semantic(
        test_id("barley_grain"),
        resource_semantics::LAST_RESORT_EDIBLE
    ));
    assert!(!is_consumable_food(&catalog, test_id("barley_grain")));

    assert!(!is_world_harvest(&catalog, test_id("cooked_meat")));
    assert!(!is_food_source(&catalog, test_id("cooked_meat")));
    assert!(!catalog.has_semantic(test_id("cooked_meat"), resource_semantics::RENEWABLE_FOOD));

    assert!(catalog.has_semantic(test_id("raw_fish"), resource_semantics::RAW_INGREDIENT));
    assert!(!catalog.has_semantic(test_id("raw_fish"), resource_semantics::FRESH_EDIBLE));
    assert!(!catalog.has_semantic(test_id("raw_fish"), resource_semantics::PRESERVED_EDIBLE));
    assert!(!is_consumable_food(&catalog, test_id("raw_fish")));

    assert!(!catalog.has_semantic(test_id("berries"), resource_semantics::RAW_INGREDIENT));
    assert!(catalog.has_semantic(test_id("berries"), resource_semantics::FRESH_EDIBLE));
    assert!(!catalog.has_semantic(test_id("berries"), resource_semantics::PRESERVED_EDIBLE));
    assert!(is_consumable_food(&catalog, test_id("berries")));

    assert!(!catalog.has_semantic(test_id("dried_meat"), resource_semantics::RAW_INGREDIENT));
    assert!(!catalog.has_semantic(test_id("dried_meat"), resource_semantics::FRESH_EDIBLE));
    assert!(catalog.has_semantic(test_id("dried_meat"), resource_semantics::PRESERVED_EDIBLE));
    assert!(is_consumable_food(&catalog, test_id("dried_meat")));

    assert!(!catalog.has_semantic(test_id("stone"), resource_semantics::RAW_INGREDIENT));
    assert!(!catalog.has_semantic(test_id("stone"), resource_semantics::FRESH_EDIBLE));
    assert!(!catalog.has_semantic(test_id("stone"), resource_semantics::PRESERVED_EDIBLE));
    assert!(!catalog.has_semantic(test_id("stone"), resource_semantics::LAST_RESORT_EDIBLE));
    assert!(!is_consumable_food(&catalog, test_id("stone")));
}

#[test]
fn resource_taxonomy_queries_split_food_axes_without_changing_current_callers() {
    let catalog = test_resource_catalog();

    assert!(is_consumable_food(&catalog, test_id("barley_sheaf")));
    assert!(is_directly_consumable_food(
        &catalog,
        test_id("barley_sheaf")
    ));
    assert!(!is_immediate_edible_food(&catalog, test_id("barley_sheaf")));
    assert!(!has_convertible_food_potential(
        &catalog,
        test_id("barley_sheaf")
    ));
    assert!(!is_stable_food(&catalog, test_id("barley_sheaf")));
    assert!(is_food_source(&catalog, test_id("barley_sheaf")));
    assert!(has_food_source_role(&catalog, test_id("barley_sheaf")));

    assert!(!is_consumable_food(&catalog, test_id("barley_grain")));
    assert!(!is_directly_consumable_food(
        &catalog,
        test_id("barley_grain")
    ));
    assert!(!is_immediate_edible_food(&catalog, test_id("barley_grain")));
    assert!(has_convertible_food_potential(
        &catalog,
        test_id("barley_grain")
    ));
    assert!(!is_stable_food(&catalog, test_id("barley_grain")));
    assert!(!is_food_source(&catalog, test_id("barley_grain")));
    assert!(!has_food_source_role(&catalog, test_id("barley_grain")));

    assert!(is_consumable_food(&catalog, test_id("dried_fish")));
    assert!(is_directly_consumable_food(&catalog, test_id("dried_fish")));
    assert!(is_immediate_edible_food(&catalog, test_id("dried_fish")));
    assert!(is_stable_food(&catalog, test_id("dried_fish")));
    assert!(!has_convertible_food_potential(
        &catalog,
        test_id("dried_fish")
    ));

    assert!(is_consumable_food(&catalog, test_id("berries")));
    assert!(is_directly_consumable_food(&catalog, test_id("berries")));
    assert!(is_immediate_edible_food(&catalog, test_id("berries")));
    assert!(is_food_source(&catalog, test_id("berries")));
    assert!(has_food_source_role(&catalog, test_id("berries")));
    assert!(!is_stable_food(&catalog, test_id("berries")));
    assert!(!has_convertible_food_potential(
        &catalog,
        test_id("berries")
    ));

    assert!(!is_consumable_food(&catalog, test_id("raw_fish")));
    assert!(!is_directly_consumable_food(&catalog, test_id("raw_fish")));
    assert!(!is_immediate_edible_food(&catalog, test_id("raw_fish")));
    assert!(has_convertible_food_potential(
        &catalog,
        test_id("raw_fish")
    ));
    assert!(is_food_source(&catalog, test_id("raw_fish")));
    assert!(has_food_source_role(&catalog, test_id("raw_fish")));
}

#[test]
fn barley_chain_authored_contracts_link_seed_harvest_and_conversion_roles() {
    let resource_catalog = test_resource_catalog();
    let crop_catalog = crate::gameplay::farming::CropCatalog::load_from_assets(&resource_catalog)
        .expect("barley contract test should load crops");
    let recipe_catalog =
        crate::gameplay::crafting::RecipeCatalog::load_from_assets(&resource_catalog)
            .expect("barley contract test should load recipes");
    let barley_crop_id = crate::gameplay::farming::CropId::from_authored_key("barley");
    let barley = crop_catalog.definition(barley_crop_id);
    let barley_sheaf = test_id("barley_sheaf");
    let barley_grain = test_id("barley_grain");
    let barley_porridge = test_id("barley_porridge");

    assert_eq!(barley.seed_resource, barley_grain);
    assert_eq!(barley.harvest_resource, barley_sheaf);
    assert!(is_consumable_food(&resource_catalog, barley_sheaf));
    assert!(has_convertible_food_potential(
        &resource_catalog,
        barley_grain
    ));
    assert!(!is_immediate_edible_food(&resource_catalog, barley_grain));
    assert!(is_immediate_edible_food(&resource_catalog, barley_porridge));

    let thresh_recipe = recipe_catalog
        .resolve("thresh_barley_sheaves")
        .expect("thresh recipe should exist");
    let thresh_recipe = recipe_catalog.definition(thresh_recipe);
    assert_eq!(
        thresh_recipe.inputs,
        &[ResourceAmount::new(barley_sheaf, 1)]
    );
    assert_eq!(
        thresh_recipe.outputs,
        &[ResourceAmount::new(barley_grain, 1)]
    );

    let porridge_recipe = recipe_catalog
        .resolve("cook_barley_porridge")
        .expect("porridge recipe should exist");
    let porridge_recipe = recipe_catalog.definition(porridge_recipe);
    assert_eq!(
        porridge_recipe.inputs,
        &[ResourceAmount::new(barley_grain, 1)]
    );
    assert_eq!(
        porridge_recipe.outputs,
        &[ResourceAmount::new(barley_porridge, 1)]
    );
}

#[test]
fn last_resort_edible_resources_count_as_consumable_food_without_other_food_profiles() {
    let catalog = ResourceCatalog::from_asset(ResourceCatalogAsset {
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
    .expect("test resource catalog should load");
    let resource = catalog
        .resolve("emergency_barley")
        .expect("test resource should resolve");

    assert!(catalog.has_semantic(resource, resource_semantics::LAST_RESORT_EDIBLE));
    assert!(!catalog.has_semantic(resource, resource_semantics::RAW_INGREDIENT));
    assert!(!catalog.has_semantic(resource, resource_semantics::FRESH_EDIBLE));
    assert!(!catalog.has_semantic(resource, resource_semantics::PRESERVED_EDIBLE));
    assert!(is_consumable_food(&catalog, resource));
}

#[test]
fn settlement_storage_summaries_are_derived_from_owned_inventory_access_levels() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    configure_gameplay_schedule(&mut app);
    app.add_plugins((crate::gameplay::settlement::SettlementPlugin, EconomyPlugin));

    let public_stash;
    let restricted_site;
    let restricted_workstation;
    {
        let world = app.world_mut();
        let mut graph = OwnershipGraphBuilder::new(world, SettlementId::new(1), "Founders");
        public_stash = graph.stash();
        restricted_site = graph.site();
        restricted_workstation = graph.building();
    }

    {
        let world = app.world_mut();
        let mut stash = world.entity_mut(public_stash);
        stash.insert((Inventory::default(), StorageAccess::Public));
        stash.get_mut::<Inventory>().unwrap().add_at_time(
            test_id("cooked_meat"),
            5,
            GameTime::default(),
            &GameTimeConfig::default(),
        );

        let mut site = world.entity_mut(restricted_site);
        site.insert((Inventory::default(), StorageAccess::CommittedDestination));
        site.get_mut::<Inventory>().unwrap().add_at_time(
            test_id("cooked_meat"),
            2,
            GameTime::default(),
            &GameTimeConfig::default(),
        );

        let belongs_to = world
            .get::<BelongsToSettlement>(restricted_workstation)
            .copied();
        world
            .entity_mut(restricted_workstation)
            .insert((Inventory::default(), StorageAccess::Public));
        install_workstation_buffer_entities(
            world,
            restricted_workstation,
            belongs_to,
            WorkstationBuffers::default(),
        );
        let mut buffers =
            workstation_buffers_snapshot(world, restricted_workstation).unwrap_or_default();
        buffers.input_mut().add_stable(test_id("sticks"), 2);
        buffers.output_mut().add_stable(test_id("sticks"), 1);
        install_workstation_buffer_entities(world, restricted_workstation, belongs_to, buffers);
    }

    run_update_step(&mut app);

    let world = app.world_mut();
    let summary = world
        .query::<&SettlementStorageSummary>()
        .single(world)
        .unwrap();
    assert_eq!(
        summary.get(test_id("cooked_meat")),
        Some(&ResourceSummary {
            total_owned: 7,
            fetchable_public: 5,
            reserved_or_committed: 2,
        })
    );
    assert_eq!(
        summary.get(test_id("sticks")),
        Some(&ResourceSummary {
            total_owned: 3,
            fetchable_public: 0,
            reserved_or_committed: 3,
        })
    );
}
