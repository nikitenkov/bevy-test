use bevy::ecs::system::{RunSystemOnce, SystemState};

use super::*;
use crate::gameplay::construction::placement::{
    BuildingPlacementValidationError, PlacementFailureReason, RuntimeBuildingPlacementError,
};
use crate::gameplay::farming::{FieldPlacementPreview, FieldPlacementPreviewQueries};
use crate::gameplay::ui::tests::support::{
    CropId, FieldPlacementFailureReason, UiInteractionDriver, authored_management_panel_registry,
    authored_ui_theme, building_content_id, cursor_over_ui_chrome, primary_window_entity,
    run_update_step_with_runtime_invariants, startup_window_position, vec2_to_world_point,
    world_point_to_window_position,
};

fn visible_projected_field_cells(app: &mut App) -> Vec<(GridPosition, Vec2)> {
    let window_entity = primary_window_entity(app.world_mut());
    let window = app.world().get::<Window>(window_entity).unwrap().clone();
    let chrome = inspection_panel_chrome(app.world().resource::<UiState>().selected_entity);
    let management_panel = app.world().resource::<ManagementPanelState>().clone();
    let management_panels = authored_management_panel_registry(app.world_mut());
    let theme = authored_ui_theme(app.world_mut());
    let dimensions = app
        .world_mut()
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(app.world_mut())
        .unwrap()
        .dimensions();
    let origin = player_settlement_position_in_world(app.world_mut()).unwrap_or(GridPosition::new(
        i32::try_from(dimensions.x / 2).unwrap(),
        i32::try_from(dimensions.y / 2).unwrap(),
    ));

    let mut candidates = Vec::new();
    const SEARCH_RADIUS: i32 = 16;
    let in_bounds = |cell: GridPosition| {
        cell.0.x >= 0
            && cell.0.y >= 0
            && u32::try_from(cell.0.x).is_ok_and(|x| x < dimensions.x)
            && u32::try_from(cell.0.y).is_ok_and(|y| y < dimensions.y)
    };
    for cell in std::iter::once(origin).chain((1..=SEARCH_RADIUS).flat_map(|radius| {
        (-radius..=radius).flat_map(move |dy| {
            (-radius..=radius).filter_map(move |dx| {
                (dx.abs() == radius || dy.abs() == radius)
                    .then_some(GridPosition(origin.0 + IVec2::new(dx, dy)))
            })
        })
    })) {
        if !in_bounds(cell) {
            continue;
        }
        let Some(cursor) = world_point_to_window_position(
            app.world_mut(),
            vec2_to_world_point(grid_cell_center(cell), 0.25),
        ) else {
            continue;
        };
        if cursor_over_ui_chrome(
            &window,
            cursor,
            chrome,
            &management_panel,
            &management_panels,
            &theme,
        ) {
            continue;
        }
        candidates.push((cell, cursor));
    }

    candidates
}

fn find_visible_valid_field_cursor(app: &mut App, crop: CropId) -> (GridPosition, Vec2) {
    let (start, start_cursor, _, _) = find_visible_valid_field_drag(app, crop);
    (start, start_cursor)
}

fn find_visible_valid_field_drag(
    app: &mut App,
    crop: CropId,
) -> (GridPosition, Vec2, GridPosition, Vec2) {
    let settlement = player_settlement_in_world(app.world_mut()).expect("expected settlement");
    let candidates = visible_projected_field_cells(app);
    let mut system_state = SystemState::<FieldPlacementPreviewQueries>::new(app.world_mut());
    let queries = system_state.get(app.world());

    for (start, start_cursor) in &candidates {
        for (current, current_cursor) in &candidates {
            let rect = normalized_rect(*start, *current);
            if rect.size.x.saturating_mul(rect.size.y) < 4 {
                continue;
            }
            if matches!(
                queries.preview_at_rect(settlement, crop, rect),
                FieldPlacementPreview::Rect {
                    validation: Ok(_),
                    ..
                }
            ) {
                return (*start, *start_cursor, *current, *current_cursor);
            }
        }
    }

    panic!("expected at least one visible valid field drag")
}

fn normalized_rect(start: GridPosition, current: GridPosition) -> GridRect {
    let min = start.coords().min(current.coords());
    let max = start.coords().max(current.coords());
    GridRect::new(
        min.x,
        min.y,
        u32::try_from(max.x - min.x + 1).unwrap(),
        u32::try_from(max.y - min.y + 1).unwrap(),
    )
}

#[test]
fn player_settlement_position_tracks_player_controlled_settlement_grid_position() {
    let mut world = World::new();
    let position = GridPosition::new(7, 5);
    let settlement = world.spawn((PlayerControlledSettlement, position)).id();

    let selected = player_settlement_position_in_world(&mut world);

    assert_eq!(player_settlement_in_world(&mut world), Some(settlement));
    assert_eq!(selected, Some(position));
}

