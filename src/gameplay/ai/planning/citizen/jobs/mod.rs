use super::*;

mod carry;
mod delivery;
mod execution;
mod field;
mod forestry;

mod gathering;

mod haul;

mod support;
mod tool;
mod work;

#[cfg(test)]
use self::support::load_job_plan_context;

pub fn register_job_behaviors(app: &mut App) {
    gathering::register_job_behaviors(app);
    forestry::register_job_behaviors(app);
    field::register_job_behaviors(app);
    haul::register_job_behaviors(app);
    execution::register_job_behaviors(app);
}

#[cfg(test)]
pub fn build_job_activity_plan(
    planning: &PlanningParams,
    citizen: Entity,
    job: Entity,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let context = load_job_plan_context(&planning.jobs, &planning.spatial, citizen, job)?;
    let behavior = planning
        .behavior
        .try_behavior_for_context(context)
        .ok_or(ActivityFailureReason::InvalidJob)?;
    behavior.planner.plan(
        planning,
        citizen,
        ActivityPlanningIntention::from_job_context(context),
    )
}
