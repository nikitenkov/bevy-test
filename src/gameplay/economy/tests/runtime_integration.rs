use std::time::Duration;

use crate::gameplay::ai::{
    ActivityFailureReason, DepositToPublicStorage, ExecuteActivity, HarvestFromNode,
    PlanAbandonment,
};
use crate::gameplay::catalog::vanilla_ids::node_kinds;
use crate::gameplay::configure_gameplay_schedule;
use crate::gameplay::economy::test_support::{
    EconomyRuntimeHarness, EconomyRuntimeHarnessBuilder, TestNodeCatalogAssetBuilder,
    TestResourceCatalogAssetBuilder, berry_bush, fixed_resource_node_asset,
    install_custom_test_economy_catalogs, resource_asset, test_id, test_reservation_purpose,
    wild_barley_patch,
};
use crate::gameplay::economy::*;
use crate::gameplay::jobs::JobLifecycle;
use crate::gameplay::settlement::{BelongsToSettlement, SettlementId, SettlementStorageSummary};
use crate::gameplay::testing::runtime::{advance_fixed_time, run_fixed_steps, run_update_step};
use crate::gameplay::world::{self, GameTimeDuration, HarvestFacetSeed, ResourceNodeRootBundle};
use crate::prelude::{
    NeedsPublicStorageHauling, PublicStorageCapacity, SuppressPublicStorageHaulJobs,
};

fn run_fixed_steps_with_game_time(app: &mut App, steps: usize, delta: Duration) {
    for _ in 0..steps {
        advance_fixed_time(app.world_mut(), delta);
        let config = *app.world().resource::<world::GameTimeConfig>();
        app.world_mut()
            .resource_mut::<world::GameTime>()
            .advance(delta, &config);
        app.world_mut().run_schedule(FixedUpdate);
    }
}

fn activity_runtime_harness() -> EconomyRuntimeHarness {
    EconomyRuntimeHarnessBuilder::new()
        .configure_app(|app| {
            app.add_message::<PlanAbandonment>();
        })
        .build_harness()
}

fn reservation_released(world: &World, reservation: Entity) -> bool {
    !world.entities().contains(reservation)
        || world
            .get::<ReservationState>(reservation)
            .is_some_and(|state| !state.is_active())
}

fn reservation_active(world: &World, reservation: Entity) -> bool {
    world
        .get::<ReservationState>(reservation)
        .is_some_and(|state| state.is_active())
}

fn settle_activity(harness: &mut EconomyRuntimeHarness) {
    harness.world_mut().flush();
    harness.run_fixed_step(Duration::from_secs(1));
}

fn drain_plan_abandonments(harness: &mut EconomyRuntimeHarness) -> Vec<PlanAbandonment> {
    harness
        .world_mut()
        .resource_mut::<Messages<PlanAbandonment>>()
        .drain()
        .collect()
}

fn run_fixed_step_with_game_time(harness: &mut EconomyRuntimeHarness, delta: Duration) {
    let config = *harness.world().resource::<world::GameTimeConfig>();
    harness
        .world_mut()
        .resource_mut::<world::GameTime>()
        .advance(delta, &config);
    harness.run_fixed_step(delta);
}

fn spawn_renewable_berry_source(
    harness: &mut EconomyRuntimeHarness,
    remaining: u32,
    renewal: ResourceNodeRenewal,
) -> (Entity, Entity) {
    let berries = test_id("berries");
    let root = harness
        .world_mut()
        .spawn(ResourceNodeRootBundle::new(
            crate::gameplay::world::GridPosition::new(2, 2),
            node_kinds::BERRY_BUSH,
        ))
        .id();
    let facet = crate::gameplay::world::runtime::spawn_harvest_facet(
        harness.world_mut(),
        root,
        HarvestFacetSeed {
            stock: ResourceNodeStock::new(berries, remaining),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: Some(renewal),
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        },
    );
    (root, facet)
}

