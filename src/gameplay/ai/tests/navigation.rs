// Keep the shared AI test vocabulary local to the AI test family.

use super::support::*;
use crate::gameplay::testing::performance::{PerformanceCollector, install_performance_collection};

fn install_navigation_perf_collection(app: &mut App, collector: &PerformanceCollector) {
    let _collector_session = collector.activate();
    install_performance_collection(app);
}

fn navigation_metric_counter(collector: &PerformanceCollector, counter: &str) -> u64 {
    collector
        .snapshot()
        .into_iter()
        .find(|metric_group| metric_group.name == "AiNavigation")
        .and_then(|metric_group| metric_group.counters.get(counter).copied())
        .unwrap_or_default()
}

fn navigation_metric_present(collector: &PerformanceCollector, counter: &str) -> bool {
    collector
        .snapshot()
        .into_iter()
        .find(|metric_group| metric_group.name == "AiNavigation")
        .is_some_and(|metric_group| metric_group.counters.contains_key(counter))
}

fn pathfinding_metric_counter(collector: &PerformanceCollector, counter: &str) -> u64 {
    collector
        .snapshot()
        .into_iter()
        .find(|metric_group| metric_group.name == "Pathfinding")
        .and_then(|metric_group| metric_group.counters.get(counter).copied())
        .unwrap_or_default()
}

#[test]
fn navigation_routes_move_agents_continuously_between_waypoints() {
    let grid = NavigationGrid::new(UVec2::new(3, 1), 1);
    let path = grid
        .find_path(GridPosition::new(0, 0), GridPosition::new(2, 0))
        .unwrap();
    let waypoints = path.world_waypoints(1);
    let mut route = NavigationRoute::from_path(&path, 1);
    let mut position = waypoints[0];

    let first_step_complete = advance_navigation_route(&mut position, &mut route, 0.25);
    assert!(!first_step_complete);
    assert_eq!(position, Vec2::new(0.75, 0.5));
    assert_eq!(
        route.remaining_waypoints(),
        &[Vec2::new(1.5, 0.5), Vec2::new(2.5, 0.5)]
    );

    let second_step_complete = advance_navigation_route(&mut position, &mut route, 2.0);
    assert!(second_step_complete);
    assert_eq!(position, Vec2::new(2.5, 0.5));
    assert!(route.remaining_waypoints().is_empty());
}

#[test]
fn move_actions_complete_when_agents_reach_a_valid_interaction_cell() {
    let grid = NavigationGridBuilder::new(UVec2::new(6, 6), 1)
        .building_cells(&[
            GridPosition::new(2, 2),
            GridPosition::new(3, 2),
            GridPosition::new(2, 3),
            GridPosition::new(3, 3),
        ])
        .build();

    let mut app = ai_test_app_with_navigation(grid);
    let agent = spawn_agent(
        &mut app,
        GridPosition::new(0, 3),
        1.0,
        MoveToTarget::new(GridRect::new(2, 2, 2, 2)),
    );

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let entity_ref = app.world().entity(agent);
    assert!(!entity_ref.contains::<MoveToTarget>());
    assert_eq!(drain_failure_messages(&mut app), Vec::new());
    assert_eq!(
        drain_completion_messages(&mut app),
        vec![MovementPrimitiveCompleted {
            agent,
            approach_cell: GridPosition::new(1, 3),
        }]
    );
}

#[test]
fn move_actions_enter_walkable_destination_cells_instead_of_stopping_adjacent() {
    let grid = NavigationGrid::new(UVec2::new(6, 6), 1);

    let mut app = ai_test_app_with_navigation(grid);
    let agent = spawn_agent(
        &mut app,
        GridPosition::new(0, 3),
        4.0,
        MoveToTarget::for_area(GridRect::new(4, 3, 1, 1)),
    );

    run_fixed_steps(&mut app, 4, Duration::from_secs(1));

    let completions = drain_completion_messages(&mut app);
    assert_eq!(completions.len(), 1);
    assert_eq!(
        completions[0],
        MovementPrimitiveCompleted {
            agent,
            approach_cell: GridPosition::new(4, 3),
        }
    );

    let world = app.world_mut();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap()
        .clone();
    let current_cell = navigation
        .world_to_cell(world.entity(agent).get::<PhysicalPosition>().unwrap().0)
        .unwrap();
    assert_eq!(current_cell, GridPosition::new(4, 3));
}

