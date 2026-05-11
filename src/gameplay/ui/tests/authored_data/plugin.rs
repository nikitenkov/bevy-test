use bevy::asset::{AssetApp, AssetPlugin};
use bevy::ecs::system::RunSystemOnce;

use super::super::testing::{
    install_ui_authored_data_test_loading_prerequisites,
    install_ui_authored_data_test_prerequisites, load_ui_authored_assets_from_assets,
    test_ui_authored_data, wait_for_ui_authored_data_ready,
};
use super::*;
use crate::gameplay::crafting::RecipeCatalog;
use crate::gameplay::economy::ResourceCatalog;
use crate::gameplay::ui::ResourceIconRegistry;
use crate::gameplay::ui::UiInputCapture;
use crate::gameplay::ui::authored_data::UiAuthoredDataInstalledResources;
use crate::gameplay::ui::hud::{
    ManagementPanelRegistryLoadError, UiSurfaceCatalog, UiTextBindingRegistry,
};
use crate::gameplay::ui::types::camera::UiCameraTuning;
use crate::gameplay::ui::types::resource_icons::{
    RESOURCE_ICON_REGISTRY_ASSET_PATH, ResourceIconDescriptorAsset, ResourceIconRegistryLoadError,
};
use crate::gameplay::ui::types::theme::UiTheme;
use crate::gameplay::ui::types::{MANAGEMENT_WIDGET_FAMILY_TEXT, ManagementPanelRegistry};

#[test]
fn ui_authored_data_plugin_initializes_catalog_and_reaches_ready_state() {
    let mut app = isolated_authored_data_plugin_app();

    assert_eq!(
        app.world().resource::<UiAuthoredDataBootstrapStatus>(),
        &UiAuthoredDataBootstrapStatus::Loading
    );

    wait_for_ui_authored_data_ready(&mut app);

    assert_eq!(
        app.world().resource::<UiAuthoredDataBootstrapStatus>(),
        &UiAuthoredDataBootstrapStatus::Ready
    );
    assert!(app.world().contains_resource::<ResourceCatalog>());
    assert!(app.world().contains_resource::<RecipeCatalog>());
    assert!(app.world().contains_resource::<ManagementActionRegistry>());
    assert!(app.world().contains_resource::<ResourceIconRegistry>());
    assert!(app.world().contains_resource::<UiTheme>());
    assert!(app.world().contains_resource::<UiCameraTuning>());
    assert!(app.world().contains_resource::<UiTextBindingRegistry>());
    assert!(app.world().contains_resource::<ManagementPanelRegistry>());
    assert!(app.world().contains_resource::<UiSurfaceCatalog>());
    assert!(
        !app.world()
            .contains_resource::<UiAuthoredDataAssetHandles>()
    );
}

#[test]
fn authored_data_plugin_reports_bootstrap_failure_without_panicking() {
    let mut app = App::new();
    app.insert_resource(test_ui_authored_data().theme);

    app.add_plugins(crate::gameplay::ui::UiPlugin);

    assert_eq!(
        app.world().resource::<UiAuthoredDataBootstrapStatus>(),
        &UiAuthoredDataBootstrapStatus::Failed(
            UiAuthoredDataBootstrapError::InvalidInstalledState {
                installed: UiAuthoredDataInstalledResources::UI_THEME,
            }
        )
    );
    assert!(!app.world().contains_resource::<UiInputCapture>());
}

#[test]
fn ui_authored_data_plugin_reports_loading_before_assets_finish() {
    let app = isolated_authored_data_plugin_app();

    assert_eq!(
        app.world().resource::<UiAuthoredDataBootstrapStatus>(),
        &UiAuthoredDataBootstrapStatus::Loading
    );
}

