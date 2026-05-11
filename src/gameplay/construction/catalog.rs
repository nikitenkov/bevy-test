mod asset;
mod runtime;
mod validation;

pub use self::asset::{
    AuthoredBuildingCapabilityAsset, AuthoredPublicStorageCapabilityAsset,
    AuthoredWorkstationCapabilityAsset, AuthoredWorkstationStationStockTargetAsset,
    BuildingLandmarkRoleId, BuildingPlaceholderFamilyId,
};
#[cfg(test)]
#[allow(unused_imports)]
pub use self::asset::{
    AuthoredBuildingSemanticsAsset, AuthoredConstructionDefinitionAsset,
    AuthoredConstructionRuntimeAsset, AuthoredFootprintAsset, AuthoredMaterialCostAsset,
    AuthoredVisualScaleAsset,
};
pub use self::asset::{
    CONSTRUCTION_CATALOG_ASSET_PATH, ConstructionCatalogAsset, ConstructionCatalogAssetLoader,
    ConstructionCatalogLoadError, OPENING_SHELTER_LANDMARK_ROLE, OPENING_WORKSTATION_LANDMARK_ROLE,
    WorkstationRouteId, construction_catalog_asset_load_error,
    load_construction_catalog_asset_from_assets,
};
#[cfg(test)]
pub use self::runtime::building_footprint;
#[cfg(test)]
pub use self::runtime::test_construction_catalog;
#[allow(unused_imports)]
pub use self::runtime::{
    BuildingCapabilities, BuildingCapability, BuildingCapabilityId, BuildingCapabilityView,
    BuildingContentId, BuildingDefinition, BuildingDefinitionQuery, BuildingDefinitionQueryError,
    BuildingSemantics, ConstructionCapabilityRuntimeError, ConstructionCatalog,
    ConstructionCatalogEntry, ConstructionContentError, ConstructionLookupError, MaterialCost,
    PublicStorageDefinition, TypedBuildingCapabilityId, WorkstationDefinition,
    WorkstationStationStockTarget, all_known_building_definitions,
    is_building_content_unlocked_for_settlement, try_building_footprint,
    unlocked_building_content_ids,
};
