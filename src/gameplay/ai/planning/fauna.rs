use super::navigation::{
    calculate_fauna_roam_anchor_count, living_agent_grid_cell, select_fauna_anchor_area,
    select_fauna_flee_area,
};
use super::*;
use crate::gameplay::testing::performance::{AppPerformanceCollector, PerformanceCollector};

pub fn register_fauna_need_behaviors(app: &mut App) {
    static HUNGER: FaunaHungerPlanner = FaunaHungerPlanner;
    static THIRST: FaunaThirstPlanner = FaunaThirstPlanner;
    static REST: FaunaRestPlanner = FaunaRestPlanner;

    app.register_fauna_need_behavior(need_ids::HUNGER, NeedBehaviorSpec { planner: &HUNGER });
    app.register_fauna_need_behavior(need_ids::THIRST, NeedBehaviorSpec { planner: &THIRST });
    app.register_fauna_need_behavior(need_ids::REST, NeedBehaviorSpec { planner: &REST });
}

#[derive(Debug)]
struct FaunaHungerPlanner;

impl ActivityPlanner for FaunaHungerPlanner {
    fn plan(
        &self,
        planning: &PlanningParams,
        fauna: Entity,
        intention: ActivityPlanningIntention,
    ) -> Result<DeferredActivityPlan, ActivityFailureReason> {
        let need = planned_fauna_need(intention, need_ids::HUNGER)?;
        let relief = planning
            .need_catalog
            .relief_amount(need)
            .ok_or(ActivityFailureReason::InvalidJob)?;
        build_fauna_roaming_need_activity_plan(
            &planning.fauna,
            &planning.spatial,
            fauna,
            need,
            ActivityPrimitive::instant(Forage { need, relief }),
        )
    }
}

#[derive(Debug)]
struct FaunaThirstPlanner;

impl ActivityPlanner for FaunaThirstPlanner {
    fn plan(
        &self,
        planning: &PlanningParams,
        fauna: Entity,
        intention: ActivityPlanningIntention,
    ) -> Result<DeferredActivityPlan, ActivityFailureReason> {
        let need = planned_fauna_need(intention, need_ids::THIRST)?;
        let relief = planning
            .need_catalog
            .relief_amount(need)
            .ok_or(ActivityFailureReason::InvalidJob)?;
        build_fauna_water_need_activity_plan(&planning.fauna, fauna, need, relief)
    }
}

#[derive(Debug)]
struct FaunaRestPlanner;

impl ActivityPlanner for FaunaRestPlanner {
    fn plan(
        &self,
        planning: &PlanningParams,
        fauna: Entity,
        intention: ActivityPlanningIntention,
    ) -> Result<DeferredActivityPlan, ActivityFailureReason> {
        let need = planned_fauna_need(intention, need_ids::REST)?;
        let (identity, needs) = planning
            .worker_need_states
            .get(fauna)
            .map_err(|_| ActivityFailureReason::InvalidJob)?;
        let rest_profile = planning
            .need_profiles
            .as_deref()
            .ok_or(ActivityFailureReason::InvalidJob)?
            .get(identity.need_profile())
            .get(need)
            .ok_or(ActivityFailureReason::InvalidJob)?;
        let rest_state = *needs.get(need);
        let rest_policy = planning.need_catalog.rest_recovery_policy();
        let minimum_step = GameTimeDuration::from_fixed_steps(1, &planning.game_time_config());
        build_fauna_roaming_need_activity_plan(
            &planning.fauna,
            &planning.spatial,
            fauna,
            need,
            ActivityPrimitive::timed(RestWork {
                need,
                target_exhaustion: rest_policy.target_exhaustion,
                recovery_per_hour: rest_policy.effective_recovery_per_game_hour(
                    rest_profile.gain_per_hour,
                    RestRecoveryContext::InPlace,
                ),
                duration: rest_policy.conservative_max_duration_for_state(
                    rest_state,
                    rest_profile,
                    RestRecoveryContext::InPlace,
                    minimum_step,
                ),
            }),
        )
    }
}