#[test]
fn custom_catalog_bootstrap_supports_runtime_queries_for_authored_ids() {
    let resource_catalog_asset = TestResourceCatalogAssetBuilder::from_authored_assets()
        .unwrap()
        .with_resource(resource_asset(
            "bog_clay",
            "Bog Clay",
            ResourceFamily::from_authored_key("material"),
        ))
        .build();
    let node_catalog_asset = TestNodeCatalogAssetBuilder::from_authored_assets()
        .unwrap()
        .with_node(fixed_resource_node_asset(
            "clay_bank",
            "Clay Bank",
            "loose_pile",
            &["clay_source"],
            "bog_clay",
        ))
        .build();

    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    configure_gameplay_schedule(&mut app);
    app.insert_resource(world::GameTime::default());
    install_custom_test_economy_catalogs(
        app.world_mut(),
        resource_catalog_asset,
        node_catalog_asset,
    )
    .unwrap();
    app.add_plugins((crate::gameplay::settlement::SettlementPlugin, EconomyPlugin));

    let settlement = app
        .world_mut()
        .spawn(crate::gameplay::settlement::SettlementBundle::new(
            SettlementId::new(71),
            "Clay Ridge",
        ))
        .id();
    let stash = app
        .world_mut()
        .spawn((
            crate::gameplay::settlement::StarterStashBundle::new(settlement),
            Inventory::default(),
            StorageAccess::Public,
        ))
        .id();
    let bog_clay = app
        .world()
        .resource::<ResourceCatalog>()
        .resolve("bog_clay")
        .unwrap();

    app.world_mut()
        .get_mut::<Inventory>(stash)
        .unwrap()
        .add_stable(bog_clay, 7);

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let world = app.world_mut();
    let summary = world
        .query::<&SettlementStorageSummary>()
        .single(world)
        .unwrap();
    assert_eq!(
        summary.get(bog_clay),
        Some(&crate::gameplay::settlement::ResourceSummary {
            total_owned: 7,
            fetchable_public: 7,
            reserved_or_committed: 0,
        })
    );

    let node_catalog = world.resource::<NodeCatalog>();
    let clay_source = node_catalog.resolve_role("clay_source").unwrap();
    let clay_bank = node_catalog.resolve("clay_bank").unwrap();
    assert_eq!(
        node_catalog
            .nodes_with_role(clay_source)
            .collect::<Vec<_>>(),
        vec![clay_bank]
    );
}

#[test]
fn public_source_reservations_reduce_fetchable_summary_amounts() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    configure_gameplay_schedule(&mut app);
    app.insert_resource(world::GameTime::default());
    app.add_plugins((crate::gameplay::settlement::SettlementPlugin, EconomyPlugin));

    let settlement = app
        .world_mut()
        .spawn(crate::gameplay::settlement::SettlementBundle::new(
            SettlementId::new(13),
            "Reservations",
        ))
        .id();
    let worker = app
        .world_mut()
        .spawn(crate::gameplay::settlement::CitizenBundle::new(
            "Mira", settlement,
        ))
        .id();
    let stash = app
        .world_mut()
        .spawn((
            crate::gameplay::settlement::StarterStashBundle::new(settlement),
            Inventory::default(),
            StorageAccess::Public,
        ))
        .id();
    let sticks = test_id("sticks");

    app.world_mut()
        .get_mut::<Inventory>(stash)
        .unwrap()
        .add_stable(sticks, 10);

    app.world_mut().spawn((
        ResourceReservation,
        BelongsToSettlement(settlement),
        HeldByReservationOwner(worker),
        ReservesTarget(stash),
        Reservation {
            resource: sticks,
            amount: 4,
            kind: ReservationKind::Source,
            purpose: test_reservation_purpose("public_storage_source"),
        },
    ));

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let world = app.world_mut();
    let summary = world
        .query::<&SettlementStorageSummary>()
        .single(world)
        .unwrap();
    assert_eq!(
        summary.get(sticks),
        Some(&ResourceSummary {
            total_owned: 10,
            fetchable_public: 6,
            reserved_or_committed: 4,
        })
    );
}

#[test]
fn renewable_resource_nodes_regrow_ready_stock_over_fixed_time() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    configure_gameplay_schedule(&mut app);
    app.add_plugins(EconomyPlugin);
    app.insert_resource(world::GameTime::default());
    app.insert_resource(world::WorldSeasonState::new(world::Season::Autumn));

    let berries = test_id("berries");
    let renewal = ResourceNodeRenewal::new(6, 2, GameTimeDuration::from_hours(16));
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
            stock: ResourceNodeStock::new(berries, 0),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: Some(renewal),
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        },
    );

    run_fixed_steps_with_game_time(&mut app, 1, Duration::from_secs(4));
    assert_eq!(
        app.world().entity(facet).get::<ResourceNodeStock>(),
        Some(&ResourceNodeStock::new(berries, 2))
    );

    run_fixed_steps_with_game_time(&mut app, 2, Duration::from_secs(4));
    assert_eq!(
        app.world().entity(facet).get::<ResourceNodeStock>(),
        Some(&ResourceNodeStock::new(berries, 6))
    );
}

