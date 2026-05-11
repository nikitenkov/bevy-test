use super::*;
use crate::gameplay::economy::ResourceCatalog;
use crate::gameplay::ui::document_rendering::{
    InspectionDocumentRenderPlan, InspectionDocumentTextSegment, RenderedInspectionDocumentShape,
    rebuild_document_root, rendered_document_shape_matches, sync_existing_document_text,
};
use crate::gameplay::ui::read_model::NewWidgets;
use crate::gameplay::ui::types::theme::{UiTheme, inspection_panel_layout};

#[derive(Component)]
pub struct InspectionDocumentWidgetRoot;

pub fn should_sync_inspection_document(
    view: Res<InspectionHudView>,
    new_roots: NewWidgets<InspectionDocumentWidgetRoot>,
) -> bool {
    view.is_changed() || new_roots.any()
}

pub fn sync_inspection_document(
    mut commands: Commands,
    view: Res<InspectionHudView>,
    ui_theme: Res<UiTheme>,
    resource_catalog: Res<ResourceCatalog>,
    roots: Query<Entity, With<InspectionDocumentWidgetRoot>>,
    shapes: Query<&RenderedInspectionDocumentShape, With<InspectionDocumentWidgetRoot>>,
    mut text_segments: Query<(&InspectionDocumentTextSegment, &mut Text)>,
) {
    let body_font_size = inspection_panel_layout(&ui_theme, view.panel.chrome).body_size;
    let plan = InspectionDocumentRenderPlan::build(&view.panel.document);

    for root in &roots {
        if rendered_document_shape_matches(shapes.get(root).ok(), &plan) {
            sync_existing_document_text(root, &plan, &mut text_segments);
        } else {
            rebuild_document_root(
                &mut commands,
                root,
                &view.panel.document,
                &ui_theme,
                &resource_catalog,
                body_font_size,
            );
        }
    }
}
