use std::time::Duration;

use crate::gameplay::catalog::EconomyPolicy;
use crate::gameplay::catalog::vanilla_ids::node_kinds;
use crate::gameplay::configure_gameplay_schedule;
use crate::gameplay::construction::install_workstation_buffer_entities;
use crate::gameplay::construction::workstation::{
    WorkstationBuffers, workstation_buffers_snapshot,
};
use crate::gameplay::economy::test_support::{
    berry_bush, install_mixed_yield_forest_tree_test_catalog, test_harvest_access_requirement,
    timber_tree_recovery, wild_barley_patch,
};
use crate::gameplay::economy::*;
use crate::gameplay::settlement::{
    BelongsToSettlement, SettlementBundle, SettlementId, SettlementSpoilageLossTracker,
};
use crate::gameplay::testing::harness::ScheduledAppBuilder;
use crate::gameplay::testing::runtime::run_fixed_steps;
use crate::gameplay::world::{
    self, GameTime, GameTimeDuration, HarvestFacetSeed, PendingWholeNodeRespawn,
    ResourceNodeRootBundle, WorldSeasonState,
};
use crate::prelude::SettlementFixtureBuilder;

fn spoilage_loss_category_for(
    world: &World,
    resource: ResourceId,
) -> SettlementSpoilageLossCategoryId {
    world
        .resource::<EconomyPolicy>()
        .spoilage_loss_category(resource)
        .unwrap()
}

#[test]
fn seasonal_spoilage_multiplier_matches_the_current_season() {
    let tuning = test_economy_tuning();

    assert!(
        (tuning.seasonal_spoilage_multiplier(world::Season::Spring) - 1.0).abs() < f32::EPSILON
    );
    assert!(
        (tuning.seasonal_spoilage_multiplier(world::Season::Autumn) - 1.0).abs() < f32::EPSILON
    );
    assert!(
        (tuning.seasonal_spoilage_multiplier(world::Season::Summer) - 1.5).abs() < f32::EPSILON
    );
    assert!(
        (tuning.seasonal_spoilage_multiplier(world::Season::Winter) - 0.5).abs() < f32::EPSILON
    );
}

#[test]
fn season_change_rescale_discards_overdue_food_and_preserves_spoilage_accounting() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    configure_gameplay_schedule(&mut app);
    app.add_plugins((crate::gameplay::settlement::SettlementPlugin, EconomyPlugin));

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(7), "Spoilage"))
        .id();
    let storage = app
        .world_mut()
        .spawn((
            BelongsToSettlement(settlement),
            StorageAccess::Public,
            Inventory::default(),
        ))
        .id();

    let autumn_time = GameTime::new(1, world::Season::Autumn, 1, 0);
    app.insert_resource(autumn_time);
    app.insert_resource(world::WorldSeasonState::new(world::Season::Autumn));

    app.world_mut()
        .get_mut::<Inventory>(storage)
        .unwrap()
        .add_stack(
            test_id("raw_meat"),
            InventoryStack::with_spoilage_time(
                2,
                Some(autumn_time.advance_by_duration(GameTimeDuration::from_hours(1))),
            ),
        );

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let winter_time = GameTime::new(1, world::Season::Winter, 1, 2);
    app.insert_resource(winter_time);
    app.insert_resource(world::WorldSeasonState::new(world::Season::Winter));

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(
        app.world()
            .get::<Inventory>(storage)
            .map(|inventory| inventory.amount(test_id("raw_meat"))),
        Some(0)
    );
    assert_eq!(
        app.world()
            .get::<SettlementSpoilageLossTracker>(settlement)
            .map(|tracker| tracker
                .recent_loss(spoilage_loss_category_for(app.world(), test_id("raw_meat"),))),
        Some(2)
    );
}

