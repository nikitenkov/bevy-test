// Intentionally import the shared AI feature vocabulary from the private prelude.
use super::prelude::*;
use super::queries::{
    FieldQueries, InventoryQueries, JobBehaviorQueries, ReservationQueries,
    job_behavior_key_or_kind_compat,
};
use crate::gameplay::crafting::RecipeCatalog;
use crate::gameplay::testing::performance::AppPerformanceCollector;
use crate::gameplay::world::HarvestFacetOf;
use crate::prelude::{FieldWorkStep, GameTimeConfig, JobBehaviorKey, JobBlockedBy, JobBlocker};

mod bootstrap_stage;
mod citizen_context;
mod citizen_decision;
mod claimed_job_stage;
mod cleanup_stage;
mod dirty_inputs_stage;
mod need_stage;
mod open_job_stage;
mod open_jobs;
mod recovery_stage;

pub use bootstrap_stage::begin_citizen_intention_pipeline;
pub use claimed_job_stage::evaluate_citizen_claimed_job_intentions;
pub use cleanup_stage::clear_pending_job_claims;
pub use dirty_inputs_stage::refresh_dirty_citizen_decision_inputs;
pub use need_stage::evaluate_citizen_need_intentions;
pub use open_job_stage::evaluate_citizen_open_job_intentions;
#[cfg(test)]
pub use open_job_stage::{
    OpenJobIdleFallbackDiagnostics, SettlementOpenJobStageDiagnostics,
    collect_open_job_stage_diagnostics,
};
pub use recovery_stage::evaluate_citizen_recovery_intentions;

pub use self::citizen_context::{CitizenCtx, build_citizen_ctx};
pub use self::citizen_decision::{
    CitizenDecisionDirtyState, RecoveryIntentionContext, citizen_requires_decision,
    find_claimed_job, find_claimed_recovery_job, handle_critical_need_intention,
    handle_existing_claimed_job, handle_pre_critical_rest_intention,
    handle_public_storage_recovery_intention, handle_scheduled_sleep_intention,
};

#[allow(unused_imports)]
pub use open_jobs::{
    DirtyOpenJobCandidateSettlements, FieldWorkSessionAvailabilityCtx, FieldWorkSessionCandidate,
    FieldWorkSessionCandidateRejectionKind, FieldWorkSessionCollectionCtx,
    FieldWorkSessionCollectionReport, FieldWorkSessionSeed, SettlementOpenJobCandidateIndex,
    refresh_open_job_candidate_index, trace_field_work_session_collection_report,
};

pub fn update_fauna_intentions(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    need_control_policies: Res<NeedControlPolicies>,
    mut commands: Commands,
    reservations: Query<(&Reservation, &ReservationState), With<ResourceReservation>>,
    fauna: Query<
        (
            Entity,
            &AiProfileIdentity,
            &Needs,
            &LifeState,
            &CurrentIntention,
            Has<CurrentActivityPlan>,
            Option<&TargetedByReservations>,
            Option<&FaunaDangerMemory>,
        ),
        With<FaunaAgent>,
    >,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ai_perf_scope(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "update_fauna_intentions",
    );
    let mut fauna_total = 0;
    let mut intention_changes_total = 0;

    for (
        fauna,
        ai_profile_identity,
        needs,
        life_state,
        current_intention,
        has_current_plan,
        targeted_by,
        danger_memory,
    ) in &fauna
    {
        fauna_total += 1;
        let need_control_policy = need_control_policies.get(ai_profile_identity.need_profile());
        let desired_intention = if *life_state != LifeState::Alive {
            CurrentIntention::Idle
        } else if super::reserved_as_hunt_target(targeted_by, &reservations) {
            // Freeze claimed prey so the simplified hunt loop does not thrash against
            // wildlife roam or thirst plans while a hunter is already committed.
            CurrentIntention::Idle
        } else if danger_memory.is_some() {
            CurrentIntention::AvoidDanger
        } else if let Some(critical_need) = need_control_policy.select_critical_need(needs) {
            CurrentIntention::SatisfyNeed(critical_need)
        } else if *current_intention == CurrentIntention::SatisfyNeed(need_ids::REST)
            && has_current_plan
        {
            CurrentIntention::SatisfyNeed(need_ids::REST)
        } else {
            CurrentIntention::Roam
        };

        if *current_intention == desired_intention {
            continue;
        }

        // Inserting the new intention fires `on_replace_current_intention`, which
        // automatically removes CurrentActivityPlan, MoveToTarget, NavigationRoute.
        commands.entity(fauna).insert(desired_intention);
        intention_changes_total += 1;
    }

    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "fauna_total",
        fauna_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "fauna_intention_changes_total",
        intention_changes_total,
    );
}

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum CitizenDecisionStage {
    #[default]
    Recovery,
    NeedDecision,
    ClaimedJobDecision,
    OpenJob,
    Finalized,
}

