use crate::gameplay::economy::ResourceCatalog;
use crate::gameplay::read_model::inspection::{
    InspectionDocument, InspectionResourceToken, InspectionRow, InspectionSection, InspectionToken,
};
use crate::gameplay::ui::hud::{HudResourceChip, HudResourceChipContent, spawn_resource_chip_slot};
use crate::gameplay::ui::prelude::*;
use crate::gameplay::ui::styling::body_text_font;
use crate::gameplay::ui::types::theme::UiTheme;

mod diff;
mod plan;
mod spawn;
mod sync;

pub use self::diff::rendered_document_shape_matches;
pub use self::spawn::rebuild_document_root;
pub use self::sync::sync_existing_document_text;

#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct RenderedInspectionDocumentShape(pub Vec<RenderedInspectionNodeKind>);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderedInspectionNodeKind {
    Section { has_title: bool },
    Row { structured: bool, has_label: bool },
    Text,
    Chip(HudResourceChip),
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct InspectionDocumentTextSegment {
    pub root: Entity,
    pub index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectionDocumentRenderPlan {
    shape: RenderedInspectionDocumentShape,
    texts: Vec<String>,
}

impl InspectionDocumentRenderPlan {
    pub fn build(document: &InspectionDocument) -> Self {
        plan::build_render_plan(document)
    }

    pub fn shape(&self) -> &RenderedInspectionDocumentShape {
        &self.shape
    }

    pub fn texts(&self) -> &[String] {
        &self.texts
    }
}

fn try_match_resource_chip(
    tokens: &[&InspectionToken],
    start: usize,
) -> Option<(HudResourceChipContent, InspectionResourceToken, usize)> {
    match tokens.get(start)? {
        InspectionToken::Quantity(quantity) => {
            let amount = quantity.parse::<u32>().ok()?;
            let mut index = start + 1;
            while let Some(token) = tokens.get(index) {
                match token {
                    InspectionToken::Text(text) if text.trim().is_empty() => {
                        index += 1;
                    }
                    InspectionToken::Resource(resource) => {
                        return Some((
                            HudResourceChipContent::MaterialCost(amount),
                            (*resource).clone(),
                            index + 1,
                        ));
                    }
                    _ => return None,
                }
            }
            None
        }
        InspectionToken::Resource(resource) => Some((
            HudResourceChipContent::PlaceholderLabel,
            (*resource).clone(),
            start + 1,
        )),
        _ => None,
    }
}

fn row_contains_resource_token(row: &InspectionRow) -> bool {
    row.spans.iter().any(|span| {
        span.tokens
            .iter()
            .any(|token| matches!(token, InspectionToken::Resource(_)))
    })
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::gameplay::economy::{test_id, test_resource_catalog};
    use crate::gameplay::read_model::inspection::{
        InspectionRow, InspectionSection, InspectionSpan,
    };
    use crate::gameplay::ui::authored_data::test_ui_authored_data;
    use crate::gameplay::ui::inspection::InspectionDocumentWidgetRoot;

    fn resource_document(next_regrow: &str) -> InspectionDocument {
        InspectionDocument::new(
            "Fishing Spot",
            vec![
                InspectionSection::new(
                    Some("Summary"),
                    vec![InspectionRow::from("Kind: Fishing Spot")],
                ),
                InspectionSection::new(
                    None::<String>,
                    vec![
                        InspectionRow::new(
                            Some("Resource"),
                            vec![InspectionSpan::resource(
                                test_id("raw_fish"),
                                crate::gameplay::ui::ResourceTextFallbackPolicy::Label,
                                "Raw Fish",
                            )],
                        ),
                        InspectionRow::from(format!("Next Regrow: in {next_regrow}")),
                    ],
                ),
            ],
        )
    }

    fn child_entities(world: &World, root: Entity, out: &mut Vec<Entity>) {
        let Some(children) = world.get::<Children>(root) else {
            return;
        };
        for child in children.iter() {
            out.push(child);
            child_entities(world, child, out);
        }
    }

    #[test]
    fn same_shape_document_updates_text_without_recreating_resource_chips() {
        let mut world = World::new();
        let root = world
            .spawn((InspectionDocumentWidgetRoot, Node::default()))
            .id();
        let theme = test_ui_authored_data().theme;
        let resource_catalog = test_resource_catalog();
        let mut state = SystemState::<(
            Commands,
            Query<&RenderedInspectionDocumentShape, With<InspectionDocumentWidgetRoot>>,
            Query<(&InspectionDocumentTextSegment, &mut Text)>,
        )>::new(&mut world);

        {
            let (mut commands, _, _) = state.get_mut(&mut world);
            rebuild_document_root(
                &mut commands,
                root,
                &resource_document("4 hours"),
                &theme,
                &resource_catalog,
                14.0,
            );
        }
        state.apply(&mut world);

        let original_chip = {
            let mut descendants = Vec::new();
            child_entities(&world, root, &mut descendants);
            descendants
                .into_iter()
                .find(|entity| world.get::<HudResourceChip>(*entity).is_some())
                .expect("expected resource chip to render")
        };

        let plan = InspectionDocumentRenderPlan::build(&resource_document("3 hours"));
        {
            let (_, shapes, mut text_segments) = state.get_mut(&mut world);
            assert!(rendered_document_shape_matches(
                shapes.get(root).ok(),
                &plan
            ));
            sync_existing_document_text(root, &plan, &mut text_segments);
        }
        state.apply(&mut world);

        assert!(world.get_entity(original_chip).is_ok());
        let text_values = {
            let mut texts = world
                .query::<(&InspectionDocumentTextSegment, &Text)>()
                .iter(&world)
                .filter(|(segment, _)| segment.root == root)
                .map(|(segment, text)| (segment.index, text.0.clone()))
                .collect::<Vec<_>>();
            texts.sort_by_key(|(index, _)| *index);
            texts.into_iter().map(|(_, text)| text).collect::<Vec<_>>()
        };
        assert!(
            text_values
                .iter()
                .any(|text| text == "Next Regrow: in 3 hours")
        );
    }
}
