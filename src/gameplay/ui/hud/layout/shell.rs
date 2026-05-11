use super::super::super::styling::{
    framed_column_node, overlay_panel_bundle, panel_bundle, scrollable_hud_column_bundle,
};
use super::super::*;
use super::surface::{UiSurfaceLayoutDeps, spawn_ui_surface};
use crate::gameplay::ui::inspection::InspectionPanelChrome;
use crate::gameplay::ui::types::theme::inspection_panel_layout;

#[derive(Clone, Copy)]
enum ShellSlotContentPolicy {
    Required,
    Optional,
}

pub fn spawn_ui_root(
    mut commands: Commands,
    existing_root: Option<Single<Entity, With<UiRoot>>>,
    deps: UiSurfaceLayoutDeps<'_>,
) {
    if existing_root.is_some() {
        return;
    }
    commands
        .spawn((
            Name::new("UiRoot"),
            UiRoot,
            Node {
                width: percent(100),
                height: percent(100),
                ..default()
            },
        ))
        .with_children(|root| {
            spawn_top_bar(root, deps);
            spawn_root_shell_slot(root, HudShellSlotId::SummaryFooter, deps);
            spawn_root_shell_slot(root, HudShellSlotId::ManagementLauncher, deps);
            spawn_management_overlay_host(root);
            spawn_root_shell_slot(root, HudShellSlotId::Inspection, deps);
        });
}

fn spawn_management_overlay_host(root: &mut RelatedSpawnerCommands<ChildOf>) {
    root.spawn((
        Name::new("ManagementOverlayHost"),
        ManagementOverlayHost,
        Pickable::IGNORE,
        Node {
            position_type: PositionType::Absolute,
            top: px(0.0),
            left: px(0.0),
            right: px(0.0),
            bottom: px(0.0),
            ..default()
        },
    ));
}

fn spawn_top_bar(root: &mut RelatedSpawnerCommands<ChildOf>, deps: UiSurfaceLayoutDeps<'_>) {
    let top_bar = deps.theme.shell.top_bar();
    root.spawn((
        Name::new("TopBar"),
        Node {
            position_type: PositionType::Absolute,
            top: px(deps.theme.shell.outer_margin),
            left: px(deps.theme.shell.outer_margin),
            right: px(deps.theme.shell.outer_margin),
            height: px(top_bar.height - deps.theme.shell.outer_margin),
            column_gap: px(deps.theme.shell.panel_gap),
            align_items: AlignItems::Stretch,
            ..default()
        },
    ))
    .with_children(|panel| {
        for slot in [
            HudShellSlotId::Summary,
            HudShellSlotId::Season,
            HudShellSlotId::Time,
        ] {
            spawn_top_bar_slot(panel, slot, deps);
        }
    });
}

