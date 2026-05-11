// Intentionally import the shared AI feature vocabulary from the private prelude.

use super::prelude::*;
use super::reservations::DeliveryTargetClass;

mod builders;

mod citizen;

mod cleanup;

mod dispatch;

mod dispatch_runtime;

mod fauna;

mod navigation;

#[cfg(test)]
pub use citizen::{build_citizen_activity_plan_for_test, build_job_activity_plan};
pub use citizen::{
    mark_citizens_requiring_plan_refresh, plan_citizen_activity_plans,
    register_citizen_need_behaviors, register_job_behaviors,
};
pub use cleanup::{
    cleanup_invalid_reservations, clear_invalid_activity_plans, release_stale_worker_reservations,
};
pub use dispatch::{
    ActivityPlanDispatchOutcome, ActivityPlanFailureOutcome, ActivityPlanInsertOutcome,
    DeferredActivityPlan, DeferredPlanMutation,
};
pub use dispatch_runtime::queue_activity_plan_dispatch;
pub use fauna::plan_fauna_activity_plans;
pub use fauna::register_fauna_need_behaviors;
#[cfg(test)]
pub use navigation::calculate_fauna_roam_anchor_count;
pub use navigation::{nearest_fauna_danger_source, world_cell_from_components};
