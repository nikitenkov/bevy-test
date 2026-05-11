use bevy::ecs::message::{MessageRegistry, Messages};
use bevy::input::mouse::{AccumulatedMouseMotion, MouseWheel};
use bevy::time::Virtual;

use crate::prelude::*;

pub struct UiRuntimeEnvironmentPlugin;

impl Plugin for UiRuntimeEnvironmentPlugin {
    fn build(&self, app: &mut App) {
        // StatesPlugin is the only deliberate exception: it requires App and cannot be
        // installed through the World seam used by tests and headless callers.
        if !app.is_plugin_added::<bevy::state::app::StatesPlugin>() {
            app.add_plugins(bevy::state::app::StatesPlugin);
        }
        install_ui_runtime_environment(app.world_mut());
    }
}

pub fn ensure_ui_runtime_environment_plugin(app: &mut App) {
    if !app.is_plugin_added::<UiRuntimeEnvironmentPlugin>() {
        app.add_plugins(UiRuntimeEnvironmentPlugin);
    }
}

// Approved World seam: setup helper for tests and headless callers before the full UI plugin graph exists.
// Installs the same World-level prerequisites as UiRuntimeEnvironmentPlugin. StatesPlugin is the only
// deliberate exception — it requires an App and cannot be installed via a bare World.
pub fn install_ui_runtime_environment(world: &mut World) {
    world.init_resource::<crate::gameplay::ai::NeedCatalog>();
    world.init_resource::<ButtonInput<KeyCode>>();
    world.init_resource::<ButtonInput<MouseButton>>();
    world.init_resource::<AccumulatedMouseMotion>();
    world.init_resource::<Time<Virtual>>();
    if !world.contains_resource::<Messages<MouseWheel>>() {
        MessageRegistry::register_message::<MouseWheel>(world);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::ui::geometry::{
        UiChromeGeometry, UiEdgeScrollMargin, UiPlayViewportGeometry,
    };
    use crate::gameplay::ui::{BuildPlacementState, ManagementPanelState, UiInputCapture, UiState};

    #[test]
    fn runtime_environment_plugin_installs_shared_runtime_prerequisites_only() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(UiRuntimeEnvironmentPlugin);

        assert!(app.is_plugin_added::<bevy::state::app::StatesPlugin>());
        assert!(app.world().contains_resource::<ButtonInput<KeyCode>>());
        assert!(app.world().contains_resource::<ButtonInput<MouseButton>>());
        assert!(app.world().contains_resource::<AccumulatedMouseMotion>());
        assert!(app.world().contains_resource::<Time<Virtual>>());
        assert!(app.world().contains_resource::<Messages<MouseWheel>>());
        assert!(
            app.world()
                .contains_resource::<crate::gameplay::ai::NeedCatalog>()
        );
        assert!(!app.world().contains_resource::<UiState>());
        assert!(!app.world().contains_resource::<UiInputCapture>());
        assert!(
            !app.world()
                .contains_resource::<State<BuildPlacementState>>()
        );
        assert!(!app.world().contains_resource::<ManagementPanelState>());
        assert!(!app.world().contains_resource::<UiChromeGeometry>());
        assert!(!app.world().contains_resource::<UiPlayViewportGeometry>());
        assert!(!app.world().contains_resource::<UiEdgeScrollMargin>());
    }

    #[test]
    fn install_ui_runtime_environment_covers_same_world_prerequisites_as_plugin() {
        let mut world = World::new();
        install_ui_runtime_environment(&mut world);

        assert!(world.contains_resource::<ButtonInput<KeyCode>>());
        assert!(world.contains_resource::<ButtonInput<MouseButton>>());
        assert!(world.contains_resource::<AccumulatedMouseMotion>());
        assert!(world.contains_resource::<Time<Virtual>>());
        assert!(world.contains_resource::<Messages<MouseWheel>>());
        // StatesPlugin is the deliberate exception: it requires App and is not installed
        // through the World seam.
    }
}
