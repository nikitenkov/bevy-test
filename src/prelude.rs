//! Project-wide prelude for the Gatherers 2 codebase.
//!
//! This module provides a generous set of re-exports for commonly used types across the codebase.
//! Use via `use crate::prelude::*;` to reduce import boilerplate.
//!
//! The prelude includes:
//! - Bevy prelude (ECS, math, time, etc.)
//! - Common world types (GridPosition, GridRect, etc.)
//! - Economy types and constants (Inventory, resources, etc.)
//! - Building types and ids (for example `BuildingContentId::from("hut")`)
//! - Settlement types (Citizen, Settlement, etc.)
//! - AI types (LivingAgent, LifeState, CurrentIntention, etc.)
//! - Job types (JobKind, JobLifecycle, etc.)
//! - Bevy relationships and component types

// =============================================================================
// STD
// =============================================================================
pub use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap, HashSet, VecDeque};
pub use std::fmt;
pub use std::path::{Path, PathBuf};
pub use std::sync::{Arc, LazyLock, Mutex, OnceLock};

// =============================================================================
// Bevy Foundation
// =============================================================================
pub use bevy::ecs::query::QueryData;
pub use bevy::ecs::system::SystemParam;
pub use bevy::ecs::system::SystemState;
pub use bevy::picking::prelude::*;
pub use bevy::prelude::*;

