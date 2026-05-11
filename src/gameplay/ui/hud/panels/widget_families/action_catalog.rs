use super::super::super::super::styling::{
    action_card_button_node, card_button_text, stacked_action_card_list_node,
};
use super::super::super::interactions::on_ui_action_press;
use super::resource_chips::spawn_resource_chip_slot;
use super::*;
use crate::gameplay::ui::ResourceTextFallbackPolicy;
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ActionCatalogWidgetAssetPayload {
    action_kind_id: String,
    #[serde(default)]
    actions: Vec<String>,
}

pub fn registration() -> (&'static str, Arc<dyn ManagementWidgetFamily>) {
    (
        MANAGEMENT_WIDGET_FAMILY_ACTION_CATALOG,
        Arc::new(ActionCatalogWidgetFamily) as Arc<dyn ManagementWidgetFamily>,
    )
}

pub fn register(world: &mut World) {
    let (family_id, family) = registration();
    super::register_management_widget_family(world, family_id, family);
}

struct ActionCatalogWidgetFamily;

impl ManagementWidgetFamily for ActionCatalogWidgetFamily {
    fn compile(
        &self,
        asset_path: &str,
        surface_id: &str,
        descriptor: &ManagementWidgetAsset,
        _widget_families: &ManagementWidgetFamilyRegistry,
        _text_bindings: &UiTextBindingRegistry,
        management_actions: &ManagementActionRegistry,
    ) -> Result<ManagementPanelWidgetDescriptor, ManagementPanelRegistryLoadError> {
        let ActionCatalogWidgetAssetPayload {
            action_kind_id,
            actions,
        } = descriptor.decode_payload(asset_path, surface_id)?;

        let resolved_actions = resolve_management_action_descriptors(
            asset_path,
            surface_id,
            descriptor.widget_id(),
            &action_kind_id,
            actions,
            management_actions,
            descriptor.family_id().as_ref(),
        )?;

        Ok(ManagementPanelWidgetDescriptor::new(
            descriptor.family_id(),
            descriptor.widget_id().into(),
            ManagementActionCatalogWidgetDescriptor {
                action_kind_id,
                actions: resolved_actions,
            },
        ))
    }

    fn spawn(
        &self,
        body: &mut RelatedSpawnerCommands<ChildOf>,
        widget: &ManagementPanelWidgetDescriptor,
        deps: ManagementWidgetSpawnDeps<'_>,
    ) {
        let Some(payload) = expect_widget_payload::<ManagementActionCatalogWidgetDescriptor>(
            widget,
            MANAGEMENT_WIDGET_FAMILY_ACTION_CATALOG,
        ) else {
            return;
        };

        body.spawn((stacked_action_card_list_node(),))
            .with_children(|grid| {
                for action in &payload.actions {
                    let mut entity = grid.spawn((
                        action_card_button_node(deps.theme),
                        ManagementActionButton(action.id.clone()),
                        UiActionTrigger::run_management_action(action.id.clone()),
                    ));
                    entity.observe(on_ui_action_press);
                    entity.with_children(|button| {
                        button.spawn(card_button_text(deps.theme, &action.label));
                        if !action.materials.is_empty() {
                            button
                                .spawn((Node {
                                    display: Display::Flex,
                                    width: percent(100.0),
                                    min_height: px(0.0),
                                    align_items: AlignItems::Center,
                                    column_gap: px(4.0),
                                    row_gap: px(4.0),
                                    flex_wrap: FlexWrap::Wrap,
                                    ..default()
                                },))
                                .with_children(|chip_row| {
                                    for cost in &action.materials {
                                        spawn_resource_chip_slot(
                                            chip_row,
                                            deps.theme,
                                            cost.resource,
                                            deps.resource_catalog,
                                            ResourceTextFallbackPolicy::CompactLabel,
                                            HudResourceChipContent::MaterialCost(cost.amount),
                                        );
                                    }
                                });
                        }
                    });
                }
            });
    }
}
