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

#[test]
fn tech_and_build_buttons_share_the_scripted_pointer_path() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);

    click_launcher_button(&mut app, MANAGEMENT_PANEL_TECH);
    let primitive_crafting = authored_unlock("primitive_crafting");
    let primitive_crafting_button =
        unlock_action_button_entity(app.world_mut(), primitive_crafting.clone());
    UiInteractionDriver::new(&mut app).click_ui_target(primitive_crafting_button);
    run_fixed_steps(&mut app, 1, UI_RUNTIME_FIXED_TIMESTEP);

    let settlement = player_settlement_in_world(app.world_mut()).unwrap();
    assert!(
        app.world()
            .get::<SettlementUnlockState>(settlement)
            .unwrap()
            .is_unlocked(primitive_crafting)
    );
    assert_eq!(
        app.world()
            .resource::<ManagementPanelState>()
            .active_panel(),
        Some(MANAGEMENT_PANEL_TECH)
    );

    click_launcher_button(&mut app, MANAGEMENT_PANEL_BUILD);
    let crafters_hut_button =
        build_action_button_entity(app.world_mut(), building_kind("crafters_hut"));
    UiInteractionDriver::new(&mut app).click_ui_target(crafters_hut_button);

    assert_eq!(
        *app.world().resource::<State<BuildPlacementState>>().get(),
        BuildPlacementState::Active(building_kind("crafters_hut"))
    );
    assert_eq!(
        app.world()
            .resource::<ManagementPanelState>()
            .active_panel(),
        None
    );

    click_launcher_button(&mut app, MANAGEMENT_PANEL_BUILD);
    let barley_field_button = field_action_button_entity(app.world_mut(), "barley");
    UiInteractionDriver::new(&mut app).click_ui_target(barley_field_button);

    assert_eq!(
        *app.world().resource::<State<FieldDesignationState>>().get(),
        FieldDesignationState::Active(crate::gameplay::farming::CropId::from_authored_key(
            "barley",
        ))
    );
    assert_eq!(
        app.world()
            .resource::<ManagementPanelState>()
            .active_panel(),
        None
    );
}

#[test]
fn tech_unlocks_through_normal_runtime_frames() {
    let mut app = bootstrapped_gameplay_app();
    configure_runtime_frame_cadence(
        &mut app,
        crate::gameplay::world::GameplayClockPolicy::FIXED_TIMESTEP,
    );

    app.update();

    click_launcher_button(&mut app, MANAGEMENT_PANEL_TECH);
    let primitive_crafting = authored_unlock("primitive_crafting");
    let primitive_crafting_button =
        unlock_action_button_entity(app.world_mut(), primitive_crafting.clone());
    UiInteractionDriver::new(&mut app).click_ui_target(primitive_crafting_button);

    let settlement = player_settlement_in_world(app.world_mut()).unwrap();
    assert!(
        app.world()
            .get::<SettlementUnlockState>(settlement)
            .unwrap()
            .is_unlocked(primitive_crafting),
        "normal runtime frames should carry a tech-click request through the built-in fixed loop"
    );
}

#[test]
fn tech_unlocks_are_not_blocked_when_simulation_is_paused() {
    let mut app = bootstrapped_gameplay_app();
    configure_runtime_frame_cadence(
        &mut app,
        crate::gameplay::world::GameplayClockPolicy::FIXED_TIMESTEP,
    );
    app.world_mut().resource_mut::<Time<Virtual>>().pause();

    app.update();

    click_launcher_button(&mut app, MANAGEMENT_PANEL_TECH);
    let primitive_crafting = authored_unlock("primitive_crafting");
    let primitive_crafting_button =
        unlock_action_button_entity(app.world_mut(), primitive_crafting.clone());
    UiInteractionDriver::new(&mut app).click_ui_target(primitive_crafting_button);

    let settlement = player_settlement_in_world(app.world_mut()).unwrap();
    assert!(
        app.world()
            .get::<SettlementUnlockState>(settlement)
            .unwrap()
            .is_unlocked(primitive_crafting),
        "tech unlocks should remain interactive while the simulation clock is paused"
    );
}

