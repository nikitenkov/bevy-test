use super::*;

pub fn rebuild_document_root(
    commands: &mut Commands,
    root: Entity,
    document: &InspectionDocument,
    theme: &UiTheme,
    resource_catalog: &ResourceCatalog,
    body_font_size: f32,
) {
    commands.entity(root).despawn_children();
    commands
        .entity(root)
        .insert(InspectionDocumentRenderPlan::build(document).shape);
    commands.entity(root).with_children(|body| {
        let mut text_index = 0;
        spawn_document_rows(
            body,
            root,
            document,
            theme,
            resource_catalog,
            body_font_size,
            &mut text_index,
        );
    });
}

fn spawn_document_rows(
    parent: &mut RelatedSpawnerCommands<ChildOf>,
    root: Entity,
    document: &InspectionDocument,
    theme: &UiTheme,
    resource_catalog: &ResourceCatalog,
    body_font_size: f32,
    text_index: &mut usize,
) {
    for section in &document.sections {
        spawn_section(
            parent,
            root,
            section,
            theme,
            resource_catalog,
            body_font_size,
            text_index,
        );
    }
}

fn spawn_section(
    parent: &mut RelatedSpawnerCommands<ChildOf>,
    root: Entity,
    section: &InspectionSection,
    theme: &UiTheme,
    resource_catalog: &ResourceCatalog,
    body_font_size: f32,
    text_index: &mut usize,
) {
    parent
        .spawn((
            Name::new("StructuredDocumentSection"),
            Node {
                width: percent(100),
                min_height: px(0.0),
                flex_direction: FlexDirection::Column,
                flex_shrink: 0.0,
                row_gap: px(4.0),
                ..default()
            },
        ))
        .with_children(|section_root| {
            if let Some(title) = section.title.as_deref().filter(|title| title.contains(':')) {
                spawn_plain_text(section_root, root, title, theme, body_font_size, text_index);
            }
            for row in &section.rows {
                spawn_row(
                    section_root,
                    root,
                    row,
                    theme,
                    resource_catalog,
                    body_font_size,
                    text_index,
                );
            }
        });
}

fn spawn_row(
    parent: &mut RelatedSpawnerCommands<ChildOf>,
    root: Entity,
    row: &InspectionRow,
    theme: &UiTheme,
    resource_catalog: &ResourceCatalog,
    body_font_size: f32,
    text_index: &mut usize,
) {
    if !row_contains_resource_token(row) {
        spawn_plain_text(
            parent,
            root,
            row.compat_text(),
            theme,
            body_font_size,
            text_index,
        );
        return;
    }

    parent
        .spawn((
            Name::new("StructuredDocumentRow"),
            Node {
                width: percent(100),
                min_height: px(0.0),
                align_items: AlignItems::Center,
                column_gap: px(4.0),
                row_gap: px(4.0),
                flex_shrink: 0.0,
                flex_wrap: FlexWrap::Wrap,
                ..default()
            },
        ))
        .with_children(|row_root| {
            if let Some(label) = &row.label {
                spawn_plain_text(
                    row_root,
                    root,
                    format!("{label}:"),
                    theme,
                    body_font_size,
                    text_index,
                );
            }
            spawn_structured_row_segments(
                row_root,
                root,
                row,
                theme,
                resource_catalog,
                body_font_size,
                text_index,
            );
        });
}

fn spawn_structured_row_segments(
    row_root: &mut RelatedSpawnerCommands<ChildOf>,
    root: Entity,
    row: &InspectionRow,
    theme: &UiTheme,
    resource_catalog: &ResourceCatalog,
    body_font_size: f32,
    text_index: &mut usize,
) {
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
            flush_plain_text(
                row_root,
                root,
                &mut plain_text,
                theme,
                body_font_size,
                text_index,
            );
            spawn_resource_chip_slot(
                row_root,
                theme,
                resource_token.resource,
                resource_catalog,
                resource_token.fallback_policy,
                content,
            );
            index = next_index;
            continue;
        }

        plain_text.push_str(tokens[index].compat_text());
        index += 1;
    }

    flush_plain_text(
        row_root,
        root,
        &mut plain_text,
        theme,
        body_font_size,
        text_index,
    );
}

fn flush_plain_text(
    row_root: &mut RelatedSpawnerCommands<ChildOf>,
    root: Entity,
    plain_text: &mut String,
    theme: &UiTheme,
    body_font_size: f32,
    text_index: &mut usize,
) {
    let next_text = plain_text.trim();
    if !next_text.is_empty() {
        spawn_plain_text(row_root, root, next_text, theme, body_font_size, text_index);
    }
    plain_text.clear();
}

fn spawn_plain_text(
    parent: &mut RelatedSpawnerCommands<ChildOf>,
    root: Entity,
    text: impl Into<String>,
    theme: &UiTheme,
    body_font_size: f32,
    text_index: &mut usize,
) {
    parent.spawn((
        Text::new(text.into()),
        InspectionDocumentTextSegment {
            root,
            index: *text_index,
        },
        body_text_font(body_font_size),
        TextColor(theme.palette.text_primary),
        Node {
            flex_shrink: 0.0,
            ..default()
        },
    ));
    *text_index += 1;
}
