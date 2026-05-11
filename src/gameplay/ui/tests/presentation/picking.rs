use super::support::*;

#[derive(Resource, Default, Debug, PartialEq, Eq)]
struct PointerEventLog(Vec<&'static str>);

fn logged_pointer_target(app: &mut App) -> Entity {
    app.world_mut()
        .spawn(Pickable::default())
        .observe(|_: On<Pointer<Over>>, mut log: ResMut<PointerEventLog>| {
            log.0.push("over");
        })
        .observe(|_: On<Pointer<Press>>, mut log: ResMut<PointerEventLog>| {
            log.0.push("press");
        })
        .observe(|_: On<Pointer<Click>>, mut log: ResMut<PointerEventLog>| {
            log.0.push("click");
        })
        .observe(
            |_: On<Pointer<Release>>, mut log: ResMut<PointerEventLog>| {
                log.0.push("release");
            },
        )
        .id()
}

fn press_logged_overlap_target(app: &mut App, label: &'static str) -> Entity {
    app.world_mut()
        .spawn(Pickable::default())
        .observe(
            move |_: On<Pointer<Press>>, mut log: ResMut<PointerEventLog>| {
                log.0.push(label);
            },
        )
        .id()
}

#[test]
fn mesh_hit_selection_prefers_gameplay_targets_over_lower_priority_markers() {
    let mut world = World::new();
    let citizen = world.spawn_empty().id();
    let building = world.spawn_empty().id();
    let job = world.spawn_empty().id();
    let citizen_piece = world
        .spawn(WorldSelectionPickTarget {
            target: citizen,
            priority: WorldSelectionPriority::Citizen,
        })
        .id();
    let building_piece = world
        .spawn(WorldSelectionPickTarget {
            target: building,
            priority: WorldSelectionPriority::Building,
        })
        .id();
    let job_marker = world
        .spawn(WorldSelectionPickTarget {
            target: job,
            priority: WorldSelectionPriority::Job,
        })
        .id();

    let mut state = SystemState::<Query<&WorldSelectionPickTarget>>::new(&mut world);
    assert_eq!(
        pick_entity_from_mesh_hits(
            &state.get(&world),
            [(job_marker, 0.05), (building_piece, 0.20)]
        ),
        Some(building)
    );
    assert_eq!(
        pick_entity_from_mesh_hits(
            &state.get(&world),
            [(building_piece, 0.08), (citizen_piece, 0.24)]
        ),
        Some(citizen)
    );
}

#[test]
fn mesh_hit_selection_keeps_the_first_hit_when_priority_and_depth_tie() {
    let mut world = World::new();
    let first_building = world.spawn_empty().id();
    let second_building = world.spawn_empty().id();
    let first_piece = world
        .spawn(WorldSelectionPickTarget {
            target: first_building,
            priority: WorldSelectionPriority::Building,
        })
        .id();
    let second_piece = world
        .spawn(WorldSelectionPickTarget {
            target: second_building,
            priority: WorldSelectionPriority::Building,
        })
        .id();

    let mut state = SystemState::<Query<&WorldSelectionPickTarget>>::new(&mut world);
    assert_eq!(
        pick_entity_from_mesh_hits(
            &state.get(&world),
            [(second_piece, 0.15), (first_piece, 0.15)]
        ),
        Some(second_building)
    );
}

#[test]
fn debug_full_vision_pick_selection_does_not_discover_hidden_cells() {
    let mut world = World::new();
    world.insert_resource(crate::gameplay::world::ExplorationPresentationMode::DebugFullVision);
    let mut exploration = crate::gameplay::world::WorldExplorationState::default();
    exploration.initialize_map(UVec2::new(8, 4));
    assert!(exploration.set_cell_discovered(GridPosition::new(0, 1)));
    let discovered_revision = exploration.discovered_revision();
    let visible_revision = exploration.visible_revision();
    world.insert_resource(exploration);

    let hidden_node = world.spawn_empty().id();
    let hidden_piece = world
        .spawn(WorldSelectionPickTarget {
            target: hidden_node,
            priority: WorldSelectionPriority::Building,
        })
        .id();

    let mut state = SystemState::<Query<&WorldSelectionPickTarget>>::new(&mut world);
    assert_eq!(
        pick_entity_from_mesh_hits(&state.get(&world), [(hidden_piece, 0.15)]),
        Some(hidden_node)
    );

    let exploration = world.resource::<crate::gameplay::world::WorldExplorationState>();
    assert_eq!(exploration.discovered_revision(), discovered_revision);
    assert_eq!(exploration.visible_revision(), visible_revision);
    assert!(!exploration.is_cell_discovered(GridPosition::new(4, 1)));
    assert!(!exploration.is_cell_visible(GridPosition::new(4, 1)));
}

#[test]
fn normal_ground_picking_skips_undiscovered_resource_nodes() {
    let mut world = World::new();
    world.insert_resource(crate::gameplay::construction::test_construction_catalog());
    let node = world.spawn((ResourceNode, GridPosition::new(4, 1))).id();
    let mut exploration = crate::gameplay::world::WorldExplorationState::default();
    exploration.initialize_map(UVec2::new(8, 4));
    world.insert_resource(exploration);
    world.insert_resource(crate::gameplay::world::ExplorationPresentationMode::Normal);

    let mut state = SystemState::<
        crate::gameplay::presentation::support::GroundPickProjectionQueries,
    >::new(&mut world);
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    assert_eq!(
        pick_entity_at_ground_position(&state.get(&world), &navigation, Vec2::new(4.5, 1.5)),
        None
    );
    assert!(world.get_entity(node).is_ok());
}

#[test]
fn normal_ground_picking_skips_wildlife_outside_current_visibility() {
    let mut world = World::new();
    world.insert_resource(crate::gameplay::construction::test_construction_catalog());
    let wildlife = world
        .spawn((
            Wildlife,
            GridPosition::new(5, 2),
            WildlifeSpeciesId::from_authored_key("wild_pig"),
            LifeState::Alive,
        ))
        .id();
    let mut exploration = crate::gameplay::world::WorldExplorationState::default();
    exploration.initialize_map(UVec2::new(8, 4));
    world.insert_resource(exploration);
    world.insert_resource(crate::gameplay::world::ExplorationPresentationMode::Normal);

    let mut state = SystemState::<
        crate::gameplay::presentation::support::GroundPickProjectionQueries,
    >::new(&mut world);
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    assert_eq!(
        pick_entity_at_ground_position(&state.get(&world), &navigation, Vec2::new(5.5, 2.5)),
        None
    );
    assert!(world.get_entity(wildlife).is_ok());
}

#[test]
fn debug_full_vision_ground_picking_keeps_hidden_sources_selectable_without_discovery() {
    let mut world = World::new();
    world.insert_resource(crate::gameplay::construction::test_construction_catalog());
    let node = world.spawn((ResourceNode, GridPosition::new(4, 1))).id();
    let mut exploration = crate::gameplay::world::WorldExplorationState::default();
    exploration.initialize_map(UVec2::new(8, 4));
    let discovered_revision = exploration.discovered_revision();
    let visible_revision = exploration.visible_revision();
    world.insert_resource(exploration);
    world.insert_resource(crate::gameplay::world::ExplorationPresentationMode::DebugFullVision);

    let mut state = SystemState::<
        crate::gameplay::presentation::support::GroundPickProjectionQueries,
    >::new(&mut world);
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    assert_eq!(
        pick_entity_at_ground_position(&state.get(&world), &navigation, Vec2::new(4.5, 1.5)),
        Some(node)
    );

    let exploration = world.resource::<crate::gameplay::world::WorldExplorationState>();
    assert_eq!(exploration.discovered_revision(), discovered_revision);
    assert_eq!(exploration.visible_revision(), visible_revision);
}

#[test]
fn bootstrapped_visual_helpers_stay_out_of_the_picking_stack() {
    let mut app = bootstrapped_visual_gameplay_app();
    let world = app.world_mut();

    let ground = world
        .query_filtered::<&Pickable, With<GroundVisual>>()
        .single(world)
        .unwrap()
        .clone();
    let selection_marker = world
        .query_filtered::<&Pickable, With<SelectionMarker>>()
        .single(world)
        .unwrap()
        .clone();
    let build_preview = world
        .query_filtered::<&Pickable, With<BuildPreviewMarker>>()
        .single(world)
        .unwrap()
        .clone();

    assert_eq!(ground, Pickable::IGNORE);
    assert_eq!(selection_marker, Pickable::IGNORE);
    assert_eq!(build_preview, Pickable::IGNORE);
}

#[test]
fn bootstrapped_landmark_visual_helpers_resolve_to_real_world_targets() {
    let mut app = bootstrapped_visual_gameplay_app();
    let world = app.world_mut();
    let hut = world
        .query::<(Entity, &Building)>()
        .iter(world)
        .find_map(|(entity, building)| {
            (*building.content_id() == building_content_id("hut")).then_some(entity)
        })
        .unwrap();
    let campfire_site = world
        .query_filtered::<(Entity, &ConstructionTarget), With<ConstructionSite>>()
        .iter(world)
        .find_map(|(entity, target)| {
            (*target == ConstructionTarget(building_content_id("campfire"))).then_some(entity)
        })
        .unwrap();
    let stash = world
        .query_filtered::<Entity, With<StarterStash>>()
        .single(world)
        .unwrap();
    let settlement_position = player_settlement_position_in_world(world).unwrap();
    let nearby_resource = world
        .query_filtered::<(Entity, &GridPosition), With<ResourceNode>>()
        .iter(world)
        .min_by_key(|(_entity, position)| position.manhattan_distance(settlement_position))
        .map(|(entity, _position)| entity)
        .unwrap();

    let expected_targets = [
        (hut, WorldSelectionPriority::Building),
        (campfire_site, WorldSelectionPriority::ConstructionSite),
        (stash, WorldSelectionPriority::Building),
        (nearby_resource, WorldSelectionPriority::ResourceNode),
    ];
    let mut query = world.query::<(&LandmarkVisualPiece, &WorldSelectionPickTarget, &Pickable)>();
    for (owner, priority) in expected_targets {
        let pieces = query
            .iter(world)
            .filter(|(piece, selection_target, pickable)| {
                piece.owner == owner
                    && selection_target.target == owner
                    && selection_target.priority == priority
                    && **pickable == Pickable::default()
            })
            .count();
        assert!(pieces > 0, "expected pickable visual helpers for {owner:?}");
    }
}

#[test]
fn bootstrapped_visuals_spawn_forgiving_pick_volumes_for_small_targets() {
    let mut app = bootstrapped_visual_gameplay_app();
    let world = app.world_mut();
    let citizen_count = world
        .query_filtered::<Entity, With<Citizen>>()
        .iter(world)
        .count();
    let wildlife_count = world
        .query_filtered::<Entity, With<Wildlife>>()
        .iter(world)
        .count();
    let resource_count = world
        .query_filtered::<Entity, With<ResourceNode>>()
        .iter(world)
        .count();
    let volumes = world
        .query::<(
            &WorldSelectionPickVolume,
            &WorldSelectionPickTarget,
            &Pickable,
        )>()
        .iter(world)
        .collect::<Vec<_>>();

    assert_eq!(
        volumes.len(),
        citizen_count + wildlife_count + resource_count
    );
    assert!(volumes.iter().all(|(volume, selection_target, pickable)| {
        selection_target.target == volume.owner
            && !pickable.should_block_lower
            && pickable.is_hoverable
    }));
}

#[test]
fn scripted_pointer_input_preserves_over_press_click_release_order() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<PointerEventLog>();
    let target = logged_pointer_target(&mut app);
    let mut driver = ScriptedPickingDriver::install(&mut app);
    let pointer_position = Vec2::new(320.0, 180.0);

    driver
        .move_mouse_to(pointer_position)
        .queue_pointer_hits(0.0, [(target, 0.1)])
        .run_frame();
    driver
        .press_primary(pointer_position)
        .queue_pointer_hits(0.0, [(target, 0.1)])
        .run_frame();
    assert_eq!(
        driver
            .previous_hover_map()
            .get(&PointerId::Mouse)
            .unwrap()
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        vec![target]
    );
    driver
        .release_primary(pointer_position)
        .queue_pointer_hits(0.0, [(target, 0.1)])
        .run_frame();

    assert_eq!(
        driver
            .world()
            .resource::<bevy::picking::pointer::PointerMap>()
            .get_entity(PointerId::Mouse),
        Some(driver.mouse_pointer())
    );
    assert_eq!(
        app.world().resource::<PointerEventLog>().0,
        vec!["over", "press", "click", "release"]
    );
}

