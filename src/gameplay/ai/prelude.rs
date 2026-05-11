#![allow(clippy::wildcard_imports, unused_imports)]

// Internal AI family modules share the same domain vocabulary. Keep that
// vocabulary in one feature-local prelude instead of flattening it into `ai.rs`.
pub use super::core_types::*;
pub use super::intention_types::*;
pub use super::navigation_types::*;
pub use super::needs_types::*;
pub use super::queries::{
    ActivityPlanner, ActivityPlanningIntention, CitizenNeedBehaviorQueries,
    CitizenNeedBehaviorRegistry, ConstructionQueries, FaunaAiCapabilities, FaunaAiProfile,
    FaunaNeedBehaviorQueries, FaunaNeedBehaviorRegistry, FaunaQueries, HarvestQueries,
    InventoryQueries, JobPlanContext, JobQueries, NeedBehaviorSpec, PlanningParams,
    ReservationQueries, SpatialQueries,
};
pub use super::*;
pub use crate::gameplay::catalog::vanilla_ids::reservation_purposes;
pub use crate::gameplay::construction::components::{
    ConstructionMaterialRequirements, Enterable, PublicStorageCapacity, RemainingConstructionWork,
    ShelterCapacity, WorkstationCapacity,
};
pub use crate::gameplay::construction::prelude::{BuildingContentId, ConstructionTarget};
#[cfg(test)]
pub use crate::gameplay::construction::workstation::{
    workstation_buffers_snapshot, workstation_output_inventory, workstation_station_stock_inventory,
};
#[cfg(test)]
pub use crate::gameplay::construction::{
    install_workstation_buffer_entities, workstation_buffer_entities,
};
pub use crate::gameplay::crafting::{
    RecipeExecutionContext, RecipeId, recipe_definition, recipes_for_workstation,
};
pub use crate::gameplay::jobs::{
    CarryRecoveryTarget, ClaimedByWorker, ClaimedSettlementJobs, FieldWorkCell, JobAssignedWorker,
    JobDestination, JobEndpoint, JobKind, JobLifecycle, JobPriorityInputs, JobRecipe,
    JobRecipeExecutionContext, JobResourceAmount, JobSource, JobWorkAmount,
    NeedsPublicStorageHauling, SuppressPublicStorageHaulJobs, cancel_job, claim_job_with_worker,
    release_job_claim,
};
pub use crate::gameplay::settlement::{
    BelongsToSettlement, Citizen, CitizenCapabilities, SettlementJob,
};
pub use crate::gameplay::threats::{Damageable, Health};
pub use crate::gameplay::world::wildlife::convert_wildlife_entity_to_carcass;
pub use crate::gameplay::world::{
    Carcass, FaunaHabitat, FaunaWaterAccess, FreshCarcassDanger, GridPosition, GridRect,
    HarvestFacet, HarvestFacetOf, HarvestFacets, NavigationGrid, NavigationPath, ResourceNode,
    Wildlife, WildlifeSpeciesId, WildlifeSpeciesRegistry, WorldMap,
};
