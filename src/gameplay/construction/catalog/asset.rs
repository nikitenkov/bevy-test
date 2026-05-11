use bevy::asset::io::Reader;
use bevy::asset::{
    Asset, AssetLoadError, AssetLoader, AssetServer, Handle, LoadContext, LoadState,
};
use bevy::reflect::TypePath;
use ron::value::Value;
use serde::{Deserialize, Deserializer};

use crate::gameplay::content_id::ContentId;

pub const CONSTRUCTION_CATALOG_ASSET_PATH: &str = "data/construction/buildings.ron";
pub const OPENING_SHELTER_LANDMARK_ROLE: &str = "opening_shelter_landmark";
pub const OPENING_WORKSTATION_LANDMARK_ROLE: &str = "opening_workstation_landmark";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TypePath)]
pub struct WorkstationRouteIdTag;

pub type WorkstationRouteId = ContentId<WorkstationRouteIdTag>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TypePath)]
pub struct BuildingLandmarkRoleIdTag;

pub type BuildingLandmarkRoleId = ContentId<BuildingLandmarkRoleIdTag>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TypePath)]
pub struct BuildingPlaceholderFamilyIdTag;

pub type BuildingPlaceholderFamilyId = ContentId<BuildingPlaceholderFamilyIdTag>;

#[derive(Asset, Debug, Clone, Deserialize, TypePath)]
pub struct ConstructionCatalogAsset {
    buildings: Vec<AuthoredConstructionDefinitionAsset>,
}

impl ConstructionCatalogAsset {
    pub fn into_buildings(self) -> Vec<AuthoredConstructionDefinitionAsset> {
        self.buildings
    }

    #[cfg(test)]
    pub fn buildings(&self) -> &[AuthoredConstructionDefinitionAsset] {
        &self.buildings
    }

    #[cfg(test)]
    pub fn buildings_mut(&mut self) -> &mut Vec<AuthoredConstructionDefinitionAsset> {
        &mut self.buildings
    }
}

#[derive(TypePath)]
pub struct ConstructionCatalogAssetLoader {
    extensions: &'static [&'static str],
}

impl ConstructionCatalogAssetLoader {
    pub const fn new(extensions: &'static [&'static str]) -> Self {
        Self { extensions }
    }
}