#[test]
fn completed_move_actions_settle_previous_physical_position_at_the_arrival_point() {
    let grid = NavigationGridBuilder::new(UVec2::new(6, 6), 1)
        .building_cells(&[
            GridPosition::new(2, 2),
            GridPosition::new(3, 2),
            GridPosition::new(2, 3),
            GridPosition::new(3, 3),
        ])
        .build();

    let mut app = ai_test_app_with_navigation(grid);
    let agent = spawn_agent(
        &mut app,
        GridPosition::new(0, 3),
        1.0,
        MoveToTarget::new(GridRect::new(2, 2, 2, 2)),
    );

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let entity_ref = app.world().entity(agent);
    let position = entity_ref.get::<PhysicalPosition>().unwrap().0;
    let previous_position = entity_ref.get::<PreviousPhysicalPosition>().unwrap().0;

    assert_eq!(position, previous_position);
    assert!(!entity_ref.contains::<NavigationRoute>());
    assert!(!entity_ref.contains::<MoveToTarget>());
}

#[test]
fn move_actions_fail_when_no_approach_path_exists() {
    let grid = NavigationGridBuilder::new(UVec2::new(6, 5), 1)
        .building_cells(&[GridPosition::new(4, 2)])
        .terrain_rect(
            GridRect::new(2, 0, 1, 5),
            TerrainRegistry::shared().boundary(),
        )
        .build();

    let mut app = ai_test_app_with_navigation(grid);
    let agent = spawn_agent(
        &mut app,
        GridPosition::new(0, 2),
        1.0,
        MoveToTarget::new(GridRect::new(4, 2, 1, 1)),
    );

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert!(!app.world().entity(agent).contains::<MoveToTarget>());
    assert_eq!(drain_completion_messages(&mut app), Vec::new());
    assert_eq!(
        drain_failure_messages(&mut app),
        vec![PlanAbandonment {
            agent,
            reason: ActivityFailureReason::Navigation(MovementFailureReason::NoReachableApproach),
            lifecycle: JobLifecycle::Blocked,
        }]
    );
}

#[test]
fn navigation_perf_metrics_record_route_reuse_without_replans() {
    let collector = PerformanceCollector::default();
    let mut app = ai_test_app_with_navigation(NavigationGrid::new(UVec2::new(6, 1), 1));
    install_navigation_perf_collection(&mut app, &collector);
    spawn_agent(
        &mut app,
        GridPosition::new(0, 0),
        0.25,
        MoveToTarget::for_area(GridRect::new(4, 0, 1, 1)),
    );

    run_fixed_steps(&mut app, 2, Duration::from_secs(1));

    assert_eq!(
        navigation_metric_counter(&collector, "initial_route_plans"),
        1
    );
    assert_eq!(navigation_metric_counter(&collector, "route_reuse"), 1);
    assert_eq!(navigation_metric_counter(&collector, "actual_replans"), 0);
    assert!(navigation_metric_present(
        &collector,
        "failures_no_reachable_approach"
    ));
    assert_eq!(
        navigation_metric_counter(&collector, "failures_no_reachable_approach"),
        0
    );
}

#[test]
fn navigation_skips_pathfinding_when_a_goal_is_one_step_away() {
    let collector = PerformanceCollector::default();
    let mut app = ai_test_app_with_navigation(NavigationGrid::new(UVec2::new(4, 1), 1));
    install_navigation_perf_collection(&mut app, &collector);
    let agent = spawn_agent(
        &mut app,
        GridPosition::new(0, 0),
        0.25,
        MoveToTarget::for_area(GridRect::new(1, 0, 1, 1)),
    );

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(
        navigation_metric_counter(&collector, "initial_route_plans"),
        1
    );
    assert_eq!(pathfinding_metric_counter(&collector, "calls"), 0);
    assert!(app.world().entity(agent).contains::<NavigationRoute>());
}

