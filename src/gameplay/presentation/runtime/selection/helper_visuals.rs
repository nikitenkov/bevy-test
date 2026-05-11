use super::*;

pub fn ensure_helper_visuals(
    mut commands: Commands,
    assets: Res<PlaceholderAssets>,
    selection_markers: Query<(), With<SelectionMarker>>,
    build_previews: Query<(), With<BuildPreviewMarker>>,
    field_previews: Query<(), With<FieldDesignationPreviewMarker>>,
) {
    if selection_markers.is_empty() {
        commands.spawn((
            Name::new("SelectionMarker"),
            SelectionMarker,
            Mesh3d(assets.disk_mesh.clone()),
            MeshMaterial3d(assets.selection_material.clone()),
            Transform::from_translation(Vec3::new(0.0, 0.04, 0.0))
                .with_scale(Vec3::new(0.6, 1.0, 0.6)),
            Visibility::Hidden,
            Pickable::IGNORE,
        ));
    }

    if build_previews.is_empty() {
        commands.spawn((
            Name::new("BuildPreview"),
            BuildPreviewMarker,
            Mesh3d(assets.cuboid_mesh.clone()),
            MeshMaterial3d(assets.preview_valid_material.clone()),
            Transform::from_translation(Vec3::new(0.0, 0.05, 0.0))
                .with_scale(Vec3::new(1.0, 0.10, 1.0)),
            Visibility::Hidden,
            Pickable::IGNORE,
        ));
    }

    if field_previews.is_empty() {
        commands.spawn((
            Name::new("FieldDesignationPreview"),
            FieldDesignationPreviewMarker,
            Mesh3d(assets.cuboid_mesh.clone()),
            MeshMaterial3d(assets.preview_valid_material.clone()),
            Transform::from_translation(Vec3::new(0.0, 0.06, 0.0))
                .with_scale(Vec3::new(1.0, 0.10, 1.0)),
            Visibility::Hidden,
            Pickable::IGNORE,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::presentation::runtime::selection::test_support::selection_test_world;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn ensure_helper_visuals_is_idempotent_for_selection_and_preview_helpers() {
        let mut world = selection_test_world();

        world
            .run_system_once(ensure_helper_visuals)
            .expect("ensure_helper_visuals");
        world
            .run_system_once(ensure_helper_visuals)
            .expect("ensure_helper_visuals idempotent");

        let assets = world.resource::<PlaceholderAssets>().clone();

        let selection_markers = world
            .query_filtered::<(&Name, &Transform, &Visibility, &Pickable), With<SelectionMarker>>()
            .iter(&world)
            .map(|(name, transform, visibility, pickable)| {
                (name.to_string(), *transform, *visibility, pickable.clone())
            })
            .collect::<Vec<_>>();
        let build_previews = world
            .query_filtered::<(
                &Name,
                &Transform,
                &Visibility,
                &Pickable,
                &MeshMaterial3d<StandardMaterial>,
            ), With<BuildPreviewMarker>>()
            .iter(&world)
            .map(|(name, transform, visibility, pickable, material)| {
                (
                    name.to_string(),
                    *transform,
                    *visibility,
                    pickable.clone(),
                    material.0.clone(),
                )
            })
            .collect::<Vec<_>>();
        let field_previews = world
            .query_filtered::<(
                &Name,
                &Transform,
                &Visibility,
                &Pickable,
                &MeshMaterial3d<StandardMaterial>,
            ), With<FieldDesignationPreviewMarker>>()
            .iter(&world)
            .map(|(name, transform, visibility, pickable, material)| {
                (
                    name.to_string(),
                    *transform,
                    *visibility,
                    pickable.clone(),
                    material.0.clone(),
                )
            })
            .collect::<Vec<_>>();

        assert_eq!(selection_markers.len(), 1);
        assert_eq!(selection_markers[0].0, "SelectionMarker");
        assert_eq!(
            selection_markers[0].1,
            Transform::from_translation(Vec3::new(0.0, 0.04, 0.0))
                .with_scale(Vec3::new(0.6, 1.0, 0.6))
        );
        assert_eq!(selection_markers[0].2, Visibility::Hidden);
        assert_eq!(selection_markers[0].3, Pickable::IGNORE);

        assert_eq!(build_previews.len(), 1);
        assert_eq!(build_previews[0].0, "BuildPreview");
        assert_eq!(
            build_previews[0].1,
            Transform::from_translation(Vec3::new(0.0, 0.05, 0.0))
                .with_scale(Vec3::new(1.0, 0.10, 1.0))
        );
        assert_eq!(build_previews[0].2, Visibility::Hidden);
        assert_eq!(build_previews[0].3, Pickable::IGNORE);
        assert_eq!(build_previews[0].4, assets.preview_valid_material);

        assert_eq!(field_previews.len(), 1);
        assert_eq!(field_previews[0].0, "FieldDesignationPreview");
        assert_eq!(
            field_previews[0].1,
            Transform::from_translation(Vec3::new(0.0, 0.06, 0.0))
                .with_scale(Vec3::new(1.0, 0.10, 1.0))
        );
        assert_eq!(field_previews[0].2, Visibility::Hidden);
        assert_eq!(field_previews[0].3, Pickable::IGNORE);
        assert_eq!(field_previews[0].4, assets.preview_valid_material);
    }
}