#[test]
fn seasonal_resource_nodes_with_default_game_time_regrow_on_schedule() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    configure_gameplay_schedule(&mut app);
    app.add_plugins(EconomyPlugin);
    app.insert_resource(world::GameTime::default());
    app.insert_resource(world::WorldSeasonState::new(world::Season::Autumn));

    let berries = test_id("berries");
    let authored = ResourceNodeRenewal::new(6, 2, GameTimeDuration::from_hours(16));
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
            stock: ResourceNodeStock::new(berries, 0),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: Some(authored),
            authored_renewal_profile: Some(AuthoredRenewalSpec::new(
                authored.max_ready(),
                authored.regrow_amount(),
                authored.regrow_interval(),
            )),
            seasonal_profile: Some(berry_bush()),
            seasonal_state: Some(SeasonalNodeState::new(
                SeasonalNodeStatus::Reduced,
                Some(world::Season::Winter),
            )),
            annual_restock: None,
            harvest_work: None,
        },
    );

    run_fixed_steps_with_game_time(&mut app, 1, Duration::from_secs(2));
    assert_eq!(
        app.world().entity(facet).get::<ResourceNodeStock>(),
        Some(&ResourceNodeStock::new(berries, 0))
    );

    run_fixed_steps_with_game_time(&mut app, 1, Duration::from_secs(2));
    assert_eq!(
        app.world().entity(facet).get::<ResourceNodeStock>(),
        Some(&ResourceNodeStock::new(berries, 2))
    );
}

#[test]
fn seasonal_sync_reconfigures_node_renewal_for_the_active_season() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    configure_gameplay_schedule(&mut app);
    app.add_plugins(EconomyPlugin);

    let current_time = world::GameTime::new(1, world::Season::Summer, 1, 0);
    app.insert_resource(current_time);
    app.insert_resource(world::WorldSeasonState::new(world::Season::Summer));

    let berries = test_id("berries");
    let authored = AuthoredRenewalSpec::new(6, 2, GameTimeDuration::from_hours(16));
    let seasonal_profile = berry_bush();
    let spring_renewal =
        authored.with_seasonal_modifier(seasonal_profile.modifier_for(world::Season::Spring));
    let root = app
        .world_mut()
        .spawn(ResourceNodeRootBundle::new(
            crate::gameplay::world::GridPosition::new(3, 3),
            node_kinds::BERRY_BUSH,
        ))
        .id();
    let facet = crate::gameplay::world::runtime::spawn_harvest_facet(
        app.world_mut(),
        root,
        HarvestFacetSeed {
            stock: ResourceNodeStock::new(berries, 6),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: Some(spring_renewal),
            authored_renewal_profile: Some(authored),
            seasonal_profile: Some(seasonal_profile),
            seasonal_state: Some(SeasonalNodeState::new(
                SeasonalNodeStatus::Reduced,
                Some(world::Season::Summer),
            )),
            annual_restock: None,
            harvest_work: None,
        },
    );

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let entity = app.world().entity(facet);
    let expected_renewal =
        authored.with_seasonal_modifier(seasonal_profile.modifier_for(world::Season::Summer));
    let renewal = entity.get::<ResourceNodeRenewal>().unwrap();
    assert_eq!(
        (
            renewal.max_ready(),
            renewal.regrow_amount(),
            renewal.regrow_interval(),
        ),
        (
            expected_renewal.max_ready(),
            expected_renewal.regrow_amount(),
            expected_renewal.regrow_interval(),
        )
    );
    assert!(renewal.next_regrow_time().is_some());
    assert_eq!(
        entity.get::<SeasonalNodeState>(),
        Some(&SeasonalNodeState::new(
            SeasonalNodeStatus::Peak,
            Some(world::Season::Autumn),
        ))
    );
    assert_eq!(
        entity.get::<ResourceNodeStock>(),
        Some(&ResourceNodeStock::new(berries, 6))
    );
}

