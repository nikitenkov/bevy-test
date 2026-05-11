use bevy::log::trace;

use crate::gameplay::testing::performance::AppPerformanceCollector;

use super::super::{AI_INTENTIONS_METRIC_GROUP, ai_perf_scope, record_ai_perf_counter};
use super::*;

pub fn evaluate_citizen_recovery_intentions(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut commands: Commands,
    mut pending_claims: ResMut<PendingJobClaims>,
    ordered_batch: Res<OrderedCitizenIntentionBatch>,
    stages: Query<&CitizenDecisionStage, With<Citizen>>,
    citizens: Query<CitizenDecisionComponents, With<Citizen>>,
    intention_queries: CitizenIntentionQueries,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ai_perf_scope(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "evaluate_citizen_recovery_intentions",
    );
    let jobs = &intention_queries.jobs;
    let job_claims = &intention_queries.job_claims;
    let behavior_queries = &intention_queries.behavior_queries;
    let recipe_catalog = intention_queries.recipe_catalog.as_deref();
    let mut recovery_candidates_total = 0;
    let mut recovery_matches_total = 0;
    let mut recovery_fallthrough_total = 0;

    for citizen in ordered_batch.queued_for_stage(&stages, CitizenDecisionStage::Recovery) {
        recovery_candidates_total += 1;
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
        let need_control_policy = intention_queries
            .need_control_policies
            .get(ctx.ai_profile_identity.need_profile());

        if need_control_policy
            .select_critical_need(&ctx.needs)
            .is_some()
        {
            advance_citizen_decision(&mut commands, citizen, CitizenDecisionStage::NeedDecision);
            recovery_fallthrough_total += 1;
            continue;
        }

        if handle_public_storage_recovery_intention(
            &mut commands,
            &ctx,
            claimed_recovery_job,
            claimed_job,
            &mut RecoveryIntentionContext {
                jobs,
                recipe_catalog,
                pending_claims: &mut pending_claims,
                behavior_queries,
                field_queries: &intention_queries.field_queries,
            },
        ) {
            recovery_matches_total += 1;
            trace!(
                "  citizen {:?}: public storage recovery (needs_haul={}, carry_empty={}, claimed_recovery={:?})",
                citizen,
                ctx.needs_public_storage_hauling,
                ctx.carried_inventory.is_empty(),
                claimed_recovery_job,
            );
            finalize_citizen_decision(&mut commands, citizen);
        } else {
            advance_citizen_decision(&mut commands, citizen, CitizenDecisionStage::NeedDecision);
            recovery_fallthrough_total += 1;
        }
    }

    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "recovery_candidates_total",
        recovery_candidates_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "recovery_matches_total",
        recovery_matches_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "recovery_fallthrough_total",
        recovery_fallthrough_total,
    );
}
