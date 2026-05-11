use bevy::camera::Viewport;

use bevy::window::PrimaryWindow;

use super::hud::UiSurfaceCatalog;
use super::inspection::InspectionPanelChrome;
use super::prelude::*;
use super::types::camera::UiCameraTuning;
use super::types::theme::UiTheme;

#[derive(Debug, Clone, PartialEq)]
pub struct UiGeometry {
    pub window_size: Vec2,
    pub top_bar: HudBounds,
    pub management_launcher: HudBounds,
    pub management_overlay: Option<HudBounds>,
    pub inspection_panel: HudBounds,
    pub summary_footer: HudBounds,
    pub play_viewport: HudBounds,
    pub outer_margin: f32,
    pub edge_scroll_margin: f32,
}

#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct UiChromeGeometry {
    pub top_bar: HudBounds,
    pub management_launcher: HudBounds,
    pub management_overlay: Option<HudBounds>,
    pub inspection_panel: HudBounds,
    pub summary_footer: HudBounds,
}

impl UiChromeGeometry {
    pub fn cursor_over_chrome(&self, cursor_position: Vec2) -> bool {
        self.top_bar.contains(cursor_position)
            || self.management_launcher.contains(cursor_position)
            || self
                .management_overlay
                .is_some_and(|bounds| bounds.contains(cursor_position))
            || self.inspection_panel.contains(cursor_position)
            || self.summary_footer.contains(cursor_position)
    }
}

#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct UiPlayViewportGeometry {
    pub bounds: HudBounds,
}

impl UiPlayViewportGeometry {
    pub fn origin(&self) -> Vec2 {
        self.bounds.min
    }

    pub fn size(&self) -> Vec2 {
        self.bounds.size()
    }

    pub fn camera_viewport(&self, window: &Window) -> Viewport {
        let scale = window.scale_factor();
        let origin = (self.origin() * scale).round().as_uvec2();
        let size = (self.size() * scale).round().as_uvec2();

        Viewport {
            physical_position: origin,
            physical_size: size.max(UVec2::ONE),
            ..default()
        }
    }
}

#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct UiEdgeScrollMargin(pub f32);

#[derive(SystemParam)]
pub struct UiGeometrySource<'w, 's> {
    window: Option<Single<'w, 's, &'static Window, With<PrimaryWindow>>>,
    ui_state: Res<'w, UiState>,
    management_panel: Res<'w, ManagementPanelState>,
    management_panels: Res<'w, ManagementPanelRegistry>,
    ui_surfaces: Res<'w, UiSurfaceCatalog>,
    theme: Res<'w, UiTheme>,
    camera_tuning: Res<'w, UiCameraTuning>,
}

impl UiGeometry {
    pub fn from_window(
        window: Option<&Window>,
        chrome: InspectionPanelChrome,
        management_panel: Option<&ManagementPanelState>,
        management_panels: Option<&ManagementPanelRegistry>,
        ui_surfaces: Option<&UiSurfaceCatalog>,
        theme: &UiTheme,
        camera_tuning: &UiCameraTuning,
    ) -> Self {
        let window_size = window.map_or_else(default_window_size, window_size);
        Self::from_window_size(
            window_size,
            chrome,
            management_panel,
            management_panels,
            ui_surfaces,
            theme,
            camera_tuning,
        )
    }

