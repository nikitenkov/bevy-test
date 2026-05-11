use super::super::super::styling::{ButtonTone, ButtonVisualQueries, apply_button_tone};
use super::super::*;
use crate::gameplay::read_model::{UiFrameReadModel, hud::HudActionTone};
use crate::gameplay::ui::read_model::UiFramePresentationDirty;

use bevy::time::Virtual;

#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct UiToggleButtonSyncState {
    active_time_control: Option<UiTimeControlPresetId>,
    active_panel: Option<ManagementPanelId>,
}

impl UiToggleButtonSyncState {
    fn from_runtime(
        time: &Time<Virtual>,
        ui_theme: &UiTheme,
        active_panel: &ManagementPanelState,
    ) -> Self {
        Self {
            active_time_control: Some(
                ui_theme
                    .controls
                    .selected_time_control(time)
                    .preset_id()
                    .clone(),
            ),
            active_panel: active_panel.active_panel_id().cloned(),
        }
    }

    fn active_time_control(&self) -> Option<&UiTimeControlPresetId> {
        self.active_time_control.as_ref()
    }

    fn active_panel(&self) -> Option<&ManagementPanelId> {
        self.active_panel.as_ref()
    }
}

#[derive(Clone)]
enum ToggleButtonBinding {
    TimeControl(UiTimeControlPresetId),
    ManagementLauncher,
}

#[derive(SystemParam)]
pub struct ActionCardVisualQueries<'w, 's> {
    pub button_texts: Query<'w, 's, &'static mut Text, With<ActionCardButtonText>>,
    pub visuals: ButtonVisualQueries<'w, 's>,
}

pub fn refresh_toggle_button_sync_state(
    time: Res<Time<Virtual>>,
    active_panel: Res<ManagementPanelState>,
    ui_theme: Res<UiTheme>,
    mut sync_state: ResMut<UiToggleButtonSyncState>,
) {
    sync_state.set_if_neq(UiToggleButtonSyncState::from_runtime(
        &time,
        &ui_theme,
        &active_panel,
    ));
}

pub fn should_sync_toggle_button_states(
    sync_state: Res<UiToggleButtonSyncState>,
    dirty_buttons: Query<
        (),
        Or<(
            Added<TimeControlButton>,
            Added<ManagementLauncherButton>,
            Changed<Interaction>,
        )>,
    >,
) -> bool {
    sync_state.is_changed() || !dirty_buttons.is_empty()
}

pub fn should_sync_action_card_button_states(
    dirty: Res<UiFramePresentationDirty>,
    dirty_buttons: Query<(), Or<(Added<ManagementActionButton>, Changed<Interaction>)>>,
) -> bool {
    dirty.contains(UiFramePresentationDirty::MANAGEMENT_ACTIONS) || !dirty_buttons.is_empty()
}

pub fn should_sync_adjustment_button_states(
    dirty_buttons: Query<
        (),
        Or<(
            Added<ManagementOverlayCloseButton>,
            Added<ManagementAdjustmentButton>,
            Changed<Interaction>,
        )>,
    >,
) -> bool {
    !dirty_buttons.is_empty()
}

pub fn sync_toggle_button_states(
    sync_state: Res<UiToggleButtonSyncState>,
    ui_theme: Res<UiTheme>,
    buttons: Query<(
        Entity,
        Option<&TimeControlButton>,
        Option<&ManagementLauncherButton>,
        &Children,
        Option<&Interaction>,
    )>,
    mut visuals: ButtonVisualQueries,
) {
    let active_preset_id = sync_state.active_time_control();
    let active_panel = sync_state.active_panel();

    for (entity, time_control, management_launcher, children, interaction) in &buttons {
        let binding = if let Some(button) = time_control {
            Some(ToggleButtonBinding::TimeControl(button.0.clone()))
        } else {
            management_launcher.map(|_| ToggleButtonBinding::ManagementLauncher)
        };

        let Some(binding) = binding else {
            continue;
        };

        let tone = match binding {
            ToggleButtonBinding::TimeControl(preset_id) if active_preset_id == Some(&preset_id) => {
                ButtonTone::Active
            }
            ToggleButtonBinding::ManagementLauncher
                if management_launcher.is_some_and(|button| active_panel == Some(&button.0)) =>
            {
                ButtonTone::Active
            }
            ToggleButtonBinding::TimeControl(_) | ToggleButtonBinding::ManagementLauncher => {
                ButtonTone::Neutral
            }
        };

        apply_button_tone(
            entity,
            children,
            &ui_theme,
            tone,
            interaction.copied(),
            &mut visuals,
        );
    }
}

