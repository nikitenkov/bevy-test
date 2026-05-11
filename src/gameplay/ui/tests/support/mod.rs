pub use std::time::Duration;

pub use bevy::camera::{NormalizedRenderTarget, Viewport};
pub use bevy::ecs::system::{RunSystemOnce, SystemState};
pub use bevy::input::mouse::{AccumulatedMouseMotion, MouseScrollUnit, MouseWheel};
pub use bevy::picking::backend::HitData;
pub use bevy::picking::events::{Click, Over, Release};
pub use bevy::picking::hover::{HoverMap, PreviousHoverMap};
pub use bevy::picking::pointer::{
    Location, PointerAction, PointerButton, PointerId, PointerInput, PointerInteraction,
};
pub use bevy::ui::RelativeCursorPosition;

// Keep the shared UI test vocabulary local to the UI test family.
pub use super::super::UiPlugin;
pub use super::super::camera::{
    cursor_over_ui_chrome, grid_cell_center, opening_camera_frame, opening_river_view_point,
    parse_startup_camera_override, pick_entity_at_ground_position, pick_entity_from_mesh_hits,
    play_viewport_logical_origin, play_viewport_logical_size, player_settlement_in_world,
    player_settlement_position_in_world, point_bounds,
};
pub use super::super::diagnostics::{build_card_summary, unlock_card_summary};
pub use super::super::hud::{
    HudResourceChip, HudResourceChipStrip, HudResourceChipText, HudSeasonIcon, UiEscapeAction,
    escape_hotkey_action, inspection_panel_dimensions, load_management_panel_registry,
};
pub use super::super::inspection::{
    InspectionHudView, InspectionPanelChrome, SettlementOverviewAttentionView,
    SettlementOverviewNextStepView,
    collect_inspection_hud_view_from_world as collect_inspection_hud_view,
};
pub use super::super::types::camera::{UiCameraTuning, default_ui_camera_tuning};
pub use super::super::types::theme::UiTheme;
pub use super::super::types::{
    ActionCardButtonText, BuildPlacementState, BuildPreviewHoverState,
    DEFAULT_BOOTSTRAP_VIEWPORT_HEIGHT, DEFAULT_BOOTSTRAP_VIEWPORT_WIDTH,
    FieldDesignationPreviewState, FieldDesignationState, HudBounds, InspectionPanelRoot,
    MANAGEMENT_PANEL_BUILD, MANAGEMENT_PANEL_PRIORITIES, MANAGEMENT_PANEL_TARGETS,
    MANAGEMENT_PANEL_TECH, MANAGEMENT_TEXT_BUILD_STATUS, MANAGEMENT_TEXT_PRIORITY_SUMMARY,
    MANAGEMENT_TEXT_TECH_TITLE, MANAGEMENT_TEXT_UNLOCK_STATUS,
    MANAGEMENT_WIDGET_FAMILY_ACTION_CATALOG, MANAGEMENT_WIDGET_FAMILY_CONTAINER,
    MANAGEMENT_WIDGET_FAMILY_TEXT, ManagementActionButton, ManagementActionCatalogWidgetDescriptor,
    ManagementAdjustmentButton, ManagementAdjustmentValueText, ManagementLauncherButton,
    ManagementOverlayCloseButton, ManagementOverlayHost, ManagementOverlayRoot,
    ManagementPanelRegistry, ManagementPanelState, ManagementPanelWidgetDescriptor,
    ManagementResourceChipCollectionKind, RtsCameraController, ScrollableHudColumn,
    SeasonProgressFill, StartupCameraOverride, TimeControlButton, UI_TEXT_INSPECTION_TITLE,
    UI_TEXT_SEASON_CURRENT, UI_TEXT_SIMULATION_SPEED, UI_TEXT_SUMMARY, UI_TEXT_SUMMARY_META,
    UI_TEXT_WARNING, UiCameraMarker, UiCommand, UiInputCapture, UiLocalCommand, UiRoot, UiState,
    UiTextBinding, UiTimeControlPresetId, WarningBanner, WorldCamera, inspection_panel_chrome,
    test_geometry,
};
pub use crate::gameplay::ai::{
    ActivityPlanOwner, ActivityPrimitive, Drink, PerformPortableRecipeWork,
    StartUnattendedRecipeProcess, UnloadUnattendedRecipeOutput,
};
pub use crate::gameplay::catalog::vanilla_ids::node_kinds;
pub use crate::gameplay::configure_gameplay_schedule;
pub use crate::gameplay::construction::ConstructionPlugin;
pub use crate::gameplay::construction::interaction::PlaceBuildingRequest;
pub use crate::gameplay::construction::prelude::{
    BuildingContentId, ConstructionState, ConstructionTarget,
};
pub use crate::gameplay::crafting::{
    CRAFT_PRIMITIVE_KNIFE, CRAFT_WOODEN_HARPOON, CRAFT_WOODEN_SPEAR, RecipeExecutionContext,
};
pub use crate::gameplay::economy::{
    HarvestToolProfile, HarvestWorkProfile, Inventory, ResourceNodeKind, ResourceNodeRenewal,
    ResourceNodeStock, StorageAccess,
};
pub use crate::gameplay::farming::{CropId, FieldPlacementFailureReason};
pub use crate::gameplay::jobs::{
    ClaimedByWorker, JobDestination, JobEndpoint, JobKind, JobLifecycle, JobPriorityInputs,
    JobRecipe, JobRecipeExecutionContext, JobResourceAmount, JobSlotIndex, JobSource,
    JobWorkAmount,
};
pub use crate::gameplay::presentation::runtime::WorldSelectionPickTarget;
pub use crate::gameplay::presentation::support::{footprint_center, grid_to_vec2, u32_to_f32};
pub use crate::gameplay::read_model::UiFrameReadModel;
pub use crate::gameplay::read_model::diagnostics::{
    BuildCardState, EconomyDiagnosticsQueries, FoodBlocker, FoodConversionBlocker,
    FoodConversionBlockerKind, FoodDiagnostics, PublicStorageState, RecipeStatusQueries,
    RecipeSupportStatus, ResourceSourceStatus, SettlementAlertContext, SettlementAlertKind,
    SettlementAlertQueries, SettlementDiagnosticsSnapshot, SettlementEconomyDiagnostics,
    SettlementFoodCoverageView, SettlementShortagesView, SettlementStockEntry,
    SettlementStockSummaryView, SettlementSummaryView, SettlementTargetSummaryView,
    SettlementUnlockCountView, SettlementUnlockStatusView, SimulationSpeedDiagnostics,
    StorageConstraint, StructureAvailability, UnlockCardPosture, WarningBannerView,
    WinterReadiness, collect_food_diagnostics, derive_settlement_alerts, production_support_status,
    recommended_unlock_definition,
};
pub use crate::gameplay::read_model::hud::format_warning_banner_text;
pub use crate::gameplay::read_model::hud::{
    build_priority_summary_text, build_summary_meta_text, build_summary_text,
    build_warning_banner_view, collect_stock_summary_view, collect_summary_view,
    collect_target_summary_view,
};
pub use crate::gameplay::read_model::inspection::{
    collect_citizen_inspection_view, collect_job_inspection_view,
    collect_resource_node_inspection_view, collect_settlement_overview_view,
    collect_starter_stash_inspection_view,
};
pub use crate::gameplay::read_model::testing::collect_settlement_diagnostics_snapshot_from_world as collect_settlement_diagnostics_snapshot;
pub use crate::gameplay::read_model::testing::collect_ui_frame_read_model_from_world as collect_ui_frame_read_model;
pub use crate::gameplay::settlement::{
    Building, Citizen, CitizenBundle, CitizenCapabilities, CitizenLifeStage, ConstructionSite,
    ResourceId, SettlementId, SettlementJobBundle, SettlementPlugin, StarterStash, WorkCategory,
};
pub use crate::gameplay::testing::autonomy::GuidedAutonomyFixture;
pub use crate::gameplay::testing::fixtures::OwnershipGraphBuilder;
pub use crate::gameplay::testing::fixtures::{
    NavigationGridBuilder, drain_messages, wire_household_child, wire_household_couple,
};
pub use crate::gameplay::testing::runtime::{
    GameplayStepDriver, TestAppBuilder, bootstrapped_gameplay_app,
    bootstrapped_gameplay_app_with_authored_start, gameplay_test_app, run_fixed_steps,
    run_gameplay_steps, run_update_step,
};
pub use crate::gameplay::testing::scenarios::guided::{
    GuidedProbeWindow, GuidedProgressionScenarioSpec, ScenarioBuildCompletionSpec,
    ScenarioBuildQueueState, ScenarioBuildSitePresence,
    assert_runtime_placed_building_completes_with_spec, collect_build_placement_snapshot,
    run_guided_progression_scenario,
};
pub use crate::gameplay::ui::inspection::{
    BuildingInspectionView, CitizenInspectionView, ConstructionSiteInspectionView,
    InspectionContentView, JobInspectionView, ResourceNodeInspectionView,
    SettlementOverviewEconomyView, StarterStashInspectionView, WildlifeInspectionView,
    WildlifeSpeciesView,
};
pub use crate::gameplay::ui::testing::{
    BuildPreviewMarker, CitizenPlaceholderVisualRequest, GroundVisual, LandmarkVisualPiece,
    PlaceholderAssets, PlaceholderVisualResolver, ResourceNodePlaceholderVisualRequest,
    ResourceNodeVisualSummary, SelectionMarker, TERRAIN_SURFACE_APRON_CELLS, TerrainKind,
    TerrainRegistry, TerrainSurfaceDescriptor, TerrainSurfaceKind, UiHudFixture,
    UiInspectionFixture, WildlifePlaceholderVisualRequest, WorldSelectionPickVolume,
    WorldSelectionPriority, building_visual_transform, construction_site_visual_transform,
    ensure_ui_test_bootstrap, placeholder_visual_spec, refresh_ui_test_frame,
    resource_node_visual_transform, starter_stash_visual_transform, terrain_surface_color,
    terrain_surface_descriptor_from_world, terrain_surface_mesh,
    terrain_surface_mesh_with_exploration,
};
pub use crate::gameplay::world::{
    ExplorationPresentationMode, GameTimeDuration, GridPosition, GridRect, MapDimensions,
    ResourceNode, StarterClearing, Wildlife, WildlifeSpeciesId, WorldExplorationRead, WorldMap,
    WorldPlugin, scenario_ids,
};
pub use crate::prelude::*;

mod assertions;
mod authored_data;
mod camera;
mod drivers;
mod fixtures;
mod nodes;
mod windows;

pub use self::assertions::assert_scalar_eq;
pub use self::authored_data::{
    authored_management_panel_registry, authored_ui_surface_catalog, authored_ui_theme,
    default_ui_theme,
};
pub use self::camera::prepare_world_camera_for_cursor_rays;
pub use self::drivers::{ScriptedPickingDriver, UiInteractionDriver};
pub use self::fixtures::{
    UI_RUNTIME_FIXED_TIMESTEP, add_inventory_resource, building_content_id, building_kind,
    collect_alert_context, ensure_player_building_unlocked,
    run_update_step_with_runtime_invariants,
};
pub use self::nodes::ui_node_bounds;
pub use self::windows::{
    install_primary_window, press_primary_mouse_button, primary_window_entity, primary_window_size,
    set_primary_window_cursor_position,
};
pub use super::presentation::{
    startup_window_position, vec2_to_world_point, world_point_to_window_position,
};
