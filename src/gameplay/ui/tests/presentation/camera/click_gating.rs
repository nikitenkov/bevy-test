use super::*;
use crate::gameplay::ui::geometry::UiGeometry;

#[test]
fn play_viewport_logical_size_excludes_the_hud_chrome() {
    let theme = default_ui_theme();
    let camera_tuning = default_ui_camera_tuning();
    let geometry = UiGeometry::from_window_size(
        Vec2::new(1280.0, 720.0),
        InspectionPanelChrome::Idle,
        None,
        None,
        None,
        &theme,
        &camera_tuning,
    );

    assert_eq!(
        geometry.play_viewport_origin(),
        Vec2::new(0.0, theme.shell.top_bar_height())
    );
    assert_eq!(
        geometry.play_viewport_size(),
        Vec2::new(
            1280.0,
            720.0 - theme.shell.top_bar_height() - theme.shell.outer_margin
        )
    );
}

#[test]
fn ui_chrome_leaves_the_lower_right_world_space_clickable() {
    let management_panels = load_management_panel_registry();
    let ui_surfaces = crate::gameplay::ui::authored_data::test_ui_authored_data().ui_surfaces;
    let theme = default_ui_theme();
    let camera_tuning = default_ui_camera_tuning();
    let mut window = Window::default();
    window.resolution.set(1280.0, 720.0);
    let window_size = Vec2::new(window.width(), window.height());
    let idle_geometry = UiGeometry::from_window_size(
        window_size,
        InspectionPanelChrome::Idle,
        Some(&ManagementPanelState::default()),
        Some(&management_panels),
        Some(&ui_surfaces),
        &theme,
        &camera_tuning,
    );
    let selected_geometry = UiGeometry::from_window_size(
        window_size,
        InspectionPanelChrome::Selected,
        Some(&ManagementPanelState::default()),
        Some(&management_panels),
        Some(&ui_surfaces),
        &theme,
        &camera_tuning,
    );
    let overlay_geometry = UiGeometry::from_window_size(
        window_size,
        InspectionPanelChrome::Idle,
        Some(&ManagementPanelState::with_active_panel(
            MANAGEMENT_PANEL_TECH,
        )),
        Some(&management_panels),
        Some(&ui_surfaces),
        &theme,
        &camera_tuning,
    );
    let open_world =
        viewport_position_to_window(idle_geometry.play_viewport_size() * Vec2::new(0.2, 0.55));

    assert!(cursor_over_ui_chrome(
        &window,
        idle_geometry.management_launcher.center(),
        InspectionPanelChrome::Idle,
        &ManagementPanelState::default(),
        &management_panels,
        &theme,
    ));
    assert!(cursor_over_ui_chrome(
        &window,
        idle_geometry.top_bar.center(),
        InspectionPanelChrome::Idle,
        &ManagementPanelState::default(),
        &management_panels,
        &theme,
    ));
    assert!(cursor_over_ui_chrome(
        &window,
        idle_geometry.inspection_panel.center(),
        InspectionPanelChrome::Idle,
        &ManagementPanelState::default(),
        &management_panels,
        &theme,
    ));
    assert!(!cursor_over_ui_chrome(
        &window,
        open_world,
        InspectionPanelChrome::Idle,
        &ManagementPanelState::default(),
        &management_panels,
        &theme,
    ));
    assert!(cursor_over_ui_chrome(
        &window,
        overlay_geometry
            .management_overlay
            .unwrap()
            .point(Vec2::new(0.5, 0.3)),
        InspectionPanelChrome::Idle,
        &ManagementPanelState::with_active_panel(MANAGEMENT_PANEL_TECH),
        &management_panels,
        &theme,
    ));
    assert!(idle_geometry.cursor_over_chrome(idle_geometry.top_bar.center()));
    assert!(idle_geometry.cursor_over_chrome(idle_geometry.management_launcher.center()));
    assert!(idle_geometry.cursor_over_chrome(idle_geometry.inspection_panel.center()));
    assert!(!idle_geometry.cursor_over_chrome(open_world));
    assert!(!cursor_over_ui_chrome(
        &window,
        point_below_bounds(idle_geometry.inspection_panel, 32.0, 0.5),
        InspectionPanelChrome::Idle,
        &ManagementPanelState::default(),
        &management_panels,
        &theme,
    ));
    assert!(cursor_over_ui_chrome(
        &window,
        selected_geometry.inspection_panel.center(),
        InspectionPanelChrome::Selected,
        &ManagementPanelState::default(),
        &management_panels,
        &theme,
    ));
    assert!(!cursor_over_ui_chrome(
        &window,
        point_below_bounds(selected_geometry.inspection_panel, 32.0, 0.5),
        InspectionPanelChrome::Selected,
        &ManagementPanelState::default(),
        &management_panels,
        &theme,
    ));
}

#[test]
fn top_bar_clicks_do_not_queue_world_selection_or_build_requests() {
    let mut app = bootstrapped_gameplay_app();
    app.world_mut()
        .insert_resource(State::new(BuildPlacementState::Active(building_kind(
            "campfire",
        ))));
    let top_bar_click = top_bar_center(app.world_mut());

    let (selection, requests) = world_click_outcome(&mut app, top_bar_click);

    assert_eq!(selection, None);
    assert!(
        requests.is_empty(),
        "top-bar clicks should not leak into world placement"
    );
}

