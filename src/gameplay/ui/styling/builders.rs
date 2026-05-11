// Intentionally import the shared UI feature vocabulary from the private prelude.

use super::super::prelude::*;
use bevy::ui::RelativeCursorPosition;

pub fn panel_bundle(theme: &UiTheme, node: Node) -> impl Bundle {
    (
        node,
        BackgroundColor(theme.palette.panel_background_strong),
        BorderColor::all(theme.palette.panel_border),
    )
}

pub fn overlay_panel_bundle(theme: &UiTheme, node: Node) -> impl Bundle {
    (
        node,
        BackgroundColor(theme.palette.panel_background_overlay),
        BorderColor::all(theme.palette.panel_border),
    )
}

pub fn accented_panel_bundle(theme: &UiTheme, node: Node) -> impl Bundle {
    (
        node,
        BackgroundColor(theme.palette.panel_background_strong),
        BorderColor::all(theme.palette.panel_accent),
    )
}

fn panel_row_node() -> Node {
    Node {
        width: percent(100),
        align_items: AlignItems::Center,
        column_gap: px(8.0),
        ..default()
    }
}

pub fn column_node(row_gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(row_gap),
        ..default()
    }
}

fn uniform_border(width: f32) -> UiRect {
    UiRect::all(px(width))
}

pub fn framed_column_node(theme: &UiTheme, padding: UiRect, row_gap: f32) -> Node {
    Node {
        padding,
        border: uniform_border(theme.common_controls.border_widths.panel_frame),
        ..column_node(row_gap)
    }
}

pub fn panel_header_node() -> Node {
    Node {
        justify_content: JustifyContent::SpaceBetween,
        ..panel_row_node()
    }
}

pub fn scrollable_hud_column_bundle(node: Node) -> impl Bundle {
    (
        ScrollableHudColumn,
        RelativeCursorPosition::default(),
        ScrollPosition::default(),
        node,
    )
}

pub fn panel_title_bundle(theme: &UiTheme, size: f32) -> impl Bundle {
    (body_text_font(size), TextColor(theme.palette.panel_accent))
}

pub fn body_text_font(size: f32) -> TextFont {
    TextFont {
        font_size: size,
        ..default()
    }
}

pub fn button_bundle(theme: &UiTheme, node: Node) -> impl Bundle {
    (
        Button,
        node,
        BackgroundColor(theme.buttons.idle),
        BorderColor::all(theme.palette.panel_border),
    )
}

pub fn compact_toggle_button_node(theme: &UiTheme) -> impl Bundle {
    let compact_toggle = theme.common_controls.compact_toggle;
    (
        Button,
        Node {
            flex_grow: 1.0,
            min_width: px(compact_toggle.min_size.x),
            min_height: px(compact_toggle.min_size.y),
            padding: UiRect::axes(px(compact_toggle.padding.x), px(compact_toggle.padding.y)),
            border: uniform_border(theme.common_controls.border_widths.button),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(theme.buttons.idle),
        BorderColor::all(theme.palette.panel_border),
    )
}

pub fn action_card_button_node(theme: &UiTheme) -> impl Bundle {
    let action_card = theme.common_controls.action_card;
    (
        Button,
        Node {
            width: percent(action_card.width_percent),
            min_height: px(action_card.min_height),
            padding: UiRect::all(px(action_card.padding)),
            border: uniform_border(theme.common_controls.border_widths.button),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::SpaceBetween,
            row_gap: px(action_card.row_gap),
            ..default()
        },
        BackgroundColor(theme.buttons.idle),
        BorderColor::all(theme.palette.panel_border),
    )
}

pub fn stacked_action_card_list_node() -> impl Bundle {
    (Node {
        width: percent(100),
        column_gap: px(6.0),
        row_gap: px(6.0),
        flex_wrap: FlexWrap::Wrap,
        ..default()
    },)
}

pub fn square_button_node(theme: &UiTheme) -> impl Bundle {
    let square_button = theme.common_controls.square_button;
    (
        Button,
        Node {
            width: px(square_button.size),
            height: px(square_button.size),
            border: uniform_border(theme.common_controls.border_widths.button),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(theme.buttons.idle),
        BorderColor::all(theme.palette.panel_border),
    )
}

pub fn button_text(theme: &UiTheme, label: &str) -> impl Bundle {
    (
        Text::new(label),
        body_text_font(theme.common_controls.button_text_sizes.button),
        TextColor(theme.palette.text_primary),
    )
}

pub fn compact_button_text(theme: &UiTheme, label: &str) -> impl Bundle {
    (
        Text::new(label),
        body_text_font(theme.common_controls.button_text_sizes.compact_button),
        TextColor(theme.palette.text_primary),
    )
}

pub fn card_button_text(theme: &UiTheme, label: &str) -> impl Bundle {
    (
        ActionCardButtonText,
        Text::new(label),
        body_text_font(theme.common_controls.button_text_sizes.action_card),
        TextColor(theme.palette.text_primary),
    )
}