    pub fn from_window_size(
        window_size: Vec2,
        chrome: InspectionPanelChrome,
        management_panel: Option<&ManagementPanelState>,
        management_panels: Option<&ManagementPanelRegistry>,
        ui_surfaces: Option<&UiSurfaceCatalog>,
        theme: &UiTheme,
        camera_tuning: &UiCameraTuning,
    ) -> Self {
        let inspection_panel_layout = theme.inspection.layout(chrome);
        let management_launcher_style = theme.shell.management_launcher();
        let top_bar = HudBounds::new(
            Vec2::ZERO,
            Vec2::new(window_size.x, theme.shell.top_bar_height()),
        );
        let management_launcher = HudBounds::new(
            Vec2::new(
                theme.shell.outer_margin,
                theme.shell.management_launcher_top(),
            ),
            Vec2::new(
                theme.shell.outer_margin + management_launcher_style.width,
                theme.shell.management_launcher_top() + management_launcher_style.height,
            ),
        );
        let management_overlay = management_overlay_bounds_for(
            theme,
            window_size,
            management_panel,
            management_panels,
            ui_surfaces,
        );
        let inspection_panel = HudBounds::new(
            Vec2::new(
                window_size.x - inspection_panel_layout.width - theme.shell.outer_margin,
                theme.shell.inspection_panel_top(),
            ),
            Vec2::new(
                window_size.x - theme.shell.outer_margin,
                theme.shell.inspection_panel_top() + inspection_panel_layout.height,
            ),
        );
        let summary_footer_style = theme.shell.summary_footer();
        let summary_footer = HudBounds::new(
            Vec2::new(
                theme.shell.outer_margin,
                window_size.y - summary_footer_style.height - theme.shell.outer_margin,
            ),
            Vec2::new(
                theme.shell.outer_margin + summary_footer_style.width,
                window_size.y - theme.shell.outer_margin,
            ),
        );
        let play_viewport_origin = Vec2::new(0.0, theme.shell.top_bar_height());
        let play_viewport_size = Vec2::new(
            (window_size.x - play_viewport_origin.x).max(1.0),
            (window_size.y - play_viewport_origin.y - theme.shell.outer_margin).max(1.0),
        );

        Self {
            window_size,
            top_bar,
            management_launcher,
            management_overlay,
            inspection_panel,
            summary_footer,
            play_viewport: HudBounds::new(
                play_viewport_origin,
                play_viewport_origin + play_viewport_size,
            ),
            outer_margin: theme.shell.outer_margin,
            edge_scroll_margin: camera_tuning.runtime.edge_scroll_margin,
        }
    }

    pub fn chrome_geometry(&self) -> UiChromeGeometry {
        UiChromeGeometry {
            top_bar: self.top_bar,
            management_launcher: self.management_launcher,
            management_overlay: self.management_overlay,
            inspection_panel: self.inspection_panel,
            summary_footer: self.summary_footer,
        }
    }

    pub fn play_viewport_geometry(&self) -> UiPlayViewportGeometry {
        UiPlayViewportGeometry {
            bounds: self.play_viewport,
        }
    }

    pub fn edge_scroll_margin_resource(&self) -> UiEdgeScrollMargin {
        UiEdgeScrollMargin(self.edge_scroll_margin)
    }

    #[cfg(test)]
    pub fn play_viewport_origin(&self) -> Vec2 {
        self.play_viewport_geometry().origin()
    }

    #[cfg(test)]
    pub fn play_viewport_size(&self) -> Vec2 {
        self.play_viewport_geometry().size()
    }

    #[cfg(test)]
    pub fn cursor_over_chrome(&self, cursor_position: Vec2) -> bool {
        self.chrome_geometry().cursor_over_chrome(cursor_position)
    }
}

pub fn bootstrap_ui_geometry() -> UiGeometry {
    let window_size = default_window_size();
    let zero_bounds = HudBounds::new(Vec2::ZERO, Vec2::ZERO);
    UiGeometry {
        window_size,
        top_bar: zero_bounds,
        management_launcher: zero_bounds,
        management_overlay: None,
        inspection_panel: zero_bounds,
        summary_footer: zero_bounds,
        play_viewport: HudBounds::new(Vec2::ZERO, window_size),
        outer_margin: 0.0,
        edge_scroll_margin: 0.0,
    }
}

pub fn install_ui_geometry_bootstrap(world: &mut World) {
    insert_ui_geometry_resources(world, bootstrap_ui_geometry());
}

/// Run condition for the geometry refresh group.
///
/// Seeds on the first eligible frame so bootstrap values are replaced as soon as authored data
/// is ready. Afterwards, only re-runs when window size or the two state inputs that affect
/// layout (selected entity for inspection chrome, management panel visibility) change.
pub fn should_refresh_ui_geometry(
    mut seeded: Local<bool>,
    ui_state: Res<UiState>,
    management_panel: Res<ManagementPanelState>,
    window: Option<Single<Ref<Window>, With<PrimaryWindow>>>,
) -> bool {
    if !*seeded {
        *seeded = true;
        return true;
    }
    ui_state.is_changed() || management_panel.is_changed() || window.is_some_and(|w| w.is_changed())
}

