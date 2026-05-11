use bevy::window::PrimaryWindow;

use super::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointerScreenState {
    cursor_position: Vec2,
    over_ui_chrome: bool,
}

impl PointerScreenState {
    pub fn cursor_position(self) -> Vec2 {
        self.cursor_position
    }

    pub fn cursor_over_ui_chrome(self) -> bool {
        self.over_ui_chrome
    }

    pub fn play_viewport_eligible(self) -> bool {
        !self.over_ui_chrome
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroundPointerProjection {
    screen: PointerScreenState,
    world_position: Vec3,
}

impl GroundPointerProjection {
    pub fn play_viewport_eligible(self) -> bool {
        self.screen.play_viewport_eligible()
    }

    pub fn ground_position(self) -> Vec2 {
        Vec2::new(self.world_position.x, self.world_position.z)
    }
}

#[derive(SystemParam)]
pub struct PointerProjectionSource<'w, 's> {
    chrome_geometry: Res<'w, UiChromeGeometry>,
    window: Option<Single<'w, 's, &'static Window, With<PrimaryWindow>>>,
    camera: Option<Single<'w, 's, (&'static Camera, &'static GlobalTransform), With<WorldCamera>>>,
}

impl PointerProjectionSource<'_, '_> {
    pub fn ground_projection(self) -> Option<GroundPointerProjection> {
        let Self {
            chrome_geometry,
            window,
            camera,
        } = self;
        let screen = pointer_screen_state(window.map(Single::into_inner), &chrome_geometry)?;
        let (camera, camera_transform) = camera?.into_inner();
        project_ground_pointer(screen, camera, camera_transform)
    }
}

pub fn pointer_screen_state(
    window: Option<&Window>,
    chrome_geometry: &UiChromeGeometry,
) -> Option<PointerScreenState> {
    let cursor_position = window.and_then(Window::cursor_position)?;
    Some(PointerScreenState {
        cursor_position,
        over_ui_chrome: chrome_geometry.cursor_over_chrome(cursor_position),
    })
}

pub fn project_ground_pointer(
    screen: PointerScreenState,
    camera: &Camera,
    camera_transform: &GlobalTransform,
) -> Option<GroundPointerProjection> {
    let ray = camera
        .viewport_to_world(camera_transform, screen.cursor_position())
        .ok()?;
    let world_position = ray.plane_intersection_point(Vec3::ZERO, InfinitePlane3d::new(Vec3::Y))?;

    Some(GroundPointerProjection {
        screen,
        world_position,
    })
}

#[cfg(test)]
#[path = "../tests/camera/projection.rs"]
mod tests;
