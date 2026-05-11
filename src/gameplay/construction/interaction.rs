use super::placement::{
    BuildingPlacementValidationError, RuntimeBuildingPlacement, RuntimeBuildingPlacementError,
    ValidatedRuntimeBuildingPlacement, place_regular_building_order,
    prepare_regular_runtime_building_placement,
};
use super::*;

pub type PlaceBuildingRequest = RuntimeBuildingPlacement;

#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub enum BuildingPlacementOutcome {
    Queued {
        request: PlaceBuildingRequest,
        site: Entity,
    },
    Rejected {
        request: PlaceBuildingRequest,
        error: RuntimeBuildingPlacementError,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildingPlacementPreview {
    Unavailable,
    WorldPoint,
    Anchored {
        anchor: GridPosition,
        validation: Result<ValidatedRuntimeBuildingPlacement, BuildingPlacementValidationError>,
    },
}

#[derive(SystemParam)]
pub struct BuildingPlacementPreviewQueries<'w, 's> {
    construction_catalog: Res<'w, ConstructionCatalog>,
    navigation: Query<'w, 's, &'static NavigationGrid, With<WorldMap>>,
    settlement_unlocks: Query<'w, 's, &'static SettlementUnlockState>,
}

impl BuildingPlacementPreviewQueries<'_, '_> {
    pub fn preview_at_anchor(
        &self,
        settlement: Entity,
        building: BuildingContentId,
        anchor: GridPosition,
    ) -> BuildingPlacementPreview {
        let Ok(navigation) = self.navigation.single() else {
            return BuildingPlacementPreview::Unavailable;
        };
        let Ok(settlement_unlocks) = self.settlement_unlocks.get(settlement) else {
            return BuildingPlacementPreview::Unavailable;
        };

        let validation = prepare_regular_runtime_building_placement(
            &self.construction_catalog,
            settlement_unlocks,
            navigation,
            RuntimeBuildingPlacement {
                settlement,
                building,
                anchor,
            },
        );

        BuildingPlacementPreview::Anchored { anchor, validation }
    }

    pub fn preview_at_world_point(
        &self,
        settlement: Entity,
        building: BuildingContentId,
        world_position: Vec2,
    ) -> BuildingPlacementPreview {
        let Ok(navigation) = self.navigation.single() else {
            return BuildingPlacementPreview::Unavailable;
        };

        let Some(anchor) = navigation.world_to_cell(world_position) else {
            return BuildingPlacementPreview::WorldPoint;
        };

        self.preview_at_anchor(settlement, building, anchor)
    }
}

pub fn process_place_building_requests(
    mut placement: RuntimeBuildingPlacementContext,
    mut requests: ResMut<Messages<PlaceBuildingRequest>>,
    mut outcomes: MessageWriter<BuildingPlacementOutcome>,
) {
    for request in requests.drain() {
        match place_regular_building_order(&mut placement, request.clone()) {
            Ok(site) => {
                outcomes.write(BuildingPlacementOutcome::Queued { request, site });
            }
            Err(error) => {
                outcomes.write(BuildingPlacementOutcome::Rejected { request, error });
            }
        }
    }
}
