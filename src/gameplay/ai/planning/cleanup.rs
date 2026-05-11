use bevy::ecs::entity::Entities;

use super::*;
use crate::gameplay::ai::recovery::abandon_current_activity_plan;
use crate::gameplay::testing::performance::AppPerformanceCollector;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HuntTargetCleanupState {
    Valid,
    Hidden,
    Invalid,
}

#[derive(SystemParam)]
pub struct InvalidReservationQueries<'w, 's> {
    entities: &'w Entities,
    exploration: Option<Res<'w, crate::gameplay::world::WorldExplorationState>>,
    navigation: Query<'w, 's, &'static NavigationGrid, With<WorldMap>>,
    wildlife: Query<
        'w,
        's,
        (
            &'static WildlifeSpeciesId,
            &'static LifeState,
            Option<&'static LivingMaturityStage>,
            Option<&'static GridPosition>,
            Option<&'static PhysicalPosition>,
        ),
        With<Wildlife>,
    >,
    reservations: Query<
        'w,
        's,
        (
            Entity,
            &'static HeldByReservationOwner,
            Option<&'static ReservesTarget>,
            &'static Reservation,
            &'static ReservationState,
        ),
        With<ResourceReservation>,
    >,
    wildlife_registry: Res<'w, WildlifeSpeciesRegistry>,
}

impl InvalidReservationQueries<'_, '_> {
    fn collect_invalid_reservations(&self) -> Vec<Entity> {
        let navigation = self.navigation.iter().next();
        // Bevy can strip `ReservesTarget` during target despawn before this
        // cleanup runs; reservations left without a target component are stale.
        self.reservations
            .iter()
            .filter_map(|(reservation, owner, target, details, state)| {
                if !state.is_active() {
                    return None;
                }
                let owner_exists = self.entities.contains_spawned(owner.owner());
                let target_entity = target.map(|target| target.target());
                let target_exists =
                    target_entity.is_some_and(|target| self.entities.contains_spawned(target));
                let invalid_hunt_target = target_exists
                    && details.purpose == reservation_purposes::HUNT_TARGET
                    && hunt_target_cleanup_state(
                        self.exploration.as_deref(),
                        navigation,
                        &self.wildlife,
                        &self.wildlife_registry,
                        target_entity.expect("live hunt target should have an entity"),
                    ) != HuntTargetCleanupState::Valid;
                (!owner_exists || !target_exists || invalid_hunt_target).then_some(reservation)
            })
            .collect()
    }
}

#[derive(SystemParam)]
pub struct ActivityPlanValidationQueries<'w, 's> {
    jobs: Query<
        'w,
        's,
        (&'static JobLifecycle, Option<&'static ClaimedByWorker>),
        With<SettlementJob>,
    >,
    reservations: Query<'w, 's, &'static ReservationState, With<ResourceReservation>>,
    inventories: Query<'w, 's, &'static Inventory, With<Citizen>>,
    job_lifecycles: Query<'w, 's, &'static JobLifecycle, With<SettlementJob>>,
    claimed_jobs: Query<'w, 's, &'static ClaimedByWorker, With<SettlementJob>>,
}

#[derive(SystemParam)]
pub struct InvalidReservationPlanCleanupQueries<'w, 's> {
    citizens: Query<
        'w,
        's,
        (
            Entity,
            &'static CurrentIntention,
            &'static CurrentActivityPlan,
        ),
        With<Citizen>,
    >,
    inventories: Query<'w, 's, &'static Inventory, With<Citizen>>,
    job_lifecycles: Query<'w, 's, &'static JobLifecycle, With<SettlementJob>>,
    claimed_jobs: Query<'w, 's, &'static ClaimedByWorker, With<SettlementJob>>,
}

fn hunt_target_cleanup_state(
    exploration: Option<&crate::gameplay::world::WorldExplorationState>,
    navigation: Option<&NavigationGrid>,
    wildlife: &Query<
        '_,
        '_,
        (
            &'static WildlifeSpeciesId,
            &'static LifeState,
            Option<&'static LivingMaturityStage>,
            Option<&'static GridPosition>,
            Option<&'static PhysicalPosition>,
        ),
        With<Wildlife>,
    >,
    wildlife_registry: &WildlifeSpeciesRegistry,
    target: Entity,
) -> HuntTargetCleanupState {
    let Ok((species, life_state, maturity_stage, grid_position, physical_position)) =
        wildlife.get(target)
    else {
        return HuntTargetCleanupState::Invalid;
    };
    let is_positioned = grid_position.is_some()
        || physical_position
            .and_then(|position| {
                navigation.and_then(|navigation| navigation.world_to_cell(position.0))
            })
            .is_some();
    if !wildlife_registry.is_huntable_at_stage(*species, maturity_stage.copied())
        || *life_state != LifeState::Alive
        || !is_positioned
    {
        return HuntTargetCleanupState::Invalid;
    }

    if let Some(exploration) = exploration {
        let is_visible = grid_position
            .copied()
            .or_else(|| {
                physical_position.and_then(|position| {
                    navigation.and_then(|navigation| navigation.world_to_cell(position.0))
                })
            })
            .is_some_and(|position| {
                crate::gameplay::world::WorldExplorationRead::from_state(exploration)
                    .dynamic_entity_is_visible(position)
            });
        if !is_visible {
            return HuntTargetCleanupState::Hidden;
        }
    }

    HuntTargetCleanupState::Valid
}

