use super::*;
use crate::gameplay::management_actions::MANAGEMENT_ACTION_KIND_FIELD_DESIGNATION;
use crate::gameplay::ui::types::MANAGEMENT_TEXT_FIELD_SUMMARY;
use strum::IntoEnumIterator;

#[test]
fn management_panel_states_iterate_in_launcher_order_and_toggle_cleanly() {
    let registry = load_management_panel_registry();
    assert_eq!(
        registry
            .panels()
            .iter()
            .map(|panel| panel.id.as_str())
            .collect::<Vec<_>>(),
        vec![
            MANAGEMENT_PANEL_BUILD,
            MANAGEMENT_PANEL_TECH,
            MANAGEMENT_PANEL_PRIORITIES,
            MANAGEMENT_PANEL_TARGETS,
        ]
    );

    let mut panel_state = ManagementPanelState::default();
    panel_state.toggle(MANAGEMENT_PANEL_BUILD);
    assert_eq!(panel_state.active_panel(), Some(MANAGEMENT_PANEL_BUILD));
    panel_state.toggle(MANAGEMENT_PANEL_BUILD);
    assert_eq!(panel_state.active_panel(), None);
    panel_state.toggle(MANAGEMENT_PANEL_BUILD);
    panel_state.toggle(MANAGEMENT_PANEL_TECH);
    assert_eq!(panel_state.active_panel(), Some(MANAGEMENT_PANEL_TECH));
}

#[test]
fn management_panel_descriptors_expose_launcher_hotkey_and_overlay_metadata_once() {
    let registry = load_management_panel_registry();
    let ui_surfaces = crate::gameplay::ui::authored_data::test_ui_authored_data().ui_surfaces;
    let catalogs = crate::gameplay::catalog::test_gameplay_catalogs();
    let construction_catalog = catalogs.construction_catalog;
    let crop_catalog = catalogs.crop_catalog;
    let panels = registry.panels();

    assert_eq!(
        panels
            .iter()
            .map(|panel| panel.title.as_str())
            .collect::<Vec<_>>(),
        vec!["Build", "Tech", "Priorities", "Targets"]
    );
    assert_eq!(
        panels
            .iter()
            .map(|panel| panel.launcher_label.as_str())
            .collect::<Vec<_>>(),
        vec!["Build\n[B]", "Tech\n[T]", "Priorities\n[P]", "Targets\n[R]"]
    );
    assert_eq!(
        panels
            .iter()
            .map(|panel| {
                panel
                    .header
                    .title_binding
                    .as_ref()
                    .map(|binding| binding.as_str())
            })
            .collect::<Vec<_>>(),
        vec![None, Some(MANAGEMENT_TEXT_TECH_TITLE), None, None]
    );
    assert_eq!(
        panels.iter().map(|panel| panel.hotkey).collect::<Vec<_>>(),
        vec![KeyCode::KeyB, KeyCode::KeyT, KeyCode::KeyP, KeyCode::KeyR]
    );
    assert_eq!(
        panels
            .iter()
            .map(|panel| ui_surfaces.overlay_height(&panel.surface_id))
            .collect::<Vec<_>>(),
        vec![Some(380.0), Some(352.0), Some(286.0), Some(330.0)]
    );
    assert_eq!(
        registry
            .panel(MANAGEMENT_PANEL_TECH)
            .map(|panel| panel.title.as_str()),
        Some("Tech")
    );
    assert_eq!(
        {
            let mut widget_ids = Vec::new();
            collect_widget_ids(
                ui_surfaces
                    .widgets(&panels[0].surface_id)
                    .expect("authored build panel should resolve its surface widgets"),
                &mut widget_ids,
            );
            widget_ids
        },
        vec![
            (MANAGEMENT_WIDGET_FAMILY_CONTAINER, "build_body"),
            (MANAGEMENT_WIDGET_FAMILY_TEXT, "build_status_text"),
            (MANAGEMENT_WIDGET_FAMILY_TEXT, "field_summary_text"),
            (MANAGEMENT_WIDGET_FAMILY_ACTION_CATALOG, "field_catalog"),
            (MANAGEMENT_WIDGET_FAMILY_ACTION_CATALOG, "build_catalog")
        ]
    );

    let mut build_catalog_index = 0;
    let field_catalog = nth_action_catalog(
        ui_surfaces
            .widgets(&panels[0].surface_id)
            .expect("authored build panel should resolve its surface widgets"),
        &mut build_catalog_index,
    )
    .expect("expected field panel catalog widget");
    assert_eq!(
        field_catalog.action_kind_id,
        MANAGEMENT_ACTION_KIND_FIELD_DESIGNATION
    );
    assert_eq!(
        field_catalog
            .actions
            .iter()
            .map(|action| action.target_id.as_str())
            .collect::<Vec<_>>(),
        crop_catalog
            .iter()
            .map(|crop| {
                crop_catalog
                    .key(crop)
                    .expect("crop catalog entries must expose their authored key")
            })
            .collect::<Vec<_>>()
    );

    build_catalog_index = 1;
    let build_catalog = nth_action_catalog(
        ui_surfaces
            .widgets(&panels[0].surface_id)
            .expect("authored build panel should resolve its surface widgets"),
        &mut build_catalog_index,
    )
    .expect("expected build panel catalog widget");
    assert_eq!(build_catalog.action_kind_id, MANAGEMENT_ACTION_KIND_BUILD);
    assert_eq!(
        build_catalog
            .actions
            .iter()
            .map(|action| action.target_id.as_str())
            .collect::<Vec<_>>(),
        construction_catalog
            .entries()
            .map(|entry| entry.id().as_str())
            .collect::<Vec<_>>()
    );

    assert_eq!(
        {
            let mut widget_ids = Vec::new();
            collect_widget_ids(
                ui_surfaces
                    .widgets(&panels[1].surface_id)
                    .expect("authored tech panel should resolve its surface widgets"),
                &mut widget_ids,
            );
            widget_ids
        },
        vec![
            (MANAGEMENT_WIDGET_FAMILY_CONTAINER, "tech_body"),
            (MANAGEMENT_WIDGET_FAMILY_TEXT, "unlock_status_text"),
            (MANAGEMENT_WIDGET_FAMILY_ACTION_CATALOG, "unlock_catalog")
        ]
    );
    let mut tech_catalog_index = 0;
    let tech_catalog = nth_action_catalog(
        ui_surfaces
            .widgets(&panels[1].surface_id)
            .expect("authored tech panel should resolve its surface widgets"),
        &mut tech_catalog_index,
    )
    .expect("expected tech panel catalog widget");
    assert_eq!(tech_catalog.action_kind_id, MANAGEMENT_ACTION_KIND_UNLOCK);
    assert_eq!(
        tech_catalog
            .actions
            .iter()
            .map(|action| action.target_id.as_str())
            .collect::<Vec<_>>(),
        all_unlock_definitions()
            .map(|definition| definition.id.as_str())
            .collect::<Vec<_>>()
    );
    assert!(registry.panel("missing").is_none());
}

