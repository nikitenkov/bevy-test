// Intentionally import the shared AI feature vocabulary from the private prelude.

use super::prelude::*;
use crate::gameplay::testing::performance::{AppPerformanceCollector, PerformanceCollector};

const AI_NAVIGATION_METRIC_GROUP: &str = "AiNavigation";
const DIRECT_ROUTE_SHORTCUT_DISTANCE_EPSILON: f32 = 0.001;

#[derive(Clone, Copy)]
struct RoutePlanDisposition {
    reusable: bool,
    blocked: bool,
    goal_changed: bool,
}

pub fn plan_navigation_actions(
    navigation: Query<&NavigationGrid, With<WorldMap>>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut pathfinding_runtime: Option<ResMut<crate::gameplay::world::PathfindingRuntimeContext>>,
    mut commands: Commands,
    mut abandonment: MessageWriter<PlanAbandonment>,
    mut completions: MessageWriter<MovementPrimitiveCompleted>,
    mut agents: Query<
        (
            Entity,
            &PhysicalPosition,
            &mut MoveToTarget,
            Option<&NavigationRoute>,
        ),
        With<LivingAgent>,
    >,
) {
    let Ok(navigation) = navigation.single() else {
        return;
    };
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    seed_navigation_failure_counters(perf_collector);

    for (entity, position, mut move_target, route) in &mut agents {
        let Some(start) = navigation.world_to_cell(position.0) else {
            fail_navigation_action(
                entity,
                MovementFailureReason::InvalidStart,
                perf_collector,
                &mut commands,
                &mut abandonment,
            );
            continue;
        };

        let goal_cells = movement_goal_cells(navigation, &move_target);
        if goal_cells.is_empty() {
            fail_navigation_action(
                entity,
                MovementFailureReason::DestinationInvalid,
                perf_collector,
                &mut commands,
                &mut abandonment,
            );
            continue;
        }

        if movement_target_reached(navigation, &move_target, start, &goal_cells) {
            complete_navigation_action(
                entity,
                start,
                perf_collector,
                &mut commands,
                &mut completions,
            );
            continue;
        }

        let route_plan_disposition =
            classify_route_plan(navigation, &move_target, route, &goal_cells);
        let direct_route_shortcut = route.and_then(|route| {
            better_direct_route(
                navigation,
                position.0,
                start,
                &move_target,
                route,
                &goal_cells,
                route_plan_disposition,
            )
        });
        if route_plan_disposition.reusable {
            if let Some(path) = direct_route_shortcut.as_ref() {
                move_target.mark_route_plan(path.destination().unwrap(), true);
                increment_navigation_counter(perf_collector, "actual_replans");
                commands
                    .entity(entity)
                    .insert(NavigationRoute::from_path(path, navigation.cell_size()));
                continue;
            }
            increment_navigation_counter(perf_collector, "route_reuse");
            continue;
        }

        let is_replan = route.is_some() || move_target.selected_approach().is_some();
        if is_replan {
            if route_plan_disposition.blocked {
                increment_navigation_counter(perf_collector, "blocked_route_invalidations");
            }
            if route_plan_disposition.goal_changed {
                increment_navigation_counter(perf_collector, "goal_changed_route_invalidations");
            }
        }

        if is_replan && !move_target.can_replan() {
            fail_navigation_action(
                entity,
                MovementFailureReason::ReplanLimitReached,
                perf_collector,
                &mut commands,
                &mut abandonment,
            );
            continue;
        }

        let Some(path) = direct_goal_path(navigation, start, &goal_cells)
            .or(direct_route_shortcut)
            .or_else(|| {
                navigation.find_path_to_any_with_runtime_context(
                    start,
                    &goal_cells,
                    perf_collector,
                    pathfinding_runtime.as_deref_mut(),
                )
            })
        else {
            fail_navigation_action(
                entity,
                MovementFailureReason::NoReachableApproach,
                perf_collector,
                &mut commands,
                &mut abandonment,
            );
            continue;
        };

        let Some(arrival_cell) = path.destination() else {
            fail_navigation_action(
                entity,
                MovementFailureReason::DestinationInvalid,
                perf_collector,
                &mut commands,
                &mut abandonment,
            );
            continue;
        };

        move_target.mark_route_plan(arrival_cell, is_replan);
        if is_replan {
            increment_navigation_counter(perf_collector, "actual_replans");
        } else {
            increment_navigation_counter(perf_collector, "initial_route_plans");
        }
        commands
            .entity(entity)
            .insert(NavigationRoute::from_path(&path, navigation.cell_size()));
    }
}

pub fn advance_living_agent_routes(
    time: Res<Time<Fixed>>,
    mut commands: Commands,
    mut agents: Query<
        (
            Entity,
            &mut PhysicalPosition,
            &mut PreviousPhysicalPosition,
            &NavigationLocomotion,
            &mut NavigationRoute,
        ),
        With<LivingAgent>,
    >,
) {
    let delta_secs = time.delta_secs();

    for (entity, mut position, mut previous_position, locomotion, mut route) in &mut agents {
        previous_position.0 = position.0;

        let completed =
            advance_navigation_route(&mut position.0, &mut route, locomotion.speed * delta_secs);

        if completed {
            commands.entity(entity).try_remove::<NavigationRoute>();
        }
    }
}

