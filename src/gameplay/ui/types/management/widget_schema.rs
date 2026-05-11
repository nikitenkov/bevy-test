use std::any::Any;
use std::fmt::{self, Debug};

use crate::gameplay::ui::prelude::*;
use serde::Deserialize;

use super::ids::{
    ManagementPanelId, ManagementWidgetFamilyId, ManagementWidgetId, UiSurfaceId, UiTextBindingId,
};

pub use crate::gameplay::management_actions::{
    ManagementActionDescriptor, ManagementActionId, ManagementActionRegistry,
    ManagementAdjustmentDescriptor, ManagementAdjustmentGroup, ManagementAdjustmentId,
    ManagementAdjustmentRegistry, ManagementAdjustmentTarget,
};

pub const MANAGEMENT_WIDGET_FAMILY_TEXT: &str = "text";
pub const MANAGEMENT_WIDGET_FAMILY_WARNING_BANNER: &str = "warning_banner";
pub const MANAGEMENT_WIDGET_FAMILY_ACTION_CATALOG: &str = "action_catalog";
pub const MANAGEMENT_WIDGET_FAMILY_ADJUSTMENT_ROWS: &str = "adjustment_rows";
pub const MANAGEMENT_WIDGET_FAMILY_SEASON_PROGRESS: &str = "season_progress";
pub const MANAGEMENT_WIDGET_FAMILY_SEASON_ICON: &str = "season_icon";
pub const MANAGEMENT_WIDGET_FAMILY_TIME_CONTROLS: &str = "time_controls";
pub const MANAGEMENT_WIDGET_FAMILY_MANAGEMENT_LAUNCHER_BUTTONS: &str =
    "management_launcher_buttons";
