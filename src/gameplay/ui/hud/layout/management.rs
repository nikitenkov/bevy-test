use super::super::super::styling::{accented_panel_bundle, framed_column_node};
use super::super::*;
use super::surface::{SurfaceHeader, SurfaceScroll, UiSurfaceLayoutDeps, spawn_ui_surface};

pub fn sync_active_management_overlay(
    commands: &mut Commands,
    overlay_host: Entity,
    panel_state: &ManagementPanelState,
    deps: UiSurfaceLayoutDeps<'_>,
    overlays: &Query<(Entity, &ManagementOverlayRoot)>,
) {
    // The persistent overlay host owns this helper subtree. This sync only
    // reconciles which single overlay root should live under that host for the
    // current panel state.
    let desired_panel = panel_state
        .active_panel()
        .and_then(|panel_id| deps.management_panels.panel(panel_id));

    debug_assert!(
        overlays.iter().count() <= 1,
        "expected at most one ManagementOverlayRoot under the persistent host"
    );

    let current_overlay = overlays.iter().next();
    if let Some((entity, overlay)) = current_overlay {
        let should_keep = desired_panel
            .map(|panel| overlay.0 == panel.id)
            .unwrap_or(false);
        if should_keep {
            return;
        }
        commands.entity(entity).despawn();
    }

    let Some(panel) = desired_panel else {
        return;
    };

    spawn_management_overlay(commands, overlay_host, panel, deps);
}

fn spawn_management_overlay(
    commands: &mut Commands,
    root: Entity,
    panel: &ManagementPanelDefinition,
    deps: UiSurfaceLayoutDeps<'_>,
) {
    let panel_name_stem = panel.title.replace(' ', "");
    let overlay = deps.theme.shell.management_overlay();
    let surface = deps
        .ui_surfaces
        .surface(&panel.surface_id)
        .expect("ui authored-data bootstrap should validate management overlay surface ids");
    let overlay_height = surface
        .overlay_height()
        .expect("management overlay surfaces should declare overlay_height");

    commands.entity(root).with_children(|root| {
        root.spawn((
            Name::new(format!("{}OverlayLayer", panel_name_stem)),
            ManagementOverlayRoot(panel.id.clone()),
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                top: px(deps.theme.shell.management_overlay_top()),
                left: px(0.0),
                right: px(0.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::FlexStart,
                ..default()
            },
        ))
        .with_children(|overlay_layer| {
            let title = panel.overlay_title();
            let binding = panel
                .header
                .title_binding
                .clone()
                .map(|binding_id| (binding_id, title.clone()));

            spawn_ui_surface(
                overlay_layer,
                format!("{}OverlayPanel", panel_name_stem),
                accented_panel_bundle(
                    deps.theme,
                    Node {
                        width: px(overlay.width),
                        height: px(overlay_height),
                        ..framed_column_node(
                            deps.theme,
                            UiRect::all(px(overlay.padding)),
                            overlay.row_gap,
                        )
                    },
                ),
                Some(SurfaceHeader {
                    title,
                    title_size: overlay.title_size,
                    binding,
                    has_close_button: true,
                }),
                Some(SurfaceScroll {
                    padding: UiRect::right(px(overlay.body_padding_right)),
                    row_gap: overlay.body_row_gap,
                }),
                surface.widgets(),
                deps,
            );
        });
    });
}
