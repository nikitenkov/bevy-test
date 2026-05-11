use super::*;
use crate::gameplay::ui::authored_data::load_ui_authored_assets_from_assets;

#[test]
fn shell_loads_authored_chrome_descriptors_from_assets() {
    let assets =
        load_ui_authored_assets_from_assets().expect("tests should load authored UI assets");
    let shell = UiShellTheme::build(assets.theme.shell, "data/ui/theme.ron").expect("shell loads");

    assert_eq!(shell.top_bar.summary.min_width, 400.0);
    assert_eq!(shell.top_bar.summary.padding, Vec2::new(8.0, 6.0));
    assert_eq!(shell.top_bar.season.width, 60.0);
    assert_eq!(shell.top_bar.time.button_gap, 4.0);
    assert_eq!(shell.management_launcher.item_padding, Vec2::new(6.0, 5.0));
    assert_eq!(shell.management_overlay.title_size, 16.0);
    assert_eq!(shell.inspection_panel.top_offset_from_top_bar, 0.0);
    assert_eq!(shell.summary_footer.width, 400.0);
    assert_eq!(shell.summary_footer.height, 60.0);
    assert_eq!(shell.summary_footer.padding, 8.0);
}

#[test]
fn shell_rejects_top_bar_heights_that_do_not_clear_the_outer_margin() {
    let assets =
        load_ui_authored_assets_from_assets().expect("tests should load authored UI assets");
    let mut shell = assets.theme.shell;
    shell.top_bar.height = shell.outer_margin;

    assert_eq!(
        UiShellTheme::build(shell, "data/ui/theme.ron"),
        Err(UiThemeLoadError::Validation {
            path: "data/ui/theme.ron".into(),
            message: "shell.top_bar.height must be greater than shell.outer_margin".into(),
        })
    );
}
