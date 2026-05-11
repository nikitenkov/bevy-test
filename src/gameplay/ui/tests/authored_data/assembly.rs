use super::super::testing::{
    add_test_management_action_catalog_surface, add_test_management_panel,
    add_test_management_text_surface, add_test_resource_icon, build_test_ui_authored_data,
    load_ui_authored_assets_from_assets,
};
use super::*;
use crate::gameplay::economy::ResourceCatalog;
use crate::gameplay::economy::catalog::assets::{ResourceCatalogAsset, ResourceFamilyCatalogAsset};
use crate::gameplay::economy::catalog::loading::{
    RESOURCE_CATALOG_ASSET_PATH, RESOURCE_FAMILY_CATALOG_ASSET_PATH, load_ron_from_assets,
};
use crate::gameplay::ui::hud::{HUD_CHROME_ASSET_PATH, MANAGEMENT_PANEL_ASSET_PATH};
use crate::gameplay::ui::types::resource_icons::{
    RESOURCE_ICON_REGISTRY_ASSET_PATH, ResourceIconCoverage, ResourceIconDescriptorAsset,
    ResourceIconRegistryLoadError,
};
use crate::gameplay::ui::types::{
    MANAGEMENT_TEXT_BUILD_STATUS, MANAGEMENT_TEXT_TECH_TITLE, MANAGEMENT_WIDGET_FAMILY_TEXT,
};
use crate::gameplay::ui::types::{ManagementTextWidgetDescriptor, WidgetTextTone};
use crate::gameplay::ui::{ResolvedResourceIcon, ResourceTextFallbackPolicy};

enum SurfaceLocation {
    HudChrome(usize),
    Management(usize),
}

fn surface_location(assets: &UiAuthoredDataAssets, surface_id: &str) -> SurfaceLocation {
    if let Some(index) = assets
        .hud_chrome
        .surfaces
        .iter()
        .position(|surface| surface.surface_id == surface_id)
    {
        return SurfaceLocation::HudChrome(index);
    }

    assets
        .management_panels
        .surfaces
        .iter()
        .position(|surface| surface.surface_id == surface_id)
        .map(SurfaceLocation::Management)
        .expect("tests should find the requested authored UI surface")
}

#[test]
fn shared_builder_rejects_invalid_theme_assets() {
    let mut world = World::new();
    let mut assets = load_ui_authored_assets_from_assets()
        .expect("tests should load raw authored UI assets through the shared surface");
    assets.theme.shell.outer_margin = assets.theme.shell.top_bar.height;

    assert_eq!(
        build_test_ui_authored_data(&mut world, assets),
        Err(UiAuthoredDataBootstrapError::Theme(
            UiThemeLoadError::Validation {
                path: UI_THEME_ASSET_PATH.into(),
                message: "shell.top_bar.height must be greater than shell.outer_margin".into(),
            }
        ))
    );
}

#[test]
fn shared_builder_keeps_missing_bespoke_icons_as_placeholder_runtime_state() {
    let mut world = World::new();
    let authored_data = build_test_ui_authored_data(
        &mut world,
        load_ui_authored_assets_from_assets()
            .expect("tests should load raw authored UI assets through the shared surface"),
    )
    .expect("missing bespoke icon coverage should remain a valid authored-data state");
    let resource_catalog = world.resource::<ResourceCatalog>();
    let apples = resource_catalog
        .resolve("apples")
        .expect("tests should resolve apples from the authored resource catalog");
    let icon = authored_data
        .resource_icons
        .resolve(apples, resource_catalog);

    assert_eq!(
        icon,
        ResolvedResourceIcon::Placeholder(authored_data.resource_icons.placeholder())
    );
    assert_eq!(icon.image_path(), "icons/resources/placeholder.png");
    assert_eq!(icon.placeholder_profile(), Some("resource_placeholder"));
    assert_eq!(
        ResourceTextFallbackPolicy::SummaryLabel.text(apples, resource_catalog),
        "Apples"
    );
}

