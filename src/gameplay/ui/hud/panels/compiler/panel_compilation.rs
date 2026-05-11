use super::super::super::*;
use super::super::assets::{
    MANAGEMENT_PANEL_ASSET_PATH, ManagementPanelAsset, ManagementPanelHeaderAsset, UiSurfaceCatalog,
};
use super::super::errors::ManagementPanelRegistryLoadError;
use super::action_index::record_management_surface_action_ids;
use crate::gameplay::ui::types::ManagementPanelHeaderDefinition;

struct ManagementPanelCompilationState {
    panel_ids: HashSet<ManagementPanelId>,
    hotkeys: HashMap<KeyCode, ManagementPanelId>,
    all_action_ids: HashSet<ManagementActionId>,
    actions_by_id: HashMap<ManagementActionId, ManagementActionDescriptor>,
}

impl ManagementPanelCompilationState {
    fn new(panel_count: usize) -> Self {
        Self {
            panel_ids: HashSet::with_capacity(panel_count),
            hotkeys: HashMap::with_capacity(panel_count),
            all_action_ids: HashSet::new(),
            actions_by_id: HashMap::new(),
        }
    }
}

pub(super) fn compile_management_panel_definitions(
    panels: Vec<ManagementPanelAsset>,
    controls: &UiControlsTheme,
    ui_surfaces: &UiSurfaceCatalog,
    text_bindings: &UiTextBindingRegistry,
) -> Result<
    (
        Vec<ManagementPanelDefinition>,
        HashMap<ManagementActionId, ManagementActionDescriptor>,
    ),
    ManagementPanelRegistryLoadError,
> {
    let mut state = ManagementPanelCompilationState::new(panels.len());
    let mut compiled_panels = Vec::with_capacity(panels.len());

    for panel in panels {
        compiled_panels.push(compile_management_panel(
            panel,
            controls,
            ui_surfaces,
            text_bindings,
            &mut state,
        )?);
    }

    Ok((compiled_panels, state.actions_by_id))
}

fn compile_management_panel(
    panel: ManagementPanelAsset,
    controls: &UiControlsTheme,
    ui_surfaces: &UiSurfaceCatalog,
    text_bindings: &UiTextBindingRegistry,
    state: &mut ManagementPanelCompilationState,
) -> Result<ManagementPanelDefinition, ManagementPanelRegistryLoadError> {
    let ManagementPanelAsset {
        id,
        title,
        launcher_label,
        hotkey,
        surface_id,
        header,
    } = panel;
    let panel_id = ManagementPanelId::from(id.as_str());
    if !state.panel_ids.insert(panel_id.clone()) {
        return Err(ManagementPanelRegistryLoadError::DuplicatePanelId {
            asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
            id: id.into_boxed_str(),
        });
    }

    let (hotkey, hotkey_hint) =
        compile_management_panel_hotkey(MANAGEMENT_PANEL_ASSET_PATH, &id, &hotkey, controls)?;
    if let Some(existing_panel_id) = state.hotkeys.insert(hotkey, panel_id.clone()) {
        return Err(ManagementPanelRegistryLoadError::InvalidPanelConfig {
            asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
            panel_id: id.clone().into_boxed_str(),
            message: format!(
                "hotkey `{hotkey_hint}` duplicates management panel `{existing_panel_id}`"
            )
            .into_boxed_str(),
        });
    }

    let Some(surface) = ui_surfaces.surface(&surface_id) else {
        return Err(ManagementPanelRegistryLoadError::UnknownSurfaceId {
            asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
            owner: id.clone().into_boxed_str(),
            surface_id: surface_id.into_boxed_str(),
        });
    };

    if surface.overlay_height().is_none() {
        return Err(ManagementPanelRegistryLoadError::InvalidSurfaceConfig {
            asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
            surface_id: surface.surface_id.as_str().into(),
            message: "management panel surfaces must declare overlay_height".into(),
        });
    }

    let panel_header =
        compile_management_panel_header(MANAGEMENT_PANEL_ASSET_PATH, &id, header, text_bindings)?;
    let widgets = surface.widgets();
    reject_management_panel_surface(&id, widgets)?;
    record_management_surface_action_ids(
        &id,
        widgets,
        &mut state.all_action_ids,
        &mut state.actions_by_id,
    )?;

    Ok(ManagementPanelDefinition {
        id: panel_id,
        title,
        launcher_label: format!("{launcher_label}\n[{hotkey_hint}]"),
        header: panel_header,
        hotkey,
        hotkey_hint,
        surface_id: surface.surface_id.clone(),
    })
}

