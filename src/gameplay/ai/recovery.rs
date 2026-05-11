// Intentionally import the shared AI feature vocabulary from the private prelude.

use super::prelude::*;
use crate::gameplay::economy::mark_worker_carry_recovery_cmd;
use crate::gameplay::testing::performance::AppPerformanceCollector;
use crate::prelude::{ConstructionCatalog, JobBlocker};

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingBuildingEgress(Entity);

impl PendingBuildingEgress {
    const fn building(self) -> Entity {
        self.0
    }
}

fn queue_pending_building_egress(commands: &mut Commands, agent: Entity) {
    commands.queue(move |world: &mut World| {
        let Ok(mut entity) = world.get_entity_mut(agent) else {
            return;
        };
        let inside_building = entity
            .get::<InsideBuilding>()
            .map(|inside: &InsideBuilding| inside.building());
        if let Some(building) = inside_building {
            entity.remove::<InsideBuilding>();
            entity.insert(PendingBuildingEgress(building));
        } else {
            entity.remove::<PendingBuildingEgress>();
        }
    });
}

fn is_rest_activity_plan(plan: &CurrentActivityPlan) -> bool {
    plan.owner() == ActivityPlanOwner::Need(need_ids::REST)
        || plan
            .current()
            .and_then(|step| step.as_timed::<RestWork>())
            .is_some()
}

/// Observer: fires whenever `CurrentIntention` is **replaced** on any entity.
/// Automatically removes derived execution state that is always stale when the
/// intention changes. `InsideBuilding` is intentionally excluded — it is managed
/// independently by recovery systems.
pub fn on_replace_current_intention(
    trigger: On<Replace, CurrentIntention>,
    mut commands: Commands,
    plans: Query<&CurrentActivityPlan>,
    inside_buildings: Query<&InsideBuilding>,
) {
    let clear_inside_building = plans
        .get(trigger.entity)
        .ok()
        .is_some_and(is_rest_activity_plan);
    let mut entity_commands = commands.entity(trigger.entity);
    if clear_inside_building {
        if let Ok(inside) = inside_buildings.get(trigger.entity) {
            entity_commands
                .remove::<InsideBuilding>()
                .insert(PendingBuildingEgress(inside.building()));
        } else {
            entity_commands.remove::<PendingBuildingEgress>();
        }
    }
    entity_commands
        .try_remove::<ClaimedSleepSlot>()
        .try_remove::<CurrentActivityPlan>()
        .try_remove::<ActiveTimedPrimitive>()
        .try_remove::<MoveToTarget>()
        .try_remove::<NavigationRoute>();
}

pub fn reset_agent_activity(commands: &mut Commands, agent: Entity, clear_inside_building: bool) {
    if clear_inside_building {
        queue_pending_building_egress(commands, agent);
    }
    let mut entity_commands = commands.entity(agent);
    // Inserting Idle fires `on_replace_current_intention`, which removes
    // CurrentActivityPlan, ActiveTimedPrimitive, MoveToTarget, NavigationRoute.
    entity_commands.insert(CurrentIntention::Idle);
}

pub fn mark_agent_dead(
    commands: &mut Commands,
    agent: Entity,
    reason: DeathReasonId,
    inventory: Option<&Inventory>,
    clear_inside_building: bool,
) {
    queue_worker_held_reservation_release(commands, agent);
    reset_agent_activity(commands, agent, clear_inside_building);
    mark_worker_carry_recovery_cmd(commands, agent, inventory);
    commands
        .entity(agent)
        .insert((LifeState::Dead, DeathRecord { reason }));
}

