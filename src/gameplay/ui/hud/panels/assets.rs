use bevy::reflect::TypePath;
use ron::value::RawValue;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::gameplay::ui::prelude::{
    HudShellSlotAsset, HudShellSlotCatalog, HudShellSlotId, ManagementPanelWidgetDescriptor,
    ManagementWidgetFamilyId, UiSurfaceId,
};
use crate::prelude::*;

use super::errors::ManagementPanelRegistryLoadError;

pub const MANAGEMENT_PANEL_ASSET_PATH: &str = "data/ui/management_panels.ron";
pub const HUD_CHROME_ASSET_PATH: &str = "data/ui/hud_shell.ron";
pub const HUD_SURFACE_SUMMARY_PANEL: &str = "summary_panel";
pub const HUD_SURFACE_SEASON_PANEL: &str = "season_panel";
pub const HUD_SURFACE_TIME_PANEL: &str = "time_panel";
pub const HUD_SURFACE_SUMMARY_FOOTER_PANEL: &str = "summary_footer_panel";
pub const HUD_SURFACE_MANAGEMENT_LAUNCHER: &str = "management_launcher";
pub const HUD_SURFACE_INSPECTION_PANEL: &str = "inspection_panel";

fn default_management_widget_payload() -> Box<RawValue> {
    RawValue::from_boxed_ron("()".into())
        .expect("static empty management widget payload should be valid RON")
}

