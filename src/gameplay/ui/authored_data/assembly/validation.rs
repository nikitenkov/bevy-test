use super::super::super::types::resource_icons::RESOURCE_ICON_REGISTRY_ASSET_PATH;
use super::super::manifest::UiAuthoredDataAssets;
use super::UiAuthoredDataBootstrapError;
use super::compilation::UiAuthoredDataCompiledFoundation;
use crate::gameplay::economy::ResourceCatalog;

#[derive(Clone, Copy)]
pub struct UiAuthoredDataValidationDeps<'a> {
    pub resource_catalog: &'a ResourceCatalog,
}

pub fn validate_ui_authored_data(
    foundation: &UiAuthoredDataCompiledFoundation,
    _assets: &UiAuthoredDataAssets,
    deps: UiAuthoredDataValidationDeps<'_>,
) -> Result<(), UiAuthoredDataBootstrapError> {
    foundation
        .resource_icons
        .validate_resource_icon_assignments(
            RESOURCE_ICON_REGISTRY_ASSET_PATH,
            deps.resource_catalog,
        )
        .map_err(UiAuthoredDataBootstrapError::ResourceIcons)?;
    Ok(())
}