#[cfg(test)]
fn collect_invalid_reservations(world: &mut World) -> Vec<Entity> {
    let mut state = SystemState::<InvalidReservationQueries>::new(world);
    let queries = state.get(world);
    queries.collect_invalid_reservations()
}

/// Defensive cleanup guard for reservations whose target entity has been
/// despawned, become non-huntable, or whose owner no longer exists.
///
/// This is **not** the canonical ownership path for reservation teardown:
/// owner despawn flows through the `HeldByReservationOwner` `linked_spawn`
/// relationship, and domain-driven releases go through the typed worker-release
/// runtime request path at their call sites. This system only reacts to state
/// the canonical paths cannot observe directly (e.g. a hunt target
/// transitioning to `LifeState::Dead` without a synchronous release). It
/// relies on the idempotent contract of the shared release paths, so repeated
/// ticks over the same stale reservation ids are safe. Stale hunt-target
/// reservations on actively executing claimed job plans are abandoned here
/// before the shared release runtime prunes reservation ids from the plan,
/// preserving the old generic cleanup behavior for roam/need plans that can
/// safely continue once a stale reservation is dropped.
pub fn cleanup_invalid_reservations(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    queries: InvalidReservationQueries,
    mut commands: Commands,
    cleanup: InvalidReservationPlanCleanupQueries,
    mut release_requests: MessageWriter<WorkerReservationReleaseRuntimeRequest>,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ai_perf_scope(
        perf_collector,
        AI_PLANNING_CLEANUP_METRIC_GROUP,
        "cleanup_invalid_reservations",
    );
    let stale = queries.collect_invalid_reservations();
    record_ai_perf_counter(
        perf_collector,
        AI_PLANNING_CLEANUP_METRIC_GROUP,
        "stale_reservations_total",
        stale.len() as u64,
    );
    if stale.is_empty() {
        return;
    }
    let navigation = queries.navigation.iter().next();
    let stale_hidden_hunt_target_reservations: HashSet<_> = queries
        .reservations
        .iter()
        .filter_map(|(reservation, _, target, details, state)| {
            (state.is_active()
                && details.purpose == reservation_purposes::HUNT_TARGET
                && target.is_some_and(|target| {
                    hunt_target_cleanup_state(
                        queries.exploration.as_deref(),
                        navigation,
                        &queries.wildlife,
                        &queries.wildlife_registry,
                        target.target(),
                    ) == HuntTargetCleanupState::Hidden
                })
                && stale.contains(&reservation))
            .then_some(reservation)
        })
        .collect();
    for (citizen, intention, plan) in &cleanup.citizens {
        if !matches!(intention, CurrentIntention::ExecuteSettlementJob(_))
            || !plan
                .reservations()
                .iter()
                .any(|reservation| stale_hidden_hunt_target_reservations.contains(reservation))
        {
            continue;
        }
        abandon_current_activity_plan(
            &mut commands,
            citizen,
            plan,
            JobLifecycle::Blocked,
            &cleanup.inventories,
            &cleanup.job_lifecycles,
            &cleanup.claimed_jobs,
        );
    }
    release_requests.write(WorkerReservationReleaseRuntimeRequest::from_reservations(
        &stale,
    ));
}

