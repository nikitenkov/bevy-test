use super::super::*;
use crate::gameplay::read_model::UiFrameReadModel;
use crate::gameplay::read_model::hud::{
    ResourceChipView, collect_stock_summary_resource_chip_views, collect_stock_summary_view,
    format_resource_chip_fallback_text,
};
use crate::gameplay::ui::read_model::{NewWidgets, UiFramePresentationDirty};
use crate::gameplay::ui::{ResolvedResourceIcon, ResourceIconRegistry};

#[derive(SystemParam)]
pub struct ResourceChipSyncParams<'w, 's> {
    frame: Res<'w, UiFrameReadModel>,
    resource_catalog: Res<'w, crate::gameplay::economy::ResourceCatalog>,
    resource_icons: Res<'w, ResourceIconRegistry>,
    strips:
        Query<'w, 's, (&'static HudResourceChipStrip, &'static mut Node), Without<HudResourceChip>>,
    chips: Query<
        'w,
        's,
        (
            &'static HudResourceChip,
            &'static mut Node,
            Option<&'static Children>,
        ),
        Without<HudResourceChipStrip>,
    >,
    images: Query<'w, 's, &'static mut ImageNode, With<HudResourceChipIcon>>,
    texts: Query<'w, 's, &'static mut Text, With<HudResourceChipText>>,
}

pub fn sync_resource_chips(asset_server: Res<AssetServer>, mut params: ResourceChipSyncParams) {
    let stock = collect_stock_summary_resource_chip_views(&collect_stock_summary_view(
        &params.frame.diagnostics,
    ));
    let stock_map = stock
        .iter()
        .map(|view| (view.resource, view))
        .collect::<HashMap<_, _>>();

    for (strip, mut node) in &mut params.strips {
        node.display = match strip.kind {
            ManagementResourceChipCollectionKind::StockSummary if !stock_map.is_empty() => {
                Display::Flex
            }
            _ => Display::None,
        };
    }

    for (chip, mut node, children) in &mut params.chips {
        let Some((resolved_icon, next_text)) = resolve_resource_chip(
            *chip,
            &stock_map,
            &params.resource_catalog,
            &params.resource_icons,
        ) else {
            node.display = Display::None;
            continue;
        };
        node.display = Display::Flex;
        let image_path = resolved_icon.image_path().to_string();

        let Some(children) = children else {
            continue;
        };

        for child in children.iter() {
            if let Ok(mut image) = params.images.get_mut(child) {
                let next_image = asset_server.load(image_path.clone());
                if image.image != next_image {
                    image.image = next_image;
                }
                image.color = Color::WHITE;
            }
            if let Ok(mut text) = params.texts.get_mut(child) {
                text.set_if_neq(Text::new(next_text.clone()));
            }
        }
    }
}

fn resolve_resource_chip<'a>(
    chip: HudResourceChip,
    stock_map: &HashMap<crate::gameplay::economy::ResourceId, &'a ResourceChipView>,
    resource_catalog: &'a crate::gameplay::economy::ResourceCatalog,
    resource_icons: &'a ResourceIconRegistry,
) -> Option<(ResolvedResourceIcon<'a>, String)> {
    match chip.content {
        HudResourceChipContent::StockSummaryValue => {
            let view = stock_map.get(&chip.resource)?;
            let resolved_icon = resource_icons.resolve(view.resource, resource_catalog);
            let text = if resolved_icon.is_placeholder() {
                format_resource_chip_fallback_text(view, resource_catalog)
            } else {
                view.value_text.clone()
            };
            Some((resolved_icon, text))
        }
        HudResourceChipContent::PlaceholderLabel => {
            let resolved_icon = resource_icons.resolve(chip.resource, resource_catalog);
            let text = if resolved_icon.is_placeholder() {
                chip.fallback_policy
                    .text(chip.resource, resource_catalog)
                    .to_string()
            } else {
                String::new()
            };
            Some((resolved_icon, text))
        }
        HudResourceChipContent::MaterialCost(amount) => {
            let resolved_icon = resource_icons.resolve(chip.resource, resource_catalog);
            let text = if resolved_icon.is_placeholder() {
                format!(
                    "{amount} {}",
                    chip.fallback_policy.text(chip.resource, resource_catalog)
                )
            } else {
                amount.to_string()
            };
            Some((resolved_icon, text))
        }
    }
}

