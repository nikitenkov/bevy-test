use super::*;

#[test]
fn escape_hotkey_prefers_closing_panels_before_canceling_build_placement() {
    assert_eq!(
        escape_hotkey_action(
            &ManagementPanelState::with_active_panel(MANAGEMENT_PANEL_TECH),
            BuildPlacementState::Active(building_kind("hut")),
            FieldDesignationState::Active(CropId::from_authored_key("barley")),
        ),
        UiEscapeAction::CloseManagementPanel
    );
    assert_eq!(
        escape_hotkey_action(
            &ManagementPanelState::default(),
            BuildPlacementState::Inactive,
            FieldDesignationState::Active(CropId::from_authored_key("barley"))
        ),
        UiEscapeAction::CancelFieldDesignation
    );
    assert_eq!(
        escape_hotkey_action(
            &ManagementPanelState::default(),
            BuildPlacementState::Active(building_kind("hut")),
            FieldDesignationState::Inactive,
        ),
        UiEscapeAction::CancelBuildPlacement
    );
    assert_eq!(
        escape_hotkey_action(
            &ManagementPanelState::default(),
            BuildPlacementState::Inactive,
            FieldDesignationState::Inactive,
        ),
        UiEscapeAction::None
    );
}

#[test]
fn opening_a_management_overlay_cancels_live_build_preview_state() {
    let mut app = bootstrapped_gameplay_app();
    app.world_mut()
        .insert_resource(State::new(BuildPlacementState::Active(building_kind(
            "campfire",
        ))));
    let preview_cursor = super::super::super::presentation::find_buildable_window_position(
        app.world_mut(),
        building_kind("campfire"),
    );

    UiInteractionDriver::new(&mut app)
        .set_cursor_position(preview_cursor)
        .run_world_hover_pass();
    assert!(
        app.world()
            .resource::<UiState>()
            .build_preview_hover
            .is_valid_anchor()
    );

    click_launcher_button(&mut app, MANAGEMENT_PANEL_TECH);
    run_update_step_with_runtime_invariants(&mut app);

    assert_eq!(
        app.world()
            .resource::<ManagementPanelState>()
            .active_panel(),
        Some(MANAGEMENT_PANEL_TECH)
    );
    assert_eq!(
        *app.world().resource::<State<BuildPlacementState>>().get(),
        BuildPlacementState::Inactive
    );
    assert_eq!(
        app.world().resource::<UiState>().build_preview_hover,
        BuildPreviewHoverState::Inactive
    );
}

#[test]
fn escape_cancels_active_field_designation_preview() {
    let mut app = bootstrapped_gameplay_app();
    app.world_mut()
        .insert_resource(State::new(FieldDesignationState::Active(
            CropId::from_authored_key("barley"),
        )));
    app.world_mut()
        .resource_mut::<UiState>()
        .field_designation_preview = FieldDesignationPreviewState::Rect {
        start: GridPosition::new(3, 3),
        current: GridPosition::new(4, 4),
        rect: GridRect::new(3, 3, 2, 2),
        validation: Err(FieldPlacementFailureReason::BlockedByBuilding),
    };

    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    run_update_step_with_runtime_invariants(&mut app);

    assert_eq!(
        app.world().resource::<UiState>().field_designation_preview,
        FieldDesignationPreviewState::Inactive
    );

    run_update_step_with_runtime_invariants(&mut app);

    assert_eq!(
        *app.world().resource::<State<FieldDesignationState>>().get(),
        FieldDesignationState::Inactive
    );
}

#[test]
fn compact_launcher_replaces_the_persistent_left_column() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);

    let world = app.world_mut();
    let names = world
        .query::<&Name>()
        .iter(world)
        .map(ToString::to_string)
        .collect::<Vec<_>>();

    assert!(names.iter().any(|name| name == "ManagementLauncher"));
    assert!(!names.iter().any(|name| name == "LeftColumn"));
    assert!(!names.iter().any(|name| name == "ActionPanel"));
    assert!(!names.iter().any(|name| name == "BuildPanel"));
    assert!(!names.iter().any(|name| name == "TechPanel"));
    assert!(!names.iter().any(|name| name == "PrioritiesPanel"));
    assert!(!names.iter().any(|name| name == "TargetsPanel"));
}

