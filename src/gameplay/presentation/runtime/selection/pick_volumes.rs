use super::*;

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct PickVolumeTarget {
    pub elevation: f32,
    pub padding: Vec3,
    pub priority: WorldSelectionPriority,
}

#[derive(SystemParam)]
pub struct SelectionPickVolumeOwnerQueries<'w, 's> {
    exploration: Option<Res<'w, crate::gameplay::world::WorldExplorationState>>,
    exploration_mode: Option<Res<'w, crate::gameplay::world::ExplorationPresentationMode>>,
    citizens: Query<'w, 's, (Entity, &'static Transform, &'static PickVolumeTarget), With<Citizen>>,
    wildlife: Query<
        'w,
        's,
        (
            Entity,
            &'static Transform,
            &'static PickVolumeTarget,
            Option<&'static GridPosition>,
        ),
        With<Wildlife>,
    >,
    buildings: Query<
        'w,
        's,
        (Entity, &'static Transform, &'static PickVolumeTarget),
        Or<(With<Building>, With<BuildingPlaceholder>)>,
    >,
    construction_sites: Query<
        'w,
        's,
        (Entity, &'static Transform, &'static PickVolumeTarget),
        With<ConstructionSite>,
    >,
    starter_stashes:
        Query<'w, 's, (Entity, &'static Transform, &'static PickVolumeTarget), With<StarterStash>>,
    resource_nodes: Query<
        'w,
        's,
        (
            Entity,
            &'static Transform,
            &'static PickVolumeTarget,
            &'static GridPosition,
        ),
        With<ResourceNode>,
    >,
    fields: Query<
        'w,
        's,
        (Entity, &'static Transform, &'static PickVolumeTarget),
        With<CultivatedField>,
    >,
    jobs: Query<
        'w,
        's,
        (Entity, &'static Transform, &'static PickVolumeTarget),
        With<crate::gameplay::settlement::SettlementJob>,
    >,
}

impl SelectionPickVolumeOwnerQueries<'_, '_> {
    fn for_each(&self, mut visit: impl FnMut(Entity, Transform, PickVolumeTarget)) {
        let exploration = self
            .exploration
            .as_deref()
            .map(crate::gameplay::world::WorldExplorationRead::from_state);
        let mode = self
            .exploration_mode
            .as_deref()
            .copied()
            .unwrap_or_default();
        for (entity, transform, pick_volume) in self.citizens.iter() {
            visit(entity, *transform, *pick_volume);
        }
        for (entity, transform, pick_volume, grid_position) in self.wildlife.iter() {
            if exploration.is_some_and(|exploration| {
                matches!(
                    mode,
                    crate::gameplay::world::ExplorationPresentationMode::Normal
                ) && !grid_position
                    .copied()
                    .is_none_or(|position| exploration.dynamic_entity_is_visible(position))
            }) {
                continue;
            }
            visit(entity, *transform, *pick_volume);
        }
        for (entity, transform, pick_volume) in self.buildings.iter() {
            visit(entity, *transform, *pick_volume);
        }
        for (entity, transform, pick_volume) in self.construction_sites.iter() {
            visit(entity, *transform, *pick_volume);
        }
        for (entity, transform, pick_volume) in self.starter_stashes.iter() {
            visit(entity, *transform, *pick_volume);
        }
        for (entity, transform, pick_volume, position) in self.resource_nodes.iter() {
            if exploration.is_some_and(|exploration| {
                matches!(
                    mode,
                    crate::gameplay::world::ExplorationPresentationMode::Normal
                ) && !exploration.static_source_is_known(*position)
            }) {
                continue;
            }
            visit(entity, *transform, *pick_volume);
        }
        for (entity, transform, pick_volume) in self.fields.iter() {
            visit(entity, *transform, *pick_volume);
        }
        for (entity, transform, pick_volume) in self.jobs.iter() {
            visit(entity, *transform, *pick_volume);
        }
    }
}