/// Advances the plan; if finished, calls `finish_activity_plan`.
/// Used by both instant and movement completion consumers.
pub fn advance_plan_or_finish(
    commands: &mut Commands,
    agent: Entity,
    plan: &mut CurrentActivityPlan,
    completed_job: Option<Entity>,
    job_lifecycles: &Query<&JobLifecycle, With<SettlementJob>>,
    claimed_jobs: &Query<&ClaimedByWorker, With<SettlementJob>>,
) {
    if let Some(job) = completed_job {
        complete_activity_plan_job(commands, agent, plan, job, job_lifecycles, claimed_jobs);
    }
    if plan.advance() {
        finish_activity_plan(commands, agent, plan, job_lifecycles, claimed_jobs);
    }
}

pub fn mark_dead_living_agents(
    mut commands: Commands,
    agents: Query<
        (
            Entity,
            Has<FaunaAgent>,
            &LifeState,
            &Health,
            &Needs,
            Option<&Inventory>,
            Has<InsideBuilding>,
        ),
        With<LivingAgent>,
    >,
) {
    for (entity, is_fauna, life_state, health, needs, inventory, is_inside) in &agents {
        if *life_state != LifeState::Alive || health.current > 0.0 {
            continue;
        }

        let reason = if needs.get(need_ids::HUNGER).current >= needs.get(need_ids::HUNGER).max {
            death_reason_ids::STARVATION
        } else if is_fauna && needs.get(need_ids::THIRST).current >= needs.get(need_ids::THIRST).max
        {
            death_reason_ids::DEHYDRATION
        } else if needs.get(need_ids::REST).current >= needs.get(need_ids::REST).max {
            death_reason_ids::EXHAUSTION
        } else {
            death_reason_ids::DAMAGE
        };

        mark_agent_dead(&mut commands, entity, reason, inventory, is_inside);
    }
}

pub fn recover_jobs_from_unavailable_workers(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut commands: Commands,
    workers: Query<&LifeState, With<Citizen>>,
    jobs: Query<(Entity, &ClaimedByWorker, &JobLifecycle), With<SettlementJob>>,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ai_perf_scope(
        perf_collector,
        AI_RECOVERY_METRIC_GROUP,
        "recover_jobs_from_unavailable_workers",
    );
    let mut missing_workers_total = 0;
    let mut dead_workers_total = 0;
    let mut suspended_jobs_total = 0;

    for (job, claimed_by, lifecycle) in &jobs {
        let Ok(life_state) = workers.get(claimed_by.worker()) else {
            missing_workers_total += 1;
            let mut next_lifecycle = *lifecycle;
            if release_job_claim(
                &mut commands,
                job,
                &mut next_lifecycle,
                JobLifecycle::Suspended,
                None,
            ) {
                suspended_jobs_total += 1;
            }
            continue;
        };
        if *life_state == LifeState::Alive {
            continue;
        }

        dead_workers_total += 1;
        let mut next_lifecycle = *lifecycle;
        if release_job_claim(
            &mut commands,
            job,
            &mut next_lifecycle,
            JobLifecycle::Suspended,
            None,
        ) {
            suspended_jobs_total += 1;
        }
    }

    record_ai_perf_counter(
        perf_collector,
        AI_RECOVERY_METRIC_GROUP,
        "missing_workers_total",
        missing_workers_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_RECOVERY_METRIC_GROUP,
        "dead_workers_total",
        dead_workers_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_RECOVERY_METRIC_GROUP,
        "suspended_jobs_total",
        suspended_jobs_total,
    );
}

