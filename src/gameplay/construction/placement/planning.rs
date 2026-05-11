use super::displacement::compute_displacement_targets;
use super::types::*;
use crate::prelude::*;

pub fn validate_anchored_building_placement(
    construction_catalog: &ConstructionCatalog,
    navigation: &NavigationGrid,
    building: &BuildingContentId,
    anchor: GridPosition,
) -> Result<ValidatedPlacement, BuildingPlacementValidationError> {
    let footprint = construction_catalog
        .lookup_building_footprint(building, anchor, navigation.cell_size())
        .map_err(BuildingPlacementValidationError::from)?;
    validate_building_placement(navigation, footprint)
        .map_err(BuildingPlacementValidationError::from)
}

fn validate_regular_anchored_building_placement(
    construction_catalog: &ConstructionCatalog,
    settlement_unlocks: &SettlementUnlockState,
    navigation: &NavigationGrid,
    building: &BuildingContentId,
    anchor: GridPosition,
) -> Result<ValidatedPlacement, BuildingPlacementValidationError> {
    if let Err(error) = construction_catalog.lookup_definition(building) {
        return Err(error.into());
    }
    if !is_building_content_unlocked_for_settlement(
        construction_catalog,
        settlement_unlocks,
        building,
    ) {
        return Err(BuildingPlacementPolicyError::LockedForSettlement.into());
    }

    validate_anchored_building_placement(construction_catalog, navigation, building, anchor)
}

enum PlacementAuthorization<'a> {
    Regular(&'a SettlementUnlockState),
    Scripted,
}

fn prepare_runtime_building_placement(
    construction_catalog: &ConstructionCatalog,
    navigation: &NavigationGrid,
    request: RuntimeBuildingPlacement,
    authorization: PlacementAuthorization<'_>,
) -> Result<ValidatedRuntimeBuildingPlacement, BuildingPlacementValidationError> {
    let validated = match authorization {
        PlacementAuthorization::Regular(settlement_unlocks) => {
            validate_regular_anchored_building_placement(
                construction_catalog,
                settlement_unlocks,
                navigation,
                &request.building,
                request.anchor,
            )
        }
        PlacementAuthorization::Scripted => validate_anchored_building_placement(
            construction_catalog,
            navigation,
            &request.building,
            request.anchor,
        ),
    }?;

    Ok(ValidatedRuntimeBuildingPlacement { request, validated })
}

pub fn prepare_scripted_runtime_building_placement(
    construction_catalog: &ConstructionCatalog,
    navigation: &NavigationGrid,
    request: ScriptedBuildingPlacement,
) -> Result<ValidatedRuntimeBuildingPlacement, BuildingPlacementValidationError> {
    prepare_runtime_building_placement(
        construction_catalog,
        navigation,
        request.into(),
        PlacementAuthorization::Scripted,
    )
}

pub fn prepare_regular_runtime_building_placement(
    construction_catalog: &ConstructionCatalog,
    settlement_unlocks: &SettlementUnlockState,
    navigation: &NavigationGrid,
    request: RuntimeBuildingPlacement,
) -> Result<ValidatedRuntimeBuildingPlacement, BuildingPlacementValidationError> {
    prepare_runtime_building_placement(
        construction_catalog,
        navigation,
        request,
        PlacementAuthorization::Regular(settlement_unlocks),
    )
}

fn plan_agent_displacement(
    navigation: &NavigationGrid,
    validated: &ValidatedPlacement,
    footprint_occupants: &[(Entity, GridPosition)],
) -> Vec<PlannedAgentDisplacement> {
    compute_displacement_targets(
        validated.footprint.cells(),
        &validated.interaction_cells,
        footprint_occupants,
    )
    .into_iter()
    .map(|(entity, target_cell)| PlannedAgentDisplacement {
        entity,
        target_cell,
        target_world: navigation.cell_center(target_cell),
    })
    .collect()
}

pub fn build_runtime_building_placement_plan(
    navigation: &NavigationGrid,
    placement: ValidatedRuntimeBuildingPlacement,
    footprint_occupants: &[(Entity, GridPosition)],
) -> RuntimeBuildingPlacementPlan {
    let displaced_agents =
        plan_agent_displacement(navigation, &placement.validated, footprint_occupants);

    RuntimeBuildingPlacementPlan {
        placement,
        displaced_agents,
    }
}