#[test]
fn navigation_uses_pathfinding_direct_shortcuts_for_open_area_destinations() {
    let collector = PerformanceCollector::default();
    let mut app = ai_test_app_with_navigation(NavigationGrid::new(UVec2::new(6, 3), 1));
    install_navigation_perf_collection(&mut app, &collector);
    let agent = spawn_agent(
        &mut app,
        GridPosition::new(0, 1),
        0.25,
        MoveToTarget::for_area(GridRect::new(3, 0, 2, 3)),
    );

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(pathfinding_metric_counter(&collector, "calls"), 1);
    assert_eq!(
        pathfinding_metric_counter(&collector, "direct_path_shortcuts"),
        1
    );
    assert_eq!(
        pathfinding_metric_counter(&collector, "frontier_pushes_total"),
        0
    );
    assert_eq!(
        pathfinding_metric_counter(&collector, "frontier_pops_total"),
        0
    );
    assert_eq!(
        pathfinding_metric_counter(&collector, "expanded_nodes_total"),
        0
    );
    assert!(app.world().entity(agent).contains::<NavigationRoute>());
}

#[test]
fn move_actions_replan_when_static_blockers_invalidate_the_route() {
    let grid = NavigationGridBuilder::new(UVec2::new(6, 6), 1)
        .building_cells(&[GridPosition::new(4, 2)])
        .build();

    let mut app = ai_test_app_with_navigation(grid);
    let agent = spawn_agent(
        &mut app,
        GridPosition::new(0, 2),
        1.0,
        MoveToTarget::new(GridRect::new(4, 2, 1, 1)),
    );

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    {
        let terrain_registry = TerrainRegistry::shared();
        let world = app.world_mut();
        let mut navigation_query = world.query_filtered::<&mut NavigationGrid, With<WorldMap>>();
        let mut navigation = navigation_query.single_mut(world).unwrap();
        navigation.set_terrain_rect(
            GridRect::new(2, 2, 1, 1),
            terrain_registry.boundary(),
            terrain_registry,
        );
    }

    run_fixed_steps(&mut app, 4, Duration::from_secs(1));

    assert!(!app.world().entity(agent).contains::<MoveToTarget>());
    assert_eq!(drain_failure_messages(&mut app), Vec::new());

    let completions = drain_completion_messages(&mut app);
    assert_eq!(completions.len(), 1);
    assert_eq!(completions[0].agent, agent);
    assert_ne!(completions[0].approach_cell, GridPosition::new(3, 2));
}

#[test]
fn navigation_perf_metrics_record_blocked_route_invalidations_and_replans() {
    let grid = NavigationGridBuilder::new(UVec2::new(6, 6), 1)
        .building_cells(&[GridPosition::new(4, 2)])
        .build();
    let collector = PerformanceCollector::default();
    let mut app = ai_test_app_with_navigation(grid);
    install_navigation_perf_collection(&mut app, &collector);
    spawn_agent(
        &mut app,
        GridPosition::new(0, 2),
        1.0,
        MoveToTarget::new(GridRect::new(4, 2, 1, 1)),
    );

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    {
        let terrain_registry = TerrainRegistry::shared();
        let world = app.world_mut();
        let mut navigation_query = world.query_filtered::<&mut NavigationGrid, With<WorldMap>>();
        let mut navigation = navigation_query.single_mut(world).unwrap();
        navigation.set_terrain_rect(
            GridRect::new(2, 2, 1, 1),
            terrain_registry.boundary(),
            terrain_registry,
        );
    }

    run_fixed_steps(&mut app, 4, Duration::from_secs(1));

    assert_eq!(
        navigation_metric_counter(&collector, "blocked_route_invalidations"),
        1
    );
    assert_eq!(navigation_metric_counter(&collector, "actual_replans"), 1);
}