#[test]
fn workstation_buffer_spoilage_counts_toward_settlement_recent_loss() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    configure_gameplay_schedule(&mut app);
    app.add_plugins((crate::gameplay::settlement::SettlementPlugin, EconomyPlugin));

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(8),
            "Workstation Spoilage",
        ))
        .id();
    let workstation = app
        .world_mut()
        .spawn((BelongsToSettlement(settlement),))
        .id();
    install_workstation_buffer_entities(
        app.world_mut(),
        workstation,
        Some(BelongsToSettlement(settlement)),
        WorkstationBuffers::default(),
    );

    let autumn_time = GameTime::new(1, world::Season::Autumn, 1, 0);
    app.insert_resource(autumn_time);
    app.insert_resource(world::WorldSeasonState::new(world::Season::Autumn));

    {
        let mut buffers = workstation_buffers_snapshot(app.world(), workstation).unwrap();
        let spoilage_time = Some(autumn_time.advance_by_duration(GameTimeDuration::from_hours(1)));
        buffers.input_mut().add_stack(
            test_id("raw_meat"),
            InventoryStack::with_spoilage_time(2, spoilage_time),
        );
        buffers.output_mut().add_stack(
            test_id("raw_meat"),
            InventoryStack::with_spoilage_time(1, spoilage_time),
        );
        install_workstation_buffer_entities(
            app.world_mut(),
            workstation,
            Some(BelongsToSettlement(settlement)),
            buffers,
        );
    }

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let winter_time = GameTime::new(1, world::Season::Winter, 1, 2);
    app.insert_resource(winter_time);
    app.insert_resource(world::WorldSeasonState::new(world::Season::Winter));

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let buffers = workstation_buffers_snapshot(app.world(), workstation).unwrap();
    assert_eq!(buffers.input().amount(test_id("raw_meat")), 0);
    assert_eq!(buffers.output().amount(test_id("raw_meat")), 0);
    assert_eq!(
        app.world()
            .get::<SettlementSpoilageLossTracker>(settlement)
            .map(|tracker| tracker
                .recent_loss(spoilage_loss_category_for(app.world(), test_id("raw_meat"),))),
        Some(3)
    );
}

#[test]
fn workstation_buffer_season_change_rescales_future_spoilage_without_loss() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    configure_gameplay_schedule(&mut app);
    app.add_plugins((crate::gameplay::settlement::SettlementPlugin, EconomyPlugin));

    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(9),
            "Workstation Rescale",
        ))
        .id();
    let workstation = app
        .world_mut()
        .spawn((BelongsToSettlement(settlement),))
        .id();
    install_workstation_buffer_entities(
        app.world_mut(),
        workstation,
        Some(BelongsToSettlement(settlement)),
        WorkstationBuffers::default(),
    );

    let raw_meat = test_id("raw_meat");
    let autumn_time = GameTime::new(1, world::Season::Autumn, 1, 0);
    let authored_spoilage =
        Some(autumn_time.advance_by_duration(GameTimeDuration::from_hours(800)));
    app.insert_resource(autumn_time);
    app.insert_resource(world::WorldSeasonState::new(world::Season::Autumn));

    {
        let mut buffers = workstation_buffers_snapshot(app.world(), workstation).unwrap();
        buffers.input_mut().add_stack(
            raw_meat,
            InventoryStack::with_spoilage_time(2, authored_spoilage),
        );
        buffers.output_mut().add_stack(
            raw_meat,
            InventoryStack::with_spoilage_time(1, authored_spoilage),
        );
        install_workstation_buffer_entities(
            app.world_mut(),
            workstation,
            Some(BelongsToSettlement(settlement)),
            buffers,
        );
    }

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let winter_time = GameTime::new(1, world::Season::Winter, 1, 2);
    app.insert_resource(winter_time);
    app.insert_resource(world::WorldSeasonState::new(world::Season::Winter));

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let buffers = workstation_buffers_snapshot(app.world(), workstation).unwrap();
    let expected_spoilage = winter_time.advance_by_duration(GameTimeDuration::from_hours(152));
    assert_eq!(buffers.input().amount(raw_meat), 2);
    assert_eq!(buffers.output().amount(raw_meat), 1);
    assert_eq!(
        buffers.input().soonest_spoilage(raw_meat),
        Some(expected_spoilage)
    );
    assert_eq!(
        buffers.output().soonest_spoilage(raw_meat),
        Some(expected_spoilage)
    );
    assert_eq!(
        app.world()
            .get::<SettlementSpoilageLossTracker>(settlement)
            .map(|tracker| tracker.recent_loss(spoilage_loss_category_for(app.world(), raw_meat))),
        Some(0)
    );
}