pub fn interrupt_sleeping_citizens_on_damage(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut commands: Commands,
    mut previous_health: Local<HashMap<Entity, f32>>,
    citizens: Query<
        (
            Entity,
            &Health,
            &LifeState,
            Option<&CurrentActivityPlan>,
            Has<InsideBuilding>,
            Has<ActiveTimedPrimitive>,
        ),
        With<Citizen>,
    >,
    inventories: Query<&Inventory, With<Citizen>>,
    job_lifecycles: Query<&JobLifecycle, With<SettlementJob>>,
    claimed_jobs: Query<&ClaimedByWorker, With<SettlementJob>>,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ai_perf_scope(
        perf_collector,
        AI_RECOVERY_METRIC_GROUP,
        "interrupt_sleeping_citizens_on_damage",
    );
    let mut interrupted_sleepers_total = 0;
    let mut next_health = HashMap::with_capacity(citizens.iter().len());

    for (citizen, health, life_state, plan, is_inside_building, has_active_timed) in &citizens {
        let previous = previous_health
            .get(&citizen)
            .copied()
            .unwrap_or(health.current);
        let took_damage = health.current > 0.0 && health.current < previous;
        next_health.insert(citizen, health.current);
        let Some(plan) = plan else {
            continue;
        };
        if *life_state != LifeState::Alive
            || !took_damage
            || !is_rest_activity_plan(plan)
            || (!is_inside_building && !has_active_timed)
        {
            continue;
        }

        abandon_current_activity_plan(
            &mut commands,
            citizen,
            plan,
            JobLifecycle::Blocked,
            &inventories,
            &job_lifecycles,
            &claimed_jobs,
        );
        interrupted_sleepers_total += 1;
    }

    record_ai_perf_counter(
        perf_collector,
        AI_RECOVERY_METRIC_GROUP,
        "sleep_interrupted_by_damage_total",
        interrupted_sleepers_total,
    );
    *previous_health = next_health;
}

pub fn reopen_suspended_jobs_without_claimants(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut commands: Commands,
    jobs: Query<(Entity, &JobLifecycle, Option<&ClaimedByWorker>), With<SettlementJob>>,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ai_perf_scope(
        perf_collector,
        AI_RECOVERY_METRIC_GROUP,
        "reopen_suspended_jobs_without_claimants",
    );
    let mut reopened_jobs_total = 0;

    for (job, lifecycle, claimed_by) in &jobs {
        if *lifecycle == JobLifecycle::Suspended
            && claimed_by.is_none()
            && let Ok(next) = lifecycle.transition(JobLifecycle::Open)
        {
            commands.entity(job).insert(next);
            reopened_jobs_total += 1;
        }
    }

    record_ai_perf_counter(
        perf_collector,
        AI_RECOVERY_METRIC_GROUP,
        "reopened_jobs_total",
        reopened_jobs_total,
    );
}

/// Detects agents whose InsideBuilding target no longer exists or has zero health,
/// ejects them to a walkable cell, and abandons their plan.
#[allow(clippy::too_many_arguments)]
pub fn recover_agents_in_invalid_buildings(
    mut commands: Commands,
    agents: Query<(Entity, &InsideBuilding, Option<&CurrentActivityPlan>)>,
    building_healths: Query<&Health>,
    spatial: SpatialQueries,
    inventories: Query<&Inventory, With<Citizen>>,
    job_lifecycles: Query<&JobLifecycle, With<SettlementJob>>,
    claimed_jobs: Query<&ClaimedByWorker, With<SettlementJob>>,
) {
    let navigation = spatial.navigation_grid();

    for (agent, inside, plan) in &agents {
        let building = inside.building();
        let building_exists = spatial.spatial.get(building).is_ok();
        let invalid_building = !building_exists
            || building_healths
                .get(building)
                .is_ok_and(|health| health.current <= 0.0);
        if !invalid_building {
            continue;
        }

        if let Some(building_rect) = spatial.entity_grid_rect(building) {
            if let Some(navigation) = navigation {
                let interaction_cells = navigation.interaction_cells(building_rect);
                if let Some(exit_cell) = interaction_cells.into_iter().next() {
                    let world_position = navigation.cell_center(exit_cell);
                    commands
                        .entity(agent)
                        .remove::<InsideBuilding>()
                        .remove::<PendingBuildingEgress>()
                        .insert((
                            GridPosition::new(exit_cell.0.x, exit_cell.0.y),
                            PhysicalPosition(world_position),
                            PreviousPhysicalPosition(world_position),
                        ));
                }
            }
        } else {
            commands
                .entity(agent)
                .remove::<InsideBuilding>()
                .remove::<PendingBuildingEgress>();
        }

        if let Some(plan) = plan {
            abandon_current_activity_plan(
                &mut commands,
                agent,
                plan,
                JobLifecycle::Blocked,
                &inventories,
                &job_lifecycles,
                &claimed_jobs,
            );
        }
    }
}

