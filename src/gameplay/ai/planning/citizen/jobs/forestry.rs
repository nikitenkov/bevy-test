use super::support::resolve_endpoint_entity;
use super::*;
use crate::gameplay::ai::planning::builders::ActivitySequenceBuilder;
use crate::prelude::{GameTimeConfig, job_behavior_keys};

pub fn register_job_behaviors(app: &mut App) {
    use crate::gameplay::ai::JobBehaviorAppExt;
    use crate::gameplay::ai::queries::SettlementJobPlanner;

    static PLANNER: SettlementJobPlanner =
        SettlementJobPlanner::new("ForestryJobPlanner", plan_forestry_job);
    app.register_job_behavior_with_key(
        JobKind::ForestryWork,
        job_behavior_keys::FORESTRY_WORK,
        JobBehaviorSpec {
            required_capability: |caps| caps.can_build,
            planner: &PLANNER,
            failure_blocker: crate::gameplay::ai::queries::generic_job_failure_blocker,
            continuation: None,
        },
    );
}

fn plan_forestry_job(
    planning: &PlanningParams,
    context: JobPlanContext,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let game_time_config = planning.game_time_config();
    build_forestry_job_activity_plan(context, &game_time_config)
}

pub fn build_forestry_job_activity_plan(
    context: JobPlanContext,
    game_time_config: &GameTimeConfig,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let sapling =
        resolve_endpoint_entity(context.source.0).ok_or(ActivityFailureReason::InvalidSource)?;
    let mut seq = ActivitySequenceBuilder::new();
    seq.move_to(sapling)
        .perform_forestry_work(
            sapling,
            context.work_amount()?.as_game_duration(game_time_config),
        )
        .apply_forestry_work(sapling);
    Ok(seq.build(context.owner()))
}