pub fn sync_action_card_button_states(
    frame: Res<UiFrameReadModel>,
    buttons: Query<(
        Entity,
        &ManagementActionButton,
        &Children,
        Option<&Interaction>,
    )>,
    ui_theme: Res<UiTheme>,
    mut visuals: ActionCardVisualQueries,
) {
    let management = &frame.hud.management;

    sync_action_card_buttons(&buttons, &ui_theme, &mut visuals, |button| {
        management
            .action(&button.0)
            .map(|value| (value.text.clone(), button_tone_from_hud_tone(value.tone)))
            .unwrap_or((String::new(), ButtonTone::Disabled))
    });
}

pub fn sync_adjustment_button_states(
    ui_theme: Res<UiTheme>,
    buttons: Query<(
        Entity,
        Option<&ManagementOverlayCloseButton>,
        Option<&ManagementAdjustmentButton>,
        &Children,
        Option<&Interaction>,
    )>,
    mut visuals: ButtonVisualQueries,
) {
    for (entity, close, adjustment, children, interaction) in &buttons {
        if close.is_none() && adjustment.is_none() {
            continue;
        }

        apply_button_tone(
            entity,
            children,
            &ui_theme,
            ButtonTone::Neutral,
            interaction.copied(),
            &mut visuals,
        );
    }
}

const fn button_tone_from_hud_tone(tone: HudActionTone) -> ButtonTone {
    match tone {
        HudActionTone::Disabled => ButtonTone::Disabled,
        HudActionTone::Neutral => ButtonTone::Neutral,
        HudActionTone::Active => ButtonTone::Active,
        HudActionTone::Recommended => ButtonTone::Recommended,
        HudActionTone::Completed => ButtonTone::Completed,
    }
}

fn sync_action_card_buttons<B: Component>(
    buttons: &Query<(Entity, &B, &Children, Option<&Interaction>)>,
    ui_theme: &UiTheme,
    visuals: &mut ActionCardVisualQueries,
    mut derive_card: impl FnMut(&B) -> (String, ButtonTone),
) {
    for (entity, button, children, interaction) in buttons {
        let (text, tone) = derive_card(button);
        if let Some(&child) = children.first()
            && let Ok(mut text_comp) = visuals.button_texts.get_mut(child)
        {
            text_comp.set_if_neq(Text::new(text));
        }
        apply_button_tone(
            entity,
            children,
            ui_theme,
            tone,
            interaction.copied(),
            &mut visuals.visuals,
        );
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::ecs::system::{RunSystemOnce, SystemState};

    use super::*;

    fn toggle_sync_test_world() -> World {
        let mut world = World::new();
        crate::gameplay::ui::testing::ensure_ui_test_bootstrap(&mut world);
        world.init_resource::<Time<Virtual>>();
        world.init_resource::<ManagementPanelState>();
        world.init_resource::<UiToggleButtonSyncState>();
        world
    }

    #[test]
    fn refresh_toggle_button_sync_state_ignores_elapsed_time_without_preset_changes() {
        let mut world = toggle_sync_test_world();

        world
            .run_system_once(refresh_toggle_button_sync_state)
            .expect("refresh_toggle_button_sync_state");
        world.clear_trackers();
        world
            .resource_mut::<Time<Virtual>>()
            .advance_by(Duration::from_secs(1));
        world
            .run_system_once(refresh_toggle_button_sync_state)
            .expect("refresh_toggle_button_sync_state after elapsed time");

        assert!(!world.resource_mut::<UiToggleButtonSyncState>().is_changed());
    }

    #[test]
    fn action_card_button_sync_condition_requires_frame_or_button_changes() {
        let mut world = World::new();
        world.insert_resource(UiFramePresentationDirty::MANAGEMENT_ACTIONS);
        world.spawn((
            ManagementActionButton("build.hut".into()),
            Interaction::None,
        ));
        let mut state = SystemState::<(
            Res<UiFramePresentationDirty>,
            Query<(), Or<(Added<ManagementActionButton>, Changed<Interaction>)>>,
        )>::new(&mut world);

        {
            let (frame, dirty_buttons) = state.get(&world);
            assert!(should_sync_action_card_button_states(frame, dirty_buttons));
        }
        state.apply(&mut world);

        world.clear_trackers();
        world.insert_resource(UiFramePresentationDirty::default());

        let (frame, dirty_buttons) = state.get(&world);
        assert!(!should_sync_action_card_button_states(frame, dirty_buttons));
    }
}
