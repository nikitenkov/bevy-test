use super::*;

pub fn registration() -> (&'static str, Arc<dyn ManagementWidgetFamily>) {
    (
        MANAGEMENT_WIDGET_FAMILY_TARGET_SUMMARY_DOCUMENT,
        Arc::new(TargetSummaryDocumentWidgetFamily) as Arc<dyn ManagementWidgetFamily>,
    )
}

pub fn register(world: &mut World) {
    let (family_id, family) = registration();
    super::register_management_widget_family(world, family_id, family);
}

struct TargetSummaryDocumentWidgetFamily;

impl ManagementWidgetFamily for TargetSummaryDocumentWidgetFamily {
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
            ManagementTargetSummaryDocumentWidgetDescriptor,
        ))
    }

    fn spawn(
        &self,
        body: &mut RelatedSpawnerCommands<ChildOf>,
        widget: &ManagementPanelWidgetDescriptor,
        _deps: ManagementWidgetSpawnDeps<'_>,
    ) {
        if expect_widget_payload::<ManagementTargetSummaryDocumentWidgetDescriptor>(
            widget,
            MANAGEMENT_WIDGET_FAMILY_TARGET_SUMMARY_DOCUMENT,
        )
        .is_none()
        {
            return;
        }

        body.spawn((
            Name::new(widget.widget_id.to_string()),
            crate::gameplay::ui::hud::TargetSummaryDocumentWidgetRoot,
            Node {
                width: percent(100),
                min_height: px(0.0),
                flex_direction: FlexDirection::Column,
                row_gap: px(4.0),
                ..default()
            },
        ));
    }
}
