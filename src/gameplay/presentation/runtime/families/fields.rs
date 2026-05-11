use super::*;
use crate::gameplay::farming::{
    CropCatalog, CultivatedField, FieldCellStates, FieldCrop, FieldFootprint, FieldHarvestState,
    FieldLifecycleStage, FieldSeasonalWorkState,
};
use crate::gameplay::presentation::placeholder::{
    CultivatedFieldCellVisualDescriptor, CultivatedFieldVisualDescriptor, PlaceholderAssets,
    PlaceholderVisualSpec, cultivated_field_cell_visual_stage,
    cultivated_field_placeholder_visual_spec, cultivated_field_visual_stage,
};
use crate::gameplay::presentation::support::FIELD_INTERACTION_METADATA;

pub const FIELD_VISUAL_FAMILY: FamilyVisualRegistration = FamilyVisualRegistration {
    definition: FamilyVisualDefinition {
        dirty_lane: PresentationDirty::FIELD_VISUALS,
        runtime: FamilyVisualRuntimeConfig {
            label_prefix: "CultivatedField",
            selection_priority: FIELD_INTERACTION_METADATA.selection_priority,
        },
        dirty_policy: FamilyVisualDirtyPolicy {
            query_changes: changed_field_family_inputs,
            resource_dependencies: FamilyVisualResourceDependencies::from_bits_retain(
                FamilyVisualResourceDependencies::ASSETS.bits()
                    | FamilyVisualResourceDependencies::CROP_CATALOG.bits(),
            ),
            dependent_lanes: PresentationDirty::empty(),
        },
    },
    add_to_app: register_field_visual_family,
    #[cfg(test)]
    add_to_schedule: register_field_visual_family_schedule,
};

#[derive(SystemParam)]
pub struct FieldEntityQueries<'w, 's> {
    crop_catalog: Option<Res<'w, CropCatalog>>,
    fields: Query<
        'w,
        's,
        (
            &'static FieldFootprint,
            &'static FieldCrop,
            &'static FieldLifecycleStage,
            &'static FieldSeasonalWorkState,
            &'static FieldHarvestState,
            Option<&'static FieldCellStates>,
        ),
        With<CultivatedField>,
    >,
}

fn register_field_visual_family(app: &mut App, family: FamilyVisualDefinition) {
    app.add_systems(
        Update,
        sync_field_visuals
            .run_if(move |dirty: Res<PresentationDirty>| {
                family_lane_dirty(family.dirty_lane, dirty)
            })
            .in_set(PresentationSyncPhaseSet::FamilyVisuals),
    );
}

#[cfg(test)]
fn register_field_visual_family_schedule(schedule: &mut Schedule, family: FamilyVisualDefinition) {
    schedule.add_systems(
        sync_field_visuals
            .run_if(move |dirty: Res<PresentationDirty>| {
                family_lane_dirty(family.dirty_lane, dirty)
            })
            .in_set(PresentationSyncPhaseSet::FamilyVisuals),
    );
}

fn sync_field_visuals(
    mut commands: Commands,
    assets: Res<PlaceholderAssets>,
    pieces_query: Query<(Entity, &LandmarkVisualPiece)>,
    field_entities: Query<Entity, With<CultivatedField>>,
    queries: FieldEntityQueries,
) {
    sync_landmark_family_visuals(
        &mut commands,
        &pieces_query,
        &field_entities,
        &queries,
        FIELD_VISUAL_FAMILY.definition.runtime,
        pick_volume_target_from_metadata(FIELD_INTERACTION_METADATA),
        |queries, entity| field_visual_spec(queries, entity, &assets),
    );
}

