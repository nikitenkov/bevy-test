use super::*;

pub fn rendered_document_shape_matches(
    shape: Option<&RenderedInspectionDocumentShape>,
    plan: &InspectionDocumentRenderPlan,
) -> bool {
    shape == Some(plan.shape())
}
