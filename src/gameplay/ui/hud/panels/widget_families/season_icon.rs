use super::*;

pub fn registration() -> (&'static str, Arc<dyn ManagementWidgetFamily>) {
    (
        MANAGEMENT_WIDGET_FAMILY_SEASON_ICON,
        Arc::new(SeasonIconWidgetFamily) as Arc<dyn ManagementWidgetFamily>,
    )
}

pub fn register(world: &mut World) {
    let (family_id, family) = registration();
    super::register_management_widget_family(world, family_id, family);
}

struct SeasonIconWidgetFamily;

impl ManagementWidgetFamily for SeasonIconWidgetFamily {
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
            ManagementSeasonIconWidgetDescriptor,
        ))
    }

    fn spawn(
        &self,
        body: &mut RelatedSpawnerCommands<ChildOf>,
        widget: &ManagementPanelWidgetDescriptor,
        _deps: ManagementWidgetSpawnDeps<'_>,
    ) {
        if expect_widget_payload::<ManagementSeasonIconWidgetDescriptor>(
            widget,
            MANAGEMENT_WIDGET_FAMILY_SEASON_ICON,
        )
        .is_none()
        {
            return;
        }

        body.spawn((
            HudSeasonIcon,
            ImageNode::solid_color(Color::NONE),
            Node {
                width: px(24.0),
                height: px(24.0),
                ..default()
            },
        ));
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HudSeasonIcon;
