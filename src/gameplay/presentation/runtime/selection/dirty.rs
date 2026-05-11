use super::super::dirty::SelectionExplorationPresentationTracker;
use super::*;
use crate::gameplay::presentation::runtime::selection::pick_volumes::PickVolumeTarget;
use crate::gameplay::ui::FieldDesignationPreviewState;

type ChangedSelectionPickVolumeOwnerInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        Or<(
            With<Citizen>,
            With<Wildlife>,
            With<Building>,
            With<BuildingPlaceholder>,
            With<ConstructionSite>,
            With<StarterStash>,
            With<ResourceNode>,
            With<CultivatedField>,
            With<crate::gameplay::settlement::SettlementJob>,
        )>,
        With<PickVolumeTarget>,
        Or<(
            Added<PickVolumeTarget>,
            Changed<PickVolumeTarget>,
            Changed<Transform>,
        )>,
    ),
>;

type ChangedSelectionMarkerSpatialInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    Or<(
        Changed<PhysicalPosition>,
        Changed<GridPosition>,
        Changed<Building>,
        Changed<BuildingPlaceholder>,
        Changed<ConstructionTarget>,
        Changed<WildlifeSpeciesId>,
        Changed<crate::gameplay::farming::FieldFootprint>,
    )>,
>;

type ChangedSelectionMarkerJobInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    (
        With<crate::gameplay::settlement::SettlementJob>,
        Or<(
            Changed<JobKind>,
            Changed<JobLifecycle>,
            Changed<JobSource>,
            Changed<JobDestination>,
            Changed<ClaimedByWorker>,
            Changed<JobResourceAmount>,
            Changed<JobWorkAmount>,
            Changed<JobRecipe>,
            Changed<JobRecipeExecutionContext>,
        )>,
    ),
>;

type ChangedSelectionMarkerStorageInputs<'w, 's> = Query<
    'w,
    's,
    Entity,
    Or<(
        Changed<BelongsToSettlement>,
        Changed<StorageAccess>,
        Changed<PublicStorageCapacity>,
    )>,
>;

#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct SelectionPresentationState {
    selected_entity: Option<Entity>,
    field_designation: FieldDesignationState,
    field_designation_preview: FieldDesignationPreviewState,
}

#[derive(SystemParam)]
pub struct SelectionPresentationDirtyQueries<'w, 's> {
    pick_volume_owners: Query<
        'w,
        's,
        Entity,
        (
            Or<(
                With<Citizen>,
                With<Wildlife>,
                With<Building>,
                With<BuildingPlaceholder>,
                With<ConstructionSite>,
                With<StarterStash>,
                With<ResourceNode>,
                With<CultivatedField>,
                With<crate::gameplay::settlement::SettlementJob>,
            )>,
            With<PickVolumeTarget>,
        ),
    >,
    pick_volumes: Query<'w, 's, (), With<WorldSelectionPickVolume>>,
    changed_pick_volume_owners: ChangedSelectionPickVolumeOwnerInputs<'w, 's>,
    added_selection_markers: Query<'w, 's, (), Added<SelectionMarker>>,
    added_build_previews: Query<'w, 's, (), Added<BuildPreviewMarker>>,
    added_field_previews: Query<'w, 's, (), Added<FieldDesignationPreviewMarker>>,
    changed_marker_spatial_inputs: ChangedSelectionMarkerSpatialInputs<'w, 's>,
    changed_job_inputs: ChangedSelectionMarkerJobInputs<'w, 's>,
    changed_storage_inputs: ChangedSelectionMarkerStorageInputs<'w, 's>,
}

#[derive(SystemParam)]
pub struct SelectionPresentationDirtyInputs<'w> {
    assets: Res<'w, PlaceholderAssets>,
    configs: Option<Res<'w, PlaceholderConfigs>>,
    construction_catalog: Option<Res<'w, ConstructionCatalog>>,
    wildlife_registry: Option<Res<'w, WildlifeSpeciesRegistry>>,
    build_placement: Res<'w, State<BuildPlacementState>>,
    field_designation: Res<'w, State<FieldDesignationState>>,
    ui_state: Res<'w, UiState>,
    exploration: Option<Res<'w, crate::gameplay::world::WorldExplorationState>>,
    exploration_mode: Option<Res<'w, crate::gameplay::world::ExplorationPresentationMode>>,
}

