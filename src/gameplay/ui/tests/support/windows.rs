use super::*;

pub fn set_primary_window_cursor_position(world: &mut World, cursor_position: Vec2) {
    let existing_window = {
        let mut query = world.query_filtered::<Entity, With<bevy::window::PrimaryWindow>>();
        query.iter(world).next()
    };

    if let Some(window_entity) = existing_window {
        let mut window_entity_mut = world.entity_mut(window_entity);
        let mut window = window_entity_mut.get_mut::<Window>().unwrap();
        window.resolution.set(
            DEFAULT_BOOTSTRAP_VIEWPORT_WIDTH,
            DEFAULT_BOOTSTRAP_VIEWPORT_HEIGHT,
        );
        window.set_cursor_position(Some(cursor_position));
        return;
    }

    let mut window = Window::default();
    window.resolution.set(
        DEFAULT_BOOTSTRAP_VIEWPORT_WIDTH,
        DEFAULT_BOOTSTRAP_VIEWPORT_HEIGHT,
    );
    window.set_cursor_position(Some(cursor_position));
    world.spawn((window, bevy::window::PrimaryWindow));
}

pub fn install_primary_window(world: &mut World, cursor_position: Vec2) {
    set_primary_window_cursor_position(world, cursor_position);
}

pub fn primary_window_entity(world: &mut World) -> Entity {
    let existing_window = {
        let mut query = world.query_filtered::<Entity, With<bevy::window::PrimaryWindow>>();
        query.iter(world).next()
    };

    if let Some(window) = existing_window {
        return window;
    }

    install_primary_window(world, Vec2::ZERO);
    world
        .query_filtered::<Entity, With<bevy::window::PrimaryWindow>>()
        .single(world)
        .unwrap()
}

pub fn primary_window_size(world: &mut World) -> Vec2 {
    let window_entity = primary_window_entity(world);
    let window = world.get::<Window>(window_entity).unwrap();
    Vec2::new(window.width(), window.height())
}

pub fn press_primary_mouse_button(world: &mut World) {
    world
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
}
