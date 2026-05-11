use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::time::{Duration, Instant};

use strum::{Display, EnumCount, EnumIter, IntoEnumIterator, IntoStaticStr};

use crate::gameplay::construction::components::{
    ActiveWorkstationWorkers, PublicStorageCapacity, WorkstationStationStockPolicy,
};
use crate::gameplay::construction::lifecycle::{ConstructionSiteSnapshot, ConstructionSiteView};
use crate::gameplay::construction::workstation::{
    WorkstationBufferEntities, WorkstationWorkbenchQueries,
};
use crate::gameplay::farming::{
    CropCatalog, CropDefinition, CropId, CropWorkKind, CultivatedField, FieldCrop, FieldFootprint,
    FieldHarvestState, FieldLifecycleStage, FieldSeasonalWorkState, next_field_work_step,
};
use crate::prelude::*;

mod construction;

mod demand;

mod desired;

mod field;

mod forestry;

mod gathering;

pub mod harvest_actionability;

mod reconcile;

mod storage;

mod workstations;

pub mod prelude;
pub use demand::{
    ResourceSink, SeedDemandChainContext, SeedDemandFieldRow, build_food_demand_snapshot,
    build_protected_seed_amounts, build_seed_demand_snapshot,
};

use construction::{sync_construction_supply_jobs, sync_construction_work_jobs};
use field::{
    cancel_stale_field_work_jobs, mark_dirty_field_work_settlements_from_live_job_divergence,
    sync_field_work_jobs,
};
use forestry::{mark_dirty_forestry_jobs_from_world_changes, sync_forestry_jobs};
use gathering::{
    mark_dirty_gathering_demand_from_world_changes, sync_harvest_jobs, sync_hunt_jobs,
};
use prelude::*;
use storage::sync_public_storage_haul_jobs;
use workstations::execution::sync_recipe_execution_jobs;
use workstations::input::sync_workstation_input_jobs;
use workstations::output::sync_workstation_output_jobs;
use workstations::planner::{
    SettlementPlanningInput, SettlementWorkstationSnapshot, SortedWorkstation,
    WorkstationPlanningContextData, WorkstationSnapshotContext,
};

use crate::gameplay::SimulationCadenceDiagnostics;
use crate::gameplay::construction::BuildingPromoted;
use crate::gameplay::jobs::demand::{
    FoodDemandSnapshot, SeedDemandSnapshot, derive_target_deficits,
};
use crate::gameplay::settlement::queue_jobs_planning_inputs_dirty_entities;
use crate::gameplay::settlement::{
    FoodAvailabilityWorkstationSnapshot, JobsPlanningInputDirtySettlements, SettlementMembers,
};
use crate::gameplay::testing::performance::{
    AppPerformanceCollector, PerfTimingScope, PerformanceCollector,
    profiling_trace_features_enabled,
};
use crate::gameplay::world::{GameTimeDuration, WORLD_CALENDAR};

const JOBS_PLANNING_SNAPSHOT_GROUP: &str = "JobsPlanningSnapshot";
const JOBS_CLAIM_CONSISTENCY_REPAIR_GROUP: &str = "JobsClaimConsistencyRepair";
const JOBS_HARVEST_SYNC_GROUP: &str = "JobsHarvestSync";
const JOBS_HUNT_SYNC_GROUP: &str = "JobsHuntSync";
const JOBS_FORESTRY_SYNC_GROUP: &str = "JobsForestrySync";
const JOBS_FIELD_WORK_SYNC_GROUP: &str = "JobsFieldWorkSync";
const JOBS_PUBLIC_STORAGE_HAUL_SYNC_GROUP: &str = "JobsPublicStorageHaulSync";
const JOBS_CONSTRUCTION_SUPPLY_SYNC_GROUP: &str = "JobsConstructionSupplySync";
const JOBS_WORKSTATION_INPUT_SYNC_GROUP: &str = "JobsWorkstationInputSync";
const JOBS_CONSTRUCTION_WORK_SYNC_GROUP: &str = "JobsConstructionWorkSync";
const JOBS_RECIPE_EXECUTION_SYNC_GROUP: &str = "JobsRecipeExecutionSync";
const JOBS_WORKSTATION_OUTPUT_SYNC_GROUP: &str = "JobsWorkstationOutputSync";

pub struct JobsPlugin;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JobsPhase {
    PlanningSnapshot,
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JobsFixedSet {
    PlanningCacheRefresh,
    ClaimConsistencyRepair,
    BlockedWakeups,
    GatheringDemandDirtying,
    HarvestRefresh,
    HuntRefresh,
    ForestryRefresh,
    FieldWorkRefresh,
    TransferPlanningDirtying,
    PublicStorageHaulRefresh,
    ConstructionSupplyRefresh,
    WorkstationInputRefresh,
    ConstructionWorkRefresh,
    RecipeExecutionRefresh,
    WorkstationOutputRefresh,
    ClaimConsistencyRepairFollowup,
}

#[derive(Resource, Default)]
struct JobsPlanningRefreshSystemTimingState {
    planning_cache_refresh_started_at: Option<Instant>,
    sync_dirty_inputs_started_at: Option<Instant>,
    sync_dirty_inputs_duration: Duration,
    refresh_dirty_snapshot_started_at: Option<Instant>,
    refresh_dirty_snapshot_duration: Duration,
}

fn record_jobs_perf_counter(
    perf_collector: Option<&PerformanceCollector>,
    group: &str,
    counter: &str,
    amount: u64,
) {
    if let Some(perf_collector) = perf_collector {
        perf_collector.record_counter(group, counter, amount);
    }
}

fn increment_jobs_perf_counter(
    perf_collector: Option<&PerformanceCollector>,
    group: &str,
    counter: &str,
) {
    if let Some(perf_collector) = perf_collector {
        perf_collector.increment_counter(group, counter);
    }
}

fn jobs_perf_scope(
    perf_collector: Option<&PerformanceCollector>,
    group: &str,
    name: &str,
) -> PerfTimingScope {
    PerfTimingScope::start_with_collector(perf_collector, group, name)
}

fn with_jobs_perf_scope<T>(
    perf_collector: Option<&PerformanceCollector>,
    name: &str,
    build: impl FnOnce() -> T,
) -> T {
    let _scope = jobs_perf_scope(perf_collector, JOBS_PLANNING_SNAPSHOT_GROUP, name);
    build()
}

fn begin_sync_dirty_jobs_planning_input_cache_system_timing(
    mut timing_state: ResMut<JobsPlanningRefreshSystemTimingState>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
) {
    timing_state.sync_dirty_inputs_started_at = perf_collector.as_ref().map(|_| Instant::now());
}

fn end_sync_dirty_jobs_planning_input_cache_system_timing(
    mut timing_state: ResMut<JobsPlanningRefreshSystemTimingState>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
) {
    let Some(started_at) = timing_state.sync_dirty_inputs_started_at.take() else {
        return;
    };
    let duration = started_at.elapsed();
    timing_state.sync_dirty_inputs_duration = timing_state
        .sync_dirty_inputs_duration
        .saturating_add(duration);
    if let Some(perf_collector) = perf_collector.as_ref() {
        perf_collector.0.record_duration(
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "sync_dirty_inputs_system",
            duration,
        );
    }
}

fn begin_refresh_dirty_jobs_planning_snapshot_system_timing(
    mut timing_state: ResMut<JobsPlanningRefreshSystemTimingState>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
) {
    timing_state.refresh_dirty_snapshot_started_at =
        perf_collector.as_ref().map(|_| Instant::now());
}

fn end_refresh_dirty_jobs_planning_snapshot_system_timing(
    mut timing_state: ResMut<JobsPlanningRefreshSystemTimingState>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
) {
    let Some(started_at) = timing_state.refresh_dirty_snapshot_started_at.take() else {
        return;
    };
    let duration = started_at.elapsed();
    timing_state.refresh_dirty_snapshot_duration = timing_state
        .refresh_dirty_snapshot_duration
        .saturating_add(duration);
    if let Some(perf_collector) = perf_collector.as_ref() {
        perf_collector.0.record_duration(
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "refresh_dirty_snapshot_system",
            duration,
        );
    }
}

fn begin_jobs_planning_cache_refresh_phase_timing(
    mut timing_state: ResMut<JobsPlanningRefreshSystemTimingState>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
) {
    timing_state.planning_cache_refresh_started_at =
        perf_collector.as_ref().map(|_| Instant::now());
    timing_state.sync_dirty_inputs_duration = Duration::default();
    timing_state.refresh_dirty_snapshot_duration = Duration::default();
}

fn end_jobs_planning_cache_refresh_phase_timing(
    mut timing_state: ResMut<JobsPlanningRefreshSystemTimingState>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
) {
    let Some(started_at) = timing_state.planning_cache_refresh_started_at.take() else {
        return;
    };
    let duration = started_at.elapsed();
    let attributed_duration = timing_state
        .sync_dirty_inputs_duration
        .saturating_add(timing_state.refresh_dirty_snapshot_duration);
    let residual_duration = duration.saturating_sub(attributed_duration);
    if let Some(perf_collector) = perf_collector.as_ref() {
        perf_collector.0.record_duration(
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "planning_cache_refresh_phase",
            duration,
        );
        perf_collector.0.record_duration(
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "planning_cache_refresh_residual",
            residual_duration,
        );
    }
}

fn clone_or_load_recipe_catalog(
    recipe_catalog: Option<&RecipeCatalog>,
    resource_catalog: &ResourceCatalog,
    perf_collector: Option<&PerformanceCollector>,
    metric_group: &str,
    fallback_message: &'static str,
) -> RecipeCatalog {
    if let Some(recipe_catalog) = recipe_catalog {
        return recipe_catalog.clone();
    }

    increment_jobs_perf_counter(
        perf_collector,
        metric_group,
        "recipe_catalog_fallback_loads",
    );
    RecipeCatalog::load_from_assets(resource_catalog).expect(fallback_message)
}

fn record_job_sync_run(
    perf_collector: Option<&PerformanceCollector>,
    metric_group: &str,
    dirty_settlement_count: usize,
    desired_job_count: usize,
) {
    increment_jobs_perf_counter(perf_collector, metric_group, "runs");
    record_jobs_perf_counter(
        perf_collector,
        metric_group,
        "dirty_settlements_total",
        saturating_usize_to_u64(dirty_settlement_count),
    );
    record_jobs_perf_counter(
        perf_collector,
        metric_group,
        "desired_jobs_total",
        saturating_usize_to_u64(desired_job_count),
    );
}

fn saturating_usize_to_u64(value: usize) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

impl Plugin for JobsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<JobsPlanningSnapshot>()
            .init_resource::<JobsPlanningSnapshotFragmentRevisions>()
            .init_resource::<JobsPlanningInputCache>()
            .init_resource::<PreparedJobsPlanningDirtySettlements>()
            .init_resource::<JobsPlanningRefreshSystemTimingState>()
            .init_resource::<DirtySettlementJobFamilies>()
            .configure_sets(
                Update,
                JobsPhase::PlanningSnapshot.in_set(GameplayFrameSet::JobsBridge),
            )
            .configure_sets(
                FixedUpdate,
                JobsFixedSet::ClaimConsistencyRepair
                    .after(crate::gameplay::GameplaySimulationSet::Settlement)
                    .before(crate::gameplay::ai::AiFixedSet::Decide),
            )
            .configure_sets(
                FixedUpdate,
                JobsFixedSet::ClaimConsistencyRepairFollowup
                    .after(JobsFixedSet::WorkstationOutputRefresh),
            )
            .configure_sets(
                FixedUpdate,
                (
                    JobsFixedSet::PlanningCacheRefresh
                        .after(crate::gameplay::settlement::SettlementDirtyFlagSet::PlanningInputs),
                    JobsFixedSet::BlockedWakeups,
                    JobsFixedSet::GatheringDemandDirtying,
                    JobsFixedSet::HarvestRefresh,
                    JobsFixedSet::HuntRefresh,
                    JobsFixedSet::ForestryRefresh,
                    JobsFixedSet::FieldWorkRefresh,
                    JobsFixedSet::TransferPlanningDirtying,
                    JobsFixedSet::PublicStorageHaulRefresh,
                    JobsFixedSet::ConstructionSupplyRefresh,
                    JobsFixedSet::WorkstationInputRefresh,
                    JobsFixedSet::ConstructionWorkRefresh,
                    JobsFixedSet::RecipeExecutionRefresh,
                    JobsFixedSet::WorkstationOutputRefresh,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                initialize_jobs_planning_snapshot_if_empty.in_set(JobsPhase::PlanningSnapshot),
            )
            .add_systems(
                FixedUpdate,
                mark_dirty_jobs_planning_inputs_from_field_season_changes
                    .before(begin_jobs_planning_cache_refresh_phase_timing)
                    .in_set(JobsFixedSet::PlanningCacheRefresh),
            )
            .add_systems(
                FixedUpdate,
                (
                    begin_jobs_planning_cache_refresh_phase_timing,
                    begin_sync_dirty_jobs_planning_input_cache_system_timing,
                    sync_dirty_jobs_planning_input_cache,
                    end_sync_dirty_jobs_planning_input_cache_system_timing,
                    begin_refresh_dirty_jobs_planning_snapshot_system_timing,
                    refresh_dirty_jobs_planning_snapshot,
                    end_refresh_dirty_jobs_planning_snapshot_system_timing,
                    end_jobs_planning_cache_refresh_phase_timing,
                )
                    .chain()
                    .run_if(pending_jobs_planning_refresh)
                    .in_set(JobsFixedSet::PlanningCacheRefresh),
            )
            .add_systems(
                FixedUpdate,
                repair_job_claim_consistency.in_set(JobsFixedSet::ClaimConsistencyRepair),
            )
            .add_systems(
                FixedUpdate,
                repair_job_claim_consistency.in_set(JobsFixedSet::ClaimConsistencyRepairFollowup),
            )
            .add_systems(
                FixedUpdate,
                wake_blocked_jobs_from_navigation_changes.in_set(JobsFixedSet::BlockedWakeups),
            )
            .add_systems(
                FixedUpdate,
                (
                    mark_dirty_gathering_demand_from_world_changes,
                    mark_dirty_forestry_jobs_from_world_changes,
                )
                    .chain()
                    .in_set(JobsFixedSet::GatheringDemandDirtying),
            )
            .add_systems(
                FixedUpdate,
                (sync_harvest_jobs, clear_dirty_harvest_settlements)
                    .chain()
                    .after(mark_dirty_gathering_demand_from_world_changes)
                    .run_if(pending_harvest_job_refresh)
                    .in_set(JobsFixedSet::HarvestRefresh),
            )
            .add_systems(
                FixedUpdate,
                (sync_hunt_jobs, clear_dirty_hunt_settlements)
                    .chain()
                    .after(mark_dirty_gathering_demand_from_world_changes)
                    .run_if(pending_hunt_job_refresh)
                    .in_set(JobsFixedSet::HuntRefresh),
            )
            .add_systems(
                FixedUpdate,
                (sync_forestry_jobs, clear_dirty_forestry_settlements)
                    .chain()
                    .after(mark_dirty_forestry_jobs_from_world_changes)
                    .run_if(pending_forestry_refresh)
                    .in_set(JobsFixedSet::ForestryRefresh),
            )
            .add_systems(
                FixedUpdate,
                mark_dirty_field_work_settlements_from_live_job_divergence
                    .before(cancel_stale_field_work_jobs)
                    .in_set(JobsFixedSet::FieldWorkRefresh),
            )
            .add_systems(
                FixedUpdate,
                (
                    cancel_stale_field_work_jobs,
                    sync_field_work_jobs,
                    clear_dirty_field_work_settlements,
                )
                    .chain()
                    .run_if(pending_field_work_refresh)
                    .in_set(JobsFixedSet::FieldWorkRefresh),
            )
            .add_systems(
                FixedUpdate,
                storage::mark_dirty_transfer_planning_from_haul_source_changes
                    .in_set(JobsFixedSet::TransferPlanningDirtying),
            )
            .add_systems(
                FixedUpdate,
                (
                    sync_public_storage_haul_jobs,
                    clear_dirty_public_storage_haul_settlements,
                )
                    .chain()
                    .after(storage::mark_dirty_transfer_planning_from_haul_source_changes)
                    .run_if(pending_public_storage_haul_refresh)
                    .in_set(JobsFixedSet::PublicStorageHaulRefresh),
            )
            .add_systems(
                FixedUpdate,
                (
                    sync_construction_supply_jobs,
                    clear_dirty_construction_supply_settlements,
                )
                    .chain()
                    .after(storage::mark_dirty_transfer_planning_from_haul_source_changes)
                    .run_if(pending_construction_supply_refresh)
                    .in_set(JobsFixedSet::ConstructionSupplyRefresh),
            )
            .add_systems(
                FixedUpdate,
                (
                    sync_workstation_input_jobs,
                    clear_dirty_workstation_input_settlements,
                )
                    .chain()
                    .after(storage::mark_dirty_transfer_planning_from_haul_source_changes)
                    .run_if(pending_workstation_input_refresh)
                    .in_set(JobsFixedSet::WorkstationInputRefresh),
            )
            .add_systems(
                FixedUpdate,
                cancel_promoted_site_construction_jobs
                    .before(sync_construction_work_jobs)
                    .in_set(JobsFixedSet::ConstructionWorkRefresh),
            )
            .add_systems(
                FixedUpdate,
                (
                    sync_construction_work_jobs,
                    clear_dirty_construction_work_settlements,
                )
                    .chain()
                    .run_if(pending_construction_work_refresh)
                    .in_set(JobsFixedSet::ConstructionWorkRefresh),
            )
            .add_systems(
                FixedUpdate,
                (
                    sync_recipe_execution_jobs,
                    clear_dirty_recipe_execution_settlements,
                )
                    .chain()
                    .run_if(pending_recipe_execution_refresh)
                    .in_set(JobsFixedSet::RecipeExecutionRefresh),
            )
            .add_systems(
                FixedUpdate,
                (
                    sync_workstation_output_jobs,
                    clear_dirty_workstation_output_settlements,
                )
                    .chain()
                    .run_if(pending_workstation_output_refresh)
                    .in_set(JobsFixedSet::WorkstationOutputRefresh),
            );
    }
}

fn cancel_promoted_site_construction_jobs(
    mut commands: Commands,
    mut promoted: MessageReader<BuildingPromoted>,
    mut jobs: Query<
        (
            Entity,
            &JobKind,
            &mut JobLifecycle,
            &JobSource,
            &JobDestination,
        ),
        With<SettlementJob>,
    >,
) {
    let promoted_entities = promoted
        .read()
        .map(|message| message.entity)
        .collect::<BTreeSet<_>>();
    if promoted_entities.is_empty() {
        return;
    }

    for (job, kind, mut lifecycle, source, destination) in &mut jobs {
        if lifecycle.is_terminal()
            || !matches!(
                *kind,
                JobKind::ConstructionWork | JobKind::HaulToConstruction
            )
        {
            continue;
        }

        let references_promoted_site = matches!(
            source.0,
            JobEndpoint::Entity(site) if promoted_entities.contains(&site)
        ) || matches!(
            destination.0,
            JobEndpoint::Entity(site) if promoted_entities.contains(&site)
        );
        if !references_promoted_site {
            continue;
        }

        cancel_job(&mut commands, job, &mut lifecycle);
        commands.entity(job).remove::<JobAssignedWorker>();
    }
}

#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub struct JobsPlanningSnapshot {
    pub settlements: HashMap<Entity, SettlementJobsPlanningSnapshot>,
}

/// Per-fragment revision numbers for a single settlement's planning input cache entry.
/// Each field increments independently when that fragment's data changes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct SettlementPlanningInputFragmentRevisions {
    /// position, resource_targets, labor_priorities, unlock_state
    tuning: u64,
    /// citizens list, living_workers, living_population
    workforce: u64,
    /// has_public_storage, public_amounts, available capacity, summary (SettlementStorageSummary)
    public_storage: u64,
    /// current season and field rows used to derive seed demand and field-work planning
    fields: u64,
    /// outstanding_construction, construction_sites
    construction: u64,
    /// sorted_workstations (raw list before snapshot derivation)
    workstation: u64,
}

/// Tracks which fragment revisions were last used to build each settlement's snapshot.
/// A noop settlement is one where all fragment revisions match the last-built revisions.
#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
struct JobsPlanningSnapshotFragmentRevisions {
    settlements: HashMap<Entity, SettlementPlanningInputFragmentRevisions>,
}

impl JobsPlanningSnapshotFragmentRevisions {
    fn settlement(&self, settlement: Entity) -> Option<SettlementPlanningInputFragmentRevisions> {
        self.settlements.get(&settlement).copied()
    }

    fn replace_settlements(
        &mut self,
        settlements: impl IntoIterator<Item = (Entity, SettlementPlanningInputFragmentRevisions)>,
    ) {
        self.settlements.clear();
        self.settlements.extend(settlements);
    }

    fn insert_settlement(
        &mut self,
        settlement: Entity,
        revisions: SettlementPlanningInputFragmentRevisions,
    ) {
        self.settlements.insert(settlement, revisions);
    }

    fn remove_settlement(
        &mut self,
        settlement: Entity,
    ) -> Option<SettlementPlanningInputFragmentRevisions> {
        self.settlements.remove(&settlement)
    }
}

#[derive(Resource, Debug, Default, Clone, PartialEq)]
struct JobsPlanningInputCache {
    settlements: HashMap<Entity, SettlementJobsPlanningInputCacheEntry>,
}

impl JobsPlanningInputCache {
    fn settlement(&self, settlement: Entity) -> Option<&SettlementJobsPlanningInputCacheEntry> {
        self.settlements.get(&settlement)
    }

    fn settlement_mut(
        &mut self,
        settlement: Entity,
    ) -> Option<&mut SettlementJobsPlanningInputCacheEntry> {
        self.settlements.get_mut(&settlement)
    }

    fn insert_settlement(
        &mut self,
        settlement: Entity,
        entry: SettlementJobsPlanningInputCacheEntry,
    ) {
        self.settlements.insert(settlement, entry);
    }

    fn remove_settlement(
        &mut self,
        settlement: Entity,
    ) -> Option<SettlementJobsPlanningInputCacheEntry> {
        self.settlements.remove(&settlement)
    }

    fn clear(&mut self) {
        self.settlements.clear();
    }
}

#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
struct PreparedJobsPlanningDirtySettlements {
    settlements: Vec<Entity>,
}

impl PreparedJobsPlanningDirtySettlements {
    fn collect_from_dirty_flags(
        &mut self,
        simulation_dirty: Option<&SettlementSimulationDirtyFlags>,
    ) {
        self.settlements.clear();
        if let Some(simulation_dirty) = simulation_dirty {
            self.settlements.extend(
                simulation_dirty
                    .settlements_for(SettlementSimulationDirtyReason::JobsPlanningInputs),
            );
        }
    }

    fn clear(&mut self) {
        self.settlements.clear();
    }

    fn is_empty(&self) -> bool {
        self.settlements.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq)]
struct SettlementJobsPlanningInputCacheEntry {
    fragment_revisions: SettlementPlanningInputFragmentRevisions,
    position: Option<GridPosition>,
    summary: SettlementStorageSummary,
    resource_targets: SettlementResourceTargets,
    labor_priorities: SettlementLaborPriorities,
    unlock_state: SettlementUnlockState,
    citizens: Vec<CachedCitizenPortableRow>,
    workforce: SettlementWorkforceCounts,
    public_storage: SettlementPublicStoragePlanningData,
    fields: SettlementFieldSeedPlanningData,
    construction: SettlementConstructionPlanningData,
    workstations: Vec<SortedWorkstation>,
}

impl SettlementJobsPlanningInputCacheEntry {
    fn planning_entry_context(&self, settlement: Entity) -> SettlementJobsPlanningEntryContext<'_> {
        SettlementJobsPlanningEntryContext {
            settlement,
            summary: &self.summary,
            resource_targets: &self.resource_targets,
            unlock_state: &self.unlock_state,
        }
    }
}

struct JobsPlanningInputCacheEntryUpdate {
    position: Option<GridPosition>,
    summary: SettlementStorageSummary,
    resource_targets: SettlementResourceTargets,
    labor_priorities: SettlementLaborPriorities,
    unlock_state: SettlementUnlockState,
    citizens: Vec<CachedCitizenPortableRow>,
    workforce: SettlementWorkforceCounts,
    public_storage: SettlementPublicStoragePlanningData,
    fields: SettlementFieldSeedPlanningData,
    construction: Option<SettlementConstructionPlanningData>,
    workstations: Option<Vec<SortedWorkstation>>,
}

#[derive(Debug, Clone, PartialEq)]
struct CachedCitizenPortableRow {
    citizen: Entity,
    belongs_to: BelongsToSettlement,
    life_state: LifeState,
    capabilities: CitizenCapabilities,
    inventory: Option<Inventory>,
}

impl CachedCitizenPortableRow {
    fn as_portable_row(&self) -> CitizenPortableRow<'_> {
        (
            self.citizen,
            &self.belongs_to,
            &self.life_state,
            &self.capabilities,
            self.inventory.as_ref(),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, EnumIter)]
enum JobsPlanningDirtyFamily {
    Harvest,
    Hunt,
    Forestry,
    FieldWork,
    PublicStorageHaul,
    ConstructionSupply,
    WorkstationInput,
    ConstructionWork,
    RecipeExecution,
    WorkstationOutput,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct JobsPlanningDirtyFamilyMask(u16);

impl JobsPlanningDirtyFamilyMask {
    const fn bit(family: JobsPlanningDirtyFamily) -> u16 {
        match family {
            JobsPlanningDirtyFamily::Harvest => 1 << 0,
            JobsPlanningDirtyFamily::Hunt => 1 << 1,
            JobsPlanningDirtyFamily::Forestry => 1 << 2,
            JobsPlanningDirtyFamily::FieldWork => 1 << 3,
            JobsPlanningDirtyFamily::PublicStorageHaul => 1 << 4,
            JobsPlanningDirtyFamily::ConstructionSupply => 1 << 5,
            JobsPlanningDirtyFamily::WorkstationInput => 1 << 6,
            JobsPlanningDirtyFamily::ConstructionWork => 1 << 7,
            JobsPlanningDirtyFamily::RecipeExecution => 1 << 8,
            JobsPlanningDirtyFamily::WorkstationOutput => 1 << 9,
        }
    }

    fn insert(&mut self, family: JobsPlanningDirtyFamily) {
        self.0 |= Self::bit(family);
    }

    const fn contains(self, family: JobsPlanningDirtyFamily) -> bool {
        self.0 & Self::bit(family) != 0
    }

    const fn is_empty(self) -> bool {
        self.0 == 0
    }

    fn iter(self) -> impl Iterator<Item = JobsPlanningDirtyFamily> {
        JobsPlanningDirtyFamily::iter().filter(move |family| self.contains(*family))
    }
}

impl From<JobsPlanningDirtyFamilyMask> for BTreeSet<JobsPlanningDirtyFamily> {
    fn from(mask: JobsPlanningDirtyFamilyMask) -> Self {
        mask.iter().collect()
    }
}

#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct DirtySettlementJobFamilies {
    harvest: BTreeSet<Entity>,
    hunt: BTreeSet<Entity>,
    forestry: BTreeSet<Entity>,
    field_work: BTreeSet<Entity>,
    public_storage_haul: BTreeSet<Entity>,
    construction_supply: BTreeSet<Entity>,
    workstation_input: BTreeSet<Entity>,
    construction_work: BTreeSet<Entity>,
    recipe_execution: BTreeSet<Entity>,
    workstation_output: BTreeSet<Entity>,
}

impl DirtySettlementJobFamilies {
    fn extend(
        &mut self,
        family: JobsPlanningDirtyFamily,
        settlements: impl IntoIterator<Item = Entity>,
    ) {
        self.settlements_mut(family).extend(settlements);
    }

    fn extend_all(&mut self, settlements: &[Entity]) {
        for family in JobsPlanningDirtyFamily::iter() {
            self.extend(family, settlements.iter().copied());
        }
    }

    fn extend_mask(&mut self, settlement: Entity, families: JobsPlanningDirtyFamilyMask) {
        if families.is_empty() {
            return;
        }

        for family in families.iter() {
            self.settlements_mut(family).insert(settlement);
        }
    }

    fn extend_from(&mut self, other: &Self) {
        for family in JobsPlanningDirtyFamily::iter() {
            self.extend(family, other.settlements(family).iter().copied());
        }
    }

    fn settlements(&self, family: JobsPlanningDirtyFamily) -> &BTreeSet<Entity> {
        match family {
            JobsPlanningDirtyFamily::Harvest => &self.harvest,
            JobsPlanningDirtyFamily::Hunt => &self.hunt,
            JobsPlanningDirtyFamily::Forestry => &self.forestry,
            JobsPlanningDirtyFamily::FieldWork => &self.field_work,
            JobsPlanningDirtyFamily::PublicStorageHaul => &self.public_storage_haul,
            JobsPlanningDirtyFamily::ConstructionSupply => &self.construction_supply,
            JobsPlanningDirtyFamily::WorkstationInput => &self.workstation_input,
            JobsPlanningDirtyFamily::ConstructionWork => &self.construction_work,
            JobsPlanningDirtyFamily::RecipeExecution => &self.recipe_execution,
            JobsPlanningDirtyFamily::WorkstationOutput => &self.workstation_output,
        }
    }

    pub fn is_field_work_dirty(&self, settlement: Entity) -> bool {
        self.field_work.contains(&settlement)
    }

    pub fn mark_field_work_dirty(&mut self, settlement: Entity) {
        self.field_work.insert(settlement);
    }