#[test]
fn shared_builder_reports_surfaced_resource_icon_coverage_for_all_authored_resources() {
    let mut world = World::new();
    let authored_data = build_test_ui_authored_data(
        &mut world,
        load_ui_authored_assets_from_assets()
            .expect("tests should load raw authored UI assets through the shared surface"),
    )
    .expect("resource icon coverage audit should build successfully");
    let resource_catalog = world.resource::<ResourceCatalog>();
    let coverage = authored_data
        .resource_icons
        .surfaced_resource_coverage(resource_catalog);

    assert_eq!(coverage.len(), resource_catalog.entries().count());
    assert_eq!(
        coverage
            .iter()
            .filter(|entry| entry.coverage.is_placeholder())
            .map(|entry| entry.resource_key.as_ref())
            .collect::<Vec<_>>(),
        vec!["apples", "barley_grain", "primitive_spud"]
    );
    assert_eq!(
        coverage
            .iter()
            .filter(|entry| !entry.coverage.is_placeholder())
            .map(|entry| entry.resource_key.as_ref())
            .collect::<Vec<_>>(),
        vec![
            "barley_porridge",
            "barley_sheaf",
            "berries",
            "cooked_fish",
            "cooked_meat",
            "dried_fish",
            "dried_meat",
            "primitive_knife",
            "raw_fish",
            "raw_meat",
            "sticks",
            "stone",
            "stone_axe",
            "wood_logs",
            "wooden_harpoon",
            "wooden_spear",
        ]
    );

    let apples = coverage
        .iter()
        .find(|entry| entry.resource_key.as_ref() == "apples")
        .expect("coverage should include apples");
    assert_eq!(apples.label.as_ref(), "Apples");
    assert_eq!(
        apples.coverage.image_path(),
        "icons/resources/placeholder.png"
    );
    assert_eq!(
        apples.coverage,
        ResourceIconCoverage::Placeholder {
            image_path: "icons/resources/placeholder.png".into(),
            profile: "resource_placeholder".into(),
        }
    );
}

#[test]
fn shared_builder_resolves_high_value_surface_resources_to_bespoke_icons() {
    let mut world = World::new();
    let authored_data = build_test_ui_authored_data(
        &mut world,
        load_ui_authored_assets_from_assets()
            .expect("tests should load raw authored UI assets through the shared surface"),
    )
    .expect("high-value resource icon coverage should build successfully");
    let resource_catalog = world.resource::<ResourceCatalog>();

    for (resource_id, image_path) in [
        ("barley_porridge", "icons/resources/barley_porridge.png"),
        ("barley_sheaf", "icons/resources/barley_sheaf.png"),
        ("berries", "icons/resources/berries.png"),
        ("sticks", "icons/resources/sticks.png"),
        ("stone", "icons/resources/stone.png"),
        ("wooden_harpoon", "icons/resources/wooden_harpoon.png"),
        ("primitive_knife", "icons/resources/primitive_knife.png"),
        ("wooden_spear", "icons/resources/wooden_spear.png"),
    ] {
        let resource = resource_catalog
            .resolve(resource_id)
            .unwrap_or_else(|_| panic!("tests should resolve `{resource_id}` from the catalog"));
        let icon = authored_data
            .resource_icons
            .resolve(resource, resource_catalog);

        assert_eq!(icon.image_path(), image_path);
        assert_eq!(icon.placeholder_profile(), None);
    }
}

#[test]
fn shared_builder_rejects_invalid_camera_tuning_assets() {
    let mut world = World::new();
    let mut assets = load_ui_authored_assets_from_assets()
        .expect("tests should load raw authored UI assets through the shared surface");
    assets.camera_tuning.opening.point_limit_for_clearing_bounds = 0;

    assert_eq!(
        build_test_ui_authored_data(&mut world, assets),
        Err(UiAuthoredDataBootstrapError::CameraTuning(
            UiCameraTuningLoadError::Validation {
                path: UI_CAMERA_TUNING_ASSET_PATH.into(),
                message: "opening.point_limit_for_clearing_bounds must be greater than zero".into(),
            }
        ))
    );
}

#[test]
fn shared_builder_rejects_broken_resource_icon_paths() {
    let mut world = World::new();
    let mut assets = load_ui_authored_assets_from_assets()
        .expect("tests should load raw authored UI assets through the shared surface");

    // We manually add an icon descriptor since the base registry is empty
    let broken_icon_id = "broken_icon".to_string();
    assets
        .resource_icons
        .icons
        .push(ResourceIconDescriptorAsset {
            id: broken_icon_id.clone(),
            image_path: "icons/resources/missing.png".into(),
        });

    assert_eq!(
        build_test_ui_authored_data(&mut world, assets),
        Err(UiAuthoredDataBootstrapError::ResourceIcons(
            ResourceIconRegistryLoadError::Validation {
                path: RESOURCE_ICON_REGISTRY_ASSET_PATH.into(),
                message: format!(
                    "icon `{broken_icon_id}` image_path `icons/resources/missing.png` does not exist under assets/"
                )
                .into(),
            }
        ))
    );
}

