mod buttons;
mod chrome;
mod resource_chips;
mod text;

use super::*;

pub use buttons::{
    UiToggleButtonSyncState, refresh_toggle_button_sync_state,
    should_sync_action_card_button_states, should_sync_adjustment_button_states,
    should_sync_toggle_button_states, sync_action_card_button_states,
    sync_adjustment_button_states, sync_toggle_button_states,
};
pub use chrome::{
    should_sync_inspection_panel_chrome, should_sync_season_icon, should_sync_season_progress_bar,
    should_sync_warning_banner, sync_inspection_panel_chrome, sync_season_icon,
    sync_season_progress_bar, sync_warning_banner,
};
pub use resource_chips::{should_sync_resource_chips, sync_resource_chips};
pub use text::{
    should_sync_inspection_title_text_bindings, should_sync_management_adjustment_value_texts,
    should_sync_text_bindings, sync_inspection_title_text_bindings,
    sync_management_adjustment_value_texts, sync_text_bindings,
};

#[cfg(test)]
pub use chrome::inspection_panel_dimensions;

pub fn install_hud_widget_sync(app: &mut App) {
    super::panels::register_sync_widget_families(app.world_mut());
    app.init_resource::<UiToggleButtonSyncState>();
    install_hud_control_sync(app);
    install_hud_management_sync(app);
    install_hud_text_and_resource_sync(app);
    install_hud_inspection_sync(app);
}

fn install_hud_control_sync(app: &mut App) {
    app.add_systems(
        Update,
        (
            refresh_toggle_button_sync_state,
            sync_toggle_button_states.run_if(should_sync_toggle_button_states),
        )
            .chain()
            .in_set(super::HudWidgetSyncFeatureSet::Controls),
    );
}

fn install_hud_management_sync(app: &mut App) {
    app.add_systems(
        Update,
        (
            super::sync_target_summary_document.run_if(super::should_sync_target_summary_document),
            sync_management_adjustment_value_texts
                .run_if(should_sync_management_adjustment_value_texts),
            sync_action_card_button_states.run_if(should_sync_action_card_button_states),
            sync_adjustment_button_states.run_if(should_sync_adjustment_button_states),
        )
            .chain()
            .in_set(super::HudWidgetSyncFeatureSet::ManagementOverlay),
    );
}

fn install_hud_text_and_resource_sync(app: &mut App) {
    app.add_systems(
        Update,
        (
            sync_text_bindings.run_if(should_sync_text_bindings),
            sync_resource_chips.run_if(should_sync_resource_chips),
            sync_warning_banner.run_if(should_sync_warning_banner),
            sync_season_progress_bar.run_if(should_sync_season_progress_bar),
            sync_season_icon.run_if(should_sync_season_icon),
        )
            .chain()
            .in_set(super::HudWidgetSyncFeatureSet::TextAndResources),
    );
}

fn install_hud_inspection_sync(app: &mut App) {
    app.add_systems(
        Update,
        (
            sync_inspection_title_text_bindings.run_if(should_sync_inspection_title_text_bindings),
            super::super::inspection::sync_inspection_document
                .run_if(super::super::inspection::should_sync_inspection_document),
            sync_inspection_panel_chrome.run_if(should_sync_inspection_panel_chrome),
        )
            .chain()
            .in_set(super::HudWidgetSyncFeatureSet::InspectionChrome),
    );
}