#[derive(Resource, Default)]
pub struct OrderedCitizenIntentionBatch {
    citizens: Vec<Entity>,
}

impl OrderedCitizenIntentionBatch {
    fn clear(&mut self) {
        self.citizens.clear();
    }

    fn rebuild<I>(&mut self, citizens: I)
    where
        I: IntoIterator<Item = Entity>,
    {
        self.clear();
        self.citizens.extend(citizens);
        self.citizens.sort_by_key(|entity| entity.index());
    }

    fn len(&self) -> usize {
        self.citizens.len()
    }

    fn iter(&self) -> impl Iterator<Item = Entity> + '_ {
        self.citizens.iter().copied()
    }

    fn queued_for_stage<'a, F>(
        &'a self,
        stages: &'a Query<&CitizenDecisionStage, F>,
        stage: CitizenDecisionStage,
    ) -> impl Iterator<Item = Entity> + 'a
    where
        F: bevy::ecs::query::QueryFilter,
    {
        self.iter()
            .filter(move |citizen| stages.get(*citizen).is_ok_and(|current| *current == stage))
    }

    #[cfg(test)]
    pub fn set_for_test<I>(&mut self, citizens: I)
    where
        I: IntoIterator<Item = Entity>,
    {
        self.clear();
        self.citizens.extend(citizens);
    }
}

#[derive(Resource, Default)]
pub struct DirtyCitizenDecisionInputs {
    citizens: BTreeSet<Entity>,
}

impl DirtyCitizenDecisionInputs {
    fn replace(&mut self, citizens: BTreeSet<Entity>) {
        self.citizens = citizens;
    }

    fn contains(&self, citizen: Entity) -> bool {
        self.citizens.contains(&citizen)
    }

    fn len(&self) -> usize {
        self.citizens.len()
    }
}

// Type aliases for cleaner queries
type CitizenDecisionComponents = (
    Entity,
    &'static AiProfileIdentity,
    &'static BelongsToSettlement,
    &'static CitizenCapabilities,
    &'static Needs,
    &'static LifeState,
    Has<NeedsPublicStorageHauling>,
    Has<SuppressPublicStorageHaulJobs>,
    Option<&'static Inventory>,
    Option<&'static GridPosition>,
    Option<&'static PhysicalPosition>,
    Option<&'static ClaimedSettlementJobs>,
    Has<CurrentActivityPlan>,
    &'static CurrentIntention,
);

#[derive(QueryData)]
pub struct JobDecisionComponents {
    entity: Entity,
    belongs_to: &'static BelongsToSettlement,
    kind: &'static JobKind,
    behavior_key: Option<&'static JobBehaviorKey>,
    lifecycle: &'static JobLifecycle,
    source: &'static JobSource,
    destination: &'static JobDestination,
    priority_inputs: &'static JobPriorityInputs,
    resource_amount: Option<&'static JobResourceAmount>,
    field_work_step: Option<&'static FieldWorkStep>,
    field_work_cell: Option<&'static FieldWorkCell>,
    recipe: Option<&'static JobRecipe>,
    execution_context: Option<&'static JobRecipeExecutionContext>,
    assigned_worker: Option<&'static JobAssignedWorker>,
    blocked_by: Option<&'static JobBlockedBy>,
    claimed_by: Option<&'static ClaimedByWorker>,
}

type JobContinuationComponents = (
    &'static JobKind,
    Option<&'static JobBehaviorKey>,
    &'static JobSource,
    Option<&'static FieldWorkStep>,
    Option<&'static FieldWorkCell>,
);

type JobClaimStateComponents = (
    Option<&'static JobKind>,
    Option<&'static JobLifecycle>,
    Option<&'static JobSource>,
    Option<&'static ClaimedByWorker>,
);

pub type JobDecisionQuery<'w, 's> = Query<'w, 's, JobDecisionComponents, With<SettlementJob>>;
pub type JobContinuationQuery<'w, 's> =
    Query<'w, 's, JobContinuationComponents, With<SettlementJob>>;
pub type JobClaimStateQuery<'w, 's> = Query<'w, 's, JobClaimStateComponents, With<SettlementJob>>;

#[derive(SystemParam)]
pub struct CitizenIntentionQueries<'w, 's> {
    need_control_policies: Res<'w, NeedControlPolicies>,
    need_catalog: Res<'w, NeedCatalog>,
    rest_rhythm_policy: Res<'w, DailyRestRhythmPolicy>,
    recipe_catalog: Option<Res<'w, RecipeCatalog>>,
    exploration: Option<Res<'w, crate::gameplay::world::WorldExplorationState>>,
    game_time: Res<'w, GameTime>,
    game_time_config: Res<'w, GameTimeConfig>,
    work_session_cap_policy: Res<'w, WorkSessionCapPolicy>,
    perf_collector: Option<Res<'w, AppPerformanceCollector>>,
    behavior_queries: JobBehaviorQueries<'w, 's>,
    job_claims: JobClaimStateQuery<'w, 's>,
    jobs: JobDecisionQuery<'w, 's>,
    job_continuations: JobContinuationQuery<'w, 's>,
    field_queries: FieldQueries<'w, 's>,
    inventory_queries: InventoryQueries<'w, 's>,
    reservations: ReservationQueries<'w, 's>,
    positions: Query<'w, 's, &'static GridPosition>,
    harvest_facet_owners: Query<'w, 's, &'static HarvestFacetOf>,
}

