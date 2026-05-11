use bevy::ecs::system::Command;
use bevy::ecs::world::{CommandQueue, EntityWorldMut};

use super::*;
use crate::gameplay::ai::planning::dispatch::{
    ActivityPlanDispatchRuntimeParts, DeferredActivityPlanParts,
};
use crate::gameplay::testing::performance::{
    PerfTimingScope, PerformanceCollector, increment_perf_counter, record_perf_counter,
};

impl DeferredPlanMutation {
    fn apply(self, world: &mut World) {
        match self {
            Self::ClaimSettlementJobs { jobs: _ } => {}
            Self::SetCarryRecoveryTarget {
                worker,
                resource,
                input_target,
            } => {
                if let Ok(mut worker_entity) = world.get_entity_mut(worker) {
                    worker_entity.insert(CarryRecoveryTarget {
                        resource,
                        input_target,
                    });
                }
            }
            Self::AdvanceFaunaRoamState {
                fauna,
                next_anchor_index,
                anchor_count,
            } => {
                if let Some(mut roam_state) = world.get_mut::<FaunaRoamState>(fauna) {
                    roam_state.advance_to_with_count(next_anchor_index, anchor_count);
                }
            }
        }
    }
}

impl DeferredActivityPlan {
    /// Materializes the deferred plan, committing reservations and applying mutations.
    ///
    /// For plans with reservations, extracts the agent's settlement to validate
    /// reservation requests. Mutations are applied unconditionally after reservations
    /// succeed. Returns the finalized [`CurrentActivityPlan`] with committed reservations.
    ///
    /// The production dispatch path uses the batched
    /// [`ActivityPlanDispatchBatchCommand`] instead, which amortises the
    /// `resource_scope` across all pending plans in the same batch. This method is
    /// kept for tests that materialise plans directly.
    #[cfg(test)]
    pub fn materialize(
        self,
        world: &mut World,
        agent: Entity,
    ) -> Result<CurrentActivityPlan, ActivityFailureReason> {
        let settlement = if self.has_reservations() {
            world
                .get::<BelongsToSettlement>(agent)
                .map(|belongs_to| belongs_to.settlement())
                .ok_or(ActivityFailureReason::InvalidJob)?
        } else {
            Entity::PLACEHOLDER
        };
        if !world.contains_resource::<AiPlanningRuntimeContext>() {
            world.init_resource::<AiPlanningRuntimeContext>();
        }
        world.resource_scope(move |world, mut runtime: Mut<AiPlanningRuntimeContext>| {
            materialize_deferred_plan(world, &mut runtime, agent, settlement, self)
        })
    }
}

impl ActivityPlanInsertOutcome {
    fn apply(self, entity: &mut EntityWorldMut<'_>) {
        match self {
            Self::None => {}
            Self::ClearNeedsPublicStorageHauling => {
                entity.remove::<NeedsPublicStorageHauling>();
            }
        }
    }
}

impl ActivityPlanFailureOutcome {
    fn apply(self, world: &mut World, citizen: Entity) {
        match self {
            Self::None => {}
            Self::AbandonClaimedJob {
                job,
                blocker,
                lifecycle,
                suppress_public_storage_haul,
            } => apply_claimed_job_abandonment(
                world,
                citizen,
                job,
                blocker,
                lifecycle,
                suppress_public_storage_haul,
            ),
        }
    }
}

/// Applies all queued activity-plan dispatch outcomes in one batched command, using a single
/// `resource_scope` for [`AiPlanningRuntimeContext`] across all items. The sequential processing
/// order is preserved: each item sees the world state produced by all preceding items in the same
/// batch, so reservation availability checks remain correct across concurrent planners.
struct ActivityPlanDispatchBatchCommand {
    items: Vec<(Entity, ActivityPlanDispatchOutcome)>,
}

impl Command for ActivityPlanDispatchBatchCommand {
    fn apply(self, world: &mut World) {
        if self.items.is_empty() {
            return;
        }
        let _scope = PerfTimingScope::start(
            AI_PLANNING_METRIC_GROUP,
            "activity_plan_dispatch_command_apply",
        );
        if !world.contains_resource::<AiPlanningRuntimeContext>() {
            world.init_resource::<AiPlanningRuntimeContext>();
        }
        world.resource_scope(|world, mut runtime: Mut<AiPlanningRuntimeContext>| {
            for (entity, dispatch) in self.items {
                increment_perf_counter(
                    AI_PLANNING_METRIC_GROUP,
                    "activity_plan_dispatch_commands_applied_total",
                );
                apply_single_plan_dispatch(world, &mut runtime, entity, dispatch);
            }
        });
    }
}