#[test]
fn spawn_resource_node_clamps_annual_barley_stock_outside_autumn() {
    let mut world = World::new();
    world.insert_resource(world::GameTime::new(1, world::Season::Winter, 1, 0));

    let seasonal_profile = wild_barley_patch();
    let template = HarvestFacetSeed {
        stock: ResourceNodeStock::new(test_id("barley_sheaf"), 8),
        access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
        renewal: None,
        authored_renewal_profile: None,
        seasonal_profile: Some(seasonal_profile),
        seasonal_state: None,
        annual_restock: Some(AnnualRestockState::new(
            AnnualRestockSpec::new(world::Season::Autumn, 1),
            8,
        )),
        harvest_work: Some(HarvestWorkProfile::new(GameTimeDuration::from_hours_f32(
            1.125,
        ))),
    };

    let root = crate::gameplay::world::runtime::spawn_resource_node(
        &mut world,
        crate::gameplay::world::GridPosition::new(8, 5),
        node_kinds::WILD_BARLEY_PATCH,
        &[template],
        world::Season::Winter,
        None,
        None,
    );
    let facet = world
        .get::<world::HarvestFacets>(root)
        .and_then(|facets| facets.first())
        .expect("spawned barley patch should own a harvest facet");
    let entity = world.entity(facet);

    assert_eq!(
        entity.get::<ResourceNodeStock>(),
        Some(&ResourceNodeStock::new(test_id("barley_sheaf"), 0))
    );
    assert_eq!(
        entity.get::<SeasonalNodeState>(),
        Some(&SeasonalNodeState::new(
            SeasonalNodeStatus::Dormant,
            Some(world::Season::Autumn),
        ))
    );
    assert_eq!(
        entity
            .get::<AnnualRestockState>()
            .and_then(|state| state.last_restock_year()),
        None
    );
}

#[test]
fn depleted_depletable_storage_is_despawned_when_empty_and_unreserved() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    configure_gameplay_schedule(&mut app);
    app.add_plugins((crate::gameplay::settlement::SettlementPlugin, EconomyPlugin));

    let stash;
    {
        let world = app.world_mut();
        let settlement = world
            .spawn(crate::gameplay::settlement::SettlementBundle::new(
                SettlementId::new(1),
                "Founders",
            ))
            .id();
        stash = world
            .spawn((
                crate::gameplay::settlement::StarterStashBundle::new(settlement),
                Inventory::default(),
                StorageAccess::Public,
            ))
            .id();
    }

    run_update_step(&mut app);

    assert!(app.world().get_entity(stash).is_err());
}

#[test]
fn depletable_storage_persists_while_inventory_is_non_empty() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    configure_gameplay_schedule(&mut app);
    app.add_plugins((crate::gameplay::settlement::SettlementPlugin, EconomyPlugin));

    let stash;
    {
        let world = app.world_mut();
        let settlement = world
            .spawn(crate::gameplay::settlement::SettlementBundle::new(
                SettlementId::new(1),
                "Founders",
            ))
            .id();
        stash = world
            .spawn((
                crate::gameplay::settlement::StarterStashBundle::new(settlement),
                Inventory::default(),
                StorageAccess::Public,
            ))
            .id();
        let sticks = test_id("sticks");
        world
            .get_mut::<Inventory>(stash)
            .unwrap()
            .add_stable(sticks, 3);
    }

    run_update_step(&mut app);

    assert!(app.world().get_entity(stash).is_ok());
}

#[test]
fn depletable_storage_persists_while_reservation_exists() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    configure_gameplay_schedule(&mut app);
    app.add_plugins((crate::gameplay::settlement::SettlementPlugin, EconomyPlugin));

    let stash;
    {
        let world = app.world_mut();
        let settlement = world
            .spawn(crate::gameplay::settlement::SettlementBundle::new(
                SettlementId::new(1),
                "Founders",
            ))
            .id();
        let worker = world
            .spawn(crate::gameplay::settlement::CitizenBundle::new(
                "Mira", settlement,
            ))
            .id();
        stash = world
            .spawn((
                crate::gameplay::settlement::StarterStashBundle::new(settlement),
                Inventory::default(),
                StorageAccess::Public,
            ))
            .id();
        let sticks = test_id("sticks");
        world.spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(stash),
            Reservation {
                resource: sticks,
                amount: 2,
                kind: ReservationKind::Source,
                purpose: test_reservation_purpose("public_storage_source"),
            },
        ));
    }

    run_update_step(&mut app);

    assert!(app.world().get_entity(stash).is_ok());
}