pub fn finalize_navigation_actions(
    navigation: Query<&NavigationGrid, With<WorldMap>>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut commands: Commands,
    mut abandonment: MessageWriter<PlanAbandonment>,
    mut completions: MessageWriter<MovementPrimitiveCompleted>,
    mut agents: Query<
        (
            Entity,
            &PhysicalPosition,
            &PreviousPhysicalPosition,
            &mut MoveToTarget,
            Has<NavigationRoute>,
        ),
        With<LivingAgent>,
    >,
) {
    const MOVEMENT_PROGRESS_EPSILON_SQUARED: f32 = 0.0001;

    let Ok(navigation) = navigation.single() else {
        return;
    };
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);

    for (entity, position, previous_position, mut move_target, has_route) in &mut agents {
        let Some(current_cell) = navigation.world_to_cell(position.0) else {
            fail_navigation_action(
                entity,
                MovementFailureReason::InvalidStart,
                perf_collector,
                &mut commands,
                &mut abandonment,
            );
            continue;
        };

        let goal_cells = movement_goal_cells(navigation, &move_target);
        if goal_cells.is_empty() {
            fail_navigation_action(
                entity,
                MovementFailureReason::DestinationInvalid,
                perf_collector,
                &mut commands,
                &mut abandonment,
            );
            continue;
        }

        if movement_target_reached(navigation, &move_target, current_cell, &goal_cells) {
            complete_navigation_action(
                entity,
                current_cell,
                perf_collector,
                &mut commands,
                &mut completions,
            );
            continue;
        }

        if !has_route {
            continue;
        }

        let moved =
            position.0.distance_squared(previous_position.0) > MOVEMENT_PROGRESS_EPSILON_SQUARED;
        let is_stuck = move_target.note_progress(moved);
        if !is_stuck {
            continue;
        }

        if move_target.can_replan() {
            increment_navigation_counter(perf_collector, "stuck_route_invalidations");
            commands.entity(entity).try_remove::<NavigationRoute>();
            continue;
        }

        fail_navigation_action(
            entity,
            MovementFailureReason::Stuck,
            perf_collector,
            &mut commands,
            &mut abandonment,
        );
    }
}

#[allow(clippy::needless_pass_by_value, clippy::type_complexity)]
pub fn settle_stationary_living_agent_positions(
    mut agents: Query<
        (&PhysicalPosition, &mut PreviousPhysicalPosition),
        (With<LivingAgent>, Without<NavigationRoute>),
    >,
) {
    for (position, mut previous_position) in &mut agents {
        previous_position.0 = position.0;
    }
}

fn complete_navigation_action(
    entity: Entity,
    approach_cell: GridPosition,
    perf_collector: Option<&PerformanceCollector>,
    commands: &mut Commands,
    completions: &mut MessageWriter<MovementPrimitiveCompleted>,
) {
    increment_navigation_counter(perf_collector, "completed_actions");
    commands
        .entity(entity)
        .try_remove::<MoveToTarget>()
        .try_remove::<NavigationRoute>();
    completions.write(MovementPrimitiveCompleted {
        agent: entity,
        approach_cell,
    });
}

fn fail_navigation_action(
    entity: Entity,
    reason: MovementFailureReason,
    perf_collector: Option<&PerformanceCollector>,
    commands: &mut Commands,
    abandonment: &mut MessageWriter<PlanAbandonment>,
) {
    record_navigation_failure(perf_collector, reason);
    commands
        .entity(entity)
        .try_remove::<MoveToTarget>()
        .try_remove::<NavigationRoute>();
    abandonment.write(PlanAbandonment {
        agent: entity,
        reason: ActivityFailureReason::Navigation(reason),
        lifecycle: JobLifecycle::Blocked,
    });
}

pub fn advance_navigation_route(
    position: &mut Vec2,
    route: &mut NavigationRoute,
    mut distance_budget: f32,
) -> bool {
    loop {
        if distance_budget <= f32::EPSILON {
            break;
        }

        let Some(target) = route.current_waypoint() else {
            break;
        };

        let to_target = target - *position;
        let distance_to_target = to_target.length();

        if distance_to_target <= f32::EPSILON {
            route.advance_waypoint();
            continue;
        }

        if distance_to_target <= distance_budget {
            *position = target;
            distance_budget -= distance_to_target;
            route.advance_waypoint();
            continue;
        }

        *position += to_target.normalize() * distance_budget;
        distance_budget = 0.0;
    }

    route.is_complete()
}

