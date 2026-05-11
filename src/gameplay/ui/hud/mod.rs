// Intentionally import the shared UI feature vocabulary from the private prelude.
use super::UiPhaseSet;
use super::prelude::*;

mod interactions;

mod layout;

mod panels;

mod sync;
mod target_summary_document;
mod text_bindings;

#[allow(unused_imports)]
pub use panels::{
    HUD_CHROME_ASSET_PATH, HUD_SURFACE_INSPECTION_PANEL, HUD_SURFACE_MANAGEMENT_LAUNCHER,
    HUD_SURFACE_SEASON_PANEL, HUD_SURFACE_SUMMARY_PANEL, HUD_SURFACE_TIME_PANEL,
    HudChromeRegistryAsset, HudResourceChip, HudResourceChipContent, HudResourceChipIcon,
    HudResourceChipStrip, HudResourceChipText, HudSeasonIcon, MANAGEMENT_PANEL_ASSET_PATH,
    ManagementPanelRegistryAsset, ManagementPanelRegistryLoadError, ManagementWidgetFamilyRegistry,
    ManagementWidgetSpawnDeps, UiSurfaceCatalog, compile_management_panel_registry,
    compile_ui_surface_catalog, install_management_widget_family_registry,
    register_control_widget_families, register_layout_widget_families,
    register_sync_widget_families, spawn_resource_chip_slot,
};
pub use target_summary_document::{
    TargetSummaryDocumentWidgetRoot, should_sync_target_summary_document,
    sync_target_summary_document,
};
pub use text_bindings::UiResolvedTextBindings;
pub use text_bindings::{
    UiTextBindingProvider, UiTextBindingRegistry, install_ui_text_binding_registry,
    register_hud_text_binding_providers,
};

#[cfg(test)]
pub use interactions::{UiEscapeAction, escape_hotkey_action};

pub struct UiHudPlugin;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum HudInteractionFeatureSet {
    Geometry,
    Layout,
    Controls,
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum HudWidgetSyncFeatureSet {
    Controls,
    ManagementOverlay,
    TextAndResources,
    InspectionChrome,
}

fn install_hud_bootstrap(app: &mut App) {
    crate::gameplay::management_actions::ensure_management_action_plugin(app);
    register_hud_text_binding_providers(app.world_mut());
    install_management_widget_family_registry(app.world_mut());
}

fn install_hud_state(app: &mut App) {
    app.init_resource::<super::UiState>()
        .init_resource::<super::UiInputCapture>()
        .init_state::<super::BuildPlacementState>()
        .init_state::<super::FieldDesignationState>()
        .init_resource::<super::ManagementPanelState>()
        .add_systems(First, super::clear_ui_input_capture);
}

fn configure_hud_feature_sets(app: &mut App) {
    app.configure_sets(
        Update,
        (
            HudInteractionFeatureSet::Geometry,
            HudInteractionFeatureSet::Layout,
            HudInteractionFeatureSet::Controls,
        )
            .chain()
            .in_set(UiPhaseSet::Interactions),
    )
    .configure_sets(
        Update,
        (
            HudWidgetSyncFeatureSet::Controls,
            HudWidgetSyncFeatureSet::ManagementOverlay,
            HudWidgetSyncFeatureSet::TextAndResources,
            HudWidgetSyncFeatureSet::InspectionChrome,
        )
            .chain()
            .in_set(UiPhaseSet::WidgetSync),
    );
}

fn install_hud_geometry_refresh(app: &mut App) {
    app.add_systems(
        Update,
        (
            super::geometry::refresh_ui_chrome_geometry,
            super::geometry::refresh_ui_play_viewport_geometry,
            super::geometry::refresh_ui_edge_scroll_margin,
        )
            .run_if(super::geometry::should_refresh_ui_geometry)
            .in_set(super::UiGeometryRefreshSet)
            .in_set(HudInteractionFeatureSet::Geometry),
    );
}

impl Plugin for UiHudPlugin {
    fn build(&self, app: &mut App) {
        install_hud_bootstrap(app);
        install_hud_state(app);
        configure_hud_feature_sets(app);
        install_hud_geometry_refresh(app);
        layout::install_hud_layout(app);
        interactions::install_hud_interactions(app);
        sync::install_hud_widget_sync(app);
    }
}

#[cfg(test)]
pub fn load_management_panel_registry() -> ManagementPanelRegistry {
    super::authored_data::test_ui_authored_data().management_panels
}

#[cfg(test)]
pub use sync::inspection_panel_dimensions;