pub fn sync_selection_pick_volumes(
    mut commands: Commands,
    assets: Res<PlaceholderAssets>,
    owners: SelectionPickVolumeOwnerQueries,
    changed_owners: Query<Entity, Or<(Changed<Transform>, Changed<PickVolumeTarget>)>>,
    volumes_query: Query<(
        Entity,
        &WorldSelectionPickVolume,
        Option<&Transform>,
        Option<&WorldSelectionPickTarget>,
    )>,
) {
    // Pick volumes are derived helpers keyed by their gameplay owner. This sync
    // is the single authority for creating, updating, and removing them so owner
    // transitions do not need their own duplicate teardown paths.
    let mut existing = volumes_query
        .iter()
        .map(|(entity, volume, transform, target)| {
            (volume.owner, (entity, transform.copied(), target.copied()))
        })
        .collect::<HashMap<_, _>>();

    owners.for_each(|owner, transform, pick_volume| {
        let desired_transform = pick_volume_transform(transform, pick_volume);
        let desired_target = selection_target(owner, pick_volume.priority);

        if let Some((entity, current_transform, current_target)) = existing.remove(&owner) {
            let needs_refresh = current_transform
                .is_none_or(|current| current != desired_transform)
                || current_target.is_none_or(|current| current != desired_target)
                || changed_owners.contains(owner);
            if needs_refresh {
                commands.entity(entity).insert((
                    Name::new("SelectionPickVolume"),
                    Mesh3d(assets.cuboid_mesh.clone()),
                    MeshMaterial3d(assets.pick_volume_material.clone()),
                    desired_transform,
                    Visibility::Visible,
                    desired_target,
                    selection_pick_volume_pickable(),
                ));
            }
        } else {
            commands.spawn((
                Name::new("SelectionPickVolume"),
                WorldSelectionPickVolume { owner },
                Mesh3d(assets.cuboid_mesh.clone()),
                MeshMaterial3d(assets.pick_volume_material.clone()),
                desired_transform,
                Visibility::Visible,
                desired_target,
                selection_pick_volume_pickable(),
            ));
        }
    });

    for (_, (entity, ..)) in existing {
        commands.entity(entity).despawn();
    }
}

