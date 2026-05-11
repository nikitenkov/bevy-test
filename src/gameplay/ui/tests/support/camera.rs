use super::*;

pub fn prepare_world_camera_for_cursor_rays(world: &mut World) {
    let theme = authored_ui_theme(world);
    let window_size = primary_window_size(world);
    let viewport_origin = play_viewport_logical_origin(&theme);
    let viewport_size = play_viewport_logical_size(window_size, &theme);
    let camera_entity = world
        .query_filtered::<Entity, With<WorldCamera>>()
        .single(world)
        .unwrap();
    let transform = *world.get::<Transform>(camera_entity).unwrap();

    world
        .entity_mut(camera_entity)
        .insert(GlobalTransform::from(transform));

    let clip_from_view = {
        let mut projection = world.get_mut::<Projection>(camera_entity).unwrap();
        projection.update(viewport_size.x, viewport_size.y);
        projection.get_clip_from_view()
    };

    let mut camera = world.get_mut::<Camera>(camera_entity).unwrap();
    camera.viewport = Some(Viewport {
        physical_position: viewport_origin.as_uvec2(),
        physical_size: viewport_size.as_uvec2(),
        ..default()
    });
    camera.computed.target_info = Some(bevy::camera::RenderTargetInfo {
        physical_size: window_size.as_uvec2(),
        scale_factor: 1.0,
    });
    camera.computed.clip_from_view = clip_from_view;
}
