use bevy::ecs::message::Messages;
use bevy::ecs::system::{RunSystemOnce, SystemState};
use bevy::input::mouse::MouseWheel;

use super::*;

#[test]
fn opening_camera_targets_are_only_cached_until_camera_initializes() {
    let mut app = App::new();
    app.insert_resource(UiFrameReadModel::default());
    app.insert_resource(crate::gameplay::construction::test_construction_catalog());
    app.insert_resource(default_ui_camera_tuning());
    app.insert_resource(UiPlayViewportGeometry {
        bounds: HudBounds::new(Vec2::ZERO, Vec2::new(1280.0, 624.0)),
    });

    let camera_entity = app
        .world_mut()
        .spawn((
            WorldCamera,
            RtsCameraController::bootstrap_placeholder(),
            Transform::default(),
        ))
        .id();
    app.world_mut()
        .spawn((WorldMap, MapDimensions::new(126, 89, 1)));
    app.world_mut()
        .spawn((StarterClearing, GridRect::new(49, 37, 15, 10)));
    app.world_mut()
        .spawn((StarterStash, GridPosition::new(54, 42)));

    app.world_mut()
        .run_system_once(cache_opening_camera_targets)
        .unwrap();

    let cached_targets = app
        .world()
        .entity(camera_entity)
        .get::<CachedOpeningCameraTargets>()
        .unwrap();
    assert_eq!(
        cached_targets.0.map_dimensions,
        Some(MapDimensions::new(126, 89, 1))
    );
    assert_eq!(
        cached_targets.0.starter_clearing,
        Some(GridRect::new(49, 37, 15, 10))
    );
    assert_eq!(
        cached_targets.0.points_of_interest,
        vec![Vec2::new(54.5, 42.5)]
    );

    app.world_mut()
        .run_system_once(initialize_rts_camera)
        .unwrap();

    let controller = app
        .world()
        .entity(camera_entity)
        .get::<RtsCameraController>()
        .unwrap();
    assert!(controller.initialized);
    assert!(
        app.world()
            .entity(camera_entity)
            .get::<CachedOpeningCameraTargets>()
            .is_none()
    );

    app.world_mut()
        .spawn((StarterStash, GridPosition::new(60, 42)));
    app.world_mut()
        .run_system_once(cache_opening_camera_targets)
        .unwrap();

    assert!(
        app.world()
            .entity(camera_entity)
            .get::<CachedOpeningCameraTargets>()
            .is_none()
    );
}

#[test]
fn opening_camera_initializes_in_a_single_update_step() {
    let mut app = App::new();
    app.insert_resource(UiFrameReadModel::default());
    app.insert_resource(crate::gameplay::construction::test_construction_catalog());
    app.insert_resource(default_ui_camera_tuning());
    app.insert_resource(UiPlayViewportGeometry {
        bounds: HudBounds::new(Vec2::ZERO, Vec2::new(1280.0, 624.0)),
    });
    app.add_systems(
        Update,
        (cache_opening_camera_targets, initialize_rts_camera)
            .chain()
            .run_if(world_camera_needs_initialization),
    );

    let camera_entity = app
        .world_mut()
        .spawn((
            WorldCamera,
            RtsCameraController::bootstrap_placeholder(),
            Transform::default(),
        ))
        .id();
    app.world_mut()
        .spawn((WorldMap, MapDimensions::new(126, 89, 1)));
    app.world_mut()
        .spawn((StarterClearing, GridRect::new(49, 37, 15, 10)));
    app.world_mut()
        .spawn((StarterStash, GridPosition::new(54, 42)));

    app.update();

    let controller = app
        .world()
        .entity(camera_entity)
        .get::<RtsCameraController>()
        .unwrap();
    assert!(controller.initialized);
    assert!(
        app.world()
            .entity(camera_entity)
            .get::<CachedOpeningCameraTargets>()
            .is_none()
    );

    // Transform must be applied immediately during initialization so that
    // `update_rts_camera` (gated on active input) does not need to run on the init frame.
    let transform = app
        .world()
        .entity(camera_entity)
        .get::<Transform>()
        .unwrap();
    assert_ne!(
        *transform,
        Transform::default(),
        "camera transform should be applied during initialization, not left at the default"
    );
}

