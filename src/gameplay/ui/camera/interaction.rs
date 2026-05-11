// Intentionally import the camera family vocabulary from the thin facade module.

use bevy::picking::pointer::PointerMap;

use super::picking::{pick_entity_at_ground_position, pick_entity_at_pointer_mesh_hit};
use super::projection::PointerProjectionSource;
use super::*;
use crate::gameplay::construction::interaction::{
    BuildingPlacementOutcome, BuildingPlacementPreview, BuildingPlacementPreviewQueries,
    PlaceBuildingRequest,
};
use crate::gameplay::farming::{
    FieldFootprint, FieldPlacementPreview, FieldPlacementPreviewQueries, PlaceFieldRequest,
};
use crate::gameplay::presentation::support::GroundPickProjectionQueries;
use crate::gameplay::read_model::UiFrameReadModel;
use crate::gameplay::ui::{BuildPreviewHoverState, FieldDesignationPreviewState};

fn hover_state_from_preview(preview: BuildingPlacementPreview) -> BuildPreviewHoverState {
    match preview {
        BuildingPlacementPreview::Unavailable => BuildPreviewHoverState::Inactive,
        BuildingPlacementPreview::WorldPoint => BuildPreviewHoverState::WorldPoint,
        BuildingPlacementPreview::Anchored { anchor, validation } => {
            BuildPreviewHoverState::Anchored {
                anchor,
                validation: validation.map(|placement| placement.validated),
            }
        }
    }
}

fn set_build_preview_hover(
    commands: &mut Commands,
    ui_state: &UiState,
    build_preview_hover: BuildPreviewHoverState,
) {
    if ui_state.build_preview_hover == build_preview_hover {
        return;
    }

    let mut next = ui_state.clone();
    next.build_preview_hover = build_preview_hover;
    commands.insert_resource(next);
}

fn field_designation_hover_state_from_preview(
    start: GridPosition,
    current: GridPosition,
    preview: FieldPlacementPreview,
) -> FieldDesignationPreviewState {
    match preview {
        FieldPlacementPreview::Unavailable => FieldDesignationPreviewState::Inactive,
        FieldPlacementPreview::Rect { rect, validation } => FieldDesignationPreviewState::Rect {
            start,
            current,
            rect,
            validation,
        },
    }
}

fn set_field_designation_preview(
    commands: &mut Commands,
    ui_state: &UiState,
    field_designation_preview: FieldDesignationPreviewState,
) {
    if ui_state.field_designation_preview == field_designation_preview {
        return;
    }

    let mut next = ui_state.clone();
    next.field_designation_preview = field_designation_preview;
    commands.insert_resource(next);
}

fn set_selected_entity(
    commands: &mut Commands,
    ui_state: &UiState,
    selected_entity: Option<Entity>,
) {
    if ui_state.selected_entity == selected_entity {
        return;
    }

    let mut next = ui_state.clone();
    next.selected_entity = selected_entity;
    commands.insert_resource(next);
}

pub fn world_interaction_requested(
    mouse_input: Res<ButtonInput<MouseButton>>,
    ui_input_capture: Res<UiInputCapture>,
) -> bool {
    mouse_input.just_pressed(MouseButton::Left) && !ui_input_capture.primary_click_consumed()
}

pub fn clear_build_preview_hover(ui_state: Res<UiState>, mut commands: Commands) {
    set_build_preview_hover(&mut commands, &ui_state, BuildPreviewHoverState::Inactive);
}

pub fn clear_field_designation_preview(ui_state: Res<UiState>, mut commands: Commands) {
    set_field_designation_preview(
        &mut commands,
        &ui_state,
        FieldDesignationPreviewState::Inactive,
    );
}

pub fn should_clear_build_preview_hover(
    build_placement: Res<State<BuildPlacementState>>,
    ui_state: Res<UiState>,
) -> bool {
    matches!(build_placement.get(), BuildPlacementState::Inactive)
        && ui_state.build_preview_hover != BuildPreviewHoverState::Inactive
}

pub fn should_clear_field_designation_preview(
    field_designation: Res<State<FieldDesignationState>>,
    ui_state: Res<UiState>,
) -> bool {
    matches!(field_designation.get(), FieldDesignationState::Inactive)
        && ui_state.field_designation_preview != FieldDesignationPreviewState::Inactive
}