fn spawn_top_bar_slot(
    top_bar: &mut RelatedSpawnerCommands<ChildOf>,
    slot: HudShellSlotId,
    deps: UiSurfaceLayoutDeps<'_>,
) {
    match slot {
        HudShellSlotId::Summary => {
            let summary = deps.theme.shell.top_bar().summary;
            spawn_shell_slot(
                top_bar,
                slot,
                "SummaryPanel",
                panel_bundle(
                    deps.theme,
                    Node {
                        flex_grow: 1.0,
                        min_width: px(summary.min_width),
                        height: percent(100),
                        justify_content: JustifyContent::Center,
                        overflow: Overflow::clip(),
                        ..framed_column_node(
                            deps.theme,
                            UiRect::axes(px(summary.padding.x), px(summary.padding.y)),
                            summary.row_gap,
                        )
                    },
                ),
                ShellSlotContentPolicy::Required,
                deps,
            );
        }
        HudShellSlotId::Season => {
            let season = deps.theme.shell.top_bar().season;
            spawn_shell_slot(
                top_bar,
                slot,
                "SeasonPanel",
                panel_bundle(
                    deps.theme,
                    Node {
                        width: px(season.width),
                        min_width: px(season.width),
                        height: percent(100),
                        justify_content: JustifyContent::FlexStart,
                        ..framed_column_node(
                            deps.theme,
                            UiRect::axes(px(season.padding.x), px(season.padding.y)),
                            season.row_gap,
                        )
                    },
                ),
                ShellSlotContentPolicy::Required,
                deps,
            );
        }
        HudShellSlotId::Time => {
            let time = deps.theme.shell.top_bar().time;
            spawn_shell_slot(
                top_bar,
                slot,
                "TimePanel",
                panel_bundle(
                    deps.theme,
                    Node {
                        width: px(time.width),
                        min_width: px(time.width),
                        height: percent(100),
                        padding: UiRect::axes(px(time.padding.x), px(time.padding.y)),
                        border: UiRect::all(px(deps
                            .theme
                            .common_controls
                            .border_widths
                            .panel_frame)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                ),
                ShellSlotContentPolicy::Optional,
                deps,
            );
        }
        HudShellSlotId::ManagementLauncher
        | HudShellSlotId::Inspection
        | HudShellSlotId::SummaryFooter => {}
    }
}

fn spawn_root_shell_slot(
    root: &mut RelatedSpawnerCommands<ChildOf>,
    slot: HudShellSlotId,
    deps: UiSurfaceLayoutDeps<'_>,
) {
    match slot {
        HudShellSlotId::ManagementLauncher => {
            let launcher_style = deps.theme.shell.management_launcher();
            spawn_shell_slot(
                root,
                slot,
                "ManagementLauncher",
                (
                    ManagementLauncherRoot,
                    overlay_panel_bundle(
                        deps.theme,
                        Node {
                            position_type: PositionType::Absolute,
                            top: px(deps.theme.shell.management_launcher_top()),
                            left: px(deps.theme.shell.outer_margin),
                            width: px(launcher_style.width),
                            ..framed_column_node(
                                deps.theme,
                                UiRect::all(px(launcher_style.padding)),
                                launcher_style.item_gap,
                            )
                        },
                    ),
                ),
                ShellSlotContentPolicy::Required,
                deps,
            );
        }
        HudShellSlotId::SummaryFooter => {
            let footer = deps.theme.shell.summary_footer();
            spawn_shell_slot(
                root,
                slot,
                "SummaryFooterPanel",
                overlay_panel_bundle(
                    deps.theme,
                    Node {
                        position_type: PositionType::Absolute,
                        bottom: px(deps.theme.shell.outer_margin),
                        left: px(deps.theme.shell.outer_margin),
                        width: px(footer.width),
                        ..framed_column_node(
                            deps.theme,
                            UiRect::all(px(footer.padding)),
                            footer.row_gap,
                        )
                    },
                ),
                ShellSlotContentPolicy::Required,
                deps,
            );
        }
        HudShellSlotId::Inspection => {
            let layout = inspection_panel_layout(deps.theme, InspectionPanelChrome::Idle);
            spawn_shell_slot(
                root,
                slot,
                "InspectionPanel",
                (
                    InspectionPanelRoot,
                    scrollable_hud_column_bundle(Node {
                        position_type: PositionType::Absolute,
                        top: px(deps.theme.shell.inspection_panel_top()),
                        right: px(deps.theme.shell.outer_margin),
                        width: px(layout.width),
                        height: px(layout.height),
                        overflow: Overflow::clip(),
                        ..framed_column_node(
                            deps.theme,
                            UiRect::all(px(layout.padding)),
                            layout.row_gap,
                        )
                    }),
                    BackgroundColor(layout.background),
                    BorderColor::all(layout.border),
                ),
                ShellSlotContentPolicy::Required,
                deps,
            );
        }
        HudShellSlotId::Summary | HudShellSlotId::Season | HudShellSlotId::Time => {}
    }
}

fn spawn_shell_slot<B: Bundle>(
    parent: &mut RelatedSpawnerCommands<ChildOf>,
    slot: HudShellSlotId,
    name: &'static str,
    bundle: B,
    content_policy: ShellSlotContentPolicy,
    deps: UiSurfaceLayoutDeps<'_>,
) {
    let Some(widgets) = shell_slot_widgets(deps.ui_surfaces, slot, content_policy) else {
        return;
    };
    spawn_ui_surface(parent, name, bundle, None, None, widgets, deps);
}

fn shell_slot_widgets(
    surfaces: &UiSurfaceCatalog,
    slot: HudShellSlotId,
    content_policy: ShellSlotContentPolicy,
) -> Option<&[ManagementPanelWidgetDescriptor]> {
    let Some(widgets) = surfaces.hud_shell_widgets(slot) else {
        if matches!(content_policy, ShellSlotContentPolicy::Required) {
            error!("required HUD shell slot `{slot}` missing from compiled UI surface catalog");
        }
        return None;
    };

    if widgets.is_empty() && matches!(content_policy, ShellSlotContentPolicy::Optional) {
        return None;
    }

    Some(widgets)
}