    fn settlements_mut(&mut self, family: JobsPlanningDirtyFamily) -> &mut BTreeSet<Entity> {
        match family {
            JobsPlanningDirtyFamily::Harvest => &mut self.harvest,
            JobsPlanningDirtyFamily::Hunt => &mut self.hunt,
            JobsPlanningDirtyFamily::Forestry => &mut self.forestry,
            JobsPlanningDirtyFamily::FieldWork => &mut self.field_work,
            JobsPlanningDirtyFamily::PublicStorageHaul => &mut self.public_storage_haul,
            JobsPlanningDirtyFamily::ConstructionSupply => &mut self.construction_supply,
            JobsPlanningDirtyFamily::WorkstationInput => &mut self.workstation_input,
            JobsPlanningDirtyFamily::ConstructionWork => &mut self.construction_work,
            JobsPlanningDirtyFamily::RecipeExecution => &mut self.recipe_execution,
            JobsPlanningDirtyFamily::WorkstationOutput => &mut self.workstation_output,
        }
    }

    fn clear(&mut self, family: JobsPlanningDirtyFamily) {
        self.settlements_mut(family).clear();
    }
}

fn pending_jobs_planning_refresh(
    simulation_dirty: Option<Res<SettlementSimulationDirtyFlags>>,
    season_state: Option<Res<WorldSeasonState>>,
    fields: Query<(), With<CultivatedField>>,
) -> bool {
    simulation_dirty.is_some_and(|dirty| {
        dirty
            .settlements_for(SettlementSimulationDirtyReason::JobsPlanningInputs)
            .next()
            .is_some()
    }) || season_state
        .as_ref()
        .is_some_and(|season| season.is_changed())
        && !fields.is_empty()
}

fn wake_blocked_jobs_from_navigation_changes(
    changed_navigation: Query<Entity, (With<WorldMap>, Changed<NavigationGrid>)>,
    blocked_jobs: BlockedPlannerManagedJobWakeupQuery<'_, '_>,
    mut dirty_jobs: ResMut<DirtySettlementJobFamilies>,
) {
    if changed_navigation.is_empty() {
        return;
    }

    extend_dirty_families_for_woken_blocked_jobs(&blocked_jobs, &mut dirty_jobs, |wakeups| {
        wakeups.matches_navigation_change()
    });
}

fn repair_job_claim_consistency(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut commands: Commands,
    workers: Query<&LifeState, With<Citizen>>,
    mut dirty_jobs: ResMut<DirtySettlementJobFamilies>,
    mut jobs: Query<ClaimConsistencyRepairRow, With<SettlementJob>>,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = jobs_perf_scope(
        perf_collector,
        JOBS_CLAIM_CONSISTENCY_REPAIR_GROUP,
        "repair_job_claim_consistency",
    );
    let mut orphaned_claims_repaired_total = 0u64;
    let mut stale_claim_relationships_removed_total = 0u64;
    let mut missing_worker_claims_released_total = 0u64;
    let mut dead_worker_claims_released_total = 0u64;
    let mut dirty_families_marked = BTreeSet::new();

    for mut job in jobs.iter_mut() {
        let settlement = job.belongs_to.settlement();
        let kind = *job.kind;
        let lifecycle = *job.lifecycle;
        let claimed_worker = job.claimed_by.map(|claimed_by| claimed_by.worker());
        let mut entity_commands = commands.entity(job.entity);
        let mut repaired = false;

        match (lifecycle, claimed_worker) {
            (JobLifecycle::Claimed, None) => {
                orphaned_claims_repaired_total += 1;
                if let Ok(next) = job.lifecycle.transition(JobLifecycle::Suspended) {
                    *job.lifecycle = next;
                    entity_commands.insert(next);
                    repaired = true;
                }
            }
            (JobLifecycle::Claimed, Some(worker)) => match workers.get(worker) {
                Ok(LifeState::Alive) => {}
                Ok(_) => {
                    dead_worker_claims_released_total += 1;
                    if let Ok(next) = job.lifecycle.transition(JobLifecycle::Suspended) {
                        *job.lifecycle = next;
                        entity_commands.insert(next).remove::<ClaimedByWorker>();
                        repaired = true;
                    }
                }
                Err(_) => {
                    missing_worker_claims_released_total += 1;
                    if let Ok(next) = job.lifecycle.transition(JobLifecycle::Suspended) {
                        *job.lifecycle = next;
                        entity_commands.insert(next).remove::<ClaimedByWorker>();
                        repaired = true;
                    }
                }
            },
            (_, Some(_)) if lifecycle != JobLifecycle::Claimed => {
                stale_claim_relationships_removed_total += 1;
                entity_commands.remove::<ClaimedByWorker>();
                repaired = true;
            }
            _ => {}
        }

        if repaired && job.planner_managed {
            dirty_families_marked.insert((dirty_family_for_job_kind(kind), settlement));
        }
    }

    for (family, settlement) in &dirty_families_marked {
        dirty_jobs.extend(*family, [*settlement]);
    }

    record_jobs_perf_counter(
        perf_collector,
        JOBS_CLAIM_CONSISTENCY_REPAIR_GROUP,
        "orphaned_claims_repaired_total",
        orphaned_claims_repaired_total,
    );
    record_jobs_perf_counter(
        perf_collector,
        JOBS_CLAIM_CONSISTENCY_REPAIR_GROUP,
        "stale_claim_relationships_removed_total",
        stale_claim_relationships_removed_total,
    );
    record_jobs_perf_counter(
        perf_collector,
        JOBS_CLAIM_CONSISTENCY_REPAIR_GROUP,
        "missing_worker_claims_released_total",
        missing_worker_claims_released_total,
    );
    record_jobs_perf_counter(
        perf_collector,
        JOBS_CLAIM_CONSISTENCY_REPAIR_GROUP,
        "dead_worker_claims_released_total",
        dead_worker_claims_released_total,
    );
    record_jobs_perf_counter(
        perf_collector,
        JOBS_CLAIM_CONSISTENCY_REPAIR_GROUP,
        "dirty_families_marked_total",
        dirty_families_marked.len() as u64,
    );
}

fn pending_harvest_job_refresh(dirty_jobs: Res<DirtySettlementJobFamilies>) -> bool {
    !dirty_jobs
        .settlements(JobsPlanningDirtyFamily::Harvest)
        .is_empty()
}

fn pending_hunt_job_refresh(dirty_jobs: Res<DirtySettlementJobFamilies>) -> bool {
    !dirty_jobs
        .settlements(JobsPlanningDirtyFamily::Hunt)
        .is_empty()
}

fn pending_forestry_refresh(dirty_jobs: Res<DirtySettlementJobFamilies>) -> bool {
    !dirty_jobs
        .settlements(JobsPlanningDirtyFamily::Forestry)
        .is_empty()
}

fn pending_field_work_refresh(dirty_jobs: Res<DirtySettlementJobFamilies>) -> bool {
    !dirty_jobs
        .settlements(JobsPlanningDirtyFamily::FieldWork)
        .is_empty()
}

fn pending_public_storage_haul_refresh(dirty_jobs: Res<DirtySettlementJobFamilies>) -> bool {
    !dirty_jobs
        .settlements(JobsPlanningDirtyFamily::PublicStorageHaul)
        .is_empty()
}

fn pending_construction_supply_refresh(dirty_jobs: Res<DirtySettlementJobFamilies>) -> bool {
    !dirty_jobs
        .settlements(JobsPlanningDirtyFamily::ConstructionSupply)
        .is_empty()
}

fn pending_workstation_input_refresh(dirty_jobs: Res<DirtySettlementJobFamilies>) -> bool {
    !dirty_jobs
        .settlements(JobsPlanningDirtyFamily::WorkstationInput)
        .is_empty()
}

fn pending_construction_work_refresh(dirty_jobs: Res<DirtySettlementJobFamilies>) -> bool {
    !dirty_jobs
        .settlements(JobsPlanningDirtyFamily::ConstructionWork)
        .is_empty()
}

fn pending_recipe_execution_refresh(dirty_jobs: Res<DirtySettlementJobFamilies>) -> bool {
    !dirty_jobs
        .settlements(JobsPlanningDirtyFamily::RecipeExecution)
        .is_empty()
}

fn pending_workstation_output_refresh(dirty_jobs: Res<DirtySettlementJobFamilies>) -> bool {
    !dirty_jobs
        .settlements(JobsPlanningDirtyFamily::WorkstationOutput)
        .is_empty()
}

#[derive(SystemParam)]
struct JobsPlanningRefreshOutputs<'w> {
    dirty_jobs: ResMut<'w, DirtySettlementJobFamilies>,
    cadence: Option<ResMut<'w, SimulationCadenceDiagnostics>>,
}

impl JobsPlanningRefreshOutputs<'_> {
    fn record_jobs_planning_refresh(&mut self, dirty_settlements: usize) {
        if let Some(cadence) = self.cadence.as_deref_mut() {
            cadence.record_jobs_planning_refresh(dirty_settlements);
        }
    }

    fn extend_dirty_job_sets(&mut self, dirty_jobs: &DirtySettlementJobFamilies) {
        self.dirty_jobs.extend_from(dirty_jobs);
    }
}

#[derive(SystemParam)]
struct JobsPlanningDirtySettlementState<'w> {
    prepared_dirty_settlements: ResMut<'w, PreparedJobsPlanningDirtySettlements>,
    dirty_settlements: Option<ResMut<'w, JobsPlanningInputDirtySettlements>>,
    simulation_dirty: Option<ResMut<'w, SettlementSimulationDirtyFlags>>,
}

impl JobsPlanningSnapshot {
    /// Entry point for deriving per-settlement planning context from the
    /// shared frame snapshot used by job sync systems.
    pub fn for_settlement<'a>(
        &'a self,
        construction_catalog: &'a ConstructionCatalog,
        settlement: Entity,
    ) -> Option<SettlementPlanningInput<'a>> {
        self.settlements
            .get(&settlement)
            .map(move |snapshot| snapshot.as_planning_input(construction_catalog, settlement))
    }

    pub fn iter_settlements<'a>(
        &'a self,
        construction_catalog: &'a ConstructionCatalog,
    ) -> impl Iterator<Item = (Entity, SettlementPlanningInput<'a>)> {
        self.settlements.iter().map(|(&settlement, snapshot)| {
            (
                settlement,
                snapshot.as_planning_input(construction_catalog, settlement),
            )
        })
    }

    pub fn replace_settlements(
        &mut self,
        settlements: impl IntoIterator<Item = (Entity, SettlementJobsPlanningSnapshot)>,
    ) {
        self.settlements.clear();
        for (settlement, entry) in settlements {
            self.insert_settlement(settlement, entry);
        }
    }

    pub fn insert_settlement(&mut self, settlement: Entity, entry: SettlementJobsPlanningSnapshot) {
        self.settlements.insert(settlement, entry);
    }

    fn settlement_mut(
        &mut self,
        settlement: Entity,
    ) -> Option<&mut SettlementJobsPlanningSnapshot> {
        self.settlements.get_mut(&settlement)
    }

    pub fn remove_settlement(
        &mut self,
        settlement: Entity,
    ) -> Option<SettlementJobsPlanningSnapshot> {
        self.settlements.remove(&settlement)
    }
}

pub fn desired_field_work_job_count(snapshot: &SettlementFieldWorkSnapshot) -> usize {
    field::desired_field_work_job_count(snapshot)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettlementFieldWorkSnapshot {
    pub current_season: Season,
    pub has_public_storage: bool,
    pub source_cell_count: usize,
    pub rows: Vec<FieldWorkPlanningRow>,
}

impl Default for SettlementFieldWorkSnapshot {
    fn default() -> Self {
        Self {
            current_season: WORLD_CALENDAR.default_start_season(),
            has_public_storage: false,
            source_cell_count: 0,
            rows: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldWorkPlanningRow {
    pub field: Entity,
    pub crop: CropId,
    pub crop_label: Box<str>,
    pub field_label: Box<str>,
    pub target_cell: GridPosition,
    pub area: u32,
    pub footprint: FieldFootprint,
    pub lifecycle_stage: FieldLifecycleStage,
    pub seasonal_work: FieldSeasonalWorkState,
    pub harvest_state: FieldHarvestState,
    pub seed_resource: ResourceId,
    pub seed_per_cell: u16,
    pub seed_required: u32,
    pub seed_public_amount: u32,
    pub seed_food_protected_amount: u32,
    pub seed_reserved_amount: u32,
    pub harvest_resource: ResourceId,
    pub harvest_storage_available_capacity: u32,
    pub yield_per_cell: u16,
    pub next_step: Option<FieldWorkStep>,
    pub work_duration: Option<GameTimeDuration>,
    pub required_tool: Option<ResourceId>,
    pub required_tool_public_amount: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SettlementJobsPlanningSnapshot {
    pub position: Option<GridPosition>,
    pub summary: SettlementStorageSummary,
    pub resource_targets: SettlementResourceTargets,
    /// Derived from `(summary, resource_targets)`: which tracked resources are below target and by
    /// how much. Reused across refreshes when neither the `tuning` nor the `public_storage`
    /// fragment changed, so that oscillating storage quantities that stay above target do not
    /// trigger unnecessary job-family dirty marks.
    pub target_deficits: BTreeMap<ResourceId, u32>,
    pub food_demand: FoodDemandSnapshot,
    pub seed_demand: SeedDemandSnapshot,
    pub labor_priorities: SettlementLaborPriorities,
    pub unlock_state: SettlementUnlockState,
    pub has_public_storage: bool,
    pub public_available_capacity: u32,
    pub living_workers: u32,
    pub living_population: u32,
    pub public_amounts: BTreeMap<ResourceId, u32>,
    pub outstanding_construction: Vec<(Entity, ResourceId, u32)>,
    pub construction_sites: Vec<ConstructionPlanningSite>,
    pub field_work: SettlementFieldWorkSnapshot,
    pub workstation: SettlementWorkstationSnapshot,
}

impl SettlementJobsPlanningSnapshot {
    pub fn empty(
        position: Option<GridPosition>,
        summary: SettlementStorageSummary,
        resource_targets: SettlementResourceTargets,
        labor_priorities: SettlementLaborPriorities,
        unlock_state: SettlementUnlockState,
    ) -> Self {
        Self {
            position,
            summary,
            resource_targets,
            target_deficits: BTreeMap::new(),
            food_demand: FoodDemandSnapshot::default(),
            seed_demand: SeedDemandSnapshot::default(),
            labor_priorities,
            unlock_state,
            has_public_storage: false,
            public_available_capacity: 0,
            living_workers: 0,
            living_population: 0,
            public_amounts: BTreeMap::new(),
            outstanding_construction: Vec::new(),
            construction_sites: Vec::new(),
            field_work: SettlementFieldWorkSnapshot::default(),
            workstation: SettlementWorkstationSnapshot {
                sorted_workstations: Vec::new(),
                context: WorkstationPlanningContextData {
                    target_deficits: BTreeMap::new(),
                    portable_routing: PortableRecipeRouting::default(),
                    portable_recipe_workers: 0,
                    unattended_execution_workbenches: Vec::new(),
                    work_category: WorkCategory::Processing,
                },
            },
        }
    }

    fn as_planning_input<'a>(
        &'a self,
        construction_catalog: &'a ConstructionCatalog,
        settlement: Entity,
    ) -> SettlementPlanningInput<'a> {
        SettlementPlanningInput {
            construction_catalog,
            settlement,
            position: self.position,
            summary: &self.summary,
            resource_targets: &self.resource_targets,
            food_demand: &self.food_demand,
            seed_demand: &self.seed_demand,
            labor_priorities: &self.labor_priorities,
            unlock_state: &self.unlock_state,
            living_population: self.living_population,
            living_workers: self.living_workers,
            has_public_storage: self.has_public_storage,
            public_available_capacity: self.public_available_capacity,
            public_amounts: &self.public_amounts,
            outstanding_construction: &self.outstanding_construction,
            construction_sites: &self.construction_sites,
            field_work: &self.field_work,
            workstation: &self.workstation,
        }
    }
}

trait JobsPlanningSnapshotView {
    fn position(&self) -> Option<GridPosition>;
    fn resource_targets(&self) -> &SettlementResourceTargets;
    fn target_deficits(&self) -> &BTreeMap<ResourceId, u32>;
    fn food_demand(&self) -> &FoodDemandSnapshot;
    fn seed_demand(&self) -> &SeedDemandSnapshot;
    fn labor_priorities(&self) -> &SettlementLaborPriorities;
    fn unlock_state(&self) -> &SettlementUnlockState;
    fn has_public_storage(&self) -> bool;
    fn public_available_capacity(&self) -> u32;
    fn living_workers(&self) -> u32;
    fn living_population(&self) -> u32;
    fn public_amounts(&self) -> &BTreeMap<ResourceId, u32>;
    fn outstanding_construction(&self) -> &[(Entity, ResourceId, u32)];
    fn construction_sites(&self) -> &[ConstructionPlanningSite];
    fn field_work(&self) -> &SettlementFieldWorkSnapshot;
    fn workstation(&self) -> &SettlementWorkstationSnapshot;
}

struct EmptyJobsPlanningSnapshotView {
    resource_targets: SettlementResourceTargets,
    target_deficits: BTreeMap<ResourceId, u32>,
    food_demand: FoodDemandSnapshot,
    seed_demand: SeedDemandSnapshot,
    labor_priorities: SettlementLaborPriorities,
    unlock_state: SettlementUnlockState,
    public_amounts: BTreeMap<ResourceId, u32>,
    outstanding_construction: Vec<(Entity, ResourceId, u32)>,
    construction_sites: Vec<ConstructionPlanningSite>,
    field_work: SettlementFieldWorkSnapshot,
    workstation: SettlementWorkstationSnapshot,
}

impl Default for EmptyJobsPlanningSnapshotView {
    fn default() -> Self {
        Self {
            resource_targets: SettlementResourceTargets::default(),
            target_deficits: BTreeMap::new(),
            food_demand: FoodDemandSnapshot::default(),
            seed_demand: SeedDemandSnapshot::default(),
            labor_priorities: SettlementLaborPriorities::default(),
            unlock_state: SettlementUnlockState::default(),
            public_amounts: BTreeMap::new(),
            outstanding_construction: Vec::new(),
            construction_sites: Vec::new(),
            field_work: SettlementFieldWorkSnapshot::default(),
            workstation: SettlementWorkstationSnapshot {
                sorted_workstations: Vec::new(),
                context: WorkstationPlanningContextData {
                    target_deficits: BTreeMap::new(),
                    portable_routing: PortableRecipeRouting::default(),
                    portable_recipe_workers: 0,
                    unattended_execution_workbenches: Vec::new(),
                    work_category: WorkCategory::Processing,
                },
            },
        }
    }
}

impl JobsPlanningSnapshotView for EmptyJobsPlanningSnapshotView {
    fn position(&self) -> Option<GridPosition> {
        None
    }

    fn resource_targets(&self) -> &SettlementResourceTargets {
        &self.resource_targets
    }

    fn target_deficits(&self) -> &BTreeMap<ResourceId, u32> {
        &self.target_deficits
    }

    fn food_demand(&self) -> &FoodDemandSnapshot {
        &self.food_demand
    }

    fn seed_demand(&self) -> &SeedDemandSnapshot {
        &self.seed_demand
    }

    fn labor_priorities(&self) -> &SettlementLaborPriorities {
        &self.labor_priorities
    }

    fn unlock_state(&self) -> &SettlementUnlockState {
        &self.unlock_state
    }

    fn has_public_storage(&self) -> bool {
        false
    }

    fn public_available_capacity(&self) -> u32 {
        0
    }

    fn living_workers(&self) -> u32 {
        0
    }

    fn living_population(&self) -> u32 {
        0
    }

    fn public_amounts(&self) -> &BTreeMap<ResourceId, u32> {
        &self.public_amounts
    }

    fn outstanding_construction(&self) -> &[(Entity, ResourceId, u32)] {
        &self.outstanding_construction
    }

    fn construction_sites(&self) -> &[ConstructionPlanningSite] {
        &self.construction_sites
    }

    fn field_work(&self) -> &SettlementFieldWorkSnapshot {
        &self.field_work
    }

    fn workstation(&self) -> &SettlementWorkstationSnapshot {
        &self.workstation
    }
}

impl JobsPlanningSnapshotView for SettlementJobsPlanningSnapshot {
    fn position(&self) -> Option<GridPosition> {
        self.position
    }

    fn resource_targets(&self) -> &SettlementResourceTargets {
        &self.resource_targets
    }

    fn target_deficits(&self) -> &BTreeMap<ResourceId, u32> {
        &self.target_deficits
    }

    fn food_demand(&self) -> &FoodDemandSnapshot {
        &self.food_demand
    }

    fn seed_demand(&self) -> &SeedDemandSnapshot {
        &self.seed_demand
    }

    fn labor_priorities(&self) -> &SettlementLaborPriorities {
        &self.labor_priorities
    }

    fn unlock_state(&self) -> &SettlementUnlockState {
        &self.unlock_state
    }

    fn has_public_storage(&self) -> bool {
        self.has_public_storage
    }

    fn public_available_capacity(&self) -> u32 {
        self.public_available_capacity
    }

    fn living_workers(&self) -> u32 {
        self.living_workers
    }

    fn living_population(&self) -> u32 {
        self.living_population
    }

    fn public_amounts(&self) -> &BTreeMap<ResourceId, u32> {
        &self.public_amounts
    }

    fn outstanding_construction(&self) -> &[(Entity, ResourceId, u32)] {
        &self.outstanding_construction
    }

    fn construction_sites(&self) -> &[ConstructionPlanningSite] {
        &self.construction_sites
    }

    fn field_work(&self) -> &SettlementFieldWorkSnapshot {
        &self.field_work
    }

    fn workstation(&self) -> &SettlementWorkstationSnapshot {
        &self.workstation
    }
}

struct JobsPlanningDependencyInputs<'a> {
    position: Option<GridPosition>,
    resource_targets: &'a SettlementResourceTargets,
    target_deficits: &'a BTreeMap<ResourceId, u32>,
    food_demand: &'a FoodDemandSnapshot,
    seed_demand: &'a SeedDemandSnapshot,
    labor_priorities: &'a SettlementLaborPriorities,
    unlock_state: &'a SettlementUnlockState,
    has_public_storage: bool,
    public_available_capacity: u32,
    living_workers: u32,
    living_population: u32,
    public_amounts: &'a BTreeMap<ResourceId, u32>,
    outstanding_construction: &'a [(Entity, ResourceId, u32)],
    construction_sites: &'a [ConstructionPlanningSite],
    field_work: &'a SettlementFieldWorkSnapshot,
    workstation_context: &'a WorkstationPlanningContextData,
    workstation_rows: &'a [SortedWorkstation],
}

fn jobs_planning_dependency_inputs<'a>(
    snapshot: &'a impl JobsPlanningSnapshotView,
) -> JobsPlanningDependencyInputs<'a> {
    let workstation = snapshot.workstation();
    JobsPlanningDependencyInputs {
        position: snapshot.position(),
        resource_targets: snapshot.resource_targets(),
        target_deficits: snapshot.target_deficits(),
        food_demand: snapshot.food_demand(),
        seed_demand: snapshot.seed_demand(),
        labor_priorities: snapshot.labor_priorities(),
        unlock_state: snapshot.unlock_state(),
        has_public_storage: snapshot.has_public_storage(),
        public_available_capacity: snapshot.public_available_capacity(),
        living_workers: snapshot.living_workers(),
        living_population: snapshot.living_population(),
        public_amounts: snapshot.public_amounts(),
        outstanding_construction: snapshot.outstanding_construction(),
        construction_sites: snapshot.construction_sites(),
        field_work: snapshot.field_work(),
        workstation_context: &workstation.context,
        workstation_rows: &workstation.sorted_workstations,
    }
}

fn labor_priority(labor_priorities: &SettlementLaborPriorities, category: WorkCategory) -> i32 {
    labor_priorities.get(category).unwrap_or(1)
}

fn jobs_planning_inputs_labor_priority(
    snapshot: &JobsPlanningDependencyInputs<'_>,
    category: WorkCategory,
) -> i32 {
    labor_priority(snapshot.labor_priorities, category)
}

#[derive(Debug, Clone, PartialEq)]
struct ConstructionSupplySiteDiff {
    site: Entity,
    target: BuildingContentId,
    name: Option<Name>,
    outstanding_materials: Vec<(ResourceId, u32)>,
}

#[derive(Debug, Clone, PartialEq)]
struct ConstructionWorkSiteDiff {
    site: Entity,
    target: BuildingContentId,
    name: Option<Name>,
    remaining_work: u16,
    available_slots: u8,
}

#[derive(Debug, Clone, PartialEq)]
struct WorkstationOutputDiff {
    workstation: Entity,
    building_kind: BuildingContentId,
    name: Option<Name>,
    outputs: Vec<(ResourceId, u32)>,
}

fn construction_supply_sites(
    construction_sites: &[ConstructionPlanningSite],
) -> Vec<ConstructionSupplySiteDiff> {
    construction_sites
        .iter()
        .filter_map(|site| {
            let mut outstanding_materials = site
                .outstanding_materials()
                .map(|outstanding| (outstanding.resource, outstanding.amount))
                .collect::<Vec<_>>();
            outstanding_materials.sort_by_key(|(resource, _)| *resource);
            (!outstanding_materials.is_empty()).then(|| ConstructionSupplySiteDiff {
                site: site.site,
                target: site.target.clone(),
                name: site.name.clone(),
                outstanding_materials,
            })
        })
        .collect()
}

fn construction_work_sites(
    construction_sites: &[ConstructionPlanningSite],
) -> Vec<ConstructionWorkSiteDiff> {
    construction_sites
        .iter()
        .filter_map(|site| {
            let available_slots = site.available_builder_slots();
            matches!(
                site.state(),
                ConstructionState::Supplied | ConstructionState::UnderConstruction
            )
            .then(|| ConstructionWorkSiteDiff {
                site: site.site,
                target: site.target.clone(),
                name: site.name.clone(),
                remaining_work: site.remaining_work.0,
                available_slots,
            })
        })
        .collect()
}

fn workstation_output_rows(
    has_public_storage: bool,
    workstation_rows: &[SortedWorkstation],
) -> Vec<WorkstationOutputDiff> {
    if !has_public_storage {
        return Vec::new();
    }

    workstation_rows
        .iter()
        .filter_map(|workstation| {
            let mut outputs = workstation
                .buffers
                .output()
                .iter()
                .filter_map(|(resource, amount)| (amount > 0).then_some((resource, amount)))
                .collect::<Vec<_>>();
            outputs.sort_by_key(|(resource, _)| *resource);
            (!outputs.is_empty()).then(|| WorkstationOutputDiff {
                workstation: workstation.workstation,
                building_kind: workstation.building_kind.clone(),
                name: workstation.name.clone(),
                outputs,
            })
        })
        .collect()
}

fn workstation_input_rows_changed(
    previous: &[SortedWorkstation],
    current: &[SortedWorkstation],
) -> bool {
    previous.len() != current.len()
        || previous.iter().zip(current).any(|(previous, current)| {
            previous.workstation != current.workstation
                || previous.building_kind != current.building_kind
                || previous.name != current.name
                || previous.capacity.input_buffer_capacity != current.capacity.input_buffer_capacity
                || previous.capacity.output_buffer_capacity
                    != current.capacity.output_buffer_capacity
                || previous.station_stock_policy != current.station_stock_policy
                || previous.buffers != current.buffers
        })
}

fn recipe_execution_workstation_rows_changed(
    previous: &[SortedWorkstation],
    current: &[SortedWorkstation],
) -> bool {
    previous.len() != current.len()
        || previous.iter().zip(current).any(|(previous, current)| {
            previous.workstation != current.workstation
                || previous.building_kind != current.building_kind
                || previous.name != current.name
                || previous.capacity != current.capacity
                || previous.active_workers != current.active_workers
                || previous.buffers != current.buffers
        })
}

fn workstation_output_rows_changed(
    previous_has_public_storage: bool,
    previous_rows: &[SortedWorkstation],
    current_has_public_storage: bool,
    current_rows: &[SortedWorkstation],
) -> bool {
    workstation_output_rows(previous_has_public_storage, previous_rows)
        != workstation_output_rows(current_has_public_storage, current_rows)
}

fn workstation_input_dependencies_changed(
    previous: &JobsPlanningDependencyInputs<'_>,
    current: &JobsPlanningDependencyInputs<'_>,
) -> bool {
    if previous.workstation_rows.is_empty() && current.workstation_rows.is_empty() {
        return false;
    }

    jobs_planning_inputs_labor_priority(previous, WorkCategory::Processing)
        != jobs_planning_inputs_labor_priority(current, WorkCategory::Processing)
        || previous.public_amounts != current.public_amounts
        || previous.target_deficits != current.target_deficits
        || previous.food_demand != current.food_demand
        || previous.seed_demand != current.seed_demand
        || previous.unlock_state != current.unlock_state
        || previous.workstation_context != current.workstation_context
        || workstation_input_rows_changed(previous.workstation_rows, current.workstation_rows)
}

fn recipe_execution_dependencies_changed(
    previous: &JobsPlanningDependencyInputs<'_>,
    current: &JobsPlanningDependencyInputs<'_>,
) -> bool {
    jobs_planning_inputs_labor_priority(previous, WorkCategory::Processing)
        != jobs_planning_inputs_labor_priority(current, WorkCategory::Processing)
        || previous.has_public_storage != current.has_public_storage
        || previous.living_workers != current.living_workers
        || previous.target_deficits != current.target_deficits
        || previous.food_demand != current.food_demand
        || previous.seed_demand != current.seed_demand
        || previous.unlock_state != current.unlock_state
        || previous.workstation_context != current.workstation_context
        || recipe_execution_workstation_rows_changed(
            previous.workstation_rows,
            current.workstation_rows,
        )
}