impl AssetLoader for ConstructionCatalogAssetLoader {
    type Asset = ConstructionCatalogAsset;
    type Settings = ();
    type Error = ConstructionCatalogLoadError;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &Self::Settings,
        load_context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await.map_err(|error| {
            ConstructionCatalogLoadError::ReadFailed {
                path: load_context.path().to_string().into_boxed_str(),
                message: error.to_string().into_boxed_str(),
            }
        })?;
        parse_construction_catalog_asset_bytes(&bytes, &load_context.path().to_string())
    }

    fn extensions(&self) -> &[&str] {
        self.extensions
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct AuthoredConstructionDefinitionAsset {
    pub id: String,
    pub label: String,
    pub compact_label: String,
    pub footprint: AuthoredFootprintAsset,
    pub visual_scale: AuthoredVisualScaleAsset,
    pub max_health: u16,
    pub construction: AuthoredConstructionRuntimeAsset,
    pub unlock: Option<String>,
    #[serde(default)]
    pub semantics: AuthoredBuildingSemanticsAsset,
    #[serde(default)]
    pub capabilities: Vec<AuthoredBuildingCapabilityAsset>,
    pub material_costs: Vec<AuthoredMaterialCostAsset>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct AuthoredBuildingSemanticsAsset {
    #[serde(default)]
    pub landmark_roles: Vec<BuildingLandmarkRoleId>,
    #[serde(default)]
    pub placeholder_family: Option<BuildingPlaceholderFamilyId>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AuthoredMaterialCostAsset {
    pub resource: String,
    pub amount: u32,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct AuthoredFootprintAsset {
    pub x: u32,
    pub y: u32,
}

impl From<AuthoredFootprintAsset> for bevy::math::UVec2 {
    fn from(asset: AuthoredFootprintAsset) -> Self {
        Self::new(asset.x, asset.y)
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct AuthoredVisualScaleAsset {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl From<AuthoredVisualScaleAsset> for bevy::math::Vec3 {
    fn from(asset: AuthoredVisualScaleAsset) -> Self {
        Self::new(asset.x, asset.y, asset.z)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct AuthoredConstructionRuntimeAsset {
    pub required_work: u16,
    pub active_builder_limit: u8,
    pub work_fixed_steps_per_unit: u16,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AuthoredPublicStorageCapabilityAsset {
    pub capacity: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AuthoredWorkstationStationStockTargetAsset {
    pub resource: String,
    pub amount: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AuthoredWorkstationCapabilityAsset {
    pub worker_slots: u8,
    #[serde(default, deserialize_with = "deserialize_optional_scalar")]
    pub workbench_slots: Option<u8>,
    pub input_buffer_capacity: u32,
    pub output_buffer_capacity: u32,
    #[serde(default)]
    pub allowed_routes: Vec<WorkstationRouteId>,
    #[serde(default)]
    pub station_stock_targets: Vec<AuthoredWorkstationStationStockTargetAsset>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AuthoredBuildingCapabilityAsset {
    pub id: String,
    #[serde(default, deserialize_with = "deserialize_authored_capability_payload")]
    pub payload: Option<Value>,
}

fn deserialize_authored_capability_payload<'de, D>(
    deserializer: D,
) -> Result<Option<Value>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(match Value::deserialize(deserializer)? {
        Value::Option(None) => None,
        Value::Option(Some(value)) => Some(*value),
        value => Some(value),
    })
}

fn deserialize_optional_scalar<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OptionalOrValue<T> {
        Optional(Option<T>),
        Value(T),
    }

    Ok(match OptionalOrValue::deserialize(deserializer)? {
        OptionalOrValue::Optional(value) => value,
        OptionalOrValue::Value(value) => Some(value),
    })
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConstructionCatalogLoadError {
    #[error("failed to read construction catalog at {path}: {message}")]
    ReadFailed { path: Box<str>, message: Box<str> },
    #[error("failed to parse construction catalog at {path}: {message}")]
    ParseFailed { path: Box<str>, message: Box<str> },
    #[error("duplicate building id `{id}`")]
    DuplicateId { id: Box<str> },
    #[error("invalid authored construction definition for `{id}`: {reason}")]
    InvalidDefinition { id: Box<str>, reason: Box<str> },
}

fn parse_construction_catalog_asset_bytes(
    bytes: &[u8],
    path: &str,
) -> Result<ConstructionCatalogAsset, ConstructionCatalogLoadError> {
    crate::gameplay::construction::assets::parse_authored_asset_bytes(bytes).map_err(|error| {
        ConstructionCatalogLoadError::ParseFailed {
            path: path.to_string().into_boxed_str(),
            message: error.to_string().into_boxed_str(),
        }
    })
}

pub fn load_construction_catalog_asset_from_assets()
-> Result<ConstructionCatalogAsset, ConstructionCatalogLoadError> {
    let resolved_path =
        crate::gameplay::construction::assets::authored_asset_path(CONSTRUCTION_CATALOG_ASSET_PATH);
    let bytes = std::fs::read(&resolved_path).map_err(|error| {
        ConstructionCatalogLoadError::ReadFailed {
            path: resolved_path.display().to_string().into_boxed_str(),
            message: error.to_string().into_boxed_str(),
        }
    })?;
    parse_construction_catalog_asset_bytes(&bytes, &resolved_path.display().to_string())
}

pub fn construction_catalog_asset_load_error(
    asset_server: &AssetServer,
    handle: &Handle<ConstructionCatalogAsset>,
) -> Option<ConstructionCatalogLoadError> {
    let load_state = asset_server.get_load_state(handle.id())?;
    let LoadState::Failed(error) = load_state else {
        return None;
    };

    Some(match error.as_ref() {
        AssetLoadError::AssetLoaderError(loader_error) => loader_error
            .error()
            .downcast_ref::<ConstructionCatalogLoadError>()
            .cloned()
            .unwrap_or_else(|| ConstructionCatalogLoadError::ReadFailed {
                path: loader_error.path().to_string().into_boxed_str(),
                message: loader_error.error().to_string().into_boxed_str(),
            }),
        other => ConstructionCatalogLoadError::ReadFailed {
            path: handle
                .path()
                .map(ToString::to_string)
                .unwrap_or_else(|| "<unknown>".to_string())
                .into_boxed_str(),
            message: other.to_string().into_boxed_str(),
        },
    })
}
