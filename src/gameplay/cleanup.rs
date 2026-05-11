use crate::prelude::*;

/// Small shared helpers for defensive structural cleanup in places where the
/// ownership model already justifies idempotent teardown.
pub fn try_despawn_all(world: &mut World, entities: impl IntoIterator<Item = Entity>) {
    for entity in entities {
        let _ = world.try_despawn(entity);
    }
}

pub fn queue_try_despawn_all(commands: &mut Commands, entities: impl IntoIterator<Item = Entity>) {
    for entity in entities {
        commands.entity(entity).try_despawn();
    }
}

pub fn remove_bundle_if_present<T: Bundle>(world: &mut World, entity: Entity) {
    let Ok(mut entity_mut) = world.get_entity_mut(entity) else {
        return;
    };
    entity_mut.remove::<T>();
}

pub fn queue_remove_bundle_if_present<T: Bundle>(commands: &mut Commands, entity: Entity) {
    commands.entity(entity).try_remove::<T>();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::enable_strict_ecs_error_handler;

    #[derive(Component)]
    struct MarkerA;

    #[derive(Component)]
    struct MarkerB;

    #[derive(Resource)]
    struct CleanupTargets {
        live_bundle: Entity,
        live_without_bundle: Entity,
        stale_bundle: Entity,
        live_despawn: Entity,
        stale_despawn: Entity,
    }

    fn queue_cleanup(mut commands: Commands, targets: Res<CleanupTargets>) {
        queue_remove_bundle_if_present::<(MarkerA, MarkerB)>(&mut commands, targets.live_bundle);
        queue_remove_bundle_if_present::<(MarkerA, MarkerB)>(&mut commands, targets.live_bundle);
        queue_remove_bundle_if_present::<(MarkerA, MarkerB)>(
            &mut commands,
            targets.live_without_bundle,
        );
        queue_remove_bundle_if_present::<(MarkerA, MarkerB)>(&mut commands, targets.stale_bundle);

        queue_try_despawn_all(
            &mut commands,
            [
                targets.live_despawn,
                targets.live_despawn,
                targets.stale_despawn,
            ],
        );
    }

    #[test]
    fn world_cleanup_helpers_are_idempotent_for_stale_entities() {
        let mut world = World::new();

        let live_bundle = world.spawn((MarkerA, MarkerB)).id();
        let live_without_bundle = world.spawn_empty().id();
        let stale_bundle = world.spawn((MarkerA, MarkerB)).id();
        world.despawn(stale_bundle);

        remove_bundle_if_present::<(MarkerA, MarkerB)>(&mut world, live_bundle);
        remove_bundle_if_present::<(MarkerA, MarkerB)>(&mut world, live_bundle);
        remove_bundle_if_present::<(MarkerA, MarkerB)>(&mut world, live_without_bundle);
        remove_bundle_if_present::<(MarkerA, MarkerB)>(&mut world, stale_bundle);

        assert!(world.get::<MarkerA>(live_bundle).is_none());
        assert!(world.get::<MarkerB>(live_bundle).is_none());
        assert!(world.entities().contains(live_without_bundle));

        let live_despawn = world.spawn_empty().id();
        let stale_despawn = world.spawn_empty().id();
        world.despawn(stale_despawn);

        try_despawn_all(&mut world, [live_despawn, live_despawn, stale_despawn]);

        assert!(!world.entities().contains(live_despawn));
    }

    #[test]
    fn queued_cleanup_helpers_are_idempotent_under_strict_error_handler() {
        let mut app = App::new();
        enable_strict_ecs_error_handler(&mut app);

        let live_bundle = app.world_mut().spawn((MarkerA, MarkerB)).id();
        let live_without_bundle = app.world_mut().spawn_empty().id();
        let stale_bundle = app.world_mut().spawn((MarkerA, MarkerB)).id();
        app.world_mut().despawn(stale_bundle);

        let live_despawn = app.world_mut().spawn_empty().id();
        let stale_despawn = app.world_mut().spawn_empty().id();
        app.world_mut().despawn(stale_despawn);

        app.insert_resource(CleanupTargets {
            live_bundle,
            live_without_bundle,
            stale_bundle,
            live_despawn,
            stale_despawn,
        });
        app.add_systems(Update, queue_cleanup);

        app.update();

        assert!(app.world().get::<MarkerA>(live_bundle).is_none());
        assert!(app.world().get::<MarkerB>(live_bundle).is_none());
        assert!(app.world().entities().contains(live_without_bundle));
        assert!(!app.world().entities().contains(live_despawn));
    }
}