fn workstation_output_dependencies_changed(
    previous: &JobsPlanningDependencyInputs<'_>,
    current: &JobsPlanningDependencyInputs<'_>,
) -> bool {
    let previous_outputs =
        workstation_output_rows(previous.has_public_storage, previous.workstation_rows);
    let current_outputs =
        workstation_output_rows(current.has_public_storage, current.workstation_rows);
    if previous_outputs.is_empty() && current_outputs.is_empty() {
        return false;
    }

    jobs_planning_inputs_labor_priority(previous, WorkCategory::Processing)
        != jobs_planning_inputs_labor_priority(current, WorkCategory::Processing)
        || previous.has_public_storage != current.has_public_storage
        || previous.living_workers != current.living_workers
        || previous.target_deficits != current.target_deficits
        || previous.food_demand != current.food_demand
        || previous.unlock_state != current.unlock_state
        || previous_outputs != current_outputs
}

fn construction_supply_dependencies_changed(
    previous: &JobsPlanningDependencyInputs<'_>,
    current: &JobsPlanningDependencyInputs<'_>,
) -> bool {
    let previous_sites = construction_supply_sites(previous.construction_sites);
    let current_sites = construction_supply_sites(current.construction_sites);
    if previous_sites.is_empty() && current_sites.is_empty() {
        return false;
    }

    jobs_planning_inputs_labor_priority(previous, WorkCategory::Construction)
        != jobs_planning_inputs_labor_priority(current, WorkCategory::Construction)
        || previous.public_amounts != current.public_amounts
        || previous_sites != current_sites
}

fn construction_work_dependencies_changed(
    previous: &JobsPlanningDependencyInputs<'_>,
    current: &JobsPlanningDependencyInputs<'_>,
) -> bool {
    let previous_sites = construction_work_sites(previous.construction_sites);
    let current_sites = construction_work_sites(current.construction_sites);
    if previous_sites.is_empty() && current_sites.is_empty() {
        return false;
    }

    jobs_planning_inputs_labor_priority(previous, WorkCategory::Construction)
        != jobs_planning_inputs_labor_priority(current, WorkCategory::Construction)
        || previous_sites != current_sites
}

fn field_work_dependencies_changed(
    previous: &JobsPlanningDependencyInputs<'_>,
    current: &JobsPlanningDependencyInputs<'_>,
) -> bool {
    if previous.field_work.rows.is_empty()
        && current.field_work.rows.is_empty()
        && previous.field_work.source_cell_count == current.field_work.source_cell_count
    {
        return false;
    }

    jobs_planning_inputs_labor_priority(previous, WorkCategory::Farming)
        != jobs_planning_inputs_labor_priority(current, WorkCategory::Farming)
        || previous.field_work != current.field_work
}

fn public_storage_haul_dependencies_changed(
    previous: &JobsPlanningDependencyInputs<'_>,
    current: &JobsPlanningDependencyInputs<'_>,
) -> bool {
    previous.has_public_storage != current.has_public_storage
        || jobs_planning_inputs_labor_priority(previous, WorkCategory::Hauling)
            != jobs_planning_inputs_labor_priority(current, WorkCategory::Hauling)
        || previous.resource_targets != current.resource_targets
        || previous.target_deficits != current.target_deficits
        || previous.food_demand != current.food_demand
        || previous.living_population != current.living_population
        || previous.public_amounts != current.public_amounts
        || previous.outstanding_construction != current.outstanding_construction
        || construction_supply_sites(previous.construction_sites)
            != construction_supply_sites(current.construction_sites)
        || workstation_input_dependencies_changed(previous, current)
}

fn dirty_job_families_between_planning_views(
    previous: &impl JobsPlanningSnapshotView,
    current: &impl JobsPlanningSnapshotView,
) -> JobsPlanningDirtyFamilyMask {
    let previous = jobs_planning_dependency_inputs(previous);
    let current = jobs_planning_dependency_inputs(current);
    let mut families = JobsPlanningDirtyFamilyMask::default();
    if previous.has_public_storage != current.has_public_storage
        || previous.public_available_capacity != current.public_available_capacity
        || previous.target_deficits != current.target_deficits
        || previous.food_demand != current.food_demand
        || previous.public_amounts != current.public_amounts
        || previous.outstanding_construction != current.outstanding_construction
        || jobs_planning_inputs_labor_priority(&previous, WorkCategory::Gathering)
            != jobs_planning_inputs_labor_priority(&current, WorkCategory::Gathering)
    {
        families.insert(JobsPlanningDirtyFamily::Harvest);
    }
    // Hunt uses food_demand for meat demand, target_deficits for non-food tracked targets (e.g.
    // hunting-tool deficits), and public_amounts for hunting-tool fetchable availability.
    if previous.has_public_storage != current.has_public_storage
        || previous.unlock_state != current.unlock_state
        || previous.target_deficits != current.target_deficits
        || previous.food_demand != current.food_demand
        || previous.public_amounts != current.public_amounts
        || previous.living_workers != current.living_workers
        || previous.position != current.position
        || jobs_planning_inputs_labor_priority(&previous, WorkCategory::Gathering)
            != jobs_planning_inputs_labor_priority(&current, WorkCategory::Gathering)
    {
        families.insert(JobsPlanningDirtyFamily::Hunt);
    }
    if public_storage_haul_dependencies_changed(&previous, &current) {
        families.insert(JobsPlanningDirtyFamily::PublicStorageHaul);
    }
    if construction_supply_dependencies_changed(&previous, &current) {
        families.insert(JobsPlanningDirtyFamily::ConstructionSupply);
    }
    if construction_work_dependencies_changed(&previous, &current) {
        families.insert(JobsPlanningDirtyFamily::ConstructionWork);
    }
    if field_work_dependencies_changed(&previous, &current) {
        families.insert(JobsPlanningDirtyFamily::FieldWork);
    }
    if jobs_planning_inputs_labor_priority(&previous, WorkCategory::Forestry)
        != jobs_planning_inputs_labor_priority(&current, WorkCategory::Forestry)
    {
        families.insert(JobsPlanningDirtyFamily::Forestry);
    }
    // target_deficits covers: which tracked resources cross their thresholds (captures both
    // summary and resource_targets changes that actually affect planning decisions).
    if recipe_execution_dependencies_changed(&previous, &current) {
        families.insert(JobsPlanningDirtyFamily::RecipeExecution);
    }
    if workstation_output_dependencies_changed(&previous, &current) {
        families.insert(JobsPlanningDirtyFamily::WorkstationOutput);
    }
    if workstation_input_dependencies_changed(&previous, &current) {
        families.insert(JobsPlanningDirtyFamily::WorkstationInput);
    }

    families
}

