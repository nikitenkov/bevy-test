use super::super::super::super::styling::{button_bundle, compact_button_text};
use super::super::super::interactions::on_ui_action_press;
use super::*;

pub fn registration() -> (&'static str, Arc<dyn ManagementWidgetFamily>) {
    (
        MANAGEMENT_WIDGET_FAMILY_MANAGEMENT_LAUNCHER_BUTTONS,
        Arc::new(ManagementLauncherButtonsWidgetFamily) as Arc<dyn ManagementWidgetFamily>,
    )
}

pub fn register(world: &mut World) {
    let (family_id, family) = registration();
    super::register_management_widget_family(world, family_id, family);
}

struct ManagementLauncherButtonsWidgetFamily;

impl ManagementWidgetFamily for ManagementLauncherButtonsWidgetFamily {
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
            ManagementLauncherButtonsWidgetDescriptor,
        ))
    }

    fn spawn(
        &self,
        body: &mut RelatedSpawnerCommands<ChildOf>,
        widget: &ManagementPanelWidgetDescriptor,
        deps: ManagementWidgetSpawnDeps<'_>,
    ) {
        if expect_widget_payload::<ManagementLauncherButtonsWidgetDescriptor>(
            widget,
            MANAGEMENT_WIDGET_FAMILY_MANAGEMENT_LAUNCHER_BUTTONS,
        )
        .is_none()
        {
            return;
        }
        let launcher_style = deps.theme.shell.management_launcher();

        for panel in deps.management_panels.panels() {
            body.spawn((
                ManagementLauncherButton(panel.id.clone()),
                UiActionTrigger::toggle_management_panel(panel.id.clone()),
                button_bundle(
                    deps.theme,
                    Node {
                        width: percent(100),
                        min_height: px(launcher_style.item_height),
                        padding: UiRect::axes(
                            px(launcher_style.item_padding.x),
                            px(launcher_style.item_padding.y),
                        ),
                        border: UiRect::all(px(deps.theme.common_controls.border_widths.button)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                ),
                children![compact_button_text(
                    deps.theme,
                    panel.launcher_label.as_ref()
                )],
            ))
            .observe(on_ui_action_press);
        }
    }
}
