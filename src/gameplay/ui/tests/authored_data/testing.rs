use super::*;
use crate::gameplay::ui::authored_data::assembly::{
    UiAuthoredDataInstalledResources, UiAuthoredDataResourceState,
};

#[test]
fn installer_rejects_partial_ui_authored_state() {
    let mut world = World::new();
    let authored_data = load_test_ui_authored_data_from_assets(&mut world)
        .expect("tests should load authored UI data through the shared surface");
    world.insert_resource(authored_data.theme);

    assert_eq!(
        install_ui_authored_data(&mut world),
        Err(UiAuthoredDataBootstrapError::InvalidInstalledState {
            installed: UiAuthoredDataInstalledResources::UI_THEME,
        })
    );
}

#[test]
fn installer_describes_present_and_missing_resources_for_partial_state() {
    let mut world = World::new();
    let authored_data = load_test_ui_authored_data_from_assets(&mut world)
        .expect("tests should load authored UI data through the shared surface");
    world.insert_resource(authored_data.theme);

    let error = install_ui_authored_data(&mut world)
        .expect_err("partial authored-data installation should stay invalid");

    assert_eq!(
        error.to_string(),
        "invalid UI authored-data installation state: present=[ui_theme], missing=[resource_icon_registry, ui_camera_tuning, management_panel_registry, ui_surface_catalog]"
    );
}

#[test]
fn authored_data_resource_state_accepts_empty_and_complete_installs() {
    assert_eq!(
        UiAuthoredDataResourceState::from_installed_resources(
            UiAuthoredDataInstalledResources::empty()
        )
        .validate(),
        Ok(false)
    );
    assert_eq!(
        UiAuthoredDataResourceState::from_installed_resources(
            UiAuthoredDataInstalledResources::all()
        )
        .validate(),
        Ok(true)
    );
}

#[test]
fn authored_data_resource_state_rejects_partial_installs_with_flag_set() {
    let installed = UiAuthoredDataInstalledResources::RESOURCE_ICON_REGISTRY
        | UiAuthoredDataInstalledResources::UI_THEME;

    assert_eq!(
        UiAuthoredDataResourceState::from_installed_resources(installed).validate(),
        Err(UiAuthoredDataBootstrapError::InvalidInstalledState { installed })
    );
}
