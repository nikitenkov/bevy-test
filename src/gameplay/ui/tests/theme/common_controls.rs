use super::*;
use crate::gameplay::ui::authored_data::load_ui_authored_assets_from_assets;

#[test]
fn common_controls_load_shared_control_tokens_from_assets() {
    let assets =
        load_ui_authored_assets_from_assets().expect("tests should load authored UI assets");
    let common_controls =
        UiCommonControlsTheme::build(assets.theme.common_controls, "data/ui/theme.ron")
            .expect("common control theme loads");

    assert_eq!(common_controls.border_widths.button, 1.5);
    assert_eq!(common_controls.border_widths.panel_frame, 1.5);
    assert_eq!(
        common_controls.compact_toggle.min_size,
        Vec2::new(40.0, 28.0)
    );
    assert_eq!(common_controls.compact_toggle.padding, Vec2::new(4.0, 4.0));
    assert_eq!(common_controls.action_card.width_percent, 48.0);
    assert_eq!(common_controls.action_card.min_height, 46.0);
    assert_eq!(common_controls.action_card.padding, 6.0);
    assert_eq!(common_controls.action_card.row_gap, 1.0);
    assert_eq!(common_controls.square_button.size, 30.0);
    assert_eq!(common_controls.button_text_sizes.button, 13.5);
    assert_eq!(common_controls.button_text_sizes.compact_button, 11.0);
    assert_eq!(common_controls.button_text_sizes.action_card, 10.25);
}

#[test]
fn common_controls_reject_negative_button_border_widths() {
    let mut assets =
        load_ui_authored_assets_from_assets().expect("tests should load authored UI assets");
    assets.theme.common_controls.border_widths.button = -1.0;

    assert_eq!(
        UiCommonControlsTheme::build(assets.theme.common_controls, "data/ui/theme.ron"),
        Err(UiThemeLoadError::Validation {
            path: "data/ui/theme.ron".into(),
            message: "common_controls.border_widths.button must be greater than or equal to zero"
                .into(),
        })
    );
}
