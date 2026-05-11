use super::*;

pub struct UiInteractionDriver<'a> {
    app: &'a mut App,
}

impl<'a> UiInteractionDriver<'a> {
    pub fn new(app: &'a mut App) -> Self {
        Self { app }
    }

    pub fn world(&self) -> &World {
        self.app.world()
    }

    pub fn world_mut(&mut self) -> &mut World {
        self.app.world_mut()
    }

    pub fn set_cursor_position(&mut self, cursor_position: Vec2) -> &mut Self {
        install_primary_window(self.app.world_mut(), cursor_position);
        prepare_world_camera_for_cursor_rays(self.app.world_mut());
        self
    }

    pub fn press_primary_mouse_button(&mut self) -> &mut Self {
        press_primary_mouse_button(self.app.world_mut());
        self
    }

    pub fn move_pointer_to(&mut self, cursor_position: Vec2) -> &mut Self {
        set_primary_window_cursor_position(self.app.world_mut(), cursor_position);
        {
            let mut driver = ScriptedPickingDriver::install(self.app);
            driver.move_mouse_to(cursor_position).run_frame();
        }
        self
    }

    pub fn hover_ui_target(&mut self, entity: Entity) -> &mut Self {
        let cursor_position = ui_node_bounds(self.app.world_mut(), entity).center();
        set_primary_window_cursor_position(self.app.world_mut(), cursor_position);
        {
            let mut driver = ScriptedPickingDriver::install(self.app);
            driver
                .move_mouse_to(cursor_position)
                .queue_pointer_hits(1.0, [(entity, 0.0)])
                .run_frame();
        }
        self
    }

    pub fn click_ui_target(&mut self, entity: Entity) -> &mut Self {
        let cursor_position = ui_node_bounds(self.app.world_mut(), entity).center();
        set_primary_window_cursor_position(self.app.world_mut(), cursor_position);
        {
            let mut driver = ScriptedPickingDriver::install(self.app);
            driver
                .move_mouse_to(cursor_position)
                .queue_pointer_hits(1.0, [(entity, 0.0)])
                .run_frame();
            driver
                .press_primary(cursor_position)
                .queue_pointer_hits(1.0, [(entity, 0.0)])
                .run_frame();
            driver
                .release_primary(cursor_position)
                .queue_pointer_hits(1.0, [(entity, 0.0)])
                .run_frame();
        }
        self
    }

    pub fn send_mouse_wheel_line(&mut self, delta_y: f32) -> &mut Self {
        let window = primary_window_entity(self.app.world_mut());
        self.app.world_mut().write_message(MouseWheel {
            unit: MouseScrollUnit::Line,
            x: 0.0,
            y: delta_y,
            window,
        });
        self
    }

    pub fn run_update_frame(&mut self) -> &mut Self {
        sync_test_relative_cursor_positions(self.app.world_mut());
        run_update_step_with_runtime_invariants(self.app);
        self.clear_frame_inputs();
        self
    }

    pub fn run_world_hover_pass(&mut self) -> &mut Self {
        crate::gameplay::ui::geometry::refresh_ui_geometry_from_world(self.app.world_mut());
        self.app
            .world_mut()
            .run_system_once(crate::gameplay::ui::camera::update_build_preview_state)
            .unwrap();
        self.app
            .world_mut()
            .run_system_once(crate::gameplay::ui::camera::update_field_designation_preview_state)
            .unwrap();
        self
    }

    pub fn run_world_click_pass(&mut self) -> &mut Self {
        crate::gameplay::ui::geometry::refresh_ui_geometry_from_world(self.app.world_mut());
        self.app
            .world_mut()
            .run_system_once(crate::gameplay::ui::camera::update_build_preview_state)
            .unwrap();
        self.app
            .world_mut()
            .run_system_once(crate::gameplay::ui::camera::update_field_designation_preview_state)
            .unwrap();
        self.app
            .world_mut()
            .run_system_once(crate::gameplay::ui::camera::apply_world_interaction_effects)
            .unwrap();
        self.clear_frame_inputs();
        self
    }

    pub fn drain_messages<M: bevy::ecs::message::Message>(&mut self) -> Vec<M> {
        drain_messages::<M>(self.app)
    }

    fn clear_frame_inputs(&mut self) {
        self.app
            .world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear();
        self.app
            .world_mut()
            .resource_mut::<UiInputCapture>()
            .clear();
    }
}

