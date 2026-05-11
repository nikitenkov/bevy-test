mod capabilities;
mod definitions;
mod identity;
mod queries;
mod storage;

pub use self::capabilities::{
    BuildingCapabilities, BuildingCapability, BuildingCapabilityId, BuildingCapabilityView,
    PublicStorageDefinition, TypedBuildingCapabilityId, WorkstationDefinition,
    WorkstationStationStockTarget,
};
pub use self::definitions::{
    BuildingDefinition, BuildingSemantics, ConstructionDefinition, MaterialCost,
};
pub use self::identity::{BuildingContentId, ConstructionContentError, ConstructionLookupError};
pub use self::queries::{
    BuildingDefinitionQuery, BuildingDefinitionQueryError, all_known_building_definitions,
    is_building_content_unlocked_for_settlement, try_building_footprint,
    unlocked_building_content_ids,
};
#[cfg(test)]
pub use self::queries::{building_footprint, test_construction_catalog};
pub use self::storage::{ConstructionCatalog, ConstructionCatalogEntry};
pub use crate::gameplay::construction::ConstructionCapabilityRuntimeError;