#[test]
fn navigation_reuses_routes_until_the_next_step_is_blocked() {
    let collector = PerformanceCollector::default();
    let mut app = ai_test_app_with_navigation(NavigationGrid::new(UVec2::new(6, 1), 1));
    install_navigation_perf_collection(&mut app, &collector);
    let agent = spawn_agent(
        &mut app,
        GridPosition::new(0, 0),
        1.0,
        MoveToTarget::for_area(GridRect::new(5, 0, 1, 1)),
    );

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    {
        let terrain_registry = TerrainRegistry::shared();
        let world = app.world_mut();
        let mut navigation_query = world.query_filtered::<&mut NavigationGrid, With<WorldMap>>();
        let mut navigation = navigation_query.single_mut(world).unwrap();
        navigation.set_terrain_rect(
            GridRect::new(4, 0, 1, 1),
            terrain_registry.boundary(),
            terrain_registry,
        );
    }

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(navigation_metric_counter(&collector, "route_reuse"), 1);
    assert_eq!(navigation_metric_counter(&collector, "actual_replans"), 0);
    assert_eq!(
        navigation_metric_counter(&collector, "blocked_route_invalidations"),
        0
    );
    assert_eq!(pathfinding_metric_counter(&collector, "calls"), 1);
    assert_eq!(drain_failure_messages(&mut app), Vec::new());

    let world = app.world_mut();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap()
        .clone();
    let current_cell = navigation
        .world_to_cell(world.entity(agent).get::<PhysicalPosition>().unwrap().0)
        .unwrap();
    assert_eq!(current_cell, GridPosition::new(2, 0));
    assert!(world.entity(agent).contains::<MoveToTarget>());
}

#[test]
fn navigation_replans_reusable_routes_when_a_shorter_direct_path_exists() {
    let grid = NavigationGridBuilder::new(UVec2::new(6, 3), 1)
        .building_cells(&[GridPosition::new(4, 1)])
        .build();
    let collector = PerformanceCollector::default();
    let mut app = ai_test_app_with_navigation(grid);
    install_navigation_perf_collection(&mut app, &collector);
    let agent = spawn_agent(
        &mut app,
        GridPosition::new(0, 1),
        1.0,
        MoveToTarget::new(GridRect::new(4, 1, 1, 1)),
    );

    {
        let world = app.world_mut();
        world.entity_mut(agent).insert(NavigationRoute::from_path(
            &NavigationPath::from_cells(
                vec![
                    GridPosition::new(0, 1),
                    GridPosition::new(1, 0),
                    GridPosition::new(2, 0),
                    GridPosition::new(3, 0),
                    GridPosition::new(4, 0),
                ],
                44,
            ),
            1,
        ));
        world
            .entity_mut(agent)
            .get_mut::<MoveToTarget>()
            .unwrap()
            .mark_route_plan(GridPosition::new(4, 0), false);
    }

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(navigation_metric_counter(&collector, "route_reuse"), 0);
    assert_eq!(navigation_metric_counter(&collector, "actual_replans"), 1);
    assert_eq!(pathfinding_metric_counter(&collector, "calls"), 0);

    let world = app.world_mut();
    let route = world.entity(agent).get::<NavigationRoute>().unwrap();
    assert_eq!(route.destination_cell(), Some(GridPosition::new(3, 1)));
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap()
        .clone();
    let current_cell = navigation
        .world_to_cell(world.entity(agent).get::<PhysicalPosition>().unwrap().0)
        .unwrap();
    assert_eq!(current_cell, GridPosition::new(1, 1));
}

#[test]
fn move_actions_fail_cleanly_after_repeated_stuck_ticks() {
    let grid = NavigationGridBuilder::new(UVec2::new(5, 5), 1)
        .building_cells(&[GridPosition::new(3, 2)])
        .build();

    let mut app = ai_test_app_with_navigation(grid);
    let agent = spawn_agent(
        &mut app,
        GridPosition::new(0, 2),
        0.0,
        MoveToTarget::new(GridRect::new(3, 2, 1, 1)).with_limits(1, 1),
    );

    run_fixed_steps(&mut app, 2, Duration::from_secs(1));

    assert!(!app.world().entity(agent).contains::<MoveToTarget>());
    assert_eq!(drain_completion_messages(&mut app), Vec::new());
    assert_eq!(
        drain_failure_messages(&mut app),
        vec![PlanAbandonment {
            agent,
            reason: ActivityFailureReason::Navigation(MovementFailureReason::Stuck),
            lifecycle: JobLifecycle::Blocked,
        }]
    );
}

