use super::*;
use crate::gameplay::testing::performance::AppPerformanceCollector;
use crate::gameplay::world::GameplayClockPolicy;
use crate::prelude::{GameTimeConfig, GameTimeDuration, GameTimer};

enum RestTimedAdvanceDecision {
    Complete,
    Extend(GameTimeDuration),
    RelyOnTimer,
}

fn advance_timed_rest_work(
    activity: &dyn TimedActivity,
    needs: Option<Mut<Needs>>,
    rest_gain_per_hour: f32,
    game_hours: f32,
    minimum_duration: GameTimeDuration,
) -> Option<RestTimedAdvanceDecision> {
    let rest_work = activity.as_any().downcast_ref::<RestWork>()?;
    let Some(mut needs) = needs else {
        return Some(RestTimedAdvanceDecision::RelyOnTimer);
    };
    let recovery_per_hour = rest_work.recovery_per_hour.max(0.0);
    let target_exhaustion = rest_work.target_exhaustion.max(0.0);
    let rest_need = needs.get_mut(rest_work.need);

    if game_hours > 0.0 && recovery_per_hour > 0.0 {
        // `RestWork::recovery_per_hour` is the intended net improvement while the normal REST
        // need gain keeps ticking, so add the baseline gain back here before lifecycle applies it.
        rest_need.relieve((recovery_per_hour + rest_gain_per_hour.max(0.0)) * game_hours);
    }

    if rest_need.current <= target_exhaustion {
        return Some(RestTimedAdvanceDecision::Complete);
    }
    if recovery_per_hour <= 0.0 {
        return Some(RestTimedAdvanceDecision::RelyOnTimer);
    }

    let extension_hours = (rest_need.current - target_exhaustion).max(0.0) / recovery_per_hour;
    let extension = GameTimeDuration::from_hours_f32(extension_hours);
    Some(RestTimedAdvanceDecision::Extend(if extension.is_zero() {
        minimum_duration
    } else {
        extension
    }))
}

fn is_active_shelter_rest(activity: &dyn TimedActivity) -> bool {
    activity.as_any().downcast_ref::<RestWork>().is_some()
}

pub fn sync_active_sleepers(
    mut occupancy: ResMut<ShelterSleepOccupancy>,
    shelters: Query<(Entity, &ShelterCapacity)>,
    sleeping_agents: Query<(&InsideBuilding, &ActiveTimedPrimitive), With<LivingAgent>>,
) {
    let mut counts = HashMap::<Entity, u8>::new();
    for (inside, active_timed) in &sleeping_agents {
        if !is_active_shelter_rest(&*active_timed.activity) {
            continue;
        }
        let entry = counts.entry(inside.building()).or_default();
        *entry = entry.saturating_add(1);
    }

    occupancy.replace(
        shelters
            .iter()
            .map(|(shelter, capacity)| {
                (
                    shelter,
                    counts
                        .get(&shelter)
                        .copied()
                        .unwrap_or_default()
                        .min(capacity.sleep_slot_capacity()),
                )
            })
            .collect(),
    );
}

pub fn start_timed_activity_primitives(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut commands: Commands,
    fixed_time: Option<Res<Time<Fixed>>>,
    game_time_config: Res<GameTimeConfig>,
    agents: Query<
        (
            Entity,
            &CurrentActivityPlan,
            Option<&ClaimedSleepSlot>,
            Has<ActiveTimedPrimitive>,
        ),
        With<LivingAgent>,
    >,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ai_perf_scope(
        perf_collector,
        AI_EXECUTION_METRIC_GROUP,
        "start_timed_activity_primitives",
    );
    let minimum_duration = GameTimeDuration::from_real_duration(
        fixed_time
            .as_ref()
            .map_or(GameplayClockPolicy::FIXED_TIMESTEP, |time| time.delta()),
        &game_time_config,
    );
    let pending_work: Vec<_> = agents
        .iter()
        .filter_map(|(agent, plan, claim, has_timed)| {
            if has_timed {
                return None;
            }
            let step = plan.current()?;
            if let ActivityPrimitive::Timed(timed) = step {
                if timed.as_any().is::<RestWork>() && !plan.has_required_sleep_slot_claim(claim) {
                    return None;
                }
                let duration = timed.duration();
                let payload = ActiveTimedPrimitive {
                    activity: timed.clone(),
                    timer: GameTimer::new(if duration.is_zero() {
                        minimum_duration
                    } else {
                        duration
                    }),
                };
                Some((agent, payload))
            } else {
                None
            }
        })
        .collect();
    let pending_timed_starts_total = pending_work.len() as u64;
    let minimum_duration_primitives_total = pending_work
        .iter()
        .filter(|(_, timed_primitive)| timed_primitive.timer.required() == minimum_duration)
        .count() as u64;

    for (agent, timed_primitive) in pending_work {
        commands.entity(agent).insert(timed_primitive);
    }

    record_ai_perf_counter(
        perf_collector,
        AI_EXECUTION_METRIC_GROUP,
        "pending_timed_starts_total",
        pending_timed_starts_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_EXECUTION_METRIC_GROUP,
        "minimum_duration_timed_primitives_total",
        minimum_duration_primitives_total,
    );
}

