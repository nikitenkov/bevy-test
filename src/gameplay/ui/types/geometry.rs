#[cfg(test)]
use super::super::geometry::UiGeometry;
use super::super::inspection::InspectionPanelChrome;
use super::super::prelude::*;
#[cfg(test)]
use super::camera::UiCameraTuning;
#[cfg(test)]
use super::management::{ManagementPanelRegistry, ManagementPanelState};
#[cfg(test)]
use super::theme::UiTheme;

pub const DEFAULT_BOOTSTRAP_VIEWPORT_WIDTH: f32 = 1280.0;
pub const DEFAULT_BOOTSTRAP_VIEWPORT_HEIGHT: f32 = 720.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HudBounds {
    pub min: Vec2,
    pub max: Vec2,
}

impl HudBounds {
    pub const fn new(min: Vec2, max: Vec2) -> Self {
        Self { min, max }
    }

    pub fn size(self) -> Vec2 {
        self.max - self.min
    }

    #[cfg(test)]
    pub fn center(self) -> Vec2 {
        self.min + self.size() * 0.5
    }

    #[cfg(test)]
    pub fn point(self, fractions: Vec2) -> Vec2 {
        self.min + self.size() * fractions.clamp(Vec2::ZERO, Vec2::ONE)
    }

    pub fn contains(self, point: Vec2) -> bool {
        point.x >= self.min.x
            && point.x <= self.max.x
            && point.y >= self.min.y
            && point.y <= self.max.y
    }
}

pub const fn inspection_panel_chrome(selected_entity: Option<Entity>) -> InspectionPanelChrome {
    if selected_entity.is_some() {
        InspectionPanelChrome::Selected
    } else {
        InspectionPanelChrome::Idle
    }
}

#[cfg(test)]
pub fn test_geometry(
    theme: &UiTheme,
    camera_tuning: &UiCameraTuning,
    window_size: Vec2,
    chrome: Option<InspectionPanelChrome>,
    panel_state: Option<&ManagementPanelState>,
    panels: Option<&ManagementPanelRegistry>,
) -> UiGeometry {
    let ui_surfaces =
        panels.map(|_| crate::gameplay::ui::authored_data::test_ui_authored_data().ui_surfaces);
    UiGeometry::from_window_size(
        window_size,
        chrome.unwrap_or(InspectionPanelChrome::Idle),
        panel_state,
        panels,
        ui_surfaces.as_ref(),
        theme,
        camera_tuning,
    )
}
