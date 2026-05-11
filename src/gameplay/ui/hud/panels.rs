mod assets;
mod compiler;
mod errors;
mod widget_families;

pub use assets::{
    HUD_CHROME_ASSET_PATH, HUD_SURFACE_INSPECTION_PANEL, HUD_SURFACE_MANAGEMENT_LAUNCHER,
    HUD_SURFACE_SEASON_PANEL, HUD_SURFACE_SUMMARY_PANEL, HUD_SURFACE_TIME_PANEL,
    HudChromeRegistryAsset, MANAGEMENT_PANEL_ASSET_PATH, ManagementPanelRegistryAsset,
    UiSurfaceCatalog,
};
pub use compiler::{compile_management_panel_registry, compile_ui_surface_catalog};
pub use errors::ManagementPanelRegistryLoadError;
pub use widget_families::{
    HudResourceChip, HudResourceChipContent, HudResourceChipIcon, HudResourceChipStrip,
    HudResourceChipText, HudSeasonIcon, ManagementWidgetFamilyRegistry, ManagementWidgetSpawnDeps,
    install_management_widget_family_registry, register_control_widget_families,
    register_layout_widget_families, register_sync_widget_families, spawn_resource_chip_slot,
};
