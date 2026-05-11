use crate::gameplay::ui::prelude::*;

use super::ids::UiTextBindingId;

pub const MANAGEMENT_TEXT_BUILD_STATUS: &str = "build_status";
pub const MANAGEMENT_TEXT_FIELD_SUMMARY: &str = "field_summary";
pub const MANAGEMENT_TEXT_TECH_TITLE: &str = "tech_title";
pub const MANAGEMENT_TEXT_UNLOCK_STATUS: &str = "unlock_status";
pub const MANAGEMENT_TEXT_PRIORITY_SUMMARY: &str = "priority_summary";
pub const UI_TEXT_SUMMARY: &str = "summary";
pub const UI_TEXT_SUMMARY_META: &str = "summary_meta";
pub const UI_TEXT_WARNING: &str = "warning";
pub const UI_TEXT_SEASON_CURRENT: &str = "season_current";
pub const UI_TEXT_SIMULATION_SPEED: &str = "simulation_speed";
pub const UI_TEXT_INSPECTION_TITLE: &str = "inspection_title";

#[derive(Component)]
pub struct HudTextBindingWidget;

#[derive(Component)]
pub struct InspectionTitleTextBindingWidget;

#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct UiTextBinding {
    pub id: UiTextBindingId,
    pub default_text: Option<String>,
}

impl UiTextBinding {
    #[cfg(test)]
    pub fn new(id: impl Into<UiTextBindingId>) -> Self {
        Self {
            id: id.into(),
            default_text: None,
        }
    }

    pub fn with_default(id: impl Into<UiTextBindingId>, default: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            default_text: Some(default.into()),
        }
    }
}

pub fn is_inspection_title_text_binding(id: &UiTextBindingId) -> bool {
    id.as_ref() == UI_TEXT_INSPECTION_TITLE
}