pub fn plan_fauna_activity_plans(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut commands: Commands,
    fauna: Query<(Entity, &CurrentIntention), (With<FaunaAgent>, Without<CurrentActivityPlan>)>,
    planning: PlanningParams,
    navigation: Query<Entity, With<WorldMap>>,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ai_perf_scope(
        perf_collector,
        AI_PLANNING_METRIC_GROUP,
        "plan_fauna_activity_plans",
    );
    if navigation.is_empty() {
        return;
    }

    let pending_plans: Vec<_> = fauna
        .iter()
        .filter_map(|(entity, intention)| {
            (*intention != CurrentIntention::Idle).then_some((entity, *intention))
        })
        .collect();

    record_ai_perf_counter(
        perf_collector,
        AI_PLANNING_METRIC_GROUP,
        "fauna_pending_plans_total",
        pending_plans.len() as u64,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_PLANNING_METRIC_GROUP,
        "fauna_dispatches_total",
        pending_plans.len() as u64,
    );
    queue_activity_plan_dispatch(
        &mut commands,
        pending_plans,
        perf_collector,
        AI_PLANNING_METRIC_GROUP,
        "dispatch_fauna_activity_plans",
        |fauna, intention| {
            ActivityPlanDispatchOutcome::from(build_fauna_activity_plan(
                &planning,
                fauna,
                intention,
                perf_collector,
            ))
        },
    );
}

fn build_fauna_activity_plan(
    planning: &PlanningParams,
    fauna: Entity,
    intention: CurrentIntention,
    perf_collector: Option<&PerformanceCollector>,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let _scope = ai_perf_scope(
        perf_collector,
        AI_PLANNING_METRIC_GROUP,
        "build_fauna_activity_plan",
    );
    let result = match intention {
        CurrentIntention::Roam => {
            build_fauna_roam_activity_plan(&planning.fauna, &planning.spatial, fauna)
        }
        CurrentIntention::AvoidDanger => {
            build_fauna_avoid_danger_activity_plan(&planning.fauna, &planning.spatial, fauna)
        }
        CurrentIntention::SatisfyNeed(need) => planning
            .fauna_need_behavior
            .behavior(need)
            .ok_or(ActivityFailureReason::InvalidJob)
            .and_then(|behavior| {
                behavior
                    .planner
                    .plan(planning, fauna, ActivityPlanningIntention::new(intention))
            }),
        CurrentIntention::Idle | CurrentIntention::ExecuteSettlementJob(_) => {
            Err(ActivityFailureReason::InvalidJob)
        }
    };
    increment_ai_perf_counter(
        perf_collector,
        AI_PLANNING_METRIC_GROUP,
        "fauna_planner_runs_total",
    );
    if result.is_err() {
        increment_ai_perf_counter(
            perf_collector,
            AI_PLANNING_METRIC_GROUP,
            "fauna_planner_failures_total",
        );
    }
    result
}

fn build_fauna_roam_activity_plan(
    fauna_queries: &FaunaQueries,
    spatial: &SpatialQueries,
    fauna: Entity,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let capabilities = fauna_queries
        .fauna_capabilities(fauna)
        .ok_or(ActivityFailureReason::InvalidJob)?;
    if !capabilities.can_roam() {
        return Err(ActivityFailureReason::InvalidJob);
    }

    let habitat = fauna_queries
        .fauna_habitat(fauna)
        .ok_or(ActivityFailureReason::InvalidDestination)?;
    let current = living_agent_grid_cell(spatial, fauna);
    let roam_state = fauna_queries.fauna_roam_state(fauna).unwrap_or_default();
    let start_index = roam_state.next_anchor_index();
    let anchor_count = calculate_fauna_roam_anchor_count(habitat);
    let navigation = spatial
        .navigation_grid()
        .ok_or(ActivityFailureReason::InvalidDestination)?;
    let (destination, next_index, _) =
        select_fauna_anchor_area(navigation, habitat, current, start_index, anchor_count)
            .ok_or(ActivityFailureReason::InvalidDestination)?;

    Ok(DeferredActivityPlan::ready(CurrentActivityPlan::new(
        ActivityPlanOwner::Roam,
        vec![ActivityPrimitive::Movement(MovementPrimitive::MoveToArea(
            destination,
        ))],
    ))
    .with_mutation(DeferredPlanMutation::AdvanceFaunaRoamState {
        fauna,
        next_anchor_index: next_index,
        anchor_count,
    }))
}