#[cfg(test)]
fn dirty_job_families_for_planning_change(
    previous: Option<&impl JobsPlanningSnapshotView>,
    current: Option<&impl JobsPlanningSnapshotView>,
) -> BTreeSet<JobsPlanningDirtyFamily> {
    dirty_job_families_for_planning_change_mask(previous, current).into()
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoodWorkResourceAmountDiagnostic {
    pub resource: String,
    pub amount: u32,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoodWorkRecipeRunDiagnostic {
    pub recipe: String,
    pub runs: u32,
    pub coverage_owned: u32,
    pub coverage_target: u32,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoodWorkProcurementRequestDiagnostic {
    pub selector_key: &'static str,
    pub bucket: String,
    pub amount: u32,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoodWorkChainBlockerDiagnostic {
    pub output_kind: String,
    pub source_resource: Option<String>,
    pub next_recipe: Option<String>,
    pub blocker: String,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoodWorkDemandDiagnostic {
    pub direct_edible_owned: u32,
    pub total_direct_edible_owned: u32,
    pub direct_edible_target: u32,
    pub direct_edible_deficit: u32,
    pub stable_ready_owned: u32,
    pub stable_reserve_target: u32,
    pub stable_reserve_deficit: u32,
    pub practical_stable_convertible_owned: u32,
    pub practical_stable_convertible_meal_value: u32,
    pub emergency_fallback_active: bool,
    pub fresh_owned: u32,
    pub fresh_target: u32,
    pub fresh_deficit: u32,
    pub preserved_owned: u32,
    pub preserved_target: u32,
    pub preserved_deficit: u32,
    pub stranded_output_ready_owned: u32,
    pub pending_ready_to_unload_owned: u32,
    pub emergency_owned: u32,
    pub survival_owned: u32,
    pub survival_target: u32,
    pub survival_deficit: u32,
    pub recipe_runs: Vec<FoodWorkRecipeRunDiagnostic>,
    pub procurement_requests: Vec<FoodWorkProcurementRequestDiagnostic>,
    pub chain_blockers: Vec<FoodWorkChainBlockerDiagnostic>,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoodWorkWorkOrderAllocationDiagnostic {
    pub workbench_slot: u8,
    pub recipe: String,
    pub lifecycle: String,
    pub inventory: Vec<FoodWorkResourceAmountDiagnostic>,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoodWorkBlockedWorkOrderDiagnostic {
    pub recipe: String,
    pub blocker: String,
    pub missing_public_inputs: Vec<FoodWorkResourceAmountDiagnostic>,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoodWorkRecipeDemandDiagnostic {
    pub recipe: String,
    pub target_deficit: u32,
    pub remaining_runs: u32,
    pub coverage_owned: u32,
    pub coverage_target: u32,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoodWorkWorkstationDiagnostic {
    pub workstation: Entity,
    pub building: String,
    pub input_buffer: Vec<FoodWorkResourceAmountDiagnostic>,
    pub output_buffer: Vec<FoodWorkResourceAmountDiagnostic>,
    pub active_workers: usize,
    pub recipe_demands: Vec<FoodWorkRecipeDemandDiagnostic>,
    pub work_order_allocations: Vec<FoodWorkWorkOrderAllocationDiagnostic>,
    pub blocked_work_orders: Vec<FoodWorkBlockedWorkOrderDiagnostic>,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoodWorkJobDiagnostic {
    pub entity: Entity,
    pub kind: JobKind,
    pub lifecycle: JobLifecycle,
    pub priority_inputs: JobPriorityInputs,
    pub source: JobEndpoint,
    pub destination: JobEndpoint,
    pub recipe: Option<String>,
    pub resource_amount: Option<FoodWorkResourceAmountDiagnostic>,
    pub assigned_worker: Option<Entity>,
    pub claimed_by: Option<Entity>,
    pub blocked_by: Option<JobBlocker>,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoodWorkJobPlanningDiagnostics {
    pub food_demand: FoodWorkDemandDiagnostic,
    pub workstations: Vec<FoodWorkWorkstationDiagnostic>,
    pub materialized_jobs: Vec<FoodWorkJobDiagnostic>,
}

#[cfg(test)]
fn food_work_resource_amounts(
    resource_catalog: &ResourceCatalog,
    amounts: impl Iterator<Item = (ResourceId, u32)>,
) -> Vec<FoodWorkResourceAmountDiagnostic> {
    let mut snapshot = amounts
        .filter(|(_, amount)| *amount > 0)
        .map(|(resource, amount)| FoodWorkResourceAmountDiagnostic {
            resource: resource_catalog.key(resource).to_string(),
            amount,
        })
        .collect::<Vec<_>>();
    snapshot.sort_by(|left, right| left.resource.cmp(&right.resource));
    snapshot
}

#[cfg(test)]
fn format_food_chain_output_kind(kind: demand::FoodDemandOutputKind) -> String {
    match kind {
        demand::FoodDemandOutputKind::Fresh => String::from("fresh"),
        demand::FoodDemandOutputKind::Preserved => String::from("preserved"),
    }
}

#[cfg(test)]
pub fn collect_food_work_job_planning_diagnostics(
    world: &mut World,
    settlement: Entity,
) -> FoodWorkJobPlanningDiagnostics {
    let (food_demand, workstations) = {
        let construction_catalog = world.resource::<ConstructionCatalog>();
        let resource_catalog = world.resource::<ResourceCatalog>();
        let recipe_catalog = world
            .get_resource::<RecipeCatalog>()
            .expect("food-work diagnostics require a recipe catalog");
        let planning = world
            .resource::<JobsPlanningSnapshot>()
            .for_settlement(construction_catalog, settlement)
            .expect("food-work diagnostics require a settlement planning snapshot");
        let workstation_snapshot = planning.workstation;
        let context = workstation_snapshot.as_context(&planning);
        let mut shared_public_amounts = planning.public_amounts.clone();
        let mut food_recipe_runs = recipe_catalog
            .entries()
            .filter_map(|(recipe, _)| {
                let runs = planning.food_demand.recipe_runs(recipe);
                let (coverage_owned, coverage_target) = planning
                    .food_demand
                    .recipe_coverage(recipe)
                    .unwrap_or((0, 0));
                (runs > 0).then(|| FoodWorkRecipeRunDiagnostic {
                    recipe: recipe_catalog.key(recipe).to_string(),
                    runs,
                    coverage_owned,
                    coverage_target,
                })
            })
            .collect::<Vec<_>>();
        food_recipe_runs.sort_by(|left, right| left.recipe.cmp(&right.recipe));

        let mut workstations = Vec::new();
        for workstation in &workstation_snapshot.sorted_workstations {
            let recipe_demands = workstations::planner::collect_workstation_recipe_demands(
                recipe_catalog,
                &workstation.building_kind,
                workstations::planner::RecipeDemandContext {
                    construction_catalog: planning.construction_catalog,
                    unlock_state: context.unlock_state,
                    summary: context.summary,
                    resource_targets: context.resource_targets,
                    target_deficits: &context.target_deficits,
                    food_demand: context.food_demand,
                    seed_demand: context.seed_demand,
                    portable_routing: &context.portable_routing,
                },
            );
            let work_order_plan = workstations::planner::plan_workstation_work_orders(
                recipe_catalog,
                &recipe_demands,
                &workstation.capacity,
                &workstation.buffers,
                &workstation.workbenches,
                None,
                &mut shared_public_amounts,
            );
            let mut blocked_work_orders = recipe_demands
                .iter()
                .filter_map(|demand| {
                    work_order_plan
                        .blocked_run_for(demand.recipe_key)
                        .map(|blocked| FoodWorkBlockedWorkOrderDiagnostic {
                            recipe: recipe_catalog.key(demand.recipe_key).to_string(),
                            blocker: format!("{:?}", blocked.blocker),
                            missing_public_inputs: food_work_resource_amounts(
                                resource_catalog,
                                blocked
                                    .missing_public_inputs
                                    .iter()
                                    .map(|(resource, amount)| (*resource, *amount)),
                            ),
                        })
                })
                .collect::<Vec<_>>();
            blocked_work_orders.sort_by(|left, right| left.recipe.cmp(&right.recipe));

            let mut current_allocations = workstation
                .workbenches
                .iter()
                .filter_map(|workbench| {
                    workbench
                        .assignment
                        .map(|assignment| FoodWorkWorkOrderAllocationDiagnostic {
                            workbench_slot: workbench.slot,
                            recipe: recipe_catalog.key(assignment.recipe).to_string(),
                            lifecycle: format!("{:?}", workbench.lifecycle),
                            inventory: food_work_resource_amounts(
                                resource_catalog,
                                workbench.inventory.iter(),
                            ),
                        })
                })
                .collect::<Vec<_>>();
            current_allocations.sort_by(|left, right| {
                left.workbench_slot
                    .cmp(&right.workbench_slot)
                    .then_with(|| left.recipe.cmp(&right.recipe))
            });

            let mut workstation_recipe_demands = recipe_demands
                .iter()
                .map(|demand| FoodWorkRecipeDemandDiagnostic {
                    recipe: recipe_catalog.key(demand.recipe_key).to_string(),
                    target_deficit: demand.target_deficit,
                    remaining_runs: demand.remaining_runs,
                    coverage_owned: demand.coverage_owned,
                    coverage_target: demand.coverage_target,
                })
                .collect::<Vec<_>>();
            workstation_recipe_demands.sort_by(|left, right| left.recipe.cmp(&right.recipe));

            workstations.push(FoodWorkWorkstationDiagnostic {
                workstation: workstation.workstation,
                building: workstation.building_kind.as_str().to_string(),
                input_buffer: food_work_resource_amounts(
                    resource_catalog,
                    workstation.buffers.input().iter(),
                ),
                output_buffer: food_work_resource_amounts(
                    resource_catalog,
                    workstation.buffers.output().iter(),
                ),
                active_workers: usize::from(workstation.active_workers.0),
                recipe_demands: workstation_recipe_demands,
                work_order_allocations: current_allocations,
                blocked_work_orders,
            });
        }
        workstations.sort_by(|left, right| left.building.cmp(&right.building));

        (
            FoodWorkDemandDiagnostic {
                direct_edible_owned: planning.food_demand.direct_edible_owned,
                total_direct_edible_owned: planning.food_demand.total_direct_edible_owned,
                direct_edible_target: planning.food_demand.direct_edible_target,
                direct_edible_deficit: planning.food_demand.direct_edible_deficit,
                stable_ready_owned: planning.food_demand.stable_ready_owned,
                stable_reserve_target: planning.food_demand.stable_reserve_target,
                stable_reserve_deficit: planning.food_demand.stable_reserve_deficit,
                practical_stable_convertible_owned: planning
                    .food_demand
                    .practical_stable_convertible_owned,
                practical_stable_convertible_meal_value: planning
                    .food_demand
                    .practical_stable_convertible_meal_value,
                emergency_fallback_active: planning.food_demand.emergency_fallback_active,
                fresh_owned: planning.food_demand.fresh_owned,
                fresh_target: planning.food_demand.fresh_target,
                fresh_deficit: planning.food_demand.fresh_deficit,
                preserved_owned: planning.food_demand.preserved_owned,
                preserved_target: planning.food_demand.preserved_target,
                preserved_deficit: planning.food_demand.preserved_deficit,
                stranded_output_ready_owned: planning.food_demand.stranded_output_ready_owned,
                pending_ready_to_unload_owned: planning.food_demand.pending_ready_to_unload_owned,
                emergency_owned: planning.food_demand.emergency_owned,
                survival_owned: planning.food_demand.survival_owned,
                survival_target: planning.food_demand.survival_target,
                survival_deficit: planning.food_demand.survival_deficit,
                recipe_runs: food_recipe_runs,
                procurement_requests: planning
                    .food_demand
                    .procurement_requests()
                    .into_iter()
                    .map(|request| FoodWorkProcurementRequestDiagnostic {
                        selector_key: request.selector_key,
                        bucket: format!("{:?}", request.bucket),
                        amount: request.amount,
                    })
                    .collect(),
                chain_blockers: planning
                    .food_demand
                    .chain_blockers()
                    .iter()
                    .map(|blocker| FoodWorkChainBlockerDiagnostic {
                        output_kind: format_food_chain_output_kind(blocker.output_kind),
                        source_resource: blocker
                            .source_resource
                            .map(|resource| resource_catalog.key(resource).to_string()),
                        next_recipe: blocker
                            .next_recipe
                            .map(|recipe| recipe_catalog.key(recipe).to_string()),
                        blocker: format!("{:?}", blocker.blocker),
                    })
                    .collect(),
            },
            workstations,
        )
    };

    let mut materialized_job_query = world.query_filtered::<(
        Entity,
        &BelongsToSettlement,
        &JobKind,
        &JobLifecycle,
        &JobPriorityInputs,
        &JobSource,
        &JobDestination,
        Option<&JobRecipe>,
        Option<&JobResourceAmount>,
        Option<&JobAssignedWorker>,
        Option<&ClaimedByWorker>,
        Option<&JobBlockedBy>,
    ), With<SettlementJob>>();
    let resource_catalog = world.resource::<ResourceCatalog>();
    let recipe_catalog = world
        .get_resource::<RecipeCatalog>()
        .expect("food-work diagnostics require a recipe catalog");
    let mut materialized_jobs = materialized_job_query
        .iter(world)
        .filter(|(_, belongs_to, kind, ..)| {
            belongs_to.settlement() == settlement
                && matches!(
                    **kind,
                    JobKind::HaulToWorkstationInput
                        | JobKind::RecipeExecution
                        | JobKind::HaulWorkstationOutputToStorage
                )
        })
        .map(
            |(
                entity,
                _belongs_to,
                kind,
                lifecycle,
                priority_inputs,
                source,
                destination,
                recipe,
                resource_amount,
                assigned_worker,
                claimed_by,
                blocked_by,
            )| FoodWorkJobDiagnostic {
                entity,
                kind: *kind,
                lifecycle: *lifecycle,
                priority_inputs: *priority_inputs,
                source: source.0,
                destination: destination.0,
                recipe: recipe.map(|recipe| recipe_catalog.key(recipe.0).to_string()),
                resource_amount: resource_amount.map(|resource_amount| {
                    FoodWorkResourceAmountDiagnostic {
                        resource: resource_catalog.key(resource_amount.resource).to_string(),
                        amount: resource_amount.amount,
                    }
                }),
                assigned_worker: assigned_worker.map(|assigned| assigned.worker()),
                claimed_by: claimed_by.map(|claimed| claimed.worker()),
                blocked_by: blocked_by.map(|blocked| blocked.0),
            },
        )
        .collect::<Vec<_>>();
    materialized_jobs.sort_by_key(|job| {
        (
            job.kind.diagnostic_label().to_string(),
            format!("{:?}", job.entity),
        )
    });

    FoodWorkJobPlanningDiagnostics {
        food_demand,
        workstations,
        materialized_jobs,
    }
}

fn dirty_job_families_for_planning_change_mask(
    previous: Option<&impl JobsPlanningSnapshotView>,
    current: Option<&impl JobsPlanningSnapshotView>,
) -> JobsPlanningDirtyFamilyMask {
    let empty = EmptyJobsPlanningSnapshotView::default();
    match (previous, current) {
        (Some(previous), Some(current)) => {
            dirty_job_families_between_planning_views(previous, current)
        }
        (Some(previous), None) => dirty_job_families_between_planning_views(previous, &empty),
        (None, Some(current)) => dirty_job_families_between_planning_views(&empty, current),
        (None, None) => JobsPlanningDirtyFamilyMask::default(),
    }
}

fn mark_dirty_jobs_planning_inputs_from_field_season_changes(
    changed_season: Option<Res<WorldSeasonState>>,
    mut commands: Commands,
    mut dirtying: SettlementSimulationDirtying,
    fields: Query<&BelongsToSettlement, With<CultivatedField>>,
) {
    if !changed_season
        .as_ref()
        .is_some_and(|season| season.is_changed())
    {
        return;
    }

    let settlements = fields
        .iter()
        .map(|belongs_to| belongs_to.settlement())
        .collect::<BTreeSet<_>>();
    if settlements.is_empty() {
        return;
    }

    for settlement in settlements.iter().copied() {
        dirtying.mark_settlement_dirty(
            settlement,
            SettlementSimulationDirtyReason::JobsPlanningInputs,
        );
    }
    queue_jobs_planning_inputs_dirty_entities(&mut commands, settlements);
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct SettlementWorkforceCounts {
    living_workers: u32,
    living_population: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SettlementPublicStoragePlanningData {
    has_public_storage: bool,
    public_amounts: BTreeMap<ResourceId, u32>,
    seed_reserved: BTreeMap<ResourceId, u32>,
    public_available_capacity: u32,
}

impl SettlementPublicStoragePlanningData {
    fn from_summary(
        summary: &SettlementStorageSummary,
        has_public_storage: bool,
        seed_reserved: BTreeMap<ResourceId, u32>,
        public_available_capacity: u32,
    ) -> Self {
        Self {
            has_public_storage,
            public_amounts: summary.fetchable_public_amounts().into_iter().collect(),
            seed_reserved,
            public_available_capacity,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CachedFieldSeedDemandRow {
    field: Entity,
    crop: CropId,
    area: u32,
    lifecycle_stage: FieldLifecycleStage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CachedFieldWorkPlanningRow {
    field: Entity,
    crop: CropId,
    target_cell: GridPosition,
    footprint: FieldFootprint,
    lifecycle_stage: FieldLifecycleStage,
    seasonal_work: FieldSeasonalWorkState,
    harvest_state: FieldHarvestState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SettlementFieldSeedPlanningData {
    current_season: Season,
    fields: Vec<CachedFieldSeedDemandRow>,
    work_rows: Vec<CachedFieldWorkPlanningRow>,
}

impl Default for SettlementFieldSeedPlanningData {
    fn default() -> Self {
        Self {
            current_season: WORLD_CALENDAR.default_start_season(),
            fields: Vec::new(),
            work_rows: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
struct SettlementConstructionPlanningData {
    outstanding_construction: Vec<(Entity, ResourceId, u32)>,
    construction_sites: Vec<ConstructionPlanningSite>,
}

#[derive(Clone, Copy)]
struct SettlementJobsPlanningEntryContext<'a> {
    settlement: Entity,
    summary: &'a SettlementStorageSummary,
    resource_targets: &'a SettlementResourceTargets,
    unlock_state: &'a SettlementUnlockState,
}

struct SettlementJobsPlanningEntryBuilder<'a> {
    recipe_catalog: &'a RecipeCatalog,
    construction_catalog: &'a ConstructionCatalog,
    resource_catalog: &'a ResourceCatalog,
    crop_catalog: &'a CropCatalog,
    presentation_catalog: &'a ResourcePresentationCatalog,
    economy_policy: &'a EconomyPolicy,
}

impl SettlementJobsPlanningEntryBuilder<'_> {
    fn build_target_deficits(
        context: SettlementJobsPlanningEntryContext<'_>,
    ) -> BTreeMap<ResourceId, u32> {
        derive_target_deficits(context.summary, context.resource_targets)
            .into_iter()
            .collect()
    }

    fn build_food_demand(
        &self,
        fields: &SettlementFieldSeedPlanningData,
        public_storage: &SettlementPublicStoragePlanningData,
        context: SettlementJobsPlanningEntryContext<'_>,
        living_population: u32,
        workstations: &[SortedWorkstation],
    ) -> FoodDemandSnapshot {
        let sowing_rows = fields
            .work_rows
            .iter()
            .filter_map(|field| {
                let crop = self.crop_catalog.try_definition(field.crop)?;
                matches!(
                    next_field_work_step(
                        field.lifecycle_stage,
                        &field.seasonal_work,
                        crop,
                        fields.current_season,
                    ),
                    Some(CropWorkKind::Plowing | CropWorkKind::Sowing)
                )
                .then_some(SeedDemandFieldRow {
                    crop: field.crop,
                    area: 1,
                    lifecycle_stage: field.lifecycle_stage,
                })
            })
            .collect::<Vec<_>>();
        let protected_dual_use_amounts = demand::build_protected_seed_amounts(
            &sowing_rows,
            fields.current_season,
            &public_storage.public_amounts,
            &public_storage.seed_reserved,
            self.crop_catalog,
        );
        let built_workstations = workstations
            .iter()
            .map(|workstation| workstation.building_kind.clone())
            .collect::<Vec<_>>();
        let food_availability_workstations = workstations
            .iter()
            .map(|workstation| FoodAvailabilityWorkstationSnapshot {
                buffers: workstation.buffers.clone(),
                reserved_output: BTreeMap::new(),
                workbenches: workstation.workbenches.clone(),
            })
            .collect::<Vec<_>>();

        demand::build_food_demand_snapshot_with_context(
            context.summary,
            context.resource_targets,
            living_population,
            demand::FoodDemandBuildContext {
                economy_policy: self.economy_policy,
                resource_catalog: self.resource_catalog,
                presentation_catalog: self.presentation_catalog,
                recipe_catalog: self.recipe_catalog,
                projection: demand::FoodDemandProjectionContext {
                    protected_dual_use_amounts: Some(&protected_dual_use_amounts),
                    unlock_state: Some(context.unlock_state),
                    construction_catalog: Some(self.construction_catalog),
                    built_workstations: Some(&built_workstations),
                    workstations: &food_availability_workstations,
                },
            },
        )
    }

    fn build_seed_demand(
        &self,
        fields: &SettlementFieldSeedPlanningData,
        public_storage: &SettlementPublicStoragePlanningData,
        context: SettlementJobsPlanningEntryContext<'_>,
        food_demand: &FoodDemandSnapshot,
    ) -> SeedDemandSnapshot {
        let sowing_rows = fields
            .work_rows
            .iter()
            .filter_map(|field| {
                let crop = self.crop_catalog.try_definition(field.crop)?;
                matches!(
                    next_field_work_step(
                        field.lifecycle_stage,
                        &field.seasonal_work,
                        crop,
                        fields.current_season,
                    ),
                    Some(CropWorkKind::Plowing | CropWorkKind::Sowing)
                )
                .then_some(SeedDemandFieldRow {
                    crop: field.crop,
                    area: 1,
                    lifecycle_stage: field.lifecycle_stage,
                })
            })
            .collect::<Vec<_>>();

        demand::build_seed_demand_snapshot(
            &sowing_rows,
            fields.current_season,
            &public_storage.public_amounts,
            &public_storage.seed_reserved,
            self.crop_catalog,
            demand::SeedDemandChainContext {
                summary: context.summary,
                food_demand,
                recipe_catalog: self.recipe_catalog,
            },
        )
    }

    fn build_field_work_snapshot(
        &self,
        fields: &SettlementFieldSeedPlanningData,
        public_storage: &SettlementPublicStoragePlanningData,
        seed_demand: &SeedDemandSnapshot,
    ) -> SettlementFieldWorkSnapshot {
        let mut rows = fields
            .work_rows
            .iter()
            .filter_map(|field| {
                let crop = self.crop_catalog.try_definition(field.crop)?;
                field_work_planning_row(
                    field,
                    crop,
                    fields.current_season,
                    &public_storage.public_amounts,
                    &public_storage.seed_reserved,
                    seed_demand,
                    public_storage.public_available_capacity,
                )
            })
            .collect::<Vec<_>>();
        rows.sort_by_key(field_work_snapshot_row_key);

        SettlementFieldWorkSnapshot {
            current_season: fields.current_season,
            has_public_storage: public_storage.has_public_storage,
            source_cell_count: fields.work_rows.len(),
            rows,
        }
    }

    fn build_workstation_snapshot(
        &self,
        context: SettlementJobsPlanningEntryContext<'_>,
        citizens: &[CitizenPortableRow<'_>],
        sorted_workstations: Vec<SortedWorkstation>,
        food_demand: &FoodDemandSnapshot,
        seed_demand: &SeedDemandSnapshot,
    ) -> SettlementWorkstationSnapshot {
        SettlementWorkstationSnapshot::new(
            self.recipe_catalog,
            citizens,
            sorted_workstations,
            WorkstationSnapshotContext {
                construction_catalog: self.construction_catalog,
                settlement: context.settlement,
                summary: context.summary,
                resource_targets: context.resource_targets,
                food_demand,
                seed_demand,
                unlock_state: context.unlock_state,
                work_category: JobKind::HaulToWorkstationInput.work_category(),
            },
        )
    }
}

fn field_work_planning_row(
    field: &CachedFieldWorkPlanningRow,
    crop: &CropDefinition,
    current_season: Season,
    public_amounts: &BTreeMap<ResourceId, u32>,
    seed_reserved: &BTreeMap<ResourceId, u32>,
    seed_demand: &SeedDemandSnapshot,
    public_available_capacity: u32,
) -> Option<FieldWorkPlanningRow> {
    let next_kind = next_field_work_step(
        field.lifecycle_stage,
        &field.seasonal_work,
        crop,
        current_season,
    );
    let next_work = next_kind.and_then(|kind| crop.work_step(kind));
    let next_step = next_kind.and_then(field_work_step_for_crop_work_kind);
    let next_step = next_step?;
    let is_sowing = next_step == FieldWorkStep::Sowing;
    let seed_required = if is_sowing {
        u32::from(crop.seed_per_cell)
    } else {
        0
    };
    let seed_public_amount = if is_sowing {
        seed_demand.public_available_for_seed(crop.seed_resource)
    } else {
        0
    };
    let seed_food_protected_amount = if is_sowing {
        seed_demand.food_protected_for_resource(crop.seed_resource)
    } else {
        0
    };
    let seed_reserved_amount = if is_sowing {
        seed_reserved
            .get(&crop.seed_resource)
            .copied()
            .unwrap_or_default()
    } else {
        0
    };
    let required_tool = next_work.and_then(|work| work.required_tool);
    let required_tool_public_amount =
        required_tool.map(|tool| public_amounts.get(&tool).copied().unwrap_or_default());

    Some(FieldWorkPlanningRow {
        field: field.field,
        crop: field.crop,
        crop_label: crop.label.clone(),
        field_label: crop.field_label.clone(),
        target_cell: field.target_cell,
        area: 1,
        footprint: field.footprint.clone(),
        lifecycle_stage: field.lifecycle_stage,
        seasonal_work: field.seasonal_work.clone(),
        harvest_state: field.harvest_state,
        seed_resource: crop.seed_resource,
        seed_per_cell: crop.seed_per_cell,
        seed_required,
        seed_public_amount,
        seed_food_protected_amount,
        seed_reserved_amount,
        harvest_resource: crop.harvest_resource,
        harvest_storage_available_capacity: if next_step == FieldWorkStep::Harvesting {
            public_available_capacity
        } else {
            0
        },
        yield_per_cell: crop.yield_per_cell,
        next_step: Some(next_step),
        work_duration: next_work.and_then(|work| work.duration),
        required_tool,
        required_tool_public_amount,
    })
}

fn field_work_step_for_crop_work_kind(kind: CropWorkKind) -> Option<FieldWorkStep> {
    match kind {
        CropWorkKind::Plowing => Some(FieldWorkStep::Plowing),
        CropWorkKind::Sowing => Some(FieldWorkStep::Sowing),
        CropWorkKind::Tending => Some(FieldWorkStep::Tending),
        CropWorkKind::Harvesting => Some(FieldWorkStep::Harvesting),
        CropWorkKind::Inactive => None,
    }
}

#[derive(Debug, Clone, PartialEq)]
struct SettlementTuningSnapshotUpdate {
    position: Option<GridPosition>,
    resource_targets: SettlementResourceTargets,
    labor_priorities: SettlementLaborPriorities,
    unlock_state: SettlementUnlockState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SettlementWorkforceSnapshotUpdate {
    living_workers: u32,
    living_population: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SettlementPublicStorageSnapshotUpdate {
    summary: SettlementStorageSummary,
    has_public_storage: bool,
    public_available_capacity: u32,
    public_amounts: BTreeMap<ResourceId, u32>,
}

#[derive(Debug, Clone, PartialEq)]
struct SettlementConstructionSnapshotUpdate {
    outstanding_construction: Vec<(Entity, ResourceId, u32)>,
    construction_sites: Vec<ConstructionPlanningSite>,
}

#[derive(Debug, Clone, PartialEq)]
struct SettlementWorkstationSnapshotUpdate {
    sorted_workstations: Option<Vec<SortedWorkstation>>,
    context: WorkstationPlanningContextData,
}

#[derive(Debug, Default, Clone, PartialEq)]
struct SettlementJobsPlanningSnapshotUpdate {
    tuning: Option<SettlementTuningSnapshotUpdate>,
    workforce: Option<SettlementWorkforceSnapshotUpdate>,
    public_storage: Option<SettlementPublicStorageSnapshotUpdate>,
    construction: Option<SettlementConstructionSnapshotUpdate>,
    target_deficits: Option<BTreeMap<ResourceId, u32>>,
    food_demand: Option<FoodDemandSnapshot>,
    field_work: Option<SettlementFieldWorkSnapshot>,
    workstation: Option<SettlementWorkstationSnapshotUpdate>,
    seed_demand: Option<SeedDemandSnapshot>,
}

impl SettlementJobsPlanningSnapshotUpdate {
    fn has_changes(&self) -> bool {
        self.tuning.is_some()
            || self.workforce.is_some()
            || self.public_storage.is_some()
            || self.construction.is_some()
            || self.target_deficits.is_some()
            || self.food_demand.is_some()
            || self.seed_demand.is_some()
            || self.field_work.is_some()
            || self.workstation.is_some()
    }
}

struct SettlementJobsPlanningSnapshotDelta<'a> {
    previous: &'a SettlementJobsPlanningSnapshot,
    update: &'a SettlementJobsPlanningSnapshotUpdate,
}

impl<'a> SettlementJobsPlanningSnapshotDelta<'a> {
    fn new(
        previous: &'a SettlementJobsPlanningSnapshot,
        update: &'a SettlementJobsPlanningSnapshotUpdate,
    ) -> Self {
        Self { previous, update }
    }

    fn current_inputs(&'a self) -> JobsPlanningDependencyInputs<'a> {
        let workstation = self.update.workstation.as_ref();
        JobsPlanningDependencyInputs {
            position: self
                .update
                .tuning
                .as_ref()
                .map_or(self.previous.position, |tuning| tuning.position),
            resource_targets: self
                .update
                .tuning
                .as_ref()
                .map_or(&self.previous.resource_targets, |tuning| {
                    &tuning.resource_targets
                }),
            target_deficits: self
                .update
                .target_deficits
                .as_ref()
                .unwrap_or(&self.previous.target_deficits),
            food_demand: self
                .update
                .food_demand
                .as_ref()
                .unwrap_or(&self.previous.food_demand),
            seed_demand: self
                .update
                .seed_demand
                .as_ref()
                .unwrap_or(&self.previous.seed_demand),
            labor_priorities: self
                .update
                .tuning
                .as_ref()
                .map_or(&self.previous.labor_priorities, |tuning| {
                    &tuning.labor_priorities
                }),
            unlock_state: self
                .update
                .tuning
                .as_ref()
                .map_or(&self.previous.unlock_state, |tuning| &tuning.unlock_state),
            has_public_storage: self
                .update
                .public_storage
                .as_ref()
                .map_or(self.previous.has_public_storage, |public_storage| {
                    public_storage.has_public_storage
                }),
            public_available_capacity: self
                .update
                .public_storage
                .as_ref()
                .map_or(self.previous.public_available_capacity, |public_storage| {
                    public_storage.public_available_capacity
                }),
            living_workers: self
                .update
                .workforce
                .as_ref()
                .map_or(self.previous.living_workers, |workforce| {
                    workforce.living_workers
                }),
            living_population: self
                .update
                .workforce
                .as_ref()
                .map_or(self.previous.living_population, |workforce| {
                    workforce.living_population
                }),
            public_amounts: self
                .update
                .public_storage
                .as_ref()
                .map_or(&self.previous.public_amounts, |public_storage| {
                    &public_storage.public_amounts
                }),
            outstanding_construction: self
                .update
                .construction
                .as_ref()
                .map_or(&self.previous.outstanding_construction, |construction| {
                    &construction.outstanding_construction
                }),
            construction_sites: self
                .update
                .construction
                .as_ref()
                .map_or(&self.previous.construction_sites, |construction| {
                    &construction.construction_sites
                }),
            field_work: self
                .update
                .field_work
                .as_ref()
                .unwrap_or(&self.previous.field_work),
            workstation_context: workstation
                .map_or(&self.previous.workstation.context, |workstation| {
                    &workstation.context
                }),
            workstation_rows: workstation
                .and_then(|workstation| workstation.sorted_workstations.as_deref())
                .unwrap_or(&self.previous.workstation.sorted_workstations),
        }
    }
}

fn dirty_job_families_for_snapshot_update(
    previous: &SettlementJobsPlanningSnapshot,
    update: &SettlementJobsPlanningSnapshotUpdate,
) -> JobsPlanningDirtyFamilyMask {
    let previous_inputs = jobs_planning_dependency_inputs(previous);
    let delta = SettlementJobsPlanningSnapshotDelta::new(previous, update);
    let current_inputs = delta.current_inputs();

    let gathering_priority_changed = update.tuning.as_ref().is_some_and(|tuning| {
        labor_priority(&previous.labor_priorities, WorkCategory::Gathering)
            != labor_priority(&tuning.labor_priorities, WorkCategory::Gathering)
    });
    let hauling_priority_changed = update.tuning.as_ref().is_some_and(|tuning| {
        labor_priority(&previous.labor_priorities, WorkCategory::Hauling)
            != labor_priority(&tuning.labor_priorities, WorkCategory::Hauling)
    });
    let construction_priority_changed = update.tuning.as_ref().is_some_and(|tuning| {
        labor_priority(&previous.labor_priorities, WorkCategory::Construction)
            != labor_priority(&tuning.labor_priorities, WorkCategory::Construction)
    });
    let forestry_priority_changed = update.tuning.as_ref().is_some_and(|tuning| {
        labor_priority(&previous.labor_priorities, WorkCategory::Forestry)
            != labor_priority(&tuning.labor_priorities, WorkCategory::Forestry)
    });
    let farming_priority_changed = update.tuning.as_ref().is_some_and(|tuning| {
        labor_priority(&previous.labor_priorities, WorkCategory::Farming)
            != labor_priority(&tuning.labor_priorities, WorkCategory::Farming)
    });
    let processing_priority_changed = update.tuning.as_ref().is_some_and(|tuning| {
        labor_priority(&previous.labor_priorities, WorkCategory::Processing)
            != labor_priority(&tuning.labor_priorities, WorkCategory::Processing)
    });
    let position_changed = update
        .tuning
        .as_ref()
        .is_some_and(|tuning| previous.position != tuning.position);
    let unlock_state_changed = update
        .tuning
        .as_ref()
        .is_some_and(|tuning| previous.unlock_state != tuning.unlock_state);
    let has_public_storage_changed = update
        .public_storage
        .as_ref()
        .is_some_and(|public_storage| {
            previous.has_public_storage != public_storage.has_public_storage
        });
    let public_available_capacity_changed =
        update
            .public_storage
            .as_ref()
            .is_some_and(|public_storage| {
                previous.public_available_capacity != public_storage.public_available_capacity
            });
    let public_amounts_changed = update
        .public_storage
        .as_ref()
        .is_some_and(|public_storage| previous.public_amounts != public_storage.public_amounts);
    let living_workers_changed = update
        .workforce
        .as_ref()
        .is_some_and(|workforce| previous.living_workers != workforce.living_workers);
    let target_deficits_changed = update
        .target_deficits
        .as_ref()
        .is_some_and(|target_deficits| previous.target_deficits != *target_deficits);
    let food_demand_changed = update
        .food_demand
        .as_ref()
        .is_some_and(|food_demand| previous.food_demand != *food_demand);
    let seed_demand_changed = update
        .seed_demand
        .as_ref()
        .is_some_and(|seed_demand| previous.seed_demand != *seed_demand);
    let outstanding_construction_changed =
        update.construction.as_ref().is_some_and(|construction| {
            previous.outstanding_construction != construction.outstanding_construction
        });
    let construction_sites_changed = update
        .construction
        .as_ref()
        .is_some_and(|construction| previous.construction_sites != construction.construction_sites);
    let field_work_changed = update
        .field_work
        .as_ref()
        .is_some_and(|field_work| previous.field_work != *field_work);
    let workstation_context_changed = update
        .workstation
        .as_ref()
        .is_some_and(|workstation| previous.workstation.context != workstation.context);
    let workstation_input_rows_changed = update
        .workstation
        .as_ref()
        .and_then(|workstation| workstation.sorted_workstations.as_deref())
        .is_some_and(|rows| {
            workstation_input_rows_changed(&previous.workstation.sorted_workstations, rows)
        });
    let recipe_execution_rows_changed = update
        .workstation
        .as_ref()
        .and_then(|workstation| workstation.sorted_workstations.as_deref())
        .is_some_and(|rows| {
            recipe_execution_workstation_rows_changed(
                &previous.workstation.sorted_workstations,
                rows,
            )
        });
    let workstation_output_changed = update
        .workstation
        .as_ref()
        .and_then(|workstation| workstation.sorted_workstations.as_deref())
        .is_some_and(|rows| {
            workstation_output_rows_changed(
                previous.has_public_storage,
                &previous.workstation.sorted_workstations,
                current_inputs.has_public_storage,
                rows,
            )
        });

    let mut families = JobsPlanningDirtyFamilyMask::default();
    if has_public_storage_changed
        || public_available_capacity_changed
        || target_deficits_changed
        || food_demand_changed
        || public_amounts_changed
        || outstanding_construction_changed
        || gathering_priority_changed
    {
        families.insert(JobsPlanningDirtyFamily::Harvest);
    }
    if has_public_storage_changed
        || unlock_state_changed
        || target_deficits_changed
        || food_demand_changed
        || public_amounts_changed
        || living_workers_changed
        || position_changed
        || gathering_priority_changed
    {
        families.insert(JobsPlanningDirtyFamily::Hunt);
    }
    if has_public_storage_changed || hauling_priority_changed {
        families.insert(JobsPlanningDirtyFamily::PublicStorageHaul);
    }
    if (construction_priority_changed || public_amounts_changed || construction_sites_changed)
        && construction_supply_dependencies_changed(&previous_inputs, &current_inputs)
    {
        families.insert(JobsPlanningDirtyFamily::ConstructionSupply);
    }
    if (construction_priority_changed || construction_sites_changed)
        && construction_work_dependencies_changed(&previous_inputs, &current_inputs)
    {
        families.insert(JobsPlanningDirtyFamily::ConstructionWork);
    }
    if forestry_priority_changed {
        families.insert(JobsPlanningDirtyFamily::Forestry);
    }
    if (farming_priority_changed || field_work_changed)
        && field_work_dependencies_changed(&previous_inputs, &current_inputs)
    {
        families.insert(JobsPlanningDirtyFamily::FieldWork);
    }
    if (processing_priority_changed
        || has_public_storage_changed
        || living_workers_changed
        || target_deficits_changed
        || food_demand_changed
        || seed_demand_changed
        || unlock_state_changed
        || workstation_context_changed
        || recipe_execution_rows_changed)
        && recipe_execution_dependencies_changed(&previous_inputs, &current_inputs)
    {
        families.insert(JobsPlanningDirtyFamily::RecipeExecution);
    }
    if (processing_priority_changed
        || has_public_storage_changed
        || living_workers_changed
        || target_deficits_changed
        || food_demand_changed
        || unlock_state_changed
        || workstation_output_changed)
        && workstation_output_dependencies_changed(&previous_inputs, &current_inputs)
    {
        families.insert(JobsPlanningDirtyFamily::WorkstationOutput);
    }
    if (processing_priority_changed
        || public_amounts_changed
        || target_deficits_changed
        || food_demand_changed
        || seed_demand_changed
        || unlock_state_changed
        || workstation_context_changed
        || workstation_input_rows_changed)
        && workstation_input_dependencies_changed(&previous_inputs, &current_inputs)
    {
        families.insert(JobsPlanningDirtyFamily::WorkstationInput);
    }

    families
}

pub type ConstructionPlanningSite = ConstructionSiteSnapshot;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Reflect)]
#[reflect(Component)]
pub struct JobBehaviorKey(pub u64);

impl JobBehaviorKey {
    pub const fn from_authored_key(key: &str) -> Self {
        Self(stable_job_behavior_key_hash(key))
    }

    pub const fn raw(self) -> u64 {
        self.0
    }
}

pub mod job_behavior_keys {
    use super::JobBehaviorKey;

    pub const HARVEST: JobBehaviorKey = JobBehaviorKey::from_authored_key("harvest");
    pub const HUNT: JobBehaviorKey = JobBehaviorKey::from_authored_key("hunt");
    pub const FORESTRY_WORK: JobBehaviorKey = JobBehaviorKey::from_authored_key("forestry_work");
    pub const FIELD_WORK: JobBehaviorKey = JobBehaviorKey::from_authored_key("field_work");
    pub const HAUL_TO_PUBLIC_STORAGE: JobBehaviorKey =
        JobBehaviorKey::from_authored_key("haul_to_public_storage");
    pub const HAUL_TO_CONSTRUCTION: JobBehaviorKey =
        JobBehaviorKey::from_authored_key("haul_to_construction");
    pub const CONSTRUCTION_WORK: JobBehaviorKey =
        JobBehaviorKey::from_authored_key("construction_work");
    pub const HAUL_TO_WORKSTATION_INPUT: JobBehaviorKey =
        JobBehaviorKey::from_authored_key("haul_to_workstation_input");
    pub const RECIPE_EXECUTION: JobBehaviorKey =
        JobBehaviorKey::from_authored_key("recipe_execution");
    pub const HAUL_WORKSTATION_OUTPUT_TO_STORAGE: JobBehaviorKey =
        JobBehaviorKey::from_authored_key("haul_workstation_output_to_storage");
}

#[derive(
    Component,
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    IntoStaticStr,
    EnumIter,
    Display,
    EnumCount,
    Reflect,
    Serialize,
    Deserialize,
)]
#[reflect(Component, Serialize, Deserialize)]
pub enum JobKind {
    Harvest,
    Hunt,
    ForestryWork,
    FieldWork,
    HaulToPublicStorage,
    HaulToConstruction,
    ConstructionWork,
    HaulToWorkstationInput,
    RecipeExecution,
    HaulWorkstationOutputToStorage,
}

impl JobKind {
    pub fn diagnostic_label(self) -> &'static str {
        self.into()
    }

    pub const fn perf_counter_label(self) -> &'static str {
        match self {
            Self::Harvest => "harvest",
            Self::Hunt => "hunt",
            Self::ForestryWork => "forestry_work",
            Self::FieldWork => "field_work",
            Self::HaulToPublicStorage => "haul_to_public_storage",
            Self::HaulToConstruction => "haul_to_construction",
            Self::ConstructionWork => "construction_work",
            Self::HaulToWorkstationInput => "haul_to_workstation_input",
            Self::RecipeExecution => "recipe_execution",
            Self::HaulWorkstationOutputToStorage => "haul_workstation_output_to_storage",
        }
    }

    pub const fn behavior_key(self) -> JobBehaviorKey {
        match self {
            Self::Harvest => job_behavior_keys::HARVEST,
            Self::Hunt => job_behavior_keys::HUNT,
            Self::ForestryWork => job_behavior_keys::FORESTRY_WORK,
            Self::FieldWork => job_behavior_keys::FIELD_WORK,
            Self::HaulToPublicStorage => job_behavior_keys::HAUL_TO_PUBLIC_STORAGE,
            Self::HaulToConstruction => job_behavior_keys::HAUL_TO_CONSTRUCTION,
            Self::ConstructionWork => job_behavior_keys::CONSTRUCTION_WORK,
            Self::HaulToWorkstationInput => job_behavior_keys::HAUL_TO_WORKSTATION_INPUT,
            Self::RecipeExecution => job_behavior_keys::RECIPE_EXECUTION,
            Self::HaulWorkstationOutputToStorage => {
                job_behavior_keys::HAUL_WORKSTATION_OUTPUT_TO_STORAGE
            }
        }
    }

    pub const fn work_category(self) -> WorkCategory {
        match self {
            Self::Harvest | Self::Hunt => WorkCategory::Gathering,
            Self::ForestryWork => WorkCategory::Forestry,
            Self::FieldWork => WorkCategory::Farming,
            Self::HaulToConstruction | Self::ConstructionWork => WorkCategory::Construction,
            Self::HaulToPublicStorage => WorkCategory::Hauling,
            Self::HaulToWorkstationInput
            | Self::RecipeExecution
            | Self::HaulWorkstationOutputToStorage => WorkCategory::Processing,
        }
    }
}

#[derive(
    Component,
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    IntoStaticStr,
    EnumIter,
    Display,
    Reflect,
)]
#[reflect(Component)]
pub enum FieldWorkStep {
    Plowing,
    Sowing,
    Tending,
    Harvesting,
}

impl FieldWorkStep {
    pub fn diagnostic_label(self) -> &'static str {
        self.into()
    }

    pub const fn perf_counter_label(self) -> &'static str {
        match self {
            Self::Plowing => "plowing",
            Self::Sowing => "sowing",
            Self::Tending => "tending",
            Self::Harvesting => "harvesting",
        }
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash, Reflect)]
#[reflect(Component)]
pub struct FieldWorkCell(pub GridPosition);

impl FieldWorkCell {
    pub const fn new(position: GridPosition) -> Self {
        Self(position)
    }

    pub const fn grid_position(self) -> GridPosition {
        self.0
    }
}

impl Ord for FieldWorkCell {
    fn cmp(&self, other: &Self) -> Ordering {
        let self_coords = self.0.coords();
        let other_coords = other.0.coords();
        (self_coords.x, self_coords.y).cmp(&(other_coords.x, other_coords.y))
    }
}

impl PartialOrd for FieldWorkCell {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

const fn stable_job_behavior_key_hash(key: &str) -> u64 {
    const FNV_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
    const FNV_PRIME: u64 = 0x100000001b3;

    let mut hash = FNV_OFFSET_BASIS;
    let bytes = key.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        hash ^= bytes[index] as u64;
        hash = hash.wrapping_mul(FNV_PRIME);
        index += 1;
    }
    hash
}

#[derive(
    Component,
    Debug,
    Default,
    Clone,
    Copy,
    PartialEq,
    Eq,
    IntoStaticStr,
    Display,
    EnumIter,
    EnumCount,
    Reflect,
    Serialize,
    Deserialize,
)]
#[reflect(Component, Serialize, Deserialize)]
pub enum JobLifecycle {
    #[default]
    Open,
    Claimed,
    Blocked,
    Suspended,
    Completed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidJobTransition {
    pub from: JobLifecycle,
    pub to: JobLifecycle,
}

impl std::fmt::Display for InvalidJobTransition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Invalid job lifecycle transition from {:?} to {:?}",
            self.from, self.to
        )
    }
}

impl std::error::Error for InvalidJobTransition {}

impl JobLifecycle {
    pub fn transition(self, next: JobLifecycle) -> Result<Self, InvalidJobTransition> {
        if self == next {
            return Ok(next);
        }

        let valid = matches!(
            (self, next),
            (Self::Open, Self::Claimed | Self::Blocked | Self::Cancelled)
                | (
                    Self::Claimed,
                    Self::Completed | Self::Blocked | Self::Suspended | Self::Cancelled
                )
                | (
                    Self::Suspended | Self::Blocked | Self::Completed | Self::Cancelled,
                    Self::Open
                )
                | (Self::Suspended | Self::Blocked, Self::Cancelled)
        );

        if valid {
            Ok(next)
        } else {
            Err(InvalidJobTransition {
                from: self,
                to: next,
            })
        }
    }

    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Cancelled)
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Display, IntoStaticStr, Reflect, Serialize, Deserialize,
)]
#[reflect(Serialize, Deserialize)]
pub enum JobEndpoint {
    None,
    #[strum(serialize = "entity")]
    Entity(Entity),
    #[strum(serialize = "any_public_storage")]
    AnyPublicStorage,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum JobActionability {
    #[default]
    Actionable,
    Blocked(JobBlocker),
}

impl JobActionability {
    pub const fn lifecycle(self) -> JobLifecycle {
        match self {
            Self::Actionable => JobLifecycle::Open,
            Self::Blocked(_) => JobLifecycle::Blocked,
        }
    }

    pub const fn blocker(self) -> Option<JobBlocker> {
        match self {
            Self::Actionable => None,
            Self::Blocked(blocker) => Some(blocker),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Serialize, Deserialize)]
pub enum JobBlocker {
    MissingTool {
        tool: ResourceId,
    },
    RouteUnavailable {
        source: JobEndpoint,
        destination: JobEndpoint,
    },
    DestinationFull {
        destination: JobEndpoint,
    },
    SourceDepleted {
        source: JobEndpoint,
    },
    SourceProtectedForFood {
        source: JobEndpoint,
        resource: ResourceId,
    },
    SourceRegrowing {
        source: JobEndpoint,
    },
    ConstructionSiteInvalid {
        site: Entity,
        reason: ConstructionSiteJobBlocker,
    },
    WorkstationInvalid {
        workstation: Entity,
        reason: WorkstationJobBlocker,
    },
}

impl JobBlocker {
    pub const fn perf_counter_label(self) -> &'static str {
        match self {
            Self::MissingTool { .. } => "missing_tool",
            Self::RouteUnavailable { .. } => "route_unavailable",
            Self::DestinationFull { .. } => "destination_full",
            Self::SourceDepleted { .. } => "source_depleted",
            Self::SourceProtectedForFood { .. } => "source_protected_for_food",
            Self::SourceRegrowing { .. } => "source_regrowing",
            Self::ConstructionSiteInvalid { reason, .. } => match reason {
                ConstructionSiteJobBlocker::MissingMaterials => "construction_missing_materials",
                ConstructionSiteJobBlocker::NoBuilderCapacity => "construction_no_builder_capacity",
                ConstructionSiteJobBlocker::InvalidState => "construction_invalid_state",
            },
            Self::WorkstationInvalid { reason, .. } => match reason {
                WorkstationJobBlocker::StationStockFull => "workstation_station_stock_full",
                WorkstationJobBlocker::MissingWorkbenchInputs => {
                    "workstation_missing_workbench_inputs"
                }
                WorkstationJobBlocker::NoReadyWorkbench => "workstation_no_ready_workbench",
                WorkstationJobBlocker::NoExecutionSlots => "workstation_no_execution_slots",
                WorkstationJobBlocker::OutputBlocked => "workstation_output_blocked",
                WorkstationJobBlocker::InvalidState => "workstation_invalid_state",
            },
        }
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct JobBlockedBy(pub JobBlocker);

impl JobBlockedBy {
    pub const fn blocker(self) -> JobBlocker {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Serialize, Deserialize)]
pub enum JobBlockerWakeup {
    NavigationChanged,
    SettlementStorageResource(ResourceId),
    SourceEndpoint(JobEndpoint),
    DestinationEndpoint(JobEndpoint),
    ConstructionSiteState(Entity),
    WorkstationState(Entity),
}

impl JobBlockerWakeup {
    pub const fn perf_counter_label(self) -> &'static str {
        match self {
            Self::NavigationChanged => "navigation_changed",
            Self::SettlementStorageResource(_) => "settlement_storage_resource",
            Self::SourceEndpoint(_) => "source_endpoint",
            Self::DestinationEndpoint(_) => "destination_endpoint",
            Self::ConstructionSiteState(_) => "construction_site_state",
            Self::WorkstationState(_) => "workstation_state",
        }
    }
}

#[derive(Component, Debug, Clone, Default, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct JobBlockerWakeups(Vec<JobBlockerWakeup>);

impl JobBlockerWakeups {
    pub fn for_blocker(blocker: JobBlocker) -> Self {
        let wakeups = match blocker {
            JobBlocker::MissingTool { tool } => {
                vec![JobBlockerWakeup::SettlementStorageResource(tool)]
            }
            JobBlocker::RouteUnavailable {
                source,
                destination,
            } => vec![
                JobBlockerWakeup::NavigationChanged,
                JobBlockerWakeup::SourceEndpoint(source),
                JobBlockerWakeup::DestinationEndpoint(destination),
            ],
            JobBlocker::DestinationFull { destination } => {
                vec![JobBlockerWakeup::DestinationEndpoint(destination)]
            }
            JobBlocker::SourceDepleted { source } | JobBlocker::SourceRegrowing { source } => {
                vec![JobBlockerWakeup::SourceEndpoint(source)]
            }
            JobBlocker::SourceProtectedForFood { source, resource } => vec![
                JobBlockerWakeup::SourceEndpoint(source),
                JobBlockerWakeup::SettlementStorageResource(resource),
            ],
            JobBlocker::ConstructionSiteInvalid { site, .. } => {
                vec![JobBlockerWakeup::ConstructionSiteState(site)]
            }
            JobBlocker::WorkstationInvalid { workstation, .. } => {
                vec![JobBlockerWakeup::WorkstationState(workstation)]
            }
        };
        Self(wakeups)
    }

    pub fn with_wakeup(mut self, wakeup: JobBlockerWakeup) -> Self {
        if !self.0.contains(&wakeup) {
            self.0.push(wakeup);
        }
        self
    }

    pub fn iter(&self) -> impl Iterator<Item = &JobBlockerWakeup> {
        self.0.iter()
    }

    pub fn matches_navigation_change(&self) -> bool {
        self.iter()
            .any(|wakeup| *wakeup == JobBlockerWakeup::NavigationChanged)
    }

    pub fn matches_storage_change(&self, resource: Option<ResourceId>) -> bool {
        self.iter().any(|wakeup| match wakeup {
            JobBlockerWakeup::SettlementStorageResource(expected) => {
                resource.is_none_or(|resource| resource == *expected)
            }
            JobBlockerWakeup::SourceEndpoint(JobEndpoint::AnyPublicStorage)
            | JobBlockerWakeup::DestinationEndpoint(JobEndpoint::AnyPublicStorage) => true,
            _ => false,
        })
    }

    pub fn matches_entity_change(&self, entity: Entity) -> bool {
        self.iter().any(|wakeup| match wakeup {
            JobBlockerWakeup::SourceEndpoint(JobEndpoint::Entity(endpoint))
            | JobBlockerWakeup::DestinationEndpoint(JobEndpoint::Entity(endpoint))
            | JobBlockerWakeup::ConstructionSiteState(endpoint)
            | JobBlockerWakeup::WorkstationState(endpoint) => *endpoint == entity,
            _ => false,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Serialize, Deserialize)]
pub enum ConstructionSiteJobBlocker {
    MissingMaterials,
    NoBuilderCapacity,
    InvalidState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Serialize, Deserialize)]
pub enum WorkstationJobBlocker {
    StationStockFull,
    MissingWorkbenchInputs,
    NoReadyWorkbench,
    NoExecutionSlots,
    OutputBlocked,
    InvalidState,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct JobSource(pub JobEndpoint);

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct JobDestination(pub JobEndpoint);

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct JobResourceAmount {
    pub resource: ResourceId,
    pub amount: u32,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct JobWorkAmount(pub u16);

impl JobWorkAmount {
    pub fn as_game_duration(
        self,
        config: &crate::gameplay::world::GameTimeConfig,
    ) -> crate::gameplay::world::GameTimeDuration {
        crate::gameplay::world::GameTimeDuration::from_fixed_steps(self.0, config)
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct JobSlotIndex(pub u8);

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct JobRecipe(pub RecipeId);

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct JobRecipeExecutionContext(pub RecipeExecutionContext);

#[derive(
    Debug,
    Default,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Reflect,
    Serialize,
    Deserialize,
)]
#[reflect(Serialize, Deserialize)]
pub enum RecipeExecutionPhase {
    #[default]
    Attended,
    UnattendedStart,
    UnattendedUnload,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct JobRecipeExecutionPhase(pub RecipeExecutionPhase);

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct JobWorkbenchTarget(pub Entity);

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct JobHarvestDeliverySink(pub ResourceSink);

#[derive(
    Component,
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Reflect,
    Serialize,
    Deserialize,
)]
#[reflect(Component, Serialize, Deserialize)]
pub enum JobWorkstationInputPurpose {
    StationStock,
    WorkbenchInput,
}

#[derive(
    Debug,
    Default,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    IntoStaticStr,
    Display,
    EnumIter,
    EnumCount,
    Reflect,
    Serialize,
    Deserialize,
)]
#[reflect(Serialize, Deserialize)]
pub enum JobUrgency {
    Reserve,
    #[default]
    Normal,
    PipelineUnblocker,
    ImmediateFoodAccess,
    Survival,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct JobPriorityInputs {
    pub work_category: WorkCategory,
    pub labor_priority: i32,
    pub urgency: JobUrgency,
    pub target_deficit: u32,
}

impl JobPriorityInputs {
    pub const fn new(
        work_category: WorkCategory,
        labor_priority: i32,
        target_deficit: u32,
    ) -> Self {
        Self::new_with_urgency(
            work_category,
            labor_priority,
            JobUrgency::Normal,
            target_deficit,
        )
    }

    pub const fn new_with_urgency(
        work_category: WorkCategory,
        labor_priority: i32,
        urgency: JobUrgency,
        target_deficit: u32,
    ) -> Self {
        Self {
            work_category,
            labor_priority,
            urgency,
            target_deficit,
        }
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
#[relationship(relationship_target = ClaimedSettlementJobs)]
pub struct ClaimedByWorker(pub Entity);

impl ClaimedByWorker {
    pub const fn worker(self) -> Entity {
        self.0
    }
}

#[derive(Component, Debug, Default)]
#[relationship_target(relationship = ClaimedByWorker)]
pub struct ClaimedSettlementJobs(Vec<Entity>);

impl ClaimedSettlementJobs {
    pub fn contains(&self, entity: Entity) -> bool {
        self.0.contains(&entity)
    }

    pub fn iter(&self) -> impl Iterator<Item = Entity> + '_ {
        self.0.iter().copied()
    }
}

#[derive(
    Component, Debug, Default, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize,
)]
#[reflect(Component, Serialize, Deserialize)]
pub struct NeedsPublicStorageHauling;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct CarryRecoveryTarget {
    pub resource: ResourceId,
    pub input_target: Entity,
}

#[derive(
    Component, Debug, Default, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize,
)]
#[reflect(Component, Serialize, Deserialize)]
pub struct SuppressPublicStorageHaulJobs;

#[derive(
    Component, Debug, Default, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize,
)]
#[reflect(Component, Serialize, Deserialize)]
pub struct PlannerManagedJob;

type CitizenPortableRow<'a> = (
    Entity,
    &'a BelongsToSettlement,
    &'a LifeState,
    &'a CitizenCapabilities,
    Option<&'a Inventory>,
);

pub const PORTABLE_RECIPE_SMALL_DEFICIT_THRESHOLD: u32 = 1;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct JobAssignedWorker(pub Entity);

impl JobAssignedWorker {
    pub const fn worker(self) -> Entity {
        self.0
    }
}

#[derive(QueryData)]
#[query_data(mutable)]
pub struct NonTransferJobPayloadQuery {
    pub resource_amount: Option<&'static mut JobResourceAmount>,
    pub work_amount: Option<&'static mut JobWorkAmount>,
    pub slot_index: Option<&'static mut JobSlotIndex>,
    pub recipe: Option<&'static mut JobRecipe>,
    pub execution_context: Option<&'static mut JobRecipeExecutionContext>,
    pub execution_phase: Option<&'static mut JobRecipeExecutionPhase>,
    pub harvest_delivery_sink: Option<&'static mut JobHarvestDeliverySink>,
    pub workbench_target: Option<&'static mut JobWorkbenchTarget>,
    pub field_work_step: Option<&'static mut FieldWorkStep>,
    pub field_work_cell: Option<&'static mut FieldWorkCell>,
    pub assigned_worker: Option<&'static mut JobAssignedWorker>,
}

#[derive(QueryData)]
#[query_data(mutable)]
pub struct TransferJobRow {
    pub entity: Entity,
    pub belongs_to: &'static BelongsToSettlement,
    pub kind: &'static JobKind,
    pub behavior_key: Option<&'static mut JobBehaviorKey>,
    pub planner_managed: Has<PlannerManagedJob>,
    pub source: &'static mut JobSource,
    pub destination: &'static mut JobDestination,
    pub resource_amount: &'static mut JobResourceAmount,
    pub recipe: Option<&'static JobRecipe>,
    pub priority_inputs: &'static mut JobPriorityInputs,
    pub lifecycle: &'static mut JobLifecycle,
    pub blocked_by: Option<&'static JobBlockedBy>,
    pub claimed_by: Option<&'static ClaimedByWorker>,
    pub assigned_worker: Option<&'static mut JobAssignedWorker>,
}

#[derive(QueryData)]
#[query_data(mutable)]
pub struct NonTransferJobRow {
    pub entity: Entity,
    pub belongs_to: &'static BelongsToSettlement,
    pub kind: &'static JobKind,
    pub behavior_key: Option<&'static mut JobBehaviorKey>,
    pub planner_managed: Has<PlannerManagedJob>,
    pub source: &'static mut JobSource,
    pub destination: &'static mut JobDestination,
    pub payload: NonTransferJobPayloadQuery,
    pub priority_inputs: &'static mut JobPriorityInputs,
    pub lifecycle: &'static mut JobLifecycle,
    pub blocked_by: Option<&'static JobBlockedBy>,
    pub claimed_by: Option<&'static ClaimedByWorker>,
}

pub(super) type TransferJobQuery<'w, 's> = Query<'w, 's, TransferJobRow, With<SettlementJob>>;

pub(super) type NonTransferJobQuery<'w, 's> = Query<'w, 's, NonTransferJobRow, With<SettlementJob>>;

#[derive(QueryData)]
pub struct BlockedPlannerManagedJobWakeupRow {
    pub belongs_to: &'static BelongsToSettlement,
    pub kind: &'static JobKind,
    pub planner_managed: Has<PlannerManagedJob>,
    pub lifecycle: &'static JobLifecycle,
    pub wakeups: Option<&'static JobBlockerWakeups>,
}

pub(super) type BlockedPlannerManagedJobWakeupQuery<'w, 's> =
    Query<'w, 's, BlockedPlannerManagedJobWakeupRow, With<SettlementJob>>;

#[derive(QueryData)]
#[query_data(mutable)]
struct ClaimConsistencyRepairRow {
    entity: Entity,
    belongs_to: &'static BelongsToSettlement,
    kind: &'static JobKind,
    planner_managed: Has<PlannerManagedJob>,
    lifecycle: &'static mut JobLifecycle,
    claimed_by: Option<&'static ClaimedByWorker>,
}

const HUNT_WORK_TICKS: u16 = 36;

#[derive(SystemParam)]
struct JobsPlanningCatalogResources<'w> {
    recipe_catalog: Option<Res<'w, RecipeCatalog>>,
    construction_catalog: Option<Res<'w, ConstructionCatalog>>,
    resource_catalog: Res<'w, ResourceCatalog>,
    crop_catalog: Option<Res<'w, CropCatalog>>,
    presentation_catalog: Res<'w, ResourcePresentationCatalog>,
    economy_policy: Res<'w, EconomyPolicy>,
}

#[derive(SystemParam)]
struct JobsPlanningInputQueries<'w, 's> {
    settlements: Query<
        'w,
        's,
        (
            Entity,
            Option<&'static GridPosition>,
            &'static SettlementStorageSummary,
            &'static SettlementResourceTargets,
            &'static SettlementLaborPriorities,
            &'static SettlementUnlockState,
        ),
        With<Settlement>,
    >,
    settlement_members: Query<'w, 's, &'static SettlementMembers, With<Settlement>>,
    settlement_reservation_members:
        Query<'w, 's, &'static SettlementReservationMembers, With<Settlement>>,
    settlement_storage_members: Query<'w, 's, &'static SettlementStorageMembers, With<Settlement>>,
    storage_locations: Query<'w, 's, &'static StorageAccess>,
    storage_inventories: Query<
        'w,
        's,
        (
            &'static Inventory,
            Option<&'static PublicStorageCapacity>,
            Has<DepletableStorage>,
        ),
    >,
    workstation_buffer_inventories: Query<'w, 's, &'static Inventory>,
    workstation_workbenches: WorkstationWorkbenchQueries<'w, 's>,
    reservation_targets: Query<'w, 's, &'static StorageAccess>,
    reservations: Query<
        'w,
        's,
        (
            &'static ReservesTarget,
            &'static Reservation,
            &'static ReservationState,
        ),
        With<ResourceReservation>,
    >,
    citizens: Query<
        'w,
        's,
        (
            Entity,
            &'static LifeState,
            &'static CitizenCapabilities,
            Option<&'static Inventory>,
        ),
        With<Citizen>,
    >,
    workstations: Query<
        'w,
        's,
        (
            Entity,
            &'static Building,
            &'static WorkstationCapacity,
            &'static WorkstationStationStockPolicy,
            &'static ActiveWorkstationWorkers,
            &'static WorkstationBufferEntities,
            Option<&'static Name>,
        ),
        (
            With<WorkstationCapacity>,
            Without<ConstructionRuntimeIssues>,
        ),
    >,
    fields: Query<
        'w,
        's,
        (
            Entity,
            &'static BelongsToSettlement,
            &'static FieldCrop,
            &'static FieldFootprint,
            &'static FieldCellStates,
            &'static FieldLifecycleStage,
            &'static FieldSeasonalWorkState,
            &'static FieldHarvestState,
        ),
        With<CultivatedField>,
    >,
    season_state: Option<Res<'w, WorldSeasonState>>,
    construction_site_snapshots: ConstructionSiteSnapshotCollector<'w, 's>,
}

#[derive(SystemParam)]
struct JobsPlanningDirtyFilterQueries<'w, 's> {
    settlements: Query<
        'w,
        's,
        (
            Option<&'static GridPosition>,
            &'static SettlementStorageSummary,
            &'static SettlementResourceTargets,
            &'static SettlementLaborPriorities,
            &'static SettlementUnlockState,
        ),
        With<Settlement>,
    >,
    settlement_members: Query<'w, 's, &'static SettlementMembers, With<Settlement>>,
    settlement_storage_members: Query<'w, 's, &'static SettlementStorageMembers, With<Settlement>>,
    storage_locations: Query<'w, 's, &'static StorageAccess>,
    citizens: Query<'w, 's, (), With<Citizen>>,
    fields: Query<
        'w,
        's,
        (
            Entity,
            &'static BelongsToSettlement,
            &'static FieldCrop,
            &'static FieldFootprint,
            &'static FieldCellStates,
            &'static FieldLifecycleStage,
            &'static FieldSeasonalWorkState,
            &'static FieldHarvestState,
        ),
        With<CultivatedField>,
    >,
    season_state: Option<Res<'w, WorldSeasonState>>,
    construction_sites: Query<'w, 's, (), With<ConstructionSite>>,
    workstations: Query<
        'w,
        's,
        (),
        (
            With<WorkstationCapacity>,
            Without<ConstructionRuntimeIssues>,
        ),
    >,
}

fn jobs_planning_current_season(season_state: Option<&WorldSeasonState>) -> Season {
    season_state
        .map(|season_state| season_state.current())
        .unwrap_or_else(|| WORLD_CALENDAR.default_start_season())
}

struct JobsPlanningRefreshState<'a> {
    recipe_catalog: RecipeCatalog,
    construction_catalog: &'a ConstructionCatalog,
    resource_catalog: &'a ResourceCatalog,
    crop_catalog: CropCatalog,
    presentation_catalog: &'a ResourcePresentationCatalog,
    economy_policy: &'a EconomyPolicy,
}

