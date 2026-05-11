use super::super::prelude::*;

pub const STARTUP_CAMERA_OVERRIDE_ENV: &str = "GATHERERS_STARTUP_CAMERA";
pub const UI_ACTION_TOGGLE_PAUSE_RESUME: &str = "toggle_pause_resume";

#[derive(Component)]
pub struct UiRoot;

#[derive(Component)]
pub struct WorldCamera;

#[derive(Component)]
pub struct UiCameraMarker;

#[derive(Component)]
pub struct ScrollableHudColumn;

#[derive(Component)]
pub struct ManagementLauncherRoot;

#[derive(Component)]
pub struct ManagementOverlayHost;

#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct ManagementLauncherButton(pub ManagementPanelId);

#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct ManagementOverlayRoot(pub ManagementPanelId);

#[derive(Component)]
pub struct ManagementOverlayCloseButton;

#[derive(Component)]
pub struct WorldLight;

#[derive(Component)]
pub struct WarningBanner;

#[derive(Component)]
pub struct SeasonProgressTrack;

#[derive(Component)]
pub struct SeasonProgressFill;

#[derive(Component)]
pub struct InspectionPanelRoot;

#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct UiActionTrigger {
    pub command: UiCommand,
}

impl UiActionTrigger {
    fn new(command: UiCommand) -> Self {
        Self { command }
    }

    pub fn toggle_management_panel(panel_id: impl Into<ManagementPanelId>) -> Self {
        Self::new(UiCommand::toggle_management_panel(panel_id))
    }

    pub fn close_management_panel() -> Self {
        Self::new(UiCommand::close_management_panel())
    }

    pub fn set_simulation_speed(preset_id: impl Into<UiTimeControlPresetId>) -> Self {
        Self::new(UiCommand::set_simulation_speed(preset_id))
    }

    pub fn run_management_action(action_id: impl Into<ManagementActionId>) -> Self {
        Self {
            command: UiCommand::RunManagementAction(action_id.into()),
        }
    }