pub struct ScriptedPickingDriver<'a> {
    app: &'a mut App,
    mouse_pointer: Entity,
}

impl<'a> ScriptedPickingDriver<'a> {
    pub fn install(app: &'a mut App) -> Self {
        if !app.is_plugin_added::<bevy::picking::PickingPlugin>() {
            app.add_plugins((
                bevy::picking::PickingPlugin,
                bevy::picking::InteractionPlugin,
            ));
        }

        app.world_mut()
            .resource_mut::<bevy::picking::PickingSettings>()
            .is_window_picking_enabled = false;

        let mouse_pointer = {
            let world = app.world_mut();
            let mut query = world.query::<(Entity, &PointerId)>();
            query
                .iter(world)
                .find_map(|(entity, pointer_id)| {
                    (*pointer_id == PointerId::Mouse).then_some(entity)
                })
                .unwrap_or_else(|| {
                    world
                        .spawn((
                            PointerId::Mouse,
                            bevy::picking::pointer::PointerLocation::default(),
                            bevy::picking::pointer::PointerPress::default(),
                            PointerInteraction::default(),
                        ))
                        .id()
                })
        };

        Self { app, mouse_pointer }
    }

    pub fn world(&self) -> &World {
        self.app.world()
    }

    pub fn world_mut(&mut self) -> &mut World {
        self.app.world_mut()
    }

    pub const fn mouse_pointer(&self) -> Entity {
        self.mouse_pointer
    }

    pub fn move_mouse_to(&mut self, position: Vec2) -> &mut Self {
        self.write_pointer_input(PointerAction::Move { delta: Vec2::ZERO }, position);
        self
    }

    pub fn press_primary(&mut self, position: Vec2) -> &mut Self {
        self.write_pointer_input(PointerAction::Press(PointerButton::Primary), position);
        self
    }

    pub fn release_primary(&mut self, position: Vec2) -> &mut Self {
        self.write_pointer_input(PointerAction::Release(PointerButton::Primary), position);
        self
    }

    pub fn queue_pointer_hits(
        &mut self,
        order: f32,
        hits: impl IntoIterator<Item = (Entity, f32)>,
    ) -> &mut Self {
        let picks = hits
            .into_iter()
            .map(|(entity, depth)| (entity, HitData::new(Entity::PLACEHOLDER, depth, None, None)))
            .collect();
        self.app
            .world_mut()
            .write_message(bevy::picking::backend::PointerHits::new(
                PointerId::Mouse,
                picks,
                order,
            ));
        self
    }

    pub fn run_frame(&mut self) -> &mut Self {
        self.app.update();
        self
    }

    pub fn hover_map(&self) -> &HoverMap {
        self.app.world().resource::<HoverMap>()
    }

    pub fn previous_hover_map(&self) -> &PreviousHoverMap {
        self.app.world().resource::<PreviousHoverMap>()
    }

    pub fn pointer_interaction(&self) -> &PointerInteraction {
        self.app
            .world()
            .get::<PointerInteraction>(self.mouse_pointer)
            .unwrap()
    }

    fn write_pointer_input(&mut self, action: PointerAction, position: Vec2) {
        set_primary_window_cursor_position(self.app.world_mut(), position);
        self.app.world_mut().write_message(PointerInput {
            pointer_id: PointerId::Mouse,
            location: Location {
                target: NormalizedRenderTarget::None {
                    width: 1280,
                    height: 720,
                },
                position,
            },
            action,
        });
    }
}

fn sync_test_relative_cursor_positions(world: &mut World) {
    let cursor_position = {
        let window_entity = primary_window_entity(world);
        world
            .get::<Window>(window_entity)
            .and_then(Window::cursor_position)
    };
    let mut query = world.query_filtered::<(
        &ComputedNode,
        &bevy::ui::UiGlobalTransform,
        &mut RelativeCursorPosition,
    ), With<ScrollableHudColumn>>();

    for (computed_node, transform, mut relative_cursor) in query.iter_mut(world) {
        let Some(cursor_position) = cursor_position else {
            relative_cursor.cursor_over = false;
            relative_cursor.normalized = None;
            continue;
        };
        let cursor_over = computed_node.contains_point(*transform, cursor_position);
        relative_cursor.cursor_over = cursor_over;
        relative_cursor.normalized = cursor_over
            .then(|| computed_node.normalize_point(*transform, cursor_position))
            .flatten();
    }
}
