use super::super::super::hud::UiSurfaceCatalog;
use super::super::super::types::camera::UiCameraTuning;
use super::super::super::types::resource_icons::ResourceIconRegistry;
use super::super::super::types::theme::UiTheme;
use super::{UiAuthoredData, UiAuthoredDataBootstrapError};
use crate::gameplay::ui::types::ManagementPanelRegistry;
use crate::prelude::*;

bitflags::bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub struct UiAuthoredDataInstalledResources: u8 {
        const RESOURCE_ICON_REGISTRY    = 1 << 0;
        const UI_THEME                  = 1 << 1;
        const UI_CAMERA_TUNING          = 1 << 2;
        const MANAGEMENT_PANEL_REGISTRY = 1 << 3;
        const UI_SURFACE_CATALOG        = 1 << 4;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UiAuthoredDataResourceState {
    installed: UiAuthoredDataInstalledResources,
}

impl UiAuthoredDataInstalledResources {
    fn tracked() -> [(Self, &'static str); 5] {
        [
            (Self::RESOURCE_ICON_REGISTRY, "resource_icon_registry"),
            (Self::UI_THEME, "ui_theme"),
            (Self::UI_CAMERA_TUNING, "ui_camera_tuning"),
            (Self::MANAGEMENT_PANEL_REGISTRY, "management_panel_registry"),
            (Self::UI_SURFACE_CATALOG, "ui_surface_catalog"),
        ]
    }

    fn labels(self, present: bool) -> String {
        Self::tracked()
            .into_iter()
            .filter_map(|(flag, label)| (self.contains(flag) == present).then_some(label))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

impl UiAuthoredDataResourceState {
    pub fn read(world: &World) -> Self {
        let mut installed = UiAuthoredDataInstalledResources::empty();
        if world.contains_resource::<ResourceIconRegistry>() {
            installed.insert(UiAuthoredDataInstalledResources::RESOURCE_ICON_REGISTRY);
        }
        if world.contains_resource::<UiTheme>() {
            installed.insert(UiAuthoredDataInstalledResources::UI_THEME);
        }
        if world.contains_resource::<UiCameraTuning>() {
            installed.insert(UiAuthoredDataInstalledResources::UI_CAMERA_TUNING);
        }
        if world.contains_resource::<ManagementPanelRegistry>() {
            installed.insert(UiAuthoredDataInstalledResources::MANAGEMENT_PANEL_REGISTRY);
        }
        if world.contains_resource::<UiSurfaceCatalog>() {
            installed.insert(UiAuthoredDataInstalledResources::UI_SURFACE_CATALOG);
        }
        Self { installed }
    }

    #[cfg(test)]
    pub fn from_installed_resources(installed: UiAuthoredDataInstalledResources) -> Self {
        Self { installed }
    }

    pub fn validate(self) -> Result<bool, UiAuthoredDataBootstrapError> {
        if self.installed.is_empty() {
            return Ok(false);
        }
        if self.installed == UiAuthoredDataInstalledResources::all() {
            return Ok(true);
        }

        Err(UiAuthoredDataBootstrapError::InvalidInstalledState {
            installed: self.installed,
        })
    }
}

pub fn install_ui_authored_data_resources(authored_data: UiAuthoredData, world: &mut World) {
    world.insert_resource(authored_data.resource_icons);
    world.insert_resource(authored_data.theme);
    world.insert_resource(authored_data.camera_tuning);
    world.insert_resource(authored_data.management_panels);
    world.insert_resource(authored_data.ui_surfaces);
}

pub fn describe_invalid_installation_state(installed: UiAuthoredDataInstalledResources) -> String {
    format!(
        "invalid UI authored-data installation state: present=[{}], missing=[{}]",
        installed.labels(true),
        installed.labels(false),
    )
}
