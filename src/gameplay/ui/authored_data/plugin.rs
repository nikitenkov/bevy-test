use bevy::asset::{AssetPlugin, AssetServer};

use bevy::image::ImagePlugin;

use super::super::hud::{ManagementWidgetFamilyRegistry, UiTextBindingRegistry};
use super::assembly::{
    UiAuthoredDataBootstrapError, UiAuthoredDataBuildDeps, UiAuthoredDataResourceState,
    build_ui_authored_data,
};
use super::manifest::{
    UiAuthoredDataAssetHandles, UiAuthoredDataAssetResources, ui_authored_data_manifest,
};
use crate::gameplay::catalog::ensure_gameplay_catalog_plugin;
use crate::gameplay::economy::ResourceCatalog;
use crate::prelude::*;

#[cfg(test)]
use super::manifest::UiAuthoredDataAssets;

#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub enum UiAuthoredDataBootstrapStatus {
    Loading,
    Ready,
    Failed(UiAuthoredDataBootstrapError),
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UiAuthoredDataBootstrapSet;

#[derive(SystemParam)]
struct UiAuthoredDataBootstrapDeps<'w, 's> {
    resource_catalog: Res<'w, ResourceCatalog>,
    management_actions: Res<'w, ManagementActionRegistry>,
    widget_families: Option<Res<'w, ManagementWidgetFamilyRegistry>>,
    text_bindings: Option<Res<'w, UiTextBindingRegistry>>,
    warned_missing_widget_families: Local<'s, bool>,
    warned_missing_text_bindings: Local<'s, bool>,
}

pub struct UiAuthoredDataPlugin;

impl Plugin for UiAuthoredDataPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<AssetPlugin>() {
            app.add_plugins(AssetPlugin::default());
        }
        if !app.world().contains_resource::<Assets<Image>>() {
            app.add_plugins(ImagePlugin::default());
        }
        ui_authored_data_manifest().register_asset_loaders(app);
        ensure_gameplay_catalog_plugin(app);

        let status = initialize_ui_authored_data_bootstrap(app.world_mut());
        app.insert_resource(status);
        app.add_systems(
            Update,
            finalize_ui_authored_data_bootstrap
                .run_if(ui_authored_data_loading)
                .in_set(UiAuthoredDataBootstrapSet),
        );
    }
}

pub fn ensure_ui_authored_data_plugin(app: &mut App) -> UiAuthoredDataBootstrapStatus {
    if !app.is_plugin_added::<UiAuthoredDataPlugin>() {
        app.add_plugins(UiAuthoredDataPlugin);
    }

    app.world()
        .resource::<UiAuthoredDataBootstrapStatus>()
        .clone()
}

pub fn ui_authored_data_ready(status: Option<Res<UiAuthoredDataBootstrapStatus>>) -> bool {
    matches!(
        status.as_deref(),
        Some(UiAuthoredDataBootstrapStatus::Ready)
    )
}

fn ui_authored_data_loading(status: Option<Res<UiAuthoredDataBootstrapStatus>>) -> bool {
    matches!(
        status.as_deref(),
        Some(UiAuthoredDataBootstrapStatus::Loading)
    )
}

fn initialize_ui_authored_data_bootstrap(world: &mut World) -> UiAuthoredDataBootstrapStatus {
    let status = authored_data_installation_status(world);
    match status {
        UiAuthoredDataBootstrapStatus::Ready | UiAuthoredDataBootstrapStatus::Failed(_) => status,
        UiAuthoredDataBootstrapStatus::Loading => {
            let asset_server = world.resource::<AssetServer>().clone();
            let handles = ui_authored_data_manifest().load_handles(&asset_server);
            world.insert_resource(handles);
            UiAuthoredDataBootstrapStatus::Loading
        }
    }
}

fn authored_data_installation_status(world: &World) -> UiAuthoredDataBootstrapStatus {
    match UiAuthoredDataResourceState::read(world).validate() {
        Ok(true) => UiAuthoredDataBootstrapStatus::Ready,
        Ok(false) => UiAuthoredDataBootstrapStatus::Loading,
        Err(error) => UiAuthoredDataBootstrapStatus::Failed(error),
    }
}

fn finish_ui_authored_data_bootstrap(
    commands: &mut Commands,
    status: UiAuthoredDataBootstrapStatus,
) {
    commands.insert_resource(status);
    commands.remove_resource::<UiAuthoredDataAssetHandles>();
}

fn finalize_ui_authored_data_bootstrap(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    handles: Res<UiAuthoredDataAssetHandles>,
    ui_assets: UiAuthoredDataAssetResources<'_>,
    mut deps: UiAuthoredDataBootstrapDeps<'_, '_>,
) {
    let Some(widget_families) = &deps.widget_families else {
        if !*deps.warned_missing_widget_families {
            warn!(
                "ui authored-data bootstrap is waiting for ManagementWidgetFamilyRegistry; install built-in families via UiHudPlugin or ui::hud::install_management_widget_family_registry, or insert a custom registered registry before bootstrap"
            );
            *deps.warned_missing_widget_families = true;
        }
        return;
    };
    let Some(text_bindings) = &deps.text_bindings else {
        if !*deps.warned_missing_text_bindings {
            warn!(
                "ui authored-data bootstrap is waiting for UiTextBindingRegistry; register built-in providers via UiHudPlugin and UiInspectionPlugin, or install a custom registered registry before bootstrap"
            );
            *deps.warned_missing_text_bindings = true;
        }
        return;
    };
    let manifest = ui_authored_data_manifest();
    if let Some(error) = manifest.load_failure(&asset_server, &handles) {
        finish_ui_authored_data_bootstrap(
            &mut commands,
            UiAuthoredDataBootstrapStatus::Failed(error),
        );
        return;
    }

    let Some(assets) = manifest.collect_loaded_assets(&handles, ui_assets.stores()) else {
        return;
    };

    match build_ui_authored_data(
        assets,
        UiAuthoredDataBuildDeps {
            resource_catalog: &deps.resource_catalog,
            management_actions: &deps.management_actions,
            widget_families,
            text_bindings,
        },
    ) {
        Ok(authored_data) => {
            commands.queue(move |world: &mut World| authored_data.insert_resources(world));
            finish_ui_authored_data_bootstrap(&mut commands, UiAuthoredDataBootstrapStatus::Ready);
        }
        Err(error) => finish_ui_authored_data_bootstrap(
            &mut commands,
            UiAuthoredDataBootstrapStatus::Failed(error),
        ),
    }
}

#[cfg(test)]
#[path = "../tests/authored_data/plugin.rs"]
mod tests;