pub fn should_sync_resource_chips(
    dirty: Res<UiFramePresentationDirty>,
    new_chips: NewWidgets<HudResourceChip>,
) -> bool {
    dirty.contains(UiFramePresentationDirty::DIAGNOSTICS) || new_chips.any()
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;

    use super::*;
    use crate::gameplay::economy::test_resource_catalog;
    use crate::gameplay::ui::ResourceTextFallbackPolicy;
    use crate::gameplay::ui::authored_data::test_ui_authored_data;

    #[test]
    fn resource_chip_sync_condition_requires_diagnostics_dirty_or_new_widgets_only() {
        let mut world = World::new();
        world.insert_resource(UiFramePresentationDirty::default());
        world.spawn(HudResourceChip {
            resource: test_id("sticks"),
            fallback_policy: ResourceTextFallbackPolicy::SummaryLabel,
            content: HudResourceChipContent::StockSummaryValue,
        });
        let mut state =
            SystemState::<(Res<UiFramePresentationDirty>, NewWidgets<HudResourceChip>)>::new(
                &mut world,
            );

        {
            let (dirty, new_chips) = state.get(&world);
            assert!(should_sync_resource_chips(dirty, new_chips));
        }
        state.apply(&mut world);
        world.clear_trackers();

        {
            let (dirty, new_chips) = state.get(&world);
            assert!(!should_sync_resource_chips(dirty, new_chips));
        }

        world
            .resource_mut::<UiFramePresentationDirty>()
            .insert(UiFramePresentationDirty::DIAGNOSTICS);

        let (dirty, new_chips) = state.get(&world);
        assert!(should_sync_resource_chips(dirty, new_chips));
    }

    #[test]
    fn resolve_resource_chip_uses_placeholder_label_text_for_placeholder_only_surfaces() {
        let resource_catalog = test_resource_catalog();
        let resource_icons = test_ui_authored_data().resource_icons;
        let apples = test_id("apples");

        let (resolved_icon, text) = resolve_resource_chip(
            HudResourceChip {
                resource: apples,
                fallback_policy: ResourceTextFallbackPolicy::CompactLabel,
                content: HudResourceChipContent::PlaceholderLabel,
            },
            &HashMap::new(),
            &resource_catalog,
            &resource_icons,
        )
        .expect("placeholder-label chips should resolve");

        assert!(resolved_icon.is_placeholder());
        assert_eq!(
            resolved_icon.image_path(),
            "icons/resources/placeholder.png"
        );
        assert_eq!(text, "Apples");
    }

    #[test]
    fn resolve_resource_chip_uses_placeholder_material_text_for_cost_and_quantity_rows() {
        let resource_catalog = test_resource_catalog();
        let resource_icons = test_ui_authored_data().resource_icons;
        let apples = test_id("apples");

        let (resolved_icon, text) = resolve_resource_chip(
            HudResourceChip {
                resource: apples,
                fallback_policy: ResourceTextFallbackPolicy::Label,
                content: HudResourceChipContent::MaterialCost(6),
            },
            &HashMap::new(),
            &resource_catalog,
            &resource_icons,
        )
        .expect("material-cost chips should resolve");

        assert!(resolved_icon.is_placeholder());
        assert_eq!(
            resolved_icon.image_path(),
            "icons/resources/placeholder.png"
        );
        assert_eq!(text, "6 Apples");
    }

    #[test]
    fn resolve_resource_chip_keeps_stock_summary_placeholder_resources_visible_with_labels() {
        let resource_catalog = test_resource_catalog();
        let resource_icons = test_ui_authored_data().resource_icons;
        let apples = test_id("apples");
        let stock_view = ResourceChipView {
            resource: apples,
            fallback_policy: ResourceTextFallbackPolicy::SummaryLabel,
            value_text: "6/7".to_string(),
        };
        let stock_map = HashMap::from([(apples, &stock_view)]);

        let (resolved_icon, text) = resolve_resource_chip(
            HudResourceChip {
                resource: apples,
                fallback_policy: ResourceTextFallbackPolicy::SummaryLabel,
                content: HudResourceChipContent::StockSummaryValue,
            },
            &stock_map,
            &resource_catalog,
            &resource_icons,
        )
        .expect("stock summary chips should resolve when the resource is present");

        assert!(resolved_icon.is_placeholder());
        assert_eq!(
            resolved_icon.image_path(),
            "icons/resources/placeholder.png"
        );
        assert_eq!(text, "Apples 6/7");
    }
}