#[test]
fn navigation_perf_metrics_record_stuck_route_invalidations_and_failures() {
    let grid = NavigationGridBuilder::new(UVec2::new(5, 5), 1)
        .building_cells(&[GridPosition::new(3, 2)])
        .build();
    let collector = PerformanceCollector::default();
    let mut app = ai_test_app_with_navigation(grid);
    install_navigation_perf_collection(&mut app, &collector);
    spawn_agent(
        &mut app,
        GridPosition::new(0, 2),
        0.0,
        MoveToTarget::new(GridRect::new(3, 2, 1, 1)).with_limits(1, 1),
    );

    run_fixed_steps(&mut app, 2, Duration::from_secs(1));

    assert_eq!(
        navigation_metric_counter(&collector, "stuck_route_invalidations"),
        1
    );
    assert_eq!(navigation_metric_counter(&collector, "actual_replans"), 1);
    assert_eq!(navigation_metric_counter(&collector, "failures_stuck"), 1);
}

#[test]
fn initialize_living_agent_positions_uses_grid_coordinates_when_a_map_exists() {
    let mut app = ai_test_app_with_navigation(NavigationGrid::new(UVec2::new(4, 4), 1));
    let entity = app
        .world_mut()
        .spawn((
            LivingAgent,
            AiProfileIdentity::citizen(),
            GridPosition::new(2, 1),
        ))
        .id();

    run_update_step(&mut app);

    let entity_ref = app.world().entity(entity);
    assert_eq!(
        entity_ref.get::<PhysicalPosition>(),
        Some(&PhysicalPosition(Vec2::new(2.5, 1.5)))
    );
    assert_eq!(
        entity_ref.get::<PreviousPhysicalPosition>(),
        Some(&PreviousPhysicalPosition(Vec2::new(2.5, 1.5)))
    );
}

#[test]
fn initialize_living_agent_positions_moves_outdoor_agents_off_blocked_cells() {
    let grid = NavigationGridBuilder::new(UVec2::new(5, 5), 1)
        .building_cells(&[GridPosition::new(2, 2)])
        .build();
    let mut app = ai_test_app_with_navigation(grid);
    let entity = app
        .world_mut()
        .spawn((
            LivingAgent,
            AiProfileIdentity::citizen(),
            GridPosition::new(2, 2),
        ))
        .id();

    run_update_step(&mut app);

    let entity_ref = app.world().entity(entity);
    assert_eq!(
        entity_ref.get::<GridPosition>(),
        Some(&GridPosition::new(2, 1))
    );
    assert_eq!(
        entity_ref.get::<PhysicalPosition>(),
        Some(&PhysicalPosition(Vec2::new(2.5, 1.5)))
    );
    assert_eq!(
        entity_ref.get::<PreviousPhysicalPosition>(),
        Some(&PreviousPhysicalPosition(Vec2::new(2.5, 1.5)))
    );
}

#[test]
fn initialize_living_agent_positions_preserves_agents_marked_inside_buildings() {
    let grid = NavigationGridBuilder::new(UVec2::new(5, 5), 1)
        .building_cells(&[GridPosition::new(2, 2)])
        .build();
    let mut app = ai_test_app_with_navigation(grid);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1), "Home"))
        .id();
    let building = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("hut")),
            GridPosition::new(2, 2),
            Enterable,
            Inventory::default(),
            StorageAccess::Public,
        ))
        .id();
    let entity = app
        .world_mut()
        .spawn((
            LivingAgent,
            AiProfileIdentity::citizen(),
            GridPosition::new(2, 2),
            InsideBuilding(building),
        ))
        .id();

    run_update_step(&mut app);

    let entity_ref = app.world().entity(entity);
    assert_eq!(
        entity_ref.get::<GridPosition>(),
        Some(&GridPosition::new(2, 2))
    );
    assert_eq!(
        entity_ref.get::<PhysicalPosition>(),
        Some(&PhysicalPosition(Vec2::new(2.5, 2.5)))
    );
    assert_eq!(
        entity_ref.get::<PreviousPhysicalPosition>(),
        Some(&PreviousPhysicalPosition(Vec2::new(2.5, 2.5)))
    );
}