#[derive(SystemParam)]
pub struct OpenJobDecisionStage<'w, 's> {
    ordered_batch: Res<'w, OrderedCitizenIntentionBatch>,
    open_job_index: Res<'w, SettlementOpenJobCandidateIndex>,
    stages: Query<'w, 's, &'static CitizenDecisionStage, With<Citizen>>,
}

#[derive(SystemParam)]
pub struct DirtyCitizenDecisionInputQueries<'w, 's> {
    changed_core_inputs: Query<
        'w,
        's,
        Entity,
        (
            With<Citizen>,
            Or<(
                Added<Citizen>,
                Changed<CurrentIntention>,
                Changed<AiProfileIdentity>,
                Changed<BelongsToSettlement>,
                Changed<CitizenCapabilities>,
                Changed<Needs>,
                Changed<LifeState>,
                Changed<Inventory>,
                Changed<GridPosition>,
                Changed<PhysicalPosition>,
                Changed<InsideBuilding>,
            )>,
        ),
    >,
    changed_job_flags: Query<
        'w,
        's,
        Entity,
        (
            With<Citizen>,
            Or<(
                Added<NeedsPublicStorageHauling>,
                Changed<NeedsPublicStorageHauling>,
                Added<SuppressPublicStorageHaulJobs>,
                Changed<SuppressPublicStorageHaulJobs>,
                Added<ClaimedSettlementJobs>,
                Changed<ClaimedSettlementJobs>,
            )>,
        ),
    >,
    removed_claimed_jobs: RemovedComponents<'w, 's, ClaimedSettlementJobs>,
    removed_recovery_jobs: RemovedComponents<'w, 's, NeedsPublicStorageHauling>,
    removed_suppressed_jobs: RemovedComponents<'w, 's, SuppressPublicStorageHaulJobs>,
}

struct JobCtx {
    job: Entity,
    settlement: Entity,
    kind: JobKind,
    behavior_key: JobBehaviorKey,
    lifecycle: JobLifecycle,
    source: JobSource,
    _destination: JobDestination,
    _priority_inputs: JobPriorityInputs,
    resource_amount: Option<JobResourceAmount>,
    field_work_step: Option<FieldWorkStep>,
    field_work_cell: Option<FieldWorkCell>,
    recipe: Option<crafting::RecipeId>,
    execution_context: crafting::RecipeExecutionContext,
    assigned_worker: Option<Entity>,
    blocked_by: Option<JobBlocker>,
    claimed_by: Option<Entity>,
}

impl JobCtx {
    fn from_row(row: JobDecisionComponentsItem<'_, '_>) -> Self {
        let behavior_key = job_behavior_key_or_kind_compat(*row.kind, row.behavior_key);

        Self {
            job: row.entity,
            settlement: row.belongs_to.settlement(),
            kind: *row.kind,
            behavior_key,
            lifecycle: *row.lifecycle,
            source: *row.source,
            _destination: *row.destination,
            _priority_inputs: *row.priority_inputs,
            resource_amount: row.resource_amount.copied(),
            field_work_step: row.field_work_step.copied(),
            field_work_cell: row.field_work_cell.copied(),
            recipe: row.recipe.map(|r| r.0),
            execution_context: row
                .execution_context
                .map_or(crafting::RecipeExecutionContext::Workstation, |c| c.0),
            assigned_worker: row.assigned_worker.map(|a| a.worker()),
            blocked_by: row.blocked_by.map(|blocked_by| blocked_by.0),
            claimed_by: row.claimed_by.map(|c| c.worker()),
        }
    }

    fn is_open_unclaimed(&self) -> bool {
        self.lifecycle == JobLifecycle::Open && self.claimed_by.is_none()
    }

    fn is_recovery_job_for(&self, citizen: Entity) -> bool {
        self.kind == JobKind::HaulToPublicStorage
            && self.source.0 == jobs::JobEndpoint::Entity(citizen)
    }

    fn is_available_to(&self, citizen: Entity) -> bool {
        self.assigned_worker.is_none_or(|worker| worker == citizen)
    }
}

fn finalize_citizen_decision(commands: &mut Commands, citizen: Entity) {
    commands
        .entity(citizen)
        .insert(CitizenDecisionStage::Finalized);
}

fn advance_citizen_decision(
    commands: &mut Commands,
    citizen: Entity,
    next_stage: CitizenDecisionStage,
) {
    commands.entity(citizen).insert(next_stage);
}

#[cfg(test)]
mod tests;
