mod assembly;
mod io;
mod manifest;
mod plugin;
pub mod testing;

#[cfg(test)]
pub use assembly::UiAuthoredDataBootstrapError;
#[cfg(test)]
pub use assembly::UiAuthoredDataInstalledResources;
pub use io::UiAssetReadParseError;
#[cfg(test)]
pub use plugin::UiAuthoredDataPlugin;
pub use plugin::{
    UiAuthoredDataBootstrapSet, UiAuthoredDataBootstrapStatus, ensure_ui_authored_data_plugin,
    ui_authored_data_ready,
};

pub use testing::install_ui_authored_data;
#[cfg(test)]
pub use testing::{load_ui_authored_assets_from_assets, test_ui_authored_data};