pub fn resolve_pending_building_egress(
    construction_catalog: Option<Res<ConstructionCatalog>>,
    navigation: Query<&NavigationGrid, With<WorldMap>>,
    spatial_entities: Query<SpatialEntityQuery>,
    mut commands: Commands,
    agents: Query<(Entity, &PendingBuildingEgress), Without<InsideBuilding>>,
) {
    let Some(construction_catalog) = construction_catalog.as_deref() else {
        return;
    };
    let Ok(navigation) = navigation.single() else {
        return;
    };

    for (agent, pending) in &agents {
        let Some(building_rect) = entity_grid_rect_from_queries(
            pending.building(),
            navigation,
            construction_catalog,
            &spatial_entities,
        ) else {
            commands.entity(agent).remove::<PendingBuildingEgress>();
            continue;
        };
        let Some(exit_cell) = navigation
            .interaction_cells(building_rect)
            .into_iter()
            .next()
        else {
            commands.entity(agent).remove::<PendingBuildingEgress>();
            continue;
        };
        let world_position = navigation.cell_center(exit_cell);
        commands
            .entity(agent)
            .remove::<PendingBuildingEgress>()
            .insert((
                GridPosition::new(exit_cell.0.x, exit_cell.0.y),
                PhysicalPosition(world_position),
                PreviousPhysicalPosition(world_position),
            ));
    }
}

pub fn finish_activity_plan(
    commands: &mut Commands,
    citizen: Entity,
    plan: &CurrentActivityPlan,
    job_lifecycles: &Query<&JobLifecycle, With<SettlementJob>>,
    claimed_jobs: &Query<&ClaimedByWorker, With<SettlementJob>>,
) {
    reset_agent_activity(commands, citizen, true);

    for job in plan.owned_jobs() {
        if plan.is_job_completed(job) {
            continue;
        }
        if !claimed_jobs
            .get(job)
            .is_ok_and(|claimed| claimed.worker() == citizen)
        {
            continue;
        }
        if let Ok(job_lifecycle) = job_lifecycles.get(job) {
            let mut next_lifecycle = *job_lifecycle;
            let _ = release_job_claim(
                commands,
                job,
                &mut next_lifecycle,
                JobLifecycle::Completed,
                None,
            );
        }
    }

    // Re-enable carry recovery after completing any plan. If the worker still has carried
    // resources, the job sync system will create a recovery job on the next frame.
    // This un-suppresses workers whose previous recovery attempt failed.
    commands
        .entity(citizen)
        .remove::<SuppressPublicStorageHaulJobs>();
}

fn complete_activity_plan_job(
    commands: &mut Commands,
    citizen: Entity,
    plan: &mut CurrentActivityPlan,
    job: Entity,
    job_lifecycles: &Query<&JobLifecycle, With<SettlementJob>>,
    claimed_jobs: &Query<&ClaimedByWorker, With<SettlementJob>>,
) {
    if plan.is_job_completed(job) {
        return;
    }
    if !plan.owns_job(job) {
        debug_assert!(
            false,
            "activity step reported completion for non-owned job {:?}",
            job
        );
        return;
    }
    if !claimed_jobs
        .get(job)
        .is_ok_and(|claimed| claimed.worker() == citizen)
    {
        return;
    }

    if let Ok(job_lifecycle) = job_lifecycles.get(job)
        && !job_lifecycle.is_terminal()
    {
        let mut next_lifecycle = *job_lifecycle;
        if release_job_claim(
            commands,
            job,
            &mut next_lifecycle,
            JobLifecycle::Completed,
            None,
        ) {
            plan.mark_job_completed(job);
        }
    }
}