#[test]
fn seasonal_berry_nodes_go_dormant_in_winter_and_regrow_in_spring() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    configure_gameplay_schedule(&mut app);
    app.add_plugins(EconomyPlugin);
    app.add_systems(
        FixedUpdate,
        (
            world::season::advance_world_season,
            world::season::sync_season_from_game_time.after(world::season::advance_world_season),
        ),
    );

    let config = world::GameTimeConfig::default();
    let game_time =
        world::GameTime::new(1, world::Season::Autumn, 30, 23).with_fractional_hour(0.0);
    app.insert_resource(config);
    app.insert_resource(game_time);
    app.insert_resource(world::WorldSeasonState::new(world::Season::Autumn));

    let authored = ResourceNodeRenewal::new(6, 2, GameTimeDuration::from_hours(16));
    let seasonal_profile = berry_bush();
    let root = app
        .world_mut()
        .spawn(ResourceNodeRootBundle::new(
            crate::gameplay::world::GridPosition::new(2, 2),
            node_kinds::BERRY_BUSH,
        ))
        .id();
    let facet = crate::gameplay::world::runtime::spawn_harvest_facet(
        app.world_mut(),
        root,
        HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("berries"), 6),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: Some(authored),
            authored_renewal_profile: Some(AuthoredRenewalSpec::new(
                authored.max_ready(),
                authored.regrow_amount(),
                authored.regrow_interval(),
            )),
            seasonal_profile: Some(seasonal_profile),
            seasonal_state: Some(SeasonalNodeState::new(
                SeasonalNodeStatus::Reduced,
                Some(world::Season::Winter),
            )),
            annual_restock: None,
            harvest_work: None,
        },
    );

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));
    let entity = app.world().entity(facet);
    assert_eq!(
        app.world().resource::<world::WorldSeasonState>().current(),
        world::Season::Winter
    );
    assert_eq!(
        entity.get::<ResourceNodeStock>(),
        Some(&ResourceNodeStock::new(test_id("berries"), 0))
    );
    assert_eq!(
        entity.get::<SeasonalNodeState>(),
        Some(&SeasonalNodeState::new(
            SeasonalNodeStatus::Dormant,
            Some(world::Season::Spring),
        ))
    );

    let game_time =
        world::GameTime::new(1, world::Season::Winter, 30, 23).with_fractional_hour(0.0);
    app.insert_resource(game_time);
    app.insert_resource(world::WorldSeasonState::new(world::Season::Winter));
    run_fixed_steps(&mut app, 5, Duration::from_secs(1));
    let entity = app.world().entity(facet);
    assert_eq!(
        app.world().resource::<world::WorldSeasonState>().current(),
        world::Season::Spring
    );
    assert!(
        entity
            .get::<ResourceNodeStock>()
            .is_some_and(|stock| stock.remaining() > 0)
    );
    assert_eq!(
        entity
            .get::<SeasonalNodeState>()
            .map(|state| state.status()),
        Some(SeasonalNodeStatus::Reduced)
    );
}

fn seasonal_barley_app(current_time: GameTime) -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    configure_gameplay_schedule(&mut app);
    app.add_plugins(EconomyPlugin);
    app.insert_resource(current_time);
    app.insert_resource(world::WorldSeasonState::new(current_time.season()));
    app
}

fn spawn_annual_barley_facet(app: &mut App, current_time: GameTime, remaining: u32) -> Entity {
    let seasonal_profile = wild_barley_patch();
    let root = app
        .world_mut()
        .spawn(ResourceNodeRootBundle::new(
            crate::gameplay::world::GridPosition::new(4, 4),
            node_kinds::WILD_BARLEY_PATCH,
        ))
        .id();

    crate::gameplay::world::runtime::spawn_harvest_facet(
        app.world_mut(),
        root,
        HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("barley_sheaf"), remaining),
            access: test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: Some(seasonal_profile),
            seasonal_state: Some(seasonal_profile.state_for(current_time.season())),
            annual_restock: Some(AnnualRestockState::new(
                AnnualRestockSpec::new(world::Season::Autumn, 1),
                8,
            )),
            harvest_work: None,
        },
    )
}