#[test]
fn management_panel_descriptors_drive_panel_body_composition() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);

    click_launcher_button(&mut app, MANAGEMENT_PANEL_BUILD);
    {
        let world = app.world_mut();
        let construction_catalog = world
            .resource::<crate::gameplay::construction::prelude::ConstructionCatalog>()
            .clone();
        let crop_catalog = world
            .resource::<crate::gameplay::farming::CropCatalog>()
            .clone();
        assert_eq!(text_binding_count(world, MANAGEMENT_TEXT_BUILD_STATUS), 1);
        assert_eq!(text_binding_count(world, MANAGEMENT_TEXT_FIELD_SUMMARY), 1);
        assert_eq!(
            management_action_count(world, |action| {
                action.kind_id == MANAGEMENT_ACTION_KIND_FIELD_DESIGNATION
            }),
            crop_catalog.iter().count()
        );
        assert_eq!(
            management_action_count(world, |action| action.kind_id
                == MANAGEMENT_ACTION_KIND_BUILD),
            all_known_building_definitions(&construction_catalog).count()
        );
    }

    click_launcher_button(&mut app, MANAGEMENT_PANEL_TECH);
    {
        let world = app.world_mut();
        assert_eq!(text_binding_count(world, MANAGEMENT_TEXT_UNLOCK_STATUS), 1);
        assert_eq!(
            management_action_count(world, |action| {
                action.kind_id == MANAGEMENT_ACTION_KIND_UNLOCK
            }),
            all_unlock_definitions().count()
        );
    }

    click_launcher_button(&mut app, MANAGEMENT_PANEL_PRIORITIES);
    {
        let world = app.world_mut();
        assert_eq!(
            text_binding_count(world, MANAGEMENT_TEXT_PRIORITY_SUMMARY),
            1
        );
        assert_eq!(
            world
                .query::<&ManagementAdjustmentValueText>()
                .iter(world)
                .filter(|marker| matches!(marker.0, ManagementAdjustmentTarget::Priority(_)))
                .count(),
            WorkCategory::iter().count()
        );
    }

    click_launcher_button(&mut app, MANAGEMENT_PANEL_TARGETS);
    {
        let world = app.world_mut();
        let target_resources = world
            .resource::<ResourcePresentationCatalog>()
            .target_resources()
            .collect::<Vec<_>>();
        assert!(!has_text_binding_widget(world, "target_summary"));
        assert_eq!(
            world
                .query_filtered::<Entity, With<crate::gameplay::ui::hud::TargetSummaryDocumentWidgetRoot>>()
                .iter(world)
                .count(),
            1
        );
        assert_eq!(
            world
                .query::<&ManagementAdjustmentValueText>()
                .iter(world)
                .filter(|marker| marker.0 == ManagementAdjustmentTarget::ReserveDays)
                .count(),
            1
        );
        assert_eq!(
            world
                .query::<&ManagementAdjustmentValueText>()
                .iter(world)
                .filter(|marker| marker.0 == ManagementAdjustmentTarget::BirthReserveDays)
                .count(),
            1
        );
        assert_eq!(
            world
                .query::<&ManagementAdjustmentValueText>()
                .iter(world)
                .filter(|marker| {
                    matches!(marker.0, ManagementAdjustmentTarget::ResourceTarget(_))
                })
                .count(),
            target_resources.len()
        );
        for resource in target_resources {
            assert_eq!(
                resource_target_adjustment_row_chip_resources(world, resource),
                vec![resource]
            );
        }
    }
}

