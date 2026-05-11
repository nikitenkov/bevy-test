// Intentionally import the HUD family vocabulary from the parent module.

use super::super::styling::{mouse_wheel_delta_y, scroll_range_y};
use super::*;
use crate::gameplay::construction::catalog::is_building_content_unlocked_for_settlement;
use crate::gameplay::construction::prelude::ConstructionCatalog;
use crate::gameplay::read_model::UiFrameReadModel;
use crate::gameplay::settlement::SettlementUnlockState;
use crate::gameplay::ui::BuildPreviewHoverState;

use bevy::input::mouse::MouseWheel;
use bevy::ui::RelativeCursorPosition;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiEscapeAction {
    None,
    CloseManagementPanel,
    CancelFieldDesignation,
    CancelBuildPlacement,
}

#[derive(Event, Debug, Clone, PartialEq, Eq)]
pub struct UiPanelActionRequest {
    pub command: UiPanelCommand,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiPanelCommand {
    ToggleManagementPanel(ManagementPanelId),
    CloseManagementPanel,
    CancelFieldDesignation,
    CancelBuildPlacement,
}

#[derive(Event, Debug, Clone, PartialEq, Eq)]
pub struct UiTimeControlActionRequest {
    pub command: UiTimeControlCommand,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiTimeControlCommand {
    SetSimulationSpeed(UiTimeControlPresetId),
    TogglePauseResume,
}

#[derive(Event, Debug, Clone, PartialEq, Eq)]
pub struct UiManagementActionRequest {
    pub action_id: ManagementActionId,
}

#[derive(Event, Debug, Clone, PartialEq, Eq)]
pub struct UiManagementAdjustmentActionRequest {
    pub adjustment_id: ManagementAdjustmentId,
    pub delta: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RoutedUiCommand {
    Panel(UiPanelCommand),
    TimeControl(UiTimeControlCommand),
    ManagementAction(ManagementActionId),
    ManagementAdjustment {
        adjustment_id: ManagementAdjustmentId,
        delta: i32,
    },
}

pub fn escape_hotkey_action(
    management_panel: &ManagementPanelState,
    build_placement: BuildPlacementState,
    field_designation: FieldDesignationState,
) -> UiEscapeAction {
    if management_panel.is_open() {
        UiEscapeAction::CloseManagementPanel
    } else if field_designation.crop().is_some() {
        UiEscapeAction::CancelFieldDesignation
    } else if build_placement.building().is_some() {
        UiEscapeAction::CancelBuildPlacement
    } else {
        UiEscapeAction::None
    }
}

fn cancel_build_placement(
    next_build_placement: &mut NextState<BuildPlacementState>,
    ui_state: &mut UiState,
) {
    next_build_placement.set(BuildPlacementState::Inactive);
    ui_state.build_preview_hover = BuildPreviewHoverState::Inactive;
}

fn cancel_field_designation(
    next_field_designation: &mut NextState<FieldDesignationState>,
    ui_state: &mut UiState,
) {
    next_field_designation.set(FieldDesignationState::Inactive);
    ui_state.field_designation_preview = FieldDesignationPreviewState::Inactive;
}

fn request_management_panel(
    requested: &ManagementPanelId,
    current_panel: Option<&ManagementPanelId>,
    panels: &ManagementPanelRegistry,
    management_panel: &mut ManagementPanelState,
    next_build_placement: &mut NextState<BuildPlacementState>,
    next_field_designation: &mut NextState<FieldDesignationState>,
    ui_state: &mut UiState,
) {
    if panels.panel(requested).is_none() {
        return;
    }

    let next_is_open = current_panel != Some(requested);
    if next_is_open {
        cancel_build_placement(next_build_placement, ui_state);
        cancel_field_designation(next_field_designation, ui_state);
    }
    management_panel.toggle(requested.clone());
}

fn consume_pointer_press(event: &mut On<Pointer<Press>>, ui_input_capture: &mut UiInputCapture) {
    event.propagate(false);
    ui_input_capture.consume_primary_click();
}

fn route_ui_command(command: &UiCommand) -> RoutedUiCommand {
    match command {
        UiCommand::Local(UiLocalCommand::ToggleManagementPanel(panel_id)) => {
            RoutedUiCommand::Panel(UiPanelCommand::ToggleManagementPanel(panel_id.clone()))
        }
        UiCommand::Local(UiLocalCommand::CloseManagementPanel) => {
            RoutedUiCommand::Panel(UiPanelCommand::CloseManagementPanel)
        }
        UiCommand::Local(UiLocalCommand::SetSimulationSpeed(preset_id)) => {
            RoutedUiCommand::TimeControl(UiTimeControlCommand::SetSimulationSpeed(
                preset_id.clone(),
            ))
        }
        UiCommand::Local(UiLocalCommand::TogglePauseResume) => {
            RoutedUiCommand::TimeControl(UiTimeControlCommand::TogglePauseResume)
        }
        UiCommand::RunManagementAction(action_id) => {
            RoutedUiCommand::ManagementAction(action_id.clone())
        }
        UiCommand::ApplyManagementAdjustment {
            adjustment_id,
            delta,
        } => RoutedUiCommand::ManagementAdjustment {
            adjustment_id: adjustment_id.clone(),
            delta: *delta,
        },
    }
}

fn queue_panel_action(commands: &mut Commands, command: UiPanelCommand) {
    commands.trigger(UiPanelActionRequest { command });
}

fn queue_time_control_action(commands: &mut Commands, command: UiTimeControlCommand) {
    commands.trigger(UiTimeControlActionRequest { command });
}

fn queue_ui_command(commands: &mut Commands, command: &UiCommand) {
    match route_ui_command(command) {
        RoutedUiCommand::Panel(command) => queue_panel_action(commands, command),
        RoutedUiCommand::TimeControl(command) => queue_time_control_action(commands, command),
        RoutedUiCommand::ManagementAction(action_id) => {
            commands.trigger(UiManagementActionRequest { action_id });
        }
        RoutedUiCommand::ManagementAdjustment {
            adjustment_id,
            delta,
        } => commands.trigger(UiManagementAdjustmentActionRequest {
            adjustment_id,
            delta,
        }),
    }
}

pub fn install_hud_interactions(app: &mut App) {
    super::panels::register_control_widget_families(app.world_mut());
    app.add_observer(on_local_ui_panel_action)
        .add_observer(on_time_control_action)
        .add_observer(on_management_action)
        .add_observer(on_management_adjustment)
        .add_observer(on_management_build_placement_request)
        .add_observer(on_management_field_designation_request)
        .add_systems(
            Update,
            (
                apply_ui_action_hotkeys.run_if(ui_action_hotkeys_pending),
                handle_scrollable_hud_columns,
            )
                .chain()
                .in_set(super::HudInteractionFeatureSet::Controls),
        );
}

pub fn apply_ui_action_hotkeys(
    keys: Res<ButtonInput<KeyCode>>,
    ui_theme: Res<UiTheme>,
    management_panels: Res<ManagementPanelRegistry>,
    management_panel: Res<ManagementPanelState>,
    build_placement: Res<State<BuildPlacementState>>,
    field_designation: Res<State<FieldDesignationState>>,
    mut commands: Commands,
) {
    for hotkey in ui_theme.controls.hotkeys() {
        if !keys.just_pressed(hotkey.hotkey()) {
            continue;
        }

        queue_ui_command(&mut commands, hotkey.command());
    }

    for panel in management_panels.panels() {
        if !keys.just_pressed(panel.hotkey) {
            continue;
        }

        queue_panel_action(
            &mut commands,
            UiPanelCommand::ToggleManagementPanel(panel.id.clone()),
        );
    }

    if keys.just_pressed(KeyCode::Escape) {
        match escape_hotkey_action(
            &management_panel,
            build_placement.get().clone(),
            field_designation.get().clone(),
        ) {
            UiEscapeAction::None => {}
            UiEscapeAction::CloseManagementPanel => {
                queue_panel_action(&mut commands, UiPanelCommand::CloseManagementPanel)
            }
            UiEscapeAction::CancelFieldDesignation => {
                queue_panel_action(&mut commands, UiPanelCommand::CancelFieldDesignation)
            }
            UiEscapeAction::CancelBuildPlacement => {
                queue_panel_action(&mut commands, UiPanelCommand::CancelBuildPlacement)
            }
        }
    }
}

pub fn ui_action_hotkeys_pending(keys: Res<ButtonInput<KeyCode>>) -> bool {
    keys.get_just_pressed().next().is_some()
}

pub fn on_ui_action_press(
    mut event: On<Pointer<Press>>,
    actions: Query<&UiActionTrigger>,
    mut commands: Commands,
    mut ui_input_capture: ResMut<UiInputCapture>,
) {
    let Ok(trigger) = actions.get(event.event_target()) else {
        return;
    };
    consume_pointer_press(&mut event, &mut ui_input_capture);
    queue_ui_command(&mut commands, &trigger.command);
}

pub fn on_management_build_placement_request(
    request: On<ManagementBuildPlacementRequest>,
    mut management_panel: ResMut<ManagementPanelState>,
    mut next_build_placement: ResMut<NextState<BuildPlacementState>>,
    mut next_field_designation: ResMut<NextState<FieldDesignationState>>,
    mut ui_state: ResMut<UiState>,
) {
    cancel_field_designation(&mut next_field_designation, &mut ui_state);
    next_build_placement.set(BuildPlacementState::Active(request.building.clone()));
    management_panel.close();
}

pub fn on_management_field_designation_request(
    request: On<ManagementFieldDesignationRequest>,
    mut management_panel: ResMut<ManagementPanelState>,
    mut next_build_placement: ResMut<NextState<BuildPlacementState>>,
    mut next_field_designation: ResMut<NextState<FieldDesignationState>>,
    mut ui_state: ResMut<UiState>,
) {
    cancel_build_placement(&mut next_build_placement, &mut ui_state);
    next_field_designation.set(FieldDesignationState::Active(request.crop));
    management_panel.close();
}

/// Handles local UI panel state commands: management panel toggling/closing and
/// build-placement cancellation.
pub fn on_local_ui_panel_action(
    request: On<UiPanelActionRequest>,
    panels: Res<ManagementPanelRegistry>,
    mut management_panel: ResMut<ManagementPanelState>,
    mut next_build_placement: ResMut<NextState<BuildPlacementState>>,
    mut next_field_designation: ResMut<NextState<FieldDesignationState>>,
    mut ui_state: ResMut<UiState>,
) {
    match &request.command {
        UiPanelCommand::ToggleManagementPanel(panel_id) => {
            let current_panel = management_panel.active_panel_id().cloned();
            request_management_panel(
                panel_id,
                current_panel.as_ref(),
                &panels,
                &mut management_panel,
                &mut next_build_placement,
                &mut next_field_designation,
                &mut ui_state,
            );
        }
        UiPanelCommand::CloseManagementPanel => {
            management_panel.close();
        }
        UiPanelCommand::CancelFieldDesignation => {
            cancel_field_designation(&mut next_field_designation, &mut ui_state);
        }
        UiPanelCommand::CancelBuildPlacement => {
            cancel_build_placement(&mut next_build_placement, &mut ui_state);
        }
    }
}

/// Handles time control commands: simulation speed preset selection and pause/resume toggling.
pub fn on_time_control_action(
    request: On<UiTimeControlActionRequest>,
    theme: Res<UiTheme>,
    mut time: ResMut<Time<Virtual>>,
) {
    match &request.command {
        UiTimeControlCommand::SetSimulationSpeed(preset_id) => {
            let Some(preset) = theme.controls.time_control(preset_id) else {
                return;
            };
            preset.apply(&mut time);
        }
        UiTimeControlCommand::TogglePauseResume => {
            let next = if time.is_paused() {
                theme.controls.default_resume_preset()
            } else {
                theme.controls.pause_preset()
            };
            next.apply(&mut time);
        }
    }
}

#[derive(SystemParam)]
pub struct ManagementActionContext<'w, 's> {
    frame: Res<'w, UiFrameReadModel>,
    construction_catalog: Res<'w, ConstructionCatalog>,
    management_actions: Res<'w, ManagementActionRegistry>,
    settlements: Query<'w, 's, &'static SettlementUnlockState>,
    management_action_requests: MessageWriter<'w, ManagementActionRequest>,
    commands: Commands<'w, 's>,
}

impl ManagementActionContext<'_, '_> {
    fn active_settlement(&self) -> Option<Entity> {
        self.frame.active_settlement.map(|context| context.entity())
    }

