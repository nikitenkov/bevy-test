use super::super::*;
use crate::gameplay::read_model::UiFrameReadModel;
use crate::gameplay::ui::inspection::InspectionHudView;
use crate::gameplay::ui::read_model::{NewWidgets, UiFramePresentationDirty};

pub fn should_sync_text_bindings(
    dirty: Res<UiFramePresentationDirty>,
    new_texts: NewWidgets<HudTextBindingWidget>,
) -> bool {
    dirty.contains(UiFramePresentationDirty::HUD_TEXT) || new_texts.any()
}

pub fn should_sync_inspection_title_text_bindings(
    inspection: Res<InspectionHudView>,
    new_texts: NewWidgets<InspectionTitleTextBindingWidget>,
) -> bool {
    inspection.is_changed() || new_texts.any()
}

pub fn should_sync_management_adjustment_value_texts(
    dirty: Res<UiFramePresentationDirty>,
    new_texts: NewWidgets<ManagementAdjustmentValueText>,
) -> bool {
    dirty.contains(UiFramePresentationDirty::MANAGEMENT_VALUES) || new_texts.any()
}

pub fn sync_text_bindings(
    frame: Res<UiFrameReadModel>,
    inspection: Res<InspectionHudView>,
    text_bindings: Res<UiTextBindingRegistry>,
    mut texts: Query<(&mut Text, &UiTextBinding), With<HudTextBindingWidget>>,
) {
    let values = UiResolvedTextBindings::from_sources(&text_bindings, &frame, &inspection);
    for (mut text, binding) in &mut texts {
        let value = text_bindings
            .resolve(&values, &binding.id)
            .or(binding.default_text.as_deref())
            .unwrap_or("");
        text.set_if_neq(Text::new(value));
    }
}

pub fn sync_inspection_title_text_bindings(
    frame: Res<UiFrameReadModel>,
    inspection: Res<InspectionHudView>,
    text_bindings: Res<UiTextBindingRegistry>,
    mut texts: Query<(&mut Text, &UiTextBinding), With<InspectionTitleTextBindingWidget>>,
) {
    let values = UiResolvedTextBindings::from_sources(&text_bindings, &frame, &inspection);
    for (mut text, binding) in &mut texts {
        debug_assert!(is_inspection_title_text_binding(&binding.id));
        let value = text_bindings
            .resolve(&values, &binding.id)
            .or(binding.default_text.as_deref())
            .unwrap_or("");
        text.set_if_neq(Text::new(value));
    }
}

