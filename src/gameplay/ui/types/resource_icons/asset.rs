use bevy::reflect::TypePath;
use serde::Deserialize;

use crate::gameplay::ui::authored_data::UiAssetReadParseError;
use crate::prelude::*;

use super::super::validation::UiAssetValidationError;

pub const RESOURCE_ICON_REGISTRY_ASSET_PATH: &str = "data/ui/resource_icons.ron";

#[derive(Asset, TypePath, Debug, Clone, PartialEq, Deserialize)]
pub struct ResourceIconRegistryAsset {
    pub placeholder: ResourceIconPlaceholderAsset,
    #[serde(default)]
    pub icons: Vec<ResourceIconDescriptorAsset>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ResourceIconPlaceholderAsset {
    pub image_path: String,
    pub profile: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ResourceIconDescriptorAsset {
    pub id: String,
    pub image_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourceIconRegistryLoadError {
    ReadParse(UiAssetReadParseError),
    Validation { path: Box<str>, message: Box<str> },
}

impl UiAssetValidationError for ResourceIconRegistryLoadError {
    fn validation(path: &str, message: Box<str>) -> Self {
        Self::Validation {
            path: path.into(),
            message,
        }
    }
}

impl fmt::Display for ResourceIconRegistryLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReadParse(error) => write!(f, "{error}"),
            Self::Validation { path, message } => {
                write!(f, "invalid resource icon registry at {path}: {message}")
            }
        }
    }
}

impl std::error::Error for ResourceIconRegistryLoadError {}