#[test]
fn camera_input_active_is_false_with_no_input() {
    let mut world = World::new();
    world.insert_resource(ButtonInput::<KeyCode>::default());
    world.insert_resource(ButtonInput::<MouseButton>::default());
    world.insert_resource(AccumulatedMouseMotion::default());
    world.init_resource::<Messages<MouseWheel>>();
    world.insert_resource(UiChromeGeometry {
        top_bar: HudBounds::new(Vec2::ZERO, Vec2::ZERO),
        management_launcher: HudBounds::new(Vec2::ZERO, Vec2::ZERO),
        management_overlay: None,
        inspection_panel: HudBounds::new(Vec2::ZERO, Vec2::ZERO),
        summary_footer: HudBounds::new(Vec2::ZERO, Vec2::ZERO),
    });
    world.insert_resource(UiEdgeScrollMargin(50.0));

    let mut state = SystemState::<(
        Res<ButtonInput<KeyCode>>,
        Res<ButtonInput<MouseButton>>,
        Res<AccumulatedMouseMotion>,
        MessageReader<MouseWheel>,
        Option<Single<&Window, With<PrimaryWindow>>>,
        Res<UiChromeGeometry>,
        Res<UiEdgeScrollMargin>,
    )>::new(&mut world);

    let (keys, mouse_buttons, mouse_motion, mouse_wheel, window, chrome, margin) =
        state.get_mut(&mut world);
    assert!(!camera_input_active(
        keys,
        mouse_buttons,
        mouse_motion,
        mouse_wheel,
        window,
        chrome,
        margin,
    ));
}

#[test]
fn camera_input_active_is_true_with_keyboard_input() {
    let mut world = World::new();
    let mut keys = ButtonInput::<KeyCode>::default();
    keys.press(KeyCode::KeyW);
    world.insert_resource(keys);
    world.insert_resource(ButtonInput::<MouseButton>::default());
    world.insert_resource(AccumulatedMouseMotion::default());
    world.init_resource::<Messages<MouseWheel>>();
    world.insert_resource(UiChromeGeometry {
        top_bar: HudBounds::new(Vec2::ZERO, Vec2::ZERO),
        management_launcher: HudBounds::new(Vec2::ZERO, Vec2::ZERO),
        management_overlay: None,
        inspection_panel: HudBounds::new(Vec2::ZERO, Vec2::ZERO),
        summary_footer: HudBounds::new(Vec2::ZERO, Vec2::ZERO),
    });
    world.insert_resource(UiEdgeScrollMargin(50.0));

    let mut state = SystemState::<(
        Res<ButtonInput<KeyCode>>,
        Res<ButtonInput<MouseButton>>,
        Res<AccumulatedMouseMotion>,
        MessageReader<MouseWheel>,
        Option<Single<&Window, With<PrimaryWindow>>>,
        Res<UiChromeGeometry>,
        Res<UiEdgeScrollMargin>,
    )>::new(&mut world);

    let (keys, mouse_buttons, mouse_motion, mouse_wheel, window, chrome, margin) =
        state.get_mut(&mut world);
    assert!(camera_input_active(
        keys,
        mouse_buttons,
        mouse_motion,
        mouse_wheel,
        window,
        chrome,
        margin,
    ));
}

#[test]
fn camera_input_active_is_true_with_mouse_motion() {
    let mut world = World::new();
    world.insert_resource(ButtonInput::<KeyCode>::default());
    world.insert_resource(ButtonInput::<MouseButton>::default());
    world.insert_resource(AccumulatedMouseMotion {
        delta: Vec2::new(5.0, 0.0),
    });
    world.init_resource::<Messages<MouseWheel>>();
    world.insert_resource(UiChromeGeometry {
        top_bar: HudBounds::new(Vec2::ZERO, Vec2::ZERO),
        management_launcher: HudBounds::new(Vec2::ZERO, Vec2::ZERO),
        management_overlay: None,
        inspection_panel: HudBounds::new(Vec2::ZERO, Vec2::ZERO),
        summary_footer: HudBounds::new(Vec2::ZERO, Vec2::ZERO),
    });
    world.insert_resource(UiEdgeScrollMargin(50.0));

    let mut state = SystemState::<(
        Res<ButtonInput<KeyCode>>,
        Res<ButtonInput<MouseButton>>,
        Res<AccumulatedMouseMotion>,
        MessageReader<MouseWheel>,
        Option<Single<&Window, With<PrimaryWindow>>>,
        Res<UiChromeGeometry>,
        Res<UiEdgeScrollMargin>,
    )>::new(&mut world);

    let (keys, mouse_buttons, mouse_motion, mouse_wheel, window, chrome, margin) =
        state.get_mut(&mut world);
    assert!(camera_input_active(
        keys,
        mouse_buttons,
        mouse_motion,
        mouse_wheel,
        window,
        chrome,
        margin,
    ));
}