    fn trigger(&mut self, action_id: &ManagementActionId) {
        let Some(settlement) = self.active_settlement() else {
            return;
        };
        let Some(action) = self.management_actions.action(action_id) else {
            return;
        };

        match &action.runtime {
            ManagementActionRuntimeId::Build(building) => {
                let Ok(unlocks) = self.settlements.get(settlement) else {
                    return;
                };
                if !is_building_content_unlocked_for_settlement(
                    &self.construction_catalog,
                    unlocks,
                    building,
                ) {
                    return;
                }
                self.commands.trigger(ManagementBuildPlacementRequest {
                    building: building.clone(),
                });
            }
            ManagementActionRuntimeId::FieldDesignation(crop) => {
                self.commands
                    .trigger(ManagementFieldDesignationRequest { crop: *crop });
            }
            ManagementActionRuntimeId::Unlock(_) => {
                self.management_action_requests
                    .write(ManagementActionRequest {
                        settlement,
                        action_id: action_id.clone(),
                    });
            }
        }
    }
}

/// Handles management action commands: build placement initiation and unlock requests.
pub fn on_management_action(
    request: On<UiManagementActionRequest>,
    mut context: ManagementActionContext,
) {
    context.trigger(&request.action_id);
}

/// Handles management adjustment commands: settlement resource and priority delta changes.
pub fn on_management_adjustment(
    request: On<UiManagementAdjustmentActionRequest>,
    frame: Res<UiFrameReadModel>,
    mut management_adjustment_requests: MessageWriter<ManagementAdjustmentRequest>,
) {
    let Some(settlement) = frame.active_settlement.map(|c| c.entity()) else {
        return;
    };
    management_adjustment_requests.write(ManagementAdjustmentRequest {
        settlement,
        adjustment_id: request.adjustment_id.clone(),
        delta: request.delta,
    });
}

pub fn handle_scrollable_hud_columns(
    mut mouse_wheel: MessageReader<MouseWheel>,
    ui_theme: Res<UiTheme>,
    mut columns: Query<
        (
            &RelativeCursorPosition,
            &mut ScrollPosition,
            &ComputedNode,
            &Node,
        ),
        With<ScrollableHudColumn>,
    >,
) {
    let scroll_delta = mouse_wheel
        .read()
        .map(|event| mouse_wheel_delta_y(&ui_theme, event))
        .sum::<f32>();
    if scroll_delta == 0.0 {
        return;
    }

    for (cursor_position, mut scroll_position, computed_node, node) in &mut columns {
        if !cursor_position.cursor_over() || node.overflow.y != OverflowAxis::Scroll {
            continue;
        }

        let range = scroll_range_y(
            computed_node.size().y,
            computed_node.content_size().y,
            computed_node.inverse_scale_factor,
        );
        scroll_position.y = (scroll_position.y - scroll_delta).clamp(0.0, range);
    }
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn ui_action_hotkeys_pending_requires_fresh_key_input() {
        let mut world = World::new();
        world.insert_resource(ButtonInput::<KeyCode>::default());
        let mut state = SystemState::<Res<ButtonInput<KeyCode>>>::new(&mut world);

        assert!(!ui_action_hotkeys_pending(state.get(&world)));

        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::Escape);
        world.insert_resource(keys);

        assert!(ui_action_hotkeys_pending(state.get(&world)));
    }

