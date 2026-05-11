use super::*;
use crate::gameplay::ui::prelude::{UiCommand, UiLocalCommand, UiTimeControlPresetId};

#[test]
fn ui_theme_loads_authored_defaults_from_assets() {
    let authored = crate::gameplay::ui::authored_data::test_ui_authored_data();
    let theme = authored.theme;
    let top_bar = theme.shell.top_bar();
    let management_launcher = theme.shell.management_launcher();
    let management_overlay = theme.shell.management_overlay();

    assert_eq!(top_bar.height, 80.0);
    assert_eq!(top_bar.summary.min_width, 400.0);
    assert_eq!(top_bar.season.width, 60.0);
    assert_eq!(top_bar.time.width, 240.0);
    assert_eq!(management_overlay.width, 420.0);
    assert_eq!(management_launcher.width, 96.0);
    assert_eq!(management_launcher.item_gap, 8.0);
    assert_eq!(management_overlay.title_size, 16.0);
    assert_eq!(theme.shell.inspection_panel_top(), 80.0);
    assert_eq!(theme.common_controls.border_widths.button, 1.5);
    assert_eq!(theme.common_controls.border_widths.panel_frame, 1.5);
    assert_eq!(
        theme.common_controls.compact_toggle.min_size,
        Vec2::new(40.0, 28.0)
    );
    assert_eq!(theme.common_controls.action_card.width_percent, 48.0);
    assert_eq!(theme.common_controls.square_button.size, 30.0);
    assert_eq!(theme.common_controls.button_text_sizes.button, 13.5);
    assert_eq!(theme.common_controls.button_text_sizes.compact_button, 11.0);
    assert_eq!(theme.common_controls.button_text_sizes.action_card, 10.25);
    assert_eq!(theme.inspection.idle.width, 208.0);
    assert_eq!(theme.inspection.idle.height, 200.0);
    assert!(theme.inspection.idle.scrollable);
    assert_eq!(theme.inspection.selected.height, 208.0);
    assert_eq!(
        theme
            .controls
            .time_controls()
            .iter()
            .map(|control| (
                control.command(),
                control.label.as_ref(),
                control.relative_speed()
            ))
            .collect::<Vec<_>>(),
        vec![
            (
                UiLocalCommand::SetSimulationSpeed(
                    UiTimeControlPresetId::from("simulation.pause",)
                ),
                "Pause",
                0.0,
            ),
            (
                UiLocalCommand::SetSimulationSpeed(UiTimeControlPresetId::from("simulation.one")),
                "1x",
                1.0,
            ),
            (
                UiLocalCommand::SetSimulationSpeed(UiTimeControlPresetId::from("simulation.two")),
                "2x",
                2.0,
            ),
            (
                UiLocalCommand::SetSimulationSpeed(UiTimeControlPresetId::from("simulation.four")),
                "4x",
                4.0,
            ),
            (
                UiLocalCommand::SetSimulationSpeed(UiTimeControlPresetId::from("simulation.eight")),
                "8x",
                8.0,
            ),
            (
                UiLocalCommand::SetSimulationSpeed(UiTimeControlPresetId::from(
                    "simulation.sixteen"
                )),
                "16x",
                16.0,
            ),
            (
                UiLocalCommand::SetSimulationSpeed(UiTimeControlPresetId::from(
                    "simulation.thirty_two",
                )),
                "32x",
                32.0,
            ),
        ]
    );
    assert_eq!(
        theme
            .controls
            .hotkeys()
            .iter()
            .map(|hotkey| (hotkey.command().clone(), hotkey.hotkey()))
            .collect::<Vec<_>>(),
        vec![
            (
                UiCommand::set_simulation_speed(UiTimeControlPresetId::from("simulation.pause")),
                KeyCode::Digit1,
            ),
            (
                UiCommand::set_simulation_speed(UiTimeControlPresetId::from("simulation.one")),
                KeyCode::Digit2,
            ),
            (
                UiCommand::set_simulation_speed(UiTimeControlPresetId::from("simulation.two")),
                KeyCode::Digit3,
            ),
            (
                UiCommand::set_simulation_speed(UiTimeControlPresetId::from("simulation.four")),
                KeyCode::Digit4,
            ),
            (
                UiCommand::set_simulation_speed(UiTimeControlPresetId::from("simulation.eight")),
                KeyCode::Digit5,
            ),
            (
                UiCommand::set_simulation_speed(UiTimeControlPresetId::from("simulation.sixteen")),
                KeyCode::Digit6,
            ),
            (
                UiCommand::set_simulation_speed(UiTimeControlPresetId::from(
                    "simulation.thirty_two",
                )),
                KeyCode::Digit7,
            ),
            (UiCommand::toggle_pause_resume(), KeyCode::Space),
        ]
    );
}
