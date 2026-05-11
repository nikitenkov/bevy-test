use super::support::*;

fn starter_hut_entity(world: &mut World) -> Entity {
    world
        .query::<(Entity, &Building)>()
        .iter(world)
        .find_map(|(entity, building)| {
            (*building.content_id()
                == crate::gameplay::construction::prelude::BuildingContentId::from("hut"))
            .then_some(entity)
        })
        .unwrap()
}

fn management_launcher_button_entity(world: &mut World, panel: &str) -> Entity {
    world
        .query::<(Entity, &ManagementLauncherButton)>()
        .iter(world)
        .find_map(|(entity, button)| (button.0 == panel).then_some(entity))
        .unwrap()
}

fn build_action_button_entity(
    world: &mut World,
    building: crate::gameplay::construction::prelude::BuildingContentId,
) -> Entity {
    let action_id = crate::gameplay::management_actions::management_build_action_id(&building);

    world
        .query::<(Entity, &ManagementActionButton)>()
        .iter(world)
        .find_map(|(entity, button)| (button.0 == action_id).then_some(entity))
        .unwrap()
}

fn build_preview_has_valid_anchor(app: &mut App, cursor_position: Vec2) -> bool {
    if let Some(building) = app
        .world()
        .resource::<State<BuildPlacementState>>()
        .get()
        .building()
    {
        ensure_player_building_unlocked(app.world_mut(), &building);
    }
    let hover = {
        let mut driver = UiInteractionDriver::new(app);
        driver.set_cursor_position(cursor_position);
        driver
            .world_mut()
            .run_system_once(crate::gameplay::ui::camera::update_build_preview_state)
            .unwrap();
        driver
            .world()
            .resource::<UiState>()
            .build_preview_hover
            .clone()
    };
    hover.is_valid_anchor()
}

fn selected_inspection_adjacent_world_point(app: &mut App) -> Vec2 {
    let theme = app.world().resource::<UiTheme>().clone();
    let camera_tuning = default_ui_camera_tuning();
    let bounds = test_geometry(
        &theme,
        &camera_tuning,
        primary_window_size(app.world_mut()),
        Some(InspectionPanelChrome::Selected),
        None,
        None,
    )
    .inspection_panel;
    [24.0, 48.0, 72.0, 96.0, 120.0]
        .into_iter()
        .flat_map(|offset| {
            [0.15, 0.35, 0.55, 0.75]
                .into_iter()
                .map(move |y_fraction| point_left_of_bounds(bounds, offset, y_fraction))
        })
        .find(|cursor| build_preview_has_valid_anchor(app, *cursor))
        .expect("expected a valid build anchor near the inspection panel boundary")
}

fn world_click_outcome(
    app: &mut App,
    cursor_position: Vec2,
) -> (Option<Entity>, Vec<PlaceBuildingRequest>) {
    let mut driver = UiInteractionDriver::new(app);
    driver
        .set_cursor_position(cursor_position)
        .press_primary_mouse_button()
        .run_world_click_pass();
    let selected_entity = driver.world().resource::<UiState>().selected_entity;
    let requests = driver.drain_messages::<PlaceBuildingRequest>();
    (selected_entity, requests)
}

fn run_until_world_camera_initialized(app: &mut App) {
    for _ in 0..64 {
        run_update_step_with_runtime_invariants(app);
        let initialized = {
            let world = app.world_mut();
            world
                .query_filtered::<&RtsCameraController, With<WorldCamera>>()
                .single(world)
                .is_ok_and(|controller| controller.initialized)
        };
        if initialized {
            return;
        }
    }

    panic!("expected the world camera controller to initialize");
}

mod click_gating;
mod orbiting;
mod startup_framing;
mod startup_override;