#[derive(SystemParam)]
pub struct FieldDesignationPreviewContext<'w, 's> {
    frame: Res<'w, UiFrameReadModel>,
    pointer_projection: PointerProjectionSource<'w, 's>,
    placement_preview: FieldPlacementPreviewQueries<'w, 's>,
    navigation: Option<Single<'w, 's, &'static NavigationGrid, With<WorldMap>>>,
}

pub fn update_build_preview_state(
    build_placement: Res<State<BuildPlacementState>>,
    frame: Res<UiFrameReadModel>,
    ui_state: Res<UiState>,
    mut commands: Commands,
    pointer_projection: PointerProjectionSource,
    placement_preview: BuildingPlacementPreviewQueries,
) {
    let next_hover = build_preview_hover_state(
        build_placement.get(),
        &frame,
        pointer_projection,
        placement_preview,
    );
    set_build_preview_hover(&mut commands, &ui_state, next_hover);
}

pub fn update_field_designation_preview_state(
    mouse_input: Res<ButtonInput<MouseButton>>,
    field_designation: Res<State<FieldDesignationState>>,
    ui_state: Res<UiState>,
    mut ui_input_capture: ResMut<UiInputCapture>,
    mut commands: Commands,
    preview: FieldDesignationPreviewContext,
) {
    let already_dragging = matches!(
        ui_state.field_designation_preview,
        FieldDesignationPreviewState::Rect { .. }
    );
    if !already_dragging && ui_input_capture.primary_click_consumed() {
        return;
    }

    let next_preview = field_designation_preview_state(
        &mouse_input,
        field_designation.get(),
        &preview.frame,
        &ui_state.field_designation_preview,
        preview.pointer_projection,
        preview.placement_preview,
        preview.navigation,
    );
    let started_world_drag = matches!(
        (&ui_state.field_designation_preview, &next_preview),
        (
            FieldDesignationPreviewState::Inactive,
            FieldDesignationPreviewState::Rect { .. }
        ) | (
            FieldDesignationPreviewState::WorldPoint,
            FieldDesignationPreviewState::Rect { .. }
        )
    ) && mouse_input.just_pressed(MouseButton::Left);
    if started_world_drag {
        ui_input_capture.consume_primary_click();
    }
    set_field_designation_preview(&mut commands, &ui_state, next_preview);
}

pub fn commit_field_designation_on_release(
    mouse_input: Res<ButtonInput<MouseButton>>,
    ui_state: Res<UiState>,
    field_designation: Res<State<FieldDesignationState>>,
    frame: Res<UiFrameReadModel>,
    mut commands: Commands,
    mut next_field_designation: ResMut<NextState<FieldDesignationState>>,
    mut place_field: MessageWriter<PlaceFieldRequest>,
) {
    if !mouse_input.just_released(MouseButton::Left) {
        return;
    }

    let current_preview = &ui_state.field_designation_preview;
    if matches!(current_preview, FieldDesignationPreviewState::Inactive) {
        return;
    }

    if let FieldDesignationPreviewState::Rect {
        rect,
        validation: Ok(_),
        ..
    } = current_preview
    {
        let Some(crop) = field_designation.get().crop() else {
            return;
        };
        let Some(settlement) = frame.active_settlement.map(|ctx| ctx.entity()) else {
            return;
        };

        place_field.write(PlaceFieldRequest {
            settlement,
            crop,
            footprint: FieldFootprint::rectangle(*rect),
        });
    }

    next_field_designation.set(FieldDesignationState::Inactive);
    let mut next = ui_state.clone();
    next.field_designation_preview = FieldDesignationPreviewState::Inactive;
    commands.insert_resource(next);
}

fn build_preview_hover_state(
    build_placement: &BuildPlacementState,
    frame: &UiFrameReadModel,
    pointer_projection: PointerProjectionSource,
    placement_preview: BuildingPlacementPreviewQueries,
) -> BuildPreviewHoverState {
    let Some(building) = build_placement.building() else {
        return BuildPreviewHoverState::Inactive;
    };
    let Some(settlement) = frame.active_settlement.map(|context| context.entity()) else {
        return BuildPreviewHoverState::Inactive;
    };

    let Some(pointer) = pointer_projection.ground_projection() else {
        return BuildPreviewHoverState::Inactive;
    };

    hover_state_from_preview(placement_preview.preview_at_world_point(
        settlement,
        building,
        pointer.ground_position(),
    ))
}

