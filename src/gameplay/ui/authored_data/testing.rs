use super::super::hud::ManagementWidgetFamilyRegistry;
use super::assembly::{
    UiAuthoredData, UiAuthoredDataBootstrapError, UiAuthoredDataBuildDeps,
    UiAuthoredDataResourceState, build_ui_authored_data,
};
use super::manifest::{UiAuthoredDataAssets, ui_authored_data_manifest};
#[cfg(test)]
use super::plugin::UiAuthoredDataBootstrapStatus;
use crate::gameplay::catalog::install_gameplay_catalogs;
use crate::gameplay::economy::ResourceCatalog;
#[cfg(test)]
use crate::gameplay::ui::types::resource_icons::ResourceIconDescriptorAsset;
use crate::prelude::*;

#[cfg(test)]
pub const MAX_UI_AUTHORED_DATA_BOOTSTRAP_UPDATES: usize = 4096;

fn install_ui_authored_data_loading_prerequisites(
    world: &mut World,
) -> Result<(), UiAuthoredDataBootstrapError> {
    install_gameplay_catalogs(world).map_err(UiAuthoredDataBootstrapError::GameplayCatalogs)?;
    Ok(())
}

fn install_ui_authored_data_runtime_prerequisites(
    world: &mut World,
) -> Result<(), UiAuthoredDataBootstrapError> {
    install_ui_authored_data_loading_prerequisites(world)?;
    crate::gameplay::ui::hud::install_management_widget_family_registry(world);
    crate::gameplay::ui::hud::register_layout_widget_families(world);
    crate::gameplay::ui::hud::register_control_widget_families(world);
    crate::gameplay::ui::hud::register_sync_widget_families(world);
    if !world.contains_resource::<crate::gameplay::ui::hud::UiTextBindingRegistry>() {
        crate::gameplay::ui::hud::register_hud_text_binding_providers(world);
        crate::gameplay::ui::inspection::register_inspection_text_binding_provider(world);
    }
    Ok(())
}

pub fn load_ui_authored_assets_from_assets()
-> Result<UiAuthoredDataAssets, UiAuthoredDataBootstrapError> {
    ui_authored_data_manifest().load_assets_from_disk()
}

pub fn load_ui_authored_data_from_assets(
    resource_catalog: &ResourceCatalog,
    management_actions: &ManagementActionRegistry,
    widget_families: &ManagementWidgetFamilyRegistry,
    text_bindings: &crate::gameplay::ui::hud::UiTextBindingRegistry,
) -> Result<UiAuthoredData, UiAuthoredDataBootstrapError> {
    build_ui_authored_data(
        load_ui_authored_assets_from_assets()?,
        UiAuthoredDataBuildDeps {
            resource_catalog,
            management_actions,
            widget_families,
            text_bindings,
        },
    )
}

pub fn install_ui_authored_data(world: &mut World) -> Result<(), UiAuthoredDataBootstrapError> {
    install_ui_authored_data_runtime_prerequisites(world)?;

    if !UiAuthoredDataResourceState::read(world).validate()? {
        let authored_data = {
            let management_actions = world.resource::<ManagementActionRegistry>();
            let resource_catalog = world.resource::<ResourceCatalog>();
            let widget_families = world.resource::<ManagementWidgetFamilyRegistry>();
            let text_bindings = world.resource::<crate::gameplay::ui::hud::UiTextBindingRegistry>();
            load_ui_authored_data_from_assets(
                resource_catalog,
                management_actions,
                widget_families,
                text_bindings,
            )?
        };
        authored_data.insert_resources(world);
    }

    Ok(())
}

#[cfg(test)]
pub fn install_ui_authored_data_test_loading_prerequisites(
    world: &mut World,
) -> Result<(), UiAuthoredDataBootstrapError> {
    install_ui_authored_data_loading_prerequisites(world)
}

#[cfg(test)]
pub fn install_ui_authored_data_test_prerequisites(
    world: &mut World,
) -> Result<(), UiAuthoredDataBootstrapError> {
    install_ui_authored_data_runtime_prerequisites(world)
}

#[cfg(test)]
pub fn build_test_ui_authored_data(
    world: &mut World,
    assets: UiAuthoredDataAssets,
) -> Result<UiAuthoredData, UiAuthoredDataBootstrapError> {
    install_ui_authored_data_test_prerequisites(world)?;
    let management_actions = world.resource::<ManagementActionRegistry>();
    let resource_catalog = world.resource::<ResourceCatalog>();
    let widget_families = world.resource::<ManagementWidgetFamilyRegistry>();
    let text_bindings = world.resource::<crate::gameplay::ui::hud::UiTextBindingRegistry>();
    build_ui_authored_data(
        assets,
        UiAuthoredDataBuildDeps {
            resource_catalog,
            management_actions,
            widget_families,
            text_bindings,
        },
    )
}