pub fn refresh_selection_presentation_dirty(
    inputs: SelectionPresentationDirtyInputs,
    inspectables: InspectableQueries,
    queries: SelectionPresentationDirtyQueries,
    mut exploration_tracker: ResMut<SelectionExplorationPresentationTracker>,
    mut removal_dirty: ResMut<PresentationRemovalDirty>,
    mut state: ResMut<SelectionPresentationState>,
    mut dirty: ResMut<PresentationDirty>,
) {
    dirty.remove(
        PresentationDirty::SELECTION_PICK_VOLUMES
            | PresentationDirty::SELECTION_MARKER
            | PresentationDirty::BUILD_PREVIEW_VISIBILITY
            | PresentationDirty::BUILD_PREVIEW_VISUAL
            | PresentationDirty::FIELD_PREVIEW_VISIBILITY
            | PresentationDirty::FIELD_PREVIEW_VISUAL,
    );

    let owner_removed = removal_dirty.take_selection_owner_removed();
    let removed_lanes = removal_dirty
        .take(PresentationDirty::SELECTION_PICK_VOLUMES | PresentationDirty::SELECTION_MARKER);

    let assets_changed = inputs.assets.is_changed();
    let configs_changed = inputs
        .configs
        .as_ref()
        .is_some_and(|resource| resource.is_changed());
    let construction_catalog_changed = inputs
        .construction_catalog
        .as_ref()
        .is_some_and(|resource| resource.is_changed());
    let wildlife_registry_changed = inputs
        .wildlife_registry
        .as_ref()
        .is_some_and(|resource| resource.is_changed());
    let exploration_changed = exploration_tracker
        .capture(
            inputs.exploration.as_deref(),
            inputs.exploration_mode.as_deref(),
        )
        .any();

    let pick_volumes = !queries.changed_pick_volume_owners.is_empty()
        || removed_lanes.contains(PresentationDirty::SELECTION_PICK_VOLUMES)
        || owner_removed
        || assets_changed
        || configs_changed
        || exploration_changed
        || (queries.pick_volumes.is_empty() && !queries.pick_volume_owners.is_empty());

    let selected_entity = inputs.ui_state.selected_entity;
    let selected_entity_changed = state.selected_entity != selected_entity;
    state.selected_entity = selected_entity;

    let field_designation = inputs.field_designation.get().clone();
    let field_designation_changed = state.field_designation != field_designation;
    state.field_designation = field_designation;

    let field_designation_preview = inputs.ui_state.field_designation_preview.clone();
    let field_designation_preview_changed =
        state.field_designation_preview != field_designation_preview;
    state.field_designation_preview = field_designation_preview;

    let marker_inputs_removed = removed_lanes.contains(PresentationDirty::SELECTION_MARKER);
    let selection_marker = assets_changed
        || configs_changed
        || construction_catalog_changed
        || wildlife_registry_changed
        || exploration_changed
        || !queries.added_selection_markers.is_empty()
        || selected_entity_changed
        || selected_entity.is_some_and(|selected| {
            match inspectables.classify_inspectable_entity(selected) {
                Some(
                    InspectableEntity::Citizen(entity)
                    | InspectableEntity::Wildlife(entity)
                    | InspectableEntity::ConstructionSite(entity)
                    | InspectableEntity::Building(entity)
                    | InspectableEntity::StarterStash(entity)
                    | InspectableEntity::ResourceNode(entity)
                    | InspectableEntity::CultivatedField(entity),
                ) => {
                    queries.changed_marker_spatial_inputs.contains(entity) || marker_inputs_removed
                }
                Some(InspectableEntity::Job(entity)) => {
                    queries.changed_job_inputs.contains(entity)
                        || !queries.changed_storage_inputs.is_empty()
                        || !queries.changed_marker_spatial_inputs.is_empty()
                        || marker_inputs_removed
                }
                None => {
                    marker_inputs_removed
                        || queries.changed_marker_spatial_inputs.contains(selected)
                        || queries.changed_job_inputs.contains(selected)
                }
            }
        });

    let build_preview_visibility =
        inputs.build_placement.is_changed() || !queries.added_build_previews.is_empty();
    let build_preview_visual = inputs.ui_state.is_changed()
        || inputs.build_placement.is_changed()
        || !queries.added_build_previews.is_empty();
    let field_preview_visibility = field_designation_changed
        || field_designation_preview_changed
        || !queries.added_field_previews.is_empty();
    let field_preview_visual = field_designation_preview_changed
        || field_designation_changed
        || !queries.added_field_previews.is_empty();

    let mut lanes = PresentationDirty::empty();
    if pick_volumes {
        lanes.insert(PresentationDirty::SELECTION_PICK_VOLUMES);
    }
    if selection_marker {
        lanes.insert(PresentationDirty::SELECTION_MARKER);
    }
    if build_preview_visibility {
        lanes.insert(PresentationDirty::BUILD_PREVIEW_VISIBILITY);
    }
    if build_preview_visual {
        lanes.insert(PresentationDirty::BUILD_PREVIEW_VISUAL);
    }
    if field_preview_visibility {
        lanes.insert(PresentationDirty::FIELD_PREVIEW_VISIBILITY);
    }
    if field_preview_visual {
        lanes.insert(PresentationDirty::FIELD_PREVIEW_VISUAL);
    }
    dirty.insert(lanes);
}

