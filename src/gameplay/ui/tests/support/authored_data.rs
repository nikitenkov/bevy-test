use super::*;
use crate::gameplay::ui::hud::UiSurfaceCatalog;

pub fn default_ui_theme() -> UiTheme {
    crate::gameplay::ui::authored_data::test_ui_authored_data().theme
}

pub fn authored_ui_theme(world: &mut World) -> UiTheme {
    crate::gameplay::ui::testing::ensure_ui_test_bootstrap(world);
    world.resource::<UiTheme>().clone()
}

pub fn authored_management_panel_registry(world: &mut World) -> ManagementPanelRegistry {
    crate::gameplay::ui::testing::ensure_ui_test_bootstrap(world);
    world.resource::<ManagementPanelRegistry>().clone()
}

pub fn authored_ui_surface_catalog(world: &mut World) -> UiSurfaceCatalog {
    crate::gameplay::ui::testing::ensure_ui_test_bootstrap(world);
    world.resource::<UiSurfaceCatalog>().clone()
}
