use super::diagnostics::{
    SettlementDiagnosticsQueries, SettlementDiagnosticsSnapshot,
    collect_settlement_diagnostics_snapshot_with_harvest_sources,
    refresh_settlement_diagnostics_for_game_time_change,
};
use super::hud::{
    BuildHudContext, ManagementHudCatalogs, ManagementHudProjection, ManagementHudProjectionInputs,
    UiHudProjection, UiHudTextBindings, collect_build_hud_context,
    collect_management_hud_projection, collect_ui_hud_text_bindings,
};
use crate::gameplay::construction::components::PublicStorageCapacity;
use crate::gameplay::construction::prelude::ConstructionState;
use crate::gameplay::economy::{
    HarvestAccessRequirement, HarvestWorkProfile, Inventory, ResourceNodeKind, ResourceNodeRenewal,
    ResourceNodeStock, SeasonalNodeState, StorageAccess,
};
use crate::gameplay::farming::{
    CropCatalog, CultivatedField, FieldCrop, FieldFootprint, FieldHarvestState,
    FieldLifecycleStage, FieldSeasonalWorkState,
};
use crate::gameplay::jobs::{
    ClaimedByWorker, FieldWorkStep, JobBlockedBy, JobDestination, JobKind, JobLifecycle, JobRecipe,
    JobRecipeExecutionContext, JobRecipeExecutionPhase, JobResourceAmount, JobSource,
    JobWorkAmount,
};
use crate::gameplay::presentation::support::{
    InspectableEntity, InspectableExplorationState, InspectableQueries, JobReadModelQueries,
    JobSnapshot,
};
use crate::gameplay::settlement::{
    BelongsToSettlement, Building, Citizen, CitizenLifeStage, ConstructionSite,
    PlayerControlledSettlement, PopulationGrowthStatus, SettlementBuildQueue, SettlementJob,
    SettlementLaborPriorities, SettlementResourceTargets, SettlementSpoilageLossTracker,
    SettlementStorageSummary, SettlementUnlockState,
};
use crate::gameplay::ui::{BuildPlacementState, FieldDesignationState, UiState};
use crate::gameplay::world::{
    GridPosition, HarvestFacet, HarvestFacets, HarvestSourceFacetsState, HarvestSourceResolver,
    ResourceNode, Wildlife, WildlifeSpeciesId,
};
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveSettlementContext {
    entity: Entity,
}

impl ActiveSettlementContext {
    pub const fn new(entity: Entity) -> Self {
        Self { entity }
    }

    pub const fn entity(self) -> Entity {
        self.entity
    }
}

// Carries the selected entity and its inspectable classification through the shared UI frame
// projection so inspection views can refresh from one read-model seam.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SelectedInspectionProjection {
    selected_entity: Option<Entity>,
    selected_inspectable: Option<InspectableEntity>,
    selected_exploration_state: Option<InspectableExplorationState>,
}

impl SelectedInspectionProjection {
    pub const fn new(
        selected_entity: Option<Entity>,
        selected_inspectable: Option<InspectableEntity>,
        selected_exploration_state: Option<InspectableExplorationState>,
    ) -> Self {
        Self {
            selected_entity,
            selected_inspectable,
            selected_exploration_state,
        }
    }

    pub const fn selected_entity(self) -> Option<Entity> {
        self.selected_entity
    }

    pub const fn selected_inspectable(self) -> Option<InspectableEntity> {
        self.selected_inspectable
    }

    pub const fn selected_exploration_state(self) -> Option<InspectableExplorationState> {
        self.selected_exploration_state
    }
}

#[derive(Resource, Debug, Clone, PartialEq)]
pub struct UiFrameReadModel {
    pub active_settlement: Option<ActiveSettlementContext>,
    pub selected_inspection: SelectedInspectionProjection,
    pub diagnostics: SettlementDiagnosticsSnapshot,
    pub game_time: GameTime,
    pub game_time_config: GameTimeConfig,
    pub hud: UiHudProjection,
    derived: UiFrameDerivedCollections,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct UiFrameDerivedCollections {
    harvest_sources: Vec<HarvestSourceFacetsState>,
    job_snapshots: Vec<JobSnapshot>,
    management_build_context: Option<BuildHudContext>,
}

impl UiFrameReadModel {
    pub fn job_snapshots(&self) -> &[JobSnapshot] {
        self.derived.job_snapshots.as_slice()
    }
}

#[derive(SystemParam)]
struct UiFrameDerivedCollectionQueries<'w, 's> {
    jobs: JobReadModelQueries<'w, 's>,
    resource_node_roots: Query<'w, 's, Entity, With<ResourceNode>>,
    harvest_source_resolver: HarvestSourceResolver<'w, 's>,
}

impl Default for UiFrameReadModel {
    fn default() -> Self {
        Self {
            active_settlement: None,
            selected_inspection: SelectedInspectionProjection::default(),
            diagnostics: SettlementDiagnosticsSnapshot {
                settlement: None,
                population: SettlementPopulationCounts::default(),
                growth_status: None,
                simulation_speed: super::diagnostics::SimulationSpeedDiagnostics {
                    paused: false,
                    relative_speed: 1.0,
                },
                unlock_count: None,
                stock: Vec::new(),
                exploration: None,
                alert_context: None,
                alerts: Vec::new(),
                economy: None,
                farming: None,
                pending_jobs: 0,
                job_flow: super::diagnostics::SettlementJobFlowCounts::default(),
                blocked_jobs: super::diagnostics::BlockedJobSummary::default(),
                queued_builds: 0,
                labor_priorities: None,
                recommended_unlock: None,
                unlocked_building_count: 0,
            },
            game_time: GameTime::default(),
            game_time_config: GameTimeConfig::default(),
            hud: UiHudProjection::default(),
            derived: UiFrameDerivedCollections::default(),
        }
    }
}

#[derive(SystemParam)]
pub struct ActiveSettlementSelectionQueries<'w, 's> {
    pub settlements: Query<'w, 's, Entity, With<PlayerControlledSettlement>>,
}

type ChangedPlayerSettlementInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    Or<(
        Added<PlayerControlledSettlement>,
        Changed<PlayerControlledSettlement>,
    )>,
>;

#[derive(SystemParam)]
pub struct ActiveSettlementSelectionDirtyQueries<'w, 's> {
    changed_player_settlements: ChangedPlayerSettlementInputs<'w, 's>,
    removed_player_settlements: RemovedComponents<'w, 's, PlayerControlledSettlement>,
}

impl ActiveSettlementSelectionDirtyQueries<'_, '_> {
    pub fn selection_changed(&mut self) -> bool {
        query_has_changes(&self.changed_player_settlements)
            || removed_any(&mut self.removed_player_settlements)
    }
}

#[derive(SystemParam)]
struct UiFrameSelectionQueries<'w, 's> {
    ui_state: Option<Res<'w, UiState>>,
    inspectable: InspectableQueries<'w, 's>,
}

impl UiFrameSelectionQueries<'_, '_> {
    fn selected_entity(&self) -> Option<Entity> {
        self.ui_state
            .as_deref()
            .and_then(|state| state.selected_entity)
    }

    fn classify_selected_inspection(
        &self,
        selected_entity: Option<Entity>,
    ) -> SelectedInspectionProjection {
        let selected_inspectable =
            selected_entity.and_then(|entity| self.inspectable.classify_inspectable_entity(entity));
        let selected_exploration_state = selected_entity
            .and_then(|entity| self.inspectable.inspectable_exploration_state(entity));
        SelectedInspectionProjection::new(
            selected_entity,
            selected_inspectable,
            selected_exploration_state,
        )
    }

    fn collect_selected_inspection_projection(&self) -> SelectedInspectionProjection {
        self.classify_selected_inspection(self.selected_entity())
    }

