use std::process::{Command, Output};

use serde::Deserialize;

const ENABLE_REMOTE_ENV: &str = "GATHERERS_ENABLE_REMOTE";
const STARTUP_PROBE_STEPS_ENV: &str = "GATHERERS_STARTUP_PROBE_CAPTURE_STEPS";

#[derive(Debug, Deserialize)]
struct RemoteProbeSummary {
    selected_start_variant: String,
    remote_plugin: bool,
    remote_http_plugin: bool,
    remote_methods: Vec<String>,
}

fn startup_probe_command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_startup_contract_probe"));
    command
        .env_remove(ENABLE_REMOTE_ENV)
        .env_remove(STARTUP_PROBE_STEPS_ENV);
    command
}

fn decode_probe_summary(output: Output) -> RemoteProbeSummary {
    assert!(
        output.status.success(),
        "remote startup probe failed\nstatus: {:?}\nstderr:\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout)
        .expect("remote startup probe should print exactly one JSON summary")
}

#[test]
fn startup_remote_enablement_exposes_the_registered_custom_method_set() {
    let summary = decode_probe_summary(
        startup_probe_command()
            .env(ENABLE_REMOTE_ENV, "1")
            .output()
            .expect("startup probe should run"),
    );

    assert_eq!(summary.selected_start_variant, "guided_opening");
    assert!(summary.remote_plugin);
    assert!(summary.remote_http_plugin);

    let expected = [
        "game.advance_time",
        "game.get_exploration_state",
        "game.get_inventory",
        "game.get_settlement",
        "game.queue_building",
        "game.set_debug_vision",
        "game.unlock_tech",
    ];
    for method in expected {
        assert!(
            summary
                .remote_methods
                .iter()
                .any(|candidate| candidate == method),
            "bootstrapped remote app should expose `{method}`; methods: {:?}",
            summary.remote_methods
        );
    }
}
