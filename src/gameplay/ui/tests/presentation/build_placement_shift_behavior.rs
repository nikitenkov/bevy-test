use super::support::*;

#[test]
fn building_placement_exits_placement_mode_by_default() {
    let mut app = bootstrapped_gameplay_app();
    app.world_mut()
        .insert_resource(State::new(BuildPlacementState::Active(building_kind(
            "campfire",
        ))));

    // Find a valid placement position.
    let candidate = find_buildable_window_position(app.world_mut(), building_kind("campfire"));

    let mut driver = UiInteractionDriver::new(&mut app);
    driver
        .set_cursor_position(candidate)
        .press_primary_mouse_button()
        .run_world_click_pass();

    app.update();

    assert_eq!(
        *app.world().resource::<State<BuildPlacementState>>().get(),
        BuildPlacementState::Inactive
    );
}

#[test]
fn building_placement_remains_in_placement_mode_when_shift_is_held() {
    let mut app = bootstrapped_gameplay_app();
    app.world_mut()
        .insert_resource(State::new(BuildPlacementState::Active(building_kind(
            "campfire",
        ))));

    // Press Shift
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ShiftLeft);

    // Find a valid placement position.
    let candidate = find_buildable_window_position(app.world_mut(), building_kind("campfire"));

    let mut driver = UiInteractionDriver::new(&mut app);
    driver
        .set_cursor_position(candidate)
        .press_primary_mouse_button()
        .run_world_click_pass();

    app.update();

    assert_eq!(
        *app.world().resource::<State<BuildPlacementState>>().get(),
        BuildPlacementState::Active(building_kind("campfire"))
    );
}