    fn selected_inspection_projection(
        &self,
        current: SelectedInspectionProjection,
        ui_state_changed: bool,
    ) -> SelectedInspectionProjection {
        let selected_entity = self.selected_entity();
        if !ui_state_changed
            && self
                .inspectable
                .matches_selected_inspection_projection(selected_entity, current)
        {
            return current;
        }

        self.classify_selected_inspection(selected_entity)
    }
}

#[derive(SystemParam)]
struct UiFrameHudQueries<'w, 's> {
    construction_catalog: Option<Res<'w, ConstructionCatalog>>,
    crop_catalog: Option<Res<'w, CropCatalog>>,
    recipe_catalog: Res<'w, RecipeCatalog>,
    resource_catalog: Res<'w, ResourceCatalog>,
    build_placement: Option<Res<'w, State<BuildPlacementState>>>,
    field_designation: Option<Res<'w, State<FieldDesignationState>>>,
    ui_state: Option<Res<'w, UiState>>,
    settlements: Query<
        'w,
        's,
        (
            Option<&'static SettlementUnlockState>,
            Option<&'static SettlementLaborPriorities>,
            Option<&'static SettlementResourceTargets>,
        ),
    >,
}

#[derive(SystemParam)]
pub struct UiFrameReadModelQueries<'w, 's> {
    pub active_settlement: ActiveSettlementSelectionQueries<'w, 's>,
    selection: UiFrameSelectionQueries<'w, 's>,
    pub diagnostics: SettlementDiagnosticsQueries<'w, 's>,
    hud: UiFrameHudQueries<'w, 's>,
    derived: UiFrameDerivedCollectionQueries<'w, 's>,
    pub game_time: Option<Res<'w, GameTime>>,
    pub game_time_config: Option<Res<'w, GameTimeConfig>>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct UiFrameRefreshSummary {
    pub selected_inspection_changed: bool,
    pub game_time_changed: bool,
    pub game_time_config_changed: bool,
    pub simulation_speed_changed: bool,
    pub job_snapshots_refreshed: bool,
    pub harvest_sources_refreshed: bool,
    pub diagnostics_refreshed: bool,
    pub management_actions_refreshed: bool,
    pub management_values_refreshed: bool,
    pub management_summaries_refreshed: bool,
    pub hud_text_refreshed: bool,
}

impl UiFrameRefreshSummary {
    pub const fn management_refreshed(self) -> bool {
        self.management_actions_refreshed
            || self.management_values_refreshed
            || self.management_summaries_refreshed
    }

    pub const fn is_noop(self) -> bool {
        !self.selected_inspection_changed
            && !self.game_time_changed
            && !self.game_time_config_changed
            && !self.simulation_speed_changed
            && !self.job_snapshots_refreshed
            && !self.harvest_sources_refreshed
            && !self.diagnostics_refreshed
            && !self.management_refreshed()
            && !self.hud_text_refreshed
    }
}

type ChangedJobSnapshotInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<SettlementJob>,
        Or<(
            Added<SettlementJob>,
            Changed<BelongsToSettlement>,
            Changed<JobKind>,
            Changed<JobLifecycle>,
            Changed<JobSource>,
            Changed<JobDestination>,
            Changed<ClaimedByWorker>,
            Changed<JobResourceAmount>,
            Changed<JobWorkAmount>,
            Changed<JobRecipe>,
            Changed<JobRecipeExecutionContext>,
            Changed<JobRecipeExecutionPhase>,
            Changed<FieldWorkStep>,
            Changed<FieldWorkCell>,
        )>,
    ),
>;

type ChangedHarvestRootInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<ResourceNode>,
        Or<(
            Added<ResourceNode>,
            Changed<GridPosition>,
            Changed<ResourceNodeKind>,
            Changed<HarvestFacets>,
        )>,
    ),
>;

type ChangedHarvestFacetInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<HarvestFacet>,
        Or<(
            Added<HarvestFacet>,
            Changed<ResourceNodeStock>,
            Changed<HarvestAccessRequirement>,
            Changed<ResourceNodeRenewal>,
            Changed<SeasonalNodeState>,
            Changed<HarvestWorkProfile>,
        )>,
    ),
>;

type ChangedSettlementDiagnosticsInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    Or<(
        Changed<SettlementStorageSummary>,
        Changed<SettlementSpoilageLossTracker>,
        Changed<PopulationGrowthStatus>,
        Changed<SettlementBuildQueue>,
    )>,
>;

type ChangedFieldDiagnosticsInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<CultivatedField>,
        Or<(
            Added<CultivatedField>,
            Changed<BelongsToSettlement>,
            Changed<FieldCrop>,
            Changed<FieldFootprint>,
            Changed<FieldLifecycleStage>,
            Changed<FieldSeasonalWorkState>,
            Changed<FieldHarvestState>,
        )>,
    ),
>;

type ChangedFieldJobDiagnosticsInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<SettlementJob>,
        Or<(
            Changed<JobKind>,
            Changed<JobLifecycle>,
            Changed<JobBlockedBy>,
            Changed<JobSource>,
            Changed<JobDestination>,
            Changed<FieldWorkStep>,
            Changed<FieldWorkCell>,
        )>,
    ),
>;

type ChangedCitizenDiagnosticsInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<Citizen>,
        Or<(
            Added<Citizen>,
            Changed<BelongsToSettlement>,
            Changed<LifeState>,
            Changed<CitizenLifeStage>,
            Changed<CurrentIntention>,
            Changed<Inventory>,
            Changed<GridPosition>,
        )>,
    ),
>;

type ChangedWildlifeDiagnosticsInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<Wildlife>,
        Or<(
            Added<Wildlife>,
            Changed<LifeState>,
            Changed<WildlifeSpeciesId>,
            Changed<GridPosition>,
        )>,
    ),
>;

type ChangedPublicStorageInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<StorageAccess>,
        Or<(
            Changed<BelongsToSettlement>,
            Changed<Inventory>,
            Changed<StorageAccess>,
            Changed<PublicStorageCapacity>,
        )>,
    ),
>;

type ChangedBuildingInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<Building>,
        Or<(
            Added<Building>,
            Changed<BelongsToSettlement>,
            Changed<Transform>,
            Changed<crate::gameplay::construction::prelude::Building>,
        )>,
    ),
>;

type ChangedConstructionSiteInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<ConstructionSite>,
        Or<(
            Added<ConstructionSite>,
            Changed<BelongsToSettlement>,
            Changed<Transform>,
            Changed<ConstructionState>,
            Changed<crate::gameplay::construction::prelude::ConstructionTarget>,
        )>,
    ),
>;

type ChangedResourceNodeDiagnosticsInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<ResourceNode>,
        Or<(
            Added<ResourceNode>,
            Changed<Transform>,
            Changed<GridPosition>,
            Changed<ResourceNodeKind>,
        )>,
    ),
>;

type ChangedDeathRecordInputs<'w, 's> = Query<'w, 's, Entity, Added<DeathRecord>>;

type ChangedManagementUnlockInputs<'w, 's> = Query<'w, 's, Entity, Changed<SettlementUnlockState>>;
type ChangedManagementLaborPriorityInputs<'w, 's> =
    Query<'w, 's, Entity, Changed<SettlementLaborPriorities>>;
type ChangedManagementResourceTargetInputs<'w, 's> =
    Query<'w, 's, Entity, Changed<SettlementResourceTargets>>;