#[test]
fn clear_build_preview_hover_resets_hover_state() {
    let mut world = World::new();
    world.insert_resource(UiState {
        selected_entity: None,
        build_preview_hover: BuildPreviewHoverState::WorldPoint,
        field_designation_preview: FieldDesignationPreviewState::Inactive,
    });

    world.run_system_once(clear_build_preview_hover).unwrap();

    assert_eq!(
        world.resource::<UiState>().build_preview_hover,
        BuildPreviewHoverState::Inactive
    );
}

#[test]
fn selected_entity_sync_ignores_rejected_building_placement_outcomes() {
    let rejected = BuildingPlacementOutcome::Rejected {
        request: PlaceBuildingRequest {
            settlement: Entity::from_bits(1),
            building: crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
            anchor: GridPosition::new(3, 4),
        },
        error: RuntimeBuildingPlacementError::InvalidPlacement(
            BuildingPlacementValidationError::Geometry(
                PlacementFailureReason::BlockedByConstructionSite,
            ),
        ),
    };

    assert_eq!(
        queued_site_selection_from_building_placement_outcomes([&rejected].into_iter()),
        None
    );
}

#[test]
fn building_placement_outcomes_select_queued_sites() {
    let queued = BuildingPlacementOutcome::Queued {
        request: PlaceBuildingRequest {
            settlement: Entity::from_bits(1),
            building: crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
            anchor: GridPosition::new(3, 4),
        },
        site: Entity::from_bits(99),
    };

    assert_eq!(
        queued_site_selection_from_building_placement_outcomes([&queued].into_iter()),
        Some(Entity::from_bits(99))
    );
}

#[test]
fn clear_build_preview_hover_runs_only_when_inactive_mode_has_visible_hover_state() {
    let mut world = World::new();
    world.insert_resource(State::new(BuildPlacementState::Inactive));
    world.insert_resource(State::new(FieldDesignationState::Inactive));
    world.insert_resource(UiState {
        selected_entity: None,
        build_preview_hover: BuildPreviewHoverState::WorldPoint,
        field_designation_preview: FieldDesignationPreviewState::Inactive,
    });

    assert!(
        world
            .run_system_once(should_clear_build_preview_hover)
            .expect("run condition should succeed")
    );

    world.insert_resource(UiState::default());

    assert!(
        !world
            .run_system_once(should_clear_build_preview_hover)
            .expect("run condition should succeed")
    );
}

#[test]
fn clear_field_designation_preview_resets_preview_state() {
    let mut world = World::new();
    world.insert_resource(UiState {
        selected_entity: None,
        build_preview_hover: BuildPreviewHoverState::Inactive,
        field_designation_preview: FieldDesignationPreviewState::WorldPoint,
    });

    world
        .run_system_once(clear_field_designation_preview)
        .unwrap();

    assert_eq!(
        world.resource::<UiState>().field_designation_preview,
        FieldDesignationPreviewState::Inactive
    );
}

#[test]
fn clear_field_designation_preview_runs_only_when_inactive_mode_has_visible_preview() {
    let mut world = World::new();
    world.insert_resource(State::new(FieldDesignationState::Inactive));
    world.insert_resource(UiState {
        selected_entity: None,
        build_preview_hover: BuildPreviewHoverState::Inactive,
        field_designation_preview: FieldDesignationPreviewState::WorldPoint,
    });

    assert!(
        world
            .run_system_once(should_clear_field_designation_preview)
            .expect("run condition should succeed")
    );

    world.insert_resource(UiState::default());

    assert!(
        !world
            .run_system_once(should_clear_field_designation_preview)
            .expect("run condition should succeed")
    );
}

#[test]
fn field_designation_preview_stays_inactive_when_mode_is_inactive() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);
    let cursor = startup_window_position(app.world_mut(), "starter hut");

    UiInteractionDriver::new(&mut app)
        .set_cursor_position(cursor)
        .run_world_hover_pass();

    assert_eq!(
        app.world().resource::<UiState>().field_designation_preview,
        FieldDesignationPreviewState::Inactive
    );
}

