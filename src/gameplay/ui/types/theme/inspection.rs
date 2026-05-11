use serde::Deserialize;

use crate::gameplay::ui::inspection::InspectionPanelChrome;
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct UiInspectionTheme {
    pub idle: InspectionPanelLayout,
    pub selected: InspectionPanelLayout,
}

impl UiInspectionTheme {
    pub fn layout(self, chrome: InspectionPanelChrome) -> InspectionPanelLayout {
        match chrome {
            InspectionPanelChrome::Idle => self.idle,
            InspectionPanelChrome::Selected => self.selected,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct InspectionPanelLayout {
    pub width: f32,
    pub height: f32,
    pub padding: f32,
    pub row_gap: f32,
    pub title_size: f32,
    pub body_size: f32,
    pub scrollable: bool,
    pub background: Color,
    pub border: Color,
}

impl Default for InspectionPanelLayout {
    fn default() -> Self {
        Self {
            width: 0.0,
            height: 0.0,
            padding: 0.0,
            row_gap: 0.0,
            title_size: 0.0,
            body_size: 0.0,
            scrollable: false,
            background: Color::NONE,
            border: Color::NONE,
        }
    }
}

pub fn inspection_panel_layout(
    theme: &super::UiTheme,
    chrome: InspectionPanelChrome,
) -> InspectionPanelLayout {
    theme.inspection.layout(chrome)
}

#[cfg(test)]
#[path = "../../tests/theme/inspection.rs"]
mod tests;