fn movement_goal_cells(
    navigation: &NavigationGrid,
    move_target: &MoveToTarget,
) -> Vec<GridPosition> {
    let destination = move_target.destination();
    if !move_target.enter_walkable_cells() {
        return navigation.interaction_cells(destination);
    }

    let mut walkable_cells = Vec::new();
    let max = destination.max_exclusive();

    for y in destination.min.y..max.y {
        for x in destination.min.x..max.x {
            let cell = GridPosition::new(x, y);
            if navigation.is_walkable(cell) {
                walkable_cells.push(cell);
            }
        }
    }

    if walkable_cells.is_empty() {
        navigation.interaction_cells(destination)
    } else {
        walkable_cells
    }
}

fn movement_target_reached(
    navigation: &NavigationGrid,
    move_target: &MoveToTarget,
    current_cell: GridPosition,
    goal_cells: &[GridPosition],
) -> bool {
    if move_target.enter_walkable_cells()
        && move_target.destination().contains(current_cell)
        && navigation.is_walkable(current_cell)
    {
        return true;
    }

    goal_cells.contains(&current_cell)
}

fn direct_goal_path(
    navigation: &NavigationGrid,
    start: GridPosition,
    goal_cells: &[GridPosition],
) -> Option<NavigationPath> {
    navigation
        .walkable_neighbors(start)
        .find_map(|(neighbor, cost)| {
            goal_cells
                .contains(&neighbor)
                .then_some(NavigationPath::from_cells(vec![start, neighbor], cost))
        })
}

fn better_direct_route(
    navigation: &NavigationGrid,
    current_position: Vec2,
    start: GridPosition,
    move_target: &MoveToTarget,
    route: &NavigationRoute,
    goal_cells: &[GridPosition],
    disposition: RoutePlanDisposition,
) -> Option<NavigationPath> {
    if !disposition.reusable || move_target.enter_walkable_cells() || goal_cells.len() <= 1 {
        return None;
    }

    let direct_path = navigation.find_direct_path_to_any(start, goal_cells)?;
    let direct_route = NavigationRoute::from_path(&direct_path, navigation.cell_size());
    let direct_distance = remaining_route_distance(current_position, &direct_route);
    let current_distance = remaining_route_distance(current_position, route);

    (direct_distance + DIRECT_ROUTE_SHORTCUT_DISTANCE_EPSILON < current_distance)
        .then_some(direct_path)
}

fn remaining_route_distance(current_position: Vec2, route: &NavigationRoute) -> f32 {
    let Some(current_waypoint) = route.current_waypoint() else {
        return 0.0;
    };

    let mut distance = current_position.distance(current_waypoint);
    let mut previous_waypoint = current_waypoint;
    for waypoint in route.remaining_waypoints().iter().copied().skip(1) {
        distance += previous_waypoint.distance(waypoint);
        previous_waypoint = waypoint;
    }
    distance
}

fn classify_route_plan(
    navigation: &NavigationGrid,
    move_target: &MoveToTarget,
    route: Option<&NavigationRoute>,
    goal_cells: &[GridPosition],
) -> RoutePlanDisposition {
    let Some(route) = route else {
        return RoutePlanDisposition {
            reusable: false,
            blocked: false,
            goal_changed: false,
        };
    };

    let selected_approach = move_target.selected_approach();
    let approach_matches_goal =
        selected_approach.is_some_and(|approach| goal_cells.contains(&approach));
    let destination_matches = selected_approach == route.destination_cell();
    let next_step_walkable = route
        .remaining_cells()
        .first()
        .is_none_or(|cell| navigation.is_walkable(*cell));

    RoutePlanDisposition {
        reusable: approach_matches_goal && destination_matches && next_step_walkable,
        blocked: !next_step_walkable,
        goal_changed: !(approach_matches_goal && destination_matches),
    }
}

fn increment_navigation_counter(perf_collector: Option<&PerformanceCollector>, counter: &str) {
    if let Some(perf_collector) = perf_collector {
        perf_collector.increment_counter(AI_NAVIGATION_METRIC_GROUP, counter);
    }
}

fn seed_navigation_failure_counters(perf_collector: Option<&PerformanceCollector>) {
    let Some(perf_collector) = perf_collector else {
        return;
    };

    for counter in [
        "failures_invalid_start",
        "failures_destination_invalid",
        "failures_no_reachable_approach",
        "failures_replan_limit_reached",
        "failures_stuck",
    ] {
        perf_collector.record_counter(AI_NAVIGATION_METRIC_GROUP, counter, 0);
    }
}

fn record_navigation_failure(
    perf_collector: Option<&PerformanceCollector>,
    reason: MovementFailureReason,
) {
    let Some(perf_collector) = perf_collector else {
        return;
    };

    let counter = match reason {
        MovementFailureReason::InvalidStart => "failures_invalid_start",
        MovementFailureReason::DestinationInvalid => "failures_destination_invalid",
        MovementFailureReason::NoReachableApproach => "failures_no_reachable_approach",
        MovementFailureReason::ReplanLimitReached => "failures_replan_limit_reached",
        MovementFailureReason::Stuck => "failures_stuck",
    };
    perf_collector.increment_counter(AI_NAVIGATION_METRIC_GROUP, counter);
}
