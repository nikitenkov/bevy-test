use bevy::log::trace;

use crate::gameplay::testing::performance::AppPerformanceCollector;

use super::super::{AI_INTENTIONS_METRIC_GROUP, ai_perf_scope, record_ai_perf_counter};
use super::*;

pub fn begin_citizen_intention_pipeline(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut commands: Commands,
    mut ordered_batch: ResMut<OrderedCitizenIntentionBatch>,
    dirty_inputs: Res<DirtyCitizenDecisionInputs>,
    dirty_open_job_settlements: Res<DirtyOpenJobCandidateSettlements>,
    open_job_index: Res<SettlementOpenJobCandidateIndex>,
    citizens: Query<
        (
            Entity,
            &LifeState,
            &CurrentIntention,
            &BelongsToSettlement,
            Has<CurrentActivityPlan>,
            Option<&PlanRefreshState>,
        ),
        (With<Citizen>, Without<CitizenDecisionStage>),
    >,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ai_perf_scope(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "begin_citizen_intention_pipeline",
    );
    ordered_batch.rebuild(citizens.iter().filter_map(
        |(
            entity,
            life_state,
            current_intention,
            belongs_to,
            has_current_plan,
            plan_refresh_state,
        )| {
            citizen_requires_decision(
                entity,
                *life_state,
                *current_intention,
                belongs_to.settlement(),
                has_current_plan,
                plan_refresh_state,
                CitizenDecisionDirtyState {
                    inputs: &dirty_inputs,
                    open_job_settlements: &dirty_open_job_settlements,
                },
            )
            .then_some(entity)
        },
    ));
    let total_citizens = citizens.iter().count();
    let open_unclaimed_jobs_total = open_job_index.total_candidates() as u64;

    trace!(
        "intention loop: {} citizens, {} open unclaimed jobs across {} settlements",
        ordered_batch.len(),
        open_unclaimed_jobs_total,
        open_job_index.settlement_count(),
    );

    let mut unavailable_citizens_total = 0;
    for citizen in ordered_batch.iter() {
        let Ok((_, life_state, current_intention, ..)) = citizens.get(citizen) else {
            continue;
        };

        if *life_state != LifeState::Alive {
            unavailable_citizens_total += 1;
            if *current_intention != CurrentIntention::Idle {
                commands.entity(citizen).insert(CurrentIntention::Idle);
            }
            commands
                .entity(citizen)
                .insert(CitizenDecisionStage::Finalized);
            trace!(
                "  citizen {:?}: unavailable (life_state={:?})",
                citizen, life_state
            );
            continue;
        }

        commands
            .entity(citizen)
            .insert(CitizenDecisionStage::Recovery);
    }
    let skipped_citizens_total = total_citizens.saturating_sub(ordered_batch.len()) as u64;

    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "queued_citizens_total",
        ordered_batch.len() as u64,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "skipped_citizens_total",
        skipped_citizens_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "unavailable_citizens_total",
        unavailable_citizens_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "open_unclaimed_jobs_total",
        open_unclaimed_jobs_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "dirty_open_job_settlements_total",
        dirty_open_job_settlements.len() as u64,
    );
}