#[test]
fn annual_barley_restock_refills_empty_stock_on_autumn_day_one() {
    let current_time = GameTime::new(2, world::Season::Autumn, 1, 0);
    let mut app = seasonal_barley_app(current_time);
    let facet = spawn_annual_barley_facet(&mut app, current_time, 0);

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let entity = app.world().entity(facet);
    assert_eq!(
        entity.get::<ResourceNodeStock>(),
        Some(&ResourceNodeStock::new(test_id("barley_sheaf"), 8))
    );
    assert_eq!(
        entity.get::<AnnualRestockState>().map(|state| (
            state.spec(),
            state.full_stock(),
            state.last_restock_year()
        )),
        Some((AnnualRestockSpec::new(world::Season::Autumn, 1), 8, Some(2)))
    );
}

#[test]
fn annual_barley_restock_refills_partial_stock_on_autumn_day_one() {
    let current_time = GameTime::new(2, world::Season::Autumn, 1, 0);
    let mut app = seasonal_barley_app(current_time);
    let facet = spawn_annual_barley_facet(&mut app, current_time, 3);

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(
        app.world().entity(facet).get::<ResourceNodeStock>(),
        Some(&ResourceNodeStock::new(test_id("barley_sheaf"), 8))
    );
}

#[test]
fn annual_barley_restock_does_not_repeat_on_later_fixed_ticks_the_same_day() {
    let current_time = GameTime::new(2, world::Season::Autumn, 1, 0);
    let mut app = seasonal_barley_app(current_time);
    let facet = spawn_annual_barley_facet(&mut app, current_time, 0);

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));
    app.world_mut()
        .entity_mut(facet)
        .insert(ResourceNodeStock::new(test_id("barley_sheaf"), 4));

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let entity = app.world().entity(facet);
    assert_eq!(
        entity.get::<ResourceNodeStock>(),
        Some(&ResourceNodeStock::new(test_id("barley_sheaf"), 4))
    );
    assert_eq!(
        entity
            .get::<AnnualRestockState>()
            .and_then(|state| state.last_restock_year()),
        Some(2)
    );
}

#[test]
fn annual_barley_restock_does_not_refill_in_non_autumn_seasons() {
    let current_time = GameTime::new(2, world::Season::Spring, 1, 0);
    let mut app = seasonal_barley_app(current_time);
    let facet = spawn_annual_barley_facet(&mut app, current_time, 0);

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let entity = app.world().entity(facet);
    assert_eq!(
        entity.get::<ResourceNodeStock>(),
        Some(&ResourceNodeStock::new(test_id("barley_sheaf"), 0))
    );
    assert_eq!(
        entity
            .get::<AnnualRestockState>()
            .and_then(|state| state.last_restock_year()),
        None
    );
    assert_eq!(
        entity.get::<SeasonalNodeState>(),
        Some(&SeasonalNodeState::new(
            SeasonalNodeStatus::Dormant,
            Some(world::Season::Autumn),
        ))
    );
}

#[test]
fn annual_barley_restock_refills_again_on_the_next_matching_year() {
    let current_time = GameTime::new(2, world::Season::Autumn, 1, 0);
    let mut app = seasonal_barley_app(current_time);
    let facet = spawn_annual_barley_facet(&mut app, current_time, 0);

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));
    app.world_mut()
        .entity_mut(facet)
        .insert(ResourceNodeStock::new(test_id("barley_sheaf"), 0));
    *app.world_mut().resource_mut::<GameTime>() = GameTime::new(3, world::Season::Autumn, 1, 0);
    *app.world_mut().resource_mut::<world::WorldSeasonState>() =
        world::WorldSeasonState::new(world::Season::Autumn);

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let entity = app.world().entity(facet);
    assert_eq!(
        entity.get::<ResourceNodeStock>(),
        Some(&ResourceNodeStock::new(test_id("barley_sheaf"), 8))
    );
    assert_eq!(
        entity
            .get::<AnnualRestockState>()
            .and_then(|state| state.last_restock_year()),
        Some(3)
    );
}

