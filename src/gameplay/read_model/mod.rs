pub mod activity;
pub mod diagnostics;
pub mod hud;
pub mod inspection;
pub mod naming;
mod projection;
pub mod structures;
pub mod testing;
mod ui_frame;

pub use self::activity::{ActivityPresentationDescriptor, describe_activity};
pub use self::naming::EntityNamingQueries;
pub use self::projection::ReadModelProjectionPlugin;
pub use self::structures::{
    BuildingStructureVariantViewContext, BuildingViewComponents,
    ConstructionSiteStructureVariantViewContext, StructureSharedViewContext,
    StructureStorageViewContext, StructureViewContext, StructureViewQueries,
    StructureWorkstationViewContext, collect_building_view_context,
    collect_construction_site_view_context,
};
pub use self::ui_frame::{
    ActiveSettlementContext, ActiveSettlementSelectionDirtyQueries,
    ActiveSettlementSelectionQueries, SelectedInspectionProjection, UiFrameReadModel,
    UiFrameReadModelDirtyQueries, UiFrameReadModelQueries, UiFrameRefreshPlan,
    UiFrameRefreshSummary, collect_active_settlement_context, collect_ui_frame_read_model,
    compute_ui_frame_refresh_plan, refresh_ui_frame_active_settlement_context,
    refresh_ui_frame_inspection_projection, refresh_ui_frame_read_model,
    refresh_ui_frame_read_model_with_summary, refresh_ui_frame_selection_projection,
    refresh_ui_frame_settlement_hud_projection,
};
