use super::super::*;
use super::spatial::SpatialQueries;
use crate::gameplay::ai::planning::DeferredActivityPlan;
use crate::gameplay::testing::performance::increment_perf_counter;

#[derive(SystemParam)]
pub struct JobQueries<'w, 's> {
    pub job_entities: Query<'w, 's, Entity, With<settlement::SettlementJob>>,
    pub jobs: Query<
        'w,
        's,
        (
            &'static settlement::BelongsToSettlement,
            &'static jobs::JobKind,
            Option<&'static jobs::JobBehaviorKey>,
            &'static jobs::JobSource,
            &'static jobs::JobDestination,
            Option<&'static jobs::JobResourceAmount>,
            Option<&'static jobs::JobWorkAmount>,
            Option<&'static jobs::JobRecipe>,
            Option<&'static jobs::JobRecipeExecutionContext>,
            Option<&'static jobs::JobRecipeExecutionPhase>,
            Option<&'static jobs::JobSlotIndex>,
            Option<&'static jobs::FieldWorkStep>,
            Option<&'static jobs::FieldWorkCell>,
            Option<&'static jobs::ClaimedByWorker>,
            Option<&'static jobs::JobLifecycle>,
        ),
    >,
    pub harvest_delivery_sinks: Query<'w, 's, &'static jobs::JobHarvestDeliverySink>,
    pub settlements: Query<'w, 's, &'static settlement::BelongsToSettlement>,
    pub households: Query<'w, 's, &'static crate::gameplay::settlement::BelongsToHousehold>,
    pub household_residences:
        Query<'w, 's, &'static crate::gameplay::settlement::HouseholdResidence>,
}

impl<'w, 's> JobQueries<'w, 's> {
    pub fn settlement(&self, entity: Entity) -> Option<Entity> {
        self.settlements
            .get(entity)
            .ok()
            .map(|belongs_to| belongs_to.settlement())
    }

    pub fn load_job_plan_context(
        &self,
        spatial: &SpatialQueries,
        citizen: Entity,
        job: Entity,
    ) -> Result<JobPlanContext, ActivityFailureReason> {
        increment_perf_counter(AI_PLANNING_METRIC_GROUP, "job_plan_context_loads_total");
        let Ok((
            belongs_to,
            kind,
            behavior_key,
            source,
            destination,
            resource_amount,
            work_amount,
            recipe,
            recipe_execution_context,
            recipe_execution_phase,
            slot_index,
            field_work_step,
            field_work_cell,
            claimed_by,
            lifecycle,
        )) = self.jobs.get(job)
        else {
            return Err(ActivityFailureReason::InvalidJob);
        };
        let Some(claimed_by) = claimed_by else {
            return Err(ActivityFailureReason::InvalidJob);
        };
        if claimed_by.worker() != citizen {
            return Err(ActivityFailureReason::InvalidJob);
        }
        if lifecycle.is_none_or(|lifecycle| *lifecycle != jobs::JobLifecycle::Claimed) {
            return Err(ActivityFailureReason::InvalidJob);
        }

        let behavior_key = job_behavior_key_or_kind_compat(*kind, behavior_key);

        Ok(JobPlanContext {
            job,
            citizen,
            settlement: belongs_to.settlement(),
            kind: *kind,
            behavior_key,
            source: *source,
            destination: *destination,
            resource_amount: resource_amount.copied(),
            work_amount: work_amount.copied(),
            recipe: recipe.copied(),
            recipe_execution_context: recipe_execution_context.copied(),
            recipe_execution_phase: recipe_execution_phase.copied(),
            harvest_delivery_sink: self.harvest_delivery_sinks.get(job).ok().copied(),
            slot_index: slot_index.copied(),
            field_work_step: field_work_step.copied(),
            field_work_cell: field_work_cell.copied(),
            worker_position: spatial.grid_position(citizen),
        })
    }

