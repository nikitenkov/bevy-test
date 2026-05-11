mod compilation;
mod installation;
mod validation;

use super::super::hud::{ManagementPanelRegistryLoadError, UiSurfaceCatalog};
#[cfg(test)]
use super::super::types::camera::UI_CAMERA_TUNING_ASSET_PATH;
use super::super::types::camera::{UiCameraTuning, UiCameraTuningLoadError};
use super::super::types::resource_icons::{ResourceIconRegistry, ResourceIconRegistryLoadError};
#[cfg(test)]
use super::super::types::theme::UI_THEME_ASSET_PATH;
use super::super::types::theme::{UiTheme, UiThemeLoadError};
use super::manifest::UiAuthoredDataAssets;
use crate::gameplay::catalog::GameplayCatalogBootstrapError;
use crate::gameplay::ui::types::ManagementPanelRegistry;
use crate::prelude::*;

pub use self::compilation::UiAuthoredDataBuildDeps;
pub use self::installation::{UiAuthoredDataInstalledResources, UiAuthoredDataResourceState};

use self::compilation::{compile_management_panels, compile_ui_authored_data_foundation};
use self::installation::{describe_invalid_installation_state, install_ui_authored_data_resources};
use self::validation::{UiAuthoredDataValidationDeps, validate_ui_authored_data};

#[derive(Debug, Clone, PartialEq)]
pub struct UiAuthoredData {
    pub resource_icons: ResourceIconRegistry,
    pub theme: UiTheme,
    pub camera_tuning: UiCameraTuning,
    pub management_panels: ManagementPanelRegistry,
    pub ui_surfaces: UiSurfaceCatalog,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiAuthoredDataBootstrapError {
    GameplayCatalogs(GameplayCatalogBootstrapError),
    ResourceIcons(ResourceIconRegistryLoadError),
    Theme(UiThemeLoadError),
    CameraTuning(UiCameraTuningLoadError),
    ManagementPanels(ManagementPanelRegistryLoadError),
    UiSurfaces(ManagementPanelRegistryLoadError),
    InvalidInstalledState {
        installed: UiAuthoredDataInstalledResources,
    },
}

impl fmt::Display for UiAuthoredDataBootstrapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::GameplayCatalogs(error) => {
                write!(f, "failed to bootstrap gameplay catalogs for UI: {error}")
            }
            Self::ResourceIcons(error) => {
                write!(f, "failed to load resource icon registry: {error}")
            }
            Self::Theme(error) => write!(f, "failed to load UI theme: {error}"),
            Self::CameraTuning(error) => write!(f, "failed to load UI camera tuning: {error}"),
            Self::ManagementPanels(error) => {
                write!(f, "failed to load management panel registry: {error}")
            }
            Self::UiSurfaces(error) => write!(f, "failed to load UI surface catalog: {error}"),
            Self::InvalidInstalledState { installed } => {
                write!(f, "{}", describe_invalid_installation_state(*installed))
            }
        }
    }
}

impl std::error::Error for UiAuthoredDataBootstrapError {}

impl UiAuthoredData {
    pub fn build(
        assets: UiAuthoredDataAssets,
        deps: UiAuthoredDataBuildDeps<'_>,
    ) -> Result<Self, UiAuthoredDataBootstrapError> {
        let foundation = compile_ui_authored_data_foundation(&assets, deps)?;
        validate_ui_authored_data(
            &foundation,
            &assets,
            UiAuthoredDataValidationDeps {
                resource_catalog: deps.resource_catalog,
            },
        )?;
        let management_panels =
            compile_management_panels(&assets, &foundation, deps.text_bindings)?;
        Ok(foundation.assemble(management_panels))
    }

    pub fn insert_resources(self, world: &mut World) {
        install_ui_authored_data_resources(self, world);
    }
}

pub fn build_ui_authored_data(
    assets: UiAuthoredDataAssets,
    deps: UiAuthoredDataBuildDeps<'_>,
) -> Result<UiAuthoredData, UiAuthoredDataBootstrapError> {
    UiAuthoredData::build(assets, deps)
}

#[cfg(test)]
#[path = "../tests/authored_data/assembly.rs"]
mod tests;
