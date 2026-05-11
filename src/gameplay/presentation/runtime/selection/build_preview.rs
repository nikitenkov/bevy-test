use super::*;

pub fn build_preview_visibility_dirty(dirty: Res<PresentationDirty>) -> bool {
    dirty.contains(PresentationDirty::BUILD_PREVIEW_VISIBILITY)
}

pub fn build_preview_visual_dirty(dirty: Res<PresentationDirty>) -> bool {
    dirty.contains(PresentationDirty::BUILD_PREVIEW_VISUAL)
}

pub fn field_preview_visibility_dirty(dirty: Res<PresentationDirty>) -> bool {
    dirty.contains(PresentationDirty::FIELD_PREVIEW_VISIBILITY)
}

pub fn field_preview_visual_dirty(dirty: Res<PresentationDirty>) -> bool {
    dirty.contains(PresentationDirty::FIELD_PREVIEW_VISUAL)
}

pub fn hide_build_preview_visual(
    mut commands: Commands,
    preview_query: Query<Entity, With<BuildPreviewMarker>>,
) {
    let Ok(preview) = preview_query.single() else {
        return;
    };

    commands.entity(preview).insert(Visibility::Hidden);
}

pub fn hide_field_preview_visual(
    mut commands: Commands,
    preview_query: Query<Entity, With<FieldDesignationPreviewMarker>>,
) {
    let Ok(preview) = preview_query.single() else {
        return;
    };

    commands.entity(preview).insert(Visibility::Hidden);
}

pub fn sync_build_preview_visual(
    mut commands: Commands,
    assets: Res<PlaceholderAssets>,
    construction_catalog: Res<ConstructionCatalog>,
    ui_state: Res<UiState>,
    build_placement: Res<State<BuildPlacementState>>,
    preview_query: Query<Entity, With<BuildPreviewMarker>>,
) {
    let Ok(preview) = preview_query.single() else {
        return;
    };

    let Some(building) = build_placement.get().building() else {
        commands.entity(preview).insert(Visibility::Hidden);
        return;
    };
    let Some(anchor) = ui_state.build_preview_hover.anchor() else {
        commands.entity(preview).insert(Visibility::Hidden);
        return;
    };
    let definition = construction_catalog
        .definition(&building)
        .unwrap_or_else(|| panic!("missing construction catalog entry for `{building}`"));

    let center = footprint_center(&construction_catalog, building, anchor);
    let valid = ui_state.build_preview_hover.is_valid_anchor();
    let material = if valid {
        assets.preview_valid_material.clone()
    } else {
        assets.preview_invalid_material.clone()
    };

    apply_overlay_visual(
        &mut commands.entity(preview),
        "Build Preview",
        OverlayVisualDescriptor::new(
            if valid {
                "Valid Footprint"
            } else {
                "Invalid Footprint"
            },
            assets.cuboid_mesh.clone(),
            material,
            Transform::from_translation(Vec3::new(center.x, 0.06, center.y)).with_scale(Vec3::new(
                u32_to_f32(definition.footprint.x),
                0.12,
                u32_to_f32(definition.footprint.y),
            )),
            None,
        ),
    );
}

