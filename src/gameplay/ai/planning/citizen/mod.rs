use super::builders::ActivitySequenceBuilder;
use super::*;
use crate::gameplay::settlement::SettlementMembers;
use crate::gameplay::testing::performance::{AppPerformanceCollector, PerformanceCollector};

mod jobs;

mod needs;

#[cfg(test)]
pub use self::jobs::build_job_activity_plan;
pub use self::jobs::register_job_behaviors;
pub use self::needs::register_citizen_need_behaviors;

#[derive(SystemParam)]
pub struct CitizenPlanRefreshQueries<'w, 's> {
    changed_inputs: Query<
        'w,
        's,
        (Entity, &'static CurrentIntention),
        (
            With<Citizen>,
            Without<CurrentActivityPlan>,
            Or<(
                Changed<CurrentIntention>,
                Changed<ClaimedSettlementJobs>,
                Changed<BelongsToSettlement>,
                Changed<CitizenCapabilities>,
                Changed<Inventory>,
                Changed<LifeState>,
                Changed<GridPosition>,
                Changed<PhysicalPosition>,
                Changed<InsideBuilding>,
            )>,
        ),
    >,
    changed_storage_summaries:
        Query<'w, 's, &'static SettlementMembers, Changed<SettlementStorageSummary>>,
    planless_citizen_intentions:
        Query<'w, 's, &'static CurrentIntention, (With<Citizen>, Without<CurrentActivityPlan>)>,
    planless_refresh_states:
        Query<'w, 's, &'static mut PlanRefreshState, (With<Citizen>, Without<CurrentActivityPlan>)>,
    need_catalog: Res<'w, NeedCatalog>,
    removed_claimed_jobs: RemovedComponents<'w, 's, ClaimedSettlementJobs>,
    removed_plans: RemovedComponents<'w, 's, CurrentActivityPlan>,
}

fn collect_plan_refresh_state(
    marked: &mut BTreeSet<Entity>,
    cleared: &mut BTreeSet<Entity>,
    citizen: Entity,
    intention: CurrentIntention,
) {
    if intention == CurrentIntention::Idle {
        marked.remove(&citizen);
        cleared.insert(citizen);
        return;
    }

    cleared.remove(&citizen);
    marked.insert(citizen);
}

fn storage_summary_change_requires_plan_refresh(
    catalog: &NeedCatalog,
    intention: CurrentIntention,
) -> bool {
    let CurrentIntention::SatisfyNeed(need) = intention else {
        return false;
    };
    catalog
        .planning_metadata(need)
        .is_some_and(|metadata| metadata.refresh_dependencies.public_storage_summary)
}

pub fn mark_citizens_requiring_plan_refresh(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut queries: CitizenPlanRefreshQueries,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ai_perf_scope(
        perf_collector,
        AI_PLANNING_METRIC_GROUP,
        "mark_citizens_requiring_plan_refresh",
    );
    let mut marked = BTreeSet::new();
    let mut cleared = BTreeSet::new();

    for (citizen, intention) in &queries.changed_inputs {
        collect_plan_refresh_state(&mut marked, &mut cleared, citizen, *intention);
    }

    for members in &queries.changed_storage_summaries {
        for citizen in members.iter() {
            let Ok(intention) = queries.planless_citizen_intentions.get(citizen) else {
                continue;
            };
            if !storage_summary_change_requires_plan_refresh(&queries.need_catalog, *intention) {
                continue;
            }
            collect_plan_refresh_state(&mut marked, &mut cleared, citizen, *intention);
        }
    }

    for citizen in queries.removed_claimed_jobs.read() {
        // Claimed-job removal only needs a re-dispatch once the citizen has become planless.
        // The abandonment path clears CurrentActivityPlan in the same deferred flush before
        // this system runs, so the planless filter matches the production ordering.
        let Ok(intention) = queries.planless_citizen_intentions.get(citizen) else {
            continue;
        };
        collect_plan_refresh_state(&mut marked, &mut cleared, citizen, *intention);
    }

    for citizen in queries.removed_plans.read() {
        let Ok(intention) = queries.planless_citizen_intentions.get(citizen) else {
            continue;
        };
        collect_plan_refresh_state(&mut marked, &mut cleared, citizen, *intention);
    }

    for citizen in &marked {
        let Ok(mut refresh_state) = queries.planless_refresh_states.get_mut(*citizen) else {
            continue;
        };
        refresh_state.mark_required();
    }
    for citizen in &cleared {
        let Ok(mut refresh_state) = queries.planless_refresh_states.get_mut(*citizen) else {
            continue;
        };
        refresh_state.clear();
    }

    record_ai_perf_counter(
        perf_collector,
        AI_PLANNING_METRIC_GROUP,
        "plan_refresh_marked_total",
        marked.len() as u64,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_PLANNING_METRIC_GROUP,
        "plan_refresh_cleared_total",
        cleared.len() as u64,
    );
}

pub fn plan_citizen_activity_plans(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut commands: Commands,
    citizens: Query<
        (Entity, &CurrentIntention, Ref<PlanRefreshState>),
        (
            With<Citizen>,
            Without<CurrentActivityPlan>,
            Changed<PlanRefreshState>,
        ),
    >,
    planning: PlanningParams,
    navigation: Query<Entity, With<WorldMap>>,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ai_perf_scope(
        perf_collector,
        AI_PLANNING_METRIC_GROUP,
        "plan_citizen_activity_plans",
    );
    if navigation.is_empty() {
        return;
    }

    let pending_plans: Vec<_> = citizens
        .iter()
        .filter_map(|(entity, intention, refresh_state)| {
            (refresh_state.is_required() && *intention != CurrentIntention::Idle)
                .then_some((entity, *intention))
        })
        .collect();

    record_ai_perf_counter(
        perf_collector,
        AI_PLANNING_METRIC_GROUP,
        "citizen_pending_plans_total",
        pending_plans.len() as u64,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_PLANNING_METRIC_GROUP,
        "citizen_dispatches_total",
        pending_plans.len() as u64,
    );
    queue_activity_plan_dispatch(
        &mut commands,
        pending_plans,
        perf_collector,
        AI_PLANNING_METRIC_GROUP,
        "dispatch_citizen_activity_plans",
        |citizen, intention| {
            let result = build_citizen_activity_plan(&planning, citizen, intention, perf_collector);
            let failure_reason = result.as_ref().err().copied();
            ActivityPlanDispatchOutcome::from(result)
                .with_insert_outcome(ActivityPlanInsertOutcome::ClearNeedsPublicStorageHauling)
                .with_failure_outcome(citizen_plan_failure_outcome(
                    &planning,
                    citizen,
                    intention,
                    failure_reason,
                ))
                .with_settlement(planning.settlement(citizen).unwrap_or(Entity::PLACEHOLDER))
        },
    );
}

fn citizen_plan_failure_outcome(
    planning: &PlanningParams,
    citizen: Entity,
    intention: CurrentIntention,
    reason: Option<ActivityFailureReason>,
) -> ActivityPlanFailureOutcome {
    let CurrentIntention::ExecuteSettlementJob(job) = intention else {
        return ActivityPlanFailureOutcome::None;
    };
    let blocker = reason.and_then(|reason| {
        planning
            .jobs
            .load_job_plan_context(&planning.spatial, citizen, job)
            .ok()
            .and_then(|context| {
                planning
                    .behavior
                    .try_behavior_for_context(context)
                    .and_then(|behavior| (behavior.failure_blocker)(planning, context, reason))
            })
    });

    ActivityPlanFailureOutcome::AbandonClaimedJob {
        job,
        blocker,
        lifecycle: JobLifecycle::Blocked,
        suppress_public_storage_haul: planning
            .jobs
            .is_failed_public_storage_recovery_job(citizen, job),
    }
}

fn build_citizen_activity_plan(
    planning: &PlanningParams,
    citizen: Entity,
    intention: CurrentIntention,
    perf_collector: Option<&PerformanceCollector>,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let _scope = ai_perf_scope(
        perf_collector,
        AI_PLANNING_METRIC_GROUP,
        "build_citizen_activity_plan",
    );
    let result = match intention {
        CurrentIntention::Idle | CurrentIntention::AvoidDanger => {
            Err(ActivityFailureReason::InvalidJob)
        }
        CurrentIntention::Roam => {
            build_citizen_roam_activity_plan(planning, citizen, perf_collector)
        }
        CurrentIntention::ExecuteSettlementJob(job) => planning
            .jobs
            .load_job_plan_context(&planning.spatial, citizen, job)
            .and_then(|context| {
                planning
                    .behavior
                    .try_behavior_for_context(context)
                    .ok_or(ActivityFailureReason::InvalidJob)
                    .and_then(|behavior| {
                        behavior.planner.plan(
                            planning,
                            citizen,
                            ActivityPlanningIntention::from_job_context(context),
                        )
                    })
            }),
        CurrentIntention::SatisfyNeed(need) => planning
            .citizen_need_behavior
            .behavior(need)
            .ok_or(ActivityFailureReason::InvalidJob)
            .and_then(|behavior| {
                behavior
                    .planner
                    .plan(planning, citizen, ActivityPlanningIntention::new(intention))
            }),
    };
    increment_ai_perf_counter(
        perf_collector,
        AI_PLANNING_METRIC_GROUP,
        "citizen_planner_runs_total",
    );
    if result.is_err() {
        increment_ai_perf_counter(
            perf_collector,
            AI_PLANNING_METRIC_GROUP,
            "citizen_planner_failures_total",
        );
    }
    result
}

fn build_citizen_roam_activity_plan(
    planning: &PlanningParams,
    citizen: Entity,
    perf_collector: Option<&PerformanceCollector>,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let _scope = ai_perf_scope(
        perf_collector,
        AI_PLANNING_METRIC_GROUP,
        "build_citizen_roam_activity_plan",
    );
    let policy = planning
        .world_exploration_policy
        .as_deref()
        .copied()
        .unwrap_or_default();
    let destination =
        super::navigation::select_citizen_frontier_area(&planning.spatial, citizen, policy)
            .ok_or(ActivityFailureReason::InvalidDestination)?;
    increment_ai_perf_counter(
        perf_collector,
        AI_PLANNING_METRIC_GROUP,
        "roam_frontier_plans_total",
    );
    let mut sequence = ActivitySequenceBuilder::new();
    sequence.move_to_area(destination);
    Ok(sequence.build(ActivityPlanOwner::Roam))
}

#[cfg(test)]
pub fn build_citizen_activity_plan_for_test(
    planning: &PlanningParams,
    citizen: Entity,
    intention: CurrentIntention,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    build_citizen_activity_plan(planning, citizen, intention, planning.perf_collector())
}