#[test]
fn ui_overlay_hits_block_lower_world_hits_in_the_scripted_picking_driver() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<PointerEventLog>();
    let world_entity = press_logged_overlap_target(&mut app, "world");
    let ui_entity = press_logged_overlap_target(&mut app, "ui");
    let pointer_position = Vec2::new(480.0, 220.0);

    let mut driver = ScriptedPickingDriver::install(&mut app);
    driver
        .move_mouse_to(pointer_position)
        .queue_pointer_hits(0.0, [(world_entity, 0.2)])
        .queue_pointer_hits(1.0, [(ui_entity, 0.05)])
        .run_frame();

    let hovered = driver.hover_map().get(&PointerId::Mouse).unwrap();
    assert!(hovered.contains_key(&ui_entity));
    assert!(!hovered.contains_key(&world_entity));
    assert_eq!(
        driver
            .pointer_interaction()
            .iter()
            .map(|(entity, _)| *entity)
            .collect::<Vec<_>>(),
        vec![ui_entity]
    );

    driver
        .press_primary(pointer_position)
        .queue_pointer_hits(0.0, [(world_entity, 0.2)])
        .queue_pointer_hits(1.0, [(ui_entity, 0.05)])
        .run_frame();

    assert_eq!(app.world().resource::<PointerEventLog>().0, vec!["ui"]);
}

