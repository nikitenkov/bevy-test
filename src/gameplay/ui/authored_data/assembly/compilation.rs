use super::super::super::hud::{
    ManagementWidgetFamilyRegistry, UiSurfaceCatalog, UiTextBindingRegistry,
    compile_management_panel_registry, compile_ui_surface_catalog,
};
use super::super::super::types::camera::{UI_CAMERA_TUNING_ASSET_PATH, UiCameraTuning};
use super::super::super::types::resource_icons::{
    RESOURCE_ICON_REGISTRY_ASSET_PATH, ResourceIconRegistry, compile_resource_icon_registry,
};
use super::super::super::types::theme::{UI_THEME_ASSET_PATH, UiTheme};
use super::super::manifest::UiAuthoredDataAssets;
use super::{UiAuthoredData, UiAuthoredDataBootstrapError};
use crate::gameplay::economy::ResourceCatalog;
use crate::gameplay::ui::types::ManagementPanelRegistry;
use crate::prelude::*;

#[derive(Clone, Copy)]
pub struct UiAuthoredDataBuildDeps<'a> {
    pub resource_catalog: &'a ResourceCatalog,
    pub management_actions: &'a ManagementActionRegistry,
    pub widget_families: &'a ManagementWidgetFamilyRegistry,
    pub text_bindings: &'a UiTextBindingRegistry,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UiAuthoredDataCompiledFoundation {
    pub resource_icons: ResourceIconRegistry,
    pub theme: UiTheme,
    pub camera_tuning: UiCameraTuning,
    pub ui_surfaces: UiSurfaceCatalog,
}

pub fn compile_ui_authored_data_foundation(
    assets: &UiAuthoredDataAssets,
    deps: UiAuthoredDataBuildDeps<'_>,
) -> Result<UiAuthoredDataCompiledFoundation, UiAuthoredDataBootstrapError> {
    let resource_icons = compile_resource_icon_registry(
        assets.resource_icons.clone(),
        RESOURCE_ICON_REGISTRY_ASSET_PATH,
        deps.resource_catalog,
    )
    .map_err(UiAuthoredDataBootstrapError::ResourceIcons)?;
    let theme = UiTheme::build(assets.theme.clone(), UI_THEME_ASSET_PATH)
        .map_err(UiAuthoredDataBootstrapError::Theme)?;
    let ui_surfaces = compile_ui_surface_catalog(
        assets.hud_chrome.clone(),
        &assets.management_panels,
        deps.management_actions,
        deps.widget_families,
        deps.text_bindings,
    )
    .map_err(UiAuthoredDataBootstrapError::UiSurfaces)?;
    let camera_tuning =
        UiCameraTuning::build(assets.camera_tuning.clone(), UI_CAMERA_TUNING_ASSET_PATH)
            .map_err(UiAuthoredDataBootstrapError::CameraTuning)?;

    Ok(UiAuthoredDataCompiledFoundation {
        resource_icons,
        theme,
        camera_tuning,
        ui_surfaces,
    })
}

pub fn compile_management_panels(
    assets: &UiAuthoredDataAssets,
    foundation: &UiAuthoredDataCompiledFoundation,
    text_bindings: &UiTextBindingRegistry,
) -> Result<ManagementPanelRegistry, UiAuthoredDataBootstrapError> {
    compile_management_panel_registry(
        assets.management_panels.clone(),
        &foundation.theme.controls,
        &foundation.ui_surfaces,
        text_bindings,
    )
    .map_err(UiAuthoredDataBootstrapError::ManagementPanels)
}

impl UiAuthoredDataCompiledFoundation {
    pub fn assemble(self, management_panels: ManagementPanelRegistry) -> UiAuthoredData {
        UiAuthoredData {
            resource_icons: self.resource_icons,
            theme: self.theme,
            camera_tuning: self.camera_tuning,
            management_panels,
            ui_surfaces: self.ui_surfaces,
        }
    }
}
