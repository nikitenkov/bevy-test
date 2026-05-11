use crate::gameplay::construction::placement::BuildingPlacementValidationError;
use crate::gameplay::economy::ResourceCatalog;
use crate::gameplay::farming::{CropId, FieldLifecycleStage};
use crate::gameplay::jobs::FieldWorkStep;
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettlementAlertKind {
    NoReadyFood,
    WinterReserveLow,
    NoStorageCapacity,
    BlockedConstruction,
    IdleWorkers,
    SettlementDeaths,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettlementAlert {
    pub kind: SettlementAlertKind,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WarningBannerView {
    NoSettlement,
    Stable,
    Warnings { alerts: Vec<SettlementAlert> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WarningBannerTone {
    Info,
    Warning,
}

impl WarningBannerView {
    pub const fn tone(&self) -> WarningBannerTone {
        match self {
            Self::NoSettlement | Self::Stable => WarningBannerTone::Info,
            Self::Warnings { .. } => WarningBannerTone::Warning,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SettlementAlertContext {
    pub fetchable_food: u32,
    pub storage_capacity: u32,
    pub used_public_storage: u32,
    pub blocked_construction_sites: u32,
    pub idle_workers: u32,
    pub settlement_deaths: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// Settlement food diagnostics expose distinct food-access and food-security counters. Callers
/// should treat them as answers to separate questions: what is edible now, what is winter-stable,
/// what is only emergency fallback, and what blockers or protected stock keep stable food
/// potential from becoming meals.
pub struct FoodDiagnostics {
    pub ready_target: u32,
    pub stable_target: u32,
    pub convertible_owned: u32,
    pub convertible_meal_value: u32,
    pub stable_meal_value_target: u32,
    pub season: Season,
    pub next_season: Season,
    pub formatted_date: String,
    pub fresh_owned: u32,
    pub fetchable_ready_owned: u32,
    pub total_ready_owned: u32,
    pub fresh_target: u32,
    pub preserved_owned: u32,
    pub fetchable_stable_ready_owned: u32,
    pub preserved_target: u32,
    pub emergency_owned: u32,
    pub practical_stable_convertible_owned: u32,
    pub practical_stable_convertible_meal_value: u32,
    pub ready_coverage_days_tenths: u32,
    pub survival_coverage_days_tenths: u32,
    pub recent_spoilage_loss: u32,
    pub winter_readiness: WinterReadiness,
    pub relying_on_fresh_in_winter: bool,
    pub only_emergency_food_remaining: bool,
    pub stranded_output_ready_owned: u32,
    pub pending_ready_to_unload_owned: u32,
    pub blocker: Option<FoodBlocker>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinterReadiness {
    NotTracking,
    Ready,
    Low,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublicStorageState {
    Missing,
    Full,
    Available,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoodBlocker {
    Storage(StorageConstraint),
    ReadyMealsBlocked(ReadyMealAccessBlocker),
    Conversion(FoodConversionBlocker),
    NoKnownFoodSources,
    Blocked(ResourceNodeBlocker),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadyMealAccessBlocker {
    pub stranded_output_owned: u32,
    pub pending_ready_to_unload_owned: u32,
    pub storage: Option<StorageConstraint>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoodConversionBlocker {
    pub source_resource: ResourceId,
    pub next_recipe: Option<RecipeId>,
    pub kind: FoodConversionBlockerKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoodConversionBlockerKind {
    ProcessingReady,
    LockedRecipe,
    MissingWorkstation,
    InactiveWorkstation,
    WorkerCapabilityRequired,
    ProtectedSeedStock,
    OutputBlocked,
    NoMealValueOutput,
    MissingInput,
    MissingRecipeChain,
    AmbiguousChain,
    CyclicChain,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoodSourceStatus {
    pub food_nodes: u32,
    pub ready_sources: u32,
    pub blockers: Vec<ResourceNodeBlocker>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceSourceStatus {
    pub source_count: u32,
    pub ready_sources: u32,
    pub blockers: Vec<ResourceNodeBlocker>,
    pub kind_entries: Vec<ResourceSourceKindStatus>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceSourceKindStatus {
    pub kind_label: String,
    pub source_count: u32,
    pub ready_sources: u32,
    pub shared_root_count: u32,
    pub shared_resources: Vec<ResourceId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettlementEconomyDiagnostics {
    pub food: SettlementFoodCoverageView,
    pub sleep: Option<SettlementSleepDebtDiagnostics>,
    pub source_mix: SettlementSourceMixView,
    pub forestry: Option<ForestryManagementView>,
    pub pending_timber_recovery: Option<PendingTimberRecoveryView>,
    pub shortages: SettlementShortagesView,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettlementSleepDebtDiagnostics {
    pub average_rest_tenths: u32,
    pub exhausted_citizens: u32,
    pub total_citizens: u32,
    pub active_sleepers: u32,
    pub sheltered_sleepers: u32,
    pub sleep_slot_capacity: u32,
    pub bed_capacity: Option<u32>,
    pub slot_shortage: u32,
    pub best_shelter_quality_tenths: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettlementFarmingCropEntry {
    pub crop: CropId,
    pub label: String,
    pub field_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettlementFieldStageEntry {
    pub stage: FieldLifecycleStage,
    pub field_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettlementFieldWorkEntry {
    pub step: FieldWorkStep,
    pub field_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettlementSeedDemandEntry {
    pub resource: ResourceId,
    pub required_amount: u32,
    pub public_amount: u32,
    pub food_protected_amount: u32,
    pub reserved_amount: u32,
    pub outstanding_amount: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettlementFieldWorkPlanningDiagnostics {
    pub source_cell_count: usize,
    pub actionable_rows: usize,
    pub blocked_rows: usize,
    pub dirty: bool,
    pub live_job_match: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettlementFarmingDiagnostics {
    pub active_fields: u32,
    pub harvest_ready_fields: u32,
    pub crop_mix: Vec<SettlementFarmingCropEntry>,
    pub stage_counts: Vec<SettlementFieldStageEntry>,
    pub next_work: Vec<SettlementFieldWorkEntry>,
    pub seed_demand: Vec<SettlementSeedDemandEntry>,
    pub field_work_planning: SettlementFieldWorkPlanningDiagnostics,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SettlementJobFlowCounts {
    pub actionable: usize,
    pub blocked: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockedJobFamilySummary {
    pub kind: JobKind,
    pub label: String,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockedJobReasonSummary {
    pub blocker: JobBlocker,
    pub label: String,
    pub count: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BlockedJobSummary {
    pub total: usize,
    pub families: Vec<BlockedJobFamilySummary>,
    pub top_reasons: Vec<BlockedJobReasonSummary>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForestryManagementView {
    pub priority: i32,
    pub tendable_saplings: u32,
    pub live_jobs: u32,
    pub claimed_jobs: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingTimberRecoveryView {
    pub tree_count: u32,
    pub wood_yield: u32,
    pub salvage_source_count: u32,
    pub next_recovery: GameTime,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SimulationSpeedDiagnostics {
    pub paused: bool,
    pub relative_speed: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettlementStockEntry {
    pub resource: ResourceId,
    pub owned: u32,
    pub fetchable_public: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnlockPayloadView {
    pub buildings: Vec<String>,
    pub recipes: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExplorationProgressView {
    pub discovered_cells: u32,
    pub total_cells: u32,
    pub visible_cells: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecommendedUnlockSummary {
    pub key: Unlock,
    pub payload: UnlockPayloadView,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SettlementDiagnosticsSnapshot {
    pub settlement: Option<Entity>,
    pub population: SettlementPopulationCounts,
    pub growth_status: Option<PopulationGrowthStatus>,
    pub simulation_speed: SimulationSpeedDiagnostics,
    pub unlock_count: Option<usize>,
    pub stock: Vec<SettlementStockEntry>,
    pub exploration: Option<ExplorationProgressView>,
    pub alert_context: Option<SettlementAlertContext>,
    pub alerts: Vec<SettlementAlert>,
    pub economy: Option<SettlementEconomyDiagnostics>,
    pub farming: Option<SettlementFarmingDiagnostics>,
    pub pending_jobs: usize,
    pub job_flow: SettlementJobFlowCounts,
    pub blocked_jobs: BlockedJobSummary,
    pub queued_builds: usize,
    pub labor_priorities: Option<Vec<(WorkCategory, i32)>>,
    pub recommended_unlock: Option<RecommendedUnlockSummary>,
    pub unlocked_building_count: usize,
}

pub fn diagnostic_job_blocker_label(
    blocker: JobBlocker,
    resource_catalog: &ResourceCatalog,
) -> String {
    match blocker {
        JobBlocker::MissingTool { tool } => {
            format!("Missing {}", resource_catalog.summary_label(tool))
        }
        JobBlocker::RouteUnavailable { .. } => "Route unavailable".to_string(),
        JobBlocker::DestinationFull { .. } => "Destination full".to_string(),
        JobBlocker::SourceDepleted { .. } => "Source depleted".to_string(),
        JobBlocker::SourceProtectedForFood { resource, .. } => {
            format!(
                "{} protected for food",
                resource_catalog.summary_label(resource)
            )
        }
        JobBlocker::SourceRegrowing { .. } => "Source regrowing".to_string(),
        JobBlocker::ConstructionSiteInvalid { reason, .. } => match reason {
            ConstructionSiteJobBlocker::MissingMaterials => {
                "Construction missing materials".to_string()
            }
            ConstructionSiteJobBlocker::NoBuilderCapacity => {
                "Construction lacks builder capacity".to_string()
            }
            ConstructionSiteJobBlocker::InvalidState => "Construction site invalid".to_string(),
        },
        JobBlocker::WorkstationInvalid { reason, .. } => match reason {
            WorkstationJobBlocker::StationStockFull => {
                "Station stock full; clear workstation stock".to_string()
            }
            WorkstationJobBlocker::MissingWorkbenchInputs => {
                "Workbench waiting for inputs".to_string()
            }
            WorkstationJobBlocker::NoReadyWorkbench => {
                "No ready workbench; finish bench setup".to_string()
            }
            WorkstationJobBlocker::NoExecutionSlots => {
                "Execution slots busy; wait for a worker".to_string()
            }
            WorkstationJobBlocker::OutputBlocked => "Workstation output blocked".to_string(),
            WorkstationJobBlocker::InvalidState => "Workstation invalid".to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::jobs::{JobBlocker, JobEndpoint};

    #[test]
    fn food_protected_source_blocker_names_food_reservation() {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        let label = diagnostic_job_blocker_label(
            JobBlocker::SourceProtectedForFood {
                source: JobEndpoint::AnyPublicStorage,
                resource: test_id("barley_grain"),
            },
            &resource_catalog,
        );

        assert!(label.contains("protected for food"));
    }

    #[test]
    fn workstation_blocker_labels_explain_next_actions() {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();

        assert_eq!(
            diagnostic_job_blocker_label(
                JobBlocker::WorkstationInvalid {
                    workstation: Entity::from_bits(1),
                    reason: WorkstationJobBlocker::StationStockFull,
                },
                &resource_catalog,
            ),
            "Station stock full; clear workstation stock"
        );
        assert_eq!(
            diagnostic_job_blocker_label(
                JobBlocker::WorkstationInvalid {
                    workstation: Entity::from_bits(2),
                    reason: WorkstationJobBlocker::MissingWorkbenchInputs,
                },
                &resource_catalog,
            ),
            "Workbench waiting for inputs"
        );
        assert_eq!(
            diagnostic_job_blocker_label(
                JobBlocker::WorkstationInvalid {
                    workstation: Entity::from_bits(3),
                    reason: WorkstationJobBlocker::NoReadyWorkbench,
                },
                &resource_catalog,
            ),
            "No ready workbench; finish bench setup"
        );
        assert_eq!(
            diagnostic_job_blocker_label(
                JobBlocker::WorkstationInvalid {
                    workstation: Entity::from_bits(4),
                    reason: WorkstationJobBlocker::NoExecutionSlots,
                },
                &resource_catalog,
            ),
            "Execution slots busy; wait for a worker"
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettlementUnlockCountView {
    Unavailable,
    Count(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub enum SettlementSummaryView {
    NoSettlement,
    Settlement {
        population: SettlementPopulationCounts,
        simulation_speed: SimulationSpeedDiagnostics,
        unlock_count: SettlementUnlockCountView,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettlementStockSummaryView {
    NoSettlement,
    Settlement { stock: Vec<SettlementStockEntry> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettlementActionFlowAttentionView {
    Stable,
    Alert(SettlementAlert),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettlementActionFlowView {
    NoSettlement,
    Settlement {
        idle_workers: u32,
        actionable_jobs: usize,
        blocked_jobs: usize,
        queued_builds: usize,
        attention: SettlementActionFlowAttentionView,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettlementUnlockStatusView {
    NoSettlement,
    UnlockStateUnavailable,
    AllVisibleStarterUnlocksLive,
    Recommended(RecommendedUnlockSummary),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettlementPrioritySummaryView {
    NoSettlement,
    Unavailable,
    Empty,
    Entries(Vec<(WorkCategory, i32)>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)]
pub enum SettlementTargetSummaryView {
    NoSettlement,
    Unavailable,
    Economy(SettlementEconomyDiagnostics),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageConstraint {
    NoPublicStorage,
    PublicStorageFull,
}

impl PublicStorageState {
    pub const fn constraint(self) -> Option<StorageConstraint> {
        match self {
            Self::Missing => Some(StorageConstraint::NoPublicStorage),
            Self::Full => Some(StorageConstraint::PublicStorageFull),
            Self::Available => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceSourceAvailability {
    StorageBlocked(StorageConstraint),
    NoKnownSources,
    ReadySourcesAvailable,
    WaitingOnSourceAccess,
    Blocked(ResourceNodeBlocker),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceSourceAvailabilityView {
    pub resource: ResourceId,
    pub availability: ResourceSourceAvailability,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettlementFoodCoverageView {
    Unavailable,
    Coverage(FoodDiagnostics),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettlementSourceMixView {
    Unavailable,
    Empty,
    Entries(Vec<(ResourceId, ResourceSourceStatus)>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettlementShortagesView {
    Met,
    Entries(Vec<SettlementResourceDiagnostic>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StructureAvailability {
    NotRequired,
    Missing,
    SiteOnly,
    Built,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecipeSupportStatus {
    StorageBlocked(StorageConstraint),
    UnlockStateMissing,
    UnlockRequired(String),
    WorkerCapabilityRequired,
    StructureRequired {
        building: crate::gameplay::construction::prelude::BuildingContentId,
        availability: StructureAvailability,
    },
    WorkInProgress {
        execution_context: RecipeExecutionContext,
        label: String,
    },
    OutputReady(String),
    MissingInput {
        resource: ResourceId,
        availability: ResourceSourceAvailabilityView,
    },
    Ready(String),
    RawFoodInStorage,
    UpstreamAvailability(ResourceSourceAvailabilityView),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettlementResourceStatusView {
    Source(ResourceSourceAvailabilityView),
    Recipe(RecipeSupportStatus),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettlementResourceDiagnostic {
    pub shortage: SettlementResourceShortage,
    pub status: SettlementResourceStatusView,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnlockCardPosture {
    Blocked,
    Open,
    Recommended,
    Live,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnlockCardView {
    pub payload: UnlockPayloadView,
    pub state: UnlockCardState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnlockCardState {
    Blocked { prerequisites: Vec<Unlock> },
    Open,
    Recommended,
    Live,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildCardLockedState {
    RequiresUnlock(Unlock),
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildCardState {
    Ready,
    Placing,
    Locked(BuildCardLockedState),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildCardView {
    pub materials: Vec<MaterialCost>,
    pub state: BuildCardState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildStatusView {
    pub prompt: BuildStatusPrompt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildStatusPrompt {
    NoSettlement,
    UnlockStateUnavailable,
    NoUnlockedBuildings,
    UnlockForBuildings {
        unlock_label: &'static str,
        buildings: Vec<String>,
    },
    PickBuilding,
    PlaceOnWalkableGround {
        building_label: String,
    },
    PlacementValid {
        building_label: String,
    },
    PlacementInvalid {
        building_label: String,
        reason: BuildingPlacementValidationError,
    },
}