#[test]
fn field_designation_drag_start_creates_a_single_cell_preview_and_consumes_click() {
    let mut app = bootstrapped_gameplay_app();
    app.world_mut()
        .insert_resource(State::new(FieldDesignationState::Active(
            CropId::from_authored_key("barley"),
        )));
    run_update_step_with_runtime_invariants(&mut app);
    let (cell, cursor) =
        find_visible_valid_field_cursor(&mut app, CropId::from_authored_key("barley"));

    let mut driver = UiInteractionDriver::new(&mut app);
    driver
        .set_cursor_position(cursor)
        .press_primary_mouse_button()
        .run_world_hover_pass();

    let preview = &app.world().resource::<UiState>().field_designation_preview;
    assert!(matches!(
        preview,
        FieldDesignationPreviewState::Rect {
            start,
            current,
            rect,
            validation: Err(FieldPlacementFailureReason::FieldTooSmall { .. }),
        } if *start == cell
            && *current == cell
            && *rect == GridRect::new(cell.0.x, cell.0.y, 1, 1)
    ));
    assert!(
        app.world()
            .resource::<UiInputCapture>()
            .primary_click_consumed()
    );
}

#[test]
fn field_designation_drag_update_normalizes_rectangle() {
    let mut app = bootstrapped_gameplay_app();
    app.world_mut()
        .insert_resource(State::new(FieldDesignationState::Active(
            CropId::from_authored_key("barley"),
        )));
    run_update_step_with_runtime_invariants(&mut app);
    let crop = CropId::from_authored_key("barley");
    let (start_cell, _) = find_visible_valid_field_cursor(&mut app, crop);
    let candidates = visible_projected_field_cells(&mut app);
    let (current_cell, cursor) = candidates
        .into_iter()
        .find(|(cell, _)| *cell != start_cell)
        .expect("expected a second visible field cell");
    app.world_mut()
        .resource_mut::<UiState>()
        .field_designation_preview = FieldDesignationPreviewState::Rect {
        start: start_cell,
        current: start_cell,
        rect: GridRect::new(start_cell.0.x, start_cell.0.y, 1, 1),
        validation: Err(FieldPlacementFailureReason::BlockedByBuilding),
    };

    let mut driver = UiInteractionDriver::new(&mut app);
    driver
        .set_cursor_position(cursor)
        .press_primary_mouse_button()
        .run_world_hover_pass();

    assert!(matches!(
        app.world().resource::<UiState>().field_designation_preview,
        FieldDesignationPreviewState::Rect {
            start,
            current,
            rect,
            ..
        } if start == start_cell
            && current == current_cell
            && rect == normalized_rect(start_cell, current_cell)
    ));
}

#[test]
fn field_designation_preview_reports_valid_and_invalid_rectangles() {
    let mut valid_app = bootstrapped_gameplay_app();
    let crop = CropId::from_authored_key("barley");
    valid_app
        .world_mut()
        .insert_resource(State::new(FieldDesignationState::Active(crop)));
    run_update_step_with_runtime_invariants(&mut valid_app);
    let (_, start_cursor, _, current_cursor) = find_visible_valid_field_drag(&mut valid_app, crop);

    let mut driver = UiInteractionDriver::new(&mut valid_app);
    driver
        .set_cursor_position(start_cursor)
        .press_primary_mouse_button()
        .run_world_hover_pass();
    driver
        .set_cursor_position(current_cursor)
        .run_world_hover_pass();

    assert!(matches!(
        valid_app
            .world()
            .resource::<UiState>()
            .field_designation_preview,
        FieldDesignationPreviewState::Rect {
            validation: Ok(_),
            ..
        }
    ));

    let mut invalid_app = bootstrapped_gameplay_app();
    invalid_app
        .world_mut()
        .insert_resource(State::new(FieldDesignationState::Active(
            CropId::from_authored_key("barley"),
        )));
    run_update_step_with_runtime_invariants(&mut invalid_app);
    let blocked_cursor = startup_window_position(invalid_app.world_mut(), "starter hut");

    UiInteractionDriver::new(&mut invalid_app)
        .set_cursor_position(blocked_cursor)
        .press_primary_mouse_button()
        .run_world_hover_pass();

    assert!(matches!(
        invalid_app
            .world()
            .resource::<UiState>()
            .field_designation_preview,
        FieldDesignationPreviewState::Rect {
            validation: Err(_),
            ..
        }
    ));
}

#[test]
fn field_designation_mode_prevents_selection_side_effects_on_drag_start() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);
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
        .insert_resource(State::new(FieldDesignationState::Active(
            CropId::from_authored_key("barley"),
        )));
    let blocked_cursor = startup_window_position(app.world_mut(), "starter hut");

    let mut driver = UiInteractionDriver::new(&mut app);
    driver
        .set_cursor_position(blocked_cursor)
        .press_primary_mouse_button();
    run_update_step_with_runtime_invariants(&mut app);

    assert_ne!(app.world().resource::<UiState>().selected_entity, Some(hut));
    assert!(matches!(
        app.world().resource::<UiState>().field_designation_preview,
        FieldDesignationPreviewState::Rect { .. }
    ));
}
