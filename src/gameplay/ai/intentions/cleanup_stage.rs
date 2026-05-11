use crate::gameplay::testing::performance::AppPerformanceCollector;

use super::super::{AI_INTENTIONS_METRIC_GROUP, ai_perf_scope, record_ai_perf_counter};
use super::*;

pub fn clear_pending_job_claims(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut commands: Commands,
    mut ordered_batch: ResMut<OrderedCitizenIntentionBatch>,
    mut pending_claims: ResMut<PendingJobClaims>,
    staged_citizens: Query<Entity, With<CitizenDecisionStage>>,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ai_perf_scope(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "clear_pending_job_claims",
    );
    let pending_job_claims_total = pending_claims.len() as u64;
    pending_claims.clear();
    ordered_batch.clear();
    let mut cleared_staged_citizens_total = 0;
    for entity in &staged_citizens {
        commands.entity(entity).remove::<CitizenDecisionStage>();
        cleared_staged_citizens_total += 1;
    }
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "pending_job_claims_total",
        pending_job_claims_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "cleared_staged_citizens_total",
        cleared_staged_citizens_total,
    );
}