pub fn clear_invalid_activity_plans(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut commands: Commands,
    citizens: Query<(Entity, &CurrentIntention, &CurrentActivityPlan), With<Citizen>>,
    validation: ActivityPlanValidationQueries,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ai_perf_scope(
        perf_collector,
        AI_PLANNING_CLEANUP_METRIC_GROUP,
        "clear_invalid_activity_plans",
    );
    let mut invalid_reservation_plans_total = 0;
    let mut owner_mismatch_plans_total = 0;
    let mut missing_job_plans_total = 0;
    let mut invalid_job_state_plans_total = 0;

    for (citizen, intention, plan) in &citizens {
        let reservations_valid = plan.reservations().iter().all(|reservation| {
            validation
                .reservations
                .get(*reservation)
                .is_ok_and(|state| state.is_active())
        });
        if !reservations_valid {
            invalid_reservation_plans_total += 1;
            abandon_current_activity_plan(
                &mut commands,
                citizen,
                plan,
                JobLifecycle::Blocked,
                &validation.inventories,
                &validation.job_lifecycles,
                &validation.claimed_jobs,
            );
            continue;
        }

        let owner_matches = match (*intention, plan.owner_ref()) {
            (CurrentIntention::ExecuteSettlementJob(job), owner) => owner.contains_job(job),
            (CurrentIntention::SatisfyNeed(need), ActivityPlanOwner::Need(plan_need)) => {
                need == *plan_need
            }
            (CurrentIntention::AvoidDanger, ActivityPlanOwner::AvoidDanger) => true,
            (CurrentIntention::Roam, ActivityPlanOwner::Roam) => true,
            _ => false,
        };

        if !owner_matches {
            owner_mismatch_plans_total += 1;
            abandon_current_activity_plan(
                &mut commands,
                citizen,
                plan,
                JobLifecycle::Blocked,
                &validation.inventories,
                &validation.job_lifecycles,
                &validation.claimed_jobs,
            );
            continue;
        }

        let mut missing_owned_job = false;
        let mut invalid_owned_job_state = false;
        for job in plan.owned_jobs() {
            let Ok((lifecycle, claimed_by)) = validation.jobs.get(job) else {
                missing_owned_job = true;
                break;
            };

            if plan.is_job_completed(job) {
                if *lifecycle != JobLifecycle::Completed || claimed_by.is_some() {
                    invalid_owned_job_state = true;
                    break;
                }
            } else {
                let worker_matches =
                    claimed_by.is_some_and(|claimed_by| claimed_by.worker() == citizen);
                if lifecycle.is_terminal() || !worker_matches {
                    invalid_owned_job_state = true;
                    break;
                }
            }
        }

        if missing_owned_job {
            missing_job_plans_total += 1;
            abandon_current_activity_plan(
                &mut commands,
                citizen,
                plan,
                JobLifecycle::Blocked,
                &validation.inventories,
                &validation.job_lifecycles,
                &validation.claimed_jobs,
            );
            continue;
        }

        if invalid_owned_job_state {
            invalid_job_state_plans_total += 1;
            abandon_current_activity_plan(
                &mut commands,
                citizen,
                plan,
                JobLifecycle::Blocked,
                &validation.inventories,
                &validation.job_lifecycles,
                &validation.claimed_jobs,
            );
        }
    }

    record_ai_perf_counter(
        perf_collector,
        AI_PLANNING_CLEANUP_METRIC_GROUP,
        "invalid_reservation_plans_total",
        invalid_reservation_plans_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_PLANNING_CLEANUP_METRIC_GROUP,
        "owner_mismatch_plans_total",
        owner_mismatch_plans_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_PLANNING_CLEANUP_METRIC_GROUP,
        "missing_job_plans_total",
        missing_job_plans_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_PLANNING_CLEANUP_METRIC_GROUP,
        "invalid_job_state_plans_total",
        invalid_job_state_plans_total,
    );
}

