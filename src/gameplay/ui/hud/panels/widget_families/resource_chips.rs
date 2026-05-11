use super::super::super::super::styling::body_text_font;
use super::*;
use crate::gameplay::catalog::ResourcePresentationCatalog;
use crate::gameplay::economy::{ResourceCatalog, ResourceId};
use crate::gameplay::ui::ResourceTextFallbackPolicy;
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ResourceChipsWidgetAssetPayload {
    kind: ManagementResourceChipCollectionKind,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HudResourceChipStrip {
    pub kind: ManagementResourceChipCollectionKind,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HudResourceChip {
    pub resource: ResourceId,
    pub fallback_policy: ResourceTextFallbackPolicy,
    pub content: HudResourceChipContent,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HudResourceChipIcon;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HudResourceChipText;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudResourceChipContent {
    StockSummaryValue,
    PlaceholderLabel,
    /// Static material cost chip: shows `amount` next to icon, or `"N Label"` when icon is a placeholder.
    MaterialCost(u32),
}

pub fn registration() -> (&'static str, Arc<dyn ManagementWidgetFamily>) {
    (
        MANAGEMENT_WIDGET_FAMILY_RESOURCE_CHIPS,
        Arc::new(ResourceChipsWidgetFamily) as Arc<dyn ManagementWidgetFamily>,
    )
}

pub fn register(world: &mut World) {
    let (family_id, family) = registration();
    super::register_management_widget_family(world, family_id, family);
}

struct ResourceChipsWidgetFamily;

impl ManagementWidgetFamily for ResourceChipsWidgetFamily {
    fn compile(
        &self,
        asset_path: &str,
        surface_id: &str,
        descriptor: &ManagementWidgetAsset,
        _widget_families: &ManagementWidgetFamilyRegistry,
        _text_bindings: &UiTextBindingRegistry,
        _management_actions: &ManagementActionRegistry,
    ) -> Result<ManagementPanelWidgetDescriptor, ManagementPanelRegistryLoadError> {
        let payload: ResourceChipsWidgetAssetPayload =
            descriptor.decode_payload(asset_path, surface_id)?;

        Ok(ManagementPanelWidgetDescriptor::new(
            descriptor.family_id(),
            descriptor.widget_id().into(),
            ManagementResourceChipsWidgetDescriptor { kind: payload.kind },
        ))
    }

    fn spawn(
        &self,
        body: &mut RelatedSpawnerCommands<ChildOf>,
        widget: &ManagementPanelWidgetDescriptor,
        deps: ManagementWidgetSpawnDeps<'_>,
    ) {
        let Some(payload) = expect_widget_payload::<ManagementResourceChipsWidgetDescriptor>(
            widget,
            MANAGEMENT_WIDGET_FAMILY_RESOURCE_CHIPS,
        ) else {
            return;
        };

        body.spawn((
            Name::new(widget.widget_id.to_string()),
            HudResourceChipStrip { kind: payload.kind },
            Node {
                display: Display::None,
                width: percent(100),
                min_height: px(0.0),
                align_items: AlignItems::Center,
                column_gap: px(4.0),
                row_gap: px(4.0),
                flex_wrap: FlexWrap::Wrap,
                ..default()
            },
        ))
        .with_children(|strip| match payload.kind {
            ManagementResourceChipCollectionKind::StockSummary => {
                for resource in ordered_stock_summary_resources(
                    deps.resource_catalog,
                    deps.resource_presentation_catalog,
                ) {
                    spawn_resource_chip_slot(
                        strip,
                        deps.theme,
                        resource,
                        deps.resource_catalog,
                        ResourceTextFallbackPolicy::SummaryLabel,
                        HudResourceChipContent::StockSummaryValue,
                    );
                }
            }
        });
    }
}

fn ordered_stock_summary_resources(
    resource_catalog: &ResourceCatalog,
    presentation_catalog: &ResourcePresentationCatalog,
) -> Vec<ResourceId> {
    let preferred_order = presentation_catalog
        .stock_summary_resources()
        .enumerate()
        .map(|(index, resource)| (resource, index))
        .collect::<HashMap<_, _>>();
    let mut resources = resource_catalog
        .entries()
        .map(|(resource, _)| resource)
        .collect::<Vec<_>>();
    resources.sort_by(|left, right| {
        let left_order = preferred_order.get(left).copied();
        let right_order = preferred_order.get(right).copied();

        left_order
            .is_none()
            .cmp(&right_order.is_none())
            .then_with(|| left_order.cmp(&right_order))
            .then_with(|| {
                resource_catalog
                    .summary_label(*left)
                    .cmp(resource_catalog.summary_label(*right))
            })
            .then_with(|| left.cmp(right))
    });
    resources
}

pub fn spawn_resource_chip_slot(
    strip: &mut RelatedSpawnerCommands<ChildOf>,
    theme: &UiTheme,
    resource: ResourceId,
    resource_catalog: &ResourceCatalog,
    fallback_policy: ResourceTextFallbackPolicy,
    content: HudResourceChipContent,
) {
    strip
        .spawn((
            Name::new(format!(
                "ResourceChip({})",
                resource_catalog.display_key(resource)
            )),
            HudResourceChip {
                resource,
                fallback_policy,
                content,
            },
            Node {
                display: match content {
                    HudResourceChipContent::StockSummaryValue => Display::None,
                    HudResourceChipContent::PlaceholderLabel
                    | HudResourceChipContent::MaterialCost(_) => Display::Flex,
                },
                align_items: AlignItems::Center,
                column_gap: px(4.0),
                padding: UiRect::axes(px(4.0), px(1.0)),
                border: UiRect::all(px(1.0)),
                flex_shrink: 0.0,
                ..default()
            },
            BackgroundColor(theme.palette.panel_background_overlay),
            BorderColor::all(theme.palette.chip_border),
        ))
        .with_children(|chip| {
            chip.spawn((
                HudResourceChipIcon,
                ImageNode::solid_color(Color::NONE),
                Node {
                    width: px(20.0),
                    height: px(20.0),
                    ..default()
                },
            ));
            chip.spawn((
                HudResourceChipText,
                Text::new(""),
                body_text_font(10.5),
                TextColor(theme.palette.text_primary),
            ));
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::economy::test_resource_catalog;

    #[test]
    fn stock_summary_chip_order_respects_presentation_priority_before_fallback_sorting() {
        let resource_catalog = test_resource_catalog();
        let presentation_catalog =
            ResourcePresentationCatalog::from_resource_catalog(&resource_catalog);
        let preferred = presentation_catalog
            .stock_summary_resources()
            .take(4)
            .collect::<Vec<_>>();

        let ordered = ordered_stock_summary_resources(&resource_catalog, &presentation_catalog);

        assert_eq!(&ordered[..preferred.len()], preferred.as_slice());
    }
}
