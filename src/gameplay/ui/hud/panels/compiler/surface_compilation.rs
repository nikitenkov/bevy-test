use super::super::super::*;
use super::super::assets::{
    HUD_CHROME_ASSET_PATH, HUD_SURFACE_INSPECTION_PANEL, HUD_SURFACE_MANAGEMENT_LAUNCHER,
    HUD_SURFACE_SEASON_PANEL, HUD_SURFACE_SUMMARY_FOOTER_PANEL, HUD_SURFACE_SUMMARY_PANEL,
    HUD_SURFACE_TIME_PANEL, ManagementWidgetAsset, UiSurfaceAsset, UiSurfaceDefinition,
};
use super::super::errors::ManagementPanelRegistryLoadError;
use super::super::widget_families::ManagementWidgetFamilyRegistry;

pub(super) struct SurfaceCompilationContext<'a> {
    pub management_actions: &'a ManagementActionRegistry,
    pub widget_families: &'a ManagementWidgetFamilyRegistry,
    pub text_bindings: &'a UiTextBindingRegistry,
    pub surface_assets: &'a mut HashMap<UiSurfaceId, &'static str>,
}

pub(super) fn compile_surface_definitions(
    asset_path: &'static str,
    surfaces: &[UiSurfaceAsset],
    context: &mut SurfaceCompilationContext<'_>,
) -> Result<Vec<UiSurfaceDefinition>, ManagementPanelRegistryLoadError> {
    let mut compiled_surfaces = Vec::with_capacity(surfaces.len());
    for surface in surfaces {
        compiled_surfaces.push(compile_surface_definition(asset_path, surface, context)?);
    }
    Ok(compiled_surfaces)
}

fn compile_surface_definition(
    asset_path: &'static str,
    surface: &UiSurfaceAsset,
    context: &mut SurfaceCompilationContext<'_>,
) -> Result<UiSurfaceDefinition, ManagementPanelRegistryLoadError> {
    let surface_id = surface.surface_id();
    if let Some(original_asset_path) = context
        .surface_assets
        .insert(surface_id.clone(), asset_path)
    {
        return Err(ManagementPanelRegistryLoadError::DuplicateSurfaceId {
            original_asset_path: original_asset_path.into(),
            duplicate_asset_path: asset_path.into(),
            surface_id: surface.surface_id.clone().into_boxed_str(),
        });
    }

    if surface.overlay_height.is_some_and(|height| height <= 0.0) {
        return Err(surface.invalid_config(asset_path, "overlay_height must be greater than zero"));
    }

    let widgets = compile_surface_widgets(
        asset_path,
        surface.surface_id.as_str(),
        &surface.widgets,
        context,
    )?;

    Ok(UiSurfaceDefinition {
        surface_id,
        overlay_height: surface.overlay_height,
        widgets,
    })
}

fn compile_surface_widgets(
    asset_path: &'static str,
    surface_id: &str,
    widgets: &[ManagementWidgetAsset],
    context: &SurfaceCompilationContext<'_>,
) -> Result<Vec<ManagementPanelWidgetDescriptor>, ManagementPanelRegistryLoadError> {
    let mut compiled_widgets = Vec::with_capacity(widgets.len());

    for descriptor in widgets {
        compiled_widgets.push(context.widget_families.compile_widget(
            asset_path,
            surface_id,
            descriptor,
            context.text_bindings,
            context.management_actions,
        )?);
    }

    validate_unique_widget_ids(
        asset_path,
        surface_id,
        &compiled_widgets,
        &mut HashSet::new(),
    )?;

    Ok(compiled_widgets)
}

fn validate_unique_widget_ids(
    asset_path: &'static str,
    surface_id: &str,
    widgets: &[ManagementPanelWidgetDescriptor],
    widget_ids: &mut HashSet<String>,
) -> Result<(), ManagementPanelRegistryLoadError> {
    for widget in widgets {
        let widget_id = widget.widget_id.as_str().to_string();
        if !widget_ids.insert(widget_id.clone()) {
            return Err(ManagementPanelRegistryLoadError::DuplicateWidgetId {
                asset_path: asset_path.into(),
                surface_id: surface_id.into(),
                widget_id: widget_id.into_boxed_str(),
            });
        }
        validate_unique_widget_ids(asset_path, surface_id, widget.children(), widget_ids)?;
    }

    Ok(())
}

pub(super) fn validate_required_hud_surfaces(
    surfaces: &[UiSurfaceDefinition],
) -> Result<(), ManagementPanelRegistryLoadError> {
    let surface_ids: HashSet<&str> = surfaces
        .iter()
        .map(|surface| surface.surface_id.as_str())
        .collect();
    for required_surface_id in [
        HUD_SURFACE_SUMMARY_PANEL,
        HUD_SURFACE_SEASON_PANEL,
        HUD_SURFACE_TIME_PANEL,
        HUD_SURFACE_SUMMARY_FOOTER_PANEL,
        HUD_SURFACE_MANAGEMENT_LAUNCHER,
        HUD_SURFACE_INSPECTION_PANEL,
    ] {
        if !surface_ids.contains(required_surface_id) {
            return Err(ManagementPanelRegistryLoadError::UnknownSurfaceId {
                asset_path: HUD_CHROME_ASSET_PATH.into(),
                owner: HUD_CHROME_ASSET_PATH.into(),
                surface_id: required_surface_id.into(),
            });
        }
    }
    Ok(())
}