#[test]
fn shared_builder_rejects_resources_with_unknown_explicit_icon_assignments() {
    let mut world = World::new();
    let assets = load_ui_authored_assets_from_assets()
        .expect("tests should load raw authored UI assets through the shared surface");

    // We force an explicit icon assignment for a resource that doesn't have a conventional file
    // and isn't in the registry.
    // apples doesn't have a conventional icon file (apples.png doesn't exist yet)
    let mut resources_asset =
        load_ron_from_assets::<ResourceCatalogAsset>(RESOURCE_CATALOG_ASSET_PATH)
            .expect("tests should load resource catalog asset");

    let apples = resources_asset
        .resources
        .iter_mut()
        .find(|r| r.id == "apples")
        .expect("test catalog should have apples");
    apples.ui.icon = Some("unknown_icon".to_string());

    // We need to inject this catalog into the world for build_test_ui_authored_data to use it
    let family_catalog_asset =
        load_ron_from_assets::<ResourceFamilyCatalogAsset>(RESOURCE_FAMILY_CATALOG_ASSET_PATH)
            .expect("tests should load family catalog asset");
    let catalog = ResourceCatalog::from_assets(resources_asset, family_catalog_asset)
        .expect("should compile modified catalog");
    world.insert_resource(catalog);

    assert_eq!(
        build_test_ui_authored_data(&mut world, assets),
        Err(UiAuthoredDataBootstrapError::ResourceIcons(
            ResourceIconRegistryLoadError::Validation {
                path: RESOURCE_ICON_REGISTRY_ASSET_PATH.into(),
                message: "resource `apples` references unknown icon `unknown_icon`".into(),
            }
        ))
    );
}

#[test]
fn shared_builder_rejects_invalid_management_panel_assets() {
    let mut world = World::new();
    let mut assets = load_ui_authored_assets_from_assets()
        .expect("tests should load raw authored UI assets through the shared surface");

    let build_panel = assets
        .management_panels
        .panels
        .iter_mut()
        .find(|panel| panel.id == "build")
        .expect("tests should find the authored build management panel");
    let expected_surface_id = build_panel.surface_id.clone();
    let expected_widget_id = "build_status_text".to_string();
    match surface_location(&assets, &expected_surface_id) {
        SurfaceLocation::HudChrome(index) => {
            assets.hud_chrome.surfaces[index].widgets[0] = ron::from_str(&format!(
                r#"
        (
            widget_id: "{expected_widget_id}",
            family_id: "text",
        )
        "#
            ))
            .expect("tests should rebuild a supported management text widget descriptor");
        }
        SurfaceLocation::Management(index) => {
            assets.management_panels.surfaces[index].widgets[0] = ron::from_str(&format!(
                r#"
        (
            widget_id: "{expected_widget_id}",
            family_id: "text",
        )
        "#
            ))
            .expect("tests should rebuild a supported management text widget descriptor");
        }
    }

    assert_eq!(
        build_test_ui_authored_data(&mut world, assets),
        Err(UiAuthoredDataBootstrapError::UiSurfaces(
            ManagementPanelRegistryLoadError::InvalidWidgetConfig {
                asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
                surface_id: expected_surface_id.into(),
                family: MANAGEMENT_WIDGET_FAMILY_TEXT.into(),
                widget: expected_widget_id.into(),
                message:
                    "invalid payload: 1:2: Unexpected missing field named `binding` in `TextWidgetAssetPayload`"
                        .into(),
            }
        ))
    );
}

#[test]
fn shared_builder_rejects_unknown_crop_action_targets() {
    let mut world = World::new();
    let mut assets = load_ui_authored_assets_from_assets()
        .expect("tests should load raw authored UI assets through the shared surface");

    add_test_management_action_catalog_surface(
        &mut assets,
        "invalid_field_actions",
        "invalid_field_catalog",
        "field_designation",
        &["missing_crop"],
    );
    add_test_management_panel(
        &mut assets,
        "invalid_field_panel",
        "Fields",
        "Fields",
        "F",
        "invalid_field_actions",
        None,
    );

    assert_eq!(
        build_test_ui_authored_data(&mut world, assets),
        Err(UiAuthoredDataBootstrapError::UiSurfaces(
            ManagementPanelRegistryLoadError::InvalidActionDescriptor {
                asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
                surface_id: "invalid_field_actions".into(),
                widget: "invalid_field_catalog".into(),
                action_kind: "field_designation".into(),
                action_id: "missing_crop".into(),
            }
        ))
    );
}

