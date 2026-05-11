use bevy::ecs::system::RunSystemOnce;

use super::*;
use crate::gameplay::ui::tests::support::install_primary_window;

fn viewport_test_world() -> World {
    let mut world = World::new();
    install_primary_window(&mut world, Vec2::ZERO);
    world.insert_resource(UiPlayViewportGeometry {
        bounds: HudBounds::new(Vec2::new(0.0, 24.0), Vec2::new(1280.0, 720.0)),
    });
    world.spawn((Camera3d::default(), Camera::default(), WorldCamera));
    world
}

#[test]
fn world_camera_viewport_sync_condition_runs_after_geometry_changes() {
    let mut world = viewport_test_world();
    let camera_entity = world
        .query_filtered::<Entity, With<WorldCamera>>()
        .single(&world)
        .unwrap();
    let window_entity = world
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(&world)
        .unwrap();
    let initial_viewport = {
        let window = world.get::<Window>(window_entity).unwrap();
        world
            .resource::<UiPlayViewportGeometry>()
            .camera_viewport(window)
    };
    world.get_mut::<Camera>(camera_entity).unwrap().viewport = Some(initial_viewport);
    world.clear_trackers();
    world.insert_resource(UiPlayViewportGeometry {
        bounds: HudBounds::new(Vec2::new(0.0, 36.0), Vec2::new(1280.0, 720.0)),
    });

    assert!(
        world
            .run_system_once(should_sync_world_camera_viewport)
            .unwrap()
    );
}