fn seasonal_forest_recovery_app(initial_time: GameTime) -> App {
    ScheduledAppBuilder::new()
        .without_runtime_invariants()
        .configure_app(|app| {
            app.insert_resource(crate::gameplay::construction::test_construction_catalog());
            app.insert_resource(initial_time);
            app.insert_resource(WorldSeasonState::new(initial_time.season()));
        })
        .with_plugins(crate::gameplay::world::runtime::WorldRuntimePlugin)
        .with_plugins(EconomyPlugin)
        .build()
}

fn mixed_yield_forest_tree_facets() -> [HarvestFacetSeed; 2] {
    [
        HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("apples"), 6),
            access: test_harvest_access_requirement("adjacent_walkable"),
            renewal: Some(ResourceNodeRenewal::new(
                6,
                2,
                GameTimeDuration::from_hours(48),
            )),
            authored_renewal_profile: Some(AuthoredRenewalSpec::new(
                6,
                2,
                GameTimeDuration::from_hours(48),
            )),
            seasonal_profile: Some(berry_bush()),
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        },
        HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("sticks"), 4),
            access: test_harvest_access_requirement("adjacent_walkable"),
            renewal: Some(ResourceNodeRenewal::new(
                4,
                1,
                GameTimeDuration::from_hours(96),
            )),
            authored_renewal_profile: Some(AuthoredRenewalSpec::new(
                4,
                1,
                GameTimeDuration::from_hours(96),
            )),
            seasonal_profile: Some(timber_tree_recovery()),
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        },
    ]
}

#[test]
fn timber_tree_pending_regrowth_uses_authored_winter_slowdown() {
    let winter_time = GameTime::new(1, world::Season::Winter, 1, 0);
    let mut app = seasonal_forest_recovery_app(winter_time);

    let tree = {
        let world = app.world_mut();
        world.spawn((
            world::WorldMap,
            world::NavigationGrid::new(UVec2::new(12, 12), 1),
        ));
        let mut fixture = SettlementFixtureBuilder::new(world, SettlementId::new(77), "Winter");
        fixture.authored_resource_node(world::GridPosition::new(5, 4), "timber_tree", 2)
    };
    let facet = app
        .world_mut()
        .get::<world::HarvestFacets>(tree)
        .and_then(|facets| facets.first())
        .expect("timber tree should own a harvest facet");
    app.world_mut()
        .entity_mut(facet)
        .insert(ResourceNodeStock::new(test_id("wood_logs"), 0));

    app.update();

    let (pending, profile, state) = {
        let world = app.world_mut();
        let mut query = world.query::<(
            &PendingWholeNodeRespawn,
            &SeasonalNodeProfile,
            &SeasonalNodeState,
        )>();
        let (pending, profile, state) = query
            .single(world)
            .expect("depleted tree should create a pending regrowth record");
        (pending.clone(), *profile, *state)
    };
    assert_eq!(
        pending.due_time(),
        winter_time.advance_by_duration(GameTimeDuration::from_hours(126)),
    );
    assert_eq!(profile, timber_tree_recovery());
    assert_eq!(
        state,
        SeasonalNodeState::new(SeasonalNodeStatus::Reduced, Some(world::Season::Spring))
    );
}

