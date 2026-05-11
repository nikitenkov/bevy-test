use super::super::document_rendering::{
    InspectionDocumentRenderPlan, InspectionDocumentTextSegment, RenderedInspectionDocumentShape,
    rebuild_document_root, rendered_document_shape_matches, sync_existing_document_text,
};
use super::super::prelude::*;
use crate::gameplay::economy::ResourceCatalog;
use crate::gameplay::read_model::UiFrameReadModel;
use crate::gameplay::read_model::diagnostics::SettlementTargetSummaryView;
use crate::gameplay::read_model::inspection::{
    InspectionDocument, InspectionRow, InspectionSection, SettlementEconomyRowOptions,
    build_settlement_economy_rows,
};
use crate::gameplay::ui::read_model::{NewWidgets, UiFramePresentationDirty};
use crate::prelude::ConstructionCatalog;

const TARGET_SUMMARY_DOCUMENT_BODY_FONT_SIZE: f32 = 11.0;

#[derive(Component)]
pub struct TargetSummaryDocumentWidgetRoot;

#[derive(Component, Debug, Clone, PartialEq)]
pub struct TargetSummaryDocumentState(InspectionDocument);

#[derive(SystemParam)]
pub struct TargetSummaryDocumentRenderQueries<'w, 's> {
    roots: Query<
        'w,
        's,
        (Entity, Option<&'static TargetSummaryDocumentState>),
        With<TargetSummaryDocumentWidgetRoot>,
    >,
    shapes: Query<
        'w,
        's,
        &'static RenderedInspectionDocumentShape,
        With<TargetSummaryDocumentWidgetRoot>,
    >,
    text_segments: Query<'w, 's, (&'static InspectionDocumentTextSegment, &'static mut Text)>,
}

pub fn should_sync_target_summary_document(
    dirty: Res<UiFramePresentationDirty>,
    new_roots: NewWidgets<TargetSummaryDocumentWidgetRoot>,
) -> bool {
    dirty.contains(UiFramePresentationDirty::MANAGEMENT_SUMMARIES) || new_roots.any()
}

pub fn sync_target_summary_document(
    mut commands: Commands,
    frame: Res<UiFrameReadModel>,
    ui_theme: Res<UiTheme>,
    resource_catalog: Res<ResourceCatalog>,
    construction_catalog: Res<ConstructionCatalog>,
    mut render_queries: TargetSummaryDocumentRenderQueries,
) {
    let document = build_target_summary_document(
        &frame.hud.management.target_summary,
        &resource_catalog,
        &construction_catalog,
    );
    let plan = InspectionDocumentRenderPlan::build(&document);

    for (root, state) in &render_queries.roots {
        if state.is_some_and(|state| state.0 == document) {
            continue;
        }
        if rendered_document_shape_matches(render_queries.shapes.get(root).ok(), &plan) {
            sync_existing_document_text(root, &plan, &mut render_queries.text_segments);
        } else {
            rebuild_document_root(
                &mut commands,
                root,
                &document,
                &ui_theme,
                &resource_catalog,
                TARGET_SUMMARY_DOCUMENT_BODY_FONT_SIZE,
            );
        }
        commands
            .entity(root)
            .insert(TargetSummaryDocumentState(document.clone()));
    }
}

fn build_target_summary_document(
    view: &SettlementTargetSummaryView,
    resource_catalog: &ResourceCatalog,
    construction_catalog: &ConstructionCatalog,
) -> InspectionDocument {
    let rows = match view {
        SettlementTargetSummaryView::NoSettlement => {
            vec![InspectionRow::text("No settlement available.")]
        }
        SettlementTargetSummaryView::Unavailable => {
            vec![InspectionRow::text("Resource targets unavailable.")]
        }
        SettlementTargetSummaryView::Economy(economy) => build_settlement_economy_rows(
            economy,
            resource_catalog,
            construction_catalog,
            SettlementEconomyRowOptions::TARGET_SUMMARY,
        ),
    };

    InspectionDocument::new("Targets", vec![InspectionSection::rows(rows)])
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::{RunSystemOnce, SystemState};

    use super::*;
    use crate::gameplay::read_model::testing::collect_ui_frame_read_model_from_world;
    use crate::gameplay::ui::testing::UiHudFixture;

    fn run_sync(world: &mut World) {
        let frame = collect_ui_frame_read_model_from_world(world);
        world.insert_resource(frame);
        world
            .run_system_once(sync_target_summary_document)
            .expect("sync_target_summary_document should run in tests");
    }

    #[test]
    fn target_summary_document_sync_condition_requires_management_summaries_or_new_roots() {
        let mut world = World::new();
        world.insert_resource(UiFramePresentationDirty::default());
        world.spawn(TargetSummaryDocumentWidgetRoot);
        let mut state = SystemState::<(
            Res<UiFramePresentationDirty>,
            NewWidgets<TargetSummaryDocumentWidgetRoot>,
        )>::new(&mut world);

        {
            let (dirty, new_roots) = state.get(&world);
            assert!(should_sync_target_summary_document(dirty, new_roots));
        }
        state.apply(&mut world);
        world.clear_trackers();

        {
            let (dirty, new_roots) = state.get(&world);
            assert!(!should_sync_target_summary_document(dirty, new_roots));
        }

        world
            .resource_mut::<UiFramePresentationDirty>()
            .insert(UiFramePresentationDirty::MANAGEMENT_SUMMARIES);

        let (dirty, new_roots) = state.get(&world);
        assert!(should_sync_target_summary_document(dirty, new_roots));
    }

    #[test]
    fn sync_target_summary_document_skips_rebuild_when_document_is_unchanged() {
        let mut fixture = UiHudFixture::new();
        let root = fixture
            .world_mut()
            .spawn((TargetSummaryDocumentWidgetRoot, Node::default()))
            .id();

        run_sync(fixture.world_mut());
        let before_children = fixture
            .world()
            .get::<Children>(root)
            .expect("target summary root should receive children on first sync")
            .iter()
            .collect::<Vec<_>>();

        fixture.world_mut().clear_trackers();
        run_sync(fixture.world_mut());

        let after_children = fixture
            .world()
            .get::<Children>(root)
            .expect("target summary root should keep children after stable sync")
            .iter()
            .collect::<Vec<_>>();
        assert_eq!(before_children, after_children);
    }
}
