#[cfg(test)]
use super::FieldCellState;
use super::{
    CropCatalog, CultivatedField, FieldCellStates, FieldCrop, FieldFootprint, FieldHarvestState,
    FieldLifecycleStage, FieldPlacementContext, FieldPlacementFailureReason,
    FieldSeasonalWorkState, ProposedFieldPlacement, ValidatedFieldPlacement,
    validate_field_placement,
};
use crate::gameplay::settlement::{
    BelongsToSettlement, Settlement, SettlementSimulationDirtyReason, SettlementSimulationDirtying,
    queue_jobs_planning_inputs_dirty_entities,
};
use crate::gameplay::world::{
    GridRect, NavigationGrid, WORLD_CALENDAR, WorldMap, WorldSeasonState,
};
use crate::prelude::*;

#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct PlaceFieldRequest {
    pub settlement: Entity,
    pub crop: super::CropId,
    pub footprint: FieldFootprint,
}

impl From<PlaceFieldRequest> for ProposedFieldPlacement {
    fn from(value: PlaceFieldRequest) -> Self {
        Self {
            settlement: value.settlement,
            crop: value.crop,
            footprint: value.footprint,
        }
    }
}

#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub enum FieldPlacementOutcome {
    Placed {
        request: PlaceFieldRequest,
        field: Entity,
    },
    Rejected {
        request: PlaceFieldRequest,
        error: RuntimeFieldPlacementError,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldPlacementPreview {
    Unavailable,
    Rect {
        rect: GridRect,
        validation: Result<ValidatedFieldPlacement, FieldPlacementFailureReason>,
    },
}

#[derive(SystemParam)]
pub struct FieldPlacementPreviewQueries<'w, 's> {
    crop_catalog: Option<Res<'w, CropCatalog>>,
    navigation: Query<'w, 's, &'static NavigationGrid, With<WorldMap>>,
    settlements: Query<'w, 's, Entity, With<Settlement>>,
    fields: Query<'w, 's, &'static FieldFootprint, With<CultivatedField>>,
}

impl FieldPlacementPreviewQueries<'_, '_> {
    pub fn preview_at_rect(
        &self,
        settlement: Entity,
        crop: super::CropId,
        rect: GridRect,
    ) -> FieldPlacementPreview {
        let Some(crop_catalog) = self.crop_catalog.as_deref() else {
            return FieldPlacementPreview::Unavailable;
        };
        let Ok(navigation) = self.navigation.single() else {
            return FieldPlacementPreview::Unavailable;
        };

        let settlements = self.settlements.iter().collect::<Vec<_>>();
        let existing_fields = self.fields.iter().cloned().collect::<Vec<_>>();
        let request = ProposedFieldPlacement {
            settlement,
            crop,
            footprint: FieldFootprint::rectangle(rect),
        };
        let validation = validate_field_placement(
            &FieldPlacementContext {
                crop_catalog,
                navigation,
                settlements: &settlements,
                existing_fields: &existing_fields,
            },
            request,
        );

        FieldPlacementPreview::Rect { rect, validation }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RuntimeFieldPlacementError {
    #[error("missing crop catalog")]
    MissingCropCatalog,
    #[error("missing navigation grid")]
    MissingNavigationGrid,
    #[error(transparent)]
    InvalidPlacement(FieldPlacementFailureReason),
}

impl From<FieldPlacementFailureReason> for RuntimeFieldPlacementError {
    fn from(value: FieldPlacementFailureReason) -> Self {
        Self::InvalidPlacement(value)
    }
}

#[derive(SystemParam)]
pub struct RuntimeFieldPlacementContext<'w, 's> {
    commands: Commands<'w, 's>,
    crop_catalog: Option<Res<'w, CropCatalog>>,
    navigation: Query<'w, 's, &'static NavigationGrid, With<WorldMap>>,
    settlements: Query<'w, 's, Entity, With<Settlement>>,
    fields: Query<'w, 's, &'static FieldFootprint, With<CultivatedField>>,
    season: Option<Res<'w, WorldSeasonState>>,
    dirtying: SettlementSimulationDirtying<'w, 's>,
}

impl RuntimeFieldPlacementContext<'_, '_> {
    pub fn place_field(
        &mut self,
        request: PlaceFieldRequest,
    ) -> Result<Entity, RuntimeFieldPlacementError> {
        self.place_field_with_pending(request, &[])
    }

    pub fn place_field_with_pending(
        &mut self,
        request: PlaceFieldRequest,
        pending_fields: &[FieldFootprint],
    ) -> Result<Entity, RuntimeFieldPlacementError> {
        let validated = self.validate(request, pending_fields)?;
        Ok(self.commit(validated))
    }

    fn validate(
        &self,
        request: PlaceFieldRequest,
        pending_fields: &[FieldFootprint],
    ) -> Result<ValidatedFieldPlacement, RuntimeFieldPlacementError> {
        let navigation = self
            .navigation
            .single()
            .map_err(|_| RuntimeFieldPlacementError::MissingNavigationGrid)?;
        let crop_catalog = self
            .crop_catalog
            .as_deref()
            .ok_or(RuntimeFieldPlacementError::MissingCropCatalog)?;
        let settlements = self.settlements.iter().collect::<Vec<_>>();
        let mut existing_fields = self.fields.iter().cloned().collect::<Vec<_>>();
        existing_fields.extend_from_slice(pending_fields);

        validate_field_placement(
            &FieldPlacementContext {
                crop_catalog,
                navigation,
                settlements: &settlements,
                existing_fields: &existing_fields,
            },
            request.into(),
        )
        .map_err(RuntimeFieldPlacementError::from)
    }

    fn commit(&mut self, placement: ValidatedFieldPlacement) -> Entity {
        let settlement = placement.request.settlement;
        let season = self
            .season
            .as_deref()
            .map(|state| state.current())
            .unwrap_or_else(|| WORLD_CALENDAR.default_start_season());
        let footprint = placement.request.footprint;
        let field = self
            .commands
            .spawn((
                Name::new("Cultivated Field"),
                CultivatedField,
                BelongsToSettlement(settlement),
                FieldCrop(placement.request.crop),
                footprint.clone(),
                FieldCellStates::from_footprint(&footprint, season),
                FieldLifecycleStage::Fallow,
                FieldSeasonalWorkState::new(season),
                FieldHarvestState::default(),
            ))
            .id();

        self.dirtying.mark_settlement_dirty(
            settlement,
            SettlementSimulationDirtyReason::JobsPlanningInputs,
        );
        queue_jobs_planning_inputs_dirty_entities(&mut self.commands, [settlement]);

        field
    }
}

pub fn process_place_field_requests(
    mut placement: RuntimeFieldPlacementContext,
    mut requests: ResMut<Messages<PlaceFieldRequest>>,
    mut outcomes: MessageWriter<FieldPlacementOutcome>,
) {
    let mut pending_fields = Vec::new();
    for request in requests.drain() {
        match placement.place_field_with_pending(request.clone(), &pending_fields) {
            Ok(field) => {
                pending_fields.push(request.footprint.clone());
                outcomes.write(FieldPlacementOutcome::Placed { request, field });
            }
            Err(error) => {
                outcomes.write(FieldPlacementOutcome::Rejected { request, error });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;
    use crate::gameplay::economy::ResourceCatalog;
    use crate::gameplay::settlement::{
        JobsPlanningInputDirtySettlements, PendingJobsPlanningInputDirtySettlements,
        SettlementBundle, SettlementId, SettlementSimulationDirtyFlags,
        mark_dirty_jobs_planning_inputs_from_simulation_changes,
    };
    use crate::gameplay::testing::fixtures::{NavigationGridBuilder, drain_messages};
    use crate::gameplay::world::{
        DynamicBlocker, GridPosition, GridRect, Season, WorldSeasonState,
    };

    fn install_crop_catalog(world: &mut World) {
        let resource_catalog = ResourceCatalog::load_from_assets().unwrap();
        world.insert_resource(CropCatalog::load_from_assets(&resource_catalog).unwrap());
    }

    fn spawn_settlement(app: &mut App) -> Entity {
        app.world_mut()
            .spawn(SettlementBundle::new(SettlementId::new(1), "Founders"))
            .id()
    }

    #[test]
    fn field_preview_queries_report_valid_and_blocked_rectangles() {
        let crop = super::super::CropId::from_authored_key("barley");
        let valid_rect = GridRect::new(2, 2, 2, 2);
        let blocked_rect = GridRect::new(4, 4, 2, 2);
        let mut navigation = NavigationGridBuilder::new(UVec2::new(8, 8), 1).build();
        navigation.apply_dynamic_cells(&[GridPosition::new(4, 4)], DynamicBlocker::Building);

        let mut world = World::new();
        install_crop_catalog(&mut world);
        world.spawn((WorldMap, navigation));
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "Founders"))
            .id();

        let mut system_state = SystemState::<FieldPlacementPreviewQueries>::new(&mut world);
        let queries = system_state.get(&world);

        assert!(matches!(
            queries.preview_at_rect(settlement, crop, valid_rect),
            FieldPlacementPreview::Rect {
                rect,
                validation: Ok(_),
            } if rect == valid_rect
        ));
        assert_eq!(
            queries.preview_at_rect(settlement, crop, blocked_rect),
            FieldPlacementPreview::Rect {
                rect: blocked_rect,
                validation: Err(FieldPlacementFailureReason::BlockedByBuilding),
            }
        );
    }

    #[test]
    fn place_field_requests_spawn_a_settlement_owned_field() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<PlaceFieldRequest>()
            .add_message::<FieldPlacementOutcome>();
        app.world_mut()
            .init_resource::<SettlementSimulationDirtyFlags>();
        app.world_mut()
            .init_resource::<JobsPlanningInputDirtySettlements>();
        app.world_mut()
            .init_resource::<PendingJobsPlanningInputDirtySettlements>();
        install_crop_catalog(app.world_mut());
        app.world_mut()
            .insert_resource(WorldSeasonState::new(Season::Summer));
        app.world_mut().spawn((
            WorldMap,
            NavigationGridBuilder::new(UVec2::new(8, 8), 1).build(),
        ));
        let settlement = spawn_settlement(&mut app);
        let request = PlaceFieldRequest {
            settlement,
            crop: super::super::CropId::from_authored_key("barley"),
            footprint: FieldFootprint::rectangle(GridRect::new(2, 2, 2, 2)),
        };
        app.world_mut().write_message(request.clone());

        app.world_mut()
            .run_system_once(process_place_field_requests)
            .unwrap();
        app.world_mut()
            .run_system_once(mark_dirty_jobs_planning_inputs_from_simulation_changes)
            .unwrap();

        let outcomes = drain_messages::<FieldPlacementOutcome>(&mut app);
        assert_eq!(outcomes.len(), 1);
        let field = match &outcomes[0] {
            FieldPlacementOutcome::Placed {
                request: placed,
                field,
            } => {
                assert_eq!(placed, &request);
                *field
            }
            FieldPlacementOutcome::Rejected { error, .. } => {
                panic!("expected placed field outcome, got {error:?}");
            }
        };

        let world = app.world_mut();
        assert!(world.get::<CultivatedField>(field).is_some());
        assert_eq!(
            world.get::<BelongsToSettlement>(field),
            Some(&BelongsToSettlement(settlement))
        );
        assert_eq!(
            world.get::<FieldCrop>(field),
            Some(&FieldCrop(super::super::CropId::from_authored_key(
                "barley"
            )))
        );
        assert_eq!(
            world.get::<FieldFootprint>(field),
            Some(&FieldFootprint::rectangle(GridRect::new(2, 2, 2, 2)))
        );
        assert_eq!(
            world.get::<FieldLifecycleStage>(field),
            Some(&FieldLifecycleStage::Fallow)
        );
        assert_eq!(
            world.get::<FieldSeasonalWorkState>(field),
            Some(&FieldSeasonalWorkState::new(Season::Summer))
        );
        let cells = world
            .get::<FieldCellStates>(field)
            .expect("placed field should initialize cell state");
        assert_eq!(
            cells
                .iter()
                .map(FieldCellState::position)
                .collect::<Vec<_>>(),
            vec![
                GridPosition::new(2, 2),
                GridPosition::new(3, 2),
                GridPosition::new(2, 3),
                GridPosition::new(3, 3),
            ]
        );
        assert!(
            cells
                .iter()
                .all(|cell| cell.lifecycle_stage() == FieldLifecycleStage::Fallow)
        );
        assert!(
            cells
                .iter()
                .all(|cell| cell.seasonal_work_state().season() == Season::Summer)
        );
        assert!(world.resource::<SettlementSimulationDirtyFlags>().is_dirty(
            settlement,
            SettlementSimulationDirtyReason::JobsPlanningInputs
        ));
    }

    #[test]
    fn rejected_field_requests_report_validation_errors_without_mutating_world() {
        let mut navigation = NavigationGridBuilder::new(UVec2::new(8, 8), 1).build();
        navigation.apply_dynamic_cells(&[GridPosition::new(3, 3)], DynamicBlocker::Building);

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<PlaceFieldRequest>()
            .add_message::<FieldPlacementOutcome>();
        install_crop_catalog(app.world_mut());
        app.world_mut().spawn((WorldMap, navigation));
        let settlement = spawn_settlement(&mut app);
        let request = PlaceFieldRequest {
            settlement,
            crop: super::super::CropId::from_authored_key("barley"),
            footprint: FieldFootprint::rectangle(GridRect::new(3, 3, 2, 2)),
        };
        app.world_mut().write_message(request.clone());

        app.world_mut()
            .run_system_once(process_place_field_requests)
            .unwrap();

        let outcomes = drain_messages::<FieldPlacementOutcome>(&mut app);
        assert_eq!(
            outcomes,
            vec![FieldPlacementOutcome::Rejected {
                request,
                error: RuntimeFieldPlacementError::InvalidPlacement(
                    FieldPlacementFailureReason::BlockedByBuilding,
                ),
            }]
        );
        assert_eq!(
            app.world_mut()
                .query_filtered::<Entity, With<CultivatedField>>()
                .iter(app.world())
                .count(),
            0
        );
    }

    #[test]
    fn later_requests_revalidate_against_existing_fields_before_spawning() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<PlaceFieldRequest>()
            .add_message::<FieldPlacementOutcome>();
        install_crop_catalog(app.world_mut());
        app.world_mut().spawn((
            WorldMap,
            NavigationGridBuilder::new(UVec2::new(8, 8), 1).build(),
        ));
        let settlement = spawn_settlement(&mut app);
        let first = PlaceFieldRequest {
            settlement,
            crop: super::super::CropId::from_authored_key("barley"),
            footprint: FieldFootprint::rectangle(GridRect::new(1, 1, 2, 2)),
        };
        let second = PlaceFieldRequest {
            settlement,
            crop: super::super::CropId::from_authored_key("barley"),
            footprint: FieldFootprint::rectangle(GridRect::new(2, 2, 2, 2)),
        };
        app.world_mut().write_message(first.clone());
        app.world_mut().write_message(second.clone());

        app.world_mut()
            .run_system_once(process_place_field_requests)
            .unwrap();

        let outcomes = drain_messages::<FieldPlacementOutcome>(&mut app);
        assert_eq!(outcomes.len(), 2);
        assert!(matches!(
            &outcomes[0],
            FieldPlacementOutcome::Placed { request, .. } if request == &first
        ));
        assert_eq!(
            outcomes[1],
            FieldPlacementOutcome::Rejected {
                request: second,
                error: RuntimeFieldPlacementError::InvalidPlacement(
                    FieldPlacementFailureReason::BlockedByExistingField,
                ),
            }
        );
    }
}
