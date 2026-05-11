use crate::prelude::*;

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DepletableStorage;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EconomyStorageCleanupSet;

pub fn build_storage_cleanup_runtime(app: &mut App) {
    app.add_systems(
        Update,
        despawn_depleted_storage
            .in_set(EconomyStorageCleanupSet)
            .after(GameplayFrameSet::EconomyBridge),
    );
}

fn despawn_depleted_storage(
    mut commands: Commands,
    query: Query<(Entity, &Inventory, Option<&TargetedByReservations>), With<DepletableStorage>>,
) {
    for (entity, inventory, reservations) in &query {
        if inventory.is_empty() && reservations.is_none_or(|r| r.iter().next().is_none()) {
            commands.entity(entity).despawn();
        }
    }
}
