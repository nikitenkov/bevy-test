#[cfg(test)]
use bevy::log::trace;

use crate::gameplay::testing::performance::AppPerformanceCollector;

use super::super::{AI_INTENTIONS_METRIC_GROUP, ai_perf_scope, record_ai_perf_counter};
use super::citizen_decision::claim_jobs_for_citizen;
use super::*;

pub fn evaluate_citizen_open_job_intentions(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut commands: Commands,
    mut pending_claims: ResMut<PendingJobClaims>,
    stage: OpenJobDecisionStage,
    citizens: Query<CitizenDecisionComponents, With<Citizen>>,
    intention_queries: CitizenIntentionQueries,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ai_perf_scope(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "evaluate_citizen_open_job_intentions",
    );
    let jobs = &intention_queries.jobs;
    let behavior_queries = &intention_queries.behavior_queries;
    let ordered_batch = &stage.ordered_batch;
    let open_job_index = &stage.open_job_index;
    let stages = &stage.stages;
    let blocked_job_telemetry = collect_blocked_job_telemetry(jobs);
    let frontier_available = intention_queries
        .exploration
        .as_deref()
        .is_some_and(|exploration| !exploration.frontier_cells().is_empty());
    let selection_queries =
        open_jobs::OpenJobSelectionQueries::from_intention_queries(&intention_queries);
    let mut open_job_claims_total = 0;
    let mut exploration_fallbacks_total = 0;
    let mut idle_fallbacks_total = 0;
    let mut idle_fallbacks_with_blocked_work_total = 0;
    let mut idle_fallbacks_without_blocked_work_total = 0;
    let mut idle_fallback_visible_blocked_jobs_total = 0;
    let mut idle_fallback_visible_blocked_jobs_by_family_total = HashMap::new();
    let mut open_job_candidates_total = 0;
    let mut open_job_candidate_comparisons_total = 0;
    let mut open_job_distance_evaluations_total = 0;
    let mut open_job_settlement_bucket_candidates_total = 0;
    let mut open_job_priority_buckets_scanned_total = 0;
    let mut open_job_searches_total = 0;
    let mut scheduled_sleep_matches_total = 0;
    let mut pre_critical_rest_matches_total = 0;
    let mut open_job_continuation_candidates_considered_total = 0;
    let mut open_job_continuation_affinity_wins_total = 0;
    let mut open_job_continuation_affinity_losses_total = 0;
    let mut open_job_continuation_skipped_pending_claim_total = 0;
    let mut open_job_continuation_skipped_assigned_worker_total = 0;
    let mut open_job_continuation_skipped_missing_capability_total = 0;
    let mut open_job_continuation_skipped_higher_priority_bucket_total = 0;
    let mut open_job_continuation_skipped_better_candidate_total = 0;

    for citizen in ordered_batch.queued_for_stage(stages, CitizenDecisionStage::OpenJob) {
        open_job_searches_total += 1;
        let Ok((
            _,
            ai_profile_identity,
            belongs_to,
            capabilities,
            needs,
            _life_state,
            needs_public_storage_hauling,
            suppress_public_storage_haul_jobs,
            carried_inventory_opt,
            citizen_grid,
            citizen_position,
            claimed_jobs_opt,
            has_current_plan,
            current_intention,
        )) = citizens.get(citizen)
        else {
            continue;
        };

        let ctx = build_citizen_ctx(
            citizen,
            ai_profile_identity,
            belongs_to,
            capabilities,
            needs,
            needs_public_storage_hauling,
            suppress_public_storage_haul_jobs,
            carried_inventory_opt,
            citizen_grid,
            citizen_position,
            claimed_jobs_opt,
            has_current_plan,
            current_intention,
        );

        if handle_scheduled_sleep_intention(
            &mut commands,
            &ctx,
            *intention_queries.game_time,
            *intention_queries.rest_rhythm_policy,
        ) {
            trace!("  citizen {:?}: scheduled sleep", citizen);
            finalize_citizen_decision(&mut commands, citizen);
            scheduled_sleep_matches_total += 1;
            continue;
        }

        if handle_pre_critical_rest_intention(&mut commands, &ctx, &intention_queries.need_catalog)
        {
            trace!("  citizen {:?}: pre-critical rest", citizen);
            finalize_citizen_decision(&mut commands, citizen);
            pre_critical_rest_matches_total += 1;
            continue;
        }

        let search = open_jobs::find_best_open_job(
            &ctx,
            open_job_index,
            &pending_claims,
            &selection_queries,
            behavior_queries,
            perf_collector,
        );
        open_job_candidates_total += search.metrics.candidates_total;
        open_job_candidate_comparisons_total += search.metrics.candidate_comparisons_total;
        open_job_distance_evaluations_total += search.metrics.distance_evaluations_total;
        open_job_settlement_bucket_candidates_total +=
            search.metrics.settlement_bucket_candidates_total;
        open_job_priority_buckets_scanned_total += search.metrics.priority_buckets_scanned_total;
        open_job_continuation_candidates_considered_total +=
            search.metrics.continuation.candidates_considered_total;
        open_job_continuation_affinity_wins_total +=
            search.metrics.continuation.affinity_wins_total;
        open_job_continuation_affinity_losses_total +=
            search.metrics.continuation.affinity_losses_total;
        open_job_continuation_skipped_pending_claim_total +=
            search.metrics.continuation.skipped_pending_claim_total;
        open_job_continuation_skipped_assigned_worker_total +=
            search.metrics.continuation.skipped_assigned_worker_total;
        open_job_continuation_skipped_missing_capability_total +=
            search.metrics.continuation.skipped_missing_capability_total;
        open_job_continuation_skipped_higher_priority_bucket_total += search
            .metrics
            .continuation
            .skipped_higher_priority_bucket_total;
        open_job_continuation_skipped_better_candidate_total +=
            search.metrics.continuation.skipped_better_candidate_total;

        if let Some(job) = search.job
            && claim_jobs_for_citizen(
                &mut commands,
                &mut pending_claims,
                citizen,
                search.claimed_jobs.iter().copied(),
                jobs,
            )
        {
            trace!("  citizen {:?}: claimed open job {:?}", citizen, job);
            finalize_citizen_decision(&mut commands, citizen);
            open_job_claims_total += 1;
            continue;
        }

        if tracing::enabled!(tracing::Level::TRACE) {
            open_jobs::trace_find_best_open_job_rejection(
                &ctx,
                open_job_index,
                &pending_claims,
                behavior_queries,
                jobs,
            );
        }

        if ctx.capabilities.can_claim_jobs && frontier_available {
            if ctx.current_intention != CurrentIntention::Roam {
                commands.entity(citizen).insert(CurrentIntention::Roam);
            }
            trace!("  citizen {:?}: exploring frontier", citizen);
            finalize_citizen_decision(&mut commands, citizen);
            exploration_fallbacks_total += 1;
            continue;
        }

        if ctx.current_intention != CurrentIntention::Idle {
            commands.entity(citizen).insert(CurrentIntention::Idle);
        }
        finalize_citizen_decision(&mut commands, citizen);
        idle_fallbacks_total += 1;
        if let Some(blocked) = blocked_job_telemetry.get(&ctx.settlement) {
            idle_fallbacks_with_blocked_work_total += 1;
            idle_fallback_visible_blocked_jobs_total += blocked.total;
            for (kind, count) in &blocked.families {
                *idle_fallback_visible_blocked_jobs_by_family_total
                    .entry(*kind)
                    .or_default() += *count;
            }
        } else {
            idle_fallbacks_without_blocked_work_total += 1;
        }
    }

    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "open_job_searches_total",
        open_job_searches_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "scheduled_sleep_matches_total",
        scheduled_sleep_matches_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "pre_critical_rest_matches_total",
        pre_critical_rest_matches_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "open_job_candidates_total",
        open_job_candidates_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "open_job_settlement_bucket_candidates_total",
        open_job_settlement_bucket_candidates_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "open_job_candidate_comparisons_total",
        open_job_candidate_comparisons_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "open_job_distance_evaluations_total",
        open_job_distance_evaluations_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "open_job_priority_buckets_scanned_total",
        open_job_priority_buckets_scanned_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "open_job_continuation_candidates_considered_total",
        open_job_continuation_candidates_considered_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "open_job_continuation_affinity_wins_total",
        open_job_continuation_affinity_wins_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "open_job_continuation_affinity_losses_total",
        open_job_continuation_affinity_losses_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "open_job_continuation_skipped_pending_claim_total",
        open_job_continuation_skipped_pending_claim_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "open_job_continuation_skipped_assigned_worker_total",
        open_job_continuation_skipped_assigned_worker_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "open_job_continuation_skipped_missing_capability_total",
        open_job_continuation_skipped_missing_capability_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "open_job_continuation_skipped_higher_priority_bucket_total",
        open_job_continuation_skipped_higher_priority_bucket_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "open_job_continuation_skipped_better_candidate_total",
        open_job_continuation_skipped_better_candidate_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "full_scan_open_job_candidates_total",
        open_job_searches_total.saturating_mul(open_job_index.total_candidates() as u64),
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "open_job_claims_total",
        open_job_claims_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "open_job_exploration_fallbacks_total",
        exploration_fallbacks_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "open_job_idle_fallbacks_total",
        idle_fallbacks_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "idle_fallbacks_with_blocked_work_total",
        idle_fallbacks_with_blocked_work_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "idle_fallbacks_without_blocked_work_total",
        idle_fallbacks_without_blocked_work_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "idle_fallback_visible_blocked_jobs_total",
        idle_fallback_visible_blocked_jobs_total,
    );
    for (kind, count) in idle_fallback_visible_blocked_jobs_by_family_total {
        record_ai_perf_counter(
            perf_collector,
            AI_INTENTIONS_METRIC_GROUP,
            &format!(
                "idle_fallback_visible_blocked_jobs_family_{}_total",
                kind.perf_counter_label()
            ),
            count,
        );
    }
}