// =============================================================================
// Core Gameplay Labels
// =============================================================================
pub use crate::gameplay::{GameplayFixedLoopSet, GameplayFrameSet, GameplaySimulationSet};
// =============================================================================
// AI - Living Agent Types
// =============================================================================
pub use crate::gameplay::ai::{
    ActivityFailureReason, ActivityPlanOwner, ActivityPrimitive, ActivityStepCompleted,
    ApplyConstructionWork, BuildingOccupants, ConstructionWork, ConsumeCarriedResource,
    CurrentActivityPlan, CurrentIntention, DeathReasonId, DeathRecord, DepositToConstruction,
    DepositToPublicStorage, DepositToWorkstationInput, Drink, EnterBuilding, ExecuteActivity,
    ExitBuilding, FaunaAgent, FaunaDangerMemory, FaunaRoamState, Forage, HarvestFromNode,
    HarvestWork, HuntTarget, HuntWork, InsideBuilding, LifeState, LivingAgent,
    LivingMaturationTimer, LivingMaturityStage, LivingSex, MoveToTarget, MovementFailureReason,
    MovementIntent, MovementPrimitive, MovementPrimitiveCompleted, NavigationLocomotion,
    NavigationRoute, NeedCatalog, NeedDescriptor, NeedId, NeedPlanRefreshDependencies,
    NeedPlanningMetadata, NeedProfile, NeedProfiles, NeedState, NeedStats, Needs, PerNeedProfile,
    PerformPortableRecipeWork, PerformRecipeWork, PhysicalPosition, PickUpFromInventory,
    PickUpFromWorkstationOutput, PlanAbandonment, PreviousPhysicalPosition, ProfileNeedDescriptor,
    ReservationValidationRuleRegistry, SpeciesId, StartUnattendedRecipeProcess, TimedActivity,
    UnloadUnattendedRecipeOutput, death_reason_ids, need_ids, species_ids,
};
// =============================================================================
// AI - Query Types
// =============================================================================
pub use crate::gameplay::ai::queries::{
    ConstructionQueries, InventoryQueries, ReservationQueries, SpatialEntityQuery, SpatialQueries,
    entity_grid_rect_from_queries, resolve_delivery_target, resolve_delivery_target_for_request,
};
// =============================================================================
// Construction - Building Types
// =============================================================================
pub use crate::gameplay::construction::catalog::{
    BuildingDefinition, ConstructionContentError, MaterialCost, WorkstationRouteId,
    all_known_building_definitions, is_building_content_unlocked_for_settlement,
    try_building_footprint, unlocked_building_content_ids,
};
pub use crate::gameplay::construction::components::{
    ConstructionMaterialRequirements, Enterable, PublicStorageCapacity, RemainingConstructionWork,
    ShelterCapacity, WorkstationCapacity,
};
pub use crate::gameplay::construction::lifecycle::{
    ConstructionSiteSnapshotError, ConstructionSiteView,
};
pub use crate::gameplay::construction::prelude::{
    BuildingContentId, BuildingDefinitionQuery, BuildingPlaceholder, ConstructionCatalog,
    ConstructionSiteSnapshotCollector, ConstructionState, ConstructionTarget,
};
pub use crate::gameplay::construction::{
    ConstructionRuntimeIssuePhase, ConstructionRuntimeIssues, validate_building_placement,
};
pub use crate::gameplay::read_model::{StructureViewContext, StructureViewQueries};
// =============================================================================
// Crafting - Recipe Types
// =============================================================================
pub use crate::gameplay::crafting::{
    RecipeCatalog, RecipeDefinition, RecipeExecutionContext, RecipeId, ResourceAmount,
    all_recipe_definitions, recipe_definition, recipe_label, recipes_for_unlock,
    recipes_for_workstation, unlock_for_recipe, workstation_supports_recipe,
};
// =============================================================================
// Economy - Core Types
// =============================================================================
pub use crate::gameplay::catalog::{
    EconomyPolicy, ForestStagePlaceholderProfiles, ProductionSupportActivityDescriptor,
    ProductionSupportActivityRegistry, ProductionSupportDemandSource,
    ResourceNodePresentationDescriptor, ResourceNodePresentationRegistry,
    ResourceNodePresentationTitle, ResourcePresentationCatalog, ResourceTaxonomyQueryService,
    economy_policy_selectors,
    vanilla_ids::{
        loose_pile_visuals, node_kinds, node_presentation_families, node_roles,
        production_support_activities, reservation_purposes, resource_concepts, resource_semantics,
        resource_taxonomy_groups, spoilage_loss_categories,
    },
};
pub use crate::gameplay::economy::prelude::*;
pub use crate::gameplay::economy::stack_amount;
// =============================================================================
// Farming - Cultivation Types
// =============================================================================
pub use crate::gameplay::farming::{
    CropCatalog, CropDefinition, CropId, CropWorkDefinition, CropWorkKind, CultivatedField,
    FarmingFixedSet, FarmingPlugin, FieldAggregateProjection, FieldCellState, FieldCellStates,
    FieldCrop, FieldFootprint, FieldFootprintKind, FieldHarvestState, FieldLifecycleStage,
    FieldPlacementContext, FieldPlacementFailureReason, FieldPlacementOutcome,
    FieldPlacementPreview, FieldPlacementPreviewQueries, FieldSeasonalWorkState, PlaceFieldRequest,
    ProposedFieldPlacement, RuntimeFieldPlacementContext, RuntimeFieldPlacementError,
    ValidatedFieldPlacement, expected_field_cell_harvest_units,
    field_aggregate_projection_has_meaningful_progress,
    field_cell_harvest_state_after_season_start, field_cell_stage_after_season_start,
    next_field_cell_work_step, next_field_work_step, next_pending_field_cell_work_kind,
    next_pending_field_work_kind, process_place_field_requests, project_field_aggregate_from_cells,
    sync_field_lifecycle_to_season, validate_field_placement,
};
// =============================================================================
// Jobs - Core Types
// =============================================================================
pub use crate::gameplay::jobs::{
    CarryRecoveryTarget, ClaimedByWorker, ClaimedSettlementJobs, ConstructionSiteJobBlocker,
    FieldWorkCell, FieldWorkStep, JobActionability, JobAssignedWorker, JobBehaviorKey,
    JobBlockedBy, JobBlocker, JobBlockerWakeup, JobBlockerWakeups, JobDestination, JobEndpoint,
    JobKind, JobLifecycle, JobPriorityInputs, JobRecipe, JobRecipeExecutionContext,
    JobResourceAmount, JobSlotIndex, JobSource, JobWorkAmount, JobWorkstationInputPurpose,
    NeedsPublicStorageHauling, SuppressPublicStorageHaulJobs, WorkstationJobBlocker, cancel_job,
    claim_job_with_worker, job_behavior_keys, release_job_claim,
};
// =============================================================================
// Progression - Unlock Types
// =============================================================================
pub use crate::gameplay::progression::{
    BASIC_SHELTER, CULTIVATION, DURABLE_SHELTER, FOOD_PREPARATION, FOOD_PRESERVATION,
    GRAIN_PREPARATION, HUNTING, PRIMITIVE_CRAFTING, STONE_TOOLMAKING, STORAGE, Unlock,
    UnlockCatalog, UnlockConst, UnlockDefinition, UnlockId, all_unlock_definitions, all_unlock_ids,
    apply_unlock, authored_unlock, default_unlock_catalog, first_missing_unlock_prerequisite,
    is_building_unlocked, is_recipe_unlocked, unlock_compact_label, unlock_definition,
    unlock_for_building, unlock_from_definition, unlock_label, unlock_prerequisites_met,
    unlocked_buildings, unlocked_recipes,
};
// =============================================================================
// Management Actions
// =============================================================================
pub use crate::gameplay::management_actions::{
    MANAGEMENT_ACTION_BUILD_PREFIX, MANAGEMENT_ACTION_KIND_BUILD, MANAGEMENT_ACTION_KIND_UNLOCK,
    MANAGEMENT_ACTION_UNLOCK_PREFIX, MANAGEMENT_ADJUSTMENT_ASSET_PATH, ManagementActionDescriptor,
    ManagementActionId, ManagementActionRegistry, ManagementActionRequest,
    ManagementActionRuntimeId, ManagementAdjustmentDescriptor, ManagementAdjustmentGroup,
    ManagementAdjustmentId, ManagementAdjustmentRegistry, ManagementAdjustmentRegistryLoadError,
    ManagementAdjustmentRequest, ManagementAdjustmentTarget, ManagementBuildPlacementRequest,
    ManagementFieldDesignationRequest, management_build_action_id,
    management_field_designation_action_id, management_unlock_action_id,
};
// =============================================================================
// Settlement - Core Types
// =============================================================================
pub use crate::gameplay::settlement::{
    BelongsToHousehold, BelongsToSettlement, Building, BuildingBundle, BuildingPlaceholderBundle,
    ChildMaturation, Citizen, CitizenBundle, CitizenCapabilities, CitizenFamily, CitizenLifeStage,
    CitizenSex, ConstructionSite, ConstructionSiteBundle, Household, HouseholdBundle,
    HouseholdCouple, HouseholdGrowthEvaluationContext, HouseholdGrowthState, HouseholdMembers,
    HouseholdResidence, HouseholdResidenceUsage, IndependenceRetryTimer, IndependenceTimer,
    PartnerSeekingTimer, PlayerControlledSettlement, PopulationGrowthBlocker,
    PopulationGrowthStatus, PopulationGrowthStatusCollector, QueuedBuildOrder, ResidentHouseholds,
    Settlement, SettlementBuildQueue, SettlementBundle, SettlementGrowthQueries, SettlementId,
    SettlementJob, SettlementJobBundle, SettlementLaborPriorities, SettlementPopulationCounts,
    SettlementResourceShortage, SettlementResourceTargets, SettlementSimulationDirtyFlags,
    SettlementSimulationDirtyReason, SettlementSimulationDirtying,
    SettlementSpoilageLossCategoryId, SettlementSpoilageLossTracker, SettlementStorageSummary,
    SettlementUnlockState, StarterStash, WorkCategory, derive_food_reserve_plan,
    settlement_resource_shortages,
};
// =============================================================================
// Performance Instrumentation
// =============================================================================
pub use crate::gameplay::testing::performance::PerformanceCollector;