fn normalized_drag_rect(start: GridPosition, current: GridPosition) -> GridRect {
    let min = start.coords().min(current.coords());
    let max = start.coords().max(current.coords());
    GridRect::new(
        min.x,
        min.y,
        u32::try_from(max.x - min.x + 1).unwrap_or_default(),
        u32::try_from(max.y - min.y + 1).unwrap_or_default(),
    )
}

fn field_designation_preview_state(
    mouse_input: &ButtonInput<MouseButton>,
    field_designation: &FieldDesignationState,
    frame: &UiFrameReadModel,
    current_preview: &FieldDesignationPreviewState,
    pointer_projection: PointerProjectionSource,
    placement_preview: FieldPlacementPreviewQueries,
    navigation: Option<Single<&NavigationGrid, With<WorldMap>>>,
) -> FieldDesignationPreviewState {
    let Some(crop) = field_designation.crop() else {
        return FieldDesignationPreviewState::Inactive;
    };
    let Some(settlement) = frame.active_settlement.map(|context| context.entity()) else {
        return FieldDesignationPreviewState::Inactive;
    };

    let pointer = pointer_projection.ground_projection();
    let Some(pointer) = pointer else {
        return current_preview.clone();
    };
    if !pointer.play_viewport_eligible() {
        return current_preview.clone();
    }

    let cell = navigation.and_then(|navigation| {
        navigation
            .into_inner()
            .world_to_cell(pointer.ground_position())
    });
    let start = current_preview.start();
    if mouse_input.pressed(MouseButton::Left) {
        if let (Some(start), Some(current)) = (start, cell) {
            return field_designation_hover_state_from_preview(
                start,
                current,
                placement_preview.preview_at_rect(
                    settlement,
                    crop,
                    normalized_drag_rect(start, current),
                ),
            );
        }

        if mouse_input.just_pressed(MouseButton::Left) {
            let Some(current) = cell else {
                return FieldDesignationPreviewState::WorldPoint;
            };
            return field_designation_hover_state_from_preview(
                current,
                current,
                placement_preview.preview_at_rect(
                    settlement,
                    crop,
                    normalized_drag_rect(current, current),
                ),
            );
        }
    }

    current_preview.clone()
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum WorldInteractionIntent {
    Idle,
    SelectEntity(Option<Entity>),
    QueueBuildPlacement {
        request: PlaceBuildingRequest,
        deactivate_build_placement: bool,
    },
}

#[derive(SystemParam)]
pub struct WorldInteractionContext<'w, 's> {
    mouse_input: Res<'w, ButtonInput<MouseButton>>,
    keys: Res<'w, ButtonInput<KeyCode>>,
    frame: Res<'w, UiFrameReadModel>,
    build_placement: Res<'w, State<BuildPlacementState>>,
    navigation: Option<Single<'w, 's, &'static NavigationGrid, With<WorldMap>>>,
    pointer_map: Option<Res<'w, PointerMap>>,
    pointer_interactions: Query<'w, 's, &'static PointerInteraction>,
    selection_targets: Query<'w, 's, &'static WorldSelectionPickTarget>,
    ground_pick: GroundPickProjectionQueries<'w, 's>,
    pointer_projection: PointerProjectionSource<'w, 's>,
}

fn build_placement_intent(
    frame: &UiFrameReadModel,
    build_placement: &BuildPlacementState,
    build_preview_hover: &BuildPreviewHoverState,
    deactivate_build_placement: bool,
) -> Option<WorldInteractionIntent> {
    let settlement = frame.active_settlement.map(|context| context.entity())?;
    let building = build_placement.building()?;
    let BuildPreviewHoverState::Anchored {
        anchor,
        validation: Ok(_),
    } = build_preview_hover
    else {
        return None;
    };

    Some(WorldInteractionIntent::QueueBuildPlacement {
        request: PlaceBuildingRequest {
            settlement,
            building,
            anchor: *anchor,
        },
        deactivate_build_placement,
    })
}

fn world_interaction_intent(
    ctx: WorldInteractionContext<'_, '_>,
    build_preview_hover: &BuildPreviewHoverState,
    primary_click_consumed: bool,
) -> WorldInteractionIntent {
    let WorldInteractionContext {
        mouse_input,
        keys,
        frame,
        build_placement,
        navigation,
        pointer_map,
        pointer_interactions,
        selection_targets,
        ground_pick,
        pointer_projection,
    } = ctx;

    if !mouse_input.just_pressed(MouseButton::Left) || primary_click_consumed {
        return WorldInteractionIntent::Idle;
    }

    let Some(pointer) = pointer_projection.ground_projection() else {
        return WorldInteractionIntent::Idle;
    };
    if !pointer.play_viewport_eligible() {
        return WorldInteractionIntent::Idle;
    }

    let deactivate_build_placement = !keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    if let Some(intent) = build_placement_intent(
        &frame,
        build_placement.get(),
        build_preview_hover,
        deactivate_build_placement,
    ) {
        return intent;
    }

    let Some(navigation) = navigation else {
        return WorldInteractionIntent::Idle;
    };
    let ground_point = pointer.ground_position();
    let selection = pick_entity_at_pointer_mesh_hit(
        pointer_map.as_deref(),
        &pointer_interactions,
        &selection_targets,
    )
    .or_else(|| {
        pick_entity_at_ground_position(&ground_pick, navigation.into_inner(), ground_point)
    });

    WorldInteractionIntent::SelectEntity(selection)
}

fn queued_site_selection_from_building_placement_outcomes<'a>(
    outcomes: impl Iterator<Item = &'a BuildingPlacementOutcome>,
) -> Option<Entity> {
    let mut selected_entity = None;
    for outcome in outcomes {
        if let BuildingPlacementOutcome::Queued { site, .. } = outcome {
            selected_entity = Some(*site);
        }
    }
    selected_entity
}