pub const MANAGEMENT_WIDGET_FAMILY_CONTAINER: &str = "container";
pub const MANAGEMENT_WIDGET_FAMILY_RESOURCE_CHIPS: &str = "resource_chips";
pub const MANAGEMENT_WIDGET_FAMILY_INSPECTION_DOCUMENT: &str = "inspection_document";
pub const MANAGEMENT_WIDGET_FAMILY_TARGET_SUMMARY_DOCUMENT: &str = "target_summary_document";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetTextTone {
    Primary,
    Accent,
    #[default]
    Muted,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ManagementPanelDefinition {
    pub id: ManagementPanelId,
    pub title: String,
    pub launcher_label: String,
    pub header: ManagementPanelHeaderDefinition,
    pub hotkey: KeyCode,
    pub hotkey_hint: String,
    pub surface_id: UiSurfaceId,
}

impl ManagementPanelDefinition {
    pub fn overlay_title(&self) -> String {
        format!("{}  [{} / Esc]", self.title, self.hotkey_hint)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ManagementPanelHeaderDefinition {
    pub title_binding: Option<UiTextBindingId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ManagementTextWidgetDescriptor {
    pub binding: UiTextBindingId,
    pub default_text: String,
    pub font_size: f32,
    pub tone: WidgetTextTone,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagementWarningBannerWidgetDescriptor {
    pub binding: UiTextBindingId,
    pub default_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagementActionCatalogWidgetDescriptor {
    pub action_kind_id: String,
    pub actions: Vec<ManagementActionDescriptor>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagementAdjustmentRowsWidgetDescriptor {
    pub group: ManagementAdjustmentGroup,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagementSeasonProgressWidgetDescriptor;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagementSeasonIconWidgetDescriptor;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagementTimeControlsWidgetDescriptor;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagementLauncherButtonsWidgetDescriptor;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManagementResourceChipCollectionKind {
    StockSummary,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagementResourceChipsWidgetDescriptor {
    pub kind: ManagementResourceChipCollectionKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagementInspectionDocumentWidgetDescriptor;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagementTargetSummaryDocumentWidgetDescriptor;

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct ManagementContainerLayout {
    #[serde(default)]
    pub width: ManagementContainerWidth,
    #[serde(default)]
    pub direction: ManagementContainerDirection,
    #[serde(default)]
    pub padding: [f32; 4],
    #[serde(default)]
    pub row_gap: f32,
    #[serde(default)]
    pub column_gap: f32,
    #[serde(default)]
    pub justify_content: ManagementContainerJustifyContent,
    #[serde(default)]
    pub align_items: ManagementContainerAlignItems,
    #[serde(default)]
    pub flex_grow: f32,
    #[serde(default)]
    pub min_width: Option<f32>,
    #[serde(default)]
    pub overflow: ManagementContainerOverflow,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManagementContainerWidth {
    #[default]
    Fill,
    Auto,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManagementContainerDirection {
    Row,
    #[default]
    Column,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManagementContainerJustifyContent {
    #[default]
    FlexStart,
    Center,
    SpaceBetween,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManagementContainerAlignItems {
    FlexStart,
    Center,
    #[default]
    Stretch,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManagementContainerOverflow {
    #[default]
    Visible,
    Clip,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ManagementContainerWidgetDescriptor {
    pub layout: ManagementContainerLayout,
    pub children: Vec<ManagementPanelWidgetDescriptor>,
}

pub trait ManagementPanelWidgetPayloadData:
    Debug + Clone + PartialEq + Send + Sync + 'static
{
    fn action_catalog(&self) -> Option<&ManagementActionCatalogWidgetDescriptor> {
        None
    }

    fn children(&self) -> &[ManagementPanelWidgetDescriptor] {
        &[]
    }
}

pub trait ManagementPanelWidgetPayload: Send + Sync {
    fn as_any(&self) -> &dyn Any;
    fn clone_box(&self) -> Box<dyn ManagementPanelWidgetPayload>;
    fn eq_payload(&self, other: &dyn ManagementPanelWidgetPayload) -> bool;
    fn fmt_payload(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result;
    fn action_catalog(&self) -> Option<&ManagementActionCatalogWidgetDescriptor>;
    fn children(&self) -> &[ManagementPanelWidgetDescriptor];
}

impl<T> ManagementPanelWidgetPayload for T
where
    T: ManagementPanelWidgetPayloadData,
{
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn clone_box(&self) -> Box<dyn ManagementPanelWidgetPayload> {
        Box::new(self.clone())
    }

    fn eq_payload(&self, other: &dyn ManagementPanelWidgetPayload) -> bool {
        other.as_any().downcast_ref::<T>() == Some(self)
    }

    fn fmt_payload(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Debug::fmt(self, f)
    }

    fn action_catalog(&self) -> Option<&ManagementActionCatalogWidgetDescriptor> {
        ManagementPanelWidgetPayloadData::action_catalog(self)
    }

    fn children(&self) -> &[ManagementPanelWidgetDescriptor] {
        ManagementPanelWidgetPayloadData::children(self)
    }
}

impl Clone for Box<dyn ManagementPanelWidgetPayload> {
    fn clone(&self) -> Self {
        self.clone_box()
    }
}

impl PartialEq for Box<dyn ManagementPanelWidgetPayload> {
    fn eq(&self, other: &Self) -> bool {
        self.eq_payload(other.as_ref())
    }
}

impl Debug for Box<dyn ManagementPanelWidgetPayload> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.fmt_payload(f)
    }
}

impl ManagementPanelWidgetPayloadData for ManagementTextWidgetDescriptor {}

impl ManagementPanelWidgetPayloadData for ManagementWarningBannerWidgetDescriptor {}

impl ManagementPanelWidgetPayloadData for ManagementActionCatalogWidgetDescriptor {
    fn action_catalog(&self) -> Option<&ManagementActionCatalogWidgetDescriptor> {
        Some(self)
    }
}

impl ManagementPanelWidgetPayloadData for ManagementAdjustmentRowsWidgetDescriptor {}

impl ManagementPanelWidgetPayloadData for ManagementSeasonProgressWidgetDescriptor {}

impl ManagementPanelWidgetPayloadData for ManagementSeasonIconWidgetDescriptor {}

impl ManagementPanelWidgetPayloadData for ManagementTimeControlsWidgetDescriptor {}

impl ManagementPanelWidgetPayloadData for ManagementLauncherButtonsWidgetDescriptor {}

impl ManagementPanelWidgetPayloadData for ManagementResourceChipsWidgetDescriptor {}

impl ManagementPanelWidgetPayloadData for ManagementInspectionDocumentWidgetDescriptor {}

impl ManagementPanelWidgetPayloadData for ManagementTargetSummaryDocumentWidgetDescriptor {}

impl ManagementPanelWidgetPayloadData for ManagementContainerWidgetDescriptor {
    fn children(&self) -> &[ManagementPanelWidgetDescriptor] {
        &self.children
    }
}

#[derive(Debug, Clone)]
pub struct ManagementPanelWidgetDescriptor {
    pub family_id: ManagementWidgetFamilyId,
    pub widget_id: ManagementWidgetId,
    payload: Box<dyn ManagementPanelWidgetPayload>,
}

impl ManagementPanelWidgetDescriptor {
    pub fn new<T>(
        family_id: ManagementWidgetFamilyId,
        widget_id: ManagementWidgetId,
        payload: T,
    ) -> Self
    where
        T: ManagementPanelWidgetPayloadData,
    {
        Self {
            family_id,
            widget_id,
            payload: Box::new(payload),
        }
    }

    pub fn action_catalog(&self) -> Option<&ManagementActionCatalogWidgetDescriptor> {
        self.payload.action_catalog()
    }

    pub fn children(&self) -> &[ManagementPanelWidgetDescriptor] {
        self.payload.children()
    }

    pub fn payload<T>(&self) -> Option<&T>
    where
        T: 'static,
    {
        self.payload.as_any().downcast_ref::<T>()
    }
}

impl PartialEq for ManagementPanelWidgetDescriptor {
    fn eq(&self, other: &Self) -> bool {
        self.family_id == other.family_id
            && self.widget_id == other.widget_id
            && PartialEq::eq(&self.payload, &other.payload)
    }
}