pub fn should_sync_selection_pick_volumes(dirty: Res<PresentationDirty>) -> bool {
    dirty.contains(PresentationDirty::SELECTION_PICK_VOLUMES)
}

pub fn should_sync_selection_marker(dirty: Res<PresentationDirty>) -> bool {
    dirty.contains(PresentationDirty::SELECTION_MARKER)
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::gameplay::presentation::runtime::selection::test_support::{
        selection_dirty_test_app, selection_test_world,
    };
    use crate::gameplay::ui::{BuildPreviewHoverState, FieldDesignationPreviewState};

    #[test]
    fn selection_presentation_dirty_clears_after_initial_sync() {
        let mut app = selection_dirty_test_app();
        let resource = app
            .world_mut()
            .spawn((
                ResourceNode,
                GridPosition::new(5, 7),
                PickVolumeTarget {
                    elevation: 0.08,
                    padding: Vec3::new(0.44, 0.32, 0.44),
                    priority: WorldSelectionPriority::ResourceNode,
                },
                Transform::from_translation(Vec3::new(5.5, 0.3, 7.5))
                    .with_scale(Vec3::new(1.1, 0.6, 0.9)),
            ))
            .id();
        app.world_mut().resource_mut::<UiState>().selected_entity = Some(resource);
        app.world_mut()
            .resource_mut::<crate::gameplay::world::WorldExplorationState>()
            .set_cell_discovered(GridPosition::new(5, 7));
        app.update();
        assert_eq!(
            *app.world().resource::<PresentationDirty>(),
            PresentationDirty::SELECTION_PICK_VOLUMES
                | PresentationDirty::SELECTION_MARKER
                | PresentationDirty::BUILD_PREVIEW_VISIBILITY
                | PresentationDirty::BUILD_PREVIEW_VISUAL
                | PresentationDirty::FIELD_PREVIEW_VISIBILITY
                | PresentationDirty::FIELD_PREVIEW_VISUAL
        );

        app.update();
        assert_eq!(
            *app.world().resource::<PresentationDirty>(),
            PresentationDirty::default()
        );
    }

    #[test]
    fn selection_marker_dirty_ignores_hover_only_ui_state_changes() {
        let mut app = selection_dirty_test_app();
        let resource = app
            .world_mut()
            .spawn((ResourceNode, GridPosition::new(5, 7)))
            .id();
        app.world_mut().resource_mut::<UiState>().selected_entity = Some(resource);
        app.world_mut()
            .resource_mut::<crate::gameplay::world::WorldExplorationState>()
            .set_cell_discovered(GridPosition::new(5, 7));
        app.update();
        app.update();

        app.world_mut()
            .resource_mut::<UiState>()
            .build_preview_hover = BuildPreviewHoverState::WorldPoint;
        app.update();

        assert_eq!(
            *app.world().resource::<PresentationDirty>(),
            PresentationDirty::BUILD_PREVIEW_VISUAL
        );
    }

    #[test]
    fn selection_marker_dirty_tracks_selected_entity_movement() {
        let mut app = selection_dirty_test_app();
        let resource = app
            .world_mut()
            .spawn((ResourceNode, GridPosition::new(5, 7)))
            .id();
        app.world_mut().resource_mut::<UiState>().selected_entity = Some(resource);
        app.world_mut()
            .resource_mut::<crate::gameplay::world::WorldExplorationState>()
            .set_cell_discovered(GridPosition::new(5, 7));
        app.update();
        app.update();

        app.world_mut()
            .entity_mut(resource)
            .insert(GridPosition::new(6, 8));
        app.update();

        assert_eq!(
            *app.world().resource::<PresentationDirty>(),
            PresentationDirty::SELECTION_MARKER
        );
    }

    #[test]
    fn selection_pick_volumes_dirty_tracks_owner_churn() {
        let mut app = selection_dirty_test_app();
        let citizen = app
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

        app.update();
        app.update();

        app.world_mut().entity_mut(citizen).insert(
            Transform::from_translation(Vec3::new(2.0, 0.5, 3.0))
                .with_scale(Vec3::new(0.6, 0.80, 0.5)),
        );
        app.update();

        assert_eq!(
            *app.world().resource::<PresentationDirty>(),
            PresentationDirty::SELECTION_PICK_VOLUMES
        );
    }

    #[test]
    fn removing_pick_volume_target_marks_only_pick_volume_dirty() {
        let mut app = selection_dirty_test_app();
        let citizen = app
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

        app.update();
        app.update();

        app.world_mut()
            .entity_mut(citizen)
            .remove::<PickVolumeTarget>();
        app.update();

        assert_eq!(
            *app.world().resource::<PresentationDirty>(),
            PresentationDirty::SELECTION_PICK_VOLUMES
        );
    }

    #[test]
    fn build_preview_dirty_conditions_ignore_stable_state() {
        let mut world = selection_test_world();
        world.spawn(BuildPreviewMarker);
        let mut dirty_state = SystemState::<(
            SelectionPresentationDirtyInputs,
            InspectableQueries,
            SelectionPresentationDirtyQueries,
            ResMut<SelectionExplorationPresentationTracker>,
            ResMut<PresentationRemovalDirty>,
            ResMut<SelectionPresentationState>,
            ResMut<PresentationDirty>,
        )>::new(&mut world);

        {
            let (inputs, inspectables, queries, exploration_tracker, removal_dirty, state, dirty) =
                dirty_state.get_mut(&mut world);
            refresh_selection_presentation_dirty(
                inputs,
                inspectables,
                queries,
                exploration_tracker,
                removal_dirty,
                state,
                dirty,
            );
        }
        dirty_state.apply(&mut world);

        let dirty = *world.resource::<PresentationDirty>();
        assert!(dirty.contains(PresentationDirty::BUILD_PREVIEW_VISIBILITY));
        assert!(dirty.contains(PresentationDirty::BUILD_PREVIEW_VISUAL));
        assert!(!dirty.contains(PresentationDirty::FIELD_PREVIEW_VISIBILITY));
        assert!(!dirty.contains(PresentationDirty::FIELD_PREVIEW_VISUAL));

        world.clear_trackers();
        world.insert_resource(PresentationDirty::default());

        {
            let (inputs, inspectables, queries, exploration_tracker, removal_dirty, state, dirty) =
                dirty_state.get_mut(&mut world);
            refresh_selection_presentation_dirty(
                inputs,
                inspectables,
                queries,
                exploration_tracker,
                removal_dirty,
                state,
                dirty,
            );
        }
        dirty_state.apply(&mut world);

        let dirty = *world.resource::<PresentationDirty>();
        assert!(!dirty.contains(PresentationDirty::BUILD_PREVIEW_VISIBILITY));
        assert!(!dirty.contains(PresentationDirty::BUILD_PREVIEW_VISUAL));
        assert!(!dirty.contains(PresentationDirty::FIELD_PREVIEW_VISIBILITY));
        assert!(!dirty.contains(PresentationDirty::FIELD_PREVIEW_VISUAL));

        world.resource_mut::<UiState>().build_preview_hover = BuildPreviewHoverState::WorldPoint;
        world.insert_resource(PresentationDirty::default());

        {
            let (inputs, inspectables, queries, exploration_tracker, removal_dirty, state, dirty) =
                dirty_state.get_mut(&mut world);
            refresh_selection_presentation_dirty(
                inputs,
                inspectables,
                queries,
                exploration_tracker,
                removal_dirty,
                state,
                dirty,
            );
        }
        dirty_state.apply(&mut world);

        assert!(
            world
                .resource::<PresentationDirty>()
                .contains(PresentationDirty::BUILD_PREVIEW_VISUAL)
        );
        assert!(
            !world
                .resource::<PresentationDirty>()
                .contains(PresentationDirty::FIELD_PREVIEW_VISUAL)
        );
        assert!(
            !world
                .resource::<PresentationDirty>()
                .contains(PresentationDirty::FIELD_PREVIEW_VISIBILITY)
        );

        world.resource_mut::<UiState>().field_designation_preview =
            FieldDesignationPreviewState::WorldPoint;
        world.insert_resource(PresentationDirty::default());

        {
            let (inputs, inspectables, queries, exploration_tracker, removal_dirty, state, dirty) =
                dirty_state.get_mut(&mut world);
            refresh_selection_presentation_dirty(
                inputs,
                inspectables,
                queries,
                exploration_tracker,
                removal_dirty,
                state,
                dirty,
            );
        }
        dirty_state.apply(&mut world);

        assert!(
            world
                .resource::<PresentationDirty>()
                .contains(PresentationDirty::FIELD_PREVIEW_VISUAL)
        );
        assert!(
            world
                .resource::<PresentationDirty>()
                .contains(PresentationDirty::FIELD_PREVIEW_VISIBILITY)
        );
    }

    #[test]
    fn exploration_changes_mark_pick_volume_and_selection_marker_lanes() {
        let mut app = selection_dirty_test_app();
        let resource = app
            .world_mut()
            .spawn((
                ResourceNode,
                GridPosition::new(5, 7),
                PickVolumeTarget {
                    elevation: 0.08,
                    padding: Vec3::new(0.44, 0.32, 0.44),
                    priority: WorldSelectionPriority::ResourceNode,
                },
                Transform::from_translation(Vec3::new(5.5, 0.3, 7.5))
                    .with_scale(Vec3::new(1.1, 0.6, 0.9)),
            ))
            .id();
        app.world_mut().resource_mut::<UiState>().selected_entity = Some(resource);
        app.world_mut()
            .resource_mut::<crate::gameplay::world::WorldExplorationState>()
            .set_cell_discovered(GridPosition::new(5, 7));
        app.update();
        app.update();

        app.world_mut()
            .resource_mut::<crate::gameplay::world::WorldExplorationState>()
            .set_cell_visible(GridPosition::new(2, 2));
        app.update();

        assert_eq!(
            *app.world().resource::<PresentationDirty>(),
            PresentationDirty::SELECTION_PICK_VOLUMES | PresentationDirty::SELECTION_MARKER
        );
    }

    #[test]
    fn debug_view_toggle_marks_pick_volume_and_selection_marker_lanes() {
        let mut app = selection_dirty_test_app();
        let resource = app
            .world_mut()
            .spawn((
                ResourceNode,
                GridPosition::new(5, 7),
                PickVolumeTarget {
                    elevation: 0.08,
                    padding: Vec3::new(0.44, 0.32, 0.44),
                    priority: WorldSelectionPriority::ResourceNode,
                },
                Transform::from_translation(Vec3::new(5.5, 0.3, 7.5))
                    .with_scale(Vec3::new(1.1, 0.6, 0.9)),
            ))
            .id();
        app.world_mut().resource_mut::<UiState>().selected_entity = Some(resource);
        app.world_mut()
            .resource_mut::<crate::gameplay::world::WorldExplorationState>()
            .set_cell_discovered(GridPosition::new(5, 7));
        app.update();
        app.update();

        app.world_mut()
            .resource_mut::<crate::gameplay::world::ExplorationPresentationMode>()
            .toggle();
        app.update();

        assert_eq!(
            *app.world().resource::<PresentationDirty>(),
            PresentationDirty::SELECTION_PICK_VOLUMES | PresentationDirty::SELECTION_MARKER
        );
    }

    #[test]
    fn selection_marker_hides_when_selected_wildlife_becomes_hidden_in_normal_mode() {
        let mut app = selection_dirty_test_app();
        let wildlife = app
            .world_mut()
            .spawn((
                Wildlife,
                GridPosition::new(5, 2),
                WildlifeSpeciesId::from_authored_key("wild_pig"),
                LifeState::Alive,
                PickVolumeTarget {
                    elevation: 0.12,
                    padding: Vec3::new(0.38, 0.72, 0.46),
                    priority: WorldSelectionPriority::Citizen,
                },
                Transform::from_translation(Vec3::new(5.5, 0.4, 2.5))
                    .with_scale(Vec3::new(0.8, 0.8, 0.8)),
            ))
            .id();
        app.world_mut()
            .resource_mut::<crate::gameplay::world::WorldExplorationState>()
            .set_cell_visible(GridPosition::new(5, 2));
        app.world_mut().resource_mut::<UiState>().selected_entity = Some(wildlife);
        app.update();
        app.update();

        app.world_mut()
            .resource_mut::<crate::gameplay::world::WorldExplorationState>()
            .clear_visible_cells();
        app.update();

        let world = app.world_mut();
        let marker_visibility = world
            .query_filtered::<&Visibility, With<SelectionMarker>>()
            .single(world)
            .unwrap();
        assert_eq!(*marker_visibility, Visibility::Hidden);
    }
}