#[test]
fn timber_tree_pending_regrowth_reconfigures_when_winter_starts() {
    let autumn_time = GameTime::new(1, world::Season::Autumn, 30, 0);
    let mut app = seasonal_forest_recovery_app(autumn_time);

    let tree = {
        let world = app.world_mut();
        world.spawn((
            world::WorldMap,
            world::NavigationGrid::new(UVec2::new(12, 12), 1),
        ));
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(78), "Season Shift");
        fixture.authored_resource_node(world::GridPosition::new(5, 4), "timber_tree", 2)
    };
    let facet = app
        .world_mut()
        .get::<world::HarvestFacets>(tree)
        .and_then(|facets| facets.first())
        .expect("timber tree should own a harvest facet");
    app.world_mut()
        .entity_mut(facet)
        .insert(ResourceNodeStock::new(test_id("wood_logs"), 0));

    app.update();

    let original_due_time = {
        let world = app.world_mut();
        let mut query = world.query::<&PendingWholeNodeRespawn>();
        query
            .single(world)
            .expect("cleanup should create a pending regrowth record")
            .due_time()
    };
    assert_eq!(
        original_due_time,
        autumn_time.advance_by_duration(GameTimeDuration::from_hours(84))
    );

    let winter_time = GameTime::new(1, world::Season::Winter, 1, 0);
    *app.world_mut().resource_mut::<GameTime>() = winter_time;
    *app.world_mut().resource_mut::<WorldSeasonState>() =
        WorldSeasonState::new(world::Season::Winter);
    run_fixed_steps(&mut app, 1, Duration::ZERO);

    let (pending, profile, state) = {
        let world = app.world_mut();
        let mut query = world.query::<(
            &PendingWholeNodeRespawn,
            &SeasonalNodeProfile,
            &SeasonalNodeState,
        )>();
        let (pending, profile, state) = query
            .single(world)
            .expect("season shift should keep the pending regrowth record");
        (pending.clone(), *profile, *state)
    };
    assert_eq!(
        pending.due_time(),
        winter_time.advance_by_duration(GameTimeDuration::from_hours(102)),
    );
    assert!(pending.due_time() > original_due_time);
    assert_eq!(profile, timber_tree_recovery());
    assert_eq!(
        state,
        SeasonalNodeState::new(SeasonalNodeStatus::Reduced, Some(world::Season::Spring))
    );
}

#[test]
fn mixed_yield_forest_tree_uses_lifecycle_facet_for_stage_transition_and_pending_regrowth() {
    let winter_time = GameTime::new(1, world::Season::Winter, 1, 0);
    let mut app = seasonal_forest_recovery_app(winter_time);

    let kind = install_mixed_yield_forest_tree_test_catalog(app.world_mut());
    let tree = {
        let world = app.world_mut();
        world.spawn((
            world::WorldMap,
            world::NavigationGrid::new(UVec2::new(12, 12), 1),
        ));
        crate::gameplay::world::runtime::spawn_resource_node(
            world,
            world::GridPosition::new(5, 4),
            kind,
            &mixed_yield_forest_tree_facets(),
            world::Season::Winter,
            None,
            Some(WholeNodeRespawnPolicy::new(GameTimeDuration::from_hours(
                168,
            ))),
        )
    };
    let (apple_facet, stick_facet) = {
        let world = app.world();
        let facets = world
            .get::<world::HarvestFacets>(tree)
            .expect("mixed-yield forest tree should own harvest facets");
        facets.iter().fold((None, None), |mut found, facet| {
            let stock = world
                .get::<ResourceNodeStock>(facet)
                .expect("harvest facets should carry stock");
            if stock.resource() == test_id("apples") {
                found.0 = Some(facet);
            }
            if stock.resource() == test_id("sticks") {
                found.1 = Some(facet);
            }
            found
        })
    };
    app.world_mut()
        .entity_mut(stick_facet.expect("tree should expose the lifecycle-driving sticks facet"))
        .insert(ResourceNodeStock::new(test_id("sticks"), 0));
    app.world_mut()
        .entity_mut(apple_facet.expect("tree should expose the non-driving apple facet"))
        .insert(ResourceNodeStock::new(test_id("apples"), 6));

    app.update();

    let (pending, profile, state) = {
        let world = app.world_mut();
        let mut pending_query = world.query::<(
            &PendingWholeNodeRespawn,
            &SeasonalNodeProfile,
            &SeasonalNodeState,
        )>();
        let (pending, profile, state) = pending_query
            .single(world)
            .expect("depleted lifecycle facet should create a pending regrowth record");
        (pending.clone(), *profile, *state)
    };
    let stump_exists = {
        let world = app.world_mut();
        world
            .query::<(&ResourceNodeKind, &world::ForestLifecycleStage)>()
            .iter(world)
            .any(|(node_kind, stage)| {
                *node_kind == kind && *stage == world::ForestLifecycleStage::Stump
            })
    };

    assert!(stump_exists);
    assert_eq!(
        pending.due_time(),
        winter_time.advance_by_duration(GameTimeDuration::from_hours(126)),
    );
    assert_eq!(profile, timber_tree_recovery());
    assert_ne!(profile, berry_bush());
    assert_eq!(
        state,
        SeasonalNodeState::new(SeasonalNodeStatus::Reduced, Some(world::Season::Spring))
    );
}