fn queue_plan_reservation_release(commands: &mut Commands, plan: Option<&CurrentActivityPlan>) {
    let Some(plan) = plan else {
        return;
    };
    if plan.reservations().is_empty() {
        return;
    }

    let reservations = plan.reservations().to_vec();
    commands.queue(move |world: &mut World| {
        crate::gameplay::ai::release_reservations(world, &reservations);
    });
}

fn queue_worker_held_reservation_release(commands: &mut Commands, worker: Entity) {
    commands.queue(move |world: &mut World| {
        let Some(held) = world.get::<HeldReservations>(worker) else {
            return;
        };

        let reservations = held.iter().collect::<Vec<_>>();
        crate::gameplay::ai::release_reservations(world, &reservations);
    });
}

fn next_executing_owned_job(plan: &CurrentActivityPlan) -> Option<Entity> {
    let primary_job = plan.job();
    plan.steps()[plan.next_step_index()..]
        .iter()
        .filter_map(|step| {
            step.as_instant::<ApplyFieldWork>()
                .and_then(|apply| apply.completed_job.or(primary_job))
        })
        .find(|job| plan.owns_job(*job) && !plan.is_job_completed(*job))
}

fn derive_plan_failure_blocker(
    planning: &PlanningParams,
    agent: Entity,
    plan: &CurrentActivityPlan,
    reason: ActivityFailureReason,
) -> Option<JobBlocker> {
    let executing_job = next_executing_owned_job(plan).or_else(|| {
        plan.job()
            .filter(|job| plan.owns_job(*job) && !plan.is_job_completed(*job))
    })?;
    let context = planning
        .jobs
        .load_job_plan_context(&planning.spatial, agent, executing_job)
        .ok()?;
    let behavior = planning.behavior.try_behavior_for_context(context)?;
    (behavior.failure_blocker)(planning, context, reason)
}

/// Abandons the current plan for an agent using Commands.
/// This is the canonical path for plan abandonment in command-based systems.
#[cfg(test)]
pub fn abandon_plan(
    commands: &mut Commands,
    agent: Entity,
    owner: ActivityPlanOwner,
    lifecycle: JobLifecycle,
    inventories: &Query<&Inventory, With<Citizen>>,
    job_lifecycles: &Query<&JobLifecycle, With<SettlementJob>>,
    claimed_jobs: &Query<&ClaimedByWorker, With<SettlementJob>>,
) {
    abandon_plan_with_state(
        commands,
        agent,
        owner,
        None,
        lifecycle,
        None,
        true,
        inventories,
        job_lifecycles,
        claimed_jobs,
    );
}

pub fn abandon_current_activity_plan(
    commands: &mut Commands,
    agent: Entity,
    plan: &CurrentActivityPlan,
    lifecycle: JobLifecycle,
    inventories: &Query<&Inventory, With<Citizen>>,
    job_lifecycles: &Query<&JobLifecycle, With<SettlementJob>>,
    claimed_jobs: &Query<&ClaimedByWorker, With<SettlementJob>>,
) {
    abandon_plan_with_state(
        commands,
        agent,
        plan.owner(),
        Some(plan),
        lifecycle,
        None,
        true,
        inventories,
        job_lifecycles,
        claimed_jobs,
    );
}