    pub fn apply_management_adjustment(
        action_id: impl Into<ManagementAdjustmentId>,
        delta: i32,
    ) -> Self {
        Self {
            command: UiCommand::ApplyManagementAdjustment {
                adjustment_id: action_id.into(),
                delta,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum UiCommand {
    Local(UiLocalCommand),
    RunManagementAction(ManagementActionId),
    ApplyManagementAdjustment {
        adjustment_id: ManagementAdjustmentId,
        delta: i32,
    },
}

impl UiCommand {
    pub fn toggle_management_panel(panel_id: impl Into<ManagementPanelId>) -> Self {
        Self::Local(UiLocalCommand::ToggleManagementPanel(panel_id.into()))
    }

    pub fn close_management_panel() -> Self {
        Self::Local(UiLocalCommand::CloseManagementPanel)
    }

    pub fn set_simulation_speed(preset_id: impl Into<UiTimeControlPresetId>) -> Self {
        Self::Local(UiLocalCommand::SetSimulationSpeed(preset_id.into()))
    }

    pub fn toggle_pause_resume() -> Self {
        Self::Local(UiLocalCommand::TogglePauseResume)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum UiLocalCommand {
    ToggleManagementPanel(ManagementPanelId),
    CloseManagementPanel,
    SetSimulationSpeed(UiTimeControlPresetId),
    TogglePauseResume,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UiTimeControlPresetId(Box<str>);

impl AsRef<str> for UiTimeControlPresetId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<&str> for UiTimeControlPresetId {
    fn from(value: &str) -> Self {
        Self(value.into())
    }
}

impl From<String> for UiTimeControlPresetId {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<Box<str>> for UiTimeControlPresetId {
    fn from(value: Box<str>) -> Self {
        Self(value)
    }
}

#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct TimeControlButton(pub UiTimeControlPresetId);

#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct ManagementActionButton(pub ManagementActionId);

#[derive(Component)]
pub struct ActionCardButtonText;

#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct ManagementAdjustmentButton {
    pub adjustment_id: ManagementAdjustmentId,
    pub target: ManagementAdjustmentTarget,
    pub delta: i32,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ManagementAdjustmentValueText(pub ManagementAdjustmentTarget);

#[derive(Component, Clone, Copy)]
pub struct RtsCameraController {
    pub focus: Vec2,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub initialized: bool,
}

impl RtsCameraController {
    pub fn bootstrap_placeholder() -> Self {
        Self {
            focus: Vec2::ZERO,
            yaw: 0.12,
            pitch: 60.0_f32.to_radians(),
            distance: 22.0,
            initialized: false,
        }
    }
}

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct StartupCameraOverride {
    pub focus: Vec2,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_action_trigger_separates_local_and_authored_commands() {
        assert_eq!(
            UiActionTrigger::toggle_management_panel("build").command,
            UiCommand::Local(UiLocalCommand::ToggleManagementPanel("build".into()))
        );
        assert_eq!(
            UiActionTrigger::set_simulation_speed("simulation.four").command,
            UiCommand::Local(UiLocalCommand::SetSimulationSpeed(
                UiTimeControlPresetId::from("simulation.four")
            ))
        );
        assert_eq!(
            UiActionTrigger::run_management_action("build.hut").command,
            UiCommand::RunManagementAction("build.hut".into())
        );
        assert_eq!(
            UiActionTrigger::apply_management_adjustment("food", 1).command,
            UiCommand::ApplyManagementAdjustment {
                adjustment_id: "food".into(),
                delta: 1,
            }
        );
    }
}

pub fn parse_ui_hotkey(hotkey: &str) -> Option<(KeyCode, String)> {
    let hotkey = hotkey.trim();
    if hotkey.is_empty() {
        return None;
    }

    if hotkey.eq_ignore_ascii_case("space") {
        return Some((KeyCode::Space, "Space".to_string()));
    }

    if hotkey.eq_ignore_ascii_case("escape") || hotkey.eq_ignore_ascii_case("esc") {
        return Some((KeyCode::Escape, "Esc".to_string()));
    }

    let mut chars = hotkey.chars();
    let first = chars.next()?;
    if chars.next().is_some() {
        return None;
    }

    let upper = first.to_ascii_uppercase();
    char_to_keycode(upper).map(|key_code| (key_code, upper.to_string()))
}

fn char_to_keycode(c: char) -> Option<KeyCode> {
    const LETTERS: &[(char, KeyCode)] = &[
        ('A', KeyCode::KeyA),
        ('B', KeyCode::KeyB),
        ('C', KeyCode::KeyC),
        ('D', KeyCode::KeyD),
        ('E', KeyCode::KeyE),
        ('F', KeyCode::KeyF),
        ('G', KeyCode::KeyG),
        ('H', KeyCode::KeyH),
        ('I', KeyCode::KeyI),
        ('J', KeyCode::KeyJ),
        ('K', KeyCode::KeyK),
        ('L', KeyCode::KeyL),
        ('M', KeyCode::KeyM),
        ('N', KeyCode::KeyN),
        ('O', KeyCode::KeyO),
        ('P', KeyCode::KeyP),
        ('Q', KeyCode::KeyQ),
        ('R', KeyCode::KeyR),
        ('S', KeyCode::KeyS),
        ('T', KeyCode::KeyT),
        ('U', KeyCode::KeyU),
        ('V', KeyCode::KeyV),
        ('W', KeyCode::KeyW),
        ('X', KeyCode::KeyX),
        ('Y', KeyCode::KeyY),
        ('Z', KeyCode::KeyZ),
    ];
    const DIGITS: &[(char, KeyCode)] = &[
        ('0', KeyCode::Digit0),
        ('1', KeyCode::Digit1),
        ('2', KeyCode::Digit2),
        ('3', KeyCode::Digit3),
        ('4', KeyCode::Digit4),
        ('5', KeyCode::Digit5),
        ('6', KeyCode::Digit6),
        ('7', KeyCode::Digit7),
        ('8', KeyCode::Digit8),
        ('9', KeyCode::Digit9),
    ];

    LETTERS
        .iter()
        .chain(DIGITS.iter())
        .find(|(ch, _)| *ch == c.to_ascii_uppercase())
        .map(|(_, kc)| *kc)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpeningCameraFrame {
    pub focus: Vec2,
    pub distance: f32,
}