impl<'a> JobsPlanningRefreshState<'a> {
    fn from_catalogs(
        catalogs: &'a JobsPlanningCatalogResources<'_>,
        perf_collector: Option<&PerformanceCollector>,
    ) -> Self {
        let recipe_catalog = clone_or_load_recipe_catalog(
            catalogs.recipe_catalog.as_deref(),
            &catalogs.resource_catalog,
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "jobs planning should be able to load the recipe catalog",
        );
        let construction_catalog = catalogs
            .construction_catalog
            .as_deref()
            .expect("jobs planning requires the active construction catalog resource");
        let crop_catalog = catalogs
            .crop_catalog
            .as_deref()
            .cloned()
            .unwrap_or_else(|| {
                CropCatalog::load_from_assets(&catalogs.resource_catalog)
                    .expect("jobs planning should be able to load the crop catalog")
            });

        Self {
            recipe_catalog,
            construction_catalog,
            resource_catalog: &catalogs.resource_catalog,
            crop_catalog,
            presentation_catalog: &catalogs.presentation_catalog,
            economy_policy: &catalogs.economy_policy,
        }
    }

    /// Builds or partially refreshes a settlement snapshot.
    ///
    /// When `last_built_revisions` is `Some`, only the derived components whose
    /// input fragments advanced since those revisions are rebuilt; the rest are
    /// copied from `previous_snapshot`. When either is `None` every derived
    /// component is built from scratch.
    fn build_settlement_entry_partial(
        &self,
        settlement: Entity,
        cache_entry: &SettlementJobsPlanningInputCacheEntry,
        last_built_revisions: Option<SettlementPlanningInputFragmentRevisions>,
        previous_snapshot: Option<&SettlementJobsPlanningSnapshot>,
        perf_collector: Option<&PerformanceCollector>,
    ) -> SettlementJobsPlanningSnapshot {
        let revisions = &cache_entry.fragment_revisions;
        let tuning_changed = last_built_revisions.is_none_or(|lb| lb.tuning != revisions.tuning);
        let workforce_changed =
            last_built_revisions.is_none_or(|lb| lb.workforce != revisions.workforce);
        let public_storage_changed =
            last_built_revisions.is_none_or(|lb| lb.public_storage != revisions.public_storage);
        let fields_changed = last_built_revisions.is_none_or(|lb| lb.fields != revisions.fields);
        let workstation_changed =
            last_built_revisions.is_none_or(|lb| lb.workstation != revisions.workstation);

        // target_deficits depends only on resource_targets (tuning) and storage summary
        // (public_storage). It is stable whenever both fragments are unchanged, so it can be
        // reused more aggressively than food_demand (which also depends on workforce).
        let target_deficits_rebuild = tuning_changed || public_storage_changed;
        // food_demand depends on: resource_targets/unlocks (tuning), living_population
        // (workforce), storage summary (public_storage), and built workstations.
        let food_demand_rebuild =
            tuning_changed || workforce_changed || public_storage_changed || workstation_changed;
        let seed_demand_rebuild = public_storage_changed || fields_changed || food_demand_rebuild;
        let context = cache_entry.planning_entry_context(settlement);
        let builder = SettlementJobsPlanningEntryBuilder {
            recipe_catalog: &self.recipe_catalog,
            construction_catalog: self.construction_catalog,
            resource_catalog: self.resource_catalog,
            crop_catalog: &self.crop_catalog,
            presentation_catalog: self.presentation_catalog,
            economy_policy: self.economy_policy,
        };

        let target_deficits = match previous_snapshot.filter(|_| !target_deficits_rebuild) {
            Some(prev) => {
                increment_jobs_perf_counter(
                    perf_collector,
                    JOBS_PLANNING_SNAPSHOT_GROUP,
                    "fragment_target_deficits_reuses_total",
                );
                prev.target_deficits.clone()
            }
            None => {
                increment_jobs_perf_counter(
                    perf_collector,
                    JOBS_PLANNING_SNAPSHOT_GROUP,
                    "fragment_target_deficits_rebuilds_total",
                );
                with_jobs_perf_scope(perf_collector, "build_fragment_target_deficits", || {
                    SettlementJobsPlanningEntryBuilder::build_target_deficits(context)
                })
            }
        };

        let food_demand = match previous_snapshot.filter(|_| !food_demand_rebuild) {
            Some(prev) => {
                increment_jobs_perf_counter(
                    perf_collector,
                    JOBS_PLANNING_SNAPSHOT_GROUP,
                    "fragment_food_demand_reuses_total",
                );
                prev.food_demand.clone()
            }
            None => {
                increment_jobs_perf_counter(
                    perf_collector,
                    JOBS_PLANNING_SNAPSHOT_GROUP,
                    "fragment_food_demand_rebuilds_total",
                );
                with_jobs_perf_scope(perf_collector, "build_fragment_food_demand", || {
                    builder.build_food_demand(
                        &cache_entry.fields,
                        &cache_entry.public_storage,
                        context,
                        cache_entry.workforce.living_population,
                        &cache_entry.workstations,
                    )
                })
            }
        };

        let seed_demand = match previous_snapshot.filter(|_| !seed_demand_rebuild) {
            Some(prev) => {
                increment_jobs_perf_counter(
                    perf_collector,
                    JOBS_PLANNING_SNAPSHOT_GROUP,
                    "fragment_seed_demand_reuses_total",
                );
                prev.seed_demand.clone()
            }
            None => {
                increment_jobs_perf_counter(
                    perf_collector,
                    JOBS_PLANNING_SNAPSHOT_GROUP,
                    "fragment_seed_demand_rebuilds_total",
                );
                with_jobs_perf_scope(perf_collector, "build_fragment_seed_demand", || {
                    builder.build_seed_demand(
                        &cache_entry.fields,
                        &cache_entry.public_storage,
                        context,
                        &food_demand,
                    )
                })
            }
        };

        let field_work_rebuild = public_storage_changed
            || fields_changed
            || previous_snapshot.is_none_or(|prev| prev.seed_demand != seed_demand);

        let field_work = match previous_snapshot.filter(|_| !field_work_rebuild) {
            Some(prev) => {
                increment_jobs_perf_counter(
                    perf_collector,
                    JOBS_PLANNING_SNAPSHOT_GROUP,
                    "fragment_field_work_reuses_total",
                );
                prev.field_work.clone()
            }
            None => {
                increment_jobs_perf_counter(
                    perf_collector,
                    JOBS_PLANNING_SNAPSHOT_GROUP,
                    "fragment_field_work_rebuilds_total",
                );
                with_jobs_perf_scope(perf_collector, "build_fragment_field_work", || {
                    builder.build_field_work_snapshot(
                        &cache_entry.fields,
                        &cache_entry.public_storage,
                        &seed_demand,
                    )
                })
            }
        };

        let workstation_rebuild = workstation_changed
            || workforce_changed
            || previous_snapshot.is_none_or(|prev| {
                prev.target_deficits != target_deficits
                    || prev.food_demand != food_demand
                    || prev.seed_demand != seed_demand
                    || prev.unlock_state != cache_entry.unlock_state
            });

        let workstation = match previous_snapshot.filter(|_| !workstation_rebuild) {
            Some(prev) => {
                increment_jobs_perf_counter(
                    perf_collector,
                    JOBS_PLANNING_SNAPSHOT_GROUP,
                    "fragment_workstation_reuses_total",
                );
                prev.workstation.clone()
            }
            None => {
                increment_jobs_perf_counter(
                    perf_collector,
                    JOBS_PLANNING_SNAPSHOT_GROUP,
                    "fragment_workstation_rebuilds_total",
                );
                let citizen_rows = cache_entry
                    .citizens
                    .iter()
                    .map(CachedCitizenPortableRow::as_portable_row)
                    .collect::<Vec<_>>();
                with_jobs_perf_scope(perf_collector, "build_fragment_workstation", || {
                    builder.build_workstation_snapshot(
                        context,
                        &citizen_rows,
                        cache_entry.workstations.clone(),
                        &food_demand,
                        &seed_demand,
                    )
                })
            }
        };

        SettlementJobsPlanningSnapshot {
            position: cache_entry.position,
            summary: cache_entry.summary.clone(),
            resource_targets: cache_entry.resource_targets.clone(),
            target_deficits,
            food_demand,
            seed_demand,
            labor_priorities: cache_entry.labor_priorities.clone(),
            unlock_state: cache_entry.unlock_state.clone(),
            has_public_storage: cache_entry.public_storage.has_public_storage,
            public_available_capacity: cache_entry.public_storage.public_available_capacity,
            living_workers: cache_entry.workforce.living_workers,
            living_population: cache_entry.workforce.living_population,
            public_amounts: cache_entry.public_storage.public_amounts.clone(),
            outstanding_construction: cache_entry.construction.outstanding_construction.clone(),
            construction_sites: cache_entry.construction.construction_sites.clone(),
            field_work,
            workstation,
        }
    }

    fn build_authoritative_field_work_snapshot(
        &self,
        settlement: Entity,
        cache_entry: &SettlementJobsPlanningInputCacheEntry,
    ) -> SettlementFieldWorkSnapshot {
        let context = cache_entry.planning_entry_context(settlement);
        let builder = SettlementJobsPlanningEntryBuilder {
            recipe_catalog: &self.recipe_catalog,
            construction_catalog: self.construction_catalog,
            resource_catalog: self.resource_catalog,
            crop_catalog: &self.crop_catalog,
            presentation_catalog: self.presentation_catalog,
            economy_policy: self.economy_policy,
        };
        let food_demand = builder.build_food_demand(
            &cache_entry.fields,
            &cache_entry.public_storage,
            context,
            cache_entry.workforce.living_population,
            &cache_entry.workstations,
        );
        let seed_demand = builder.build_seed_demand(
            &cache_entry.fields,
            &cache_entry.public_storage,
            context,
            &food_demand,
        );

        builder.build_field_work_snapshot(
            &cache_entry.fields,
            &cache_entry.public_storage,
            &seed_demand,
        )
    }
}

fn authoritative_field_work_snapshot_if_diverged(
    settlement: Entity,
    snapshot: &SettlementJobsPlanningSnapshot,
    cache_entry: &SettlementJobsPlanningInputCacheEntry,
    refresh_state: &JobsPlanningRefreshState<'_>,
) -> Option<SettlementFieldWorkSnapshot> {
    let authoritative =
        refresh_state.build_authoritative_field_work_snapshot(settlement, cache_entry);
    (snapshot.field_work != authoritative).then_some(authoritative)
}

fn build_settlement_planning_snapshot_update(
    refresh_state: &JobsPlanningRefreshState<'_>,
    perf_collector: Option<&PerformanceCollector>,
    settlement: Entity,
    cache_entry: &SettlementJobsPlanningInputCacheEntry,
    previous_snapshot: &SettlementJobsPlanningSnapshot,
    last_built_revisions: Option<SettlementPlanningInputFragmentRevisions>,
) -> SettlementJobsPlanningSnapshotUpdate {
    let _scope = jobs_perf_scope(
        perf_collector,
        JOBS_PLANNING_SNAPSHOT_GROUP,
        "build_settlement_entry",
    );
    let revisions = &cache_entry.fragment_revisions;
    let tuning_changed = last_built_revisions.is_none_or(|lb| lb.tuning != revisions.tuning);
    let workforce_changed =
        last_built_revisions.is_none_or(|lb| lb.workforce != revisions.workforce);
    let public_storage_changed =
        last_built_revisions.is_none_or(|lb| lb.public_storage != revisions.public_storage);
    let fields_changed = last_built_revisions.is_none_or(|lb| lb.fields != revisions.fields);
    let construction_changed =
        last_built_revisions.is_none_or(|lb| lb.construction != revisions.construction);
    let workstation_changed =
        last_built_revisions.is_none_or(|lb| lb.workstation != revisions.workstation);
    let position_changed = tuning_changed && previous_snapshot.position != cache_entry.position;
    let resource_targets_changed =
        tuning_changed && previous_snapshot.resource_targets != cache_entry.resource_targets;
    let labor_priorities_changed =
        tuning_changed && previous_snapshot.labor_priorities != cache_entry.labor_priorities;
    let unlock_state_changed =
        tuning_changed && previous_snapshot.unlock_state != cache_entry.unlock_state;
    let living_workers_changed = workforce_changed
        && previous_snapshot.living_workers != cache_entry.workforce.living_workers;
    let living_population_changed = workforce_changed
        && previous_snapshot.living_population != cache_entry.workforce.living_population;
    let summary_changed =
        public_storage_changed && previous_snapshot.summary != cache_entry.summary;
    let has_public_storage_changed = public_storage_changed
        && previous_snapshot.has_public_storage != cache_entry.public_storage.has_public_storage;
    let public_available_capacity_changed = public_storage_changed
        && previous_snapshot.public_available_capacity
            != cache_entry.public_storage.public_available_capacity;
    let public_amounts_changed = public_storage_changed
        && previous_snapshot.public_amounts != cache_entry.public_storage.public_amounts;
    let outstanding_construction_changed = construction_changed
        && previous_snapshot.outstanding_construction
            != cache_entry.construction.outstanding_construction;
    let construction_sites_changed = construction_changed
        && previous_snapshot.construction_sites != cache_entry.construction.construction_sites;
    let workstation_rows_changed = workstation_changed
        && previous_snapshot.workstation.sorted_workstations != cache_entry.workstations;

    let context = cache_entry.planning_entry_context(settlement);
    let builder = SettlementJobsPlanningEntryBuilder {
        recipe_catalog: &refresh_state.recipe_catalog,
        construction_catalog: refresh_state.construction_catalog,
        resource_catalog: refresh_state.resource_catalog,
        crop_catalog: &refresh_state.crop_catalog,
        presentation_catalog: refresh_state.presentation_catalog,
        economy_policy: refresh_state.economy_policy,
    };

    let mut update = SettlementJobsPlanningSnapshotUpdate {
        tuning: (position_changed
            || resource_targets_changed
            || labor_priorities_changed
            || unlock_state_changed)
            .then(|| SettlementTuningSnapshotUpdate {
                position: cache_entry.position,
                resource_targets: cache_entry.resource_targets.clone(),
                labor_priorities: cache_entry.labor_priorities.clone(),
                unlock_state: cache_entry.unlock_state.clone(),
            }),
        workforce: (living_workers_changed || living_population_changed).then_some(
            SettlementWorkforceSnapshotUpdate {
                living_workers: cache_entry.workforce.living_workers,
                living_population: cache_entry.workforce.living_population,
            },
        ),
        public_storage: (summary_changed
            || has_public_storage_changed
            || public_available_capacity_changed
            || public_amounts_changed)
            .then(|| SettlementPublicStorageSnapshotUpdate {
                summary: cache_entry.summary.clone(),
                has_public_storage: cache_entry.public_storage.has_public_storage,
                public_available_capacity: cache_entry.public_storage.public_available_capacity,
                public_amounts: cache_entry.public_storage.public_amounts.clone(),
            }),
        construction: (outstanding_construction_changed || construction_sites_changed).then(|| {
            SettlementConstructionSnapshotUpdate {
                outstanding_construction: cache_entry.construction.outstanding_construction.clone(),
                construction_sites: cache_entry.construction.construction_sites.clone(),
            }
        }),
        ..SettlementJobsPlanningSnapshotUpdate::default()
    };

    if resource_targets_changed || summary_changed {
        increment_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "fragment_target_deficits_rebuilds_total",
        );
        let target_deficits =
            with_jobs_perf_scope(perf_collector, "build_fragment_target_deficits", || {
                SettlementJobsPlanningEntryBuilder::build_target_deficits(context)
            });
        if previous_snapshot.target_deficits != target_deficits {
            update.target_deficits = Some(target_deficits);
        }
    } else {
        increment_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "fragment_target_deficits_reuses_total",
        );
    }

    if resource_targets_changed
        || living_population_changed
        || summary_changed
        || unlock_state_changed
        || workstation_rows_changed
    {
        increment_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "fragment_food_demand_rebuilds_total",
        );
        let food_demand =
            with_jobs_perf_scope(perf_collector, "build_fragment_food_demand", || {
                builder.build_food_demand(
                    &cache_entry.fields,
                    &cache_entry.public_storage,
                    context,
                    cache_entry.workforce.living_population,
                    &cache_entry.workstations,
                )
            });
        if previous_snapshot.food_demand != food_demand {
            update.food_demand = Some(food_demand);
        }
    } else {
        increment_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "fragment_food_demand_reuses_total",
        );
    }

    let food_demand_inputs_changed = resource_targets_changed
        || living_population_changed
        || summary_changed
        || unlock_state_changed
        || workstation_rows_changed;
    if public_storage_changed || fields_changed || food_demand_inputs_changed {
        increment_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "fragment_seed_demand_rebuilds_total",
        );
        let current_food_demand = update
            .food_demand
            .as_ref()
            .unwrap_or(&previous_snapshot.food_demand);
        let seed_demand =
            with_jobs_perf_scope(perf_collector, "build_fragment_seed_demand", || {
                builder.build_seed_demand(
                    &cache_entry.fields,
                    &cache_entry.public_storage,
                    context,
                    current_food_demand,
                )
            });
        if previous_snapshot.seed_demand != seed_demand {
            update.seed_demand = Some(seed_demand);
        }
    } else {
        increment_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "fragment_seed_demand_reuses_total",
        );
    }

    if public_storage_changed || fields_changed || update.seed_demand.is_some() {
        increment_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "fragment_field_work_rebuilds_total",
        );
        let current_seed_demand = update
            .seed_demand
            .as_ref()
            .unwrap_or(&previous_snapshot.seed_demand);
        let field_work = with_jobs_perf_scope(perf_collector, "build_fragment_field_work", || {
            builder.build_field_work_snapshot(
                &cache_entry.fields,
                &cache_entry.public_storage,
                current_seed_demand,
            )
        });
        if previous_snapshot.field_work != field_work {
            update.field_work = Some(field_work);
        }
    } else {
        increment_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "fragment_field_work_reuses_total",
        );
    }

    if resource_targets_changed
        || unlock_state_changed
        || workforce_changed
        || update.target_deficits.is_some()
        || update.food_demand.is_some()
        || update.seed_demand.is_some()
        || workstation_rows_changed
    {
        increment_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "fragment_workstation_rebuilds_total",
        );
        let citizen_rows = cache_entry
            .citizens
            .iter()
            .map(CachedCitizenPortableRow::as_portable_row)
            .collect::<Vec<_>>();
        update.workstation = Some(with_jobs_perf_scope(
            perf_collector,
            "build_fragment_workstation",
            || SettlementWorkstationSnapshotUpdate {
                sorted_workstations: workstation_rows_changed
                    .then(|| cache_entry.workstations.clone()),
                context: SettlementWorkstationSnapshot::build_context_data(
                    &refresh_state.recipe_catalog,
                    &citizen_rows,
                    &cache_entry.workstations,
                    WorkstationSnapshotContext {
                        construction_catalog: refresh_state.construction_catalog,
                        settlement: context.settlement,
                        summary: context.summary,
                        resource_targets: context.resource_targets,
                        food_demand: update
                            .food_demand
                            .as_ref()
                            .unwrap_or(&previous_snapshot.food_demand),
                        seed_demand: update
                            .seed_demand
                            .as_ref()
                            .unwrap_or(&previous_snapshot.seed_demand),
                        unlock_state: context.unlock_state,
                        work_category: JobKind::HaulToWorkstationInput.work_category(),
                    },
                ),
            },
        ));
        if update.workstation.as_ref().is_some_and(|workstation| {
            workstation.sorted_workstations.is_none()
                && workstation.context == previous_snapshot.workstation.context
        }) {
            update.workstation = None;
        }
    } else {
        increment_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "fragment_workstation_reuses_total",
        );
    }

    update
}

