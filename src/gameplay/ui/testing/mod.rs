use super::prelude::*;
use crate::gameplay::ai::LifeState;
use crate::gameplay::economy::{Inventory, ResourceNodeKind, StorageAccess};
use crate::gameplay::settlement::{
    CitizenBundle, PlayerControlledSettlement, ResourceId, ResourceSummary, SettlementId,
    SettlementResourceTargets, SettlementStorageSummary, SettlementUnlockState,
};
use crate::gameplay::testing::fixtures::{NavigationGridBuilder, SettlementFixtureBuilder};
use crate::gameplay::ui;
use crate::gameplay::world::{
    GameTime, GameTimeConfig, GridPosition, HarvestFacetSeed, ResourceNode, Season,
    WildlifeSpeciesId, WorldMap, WorldSeasonState,
};

mod diagnostics;
mod fixtures;
mod hud;
mod presentation;

pub use self::diagnostics::{
    EconomyDiagnosticsSnapshotQueries, build_card_summary, collect_food_diagnostics,
    collect_settlement_diagnostics_snapshot, production_support_status, unlock_card_summary,
};
pub use self::fixtures::{
    UiHudFixture, UiInspectionFixture, UiWorldFixture, ensure_ui_test_bootstrap,
    refresh_ui_test_frame,
};
pub use self::hud::{
    UiEscapeAction, escape_hotkey_action, inspection_panel_dimensions,
    load_management_panel_registry,
};
pub use self::presentation::{
    BuildPreviewMarker, BuildingPlaceholderVisualRequest, CitizenPlaceholderVisualRequest,
    GroundVisual, LandmarkVisualPiece, PlaceholderAssets, PlaceholderVisualResolver,
    ResourceNodePlaceholderVisualRequest, ResourceNodeVisualSummary, SelectionMarker,
    TERRAIN_SURFACE_APRON_CELLS, TerrainKind, TerrainRegistry, TerrainSurfaceDescriptor,
    TerrainSurfaceKind, WildlifePlaceholderVisualRequest, WorldSelectionPickVolume,
    WorldSelectionPriority, building_visual_transform, construction_site_visual_transform,
    placeholder_visual_spec, resource_node_visual_transform, starter_stash_visual_transform,
    terrain_surface_color, terrain_surface_descriptor_from_world, terrain_surface_mesh,
    terrain_surface_mesh_with_exploration,
};
