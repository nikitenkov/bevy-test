use crate::gameplay::presentation::runtime::{PresentationRuntimePlugin, PresentationSyncSet};

mod authored_data;
mod camera;
#[cfg(test)]
mod diagnostics;
mod document_rendering;
mod geometry;
mod hud;
mod inspection;
mod prelude;
mod read_model;
mod runtime_environment;
mod styling;
#[cfg(test)]
pub mod testing;
mod types;

use crate::prelude::*;

// Keep the root focused on plugin wiring while `types.rs` carries the UI-local vocabulary.
pub use self::authored_data::UiAuthoredDataBootstrapStatus;
pub use self::authored_data::install_ui_authored_data;
pub use self::authored_data::ui_authored_data_ready;

pub use self::runtime_environment::{
    UiRuntimeEnvironmentPlugin, ensure_ui_runtime_environment_plugin,
    install_ui_runtime_environment,
};
pub use self::types::resource_icons::{
    ResolvedResourceIcon, ResourceIconRegistry, ResourceTextFallbackPolicy,
};
pub use self::types::{
    BuildPlacementState, BuildPreviewHoverState, FieldDesignationPreviewState,
    FieldDesignationState, ManagementPanelState, UiInputCapture, UiState, build_placement_active,
    build_placement_inactive, clear_ui_input_capture, field_designation_active,
    field_designation_inactive,
};

pub struct UiPlugin;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiPhaseSet {
    Interactions,
    ProjectionRefresh,
    WidgetSync,
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UiGeometryRefreshSet;

fn configure_ui_presentation_sets(app: &mut App) {
    // Finish authored-data bootstrap before gameplay update work so its exclusive world access
    // doesn't mask real gameplay ambiguities.
    app.configure_sets(
        Update,
        authored_data::UiAuthoredDataBootstrapSet.before(GameplayFrameSet::InputCapture),
    );

    // UI work flows from input/state mutation into projection refresh and then widget sync.
    app.configure_sets(
        Update,
        (
            UiPhaseSet::Interactions,
            UiPhaseSet::ProjectionRefresh,
            UiPhaseSet::WidgetSync,
        )
            .chain()
            .in_set(GameplayFrameSet::Presentation),
    );

    app.configure_sets(
        Update,
        (
            UiPhaseSet::Interactions,
            UiPhaseSet::ProjectionRefresh,
            UiPhaseSet::WidgetSync,
        )
            .run_if(authored_data::ui_authored_data_ready),
    );
}

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        if matches!(
            authored_data::ensure_ui_authored_data_plugin(app),
            UiAuthoredDataBootstrapStatus::Failed(_)
        ) {
            return;
        }
        runtime_environment::ensure_ui_runtime_environment_plugin(app);

        geometry::install_ui_geometry_bootstrap(app.world_mut());

        app.add_plugins((
            camera::UiCameraPlugin,
            hud::UiHudPlugin,
            inspection::UiInspectionPlugin,
            read_model::UiFrameReadModelPlugin,
            PresentationRuntimePlugin,
        ));

        configure_ui_presentation_sets(app);
        // Presentation visuals still need the same-frame results of UI interactions,
        // but they should settle before projection refresh reads world-facing state.
        app.configure_sets(
            Update,
            PresentationSyncSet
                .after(UiPhaseSet::Interactions)
                .before(UiPhaseSet::ProjectionRefresh)
                .in_set(GameplayFrameSet::Presentation),
        );
    }
}

#[cfg(test)]
mod tests;