fn apply_settlement_workstation_snapshot_diff(
    workstation: &mut SettlementWorkstationSnapshot,
    incoming: SettlementWorkstationSnapshotUpdate,
    perf_collector: Option<&PerformanceCollector>,
) {
    workstation.context = incoming.context;
    if let Some(sorted_workstations) = incoming.sorted_workstations {
        apply_sorted_unique_vec_diff(
            &mut workstation.sorted_workstations,
            sorted_workstations,
            workstation_row_key,
        )
        .record(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "snapshot_workstation_rows",
        );
    }
}

// Audited row identity helpers for every jobs-planning fragment that uses
// apply_sorted_unique_vec_diff. Keep cache collection sort order and diff keys aligned with these.
fn citizen_row_key(row: &CachedCitizenPortableRow) -> u32 {
    row.citizen.index().index()
}

fn field_seed_demand_row_key(row: &CachedFieldSeedDemandRow) -> u32 {
    row.field.index().index()
}

fn field_work_cell_key(field: Entity, target_cell: GridPosition) -> (u32, i32, i32) {
    (field.index().index(), target_cell.0.y, target_cell.0.x)
}

fn cached_field_work_row_key(row: &CachedFieldWorkPlanningRow) -> (u32, i32, i32) {
    field_work_cell_key(row.field, row.target_cell)
}

fn field_work_snapshot_row_key(row: &FieldWorkPlanningRow) -> (u32, i32, i32) {
    // The authoritative field-work identity is the field cell. The planned step is derived payload
    // for that cell and must update in place when the cell advances from plowing to sowing, etc.
    field_work_cell_key(row.field, row.target_cell)
}

fn construction_outstanding_row_key(row: &(Entity, ResourceId, u32)) -> (u32, ResourceId) {
    // Outstanding construction rows are keyed by site + resource; the amount is scalar payload.
    (row.0.index().index(), row.1)
}

fn construction_site_row_key(site: &ConstructionPlanningSite) -> u32 {
    site.site.index().index()
}

fn workstation_row_key(row: &SortedWorkstation) -> u32 {
    row.workstation.index().index()
}

fn apply_settlement_planning_snapshot_update(
    snapshot: &mut SettlementJobsPlanningSnapshot,
    update: SettlementJobsPlanningSnapshotUpdate,
    perf_collector: Option<&PerformanceCollector>,
) {
    if !update.has_changes() {
        return;
    }

    if let Some(tuning) = update.tuning {
        snapshot.position = tuning.position;
        snapshot.resource_targets = tuning.resource_targets;
        snapshot.labor_priorities = tuning.labor_priorities;
        snapshot.unlock_state = tuning.unlock_state;
    }

    if let Some(workforce) = update.workforce {
        snapshot.living_workers = workforce.living_workers;
        snapshot.living_population = workforce.living_population;
    }

    if let Some(public_storage) = update.public_storage {
        snapshot.summary = public_storage.summary;
        snapshot.has_public_storage = public_storage.has_public_storage;
        snapshot.public_available_capacity = public_storage.public_available_capacity;
        if snapshot.public_amounts != public_storage.public_amounts {
            apply_btree_map_diff(&mut snapshot.public_amounts, public_storage.public_amounts)
                .record(
                    perf_collector,
                    JOBS_PLANNING_SNAPSHOT_GROUP,
                    "snapshot_public_amount_entries",
                );
        }
    }

    if let Some(construction) = update.construction {
        if snapshot.outstanding_construction != construction.outstanding_construction {
            apply_sorted_unique_vec_diff(
                &mut snapshot.outstanding_construction,
                construction.outstanding_construction,
                construction_outstanding_row_key,
            )
            .record(
                perf_collector,
                JOBS_PLANNING_SNAPSHOT_GROUP,
                "snapshot_outstanding_construction_rows",
            );
        }
        if snapshot.construction_sites != construction.construction_sites {
            apply_sorted_unique_vec_diff(
                &mut snapshot.construction_sites,
                construction.construction_sites,
                construction_site_row_key,
            )
            .record(
                perf_collector,
                JOBS_PLANNING_SNAPSHOT_GROUP,
                "snapshot_construction_site_rows",
            );
        }
    }

    if let Some(target_deficits) = update.target_deficits
        && snapshot.target_deficits != target_deficits
    {
        apply_btree_map_diff(&mut snapshot.target_deficits, target_deficits).record(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "snapshot_target_deficit_entries",
        );
    }

    if let Some(food_demand) = update.food_demand {
        snapshot.food_demand = food_demand;
    }

    if let Some(seed_demand) = update.seed_demand {
        snapshot.seed_demand = seed_demand;
    }

    if let Some(field_work) = update.field_work {
        snapshot.field_work.current_season = field_work.current_season;
        snapshot.field_work.has_public_storage = field_work.has_public_storage;
        snapshot.field_work.source_cell_count = field_work.source_cell_count;
        apply_sorted_unique_vec_diff(
            &mut snapshot.field_work.rows,
            field_work.rows,
            field_work_snapshot_row_key,
        )
        .record(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "snapshot_field_work_rows",
        );
    }

    if let Some(workstation) = update.workstation {
        apply_settlement_workstation_snapshot_diff(
            &mut snapshot.workstation,
            workstation,
            perf_collector,
        );
    }

    increment_jobs_perf_counter(
        perf_collector,
        JOBS_PLANNING_SNAPSHOT_GROUP,
        "snapshot_in_place_updates_total",
    );
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct JobsPlanningInputRowCounts {
    settlement_rows: u64,
    citizen_rows: u64,
    public_storage_settlement_rows: u64,
    field_rows: u64,
    workstation_rows: u64,
    construction_site_rows: u64,
}

impl JobsPlanningInputRowCounts {
    fn from_cache_entry(entry: &SettlementJobsPlanningInputCacheEntry) -> Self {
        Self {
            settlement_rows: 1,
            citizen_rows: saturating_usize_to_u64(entry.citizens.len()),
            public_storage_settlement_rows: if entry.public_storage.has_public_storage {
                1
            } else {
                0
            },
            field_rows: saturating_usize_to_u64(entry.fields.fields.len()),
            workstation_rows: saturating_usize_to_u64(entry.workstations.len()),
            construction_site_rows: saturating_usize_to_u64(
                entry.construction.construction_sites.len(),
            ),
        }
    }

    fn accumulate(&mut self, other: Self) {
        self.settlement_rows = self.settlement_rows.saturating_add(other.settlement_rows);
        self.citizen_rows = self.citizen_rows.saturating_add(other.citizen_rows);
        self.public_storage_settlement_rows = self
            .public_storage_settlement_rows
            .saturating_add(other.public_storage_settlement_rows);
        self.field_rows = self.field_rows.saturating_add(other.field_rows);
        self.workstation_rows = self.workstation_rows.saturating_add(other.workstation_rows);
        self.construction_site_rows = self
            .construction_site_rows
            .saturating_add(other.construction_site_rows);
    }

    fn record(self, perf_collector: Option<&PerformanceCollector>) {
        record_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "settlement_rows_total",
            self.settlement_rows,
        );
        record_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "citizen_rows_total",
            self.citizen_rows,
        );
        record_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "public_storage_settlement_rows_total",
            self.public_storage_settlement_rows,
        );
        record_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "field_rows_total",
            self.field_rows,
        );
        record_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "workstation_rows_total",
            self.workstation_rows,
        );
        record_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "construction_site_rows_total",
            self.construction_site_rows,
        );
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct JobsPlanningRefreshLoopSummary {
    rebuilt_settlements: u64,
    noop_settlements: u64,
    removed_settlements: u64,
}

impl JobsPlanningRefreshLoopSummary {
    fn record(self, perf_collector: Option<&PerformanceCollector>) {
        record_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "rebuilt_settlements_total",
            self.rebuilt_settlements,
        );
        record_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "noop_settlements_total",
            self.noop_settlements,
        );
        record_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "removed_settlements_total",
            self.removed_settlements,
        );
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct CollectionDiffSummary {
    inserted: u64,
    updated: u64,
    removed: u64,
}

impl CollectionDiffSummary {
    fn changed(self) -> bool {
        self.inserted > 0 || self.updated > 0 || self.removed > 0
    }

    fn record(
        self,
        perf_collector: Option<&PerformanceCollector>,
        group: &str,
        counter_prefix: &str,
    ) {
        if !self.changed() {
            return;
        }

        record_jobs_perf_counter(
            perf_collector,
            group,
            &format!("{counter_prefix}_inserted_total"),
            self.inserted,
        );
        record_jobs_perf_counter(
            perf_collector,
            group,
            &format!("{counter_prefix}_updated_total"),
            self.updated,
        );
        record_jobs_perf_counter(
            perf_collector,
            group,
            &format!("{counter_prefix}_removed_total"),
            self.removed,
        );
    }
}

fn apply_sorted_unique_vec_diff<T, K>(
    current: &mut Vec<T>,
    incoming: Vec<T>,
    key_of: impl Fn(&T) -> K,
) -> CollectionDiffSummary
where
    T: PartialEq,
    K: Ord,
{
    if current.len() == incoming.len()
        && current
            .iter()
            .zip(&incoming)
            .all(|(current, incoming)| key_of(current) == key_of(incoming))
    {
        let mut summary = CollectionDiffSummary::default();
        for (current, incoming) in current.iter_mut().zip(incoming) {
            if *current != incoming {
                *current = incoming;
                summary.updated = summary.updated.saturating_add(1);
            }
        }
        return summary;
    }

    let mut summary = CollectionDiffSummary::default();
    let mut incoming = VecDeque::from(incoming);
    let mut current_index = 0usize;

    while current_index < current.len() {
        let Some(next) = incoming.front() else {
            summary.removed = summary.removed.saturating_add(saturating_usize_to_u64(
                current.len().saturating_sub(current_index),
            ));
            current.truncate(current_index);
            return summary;
        };

        match key_of(&current[current_index]).cmp(&key_of(next)) {
            Ordering::Less => {
                current.remove(current_index);
                summary.removed = summary.removed.saturating_add(1);
            }
            Ordering::Equal => {
                let next = incoming
                    .pop_front()
                    .expect("front item should still exist after equality comparison");
                if current[current_index] != next {
                    current[current_index] = next;
                    summary.updated = summary.updated.saturating_add(1);
                }
                current_index += 1;
            }
            Ordering::Greater => {
                let next = incoming
                    .pop_front()
                    .expect("front item should still exist after ordering comparison");
                current.insert(current_index, next);
                summary.inserted = summary.inserted.saturating_add(1);
                current_index += 1;
            }
        }
    }

    summary.inserted = summary
        .inserted
        .saturating_add(saturating_usize_to_u64(incoming.len()));
    current.extend(incoming);
    summary
}

fn apply_btree_map_diff<K, V>(
    current: &mut BTreeMap<K, V>,
    incoming: BTreeMap<K, V>,
) -> CollectionDiffSummary
where
    K: Ord + Clone,
    V: PartialEq,
{
    let mut summary = CollectionDiffSummary::default();
    let removed_keys = current
        .keys()
        .filter(|key| !incoming.contains_key(*key))
        .cloned()
        .collect::<Vec<_>>();
    for key in removed_keys {
        current.remove(&key);
        summary.removed = summary.removed.saturating_add(1);
    }

    for (key, value) in incoming {
        match current.entry(key) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(value);
                summary.inserted = summary.inserted.saturating_add(1);
            }
            std::collections::btree_map::Entry::Occupied(mut entry) => {
                if entry.get() != &value {
                    entry.insert(value);
                    summary.updated = summary.updated.saturating_add(1);
                }
            }
        }
    }

    summary
}

fn settlement_tuning_fragment_changed(
    previous: &SettlementJobsPlanningInputCacheEntry,
    position: Option<GridPosition>,
    resource_targets: &SettlementResourceTargets,
    labor_priorities: &SettlementLaborPriorities,
    unlock_state: &SettlementUnlockState,
) -> bool {
    previous.position != position
        || previous.resource_targets != *resource_targets
        || previous.labor_priorities != *labor_priorities
        || previous.unlock_state != *unlock_state
}

fn cached_citizen_snapshot_semantics_equal(
    previous: &CachedCitizenPortableRow,
    current: &CachedCitizenPortableRow,
) -> bool {
    previous.citizen == current.citizen
        && previous.life_state == current.life_state
        && previous.capabilities.can_claim_jobs == current.capabilities.can_claim_jobs
        && previous.capabilities.can_execute_recipes == current.capabilities.can_execute_recipes
        && previous.inventory == current.inventory
}

fn cached_citizens_snapshot_semantics_equal(
    previous: &[CachedCitizenPortableRow],
    current: &[CachedCitizenPortableRow],
) -> bool {
    previous.len() == current.len()
        && previous
            .iter()
            .zip(current)
            .all(|(previous, current)| cached_citizen_snapshot_semantics_equal(previous, current))
}

fn apply_jobs_planning_input_cache_entry_diff(
    cache_entry: &mut SettlementJobsPlanningInputCacheEntry,
    incoming: JobsPlanningInputCacheEntryUpdate,
    perf_collector: Option<&PerformanceCollector>,
) {
    let JobsPlanningInputCacheEntryUpdate {
        position,
        summary,
        resource_targets,
        labor_priorities,
        unlock_state,
        citizens,
        workforce,
        public_storage,
        fields,
        construction,
        workstations,
    } = incoming;

    let mut changed = false;

    if settlement_tuning_fragment_changed(
        cache_entry,
        position,
        &resource_targets,
        &labor_priorities,
        &unlock_state,
    ) {
        cache_entry.position = position;
        cache_entry.resource_targets = resource_targets;
        cache_entry.labor_priorities = labor_priorities;
        cache_entry.unlock_state = unlock_state;
        cache_entry.fragment_revisions.tuning =
            cache_entry.fragment_revisions.tuning.saturating_add(1);
        changed = true;
    }

    if !cached_citizens_snapshot_semantics_equal(&cache_entry.citizens, &citizens)
        || cache_entry.workforce != workforce
    {
        apply_sorted_unique_vec_diff(&mut cache_entry.citizens, citizens, citizen_row_key).record(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "cache_citizen_rows",
        );
        cache_entry.workforce = workforce;
        cache_entry.fragment_revisions.workforce =
            cache_entry.fragment_revisions.workforce.saturating_add(1);
        changed = true;
    }

    if cache_entry.summary != summary || cache_entry.public_storage != public_storage {
        cache_entry.summary = summary;
        cache_entry.public_storage.has_public_storage = public_storage.has_public_storage;
        cache_entry.public_storage.public_available_capacity =
            public_storage.public_available_capacity;
        apply_btree_map_diff(
            &mut cache_entry.public_storage.public_amounts,
            public_storage.public_amounts,
        )
        .record(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "cache_public_amount_entries",
        );
        apply_btree_map_diff(
            &mut cache_entry.public_storage.seed_reserved,
            public_storage.seed_reserved,
        )
        .record(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "cache_seed_reserved_entries",
        );
        cache_entry.fragment_revisions.public_storage = cache_entry
            .fragment_revisions
            .public_storage
            .saturating_add(1);
        changed = true;
    }

    if cache_entry.fields != fields {
        cache_entry.fields.current_season = fields.current_season;
        apply_sorted_unique_vec_diff(
            &mut cache_entry.fields.fields,
            fields.fields,
            field_seed_demand_row_key,
        )
        .record(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "cache_field_rows",
        );
        apply_sorted_unique_vec_diff(
            &mut cache_entry.fields.work_rows,
            fields.work_rows,
            cached_field_work_row_key,
        )
        .record(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "cache_field_work_rows",
        );
        cache_entry.fragment_revisions.fields =
            cache_entry.fragment_revisions.fields.saturating_add(1);
        changed = true;
    }

    if let Some(construction) = construction {
        let mut construction_changed = false;
        if cache_entry.construction.outstanding_construction
            != construction.outstanding_construction
        {
            apply_sorted_unique_vec_diff(
                &mut cache_entry.construction.outstanding_construction,
                construction.outstanding_construction,
                construction_outstanding_row_key,
            )
            .record(
                perf_collector,
                JOBS_PLANNING_SNAPSHOT_GROUP,
                "cache_outstanding_construction_rows",
            );
            construction_changed = true;
        }
        if cache_entry.construction.construction_sites != construction.construction_sites {
            apply_sorted_unique_vec_diff(
                &mut cache_entry.construction.construction_sites,
                construction.construction_sites,
                construction_site_row_key,
            )
            .record(
                perf_collector,
                JOBS_PLANNING_SNAPSHOT_GROUP,
                "cache_construction_site_rows",
            );
            construction_changed = true;
        }
        if construction_changed {
            cache_entry.fragment_revisions.construction = cache_entry
                .fragment_revisions
                .construction
                .saturating_add(1);
            changed = true;
        }
    }

    if let Some(workstations) = workstations
        && cache_entry.workstations != workstations
    {
        apply_sorted_unique_vec_diff(
            &mut cache_entry.workstations,
            workstations,
            workstation_row_key,
        )
        .record(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "cache_workstation_rows",
        );
        cache_entry.fragment_revisions.workstation =
            cache_entry.fragment_revisions.workstation.saturating_add(1);
        changed = true;
    }

    if changed {
        increment_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "cache_in_place_updates_total",
        );
    }
}

fn collect_settlement_construction_planning_data<'w, 's>(
    settlement: Entity,
    members: Option<&SettlementMembers>,
    queries: &JobsPlanningInputQueries<'w, 's>,
) -> SettlementConstructionPlanningData {
    let reserved_demands = collect_settlement_construction_demand_reservations(settlement, queries);
    let mut construction_sites = Vec::new();
    for member in members.iter().flat_map(|m| m.iter()) {
        match queries.construction_site_snapshots.try_snapshot(member) {
            Ok(Some(snapshot)) => construction_sites.push(snapshot),
            Ok(None) => {}
            Err(ConstructionSiteSnapshotError::RuntimeIssue { .. }) => {}
            Err(ConstructionSiteSnapshotError::IncompleteSite {
                missing_components, ..
            }) => {
                warn!(
                    target: "construction",
                    "construction planning site is missing runtime components: {missing_components:?}"
                );
            }
            Err(ConstructionSiteSnapshotError::InvalidSite { error, .. }) => {
                warn!(
                    target: "construction",
                    "failed to collect construction planning snapshot: {error}"
                );
            }
        }
    }
    collect_construction_planning_data(construction_sites, &reserved_demands)
}

fn collect_settlement_workstations<'w, 's>(
    members: Option<&SettlementMembers>,
    queries: &JobsPlanningInputQueries<'w, 's>,
) -> Vec<SortedWorkstation> {
    collect_sorted_workstations(
        members.iter().flat_map(|m| m.iter()),
        &queries.workstations,
        &queries.workstation_buffer_inventories,
        &queries.workstation_workbenches,
    )
}

fn collect_settlement_seed_reservations<'w, 's>(
    settlement: Entity,
    queries: &JobsPlanningInputQueries<'w, 's>,
) -> BTreeMap<ResourceId, u32> {
    let Ok(members) = queries.settlement_reservation_members.get(settlement) else {
        return BTreeMap::new();
    };

    let mut seed_reserved = BTreeMap::new();
    for reservation in members.iter() {
        let Ok((target, reservation, state)) = queries.reservations.get(reservation) else {
            continue;
        };
        if !state.is_active()
            || reservation.kind != ReservationKind::Source
            || reservation.purpose != reservation_purposes::SEED_SOURCE
        {
            continue;
        }
        let Ok(access) = queries.reservation_targets.get(target.target()) else {
            continue;
        };
        if *access != StorageAccess::Public {
            continue;
        }

        seed_reserved
            .entry(reservation.resource)
            .and_modify(|amount: &mut u32| *amount = amount.saturating_add(reservation.amount))
            .or_insert(reservation.amount);
    }

    seed_reserved
}

fn collect_settlement_construction_demand_reservations<'w, 's>(
    settlement: Entity,
    queries: &JobsPlanningInputQueries<'w, 's>,
) -> BTreeMap<(Entity, ResourceId), u32> {
    let Ok(members) = queries.settlement_reservation_members.get(settlement) else {
        return BTreeMap::new();
    };

    let mut reserved_demands = BTreeMap::new();
    for reservation in members.iter() {
        let Ok((target, reservation, state)) = queries.reservations.get(reservation) else {
            continue;
        };
        if !state.is_active()
            || reservation.kind != ReservationKind::Destination
            || reservation.purpose != reservation_purposes::CONSTRUCTION_DEMAND
        {
            continue;
        }

        reserved_demands
            .entry((target.target(), reservation.resource))
            .and_modify(|amount: &mut u32| *amount = amount.saturating_add(reservation.amount))
            .or_insert(reservation.amount);
    }

    reserved_demands
}

fn collect_settlement_public_storage_capacity_reservations<'w, 's>(
    settlement: Entity,
    queries: &JobsPlanningInputQueries<'w, 's>,
) -> BTreeMap<Entity, u32> {
    let Ok(members) = queries.settlement_reservation_members.get(settlement) else {
        return BTreeMap::new();
    };

    let mut reserved_capacity = BTreeMap::new();
    for reservation in members.iter() {
        let Ok((target, reservation, state)) = queries.reservations.get(reservation) else {
            continue;
        };
        if !state.is_active()
            || reservation.kind != ReservationKind::Destination
            || reservation.purpose != reservation_purposes::PUBLIC_STORAGE_CAPACITY
        {
            continue;
        }
        let target = target.target();
        let Ok(access) = queries.reservation_targets.get(target) else {
            continue;
        };
        if !access.is_public_fetchable() {
            continue;
        }

        reserved_capacity
            .entry(target)
            .and_modify(|amount: &mut u32| *amount = amount.saturating_add(reservation.amount))
            .or_insert(reservation.amount);
    }

    reserved_capacity
}

fn collect_settlement_public_storage_available_capacity<'w, 's>(
    settlement: Entity,
    queries: &JobsPlanningInputQueries<'w, 's>,
) -> u32 {
    let Ok(members) = queries.settlement_storage_members.get(settlement) else {
        return 0;
    };
    let reserved_capacity =
        collect_settlement_public_storage_capacity_reservations(settlement, queries);

    members.iter().fold(0u32, |total, storage| {
        let Ok(access) = queries.storage_locations.get(storage) else {
            return total;
        };
        if !access.is_public_fetchable() {
            return total;
        }
        let Ok((inventory, capacity, depletable)) = queries.storage_inventories.get(storage) else {
            return total;
        };
        if depletable {
            return total;
        }

        let Some(capacity) = capacity else {
            return total;
        };
        let reserved = reserved_capacity.get(&storage).copied().unwrap_or_default();
        let available = capacity
            .0
            .saturating_sub(inventory.total_amount().saturating_add(reserved));
        total.saturating_add(available)
    })
}

fn collect_settlement_field_seed_planning_data<'w, 's>(
    settlement: Entity,
    queries: &JobsPlanningInputQueries<'w, 's>,
) -> SettlementFieldSeedPlanningData {
    let mut fields = queries
        .fields
        .iter()
        .filter_map(
            |(
                field,
                belongs_to,
                crop,
                footprint,
                field_cells,
                lifecycle_stage,
                _seasonal_work,
                _harvest_state,
            )| {
                (belongs_to.settlement() == settlement).then_some((
                    CachedFieldSeedDemandRow {
                        field,
                        crop: crop.0,
                        area: footprint.area(),
                        lifecycle_stage: *lifecycle_stage,
                    },
                    cached_field_work_rows(field, crop.0, footprint, field_cells),
                ))
            },
        )
        .collect::<Vec<_>>();
    fields.sort_by_key(|(field, _)| field_seed_demand_row_key(field));
    let mut work_rows = fields
        .iter()
        .flat_map(|(_, work_rows)| work_rows.iter().cloned())
        .collect::<Vec<_>>();
    work_rows.sort_by_key(cached_field_work_row_key);

    SettlementFieldSeedPlanningData {
        current_season: jobs_planning_current_season(queries.season_state.as_deref()),
        fields: fields.into_iter().map(|(field, _)| field).collect(),
        work_rows,
    }
}

fn cached_field_work_rows(
    field: Entity,
    crop: CropId,
    footprint: &FieldFootprint,
    field_cells: &FieldCellStates,
) -> Vec<CachedFieldWorkPlanningRow> {
    field_cells
        .iter()
        .map(|cell| CachedFieldWorkPlanningRow {
            field,
            crop,
            target_cell: cell.position(),
            footprint: footprint.clone(),
            lifecycle_stage: cell.lifecycle_stage(),
            seasonal_work: cell.seasonal_work_state().clone(),
            harvest_state: cell.harvest_state(),
        })
        .collect()
}

