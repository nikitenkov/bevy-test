// Intentionally import the shared UI feature vocabulary from the private prelude.

use super::super::prelude::*;
use crate::gameplay::read_model::diagnostics::WarningBannerTone;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonTone {
    Neutral,
    Active,
    Completed,
    Recommended,
    Disabled,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ButtonPalette {
    pub background: Color,
    pub border: Color,
    pub text: Color,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BannerPalette {
    pub background: Color,
    pub border: Color,
    pub text: Color,
}

#[derive(SystemParam)]
pub struct ButtonVisualQueries<'w, 's> {
    pub backgrounds: Query<'w, 's, &'static mut BackgroundColor>,
    pub borders: Query<'w, 's, &'static mut BorderColor>,
    pub text_colors: Query<'w, 's, &'static mut TextColor>,
}

fn themed_button_palette(
    theme: &UiTheme,
    tone: ButtonTone,
    interaction: Option<Interaction>,
) -> ButtonPalette {
    match tone {
        ButtonTone::Disabled => ButtonPalette {
            background: theme.buttons.locked,
            border: theme.palette.panel_border,
            text: theme.buttons.disabled_text,
        },
        ButtonTone::Recommended => match interaction.unwrap_or(Interaction::None) {
            Interaction::Pressed | Interaction::Hovered => ButtonPalette {
                background: theme.buttons.recommended_hover,
                border: theme.palette.panel_accent,
                text: theme.palette.text_primary,
            },
            Interaction::None => ButtonPalette {
                background: theme.buttons.recommended,
                border: theme.palette.panel_accent,
                text: theme.palette.text_primary,
            },
        },
        ButtonTone::Active | ButtonTone::Completed => {
            match interaction.unwrap_or(Interaction::None) {
                Interaction::Pressed => ButtonPalette {
                    background: theme.buttons.pressed,
                    border: theme.palette.panel_accent,
                    text: theme.palette.text_primary,
                },
                Interaction::Hovered => ButtonPalette {
                    background: theme.buttons.hover,
                    border: theme.palette.panel_accent,
                    text: theme.palette.text_primary,
                },
                Interaction::None => ButtonPalette {
                    background: theme.buttons.active,
                    border: theme.palette.panel_accent,
                    text: theme.palette.text_primary,
                },
            }
        }
        ButtonTone::Neutral => match interaction.unwrap_or(Interaction::None) {
            Interaction::Pressed => ButtonPalette {
                background: theme.buttons.pressed,
                border: theme.palette.panel_accent,
                text: theme.palette.text_primary,
            },
            Interaction::Hovered => ButtonPalette {
                background: theme.buttons.hover,
                border: theme.palette.panel_border,
                text: theme.palette.text_primary,
            },
            Interaction::None => ButtonPalette {
                background: theme.buttons.idle,
                border: theme.palette.panel_border,
                text: theme.palette.text_primary,
            },
        },
    }
}

pub fn themed_banner_palette(theme: &UiTheme, tone: WarningBannerTone) -> BannerPalette {
    match tone {
        WarningBannerTone::Warning => BannerPalette {
            background: theme.palette.warning_background,
            border: theme.palette.warning_color,
            text: theme.palette.text_primary,
        },
        WarningBannerTone::Info => BannerPalette {
            background: theme.palette.info_background,
            border: theme.palette.chip_border,
            text: theme.palette.text_muted,
        },
    }
}

pub fn apply_button_palette(
    entity: Entity,
    children: &[Entity],
    palette: ButtonPalette,
    visuals: &mut ButtonVisualQueries<'_, '_>,
) {
    if let Ok(mut background) = visuals.backgrounds.get_mut(entity) {
        background.set_if_neq(BackgroundColor(palette.background));
    }
    if let Ok(mut border) = visuals.borders.get_mut(entity) {
        border.set_if_neq(BorderColor::all(palette.border));
    }

    for child in children {
        if let Ok(mut color) = visuals.text_colors.get_mut(*child) {
            color.set_if_neq(TextColor(palette.text));
        }
    }
}

pub fn apply_button_tone(
    entity: Entity,
    children: &[Entity],
    theme: &UiTheme,
    tone: ButtonTone,
    interaction: Option<Interaction>,
    visuals: &mut ButtonVisualQueries<'_, '_>,
) {
    apply_button_palette(
        entity,
        children,
        themed_button_palette(theme, tone, interaction),
        visuals,
    );
}
