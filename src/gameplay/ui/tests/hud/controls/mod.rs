use super::super::presentation::startup_window_position;
use super::*;

fn text_binding_count(world: &mut World, binding: &str) -> usize {
    world
        .query::<&UiTextBinding>()
        .iter(world)
        .filter(|current| current.id.as_ref() == binding)
        .count()
}

fn background_for_hud_action_tone(
    theme: &UiTheme,
    tone: crate::gameplay::read_model::hud::HudActionTone,
) -> Color {
    match tone {
        crate::gameplay::read_model::hud::HudActionTone::Disabled => theme.buttons.locked,
        crate::gameplay::read_model::hud::HudActionTone::Neutral => theme.buttons.idle,
        crate::gameplay::read_model::hud::HudActionTone::Active
        | crate::gameplay::read_model::hud::HudActionTone::Completed => theme.buttons.active,
        crate::gameplay::read_model::hud::HudActionTone::Recommended => theme.buttons.recommended,
    }
}

fn management_action_count(
    world: &mut World,
    expected: impl Fn(&ManagementActionDescriptor) -> bool,
) -> usize {
    let registry = world.resource::<ManagementPanelRegistry>().clone();

    world
        .query::<&ManagementActionButton>()
        .iter(world)
        .filter_map(|button| registry.action(&button.0))
        .filter(|action| expected(action))
        .count()
}

fn collect_widget_ids<'a>(
    widgets: &'a [ManagementPanelWidgetDescriptor],
    output: &mut Vec<(&'a str, &'a str)>,
) {
    for widget in widgets {
        output.push((widget.family_id.as_str(), widget.widget_id.as_str()));
        collect_widget_ids(widget.children(), output);
    }
}

fn nth_action_catalog<'a>(
    widgets: &'a [ManagementPanelWidgetDescriptor],
    index: &mut usize,
) -> Option<&'a ManagementActionCatalogWidgetDescriptor> {
    for widget in widgets {
        if let Some(catalog) = widget.action_catalog() {
            if *index == 0 {
                return Some(catalog);
            }
            *index -= 1;
        }
        if let Some(catalog) = nth_action_catalog(widget.children(), index) {
            return Some(catalog);
        }
    }
    None
}

mod action_routing;
mod launcher_behavior;
mod panel_registry;
mod time_controls;
