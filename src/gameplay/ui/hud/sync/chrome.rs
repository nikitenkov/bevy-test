use super::super::super::styling::themed_banner_palette;
use super::super::*;
use crate::gameplay::read_model::UiFrameReadModel;
use crate::gameplay::read_model::hud::collect_warning_banner_view;
use crate::gameplay::ui::inspection::InspectionHudView;
#[cfg(test)]
use crate::gameplay::ui::inspection::InspectionPanelChrome;
use crate::gameplay::ui::read_model::{NewWidgets, UiFramePresentationDirty};
use crate::gameplay::ui::types::theme::inspection_panel_layout;

pub fn sync_inspection_panel_chrome(
    view: Res<InspectionHudView>,
    ui_theme: Res<UiTheme>,
    mut panels: Query<
        (&mut Node, &mut BackgroundColor, &mut BorderColor),
        With<InspectionPanelRoot>,
    >,
    mut fonts: Query<&mut TextFont, With<InspectionTitleTextBindingWidget>>,
) {
    let layout = inspection_panel_layout(&ui_theme, view.panel.chrome);

    for (mut node, mut background, mut border) in &mut panels {
        node.width = px(layout.width);
        node.height = px(layout.height);
        node.padding = UiRect::all(px(layout.padding));
        node.row_gap = px(layout.row_gap);
        node.overflow = if layout.scrollable {
            Overflow::scroll_y()
        } else {
            Overflow::clip()
        };
        *background = BackgroundColor(layout.background);
        *border = BorderColor::all(layout.border);
    }

    for mut font in &mut fonts {
        font.font_size = layout.title_size;
    }
}

pub fn should_sync_inspection_panel_chrome(
    view: Res<InspectionHudView>,
    new_panels: NewWidgets<InspectionPanelRoot>,
) -> bool {
    view.is_changed() || new_panels.any()
}

#[cfg(test)]
pub fn inspection_panel_dimensions(theme: &UiTheme, chrome: InspectionPanelChrome) -> (f32, f32) {
    let layout = inspection_panel_layout(theme, chrome);
    (layout.width, layout.height)
}

pub fn sync_warning_banner(
    frame: Res<UiFrameReadModel>,
    ui_theme: Res<UiTheme>,
    mut banners: Query<
        (&mut BackgroundColor, &mut BorderColor, Option<&Children>),
        With<WarningBanner>,
    >,
    mut text_colors: Query<&mut TextColor>,
) {
    let warning_tone = collect_warning_banner_view(&frame.diagnostics).tone();
    let palette = themed_banner_palette(&ui_theme, warning_tone);

    for (mut banner_background, mut banner_border, children) in &mut banners {
        *banner_background = BackgroundColor(palette.background);
        *banner_border = BorderColor::all(palette.border);

        let Some(children) = children else {
            continue;
        };
        for child in children.iter() {
            if let Ok(mut text_color) = text_colors.get_mut(child) {
                *text_color = TextColor(palette.text);
            }
        }
    }
}

pub fn should_sync_warning_banner(
    dirty: Res<UiFramePresentationDirty>,
    new_banners: NewWidgets<WarningBanner>,
) -> bool {
    dirty.contains(UiFramePresentationDirty::DIAGNOSTICS) || new_banners.any()
}

pub fn sync_season_progress_bar(
    frame: Res<UiFrameReadModel>,
    mut fills: Query<&mut Node, With<SeasonProgressFill>>,
) {
    let fill_width = percent((frame.game_time.season_progress() * 100.0).clamp(0.0, 100.0));
    for mut node in &mut fills {
        node.width = fill_width;
    }
}

pub fn should_sync_season_progress_bar(
    dirty: Res<UiFramePresentationDirty>,
    new_fills: NewWidgets<SeasonProgressFill>,
) -> bool {
    dirty.contains(UiFramePresentationDirty::GAME_TIME) || new_fills.any()
}

pub fn sync_season_icon(
    frame: Res<UiFrameReadModel>,
    asset_server: Res<AssetServer>,
    mut icons: Query<&mut ImageNode, With<HudSeasonIcon>>,
) {
    let season = frame.game_time.season();
    let season_name: &str = season.into();
    let image_path = format!("icons/seasons/{}.png", season_name.to_lowercase());
    let next_image = asset_server.load(image_path);

    for mut image in &mut icons {
        if image.image != next_image {
            image.image = next_image.clone();
        }
        image.color = Color::WHITE;
    }
}