#[test]
fn harvest_delivery_workflow_refreshes_summary_cleans_reservations_and_regrows_node() {
    let mut harness = activity_runtime_harness();
    let settlement = harness
        .world_mut()
        .spawn(crate::gameplay::settlement::SettlementBundle::new(
            SettlementId::new(21),
            "Harvesters",
        ))
        .id();
    let worker = harness
        .world_mut()
        .spawn(crate::gameplay::settlement::CitizenBundle::new(
            "Mira", settlement,
        ))
        .id();
    let berries = test_id("berries");
    let destination = harness
        .world_mut()
        .spawn((
            BelongsToSettlement(settlement),
            Inventory::default(),
            StorageAccess::Public,
            PublicStorageCapacity(8),
        ))
        .id();
    let (source, facet) = spawn_renewable_berry_source(
        &mut harness,
        2,
        ResourceNodeRenewal::new(2, 2, GameTimeDuration::from_hours(16)),
    );
    let source_reservation = harness
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(facet),
            Reservation {
                resource: berries,
                amount: 2,
                kind: ReservationKind::Source,
                purpose: test_reservation_purpose("harvest_source"),
            },
        ))
        .id();
    let destination_reservation = harness
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(destination),
            Reservation {
                resource: berries,
                amount: 2,
                kind: ReservationKind::Destination,
                purpose: test_reservation_purpose("public_storage_capacity"),
            },
        ))
        .id();

    harness.world_mut().trigger(ExecuteActivity {
        agent: worker,
        activity: HarvestFromNode {
            source,
            resource: berries,
            amount: 2,
        },
    });
    settle_activity(&mut harness);

    assert!(drain_plan_abandonments(&mut harness).is_empty());
    assert!(reservation_released(harness.world(), source_reservation));
    assert!(reservation_active(harness.world(), destination_reservation));
    assert_eq!(
        harness
            .world()
            .entity(worker)
            .get::<Inventory>()
            .unwrap()
            .amount(berries),
        2
    );
    assert_eq!(
        harness.world().entity(facet).get::<ResourceNodeStock>(),
        Some(&ResourceNodeStock::new(berries, 0))
    );

    harness.world_mut().trigger(ExecuteActivity {
        agent: worker,
        activity: DepositToPublicStorage {
            destination,
            resource: berries,
            amount: 2,
        },
    });
    settle_activity(&mut harness);

    assert!(drain_plan_abandonments(&mut harness).is_empty());
    assert!(reservation_released(
        harness.world(),
        destination_reservation
    ));
    assert_eq!(
        harness
            .world()
            .entity(destination)
            .get::<Inventory>()
            .unwrap()
            .amount(berries),
        2
    );
    let worker_ref = harness.world().entity(worker);
    assert!(!worker_ref.contains::<Inventory>());
    assert!(!worker_ref.contains::<StorageAccess>());
    let summary = harness
        .world()
        .get::<SettlementStorageSummary>(settlement)
        .unwrap();
    let berries_summary = summary.get(berries).unwrap();
    assert_eq!(berries_summary.total_owned, 2);
    assert_eq!(berries_summary.fetchable_public, 2);
    assert_eq!(berries_summary.reserved_or_committed, 0);

    run_fixed_step_with_game_time(&mut harness, Duration::from_secs(4));

    assert_eq!(
        harness.world().entity(facet).get::<ResourceNodeStock>(),
        Some(&ResourceNodeStock::new(berries, 2))
    );
}

