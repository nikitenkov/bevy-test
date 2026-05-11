use super::*;

fn configure_runtime_frame_cadence(app: &mut App, frame_duration: Duration) {
    let world = app.world_mut();
    *world.resource_mut::<Time<Virtual>>() = Time::<Virtual>::default();
    *world.resource_mut::<Time<Fixed>>() = Time::<Fixed>::default();
    world
        .resource_mut::<Time<Fixed>>()
        .set_timestep(crate::gameplay::world::GameplayClockPolicy::FIXED_TIMESTEP);
    *world.resource_mut::<Time>() = world.resource::<Time<Virtual>>().as_generic();
    world.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        frame_duration,
    ));
}

fn build_placement_runtime_app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    configure_gameplay_schedule(&mut app);
    app.add_plugins((
        WorldPlugin,
        crate::gameplay::economy::EconomyPlugin,
        SettlementPlugin,
        ConstructionPlugin,
        UiPlugin,
    ));
    app
}

#[test]
fn player_can_open_build_overlay_choose_a_building_and_queue_world_placement() {
    let mut app = build_placement_runtime_app();
    crate::gameplay::ui::authored_data::testing::wait_for_ui_authored_data_ready(&mut app);
    run_update_step_with_runtime_invariants(&mut app);
    let settlement = player_settlement_in_world(app.world_mut()).unwrap();
    assert!(apply_unlock(
        &mut app
            .world_mut()
            .get_mut::<SettlementUnlockState>(settlement)
            .unwrap(),
        FOOD_PREPARATION,
    ));
    run_update_step_with_runtime_invariants(&mut app);

    hud::click_launcher_button(&mut app, MANAGEMENT_PANEL_BUILD);
    let campfire_button =
        hud::build_action_button_entity(app.world_mut(), building_kind("campfire"));
    UiInteractionDriver::new(&mut app).click_ui_target(campfire_button);

    assert_eq!(
        app.world()
            .resource::<ManagementPanelState>()
            .active_panel(),
        None
    );
    assert_eq!(
        *app.world().resource::<State<BuildPlacementState>>().get(),
        BuildPlacementState::Active(building_kind("campfire"))
    );

    let build_cursor =
        presentation::find_buildable_window_position(app.world_mut(), building_kind("campfire"));
    let mut driver = UiInteractionDriver::new(&mut app);
    driver
        .set_cursor_position(build_cursor)
        .run_world_hover_pass();
    let expected_anchor = driver
        .world()
        .resource::<UiState>()
        .build_preview_hover
        .anchor()
        .unwrap();

    driver.press_primary_mouse_button().run_world_click_pass();
    let requests = driver.drain_messages::<PlaceBuildingRequest>();

    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(request.settlement, settlement);
    assert_eq!(request.building, building_kind("campfire"));
    assert_eq!(request.anchor, expected_anchor);
}

#[test]
fn build_requests_spawn_sites_and_mark_navigation_immediately() {
    let mut app = build_placement_runtime_app();
    run_update_step_with_runtime_invariants(&mut app);

    let settlement = app
        .world_mut()
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(app.world_mut())
        .unwrap();
    ensure_player_building_unlocked(app.world_mut(), &building_kind("storage_hut"));

    app.world_mut().write_message(PlaceBuildingRequest {
        settlement,
        building: building_kind("storage_hut"),
        anchor: FOLLOW_UP_STORAGE_HUT_ANCHOR,
    });

    run_fixed_steps(&mut app, 1, UI_RUNTIME_FIXED_TIMESTEP);
    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    let diagnostics = collect_build_placement_snapshot(
        world,
        settlement,
        building_kind("storage_hut"),
        FOLLOW_UP_STORAGE_HUT_ANCHOR,
    );
    assert!(
        diagnostics.site == ScenarioBuildSitePresence::Present,
        "site missing after placement: {diagnostics:?}"
    );
    let site = world
        .query_filtered::<(Entity, &GridPosition, &ConstructionTarget), With<ConstructionSite>>()
        .iter(world)
        .find_map(|(entity, position, target)| {
            (*position == FOLLOW_UP_STORAGE_HUT_ANCHOR
                && *target == ConstructionTarget(building_content_id("storage_hut")))
            .then_some(entity)
        })
        .expect("placed storage hut site should be selected");
    assert_eq!(world.resource::<UiState>().selected_entity, Some(site));

    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap();
    assert_eq!(
        navigation.get(FOLLOW_UP_STORAGE_HUT_ANCHOR),
        Some(crate::gameplay::world::TerrainCell::Blocked(
            crate::gameplay::world::NavigationBlocker::ConstructionSite
        ))
    );
}

