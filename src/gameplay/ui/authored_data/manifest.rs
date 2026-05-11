use std::marker::PhantomData;

use serde::Deserialize;

use super::super::hud::{
    HUD_CHROME_ASSET_PATH, HudChromeRegistryAsset, MANAGEMENT_PANEL_ASSET_PATH,
    ManagementPanelRegistryAsset, ManagementPanelRegistryLoadError,
};
use super::super::types::camera::{
    UI_CAMERA_TUNING_ASSET_PATH, UiCameraTuningAsset, UiCameraTuningLoadError,
};
use super::super::types::resource_icons::{
    RESOURCE_ICON_REGISTRY_ASSET_PATH, ResourceIconRegistryAsset, ResourceIconRegistryLoadError,
};
use super::super::types::theme::{UI_THEME_ASSET_PATH, UiThemeAsset, UiThemeLoadError};
use super::assembly::UiAuthoredDataBootstrapError;
use super::io::load_ui_ron_from_assets;
use super::io::{RonAssetLoader, UiAssetReadParseError, asset_load_error};
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub struct UiAuthoredDataAssets {
    pub resource_icons: ResourceIconRegistryAsset,
    pub theme: UiThemeAsset,
    pub camera_tuning: UiCameraTuningAsset,
    pub management_panels: ManagementPanelRegistryAsset,
    pub hud_chrome: HudChromeRegistryAsset,
}

#[derive(Resource, Debug, Clone)]
pub struct UiAuthoredDataAssetHandles {
    pub resource_icons: Handle<ResourceIconRegistryAsset>,
    pub theme: Handle<UiThemeAsset>,
    pub camera_tuning: Handle<UiCameraTuningAsset>,
    pub management_panels: Handle<ManagementPanelRegistryAsset>,
    pub hud_chrome: Handle<HudChromeRegistryAsset>,
}

pub struct UiAuthoredDataAssetStores<'a> {
    pub resource_icons: &'a Assets<ResourceIconRegistryAsset>,
    pub theme: &'a Assets<UiThemeAsset>,
    pub camera_tuning: &'a Assets<UiCameraTuningAsset>,
    pub management_panels: &'a Assets<ManagementPanelRegistryAsset>,
    pub hud_chrome: &'a Assets<HudChromeRegistryAsset>,
}

#[derive(SystemParam)]
pub struct UiAuthoredDataAssetResources<'w> {
    pub resource_icons: Res<'w, Assets<ResourceIconRegistryAsset>>,
    pub theme: Res<'w, Assets<UiThemeAsset>>,
    pub camera_tuning: Res<'w, Assets<UiCameraTuningAsset>>,
    pub management_panels: Res<'w, Assets<ManagementPanelRegistryAsset>>,
    pub hud_chrome: Res<'w, Assets<HudChromeRegistryAsset>>,
}

impl<'w> UiAuthoredDataAssetResources<'w> {
    pub fn stores(&self) -> UiAuthoredDataAssetStores<'_> {
        UiAuthoredDataAssetStores {
            resource_icons: &self.resource_icons,
            theme: &self.theme,
            camera_tuning: &self.camera_tuning,
            management_panels: &self.management_panels,
            hud_chrome: &self.hud_chrome,
        }
    }
}

#[derive(Clone)]
struct UiAuthoredAssetSpec<A> {
    path: &'static str,
    extensions: &'static [&'static str],
    map_error: fn(UiAssetReadParseError) -> UiAuthoredDataBootstrapError,
    _marker: PhantomData<fn() -> A>,
}

impl<A> UiAuthoredAssetSpec<A>
where
    A: Asset + Clone + for<'de> Deserialize<'de>,
{
    const fn new(
        path: &'static str,
        extensions: &'static [&'static str],
        map_error: fn(UiAssetReadParseError) -> UiAuthoredDataBootstrapError,
    ) -> Self {
        Self {
            path,
            extensions,
            map_error,
            _marker: PhantomData,
        }
    }

    fn register_asset_loader(&self, app: &mut App) {
        app.init_asset::<A>()
            .register_asset_loader(RonAssetLoader::<A>::new(self.extensions));
    }

    fn load_handle(&self, asset_server: &AssetServer) -> Handle<A> {
        asset_server.load(self.path)
    }

    fn load_failure(
        &self,
        asset_server: &AssetServer,
        handle: &Handle<A>,
    ) -> Option<UiAuthoredDataBootstrapError> {
        asset_load_error(asset_server, handle).map(self.map_error)
    }

    fn loaded_asset(&self, assets: &Assets<A>, handle: &Handle<A>) -> Option<A> {
        assets.get(handle).cloned()
    }

    fn load_from_disk(&self) -> Result<A, UiAuthoredDataBootstrapError> {
        load_ui_ron_from_assets(self.path).map_err(self.map_error)
    }
}

#[derive(Clone)]
pub struct UiAuthoredDataManifest {
    resource_icons: UiAuthoredAssetSpec<ResourceIconRegistryAsset>,
    theme: UiAuthoredAssetSpec<UiThemeAsset>,
    camera_tuning: UiAuthoredAssetSpec<UiCameraTuningAsset>,
    management_panels: UiAuthoredAssetSpec<ManagementPanelRegistryAsset>,
    hud_chrome: UiAuthoredAssetSpec<HudChromeRegistryAsset>,
}

