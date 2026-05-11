#![allow(clippy::wildcard_imports)]
#![allow(unused_imports)]

// Internal UI family modules share the same gameplay-facing vocabulary. Keep it
// feature-local so `ui.rs` can prefer namespace imports without starving leaf modules.
pub use bevy::ecs::relationship::RelatedSpawnerCommands;
pub use bevy::picking::pointer::{PointerId, PointerInteraction};

pub use super::authored_data::UiAssetReadParseError;
pub use super::geometry::{UiChromeGeometry, UiEdgeScrollMargin, UiPlayViewportGeometry};
pub use super::types::theme::UiTimeControlDefinition;
pub use super::types::theme::{UiControlsTheme, UiTheme};
pub use super::types::{
    ActionCardButtonText, BuildPlacementState, BuildPreviewHoverState,
    DEFAULT_BOOTSTRAP_VIEWPORT_HEIGHT, DEFAULT_BOOTSTRAP_VIEWPORT_WIDTH,
    FieldDesignationPreviewState, FieldDesignationState, HudBounds, HudShellSlotAsset,
    HudShellSlotCatalog, HudShellSlotId, HudTextBindingWidget, InspectionPanelRoot,
    InspectionTitleTextBindingWidget, MANAGEMENT_TEXT_BUILD_STATUS,
    MANAGEMENT_TEXT_PRIORITY_SUMMARY, MANAGEMENT_TEXT_TECH_TITLE, MANAGEMENT_TEXT_UNLOCK_STATUS,
    MANAGEMENT_WIDGET_FAMILY_ACTION_CATALOG, MANAGEMENT_WIDGET_FAMILY_ADJUSTMENT_ROWS,
    MANAGEMENT_WIDGET_FAMILY_CONTAINER, MANAGEMENT_WIDGET_FAMILY_INSPECTION_DOCUMENT,
    MANAGEMENT_WIDGET_FAMILY_MANAGEMENT_LAUNCHER_BUTTONS, MANAGEMENT_WIDGET_FAMILY_RESOURCE_CHIPS,
    MANAGEMENT_WIDGET_FAMILY_SEASON_ICON, MANAGEMENT_WIDGET_FAMILY_SEASON_PROGRESS,
    MANAGEMENT_WIDGET_FAMILY_TARGET_SUMMARY_DOCUMENT, MANAGEMENT_WIDGET_FAMILY_TEXT,
    MANAGEMENT_WIDGET_FAMILY_TIME_CONTROLS, MANAGEMENT_WIDGET_FAMILY_WARNING_BANNER,
    ManagementActionButton, ManagementActionCatalogWidgetDescriptor, ManagementActionDescriptor,
    ManagementActionId, ManagementActionRegistry, ManagementAdjustmentButton,
    ManagementAdjustmentDescriptor, ManagementAdjustmentGroup, ManagementAdjustmentId,
    ManagementAdjustmentRegistry, ManagementAdjustmentRowsWidgetDescriptor,
    ManagementAdjustmentTarget, ManagementAdjustmentValueText, ManagementContainerAlignItems,
    ManagementContainerDirection, ManagementContainerJustifyContent, ManagementContainerLayout,
    ManagementContainerOverflow, ManagementContainerWidgetDescriptor, ManagementContainerWidth,
    ManagementInspectionDocumentWidgetDescriptor, ManagementLauncherButton,
    ManagementLauncherButtonsWidgetDescriptor, ManagementLauncherRoot,
    ManagementOverlayCloseButton, ManagementOverlayHost, ManagementOverlayRoot,
    ManagementPanelDefinition, ManagementPanelId, ManagementPanelRegistry, ManagementPanelState,
    ManagementPanelWidgetDescriptor, ManagementPanelWidgetPayload,
    ManagementPanelWidgetPayloadData, ManagementResourceChipCollectionKind,
    ManagementResourceChipsWidgetDescriptor, ManagementSeasonIconWidgetDescriptor,
    ManagementSeasonProgressWidgetDescriptor, ManagementTargetSummaryDocumentWidgetDescriptor,
    ManagementTextWidgetDescriptor, ManagementTimeControlsWidgetDescriptor,
    ManagementWarningBannerWidgetDescriptor, ManagementWidgetFamilyId, ManagementWidgetId,
    RtsCameraController, STARTUP_CAMERA_OVERRIDE_ENV, ScrollableHudColumn, SeasonProgressFill,
    SeasonProgressTrack, StartupCameraOverride, TimeControlButton, UI_ACTION_TOGGLE_PAUSE_RESUME,
    UI_TEXT_INSPECTION_TITLE, UI_TEXT_SEASON_CURRENT, UI_TEXT_SIMULATION_SPEED, UI_TEXT_SUMMARY,
    UI_TEXT_SUMMARY_META, UI_TEXT_WARNING, UiActionTrigger, UiCameraMarker, UiCommand,
    UiInputCapture, UiLocalCommand, UiRoot, UiState, UiSurfaceId, UiTextBinding, UiTextBindingId,
    UiTimeControlPresetId, WarningBanner, WidgetTextTone, WorldCamera, WorldLight,
    build_placement_active, build_placement_inactive, clear_ui_input_capture,
    field_designation_active, field_designation_inactive, inspection_panel_chrome,
    is_inspection_title_text_binding, parse_ui_hotkey,
};
pub use crate::gameplay::presentation::runtime::WorldSelectionPickTarget;
pub use crate::gameplay::presentation::support::u32_to_f32;
pub use crate::prelude::*;
