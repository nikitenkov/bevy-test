use super::super::super::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagementPanelRegistryLoadError {
    ReadParse(UiAssetReadParseError),
    DuplicateSurfaceId {
        original_asset_path: Box<str>,
        duplicate_asset_path: Box<str>,
        surface_id: Box<str>,
    },
    DuplicateHudShellSlot {
        asset_path: Box<str>,
        slot: Box<str>,
    },
    DuplicateHudShellSurfaceAssignment {
        asset_path: Box<str>,
        surface_id: Box<str>,
        first_slot: Box<str>,
        duplicate_slot: Box<str>,
    },
    MissingHudShellSlot {
        asset_path: Box<str>,
        slot: Box<str>,
    },
    DuplicateWidgetId {
        asset_path: Box<str>,
        surface_id: Box<str>,
        widget_id: Box<str>,
    },
    UnknownSurfaceId {
        asset_path: Box<str>,
        owner: Box<str>,
        surface_id: Box<str>,
    },
    InvalidSurfaceConfig {
        asset_path: Box<str>,
        surface_id: Box<str>,
        message: Box<str>,
    },
    DuplicatePanelId {
        asset_path: Box<str>,
        id: Box<str>,
    },
    InvalidPanelConfig {
        asset_path: Box<str>,
        panel_id: Box<str>,
        message: Box<str>,
    },
    UnknownWidgetFamily {
        asset_path: Box<str>,
        surface_id: Box<str>,
        family: Box<str>,
    },
    InvalidWidgetConfig {
        asset_path: Box<str>,
        surface_id: Box<str>,
        family: Box<str>,
        widget: Box<str>,
        message: Box<str>,
    },
    UnknownActionKind {
        asset_path: Box<str>,
        surface_id: Box<str>,
        widget: Box<str>,
        action_kind: Box<str>,
    },
    InvalidActionDescriptor {
        asset_path: Box<str>,
        surface_id: Box<str>,
        widget: Box<str>,
        action_kind: Box<str>,
        action_id: Box<str>,
    },
    DuplicateActionId {
        asset_path: Box<str>,
        panel_id: Box<str>,
        action_id: Box<str>,
    },
}

impl fmt::Display for ManagementPanelRegistryLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReadParse(error) => write!(f, "{error}"),
            Self::DuplicateSurfaceId {
                original_asset_path,
                duplicate_asset_path,
                surface_id,
            } => {
                write!(
                    f,
                    "duplicate ui surface id `{surface_id}` declared in both `{original_asset_path}` and `{duplicate_asset_path}`"
                )
            }
            Self::DuplicateHudShellSlot { asset_path, slot } => {
                write!(f, "duplicate hud shell slot `{slot}` in `{asset_path}`")
            }
            Self::DuplicateHudShellSurfaceAssignment {
                asset_path,
                surface_id,
                first_slot,
                duplicate_slot,
            } => write!(
                f,
                "hud shell surface `{surface_id}` in `{asset_path}` is assigned to both `{first_slot}` and `{duplicate_slot}`"
            ),
            Self::MissingHudShellSlot { asset_path, slot } => {
                write!(
                    f,
                    "missing required hud shell slot `{slot}` in `{asset_path}`"
                )
            }
            Self::DuplicateWidgetId {
                asset_path,
                surface_id,
                widget_id,
            } => write!(
                f,
                "duplicate ui widget id `{widget_id}` on surface `{surface_id}` in `{asset_path}`"
            ),
            Self::UnknownSurfaceId {
                asset_path,
                owner,
                surface_id,
            } => {
                write!(
                    f,
                    "unknown ui surface `{surface_id}` referenced by `{owner}` in `{asset_path}`"
                )
            }
            Self::InvalidSurfaceConfig {
                asset_path,
                surface_id,
                message,
            } => write!(
                f,
                "invalid ui surface `{surface_id}` in `{asset_path}`: {message}"
            ),
            Self::DuplicatePanelId { asset_path, id } => {
                write!(f, "duplicate management panel id `{id}` in `{asset_path}`")
            }
            Self::InvalidPanelConfig {
                asset_path,
                panel_id,
                message,
            } => {
                write!(
                    f,
                    "invalid management panel `{panel_id}` in `{asset_path}`: {message}"
                )
            }
            Self::UnknownWidgetFamily {
                asset_path,
                surface_id,
                family,
            } => write!(
                f,
                "unknown management widget family `{family}` on surface `{surface_id}` in `{asset_path}`"
            ),
            Self::InvalidWidgetConfig {
                asset_path,
                surface_id,
                family,
                widget,
                message,
            } => write!(
                f,
                "invalid management widget `{family}/{widget}` on surface `{surface_id}` in `{asset_path}`: {message}"
            ),
            Self::UnknownActionKind {
                asset_path,
                surface_id,
                widget,
                action_kind,
            } => write!(
                f,
                "unknown management action kind `{action_kind}` referenced by widget `{widget}` on surface `{surface_id}` in `{asset_path}`"
            ),
            Self::InvalidActionDescriptor {
                asset_path,
                surface_id,
                widget,
                action_kind,
                action_id,
            } => write!(
                f,
                "invalid management action id `{action_id}` for kind `{action_kind}` on widget `{widget}` for surface `{surface_id}` in `{asset_path}`"
            ),
            Self::DuplicateActionId {
                asset_path,
                panel_id,
                action_id,
            } => write!(
                f,
                "duplicate management action id `{action_id}` on `{panel_id}` in `{asset_path}`"
            ),
        }
    }
}

impl std::error::Error for ManagementPanelRegistryLoadError {}
