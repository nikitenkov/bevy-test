use serde::Deserialize;

use super::super::validation::{require_non_negative, require_positive};
use super::UiThemeLoadError;
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UiCommonControlsThemeAsset {
    pub border_widths: UiCommonControlBorderWidthsThemeAsset,
    pub compact_toggle: UiCompactToggleThemeAsset,
    pub action_card: UiActionCardThemeAsset,
    pub square_button: UiSquareButtonThemeAsset,
    pub button_text_sizes: UiButtonTextSizesThemeAsset,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UiCommonControlBorderWidthsThemeAsset {
    pub button: f32,
    pub panel_frame: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UiCompactToggleThemeAsset {
    pub min_width: f32,
    pub min_height: f32,
    pub padding_x: f32,
    pub padding_y: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UiActionCardThemeAsset {
    pub width_percent: f32,
    pub min_height: f32,
    pub padding: f32,
    pub row_gap: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UiSquareButtonThemeAsset {
    pub size: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UiButtonTextSizesThemeAsset {
    pub button: f32,
    pub compact_button: f32,
    pub action_card: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiCommonControlsTheme {
    pub border_widths: UiCommonControlBorderWidthsTheme,
    pub compact_toggle: UiCompactToggleTheme,
    pub action_card: UiActionCardTheme,
    pub square_button: UiSquareButtonTheme,
    pub button_text_sizes: UiButtonTextSizesTheme,
}

impl UiCommonControlsTheme {
    pub fn build(asset: UiCommonControlsThemeAsset, path: &str) -> Result<Self, UiThemeLoadError> {
        Ok(Self {
            border_widths: UiCommonControlBorderWidthsTheme::build(asset.border_widths, path)?,
            compact_toggle: UiCompactToggleTheme::build(asset.compact_toggle, path)?,
            action_card: UiActionCardTheme::build(asset.action_card, path)?,
            square_button: UiSquareButtonTheme::build(asset.square_button, path)?,
            button_text_sizes: UiButtonTextSizesTheme::build(asset.button_text_sizes, path)?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiCommonControlBorderWidthsTheme {
    pub button: f32,
    pub panel_frame: f32,
}

impl UiCommonControlBorderWidthsTheme {
    fn build(
        asset: UiCommonControlBorderWidthsThemeAsset,
        path: &str,
    ) -> Result<Self, UiThemeLoadError> {
        require_non_negative(path, "common_controls.border_widths.button", asset.button)?;
        require_non_negative(
            path,
            "common_controls.border_widths.panel_frame",
            asset.panel_frame,
        )?;

        Ok(Self {
            button: asset.button,
            panel_frame: asset.panel_frame,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiCompactToggleTheme {
    pub min_size: Vec2,
    pub padding: Vec2,
}

impl UiCompactToggleTheme {
    fn build(asset: UiCompactToggleThemeAsset, path: &str) -> Result<Self, UiThemeLoadError> {
        require_positive(
            path,
            "common_controls.compact_toggle.min_width",
            asset.min_width,
        )?;
        require_positive(
            path,
            "common_controls.compact_toggle.min_height",
            asset.min_height,
        )?;
        require_non_negative(
            path,
            "common_controls.compact_toggle.padding_x",
            asset.padding_x,
        )?;
        require_non_negative(
            path,
            "common_controls.compact_toggle.padding_y",
            asset.padding_y,
        )?;

        Ok(Self {
            min_size: Vec2::new(asset.min_width, asset.min_height),
            padding: Vec2::new(asset.padding_x, asset.padding_y),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiActionCardTheme {
    pub width_percent: f32,
    pub min_height: f32,
    pub padding: f32,
    pub row_gap: f32,
}

impl UiActionCardTheme {
    fn build(asset: UiActionCardThemeAsset, path: &str) -> Result<Self, UiThemeLoadError> {
        require_positive(
            path,
            "common_controls.action_card.width_percent",
            asset.width_percent,
        )?;
        require_positive(
            path,
            "common_controls.action_card.min_height",
            asset.min_height,
        )?;
        require_non_negative(path, "common_controls.action_card.padding", asset.padding)?;
        require_non_negative(path, "common_controls.action_card.row_gap", asset.row_gap)?;

        Ok(Self {
            width_percent: asset.width_percent,
            min_height: asset.min_height,
            padding: asset.padding,
            row_gap: asset.row_gap,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiSquareButtonTheme {
    pub size: f32,
}

impl UiSquareButtonTheme {
    fn build(asset: UiSquareButtonThemeAsset, path: &str) -> Result<Self, UiThemeLoadError> {
        require_positive(path, "common_controls.square_button.size", asset.size)?;

        Ok(Self { size: asset.size })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiButtonTextSizesTheme {
    pub button: f32,
    pub compact_button: f32,
    pub action_card: f32,
}

impl UiButtonTextSizesTheme {
    fn build(asset: UiButtonTextSizesThemeAsset, path: &str) -> Result<Self, UiThemeLoadError> {
        require_positive(
            path,
            "common_controls.button_text_sizes.button",
            asset.button,
        )?;
        require_positive(
            path,
            "common_controls.button_text_sizes.compact_button",
            asset.compact_button,
        )?;
        require_positive(
            path,
            "common_controls.button_text_sizes.action_card",
            asset.action_card,
        )?;

        Ok(Self {
            button: asset.button,
            compact_button: asset.compact_button,
            action_card: asset.action_card,
        })
    }
}

#[cfg(test)]
#[path = "../../tests/theme/common_controls.rs"]
mod tests;
