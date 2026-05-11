use super::*;

#[test]
fn authored_time_controls_drive_button_order_labels_and_hotkeys() {
    let theme = default_ui_theme();

    assert_eq!(
        theme
            .controls
            .time_controls()
            .iter()
            .map(|control| (
                control.command(),
                control.label.as_ref(),
                control.relative_speed()
            ))
            .collect::<Vec<_>>(),
        vec![
            (
                UiLocalCommand::SetSimulationSpeed(
                    UiTimeControlPresetId::from("simulation.pause",)
                ),
                "Pause",
                0.0,
            ),
            (
                UiLocalCommand::SetSimulationSpeed(UiTimeControlPresetId::from("simulation.one")),
                "1x",
                1.0,
            ),
            (
                UiLocalCommand::SetSimulationSpeed(UiTimeControlPresetId::from("simulation.two")),
                "2x",
                2.0,
            ),
            (
                UiLocalCommand::SetSimulationSpeed(UiTimeControlPresetId::from("simulation.four")),
                "4x",
                4.0,
            ),
            (
                UiLocalCommand::SetSimulationSpeed(
                    UiTimeControlPresetId::from("simulation.eight",)
                ),
                "8x",
                8.0,
            ),
            (
                UiLocalCommand::SetSimulationSpeed(UiTimeControlPresetId::from(
                    "simulation.sixteen",
                )),
                "16x",
                16.0,
            ),
            (
                UiLocalCommand::SetSimulationSpeed(UiTimeControlPresetId::from(
                    "simulation.thirty_two",
                )),
                "32x",
                32.0,
            ),
        ]
    );
    assert_eq!(
        theme
            .controls
            .hotkeys()
            .iter()
            .map(|hotkey| (hotkey.command().clone(), hotkey.hotkey()))
            .collect::<Vec<_>>(),
        vec![
            (
                UiCommand::set_simulation_speed(UiTimeControlPresetId::from("simulation.pause")),
                KeyCode::Digit1,
            ),
            (
                UiCommand::set_simulation_speed(UiTimeControlPresetId::from("simulation.one")),
                KeyCode::Digit2,
            ),
            (
                UiCommand::set_simulation_speed(UiTimeControlPresetId::from("simulation.two")),
                KeyCode::Digit3,
            ),
            (
                UiCommand::set_simulation_speed(UiTimeControlPresetId::from("simulation.four")),
                KeyCode::Digit4,
            ),
            (
                UiCommand::set_simulation_speed(UiTimeControlPresetId::from("simulation.eight")),
                KeyCode::Digit5,
            ),
            (
                UiCommand::set_simulation_speed(UiTimeControlPresetId::from("simulation.sixteen")),
                KeyCode::Digit6,
            ),
            (
                UiCommand::set_simulation_speed(UiTimeControlPresetId::from(
                    "simulation.thirty_two"
                )),
                KeyCode::Digit7,
            ),
            (UiCommand::toggle_pause_resume(), KeyCode::Space),
        ]
    );
}

#[test]
fn time_controls_are_hotkey_only_in_the_hud_shell() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);
    let world = app.world_mut();
    let mut query = world.query::<&TimeControlButton>();

    assert_eq!(query.iter(world).count(), 0);
}

#[test]
fn simulation_speed_hotkeys_cover_pause_and_the_full_speed_ladder() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);

    let bindings = app
        .world()
        .resource::<UiTheme>()
        .controls
        .hotkeys()
        .iter()
        .filter_map(|binding| match binding.command() {
            UiCommand::Local(UiLocalCommand::SetSimulationSpeed(preset_id)) => {
                let control = app
                    .world()
                    .resource::<UiTheme>()
                    .controls
                    .time_control(preset_id)
                    .expect("time-control hotkeys should resolve back to authored presets");
                Some((
                    binding.hotkey(),
                    control.preset_id().clone(),
                    control.relative_speed(),
                    control.is_pause(),
                ))
            }
            _ => None,
        })
        .collect::<Vec<_>>();

    for (key, expected_id, expected_speed, expected_pause) in bindings {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(key);
        run_update_step_with_runtime_invariants(&mut app);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();

        let time = app.world().resource::<Time<Virtual>>();
        let active = app
            .world()
            .resource::<UiTheme>()
            .controls
            .selected_time_control(time);
        assert_eq!(active.preset_id(), &expected_id);
        if expected_pause {
            assert!(time.is_paused());
        } else {
            assert!(!time.is_paused());
            assert_scalar_eq(time.relative_speed(), expected_speed);
        }
    }
}

#[test]
fn authored_toggle_pause_hotkey_uses_the_generic_action_pipeline() {
    let mut app = bootstrapped_gameplay_app();
    run_update_step_with_runtime_invariants(&mut app);
    let key = app
        .world()
        .resource::<UiTheme>()
        .controls
        .hotkeys()
        .iter()
        .find(|hotkey| hotkey.command() == &UiCommand::toggle_pause_resume())
        .expect("authored ui theme should expose a toggle pause hotkey")
        .hotkey();

    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(key);
    run_update_step_with_runtime_invariants(&mut app);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(key);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .clear();
    assert!(app.world().resource::<Time<Virtual>>().is_paused());

    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(key);
    run_update_step_with_runtime_invariants(&mut app);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(key);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .clear();

    let time = app.world().resource::<Time<Virtual>>();
    assert!(!time.is_paused());
    assert_scalar_eq(time.relative_speed(), 1.0);
}