pub fn ui_authored_data_manifest() -> UiAuthoredDataManifest {
    UiAuthoredDataManifest {
        resource_icons: UiAuthoredAssetSpec::new(
            RESOURCE_ICON_REGISTRY_ASSET_PATH,
            &["resource_icons.ron"],
            |error| {
                UiAuthoredDataBootstrapError::ResourceIcons(
                    ResourceIconRegistryLoadError::ReadParse(error),
                )
            },
        ),
        theme: UiAuthoredAssetSpec::new(UI_THEME_ASSET_PATH, &["theme.ron"], |error| {
            UiAuthoredDataBootstrapError::Theme(UiThemeLoadError::ReadParse(error))
        }),
        camera_tuning: UiAuthoredAssetSpec::new(
            UI_CAMERA_TUNING_ASSET_PATH,
            &["camera.ron"],
            |error| {
                UiAuthoredDataBootstrapError::CameraTuning(UiCameraTuningLoadError::ReadParse(
                    error,
                ))
            },
        ),
        management_panels: UiAuthoredAssetSpec::new(
            MANAGEMENT_PANEL_ASSET_PATH,
            &["management_panels.ron"],
            |error| {
                UiAuthoredDataBootstrapError::ManagementPanels(
                    ManagementPanelRegistryLoadError::ReadParse(error),
                )
            },
        ),
        hud_chrome: UiAuthoredAssetSpec::new(HUD_CHROME_ASSET_PATH, &["hud_shell.ron"], |error| {
            UiAuthoredDataBootstrapError::UiSurfaces(ManagementPanelRegistryLoadError::ReadParse(
                error,
            ))
        }),
    }
}

impl UiAuthoredDataManifest {
    pub fn register_asset_loaders(&self, app: &mut App) {
        self.resource_icons.register_asset_loader(app);
        self.theme.register_asset_loader(app);
        self.camera_tuning.register_asset_loader(app);
        self.management_panels.register_asset_loader(app);
        self.hud_chrome.register_asset_loader(app);
    }

    pub fn load_handles(&self, asset_server: &AssetServer) -> UiAuthoredDataAssetHandles {
        UiAuthoredDataAssetHandles {
            resource_icons: self.resource_icons.load_handle(asset_server),
            theme: self.theme.load_handle(asset_server),
            camera_tuning: self.camera_tuning.load_handle(asset_server),
            management_panels: self.management_panels.load_handle(asset_server),
            hud_chrome: self.hud_chrome.load_handle(asset_server),
        }
    }

    pub fn load_failure(
        &self,
        asset_server: &AssetServer,
        handles: &UiAuthoredDataAssetHandles,
    ) -> Option<UiAuthoredDataBootstrapError> {
        self.resource_icons
            .load_failure(asset_server, &handles.resource_icons)
            .or_else(|| self.theme.load_failure(asset_server, &handles.theme))
            .or_else(|| {
                self.camera_tuning
                    .load_failure(asset_server, &handles.camera_tuning)
            })
            .or_else(|| {
                self.management_panels
                    .load_failure(asset_server, &handles.management_panels)
            })
            .or_else(|| {
                self.hud_chrome
                    .load_failure(asset_server, &handles.hud_chrome)
            })
    }

    pub fn collect_loaded_assets(
        &self,
        handles: &UiAuthoredDataAssetHandles,
        stores: UiAuthoredDataAssetStores<'_>,
    ) -> Option<UiAuthoredDataAssets> {
        Some(UiAuthoredDataAssets {
            resource_icons: self
                .resource_icons
                .loaded_asset(stores.resource_icons, &handles.resource_icons)?,
            theme: self.theme.loaded_asset(stores.theme, &handles.theme)?,
            camera_tuning: self
                .camera_tuning
                .loaded_asset(stores.camera_tuning, &handles.camera_tuning)?,
            management_panels: self
                .management_panels
                .loaded_asset(stores.management_panels, &handles.management_panels)?,
            hud_chrome: self
                .hud_chrome
                .loaded_asset(stores.hud_chrome, &handles.hud_chrome)?,
        })
    }

    pub fn load_assets_from_disk(
        &self,
    ) -> Result<UiAuthoredDataAssets, UiAuthoredDataBootstrapError> {
        Ok(UiAuthoredDataAssets {
            resource_icons: self.resource_icons.load_from_disk()?,
            theme: self.theme.load_from_disk()?,
            camera_tuning: self.camera_tuning.load_from_disk()?,
            management_panels: self.management_panels.load_from_disk()?,
            hud_chrome: self.hud_chrome.load_from_disk()?,
        })
    }

    #[cfg(test)]
    pub fn insert_loaded_assets(
        &self,
        world: &mut World,
        assets: UiAuthoredDataAssets,
    ) -> UiAuthoredDataAssetHandles {
        UiAuthoredDataAssetHandles {
            resource_icons: world
                .resource_mut::<Assets<ResourceIconRegistryAsset>>()
                .add(assets.resource_icons),
            theme: world
                .resource_mut::<Assets<UiThemeAsset>>()
                .add(assets.theme),
            camera_tuning: world
                .resource_mut::<Assets<UiCameraTuningAsset>>()
                .add(assets.camera_tuning),
            management_panels: world
                .resource_mut::<Assets<ManagementPanelRegistryAsset>>()
                .add(assets.management_panels),
            hud_chrome: world
                .resource_mut::<Assets<HudChromeRegistryAsset>>()
                .add(assets.hud_chrome),
        }
    }
}
