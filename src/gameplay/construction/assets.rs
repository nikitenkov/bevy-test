use std::path::{Path, PathBuf};

use bevy::asset::AssetPlugin;
use bevy::asset::io::file::FileAssetReader;
use serde::de::DeserializeOwned;

pub fn authored_asset_path(path: &str) -> PathBuf {
    FileAssetReader::get_base_path()
        .join(Path::new(&AssetPlugin::default().file_path))
        .join(path)
}

pub fn parse_authored_asset_bytes<T: DeserializeOwned>(
    bytes: &[u8],
) -> Result<T, ron::error::SpannedError> {
    ron::de::from_bytes(bytes)
}
