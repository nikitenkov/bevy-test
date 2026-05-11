use super::super::*;
use crate::gameplay::settlement::SettlementPlugin;
use crate::gameplay::testing::harness::ScheduledAppBuilder;
use crate::gameplay::testing::runtime::{TestAppBuilder, bootstrapped_gameplay_app};
use crate::gameplay::world::WorldPlugin;

pub fn isolated_construction_app() -> App {
    let mut app = TestAppBuilder::new()
        .with_minimal_plugins()
        .with_plugins(super::super::super::runtime::IsolatedConstructionPlugin)
        .build();
    enable_strict_ecs_error_handler(&mut app);
    app
}

pub fn scheduled_construction_app() -> App {
    let mut app = ScheduledAppBuilder::new()
        .with_plugins((WorldPlugin, SettlementPlugin, ConstructionPlugin))
        .build();
    enable_strict_ecs_error_handler(&mut app);
    app
}

pub fn bootstrapped_construction_app() -> App {
    let mut app = bootstrapped_gameplay_app();
    enable_strict_ecs_error_handler(&mut app);
    super::ensure_construction_catalog_resource(app.world_mut());
    app
}