pub fn sync_field_preview_visual(
    mut commands: Commands,
    assets: Res<PlaceholderAssets>,
    ui_state: Res<UiState>,
    preview_query: Query<Entity, With<FieldDesignationPreviewMarker>>,
) {
    let Ok(preview) = preview_query.single() else {
        return;
    };

    let crate::gameplay::ui::FieldDesignationPreviewState::Rect {
        rect, validation, ..
    } = &ui_state.field_designation_preview
    else {
        commands.entity(preview).insert(Visibility::Hidden);
        return;
    };

    let Some(spec) = crate::gameplay::presentation::placeholder::field_designation_preview_placeholder_visual_spec(
        &crate::gameplay::presentation::placeholder::FieldDesignationPreviewVisualDescriptor {
            rect: *rect,
            valid: validation.is_ok(),
        },
        &assets,
    ) else {
        commands.entity(preview).insert(Visibility::Hidden);
        return;
    };

    apply_overlay_visual(
        &mut commands.entity(preview),
        "Field Designation Preview",
        OverlayVisualDescriptor::new(
            spec.root_label,
            spec.mesh,
            spec.material,
            spec.transform,
            None,
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::construction::placement::{
        BuildingPlacementValidationError, PlacementFailureReason,
    };
    use crate::gameplay::construction::{building_footprint, validate_building_placement};
    use crate::gameplay::farming::{
        CropId, FieldFootprint, FieldPlacementFailureReason, ProposedFieldPlacement,
        ValidatedFieldPlacement,
    };
    use crate::gameplay::presentation::runtime::selection::helper_visuals::ensure_helper_visuals;
    use crate::gameplay::presentation::runtime::selection::test_support::{
        build_preview_entity, selection_test_world,
    };
    use crate::gameplay::testing::fixtures::NavigationGridBuilder;
    use crate::gameplay::ui::{BuildPreviewHoverState, FieldDesignationPreviewState};
    use bevy::ecs::system::RunSystemOnce;

    fn field_preview_entity(world: &mut World) -> Entity {
        world
            .query_filtered::<Entity, With<FieldDesignationPreviewMarker>>()
            .single(world)
            .unwrap()
    }

    fn validated_field_placement(rect: GridRect) -> ValidatedFieldPlacement {
        ValidatedFieldPlacement {
            request: ProposedFieldPlacement {
                settlement: Entity::from_raw_u32(42).expect("valid test settlement entity"),
                crop: CropId::from_authored_key("barley"),
                footprint: FieldFootprint::rectangle(rect),
            },
            interaction_cells: vec![GridPosition::new(rect.min.x - 1, rect.min.y)],
        }
    }

    #[test]
    fn sync_build_preview_visual_hides_without_context_and_switches_materials_by_validity() {
        let mut world = selection_test_world();
        world
            .run_system_once(ensure_helper_visuals)
            .expect("ensure_helper_visuals");
        let preview = build_preview_entity(&mut world);
        let anchor = GridPosition::new(2, 3);

        world
            .run_system_once(hide_build_preview_visual)
            .expect("hide_build_preview_visual");
        assert_eq!(world.get::<Visibility>(preview), Some(&Visibility::Hidden));

        world.insert_resource(State::new(BuildPlacementState::Active(
            crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
        )));
        world.resource_mut::<UiState>().build_preview_hover = BuildPreviewHoverState::WorldPoint;
        world
            .run_system_once(sync_build_preview_visual)
            .expect("sync_build_preview_visual world point");
        assert_eq!(world.get::<Visibility>(preview), Some(&Visibility::Hidden));

        world.resource_mut::<UiState>().build_preview_hover = BuildPreviewHoverState::Anchored {
            anchor,
            validation: Err(BuildingPlacementValidationError::Geometry(
                PlacementFailureReason::OutOfBounds,
            )),
        };
        world
            .run_system_once(sync_build_preview_visual)
            .expect("sync_build_preview_visual invalid anchor");
        assert_eq!(world.get::<Visibility>(preview), Some(&Visibility::Visible));
        let assets = world.resource::<PlaceholderAssets>().clone();
        assert_eq!(
            world
                .get::<MeshMaterial3d<StandardMaterial>>(preview)
                .map(|material| material.0.clone()),
            Some(assets.preview_invalid_material.clone())
        );

        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        let navigation = NavigationGridBuilder::new(UVec2::new(10, 10), 1).build();
        let footprint = building_footprint(
            &construction_catalog,
            &crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
            anchor,
            1,
        );
        let validated = validate_building_placement(&navigation, footprint).unwrap();
        world.resource_mut::<UiState>().build_preview_hover = BuildPreviewHoverState::Anchored {
            anchor,
            validation: Ok(validated),
        };
        world
            .run_system_once(sync_build_preview_visual)
            .expect("sync_build_preview_visual valid anchor");

        let center = footprint_center(
            &construction_catalog,
            crate::gameplay::construction::prelude::BuildingContentId::from("hut"),
            anchor,
        );
        let definition = construction_catalog
            .definition(&crate::gameplay::construction::prelude::BuildingContentId::from("hut"))
            .unwrap();
        assert_eq!(world.get::<Visibility>(preview), Some(&Visibility::Visible));
        assert_eq!(
            world
                .get::<MeshMaterial3d<StandardMaterial>>(preview)
                .map(|material| material.0.clone()),
            Some(assets.preview_valid_material.clone())
        );
        assert_eq!(
            world.get::<Transform>(preview),
            Some(
                &Transform::from_translation(Vec3::new(center.x, 0.06, center.y)).with_scale(
                    Vec3::new(
                        u32_to_f32(definition.footprint.x),
                        0.12,
                        u32_to_f32(definition.footprint.y),
                    ),
                ),
            )
        );
    }

    #[test]
    fn sync_field_preview_visual_hides_without_rect_and_switches_materials_by_validity() {
        let mut world = selection_test_world();
        world
            .run_system_once(ensure_helper_visuals)
            .expect("ensure_helper_visuals");
        let preview = field_preview_entity(&mut world);
        let rect = GridRect::new(2, 3, 3, 2);

        world
            .run_system_once(hide_field_preview_visual)
            .expect("hide_field_preview_visual");
        assert_eq!(world.get::<Visibility>(preview), Some(&Visibility::Hidden));

        world.resource_mut::<UiState>().field_designation_preview =
            FieldDesignationPreviewState::WorldPoint;
        world
            .run_system_once(sync_field_preview_visual)
            .expect("sync_field_preview_visual world point");
        assert_eq!(world.get::<Visibility>(preview), Some(&Visibility::Hidden));

        world.resource_mut::<UiState>().field_designation_preview =
            FieldDesignationPreviewState::Rect {
                start: GridPosition::new(2, 3),
                current: GridPosition::new(4, 4),
                rect,
                validation: Err(FieldPlacementFailureReason::BlockedByExistingField),
            };
        world
            .run_system_once(sync_field_preview_visual)
            .expect("sync_field_preview_visual invalid rect");
        let assets = world.resource::<PlaceholderAssets>().clone();
        assert_eq!(world.get::<Visibility>(preview), Some(&Visibility::Visible));
        assert_eq!(
            world
                .get::<MeshMaterial3d<StandardMaterial>>(preview)
                .map(|material| material.0.clone()),
            Some(assets.preview_invalid_material.clone())
        );

        world.resource_mut::<UiState>().field_designation_preview =
            FieldDesignationPreviewState::Rect {
                start: GridPosition::new(2, 3),
                current: GridPosition::new(4, 4),
                rect,
                validation: Ok(validated_field_placement(rect)),
            };
        world
            .run_system_once(sync_field_preview_visual)
            .expect("sync_field_preview_visual valid rect");
        assert_eq!(world.get::<Visibility>(preview), Some(&Visibility::Visible));
        assert_eq!(
            world
                .get::<MeshMaterial3d<StandardMaterial>>(preview)
                .map(|material| material.0.clone()),
            Some(assets.preview_valid_material.clone())
        );
        assert_eq!(
            world.get::<Transform>(preview),
            Some(
                &Transform::from_translation(Vec3::new(3.5, 0.07, 4.0))
                    .with_scale(Vec3::new(3.0, 0.10, 2.0)),
            )
        );
    }
}
