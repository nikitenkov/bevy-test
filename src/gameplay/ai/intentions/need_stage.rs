use bevy::log::trace;

use crate::gameplay::testing::performance::AppPerformanceCollector;

use super::super::{AI_INTENTIONS_METRIC_GROUP, ai_perf_scope, record_ai_perf_counter};
use super::*;

pub fn evaluate_citizen_need_intentions(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    need_control_policies: Res<NeedControlPolicies>,
    mut commands: Commands,
    ordered_batch: Res<OrderedCitizenIntentionBatch>,
    stages: Query<&CitizenDecisionStage, With<Citizen>>,
    citizens: Query<CitizenDecisionComponents, With<Citizen>>,
    intention_queries: CitizenIntentionQueries,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ai_perf_scope(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "evaluate_citizen_need_intentions",
    );
    let jobs = &intention_queries.jobs;
    let job_claims = &intention_queries.job_claims;
    let mut need_candidates_total = 0;
    let mut critical_need_matches_total = 0;
    let mut claimed_job_queue_advances_total = 0;

    for citizen in ordered_batch.queued_for_stage(&stages, CitizenDecisionStage::NeedDecision) {
        need_candidates_total += 1;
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
        let claimed_recovery_job = find_claimed_recovery_job(&ctx, job_claims);
        let claimed_job = claimed_recovery_job.or_else(|| find_claimed_job(&ctx, job_claims));
        let need_control_policy = need_control_policies.get(ctx.ai_profile_identity.need_profile());

        if let Some(need_kind) = handle_critical_need_intention(
            &mut commands,
            &ctx,
            claimed_job,
            jobs,
            need_control_policy,
        ) {
            critical_need_matches_total += 1;
            trace!("  citizen {:?}: critical need {:?}", citizen, need_kind);
            finalize_citizen_decision(&mut commands, citizen);
        } else {
            advance_citizen_decision(
                &mut commands,
                citizen,
                CitizenDecisionStage::ClaimedJobDecision,
            );
            claimed_job_queue_advances_total += 1;
        }
    }

    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "need_candidates_total",
        need_candidates_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "critical_need_matches_total",
        critical_need_matches_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "claimed_job_queue_advances_total",
        claimed_job_queue_advances_total,
    );
}