#[allow(clippy::too_many_arguments)]
fn abandon_plan_with_state(
    commands: &mut Commands,
    agent: Entity,
    owner: ActivityPlanOwner,
    plan: Option<&CurrentActivityPlan>,
    lifecycle: JobLifecycle,
    blocker: Option<JobBlocker>,
    clear_inside_building: bool,
    inventories: &Query<&Inventory, With<Citizen>>,
    job_lifecycles: &Query<&JobLifecycle, With<SettlementJob>>,
    claimed_jobs: &Query<&ClaimedByWorker, With<SettlementJob>>,
) {
    abandon_plan_with_blocker(
        commands,
        agent,
        owner,
        plan,
        lifecycle,
        blocker,
        clear_inside_building,
        inventories,
        job_lifecycles,
        claimed_jobs,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn abandon_plan_with_blocker(
    commands: &mut Commands,
    agent: Entity,
    owner: ActivityPlanOwner,
    plan: Option<&CurrentActivityPlan>,
    lifecycle: JobLifecycle,
    blocker: Option<JobBlocker>,
    clear_inside_building: bool,
    inventories: &Query<&Inventory, With<Citizen>>,
    job_lifecycles: &Query<&JobLifecycle, With<SettlementJob>>,
    claimed_jobs: &Query<&ClaimedByWorker, With<SettlementJob>>,
) {
    queue_plan_reservation_release(commands, plan);
    reset_agent_activity(commands, agent, clear_inside_building);

    let blocked_executing_job = (lifecycle == JobLifecycle::Blocked)
        .then(|| plan.and_then(next_executing_owned_job))
        .flatten();

    for job in owner.owned_jobs() {
        if plan.is_some_and(|plan| plan.is_job_completed(job)) {
            continue;
        }
        if !claimed_jobs
            .get(job)
            .is_ok_and(|claimed| claimed.worker() == agent)
        {
            continue;
        }
        let (target_lifecycle, target_blocker) =
            if blocked_executing_job.is_some_and(|executing_job| executing_job != job) {
                (JobLifecycle::Suspended, None)
            } else {
                (lifecycle, blocker)
            };
        if let Ok(job_lifecycle) = job_lifecycles.get(job) {
            let mut next_lifecycle = *job_lifecycle;
            let _ = release_job_claim(
                commands,
                job,
                &mut next_lifecycle,
                target_lifecycle,
                target_blocker,
            );
        }
    }

    mark_worker_carry_recovery_cmd(commands, agent, inventories.get(agent).ok());
}

pub fn consume_plan_abandonment_results(
    mut commands: Commands,
    mut abandonment: MessageReader<PlanAbandonment>,
    plans: Query<&CurrentActivityPlan>,
    planning: PlanningParams,
    inventories: Query<&Inventory, With<Citizen>>,
    job_lifecycles: Query<&JobLifecycle, With<SettlementJob>>,
    claimed_jobs: Query<&ClaimedByWorker, With<SettlementJob>>,
) {
    for msg in abandonment.read() {
        let Ok(plan) = plans.get(msg.agent) else {
            continue;
        };

        let blocker = (msg.lifecycle == JobLifecycle::Blocked)
            .then(|| derive_plan_failure_blocker(&planning, msg.agent, plan, msg.reason))
            .flatten();

        abandon_plan_with_blocker(
            &mut commands,
            msg.agent,
            plan.owner(),
            Some(plan),
            msg.lifecycle,
            blocker,
            true,
            &inventories,
            &job_lifecycles,
            &claimed_jobs,
        );
    }
}

#[cfg(test)]
fn abandon_claimed_job(
    commands: &mut Commands,
    citizen: Entity,
    job: Entity,
    lifecycle: JobLifecycle,
    inventories: &Query<&Inventory, With<Citizen>>,
    job_lifecycles: &Query<&JobLifecycle, With<SettlementJob>>,
    claimed_jobs: &Query<&ClaimedByWorker, With<SettlementJob>>,
) {
    reset_agent_activity(commands, citizen, false);

    if claimed_jobs
        .get(job)
        .is_ok_and(|claimed| claimed.worker() == citizen)
    {
        if let Ok(job_lifecycle) = job_lifecycles.get(job) {
            let mut next_lifecycle = *job_lifecycle;
            let _ = release_job_claim(commands, job, &mut next_lifecycle, lifecycle, None);
        }
    }

    mark_worker_carry_recovery_cmd(commands, citizen, inventories.get(citizen).ok());
}

#[cfg(test)]
mod tests;
