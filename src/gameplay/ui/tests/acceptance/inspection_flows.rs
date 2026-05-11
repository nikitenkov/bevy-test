use super::*;

#[test]
fn player_can_select_a_world_target_and_drive_the_inspection_panel() {
    let mut app = bootstrapped_gameplay_app();
    enable_strict_ecs_error_handler(&mut app);
    run_update_step_with_runtime_invariants(&mut app);

    let hut = {
        let world = app.world_mut();
        world
            .query::<(Entity, &Building)>()
            .iter(world)
            .find_map(|(entity, building)| {
                (*building.content_id() == building_content_id("hut")).then_some(entity)
            })
            .unwrap()
    };
    let hut_cursor = presentation::startup_window_position(app.world_mut(), "starter hut");
    UiInteractionDriver::new(&mut app)
        .set_cursor_position(hut_cursor)
        .press_primary_mouse_button()
        .run_world_click_pass();

    assert_eq!(app.world().resource::<UiState>().selected_entity, Some(hut));

    let settlement = player_settlement_in_world(app.world_mut());
    let diagnostics = collect_settlement_diagnostics_snapshot(app.world_mut(), settlement);
    let view = inspection::expect_building_inspection(inspection::collect_inspection_view(
        app.world_mut(),
        &diagnostics,
    ));
    assert_eq!(view.kind, building_kind("hut"));
    assert_eq!(view.name, "Hut");
}

#[test]
fn player_can_select_wildlife_and_inspect_shared_need_state() {
    let mut app = bootstrapped_gameplay_app();
    enable_strict_ecs_error_handler(&mut app);
    run_update_step_with_runtime_invariants(&mut app);

    let (wildlife, species, wildlife_cursor) = {
        let world = app.world_mut();
        let deer = WildlifeSpeciesId::from_authored_key("deer");
        let (wildlife, species, position, grid_position) = world
            .query_filtered::<(
                Entity,
                &WildlifeSpeciesId,
                &PhysicalPosition,
                Option<&GridPosition>,
            ), With<Wildlife>>()
            .iter(world)
            .min_by_key(|(_, species, _, _)| match species {
                species if **species == deer => 0,
                _ => 1,
            })
            .map(|(entity, species, position, grid_position)| {
                (entity, *species, position.0, grid_position.copied())
            })
            .expect("bootstrapped app should spawn wildlife");
        if let Some(grid_position) = grid_position {
            world
                .resource_mut::<crate::gameplay::world::WorldExplorationState>()
                .set_cell_visible(grid_position);
        }
        let cursor = presentation::world_point_to_window_position(
            world,
            presentation::vec2_to_world_point(position, 0.0),
        )
        .expect("wildlife position should project into the play viewport");
        (wildlife, species, cursor)
    };

    UiInteractionDriver::new(&mut app)
        .set_cursor_position(wildlife_cursor)
        .press_primary_mouse_button()
        .run_world_click_pass();

    assert_eq!(
        app.world().resource::<UiState>().selected_entity,
        Some(wildlife)
    );

    let settlement = player_settlement_in_world(app.world_mut());
    let diagnostics = collect_settlement_diagnostics_snapshot(app.world_mut(), settlement);
    let view = inspection::expect_wildlife_inspection(inspection::collect_inspection_view(
        app.world_mut(),
        &diagnostics,
    ));
    assert_eq!(
        view.species,
        WildlifeSpeciesView::Known {
            id: species,
            label: WildlifeSpeciesRegistry::shared().label(species).to_string(),
        }
    );
    assert_eq!(view.life_state, LifeState::Alive);
}

#[test]
fn player_can_select_the_starter_stash_and_inspect_its_inventory() {
    let mut app = bootstrapped_gameplay_app();
    enable_strict_ecs_error_handler(&mut app);
    run_update_step_with_runtime_invariants(&mut app);

    let (stash, expected_inventory) = {
        let world = app.world_mut();
        let stash = world
            .query_filtered::<Entity, With<StarterStash>>()
            .single(world)
            .unwrap();
        let inventory = world.get::<Inventory>(stash).cloned().unwrap_or_default();
        (stash, inventory)
    };
    let stash_cursor = presentation::startup_window_position(app.world_mut(), "starter stash");
    UiInteractionDriver::new(&mut app)
        .set_cursor_position(stash_cursor)
        .press_primary_mouse_button()
        .run_world_click_pass();

    assert_eq!(
        app.world().resource::<UiState>().selected_entity,
        Some(stash)
    );

    let settlement = player_settlement_in_world(app.world_mut());
    let diagnostics = collect_settlement_diagnostics_snapshot(app.world_mut(), settlement);
    let view = inspection::expect_starter_stash_inspection(inspection::collect_inspection_view(
        app.world_mut(),
        &diagnostics,
    ));
    assert_eq!(view.name, "Starter Stash");
    assert_eq!(view.storage.access, StorageAccess::Public);
    assert_eq!(view.storage.stored, expected_inventory);
}
