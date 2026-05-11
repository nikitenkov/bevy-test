use super::super::super::super::styling::{
    compact_button_text, compact_toggle_button_node, panel_header_node,
};
use super::super::super::interactions::on_ui_action_press;
use super::*;

pub fn registration() -> (&'static str, Arc<dyn ManagementWidgetFamily>) {
    (
        MANAGEMENT_WIDGET_FAMILY_TIME_CONTROLS,
        Arc::new(TimeControlsWidgetFamily) as Arc<dyn ManagementWidgetFamily>,
    )
}

pub fn register(world: &mut World) {
    let (family_id, family) = registration();
    super::register_management_widget_family(world, family_id, family);
}

struct TimeControlsWidgetFamily;

impl ManagementWidgetFamily for TimeControlsWidgetFamily {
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
            ManagementTimeControlsWidgetDescriptor,
        ))
    }

    fn spawn(
        &self,
        body: &mut RelatedSpawnerCommands<ChildOf>,
        widget: &ManagementPanelWidgetDescriptor,
        deps: ManagementWidgetSpawnDeps<'_>,
    ) {
        if expect_widget_payload::<ManagementTimeControlsWidgetDescriptor>(
            widget,
            MANAGEMENT_WIDGET_FAMILY_TIME_CONTROLS,
        )
        .is_none()
        {
            return;
        }
        let time = deps.theme.shell.top_bar().time;

        body.spawn(Node {
            column_gap: px(time.button_gap),
            ..panel_header_node()
        })
        .with_children(|buttons| {
            for control in deps.theme.controls.time_controls() {
                let preset_id = control.preset_id().clone();
                buttons
                    .spawn((
                        compact_toggle_button_node(deps.theme),
                        TimeControlButton(preset_id.clone()),
                        UiActionTrigger::set_simulation_speed(preset_id),
                    ))
                    .observe(on_ui_action_press)
                    .with_children(|button| {
                        button.spawn(compact_button_text(deps.theme, &control.label));
                    });
            }
        });
    }
}
