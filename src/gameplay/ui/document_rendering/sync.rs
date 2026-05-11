use super::*;

pub fn sync_existing_document_text(
    root: Entity,
    plan: &InspectionDocumentRenderPlan,
    text_segments: &mut Query<(&InspectionDocumentTextSegment, &mut Text)>,
) {
    let mut rendered = text_segments
        .iter_mut()
        .filter(|(segment, _)| segment.root == root)
        .collect::<Vec<_>>();
    rendered.sort_by_key(|(segment, _)| segment.index);

    for ((_, mut text), next_text) in rendered.into_iter().zip(plan.texts()) {
        text.set_if_neq(Text::new(next_text.clone()));
    }
}