#[derive(Asset, TypePath, Debug, Clone, PartialEq, Deserialize)]
pub struct ManagementPanelRegistryAsset {
    #[serde(default)]
    pub surfaces: Vec<UiSurfaceAsset>,
    pub panels: Vec<ManagementPanelAsset>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ManagementPanelAsset {
    pub id: String,
    pub title: String,
    pub launcher_label: String,
    pub hotkey: String,
    pub surface_id: String,
    #[serde(default)]
    pub header: ManagementPanelHeaderAsset,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ManagementPanelHeaderAsset {
    pub title_binding: Option<String>,
}

#[derive(Asset, TypePath, Debug, Clone, PartialEq, Deserialize)]
pub struct HudChromeRegistryAsset {
    pub shell_slots: Vec<HudShellSlotAsset>,
    pub surfaces: Vec<UiSurfaceAsset>,
}

#[derive(Resource, Debug, Clone, PartialEq)]
pub struct UiSurfaceCatalog {
    surface_order: Vec<UiSurfaceId>,
    surfaces: HashMap<UiSurfaceId, UiSurfaceDefinition>,
    hud_shell_slots: HudShellSlotCatalog,
}

impl UiSurfaceCatalog {
    pub fn new(surfaces: Vec<UiSurfaceDefinition>, hud_shell_slots: HudShellSlotCatalog) -> Self {
        let surface_order = surfaces
            .iter()
            .map(|surface| surface.surface_id.clone())
            .collect();
        let surfaces = surfaces
            .into_iter()
            .map(|surface| (surface.surface_id.clone(), surface))
            .collect();
        Self {
            surface_order,
            surfaces,
            hud_shell_slots,
        }
    }

    #[cfg(test)]
    pub fn surfaces(&self) -> Vec<&UiSurfaceDefinition> {
        self.surface_order
            .iter()
            .filter_map(|surface_id| self.surfaces.get(surface_id))
            .collect()
    }

    pub fn surface(&self, surface_id: impl AsRef<str>) -> Option<&UiSurfaceDefinition> {
        self.surfaces.get(surface_id.as_ref())
    }

    pub fn widgets(
        &self,
        surface_id: impl AsRef<str>,
    ) -> Option<&[ManagementPanelWidgetDescriptor]> {
        self.surface(surface_id).map(UiSurfaceDefinition::widgets)
    }

    pub fn overlay_height(&self, surface_id: impl AsRef<str>) -> Option<f32> {
        self.surface(surface_id)
            .and_then(UiSurfaceDefinition::overlay_height)
    }

    pub fn hud_shell_surface_id(&self, slot: HudShellSlotId) -> Option<&UiSurfaceId> {
        self.hud_shell_slots.surface_id(slot)
    }

    pub fn hud_shell_widgets(
        &self,
        slot: HudShellSlotId,
    ) -> Option<&[ManagementPanelWidgetDescriptor]> {
        self.hud_shell_surface_id(slot)
            .and_then(|surface_id| self.widgets(surface_id))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UiSurfaceDefinition {
    pub surface_id: UiSurfaceId,
    pub overlay_height: Option<f32>,
    pub widgets: Vec<ManagementPanelWidgetDescriptor>,
}

impl UiSurfaceDefinition {
    pub fn widgets(&self) -> &[ManagementPanelWidgetDescriptor] {
        &self.widgets
    }

    pub fn overlay_height(&self) -> Option<f32> {
        self.overlay_height
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiSurfaceAsset {
    pub surface_id: String,
    #[serde(default)]
    pub overlay_height: Option<f32>,
    #[serde(default)]
    pub widgets: Vec<ManagementWidgetAsset>,
}

impl UiSurfaceAsset {
    pub fn surface_id(&self) -> UiSurfaceId {
        self.surface_id.as_str().into()
    }

    pub fn invalid_config(
        &self,
        asset_path: &str,
        message: impl Into<Box<str>>,
    ) -> ManagementPanelRegistryLoadError {
        ManagementPanelRegistryLoadError::InvalidSurfaceConfig {
            asset_path: asset_path.into(),
            surface_id: self.surface_id.clone().into_boxed_str(),
            message: message.into(),
        }
    }
}

/// Open authored widget schema shared by management overlays and static HUD
/// chrome. Family identity is explicit, and family-specific data is carried in
/// payload so new families do not require editing a central authored enum.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManagementWidgetAsset {
    pub widget_id: String,
    pub family_id: String,
    #[serde(default = "default_management_widget_payload")]
    pub payload: Box<RawValue>,
}

impl ManagementWidgetAsset {
    pub fn widget_id(&self) -> &str {
        &self.widget_id
    }

    pub fn family_id(&self) -> ManagementWidgetFamilyId {
        self.family_id.as_str().into()
    }

    pub fn invalid_config(
        &self,
        asset_path: &str,
        surface_id: &str,
        message: impl Into<Box<str>>,
    ) -> ManagementPanelRegistryLoadError {
        ManagementPanelRegistryLoadError::InvalidWidgetConfig {
            asset_path: asset_path.into(),
            surface_id: surface_id.into(),
            family: self.family_id.clone().into_boxed_str(),
            widget: self.widget_id.clone().into_boxed_str(),
            message: message.into(),
        }
    }

    pub fn decode_payload<T>(
        &self,
        asset_path: &str,
        surface_id: &str,
    ) -> Result<T, ManagementPanelRegistryLoadError>
    where
        T: DeserializeOwned,
    {
        self.payload.as_ref().into_rust().map_err(|error| {
            self.invalid_config(asset_path, surface_id, format!("invalid payload: {error}"))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::ui::prelude::{
        MANAGEMENT_WIDGET_FAMILY_ACTION_CATALOG, MANAGEMENT_WIDGET_FAMILY_ADJUSTMENT_ROWS,
        MANAGEMENT_WIDGET_FAMILY_CONTAINER, MANAGEMENT_WIDGET_FAMILY_INSPECTION_DOCUMENT,
        MANAGEMENT_WIDGET_FAMILY_MANAGEMENT_LAUNCHER_BUTTONS,
        MANAGEMENT_WIDGET_FAMILY_RESOURCE_CHIPS, MANAGEMENT_WIDGET_FAMILY_SEASON_ICON,
        MANAGEMENT_WIDGET_FAMILY_SEASON_PROGRESS, MANAGEMENT_WIDGET_FAMILY_TEXT,
        MANAGEMENT_WIDGET_FAMILY_TIME_CONTROLS, MANAGEMENT_WIDGET_FAMILY_WARNING_BANNER,
    };

    #[test]
    fn management_widget_asset_deserializes_supported_families() {
        let ron_str = r#"
        [
            (
                widget_id: "build_status_text",
                family_id: "text",
                payload: (
                    binding: "build_status",
                    default_text: Some("Waiting"),
                    font_size: 14.5,
                    tone: primary,
                ),
            ),
            (
                widget_id: "warning_banner",
                family_id: "warning_banner",
                payload: (
                    binding: "warning",
                    default_text: Some("No urgent warnings."),
                ),
            ),
            (
                widget_id: "build_catalog",
                family_id: "action_catalog",
                payload: (
                    action_kind_id: "build",
                    actions: ["hut"],
                ),
            ),
            (
                widget_id: "priority_adjustments",
                family_id: "adjustment_rows",
                payload: (
                    group: Priorities,
                ),
            ),
            (
                widget_id: "season_icon",
                family_id: "season_icon",
            ),
            (
                widget_id: "season_progress",
                family_id: "season_progress",
            ),
            (
                widget_id: "time_controls",
                family_id: "time_controls",
            ),
            (
                widget_id: "management_launcher_buttons",
                family_id: "management_launcher_buttons",
            ),
            (
                widget_id: "build_column",
                family_id: "container",
                payload: (
                    layout: (
                        row_gap: 8.0,
                    ),
                    children: [
                        (
                            widget_id: "nested_status",
                            family_id: "text",
                            payload: (
                                binding: "build_status",
                            ),
                        ),
                    ],
                ),
            ),
            (
                widget_id: "stock_summary",
                family_id: "resource_chips",
                payload: (
                    kind: stock_summary,
                ),
            ),
            (
                widget_id: "inspection_document",
                family_id: "inspection_document",
            ),
        ]
        "#;

        let widgets: Vec<ManagementWidgetAsset> =
            ron::from_str(ron_str).expect("supported management widget schema should deserialize");

        assert_eq!(widgets.len(), 11);
        assert_eq!(
            widgets[0].family_id(),
            ManagementWidgetFamilyId::from(MANAGEMENT_WIDGET_FAMILY_TEXT)
        );
        assert_eq!(
            widgets[1].family_id(),
            ManagementWidgetFamilyId::from(MANAGEMENT_WIDGET_FAMILY_WARNING_BANNER)
        );
        assert_eq!(
            widgets[2].family_id(),
            ManagementWidgetFamilyId::from(MANAGEMENT_WIDGET_FAMILY_ACTION_CATALOG)
        );
        assert_eq!(
            widgets[3].family_id(),
            ManagementWidgetFamilyId::from(MANAGEMENT_WIDGET_FAMILY_ADJUSTMENT_ROWS)
        );
        assert_eq!(
            widgets[4].family_id(),
            ManagementWidgetFamilyId::from(MANAGEMENT_WIDGET_FAMILY_SEASON_ICON)
        );
        assert_eq!(
            widgets[5].family_id(),
            ManagementWidgetFamilyId::from(MANAGEMENT_WIDGET_FAMILY_SEASON_PROGRESS)
        );
        assert_eq!(
            widgets[6].family_id(),
            ManagementWidgetFamilyId::from(MANAGEMENT_WIDGET_FAMILY_TIME_CONTROLS)
        );
        assert_eq!(
            widgets[7].family_id(),
            ManagementWidgetFamilyId::from(MANAGEMENT_WIDGET_FAMILY_MANAGEMENT_LAUNCHER_BUTTONS)
        );
        assert_eq!(
            widgets[8].family_id(),
            ManagementWidgetFamilyId::from(MANAGEMENT_WIDGET_FAMILY_CONTAINER)
        );
        assert_eq!(
            widgets[9].family_id(),
            ManagementWidgetFamilyId::from(MANAGEMENT_WIDGET_FAMILY_RESOURCE_CHIPS)
        );
        assert_eq!(
            widgets[10].family_id(),
            ManagementWidgetFamilyId::from(MANAGEMENT_WIDGET_FAMILY_INSPECTION_DOCUMENT)
        );
    }

    #[test]
    fn ui_surface_asset_deserializes_surface_entries() {
        let surface: UiSurfaceAsset = ron::from_str(
            r#"
            (
                surface_id: "summary_panel",
                widgets: [
                    (
                        widget_id: "summary_text",
                        family_id: "text",
                        payload: (
                            binding: "summary",
                        ),
                    ),
                ],
            )
            "#,
        )
        .expect("supported ui surface schema should deserialize");

        assert_eq!(
            surface.surface_id(),
            UiSurfaceId::from(HUD_SURFACE_SUMMARY_PANEL)
        );
        assert_eq!(surface.widgets.len(), 1);
        assert_eq!(surface.overlay_height, None);
    }
}