pub fn should_sync_season_icon(
    dirty: Res<UiFramePresentationDirty>,
    new_icons: NewWidgets<HudSeasonIcon>,
) -> bool {
    dirty.contains(UiFramePresentationDirty::GAME_TIME) || new_icons.any()
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn warning_banner_sync_condition_requires_diagnostics_dirty_or_new_widgets() {
        let mut world = World::new();
        world.insert_resource(UiFramePresentationDirty::default());
        world.spawn(WarningBanner);
        let mut state =
            SystemState::<(Res<UiFramePresentationDirty>, NewWidgets<WarningBanner>)>::new(
                &mut world,
            );

        {
            let (dirty, new_banners) = state.get(&world);
            assert!(should_sync_warning_banner(dirty, new_banners));
        }
        state.apply(&mut world);

        world.clear_trackers();

        {
            let (dirty, new_banners) = state.get(&world);
            assert!(!should_sync_warning_banner(dirty, new_banners));
        }

        world
            .resource_mut::<UiFramePresentationDirty>()
            .insert(UiFramePresentationDirty::DIAGNOSTICS);

        let (dirty, new_banners) = state.get(&world);
        assert!(should_sync_warning_banner(dirty, new_banners));
    }

    #[test]
    fn season_progress_sync_condition_requires_game_time_dirty_or_new_widgets() {
        let mut world = World::new();
        world.insert_resource(UiFramePresentationDirty::default());
        world.spawn(SeasonProgressFill);
        let mut state = SystemState::<(
            Res<UiFramePresentationDirty>,
            NewWidgets<SeasonProgressFill>,
        )>::new(&mut world);

        {
            let (dirty, new_fills) = state.get(&world);
            assert!(should_sync_season_progress_bar(dirty, new_fills));
        }
        state.apply(&mut world);

        world.clear_trackers();

        {
            let (dirty, new_fills) = state.get(&world);
            assert!(!should_sync_season_progress_bar(dirty, new_fills));
        }

        world
            .resource_mut::<UiFramePresentationDirty>()
            .insert(UiFramePresentationDirty::GAME_TIME);

        let (dirty, new_fills) = state.get(&world);
        assert!(should_sync_season_progress_bar(dirty, new_fills));
    }

    #[test]
    fn season_icon_sync_condition_requires_game_time_dirty_or_new_widgets() {
        let mut world = World::new();
        world.insert_resource(UiFramePresentationDirty::default());
        world.spawn(HudSeasonIcon);
        let mut state =
            SystemState::<(Res<UiFramePresentationDirty>, NewWidgets<HudSeasonIcon>)>::new(
                &mut world,
            );

        {
            let (dirty, new_icons) = state.get(&world);
            assert!(should_sync_season_icon(dirty, new_icons));
        }
        state.apply(&mut world);

        world.clear_trackers();

        {
            let (dirty, new_icons) = state.get(&world);
            assert!(!should_sync_season_icon(dirty, new_icons));
        }

        world
            .resource_mut::<UiFramePresentationDirty>()
            .insert(UiFramePresentationDirty::GAME_TIME);

        let (dirty, new_icons) = state.get(&world);
        assert!(should_sync_season_icon(dirty, new_icons));
    }

    #[test]
    fn inspection_panel_chrome_sync_condition_requires_view_changes_or_new_panels() {
        let mut world = World::new();
        world.insert_resource(InspectionHudView::default());
        world.spawn(InspectionPanelRoot);
        let mut state =
            SystemState::<(Res<InspectionHudView>, NewWidgets<InspectionPanelRoot>)>::new(
                &mut world,
            );

        {
            let (view, new_panels) = state.get(&world);
            assert!(should_sync_inspection_panel_chrome(view, new_panels));
        }
        state.apply(&mut world);

        world.clear_trackers();

        {
            let (view, new_panels) = state.get(&world);
            assert!(!should_sync_inspection_panel_chrome(view, new_panels));
        }

        world.resource_mut::<InspectionHudView>().panel.chrome = InspectionPanelChrome::Selected;

        let (view, new_panels) = state.get(&world);
        assert!(should_sync_inspection_panel_chrome(view, new_panels));
    }
}
