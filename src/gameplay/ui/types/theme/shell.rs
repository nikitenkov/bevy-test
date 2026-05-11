use serde::Deserialize;

use super::super::validation::{require_non_negative, require_positive, validation_error};
use super::UiThemeLoadError;
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UiShellThemeAsset {
    pub outer_margin: f32,
    pub panel_gap: f32,
    pub hud_scroll_line_height: f32,
    pub top_bar: UiTopBarPanelThemeAsset,
    pub management_launcher: UiManagementLauncherPanelThemeAsset,
    pub management_overlay: UiManagementOverlayPanelThemeAsset,
    pub inspection_panel: UiInspectionPanelThemeAsset,
    pub summary_footer: UiSummaryFooterPanelThemeAsset,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UiTopBarPanelThemeAsset {
    pub height: f32,
    pub summary: UiSummaryPanelThemeAsset,
    pub season: UiSeasonPanelThemeAsset,
    pub time: UiTimePanelThemeAsset,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UiSummaryPanelThemeAsset {
    pub min_width: f32,
    pub padding_x: f32,
    pub padding_y: f32,
    pub row_gap: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UiSeasonPanelThemeAsset {
    pub width: f32,
    pub padding_x: f32,
    pub padding_y: f32,
    pub row_gap: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UiTimePanelThemeAsset {
    pub width: f32,
    pub padding_x: f32,
    pub padding_y: f32,
    pub button_gap: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UiManagementLauncherPanelThemeAsset {
    pub width: f32,
    pub height: f32,
    pub top_offset_from_top_bar: f32,
    pub padding: f32,
    pub item_height: f32,
    pub item_padding_x: f32,
    pub item_padding_y: f32,
    pub item_gap: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UiManagementOverlayPanelThemeAsset {
    pub width: f32,
    pub top_offset_from_top_bar: f32,
    pub padding: f32,
    pub row_gap: f32,
    pub body_padding_right: f32,
    pub body_row_gap: f32,
    pub title_size: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UiInspectionPanelThemeAsset {
    pub top_offset_from_top_bar: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UiSummaryFooterPanelThemeAsset {
    pub width: f32,
    pub height: f32,
    pub padding: f32,
    pub row_gap: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UiShellTheme {
    pub outer_margin: f32,
    pub panel_gap: f32,
    pub hud_scroll_line_height: f32,
    top_bar: UiTopBarPanelTheme,
    management_launcher: UiManagementLauncherPanelTheme,
    management_overlay: UiManagementOverlayPanelTheme,
    inspection_panel: UiInspectionPanelTheme,
    summary_footer: UiSummaryFooterPanelTheme,
}

impl UiShellTheme {
    pub fn build(asset: UiShellThemeAsset, path: &str) -> Result<Self, UiThemeLoadError> {
        require_non_negative(path, "shell.outer_margin", asset.outer_margin)?;
        require_non_negative(path, "shell.panel_gap", asset.panel_gap)?;
        require_positive(
            path,
            "shell.hud_scroll_line_height",
            asset.hud_scroll_line_height,
        )?;

        let top_bar = UiTopBarPanelTheme::build(asset.top_bar, path)?;
        if top_bar.height <= asset.outer_margin {
            return Err(validation_error(
                path,
                "shell.top_bar.height must be greater than shell.outer_margin",
            ));
        }

        Ok(Self {
            outer_margin: asset.outer_margin,
            panel_gap: asset.panel_gap,
            hud_scroll_line_height: asset.hud_scroll_line_height,
            top_bar,
            management_launcher: UiManagementLauncherPanelTheme::build(
                asset.management_launcher,
                path,
            )?,
            management_overlay: UiManagementOverlayPanelTheme::build(
                asset.management_overlay,
                path,
            )?,
            inspection_panel: UiInspectionPanelTheme::build(asset.inspection_panel, path)?,
            summary_footer: UiSummaryFooterPanelTheme::build(asset.summary_footer, path)?,
        })
    }

    pub const fn top_bar(&self) -> &UiTopBarPanelTheme {
        &self.top_bar
    }

    pub const fn management_launcher(&self) -> &UiManagementLauncherPanelTheme {
        &self.management_launcher
    }

    pub const fn management_overlay(&self) -> &UiManagementOverlayPanelTheme {
        &self.management_overlay
    }

    pub fn top_bar_height(&self) -> f32 {
        self.top_bar.height
    }

    pub fn management_launcher_top(&self) -> f32 {
        self.top_bar_height() + self.management_launcher.top_offset_from_top_bar
    }

    pub fn management_overlay_top(&self) -> f32 {
        self.top_bar_height() + self.management_overlay.top_offset_from_top_bar
    }

    pub fn inspection_panel_top(&self) -> f32 {
        self.top_bar_height() + self.inspection_panel.top_offset_from_top_bar
    }

    pub const fn summary_footer(&self) -> &UiSummaryFooterPanelTheme {
        &self.summary_footer
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiTopBarPanelTheme {
    pub height: f32,
    pub summary: UiSummaryPanelTheme,
    pub season: UiSeasonPanelTheme,
    pub time: UiTimePanelTheme,
}

impl UiTopBarPanelTheme {
    fn build(asset: UiTopBarPanelThemeAsset, path: &str) -> Result<Self, UiThemeLoadError> {
        require_positive(path, "shell.top_bar.height", asset.height)?;

        Ok(Self {
            height: asset.height,
            summary: UiSummaryPanelTheme::build(asset.summary, path)?,
            season: UiSeasonPanelTheme::build(asset.season, path)?,
            time: UiTimePanelTheme::build(asset.time, path)?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiSummaryPanelTheme {
    pub min_width: f32,
    pub padding: Vec2,
    pub row_gap: f32,
}

impl UiSummaryPanelTheme {
    fn build(asset: UiSummaryPanelThemeAsset, path: &str) -> Result<Self, UiThemeLoadError> {
        require_positive(path, "shell.top_bar.summary.min_width", asset.min_width)?;
        require_non_negative(path, "shell.top_bar.summary.padding_x", asset.padding_x)?;
        require_non_negative(path, "shell.top_bar.summary.padding_y", asset.padding_y)?;
        require_non_negative(path, "shell.top_bar.summary.row_gap", asset.row_gap)?;

        Ok(Self {
            min_width: asset.min_width,
            padding: Vec2::new(asset.padding_x, asset.padding_y),
            row_gap: asset.row_gap,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiSeasonPanelTheme {
    pub width: f32,
    pub padding: Vec2,
    pub row_gap: f32,
}

impl UiSeasonPanelTheme {
    fn build(asset: UiSeasonPanelThemeAsset, path: &str) -> Result<Self, UiThemeLoadError> {
        require_positive(path, "shell.top_bar.season.width", asset.width)?;
        require_non_negative(path, "shell.top_bar.season.padding_x", asset.padding_x)?;
        require_non_negative(path, "shell.top_bar.season.padding_y", asset.padding_y)?;
        require_non_negative(path, "shell.top_bar.season.row_gap", asset.row_gap)?;

        Ok(Self {
            width: asset.width,
            padding: Vec2::new(asset.padding_x, asset.padding_y),
            row_gap: asset.row_gap,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiTimePanelTheme {
    pub width: f32,
    pub padding: Vec2,
    pub button_gap: f32,
}

impl UiTimePanelTheme {
    fn build(asset: UiTimePanelThemeAsset, path: &str) -> Result<Self, UiThemeLoadError> {
        require_positive(path, "shell.top_bar.time.width", asset.width)?;
        require_non_negative(path, "shell.top_bar.time.padding_x", asset.padding_x)?;
        require_non_negative(path, "shell.top_bar.time.padding_y", asset.padding_y)?;
        require_non_negative(path, "shell.top_bar.time.button_gap", asset.button_gap)?;

        Ok(Self {
            width: asset.width,
            padding: Vec2::new(asset.padding_x, asset.padding_y),
            button_gap: asset.button_gap,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiManagementLauncherPanelTheme {
    pub width: f32,
    pub height: f32,
    pub top_offset_from_top_bar: f32,
    pub padding: f32,
    pub item_height: f32,
    pub item_padding: Vec2,
    pub item_gap: f32,
}

impl UiManagementLauncherPanelTheme {
    fn build(
        asset: UiManagementLauncherPanelThemeAsset,
        path: &str,
    ) -> Result<Self, UiThemeLoadError> {
        require_positive(path, "shell.management_launcher.width", asset.width)?;
        require_positive(path, "shell.management_launcher.height", asset.height)?;
        require_non_negative(
            path,
            "shell.management_launcher.top_offset_from_top_bar",
            asset.top_offset_from_top_bar,
        )?;
        require_non_negative(path, "shell.management_launcher.padding", asset.padding)?;
        require_positive(
            path,
            "shell.management_launcher.item_height",
            asset.item_height,
        )?;
        require_non_negative(
            path,
            "shell.management_launcher.item_padding_x",
            asset.item_padding_x,
        )?;
        require_non_negative(
            path,
            "shell.management_launcher.item_padding_y",
            asset.item_padding_y,
        )?;
        require_non_negative(path, "shell.management_launcher.item_gap", asset.item_gap)?;

        Ok(Self {
            width: asset.width,
            height: asset.height,
            top_offset_from_top_bar: asset.top_offset_from_top_bar,
            padding: asset.padding,
            item_height: asset.item_height,
            item_padding: Vec2::new(asset.item_padding_x, asset.item_padding_y),
            item_gap: asset.item_gap,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiManagementOverlayPanelTheme {
    pub width: f32,
    pub top_offset_from_top_bar: f32,
    pub padding: f32,
    pub row_gap: f32,
    pub body_padding_right: f32,
    pub body_row_gap: f32,
    pub title_size: f32,
}

impl UiManagementOverlayPanelTheme {
    fn build(
        asset: UiManagementOverlayPanelThemeAsset,
        path: &str,
    ) -> Result<Self, UiThemeLoadError> {
        require_positive(path, "shell.management_overlay.width", asset.width)?;
        require_non_negative(
            path,
            "shell.management_overlay.top_offset_from_top_bar",
            asset.top_offset_from_top_bar,
        )?;
        require_non_negative(path, "shell.management_overlay.padding", asset.padding)?;
        require_non_negative(path, "shell.management_overlay.row_gap", asset.row_gap)?;
        require_non_negative(
            path,
            "shell.management_overlay.body_padding_right",
            asset.body_padding_right,
        )?;
        require_non_negative(
            path,
            "shell.management_overlay.body_row_gap",
            asset.body_row_gap,
        )?;
        require_positive(
            path,
            "shell.management_overlay.title_size",
            asset.title_size,
        )?;

        Ok(Self {
            width: asset.width,
            top_offset_from_top_bar: asset.top_offset_from_top_bar,
            padding: asset.padding,
            row_gap: asset.row_gap,
            body_padding_right: asset.body_padding_right,
            body_row_gap: asset.body_row_gap,
            title_size: asset.title_size,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiInspectionPanelTheme {
    pub top_offset_from_top_bar: f32,
}

impl UiInspectionPanelTheme {
    fn build(asset: UiInspectionPanelThemeAsset, path: &str) -> Result<Self, UiThemeLoadError> {
        require_non_negative(
            path,
            "shell.inspection_panel.top_offset_from_top_bar",
            asset.top_offset_from_top_bar,
        )?;

        Ok(Self {
            top_offset_from_top_bar: asset.top_offset_from_top_bar,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiSummaryFooterPanelTheme {
    pub width: f32,
    pub height: f32,
    pub padding: f32,
    pub row_gap: f32,
}

impl UiSummaryFooterPanelTheme {
    fn build(asset: UiSummaryFooterPanelThemeAsset, path: &str) -> Result<Self, UiThemeLoadError> {
        require_positive(path, "shell.summary_footer.width", asset.width)?;
        require_positive(path, "shell.summary_footer.height", asset.height)?;
        require_non_negative(path, "shell.summary_footer.padding", asset.padding)?;
        require_non_negative(path, "shell.summary_footer.row_gap", asset.row_gap)?;

        Ok(Self {
            width: asset.width,
            height: asset.height,
            padding: asset.padding,
            row_gap: asset.row_gap,
        })
    }
}

#[cfg(test)]
#[path = "../../tests/theme/shell.rs"]
mod tests;