fn apply_single_plan_dispatch(
    world: &mut World,
    runtime: &mut AiPlanningRuntimeContext,
    entity: Entity,
    dispatch: ActivityPlanDispatchOutcome,
) {
    let ActivityPlanDispatchRuntimeParts {
        result,
        insert_outcome,
        failure_outcome,
        precomputed_settlement,
    } = dispatch.into_runtime_parts();

    let deferred_plan = match result {
        Ok(plan) => plan,
        Err(_reason) => {
            increment_perf_counter(
                AI_PLANNING_METRIC_GROUP,
                "activity_plan_dispatch_build_failures_total",
            );
            failure_outcome.apply(world, entity);
            clear_plan_refresh_state(world, entity);
            return;
        }
    };

    let settlement = if precomputed_settlement != Entity::PLACEHOLDER {
        precomputed_settlement
    } else if deferred_plan.has_reservations() {
        match world
            .get::<BelongsToSettlement>(entity)
            .map(|belongs_to| belongs_to.settlement())
        {
            Some(settlement) => settlement,
            None => {
                increment_perf_counter(
                    AI_PLANNING_METRIC_GROUP,
                    "deferred_plan_materialization_failures_total",
                );
                increment_perf_counter(
                    AI_PLANNING_METRIC_GROUP,
                    "activity_plan_dispatch_materialization_failures_total",
                );
                failure_outcome.apply(world, entity);
                clear_plan_refresh_state(world, entity);
                return;
            }
        }
    } else {
        Entity::PLACEHOLDER
    };

    let plan = match materialize_deferred_plan(world, runtime, entity, settlement, deferred_plan) {
        Ok(plan) => plan,
        Err(_) => {
            increment_perf_counter(
                AI_PLANNING_METRIC_GROUP,
                "activity_plan_dispatch_materialization_failures_total",
            );
            failure_outcome.apply(world, entity);
            clear_plan_refresh_state(world, entity);
            return;
        }
    };

    record_perf_counter(
        AI_PLANNING_METRIC_GROUP,
        "activity_plan_dispatch_inserted_reservations_total",
        plan.reservations().len() as u64,
    );

    if let Ok(mut target) = world.get_entity_mut(entity) {
        target.insert(plan);
        insert_outcome.apply(&mut target);
        clear_plan_refresh_state_on_entity(&mut target);
    }
    increment_perf_counter(
        AI_PLANNING_METRIC_GROUP,
        "activity_plan_dispatch_successes_total",
    );
}

fn clear_plan_refresh_state(world: &mut World, entity: Entity) {
    let Some(mut refresh_state) = world.get_mut::<PlanRefreshState>(entity) else {
        return;
    };
    refresh_state.clear();
}

fn clear_plan_refresh_state_on_entity(entity: &mut EntityWorldMut<'_>) {
    let Some(mut refresh_state) = entity.get_mut::<PlanRefreshState>() else {
        return;
    };
    refresh_state.clear();
}