fn sync_jobs_planning_input_cache_entry<'w, 's>(
    cache: &mut JobsPlanningInputCache,
    settlement: Entity,
    queries: &JobsPlanningInputQueries<'w, 's>,
    reusable_fragments: ReusableSettlementPlanningFragments,
    perf_collector: Option<&PerformanceCollector>,
) -> JobsPlanningInputRowCounts {
    let Ok((_entity, position, summary, resource_targets, labor_priorities, unlock_state)) =
        queries.settlements.get(settlement)
    else {
        cache.remove_settlement(settlement);
        return JobsPlanningInputRowCounts::default();
    };
    let members = queries.settlement_members.get(settlement).ok();
    let storage_members = queries.settlement_storage_members.get(settlement).ok();

    let (citizens, workforce) =
        with_jobs_perf_scope(perf_collector, "collect_input_citizens", || {
            let citizens = collect_cached_citizen_rows(
                settlement,
                members.iter().flat_map(|m| m.iter()),
                &queries.citizens,
            );
            let workforce = collect_settlement_workforce_counts(&citizens);
            (citizens, workforce)
        });
    let public_storage = SettlementPublicStoragePlanningData::from_summary(
        summary,
        settlement_has_public_storage(
            storage_members.iter().flat_map(|m| m.iter()),
            &queries.storage_locations,
        ),
        collect_settlement_seed_reservations(settlement, queries),
        collect_settlement_public_storage_available_capacity(settlement, queries),
    );
    let fields = with_jobs_perf_scope(perf_collector, "collect_input_fields", || {
        collect_settlement_field_seed_planning_data(settlement, queries)
    });
    let has_existing = cache.settlement(settlement).is_some();
    let construction = (!has_existing || !reusable_fragments.construction).then(|| {
        with_jobs_perf_scope(perf_collector, "collect_input_construction", || {
            collect_settlement_construction_planning_data(settlement, members, queries)
        })
    });
    let workstations = (!has_existing || !reusable_fragments.workstation).then(|| {
        with_jobs_perf_scope(perf_collector, "collect_input_workstations", || {
            collect_settlement_workstations(members, queries)
        })
    });

    if let Some(existing) = cache.settlement_mut(settlement) {
        with_jobs_perf_scope(perf_collector, "apply_cache_bookkeeping", || {
            apply_jobs_planning_input_cache_entry_diff(
                existing,
                JobsPlanningInputCacheEntryUpdate {
                    position: position.copied(),
                    summary: summary.clone(),
                    resource_targets: resource_targets.clone(),
                    labor_priorities: labor_priorities.clone(),
                    unlock_state: unlock_state.clone(),
                    citizens,
                    workforce,
                    public_storage,
                    fields,
                    construction,
                    workstations,
                },
                perf_collector,
            );
        });
        return JobsPlanningInputRowCounts::from_cache_entry(existing);
    }

    let entry = SettlementJobsPlanningInputCacheEntry {
        fragment_revisions: SettlementPlanningInputFragmentRevisions {
            tuning: 1,
            workforce: 1,
            public_storage: 1,
            fields: 1,
            construction: 1,
            workstation: 1,
        },
        position: position.copied(),
        summary: summary.clone(),
        resource_targets: resource_targets.clone(),
        labor_priorities: labor_priorities.clone(),
        unlock_state: unlock_state.clone(),
        citizens,
        workforce,
        public_storage,
        fields,
        construction: construction
            .expect("new settlements should collect construction planning data"),
        workstations: workstations
            .expect("new settlements should collect workstation planning data"),
    };

    let row_counts = JobsPlanningInputRowCounts::from_cache_entry(&entry);
    with_jobs_perf_scope(perf_collector, "apply_cache_bookkeeping", || {
        cache.insert_settlement(settlement, entry);
    });
    row_counts
}

fn sync_jobs_planning_input_cache_entries<'w, 's>(
    cache: &mut JobsPlanningInputCache,
    settlements: impl IntoIterator<Item = Entity>,
    queries: &JobsPlanningInputQueries<'w, 's>,
    perf_collector: Option<&PerformanceCollector>,
) {
    let settlements = settlements
        .into_iter()
        .map(|settlement| PreparedJobsPlanningInputRefresh {
            settlement,
            reusable_fragments: ReusableSettlementPlanningFragments::default(),
        });
    sync_prepared_jobs_planning_input_cache_entries(cache, settlements, queries, perf_collector);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PreparedJobsPlanningInputRefresh {
    settlement: Entity,
    reusable_fragments: ReusableSettlementPlanningFragments,
}

fn sync_prepared_jobs_planning_input_cache_entries<'w, 's>(
    cache: &mut JobsPlanningInputCache,
    settlements: impl IntoIterator<Item = PreparedJobsPlanningInputRefresh>,
    queries: &JobsPlanningInputQueries<'w, 's>,
    perf_collector: Option<&PerformanceCollector>,
) {
    let _scope = jobs_perf_scope(
        perf_collector,
        JOBS_PLANNING_SNAPSHOT_GROUP,
        "collect_inputs",
    );
    let mut row_counts = JobsPlanningInputRowCounts::default();
    for settlement in settlements {
        row_counts.accumulate(sync_jobs_planning_input_cache_entry(
            cache,
            settlement.settlement,
            queries,
            settlement.reusable_fragments,
            perf_collector,
        ));
    }
    row_counts.record(perf_collector);
}

fn sync_dirty_jobs_planning_input_cache_entries<'w, 's>(
    cache: &mut JobsPlanningInputCache,
    settlements: impl IntoIterator<Item = Entity>,
    queries: &JobsPlanningInputQueries<'w, 's>,
    dirty_settlements: Option<&JobsPlanningInputDirtySettlements>,
    perf_collector: Option<&PerformanceCollector>,
) {
    let settlements = with_jobs_perf_scope(perf_collector, "classify_reusable_fragments", || {
        let mut prepared = Vec::new();
        let mut reused_construction_settlements = 0u64;
        let mut reused_construction_site_rows = 0u64;
        let mut reused_workstation_settlements = 0u64;
        let mut reused_workstation_rows = 0u64;
        for settlement in settlements {
            let reusable_fragments = ReusableSettlementPlanningFragments::from_dirty_settlement(
                cache,
                settlement,
                dirty_settlements,
            );
            if reusable_fragments.construction {
                reused_construction_settlements = reused_construction_settlements.saturating_add(1);
                reused_construction_site_rows = reused_construction_site_rows.saturating_add(
                    cache.settlement(settlement).map_or(0, |cache_entry| {
                        saturating_usize_to_u64(cache_entry.construction.construction_sites.len())
                    }),
                );
            }
            if reusable_fragments.workstation {
                reused_workstation_settlements = reused_workstation_settlements.saturating_add(1);
                reused_workstation_rows = reused_workstation_rows.saturating_add(
                    cache.settlement(settlement).map_or(0, |cache_entry| {
                        saturating_usize_to_u64(cache_entry.workstations.len())
                    }),
                );
            }
            prepared.push(PreparedJobsPlanningInputRefresh {
                settlement,
                reusable_fragments,
            });
        }
        record_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "reused_construction_settlements_total",
            reused_construction_settlements,
        );
        record_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "reused_construction_site_rows_total",
            reused_construction_site_rows,
        );
        record_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "reused_workstation_settlements_total",
            reused_workstation_settlements,
        );
        record_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "reused_workstation_rows_total",
            reused_workstation_rows,
        );
        prepared
    });
    sync_prepared_jobs_planning_input_cache_entries(cache, settlements, queries, perf_collector);
}

fn build_settlement_planning_snapshot_entry(
    refresh_state: &JobsPlanningRefreshState<'_>,
    perf_collector: Option<&PerformanceCollector>,
    settlement: Entity,
    cache_entry: &SettlementJobsPlanningInputCacheEntry,
    last_built_revisions: Option<SettlementPlanningInputFragmentRevisions>,
    previous_snapshot: Option<&SettlementJobsPlanningSnapshot>,
) -> (Entity, SettlementJobsPlanningSnapshot) {
    let _scope = jobs_perf_scope(
        perf_collector,
        JOBS_PLANNING_SNAPSHOT_GROUP,
        "build_settlement_entry",
    );
    (
        settlement,
        refresh_state.build_settlement_entry_partial(
            settlement,
            cache_entry,
            last_built_revisions,
            previous_snapshot,
            perf_collector,
        ),
    )
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct PlanningRelevantSettlementMemberCounts {
    citizens: usize,
    construction_sites: usize,
    workstations: usize,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct ReusableSettlementPlanningFragments {
    construction: bool,
    workstation: bool,
}

impl ReusableSettlementPlanningFragments {
    fn from_dirty_settlement(
        cache: &JobsPlanningInputCache,
        settlement: Entity,
        dirty_settlements: Option<&JobsPlanningInputDirtySettlements>,
    ) -> Self {
        if cache.settlement(settlement).is_none() {
            return Self::default();
        }
        let dirty_flags = dirty_settlements
            .map(|dirty_settlements| dirty_settlements.settlement_flags(settlement))
            .unwrap_or_default();
        Self {
            construction: !dirty_flags.has_construction_site_changes(),
            workstation: !dirty_flags.has_workstation_changes(),
        }
    }
}

fn count_planning_relevant_settlement_members(
    members: &SettlementMembers,
    queries: &JobsPlanningDirtyFilterQueries<'_, '_>,
) -> PlanningRelevantSettlementMemberCounts {
    let mut counts = PlanningRelevantSettlementMemberCounts::default();
    for member in members.iter() {
        if queries.citizens.get(member).is_ok() {
            counts.citizens = counts.citizens.saturating_add(1);
        }
        if queries.construction_sites.get(member).is_ok() {
            counts.construction_sites = counts.construction_sites.saturating_add(1);
        }
        if queries.workstations.get(member).is_ok() {
            counts.workstations = counts.workstations.saturating_add(1);
        }
    }
    counts
}

fn is_provable_noop_dirty_jobs_planning_settlement(
    settlement: Entity,
    cache: &JobsPlanningInputCache,
    queries: &JobsPlanningDirtyFilterQueries<'_, '_>,
    dirty_settlements: Option<&JobsPlanningInputDirtySettlements>,
) -> bool {
    let Some(cache_entry) = cache.settlement(settlement) else {
        return false;
    };
    let Ok((position, summary, resource_targets, labor_priorities, unlock_state)) =
        queries.settlements.get(settlement)
    else {
        return false;
    };
    let dirty_flags = dirty_settlements
        .map(|dirty_settlements| dirty_settlements.settlement_flags(settlement))
        .unwrap_or_default();
    if dirty_flags.has_live_row_changes()
        || position.copied() != cache_entry.position
        || summary != &cache_entry.summary
        || resource_targets != &cache_entry.resource_targets
        || labor_priorities != &cache_entry.labor_priorities
        || unlock_state != &cache_entry.unlock_state
    {
        return false;
    }

    let Ok(members) = queries.settlement_members.get(settlement) else {
        return false;
    };
    let current_member_counts = count_planning_relevant_settlement_members(members, queries);
    if current_member_counts.citizens != cache_entry.citizens.len()
        || current_member_counts.construction_sites
            != cache_entry.construction.construction_sites.len()
        || current_member_counts.workstations != cache_entry.workstations.len()
    {
        return false;
    }

    let current_has_public_storage = queries
        .settlement_storage_members
        .get(settlement)
        .ok()
        .is_some_and(|members| {
            settlement_has_public_storage(members.iter(), &queries.storage_locations)
        });

    let mut current_field_rows = queries
        .fields
        .iter()
        .filter_map(
            |(
                field,
                belongs_to,
                crop,
                footprint,
                field_cells,
                lifecycle_stage,
                _seasonal_work,
                _harvest_state,
            )| {
                (belongs_to.settlement() == settlement).then_some((
                    CachedFieldSeedDemandRow {
                        field,
                        crop: crop.0,
                        area: footprint.area(),
                        lifecycle_stage: *lifecycle_stage,
                    },
                    cached_field_work_rows(field, crop.0, footprint, field_cells),
                ))
            },
        )
        .collect::<Vec<_>>();
    current_field_rows.sort_by_key(|(field, _)| field_seed_demand_row_key(field));
    let mut current_work_rows = current_field_rows
        .iter()
        .flat_map(|(_, work_rows)| work_rows.iter().cloned())
        .collect::<Vec<_>>();
    current_work_rows.sort_by_key(cached_field_work_row_key);
    let current_fields = SettlementFieldSeedPlanningData {
        current_season: jobs_planning_current_season(queries.season_state.as_deref()),
        fields: current_field_rows
            .into_iter()
            .map(|(field, _)| field)
            .collect(),
        work_rows: current_work_rows,
    };

    current_has_public_storage == cache_entry.public_storage.has_public_storage
        && current_fields == cache_entry.fields
}

struct JobsPlanningNoopFieldWorkGuard<'a, 'b> {
    snapshot: &'a JobsPlanningSnapshot,
    refresh_state: &'a JobsPlanningRefreshState<'b>,
}

fn filter_provable_noop_dirty_jobs_planning_settlements(
    cache: &JobsPlanningInputCache,
    field_work_guard: JobsPlanningNoopFieldWorkGuard<'_, '_>,
    simulation_dirty: &mut Option<ResMut<SettlementSimulationDirtyFlags>>,
    dirty_sources: &mut Option<ResMut<JobsPlanningInputDirtySettlements>>,
    mut settlements: Vec<Entity>,
    queries: &JobsPlanningDirtyFilterQueries<'_, '_>,
    perf_collector: Option<&PerformanceCollector>,
) -> Vec<Entity> {
    let _scope = jobs_perf_scope(
        perf_collector,
        JOBS_PLANNING_SNAPSHOT_GROUP,
        "filter_dirty_settlements",
    );
    let mut skipped = 0usize;
    settlements.retain(|settlement| {
        let settlement = *settlement;
        let is_noop = is_provable_noop_dirty_jobs_planning_settlement(
            settlement,
            cache,
            queries,
            dirty_sources.as_deref(),
        );
        let field_work_diverged = is_noop
            && cache
                .settlement(settlement)
                .zip(field_work_guard.snapshot.settlements.get(&settlement))
                .and_then(|(cache_entry, snapshot_entry)| {
                    authoritative_field_work_snapshot_if_diverged(
                        settlement,
                        snapshot_entry,
                        cache_entry,
                        field_work_guard.refresh_state,
                    )
                })
                .is_some();
        if is_noop && !field_work_diverged {
            skipped = skipped.saturating_add(1);
            clear_jobs_planning_inputs_dirty_reason(simulation_dirty, dirty_sources, [settlement]);
        }
        !is_noop || field_work_diverged
    });

    if skipped > 0 {
        record_jobs_perf_counter(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "skipped_dirty_settlements_total",
            saturating_usize_to_u64(skipped),
        );
    }

    settlements
}

fn clear_jobs_planning_inputs_dirty_reason(
    simulation_dirty: &mut Option<ResMut<SettlementSimulationDirtyFlags>>,
    dirty_settlements: &mut Option<ResMut<JobsPlanningInputDirtySettlements>>,
    settlements: impl IntoIterator<Item = Entity>,
) {
    let settlements = settlements.into_iter().collect::<Vec<_>>();
    if let Some(dirty_settlements) = dirty_settlements.as_deref_mut() {
        dirty_settlements.clear_settlements(settlements.iter().copied());
    }
    if let Some(simulation_dirty) = simulation_dirty.as_deref_mut() {
        simulation_dirty.clear_reason_for_settlements(
            SettlementSimulationDirtyReason::JobsPlanningInputs,
            settlements.iter().copied(),
        );
    }
}

fn collect_dirty_jobs_planning_settlements(
    prepared_dirty_settlements: &mut PreparedJobsPlanningDirtySettlements,
    simulation_dirty: Option<&SettlementSimulationDirtyFlags>,
    perf_collector: Option<&PerformanceCollector>,
) {
    let _scope = jobs_perf_scope(
        perf_collector,
        JOBS_PLANNING_SNAPSHOT_GROUP,
        "materialize_dirty_settlements",
    );
    if prepared_dirty_settlements.is_empty() {
        prepared_dirty_settlements.collect_from_dirty_flags(simulation_dirty);
    }
}

fn record_jobs_planning_refresh_metadata(
    perf_collector: Option<&PerformanceCollector>,
    outputs: &mut JobsPlanningRefreshOutputs<'_>,
    dirty_settlement_count: usize,
) {
    let _scope = jobs_perf_scope(
        perf_collector,
        JOBS_PLANNING_SNAPSHOT_GROUP,
        "record_refresh_metadata",
    );
    increment_jobs_perf_counter(perf_collector, JOBS_PLANNING_SNAPSHOT_GROUP, "refresh_runs");
    record_jobs_perf_counter(
        perf_collector,
        JOBS_PLANNING_SNAPSHOT_GROUP,
        "dirty_settlements_total",
        saturating_usize_to_u64(dirty_settlement_count),
    );
    outputs.record_jobs_planning_refresh(dirty_settlement_count);
}

fn refresh_dirty_jobs_planning_snapshot_entries(
    snapshot: &mut JobsPlanningSnapshot,
    snapshot_revisions: &mut JobsPlanningSnapshotFragmentRevisions,
    cache: &JobsPlanningInputCache,
    refresh_state: &JobsPlanningRefreshState<'_>,
    dirty_settlements: &[Entity],
    perf_collector: Option<&PerformanceCollector>,
) -> DirtySettlementJobFamilies {
    let _scope = jobs_perf_scope(
        perf_collector,
        JOBS_PLANNING_SNAPSHOT_GROUP,
        "refresh_settlement_entries",
    );
    let mut summary = JobsPlanningRefreshLoopSummary::default();
    let mut dirty_job_families = DirtySettlementJobFamilies::default();
    for settlement in dirty_settlements.iter().copied() {
        if let Some(cache_entry) = cache.settlement(settlement) {
            let last_built = snapshot_revisions.settlement(settlement);
            if last_built == Some(cache_entry.fragment_revisions) {
                let Some(previous_entry) = snapshot.settlements.get(&settlement) else {
                    summary.noop_settlements = summary.noop_settlements.saturating_add(1);
                    continue;
                };
                let Some(repaired_field_work) = authoritative_field_work_snapshot_if_diverged(
                    settlement,
                    previous_entry,
                    cache_entry,
                    refresh_state,
                ) else {
                    summary.noop_settlements = summary.noop_settlements.saturating_add(1);
                    continue;
                };
                let update = SettlementJobsPlanningSnapshotUpdate {
                    field_work: Some(repaired_field_work),
                    ..SettlementJobsPlanningSnapshotUpdate::default()
                };
                let invalidated_families = with_jobs_perf_scope(
                    perf_collector,
                    "compute_invalidated_job_families",
                    || dirty_job_families_for_snapshot_update(previous_entry, &update),
                );
                {
                    let _scope = jobs_perf_scope(
                        perf_collector,
                        JOBS_PLANNING_SNAPSHOT_GROUP,
                        "apply_snapshot_bookkeeping",
                    );
                    let previous_entry = snapshot.settlement_mut(settlement).expect(
                        "snapshot entry should exist while repairing field-work divergence",
                    );
                    apply_settlement_planning_snapshot_update(
                        previous_entry,
                        update,
                        perf_collector,
                    );
                    snapshot_revisions
                        .insert_settlement(settlement, cache_entry.fragment_revisions);
                }
                increment_jobs_perf_counter(
                    perf_collector,
                    JOBS_PLANNING_SNAPSHOT_GROUP,
                    "field_work_snapshot_repairs_total",
                );
                summary.rebuilt_settlements = summary.rebuilt_settlements.saturating_add(1);
                dirty_job_families.extend_mask(settlement, invalidated_families);
                continue;
            }
            let invalidated_families = if let Some(previous_entry) =
                snapshot.settlements.get(&settlement)
            {
                let update = build_settlement_planning_snapshot_update(
                    refresh_state,
                    perf_collector,
                    settlement,
                    cache_entry,
                    previous_entry,
                    last_built,
                );
                let invalidated_families = update.has_changes().then(|| {
                    with_jobs_perf_scope(perf_collector, "compute_invalidated_job_families", || {
                        dirty_job_families_for_snapshot_update(previous_entry, &update)
                    })
                });
                {
                    let _scope = jobs_perf_scope(
                        perf_collector,
                        JOBS_PLANNING_SNAPSHOT_GROUP,
                        "apply_snapshot_bookkeeping",
                    );
                    let previous_entry = snapshot
                        .settlement_mut(settlement)
                        .expect("snapshot entry should still exist while applying diff");
                    apply_settlement_planning_snapshot_update(
                        previous_entry,
                        update,
                        perf_collector,
                    );
                    snapshot_revisions
                        .insert_settlement(settlement, cache_entry.fragment_revisions);
                }
                invalidated_families.unwrap_or_default()
            } else {
                let entry = build_settlement_planning_snapshot_entry(
                    refresh_state,
                    perf_collector,
                    settlement,
                    cache_entry,
                    last_built,
                    None,
                )
                .1;
                let invalidated_families = with_jobs_perf_scope(
                    perf_collector,
                    "compute_invalidated_job_families",
                    || {
                        dirty_job_families_for_planning_change_mask(
                            None::<&SettlementJobsPlanningSnapshot>,
                            Some(&entry),
                        )
                    },
                );
                {
                    let _scope = jobs_perf_scope(
                        perf_collector,
                        JOBS_PLANNING_SNAPSHOT_GROUP,
                        "apply_snapshot_bookkeeping",
                    );
                    snapshot.insert_settlement(settlement, entry);
                    snapshot_revisions
                        .insert_settlement(settlement, cache_entry.fragment_revisions);
                }
                invalidated_families
            };
            summary.rebuilt_settlements = summary.rebuilt_settlements.saturating_add(1);
            dirty_job_families.extend_mask(settlement, invalidated_families);
        } else {
            let invalidated_families =
                with_jobs_perf_scope(perf_collector, "compute_invalidated_job_families", || {
                    let previous_entry = snapshot.settlements.get(&settlement);
                    dirty_job_families_for_planning_change_mask(
                        previous_entry,
                        None::<&SettlementJobsPlanningSnapshot>,
                    )
                });
            {
                let _scope = jobs_perf_scope(
                    perf_collector,
                    JOBS_PLANNING_SNAPSHOT_GROUP,
                    "apply_snapshot_bookkeeping",
                );
                snapshot.remove_settlement(settlement);
                snapshot_revisions.remove_settlement(settlement);
            }
            summary.removed_settlements = summary.removed_settlements.saturating_add(1);
            dirty_job_families.extend_mask(settlement, invalidated_families);
        }
    }
    summary.record(perf_collector);
    dirty_job_families
}

#[allow(clippy::too_many_arguments)]
fn initialize_jobs_planning_snapshot_if_empty(
    mut snapshot: ResMut<JobsPlanningSnapshot>,
    mut snapshot_revisions: ResMut<JobsPlanningSnapshotFragmentRevisions>,
    mut cache: ResMut<JobsPlanningInputCache>,
    mut dirty_settlements: Option<ResMut<JobsPlanningInputDirtySettlements>>,
    mut simulation_dirty: Option<ResMut<SettlementSimulationDirtyFlags>>,
    mut dirty_jobs: ResMut<DirtySettlementJobFamilies>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
    catalogs: JobsPlanningCatalogResources,
    queries: JobsPlanningInputQueries,
) {
    if !snapshot.settlements.is_empty() {
        return;
    }
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = jobs_perf_scope(
        perf_collector,
        JOBS_PLANNING_SNAPSHOT_GROUP,
        "initialize_snapshot",
    );
    increment_jobs_perf_counter(
        perf_collector,
        JOBS_PLANNING_SNAPSHOT_GROUP,
        "initialize_runs",
    );

    let refresh_state = with_jobs_perf_scope(perf_collector, "build_refresh_state", || {
        JobsPlanningRefreshState::from_catalogs(&catalogs, perf_collector)
    });
    let settlements = queries
        .settlements
        .iter()
        .map(|(settlement, ..)| settlement)
        .collect::<Vec<_>>();
    cache.clear();
    sync_jobs_planning_input_cache_entries(
        &mut cache,
        settlements.iter().copied(),
        &queries,
        perf_collector,
    );
    let settlements_snapshot = settlements
        .iter()
        .filter_map(|settlement| {
            cache.settlement(*settlement).map(|cache_entry| {
                build_settlement_planning_snapshot_entry(
                    &refresh_state,
                    perf_collector,
                    *settlement,
                    cache_entry,
                    None,
                    None,
                )
            })
        })
        .collect::<Vec<_>>();
    let refreshed_settlements = settlements_snapshot
        .iter()
        .map(|(settlement, _)| *settlement)
        .collect::<Vec<_>>();
    record_jobs_perf_counter(
        perf_collector,
        JOBS_PLANNING_SNAPSHOT_GROUP,
        "initialized_settlements_total",
        saturating_usize_to_u64(refreshed_settlements.len()),
    );

    snapshot.replace_settlements(settlements_snapshot);
    snapshot_revisions.replace_settlements(refreshed_settlements.iter().filter_map(|settlement| {
        cache
            .settlement(*settlement)
            .map(|entry| (*settlement, entry.fragment_revisions))
    }));
    clear_jobs_planning_inputs_dirty_reason(
        &mut simulation_dirty,
        &mut dirty_settlements,
        refreshed_settlements,
    );
    let settlements = snapshot.settlements.keys().copied().collect::<Vec<_>>();
    dirty_jobs.extend_all(&settlements);
}

fn sync_dirty_jobs_planning_input_cache(
    mut cache: ResMut<JobsPlanningInputCache>,
    snapshot: Res<JobsPlanningSnapshot>,
    mut dirty_settlements: JobsPlanningDirtySettlementState,
    perf_collector: Option<Res<AppPerformanceCollector>>,
    catalogs: JobsPlanningCatalogResources,
    queries: JobsPlanningInputQueries,
    dirty_filter_queries: JobsPlanningDirtyFilterQueries,
) {
    let _trace_span = profiling_trace_features_enabled()
        .then(|| tracing::info_span!("JobsPlanningSnapshot.sync_dirty_inputs").entered());
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    collect_dirty_jobs_planning_settlements(
        &mut dirty_settlements.prepared_dirty_settlements,
        dirty_settlements.simulation_dirty.as_deref(),
        perf_collector,
    );
    if dirty_settlements.prepared_dirty_settlements.is_empty() {
        return;
    }
    let refresh_state =
        with_jobs_perf_scope(perf_collector, "build_noop_guard_refresh_state", || {
            JobsPlanningRefreshState::from_catalogs(&catalogs, perf_collector)
        });
    let refreshable_dirty_settlements = filter_provable_noop_dirty_jobs_planning_settlements(
        &cache,
        JobsPlanningNoopFieldWorkGuard {
            snapshot: &snapshot,
            refresh_state: &refresh_state,
        },
        &mut dirty_settlements.simulation_dirty,
        &mut dirty_settlements.dirty_settlements,
        std::mem::take(&mut dirty_settlements.prepared_dirty_settlements.settlements),
        &dirty_filter_queries,
        perf_collector,
    );
    if refreshable_dirty_settlements.is_empty() {
        dirty_settlements.prepared_dirty_settlements.clear();
        return;
    }
    dirty_settlements.prepared_dirty_settlements.settlements = refreshable_dirty_settlements;
    sync_dirty_jobs_planning_input_cache_entries(
        &mut cache,
        dirty_settlements
            .prepared_dirty_settlements
            .settlements
            .iter()
            .copied(),
        &queries,
        dirty_settlements.dirty_settlements.as_deref(),
        perf_collector,
    );
}

fn refresh_dirty_jobs_planning_snapshot(
    mut snapshot: ResMut<JobsPlanningSnapshot>,
    mut snapshot_revisions: ResMut<JobsPlanningSnapshotFragmentRevisions>,
    cache: Res<JobsPlanningInputCache>,
    mut dirty_settlements: JobsPlanningDirtySettlementState,
    mut outputs: JobsPlanningRefreshOutputs,
    perf_collector: Option<Res<AppPerformanceCollector>>,
    catalogs: JobsPlanningCatalogResources,
) {
    let _trace_span = profiling_trace_features_enabled()
        .then(|| tracing::info_span!("JobsPlanningSnapshot.refresh_dirty_snapshot").entered());
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    collect_dirty_jobs_planning_settlements(
        &mut dirty_settlements.prepared_dirty_settlements,
        dirty_settlements.simulation_dirty.as_deref(),
        perf_collector,
    );
    if dirty_settlements.prepared_dirty_settlements.is_empty() {
        return;
    }
    let _scope = jobs_perf_scope(
        perf_collector,
        JOBS_PLANNING_SNAPSHOT_GROUP,
        "refresh_snapshot",
    );
    record_jobs_planning_refresh_metadata(
        perf_collector,
        &mut outputs,
        dirty_settlements
            .prepared_dirty_settlements
            .settlements
            .len(),
    );

    let refresh_state = with_jobs_perf_scope(perf_collector, "build_refresh_state", || {
        JobsPlanningRefreshState::from_catalogs(&catalogs, perf_collector)
    });
    let dirty_job_families = refresh_dirty_jobs_planning_snapshot_entries(
        &mut snapshot,
        &mut snapshot_revisions,
        &cache,
        &refresh_state,
        &dirty_settlements.prepared_dirty_settlements.settlements,
        perf_collector,
    );

    {
        let _scope = jobs_perf_scope(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "fanout_dirty_job_sets",
        );
        outputs.extend_dirty_job_sets(&dirty_job_families);
    }
    {
        let _scope = jobs_perf_scope(
            perf_collector,
            JOBS_PLANNING_SNAPSHOT_GROUP,
            "clear_jobs_planning_inputs_dirty_reason",
        );
        clear_jobs_planning_inputs_dirty_reason(
            &mut dirty_settlements.simulation_dirty,
            &mut dirty_settlements.dirty_settlements,
            dirty_settlements
                .prepared_dirty_settlements
                .settlements
                .iter()
                .copied(),
        );
    }
    dirty_settlements.prepared_dirty_settlements.clear();
}

fn clear_dirty_harvest_settlements(mut dirty_jobs: ResMut<DirtySettlementJobFamilies>) {
    dirty_jobs.clear(JobsPlanningDirtyFamily::Harvest);
}

fn clear_dirty_hunt_settlements(mut dirty_jobs: ResMut<DirtySettlementJobFamilies>) {
    dirty_jobs.clear(JobsPlanningDirtyFamily::Hunt);
}

fn clear_dirty_forestry_settlements(mut dirty_jobs: ResMut<DirtySettlementJobFamilies>) {
    dirty_jobs.clear(JobsPlanningDirtyFamily::Forestry);
}

fn clear_dirty_field_work_settlements(mut dirty_jobs: ResMut<DirtySettlementJobFamilies>) {
    dirty_jobs.clear(JobsPlanningDirtyFamily::FieldWork);
}

fn clear_dirty_public_storage_haul_settlements(mut dirty_jobs: ResMut<DirtySettlementJobFamilies>) {
    dirty_jobs.clear(JobsPlanningDirtyFamily::PublicStorageHaul);
}

fn clear_dirty_construction_supply_settlements(mut dirty_jobs: ResMut<DirtySettlementJobFamilies>) {
    dirty_jobs.clear(JobsPlanningDirtyFamily::ConstructionSupply);
}

fn clear_dirty_workstation_input_settlements(mut dirty_jobs: ResMut<DirtySettlementJobFamilies>) {
    dirty_jobs.clear(JobsPlanningDirtyFamily::WorkstationInput);
}

fn clear_dirty_construction_work_settlements(mut dirty_jobs: ResMut<DirtySettlementJobFamilies>) {
    dirty_jobs.clear(JobsPlanningDirtyFamily::ConstructionWork);
}

fn clear_dirty_recipe_execution_settlements(mut dirty_jobs: ResMut<DirtySettlementJobFamilies>) {
    dirty_jobs.clear(JobsPlanningDirtyFamily::RecipeExecution);
}

fn clear_dirty_workstation_output_settlements(mut dirty_jobs: ResMut<DirtySettlementJobFamilies>) {
    dirty_jobs.clear(JobsPlanningDirtyFamily::WorkstationOutput);
}

#[cfg(test)]
#[derive(Resource)]
struct JobsPlanningSnapshotRuntimeSchedule(Schedule);

#[cfg(test)]
impl Default for JobsPlanningSnapshotRuntimeSchedule {
    fn default() -> Self {
        let mut schedule = Schedule::default();
        schedule.add_systems(
            (
                mark_dirty_jobs_planning_inputs_from_field_season_changes,
                crate::gameplay::settlement::mark_dirty_jobs_planning_inputs_from_simulation_changes,
                initialize_jobs_planning_snapshot_if_empty,
                sync_dirty_jobs_planning_input_cache,
                refresh_dirty_jobs_planning_snapshot,
            )
                .chain(),
        );
        Self(schedule)
    }
}

#[cfg(test)]
pub fn run_jobs_planning_snapshot_runtime(world: &mut World) {
    if !world.contains_resource::<JobsPlanningSnapshotRuntimeSchedule>() {
        world.init_resource::<JobsPlanningSnapshotRuntimeSchedule>();
    }

    let mut schedule = world
        .remove_resource::<JobsPlanningSnapshotRuntimeSchedule>()
        .expect("jobs planning snapshot runtime schedule should be initialized");
    schedule.0.run(world);
    world.insert_resource(schedule);
}

#[cfg(test)]
#[derive(Resource)]
struct ClaimConsistencyRepairRuntimeSchedule(Schedule);

#[cfg(test)]
impl Default for ClaimConsistencyRepairRuntimeSchedule {
    fn default() -> Self {
        let mut schedule = Schedule::default();
        schedule.add_systems(repair_job_claim_consistency);
        Self(schedule)
    }
}

#[cfg(test)]
pub fn run_jobs_claim_consistency_runtime(world: &mut World) {
    if !world.contains_resource::<ClaimConsistencyRepairRuntimeSchedule>() {
        world.init_resource::<ClaimConsistencyRepairRuntimeSchedule>();
    }

    let mut schedule = world
        .remove_resource::<ClaimConsistencyRepairRuntimeSchedule>()
        .expect("claim consistency runtime schedule should be initialized");
    schedule.0.run(world);
    world.insert_resource(schedule);
}

#[cfg(test)]
#[derive(Resource)]
struct GatheringJobsRuntimeSchedule(Schedule);

#[cfg(test)]
impl Default for GatheringJobsRuntimeSchedule {
    fn default() -> Self {
        let mut schedule = Schedule::default();
        schedule.add_systems(
            (
                mark_dirty_gathering_demand_from_world_changes,
                mark_dirty_forestry_jobs_from_world_changes,
                wake_blocked_jobs_from_navigation_changes,
                sync_harvest_jobs,
                clear_dirty_harvest_settlements,
                sync_hunt_jobs,
                clear_dirty_hunt_settlements,
                sync_forestry_jobs,
                clear_dirty_forestry_settlements,
                mark_dirty_field_work_settlements_from_live_job_divergence,
                cancel_stale_field_work_jobs,
                sync_field_work_jobs,
                clear_dirty_field_work_settlements,
            )
                .chain(),
        );
        Self(schedule)
    }
}

#[cfg(test)]
pub fn run_gathering_jobs_runtime(world: &mut World) {
    if !world.contains_resource::<GatheringJobsRuntimeSchedule>() {
        world.init_resource::<GatheringJobsRuntimeSchedule>();
    }

    let mut schedule = world
        .remove_resource::<GatheringJobsRuntimeSchedule>()
        .expect("gathering jobs runtime schedule should be initialized");
    schedule.0.run(world);
    world.insert_resource(schedule);
}

#[cfg(test)]
#[derive(Resource)]
struct TransferPlanningJobsRuntimeSchedule(Schedule);

#[cfg(test)]
impl Default for TransferPlanningJobsRuntimeSchedule {
    fn default() -> Self {
        let mut schedule = Schedule::default();
        schedule.add_systems(
            (
                storage::mark_dirty_transfer_planning_from_haul_source_changes,
                sync_public_storage_haul_jobs,
                clear_dirty_public_storage_haul_settlements,
                sync_construction_supply_jobs,
                clear_dirty_construction_supply_settlements,
                sync_workstation_input_jobs,
                clear_dirty_workstation_input_settlements,
            )
                .chain(),
        );
        Self(schedule)
    }
}

#[cfg(test)]
pub fn run_transfer_planning_jobs_runtime(world: &mut World) {
    if !world.contains_resource::<TransferPlanningJobsRuntimeSchedule>() {
        world.init_resource::<TransferPlanningJobsRuntimeSchedule>();
    }

    let mut schedule = world
        .remove_resource::<TransferPlanningJobsRuntimeSchedule>()
        .expect("transfer planning jobs runtime schedule should be initialized");
    schedule.0.run(world);
    world.insert_resource(schedule);
}

#[cfg(test)]
#[derive(Resource)]
struct WorkPlanningJobsRuntimeSchedule(Schedule);

#[cfg(test)]
impl Default for WorkPlanningJobsRuntimeSchedule {
    fn default() -> Self {
        let mut schedule = Schedule::default();
        schedule.add_systems(
            (
                cancel_promoted_site_construction_jobs,
                sync_construction_work_jobs,
                clear_dirty_construction_work_settlements,
                sync_recipe_execution_jobs,
                clear_dirty_recipe_execution_settlements,
                sync_workstation_output_jobs,
                clear_dirty_workstation_output_settlements,
            )
                .chain(),
        );
        Self(schedule)
    }
}

#[cfg(test)]
pub fn run_work_planning_jobs_runtime(world: &mut World) {
    if !world.contains_resource::<WorkPlanningJobsRuntimeSchedule>() {
        world.init_resource::<WorkPlanningJobsRuntimeSchedule>();
    }

    let mut schedule = world
        .remove_resource::<WorkPlanningJobsRuntimeSchedule>()
        .expect("work planning jobs runtime schedule should be initialized");
    schedule.0.run(world);
    world.insert_resource(schedule);
}

#[cfg(test)]
pub fn seed_bootstrapped_job_planning_runtime(world: &mut World) {
    // Seed startup planning caches and open gathering/transfer jobs without
    // running the full fixed simulation loop that would let AI claim them.
    crate::gameplay::world::testing::exploration::reveal_entire_world_for_tests(world);
    crate::gameplay::economy::test_support::run_storage_summary_runtime(world);
    run_jobs_planning_snapshot_runtime(world);
    run_jobs_claim_consistency_runtime(world);
    run_gathering_jobs_runtime(world);
    run_transfer_planning_jobs_runtime(world);
}

fn collect_cached_citizen_rows<'a>(
    settlement: Entity,
    members: impl IntoIterator<Item = Entity>,
    citizens: &Query<
        '_,
        '_,
        (
            Entity,
            &'a LifeState,
            &'a CitizenCapabilities,
            Option<&'a Inventory>,
        ),
        With<Citizen>,
    >,
) -> Vec<CachedCitizenPortableRow> {
    let mut citizen_rows = members
        .into_iter()
        .filter_map(|member| {
            let (citizen, life_state, capabilities, inventory) = citizens.get(member).ok()?;
            Some(CachedCitizenPortableRow {
                citizen,
                belongs_to: BelongsToSettlement(settlement),
                life_state: *life_state,
                capabilities: *capabilities,
                inventory: inventory.cloned(),
            })
        })
        .collect::<Vec<_>>();
    citizen_rows.sort_by_key(citizen_row_key);
    citizen_rows
}

fn collect_sorted_workstations<'a>(
    members: impl IntoIterator<Item = Entity>,
    workstations: &Query<
        '_,
        '_,
        (
            Entity,
            &'a Building,
            &'a WorkstationCapacity,
            &'a WorkstationStationStockPolicy,
            &'a ActiveWorkstationWorkers,
            &'a WorkstationBufferEntities,
            Option<&'a Name>,
        ),
        (
            With<WorkstationCapacity>,
            Without<ConstructionRuntimeIssues>,
        ),
    >,
    inventories: &Query<'_, '_, &'static Inventory>,
    workbench_queries: &WorkstationWorkbenchQueries<'_, '_>,
) -> Vec<SortedWorkstation> {
    let mut sorted_workstations = Vec::new();
    for member in members {
        let Ok((
            workstation,
            building,
            capacity,
            station_stock_policy,
            active_workers,
            buffer_entities,
            name,
        )) = workstations.get(member)
        else {
            continue;
        };
        let Some(buffers) = buffer_entities.snapshot(inventories) else {
            continue;
        };
        let Some(workbenches) = workbench_queries.snapshots(workstation) else {
            continue;
        };
        sorted_workstations.push(SortedWorkstation {
            workstation,
            building_kind: building.content_id().clone(),
            capacity: *capacity,
            station_stock_policy: station_stock_policy.clone(),
            active_workers: *active_workers,
            buffers,
            workbenches,
            name: name.cloned(),
        });
    }
    sorted_workstations.sort_by_key(workstation_row_key);
    sorted_workstations
}