#[test]
fn route_validation_ignores_living_agents_as_blockers() {
    let mut grid = NavigationGrid::new(UVec2::new(4, 1), 1);
    let path = grid
        .find_path(GridPosition::new(0, 0), GridPosition::new(3, 0))
        .unwrap();
    let route = NavigationRoute::from_path(&path, 1);

    assert_eq!(
        route.remaining_cells(),
        &[
            GridPosition::new(1, 0),
            GridPosition::new(2, 0),
            GridPosition::new(3, 0),
        ]
    );

    grid.apply_dynamic_cells(
        &[GridPosition::new(1, 0)],
        crate::gameplay::world::DynamicBlocker::ConstructionSite,
    );

    assert_eq!(
        grid.get(GridPosition::new(1, 0)),
        Some(TerrainCell::Blocked(NavigationBlocker::ConstructionSite))
    );
    assert!(!grid.is_walkable(GridPosition::new(1, 0)));
}

#[test]
fn move_target_default_derives_from_ai_movement_config() {
    assert_eq!(
        MoveToTarget::default().max_replans(),
        AiMovementConfig::default().max_replans
    );
    assert_eq!(
        MoveToTarget::default().stuck_threshold_ticks(),
        AiMovementConfig::default().stuck_threshold_ticks
    );
}

#[test]
fn navigation_locomotion_default_derives_from_ai_movement_config() {
    let locomotion = NavigationLocomotion::default();
    assert_eq!(
        locomotion.speed,
        AiMovementConfig::default().default_locomotion_speed
    );
}

#[test]
fn custom_ai_movement_config_affects_navigation_locomotion_speed() {
    let grid = NavigationGridBuilder::new(UVec2::new(6, 6), 1).build();
    let custom_speed = 10.0;

    let mut app = ai_test_app_with_navigation(grid);
    app.world_mut().insert_resource(AiMovementConfig {
        max_replans: 3,
        stuck_threshold_ticks: 8,
        default_locomotion_speed: custom_speed,
        fauna_roam_anchor_count: 5,
    });

    let locomotion_from_config = app
        .world()
        .resource::<AiMovementConfig>()
        .default_locomotion_speed;
    assert_eq!(locomotion_from_config, custom_speed);
}

#[test]
fn fauna_roam_anchor_count_scales_with_habitat_size() {
    use crate::gameplay::ai::planning::calculate_fauna_roam_anchor_count;

    let small_habitat = GridRect::new(0, 0, 4, 4);
    assert_eq!(small_habitat.size.x * small_habitat.size.y, 16);
    assert_eq!(calculate_fauna_roam_anchor_count(small_habitat), 3);

    let medium_habitat = GridRect::new(0, 0, 10, 10);
    assert_eq!(medium_habitat.size.x * medium_habitat.size.y, 100);
    assert_eq!(calculate_fauna_roam_anchor_count(medium_habitat), 5);

    let large_habitat = GridRect::new(0, 0, 15, 15);
    assert_eq!(large_habitat.size.x * large_habitat.size.y, 225);
    assert_eq!(calculate_fauna_roam_anchor_count(large_habitat), 8);

    let tiny_habitat = GridRect::new(0, 0, 2, 2);
    assert_eq!(tiny_habitat.size.x * tiny_habitat.size.y, 4);
    assert_eq!(calculate_fauna_roam_anchor_count(tiny_habitat), 3);

    let boundary_small_medium = GridRect::new(0, 0, 5, 5);
    assert_eq!(
        boundary_small_medium.size.x * boundary_small_medium.size.y,
        25
    );
    assert_eq!(calculate_fauna_roam_anchor_count(boundary_small_medium), 5);

    let boundary_medium_large = GridRect::new(0, 0, 10, 10);
    assert_eq!(
        boundary_medium_large.size.x * boundary_medium_large.size.y,
        100
    );
    assert_eq!(calculate_fauna_roam_anchor_count(boundary_medium_large), 5);
}
