use crate::gameplay::construction::{
    catalog::ConstructionLookupError,
    prelude::{BuildingCapabilityId, BuildingContentId},
};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConstructionCapabilityRuntimeError {
    #[error("building capability `{capability_id}` unexpectedly had no runtime payload")]
    MissingPayload {
        capability_id: BuildingCapabilityId,
        building_id: Option<BuildingContentId>,
    },
    #[error("building capability `{capability_id}` unexpectedly had no inspection payload")]
    MissingInspectionPayload { capability_id: BuildingCapabilityId },
    #[error(
        "building capability `{capability_id}` expected runtime payload `{expected}` but stored `{found}`"
    )]
    UnexpectedPayloadType {
        capability_id: BuildingCapabilityId,
        expected: &'static str,
        found: &'static str,
        building_id: Option<BuildingContentId>,
    },
    #[error("duplicate building materialization state payload for `{capability_id}`")]
    DuplicateMaterializationState { capability_id: BuildingCapabilityId },
    #[error(
        "building materialization state payload for `{capability_id}` expected `{expected_type}` but stored `{actual_type}`"
    )]
    UnexpectedMaterializationStateType {
        capability_id: BuildingCapabilityId,
        expected_type: &'static str,
        actual_type: &'static str,
    },
    #[error("duplicate construction promotion carryover payload for `{capability_id}`")]
    DuplicatePromotionCarryover { capability_id: BuildingCapabilityId },
    #[error(
        "construction promotion carryover payload for `{capability_id}` expected `{expected_type}` but stored `{actual_type}`"
    )]
    UnexpectedPromotionCarryoverType {
        capability_id: BuildingCapabilityId,
        expected_type: &'static str,
        actual_type: &'static str,
    },
    #[error("missing building capability handler registration for `{capability_id}`")]
    MissingHandler { capability_id: BuildingCapabilityId },
    #[error("invalid declarative component materialization for `{capability_id}`: {reason}")]
    InvalidDeclarativeComponent {
        capability_id: BuildingCapabilityId,
        reason: Box<str>,
    },
    #[error("unconsumed construction promotion carryover for `{content_id:?}`: {capability_ids:?}")]
    UnconsumedPromotionCarryover {
        content_id: BuildingContentId,
        capability_ids: Vec<BuildingCapabilityId>,
    },
    #[error("unconsumed building materialization state for `{content_id:?}`: {capability_ids:?}")]
    UnconsumedMaterializationState {
        content_id: BuildingContentId,
        capability_ids: Vec<BuildingCapabilityId>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConstructionRuntimeError {
    #[error(transparent)]
    Lookup(#[from] ConstructionLookupError),
    #[error(transparent)]
    Capability(#[from] ConstructionCapabilityRuntimeError),
}