#[test]
fn management_adjustments_are_not_blocked_when_simulation_is_paused() {
    let mut app = bootstrapped_gameplay_app();
    configure_runtime_frame_cadence(
        &mut app,
        crate::gameplay::world::GameplayClockPolicy::FIXED_TIMESTEP,
    );
    app.world_mut().resource_mut::<Time<Virtual>>().pause();

    app.update();

    click_launcher_button(&mut app, MANAGEMENT_PANEL_PRIORITIES);
    let adjust_button =
        priority_adjust_button_entity(app.world_mut(), WorkCategory::Construction, 1);
    UiInteractionDriver::new(&mut app).click_ui_target(adjust_button);

    let settlement = player_settlement_in_world(app.world_mut()).unwrap();
    assert_eq!(
        app.world()
            .get::<SettlementLaborPriorities>(settlement)
            .unwrap()
            .get(WorkCategory::Construction),
        Some(2),
        "management adjustments should remain interactive while the simulation clock is paused"
    );
}

#[test]
fn management_action_cards_sync_copy_and_tones_from_stable_action_ids() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);

    click_launcher_button(&mut app, MANAGEMENT_PANEL_BUILD);
    run_update_step_with_runtime_invariants(&mut app);

    let build_action_id =
        crate::gameplay::management_actions::management_build_action_id(building_kind("hut"));
    let build_button = build_action_button_entity(app.world_mut(), building_kind("hut"));
    {
        let world = app.world_mut();
        let expected = world
            .resource::<UiFrameReadModel>()
            .hud
            .management
            .action(&build_action_id)
            .cloned()
            .unwrap();
        let theme = world.resource::<UiTheme>().clone();
        let (text, background) = action_card_button_state(world, build_button);

        assert_eq!(text, expected.text);
        assert_eq!(
            background,
            background_for_hud_action_tone(&theme, expected.tone)
        );
    }

    let field_action_id =
        crate::gameplay::management_actions::management_field_designation_action_id("barley");
    let field_button = field_action_button_entity(app.world_mut(), "barley");
    {
        let world = app.world_mut();
        let expected = world
            .resource::<UiFrameReadModel>()
            .hud
            .management
            .action(&field_action_id)
            .cloned()
            .unwrap();
        let theme = world.resource::<UiTheme>().clone();
        let (text, background) = action_card_button_state(world, field_button);

        assert_eq!(text, expected.text);
        assert_eq!(
            background,
            background_for_hud_action_tone(&theme, expected.tone)
        );
    }

    click_launcher_button(&mut app, MANAGEMENT_PANEL_TECH);
    run_update_step_with_runtime_invariants(&mut app);

    let basic_shelter = authored_unlock("basic_shelter");
    let unlock_action_id =
        crate::gameplay::management_actions::management_unlock_action_id(basic_shelter.clone());
    let unlock_button = unlock_action_button_entity(app.world_mut(), basic_shelter);
    {
        let world = app.world_mut();
        let expected = world
            .resource::<UiFrameReadModel>()
            .hud
            .management
            .action(&unlock_action_id)
            .cloned()
            .unwrap();
        let theme = world.resource::<UiTheme>().clone();
        let (text, background) = action_card_button_state(world, unlock_button);

        assert_eq!(text, expected.text);
        assert_eq!(
            background,
            background_for_hud_action_tone(&theme, expected.tone)
        );
    }
}

#[test]
fn build_action_cards_refresh_in_place_when_unlock_state_changes() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);
    click_launcher_button(&mut app, MANAGEMENT_PANEL_BUILD);
    run_update_step_with_runtime_invariants(&mut app);

    let settlement = player_settlement_in_world(app.world_mut()).unwrap();
    let build_action_id = crate::gameplay::management_actions::management_build_action_id(
        building_kind("crafters_hut"),
    );
    let button = build_action_button_entity(app.world_mut(), building_kind("crafters_hut"));
    let theme = app.world().resource::<UiTheme>().clone();
    let (before_text, before_background) = action_card_button_state(app.world_mut(), button);
    let before = app
        .world()
        .resource::<UiFrameReadModel>()
        .hud
        .management
        .action(&build_action_id)
        .cloned()
        .expect("build overlay should expose the crafter hut card");
    assert_eq!(
        before.tone,
        crate::gameplay::read_model::hud::HudActionTone::Disabled
    );

    {
        let mut unlocks = app
            .world_mut()
            .get_mut::<SettlementUnlockState>(settlement)
            .unwrap();
        assert!(apply_unlock(
            &mut unlocks,
            authored_unlock("primitive_crafting"),
        ));
    }
    run_update_step_with_runtime_invariants(&mut app);
    run_update_step_with_runtime_invariants(&mut app);

    let after = app
        .world()
        .resource::<UiFrameReadModel>()
        .hud
        .management
        .action(&build_action_id)
        .cloned()
        .expect("build overlay should keep the crafter hut card after unlocking it");
    let (after_text, after_background) = action_card_button_state(app.world_mut(), button);

    assert_ne!(
        after.tone,
        crate::gameplay::read_model::hud::HudActionTone::Disabled
    );
    assert_eq!(after_text, after.text);
    assert_eq!(
        after_background,
        background_for_hud_action_tone(&theme, after.tone)
    );
    assert_ne!(after_text, before_text);
    assert_ne!(after_background, before_background);
}