pub fn apply_world_interaction_effects(
    ctx: WorldInteractionContext,
    mut ui_input_capture: ResMut<UiInputCapture>,
    ui_state: Res<UiState>,
    mut commands: Commands,
    mut next_build_placement: ResMut<NextState<BuildPlacementState>>,
    mut place_building: MessageWriter<PlaceBuildingRequest>,
) {
    // Reuse the hover state refreshed earlier in the frame so the click path uses the
    // same anchor and validation the player is currently seeing in the preview.
    match world_interaction_intent(
        ctx,
        &ui_state.build_preview_hover,
        ui_input_capture.primary_click_consumed(),
    ) {
        WorldInteractionIntent::Idle => {}
        WorldInteractionIntent::SelectEntity(selection) => {
            set_selected_entity(&mut commands, &ui_state, selection);
        }
        WorldInteractionIntent::QueueBuildPlacement {
            request,
            deactivate_build_placement,
        } => {
            ui_input_capture.consume_primary_click();
            place_building.write(request);
            if deactivate_build_placement {
                next_build_placement.set(BuildPlacementState::Inactive);
                set_build_preview_hover(&mut commands, &ui_state, BuildPreviewHoverState::Inactive);
            }
        }
    }
}

pub fn sync_selected_entity_from_building_placement_outcomes(
    ui_state: Res<UiState>,
    mut commands: Commands,
    mut outcomes: MessageReader<BuildingPlacementOutcome>,
) {
    if let Some(selected_entity) =
        queued_site_selection_from_building_placement_outcomes(outcomes.read())
    {
        set_selected_entity(&mut commands, &ui_state, Some(selected_entity));
    }
}

#[cfg(test)]
pub fn player_settlement_in_world(world: &mut World) -> Option<Entity> {
    crate::gameplay::read_model::testing::collect_ui_frame_read_model_from_world(world)
        .active_settlement
        .map(|context| context.entity())
}

#[cfg(test)]
pub fn player_settlement_position_in_world(world: &mut World) -> Option<GridPosition> {
    player_settlement_in_world(world)
        .and_then(|settlement| world.get::<GridPosition>(settlement).copied())
}

#[cfg(test)]
#[path = "../tests/camera/interaction.rs"]
mod tests;