#[test]
fn landmark_visual_piece_hits_resolve_to_real_targets_when_they_overlap_world_mesh_hits() {
    let mut app = bootstrapped_visual_gameplay_app();
    let hut = app
        .world_mut()
        .query_filtered::<(Entity, &Building), With<Building>>()
        .iter(app.world_mut())
        .find_map(|(entity, building)| {
            (building.content_id() == &building_content_id("hut")).then_some(entity)
        })
        .unwrap();
    let piece = app
        .world_mut()
        .query::<(Entity, &LandmarkVisualPiece)>()
        .iter(app.world_mut())
        .find_map(|(entity, helper)| (helper.owner == hut).then_some(entity))
        .unwrap();
    let lower_world_hit = app
        .world_mut()
        .spawn((
            Pickable::default(),
            WorldSelectionPickTarget {
                target: hut,
                priority: WorldSelectionPriority::Building,
            },
        ))
        .id();

    let mut driver = ScriptedPickingDriver::install(&mut app);
    driver
        .move_mouse_to(Vec2::new(640.0, 220.0))
        .queue_pointer_hits(0.0, [(lower_world_hit, 0.2)])
        .queue_pointer_hits(1.0, [(piece, 0.05)])
        .run_frame();

    let hovered = driver.hover_map().get(&PointerId::Mouse).unwrap();
    assert!(hovered.contains_key(&piece));
    assert!(!hovered.contains_key(&lower_world_hit));
    assert_eq!(
        driver
            .pointer_interaction()
            .iter()
            .map(|(entity, _)| *entity)
            .collect::<Vec<_>>(),
        vec![piece]
    );
    let interaction_hits = driver
        .pointer_interaction()
        .iter()
        .map(|(entity, hit)| (*entity, hit.depth))
        .collect::<Vec<_>>();
    let mut state = SystemState::<Query<&WorldSelectionPickTarget>>::new(driver.world_mut());
    assert_eq!(
        pick_entity_from_mesh_hits(&state.get(driver.world()), interaction_hits),
        Some(hut)
    );
}
