use super::*;
use crate::gameplay::testing::runtime::bootstrapped_gameplay_app_with_procedural_preset;
use crate::gameplay::ui::camera::procedural_opening_view_points;
use crate::gameplay::world::{SelectedStartVariantDiagnostics, preset_ids};

#[test]
fn opening_camera_frame_uses_the_authored_starter_clearing() {
    let theme = default_ui_theme();
    let points = [
        Vec2::new(53.0, 41.0),
        Vec2::new(55.5, 41.5),
        Vec2::new(56.5, 42.5),
        Vec2::new(58.5, 41.5),
    ];
    let frame = opening_camera_frame(
        &points,
        Some(GridRect::new(49, 37, 15, 10)),
        Some(MapDimensions::new(126, 89, 1)),
        play_viewport_logical_size(
            Vec2::new(
                DEFAULT_BOOTSTRAP_VIEWPORT_WIDTH,
                DEFAULT_BOOTSTRAP_VIEWPORT_HEIGHT,
            ),
            &theme,
        ),
    )
    .unwrap();

    assert!(frame.focus.x >= 53.5);
    assert!(frame.focus.x <= 59.0);
    assert!(frame.focus.y >= 41.0);
    assert!(frame.focus.y <= 43.8);
    assert!((14.5..=17.0).contains(&frame.distance));
}

#[test]
fn opening_river_view_point_uses_the_nearby_guided_river_edge() {
    let mut app = bootstrapped_gameplay_app();
    let world = app.world_mut();
    let clearing = world
        .query_filtered::<&GridRect, With<crate::gameplay::world::StarterClearing>>()
        .single(world)
        .ok()
        .copied();
    let terrain = world
        .query_filtered::<(&TerrainKind, &GridRect), With<crate::gameplay::world::TerrainFixture>>()
        .iter(world)
        .map(|(kind, rect)| (*kind, *rect))
        .collect::<Vec<_>>();

    let river_point =
        opening_river_view_point(clearing, &terrain, world.resource::<TerrainRegistry>()).unwrap();

    assert!((river_point.x - 53.5).abs() < f32::EPSILON);
    assert!((river_point.y - 48.5).abs() < f32::EPSILON);
}

#[test]
fn bootstrapped_world_camera_frames_the_starter_camp() {
    let mut app = bootstrapped_gameplay_app();
    let world = app.world_mut();
    let target_points = startup_projection_targets(world)
        .iter()
        .map(|(_, point)| point.xz())
        .collect::<Vec<_>>();
    let (min, max) = point_bounds(&target_points).unwrap();
    let target_center = (min + max) * 0.5;
    let (transform, controller) = world
        .query_filtered::<(&Transform, &RtsCameraController), With<WorldCamera>>()
        .single(world)
        .unwrap();

    assert!(controller.initialized);
    assert!(controller.focus.distance(target_center) < 5.5);
    assert!(controller.focus.x >= min.x - 0.25);
    assert!(controller.focus.x <= max.x + 3.0);
    assert!(controller.focus.y >= min.y - 0.25);
    assert!(controller.focus.y <= max.y + 1.0);
    assert!((14.5..=17.0).contains(&controller.distance));
    let focus = Vec3::new(controller.focus.x, 0.0, controller.focus.y);
    assert!((transform.translation.distance(focus) - controller.distance).abs() < 0.01);
    assert!(transform.translation.y > 0.0);
}

#[test]
fn bootstrapped_camp_exposes_world_derived_startup_projection_targets() {
    let mut app = bootstrapped_gameplay_app();
    let world = app.world_mut();
    let points = startup_projection_targets(world);
    let labels = points.iter().map(|(label, _)| *label).collect::<Vec<_>>();

    assert_eq!(labels.len(), 4);
    assert_eq!(
        labels,
        vec![
            "starter hut",
            "campfire foundation",
            "starter stash",
            "nearby resource",
        ]
    );
    assert!(
        points[3]
            .1
            .xz()
            .distance(grid_cell_center(GridPosition::new(58, 41)))
            < 0.01
    );
}