#[test]
fn shared_builder_rejects_unknown_widget_family_assets() {
    let mut world = World::new();
    let mut assets = load_ui_authored_assets_from_assets()
        .expect("tests should load raw authored UI assets through the shared surface");

    if let SurfaceLocation::HudChrome(index) = surface_location(&assets, "summary_panel") {
        assets.hud_chrome.surfaces[index].widgets[0] = ron::from_str(
            r#"
        (
            widget_id: "summary_text",
            family_id: "missing_family",
        )
        "#,
        )
        .expect("tests should rebuild a supported management widget descriptor shape");
    } else {
        panic!("tests should find the summary panel in hud chrome surfaces");
    }

    assert_eq!(
        build_test_ui_authored_data(&mut world, assets),
        Err(UiAuthoredDataBootstrapError::UiSurfaces(
            ManagementPanelRegistryLoadError::UnknownWidgetFamily {
                asset_path: HUD_CHROME_ASSET_PATH.into(),
                surface_id: "summary_panel".into(),
                family: "missing_family".into(),
            }
        ))
    );
}

#[test]
fn shared_builder_rejects_duplicate_widget_ids_within_a_surface() {
    let mut world = World::new();
    let mut assets = load_ui_authored_assets_from_assets()
        .expect("tests should load raw authored UI assets through the shared surface");

    if let SurfaceLocation::HudChrome(index) = surface_location(&assets, "summary_panel") {
        let duplicate_widget_id = assets.hud_chrome.surfaces[index].widgets[0]
            .widget_id
            .clone();
        assets.hud_chrome.surfaces[index].widgets.push(
            ron::from_str(&format!(
                r#"
            (
                widget_id: "{duplicate_widget_id}",
                family_id: "text",
                payload: (
                    binding: "summary",
                ),
            )
            "#,
            ))
            .expect("tests should rebuild a supported management widget descriptor shape"),
        );

        assert_eq!(
            build_test_ui_authored_data(&mut world, assets),
            Err(UiAuthoredDataBootstrapError::UiSurfaces(
                ManagementPanelRegistryLoadError::DuplicateWidgetId {
                    asset_path: HUD_CHROME_ASSET_PATH.into(),
                    surface_id: "summary_panel".into(),
                    widget_id: duplicate_widget_id.into(),
                }
            ))
        );
    } else {
        panic!("tests should find the summary panel in hud chrome surfaces");
    }
}

#[test]
fn shared_builder_rejects_invalid_hud_chrome_assets() {
    let mut world = World::new();
    let mut assets = load_ui_authored_assets_from_assets()
        .expect("tests should load raw authored UI assets through the shared surface");

    if let SurfaceLocation::HudChrome(index) = surface_location(&assets, "summary_panel") {
        assets.hud_chrome.surfaces[index].widgets[0] = ron::from_str(
            r#"
        (
            widget_id: "summary_text",
            family_id: "text",
            payload: (
                binding: "missing_binding",
            ),
        )
        "#,
        )
        .expect("tests should rebuild a supported management text widget descriptor");
    } else {
        panic!("tests should find the summary panel in hud chrome surfaces");
    }

    assert_eq!(
        build_test_ui_authored_data(&mut world, assets),
        Err(UiAuthoredDataBootstrapError::UiSurfaces(
            ManagementPanelRegistryLoadError::InvalidWidgetConfig {
                asset_path: HUD_CHROME_ASSET_PATH.into(),
                surface_id: "summary_panel".into(),
                family: MANAGEMENT_WIDGET_FAMILY_TEXT.into(),
                widget: "summary_text".into(),
                message: "unknown text binding `missing_binding`".into(),
            }
        ))
    );
}

#[test]
fn shared_builder_accepts_data_only_surface_growth_with_existing_text_bindings() {
    let mut world = World::new();
    let mut assets = load_ui_authored_assets_from_assets()
        .expect("tests should load raw authored UI assets through the shared surface");
    add_test_management_text_surface(
        &mut assets,
        "extension_surface",
        "extension_status_text",
        MANAGEMENT_TEXT_BUILD_STATUS,
        "Extension ready",
    );

    let authored = build_test_ui_authored_data(&mut world, assets)
        .expect("existing text bindings should allow data-only surface growth");
    let surface = authored
        .ui_surfaces
        .surface("extension_surface")
        .expect("data-only extension surface should compile");
    let widget = surface
        .widgets()
        .first()
        .expect("extension surface should contain one text widget");
    let payload = widget
        .payload::<ManagementTextWidgetDescriptor>()
        .expect("extension text widget should compile to a text payload");

    assert_eq!(surface.overlay_height(), Some(240.0));
    assert_eq!(widget.family_id.as_ref(), MANAGEMENT_WIDGET_FAMILY_TEXT);
    assert_eq!(widget.widget_id.as_ref(), "extension_status_text");
    assert_eq!(payload.binding.as_ref(), MANAGEMENT_TEXT_BUILD_STATUS);
    assert_eq!(payload.default_text, "Extension ready");
    assert_eq!(payload.tone, WidgetTextTone::Accent);
}

