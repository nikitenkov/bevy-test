use crate::prelude::*;

mod activity_observers;
pub mod assets;
mod authored_validation;
pub mod catalog;
pub mod components;
pub mod events;
pub mod interaction;
pub mod lifecycle;
pub mod placement;
pub mod prelude;
mod rules;
pub mod runtime;
pub mod workstation;

#[allow(unused_imports)]
use self::catalog::{
    BuildingCapabilities, BuildingCapabilityId, BuildingContentId, BuildingDefinition,
    BuildingLandmarkRoleId, BuildingPlaceholderFamilyId, BuildingSemantics,
    CONSTRUCTION_CATALOG_ASSET_PATH, ConstructionCatalog, ConstructionCatalogAsset,
    ConstructionCatalogAssetLoader, ConstructionCatalogLoadError, ConstructionContentError,
    ConstructionLookupError, MaterialCost, OPENING_SHELTER_LANDMARK_ROLE,
    OPENING_WORKSTATION_LANDMARK_ROLE, TypedBuildingCapabilityId, WorkstationRouteId,
    all_known_building_definitions, construction_catalog_asset_load_error,
    is_building_content_unlocked_for_settlement, load_construction_catalog_asset_from_assets,
    try_building_footprint, unlocked_building_content_ids,
};
#[allow(unused_imports)]
use self::components::{
    ActiveBuilderLimit, ActiveBuilders, Building, BuildingPlaceholder,
    ConstructionMaterialRequirements, ConstructionSite, ConstructionState, ConstructionTarget,
    Enterable, PublicStorageCapacity, RemainingConstructionWork, ShelterCapacity,
};
#[allow(unused_imports)]
use self::interaction::{
    BuildingPlacementOutcome, BuildingPlacementPreview, BuildingPlacementPreviewQueries,
    PlaceBuildingRequest,
};
#[allow(unused_imports)]
use self::lifecycle::{
    ConstructionSiteSnapshot, ConstructionSiteSnapshotCollector, ConstructionSiteSnapshotError,
    ConstructionSiteView,
};
#[allow(unused_imports)]
use self::placement::{
    RuntimeBuildingPlacementContext, place_regular_building_order, place_scripted_building_order,
};
#[allow(unused_imports)]
use self::runtime::BuildingCapabilityRegistry;
#[allow(unused_imports)]
use self::workstation::{
    ActiveWorkstationWorkers, AllowedWorkstationRoutes, InitialWorkstationBuffers,
    InitialWorkstationWorkbenches, UnattendedRecipeProcess, WorkstationBufferEntities,
    WorkstationBufferOwner, WorkstationBufferQueries, WorkstationBuffers, WorkstationCapacity,
    WorkstationOutputBuffer, WorkstationSemanticsQueries, WorkstationStationStock,
    WorkstationStationStockPolicy, WorkstationWorkbench, WorkstationWorkbenchAssignment,
    WorkstationWorkbenchCleanupRequested, WorkstationWorkbenchEntities,
    WorkstationWorkbenchLifecycle, WorkstationWorkbenchOwner, WorkstationWorkbenchQueries,
    WorkstationWorkbenchSlot, WorkstationWorkbenchSnapshot, WorkstationWorkbenchState,
    workstation_workbench_storage_access,
};

#[cfg(test)]
mod test_fixtures;

#[cfg(test)]
mod boundary_tests;

#[cfg(test)]
mod tests;

pub use self::events::{BuildingPromoted, ConstructionSitePlaced, ConstructionStateChanged};
pub use self::rules::validate_building_placement;
pub use self::runtime::{
    ConstructionCapabilityRuntimeError, ConstructionPlugin, ConstructionRuntimeError,
    ConstructionRuntimeIssuePhase, ConstructionRuntimeIssues,
};

#[cfg(test)]
pub use self::catalog::building_footprint;
#[cfg(test)]
pub use self::workstation::{
    workstation_buffers_snapshot, workstation_output_inventory, workstation_station_stock_inventory,
};

// Test support
#[cfg(test)]
pub use self::catalog::test_construction_catalog;
#[cfg(test)]
pub use self::test_fixtures::{
    building_requirements, install_workstation_buffer_entities,
    install_workstation_storage_entities,
};
#[cfg(test)]
pub use self::tests::{
    AuthoredConstructionDefinitionBuilder, authored_content_only_building,
    authored_test_construction_catalog, insert_authored_test_construction_catalog,
    isolated_construction_app, workstation_buffer_entities, workstation_workbench_entities,
};