// =============================================================================
// Testing Support (when enabled)
// =============================================================================
#[cfg(test)]
pub use crate::test_prelude::*;
// =============================================================================
// Threats / Health
// =============================================================================
pub use crate::gameplay::threats::{Damageable, Health};
// =============================================================================
// World / Map Types
// =============================================================================
pub use crate::gameplay::world::runtime::PendingDynamicNavigationBlocker;
pub use crate::gameplay::world::{
    BelongsToHerd, Carcass, DynamicBlocker, FaunaHabitat, FaunaHerd, FaunaHerdActiveCounts,
    FaunaHerdCapacity, FaunaHerdId, FaunaHerdKey, FaunaHerdMembers, FaunaWaterAccess,
    FreshCarcassDanger, GameTime, GameTimeConfig, GameTimeDuration, GameTimer, GridPosition,
    GridRect, HarvestFacet, HarvestFacetOf, HarvestFacets, HarvestSourceFacetState, MapDimensions,
    NavigationBlocker, NavigationGrid, NavigationPath, RasterizedFootprint, ResourceNode,
    ResourceNodeBlocker, ResourceNodeRootBundle, Season, SpawnRegion, StarterClearing, TerrainCell,
    TerrainDescriptor, TerrainFixture, TerrainKind, TerrainNavigationClass, TerrainRegistry,
    TerrainSurfaceDescriptor, TerrainSurfaceKind, Wildlife, WildlifeSpeciesId,
    WildlifeSpeciesRegistry, WorldFootprint, WorldMap, WorldSeasonState, active_herd_counts,
    active_herd_counts_with_pregnancy, cleanup_inactive_herd_memberships, is_active_herd_member,
    wildlife_visual_families,
};