#[test]
fn partial_public_storage_deposit_marks_worker_for_recovery_and_updates_summary() {
    let mut harness = activity_runtime_harness();
    let settlement = harness
        .world_mut()
        .spawn(crate::gameplay::settlement::SettlementBundle::new(
            SettlementId::new(22),
            "Partial Deposits",
        ))
        .id();
    let sticks = test_id("sticks");
    let worker = harness
        .world_mut()
        .spawn((
            crate::gameplay::settlement::CitizenBundle::new("Tala", settlement),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(sticks, 3);
                inventory
            },
            authored_storage_access(storage_access_role_ids::WORKER_CARRY),
            SuppressPublicStorageHaulJobs,
        ))
        .id();
    let destination = harness
        .world_mut()
        .spawn((
            BelongsToSettlement(settlement),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(sticks, 2);
                inventory
            },
            StorageAccess::Public,
            PublicStorageCapacity(4),
        ))
        .id();
    let reservation = harness
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(destination),
            Reservation {
                resource: sticks,
                amount: 3,
                kind: ReservationKind::Destination,
                purpose: test_reservation_purpose("public_storage_capacity"),
            },
        ))
        .id();

    harness.world_mut().trigger(ExecuteActivity {
        agent: worker,
        activity: DepositToPublicStorage {
            destination,
            resource: sticks,
            amount: 3,
        },
    });
    settle_activity(&mut harness);

    assert!(drain_plan_abandonments(&mut harness).is_empty());
    assert!(reservation_released(harness.world(), reservation));
    assert_eq!(
        harness
            .world()
            .entity(destination)
            .get::<Inventory>()
            .unwrap()
            .amount(sticks),
        4
    );
    let worker_ref = harness.world().entity(worker);
    assert_eq!(
        worker_ref.get::<StorageAccess>(),
        Some(&authored_storage_access(
            storage_access_role_ids::WORKER_CARRY
        ))
    );
    assert_eq!(worker_ref.get::<Inventory>().unwrap().amount(sticks), 1);
    assert!(worker_ref.contains::<NeedsPublicStorageHauling>());
    assert!(!worker_ref.contains::<SuppressPublicStorageHaulJobs>());
    let summary = harness
        .world()
        .get::<SettlementStorageSummary>(settlement)
        .unwrap();
    let sticks_summary = summary.get(sticks).unwrap();
    assert_eq!(sticks_summary.total_owned, 5);
    assert_eq!(sticks_summary.fetchable_public, 4);
    assert_eq!(sticks_summary.reserved_or_committed, 1);
}

#[test]
fn invalid_public_storage_deposit_restores_inventory_releases_reservation_and_reports_failure() {
    let mut harness = activity_runtime_harness();
    let settlement = harness
        .world_mut()
        .spawn(crate::gameplay::settlement::SettlementBundle::new(
            SettlementId::new(23),
            "Rejected Deposits",
        ))
        .id();
    let sticks = test_id("sticks");
    let worker = harness
        .world_mut()
        .spawn((
            crate::gameplay::settlement::CitizenBundle::new("Suri", settlement),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(sticks, 3);
                inventory
            },
            authored_storage_access(storage_access_role_ids::WORKER_CARRY),
            SuppressPublicStorageHaulJobs,
        ))
        .id();
    let destination = harness
        .world_mut()
        .spawn((
            BelongsToSettlement(settlement),
            Inventory::default(),
            StorageAccess::Restricted,
            PublicStorageCapacity(4),
        ))
        .id();
    let reservation = harness
        .world_mut()
        .spawn((
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(worker),
            ReservesTarget(destination),
            Reservation {
                resource: sticks,
                amount: 3,
                kind: ReservationKind::Destination,
                purpose: test_reservation_purpose("public_storage_capacity"),
            },
        ))
        .id();

    harness.world_mut().trigger(ExecuteActivity {
        agent: worker,
        activity: DepositToPublicStorage {
            destination,
            resource: sticks,
            amount: 3,
        },
    });
    settle_activity(&mut harness);

    assert!(reservation_released(harness.world(), reservation));
    let abandonments = drain_plan_abandonments(&mut harness);
    assert_eq!(
        abandonments,
        vec![PlanAbandonment {
            agent: worker,
            reason: ActivityFailureReason::InvalidDestination,
            lifecycle: JobLifecycle::Blocked,
        }]
    );
    assert_eq!(
        harness
            .world()
            .entity(destination)
            .get::<Inventory>()
            .unwrap()
            .amount(sticks),
        0
    );
    let worker_ref = harness.world().entity(worker);
    assert_eq!(
        worker_ref.get::<StorageAccess>(),
        Some(&authored_storage_access(
            storage_access_role_ids::WORKER_CARRY
        ))
    );
    assert_eq!(worker_ref.get::<Inventory>().unwrap().amount(sticks), 3);
    assert!(worker_ref.contains::<SuppressPublicStorageHaulJobs>());
    assert!(!worker_ref.contains::<NeedsPublicStorageHauling>());
    let summary = harness
        .world()
        .get::<SettlementStorageSummary>(settlement)
        .unwrap();
    let sticks_summary = summary.get(sticks).unwrap();
    assert_eq!(sticks_summary.total_owned, 3);
    assert_eq!(sticks_summary.fetchable_public, 0);
    assert_eq!(sticks_summary.reserved_or_committed, 3);
}
