use super::buttons::{ButtonPalette, apply_button_palette};
use super::*;
use crate::gameplay::ui::types::ActionCardButtonText;
use crate::prelude::*;

#[test]
fn apply_button_palette_updates_button_and_text_children_via_queries() {
    let mut world = World::new();
    let theme = crate::gameplay::ui::authored_data::test_ui_authored_data().theme;
    let button = world
        .spawn((
            BackgroundColor(theme.buttons.idle),
            BorderColor::all(theme.palette.panel_border),
        ))
        .id();
    let text_child = world.spawn(TextColor(theme.palette.text_muted)).id();
    let non_text_child = world.spawn_empty().id();
    let palette = ButtonPalette {
        background: theme.buttons.active,
        border: theme.palette.panel_accent,
        text: theme.palette.text_primary,
    };

    let mut state = SystemState::<(ButtonVisualQueries,)>::new(&mut world);
    {
        let (mut visuals,) = state.get_mut(&mut world);
        apply_button_palette(button, &[text_child, non_text_child], palette, &mut visuals);
    }

    assert_eq!(
        world.get::<BackgroundColor>(button).unwrap().0,
        palette.background
    );
    assert_eq!(
        *world.get::<BorderColor>(button).unwrap(),
        BorderColor::all(palette.border)
    );
    assert_eq!(world.get::<TextColor>(text_child).unwrap().0, palette.text);
    assert!(world.get::<TextColor>(non_text_child).is_none());
}

#[test]
fn common_control_builders_use_authored_theme_tokens() {
    let theme = crate::gameplay::ui::authored_data::test_ui_authored_data().theme;
    let mut world = World::new();

    let compact_toggle = world.spawn(compact_toggle_button_node(&theme)).id();
    let action_card = world.spawn(action_card_button_node(&theme)).id();
    let square_button = world.spawn(square_button_node(&theme)).id();

    let compact_node = world.get::<Node>(compact_toggle).unwrap();
    assert!(world.get::<Button>(compact_toggle).is_some());
    assert_eq!(
        compact_node.min_width,
        px(theme.common_controls.compact_toggle.min_size.x)
    );
    assert_eq!(
        compact_node.min_height,
        px(theme.common_controls.compact_toggle.min_size.y)
    );
    assert_eq!(
        compact_node.padding,
        UiRect::axes(
            px(theme.common_controls.compact_toggle.padding.x),
            px(theme.common_controls.compact_toggle.padding.y),
        )
    );
    assert_eq!(
        compact_node.border,
        UiRect::all(px(theme.common_controls.border_widths.button))
    );

    let action_card_node = world.get::<Node>(action_card).unwrap();
    assert_eq!(
        action_card_node.width,
        percent(theme.common_controls.action_card.width_percent)
    );
    assert_eq!(
        action_card_node.min_height,
        px(theme.common_controls.action_card.min_height)
    );
    assert_eq!(
        action_card_node.padding,
        UiRect::all(px(theme.common_controls.action_card.padding))
    );
    assert_eq!(
        action_card_node.border,
        UiRect::all(px(theme.common_controls.border_widths.button))
    );
    assert_eq!(
        action_card_node.row_gap,
        px(theme.common_controls.action_card.row_gap)
    );

    let square_button_node = world.get::<Node>(square_button).unwrap();
    assert_eq!(
        square_button_node.width,
        px(theme.common_controls.square_button.size)
    );
    assert_eq!(
        square_button_node.height,
        px(theme.common_controls.square_button.size)
    );
    assert_eq!(
        square_button_node.border,
        UiRect::all(px(theme.common_controls.border_widths.button))
    );

    let framed_column = framed_column_node(&theme, UiRect::all(px(3.0)), 7.0);
    assert_eq!(
        framed_column.border,
        UiRect::all(px(theme.common_controls.border_widths.panel_frame))
    );

    assert_eq!(
        world.get::<BackgroundColor>(compact_toggle).unwrap().0,
        theme.buttons.idle
    );
    assert_eq!(
        *world.get::<BorderColor>(compact_toggle).unwrap(),
        BorderColor::all(theme.palette.panel_border)
    );
}

#[test]
fn button_text_helpers_use_authored_button_text_sizes() {
    let theme = crate::gameplay::ui::authored_data::test_ui_authored_data().theme;
    let mut world = World::new();

    let button = world.spawn(button_text(&theme, "Action")).id();
    let compact = world.spawn(compact_button_text(&theme, "Compact")).id();
    let card = world.spawn(card_button_text(&theme, "Card")).id();

    assert_eq!(world.get::<Text>(button).unwrap().0, "Action");
    assert_eq!(
        world.get::<TextFont>(button).unwrap().font_size,
        theme.common_controls.button_text_sizes.button
    );
    assert_eq!(
        world.get::<TextFont>(compact).unwrap().font_size,
        theme.common_controls.button_text_sizes.compact_button
    );
    assert_eq!(
        world.get::<TextFont>(card).unwrap().font_size,
        theme.common_controls.button_text_sizes.action_card
    );
    assert_eq!(
        world.get::<TextColor>(button).unwrap().0,
        theme.palette.text_primary
    );
    assert_eq!(
        world.get::<TextColor>(compact).unwrap().0,
        theme.palette.text_primary
    );
    assert_eq!(
        world.get::<TextColor>(card).unwrap().0,
        theme.palette.text_primary
    );
    assert!(world.get::<ActionCardButtonText>(card).is_some());
}
