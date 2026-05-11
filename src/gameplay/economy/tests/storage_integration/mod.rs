use std::time::Duration;

mod commands;
mod context;
mod membership;
mod summary;

use crate::gameplay::economy::settlement_aggregation::SettlementStorageContext;
use crate::gameplay::economy::test_support::test_id;
use crate::gameplay::testing::runtime::{run_fixed_steps, run_update_step};
use crate::prelude::*;

#[derive(Component)]
struct DespawnOnUpdate;

fn despawn_marked_entities(mut commands: Commands, query: Query<Entity, With<DespawnOnUpdate>>) {
    for entity in &query {
        commands.entity(entity).despawn();
    }
}

#[derive(Component)]
struct TransferToSettlement(Entity);

fn transfer_marked_entities(mut commands: Commands, query: Query<(Entity, &TransferToSettlement)>) {
    for (entity, target) in &query {
        commands
            .entity(entity)
            .insert(BelongsToSettlement(target.0))
            .remove::<TransferToSettlement>();
    }
}

fn storage_integration_app() -> App {
    let mut app = App::new();
    enable_strict_ecs_error_handler(&mut app);
    app.add_plugins(MinimalPlugins);
    app.add_plugins(crate::gameplay::settlement::SettlementPlugin);
    app.add_plugins(crate::gameplay::economy::EconomyPlugin);
    app.init_resource::<GameTime>();
    app
}

fn run_storage_integration_step(app: &mut App) {
    run_update_step(app);
    run_fixed_steps(app, 1, Duration::from_secs(1));
}