#[cfg(test)]
pub fn load_test_ui_authored_data_from_assets(
    world: &mut World,
) -> Result<UiAuthoredData, UiAuthoredDataBootstrapError> {
    build_test_ui_authored_data(world, load_ui_authored_assets_from_assets()?)
}

#[cfg(test)]
pub fn wait_for_ui_authored_data_ready(app: &mut App) {
    for _ in 0..MAX_UI_AUTHORED_DATA_BOOTSTRAP_UPDATES {
        match app.world().resource::<UiAuthoredDataBootstrapStatus>() {
            UiAuthoredDataBootstrapStatus::Ready => return,
            UiAuthoredDataBootstrapStatus::Loading => app.update(),
            UiAuthoredDataBootstrapStatus::Failed(error) => {
                panic!("ui authored data bootstrap unexpectedly failed: {error}");
            }
        }
    }

    panic!("ui authored data bootstrap did not leave the loading state");
}

#[cfg(test)]
pub fn test_ui_authored_data() -> UiAuthoredData {
    let mut world = World::new();
    load_test_ui_authored_data_from_assets(&mut world)
        .expect("tests should load UI authored data from assets through the shared bootstrap")
}

#[cfg(test)]
pub fn add_test_management_text_surface(
    assets: &mut UiAuthoredDataAssets,
    surface_id: &str,
    widget_id: &str,
    binding: &str,
    default_text: &str,
) {
    let mut surface = assets
        .management_panels
        .surfaces
        .first()
        .cloned()
        .expect("tests should have an authored management surface to clone");
    surface.surface_id = surface_id.to_string();
    surface.overlay_height = Some(240.0);
    surface.widgets = vec![
        ron::from_str(&format!(
            r#"
        (
            widget_id: "{widget_id}",
            family_id: "text",
            payload: (
                binding: "{binding}",
                default_text: Some("{default_text}"),
                font_size: 13.0,
                tone: accent,
            ),
        )
        "#
        ))
        .expect("tests should build a supported management text widget fixture"),
    ];
    assets.management_panels.surfaces.push(surface);
}

#[cfg(test)]
pub fn add_test_management_action_catalog_surface(
    assets: &mut UiAuthoredDataAssets,
    surface_id: &str,
    widget_id: &str,
    action_kind_id: &str,
    action_targets: &[&str],
) {
    let mut surface = assets
        .management_panels
        .surfaces
        .first()
        .cloned()
        .expect("tests should have an authored management surface to clone");
    let actions = action_targets
        .iter()
        .map(|target| format!(r#""{target}""#))
        .collect::<Vec<_>>()
        .join(", ");
    surface.surface_id = surface_id.to_string();
    surface.overlay_height = Some(240.0);
    surface.widgets = vec![
        ron::from_str(&format!(
            r#"
        (
            widget_id: "{widget_id}",
            family_id: "action_catalog",
            payload: (
                action_kind_id: "{action_kind_id}",
                actions: [{actions}],
            ),
        )
        "#
        ))
        .expect("tests should build a supported action catalog widget fixture"),
    ];
    assets.management_panels.surfaces.push(surface);
}

#[cfg(test)]
pub fn add_test_management_panel(
    assets: &mut UiAuthoredDataAssets,
    panel_id: &str,
    title: &str,
    launcher_label: &str,
    hotkey: &str,
    surface_id: &str,
    title_binding: Option<&str>,
) {
    let mut panel = assets
        .management_panels
        .panels
        .first()
        .cloned()
        .expect("tests should have an authored management panel to clone");
    panel.id = panel_id.to_string();
    panel.title = title.to_string();
    panel.launcher_label = launcher_label.to_string();
    panel.hotkey = hotkey.to_string();
    panel.surface_id = surface_id.to_string();
    panel.header.title_binding = title_binding.map(str::to_string);
    assets.management_panels.panels.push(panel);
}

#[cfg(test)]
pub fn add_test_resource_icon(assets: &mut UiAuthoredDataAssets, icon_id: &str, image_path: &str) {
    let mut icon = assets
        .resource_icons
        .icons
        .first()
        .cloned()
        .unwrap_or_else(|| ResourceIconDescriptorAsset {
            id: "placeholder_icon".to_string(),
            image_path: "icons/resources/placeholder.png".to_string(),
        });
    icon.id = icon_id.to_string();
    icon.image_path = image_path.to_string();
    assets.resource_icons.icons.push(icon);
}

#[cfg(test)]
#[path = "../tests/authored_data/testing.rs"]
mod tests;