#[test]
fn procedural_opening_view_points_follow_anchor_driven_generation_diagnostics() {
    let app = bootstrapped_gameplay_app_with_procedural_preset(preset_ids::FORAGER_SHORE_V1, None);
    let diagnostics = app
        .world()
        .resource::<SelectedStartVariantDiagnostics>()
        .clone();
    let opening_frame = diagnostics
        .generation_provenance
        .as_ref()
        .and_then(|provenance| provenance.resolved_details.opening_frame.as_ref())
        .expect("procedural preset should expose opening frame detail");
    let roles = opening_frame
        .focus_anchors
        .iter()
        .map(|anchor| anchor.role.as_ref())
        .collect::<Vec<_>>();
    let points = procedural_opening_view_points(Some(&diagnostics))
        .expect("procedural preset should expose opening view points");

    assert!(roles.contains(&"starter_siting_candidate"));
    assert!(roles.contains(&"shoreline_focus"));
    assert!(roles.contains(&"corridor_approach"));
    assert!(roles.contains(&"landmark_pull"));
    assert_eq!(points.len(), opening_frame.focus_anchors.len());
}

#[test]
fn procedural_startup_camera_focuses_distinct_profiles_differently() {
    let mut forager =
        bootstrapped_gameplay_app_with_procedural_preset(preset_ids::FORAGER_SHORE_V1, None);
    let forager_world = forager.world_mut();
    let forager_points = procedural_opening_view_points(Some(
        &forager_world
            .resource::<SelectedStartVariantDiagnostics>()
            .clone(),
    ))
    .expect("forager opening points");
    let (_, forager_controller) = forager_world
        .query_filtered::<(&Transform, &RtsCameraController), With<WorldCamera>>()
        .single(forager_world)
        .unwrap();

    let mut ridge =
        bootstrapped_gameplay_app_with_procedural_preset(preset_ids::RIDGE_PUSH_V1, None);
    let ridge_world = ridge.world_mut();
    let ridge_points = procedural_opening_view_points(Some(
        &ridge_world
            .resource::<SelectedStartVariantDiagnostics>()
            .clone(),
    ))
    .expect("ridge opening points");
    let (_, ridge_controller) = ridge_world
        .query_filtered::<(&Transform, &RtsCameraController), With<WorldCamera>>()
        .single(ridge_world)
        .unwrap();

    assert_ne!(forager_points, ridge_points);
    assert!(forager_controller.focus.distance(ridge_controller.focus) > 0.5);
}

#[test]
fn opening_camera_frame_biases_seeded_landmarks_out_of_the_left_hud() {
    let mut app = bootstrapped_gameplay_app();
    let theme = app.world().resource::<UiTheme>().clone();
    let world = app.world_mut();
    let points = startup_projection_targets(world)
        .into_iter()
        .map(|(_, point)| point.xz())
        .collect::<Vec<_>>();
    let clearing = world
        .query_filtered::<&GridRect, With<crate::gameplay::world::StarterClearing>>()
        .single(world)
        .ok()
        .copied();
    let map_dimensions = world
        .query_filtered::<&MapDimensions, With<WorldMap>>()
        .single(world)
        .ok()
        .copied();
    let (min, max) = point_bounds(&points).unwrap();
    let target_center = (min + max) * 0.5;
    let frame = opening_camera_frame(
        &points,
        clearing,
        map_dimensions,
        play_viewport_logical_size(
            Vec2::new(
                DEFAULT_BOOTSTRAP_VIEWPORT_WIDTH,
                DEFAULT_BOOTSTRAP_VIEWPORT_HEIGHT,
            ),
            &theme,
        ),
    )
    .unwrap();

    assert!(frame.focus.distance(target_center) < 5.5);
    assert!(frame.focus.x >= min.x - 0.25);
    assert!(frame.focus.x <= max.x + 3.0);
    assert!(frame.focus.y >= min.y - 0.25);
    assert!(frame.focus.y <= max.y + 1.0);
    assert!((14.5..=17.0).contains(&frame.distance));
}

#[test]
fn ui_camera_renders_after_the_world_without_clearing_it() {
    let mut app = bootstrapped_gameplay_app();
    let world = app.world_mut();
    let camera = world
        .query_filtered::<&Camera, With<UiCameraMarker>>()
        .single(world)
        .unwrap();

    assert_eq!(camera.order, 1);
    assert!(matches!(camera.clear_color, ClearColorConfig::None));
}