pub fn advance_timed_activity_primitives(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut commands: Commands,
    fixed_time: Option<Res<Time<Fixed>>>,
    game_time_config: Res<GameTimeConfig>,
    need_profiles: Option<Res<NeedProfiles>>,
    mut agents: Query<
        (
            Entity,
            Option<&AiProfileIdentity>,
            Option<&CurrentActivityPlan>,
            &mut ActiveTimedPrimitive,
            Option<&mut Needs>,
        ),
        With<LivingAgent>,
    >,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ai_perf_scope(
        perf_collector,
        AI_EXECUTION_METRIC_GROUP,
        "advance_timed_activity_primitives",
    );
    let delta = GameTimeDuration::from_real_duration(
        fixed_time
            .as_ref()
            .map_or(GameplayClockPolicy::FIXED_TIMESTEP, |time| time.delta()),
        &game_time_config,
    );
    let minimum_duration = delta;
    let delta_game_hours = delta.as_hours_f32();
    let mut active_timed_primitives_total = 0;
    let mut cancelled_timed_primitives_total = 0;
    let mut completed_timed_primitives_total = 0;
    let mut ticking_timed_primitives_total = 0;
    for (agent, identity, plan, mut timed, needs) in &mut agents {
        active_timed_primitives_total += 1;
        if plan.is_none_or(|plan| {
            plan.current().is_none_or(|current| match current {
                ActivityPrimitive::Timed(current_timed) => {
                    !timed.activity.eq_activity(&**current_timed)
                }
                _ => true,
            })
        }) {
            commands.entity(agent).try_remove::<ActiveTimedPrimitive>();
            cancelled_timed_primitives_total += 1;
            continue;
        }

        let rest_gain_per_hour = timed
            .activity
            .as_any()
            .downcast_ref::<RestWork>()
            .and_then(|rest_work| {
                let need_profile_identity =
                    identity.copied().unwrap_or_else(AiProfileIdentity::citizen);
                need_profiles
                    .as_ref()
                    .map(|profiles| profiles.get(need_profile_identity.need_profile()))
                    .and_then(|profile| profile.get(rest_work.need))
                    .map(|per_need| per_need.gain_per_hour)
            })
            .unwrap_or(0.0);
        let rest_decision = advance_timed_rest_work(
            &*timed.activity,
            needs,
            rest_gain_per_hour,
            delta_game_hours,
            minimum_duration,
        );
        timed.timer.advance(delta);
        let should_complete = match rest_decision {
            Some(RestTimedAdvanceDecision::Complete) => true,
            Some(RestTimedAdvanceDecision::Extend(duration)) if timed.timer.is_complete() => {
                timed.timer = GameTimer::new(duration);
                false
            }
            Some(RestTimedAdvanceDecision::Extend(_)) => false,
            Some(RestTimedAdvanceDecision::RelyOnTimer) | None => timed.timer.is_complete(),
        };
        if should_complete {
            commands.entity(agent).try_remove::<ActiveTimedPrimitive>();
            commands.trigger(ActivityStepCompleted {
                entity: agent,
                completed_job: None,
            });
            completed_timed_primitives_total += 1;
        } else {
            timed.activity.tick(agent);
            ticking_timed_primitives_total += 1;
        }
    }

    record_ai_perf_counter(
        perf_collector,
        AI_EXECUTION_METRIC_GROUP,
        "active_timed_primitives_total",
        active_timed_primitives_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_EXECUTION_METRIC_GROUP,
        "cancelled_timed_primitives_total",
        cancelled_timed_primitives_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_EXECUTION_METRIC_GROUP,
        "completed_timed_primitives_total",
        completed_timed_primitives_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_EXECUTION_METRIC_GROUP,
        "ticking_timed_primitives_total",
        ticking_timed_primitives_total,
    );
}