fn compile_management_panel_hotkey(
    asset_path: &str,
    panel_id: &str,
    hotkey: &str,
    controls: &UiControlsTheme,
) -> Result<(KeyCode, String), ManagementPanelRegistryLoadError> {
    let Some((key_code, hint)) = parse_ui_hotkey(hotkey) else {
        return Err(ManagementPanelRegistryLoadError::InvalidPanelConfig {
            asset_path: asset_path.into(),
            panel_id: panel_id.into(),
            message: format!("invalid hotkey `{hotkey}`").into_boxed_str(),
        });
    };

    if let Some(conflict) = controls
        .hotkeys()
        .iter()
        .find(|binding| binding.hotkey() == key_code)
    {
        return Err(ManagementPanelRegistryLoadError::InvalidPanelConfig {
            asset_path: asset_path.into(),
            panel_id: panel_id.into(),
            message: format!(
                "hotkey `{hint}` conflicts with theme hotkey command `{:?}`",
                conflict.command()
            )
            .into_boxed_str(),
        });
    }

    Ok((key_code, hint))
}

pub(super) fn compile_management_panel_header(
    asset_path: &str,
    panel_id: &str,
    header: ManagementPanelHeaderAsset,
    text_bindings: &UiTextBindingRegistry,
) -> Result<ManagementPanelHeaderDefinition, ManagementPanelRegistryLoadError> {
    let title_binding = header
        .title_binding
        .map(UiTextBindingId::from)
        .map(|binding_id| {
            if text_bindings.contains(&binding_id) {
                Ok(binding_id)
            } else {
                Err(ManagementPanelRegistryLoadError::InvalidPanelConfig {
                    asset_path: asset_path.into(),
                    panel_id: panel_id.into(),
                    message: format!("unknown header title binding `{binding_id}`").into(),
                })
            }
        })
        .transpose()?;

    Ok(ManagementPanelHeaderDefinition { title_binding })
}

fn reject_management_panel_surface(
    panel_id: &str,
    widgets: &[ManagementPanelWidgetDescriptor],
) -> Result<(), ManagementPanelRegistryLoadError> {
    for widget in widgets {
        let family_id = widget.family_id.as_ref();
        if matches!(
            family_id,
            MANAGEMENT_WIDGET_FAMILY_WARNING_BANNER
                | MANAGEMENT_WIDGET_FAMILY_SEASON_ICON
                | MANAGEMENT_WIDGET_FAMILY_SEASON_PROGRESS
                | MANAGEMENT_WIDGET_FAMILY_TIME_CONTROLS
                | MANAGEMENT_WIDGET_FAMILY_MANAGEMENT_LAUNCHER_BUTTONS
        ) {
            return Err(ManagementPanelRegistryLoadError::InvalidWidgetConfig {
                asset_path: MANAGEMENT_PANEL_ASSET_PATH.into(),
                surface_id: panel_id.into(),
                family: family_id.into(),
                widget: widget.widget_id.as_str().into(),
                message: format!(
                    "chrome-only widget family `{family_id}` is not permitted in management panels"
                )
                .into_boxed_str(),
            });
        }
        reject_management_panel_surface(panel_id, widget.children())?;
    }
    Ok(())
}
