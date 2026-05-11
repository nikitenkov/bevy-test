use super::*;

#[allow(clippy::too_many_arguments)]
pub fn sync_selection_marker(
    mut commands: Commands,
    assets: Res<PlaceholderAssets>,
    ui_state: Res<UiState>,
    marker_query: Query<Entity, With<SelectionMarker>>,
    structure_views: StructureViewQueries,
    inspectables: InspectableQueries,
    spatial: PresentationSpatialQueries,
    jobs: JobReadModelQueries,
) {
    let Ok(marker) = marker_query.single() else {
        return;
    };

    let selected_entity = ui_state.selected_entity;
    let Some(selected_entity) = selected_entity else {
        commands.entity(marker).insert(Visibility::Hidden);
        return;
    };

    let Some((position, scale)) = selected_marker_transform(
        &inspectables,
        &spatial,
        &structure_views,
        &jobs,
        selected_entity,
    ) else {
        commands.entity(marker).insert(Visibility::Hidden);
        return;
    };

    apply_overlay_visual(
        &mut commands.entity(marker),
        "Selection",
        OverlayVisualDescriptor::new(
            "Marker",
            assets.disk_mesh.clone(),
            assets.selection_material.clone(),
            Transform::from_translation(position).with_scale(scale),
            None,
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::farming::{CultivatedField, FieldFootprint};
    use crate::gameplay::presentation::runtime::selection::helper_visuals::ensure_helper_visuals;
    use crate::gameplay::presentation::runtime::selection::test_support::{
        selection_marker_entity, selection_test_world,
    };
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn sync_selection_marker_toggles_visibility_for_selected_and_invalid_entities() {
        let mut world = selection_test_world();
        world
            .run_system_once(ensure_helper_visuals)
            .expect("ensure_helper_visuals");
        let marker = selection_marker_entity(&mut world);
        let resource = world.spawn((ResourceNode, GridPosition::new(5, 7))).id();
        let invalid = world.spawn_empty().id();

        world
            .run_system_once(sync_selection_marker)
            .expect("sync_selection_marker no selection");
        assert_eq!(world.get::<Visibility>(marker), Some(&Visibility::Hidden));

        world.resource_mut::<UiState>().selected_entity = Some(resource);
        world
            .resource_mut::<crate::gameplay::world::WorldExplorationState>()
            .set_cell_discovered(GridPosition::new(5, 7));
        world
            .run_system_once(sync_selection_marker)
            .expect("sync_selection_marker with resource");
        assert_eq!(world.get::<Visibility>(marker), Some(&Visibility::Visible));
        let assets = world.resource::<PlaceholderAssets>().clone();
        assert_eq!(
            world.get::<Transform>(marker),
            Some(
                &Transform::from_translation(Vec3::new(5.5, 0.04, 7.5))
                    .with_scale(Vec3::new(0.85, 1.0, 0.85))
            )
        );
        assert_eq!(
            world
                .get::<MeshMaterial3d<StandardMaterial>>(marker)
                .map(|material| material.0.clone()),
            Some(assets.selection_material.clone())
        );

        world.resource_mut::<UiState>().selected_entity = Some(invalid);
        world
            .run_system_once(sync_selection_marker)
            .expect("sync_selection_marker with invalid");
        assert_eq!(world.get::<Visibility>(marker), Some(&Visibility::Hidden));
    }

    #[test]
    fn sync_selection_marker_uses_authored_wildlife_scale() {
        let mut world = selection_test_world();
        world
            .run_system_once(ensure_helper_visuals)
            .expect("ensure_helper_visuals");
        let marker = selection_marker_entity(&mut world);
        let wildlife = world
            .spawn((
                Wildlife,
                WildlifeSpeciesId::from_authored_key("wild_pig"),
                PhysicalPosition(Vec2::new(6.5, 4.5)),
            ))
            .id();
        world.resource_mut::<UiState>().selected_entity = Some(wildlife);

        world
            .run_system_once(sync_selection_marker)
            .expect("sync_selection_marker wildlife");

        let profile = world
            .resource::<PlaceholderConfigs>()
            .wildlife_presentation_profile("wildlife:wild_pig")
            .unwrap();
        assert_eq!(world.get::<Visibility>(marker), Some(&Visibility::Visible));
        assert_eq!(
            world.get::<Transform>(marker),
            Some(
                &Transform::from_translation(Vec3::new(6.5, 0.04, 4.5))
                    .with_scale(profile.selection_scale)
            )
        );
    }

    #[test]
    fn sync_selection_marker_uses_field_footprint_bounds() {
        let mut world = selection_test_world();
        world
            .run_system_once(ensure_helper_visuals)
            .expect("ensure_helper_visuals");
        let marker = selection_marker_entity(&mut world);
        let field = world
            .spawn((
                CultivatedField,
                FieldFootprint::rectangle(GridRect::new(2, 3, 3, 2)),
            ))
            .id();
        world.resource_mut::<UiState>().selected_entity = Some(field);

        world
            .run_system_once(sync_selection_marker)
            .expect("sync_selection_marker field");

        assert_eq!(world.get::<Visibility>(marker), Some(&Visibility::Visible));
        assert_eq!(
            world.get::<Transform>(marker),
            Some(
                &Transform::from_translation(Vec3::new(3.5, 0.04, 4.0))
                    .with_scale(Vec3::new(3.18, 1.0, 3.18))
            )
        );
    }
}
