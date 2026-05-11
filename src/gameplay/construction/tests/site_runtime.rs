use super::test_fixtures::drain_messages;
use super::*;
use crate::gameplay::settlement::remove_promoted_sites_from_build_queues;
use crate::gameplay::testing::runtime::TestAppBuilder;
use bevy::ecs::system::RunSystemOnce;

#[test]
fn sync_construction_site_states_emits_transition_and_promotion_events() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(ConstructionPlugin);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(4), "Builders"))
        .id();

    let site = app
        .world_mut()
        .spawn((
            ConstructionSiteBundle::new(settlement),
            ConstructionTarget(BuildingContentId::from("campfire")),
        ))
        .id();

    run_update_steps(&mut app, 1);
    assert!(drain_messages::<ConstructionStateChanged>(&mut app).is_empty());

    {
        let mut site_ref = app.world_mut().entity_mut(site);
        *site_ref.get_mut::<Inventory>().unwrap() =
            building_inventory_supplied(&BuildingContentId::from("campfire"));
    }

    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    {
        let messages = drain_messages::<ConstructionStateChanged>(&mut app);
        assert_eq!(messages.len(), 1);
        let msg = &messages[0];
        assert_eq!(msg.entity, site);
        assert_eq!(msg.previous, ConstructionState::Planned);
        assert_eq!(msg.current, ConstructionState::Supplied);
    }

    {
        let mut site_ref = app.world_mut().entity_mut(site);
        *site_ref.get_mut::<ActiveBuilders>().unwrap() = ActiveBuilders(1);
    }

    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    {
        let messages = drain_messages::<ConstructionStateChanged>(&mut app);
        assert_eq!(messages.len(), 1);
        let msg = &messages[0];
        assert_eq!(msg.entity, site);
        assert_eq!(msg.previous, ConstructionState::Supplied);
        assert_eq!(msg.current, ConstructionState::UnderConstruction);
    }

    {
        let mut site_ref = app.world_mut().entity_mut(site);
        *site_ref.get_mut::<RemainingConstructionWork>().unwrap() = RemainingConstructionWork(0);
    }

    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    {
        let messages = drain_messages::<ConstructionStateChanged>(&mut app);
        assert_eq!(messages.len(), 1);
        let msg = &messages[0];
        assert_eq!(msg.entity, site);
        assert_eq!(msg.previous, ConstructionState::UnderConstruction);
        assert_eq!(msg.current, ConstructionState::Completed);

        let promoted_messages = drain_messages::<BuildingPromoted>(&mut app);
        assert_eq!(promoted_messages.len(), 1);
        let promoted_msg = &promoted_messages[0];
        assert_eq!(promoted_msg.entity, site);
        assert_eq!(promoted_msg.building, BuildingContentId::from("campfire"));
    }
}

#[test]
fn promoted_sites_are_removed_from_their_settlement_build_queue() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(ConstructionPlugin);
    let settlement = app
        .world_mut()
        .spawn((
            SettlementBundle::new(SettlementId::new(5), "Builders"),
            SettlementBuildQueue::default(),
        ))
        .id();

    let site = run_spawn_test_construction_site(
        app.world_mut(),
        settlement,
        BuildingContentId::from("campfire"),
        GridPosition::new(8, 6),
    );

    run_update_steps(&mut app, 1);

    {
        let mut site_ref = app.world_mut().entity_mut(site);
        *site_ref.get_mut::<Inventory>().unwrap() =
            building_inventory_supplied(&BuildingContentId::from("campfire"));
        *site_ref.get_mut::<RemainingConstructionWork>().unwrap() = RemainingConstructionWork(0);
    }

    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);
    app.world_mut()
        .run_system_once(remove_promoted_sites_from_build_queues)
        .expect("promotion queue cleanup should run");

    let queue_entries: Vec<_> = app
        .world()
        .get::<SettlementBuildQueue>(settlement)
        .unwrap()
        .iter()
        .collect();
    assert!(
        queue_entries.is_empty(),
        "promoted construction sites should no longer appear in the build queue"
    );
}

#[test]
fn sync_construction_site_states_skips_no_op_recomputations() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(ConstructionPlugin);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(6), "Builders"))
        .id();

    let site = app
        .world_mut()
        .spawn((
            ConstructionSiteBundle::new(settlement),
            ConstructionTarget(BuildingContentId::from("campfire")),
        ))
        .id();

    run_update_steps(&mut app, 1);

    {
        let mut site_ref = app.world_mut().entity_mut(site);
        site_ref
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("berries"), 1);
    }

    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    assert!(drain_messages::<ConstructionStateChanged>(&mut app).is_empty());
    assert_eq!(
        app.world().get::<ConstructionState>(site),
        Some(&ConstructionState::Planned)
    );
}

#[test]
fn invalid_construction_targets_do_not_crash_or_emit_promotion_events() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(ConstructionPlugin);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(7), "Builders"))
        .id();

    let site = app
        .world_mut()
        .spawn((
            ConstructionSiteBundle::new(settlement),
            ConstructionTarget(BuildingContentId::from("bogus_building")),
        ))
        .id();

    run_update_steps(&mut app, 1);
    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    assert!(drain_messages::<ConstructionStateChanged>(&mut app).is_empty());
    assert!(drain_messages::<BuildingPromoted>(&mut app).is_empty());
    assert!(app.world().get::<Building>(site).is_none());
    assert!(app.world().get::<ConstructionSite>(site).is_some());
}