    pub fn is_failed_public_storage_recovery_job(&self, citizen: Entity, job: Entity) -> bool {
        self.jobs
            .get(job)
            .ok()
            .is_some_and(|(_, kind, _, source, ..)| {
                *kind == jobs::JobKind::HaulToPublicStorage
                    && source.0 == jobs::JobEndpoint::Entity(citizen)
            })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn collect_workstation_recipe_session_companions(
        &self,
        citizen: Entity,
        settlement: Entity,
        workstation: Entity,
        phase: jobs::RecipeExecutionPhase,
        seed_job: Entity,
        seed_work_amount: jobs::JobWorkAmount,
        pending_claims: Option<&PendingJobClaims>,
        work_session_cap_policy: WorkSessionCapPolicy,
        game_time_config: GameTimeConfig,
    ) -> Vec<WorkstationRecipeSessionCandidate> {
        let mut cost = WorkSessionCost {
            jobs: 1,
            planned_duration: seed_work_amount.as_game_duration(&game_time_config),
            ..WorkSessionCost::default()
        };
        let mut companions = self
            .job_entities
            .iter()
            .filter_map(|job| {
                let Ok((
                    belongs_to,
                    kind,
                    _behavior_key,
                    source,
                    _destination,
                    _resource_amount,
                    work_amount,
                    recipe,
                    _recipe_execution_context,
                    recipe_execution_phase,
                    slot_index,
                    _field_work_step,
                    _field_work_cell,
                    claimed_by,
                    lifecycle,
                )) = self.jobs.get(job)
                else {
                    return None;
                };
                if belongs_to.settlement() != settlement
                    || *kind != jobs::JobKind::RecipeExecution
                    || source.0 != jobs::JobEndpoint::Entity(workstation)
                {
                    return None;
                }
                let recipe_execution_phase = recipe_execution_phase?;
                if recipe_execution_phase.0 != phase {
                    return None;
                }
                let slot_index = slot_index?;
                let work_amount = work_amount?;
                let recipe = recipe?;
                let lifecycle = lifecycle.copied()?;
                let claimed_by = claimed_by.map(|claimed_by| claimed_by.worker());
                match (lifecycle, claimed_by) {
                    (jobs::JobLifecycle::Open, None) => {}
                    (jobs::JobLifecycle::Claimed, Some(worker)) if worker == citizen => {}
                    _ => return None,
                }
                if job == seed_job
                    || pending_claims.is_some_and(|pending_claims| {
                        pending_claims.is_reserved_by_other(citizen, job)
                    })
                {
                    return None;
                }
                Some(WorkstationRecipeSessionCandidate {
                    job,
                    slot: *slot_index,
                    recipe: *recipe,
                    work_amount: *work_amount,
                })
            })
            .collect::<Vec<_>>();
        companions.sort_by_key(|candidate| (candidate.slot.0, candidate.job.index()));

        let mut collected = Vec::new();
        for companion in companions {
            let addition = WorkSessionCost {
                jobs: 1,
                planned_duration: companion.work_amount.as_game_duration(&game_time_config),
                ..WorkSessionCost::default()
            };
            let Ok(next_cost) = work_session_cap_policy.extend(cost, addition) else {
                break;
            };
            cost = next_cost;
            collected.push(companion);
        }
        collected
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkstationRecipeSessionCandidate {
    pub job: Entity,
    pub slot: jobs::JobSlotIndex,
    pub recipe: jobs::JobRecipe,
    pub work_amount: jobs::JobWorkAmount,
}

#[derive(Debug, Clone, Copy)]
pub struct ActivityPlanningIntention {
    intention: CurrentIntention,
    job_context: Option<JobPlanContext>,
}

impl ActivityPlanningIntention {
    pub const fn new(intention: CurrentIntention) -> Self {
        Self {
            intention,
            job_context: None,
        }
    }

    pub const fn from_job_context(job_context: JobPlanContext) -> Self {
        Self {
            intention: CurrentIntention::ExecuteSettlementJob(job_context.job),
            job_context: Some(job_context),
        }
    }

    pub const fn current(self) -> CurrentIntention {
        self.intention
    }

    pub fn execute_settlement_job(self) -> Result<JobPlanContext, ActivityFailureReason> {
        debug_assert!(
            !matches!(self.intention, CurrentIntention::ExecuteSettlementJob(_))
                || self.job_context.is_some(),
            "job planner dispatch must preload JobPlanContext for ExecuteSettlementJob",
        );
        match (self.intention, self.job_context) {
            (CurrentIntention::ExecuteSettlementJob(job), Some(context)) if context.job == job => {
                Ok(context)
            }
            _ => Err(ActivityFailureReason::InvalidJob),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct JobPlanContext {
    pub job: Entity,
    pub citizen: Entity,
    pub settlement: Entity,
    pub kind: jobs::JobKind,
    pub behavior_key: jobs::JobBehaviorKey,
    pub source: jobs::JobSource,
    pub destination: jobs::JobDestination,
    pub resource_amount: Option<jobs::JobResourceAmount>,
    pub work_amount: Option<jobs::JobWorkAmount>,
    pub recipe: Option<jobs::JobRecipe>,
    pub recipe_execution_context: Option<jobs::JobRecipeExecutionContext>,
    pub recipe_execution_phase: Option<jobs::JobRecipeExecutionPhase>,
    pub harvest_delivery_sink: Option<jobs::JobHarvestDeliverySink>,
    pub slot_index: Option<jobs::JobSlotIndex>,
    pub field_work_step: Option<jobs::FieldWorkStep>,
    pub field_work_cell: Option<jobs::FieldWorkCell>,
    pub worker_position: Option<world::GridPosition>,
}

impl JobPlanContext {
    pub const fn owner(self) -> ActivityPlanOwner {
        ActivityPlanOwner::Job(self.job)
    }

    pub fn resource_amount(self) -> Result<jobs::JobResourceAmount, ActivityFailureReason> {
        self.resource_amount
            .ok_or(ActivityFailureReason::InvalidJob)
    }

    pub fn work_amount(self) -> Result<jobs::JobWorkAmount, ActivityFailureReason> {
        self.work_amount.ok_or(ActivityFailureReason::InvalidJob)
    }

    pub fn recipe(self) -> Result<jobs::JobRecipe, ActivityFailureReason> {
        self.recipe.ok_or(ActivityFailureReason::InvalidJob)
    }

    pub fn recipe_execution_context(self) -> crafting::RecipeExecutionContext {
        self.recipe_execution_context.map_or(
            crafting::RecipeExecutionContext::Workstation,
            |execution_context| execution_context.0,
        )
    }

    pub fn recipe_execution_phase(self) -> jobs::RecipeExecutionPhase {
        self.recipe_execution_phase
            .map_or(jobs::RecipeExecutionPhase::Attended, |phase| phase.0)
    }

    pub fn slot_index(self) -> Result<jobs::JobSlotIndex, ActivityFailureReason> {
        self.slot_index.ok_or(ActivityFailureReason::InvalidJob)
    }

    pub fn field_work_step(self) -> Result<jobs::FieldWorkStep, ActivityFailureReason> {
        self.field_work_step
            .ok_or(ActivityFailureReason::InvalidJob)
    }

    pub fn field_work_cell(self) -> Result<world::GridPosition, ActivityFailureReason> {
        self.field_work_cell
            .map(jobs::FieldWorkCell::grid_position)
            .ok_or(ActivityFailureReason::InvalidJob)
    }
}

/// Describes continuation and session metadata for an opted-in job behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobBehaviorContinuationSpec {
    pub affinity: Option<JobContinuationAffinity>,
    pub session_compatibility: Option<JobWorkSessionCompatibility>,
}

impl JobBehaviorContinuationSpec {
    pub const fn field_work() -> Self {
        Self {
            affinity: Some(JobContinuationAffinity::FieldWork),
            session_compatibility: Some(JobWorkSessionCompatibility::FieldWork),
        }
    }

    pub const fn with_disabled_session(policy_name: &'static str, reason: &'static str) -> Self {
        Self {
            affinity: None,
            session_compatibility: Some(JobWorkSessionCompatibility::Disabled(
                JobDisabledWorkSessionCompatibility {
                    policy_name,
                    reason,
                },
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobContinuationAffinity {
    FieldWork,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobWorkSessionCompatibility {
    FieldWork,
    Disabled(JobDisabledWorkSessionCompatibility),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobDisabledWorkSessionCompatibility {
    pub policy_name: &'static str,
    pub reason: &'static str,
}

/// Describes the behavior and requirements for a job behavior key.
///
/// This is the single authoritative source for job behavior, used by both
/// capability checking and planner dispatch.
#[derive(Debug, Clone, Copy)]
pub struct JobBehaviorSpec {
    /// The capability gate for this job behavior.
    pub required_capability: fn(settlement::CitizenCapabilities) -> bool,
    /// The planner that builds activity plans for this job behavior.
    pub planner: &'static dyn ActivityPlanner,
    /// Maps planner failures to persisted job blockers for this behavior.
    pub failure_blocker: fn(
        &super::PlanningParams,
        JobPlanContext,
        ActivityFailureReason,
    ) -> Option<jobs::JobBlocker>,
    /// Optional continuation and bounded-session metadata for open-job search.
    pub continuation: Option<JobBehaviorContinuationSpec>,
}

/// Registry of behavior specifications keyed by authored job behavior identity.
///
/// This resource is populated during startup by individual AI modules
/// and consumed by [`job_behavior`] and [`JobBehaviorQueries`]. The `JobKind`
/// maps are compatibility shims for the vanilla enum while producer and planner
/// paths migrate to [`jobs::JobBehaviorKey`].
#[derive(Resource, Default)]
pub struct JobBehaviorRegistry {
    pub behaviors: HashMap<jobs::JobKind, JobBehaviorSpec>,
    pub behavior_keys: HashMap<jobs::JobBehaviorKey, JobBehaviorSpec>,
    pub kind_behavior_keys: HashMap<jobs::JobKind, jobs::JobBehaviorKey>,
}

impl JobBehaviorRegistry {
    pub fn register_kind_behavior(
        &mut self,
        kind: jobs::JobKind,
        behavior_key: jobs::JobBehaviorKey,
        spec: JobBehaviorSpec,
    ) {
        self.behaviors.insert(kind, spec);
        self.behavior_keys.insert(behavior_key, spec);
        self.kind_behavior_keys.insert(kind, behavior_key);
    }

    pub fn register_key_behavior(
        &mut self,
        behavior_key: jobs::JobBehaviorKey,
        spec: JobBehaviorSpec,
    ) {
        self.behavior_keys.insert(behavior_key, spec);
    }

    pub fn key_for_kind(&self, kind: jobs::JobKind) -> jobs::JobBehaviorKey {
        self.kind_behavior_keys
            .get(&kind)
            .copied()
            .unwrap_or_else(|| kind.behavior_key())
    }

    pub fn behavior_for_key(&self, behavior_key: jobs::JobBehaviorKey) -> Option<JobBehaviorSpec> {
        self.behavior_keys.get(&behavior_key).copied()
    }

    pub fn behavior_for_kind(&self, kind: jobs::JobKind) -> Option<JobBehaviorSpec> {
        let behavior_key = self.key_for_kind(kind);
        self.behavior_for_key(behavior_key)
            .or_else(|| self.behaviors.get(&kind).copied())
    }
}

/// Describes the planner responsible for a citizen need.
#[derive(Debug, Clone, Copy)]
pub struct NeedBehaviorSpec {
    pub planner: &'static dyn ActivityPlanner,
}

/// Registry of citizen need behavior specifications.
#[derive(Resource, Default)]
pub struct CitizenNeedBehaviorRegistry {
    pub behaviors: HashMap<NeedId, NeedBehaviorSpec>,
}

/// Registry of fauna need behavior specifications.
#[derive(Resource, Default)]
pub struct FaunaNeedBehaviorRegistry {
    pub behaviors: HashMap<NeedId, NeedBehaviorSpec>,
}

/// A [`SystemParam`] for querying job behavior metadata.
#[derive(SystemParam)]
pub struct JobBehaviorQueries<'w, 's> {
    registry: Res<'w, JobBehaviorRegistry>,
    _marker: std::marker::PhantomData<&'s ()>,
}

/// A [`SystemParam`] for querying citizen need behavior metadata.
#[derive(SystemParam)]
pub struct CitizenNeedBehaviorQueries<'w, 's> {
    registry: Res<'w, CitizenNeedBehaviorRegistry>,
    _marker: std::marker::PhantomData<&'s ()>,
}

/// A [`SystemParam`] for querying fauna need behavior metadata.
#[derive(SystemParam)]
pub struct FaunaNeedBehaviorQueries<'w, 's> {
    registry: Res<'w, FaunaNeedBehaviorRegistry>,
    _marker: std::marker::PhantomData<&'s ()>,
}

#[macro_export]
macro_rules! register_job_behavior {
    ($app:expr, $kind:expr, $planner_name:literal, $plan:expr, $cap:expr) => {{
        static PLANNER: $crate::gameplay::ai::queries::SettlementJobPlanner =
            $crate::gameplay::ai::queries::SettlementJobPlanner::new($planner_name, $plan);
        $app.register_job_behavior(
            $kind,
            $crate::gameplay::ai::queries::JobBehaviorSpec {
                required_capability: $cap,
                planner: &PLANNER,
                failure_blocker: $crate::gameplay::ai::queries::generic_job_failure_blocker,
                continuation: None,
            },
        );
    }};
    ($app:expr, $kind:expr, $planner_name:literal, $plan:expr, $cap:expr, $failure_blocker:expr) => {{
        static PLANNER: $crate::gameplay::ai::queries::SettlementJobPlanner =
            $crate::gameplay::ai::queries::SettlementJobPlanner::new($planner_name, $plan);
        $app.register_job_behavior(
            $kind,
            $crate::gameplay::ai::queries::JobBehaviorSpec {
                required_capability: $cap,
                planner: &PLANNER,
                failure_blocker: $failure_blocker,
                continuation: None,
            },
        );
    }};
    ($app:expr, $kind:expr, $planner:ident, $cap:expr) => {{
        static PLANNER: $planner = $planner;
        $app.register_job_behavior(
            $kind,
            $crate::gameplay::ai::queries::JobBehaviorSpec {
                required_capability: $cap,
                planner: &PLANNER,
                failure_blocker: $crate::gameplay::ai::queries::generic_job_failure_blocker,
                continuation: None,
            },
        );
    }};
    ($app:expr, $kind:expr, $planner:ident, $cap:expr, $failure_blocker:expr) => {{
        static PLANNER: $planner = $planner;
        $app.register_job_behavior(
            $kind,
            $crate::gameplay::ai::queries::JobBehaviorSpec {
                required_capability: $cap,
                planner: &PLANNER,
                failure_blocker: $failure_blocker,
                continuation: None,
            },
        );
    }};
}

impl JobBehaviorQueries<'_, '_> {
    pub fn try_behavior_for_kind(&self, kind: jobs::JobKind) -> Option<JobBehaviorSpec> {
        self.registry.behavior_for_kind(kind)
    }

    pub fn try_behavior_for_key(
        &self,
        behavior_key: jobs::JobBehaviorKey,
    ) -> Option<JobBehaviorSpec> {
        job_behavior_for_key(&self.registry, behavior_key)
    }

    pub fn try_behavior_for_context(&self, context: JobPlanContext) -> Option<JobBehaviorSpec> {
        self.try_behavior_for_key(context.behavior_key)
    }

    pub fn behavior_for_kind(&self, kind: jobs::JobKind) -> JobBehaviorSpec {
        job_behavior_for_kind(&self.registry, kind)
    }

    pub fn behavior_for_key(&self, behavior_key: jobs::JobBehaviorKey) -> JobBehaviorSpec {
        job_behavior(&self.registry, behavior_key)
    }

    pub fn behavior_for_context(&self, context: JobPlanContext) -> JobBehaviorSpec {
        self.behavior_for_key(context.behavior_key)
    }

    pub fn can_perform(
        &self,
        capabilities: settlement::CitizenCapabilities,
        behavior_key: jobs::JobBehaviorKey,
    ) -> bool {
        if !capabilities.can_claim_jobs {
            return false;
        }

        self.try_behavior_for_key(behavior_key)
            .is_some_and(|behavior| (behavior.required_capability)(capabilities))
    }
}

impl CitizenNeedBehaviorQueries<'_, '_> {
    pub fn behavior(&self, need: NeedId) -> Option<NeedBehaviorSpec> {
        citizen_need_behavior(&self.registry, need)
    }
}

impl FaunaNeedBehaviorQueries<'_, '_> {
    pub fn behavior(&self, need: NeedId) -> Option<NeedBehaviorSpec> {
        fauna_need_behavior(&self.registry, need)
    }
}

/// Formalizes the contract for job planning.
///
/// Implementing this trait allows a job kind to participate in the AI planning
/// dispatch system. Job planner dispatch preloads [`JobPlanContext`] once and
/// exposes it through [`ActivityPlanningIntention`].
pub trait ActivityPlanner: Send + Sync + std::fmt::Debug {
    fn plan(
        &self,
        planning: &super::PlanningParams,
        citizen: Entity,
        intention: ActivityPlanningIntention,
    ) -> Result<DeferredActivityPlan, ActivityFailureReason>;
}

pub type SettlementJobPlanFn = fn(
    &super::PlanningParams,
    JobPlanContext,
) -> Result<DeferredActivityPlan, ActivityFailureReason>;

/// Reusable adapter for settlement job planners that only need a preloaded job context.
pub struct SettlementJobPlanner {
    name: &'static str,
    plan: SettlementJobPlanFn,
}

impl SettlementJobPlanner {
    pub const fn new(name: &'static str, plan: SettlementJobPlanFn) -> Self {
        Self { name, plan }
    }
}

impl std::fmt::Debug for SettlementJobPlanner {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.name)
    }
}

impl ActivityPlanner for SettlementJobPlanner {
    fn plan(
        &self,
        planning: &super::PlanningParams,
        _citizen: Entity,
        intention: ActivityPlanningIntention,
    ) -> Result<DeferredActivityPlan, ActivityFailureReason> {
        (self.plan)(planning, intention.execute_settlement_job()?)
    }
}

/// Returns the [`JobBehaviorSpec`] for an authored job behavior key.
pub fn job_behavior(
    registry: &JobBehaviorRegistry,
    behavior_key: jobs::JobBehaviorKey,
) -> JobBehaviorSpec {
    job_behavior_for_key(registry, behavior_key)
        .unwrap_or_else(|| panic!("Job behavior for {:?} not registered", behavior_key))
}

/// Compatibility shim for vanilla [`jobs::JobKind`] callers.
pub fn job_behavior_for_kind(
    registry: &JobBehaviorRegistry,
    kind: jobs::JobKind,
) -> JobBehaviorSpec {
    registry
        .behavior_for_kind(kind)
        .unwrap_or_else(|| panic!("Job behavior for {:?} not registered", kind))
}

pub fn job_behavior_for_key(
    registry: &JobBehaviorRegistry,
    behavior_key: jobs::JobBehaviorKey,
) -> Option<JobBehaviorSpec> {
    registry.behavior_for_key(behavior_key)
}

pub fn generic_job_failure_blocker(
    _planning: &super::PlanningParams,
    context: JobPlanContext,
    reason: ActivityFailureReason,
) -> Option<jobs::JobBlocker> {
    match reason {
        ActivityFailureReason::NoUsablePublicStorage => {
            if matches!(context.source.0, jobs::JobEndpoint::AnyPublicStorage) {
                Some(jobs::JobBlocker::SourceDepleted {
                    source: context.source.0,
                })
            } else {
                Some(jobs::JobBlocker::DestinationFull {
                    destination: context.destination.0,
                })
            }
        }
        ActivityFailureReason::MissingResource => Some(jobs::JobBlocker::SourceDepleted {
            source: context.source.0,
        }),
        _ => None,
    }
}

/// Compatibility shim for legacy/manual vanilla job rows that do not yet carry
/// [`jobs::JobBehaviorKey`]. Producer-managed vanilla jobs should attach the key.
pub fn job_behavior_key_or_kind_compat(
    kind: jobs::JobKind,
    behavior_key: Option<&jobs::JobBehaviorKey>,
) -> jobs::JobBehaviorKey {
    behavior_key.copied().unwrap_or_else(|| kind.behavior_key())
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn load_job_plan_context_includes_field_work_cell() {
        let mut world = World::new();
        let settlement = world.spawn_empty().id();
        let citizen = world
            .spawn((
                settlement::BelongsToSettlement(settlement),
                world::GridPosition::new(2, 3),
            ))
            .id();
        let field = world.spawn_empty().id();
        let target_cell = world::GridPosition::new(5, 6);
        let job = world
            .spawn((
                settlement::BelongsToSettlement(settlement),
                jobs::JobKind::FieldWork,
                jobs::JobSource(jobs::JobEndpoint::Entity(field)),
                jobs::JobDestination(jobs::JobEndpoint::None),
                jobs::JobWorkAmount(9),
                jobs::FieldWorkStep::Sowing,
                jobs::FieldWorkCell::new(target_cell),
                jobs::ClaimedByWorker(citizen),
                jobs::JobLifecycle::Claimed,
            ))
            .id();

        let mut system_state = SystemState::<(JobQueries, SpatialQueries)>::new(&mut world);
        let (job_queries, spatial) = system_state.get(&world);

        let context = job_queries
            .load_job_plan_context(&spatial, citizen, job)
            .expect("claimed field-work job should load plan context");

        assert_eq!(
            context.field_work_cell,
            Some(jobs::FieldWorkCell::new(target_cell))
        );
        assert_eq!(context.field_work_cell().unwrap(), target_cell);
        assert_eq!(
            context.worker_position,
            Some(world::GridPosition::new(2, 3))
        );
    }

    #[test]
    fn job_target_location_distance_uses_nearest_interaction_cell() {
        let distance = job_target_location_distance_cost(
            Vec2::new(0.5, 0.5),
            Some(JobTargetLocation::InteractionArea(world::GridRect::new(
                4, 0, 3, 1,
            ))),
        );

        assert_eq!(distance, 4.0);
    }
}

pub fn citizen_need_behavior(
    registry: &CitizenNeedBehaviorRegistry,
    need: NeedId,
) -> Option<NeedBehaviorSpec> {
    registry.behaviors.get(&need).copied()
}

pub fn fauna_need_behavior(
    registry: &FaunaNeedBehaviorRegistry,
    need: NeedId,
) -> Option<NeedBehaviorSpec> {
    registry.behaviors.get(&need).copied()
}

/// Checks if a citizen with the given capabilities can perform the specified job behavior.
pub fn citizen_can_perform_job_behavior_key(
    registry: &JobBehaviorRegistry,
    capabilities: settlement::CitizenCapabilities,
    behavior_key: jobs::JobBehaviorKey,
) -> bool {
    if !capabilities.can_claim_jobs {
        return false;
    }

    job_behavior_for_key(registry, behavior_key)
        .is_some_and(|behavior| (behavior.required_capability)(capabilities))
}

/// Compatibility shim for vanilla [`jobs::JobKind`] callers.
pub fn citizen_can_perform_job(
    registry: &JobBehaviorRegistry,
    capabilities: settlement::CitizenCapabilities,
    job_kind: jobs::JobKind,
) -> bool {
    citizen_can_perform_job_behavior_key(registry, capabilities, registry.key_for_kind(job_kind))
}

fn job_endpoint_grid_position(
    entity: Entity,
    positions: &Query<&world::GridPosition>,
    harvest_facet_owners: &Query<&world::HarvestFacetOf>,
) -> Option<world::GridPosition> {
    positions.get(entity).ok().copied().or_else(|| {
        harvest_facet_owners
            .get(entity)
            .ok()
            .and_then(|owner| positions.get(owner.owner()).ok().copied())
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobTargetLocation {
    Position(world::GridPosition),
    InteractionArea(world::GridRect),
}

pub fn resolve_job_endpoint_target_location(
    source: jobs::JobSource,
    destination: jobs::JobDestination,
    positions: &Query<&world::GridPosition>,
    harvest_facet_owners: &Query<&world::HarvestFacetOf>,
) -> Option<JobTargetLocation> {
    let endpoint = match source.0 {
        jobs::JobEndpoint::Entity(entity) => Some(entity),
        jobs::JobEndpoint::AnyPublicStorage | jobs::JobEndpoint::None => match destination.0 {
            jobs::JobEndpoint::Entity(entity) => Some(entity),
            jobs::JobEndpoint::AnyPublicStorage | jobs::JobEndpoint::None => None,
        },
    };

    endpoint
        .and_then(|entity| job_endpoint_grid_position(entity, positions, harvest_facet_owners))
        .map(JobTargetLocation::Position)
}

pub fn job_target_location_distance_cost(
    citizen_anchor: Vec2,
    target: Option<JobTargetLocation>,
) -> f32 {
    target
        .map(|target| match target {
            JobTargetLocation::Position(grid_position) => {
                let target = grid_position.coords().as_vec2() + Vec2::splat(0.5);
                citizen_anchor.distance(target)
            }
            JobTargetLocation::InteractionArea(area) => area
                .iter_cells()
                .map(|cell| citizen_anchor.distance(cell.coords().as_vec2() + Vec2::splat(0.5)))
                .min_by(|left, right| left.total_cmp(right))
                .unwrap_or_default(),
        })
        .unwrap_or_default()
}

pub fn job_distance_cost(
    citizen_anchor: Vec2,
    source: jobs::JobSource,
    destination: jobs::JobDestination,
    positions: &Query<&world::GridPosition>,
    harvest_facet_owners: &Query<&world::HarvestFacetOf>,
) -> f32 {
    job_target_location_distance_cost(
        citizen_anchor,
        resolve_job_endpoint_target_location(source, destination, positions, harvest_facet_owners),
    )
}