pub fn refresh_ui_chrome_geometry(
    source: UiGeometrySource<'_, '_>,
    chrome_geometry: Res<UiChromeGeometry>,
    mut commands: Commands,
) {
    let next = ui_geometry_from_source(source).chrome_geometry();
    if *chrome_geometry != next {
        commands.insert_resource(next);
    }
}

pub fn refresh_ui_play_viewport_geometry(
    source: UiGeometrySource<'_, '_>,
    play_viewport_geometry: Res<UiPlayViewportGeometry>,
    mut commands: Commands,
) {
    let next = ui_geometry_from_source(source).play_viewport_geometry();
    if *play_viewport_geometry != next {
        commands.insert_resource(next);
    }
}

pub fn refresh_ui_edge_scroll_margin(
    source: UiGeometrySource<'_, '_>,
    edge_scroll_margin: Res<UiEdgeScrollMargin>,
    mut commands: Commands,
) {
    let next = ui_geometry_from_source(source).edge_scroll_margin_resource();
    if *edge_scroll_margin != next {
        commands.insert_resource(next);
    }
}

#[cfg(test)]
pub fn refresh_ui_geometry_from_world(world: &mut World) {
    let geometry = ui_geometry_from_world(world);
    insert_ui_geometry_resources(world, geometry);
}

#[cfg(test)]
fn ui_geometry_from_world(world: &mut World) -> UiGeometry {
    let window_size = primary_window(world).map(window_size);
    let theme = world.resource::<UiTheme>();
    let management_panels = world.resource::<ManagementPanelRegistry>();
    let ui_surfaces = world.resource::<UiSurfaceCatalog>();
    let camera_tuning = world.resource::<UiCameraTuning>();
    let chrome = inspection_panel_chrome(world.resource::<UiState>().selected_entity);
    let management_panel = world.resource::<ManagementPanelState>();

    UiGeometry::from_window_size(
        window_size.unwrap_or_else(default_window_size),
        chrome,
        Some(management_panel),
        Some(management_panels),
        Some(ui_surfaces),
        theme,
        camera_tuning,
    )
}

fn insert_ui_geometry_resources(world: &mut World, geometry: UiGeometry) {
    world.insert_resource(geometry.chrome_geometry());
    world.insert_resource(geometry.play_viewport_geometry());
    world.insert_resource(geometry.edge_scroll_margin_resource());
}

fn ui_geometry_from_source(source: UiGeometrySource<'_, '_>) -> UiGeometry {
    UiGeometry::from_window(
        source.window.map(Single::into_inner),
        inspection_panel_chrome(source.ui_state.selected_entity),
        Some(&source.management_panel),
        Some(&source.management_panels),
        Some(&source.ui_surfaces),
        &source.theme,
        &source.camera_tuning,
    )
}

#[cfg(test)]
fn primary_window(world: &mut World) -> Option<&Window> {
    let mut query = world.query_filtered::<&Window, With<PrimaryWindow>>();
    query.iter(world).next()
}

fn management_overlay_bounds_for(
    theme: &UiTheme,
    window_size: Vec2,
    panel_state: Option<&ManagementPanelState>,
    panels: Option<&ManagementPanelRegistry>,
    ui_surfaces: Option<&UiSurfaceCatalog>,
) -> Option<HudBounds> {
    let (Some(panel_state), Some(panels), Some(ui_surfaces)) = (panel_state, panels, ui_surfaces)
    else {
        return None;
    };

    let panel = panels.panel(panel_state.active_panel()?)?;
    let height = ui_surfaces.overlay_height(&panel.surface_id)?;
    let management_overlay = theme.shell.management_overlay();
    let left = ((window_size.x - management_overlay.width) * 0.5).max(theme.shell.outer_margin);
    Some(HudBounds::new(
        Vec2::new(left, theme.shell.management_overlay_top()),
        Vec2::new(
            left + management_overlay.width,
            theme.shell.management_overlay_top() + height,
        ),
    ))
}

fn default_window_size() -> Vec2 {
    Vec2::new(
        DEFAULT_BOOTSTRAP_VIEWPORT_WIDTH,
        DEFAULT_BOOTSTRAP_VIEWPORT_HEIGHT,
    )
}

fn window_size(window: &Window) -> Vec2 {
    Vec2::new(window.width(), window.height())
}

#[cfg(test)]
#[path = "tests/geometry.rs"]
mod tests;
