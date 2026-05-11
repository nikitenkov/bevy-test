use bevy::reflect::TypePath;

use crate::gameplay::content_id::ContentId;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConstructionLookupError {
    #[error("missing authored construction data for `{content_id}`")]
    MissingBuildingData { content_id: BuildingContentId },
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConstructionContentError {
    #[error("unknown building `{content_id}`")]
    UnknownBuilding { content_id: BuildingContentId },
}

impl From<ConstructionLookupError> for ConstructionContentError {
    fn from(value: ConstructionLookupError) -> Self {
        match value {
            ConstructionLookupError::MissingBuildingData { content_id } => {
                Self::UnknownBuilding { content_id }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TypePath)]
pub struct BuildingContentIdTag;

pub type BuildingContentId = ContentId<BuildingContentIdTag>;
