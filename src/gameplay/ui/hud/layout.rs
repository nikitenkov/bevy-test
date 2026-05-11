mod management;
mod shell;
mod surface;

use super::*;

#[derive(SystemParam)]
pub struct ManagementOverlaySyncParams<'w, 's> {
    pub management_panel: Res<'w, ManagementPanelState>,
    pub management_panels: Res<'w, ManagementPanelRegistry>,
    pub ui_surfaces: Res<'w, UiSurfaceCatalog>,
    pub management_widget_families: Res<'w, ManagementWidgetFamilyRegistry>,
    pub management_adjustments: Res<'w, ManagementAdjustmentRegistry>,
    pub resource_catalog: Res<'w, crate::gameplay::economy::ResourceCatalog>,
    pub resource_presentation_catalog:
        Res<'w, crate::gameplay::catalog::ResourcePresentationCatalog>,
    pub ui_theme: Res<'w, UiTheme>,
    pub overlay_host: Single<'w, 's, Entity, With<ManagementOverlayHost>>,
    pub overlays: Query<'w, 's, (Entity, &'static ManagementOverlayRoot)>,
}

#[derive(SystemParam)]
pub struct UiRootSpawnParams<'w, 's> {
    pub existing_root: Option<Single<'w, 's, Entity, With<UiRoot>>>,
    pub ui_surfaces: Res<'w, UiSurfaceCatalog>,
    pub management_panels: Res<'w, ManagementPanelRegistry>,
    pub management_widget_families: Res<'w, ManagementWidgetFamilyRegistry>,
    pub management_adjustments: Res<'w, ManagementAdjustmentRegistry>,
    pub resource_catalog: Res<'w, crate::gameplay::economy::ResourceCatalog>,
    pub resource_presentation_catalog:
        Res<'w, crate::gameplay::catalog::ResourcePresentationCatalog>,
    pub ui_theme: Res<'w, UiTheme>,
}

pub fn ui_root_missing(existing_root: Option<Single<Entity, With<UiRoot>>>) -> bool {
    existing_root.is_none()
}

pub fn install_hud_layout(app: &mut App) {
    super::panels::register_layout_widget_families(app.world_mut());
    app.add_systems(
        Update,
        spawn_ui_root
            .run_if(ui_root_missing)
            .in_set(super::HudInteractionFeatureSet::Layout),
    )
    .add_systems(
        Update,
        sync_active_management_overlay
            .run_if(resource_changed::<ManagementPanelState>)
            .in_set(super::HudWidgetSyncFeatureSet::ManagementOverlay)
            .before(sync_target_summary_document),
    );
}

pub fn spawn_ui_root(commands: Commands, params: UiRootSpawnParams) {
    shell::spawn_ui_root(
        commands,
        params.existing_root,
        surface::UiSurfaceLayoutDeps {
            ui_surfaces: &params.ui_surfaces,
            management_panels: &params.management_panels,
            management_widget_families: &params.management_widget_families,
            management_adjustments: &params.management_adjustments,
            resource_catalog: &params.resource_catalog,
            resource_presentation_catalog: &params.resource_presentation_catalog,
            theme: &params.ui_theme,
        },
    );
}

pub fn sync_active_management_overlay(mut commands: Commands, params: ManagementOverlaySyncParams) {
    management::sync_active_management_overlay(
        &mut commands,
        *params.overlay_host,
        &params.management_panel,
        surface::UiSurfaceLayoutDeps {
            management_panels: &params.management_panels,
            ui_surfaces: &params.ui_surfaces,
            management_widget_families: &params.management_widget_families,
            management_adjustments: &params.management_adjustments,
            resource_catalog: &params.resource_catalog,
            resource_presentation_catalog: &params.resource_presentation_catalog,
            theme: &params.ui_theme,
        },
        &params.overlays,
    );
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn ui_root_missing_only_runs_until_root_exists() {
        let mut world = World::new();
        let mut state = SystemState::<Option<Single<Entity, With<UiRoot>>>>::new(&mut world);

        assert!(ui_root_missing(state.get(&world)));

        world.spawn(UiRoot);

        assert!(!ui_root_missing(state.get(&world)));
    }
}
