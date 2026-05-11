use crate::prelude::*;
use bevy::reflect::TypePath;
use serde::Deserialize;

use super::validation::UiAssetValidationError;
use crate::gameplay::ui::authored_data::UiAssetReadParseError;

mod common_controls;
mod controls;
mod inspection;
mod shell;

pub use common_controls::*;
pub use controls::*;
pub use inspection::*;
pub use shell::*;

pub const UI_THEME_ASSET_PATH: &str = "data/ui/theme.ron";

#[derive(Asset, TypePath, Debug, Clone, PartialEq, Deserialize)]
pub struct UiThemeAsset {
    pub shell: UiShellThemeAsset,
    pub palette: UiPaletteTheme,
    pub buttons: UiButtonTheme,
    pub common_controls: UiCommonControlsThemeAsset,
    pub controls: UiControlsThemeAsset,
    pub inspection: UiInspectionTheme,
}

#[derive(Resource, Debug, Clone, PartialEq)]
pub struct UiTheme {
    pub shell: UiShellTheme,
    pub palette: UiPaletteTheme,
    pub buttons: UiButtonTheme,
    pub common_controls: UiCommonControlsTheme,
    pub controls: UiControlsTheme,
    pub inspection: UiInspectionTheme,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiThemeLoadError {
    ReadParse(UiAssetReadParseError),
    Validation { path: Box<str>, message: Box<str> },
}

impl fmt::Display for UiThemeLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReadParse(error) => write!(f, "{error}"),
            Self::Validation { path, message } => {
                write!(f, "invalid ui theme config at {path}: {message}")
            }
        }
    }
}

impl std::error::Error for UiThemeLoadError {}

impl UiAssetValidationError for UiThemeLoadError {
    fn validation(path: &str, message: Box<str>) -> Self {
        Self::Validation {
            path: path.into(),
            message,
        }
    }
}

impl UiTheme {
    pub fn build(asset: UiThemeAsset, path: &str) -> Result<Self, UiThemeLoadError> {
        Ok(Self {
            shell: UiShellTheme::build(asset.shell, path)?,
            palette: asset.palette,
            buttons: asset.buttons,
            common_controls: UiCommonControlsTheme::build(asset.common_controls, path)?,
            controls: UiControlsTheme::build(asset.controls, path)?,
            inspection: asset.inspection,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct UiPaletteTheme {
    pub panel_background_strong: Color,
    pub panel_background_overlay: Color,
    pub panel_border: Color,
    pub panel_accent: Color,
    pub text_primary: Color,
    pub text_muted: Color,
    pub warning_color: Color,
    pub warning_background: Color,
    pub info_background: Color,
    pub chip_border: Color,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct UiButtonTheme {
    pub idle: Color,
    pub active: Color,
    pub locked: Color,
    pub hover: Color,
    pub pressed: Color,
    pub recommended: Color,
    pub recommended_hover: Color,
    pub disabled_text: Color,
}

#[cfg(test)]
#[path = "../../tests/theme/root.rs"]
mod tests;