#[test]
fn shared_builder_accepts_data_only_panel_growth_for_authored_surfaces() {
    let mut world = World::new();
    let mut assets = load_ui_authored_assets_from_assets()
        .expect("tests should load raw authored UI assets through the shared surface");
    add_test_management_text_surface(
        &mut assets,
        "extension_panel_surface",
        "extension_title_text",
        MANAGEMENT_TEXT_TECH_TITLE,
        "Extensions",
    );
    add_test_management_panel(
        &mut assets,
        "extensions",
        "Extensions",
        "Extensions",
        "X",
        "extension_panel_surface",
        Some(MANAGEMENT_TEXT_TECH_TITLE),
    );

    let authored = build_test_ui_authored_data(&mut world, assets)
        .expect("existing surfaces, hotkeys, and bindings should allow data-only panel growth");
    let panel = authored
        .management_panels
        .panel("extensions")
        .expect("data-only extension panel should compile");

    assert_eq!(panel.title, "Extensions");
    assert_eq!(panel.launcher_label, "Extensions\n[X]");
    assert_eq!(panel.hotkey, KeyCode::KeyX);
    assert_eq!(panel.surface_id.as_ref(), "extension_panel_surface");
    assert_eq!(
        panel
            .header
            .title_binding
            .as_ref()
            .map(|binding| binding.as_ref()),
        Some(MANAGEMENT_TEXT_TECH_TITLE)
    );
}

#[test]
fn shared_builder_rejects_surface_growth_with_unregistered_text_binding_ids() {
    let mut world = World::new();
    let mut assets = load_ui_authored_assets_from_assets()
        .expect("tests should load raw authored UI assets through the shared surface");
    add_test_management_text_surface(
        &mut assets,
        "extension_surface",
        "extension_status_text",
        "extension_binding",
        "Extension ready",
    );

    assert_eq!(
        build_test_ui_authored_data(&mut world, assets),
        Err(UiAuthoredDataBootstrapError::UiSurfaces(
            ManagementPanelRegistryLoadError::InvalidWidgetConfig {
                asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
                surface_id: "extension_surface".into(),
                family: MANAGEMENT_WIDGET_FAMILY_TEXT.into(),
                widget: "extension_status_text".into(),
                message: "unknown text binding `extension_binding`".into(),
            }
        ))
    );
}

#[test]
fn shared_builder_rejects_panel_growth_with_unknown_action_kinds() {
    let mut world = World::new();
    let mut assets = load_ui_authored_assets_from_assets()
        .expect("tests should load raw authored UI assets through the shared surface");
    add_test_management_action_catalog_surface(
        &mut assets,
        "extension_panel_surface",
        "extension_actions",
        "extension_actions",
        &["hut"],
    );
    add_test_management_panel(
        &mut assets,
        "extensions",
        "Extensions",
        "Extensions",
        "X",
        "extension_panel_surface",
        None,
    );

    assert_eq!(
        build_test_ui_authored_data(&mut world, assets),
        Err(UiAuthoredDataBootstrapError::UiSurfaces(
            ManagementPanelRegistryLoadError::UnknownActionKind {
                asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
                surface_id: "extension_panel_surface".into(),
                widget: "extension_actions".into(),
                action_kind: "extension_actions".into(),
            }
        ))
    );
}

#[test]
fn shared_builder_keeps_placeholder_resources_on_placeholder_icons_without_non_ui_icon_keys() {
    let mut world = World::new();
    let mut assets = load_ui_authored_assets_from_assets()
        .expect("tests should load raw authored UI assets through the shared surface");
    add_test_resource_icon(&mut assets, "apples", "icons/resources/berries.png");

    let authored = build_test_ui_authored_data(&mut world, assets)
        .expect("unused resource icon descriptors should remain a valid authored-data state");
    let resource_catalog = world.resource::<ResourceCatalog>();
    let apples = resource_catalog
        .resolve("apples")
        .expect("tests should resolve apples from the authored resource catalog");
    let icon = authored.resource_icons.resolve(apples, resource_catalog);

    assert_eq!(icon.image_path(), "icons/resources/placeholder.png");
    assert_eq!(icon.placeholder_profile(), Some("resource_placeholder"));
}