#[test]
fn finalize_bootstrap_cleans_up_handles_after_builder_failure() {
    let mut app = bootstrap_finalizer_test_app();
    let mut assets =
        load_ui_authored_assets_from_assets().expect("tests should load authored UI assets");
    let broken_icon_id = "broken_icon".to_string();
    assets
        .resource_icons
        .icons
        .push(ResourceIconDescriptorAsset {
            id: broken_icon_id.clone(),
            image_path: "icons/resources/missing.png".into(),
        });
    let handles = insert_authored_asset_handles(&mut app, assets);
    app.insert_resource(UiAuthoredDataBootstrapStatus::Loading);
    app.insert_resource(handles);

    app.world_mut()
        .run_system_once(finalize_ui_authored_data_bootstrap)
        .expect("finalizer should run");
    app.world_mut().flush();

    assert_eq!(
        app.world().resource::<UiAuthoredDataBootstrapStatus>(),
        &UiAuthoredDataBootstrapStatus::Failed(UiAuthoredDataBootstrapError::ResourceIcons(
            ResourceIconRegistryLoadError::Validation {
                path: RESOURCE_ICON_REGISTRY_ASSET_PATH.into(),
                message: format!(
                    "icon `{broken_icon_id}` image_path `icons/resources/missing.png` does not exist under assets/"
                )
                .into(),
            }
        ))
    );
    assert!(
        !app.world()
            .contains_resource::<UiAuthoredDataAssetHandles>()
    );
    assert!(!app.world().contains_resource::<ResourceIconRegistry>());
    assert!(!app.world().contains_resource::<UiTheme>());
    assert!(!app.world().contains_resource::<UiCameraTuning>());
    assert!(!app.world().contains_resource::<ManagementPanelRegistry>());
    assert!(!app.world().contains_resource::<UiSurfaceCatalog>());
}

#[test]
fn finalize_bootstrap_waits_for_runtime_registries() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(AssetPlugin::default());
    ui_authored_data_manifest().register_asset_loaders(&mut app);
    install_ui_authored_data_test_loading_prerequisites(app.world_mut()).expect(
        "tests should install authored-data loading prerequisites before running the bootstrap finalizer",
    );

    let handles = insert_authored_asset_handles(
        &mut app,
        load_ui_authored_assets_from_assets().expect("tests should load authored UI assets"),
    );
    app.insert_resource(UiAuthoredDataBootstrapStatus::Loading);
    app.insert_resource(handles);

    app.world_mut()
        .run_system_once(finalize_ui_authored_data_bootstrap)
        .expect("finalizer should keep waiting when the runtime registry is absent");
    app.world_mut().flush();

    assert_eq!(
        app.world().resource::<UiAuthoredDataBootstrapStatus>(),
        &UiAuthoredDataBootstrapStatus::Loading
    );
    assert!(
        app.world()
            .contains_resource::<UiAuthoredDataAssetHandles>()
    );
    assert!(!app.world().contains_resource::<ManagementPanelRegistry>());
    assert!(!app.world().contains_resource::<UiSurfaceCatalog>());

    register_builtin_widget_families(app.world_mut());
    app.world_mut()
        .run_system_once(finalize_ui_authored_data_bootstrap)
        .expect("finalizer should keep waiting until the text binding registry is installed");
    app.world_mut().flush();

    assert_eq!(
        app.world().resource::<UiAuthoredDataBootstrapStatus>(),
        &UiAuthoredDataBootstrapStatus::Loading
    );
    assert!(
        app.world()
            .contains_resource::<UiAuthoredDataAssetHandles>()
    );
    assert!(!app.world().contains_resource::<ManagementPanelRegistry>());
    assert!(!app.world().contains_resource::<UiSurfaceCatalog>());

    crate::gameplay::ui::hud::register_hud_text_binding_providers(app.world_mut());
    crate::gameplay::ui::inspection::register_inspection_text_binding_provider(app.world_mut());
    app.world_mut()
        .run_system_once(finalize_ui_authored_data_bootstrap)
        .expect("finalizer should resume once the runtime registries are installed");
    app.world_mut().flush();

    assert_eq!(
        app.world().resource::<UiAuthoredDataBootstrapStatus>(),
        &UiAuthoredDataBootstrapStatus::Ready
    );
    assert!(
        !app.world()
            .contains_resource::<UiAuthoredDataAssetHandles>()
    );
    assert!(app.world().contains_resource::<ManagementPanelRegistry>());
    assert!(app.world().contains_resource::<UiSurfaceCatalog>());
}