fn pick_volume_transform(owner_transform: Transform, pick_volume: PickVolumeTarget) -> Transform {
    Transform::from_translation(
        owner_transform.translation + Vec3::new(0.0, pick_volume.elevation, 0.0),
    )
    .with_scale(owner_transform.scale + pick_volume.padding)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::presentation::runtime::selection::test_support::{
        run_selection_cleanup_step, selection_test_app, selection_test_world,
    };
    use crate::prelude::assert_cleanup_ownership_invariants;
    use bevy::ecs::system::{IntoSystem, RunSystemOnce};

    #[test]
    fn sync_selection_pick_volumes_spawns_pick_volumes_with_correct_transforms_and_targets() {
        let mut world = selection_test_world();
        world
            .resource_mut::<crate::gameplay::world::WorldExplorationState>()
            .set_cell_discovered(GridPosition::new(4, 5));
        let citizen = world
            .spawn((
                Citizen,
                PickVolumeTarget {
                    elevation: 0.12,
                    padding: Vec3::new(0.38, 0.72, 0.46),
                    priority: WorldSelectionPriority::Citizen,
                },
                Transform::from_translation(Vec3::new(1.0, 0.4, 2.0))
                    .with_scale(Vec3::new(0.4, 0.64, 0.3)),
            ))
            .id();
        world.spawn((
            ResourceNode,
            GridPosition::new(4, 5),
            PickVolumeTarget {
                elevation: 0.08,
                padding: Vec3::new(0.44, 0.32, 0.44),
                priority: WorldSelectionPriority::ResourceNode,
            },
            Transform::from_translation(Vec3::new(4.0, 0.3, 5.0))
                .with_scale(Vec3::new(1.1, 0.6, 0.9)),
        ));
        let field = world
            .spawn((
                CultivatedField,
                PickVolumeTarget {
                    elevation: 0.06,
                    padding: Vec3::new(0.08, 0.22, 0.08),
                    priority: WorldSelectionPriority::Field,
                },
                Transform::from_translation(Vec3::new(8.0, 0.04, 2.0))
                    .with_scale(Vec3::new(2.0, 0.08, 3.0)),
            ))
            .id();
        world
            .run_system_once(sync_selection_pick_volumes)
            .expect("sync_selection_pick_volumes");

        let volumes = world
            .query::<(
                Entity,
                &WorldSelectionPickVolume,
                &WorldSelectionPickTarget,
                &Transform,
                &Pickable,
            )>()
            .iter(&world)
            .map(|(entity, volume, target, transform, pickable)| {
                (entity, *volume, *target, *transform, pickable.clone())
            })
            .collect::<Vec<_>>();
        assert_eq!(volumes.len(), 3);

        let citizen_volume = volumes
            .iter()
            .find(|(_, volume, ..)| volume.owner == citizen)
            .map(|(entity, volume, target, transform, pickable)| {
                (*entity, *volume, *target, *transform, pickable.clone())
            })
            .unwrap();
        assert_eq!(citizen_volume.2.target, citizen);
        assert_eq!(citizen_volume.2.priority, WorldSelectionPriority::Citizen);
        assert_eq!(
            citizen_volume.3,
            Transform::from_translation(Vec3::new(1.0, 0.52, 2.0))
                .with_scale(Vec3::new(0.78, 1.36, 0.76))
        );
        assert_eq!(citizen_volume.4, selection_pick_volume_pickable());

        let field_volume = volumes
            .iter()
            .find(|(_, volume, ..)| volume.owner == field)
            .map(|(entity, volume, target, transform, pickable)| {
                (*entity, *volume, *target, *transform, pickable.clone())
            })
            .unwrap();
        assert_eq!(field_volume.2.target, field);
        assert_eq!(field_volume.2.priority, WorldSelectionPriority::Field);
        let expected = Transform::from_translation(Vec3::new(8.0, 0.10, 2.0))
            .with_scale(Vec3::new(2.08, 0.30, 3.08));
        assert!(
            field_volume
                .3
                .translation
                .abs_diff_eq(expected.translation, 1e-6)
        );
        assert!(field_volume.3.scale.abs_diff_eq(expected.scale, 1e-6));
        assert_eq!(field_volume.3.rotation, expected.rotation);
        assert_eq!(field_volume.4, selection_pick_volume_pickable());
    }

    #[test]
    fn sync_selection_pick_volumes_updates_existing_volume_transforms() {
        let mut world = selection_test_world();
        let citizen = world
            .spawn((
                Citizen,
                PickVolumeTarget {
                    elevation: 0.12,
                    padding: Vec3::new(0.38, 0.72, 0.46),
                    priority: WorldSelectionPriority::Citizen,
                },
                Transform::from_translation(Vec3::new(1.0, 0.4, 2.0))
                    .with_scale(Vec3::new(0.4, 0.64, 0.3)),
            ))
            .id();
        world
            .run_system_once(sync_selection_pick_volumes)
            .expect("initial sync_selection_pick_volumes");
        let citizen_volume_entity = world
            .query_filtered::<Entity, With<WorldSelectionPickVolume>>()
            .iter(&world)
            .next()
            .unwrap();

        world.entity_mut(citizen).insert(
            Transform::from_translation(Vec3::new(2.0, 0.5, 3.0))
                .with_scale(Vec3::new(0.6, 0.80, 0.5)),
        );
        world
            .run_system_once(sync_selection_pick_volumes)
            .expect("sync_selection_pick_volumes");

        let volumes = world
            .query::<(Entity, &WorldSelectionPickVolume, &Transform)>()
            .iter(&world)
            .map(|(entity, volume, transform)| (entity, volume.owner, *transform))
            .collect::<Vec<_>>();
        assert_eq!(volumes.len(), 1);
        assert_eq!(volumes[0].0, citizen_volume_entity);
        assert_eq!(volumes[0].1, citizen);
        let expected = Transform::from_translation(Vec3::new(2.0, 0.62, 3.0))
            .with_scale(Vec3::new(0.98, 1.52, 0.96));
        assert!(
            volumes[0]
                .2
                .translation
                .abs_diff_eq(expected.translation, 1e-6)
        );
        assert!(volumes[0].2.scale.abs_diff_eq(expected.scale, 1e-6));
        assert_eq!(volumes[0].2.rotation, expected.rotation);
    }

    #[test]
    fn sync_selection_pick_volumes_leaves_stable_volume_transforms_unchanged() {
        let mut world = selection_test_world();
        world.spawn((
            Citizen,
            PickVolumeTarget {
                elevation: 0.12,
                padding: Vec3::new(0.38, 0.72, 0.46),
                priority: WorldSelectionPriority::Citizen,
            },
            Transform::from_translation(Vec3::new(1.0, 0.4, 2.0))
                .with_scale(Vec3::new(0.4, 0.64, 0.3)),
        ));
        world
            .run_system_once(sync_selection_pick_volumes)
            .expect("initial sync_selection_pick_volumes");
        let volume = world
            .query_filtered::<Entity, With<WorldSelectionPickVolume>>()
            .single(&world)
            .unwrap();

        let mut system = IntoSystem::into_system(sync_selection_pick_volumes);
        system.initialize(&mut world);
        system.run((), &mut world).unwrap();
        system.apply_deferred(&mut world);
        world.clear_trackers();
        system.run((), &mut world).unwrap();
        system.apply_deferred(&mut world);

        let transform = world
            .entity(volume)
            .get::<Transform>()
            .cloned()
            .expect("selection pick volume transform");
        assert_eq!(
            transform,
            Transform::from_translation(Vec3::new(1.0, 0.52, 2.0))
                .with_scale(Vec3::new(0.78, 1.36, 0.76))
        );
        assert!(!world.get_mut::<Transform>(volume).unwrap().is_changed());
    }

    #[test]
    fn owner_marker_removal_excludes_entity_from_pick_volume_sync() {
        let mut world = selection_test_world();
        world
            .resource_mut::<crate::gameplay::world::WorldExplorationState>()
            .set_cell_discovered(GridPosition::new(0, 0));
        let citizen = world
            .spawn((
                Citizen,
                PickVolumeTarget {
                    elevation: 0.12,
                    padding: Vec3::new(0.38, 0.72, 0.46),
                    priority: WorldSelectionPriority::Citizen,
                },
                Transform::from_translation(Vec3::new(1.0, 0.4, 2.0))
                    .with_scale(Vec3::new(0.4, 0.64, 0.3)),
            ))
            .id();
        let node = world
            .spawn((
                ResourceNode,
                GridPosition::new(0, 0),
                PickVolumeTarget {
                    elevation: 0.08,
                    padding: Vec3::new(0.44, 0.32, 0.44),
                    priority: WorldSelectionPriority::ResourceNode,
                },
                Transform::from_translation(Vec3::new(4.0, 0.3, 5.0))
                    .with_scale(Vec3::new(1.1, 0.6, 0.9)),
            ))
            .id();
        world
            .run_system_once(sync_selection_pick_volumes)
            .expect("initial sync_selection_pick_volumes");
        assert_eq!(
            world
                .query::<&WorldSelectionPickVolume>()
                .iter(&world)
                .count(),
            2
        );

        world.entity_mut(citizen).remove::<Citizen>();
        world
            .run_system_once(sync_selection_pick_volumes)
            .expect("sync_selection_pick_volumes after owner removal");

        let owners: Vec<Entity> = world
            .query::<&WorldSelectionPickVolume>()
            .iter(&world)
            .map(|v| v.owner)
            .collect();
        assert_eq!(owners, vec![node]);
        assert!(world.get::<PickVolumeTarget>(citizen).is_some());
    }

    #[test]
    fn sync_selection_pick_volumes_despawns_stale_pick_volume_when_target_removed() {
        let mut world = selection_test_world();
        let citizen = world
            .spawn((
                Citizen,
                PickVolumeTarget {
                    elevation: 0.12,
                    padding: Vec3::new(0.38, 0.72, 0.46),
                    priority: WorldSelectionPriority::Citizen,
                },
                Transform::from_translation(Vec3::new(1.0, 0.4, 2.0))
                    .with_scale(Vec3::new(0.4, 0.64, 0.3)),
            ))
            .id();
        world
            .run_system_once(sync_selection_pick_volumes)
            .expect("initial sync_selection_pick_volumes");
        assert_eq!(
            world
                .query::<&WorldSelectionPickVolume>()
                .iter(&world)
                .count(),
            1
        );

        world.entity_mut(citizen).remove::<PickVolumeTarget>();
        world
            .run_system_once(sync_selection_pick_volumes)
            .expect("sync_selection_pick_volumes after target removal");

        assert!(
            world
                .query::<&WorldSelectionPickVolume>()
                .iter(&world)
                .next()
                .is_none()
        );
    }

    #[test]
    fn selection_pick_volume_cleanup_after_owner_despawn_is_idempotent_under_strict_handler() {
        let mut app = selection_test_app();
        let owner = app
            .world_mut()
            .spawn((
                Citizen,
                PickVolumeTarget {
                    elevation: 0.12,
                    padding: Vec3::new(0.38, 0.72, 0.46),
                    priority: WorldSelectionPriority::Citizen,
                },
                Transform::from_translation(Vec3::new(1.0, 0.4, 2.0))
                    .with_scale(Vec3::new(0.4, 0.64, 0.3)),
            ))
            .id();

        run_selection_cleanup_step(&mut app);

        let volume = app
            .world_mut()
            .query_filtered::<Entity, With<WorldSelectionPickVolume>>()
            .single(app.world_mut())
            .unwrap();

        app.world_mut().despawn(owner);

        run_selection_cleanup_step(&mut app);
        run_selection_cleanup_step(&mut app);

        assert!(app.world().get_entity(owner).is_err());
        assert!(app.world().get_entity(volume).is_err());
        assert!(
            app.world_mut()
                .query_filtered::<Entity, With<WorldSelectionPickVolume>>()
                .iter(app.world_mut())
                .next()
                .is_none()
        );
    }

    #[test]
    fn selection_pick_volume_cleanup_after_target_removal_is_idempotent_under_strict_handler() {
        let mut app = selection_test_app();
        let owner = app
            .world_mut()
            .spawn((
                Citizen,
                PickVolumeTarget {
                    elevation: 0.12,
                    padding: Vec3::new(0.38, 0.72, 0.46),
                    priority: WorldSelectionPriority::Citizen,
                },
                Transform::from_translation(Vec3::new(1.0, 0.4, 2.0))
                    .with_scale(Vec3::new(0.4, 0.64, 0.3)),
            ))
            .id();

        run_selection_cleanup_step(&mut app);

        let volume = app
            .world_mut()
            .query_filtered::<Entity, With<WorldSelectionPickVolume>>()
            .single(app.world_mut())
            .unwrap();

        app.world_mut()
            .entity_mut(owner)
            .remove::<PickVolumeTarget>();

        run_selection_cleanup_step(&mut app);
        run_selection_cleanup_step(&mut app);

        assert!(app.world().get_entity(owner).is_ok());
        assert!(app.world().get_entity(volume).is_err());
        assert!(app.world().get::<PickVolumeTarget>(owner).is_none());
    }

    #[test]
    fn selection_pick_volume_component_replacement_reuses_the_existing_helper_under_strict_handler()
    {
        let mut app = selection_test_app();
        let owner = app
            .world_mut()
            .spawn((
                Citizen,
                PickVolumeTarget {
                    elevation: 0.12,
                    padding: Vec3::new(0.38, 0.72, 0.46),
                    priority: WorldSelectionPriority::Citizen,
                },
                Transform::from_translation(Vec3::new(1.0, 0.4, 2.0))
                    .with_scale(Vec3::new(0.4, 0.64, 0.3)),
            ))
            .id();

        run_selection_cleanup_step(&mut app);

        let original_volume = app
            .world_mut()
            .query_filtered::<Entity, With<WorldSelectionPickVolume>>()
            .single(app.world_mut())
            .unwrap();

        app.world_mut().entity_mut(owner).insert(PickVolumeTarget {
            elevation: 0.20,
            padding: Vec3::new(0.60, 0.40, 0.60),
            priority: WorldSelectionPriority::Building,
        });

        run_selection_cleanup_step(&mut app);
        run_selection_cleanup_step(&mut app);

        let volumes = app
            .world_mut()
            .query::<(
                Entity,
                &WorldSelectionPickVolume,
                &WorldSelectionPickTarget,
                &Transform,
            )>()
            .iter(app.world_mut())
            .map(|(entity, volume, target, transform)| (entity, *volume, *target, *transform))
            .collect::<Vec<_>>();

        assert_eq!(volumes.len(), 1);
        assert_eq!(volumes[0].0, original_volume);
        assert_eq!(volumes[0].1.owner, owner);
        assert_eq!(volumes[0].2.target, owner);
        assert_eq!(volumes[0].2.priority, WorldSelectionPriority::Building);
        let expected = Transform::from_translation(Vec3::new(1.0, 0.6, 2.0))
            .with_scale(Vec3::new(1.0, 1.04, 0.9));
        assert!(
            volumes[0]
                .3
                .translation
                .abs_diff_eq(expected.translation, 1e-6)
        );
        assert!(volumes[0].3.scale.abs_diff_eq(expected.scale, 1e-6));
        assert_eq!(volumes[0].3.rotation, expected.rotation);
    }

    #[test]
    fn selection_pick_volume_promotion_reuses_the_existing_helper_under_strict_handler() {
        let mut app = selection_test_app();
        let owner = app
            .world_mut()
            .spawn((
                ConstructionSite,
                PickVolumeTarget {
                    elevation: 0.08,
                    padding: Vec3::new(0.44, 0.32, 0.44),
                    priority: WorldSelectionPriority::ConstructionSite,
                },
                Transform::from_translation(Vec3::new(4.0, 0.3, 5.0))
                    .with_scale(Vec3::new(1.1, 0.6, 0.9)),
            ))
            .id();

        run_selection_cleanup_step(&mut app);

        let original_volume = app
            .world_mut()
            .query_filtered::<Entity, With<WorldSelectionPickVolume>>()
            .single(app.world_mut())
            .unwrap();

        {
            let mut entity = app.world_mut().entity_mut(owner);
            entity.remove::<ConstructionSite>();
            entity.insert(BuildingPlaceholder);
            entity.insert(PickVolumeTarget {
                elevation: 0.18,
                padding: Vec3::new(0.60, 0.50, 0.60),
                priority: WorldSelectionPriority::Building,
            });
        }

        run_selection_cleanup_step(&mut app);
        run_selection_cleanup_step(&mut app);

        let volumes = app
            .world_mut()
            .query::<(
                Entity,
                &WorldSelectionPickVolume,
                &WorldSelectionPickTarget,
                &Transform,
            )>()
            .iter(app.world_mut())
            .map(|(entity, volume, target, transform)| (entity, *volume, *target, *transform))
            .collect::<Vec<_>>();

        assert_eq!(volumes.len(), 1);
        assert_eq!(volumes[0].0, original_volume);
        assert_eq!(volumes[0].1.owner, owner);
        assert_eq!(volumes[0].2.target, owner);
        assert_eq!(volumes[0].2.priority, WorldSelectionPriority::Building);
        let expected = Transform::from_translation(Vec3::new(4.0, 0.48, 5.0))
            .with_scale(Vec3::new(1.7, 1.1, 1.5));
        assert!(
            volumes[0]
                .3
                .translation
                .abs_diff_eq(expected.translation, 1e-6)
        );
        assert!(volumes[0].3.scale.abs_diff_eq(expected.scale, 1e-6));
        assert_eq!(volumes[0].3.rotation, expected.rotation);
    }

    #[test]
    fn cleanup_invariants_hold_after_pick_volume_updates() {
        let mut app = selection_test_app();
        let owner = app
            .world_mut()
            .spawn((
                Citizen,
                PickVolumeTarget {
                    elevation: 0.12,
                    padding: Vec3::new(0.38, 0.72, 0.46),
                    priority: WorldSelectionPriority::Citizen,
                },
                Transform::from_translation(Vec3::new(1.0, 0.4, 2.0))
                    .with_scale(Vec3::new(0.4, 0.64, 0.3)),
            ))
            .id();

        run_selection_cleanup_step(&mut app);
        app.world_mut().entity_mut(owner).insert(
            Transform::from_translation(Vec3::new(1.5, 0.5, 2.5))
                .with_scale(Vec3::new(0.6, 0.9, 0.5)),
        );

        run_selection_cleanup_step(&mut app);
        assert_cleanup_ownership_invariants(app.world_mut());
    }
}