#[test]
fn priorities_buttons_adjust_labor_priorities_through_pointer_observers() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);
    click_launcher_button(&mut app, MANAGEMENT_PANEL_PRIORITIES);

    let adjust_button =
        priority_adjust_button_entity(app.world_mut(), WorkCategory::Construction, 1);
    UiInteractionDriver::new(&mut app).click_ui_target(adjust_button);
    run_fixed_steps(&mut app, 1, UI_RUNTIME_FIXED_TIMESTEP);

    let settlement = player_settlement_in_world(app.world_mut()).unwrap();
    assert_eq!(
        app.world()
            .get::<SettlementLaborPriorities>(settlement)
            .unwrap()
            .get(WorkCategory::Construction),
        Some(2)
    );
}

#[test]
fn targets_buttons_adjust_reserves_and_stock_goals_through_pointer_observers() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);
    click_launcher_button(&mut app, MANAGEMENT_PANEL_TARGETS);

    let reserve_days_button = reserve_days_adjust_button_entity(app.world_mut(), 1);
    let sticks_target_button =
        resource_target_adjust_button_entity(app.world_mut(), test_id("sticks"), 1);
    let mut driver = UiInteractionDriver::new(&mut app);
    driver
        .click_ui_target(reserve_days_button)
        .click_ui_target(sticks_target_button);
    drop(driver);
    run_fixed_steps(&mut app, 1, UI_RUNTIME_FIXED_TIMESTEP);

    let settlement = player_settlement_in_world(app.world_mut()).unwrap();
    let targets = app
        .world()
        .get::<SettlementResourceTargets>(settlement)
        .unwrap();
    assert_eq!(targets.reserve_days(), 6);
    assert_eq!(targets.get(test_id("sticks")), Some(16));
}

#[test]
fn birth_reserve_days_button_adjusts_birth_reserve_through_the_shared_days_observer() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);
    click_launcher_button(&mut app, MANAGEMENT_PANEL_TARGETS);

    let settlement = player_settlement_in_world(app.world_mut()).unwrap();
    let initial = app
        .world()
        .get::<SettlementResourceTargets>(settlement)
        .unwrap()
        .birth_reserve_days();

    let button = birth_reserve_days_adjust_button_entity(app.world_mut(), 1);
    UiInteractionDriver::new(&mut app).click_ui_target(button);
    run_fixed_steps(&mut app, 1, UI_RUNTIME_FIXED_TIMESTEP);

    let settlement = player_settlement_in_world(app.world_mut()).unwrap();
    assert_eq!(
        app.world()
            .get::<SettlementResourceTargets>(settlement)
            .unwrap()
            .birth_reserve_days(),
        initial + 1
    );
}

#[test]
fn scroll_columns_with_synthetic_geometry_still_use_real_pointer_hover_and_wheel_input() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);
    click_launcher_button(&mut app, MANAGEMENT_PANEL_BUILD);
    let column = management_overlay_scrollable_column_entity(app.world_mut());
    {
        let world = app.world_mut();
        let theme = world.resource::<UiTheme>().clone();
        let mut computed = *world.get::<ComputedNode>(column).unwrap();
        let overlay = theme.shell.management_overlay();
        computed.size = Vec2::new(overlay.width - 20.0, 120.0);
        computed.content_size = Vec2::new(overlay.width - 20.0, 320.0);
        computed.inverse_scale_factor = 1.0;
        world.entity_mut(column).insert((
            computed,
            bevy::ui::UiGlobalTransform::from_translation(Vec2::new(640.0, 240.0)),
        ));
    }
    let world_cursor = startup_window_position(app.world_mut(), "starter hut");

    let mut driver = UiInteractionDriver::new(&mut app);
    driver
        .move_pointer_to(world_cursor)
        .send_mouse_wheel_line(-3.0)
        .run_update_frame();

    assert_scalar_eq(driver.world().get::<ScrollPosition>(column).unwrap().y, 0.0);

    driver
        .hover_ui_target(column)
        .send_mouse_wheel_line(-3.0)
        .run_update_frame();

    assert!(
        driver.world().get::<ScrollPosition>(column).unwrap().y > 0.0,
        "hovered columns should consume wheel input and advance scroll position"
    );
}