fn build_fauna_avoid_danger_activity_plan(
    fauna_queries: &FaunaQueries,
    spatial: &SpatialQueries,
    fauna: Entity,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    let capabilities = fauna_queries
        .fauna_capabilities(fauna)
        .ok_or(ActivityFailureReason::InvalidJob)?;
    if !capabilities.can_roam() {
        return Err(ActivityFailureReason::InvalidJob);
    }

    let habitat = fauna_queries
        .fauna_habitat(fauna)
        .ok_or(ActivityFailureReason::InvalidDestination)?;
    let danger = fauna_queries
        .fauna_danger(fauna)
        .ok_or(ActivityFailureReason::InvalidDestination)?;
    let current = living_agent_grid_cell(spatial, fauna);
    let navigation = spatial
        .navigation_grid()
        .ok_or(ActivityFailureReason::InvalidDestination)?;
    let destination = select_fauna_flee_area(navigation, habitat, current, danger.source())
        .ok_or(ActivityFailureReason::InvalidDestination)?;

    Ok(DeferredActivityPlan::ready(CurrentActivityPlan::new(
        ActivityPlanOwner::AvoidDanger,
        vec![ActivityPrimitive::Movement(MovementPrimitive::MoveToArea(
            destination,
        ))],
    )))
}

fn planned_fauna_need(
    intention: ActivityPlanningIntention,
    expected: NeedId,
) -> Result<NeedId, ActivityFailureReason> {
    let CurrentIntention::SatisfyNeed(need) = intention.current() else {
        return Err(ActivityFailureReason::InvalidJob);
    };
    if need != expected {
        return Err(ActivityFailureReason::InvalidJob);
    }
    Ok(need)
}

fn ensure_fauna_can_satisfy_basic_needs(
    fauna_queries: &FaunaQueries,
    fauna: Entity,
) -> Result<(), ActivityFailureReason> {
    let capabilities = fauna_queries
        .fauna_capabilities(fauna)
        .ok_or(ActivityFailureReason::InvalidJob)?;
    if !capabilities.can_satisfy_basic_needs() {
        return Err(ActivityFailureReason::InvalidJob);
    }
    Ok(())
}

fn build_fauna_water_need_activity_plan(
    fauna_queries: &FaunaQueries,
    fauna: Entity,
    need: NeedId,
    relief: f32,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    ensure_fauna_can_satisfy_basic_needs(fauna_queries, fauna)?;
    let water_access = fauna_queries
        .fauna_water_access(fauna)
        .ok_or(ActivityFailureReason::InvalidDestination)?
        .0;
    Ok(DeferredActivityPlan::ready(CurrentActivityPlan::new(
        ActivityPlanOwner::Need(need),
        vec![
            ActivityPrimitive::Movement(MovementPrimitive::MoveToArea(water_access)),
            ActivityPrimitive::instant(Drink { need, relief }),
        ],
    )))
}

fn build_fauna_roaming_need_activity_plan(
    fauna_queries: &FaunaQueries,
    spatial: &SpatialQueries,
    fauna: Entity,
    need: NeedId,
    activity: ActivityPrimitive,
) -> Result<DeferredActivityPlan, ActivityFailureReason> {
    ensure_fauna_can_satisfy_basic_needs(fauna_queries, fauna)?;

    let habitat = fauna_queries
        .fauna_habitat(fauna)
        .ok_or(ActivityFailureReason::InvalidDestination)?;
    let current = living_agent_grid_cell(spatial, fauna);
    let roam_state = fauna_queries.fauna_roam_state(fauna).unwrap_or_default();
    let start_index = roam_state.next_anchor_index();
    let anchor_count = calculate_fauna_roam_anchor_count(habitat);
    let navigation = spatial
        .navigation_grid()
        .ok_or(ActivityFailureReason::InvalidDestination)?;
    let (destination, next_index, _) =
        select_fauna_anchor_area(navigation, habitat, current, start_index, anchor_count)
            .ok_or(ActivityFailureReason::InvalidDestination)?;

    let mut steps = vec![ActivityPrimitive::Movement(MovementPrimitive::MoveToArea(
        destination,
    ))];
    steps.push(activity);

    Ok(DeferredActivityPlan::ready(CurrentActivityPlan::new(
        ActivityPlanOwner::Need(need),
        steps,
    ))
    .with_mutation(DeferredPlanMutation::AdvanceFaunaRoamState {
        fauna,
        next_anchor_index: next_index,
        anchor_count,
    }))
}