#[test]
fn paused_runtime_build_placement_spawns_site_and_selection_without_unpausing() {
    let mut app = build_placement_runtime_app();
    configure_runtime_frame_cadence(
        &mut app,
        crate::gameplay::world::GameplayClockPolicy::FIXED_TIMESTEP,
    );
    app.world_mut().resource_mut::<Time<Virtual>>().pause();

    app.update();

    let settlement = app
        .world_mut()
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(app.world_mut())
        .unwrap();
    ensure_player_building_unlocked(app.world_mut(), &building_kind("storage_hut"));

    app.world_mut().write_message(PlaceBuildingRequest {
        settlement,
        building: building_kind("storage_hut"),
        anchor: FOLLOW_UP_STORAGE_HUT_ANCHOR,
    });

    app.update();

    let world = app.world_mut();
    let diagnostics = collect_build_placement_snapshot(
        world,
        settlement,
        building_kind("storage_hut"),
        FOLLOW_UP_STORAGE_HUT_ANCHOR,
    );
    assert!(
        diagnostics.site == ScenarioBuildSitePresence::Present,
        "paused runtime placement should spawn the site immediately: {diagnostics:?}"
    );
    let site = world
        .query_filtered::<(Entity, &GridPosition, &ConstructionTarget), With<ConstructionSite>>()
        .iter(world)
        .find_map(|(entity, position, target)| {
            (*position == FOLLOW_UP_STORAGE_HUT_ANCHOR
                && *target == ConstructionTarget(building_content_id("storage_hut")))
            .then_some(entity)
        })
        .expect("paused placement should create a construction site entity");
    assert_eq!(world.resource::<UiState>().selected_entity, Some(site));

    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap();
    assert_eq!(
        navigation.get(FOLLOW_UP_STORAGE_HUT_ANCHOR),
        Some(crate::gameplay::world::TerrainCell::Blocked(
            crate::gameplay::world::NavigationBlocker::ConstructionSite
        ))
    );
}

#[test]
fn invalid_build_preview_click_selects_the_blocker_without_queueing_a_request() {
    let mut app = bootstrapped_gameplay_app();
    let hut = {
        let world = app.world_mut();
        world
            .query::<(Entity, &Building)>()
            .iter(world)
            .find_map(|(entity, building)| {
                (*building.content_id() == building_content_id("hut")).then_some(entity)
            })
            .expect("bootstrapped gameplay app should expose a starter hut")
    };
    app.world_mut()
        .insert_resource(State::new(BuildPlacementState::Active(building_kind(
            "campfire",
        ))));
    let blocked_cursor = presentation::startup_window_position(app.world_mut(), "starter hut");

    let mut driver = UiInteractionDriver::new(&mut app);
    driver
        .set_cursor_position(blocked_cursor)
        .run_world_hover_pass();
    let hover = driver
        .world()
        .resource::<UiState>()
        .build_preview_hover
        .clone();
    assert!(hover.anchor().is_some());
    assert!(matches!(hover.validation(), Some(Err(_))));

    driver.press_primary_mouse_button().run_world_click_pass();
    let requests = driver.drain_messages::<PlaceBuildingRequest>();

    assert!(
        requests.is_empty(),
        "invalid build preview clicks should not queue placement"
    );
    assert_eq!(
        driver.world().resource::<UiState>().selected_entity,
        Some(hut)
    );
    assert_eq!(
        *driver
            .world()
            .resource::<State<BuildPlacementState>>()
            .get(),
        BuildPlacementState::Active(building_kind("campfire"))
    );
    assert_eq!(
        driver.world().resource::<UiState>().build_preview_hover,
        hover
    );
}