#[test]
fn finalize_bootstrap_waits_for_text_binding_registry() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(AssetPlugin::default());
    ui_authored_data_manifest().register_asset_loaders(&mut app);
    install_ui_authored_data_test_loading_prerequisites(app.world_mut()).expect(
        "tests should install authored-data loading prerequisites before running the bootstrap finalizer",
    );
    register_builtin_widget_families(app.world_mut());

    let handles = insert_authored_asset_handles(
        &mut app,
        load_ui_authored_assets_from_assets().expect("tests should load authored UI assets"),
    );
    app.insert_resource(UiAuthoredDataBootstrapStatus::Loading);
    app.insert_resource(handles);

    app.world_mut()
        .run_system_once(finalize_ui_authored_data_bootstrap)
        .expect("finalizer should keep waiting when the text binding registry is absent");
    app.world_mut().flush();

    assert_eq!(
        app.world().resource::<UiAuthoredDataBootstrapStatus>(),
        &UiAuthoredDataBootstrapStatus::Loading
    );
    assert!(
        app.world()
            .contains_resource::<UiAuthoredDataAssetHandles>()
    );
    assert!(!app.world().contains_resource::<ManagementPanelRegistry>());
    assert!(!app.world().contains_resource::<UiSurfaceCatalog>());
}

#[test]
fn finalize_bootstrap_fails_when_required_text_bindings_are_not_registered() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(AssetPlugin::default());
    ui_authored_data_manifest().register_asset_loaders(&mut app);
    install_ui_authored_data_test_loading_prerequisites(app.world_mut()).expect(
        "tests should install authored-data loading prerequisites before running the bootstrap finalizer",
    );
    register_builtin_widget_families(app.world_mut());
    app.insert_resource(UiTextBindingRegistry::default());

    let handles = insert_authored_asset_handles(
        &mut app,
        load_ui_authored_assets_from_assets().expect("tests should load authored UI assets"),
    );
    app.insert_resource(UiAuthoredDataBootstrapStatus::Loading);
    app.insert_resource(handles);

    app.world_mut()
        .run_system_once(finalize_ui_authored_data_bootstrap)
        .expect(
            "finalizer should fail fast when a text binding registry exists but required providers are missing",
        );
    app.world_mut().flush();

    assert_eq!(
        app.world().resource::<UiAuthoredDataBootstrapStatus>(),
        &UiAuthoredDataBootstrapStatus::Failed(UiAuthoredDataBootstrapError::UiSurfaces(
            ManagementPanelRegistryLoadError::InvalidWidgetConfig {
                asset_path: crate::gameplay::ui::hud::HUD_CHROME_ASSET_PATH.into(),
                surface_id: "summary_panel".into(),
                family: "text".into(),
                widget: "summary_text".into(),
                message: "unknown text binding `summary`".into(),
            }
        ))
    );
    assert!(
        !app.world()
            .contains_resource::<UiAuthoredDataAssetHandles>()
    );
    assert!(!app.world().contains_resource::<ManagementPanelRegistry>());
    assert!(!app.world().contains_resource::<UiSurfaceCatalog>());
}

#[test]
fn finalize_bootstrap_fails_when_required_widget_families_are_not_registered() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(AssetPlugin::default());
    ui_authored_data_manifest().register_asset_loaders(&mut app);
    install_ui_authored_data_test_loading_prerequisites(app.world_mut()).expect(
        "tests should install authored-data loading prerequisites before running the bootstrap finalizer",
    );
    app.insert_resource(ManagementWidgetFamilyRegistry::default());
    crate::gameplay::ui::hud::register_hud_text_binding_providers(app.world_mut());
    crate::gameplay::ui::inspection::register_inspection_text_binding_provider(app.world_mut());

    let handles = insert_authored_asset_handles(
        &mut app,
        load_ui_authored_assets_from_assets().expect("tests should load authored UI assets"),
    );
    app.insert_resource(UiAuthoredDataBootstrapStatus::Loading);
    app.insert_resource(handles);

    app.world_mut()
        .run_system_once(finalize_ui_authored_data_bootstrap)
        .expect(
            "finalizer should fail fast when a registry exists but required families are missing",
        );
    app.world_mut().flush();

    assert_eq!(
        app.world().resource::<UiAuthoredDataBootstrapStatus>(),
        &UiAuthoredDataBootstrapStatus::Failed(UiAuthoredDataBootstrapError::UiSurfaces(
            ManagementPanelRegistryLoadError::UnknownWidgetFamily {
                asset_path: crate::gameplay::ui::hud::HUD_CHROME_ASSET_PATH.into(),
                surface_id: "summary_panel".into(),
                family: MANAGEMENT_WIDGET_FAMILY_TEXT.into(),
            }
        ))
    );
    assert!(
        !app.world()
            .contains_resource::<UiAuthoredDataAssetHandles>()
    );
    assert!(!app.world().contains_resource::<ManagementPanelRegistry>());
    assert!(!app.world().contains_resource::<UiSurfaceCatalog>());
}

