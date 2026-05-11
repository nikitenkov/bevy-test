use super::*;

pub fn build_render_plan(document: &InspectionDocument) -> InspectionDocumentRenderPlan {
    let mut shape = Vec::new();
    let mut texts = Vec::new();

    for section in &document.sections {
        plan_section(section, &mut shape, &mut texts);
    }

    InspectionDocumentRenderPlan {
        shape: RenderedInspectionDocumentShape(shape),
        texts,
    }
}

fn plan_section(
    section: &InspectionSection,
    shape: &mut Vec<RenderedInspectionNodeKind>,
    texts: &mut Vec<String>,
) {
    let has_title = section
        .title
        .as_deref()
        .is_some_and(|title| title.contains(':'));
    shape.push(RenderedInspectionNodeKind::Section { has_title });
    if let Some(title) = section.title.as_deref().filter(|title| title.contains(':')) {
        shape.push(RenderedInspectionNodeKind::Text);
        texts.push(title.to_string());
    }
    for row in &section.rows {
        plan_row(row, shape, texts);
    }
}

fn plan_row(
    row: &InspectionRow,
    shape: &mut Vec<RenderedInspectionNodeKind>,
    texts: &mut Vec<String>,
) {
    let structured = row_contains_resource_token(row);
    shape.push(RenderedInspectionNodeKind::Row {
        structured,
        has_label: row.label.is_some(),
    });
    if !structured {
        shape.push(RenderedInspectionNodeKind::Text);
        texts.push(row.compat_text());
        return;
    }
    if let Some(label) = &row.label {
        shape.push(RenderedInspectionNodeKind::Text);
        texts.push(format!("{label}:"));
    }

    let tokens = row
        .spans
        .iter()
        .flat_map(|span| span.tokens.iter())
        .collect::<Vec<_>>();
    let mut plain_text = String::new();
    let mut index = 0;

    while index < tokens.len() {
        if let Some((content, resource_token, next_index)) = try_match_resource_chip(&tokens, index)
        {
            push_planned_text(&mut plain_text, shape, texts);
            shape.push(RenderedInspectionNodeKind::Chip(HudResourceChip {
                resource: resource_token.resource,
                fallback_policy: resource_token.fallback_policy,
                content,
            }));
            index = next_index;
            continue;
        }

        plain_text.push_str(tokens[index].compat_text());
        index += 1;
    }

    push_planned_text(&mut plain_text, shape, texts);
}

fn push_planned_text(
    plain_text: &mut String,
    shape: &mut Vec<RenderedInspectionNodeKind>,
    texts: &mut Vec<String>,
) {
    let next_text = plain_text.trim();
    if !next_text.is_empty() {
        shape.push(RenderedInspectionNodeKind::Text);
        texts.push(next_text.to_string());
    }
    plain_text.clear();
}
