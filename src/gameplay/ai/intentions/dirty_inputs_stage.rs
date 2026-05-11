use crate::gameplay::testing::performance::AppPerformanceCollector;

use super::super::{AI_INTENTIONS_METRIC_GROUP, ai_perf_scope, record_ai_perf_counter};
use super::*;

pub fn refresh_dirty_citizen_decision_inputs(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    game_time: Res<GameTime>,
    rest_rhythm_policy: Res<DailyRestRhythmPolicy>,
    mut dirty_inputs: ResMut<DirtyCitizenDecisionInputs>,
    mut queries: DirtyCitizenDecisionInputQueries,
    citizens_query: Query<Entity, With<Citizen>>,
    mut previous_preferred_sleep_window: Local<Option<bool>>,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ai_perf_scope(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "refresh_dirty_citizen_decision_inputs",
    );
    let mut citizens = BTreeSet::new();
    citizens.extend(queries.changed_core_inputs.iter());
    citizens.extend(queries.changed_job_flags.iter());
    citizens.extend(queries.removed_claimed_jobs.read());
    citizens.extend(queries.removed_recovery_jobs.read());
    citizens.extend(queries.removed_suppressed_jobs.read());
    if game_time.is_changed() {
        let in_preferred_sleep_window = rest_rhythm_policy.is_preferred_sleep_time(*game_time);
        if previous_preferred_sleep_window
            .is_some_and(|previous| previous != in_preferred_sleep_window)
        {
            citizens.extend(citizens_query.iter());
        }
        *previous_preferred_sleep_window = Some(in_preferred_sleep_window);
    }
    dirty_inputs.replace(citizens);
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "dirty_decision_input_citizens_total",
        dirty_inputs.len() as u64,
    );
}