pub fn field_visual_spec(
    queries: &FieldEntityQueries,
    entity: Entity,
    assets: &PlaceholderAssets,
) -> Option<PlaceholderVisualSpec> {
    let (footprint, crop, lifecycle_stage, work_state, harvest_state, cell_states) =
        queries.fields.get(entity).ok()?;
    let (crop_label, crop_presentation_id) = queries
        .crop_catalog
        .as_deref()
        .and_then(|catalog| catalog.try_definition(crop.0))
        .map_or((None, None), |definition| {
            (
                Some(definition.field_label.to_string()),
                definition.presentation_id.as_ref().map(ToString::to_string),
            )
        });
    let descriptor = CultivatedFieldVisualDescriptor {
        footprint: footprint.clone(),
        stage: cultivated_field_visual_stage(*lifecycle_stage, work_state, *harvest_state),
        cell_stages: cell_states
            .into_iter()
            .flat_map(|states| states.iter())
            .map(|cell| CultivatedFieldCellVisualDescriptor {
                position: cell.position(),
                stage: cultivated_field_cell_visual_stage(cell),
            })
            .collect(),
        crop_label,
        crop_presentation_id,
    };
    cultivated_field_placeholder_visual_spec(&descriptor, assets)
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::gameplay::presentation::placeholder::placeholder_test_world;
    use crate::gameplay::world::Season;

    #[test]
    fn field_visual_spec_uses_crop_label_and_stage_inputs() {
        let mut world = placeholder_test_world(false);
        let field = world
            .spawn((
                CultivatedField,
                FieldCrop(crate::gameplay::farming::CropId::from_authored_key(
                    "barley",
                )),
                FieldFootprint::rectangle(GridRect::new(4, 5, 2, 2)),
                FieldLifecycleStage::Harvestable,
                FieldSeasonalWorkState::new(Season::Autumn),
                FieldHarvestState {
                    expected_units: 12,
                    harvested_units: 0,
                },
            ))
            .id();
        let assets = world.resource::<PlaceholderAssets>().clone();
        let mut state = SystemState::<FieldEntityQueries>::new(&mut world);
        let queries = state.get(&world);

        let spec = field_visual_spec(&queries, field, &assets).unwrap();

        assert_eq!(spec.root_label, "Barley Field Ready");
        assert_eq!(spec.transform.scale, Vec3::new(2.0, 0.08, 2.0));
        assert!(spec.pieces.iter().any(|piece| piece.label == "GrainRow0"));
    }

    #[test]
    fn field_visual_spec_threads_field_cell_states_into_mixed_visuals() {
        let mut world = placeholder_test_world(false);
        let footprint = FieldFootprint::rectangle(GridRect::new(4, 5, 2, 2));
        let mut cell_states = FieldCellStates::from_footprint(&footprint, Season::Autumn);
        *cell_states
            .get_mut(GridPosition::new(4, 5))
            .expect("field cell should exist")
            .lifecycle_stage_mut() = FieldLifecycleStage::Prepared;
        *cell_states
            .get_mut(GridPosition::new(5, 5))
            .expect("field cell should exist")
            .lifecycle_stage_mut() = FieldLifecycleStage::Sown;
        *cell_states
            .get_mut(GridPosition::new(4, 6))
            .expect("field cell should exist")
            .lifecycle_stage_mut() = FieldLifecycleStage::Harvestable;
        *cell_states
            .get_mut(GridPosition::new(4, 6))
            .expect("field cell should exist")
            .harvest_state_mut() = FieldHarvestState {
            expected_units: 3,
            harvested_units: 0,
        };
        let harvested = cell_states
            .get_mut(GridPosition::new(5, 6))
            .expect("field cell should exist");
        *harvested.lifecycle_stage_mut() = FieldLifecycleStage::Harvestable;
        *harvested.harvest_state_mut() = FieldHarvestState {
            expected_units: 3,
            harvested_units: 3,
        };

        let field = world
            .spawn((
                CultivatedField,
                FieldCrop(crate::gameplay::farming::CropId::from_authored_key(
                    "barley",
                )),
                footprint,
                FieldLifecycleStage::Growing,
                FieldSeasonalWorkState::new(Season::Autumn),
                FieldHarvestState::default(),
                cell_states,
            ))
            .id();
        let assets = world.resource::<PlaceholderAssets>().clone();
        let mut state = SystemState::<FieldEntityQueries>::new(&mut world);
        let queries = state.get(&world);

        let spec = field_visual_spec(&queries, field, &assets).unwrap();

        assert_eq!(spec.root_label, "Barley Field Mixed");
        assert!(
            spec.pieces
                .iter()
                .any(|piece| piece.label == "Cell4_5PlowedBase")
        );
        assert!(
            spec.pieces
                .iter()
                .any(|piece| piece.label == "Cell5_5SownSeedWest")
        );
        assert!(
            spec.pieces
                .iter()
                .any(|piece| piece.label == "Cell4_6ReadyGrain")
        );
        assert!(
            spec.pieces
                .iter()
                .any(|piece| piece.label == "Cell5_6HarvestedCut")
        );
    }
}
