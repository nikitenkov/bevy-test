use super::*;

pub fn registration() -> (&'static str, Arc<dyn ManagementWidgetFamily>) {
    (
        MANAGEMENT_WIDGET_FAMILY_SEASON_PROGRESS,
        Arc::new(SeasonProgressWidgetFamily) as Arc<dyn ManagementWidgetFamily>,
    )
}

pub fn register(world: &mut World) {
    let (family_id, family) = registration();
    super::register_management_widget_family(world, family_id, family);
}

struct SeasonProgressWidgetFamily;

impl ManagementWidgetFamily for SeasonProgressWidgetFamily {
    fn compile(
        &self,
        asset_path: &str,
        surface_id: &str,
        descriptor: &ManagementWidgetAsset,
        _widget_families: &ManagementWidgetFamilyRegistry,
        _text_bindings: &UiTextBindingRegistry,
        _management_actions: &ManagementActionRegistry,
    ) -> Result<ManagementPanelWidgetDescriptor, ManagementPanelRegistryLoadError> {
        descriptor.decode_payload::<EmptyManagementWidgetAssetPayload>(asset_path, surface_id)?;

        Ok(ManagementPanelWidgetDescriptor::new(
            descriptor.family_id(),
            descriptor.widget_id().into(),
            ManagementSeasonProgressWidgetDescriptor,
        ))
    }

    fn spawn(
        &self,
        body: &mut RelatedSpawnerCommands<ChildOf>,
        widget: &ManagementPanelWidgetDescriptor,
        deps: ManagementWidgetSpawnDeps<'_>,
    ) {
        if expect_widget_payload::<ManagementSeasonProgressWidgetDescriptor>(
            widget,
            MANAGEMENT_WIDGET_FAMILY_SEASON_PROGRESS,
        )
        .is_none()
        {
            return;
        }

        body.spawn((
            SeasonProgressTrack,
            Node {
                width: percent(100),
                padding: UiRect::all(px(1.0)),
                border: UiRect::all(px(1.0)),
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(deps.theme.palette.info_background),
            BorderColor::all(deps.theme.palette.chip_border),
        ))
        .with_children(|track| {
            track.spawn((
                SeasonProgressFill,
                Node {
                    width: percent(0.0),
                    height: px(6.0),
                    ..default()
                },
                BackgroundColor(deps.theme.palette.panel_accent),
            ));
        });
    }
}
