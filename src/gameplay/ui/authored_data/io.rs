use std::marker::PhantomData;

use bevy::asset::io::Reader;
use bevy::asset::{Asset, AssetLoadError, AssetLoader, AssetServer, LoadContext, LoadState};
use ron::de::from_str;
use serde::Deserialize;

use super::super::prelude::*;

/// Shared read/parse error returned by the generic UI RON loader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiAssetReadParseError {
    Read { path: Box<str>, message: Box<str> },
    Parse { path: Box<str>, message: Box<str> },
}

impl fmt::Display for UiAssetReadParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { path, message } => {
                write!(f, "failed to read RON asset at {path}: {message}")
            }
            Self::Parse { path, message } => {
                write!(f, "failed to parse RON asset at {path}: {message}")
            }
        }
    }
}

impl std::error::Error for UiAssetReadParseError {}

/// A generic asset loader for RON-backed assets.
#[derive(TypePath)]
pub struct RonAssetLoader<T> {
    extensions: &'static [&'static str],
    _marker: PhantomData<T>,
}

impl<T> RonAssetLoader<T> {
    pub const fn new(extensions: &'static [&'static str]) -> Self {
        Self {
            extensions,
            _marker: PhantomData,
        }
    }
}

impl<T> AssetLoader for RonAssetLoader<T>
where
    T: Asset + for<'de> Deserialize<'de>,
{
    type Asset = T;
    type Settings = ();
    type Error = UiAssetReadParseError;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &Self::Settings,
        load_context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let mut bytes = Vec::new();
        reader
            .read_to_end(&mut bytes)
            .await
            .map_err(|error| UiAssetReadParseError::Read {
                path: load_context.path().to_string().into_boxed_str(),
                message: error.to_string().into_boxed_str(),
            })?;
        ron::de::from_bytes(&bytes).map_err(|error| UiAssetReadParseError::Parse {
            path: load_context.path().to_string().into_boxed_str(),
            message: error.to_string().into_boxed_str(),
        })
    }

    fn extensions(&self) -> &[&str] {
        self.extensions
    }
}

/// Resolves `path` relative to `assets/`, reads the file, and parses it as RON.
/// Callers map `UiAssetReadParseError` into their resource-specific error type.
pub fn load_ui_ron_from_assets<T: for<'de> Deserialize<'de>>(
    path: &str,
) -> Result<T, UiAssetReadParseError> {
    let resolved = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join(path);
    let content =
        std::fs::read_to_string(&resolved).map_err(|error| UiAssetReadParseError::Read {
            path: resolved.display().to_string().into_boxed_str(),
            message: error.to_string().into_boxed_str(),
        })?;
    from_str(&content).map_err(|error| UiAssetReadParseError::Parse {
        path: resolved.display().to_string().into_boxed_str(),
        message: error.to_string().into_boxed_str(),
    })
}

pub fn asset_load_error(
    asset_server: &AssetServer,
    handle: &Handle<impl Asset>,
) -> Option<UiAssetReadParseError> {
    let load_state = asset_server.get_load_state(handle)?;
    let LoadState::Failed(error) = load_state else {
        return None;
    };

    Some(match error.as_ref() {
        AssetLoadError::AssetLoaderError(loader_error) => loader_error
            .error()
            .downcast_ref::<UiAssetReadParseError>()
            .cloned()
            .unwrap_or_else(|| UiAssetReadParseError::Read {
                path: loader_error.path().to_string().into_boxed_str(),
                message: loader_error.error().to_string().into_boxed_str(),
            }),
        other => UiAssetReadParseError::Read {
            path: handle
                .path()
                .map(ToString::to_string)
                .unwrap_or_else(|| "<unknown>".to_string())
                .into_boxed_str(),
            message: other.to_string().into_boxed_str(),
        },
    })
}