#[test]
fn finalize_bootstrap_resumes_once_the_runtime_registry_is_installed() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(AssetPlugin::default());
    ui_authored_data_manifest().register_asset_loaders(&mut app);
    install_ui_authored_data_test_loading_prerequisites(app.world_mut()).expect(
        "tests should install authored-data loading prerequisites before running the bootstrap finalizer",
    );

    let handles = insert_authored_asset_handles(
        &mut app,
        load_ui_authored_assets_from_assets().expect("tests should load authored UI assets"),
    );
    app.insert_resource(UiAuthoredDataBootstrapStatus::Loading);
    app.insert_resource(handles);

    register_builtin_widget_families(app.world_mut());
    crate::gameplay::ui::hud::register_hud_text_binding_providers(app.world_mut());
    crate::gameplay::ui::inspection::register_inspection_text_binding_provider(app.world_mut());
    app.world_mut()
        .run_system_once(finalize_ui_authored_data_bootstrap)
        .expect("finalizer should resume once the runtime registries are installed");
    app.world_mut().flush();

    assert_eq!(
        app.world().resource::<UiAuthoredDataBootstrapStatus>(),
        &UiAuthoredDataBootstrapStatus::Ready
    );
    assert!(
        !app.world()
            .contains_resource::<UiAuthoredDataAssetHandles>()
    );
    assert!(app.world().contains_resource::<ManagementPanelRegistry>());
    assert!(app.world().contains_resource::<UiSurfaceCatalog>());
}

#[test]
fn ui_authored_data_plugin_preserves_existing_image_assets() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(AssetPlugin::default())
        .init_asset::<Image>();

    let image = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(Image::default());

    install_ui_authored_data_test_prerequisites(app.world_mut())
        .expect("tests should install UI authored-data prerequisites before adding the plugin");
    app.add_plugins(UiAuthoredDataPlugin);

    assert!(
        app.world()
            .resource::<Assets<Image>>()
            .get(&image)
            .is_some(),
        "adding UiAuthoredDataPlugin should not replace existing image asset storage"
    );
}

fn isolated_authored_data_plugin_app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    // UiHudPlugin and UiInspectionPlugin own runtime registry registration in production;
    // isolated authored-data tests install the same runtime surface through the shared
    // authored-data bootstrap helper before adding UiAuthoredDataPlugin.
    install_ui_authored_data_test_prerequisites(app.world_mut())
        .expect("tests should install UI authored-data prerequisites before adding the plugin");
    app.add_plugins(UiAuthoredDataPlugin);
    app
}

fn bootstrap_finalizer_test_app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(AssetPlugin::default());
    ui_authored_data_manifest().register_asset_loaders(&mut app);
    install_ui_authored_data_test_prerequisites(app.world_mut()).expect(
        "tests should install UI authored-data prerequisites before running the bootstrap finalizer",
    );
    app
}

fn register_builtin_widget_families(world: &mut World) {
    crate::gameplay::ui::hud::install_management_widget_family_registry(world);
    crate::gameplay::ui::hud::register_layout_widget_families(world);
    crate::gameplay::ui::hud::register_control_widget_families(world);
    crate::gameplay::ui::hud::register_sync_widget_families(world);
}

fn insert_authored_asset_handles(
    app: &mut App,
    assets: UiAuthoredDataAssets,
) -> UiAuthoredDataAssetHandles {
    ui_authored_data_manifest().insert_loaded_assets(app.world_mut(), assets)
}