fn materialize_deferred_plan(
    world: &mut World,
    runtime: &mut AiPlanningRuntimeContext,
    entity: Entity,
    settlement: Entity,
    deferred_plan: DeferredActivityPlan,
) -> Result<CurrentActivityPlan, ActivityFailureReason> {
    let DeferredActivityPlanParts {
        plan,
        reservations,
        mutations,
    } = deferred_plan.into_runtime_parts();
    let _scope = PerfTimingScope::start(
        AI_PLANNING_METRIC_GROUP,
        "deferred_activity_plan_materialize",
    );
    increment_perf_counter(
        AI_PLANNING_METRIC_GROUP,
        "deferred_plan_materializations_total",
    );
    record_perf_counter(
        AI_PLANNING_METRIC_GROUP,
        "deferred_plan_mutations_total",
        mutations.len() as u64,
    );
    record_perf_counter(
        AI_PLANNING_METRIC_GROUP,
        "deferred_plan_reservation_batches_total",
        u64::from(reservations.is_some()),
    );
    let mut claimed_session_jobs = Vec::new();
    for mutation in &mutations {
        if let DeferredPlanMutation::ClaimSettlementJobs { jobs } = mutation {
            claimed_session_jobs.extend(claim_settlement_jobs_for_plan(world, entity, jobs)?);
        }
    }

    let reservations = match reservations {
        Some(batch) => {
            increment_perf_counter(
                AI_RESERVATIONS_METRIC_GROUP,
                "pending_reservation_batches_materialized_total",
            );
            record_perf_counter(
                AI_RESERVATIONS_METRIC_GROUP,
                "pending_reservation_source_requests_total",
                batch.source_requests.len() as u64,
            );
            record_perf_counter(
                AI_RESERVATIONS_METRIC_GROUP,
                "pending_reservation_destination_requests_total",
                batch.destination_requests.len() as u64,
            );
            record_perf_counter(
                AI_RESERVATIONS_METRIC_GROUP,
                "pending_reservation_requests_total",
                (batch.source_requests.len() + batch.destination_requests.len()) as u64,
            );
            match materialize_pending_batch_with_context(runtime, world, entity, settlement, &batch)
            {
                Ok(reservations) => reservations,
                Err(reason) => {
                    rollback_claimed_settlement_jobs(world, entity, &claimed_session_jobs);
                    increment_perf_counter(
                        AI_PLANNING_METRIC_GROUP,
                        "deferred_plan_materialization_failures_total",
                    );
                    return Err(reason);
                }
            }
        }
        None => Vec::new(),
    };

    for mutation in mutations {
        if matches!(mutation, DeferredPlanMutation::ClaimSettlementJobs { .. }) {
            continue;
        }
        mutation.apply(world);
    }

    let plan = plan.with_reservations(reservations);
    increment_perf_counter(
        AI_PLANNING_METRIC_GROUP,
        "deferred_plan_materialization_successes_total",
    );
    record_perf_counter(
        AI_PLANNING_METRIC_GROUP,
        "deferred_plan_committed_reservations_total",
        plan.reservations().len() as u64,
    );

    Ok(plan)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ClaimedSettlementJobRollback {
    job: Entity,
    previous_lifecycle: JobLifecycle,
}

fn claim_settlement_jobs_for_plan(
    world: &mut World,
    citizen: Entity,
    jobs: &[Entity],
) -> Result<Vec<ClaimedSettlementJobRollback>, ActivityFailureReason> {
    if jobs.is_empty() {
        return Ok(Vec::new());
    }

    let unique_jobs = jobs
        .iter()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let mut validated = Vec::with_capacity(unique_jobs.len());
    for job in &unique_jobs {
        if world
            .get_resource::<PendingJobClaims>()
            .is_some_and(|pending_claims| pending_claims.is_reserved_by_other(citizen, *job))
        {
            return Err(ActivityFailureReason::InvalidJob);
        }
        let Some(lifecycle) = world.get::<JobLifecycle>(*job).copied() else {
            return Err(ActivityFailureReason::InvalidJob);
        };
        if world
            .get::<ClaimedByWorker>(*job)
            .is_some_and(|claimed| claimed.worker() != citizen)
        {
            return Err(ActivityFailureReason::InvalidJob);
        }
        let next = lifecycle
            .transition(JobLifecycle::Claimed)
            .map_err(|_| ActivityFailureReason::InvalidJob)?;
        validated.push((*job, lifecycle, next));
    }

    if !world.contains_resource::<PendingJobClaims>() {
        world.init_resource::<PendingJobClaims>();
    }
    if !world
        .resource_mut::<PendingJobClaims>()
        .reserve_jobs(citizen, unique_jobs.iter().copied())
    {
        return Err(ActivityFailureReason::InvalidJob);
    }

    let mut queue = CommandQueue::default();
    {
        let mut commands = Commands::new(&mut queue, world);
        for (job, previous_lifecycle, _next) in &validated {
            let mut lifecycle = *previous_lifecycle;
            let claimed = crate::gameplay::jobs::claim_job_with_worker(
                &mut commands,
                *job,
                &mut lifecycle,
                citizen,
            );
            debug_assert!(claimed, "validated dispatch claim should succeed");
        }
    }
    queue.apply(world);

    Ok(validated
        .into_iter()
        .map(
            |(job, previous_lifecycle, _next)| ClaimedSettlementJobRollback {
                job,
                previous_lifecycle,
            },
        )
        .collect())
}

fn rollback_claimed_settlement_jobs(
    world: &mut World,
    citizen: Entity,
    rollbacks: &[ClaimedSettlementJobRollback],
) {
    if rollbacks.is_empty() {
        return;
    }

    if let Some(mut pending_claims) = world.get_resource_mut::<PendingJobClaims>() {
        pending_claims.unreserve_jobs(citizen, rollbacks.iter().map(|rollback| rollback.job));
    }
    let mut queue = CommandQueue::default();
    {
        let mut commands = Commands::new(&mut queue, world);
        for rollback in rollbacks {
            let mut lifecycle = JobLifecycle::Claimed;
            let _ = crate::gameplay::jobs::release_job_claim(
                &mut commands,
                rollback.job,
                &mut lifecycle,
                rollback.previous_lifecycle,
                None,
            );
        }
    }
    queue.apply(world);
}

fn apply_claimed_job_abandonment(
    world: &mut World,
    citizen: Entity,
    job: Entity,
    explicit_blocker: Option<jobs::JobBlocker>,
    lifecycle: JobLifecycle,
    suppress_public_storage_haul: bool,
) {
    let mut queue = CommandQueue::default();
    {
        let mut commands = Commands::new(&mut queue, world);
        crate::gameplay::ai::recovery::reset_agent_activity(&mut commands, citizen, false);

        if world.get::<SettlementJob>(job).is_some()
            && world
                .get::<ClaimedByWorker>(job)
                .is_some_and(|claimed| claimed.worker() == citizen)
            && let Some(job_lifecycle) = world.get::<JobLifecycle>(job)
            && !job_lifecycle.is_terminal()
        {
            if lifecycle == JobLifecycle::Blocked
                && let Some(blocker) = explicit_blocker
            {
                increment_perf_counter(
                    AI_PLANNING_METRIC_GROUP,
                    "claimed_job_abandonment_block_events_total",
                );
                increment_perf_counter(
                    AI_PLANNING_METRIC_GROUP,
                    &format!(
                        "claimed_job_abandonment_block_reason_{}_total",
                        blocker.perf_counter_label()
                    ),
                );
            }
            let mut next_lifecycle = *job_lifecycle;
            let _ = crate::gameplay::jobs::release_job_claim(
                &mut commands,
                job,
                &mut next_lifecycle,
                lifecycle,
                explicit_blocker,
            );
        }

        crate::gameplay::economy::mark_worker_carry_recovery_cmd(
            &mut commands,
            citizen,
            world.get::<Inventory>(citizen),
        );
        if suppress_public_storage_haul {
            commands
                .entity(citizen)
                .insert(SuppressPublicStorageHaulJobs);
        }
    }
    queue.apply(world);
}

pub fn queue_activity_plan_dispatch<DispatchPlan>(
    commands: &mut Commands,
    pending_plans: Vec<(Entity, CurrentIntention)>,
    perf_collector: Option<&PerformanceCollector>,
    metric_group: &str,
    dispatch_timing_name: &str,
    mut dispatch_plan: DispatchPlan,
) where
    DispatchPlan: FnMut(Entity, CurrentIntention) -> ActivityPlanDispatchOutcome,
{
    if pending_plans.is_empty() {
        return;
    }

    let _queue_scope = ai_perf_scope(
        perf_collector,
        AI_PLANNING_METRIC_GROUP,
        "queue_activity_plan_dispatch",
    );
    let mut batch = Vec::with_capacity(pending_plans.len());
    for (entity, intention) in pending_plans {
        let _scope = ai_perf_scope(perf_collector, metric_group, dispatch_timing_name);
        let dispatch = dispatch_plan(entity, intention);
        batch.push((entity, dispatch));
        increment_ai_perf_counter(
            perf_collector,
            AI_PLANNING_METRIC_GROUP,
            "queued_activity_plan_dispatches_total",
        );
    }
    commands.queue(ActivityPlanDispatchBatchCommand { items: batch });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::construction::components::PublicStorageCapacity;
    use crate::gameplay::settlement::{BelongsToSettlement, SettlementBundle, SettlementId};
    use crate::gameplay::testing::performance::PerformanceCollector;
    use crate::prelude::{Citizen, StorageAccess, test_id, test_reservation_purpose};

    fn planning_perf_timing_count(collector: &PerformanceCollector, timing: &str) -> u64 {
        collector
            .snapshot()
            .into_iter()
            .find(|metric_group| metric_group.name == AI_PLANNING_METRIC_GROUP)
            .and_then(|metric_group| metric_group.timings.get(timing).map(|timing| timing.count))
            .unwrap_or_default()
    }

    fn planning_perf_counter(collector: &PerformanceCollector, counter: &str) -> u64 {
        collector
            .snapshot()
            .into_iter()
            .find(|metric_group| metric_group.name == AI_PLANNING_METRIC_GROUP)
            .and_then(|metric_group| metric_group.counters.get(counter).copied())
            .unwrap_or_default()
    }

    #[test]
    fn typed_dispatch_inserts_plan_and_applies_insert_outcome() {
        let mut world = World::new();
        let citizen = world
            .spawn((
                Citizen,
                CurrentIntention::Roam,
                NeedsPublicStorageHauling,
                PlanRefreshState::Required,
            ))
            .id();
        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &world);
            queue_activity_plan_dispatch(
                &mut commands,
                vec![(citizen, CurrentIntention::Roam)],
                None,
                AI_PLANNING_METRIC_GROUP,
                "dispatch_test_plan",
                |_entity, _intention| {
                    ActivityPlanDispatchOutcome::success(DeferredActivityPlan::ready(
                        CurrentActivityPlan::new(ActivityPlanOwner::Roam, Vec::new()),
                    ))
                    .with_insert_outcome(ActivityPlanInsertOutcome::ClearNeedsPublicStorageHauling)
                },
            );
        }

        queue.apply(&mut world);

        let citizen_ref = world.entity(citizen);
        assert!(citizen_ref.contains::<CurrentActivityPlan>());
        assert!(!citizen_ref.contains::<NeedsPublicStorageHauling>());
        assert_eq!(
            citizen_ref.get::<PlanRefreshState>(),
            Some(&PlanRefreshState::Clear)
        );
    }

    #[test]
    fn typed_dispatch_materializes_and_inserts_multi_job_owner_plans() {
        let mut world = World::new();
        crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(&mut world);
        world.insert_resource(ReservationValidationRuleRegistry::vanilla());
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(17), "Dispatch"))
            .id();
        let storage = world
            .spawn((
                Name::new("Storage"),
                BelongsToSettlement(settlement),
                StorageAccess::Public,
                Inventory::default(),
                PublicStorageCapacity(2),
            ))
            .id();
        world
            .get_mut::<Inventory>(storage)
            .expect("storage inventory should exist")
            .add_stable(test_id("sticks"), 1);
        let citizen = world
            .spawn((
                Citizen,
                CurrentIntention::ExecuteSettlementJob(Entity::PLACEHOLDER),
                PlanRefreshState::Required,
                BelongsToSettlement(settlement),
            ))
            .id();
        let first_job = world.spawn_empty().id();
        let second_job = world.spawn_empty().id();
        let owner = ActivityPlanOwner::session([first_job, second_job]);
        world
            .entity_mut(citizen)
            .insert(CurrentIntention::ExecuteSettlementJob(first_job));
        let batch = PendingReservationBatch::new(
            vec![ReservationRequest {
                target: storage,
                resource: test_id("sticks"),
                amount: 1,
                kind: economy::ReservationKind::Source,
                purpose: test_reservation_purpose("public_storage_source"),
            }],
            ActivityFailureReason::MissingResource,
            Vec::new(),
            ActivityFailureReason::InvalidDestination,
        );

        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &world);
            let owner = owner.clone();
            queue_activity_plan_dispatch(
                &mut commands,
                vec![(citizen, CurrentIntention::ExecuteSettlementJob(first_job))],
                None,
                AI_PLANNING_METRIC_GROUP,
                "dispatch_test_plan",
                move |_entity, _intention| {
                    ActivityPlanDispatchOutcome::success(
                        DeferredActivityPlan::ready(CurrentActivityPlan::new(
                            owner.clone(),
                            Vec::new(),
                        ))
                        .with_reservations(batch.clone()),
                    )
                    .with_settlement(settlement)
                },
            );
        }

        queue.apply(&mut world);

        let plan = world
            .entity(citizen)
            .get::<CurrentActivityPlan>()
            .expect("session plan should be inserted");
        assert_eq!(plan.owner(), owner);
        assert_eq!(
            plan.owned_jobs().collect::<Vec<_>>(),
            vec![first_job, second_job]
        );
        assert_eq!(plan.reservations().len(), 1);
        assert_eq!(
            world.entity(citizen).get::<PlanRefreshState>(),
            Some(&PlanRefreshState::Clear)
        );
    }

    #[test]
    fn typed_dispatch_records_one_queue_timing_per_non_empty_batch() {
        let mut world = World::new();
        let collector = PerformanceCollector::default();
        let _active = collector.activate();
        let citizens = [
            world.spawn((Citizen, CurrentIntention::Roam)).id(),
            world.spawn((Citizen, CurrentIntention::Roam)).id(),
        ];
        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &world);
            queue_activity_plan_dispatch(
                &mut commands,
                vec![
                    (citizens[0], CurrentIntention::Roam),
                    (citizens[1], CurrentIntention::Roam),
                ],
                Some(&collector),
                AI_PLANNING_METRIC_GROUP,
                "dispatch_test_plan",
                |_entity, _intention| {
                    ActivityPlanDispatchOutcome::success(DeferredActivityPlan::ready(
                        CurrentActivityPlan::new(ActivityPlanOwner::Roam, Vec::new()),
                    ))
                },
            );
        }

        assert_eq!(
            planning_perf_timing_count(&collector, "queue_activity_plan_dispatch"),
            1
        );
        assert_eq!(
            planning_perf_timing_count(&collector, "dispatch_test_plan"),
            2
        );
        assert_eq!(
            planning_perf_counter(&collector, "queued_activity_plan_dispatches_total"),
            2
        );
    }

    #[test]
    fn typed_dispatch_failure_outcome_abandons_claimed_job_and_suppresses_recovery() {
        let mut world = World::new();
        let collector = PerformanceCollector::default();
        let _active = collector.activate();
        let citizen = world
            .spawn((
                Citizen,
                CurrentIntention::Idle,
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 3);
                    inventory
                },
                StorageAccess::InTransit,
            ))
            .id();
        let job = world
            .spawn((
                SettlementJob,
                jobs::JobKind::HaulToPublicStorage,
                JobLifecycle::Claimed,
                jobs::JobSource(jobs::JobEndpoint::Entity(citizen)),
                jobs::JobDestination(jobs::JobEndpoint::AnyPublicStorage),
                ClaimedByWorker(citizen),
            ))
            .id();
        world
            .entity_mut(citizen)
            .insert(CurrentIntention::ExecuteSettlementJob(job));

        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &world);
            queue_activity_plan_dispatch(
                &mut commands,
                vec![(citizen, CurrentIntention::ExecuteSettlementJob(job))],
                None,
                AI_PLANNING_METRIC_GROUP,
                "dispatch_test_plan",
                |_entity, _intention| {
                    ActivityPlanDispatchOutcome::failure(ActivityFailureReason::MissingResource)
                        .with_failure_outcome(ActivityPlanFailureOutcome::AbandonClaimedJob {
                            job,
                            blocker: Some(jobs::JobBlocker::SourceDepleted {
                                source: jobs::JobEndpoint::Entity(citizen),
                            }),
                            lifecycle: JobLifecycle::Blocked,
                            suppress_public_storage_haul: true,
                        })
                },
            );
        }

        queue.apply(&mut world);

        let citizen_ref = world.entity(citizen);
        assert_eq!(
            citizen_ref.get::<CurrentIntention>(),
            Some(&CurrentIntention::Idle)
        );
        assert!(citizen_ref.contains::<SuppressPublicStorageHaulJobs>());
        assert!(citizen_ref.contains::<crate::gameplay::economy::UpdateWorkerCarryStateRequest>());
        let job_ref = world.entity(job);
        assert_eq!(job_ref.get::<JobLifecycle>(), Some(&JobLifecycle::Blocked));
        assert!(job_ref.get::<ClaimedByWorker>().is_none());
        assert_eq!(
            job_ref.get::<jobs::JobBlockedBy>(),
            Some(&jobs::JobBlockedBy(jobs::JobBlocker::SourceDepleted {
                source: jobs::JobEndpoint::Entity(citizen),
            }))
        );
        assert_eq!(
            job_ref.get::<jobs::JobBlockerWakeups>(),
            Some(&jobs::JobBlockerWakeups::for_blocker(
                jobs::JobBlocker::SourceDepleted {
                    source: jobs::JobEndpoint::Entity(citizen),
                }
            ))
        );
        assert_eq!(
            planning_perf_counter(&collector, "claimed_job_abandonment_block_events_total"),
            1
        );
        assert_eq!(
            planning_perf_counter(
                &collector,
                "claimed_job_abandonment_block_reason_source_depleted_total",
            ),
            1
        );
    }

    #[test]
    fn typed_dispatch_batches_reservation_materialization_and_preserves_ownership_order() {
        let mut world = World::new();
        crate::gameplay::economy::test_support::ensure_test_gameplay_catalogs(&mut world);
        world.insert_resource(ReservationValidationRuleRegistry::vanilla());
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(7), "Founders"))
            .id();
        let storage = world
            .spawn((
                Name::new("Storage"),
                BelongsToSettlement(settlement),
                StorageAccess::Public,
                Inventory::default(),
                PublicStorageCapacity(4),
            ))
            .id();
        world
            .get_mut::<Inventory>(storage)
            .expect("storage inventory should exist")
            .add_stable(test_id("sticks"), 1);
        let citizens = [
            world
                .spawn((
                    Citizen,
                    CurrentIntention::Roam,
                    PlanRefreshState::Required,
                    BelongsToSettlement(settlement),
                ))
                .id(),
            world
                .spawn((
                    Citizen,
                    CurrentIntention::Roam,
                    PlanRefreshState::Required,
                    BelongsToSettlement(settlement),
                ))
                .id(),
        ];
        let batch = PendingReservationBatch::new(
            vec![ReservationRequest {
                target: storage,
                resource: test_id("sticks"),
                amount: 1,
                kind: economy::ReservationKind::Source,
                purpose: test_reservation_purpose("public_storage_source"),
            }],
            ActivityFailureReason::MissingResource,
            Vec::new(),
            ActivityFailureReason::InvalidDestination,
        );
        let collector = PerformanceCollector::default();
        let _active = collector.activate();

        let mut queue = CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &world);
            queue_activity_plan_dispatch(
                &mut commands,
                vec![
                    (citizens[0], CurrentIntention::Roam),
                    (citizens[1], CurrentIntention::Roam),
                ],
                None,
                AI_PLANNING_METRIC_GROUP,
                "dispatch_test_plan",
                |_entity, _intention| {
                    ActivityPlanDispatchOutcome::success(
                        DeferredActivityPlan::ready(CurrentActivityPlan::new(
                            ActivityPlanOwner::Roam,
                            Vec::new(),
                        ))
                        .with_reservations(batch.clone()),
                    )
                    .with_failure_outcome(ActivityPlanFailureOutcome::None)
                    .with_insert_outcome(ActivityPlanInsertOutcome::None)
                    .with_settlement(settlement)
                },
            );
        }
        world
            .entity_mut(citizens[0])
            .remove::<BelongsToSettlement>();
        world
            .entity_mut(citizens[1])
            .remove::<BelongsToSettlement>();

        queue.apply(&mut world);

        let first = world.entity(citizens[0]);
        assert_eq!(
            first
                .get::<CurrentActivityPlan>()
                .expect("first citizen should receive a plan")
                .reservations()
                .len(),
            1
        );
        assert_eq!(
            first.get::<PlanRefreshState>(),
            Some(&PlanRefreshState::Clear)
        );
        let second = world.entity(citizens[1]);
        assert!(second.get::<CurrentActivityPlan>().is_none());
        assert_eq!(
            second.get::<PlanRefreshState>(),
            Some(&PlanRefreshState::Clear)
        );
        assert_eq!(
            planning_perf_timing_count(&collector, "activity_plan_dispatch_command_apply"),
            1
        );
        assert_eq!(
            world
                .query_filtered::<Entity, With<economy::ResourceReservation>>()
                .iter(&world)
                .count(),
            1
        );
        assert_eq!(
            world
                .get::<economy::HeldReservations>(citizens[0])
                .expect("first citizen should hold one reservation")
                .iter()
                .count(),
            1
        );
        assert!(
            world
                .get::<economy::HeldReservations>(citizens[1])
                .is_none()
        );
    }
}