    #[test]
    fn ui_commands_route_to_typed_runtime_channels() {
        assert_eq!(
            route_ui_command(&UiCommand::toggle_management_panel("build")),
            RoutedUiCommand::Panel(UiPanelCommand::ToggleManagementPanel("build".into()))
        );
        assert_eq!(
            route_ui_command(&UiCommand::close_management_panel()),
            RoutedUiCommand::Panel(UiPanelCommand::CloseManagementPanel)
        );
        assert_eq!(
            route_ui_command(&UiCommand::set_simulation_speed("simulation.four")),
            RoutedUiCommand::TimeControl(UiTimeControlCommand::SetSimulationSpeed(
                "simulation.four".into()
            ))
        );
        assert_eq!(
            route_ui_command(&UiCommand::toggle_pause_resume()),
            RoutedUiCommand::TimeControl(UiTimeControlCommand::TogglePauseResume)
        );
        assert_eq!(
            route_ui_command(&UiCommand::RunManagementAction("build.hut".into())),
            RoutedUiCommand::ManagementAction("build.hut".into())
        );
        assert_eq!(
            route_ui_command(&UiCommand::ApplyManagementAdjustment {
                adjustment_id: "food".into(),
                delta: 1,
            }),
            RoutedUiCommand::ManagementAdjustment {
                adjustment_id: "food".into(),
                delta: 1,
            }
        );
    }
}