/// Defensive cleanup guard that reconciles a citizen's `HeldReservations`
/// collection against their `CurrentActivityPlan`.
///
/// This system does not own reservation teardown: the canonical authority is
/// the typed reservation-release runtime request path at the points where a
/// plan is abandoned, a worker dies, or an activity finishes. This guard only
/// catches the residual case where a plan has been dropped or replaced without
/// the matching release happening in the same command queue. Both the
/// `HeldReservations` removal and the downstream runtime release processor are
/// idempotent, so running this system on an already-consistent citizen is a
/// no-op.
pub fn release_stale_worker_reservations(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut commands: Commands,
    mut release_requests: MessageWriter<WorkerReservationReleaseRuntimeRequest>,
    citizens: Query<
        (
            Entity,
            &LifeState,
            Option<&CurrentActivityPlan>,
            Option<&HeldReservations>,
        ),
        With<Citizen>,
    >,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ai_perf_scope(
        perf_collector,
        AI_PLANNING_CLEANUP_METRIC_GROUP,
        "release_stale_worker_reservations",
    );
    let mut stale = Vec::new();
    let mut cleared_workers_total = 0;
    for (citizen, life_state, plan, held_reservations) in &citizens {
        let Some(held_reservations) = held_reservations else {
            continue;
        };

        let should_clear_all = *life_state != LifeState::Alive || plan.is_none();
        let expected = plan.map(CurrentActivityPlan::reservations);
        for reservation in held_reservations.iter() {
            if should_clear_all || expected.is_some_and(|expected| !expected.contains(&reservation))
            {
                stale.push(reservation);
            }
        }
        if should_clear_all {
            commands.entity(citizen).remove::<HeldReservations>();
            cleared_workers_total += 1;
        }
    }

    record_ai_perf_counter(
        perf_collector,
        AI_PLANNING_CLEANUP_METRIC_GROUP,
        "stale_worker_reservations_total",
        stale.len() as u64,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_PLANNING_CLEANUP_METRIC_GROUP,
        "cleared_workers_total",
        cleared_workers_total,
    );
    if stale.is_empty() {
        return;
    }
    release_requests.write(WorkerReservationReleaseRuntimeRequest::from_reservations(
        &stale,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::ai::recovery::on_replace_current_intention;
    use crate::gameplay::economy::EconomyPlugin;
    use crate::gameplay::testing::fixtures::SettlementFixtureBuilder;
    use crate::gameplay::testing::harness::ScheduledAppBuilder;
    use crate::gameplay::world::WorldPlugin;
    use crate::prelude::{SettlementId, enable_strict_ecs_error_handler, test_id};

    #[derive(Resource, Default)]
    struct PlanReservationProbe(Vec<Entity>);

    #[derive(Resource, Default)]
    struct HeldReservationProbe(Vec<Entity>);

    fn add_reservation_release_runtime(app: &mut App) {
        app.add_message::<WorkerReservationReleaseRuntimeRequest>();
    }

    fn record_plan_reservations(
        plans: Query<&CurrentActivityPlan, With<Citizen>>,
        mut probe: ResMut<PlanReservationProbe>,
    ) {
        probe.0 = plans
            .iter()
            .next()
            .map(|plan| plan.reservations().to_vec())
            .unwrap_or_default();
    }

    fn record_held_reservations(
        held: Query<&HeldReservations, With<Citizen>>,
        mut probe: ResMut<HeldReservationProbe>,
    ) {
        probe.0 = held.iter().flat_map(|held| held.iter()).collect();
    }

    fn reservation_released(world: &World, reservation: Entity) -> bool {
        !world.entities().contains(reservation)
            || world
                .get::<ReservationState>(reservation)
                .is_some_and(|state| !state.is_active())
    }

    #[test]
    fn clear_invalid_activity_plans_keeps_valid_multi_job_owner_plans() {
        let mut app = App::new();
        app.add_systems(Update, clear_invalid_activity_plans);

        let citizen = app.world_mut().spawn((Citizen, Inventory::default())).id();
        let first_job = app
            .world_mut()
            .spawn((
                SettlementJob,
                JobLifecycle::Claimed,
                ClaimedByWorker(citizen),
            ))
            .id();
        let second_job = app
            .world_mut()
            .spawn((
                SettlementJob,
                JobLifecycle::Claimed,
                ClaimedByWorker(citizen),
            ))
            .id();
        let owner = ActivityPlanOwner::session([first_job, second_job]);
        app.world_mut().entity_mut(citizen).insert((
            CurrentIntention::ExecuteSettlementJob(first_job),
            CurrentActivityPlan::new(owner.clone(), vec![]),
        ));

        app.update();

        let citizen_ref = app.world().entity(citizen);
        assert_eq!(
            citizen_ref.get::<CurrentIntention>(),
            Some(&CurrentIntention::ExecuteSettlementJob(first_job))
        );
        assert_eq!(
            citizen_ref
                .get::<CurrentActivityPlan>()
                .expect("valid session plan should remain")
                .owner(),
            owner
        );
    }

    #[test]
    fn cleanup_invalid_reservations_after_execution_despawns_invalid_hunt_targets() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.init_resource::<WildlifeSpeciesRegistry>();
        add_reservation_release_runtime(&mut app);
        app.add_systems(
            Update,
            (
                cleanup_invalid_reservations,
                process_worker_reservation_release_runtime_requests,
                ApplyDeferred,
            )
                .chain(),
        );

        let owner = app.world_mut().spawn_empty().id();
        let target = app
            .world_mut()
            .spawn((
                Wildlife,
                WildlifeSpeciesId::from_authored_key("deer"),
                LifeState::Dead,
                GridPosition::new(2, 3),
            ))
            .id();
        let reservation = app
            .world_mut()
            .spawn((
                ResourceReservation,
                HeldByReservationOwner(owner),
                ReservesTarget(target),
                Reservation {
                    resource: test_id("raw_fish"),
                    amount: 1,
                    kind: ReservationKind::Source,
                    purpose: reservation_purposes::HUNT_TARGET,
                },
            ))
            .id();

        app.update();

        assert!(reservation_released(app.world(), reservation));
    }

    #[test]
    fn cleanup_invalid_reservations_clears_reservation_when_target_is_despawned() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.init_resource::<WildlifeSpeciesRegistry>();
        add_reservation_release_runtime(&mut app);
        app.add_systems(
            Update,
            (
                cleanup_invalid_reservations,
                process_worker_reservation_release_runtime_requests,
                ApplyDeferred,
            )
                .chain(),
        );

        let owner = app.world_mut().spawn_empty().id();
        let target = app.world_mut().spawn_empty().id();
        let reservation = spawn_reservation(&mut app, owner, target);

        app.world_mut().despawn(target);
        app.world_mut().flush();
        assert!(app.world().get_entity(target).is_err());
        let reservation_ref = app.world().entity(reservation);
        assert!(!reservation_ref.contains::<ReservesTarget>());
        let stale = collect_invalid_reservations(app.world_mut());
        assert_eq!(stale, vec![reservation]);
        app.update();

        assert!(reservation_released(app.world(), reservation));
        assert!(
            app.world()
                .get::<HeldReservations>(owner)
                .is_none_or(|held| !held.contains(reservation))
        );
    }

    #[test]
    fn cleanup_invalid_reservations_clears_reservation_when_timber_tree_depletion_despawns_facet() {
        let mut app = ScheduledAppBuilder::new()
            .with_plugins((WorldPlugin, EconomyPlugin))
            .build();
        enable_strict_ecs_error_handler(&mut app);
        app.init_resource::<WildlifeSpeciesRegistry>();
        add_reservation_release_runtime(&mut app);
        app.add_systems(
            Update,
            (
                cleanup_invalid_reservations,
                process_worker_reservation_release_runtime_requests,
                ApplyDeferred,
            )
                .chain(),
        );

        let (owner, facet) = {
            let world = app.world_mut();
            let owner = world.spawn_empty().id();
            let mut fixture =
                SettlementFixtureBuilder::new(world, SettlementId::new(404), "Cleanup Trees");
            let tree = fixture.authored_resource_node(GridPosition::new(3, 2), "timber_tree", 1);
            let facet = world
                .get::<crate::gameplay::world::HarvestFacets>(tree)
                .and_then(|facets| facets.first())
                .expect("timber tree should expose a harvest facet");
            (owner, facet)
        };
        let reservation = spawn_reservation(&mut app, owner, facet);

        app.world_mut()
            .entity_mut(facet)
            .insert(ResourceNodeStock::new(test_id("wood_logs"), 0));
        app.update();

        assert!(app.world().get_entity(facet).is_err());
        let stale = collect_invalid_reservations(app.world_mut());
        assert_eq!(stale, vec![reservation]);

        app.update();

        assert!(reservation_released(app.world(), reservation));
        assert!(
            app.world()
                .get::<HeldReservations>(owner)
                .is_none_or(|held| !held.contains(reservation))
        );
    }

    #[test]
    fn cleanup_invalid_reservations_flushes_before_plan_validation() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.init_resource::<WildlifeSpeciesRegistry>();
        app.init_resource::<PlanReservationProbe>();
        add_reservation_release_runtime(&mut app);
        app.add_systems(
            Update,
            (
                cleanup_invalid_reservations,
                ApplyDeferred,
                process_worker_reservation_release_runtime_requests,
                ApplyDeferred,
                clear_invalid_activity_plans,
                record_plan_reservations,
            )
                .chain(),
        );

        let citizen = app
            .world_mut()
            .spawn((Citizen, LifeState::Alive, CurrentIntention::Roam))
            .id();
        let target = app.world_mut().spawn_empty().id();
        let reservation = spawn_reservation(&mut app, citizen, target);
        let plan = CurrentActivityPlan::new(ActivityPlanOwner::Roam, vec![])
            .with_reservations(vec![reservation]);
        app.world_mut().entity_mut(citizen).insert(plan);

        app.world_mut().despawn(target);
        app.world_mut().flush();

        app.update();

        let citizen_ref = app.world().entity(citizen);
        assert_eq!(
            app.world().resource::<PlanReservationProbe>().0,
            Vec::<Entity>::new()
        );
        assert_eq!(
            citizen_ref.get::<CurrentIntention>(),
            Some(&CurrentIntention::Roam)
        );
        assert!(
            citizen_ref
                .get::<CurrentActivityPlan>()
                .is_some_and(|plan| plan.reservations().is_empty())
        );
        assert!(reservation_released(app.world(), reservation));
        assert!(citizen_ref.get::<HeldReservations>().is_none());
    }

    fn spawn_reservation(app: &mut App, owner: Entity, target: Entity) -> Entity {
        app.world_mut()
            .spawn((
                ResourceReservation,
                HeldByReservationOwner(owner),
                ReservesTarget(target),
                Reservation {
                    resource: test_id("raw_fish"),
                    amount: 1,
                    kind: ReservationKind::Source,
                    purpose: crate::gameplay::economy::test_reservation_purpose(
                        "public_storage_source",
                    ),
                },
            ))
            .id()
    }

    #[test]
    fn owner_despawn_linked_spawn_tears_down_held_reservations() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);

        let owner = app.world_mut().spawn_empty().id();
        let target = app.world_mut().spawn_empty().id();
        let reservation = spawn_reservation(&mut app, owner, target);

        app.world_mut().despawn(owner);
        app.update();

        assert!(reservation_released(app.world(), reservation));
    }

    #[test]
    fn explicit_reservation_despawn_does_not_duplicate_structural_teardown() {
        let mut app = App::new();
        // Any duplicate despawn command on an already-gone entity would surface as a
        // command handler error under the strict handler.
        enable_strict_ecs_error_handler(&mut app);

        let owner = app.world_mut().spawn_empty().id();
        let target = app.world_mut().spawn_empty().id();
        let reservation = spawn_reservation(&mut app, owner, target);

        app.world_mut().despawn(reservation);
        app.update();

        assert!(reservation_released(app.world(), reservation));
        // Owner is still alive and its HeldReservations collection has been cleaned up
        // by the relationship's on_replace hook.
        assert!(app.world().entities().contains(owner));
        assert!(
            app.world()
                .get::<HeldReservations>(owner)
                .is_none_or(|held| held.iter().next().is_none())
        );
    }

    #[test]
    fn owner_despawn_with_multiple_held_reservations_clears_all_of_them() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);

        let owner = app.world_mut().spawn_empty().id();
        let target_a = app.world_mut().spawn_empty().id();
        let target_b = app.world_mut().spawn_empty().id();
        let reservation_a = spawn_reservation(&mut app, owner, target_a);
        let reservation_b = spawn_reservation(&mut app, owner, target_b);

        app.world_mut().despawn(owner);
        app.update();

        assert!(reservation_released(app.world(), reservation_a));
        assert!(reservation_released(app.world(), reservation_b));
    }

    #[test]
    fn release_reservations_is_idempotent_for_already_gone_entities() {
        let mut app = App::new();
        // Under the strict error handler, any duplicate despawn command
        // would surface as a panic, pinpointing the regression. Because
        // `release_reservations` goes through `World::try_despawn`, it must
        // also avoid emitting Bevy's default despawn warning for entities
        // that no longer exist.
        enable_strict_ecs_error_handler(&mut app);

        let owner = app.world_mut().spawn_empty().id();
        let target = app.world_mut().spawn_empty().id();
        let reservation = spawn_reservation(&mut app, owner, target);

        // First release performs the real teardown.
        release_reservations(app.world_mut(), &[reservation]);
        assert!(reservation_released(app.world(), reservation));
        assert!(
            app.world()
                .get::<HeldReservations>(owner)
                .is_none_or(|held| held.iter().next().is_none()),
            "canonical release should prune the owner's HeldReservations collection"
        );

        // Second release with the same stale id must be a silent no-op: the
        // reservation entity is already gone and the helper must not log,
        // panic, or schedule duplicate structural edits.
        release_reservations(app.world_mut(), &[reservation]);
        assert!(app.world().entities().contains(owner));
    }

    #[test]
    fn release_reservations_handles_mixed_live_and_already_gone_entities() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);

        let owner = app.world_mut().spawn_empty().id();
        let target_a = app.world_mut().spawn_empty().id();
        let target_b = app.world_mut().spawn_empty().id();
        let reservation_a = spawn_reservation(&mut app, owner, target_a);
        let reservation_b = spawn_reservation(&mut app, owner, target_b);

        // Tear down `reservation_a` via the relationship's linked_spawn
        // machinery so that a subsequent release call receives a stale id.
        app.world_mut().despawn(reservation_a);
        assert!(reservation_released(app.world(), reservation_a));

        // Mixed batch: one entry is already gone (should no-op), the other
        // is live (must be despawned by this call).
        release_reservations(app.world_mut(), &[reservation_a, reservation_b]);

        assert!(reservation_released(app.world(), reservation_a));
        assert!(reservation_released(app.world(), reservation_b));
        assert!(app.world().entities().contains(owner));
        assert!(
            app.world()
                .get::<HeldReservations>(owner)
                .is_none_or(|held| held.iter().next().is_none())
        );
    }

    #[test]
    fn release_reservations_after_owner_despawn_is_a_noop_guard() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);

        let owner = app.world_mut().spawn_empty().id();
        let target = app.world_mut().spawn_empty().id();
        let reservation = spawn_reservation(&mut app, owner, target);

        // Canonical owner-driven teardown: linked_spawn despawns the
        // reservation immediately when the owner goes away.
        app.world_mut().despawn(owner);
        assert!(reservation_released(app.world(), reservation));

        // A defensive guard path that later tries to release the same
        // reservation must not double-despawn or reach the plan bookkeeping
        // for the dead owner. This is the exact shape the cleanup systems in
        // this module rely on when they observe reactions one tick late.
        release_reservations(app.world_mut(), &[reservation]);
    }

    #[test]
    fn release_stale_worker_reservations_clears_reservations_without_active_plan() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        add_reservation_release_runtime(&mut app);
        app.add_systems(
            Update,
            (
                release_stale_worker_reservations,
                process_worker_reservation_release_runtime_requests,
                ApplyDeferred,
            )
                .chain(),
        );

        let citizen = app.world_mut().spawn((Citizen, LifeState::Alive)).id();
        let target = app.world_mut().spawn_empty().id();
        let reservation = spawn_reservation(&mut app, citizen, target);

        assert!(
            app.world()
                .get::<HeldReservations>(citizen)
                .is_some_and(|held| held.contains(reservation))
        );

        app.update();

        assert!(reservation_released(app.world(), reservation));
        assert!(app.world().get::<HeldReservations>(citizen).is_none());
    }

    #[test]
    fn invalid_plan_cleanup_followed_by_stale_release_cleans_live_reservations() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        add_reservation_release_runtime(&mut app);
        app.add_observer(on_replace_current_intention).add_systems(
            Update,
            (
                clear_invalid_activity_plans,
                release_stale_worker_reservations,
                process_worker_reservation_release_runtime_requests,
                ApplyDeferred,
            )
                .chain(),
        );

        let stale_job = app.world_mut().spawn_empty().id();
        let citizen = app
            .world_mut()
            .spawn((Citizen, LifeState::Alive, CurrentIntention::Roam))
            .id();
        let target = app.world_mut().spawn_empty().id();
        let reservation = spawn_reservation(&mut app, citizen, target);
        let stale_plan = CurrentActivityPlan::new(ActivityPlanOwner::Job(stale_job), vec![])
            .with_reservations(vec![reservation]);
        app.world_mut().entity_mut(citizen).insert(stale_plan);

        app.update();
        // The stale plan is abandoned via deferred commands on the first
        // update, so the stale reservation release runs on the next tick.
        app.update();

        let citizen_ref = app.world().entity(citizen);
        assert_eq!(
            citizen_ref.get::<CurrentIntention>(),
            Some(&CurrentIntention::Idle)
        );
        assert!(!citizen_ref.contains::<CurrentActivityPlan>());
        assert!(reservation_released(app.world(), reservation));
        assert!(citizen_ref.get::<HeldReservations>().is_none());
    }

    #[test]
    fn invalid_plan_cleanup_flushes_before_stale_release_when_explicitly_ordered() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.init_resource::<HeldReservationProbe>()
            .add_message::<WorkerReservationReleaseRuntimeRequest>()
            .add_observer(on_replace_current_intention)
            .add_systems(
                Update,
                (
                    clear_invalid_activity_plans,
                    ApplyDeferred,
                    release_stale_worker_reservations,
                    process_worker_reservation_release_runtime_requests,
                    ApplyDeferred,
                    record_held_reservations,
                )
                    .chain(),
            );

        let stale_job = app.world_mut().spawn_empty().id();
        let citizen = app
            .world_mut()
            .spawn((Citizen, LifeState::Alive, CurrentIntention::Roam))
            .id();
        let target = app.world_mut().spawn_empty().id();
        let reservation = spawn_reservation(&mut app, citizen, target);
        let stale_plan = CurrentActivityPlan::new(ActivityPlanOwner::Job(stale_job), vec![])
            .with_reservations(vec![reservation]);
        app.world_mut().entity_mut(citizen).insert(stale_plan);

        app.update();

        let citizen_ref = app.world().entity(citizen);
        assert_eq!(
            app.world().resource::<HeldReservationProbe>().0,
            Vec::<Entity>::new()
        );
        assert_eq!(
            citizen_ref.get::<CurrentIntention>(),
            Some(&CurrentIntention::Idle)
        );
        assert!(!citizen_ref.contains::<CurrentActivityPlan>());
        assert!(reservation_released(app.world(), reservation));
        assert!(citizen_ref.get::<HeldReservations>().is_none());
    }

    #[test]
    fn stale_worker_reservation_release_flushes_before_followup_systems() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.init_resource::<HeldReservationProbe>()
            .add_message::<WorkerReservationReleaseRuntimeRequest>()
            .add_systems(
                Update,
                (
                    release_stale_worker_reservations,
                    process_worker_reservation_release_runtime_requests,
                    ApplyDeferred,
                    record_held_reservations,
                )
                    .chain(),
            );

        let citizen = app.world_mut().spawn((Citizen, LifeState::Alive)).id();
        let target = app.world_mut().spawn_empty().id();
        let reservation = spawn_reservation(&mut app, citizen, target);

        app.update();

        assert_eq!(
            app.world().resource::<HeldReservationProbe>().0,
            Vec::<Entity>::new()
        );
        assert!(reservation_released(app.world(), reservation));
        assert!(app.world().get::<HeldReservations>(citizen).is_none());
    }

    #[test]
    fn cleanup_invalid_reservations_keeps_valid_hunt_target_reservations() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.init_resource::<WildlifeSpeciesRegistry>();
        add_reservation_release_runtime(&mut app);
        app.add_systems(
            Update,
            (
                cleanup_invalid_reservations,
                process_worker_reservation_release_runtime_requests,
                ApplyDeferred,
            )
                .chain(),
        );

        let owner = app.world_mut().spawn_empty().id();
        let target = app
            .world_mut()
            .spawn((
                Wildlife,
                WildlifeSpeciesId::from_authored_key("wild_pig"),
                LifeState::Alive,
                GridPosition::new(4, 1),
            ))
            .id();
        let reservation = app
            .world_mut()
            .spawn((
                ResourceReservation,
                HeldByReservationOwner(owner),
                ReservesTarget(target),
                Reservation {
                    resource: test_id("raw_fish"),
                    amount: 1,
                    kind: ReservationKind::Source,
                    purpose: reservation_purposes::HUNT_TARGET,
                },
            ))
            .id();

        app.update();

        assert!(!reservation_released(app.world(), reservation));
    }

    #[test]
    fn hidden_hunt_target_cleanup_abandons_claimed_plans_and_releases_reservations() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);
        app.init_resource::<WildlifeSpeciesRegistry>();
        add_reservation_release_runtime(&mut app);
        app.add_systems(
            Update,
            (
                cleanup_invalid_reservations,
                process_worker_reservation_release_runtime_requests,
                ApplyDeferred,
                clear_invalid_activity_plans,
                ApplyDeferred,
            )
                .chain(),
        );

        app.world_mut()
            .spawn((WorldMap, NavigationGrid::new(UVec2::new(8, 8), 1)));
        crate::gameplay::world::testing::exploration::discover_cells_for_tests(
            app.world_mut(),
            [GridPosition::new(3, 3)],
        );

        let citizen = app.world_mut().spawn((Citizen, LifeState::Alive)).id();
        let prey = app
            .world_mut()
            .spawn((
                Wildlife,
                WildlifeSpeciesId::from_authored_key("deer"),
                LifeState::Alive,
                GridPosition::new(3, 3),
            ))
            .id();
        let job = app
            .world_mut()
            .spawn((
                SettlementJob,
                JobKind::Hunt,
                JobSource(JobEndpoint::Entity(prey)),
                JobLifecycle::Claimed,
                ClaimedByWorker(citizen),
            ))
            .id();
        let reservation = app
            .world_mut()
            .spawn((
                ResourceReservation,
                HeldByReservationOwner(citizen),
                ReservesTarget(prey),
                Reservation {
                    resource: test_id("raw_meat"),
                    amount: 1,
                    kind: ReservationKind::Source,
                    purpose: reservation_purposes::HUNT_TARGET,
                },
            ))
            .id();
        let plan = CurrentActivityPlan::new(ActivityPlanOwner::Job(job), vec![])
            .with_reservations(vec![reservation]);
        app.world_mut()
            .entity_mut(citizen)
            .insert((CurrentIntention::ExecuteSettlementJob(job), plan));

        let citizen_ref = app.world().entity(citizen);
        assert_eq!(
            citizen_ref.get::<CurrentIntention>(),
            Some(&CurrentIntention::ExecuteSettlementJob(job))
        );
        assert!(citizen_ref.contains::<CurrentActivityPlan>());
        app.add_observer(on_replace_current_intention);

        app.update();

        let citizen_ref = app.world().entity(citizen);
        assert_eq!(
            citizen_ref.get::<CurrentIntention>(),
            Some(&CurrentIntention::Idle)
        );
        assert!(!citizen_ref.contains::<CurrentActivityPlan>());
        assert!(reservation_released(app.world(), reservation));
        assert_eq!(
            app.world().get::<JobLifecycle>(job),
            Some(&JobLifecycle::Blocked)
        );
        assert!(app.world().get::<ClaimedByWorker>(job).is_none());
    }
}