#[test]
fn exploration_debug_view_toggle_ignores_non_toggle_keys() {
    let mut app = App::new();
    let mut keys = ButtonInput::<KeyCode>::default();
    keys.press(KeyCode::KeyF);
    app.insert_resource(keys);
    app.insert_resource(crate::gameplay::world::ExplorationPresentationMode::default());

    app.world_mut()
        .run_system_once(toggle_exploration_debug_view)
        .unwrap();

    assert_eq!(
        *app.world()
            .resource::<crate::gameplay::world::ExplorationPresentationMode>(),
        crate::gameplay::world::ExplorationPresentationMode::Normal
    );
}

#[test]
fn exploration_debug_view_toggle_flips_on_just_pressed() {
    let mut app = App::new();
    app.insert_resource(ButtonInput::<KeyCode>::default());
    app.insert_resource(crate::gameplay::world::ExplorationPresentationMode::default());

    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(super::input::EXPLORATION_DEBUG_VIEW_TOGGLE_KEY);
    app.world_mut()
        .run_system_once(toggle_exploration_debug_view)
        .unwrap();
    assert_eq!(
        *app.world()
            .resource::<crate::gameplay::world::ExplorationPresentationMode>(),
        crate::gameplay::world::ExplorationPresentationMode::DebugFullVision
    );

    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(super::input::EXPLORATION_DEBUG_VIEW_TOGGLE_KEY);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .clear();
    app.world_mut()
        .run_system_once(toggle_exploration_debug_view)
        .unwrap();
    assert_eq!(
        *app.world()
            .resource::<crate::gameplay::world::ExplorationPresentationMode>(),
        crate::gameplay::world::ExplorationPresentationMode::DebugFullVision
    );

    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(super::input::EXPLORATION_DEBUG_VIEW_TOGGLE_KEY);
    app.world_mut()
        .run_system_once(toggle_exploration_debug_view)
        .unwrap();
    assert_eq!(
        *app.world()
            .resource::<crate::gameplay::world::ExplorationPresentationMode>(),
        crate::gameplay::world::ExplorationPresentationMode::Normal
    );
}

#[test]
fn exploration_debug_view_toggle_keeps_exploration_revisions_unchanged() {
    let mut app = App::new();
    app.insert_resource(ButtonInput::<KeyCode>::default());
    app.insert_resource(crate::gameplay::world::ExplorationPresentationMode::default());

    let mut exploration = crate::gameplay::world::WorldExplorationState::default();
    exploration.initialize_map(UVec2::new(8, 4));
    assert!(exploration.set_cell_discovered(GridPosition::new(0, 1)));
    assert!(exploration.set_cell_visible(GridPosition::new(0, 1)));
    let discovered_revision = exploration.discovered_revision();
    let visible_revision = exploration.visible_revision();
    app.insert_resource(exploration);

    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(super::input::EXPLORATION_DEBUG_VIEW_TOGGLE_KEY);
    app.world_mut()
        .run_system_once(toggle_exploration_debug_view)
        .unwrap();

    let exploration = app
        .world()
        .resource::<crate::gameplay::world::WorldExplorationState>();
    assert_eq!(exploration.discovered_revision(), discovered_revision);
    assert_eq!(exploration.visible_revision(), visible_revision);
    assert!(exploration.is_cell_discovered(GridPosition::new(0, 1)));
    assert!(!exploration.is_cell_discovered(GridPosition::new(4, 1)));
    assert!(!exploration.is_cell_visible(GridPosition::new(4, 1)));
}
