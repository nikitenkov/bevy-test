use super::*;
use crate::gameplay::ui::authored_data::load_ui_authored_assets_from_assets;

#[test]
fn controls_reject_duplicate_hotkeys_across_time_presets_and_local_commands() {
    let mut assets =
        load_ui_authored_assets_from_assets().expect("tests should load authored UI assets");
    assets.theme.controls.hotkeys[0].hotkey = "Space".into();

    assert_eq!(
        UiControlsTheme::build(assets.theme.controls, "data/ui/theme.ron"),
        Err(UiThemeLoadError::Validation {
            path: "data/ui/theme.ron".into(),
            message: "controls.hotkeys contains duplicate hotkey `Space`".into(),
        })
    );
}

#[test]
fn controls_hotkeys_remain_reserved_for_generic_ui_and_time_commands() {
    let assets =
        load_ui_authored_assets_from_assets().expect("tests should load authored UI assets");
    let theme = UiControlsTheme::build(assets.theme.controls, "data/ui/theme.ron")
        .expect("authored controls should compile");

    assert!(theme.hotkeys().iter().all(|binding| !matches!(
        binding.command(),
        UiCommand::Local(UiLocalCommand::ToggleManagementPanel(_))
    )));
}
