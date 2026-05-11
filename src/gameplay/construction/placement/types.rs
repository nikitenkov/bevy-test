use super::super::catalog::ConstructionLookupError;
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedPlacement {
    pub footprint: RasterizedFootprint,
    pub interaction_cells: Vec<GridPosition>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlacementFailureReason {
    OutOfBounds,
    BlockedByTerrain(TerrainKind),
    BlockedByBuilding,
    BlockedByConstructionSite,
    BlockedByResourceNode,
    NoReachableInteractionFringe,
}

impl std::fmt::Display for PlacementFailureReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OutOfBounds => f.write_str("placement is out of bounds"),
            Self::BlockedByTerrain(terrain) => write!(
                f,
                "placement blocked by terrain: {}",
                TerrainRegistry::shared().display_key(*terrain)
            ),
            Self::BlockedByBuilding => f.write_str("placement blocked by existing building"),
            Self::BlockedByConstructionSite => {
                f.write_str("placement blocked by construction site")
            }
            Self::BlockedByResourceNode => f.write_str("placement blocked by resource node"),
            Self::NoReachableInteractionFringe => {
                f.write_str("no reachable interaction fringe around placement")
            }
        }
    }
}

impl std::error::Error for PlacementFailureReason {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BuildingPlacementPolicyError {
    #[error("building is locked for settlement")]
    LockedForSettlement,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BuildingPlacementValidationError {
    #[error(transparent)]
    Content(ConstructionContentError),
    #[error(transparent)]
    Policy(BuildingPlacementPolicyError),
    #[error(transparent)]
    Geometry(PlacementFailureReason),
}

impl From<ConstructionLookupError> for BuildingPlacementValidationError {
    fn from(value: ConstructionLookupError) -> Self {
        Self::Content(value.into())
    }
}

impl From<ConstructionContentError> for BuildingPlacementValidationError {
    fn from(value: ConstructionContentError) -> Self {
        Self::Content(value)
    }
}

impl From<BuildingPlacementPolicyError> for BuildingPlacementValidationError {
    fn from(value: BuildingPlacementPolicyError) -> Self {
        Self::Policy(value)
    }
}

impl From<PlacementFailureReason> for BuildingPlacementValidationError {
    fn from(value: PlacementFailureReason) -> Self {
        Self::Geometry(value)
    }
}

#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct RuntimeBuildingPlacement {
    pub settlement: Entity,
    pub building: BuildingContentId,
    pub anchor: GridPosition,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptedBuildingPlacement {
    pub settlement: Entity,
    pub building: BuildingContentId,
    pub anchor: GridPosition,
}

impl From<ScriptedBuildingPlacement> for RuntimeBuildingPlacement {
    fn from(value: ScriptedBuildingPlacement) -> Self {
        Self {
            settlement: value.settlement,
            building: value.building,
            anchor: value.anchor,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedRuntimeBuildingPlacement {
    pub request: RuntimeBuildingPlacement,
    pub validated: ValidatedPlacement,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RuntimeBuildingPlacementError {
    #[error("missing navigation grid")]
    MissingNavigationGrid,
    #[error("missing settlement unlock state")]
    MissingSettlementUnlockState,
    #[error(transparent)]
    InvalidPlacement(BuildingPlacementValidationError),
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlannedAgentDisplacement {
    pub entity: Entity,
    pub target_cell: GridPosition,
    pub target_world: Vec2,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RuntimeBuildingPlacementPlan {
    pub placement: ValidatedRuntimeBuildingPlacement,
    pub displaced_agents: Vec<PlannedAgentDisplacement>,
}