#[test]
fn management_launcher_clicks_do_not_queue_world_selection_or_build_requests() {
    let mut app = bootstrapped_gameplay_app();
    app.world_mut()
        .insert_resource(State::new(BuildPlacementState::Active(building_kind(
            "campfire",
        ))));
    let launcher_click = management_launcher_center(app.world_mut());

    let (selection, requests) = world_click_outcome(&mut app, launcher_click);

    assert_eq!(selection, None);
    assert!(
        requests.is_empty(),
        "launcher clicks should not leak into world placement"
    );
}

#[test]
fn management_overlay_clicks_do_not_queue_world_selection_or_build_requests() {
    let mut app = bootstrapped_gameplay_app();
    let management_panels = load_management_panel_registry();
    app.world_mut()
        .insert_resource(State::new(BuildPlacementState::Active(building_kind(
            "campfire",
        ))));
    app.world_mut()
        .insert_resource(ManagementPanelState::with_active_panel(
            MANAGEMENT_PANEL_BUILD,
        ));
    let theme = app.world().resource::<UiTheme>().clone();
    let camera_tuning = default_ui_camera_tuning();
    let overlay_click = test_geometry(
        &theme,
        &camera_tuning,
        primary_window_size(app.world_mut()),
        None,
        Some(app.world().resource::<ManagementPanelState>()),
        Some(&management_panels),
    )
    .management_overlay
    .unwrap()
    .point(Vec2::new(0.5, 0.3));

    assert!(
        build_preview_has_valid_anchor(&mut app, overlay_click),
        "expected a valid preview under the overlay cursor"
    );

    let (selection, requests) = world_click_outcome(&mut app, overlay_click);

    assert_eq!(selection, None);
    assert!(
        requests.is_empty(),
        "management overlay clicks should not leak into world placement"
    );
}

#[test]
fn inspection_panel_clicks_do_not_queue_world_selection_or_build_requests() {
    let mut app = bootstrapped_gameplay_app();
    let hut = starter_hut_entity(app.world_mut());
    app.world_mut().resource_mut::<UiState>().selected_entity = Some(hut);
    app.world_mut()
        .insert_resource(State::new(BuildPlacementState::Active(building_kind(
            "campfire",
        ))));
    let inspection_click =
        inspection_panel_center(app.world_mut(), InspectionPanelChrome::Selected);

    let (selection, requests) = world_click_outcome(&mut app, inspection_click);

    assert_eq!(selection, Some(hut));
    assert!(
        requests.is_empty(),
        "inspection-panel clicks should not leak into world placement"
    );
}

#[test]
fn projected_world_clicks_select_the_expected_landmark_target() {
    let mut app = bootstrapped_gameplay_app();
    let hut = starter_hut_entity(app.world_mut());
    let hut_position = startup_window_position(app.world_mut(), "starter hut");

    let (selection, requests) = world_click_outcome(&mut app, hut_position);

    assert_eq!(selection, Some(hut));
    assert!(
        requests.is_empty(),
        "selection clicks should not queue placement when build mode is inactive"
    );
}

#[test]
fn world_clicks_just_outside_selected_inspection_chrome_can_still_queue_build_requests() {
    let mut app = bootstrapped_gameplay_app();
    let hut = starter_hut_entity(app.world_mut());
    app.world_mut().resource_mut::<UiState>().selected_entity = Some(hut);
    app.world_mut()
        .insert_resource(State::new(BuildPlacementState::Active(building_kind(
            "campfire",
        ))));
    let candidate = selected_inspection_adjacent_world_point(&mut app);

    let (selection, requests) = world_click_outcome(&mut app, candidate);

    assert_eq!(selection, Some(hut));
    assert_eq!(requests.len(), 1);
}

#[test]
fn build_button_presses_do_not_fall_through_to_same_frame_world_placement() {
    let mut app = bootstrapped_gameplay_app();
    let settlement = player_settlement_in_world(app.world_mut()).unwrap();
    assert!(apply_unlock(
        &mut app
            .world_mut()
            .get_mut::<SettlementUnlockState>(settlement)
            .unwrap(),
        FOOD_PREPARATION,
    ));
    run_update_step_with_runtime_invariants(&mut app);

    let launcher = management_launcher_button_entity(app.world_mut(), MANAGEMENT_PANEL_BUILD);
    UiInteractionDriver::new(&mut app).click_ui_target(launcher);

    let build_button = build_action_button_entity(app.world_mut(), building_kind("campfire"));
    let build_button_position = ui_node_bounds(app.world_mut(), build_button).center();
    let initial_site_count = {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<ConstructionSite>>()
            .iter(world)
            .count()
    };

    UiInteractionDriver::new(&mut app).set_cursor_position(build_button_position);
    let mut picking = ScriptedPickingDriver::install(&mut app);
    picking
        .move_mouse_to(build_button_position)
        .queue_pointer_hits(1.0, [(build_button, 0.0)])
        .run_frame();
    picking
        .world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    picking
        .press_primary(build_button_position)
        .queue_pointer_hits(1.0, [(build_button, 0.0)])
        .run_frame();

    assert_eq!(
        *picking
            .world()
            .resource::<State<BuildPlacementState>>()
            .get(),
        BuildPlacementState::Active(building_kind("campfire"))
    );
    assert_eq!(
        picking
            .world()
            .resource::<ManagementPanelState>()
            .active_panel(),
        None
    );
    let site_count_after_click = {
        let world = picking.world_mut();
        world
            .query_filtered::<Entity, With<ConstructionSite>>()
            .iter(world)
            .count()
    };
    assert_eq!(site_count_after_click, initial_site_count);

    picking
        .world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .release(MouseButton::Left);
    picking
        .release_primary(build_button_position)
        .queue_pointer_hits(1.0, [(build_button, 0.0)])
        .run_frame();
}
