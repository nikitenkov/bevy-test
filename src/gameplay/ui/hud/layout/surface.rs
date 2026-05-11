use super::super::super::styling::{
    button_text, column_node, panel_header_node, panel_title_bundle, scrollable_hud_column_bundle,
    square_button_node,
};
use super::super::*;
use std::borrow::Cow;

#[derive(Clone, Copy)]
pub struct UiSurfaceLayoutDeps<'a> {
    pub ui_surfaces: &'a UiSurfaceCatalog,
    pub management_panels: &'a ManagementPanelRegistry,
    pub management_widget_families: &'a ManagementWidgetFamilyRegistry,
    pub management_adjustments: &'a ManagementAdjustmentRegistry,
    pub resource_catalog: &'a crate::gameplay::economy::ResourceCatalog,
    pub resource_presentation_catalog: &'a crate::gameplay::catalog::ResourcePresentationCatalog,
    pub theme: &'a UiTheme,
}

pub struct SurfaceHeader {
    pub title: String,
    pub title_size: f32,
    pub binding: Option<(UiTextBindingId, String)>,
    pub has_close_button: bool,
}

pub struct SurfaceScroll {
    pub padding: UiRect,
    pub row_gap: f32,
}

pub fn spawn_ui_surface<B: Bundle>(
    parent: &mut RelatedSpawnerCommands<ChildOf>,
    name: impl Into<Cow<'static, str>>,
    panel_bundle: B,
    header: Option<SurfaceHeader>,
    scroll: Option<SurfaceScroll>,
    widgets: &[ManagementPanelWidgetDescriptor],
    deps: UiSurfaceLayoutDeps<'_>,
) {
    parent
        .spawn((Name::new(name.into()), panel_bundle))
        .with_children(|panel_root| {
            if let Some(h) = header {
                panel_root
                    .spawn(panel_header_node())
                    .with_children(|header_root| {
                        if let Some((binding_id, default_text)) = h.binding {
                            let binding = UiTextBinding::with_default(binding_id, default_text);
                            let mut title = header_root.spawn((
                                Text::new(h.title),
                                binding.clone(),
                                panel_title_bundle(deps.theme, h.title_size),
                            ));
                            if is_inspection_title_text_binding(&binding.id) {
                                title.insert(InspectionTitleTextBindingWidget);
                            } else {
                                title.insert(HudTextBindingWidget);
                            }
                        } else {
                            header_root.spawn((
                                Text::new(h.title),
                                panel_title_bundle(deps.theme, h.title_size),
                            ));
                        }

                        if h.has_close_button {
                            header_root
                                .spawn((
                                    square_button_node(deps.theme),
                                    ManagementOverlayCloseButton,
                                    UiActionTrigger::close_management_panel(),
                                    children![button_text(deps.theme, "x")],
                                ))
                                .observe(super::super::interactions::on_ui_action_press);
                        }
                    });
            }

            if let Some(s) = scroll {
                panel_root
                    .spawn(scrollable_hud_column_bundle(Node {
                        width: percent(100),
                        min_height: px(0.0),
                        flex_grow: 1.0,
                        padding: s.padding,
                        overflow: Overflow::scroll_y(),
                        ..column_node(s.row_gap)
                    }))
                    .with_children(|body| {
                        spawn_authored_widgets(body, widgets, deps);
                    });
            } else {
                spawn_authored_widgets(panel_root, widgets, deps);
            }
        });
}

fn spawn_authored_widgets(
    body: &mut RelatedSpawnerCommands<ChildOf>,
    widgets: &[ManagementPanelWidgetDescriptor],
    deps: UiSurfaceLayoutDeps<'_>,
) {
    for widget in widgets {
        deps.management_widget_families.spawn_widget(
            body,
            widget,
            ManagementWidgetSpawnDeps {
                widget_families: deps.management_widget_families,
                management_panels: deps.management_panels,
                management_adjustments: deps.management_adjustments,
                resource_catalog: deps.resource_catalog,
                resource_presentation_catalog: deps.resource_presentation_catalog,
                theme: deps.theme,
            },
        );
    }
}
