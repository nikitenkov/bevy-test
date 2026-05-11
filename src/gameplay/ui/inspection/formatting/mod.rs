use crate::gameplay::read_model::inspection::{InspectionDocument, InspectionSection};

pub fn format_inspection_text(document: &InspectionDocument) -> (String, String) {
    (document.title.clone(), format_document_body(document))
}

fn format_document_body(document: &InspectionDocument) -> String {
    document
        .sections
        .iter()
        .flat_map(render_section_lines)
        .collect::<Vec<_>>()
        .join("\n")
}

fn render_section_lines(section: &InspectionSection) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(title) = section
        .title
        .as_deref()
        .filter(|title| should_render_section_title(title))
    {
        lines.push(title.to_string());
    }
    lines.extend(section.rows.iter().map(|row| row.compat_text()));
    lines
}

fn should_render_section_title(title: &str) -> bool {
    title.contains(':')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::read_model::inspection::{
        InspectionRow, InspectionSection, InspectionSpan, InspectionToken,
    };
    use crate::gameplay::ui::ResourceTextFallbackPolicy;
    use crate::prelude::*;

    #[test]
    fn formatter_preserves_plain_text_rows() {
        let document = InspectionDocument::new(
            "Inspect",
            vec![InspectionSection::rows(vec!["Line 1", "Line 2"])],
        );

        assert_eq!(
            format_inspection_text(&document),
            ("Inspect".to_string(), "Line 1\nLine 2".to_string())
        );
    }

    #[test]
    fn formatter_uses_resource_fallback_text_for_typed_rows() {
        let document = InspectionDocument::new(
            "Inspect",
            vec![InspectionSection::new(
                Some("Summary"),
                vec![InspectionRow::new(
                    Some("Payload"),
                    vec![InspectionSpan::new(vec![
                        InspectionToken::quantity("3"),
                        InspectionToken::text(" "),
                        InspectionToken::resource(
                            test_id("sticks"),
                            ResourceTextFallbackPolicy::CompactLabel,
                            "Sticks",
                        ),
                    ])],
                )],
            )],
        );

        assert_eq!(
            format_inspection_text(&document),
            ("Inspect".to_string(), "Payload: 3 Sticks".to_string())
        );
    }
}