fn collect_settlement_workforce_counts(
    citizen_rows: &[CachedCitizenPortableRow],
) -> SettlementWorkforceCounts {
    let mut workforce_counts = SettlementWorkforceCounts::default();

    for citizen in citizen_rows {
        if citizen.life_state != LifeState::Alive {
            continue;
        }

        workforce_counts.living_population += 1;
        if citizen.capabilities.can_claim_jobs {
            workforce_counts.living_workers += 1;
        }
    }

    workforce_counts
}

fn collect_construction_planning_data(
    construction_sites: impl IntoIterator<Item = ConstructionPlanningSite>,
    reserved_demands: &BTreeMap<(Entity, ResourceId), u32>,
) -> SettlementConstructionPlanningData {
    let mut construction = SettlementConstructionPlanningData::default();
    for snapshot in construction_sites {
        let site = snapshot.site;
        for material in snapshot.outstanding_materials() {
            let reserved = reserved_demands
                .get(&(site, material.resource))
                .copied()
                .unwrap_or_default();
            let amount = material.amount.saturating_sub(reserved);
            if amount == 0 {
                continue;
            }
            construction
                .outstanding_construction
                .push((site, material.resource, amount));
        }
        construction.construction_sites.push(snapshot);
    }
    construction
        .construction_sites
        .sort_by_key(construction_site_row_key);
    construction
        .outstanding_construction
        .sort_by_key(construction_outstanding_row_key);
    construction
}

fn settlement_has_public_storage(
    members: impl IntoIterator<Item = Entity>,
    storage_locations: &Query<'_, '_, &'static StorageAccess>,
) -> bool {
    members.into_iter().any(|member| {
        storage_locations
            .get(member)
            .ok()
            .is_some_and(|access| access.is_public_fetchable())
    })
}

pub(super) fn reopen_job_if_reusable(lifecycle: &mut JobLifecycle, kind: JobKind) -> bool {
    if matches!(
        *lifecycle,
        JobLifecycle::Cancelled
            | JobLifecycle::Completed
            | JobLifecycle::Blocked
            | JobLifecycle::Suspended
    ) && let Ok(next) = lifecycle.transition(JobLifecycle::Open)
    {
        *lifecycle = next;
        debug!(target: "jobs", kind = ?kind, "job reopened");
        true
    } else {
        false
    }
}

fn block_job_if_reusable(lifecycle: &mut JobLifecycle, kind: JobKind) -> bool {
    let next = match *lifecycle {
        JobLifecycle::Open => lifecycle.transition(JobLifecycle::Blocked).ok(),
        JobLifecycle::Cancelled | JobLifecycle::Completed | JobLifecycle::Suspended => lifecycle
            .transition(JobLifecycle::Open)
            .ok()
            .and_then(|opened| opened.transition(JobLifecycle::Blocked).ok()),
        JobLifecycle::Blocked | JobLifecycle::Claimed => None,
    };

    if let Some(next) = next {
        *lifecycle = next;
        debug!(target: "jobs", kind = ?kind, "job blocked");
        true
    } else {
        false
    }
}

pub(super) fn normalize_released_claim_lifecycle(
    lifecycle: &mut JobLifecycle,
    claimed_by: Option<&ClaimedByWorker>,
) -> bool {
    if *lifecycle == JobLifecycle::Claimed
        && claimed_by.is_none()
        && let Ok(next) = lifecycle.transition(JobLifecycle::Suspended)
    {
        *lifecycle = next;
        true
    } else {
        false
    }
}

pub(super) fn sync_reusable_job_lifecycle_for_actionability(
    lifecycle: &mut JobLifecycle,
    kind: JobKind,
    actionability: JobActionability,
) -> Option<JobLifecycle> {
    match actionability {
        JobActionability::Actionable => {
            reopen_job_if_reusable(lifecycle, kind).then_some(JobLifecycle::Open)
        }
        JobActionability::Blocked(_) => {
            block_job_if_reusable(lifecycle, kind).then_some(JobLifecycle::Blocked)
        }
    }
}

pub(super) fn cancel_unless_claimed(
    commands: &mut Commands,
    entity: Entity,
    lifecycle: &mut JobLifecycle,
    claimed_by: Option<&ClaimedByWorker>,
) -> bool {
    if !should_preserve_claimed_job(*lifecycle, claimed_by) {
        cancel_job(commands, entity, lifecycle);
        false
    } else {
        if let Some(ClaimedByWorker(worker)) = claimed_by {
            trace!(target: "jobs", entity = ?entity, worker = ?worker, "job preserved: claimed by worker");
        }
        true
    }
}

fn count_citizens_by<'a, I, P>(iter: I, predicate: P) -> HashMap<Entity, u32>
where
    I: Iterator<Item = (Entity, &'a LifeState, &'a CitizenCapabilities)>,
    P: Fn(&LifeState, &CitizenCapabilities) -> bool,
{
    let mut counts = HashMap::new();
    for (settlement, life_state, capabilities) in iter {
        if predicate(life_state, capabilities) {
            *counts.entry(settlement).or_default() += 1;
        }
    }
    counts
}

pub fn count_living_workers<'a, I>(iter: I) -> HashMap<Entity, u32>
where
    I: Iterator<Item = (Entity, &'a LifeState, &'a CitizenCapabilities)>,
{
    count_citizens_by(iter, |life_state, capabilities| {
        *life_state == LifeState::Alive && capabilities.can_claim_jobs
    })
}

pub fn count_living_population<'a, I>(iter: I) -> HashMap<Entity, u32>
where
    I: Iterator<Item = (Entity, &'a LifeState, &'a CitizenCapabilities)>,
{
    count_citizens_by(iter, |life_state, _| *life_state == LifeState::Alive)
}

fn display_name(name: Option<&Name>, fallback: impl FnOnce() -> String) -> String {
    name.map_or_else(fallback, ToString::to_string)
}

pub(super) fn sync_job_blocker_component(
    entity_commands: &mut EntityCommands,
    blocker: Option<JobBlocker>,
) {
    sync_job_blocker_component_with_wakeups(
        entity_commands,
        blocker,
        blocker.map(JobBlockerWakeups::for_blocker),
    );
}

pub(super) fn sync_job_blocker_component_with_wakeups(
    entity_commands: &mut EntityCommands,
    blocker: Option<JobBlocker>,
    wakeups: Option<JobBlockerWakeups>,
) {
    match blocker {
        Some(blocker) => {
            entity_commands.insert((
                JobBlockedBy(blocker),
                wakeups.unwrap_or_else(|| JobBlockerWakeups::for_blocker(blocker)),
            ));
        }
        None => {
            entity_commands.remove::<(JobBlockedBy, JobBlockerWakeups)>();
        }
    }
}

fn dirty_family_for_job_kind(kind: JobKind) -> JobsPlanningDirtyFamily {
    match kind {
        JobKind::Harvest => JobsPlanningDirtyFamily::Harvest,
        JobKind::Hunt => JobsPlanningDirtyFamily::Hunt,
        JobKind::ForestryWork => JobsPlanningDirtyFamily::Forestry,
        JobKind::FieldWork => JobsPlanningDirtyFamily::FieldWork,
        JobKind::HaulToPublicStorage => JobsPlanningDirtyFamily::PublicStorageHaul,
        JobKind::HaulToConstruction => JobsPlanningDirtyFamily::ConstructionSupply,
        JobKind::ConstructionWork => JobsPlanningDirtyFamily::ConstructionWork,
        JobKind::HaulToWorkstationInput => JobsPlanningDirtyFamily::WorkstationInput,
        JobKind::RecipeExecution => JobsPlanningDirtyFamily::RecipeExecution,
        JobKind::HaulWorkstationOutputToStorage => JobsPlanningDirtyFamily::WorkstationOutput,
    }
}

pub(super) fn extend_dirty_families_for_woken_blocked_jobs(
    blocked_jobs: &BlockedPlannerManagedJobWakeupQuery<'_, '_>,
    dirty_jobs: &mut DirtySettlementJobFamilies,
    should_wake: impl Fn(&JobBlockerWakeups) -> bool,
) {
    for blocked_job in blocked_jobs.iter() {
        if !blocked_job.planner_managed || *blocked_job.lifecycle != JobLifecycle::Blocked {
            continue;
        }
        let Some(wakeups) = blocked_job.wakeups else {
            continue;
        };
        if !should_wake(wakeups) {
            continue;
        }

        dirty_jobs.extend(
            dirty_family_for_job_kind(*blocked_job.kind),
            [blocked_job.belongs_to.settlement()],
        );
    }
}

fn should_preserve_claimed_job(
    lifecycle: JobLifecycle,
    claimed_by: Option<&ClaimedByWorker>,
) -> bool {
    lifecycle == JobLifecycle::Claimed && claimed_by.is_some()
}

pub fn claim_job_with_worker(
    commands: &mut Commands,
    entity: Entity,
    lifecycle: &mut JobLifecycle,
    worker: Entity,
) -> bool {
    match lifecycle.transition(JobLifecycle::Claimed) {
        Ok(next) => {
            *lifecycle = next;
            commands
                .entity(entity)
                .insert((ClaimedByWorker(worker), next));
            true
        }
        Err(error) => {
            debug_assert!(
                false,
                "invalid claimed transition for {:?}: {}",
                entity, error
            );
            false
        }
    }
}

pub fn release_job_claim(
    commands: &mut Commands,
    entity: Entity,
    lifecycle: &mut JobLifecycle,
    target_lifecycle: JobLifecycle,
    blocker: Option<JobBlocker>,
) -> bool {
    if lifecycle.is_terminal() {
        commands
            .entity(entity)
            .remove::<(ClaimedByWorker, JobBlockedBy, JobBlockerWakeups)>();
        return true;
    }

    let next = match (*lifecycle, target_lifecycle) {
        (JobLifecycle::Claimed, JobLifecycle::Open) => Some(JobLifecycle::Open),
        (JobLifecycle::Suspended, JobLifecycle::Blocked) => Some(JobLifecycle::Blocked),
        _ => lifecycle.transition(target_lifecycle).ok(),
    };

    match next {
        Some(next) => {
            *lifecycle = next;
            let mut entity_commands = commands.entity(entity);
            entity_commands.insert(next).remove::<ClaimedByWorker>();
            if next == JobLifecycle::Blocked {
                sync_job_blocker_component(&mut entity_commands, blocker);
            } else {
                entity_commands.remove::<(JobBlockedBy, JobBlockerWakeups)>();
            }
            true
        }
        None => {
            debug_assert!(
                false,
                "invalid claim release transition for {:?}: Invalid job lifecycle transition from {:?} to {:?}",
                entity, *lifecycle, target_lifecycle
            );
            false
        }
    }
}

pub fn cancel_job(commands: &mut Commands, entity: Entity, lifecycle: &mut JobLifecycle) {
    let _ = release_job_claim(commands, entity, lifecycle, JobLifecycle::Cancelled, None);
}

fn site_name(
    name: Option<&Name>,
    entity: Entity,
    target: Option<&ConstructionTarget>,
    construction_catalog: &ConstructionCatalog,
) -> String {
    display_name(name, || {
        target.map_or_else(
            || format!("Construction Site {}", entity.index()),
            |target| {
                construction_catalog.definition(&target.0).map_or_else(
                    || format!("{} Site", target.0),
                    |def| format!("{} Site", def.label),
                )
            },
        )
    })
}

fn workstation_name(
    name: Option<&Name>,
    entity: Entity,
    kind: Option<&BuildingContentId>,
    construction_catalog: &ConstructionCatalog,
) -> String {
    display_name(name, || {
        kind.map_or_else(
            || format!("Workstation {}", entity.index()),
            |kind| {
                construction_catalog.definition(kind).map_or_else(
                    || kind.to_string(),
                    |definition| definition.label.to_string(),
                )
            },
        )
    })
}

#[allow(clippy::too_many_arguments)]
fn generic_source_name(
    name: Option<&Name>,
    entity: Entity,
    building_kind: Option<&BuildingContentId>,
    node_kind: Option<&ResourceNodeKind>,
    has_starter_stash: bool,
    access: Option<&StorageAccess>,
    node_catalog: &NodeCatalog,
    construction_catalog: &ConstructionCatalog,
) -> String {
    display_name(name, || {
        if has_starter_stash {
            return "Starter Stash".to_string();
        }
        if let Some(kind) = building_kind {
            return construction_catalog.definition(kind).map_or_else(
                || kind.to_string(),
                |definition| definition.label.to_string(),
            );
        }
        if let Some(kind) = node_kind {
            return node_catalog.display_label(*kind);
        }
        if access.is_some_and(|access| *access == StorageAccess::Public) {
            return "Public Storage".to_string();
        }
        format!("Inventory Source {}", entity.index())
    })
}

#[cfg(test)]
mod schedule_tests {
    use std::time::Duration;

    use super::*;
    use crate::gameplay::configure_gameplay_schedule;
    use crate::gameplay::economy::EconomyPlugin;
    use crate::gameplay::testing::harness::ScheduledAppBuilder;
    use crate::gameplay::testing::runtime::{run_fixed_steps, run_update_step};

    #[derive(Resource, Default, Debug, PartialEq, Eq)]
    struct JobsFixedTrace(Vec<&'static str>);

    #[test]
    fn jobs_plugin_limits_update_bridge_to_planning_snapshot_bootstrap() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<crate::gameplay::world::WildlifeSpeciesRegistry>();
        configure_gameplay_schedule(&mut app);
        app.add_plugins((EconomyPlugin, JobsPlugin))
            .init_resource::<JobsFixedTrace>()
            .add_systems(
                Update,
                record_planning_snapshot.in_set(JobsPhase::PlanningSnapshot),
            );

        run_update_step(&mut app);

        assert_eq!(
            app.world().resource::<JobsFixedTrace>().0,
            vec!["planning_snapshot"]
        );
    }

    #[test]
    fn jobs_claim_repair_preserves_dirty_flag_and_planning_refresh_order() {
        let mut app = ScheduledAppBuilder::new()
            .with_plugins((
                crate::gameplay::settlement::SettlementPlugin,
                EconomyPlugin,
                JobsPlugin,
            ))
            .build();
        app.init_resource::<JobsFixedTrace>()
            .add_systems(
                FixedUpdate,
                record_settlement_dirty_flag
                    .in_set(crate::gameplay::settlement::SettlementDirtyFlagSet::PlanningInputs),
            )
            .add_systems(
                FixedUpdate,
                record_jobs_planning_cache.in_set(JobsFixedSet::PlanningCacheRefresh),
            )
            .add_systems(
                FixedUpdate,
                record_jobs_claim_consistency_repair.in_set(JobsFixedSet::ClaimConsistencyRepair),
            )
            .add_systems(
                FixedUpdate,
                record_jobs_gathering_demand_dirtying.in_set(JobsFixedSet::GatheringDemandDirtying),
            )
            .add_systems(
                FixedUpdate,
                record_jobs_harvest_refresh.in_set(JobsFixedSet::HarvestRefresh),
            )
            .add_systems(
                FixedUpdate,
                record_jobs_hunt_refresh.in_set(JobsFixedSet::HuntRefresh),
            )
            .add_systems(
                FixedUpdate,
                record_jobs_transfer_planning_dirtying
                    .in_set(JobsFixedSet::TransferPlanningDirtying),
            )
            .add_systems(
                FixedUpdate,
                record_jobs_public_storage_haul_refresh
                    .in_set(JobsFixedSet::PublicStorageHaulRefresh),
            )
            .add_systems(
                FixedUpdate,
                record_jobs_construction_supply_refresh
                    .in_set(JobsFixedSet::ConstructionSupplyRefresh),
            )
            .add_systems(
                FixedUpdate,
                record_jobs_workstation_input_refresh.in_set(JobsFixedSet::WorkstationInputRefresh),
            )
            .add_systems(
                FixedUpdate,
                record_jobs_construction_work_refresh.in_set(JobsFixedSet::ConstructionWorkRefresh),
            )
            .add_systems(
                FixedUpdate,
                record_jobs_recipe_execution_refresh.in_set(JobsFixedSet::RecipeExecutionRefresh),
            )
            .add_systems(
                FixedUpdate,
                record_jobs_workstation_output_refresh
                    .in_set(JobsFixedSet::WorkstationOutputRefresh),
            )
            .add_systems(
                FixedUpdate,
                record_jobs_claim_consistency_repair_followup
                    .in_set(JobsFixedSet::ClaimConsistencyRepairFollowup),
            );

        run_update_step(&mut app);
        run_fixed_steps(&mut app, 1, Duration::from_secs(1));

        assert_eq!(
            app.world().resource::<JobsFixedTrace>().0,
            vec![
                "settlement_dirty_flag",
                "jobs_claim_consistency_repair",
                "jobs_planning_cache",
                "jobs_gathering_demand_dirtying",
                "jobs_harvest_refresh",
                "jobs_hunt_refresh",
                "jobs_transfer_planning_dirtying",
                "jobs_public_storage_haul_refresh",
                "jobs_construction_supply_refresh",
                "jobs_workstation_input_refresh",
                "jobs_construction_work_refresh",
                "jobs_recipe_execution_refresh",
                "jobs_workstation_output_refresh",
                "jobs_claim_consistency_repair_followup",
            ]
        );
    }

    fn record_planning_snapshot(mut trace: ResMut<JobsFixedTrace>) {
        trace.0.push("planning_snapshot");
    }

    fn record_settlement_dirty_flag(mut trace: ResMut<JobsFixedTrace>) {
        trace.0.push("settlement_dirty_flag");
    }

    fn record_jobs_planning_cache(mut trace: ResMut<JobsFixedTrace>) {
        trace.0.push("jobs_planning_cache");
    }

    fn record_jobs_gathering_demand_dirtying(mut trace: ResMut<JobsFixedTrace>) {
        trace.0.push("jobs_gathering_demand_dirtying");
    }

    fn record_jobs_claim_consistency_repair(mut trace: ResMut<JobsFixedTrace>) {
        trace.0.push("jobs_claim_consistency_repair");
    }

    fn record_jobs_claim_consistency_repair_followup(mut trace: ResMut<JobsFixedTrace>) {
        trace.0.push("jobs_claim_consistency_repair_followup");
    }

    fn record_jobs_harvest_refresh(mut trace: ResMut<JobsFixedTrace>) {
        trace.0.push("jobs_harvest_refresh");
    }

    fn record_jobs_hunt_refresh(mut trace: ResMut<JobsFixedTrace>) {
        trace.0.push("jobs_hunt_refresh");
    }

    fn record_jobs_transfer_planning_dirtying(mut trace: ResMut<JobsFixedTrace>) {
        trace.0.push("jobs_transfer_planning_dirtying");
    }

    fn record_jobs_public_storage_haul_refresh(mut trace: ResMut<JobsFixedTrace>) {
        trace.0.push("jobs_public_storage_haul_refresh");
    }

    fn record_jobs_construction_supply_refresh(mut trace: ResMut<JobsFixedTrace>) {
        trace.0.push("jobs_construction_supply_refresh");
    }

    fn record_jobs_workstation_input_refresh(mut trace: ResMut<JobsFixedTrace>) {
        trace.0.push("jobs_workstation_input_refresh");
    }

    fn record_jobs_construction_work_refresh(mut trace: ResMut<JobsFixedTrace>) {
        trace.0.push("jobs_construction_work_refresh");
    }

    fn record_jobs_recipe_execution_refresh(mut trace: ResMut<JobsFixedTrace>) {
        trace.0.push("jobs_recipe_execution_refresh");
    }

    fn record_jobs_workstation_output_refresh(mut trace: ResMut<JobsFixedTrace>) {
        trace.0.push("jobs_workstation_output_refresh");
    }
}

#[cfg(test)]
mod tests;
