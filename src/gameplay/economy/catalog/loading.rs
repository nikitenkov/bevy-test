use bevy::asset::{AssetPlugin, io::file::FileAssetReader};
use serde::Deserialize;

use crate::prelude::*;

pub const RESOURCE_CATALOG_ASSET_PATH: &str = "data/economy/resources.ron";
pub const RESOURCE_FAMILY_CATALOG_ASSET_PATH: &str = "data/economy/resource_families.ron";
pub const NODE_CATALOG_ASSET_PATH: &str = "data/economy/nodes.ron";
pub const HARVEST_ACCESS_RULE_CATALOG_ASSET_PATH: &str = "data/economy/harvest_access_rules.ron";
pub const STORAGE_ACCESS_POLICY_ASSET_PATH: &str = "data/economy/storage_access_policy.ron";
pub const RESERVATION_PURPOSE_CATALOG_ASSET_PATH: &str = "data/economy/reservation_purposes.ron";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogLoadError {
    ReadFailed {
        path: Box<str>,
        message: Box<str>,
    },
    ParseFailed {
        path: Box<str>,
        message: Box<str>,
    },
    DuplicateId {
        id: Box<str>,
    },
    ResourceIdCollision {
        id: Box<str>,
        collides_with: Box<str>,
    },
    NodeIdCollision {
        id: Box<str>,
        collides_with: Box<str>,
    },
    InvalidDefinition {
        id: Box<str>,
        reason: Box<str>,
    },
}

impl fmt::Display for CatalogLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReadFailed { path, message } => {
                write!(f, "failed to read catalog at {path}: {message}")
            }
            Self::ParseFailed { path, message } => {
                write!(f, "failed to parse catalog at {path}: {message}")
            }
            Self::DuplicateId { id } => write!(f, "duplicate id `{id}`"),
            Self::ResourceIdCollision { id, collides_with } => {
                write!(
                    f,
                    "resource id `{id}` collides with authored id `{collides_with}`"
                )
            }
            Self::NodeIdCollision { id, collides_with } => {
                write!(
                    f,
                    "resource node id `{id}` collides with authored id `{collides_with}`"
                )
            }
            Self::InvalidDefinition { id, reason } => {
                write!(f, "invalid definition for `{id}`: {reason}")
            }
        }
    }
}

impl std::error::Error for CatalogLoadError {}

pub fn load_ron_from_assets<T: for<'de> Deserialize<'de>>(
    path: &str,
) -> Result<T, CatalogLoadError> {
    let resolved_path = asset_path(path);
    let content =
        std::fs::read_to_string(&resolved_path).map_err(|error| CatalogLoadError::ReadFailed {
            path: resolved_path.display().to_string().into_boxed_str(),
            message: error.to_string().into_boxed_str(),
        })?;

    ron::from_str(&content).map_err(|error| CatalogLoadError::ParseFailed {
        path: resolved_path.display().to_string().into_boxed_str(),
        message: error.to_string().into_boxed_str(),
    })
}

pub fn asset_path(path: &str) -> std::path::PathBuf {
    FileAssetReader::get_base_path()
        .join(Path::new(&AssetPlugin::default().file_path))
        .join(path)
}