#[derive(Default)]
struct SettlementBlockedJobTelemetry {
    total: u64,
    families: HashMap<JobKind, u64>,
}

fn collect_blocked_job_telemetry(
    jobs: &JobDecisionQuery<'_, '_>,
) -> HashMap<Entity, SettlementBlockedJobTelemetry> {
    let mut settlements = HashMap::<Entity, SettlementBlockedJobTelemetry>::new();
    for row in jobs.iter() {
        if *row.lifecycle != JobLifecycle::Blocked || row.blocked_by.is_none() {
            continue;
        }
        let blocked = settlements.entry(row.belongs_to.settlement()).or_default();
        blocked.total += 1;
        *blocked.families.entry(*row.kind).or_default() += 1;
    }
    settlements
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenJobIdleFallbackDiagnostics {
    pub idle_workers: usize,
    pub idle_workers_with_visible_blocked_work: usize,
    pub idle_workers_without_visible_blocked_work: usize,
    pub visible_blocked_jobs_total: usize,
    pub visible_blocked_jobs_by_family: Vec<(String, usize)>,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettlementOpenJobStageDiagnostics {
    pub citizen_rejections: Vec<open_jobs::CitizenOpenJobRejectionDiagnostics>,
    pub idle_fallback: OpenJobIdleFallbackDiagnostics,
}

#[cfg(test)]
pub fn collect_open_job_stage_diagnostics(
    world: &mut World,
    settlement: Entity,
) -> SettlementOpenJobStageDiagnostics {
    let mut system_state: SystemState<(
        Query<CitizenDecisionComponents, With<Citizen>>,
        Res<PendingJobClaims>,
        Res<SettlementOpenJobCandidateIndex>,
        CitizenIntentionQueries,
    )> = SystemState::new(world);
    let (citizens, pending_claims, open_job_index, intention_queries) = system_state.get(world);
    let behavior_queries = &intention_queries.behavior_queries;
    let jobs = &intention_queries.jobs;
    let selection_queries =
        open_jobs::OpenJobSelectionQueries::from_intention_queries(&intention_queries);
    let blocked_job_telemetry = collect_blocked_job_telemetry(jobs);
    let settlement_blocked = blocked_job_telemetry.get(&settlement);
    let mut idle_workers = 0usize;
    let mut citizen_rejections = Vec::new();

    for (
        citizen,
        ai_profile_identity,
        belongs_to,
        capabilities,
        needs,
        _life_state,
        needs_public_storage_hauling,
        suppress_public_storage_haul_jobs,
        carried_inventory_opt,
        citizen_grid,
        citizen_position,
        claimed_jobs_opt,
        has_current_plan,
        current_intention,
    ) in &citizens
    {
        if belongs_to.settlement() != settlement {
            continue;
        }
        if *current_intention == CurrentIntention::Idle {
            idle_workers += 1;
        }
        let ctx = build_citizen_ctx(
            citizen,
            ai_profile_identity,
            belongs_to,
            capabilities,
            needs,
            needs_public_storage_hauling,
            suppress_public_storage_haul_jobs,
            carried_inventory_opt,
            citizen_grid,
            citizen_position,
            claimed_jobs_opt,
            has_current_plan,
            current_intention,
        );
        citizen_rejections.push(open_jobs::collect_find_best_open_job_rejection_diagnostics(
            &ctx,
            &open_job_index,
            &pending_claims,
            &selection_queries,
            behavior_queries,
            jobs,
        ));
    }

    citizen_rejections.sort_by_key(|diagnostic| format!("{:?}", diagnostic.citizen));
    let mut visible_blocked_jobs_by_family = settlement_blocked
        .map(|blocked| {
            blocked
                .families
                .iter()
                .map(|(kind, count)| (kind.diagnostic_label().to_string(), *count as usize))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    visible_blocked_jobs_by_family.sort_by(|left, right| left.0.cmp(&right.0));

    SettlementOpenJobStageDiagnostics {
        citizen_rejections,
        idle_fallback: OpenJobIdleFallbackDiagnostics {
            idle_workers,
            idle_workers_with_visible_blocked_work: if settlement_blocked.is_some() {
                idle_workers
            } else {
                0
            },
            idle_workers_without_visible_blocked_work: if settlement_blocked.is_some() {
                0
            } else {
                idle_workers
            },
            visible_blocked_jobs_total: settlement_blocked
                .map(|blocked| blocked.total as usize)
                .unwrap_or_default(),
            visible_blocked_jobs_by_family,
        },
    }
}
