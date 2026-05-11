use super::UiPhaseSet;
use super::hud::{UiTextBindingProvider, UiTextBindingRegistry, install_ui_text_binding_registry};
use super::prelude::UiTextBindingId;
use super::prelude::{UI_TEXT_INSPECTION_TITLE, inspection_panel_chrome};

use crate::gameplay::read_model::diagnostics::SettlementDiagnosticsSnapshot;
use crate::gameplay::read_model::inspection as inspection_read_model;
use crate::gameplay::read_model::inspection::InspectionProjectionQueries;
use crate::prelude::*;

pub use crate::gameplay::read_model::inspection::*;

mod formatting;
mod rendering;

pub use rendering::{
    InspectionDocumentWidgetRoot, should_sync_inspection_document, sync_inspection_document,
};

pub struct UiInspectionPlugin;

// UI-specific types at the projection-to-render boundary
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectionPanelChrome {
    Idle,
    Selected,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InspectionPanelView {
    pub chrome: InspectionPanelChrome,
    pub document: InspectionDocument,
}

#[derive(Resource, Debug, Clone, PartialEq)]
pub struct InspectionHudView {
    pub panel: InspectionPanelView,
}

#[derive(SystemParam)]
pub struct InspectionHudViewContext<'w, 's> {
    pub inspection: InspectionProjectionQueries<'w, 's>,
}

impl Default for InspectionHudView {
    fn default() -> Self {
        Self {
            panel: InspectionPanelView {
                chrome: InspectionPanelChrome::Idle,
                document: InspectionDocument::single_section(
                    "Inspection",
                    vec!["No settlement state is available.".to_string()],
                ),
            },
        }
    }
}

impl Plugin for UiInspectionPlugin {
    fn build(&self, app: &mut App) {
        register_inspection_text_binding_provider(app.world_mut());
        app.init_resource::<InspectionHudView>().add_systems(
            Update,
            refresh_inspection_hud_view
                .after(super::read_model::UiProjectionReadModelRefreshSet)
                .run_if(should_refresh_inspection_hud_view)
                .in_set(UiPhaseSet::ProjectionRefresh),
        );
    }
}

const INSPECTION_TEXT_BINDING_IDS: [&str; 1] = [UI_TEXT_INSPECTION_TITLE];

struct InspectionTextBindingProvider;

impl UiTextBindingProvider for InspectionTextBindingProvider {
    fn binding_ids(&self) -> &'static [&'static str] {
        &INSPECTION_TEXT_BINDING_IDS
    }

    fn collect_values(
        &self,
        _frame: &crate::gameplay::read_model::UiFrameReadModel,
        inspection: &InspectionHudView,
    ) -> HashMap<UiTextBindingId, String> {
        let title = format_inspection_text(&inspection.panel.document).0;
        HashMap::from([(UiTextBindingId::from(UI_TEXT_INSPECTION_TITLE), title)])
    }
}

pub fn register_inspection_text_binding_provider(world: &mut World) {
    install_ui_text_binding_registry(world);
    let mut registry = world.resource_mut::<UiTextBindingRegistry>();
    registry
        .register_provider(Arc::new(InspectionTextBindingProvider))
        .expect("inspection text binding ids should stay unique");
}

/// Converts gameplay inspection projections into a UI panel view.
/// This is the single projection-to-render boundary for the inspection feature.
pub fn collect_inspection_panel_view(
    queries: &InspectionProjectionQueries,
    diagnostics: &SettlementDiagnosticsSnapshot,
) -> InspectionPanelView {
    InspectionPanelView {
        chrome: inspection_panel_chrome(queries.selected_entity()),
        document: inspection_read_model::collect_inspection_document(
            queries,
            diagnostics,
            queries.selected_inspectable_entity(),
        ),
    }
}

pub fn format_inspection_text(document: &InspectionDocument) -> (String, String) {
    formatting::format_inspection_text(document)
}

fn should_refresh_inspection_hud_view(
    dirty: Res<super::read_model::UiFramePresentationDirty>,
    view: Res<InspectionHudView>,
) -> bool {
    view.is_added() || dirty.inspection_projection()
}

pub fn collect_inspection_hud_view(inspection: &InspectionProjectionQueries) -> InspectionHudView {
    let Some(diagnostics) = inspection.diagnostics() else {
        return InspectionHudView::default();
    };
    InspectionHudView {
        panel: collect_inspection_panel_view(inspection, diagnostics),
    }
}

pub fn refresh_inspection_hud_view(
    ctx: InspectionHudViewContext,
    mut view: ResMut<InspectionHudView>,
) {
    let next = collect_inspection_hud_view(&ctx.inspection);
    if *view != next {
        *view = next;
    }
}

#[cfg(test)]
pub fn collect_inspection_hud_view_from_world(world: &mut World) -> InspectionHudView {
    let frame = crate::gameplay::read_model::testing::collect_ui_frame_read_model_from_world(world);
    world.insert_resource(frame);
    let mut state = SystemState::<InspectionHudViewContext>::new(world);
    let ctx = state.get(world);
    collect_inspection_hud_view(&ctx.inspection)
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn inspection_refresh_condition_requires_projection_dirty_after_initial_frame() {
        let mut world = World::new();
        world.insert_resource(super::super::read_model::UiFramePresentationDirty::default());
        world.insert_resource(InspectionHudView::default());
        let mut state = SystemState::<(
            Res<super::super::read_model::UiFramePresentationDirty>,
            Res<InspectionHudView>,
        )>::new(&mut world);

        {
            let (dirty, view) = state.get(&world);
            assert!(should_refresh_inspection_hud_view(dirty, view));
        }
        state.apply(&mut world);

        world.clear_trackers();

        {
            let (dirty, view) = state.get(&world);
            assert!(!should_refresh_inspection_hud_view(dirty, view));
        }

        world
            .resource_mut::<super::super::read_model::UiFramePresentationDirty>()
            .insert(super::super::read_model::UiFramePresentationDirty::SELECTED_INSPECTION);

        let (dirty, view) = state.get(&world);
        assert!(should_refresh_inspection_hud_view(dirty, view));
    }

    #[test]
    fn inspection_refresh_condition_runs_for_job_snapshot_updates() {
        let mut world = World::new();
        world.insert_resource(super::super::read_model::UiFramePresentationDirty::INSPECTION);
        world.insert_resource(InspectionHudView::default());
        let mut state = SystemState::<(
            Res<super::super::read_model::UiFramePresentationDirty>,
            Res<InspectionHudView>,
        )>::new(&mut world);

        let (dirty, view) = state.get(&world);
        assert!(should_refresh_inspection_hud_view(dirty, view));
    }
}