#[test]
fn management_overlay_header_binding_is_driven_by_authored_panel_metadata() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);

    click_launcher_button(&mut app, MANAGEMENT_PANEL_BUILD);
    {
        let world = app.world_mut();
        assert_eq!(text_binding_count(world, MANAGEMENT_TEXT_TECH_TITLE), 0);
    }

    click_launcher_button(&mut app, MANAGEMENT_PANEL_TECH);
    {
        let world = app.world_mut();
        assert_eq!(text_binding_count(world, MANAGEMENT_TEXT_TECH_TITLE), 1);
    }
}

#[test]
fn management_panel_hotkeys_map_to_the_expected_panels() {
    let registry = load_management_panel_registry();

    assert_eq!(
        registry
            .panel(MANAGEMENT_PANEL_BUILD)
            .map(|panel| (panel.id.as_str().to_string(), panel.hotkey)),
        Some((MANAGEMENT_PANEL_BUILD.to_string(), KeyCode::KeyB))
    );
    assert_eq!(
        registry
            .panel(MANAGEMENT_PANEL_TECH)
            .map(|panel| (panel.id.as_str().to_string(), panel.hotkey)),
        Some((MANAGEMENT_PANEL_TECH.to_string(), KeyCode::KeyT))
    );
    assert_eq!(
        registry
            .panel(MANAGEMENT_PANEL_PRIORITIES)
            .map(|panel| (panel.id.as_str().to_string(), panel.hotkey)),
        Some((MANAGEMENT_PANEL_PRIORITIES.to_string(), KeyCode::KeyP))
    );
    assert_eq!(
        registry
            .panel(MANAGEMENT_PANEL_TARGETS)
            .map(|panel| (panel.id.as_str().to_string(), panel.hotkey)),
        Some((MANAGEMENT_PANEL_TARGETS.to_string(), KeyCode::KeyR))
    );
    assert_eq!(registry.panel("missing").map(|panel| panel.hotkey), None);
}

#[test]
fn management_panel_hotkeys_drive_runtime_panel_toggles_from_the_registry() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);

    let key = app
        .world()
        .resource::<ManagementPanelRegistry>()
        .panel(MANAGEMENT_PANEL_BUILD)
        .expect("authored build panel should exist")
        .hotkey;

    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(key);
    run_update_step_with_runtime_invariants(&mut app);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(key);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .clear();

    assert_eq!(
        app.world()
            .resource::<ManagementPanelState>()
            .active_panel(),
        Some(MANAGEMENT_PANEL_BUILD)
    );
}