#[test]
fn launcher_buttons_toggle_one_management_overlay_at_a_time() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);

    {
        let world = app.world_mut();
        assert_active_management_panel(world, None);
        assert_eq!(
            world
                .query_filtered::<Entity, With<ManagementOverlayRoot>>()
                .iter(world)
                .count(),
            0
        );
    }

    click_launcher_button(&mut app, MANAGEMENT_PANEL_TECH);
    {
        let world = app.world_mut();
        assert_active_management_panel(world, Some(MANAGEMENT_PANEL_TECH));
        assert_eq!(
            world
                .query_filtered::<Entity, With<ManagementOverlayRoot>>()
                .iter(world)
                .count(),
            1
        );
    }

    click_launcher_button(&mut app, MANAGEMENT_PANEL_TARGETS);
    {
        let world = app.world_mut();
        assert_active_management_panel(world, Some(MANAGEMENT_PANEL_TARGETS));
        let names = world
            .query::<&Name>()
            .iter(world)
            .map(ToString::to_string)
            .collect::<Vec<_>>();
        assert!(names.iter().any(|name| name == "TargetsOverlayPanel"));
        assert!(!names.iter().any(|name| name == "TechOverlayPanel"));
    }

    click_launcher_button(&mut app, MANAGEMENT_PANEL_TARGETS);
    {
        let world = app.world_mut();
        assert_active_management_panel(world, None);
        assert_eq!(
            world
                .query_filtered::<Entity, With<ManagementOverlayRoot>>()
                .iter(world)
                .count(),
            0
        );
    }
}

#[test]
fn open_management_overlays_do_not_block_launcher_button_switches() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);

    click_launcher_button(&mut app, MANAGEMENT_PANEL_BUILD);

    let build_overlay_root = {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<ManagementOverlayRoot>>()
            .single(world)
            .unwrap()
    };
    let tech_launcher_button = launcher_button_entity(app.world_mut(), MANAGEMENT_PANEL_TECH);
    let tech_button_position = ui_node_bounds(app.world_mut(), tech_launcher_button).center();

    let mut driver = ScriptedPickingDriver::install(&mut app);
    driver
        .move_mouse_to(tech_button_position)
        .queue_pointer_hits(
            1.0,
            [(build_overlay_root, 0.0), (tech_launcher_button, 0.1)],
        )
        .run_frame();
    driver
        .press_primary(tech_button_position)
        .queue_pointer_hits(
            1.0,
            [(build_overlay_root, 0.0), (tech_launcher_button, 0.1)],
        )
        .run_frame();
    driver
        .release_primary(tech_button_position)
        .queue_pointer_hits(
            1.0,
            [(build_overlay_root, 0.0), (tech_launcher_button, 0.1)],
        )
        .run_frame();

    assert_eq!(
        driver
            .world()
            .resource::<ManagementPanelState>()
            .active_panel(),
        Some(MANAGEMENT_PANEL_TECH)
    );
}

#[test]
fn close_button_uses_the_shared_pointer_path_to_dismiss_the_overlay() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);
    click_launcher_button(&mut app, MANAGEMENT_PANEL_TARGETS);

    let close_button = management_overlay_close_button_entity(app.world_mut());
    UiInteractionDriver::new(&mut app).click_ui_target(close_button);

    assert_eq!(
        app.world()
            .resource::<ManagementPanelState>()
            .active_panel(),
        None
    );
    let overlay_count = {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<ManagementOverlayRoot>>()
            .iter(world)
            .count()
    };
    assert_eq!(overlay_count, 0);
}

#[test]
fn management_overlays_are_owned_by_the_persistent_overlay_host() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);

    let overlay_host = management_overlay_host_entity(app.world_mut());
    let overlay_host_parent = app
        .world()
        .get::<ChildOf>(overlay_host)
        .map(ChildOf::parent);
    let ui_root = app
        .world_mut()
        .query_filtered::<Entity, With<UiRoot>>()
        .single(app.world_mut())
        .unwrap();
    assert_eq!(overlay_host_parent, Some(ui_root));

    click_launcher_button(&mut app, MANAGEMENT_PANEL_TECH);

    let overlay_root = {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<ManagementOverlayRoot>>()
            .single(world)
            .unwrap()
    };
    assert_eq!(
        app.world()
            .get::<ChildOf>(overlay_root)
            .map(ChildOf::parent),
        Some(overlay_host)
    );

    click_launcher_button(&mut app, MANAGEMENT_PANEL_TECH);

    assert!(
        app.world_mut()
            .query_filtered::<Entity, With<ManagementOverlayRoot>>()
            .iter(app.world_mut())
            .next()
            .is_none()
    );
    assert!(app.world().get_entity(overlay_host).is_ok());
}
