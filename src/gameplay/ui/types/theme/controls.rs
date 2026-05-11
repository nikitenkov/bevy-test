use bevy::time::Virtual;
use serde::Deserialize;

use super::super::validation::validation_error;
#[cfg(test)]
use crate::gameplay::ui::prelude::UiLocalCommand;
use crate::gameplay::ui::prelude::{UiCommand, UiTimeControlPresetId};
use crate::gameplay::ui::types::controls::{UI_ACTION_TOGGLE_PAUSE_RESUME, parse_ui_hotkey};
use crate::gameplay::world::GameplayClockPolicy;
use crate::prelude::*;

use super::UiThemeLoadError;

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UiControlsThemeAsset {
    time_controls: Vec<UiTimeControlDefinitionAsset>,
    #[serde(default)]
    hotkeys: Vec<UiHotkeyBindingAsset>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UiTimeControlDefinitionAsset {
    pub action_id: Box<str>,
    pub label: Box<str>,
    pub relative_speed: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct UiHotkeyBindingAsset {
    pub command: UiHotkeyCommandAsset,
    hotkey: Box<str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub enum UiHotkeyCommandAsset {
    Local(Box<str>),
    TimeControlPreset(Box<str>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct UiControlsTheme {
    time_controls: Vec<UiTimeControlDefinition>,
    hotkeys: Vec<UiHotkeyBinding>,
    pause_preset_id: UiTimeControlPresetId,
    default_resume_preset_id: UiTimeControlPresetId,
}

impl UiControlsTheme {
    pub fn build(asset: UiControlsThemeAsset, path: &str) -> Result<Self, UiThemeLoadError> {
        let mut seen_time_actions = HashSet::new();
        let mut seen_relative_speeds = Vec::<f32>::with_capacity(asset.time_controls.len());
        let mut pause_preset_id = None;
        let mut default_resume_preset_id = None;
        let mut time_controls = Vec::with_capacity(asset.time_controls.len());

        for control in asset.time_controls {
            if !control.relative_speed.is_finite() || control.relative_speed < 0.0 {
                return Err(validation_error(
                    path,
                    format!(
                        "controls.time_controls.{}.relative_speed `{}` must be finite and non-negative",
                        control.action_id, control.relative_speed
                    ),
                ));
            }
            if !seen_time_actions.insert(control.action_id.clone()) {
                return Err(validation_error(
                    path,
                    format!(
                        "controls.time_controls contains duplicate action `{}`",
                        control.action_id
                    ),
                ));
            }
            if seen_relative_speeds
                .iter()
                .any(|current| (*current - control.relative_speed).abs() < f32::EPSILON)
            {
                return Err(validation_error(
                    path,
                    format!(
                        "controls.time_controls contains duplicate relative speed `{}`",
                        control.relative_speed
                    ),
                ));
            }

            let preset_id = UiTimeControlPresetId::from(control.action_id);
            if control.relative_speed == 0.0 {
                if pause_preset_id.is_some() {
                    return Err(validation_error(
                        path,
                        "controls.time_controls must contain exactly one paused preset",
                    ));
                }
                pause_preset_id = Some(preset_id.clone());
            }
            if (control.relative_speed - 1.0).abs() < f32::EPSILON {
                if default_resume_preset_id.is_some() {
                    return Err(validation_error(
                        path,
                        "controls.time_controls must contain exactly one default resume preset at 1.0x",
                    ));
                }
                default_resume_preset_id = Some(preset_id.clone());
            }
            seen_relative_speeds.push(control.relative_speed);

            time_controls.push(UiTimeControlDefinition {
                preset_id,
                label: control.label,
                relative_speed: control.relative_speed,
            });
        }

        let Some(pause_preset_id) = pause_preset_id else {
            return Err(validation_error(
                path,
                "controls.time_controls must contain a paused preset with relative_speed 0.0",
            ));
        };
        let Some(default_resume_preset_id) = default_resume_preset_id else {
            return Err(validation_error(
                path,
                "controls.time_controls must contain a default resume preset with relative_speed 1.0",
            ));
        };

        let known_time_controls = time_controls
            .iter()
            .map(|control| control.preset_id().clone())
            .collect::<HashSet<_>>();
        let mut seen_hotkeys = HashSet::new();
        let mut seen_commands = HashSet::new();
        let mut hotkeys = Vec::with_capacity(asset.hotkeys.len());
        for hotkey in asset.hotkeys {
            let Some((key_code, hint)) = parse_ui_hotkey(&hotkey.hotkey) else {
                return Err(validation_error(
                    path,
                    format!(
                        "controls.hotkeys.{:?}.hotkey `{}` is invalid",
                        hotkey.command, hotkey.hotkey
                    ),
                ));
            };
            let command = compile_hotkey_command(path, hotkey.command, &known_time_controls)?;
            if !seen_commands.insert(command.clone()) {
                return Err(validation_error(
                    path,
                    format!("controls.hotkeys contains duplicate command `{command:?}`"),
                ));
            }
            if !seen_hotkeys.insert(key_code) {
                return Err(validation_error(
                    path,
                    format!(
                        "controls.hotkeys contains duplicate hotkey `{}`",
                        hotkey.hotkey
                    ),
                ));
            }

            hotkeys.push(UiHotkeyBinding {
                command,
                hotkey: key_code,
                hint: hint.into_boxed_str(),
            });
        }

        for control in &time_controls {
            let expected = UiCommand::set_simulation_speed(control.preset_id().clone());
            if hotkeys.iter().all(|binding| binding.command() != &expected) {
                return Err(validation_error(
                    path,
                    format!(
                        "controls.hotkeys must bind time control preset `{}`",
                        control.preset_id().as_ref()
                    ),
                ));
            }
        }

        Ok(Self {
            time_controls,
            hotkeys,
            pause_preset_id,
            default_resume_preset_id,
        })
    }

    pub fn time_controls(&self) -> &[UiTimeControlDefinition] {
        &self.time_controls
    }

    pub fn hotkeys(&self) -> &[UiHotkeyBinding] {
        &self.hotkeys
    }

    pub fn time_control(
        &self,
        preset_id: &UiTimeControlPresetId,
    ) -> Option<&UiTimeControlDefinition> {
        self.time_controls
            .iter()
            .find(|control| control.preset_id() == preset_id)
    }

    pub fn pause_preset(&self) -> &UiTimeControlDefinition {
        self.time_control(&self.pause_preset_id)
            .expect("validated time controls should include the paused preset")
    }

    pub fn default_resume_preset(&self) -> &UiTimeControlDefinition {
        self.time_control(&self.default_resume_preset_id)
            .expect("validated time controls should include the default resume preset")
    }

    pub fn selected_time_control(&self, time: &Time<Virtual>) -> &UiTimeControlDefinition {
        if time.is_paused() {
            return self.pause_preset();
        }

        let speed = time.relative_speed();
        self.time_controls
            .iter()
            .filter(|control| !control.is_pause())
            .min_by(|left, right| {
                let left_delta = (left.relative_speed() - speed).abs();
                let right_delta = (right.relative_speed() - speed).abs();
                left_delta
                    .partial_cmp(&right_delta)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| {
                        left.relative_speed()
                            .partial_cmp(&right.relative_speed())
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
            })
            .unwrap_or_else(|| self.default_resume_preset())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UiTimeControlDefinition {
    preset_id: UiTimeControlPresetId,
    pub label: Box<str>,
    relative_speed: f32,
}

impl UiTimeControlDefinition {
    pub fn preset_id(&self) -> &UiTimeControlPresetId {
        &self.preset_id
    }

    #[cfg(test)]
    pub fn command(&self) -> UiLocalCommand {
        UiLocalCommand::SetSimulationSpeed(self.preset_id.clone())
    }

    pub fn relative_speed(&self) -> f32 {
        self.relative_speed
    }

    pub fn is_pause(&self) -> bool {
        self.relative_speed == 0.0
    }

    pub fn apply(&self, time: &mut Time<Virtual>) {
        GameplayClockPolicy::apply_simulation_speed(time, self.relative_speed);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiHotkeyBinding {
    command: UiCommand,
    hotkey: KeyCode,
    hint: Box<str>,
}

impl UiHotkeyBinding {
    pub fn command(&self) -> &UiCommand {
        &self.command
    }

    pub fn hotkey(&self) -> KeyCode {
        self.hotkey
    }
}

fn compile_hotkey_command(
    path: &str,
    command: UiHotkeyCommandAsset,
    known_time_controls: &HashSet<UiTimeControlPresetId>,
) -> Result<UiCommand, UiThemeLoadError> {
    match command {
        UiHotkeyCommandAsset::Local(action_id) => {
            if action_id.as_ref() == UI_ACTION_TOGGLE_PAUSE_RESUME {
                Ok(UiCommand::toggle_pause_resume())
            } else {
                Err(validation_error(
                    path,
                    format!("controls.hotkeys contains unknown local action `{action_id}`"),
                ))
            }
        }
        UiHotkeyCommandAsset::TimeControlPreset(preset_id) => {
            let preset_id = UiTimeControlPresetId::from(preset_id);
            if !known_time_controls.contains(&preset_id) {
                return Err(validation_error(
                    path,
                    format!(
                        "controls.hotkeys references unknown time control preset `{}`",
                        preset_id.as_ref()
                    ),
                ));
            }
            Ok(UiCommand::set_simulation_speed(preset_id))
        }
    }
}

#[cfg(test)]
#[path = "../../tests/theme/controls.rs"]
mod tests;