#[derive(SystemParam)]
pub struct UiFrameReadModelDirtyQueries<'w, 's> {
    changed_player_settlements: ChangedPlayerSettlementInputs<'w, 's>,
    changed_job_snapshots: ChangedJobSnapshotInputs<'w, 's>,
    changed_harvest_roots: ChangedHarvestRootInputs<'w, 's>,
    changed_harvest_facets: ChangedHarvestFacetInputs<'w, 's>,
    changed_settlement_diagnostics: ChangedSettlementDiagnosticsInputs<'w, 's>,
    changed_field_diagnostics: ChangedFieldDiagnosticsInputs<'w, 's>,
    changed_field_job_diagnostics: ChangedFieldJobDiagnosticsInputs<'w, 's>,
    changed_citizen_diagnostics: ChangedCitizenDiagnosticsInputs<'w, 's>,
    changed_wildlife_diagnostics: ChangedWildlifeDiagnosticsInputs<'w, 's>,
    changed_public_storages: ChangedPublicStorageInputs<'w, 's>,
    changed_buildings: ChangedBuildingInputs<'w, 's>,
    changed_construction_sites: ChangedConstructionSiteInputs<'w, 's>,
    changed_resource_node_diagnostics: ChangedResourceNodeDiagnosticsInputs<'w, 's>,
    changed_death_records: ChangedDeathRecordInputs<'w, 's>,
    changed_management_unlocks: ChangedManagementUnlockInputs<'w, 's>,
    changed_management_labor_priorities: ChangedManagementLaborPriorityInputs<'w, 's>,
    changed_management_resource_targets: ChangedManagementResourceTargetInputs<'w, 's>,
    removed_belongs_to: RemovedComponents<'w, 's, BelongsToSettlement>,
    removed_settlement_jobs: RemovedComponents<'w, 's, SettlementJob>,
    removed_claimed_workers: RemovedComponents<'w, 's, ClaimedByWorker>,
    removed_job_blockers: RemovedComponents<'w, 's, JobBlockedBy>,
    removed_job_resource_amounts: RemovedComponents<'w, 's, JobResourceAmount>,
    removed_job_work_amounts: RemovedComponents<'w, 's, JobWorkAmount>,
    removed_job_recipes: RemovedComponents<'w, 's, JobRecipe>,
    removed_job_recipe_contexts: RemovedComponents<'w, 's, JobRecipeExecutionContext>,
    removed_field_work_steps: RemovedComponents<'w, 's, FieldWorkStep>,
    removed_field_work_cells: RemovedComponents<'w, 's, FieldWorkCell>,
    removed_fields: RemovedComponents<'w, 's, CultivatedField>,
    removed_field_crops: RemovedComponents<'w, 's, FieldCrop>,
    removed_field_footprints: RemovedComponents<'w, 's, FieldFootprint>,
    removed_field_lifecycle_stages: RemovedComponents<'w, 's, FieldLifecycleStage>,
    removed_field_seasonal_work: RemovedComponents<'w, 's, FieldSeasonalWorkState>,
    removed_field_harvest_states: RemovedComponents<'w, 's, FieldHarvestState>,
    removed_resource_nodes: RemovedComponents<'w, 's, ResourceNode>,
    removed_resource_node_kinds: RemovedComponents<'w, 's, ResourceNodeKind>,
    removed_harvest_facets: RemovedComponents<'w, 's, HarvestFacet>,
    removed_harvest_facet_sets: RemovedComponents<'w, 's, HarvestFacets>,
    removed_access_requirements: RemovedComponents<'w, 's, HarvestAccessRequirement>,
    removed_renewal_profiles: RemovedComponents<'w, 's, ResourceNodeRenewal>,
    removed_seasonal_states: RemovedComponents<'w, 's, SeasonalNodeState>,
    removed_harvest_work_profiles: RemovedComponents<'w, 's, HarvestWorkProfile>,
    removed_storage_summaries: RemovedComponents<'w, 's, SettlementStorageSummary>,
    removed_spoilage_trackers: RemovedComponents<'w, 's, SettlementSpoilageLossTracker>,
    removed_unlock_states: RemovedComponents<'w, 's, SettlementUnlockState>,
    removed_labor_priorities: RemovedComponents<'w, 's, SettlementLaborPriorities>,
    removed_growth_statuses: RemovedComponents<'w, 's, PopulationGrowthStatus>,
    removed_build_queues: RemovedComponents<'w, 's, SettlementBuildQueue>,
    removed_resource_targets: RemovedComponents<'w, 's, SettlementResourceTargets>,
    removed_citizens: RemovedComponents<'w, 's, Citizen>,
    removed_citizen_life_stages: RemovedComponents<'w, 's, CitizenLifeStage>,
    removed_current_intentions: RemovedComponents<'w, 's, CurrentIntention>,
    removed_inventories: RemovedComponents<'w, 's, Inventory>,
    removed_life_states: RemovedComponents<'w, 's, LifeState>,
    removed_grid_positions: RemovedComponents<'w, 's, GridPosition>,
    removed_public_storage_capacities: RemovedComponents<'w, 's, PublicStorageCapacity>,
    removed_storage_accesses: RemovedComponents<'w, 's, StorageAccess>,
    removed_buildings: RemovedComponents<'w, 's, Building>,
    removed_construction_sites: RemovedComponents<'w, 's, ConstructionSite>,
    removed_construction_states: RemovedComponents<'w, 's, ConstructionState>,
    removed_construction_targets:
        RemovedComponents<'w, 's, crate::gameplay::construction::prelude::ConstructionTarget>,
    removed_player_settlements: RemovedComponents<'w, 's, PlayerControlledSettlement>,
    removed_wildlife: RemovedComponents<'w, 's, Wildlife>,
    removed_wildlife_species: RemovedComponents<'w, 's, WildlifeSpeciesId>,
    removed_death_records: RemovedComponents<'w, 's, DeathRecord>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct UiFrameRefreshDirtyState {
    active_settlement: bool,
    jobs: bool,
    harvest_sources: bool,
    diagnostics: bool,
    management_unlocks: bool,
    management_labor_priorities: bool,
    management_resource_targets: bool,
}

fn query_has_changes<T: bevy::ecs::query::QueryFilter>(query: &Query<Entity, T>) -> bool {
    !query.is_empty()
}

fn removed_any<T: Component>(removed: &mut RemovedComponents<T>) -> bool {
    removed.read().count() > 0
}

impl UiFrameReadModelDirtyQueries<'_, '_> {
    fn snapshot(&mut self) -> UiFrameRefreshDirtyState {
        let removed_player_settlements = removed_any(&mut self.removed_player_settlements);
        let active_settlement =
            query_has_changes(&self.changed_player_settlements) || removed_player_settlements;
        let removed_belongs_to = removed_any(&mut self.removed_belongs_to);
        let removed_settlement_jobs = removed_any(&mut self.removed_settlement_jobs);
        let removed_claimed_workers = removed_any(&mut self.removed_claimed_workers);
        let removed_job_blockers = removed_any(&mut self.removed_job_blockers);
        let removed_job_resource_amounts = removed_any(&mut self.removed_job_resource_amounts);
        let removed_job_work_amounts = removed_any(&mut self.removed_job_work_amounts);
        let removed_job_recipes = removed_any(&mut self.removed_job_recipes);
        let removed_job_recipe_contexts = removed_any(&mut self.removed_job_recipe_contexts);
        let removed_field_work_steps = removed_any(&mut self.removed_field_work_steps);
        let removed_field_work_cells = removed_any(&mut self.removed_field_work_cells);
        let removed_fields = removed_any(&mut self.removed_fields);
        let removed_field_crops = removed_any(&mut self.removed_field_crops);
        let removed_field_footprints = removed_any(&mut self.removed_field_footprints);
        let removed_field_lifecycle_stages = removed_any(&mut self.removed_field_lifecycle_stages);
        let removed_field_seasonal_work = removed_any(&mut self.removed_field_seasonal_work);
        let removed_field_harvest_states = removed_any(&mut self.removed_field_harvest_states);
        let removed_resource_nodes = removed_any(&mut self.removed_resource_nodes);
        let removed_resource_node_kinds = removed_any(&mut self.removed_resource_node_kinds);
        let removed_harvest_facets = removed_any(&mut self.removed_harvest_facets);
        let removed_harvest_facet_sets = removed_any(&mut self.removed_harvest_facet_sets);
        let removed_access_requirements = removed_any(&mut self.removed_access_requirements);
        let removed_renewal_profiles = removed_any(&mut self.removed_renewal_profiles);
        let removed_seasonal_states = removed_any(&mut self.removed_seasonal_states);
        let removed_harvest_work_profiles = removed_any(&mut self.removed_harvest_work_profiles);
        let removed_storage_summaries = removed_any(&mut self.removed_storage_summaries);
        let removed_spoilage_trackers = removed_any(&mut self.removed_spoilage_trackers);
        let removed_unlock_states = removed_any(&mut self.removed_unlock_states);
        let removed_labor_priorities = removed_any(&mut self.removed_labor_priorities);
        let removed_growth_statuses = removed_any(&mut self.removed_growth_statuses);
        let removed_build_queues = removed_any(&mut self.removed_build_queues);
        let removed_resource_targets = removed_any(&mut self.removed_resource_targets);
        let removed_citizens = removed_any(&mut self.removed_citizens);
        let removed_citizen_life_stages = removed_any(&mut self.removed_citizen_life_stages);
        let removed_current_intentions = removed_any(&mut self.removed_current_intentions);
        let removed_inventories = removed_any(&mut self.removed_inventories);
        let removed_life_states = removed_any(&mut self.removed_life_states);
        let removed_grid_positions = removed_any(&mut self.removed_grid_positions);
        let removed_public_storage_capacities =
            removed_any(&mut self.removed_public_storage_capacities);
        let removed_storage_accesses = removed_any(&mut self.removed_storage_accesses);
        let removed_buildings = removed_any(&mut self.removed_buildings);
        let removed_construction_sites = removed_any(&mut self.removed_construction_sites);
        let removed_construction_states = removed_any(&mut self.removed_construction_states);
        let removed_construction_targets = removed_any(&mut self.removed_construction_targets);
        let removed_wildlife = removed_any(&mut self.removed_wildlife);
        let removed_wildlife_species = removed_any(&mut self.removed_wildlife_species);
        let removed_death_records = removed_any(&mut self.removed_death_records);

        let jobs = query_has_changes(&self.changed_job_snapshots)
            || removed_belongs_to
            || removed_settlement_jobs
            || removed_claimed_workers
            || removed_job_resource_amounts
            || removed_job_work_amounts
            || removed_job_recipes
            || removed_job_recipe_contexts
            || removed_field_work_steps
            || removed_field_work_cells;

        let harvest_sources = query_has_changes(&self.changed_harvest_roots)
            || query_has_changes(&self.changed_harvest_facets)
            || removed_resource_nodes
            || removed_resource_node_kinds
            || removed_harvest_facets
            || removed_harvest_facet_sets
            || removed_access_requirements
            || removed_renewal_profiles
            || removed_seasonal_states
            || removed_harvest_work_profiles
            || removed_grid_positions;

        let diagnostics = query_has_changes(&self.changed_settlement_diagnostics)
            || query_has_changes(&self.changed_field_diagnostics)
            || query_has_changes(&self.changed_field_job_diagnostics)
            || query_has_changes(&self.changed_citizen_diagnostics)
            || query_has_changes(&self.changed_wildlife_diagnostics)
            || query_has_changes(&self.changed_public_storages)
            || query_has_changes(&self.changed_buildings)
            || query_has_changes(&self.changed_construction_sites)
            || query_has_changes(&self.changed_resource_node_diagnostics)
            || query_has_changes(&self.changed_death_records)
            || removed_belongs_to
            || removed_fields
            || removed_field_crops
            || removed_field_footprints
            || removed_field_lifecycle_stages
            || removed_field_seasonal_work
            || removed_field_harvest_states
            || removed_storage_summaries
            || removed_spoilage_trackers
            || removed_growth_statuses
            || removed_build_queues
            || removed_citizens
            || removed_citizen_life_stages
            || removed_current_intentions
            || removed_inventories
            || removed_life_states
            || removed_grid_positions
            || removed_public_storage_capacities
            || removed_storage_accesses
            || removed_job_blockers
            || removed_buildings
            || removed_construction_sites
            || removed_construction_states
            || removed_construction_targets
            || removed_resource_nodes
            || removed_resource_node_kinds
            || removed_wildlife
            || removed_wildlife_species
            || removed_death_records;

        let management_unlocks =
            query_has_changes(&self.changed_management_unlocks) || removed_unlock_states;
        let management_labor_priorities =
            query_has_changes(&self.changed_management_labor_priorities)
                || removed_labor_priorities;
        let management_resource_targets =
            query_has_changes(&self.changed_management_resource_targets)
                || removed_resource_targets;

        UiFrameRefreshDirtyState {
            active_settlement,
            jobs,
            harvest_sources,
            diagnostics,
            management_unlocks,
            management_labor_priorities,
            management_resource_targets,
        }
    }
}

fn collect_ui_frame_harvest_sources(
    queries: &UiFrameDerivedCollectionQueries,
) -> Vec<HarvestSourceFacetsState> {
    queries
        .resource_node_roots
        .iter()
        .filter_map(|root| {
            queries
                .harvest_source_resolver
                .harvest_source_facets_state(root)
        })
        .collect()
}

fn collect_ui_frame_job_snapshots(queries: &UiFrameDerivedCollectionQueries) -> Vec<JobSnapshot> {
    queries.jobs.collect_job_snapshots()
}

fn collect_ui_frame_derived_collections(
    queries: &UiFrameDerivedCollectionQueries,
) -> UiFrameDerivedCollections {
    UiFrameDerivedCollections {
        harvest_sources: collect_ui_frame_harvest_sources(queries),
        job_snapshots: collect_ui_frame_job_snapshots(queries),
        management_build_context: None,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UiFrameRefreshPlan {
    pub summary: UiFrameRefreshSummary,
    pub active_settlement: Option<ActiveSettlementContext>,
    pub selected_inspection: SelectedInspectionProjection,
    pub game_time: GameTime,
    pub game_time_config: GameTimeConfig,
    pub simulation_speed: super::diagnostics::SimulationSpeedDiagnostics,
    pub management_build_context: Option<BuildHudContext>,
    pub full_diagnostics_refresh: bool,
}

pub fn collect_active_settlement_context(
    queries: &ActiveSettlementSelectionQueries,
) -> Option<ActiveSettlementContext> {
    queries
        .settlements
        .iter()
        .next()
        .map(ActiveSettlementContext::new)
}

fn collect_ui_frame_hud_settlement_inputs(
    queries: &UiFrameHudQueries,
    active_settlement: Option<ActiveSettlementContext>,
) -> (
    Option<SettlementUnlockState>,
    Option<SettlementLaborPriorities>,
    Option<SettlementResourceTargets>,
) {
    active_settlement
        .map(ActiveSettlementContext::entity)
        .and_then(|entity| queries.settlements.get(entity).ok())
        .map(|(unlocks, priorities, targets)| {
            (unlocks.cloned(), priorities.cloned(), targets.cloned())
        })
        .unwrap_or((None, None, None))
}

fn collect_ui_frame_management_build_context(
    queries: &UiFrameHudQueries,
    active_settlement: Option<ActiveSettlementContext>,
) -> Option<BuildHudContext> {
    let settlement = active_settlement.map(ActiveSettlementContext::entity);
    let unlock_state = collect_ui_frame_hud_settlement_inputs(queries, active_settlement).0;
    collect_build_hud_context(
        queries.build_placement.as_deref(),
        queries.field_designation.as_deref(),
        queries.ui_state.as_deref(),
        unlock_state,
        settlement,
    )
}

fn collect_ui_frame_management_hud_projection(
    queries: &UiFrameHudQueries,
    diagnostics: &SettlementDiagnosticsSnapshot,
    active_settlement: Option<ActiveSettlementContext>,
) -> ManagementHudProjection {
    let settlement = active_settlement.map(ActiveSettlementContext::entity);
    let (unlock_state, labor_priorities, resource_targets) =
        collect_ui_frame_hud_settlement_inputs(queries, active_settlement);

    collect_management_hud_projection(
        ManagementHudProjectionInputs {
            diagnostics,
            build_placement: queries.build_placement.as_deref(),
            field_designation: queries.field_designation.as_deref(),
            ui_state: queries.ui_state.as_deref(),
            settlement,
            unlock_state,
            labor_priorities,
            resource_targets,
        },
        ManagementHudCatalogs {
            construction_catalog: queries.construction_catalog.as_deref(),
            crop_catalog: queries.crop_catalog.as_deref(),
            recipe_catalog: &queries.recipe_catalog,
            resource_catalog: &queries.resource_catalog,
        },
    )
}

fn collect_ui_frame_hud_text_bindings(
    queries: &UiFrameHudQueries,
    diagnostics: &SettlementDiagnosticsSnapshot,
    game_time: &GameTime,
    management: &ManagementHudProjection,
) -> UiHudTextBindings {
    collect_ui_hud_text_bindings(
        diagnostics,
        game_time,
        &queries.resource_catalog,
        management,
    )
}

fn collect_ui_frame_hud_projection(
    queries: &UiFrameHudQueries,
    diagnostics: &SettlementDiagnosticsSnapshot,
    active_settlement: Option<ActiveSettlementContext>,
    game_time: &GameTime,
) -> (UiHudProjection, Option<BuildHudContext>) {
    let management_build_context =
        collect_ui_frame_management_build_context(queries, active_settlement);
    let management =
        collect_ui_frame_management_hud_projection(queries, diagnostics, active_settlement);
    let text = collect_ui_frame_hud_text_bindings(queries, diagnostics, game_time, &management);

    (
        UiHudProjection { text, management },
        management_build_context,
    )
}

pub fn collect_ui_frame_read_model(queries: &UiFrameReadModelQueries) -> UiFrameReadModel {
    let active_settlement = collect_active_settlement_context(&queries.active_settlement);
    let settlement = active_settlement.map(ActiveSettlementContext::entity);
    let selected_inspection = queries.selection.collect_selected_inspection_projection();
    let mut derived = collect_ui_frame_derived_collections(&queries.derived);
    let game_time = queries.game_time.as_deref().copied().unwrap_or_default();
    let game_time_config = queries
        .game_time_config
        .as_deref()
        .copied()
        .unwrap_or_default();
    let diagnostics = collect_settlement_diagnostics_snapshot_with_harvest_sources(
        &queries.diagnostics,
        settlement,
        derived.harvest_sources.as_slice(),
    );
    let (hud, management_build_context) =
        collect_ui_frame_hud_projection(&queries.hud, &diagnostics, active_settlement, &game_time);
    derived.management_build_context = management_build_context;

    UiFrameReadModel {
        active_settlement,
        selected_inspection,
        diagnostics,
        game_time,
        game_time_config,
        hud,
        derived,
    }
}

pub fn compute_ui_frame_refresh_plan(
    queries: &UiFrameReadModelQueries,
    dirty: &mut UiFrameReadModelDirtyQueries,
    current: &UiFrameReadModel,
) -> UiFrameRefreshPlan {
    let dirty_state = dirty.snapshot();
    let ui_state_changed = queries
        .selection
        .ui_state
        .as_ref()
        .is_some_and(|state| state.is_changed());
    let active_settlement = if dirty_state.active_settlement {
        collect_active_settlement_context(&queries.active_settlement)
    } else {
        current.active_settlement
    };
    let selected_inspection = queries
        .selection
        .selected_inspection_projection(current.selected_inspection, ui_state_changed);
    let game_time = queries.game_time.as_deref().copied().unwrap_or_default();
    let game_time_config = queries
        .game_time_config
        .as_deref()
        .copied()
        .unwrap_or_default();
    let simulation_speed = queries.diagnostics.simulation_speed();
    let build_placement_changed = queries
        .hud
        .build_placement
        .as_ref()
        .is_some_and(|state| state.is_changed());

    let active_settlement_changed = current.active_settlement != active_settlement;
    let selected_inspection_changed = current.selected_inspection != selected_inspection;
    let game_time_changed = current.game_time != game_time;
    let game_time_config_changed = current.game_time_config != game_time_config;
    let simulation_speed_changed = current.diagnostics.simulation_speed != simulation_speed;
    let unlock_state_changed = active_settlement_changed || dirty_state.management_unlocks;
    let labor_priorities_changed =
        active_settlement_changed || dirty_state.management_labor_priorities;
    let resource_targets_changed =
        active_settlement_changed || dirty_state.management_resource_targets;
    let diagnostics_inputs_changed = active_settlement_changed
        || dirty_state.harvest_sources
        || dirty_state.diagnostics
        || dirty_state.management_unlocks
        || dirty_state.management_labor_priorities
        || dirty_state.management_resource_targets;
    let build_context_inputs_changed =
        unlock_state_changed || ui_state_changed || build_placement_changed;
    let management_build_context = if build_context_inputs_changed {
        collect_ui_frame_management_build_context(&queries.hud, active_settlement)
    } else {
        current.derived.management_build_context.clone()
    };
    let inspection_job_snapshots_needed = dirty_state.jobs
        && (current.selected_inspection.selected_entity().is_some()
            || selected_inspection.selected_entity().is_some());
    let inspection_selection_requires_job_snapshots =
        selected_inspection_changed && selected_inspection.selected_entity().is_some();
    let diagnostics_refreshed = diagnostics_inputs_changed || game_time_changed;
    let management_actions_refreshed =
        current.derived.management_build_context != management_build_context;
    let management_values_refreshed = labor_priorities_changed || resource_targets_changed;
    let management_summaries_refreshed = diagnostics_refreshed;
    let hud_text_refreshed =
        diagnostics_refreshed || simulation_speed_changed || management_actions_refreshed;

    UiFrameRefreshPlan {
        summary: UiFrameRefreshSummary {
            selected_inspection_changed,
            game_time_changed,
            game_time_config_changed,
            simulation_speed_changed,
            job_snapshots_refreshed: inspection_job_snapshots_needed
                || inspection_selection_requires_job_snapshots,
            harvest_sources_refreshed: dirty_state.harvest_sources,
            diagnostics_refreshed,
            management_actions_refreshed,
            management_values_refreshed,
            management_summaries_refreshed,
            hud_text_refreshed,
        },
        active_settlement,
        selected_inspection,
        game_time,
        game_time_config,
        simulation_speed,
        management_build_context,
        full_diagnostics_refresh: diagnostics_inputs_changed,
    }
}

pub fn refresh_ui_frame_selection_projection(
    plan: &UiFrameRefreshPlan,
    mut ui_frame: ResMut<UiFrameReadModel>,
) -> UiFrameRefreshSummary {
    if !plan.summary.selected_inspection_changed {
        return UiFrameRefreshSummary::default();
    }

    if ui_frame.selected_inspection != plan.selected_inspection {
        ui_frame.selected_inspection = plan.selected_inspection;
    }

    UiFrameRefreshSummary {
        selected_inspection_changed: true,
        ..default()
    }
}

pub fn refresh_ui_frame_inspection_projection(
    plan: &UiFrameRefreshPlan,
    queries: UiFrameReadModelQueries,
    mut ui_frame: ResMut<UiFrameReadModel>,
) -> UiFrameRefreshSummary {
    if !plan.summary.job_snapshots_refreshed {
        return UiFrameRefreshSummary::default();
    }

    let next_job_snapshots = collect_ui_frame_job_snapshots(&queries.derived);
    if ui_frame.derived.job_snapshots != next_job_snapshots {
        ui_frame.derived.job_snapshots = next_job_snapshots;
    }

    UiFrameRefreshSummary {
        job_snapshots_refreshed: true,
        ..default()
    }
}

fn refresh_ui_frame_management_hud_sections(
    summary: UiFrameRefreshSummary,
    queries: &UiFrameReadModelQueries,
    management_build_context: Option<&BuildHudContext>,
    active_settlement: Option<ActiveSettlementContext>,
    ui_frame: &mut UiFrameReadModel,
) {
    if summary.management_actions_refreshed {
        ui_frame.hud.management.refresh_action_bindings(
            management_build_context,
            queries.hud.construction_catalog.as_deref(),
            queries.hud.crop_catalog.as_deref(),
            &queries.hud.recipe_catalog,
        );
    }
    if summary.management_values_refreshed {
        let (_, labor_priorities, resource_targets) =
            collect_ui_frame_hud_settlement_inputs(&queries.hud, active_settlement);
        ui_frame
            .hud
            .management
            .refresh_adjustment_values(labor_priorities, resource_targets);
    }

    if summary.management_summaries_refreshed {
        ui_frame
            .hud
            .management
            .refresh_summary_views(&ui_frame.diagnostics);
    }
}

pub fn refresh_ui_frame_settlement_hud_projection(
    plan: &UiFrameRefreshPlan,
    queries: UiFrameReadModelQueries,
    mut ui_frame: ResMut<UiFrameReadModel>,
) -> UiFrameRefreshSummary {
    let summary = UiFrameRefreshSummary {
        game_time_changed: plan.summary.game_time_changed,
        game_time_config_changed: plan.summary.game_time_config_changed,
        simulation_speed_changed: plan.summary.simulation_speed_changed,
        harvest_sources_refreshed: plan.summary.harvest_sources_refreshed,
        diagnostics_refreshed: plan.summary.diagnostics_refreshed,
        management_actions_refreshed: plan.summary.management_actions_refreshed,
        management_values_refreshed: plan.summary.management_values_refreshed,
        management_summaries_refreshed: plan.summary.management_summaries_refreshed,
        hud_text_refreshed: plan.summary.hud_text_refreshed,
        ..default()
    };

    if summary.is_noop() {
        return summary;
    }

    if ui_frame.game_time != plan.game_time {
        ui_frame.game_time = plan.game_time;
    }
    if ui_frame.game_time_config != plan.game_time_config {
        ui_frame.game_time_config = plan.game_time_config;
    }

    if summary.harvest_sources_refreshed {
        let next_harvest_sources = collect_ui_frame_harvest_sources(&queries.derived);
        if ui_frame.derived.harvest_sources != next_harvest_sources {
            ui_frame.derived.harvest_sources = next_harvest_sources;
        }
    }
    if plan.full_diagnostics_refresh {
        let next_diagnostics = collect_settlement_diagnostics_snapshot_with_harvest_sources(
            &queries.diagnostics,
            plan.active_settlement.map(ActiveSettlementContext::entity),
            ui_frame.derived.harvest_sources.as_slice(),
        );
        if ui_frame.diagnostics != next_diagnostics {
            ui_frame.diagnostics = next_diagnostics;
        }
    } else if summary.game_time_changed {
        let (diagnostics, harvest_sources) = {
            let UiFrameReadModel {
                diagnostics,
                derived,
                ..
            } = &mut *ui_frame;
            (diagnostics, derived.harvest_sources.as_slice())
        };
        refresh_settlement_diagnostics_for_game_time_change(
            &queries.diagnostics,
            diagnostics,
            plan.active_settlement.map(ActiveSettlementContext::entity),
            harvest_sources,
        );
    } else if summary.simulation_speed_changed
        && ui_frame.diagnostics.simulation_speed != plan.simulation_speed
    {
        ui_frame.diagnostics.simulation_speed = plan.simulation_speed;
    }
    refresh_ui_frame_management_hud_sections(
        summary,
        &queries,
        plan.management_build_context.as_ref(),
        plan.active_settlement,
        &mut ui_frame,
    );
    if summary.hud_text_refreshed {
        let next_hud_text = collect_ui_frame_hud_text_bindings(
            &queries.hud,
            &ui_frame.diagnostics,
            &plan.game_time,
            &ui_frame.hud.management,
        );
        if ui_frame.hud.text != next_hud_text {
            ui_frame.hud.text = next_hud_text;
        }
    }

    summary
}

fn apply_ui_frame_read_model_refresh(
    queries: UiFrameReadModelQueries,
    mut dirty: UiFrameReadModelDirtyQueries,
    mut ui_frame: ResMut<UiFrameReadModel>,
) -> UiFrameRefreshSummary {
    let plan = {
        let current = &*ui_frame;
        compute_ui_frame_refresh_plan(&queries, &mut dirty, current)
    };
    if plan.summary.is_noop() {
        return plan.summary;
    }

    if ui_frame.active_settlement != plan.active_settlement {
        ui_frame.active_settlement = plan.active_settlement;
    }
    if ui_frame.selected_inspection != plan.selected_inspection {
        ui_frame.selected_inspection = plan.selected_inspection;
    }
    if ui_frame.game_time != plan.game_time {
        ui_frame.game_time = plan.game_time;
    }
    if ui_frame.game_time_config != plan.game_time_config {
        ui_frame.game_time_config = plan.game_time_config;
    }

    if plan.summary.job_snapshots_refreshed {
        let next_job_snapshots = collect_ui_frame_job_snapshots(&queries.derived);
        if ui_frame.derived.job_snapshots != next_job_snapshots {
            ui_frame.derived.job_snapshots = next_job_snapshots;
        }
    }
    if plan.summary.harvest_sources_refreshed {
        let next_harvest_sources = collect_ui_frame_harvest_sources(&queries.derived);
        if ui_frame.derived.harvest_sources != next_harvest_sources {
            ui_frame.derived.harvest_sources = next_harvest_sources;
        }
    }
    if plan.full_diagnostics_refresh {
        let next_diagnostics = collect_settlement_diagnostics_snapshot_with_harvest_sources(
            &queries.diagnostics,
            plan.active_settlement.map(ActiveSettlementContext::entity),
            ui_frame.derived.harvest_sources.as_slice(),
        );
        if ui_frame.diagnostics != next_diagnostics {
            ui_frame.diagnostics = next_diagnostics;
        }
    } else if plan.summary.game_time_changed {
        let (diagnostics, harvest_sources) = {
            let UiFrameReadModel {
                diagnostics,
                derived,
                ..
            } = &mut *ui_frame;
            (diagnostics, derived.harvest_sources.as_slice())
        };
        refresh_settlement_diagnostics_for_game_time_change(
            &queries.diagnostics,
            diagnostics,
            plan.active_settlement.map(ActiveSettlementContext::entity),
            harvest_sources,
        );
    } else if plan.summary.simulation_speed_changed
        && ui_frame.diagnostics.simulation_speed != plan.simulation_speed
    {
        ui_frame.diagnostics.simulation_speed = plan.simulation_speed;
    }
    refresh_ui_frame_management_hud_sections(
        plan.summary,
        &queries,
        plan.management_build_context.as_ref(),
        plan.active_settlement,
        &mut ui_frame,
    );
    if plan.summary.hud_text_refreshed {
        let next_hud_text = collect_ui_frame_hud_text_bindings(
            &queries.hud,
            &ui_frame.diagnostics,
            &plan.game_time,
            &ui_frame.hud.management,
        );
        if ui_frame.hud.text != next_hud_text {
            ui_frame.hud.text = next_hud_text;
        }
    }

    plan.summary
}

pub fn refresh_ui_frame_active_settlement_context(
    queries: ActiveSettlementSelectionQueries,
    mut ui_frame: ResMut<UiFrameReadModel>,
) {
    let next = collect_active_settlement_context(&queries);
    if ui_frame.active_settlement != next {
        ui_frame.active_settlement = next;
    }
}

pub fn refresh_ui_frame_read_model(
    queries: UiFrameReadModelQueries,
    dirty: UiFrameReadModelDirtyQueries,
    ui_frame: ResMut<UiFrameReadModel>,
) {
    let _ = apply_ui_frame_read_model_refresh(queries, dirty, ui_frame);
}

pub fn refresh_ui_frame_read_model_with_summary(
    queries: UiFrameReadModelQueries,
    dirty: UiFrameReadModelDirtyQueries,
    ui_frame: ResMut<UiFrameReadModel>,
) -> UiFrameRefreshSummary {
    apply_ui_frame_read_model_refresh(queries, dirty, ui_frame)
}

#[cfg(test)]
pub fn collect_ui_frame_read_model_from_world(world: &mut World) -> UiFrameReadModel {
    crate::gameplay::ui::testing::ensure_ui_test_bootstrap(world);
    let mut system_state = bevy::ecs::system::SystemState::<UiFrameReadModelQueries>::new(world);
    let queries = system_state.get(world);
    collect_ui_frame_read_model(&queries)
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::{RunSystemOnce, SystemState};

    use super::*;
    use crate::gameplay::farming::FieldCellStates;
    use crate::gameplay::presentation::support::WildlifeExplorationViewState;
    use crate::gameplay::read_model::diagnostics::SettlementFoodCoverageView;
    use crate::gameplay::ui::testing::UiInspectionFixture;

    fn spawn_barley_field(
        world: &mut World,
        settlement: Entity,
        stage: FieldLifecycleStage,
        season: Season,
    ) -> Entity {
        let footprint = FieldFootprint::rectangle(GridRect::new(2, 2, 2, 2));
        world
            .spawn((
                Name::new("Refresh Barley Field"),
                CultivatedField,
                FieldCrop(crate::gameplay::farming::CropId::from_authored_key(
                    "barley",
                )),
                footprint.clone(),
                FieldCellStates::from_footprint(&footprint, season),
                stage,
                FieldSeasonalWorkState::new(season),
                FieldHarvestState::default(),
                BelongsToSettlement(settlement),
            ))
            .id()
    }

    fn refresh_ui_frame_with_persistent_state(
        state: &mut SystemState<(
            UiFrameReadModelQueries,
            UiFrameReadModelDirtyQueries,
            ResMut<UiFrameReadModel>,
        )>,
        world: &mut World,
    ) -> UiFrameRefreshSummary {
        let (queries, dirty, ui_frame) = state.get_mut(world);
        let summary = refresh_ui_frame_read_model_with_summary(queries, dirty, ui_frame);
        state.apply(world);
        summary
    }

    #[test]
    fn frame_read_model_defaults_without_player_settlement() {
        let mut world = World::new();

        let frame = collect_ui_frame_read_model_from_world(&mut world);

        assert!(frame.active_settlement.is_none());
        assert_eq!(
            frame.selected_inspection,
            SelectedInspectionProjection::default()
        );
        assert!(frame.diagnostics.settlement.is_none());
        assert_eq!(frame.game_time, GameTime::default());
        assert_eq!(frame.game_time_config, GameTimeConfig::default());
    }

    #[test]
    fn frame_read_model_collects_player_settlement_snapshot_once() {
        let mut fixture = UiInspectionFixture::new();
        fixture.stock(test_id("sticks"), 7, 5);
        fixture.season(Season::Winter, 0);

        let settlement = fixture.settlement();
        let frame = collect_ui_frame_read_model_from_world(fixture.world_mut());

        assert_eq!(
            frame.active_settlement.map(ActiveSettlementContext::entity),
            Some(settlement)
        );
        assert_eq!(frame.diagnostics.settlement, Some(settlement));
        assert_eq!(frame.game_time.season(), Season::Winter);
        assert!(frame.diagnostics.stock.iter().any(|entry| {
            entry.resource == test_id("sticks") && entry.owned == 7 && entry.fetchable_public == 5
        }));
    }

    #[test]
    fn frame_read_model_caches_job_snapshots_for_inspection() {
        let mut world = World::new();
        let settlement = world.spawn(PlayerControlledSettlement).id();
        let job = world
            .spawn((
                SettlementJob,
                BelongsToSettlement(settlement),
                JobKind::ConstructionWork,
                JobLifecycle::Open,
                JobSource(JobEndpoint::Entity(settlement)),
                JobDestination(JobEndpoint::None),
            ))
            .id();

        let frame = collect_ui_frame_read_model_from_world(&mut world);

        assert_eq!(frame.job_snapshots().len(), 1);
        assert_eq!(frame.job_snapshots()[0].entity, job);
    }

    #[test]
    fn frame_read_model_caches_selected_inspection_projection() {
        let mut fixture = UiInspectionFixture::new();
        let citizen = fixture.citizen("Aster", GridPosition::new(1, 1));
        fixture.select_entity(citizen);

        let frame = collect_ui_frame_read_model_from_world(fixture.world_mut());

        assert_eq!(frame.selected_inspection.selected_entity(), Some(citizen));
        assert_eq!(
            frame.selected_inspection.selected_inspectable(),
            Some(InspectableEntity::Citizen(citizen))
        );
        assert_eq!(frame.selected_inspection.selected_exploration_state(), None);
    }

    #[test]
    fn refresh_ui_frame_read_model_updates_selected_exploration_state_when_visibility_changes() {
        let mut fixture = UiInspectionFixture::new();
        fixture.with_navigation(UVec2::new(8, 8));
        let wildlife = fixture.wildlife(
            WildlifeSpeciesId::from_authored_key("deer"),
            GridPosition::new(6, 7),
        );
        fixture.select_entity(wildlife);
        {
            let world = fixture.world_mut();
            let mut exploration = crate::gameplay::world::WorldExplorationState::default();
            exploration.initialize_map(UVec2::new(8, 8));
            world.insert_resource(exploration);
            world.insert_resource(
                crate::gameplay::world::ExplorationPresentationMode::DebugFullVision,
            );
        }
        let frame = collect_ui_frame_read_model_from_world(fixture.world_mut());
        fixture.world_mut().insert_resource(frame);
        let mut state = SystemState::<(
            UiFrameReadModelQueries,
            UiFrameReadModelDirtyQueries,
            ResMut<UiFrameReadModel>,
        )>::new(fixture.world_mut());

        let _ = refresh_ui_frame_with_persistent_state(&mut state, fixture.world_mut());
        fixture.world_mut().clear_trackers();
        fixture
            .world_mut()
            .resource_mut::<crate::gameplay::world::WorldExplorationState>()
            .set_cell_visible(GridPosition::new(6, 7));

        let summary = refresh_ui_frame_with_persistent_state(&mut state, fixture.world_mut());

        assert!(summary.selected_inspection_changed);
        assert_eq!(
            fixture
                .world_mut()
                .resource::<UiFrameReadModel>()
                .selected_inspection
                .selected_exploration_state(),
            Some(InspectableExplorationState::Wildlife(
                WildlifeExplorationViewState::Visible,
            ))
        );
    }

    #[test]
    fn refresh_ui_frame_read_model_keeps_stable_frames_unchanged() {
        let mut fixture = UiInspectionFixture::new();
        let frame = collect_ui_frame_read_model_from_world(fixture.world_mut());
        let before = frame.clone();
        fixture.world_mut().insert_resource(frame);

        fixture.world_mut().clear_trackers();
        fixture
            .world_mut()
            .run_system_once(refresh_ui_frame_read_model)
            .expect("refresh_ui_frame_read_model");

        let after = fixture.world_mut().resource::<UiFrameReadModel>().clone();
        assert_eq!(before, after);
    }

    #[test]
    fn refresh_ui_frame_read_model_reports_noop_when_inputs_are_unchanged() {
        let mut fixture = UiInspectionFixture::new();
        let frame = collect_ui_frame_read_model_from_world(fixture.world_mut());
        fixture.world_mut().insert_resource(frame);
        let mut state = SystemState::<(
            UiFrameReadModelQueries,
            UiFrameReadModelDirtyQueries,
            ResMut<UiFrameReadModel>,
        )>::new(fixture.world_mut());

        let _ = refresh_ui_frame_with_persistent_state(&mut state, fixture.world_mut());
        fixture.world_mut().clear_trackers();
        let summary = refresh_ui_frame_with_persistent_state(&mut state, fixture.world_mut());

        assert!(summary.is_noop(), "{summary:?}");
    }

    #[test]
    fn refresh_ui_frame_read_model_reuses_static_sections_for_game_time_only_changes() {
        let mut fixture = UiInspectionFixture::new();
        fixture.stock(test_id("berries"), 3, 3);
        let frame = collect_ui_frame_read_model_from_world(fixture.world_mut());
        fixture.world_mut().insert_resource(frame);
        let mut state = SystemState::<(
            UiFrameReadModelQueries,
            UiFrameReadModelDirtyQueries,
            ResMut<UiFrameReadModel>,
        )>::new(fixture.world_mut());

        let _ = refresh_ui_frame_with_persistent_state(&mut state, fixture.world_mut());
        let before = fixture
            .world_mut()
            .resource::<UiFrameReadModel>()
            .diagnostics
            .economy
            .clone()
            .expect("fixture frame should expose economy diagnostics");
        fixture.world_mut().clear_trackers();
        fixture
            .world_mut()
            .insert_resource(GameTime::new(1, Season::Spring, 1, 1));

        let summary = refresh_ui_frame_with_persistent_state(&mut state, fixture.world_mut());

        assert!(summary.game_time_changed);
        assert!(summary.hud_text_refreshed);
        assert!(summary.diagnostics_refreshed);
        assert!(summary.management_summaries_refreshed);
        assert!(!summary.job_snapshots_refreshed);
        assert!(!summary.harvest_sources_refreshed);
        assert!(!summary.management_actions_refreshed);
        assert!(!summary.management_values_refreshed);
        let after = fixture
            .world_mut()
            .resource::<UiFrameReadModel>()
            .diagnostics
            .economy
            .clone()
            .expect("fixture frame should keep economy diagnostics");
        match (before.food, after.food) {
            (
                SettlementFoodCoverageView::Coverage(before_food),
                SettlementFoodCoverageView::Coverage(after_food),
            ) => {
                assert_ne!(before_food.formatted_date, after_food.formatted_date);
            }
            (SettlementFoodCoverageView::Unavailable, SettlementFoodCoverageView::Unavailable) => {}
            (before_food, after_food) => {
                panic!(
                    "time-only refresh should preserve food coverage availability: before={before_food:?} after={after_food:?}"
                );
            }
        }
        assert_eq!(before.source_mix, after.source_mix);
        assert_eq!(before.shortages, after.shortages);
    }

    #[test]
    fn refresh_ui_frame_read_model_refreshes_diagnostics_for_spoilage_changes() {
        let mut fixture = UiInspectionFixture::new();
        fixture.unlock(BASIC_SHELTER);
        let frame = collect_ui_frame_read_model_from_world(fixture.world_mut());
        let before_action = frame
            .hud
            .management
            .action(&management_build_action_id(
                &crate::gameplay::construction::prelude::BuildingContentId::from("tent"),
            ))
            .cloned()
            .expect("fixture should expose tent action bindings");
        fixture.world_mut().insert_resource(frame);
        let mut state = SystemState::<(
            UiFrameReadModelQueries,
            UiFrameReadModelDirtyQueries,
            ResMut<UiFrameReadModel>,
        )>::new(fixture.world_mut());

        let _ = refresh_ui_frame_with_persistent_state(&mut state, fixture.world_mut());
        fixture.world_mut().clear_trackers();
        let settlement = fixture.settlement();
        fixture
            .world_mut()
            .get_mut::<SettlementSpoilageLossTracker>(settlement)
            .expect("fixture settlement should track spoilage losses")
            .record_loss(
                SettlementSpoilageLossCategoryId::from_authored_key("food"),
                3,
                4,
            );

        let summary = refresh_ui_frame_with_persistent_state(&mut state, fixture.world_mut());

        assert!(summary.diagnostics_refreshed);
        assert!(summary.management_summaries_refreshed);
        assert!(!summary.management_actions_refreshed);
        assert!(!summary.management_values_refreshed);
        assert!(!summary.job_snapshots_refreshed);
        assert!(!summary.harvest_sources_refreshed);
        let frame = fixture.world_mut().resource::<UiFrameReadModel>();
        assert_eq!(
            frame.hud.management.action(&management_build_action_id(
                &crate::gameplay::construction::prelude::BuildingContentId::from("tent"),
            ),),
            Some(&before_action)
        );
    }

    #[test]
    fn refresh_ui_frame_read_model_scopes_management_value_refreshes_to_target_changes() {
        let mut fixture = UiInspectionFixture::new();
        fixture.unlock(BASIC_SHELTER);
        fixture.target(test_id("sticks"), 12);
        let frame = collect_ui_frame_read_model_from_world(fixture.world_mut());
        let before_action = frame
            .hud
            .management
            .action(&management_build_action_id(
                &crate::gameplay::construction::prelude::BuildingContentId::from("tent"),
            ))
            .cloned()
            .expect("fixture should expose tent action bindings");
        fixture.world_mut().insert_resource(frame);
        let mut state = SystemState::<(
            UiFrameReadModelQueries,
            UiFrameReadModelDirtyQueries,
            ResMut<UiFrameReadModel>,
        )>::new(fixture.world_mut());

        let _ = refresh_ui_frame_with_persistent_state(&mut state, fixture.world_mut());
        fixture.world_mut().clear_trackers();
        fixture.target(test_id("sticks"), 80);

        let summary = refresh_ui_frame_with_persistent_state(&mut state, fixture.world_mut());

        assert!(summary.diagnostics_refreshed);
        assert!(summary.management_values_refreshed);
        assert!(summary.management_summaries_refreshed);
        assert!(!summary.management_actions_refreshed);
        let frame = fixture.world_mut().resource::<UiFrameReadModel>();
        assert_eq!(
            frame
                .hud
                .management
                .resource_target_value_text(test_id("sticks")),
            "80"
        );
        assert_eq!(
            frame.hud.management.action(&management_build_action_id(
                &crate::gameplay::construction::prelude::BuildingContentId::from("tent"),
            ),),
            Some(&before_action)
        );
    }

    #[test]
    fn refresh_ui_frame_read_model_scopes_management_action_refreshes_to_build_context_changes() {
        let mut fixture = UiInspectionFixture::new();
        fixture.unlock(BASIC_SHELTER);
        let frame = collect_ui_frame_read_model_from_world(fixture.world_mut());
        fixture.world_mut().insert_resource(frame);
        let mut state = SystemState::<(
            UiFrameReadModelQueries,
            UiFrameReadModelDirtyQueries,
            ResMut<UiFrameReadModel>,
        )>::new(fixture.world_mut());

        let _ = refresh_ui_frame_with_persistent_state(&mut state, fixture.world_mut());
        let before_build_status = fixture
            .world_mut()
            .resource::<UiFrameReadModel>()
            .hud
            .management
            .build_status
            .clone();
        let before_target_summary = fixture
            .world_mut()
            .resource::<UiFrameReadModel>()
            .hud
            .management
            .target_summary
            .clone();
        fixture.world_mut().clear_trackers();
        fixture
            .world_mut()
            .insert_resource(State::new(BuildPlacementState::Active(
                crate::gameplay::construction::prelude::BuildingContentId::from("tent"),
            )));

        let summary = refresh_ui_frame_with_persistent_state(&mut state, fixture.world_mut());

        assert!(summary.management_actions_refreshed);
        assert!(!summary.management_values_refreshed);
        assert!(!summary.management_summaries_refreshed);
        assert!(!summary.diagnostics_refreshed);
        assert!(summary.hud_text_refreshed);
        let frame = fixture.world_mut().resource::<UiFrameReadModel>();
        assert_ne!(frame.hud.management.build_status, before_build_status);
        assert_eq!(frame.hud.management.target_summary, before_target_summary);
    }

    #[test]
    fn refresh_ui_frame_read_model_refreshes_diagnostics_for_field_lifecycle_changes() {
        let mut fixture = UiInspectionFixture::new();
        fixture.season(Season::Spring, 0);
        let settlement = fixture.settlement();
        let field = spawn_barley_field(
            fixture.world_mut(),
            settlement,
            FieldLifecycleStage::Prepared,
            Season::Spring,
        );
        let frame = collect_ui_frame_read_model_from_world(fixture.world_mut());
        fixture.world_mut().insert_resource(frame);
        let mut state = SystemState::<(
            UiFrameReadModelQueries,
            UiFrameReadModelDirtyQueries,
            ResMut<UiFrameReadModel>,
        )>::new(fixture.world_mut());

        let _ = refresh_ui_frame_with_persistent_state(&mut state, fixture.world_mut());
        fixture.world_mut().clear_trackers();
        *fixture
            .world_mut()
            .get_mut::<FieldLifecycleStage>(field)
            .expect("field should expose a lifecycle stage") = FieldLifecycleStage::Harvestable;

        let summary = refresh_ui_frame_with_persistent_state(&mut state, fixture.world_mut());

        assert!(summary.diagnostics_refreshed);
        assert!(summary.management_summaries_refreshed);
        assert!(summary.hud_text_refreshed);
        assert!(!summary.management_actions_refreshed);
        assert!(!summary.management_values_refreshed);
        let frame = fixture.world_mut().resource::<UiFrameReadModel>();
        assert_eq!(
            frame
                .diagnostics
                .farming
                .as_ref()
                .expect("field diagnostics should still exist")
                .harvest_ready_fields,
            1
        );
        assert!(frame.hud.text.field_summary.contains("1 harvest-ready"));
    }

    #[test]
    fn refresh_ui_frame_read_model_refreshes_diagnostics_for_field_job_changes() {
        let mut fixture = UiInspectionFixture::new();
        fixture.season(Season::Spring, 0);
        let settlement = fixture.settlement();
        let field = spawn_barley_field(
            fixture.world_mut(),
            settlement,
            FieldLifecycleStage::Prepared,
            Season::Spring,
        );
        let job = fixture.job("Sow Refresh Barley Field", JobKind::FieldWork);
        fixture.world_mut().entity_mut(job).insert((
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(field)),
            JobDestination(JobEndpoint::None),
            FieldWorkStep::Sowing,
        ));
        let frame = collect_ui_frame_read_model_from_world(fixture.world_mut());
        fixture.world_mut().insert_resource(frame);
        let mut state = SystemState::<(
            UiFrameReadModelQueries,
            UiFrameReadModelDirtyQueries,
            ResMut<UiFrameReadModel>,
        )>::new(fixture.world_mut());

        let _ = refresh_ui_frame_with_persistent_state(&mut state, fixture.world_mut());
        fixture.world_mut().clear_trackers();
        *fixture
            .world_mut()
            .get_mut::<JobLifecycle>(job)
            .expect("field job should expose a lifecycle") = JobLifecycle::Blocked;

        let summary = refresh_ui_frame_with_persistent_state(&mut state, fixture.world_mut());

        assert!(summary.diagnostics_refreshed);
        assert!(summary.management_summaries_refreshed);
        assert!(summary.hud_text_refreshed);
        assert!(!summary.management_actions_refreshed);
        assert!(!summary.management_values_refreshed);
    }

    #[test]
    fn refresh_ui_frame_read_model_skips_management_action_refreshes_for_selection_only_changes() {
        let mut fixture = UiInspectionFixture::new();
        fixture.unlock(BASIC_SHELTER);
        let citizen = fixture.citizen("Aster", GridPosition::new(1, 1));
        let frame = collect_ui_frame_read_model_from_world(fixture.world_mut());
        let before_management = frame.hud.management.clone();
        fixture.world_mut().insert_resource(frame);
        let mut state = SystemState::<(
            UiFrameReadModelQueries,
            UiFrameReadModelDirtyQueries,
            ResMut<UiFrameReadModel>,
        )>::new(fixture.world_mut());

        let _ = refresh_ui_frame_with_persistent_state(&mut state, fixture.world_mut());
        fixture.world_mut().clear_trackers();
        fixture.select_entity(citizen);

        let summary = refresh_ui_frame_with_persistent_state(&mut state, fixture.world_mut());

        assert!(summary.selected_inspection_changed);
        assert!(!summary.management_actions_refreshed);
        assert!(!summary.management_values_refreshed);
        assert!(!summary.management_summaries_refreshed);
        assert!(!summary.hud_text_refreshed);
        let frame = fixture.world_mut().resource::<UiFrameReadModel>();
        assert_eq!(frame.hud.management, before_management);
    }

    #[test]
    fn refresh_ui_frame_read_model_skips_job_snapshot_refreshes_without_selected_inspection() {
        let mut fixture = UiInspectionFixture::new();
        let frame = collect_ui_frame_read_model_from_world(fixture.world_mut());
        fixture.world_mut().insert_resource(frame);
        let mut state = SystemState::<(
            UiFrameReadModelQueries,
            UiFrameReadModelDirtyQueries,
            ResMut<UiFrameReadModel>,
        )>::new(fixture.world_mut());

        let _ = refresh_ui_frame_with_persistent_state(&mut state, fixture.world_mut());
        fixture.world_mut().clear_trackers();
        let settlement = fixture.settlement();
        fixture.world_mut().spawn((
            SettlementJob,
            BelongsToSettlement(settlement),
            JobKind::ConstructionWork,
            JobLifecycle::Open,
            JobSource(JobEndpoint::Entity(settlement)),
            JobDestination(JobEndpoint::None),
        ));

        let summary = refresh_ui_frame_with_persistent_state(&mut state, fixture.world_mut());

        assert!(!summary.job_snapshots_refreshed);
        assert!(
            fixture
                .world_mut()
                .resource::<UiFrameReadModel>()
                .job_snapshots()
                .is_empty()
        );
    }

    #[test]
    fn refresh_ui_frame_read_model_reclassifies_selected_inspection_when_entity_kind_changes() {
        let mut fixture = UiInspectionFixture::new();
        let settlement = fixture.settlement();
        let selected = fixture
            .world_mut()
            .spawn(crate::gameplay::settlement::BuildingPlaceholderBundle::new(
                settlement,
            ))
            .id();
        fixture.select_entity(selected);
        let frame = collect_ui_frame_read_model_from_world(fixture.world_mut());
        fixture.world_mut().insert_resource(frame);
        let mut state = SystemState::<(
            UiFrameReadModelQueries,
            UiFrameReadModelDirtyQueries,
            ResMut<UiFrameReadModel>,
        )>::new(fixture.world_mut());

        let _ = refresh_ui_frame_with_persistent_state(&mut state, fixture.world_mut());
        fixture.world_mut().clear_trackers();
        let mut entity = fixture.world_mut().entity_mut(selected);
        entity.remove::<crate::gameplay::construction::prelude::BuildingPlaceholder>();
        entity.insert(crate::gameplay::construction::prelude::ConstructionSite);

        let summary = refresh_ui_frame_with_persistent_state(&mut state, fixture.world_mut());

        assert!(summary.selected_inspection_changed);
        assert_eq!(
            fixture
                .world_mut()
                .resource::<UiFrameReadModel>()
                .selected_inspection
                .selected_inspectable(),
            Some(InspectableEntity::ConstructionSite(selected))
        );
    }
}
