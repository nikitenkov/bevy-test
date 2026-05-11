use super::super::super::super::styling::{
    body_text_font, button_text, column_node, panel_header_node, square_button_node,
};
use super::super::super::interactions::on_ui_action_press;
use super::resource_chips::{HudResourceChipContent, spawn_resource_chip_slot};
use super::*;
use crate::gameplay::ui::ResourceTextFallbackPolicy;
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct AdjustmentRowsWidgetAssetPayload {
    group: ManagementAdjustmentGroup,
}

pub fn registration() -> (&'static str, Arc<dyn ManagementWidgetFamily>) {
    (
        MANAGEMENT_WIDGET_FAMILY_ADJUSTMENT_ROWS,
        Arc::new(AdjustmentRowsWidgetFamily) as Arc<dyn ManagementWidgetFamily>,
    )
}

pub fn register(world: &mut World) {
    let (family_id, family) = registration();
    super::register_management_widget_family(world, family_id, family);
}

struct AdjustmentRowsWidgetFamily;

impl ManagementWidgetFamily for AdjustmentRowsWidgetFamily {
    fn compile(
        &self,
        asset_path: &str,
        surface_id: &str,
        descriptor: &ManagementWidgetAsset,
        _widget_families: &ManagementWidgetFamilyRegistry,
        _text_bindings: &UiTextBindingRegistry,
        _management_actions: &ManagementActionRegistry,
    ) -> Result<ManagementPanelWidgetDescriptor, ManagementPanelRegistryLoadError> {
        let payload: AdjustmentRowsWidgetAssetPayload =
            descriptor.decode_payload(asset_path, surface_id)?;

        Ok(ManagementPanelWidgetDescriptor::new(
            descriptor.family_id(),
            descriptor.widget_id().into(),
            ManagementAdjustmentRowsWidgetDescriptor {
                group: payload.group,
            },
        ))
    }

    fn spawn(
        &self,
        body: &mut RelatedSpawnerCommands<ChildOf>,
        widget: &ManagementPanelWidgetDescriptor,
        deps: ManagementWidgetSpawnDeps<'_>,
    ) {
        let Some(payload) = expect_widget_payload::<ManagementAdjustmentRowsWidgetDescriptor>(
            widget,
            MANAGEMENT_WIDGET_FAMILY_ADJUSTMENT_ROWS,
        ) else {
            return;
        };

        body.spawn(Node {
            width: percent(100),
            ..column_node(8.0)
        })
        .with_children(|content| {
            for descriptor in deps
                .management_adjustments
                .adjustments_for_group(payload.group)
            {
                spawn_management_adjustment_row(
                    content,
                    deps.theme,
                    deps.resource_catalog,
                    descriptor,
                );
            }
        });
    }
}

fn spawn_management_adjustment_row(
    panel: &mut RelatedSpawnerCommands<ChildOf>,
    theme: &UiTheme,
    resource_catalog: &crate::gameplay::economy::ResourceCatalog,
    descriptor: &ManagementAdjustmentDescriptor,
) {
    panel.spawn(panel_header_node()).with_children(|row| {
        match descriptor.target {
            ManagementAdjustmentTarget::ResourceTarget(resource) => {
                spawn_resource_chip_slot(
                    row,
                    theme,
                    resource,
                    resource_catalog,
                    ResourceTextFallbackPolicy::CompactLabel,
                    HudResourceChipContent::PlaceholderLabel,
                );
            }
            _ => {
                row.spawn((
                    Text::new(descriptor.label.clone()),
                    body_text_font(14.0),
                    TextColor(theme.palette.text_primary),
                ));
            }
        }
        row.spawn(Node {
            align_items: AlignItems::Center,
            column_gap: px(6.0),
            ..default()
        })
        .with_children(|controls| {
            let mut minus_entity = controls.spawn((
                square_button_node(theme),
                ManagementAdjustmentButton {
                    adjustment_id: descriptor.id.clone(),
                    target: descriptor.target,
                    delta: -1,
                },
                UiActionTrigger::apply_management_adjustment(descriptor.id.clone(), -1),
            ));
            minus_entity.observe(on_ui_action_press);
            minus_entity.with_children(|button| {
                button.spawn(button_text(theme, "-"));
            });

            controls.spawn((
                ManagementAdjustmentValueText(descriptor.target),
                Text::new("0"),
                body_text_font(14.0),
                TextColor(theme.palette.text_primary),
            ));

            let mut plus_entity = controls.spawn((
                square_button_node(theme),
                ManagementAdjustmentButton {
                    adjustment_id: descriptor.id.clone(),
                    target: descriptor.target,
                    delta: 1,
                },
                UiActionTrigger::apply_management_adjustment(descriptor.id.clone(), 1),
            ));
            plus_entity.observe(on_ui_action_press);
            plus_entity.with_children(|button| {
                button.spawn(button_text(theme, "+"));
            });
        });
    });
}
