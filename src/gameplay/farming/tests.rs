use std::time::Duration;

use super::FarmingPlugin;
use crate::gameplay::configure_gameplay_schedule;
use crate::gameplay::testing::runtime::{TestAppBuilder, run_fixed_steps};

#[test]
fn farming_plugin_is_inert_in_an_empty_world() {
    let mut app = TestAppBuilder::new()
        .with_minimal_plugins()
        .with_default_test_fixed_timestep()
        .with_default_test_game_time()
        .build();
    configure_gameplay_schedule(&mut app);
    app.add_plugins(FarmingPlugin);

    let registered_entity_count = app.world().entities().len();

    app.update();
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(app.world().entities().len(), registered_entity_count);
}