pub fn sync_management_adjustment_value_texts(
    frame: Res<UiFrameReadModel>,
    mut texts: Query<(&ManagementAdjustmentValueText, &mut Text)>,
) {
    let management = &frame.hud.management;

    for (marker, mut text) in &mut texts {
        let value = match marker.0 {
            ManagementAdjustmentTarget::Priority(category) => {
                management.priority_value_text(category)
            }
            ManagementAdjustmentTarget::ReserveDays => management.reserve_days_value_text(),
            ManagementAdjustmentTarget::BirthReserveDays => {
                management.birth_reserve_days_value_text()
            }
            ManagementAdjustmentTarget::ResourceTarget(resource) => {
                management.resource_target_value_text(resource)
            }
        };
        text.set_if_neq(Text::new(value));
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::{RunSystemOnce, SystemState};

    use super::*;
    use crate::gameplay::read_model::testing::collect_ui_frame_read_model_from_world as collect_ui_frame_read_model;
    use crate::gameplay::ui::inspection::collect_inspection_hud_view_from_world as collect_inspection_hud_view;
    use crate::gameplay::ui::testing::UiHudFixture;

    fn insert_projection_resources(world: &mut World) {
        let frame = collect_ui_frame_read_model(world);
        world.insert_resource(frame);
        let inspection = collect_inspection_hud_view(world);
        world.insert_resource(inspection);
    }

    fn run_sync(world: &mut World) {
        insert_projection_resources(world);
        world
            .run_system_once(sync_text_bindings)
            .expect("sync_text_bindings should run in tests");
    }

    fn run_inspection_title_sync(world: &mut World) {
        insert_projection_resources(world);
        world
            .run_system_once(sync_inspection_title_text_bindings)
            .expect("sync_inspection_title_text_bindings should run in tests");
    }

    #[test]
    fn management_text_bindings_resolve_runtime_values_by_stable_id() {
        let mut fixture = UiHudFixture::new();
        let expected = {
            let frame = collect_ui_frame_read_model(fixture.world_mut());
            let inspection = collect_inspection_hud_view(fixture.world_mut());
            let text_bindings = fixture.world().resource::<UiTextBindingRegistry>().clone();
            let values = UiResolvedTextBindings::from_sources(&text_bindings, &frame, &inspection);
            text_bindings
                .resolve(
                    &values,
                    &UiTextBindingId::from(MANAGEMENT_TEXT_BUILD_STATUS),
                )
                .expect("registry should resolve build status text")
                .to_string()
        };
        fixture.world_mut().spawn((
            Text::new("placeholder"),
            UiTextBinding::with_default(MANAGEMENT_TEXT_BUILD_STATUS, "fallback"),
            HudTextBindingWidget,
        ));

        run_sync(fixture.world_mut());

        let text = fixture
            .world_mut()
            .query::<&Text>()
            .single(fixture.world())
            .unwrap();
        assert_eq!(text.0, expected);
    }

    #[test]
    fn management_text_bindings_fall_back_to_authored_defaults_when_missing() {
        let mut fixture = UiHudFixture::new();
        fixture.world_mut().spawn((
            Text::new("placeholder"),
            UiTextBinding::with_default("missing_binding", "Authored fallback"),
            HudTextBindingWidget,
        ));

        run_sync(fixture.world_mut());

        let text = fixture
            .world_mut()
            .query::<&Text>()
            .single(fixture.world())
            .unwrap();
        assert_eq!(text.0, "Authored fallback");
        assert!(
            !fixture
                .world()
                .resource::<UiTextBindingRegistry>()
                .contains(&UiTextBindingId::from("missing_binding"))
        );
    }

    #[test]
    fn sync_text_bindings_does_not_mark_stable_text_as_changed() {
        let mut fixture = UiHudFixture::new();
        fixture.world_mut().spawn((
            Text::new("placeholder"),
            UiTextBinding::new(UI_TEXT_SUMMARY),
            HudTextBindingWidget,
        ));

        run_sync(fixture.world_mut());
        fixture.world_mut().clear_trackers();
        run_sync(fixture.world_mut());

        let text = fixture
            .world_mut()
            .query::<Ref<Text>>()
            .single(fixture.world())
            .unwrap();
        assert!(!text.is_changed());
    }

    #[test]
    fn sync_text_bindings_populate_new_management_widgets_without_document_changes() {
        let mut fixture = UiHudFixture::new();

        run_sync(fixture.world_mut());
        fixture.world_mut().clear_trackers();
        fixture.world_mut().spawn((
            Text::new("placeholder"),
            UiTextBinding::with_default(MANAGEMENT_TEXT_BUILD_STATUS, "fallback"),
            HudTextBindingWidget,
        ));

        run_sync(fixture.world_mut());

        let text = fixture
            .world_mut()
            .query::<&Text>()
            .single(fixture.world())
            .unwrap();
        assert_ne!(text.0, "fallback");
    }

    #[test]
    fn text_binding_sync_condition_requires_dirty_text_or_new_widgets() {
        let mut world = World::new();
        world.insert_resource(UiFramePresentationDirty::default());
        world.spawn((
            Text::new("placeholder"),
            UiTextBinding::new(UI_TEXT_SUMMARY),
            HudTextBindingWidget,
        ));
        let mut state = SystemState::<(
            Res<UiFramePresentationDirty>,
            NewWidgets<HudTextBindingWidget>,
        )>::new(&mut world);

        {
            let (dirty, new_texts) = state.get(&world);
            assert!(should_sync_text_bindings(dirty, new_texts));
        }
        state.apply(&mut world);

        world.clear_trackers();

        {
            let (dirty, new_texts) = state.get(&world);
            assert!(!should_sync_text_bindings(dirty, new_texts));
        }

        world
            .resource_mut::<UiFramePresentationDirty>()
            .insert(UiFramePresentationDirty::HUD_TEXT);

        let (dirty, new_texts) = state.get(&world);
        assert!(should_sync_text_bindings(dirty, new_texts));
    }

    #[test]
    fn inspection_title_text_sync_condition_requires_inspection_changes_or_new_widgets() {
        let mut world = World::new();
        world.insert_resource(InspectionHudView::default());
        world.spawn((
            Text::new("placeholder"),
            UiTextBinding::new(UI_TEXT_INSPECTION_TITLE),
            InspectionTitleTextBindingWidget,
        ));
        let mut state = SystemState::<(
            Res<InspectionHudView>,
            NewWidgets<InspectionTitleTextBindingWidget>,
        )>::new(&mut world);

        {
            let (inspection, new_texts) = state.get(&world);
            assert!(should_sync_inspection_title_text_bindings(
                inspection, new_texts
            ));
        }
        state.apply(&mut world);

        world.clear_trackers();

        {
            let (inspection, new_texts) = state.get(&world);
            assert!(!should_sync_inspection_title_text_bindings(
                inspection, new_texts
            ));
        }

        world.resource_mut::<InspectionHudView>().panel.document =
            crate::gameplay::read_model::inspection::InspectionDocument::single_section(
                "Hut",
                vec!["Storage".to_string()],
            );

        let (inspection, new_texts) = state.get(&world);
        assert!(should_sync_inspection_title_text_bindings(
            inspection, new_texts
        ));
    }

    #[test]
    fn inspection_title_sync_populates_new_widgets_without_hud_text_changes() {
        let mut fixture = UiHudFixture::new();

        run_inspection_title_sync(fixture.world_mut());
        fixture.world_mut().clear_trackers();
        fixture.world_mut().spawn((
            Text::new("placeholder"),
            UiTextBinding::with_default(UI_TEXT_INSPECTION_TITLE, "fallback"),
            InspectionTitleTextBindingWidget,
        ));

        run_inspection_title_sync(fixture.world_mut());

        let text = fixture
            .world_mut()
            .query::<&Text>()
            .single(fixture.world())
            .unwrap();
        assert_eq!(text.0, "Inspect");
    }

    #[test]
    fn management_adjustment_text_sync_condition_requires_management_dirty_or_new_widgets() {
        let mut world = World::new();
        world.insert_resource(UiFramePresentationDirty::default());
        world.spawn((ManagementAdjustmentValueText(
            ManagementAdjustmentTarget::ReserveDays,
        ),));
        let mut state = SystemState::<(
            Res<UiFramePresentationDirty>,
            NewWidgets<ManagementAdjustmentValueText>,
        )>::new(&mut world);

        {
            let (dirty, new_texts) = state.get(&world);
            assert!(should_sync_management_adjustment_value_texts(
                dirty, new_texts
            ));
        }
        state.apply(&mut world);

        world.clear_trackers();

        {
            let (dirty, new_texts) = state.get(&world);
            assert!(!should_sync_management_adjustment_value_texts(
                dirty, new_texts
            ));
        }

        world
            .resource_mut::<UiFramePresentationDirty>()
            .insert(UiFramePresentationDirty::MANAGEMENT_VALUES);

        let (dirty, new_texts) = state.get(&world);
        assert!(should_sync_management_adjustment_value_texts(
            dirty, new_texts
        ));
    }
}