#[test]
fn sibling_harvest_facets_can_diverge_on_winter_dormancy_and_regrowth() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    configure_gameplay_schedule(&mut app);
    app.add_plugins(EconomyPlugin);
    app.add_systems(
        FixedUpdate,
        (
            world::season::advance_world_season,
            world::season::sync_season_from_game_time.after(world::season::advance_world_season),
        ),
    );

    let config = world::GameTimeConfig::default();
    let game_time =
        world::GameTime::new(1, world::Season::Autumn, 30, 23).with_fractional_hour(0.0);
    app.insert_resource(config);
    app.insert_resource(game_time);
    app.insert_resource(world::WorldSeasonState::new(world::Season::Autumn));

    let berry_renewal = ResourceNodeRenewal::new(6, 2, GameTimeDuration::from_hours(16));
    let berry_profile = berry_bush();
    let root = app
        .world_mut()
        .spawn(ResourceNodeRootBundle::new(
            crate::gameplay::world::GridPosition::new(2, 2),
            node_kinds::LOOSE_PILE,
        ))
        .id();
    let berry_facet = crate::gameplay::world::runtime::spawn_harvest_facet(
        app.world_mut(),
        root,
        HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("berries"), 6),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: Some(berry_renewal),
            authored_renewal_profile: Some(AuthoredRenewalSpec::new(
                berry_renewal.max_ready(),
                berry_renewal.regrow_amount(),
                berry_renewal.regrow_interval(),
            )),
            seasonal_profile: Some(berry_profile),
            seasonal_state: Some(SeasonalNodeState::new(
                SeasonalNodeStatus::Reduced,
                Some(world::Season::Winter),
            )),
            annual_restock: None,
            harvest_work: None,
        },
    );
    let stick_renewal = ResourceNodeRenewal::new(4, 1, GameTimeDuration::from_hours(8));
    let stick_facet = crate::gameplay::world::runtime::spawn_harvest_facet(
        app.world_mut(),
        root,
        HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("sticks"), 0),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: Some(stick_renewal),
            authored_renewal_profile: Some(AuthoredRenewalSpec::new(
                stick_renewal.max_ready(),
                stick_renewal.regrow_amount(),
                stick_renewal.regrow_interval(),
            )),
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        },
    );

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));
    assert_eq!(
        app.world().resource::<world::WorldSeasonState>().current(),
        world::Season::Winter
    );
    assert_eq!(
        app.world().entity(berry_facet).get::<ResourceNodeStock>(),
        Some(&ResourceNodeStock::new(test_id("berries"), 0))
    );
    assert_eq!(
        app.world().entity(berry_facet).get::<SeasonalNodeState>(),
        Some(&SeasonalNodeState::new(
            SeasonalNodeStatus::Dormant,
            Some(world::Season::Spring),
        ))
    );

    run_fixed_steps(&mut app, 4, Duration::from_secs(1));
    assert_eq!(
        app.world().entity(stick_facet).get::<ResourceNodeStock>(),
        Some(&ResourceNodeStock::new(test_id("sticks"), 2))
    );
    assert_eq!(
        app.world()
            .entity(stick_facet)
            .get::<SeasonalNodeState>()
            .map(|state| state.status()),
        None
    );
    assert_eq!(
        app.world().entity(berry_facet).get::<ResourceNodeStock>(),
        Some(&ResourceNodeStock::new(test_id("berries"), 0))
    );
}
