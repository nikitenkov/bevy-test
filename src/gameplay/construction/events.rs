use bevy::ecs::message::Message;

use super::catalog::BuildingContentId;
use super::components::ConstructionState;
use crate::prelude::*;

#[derive(Message, Debug, Clone)]
pub struct ConstructionStateChanged {
    pub entity: Entity,
    pub previous: ConstructionState,
    pub current: ConstructionState,
}

#[derive(Message, Debug, Clone)]
pub struct ConstructionSitePlaced {
    pub entity: Entity,
    pub settlement: Entity,
    pub building: BuildingContentId,
}

#[derive(Message, Debug, Clone)]
pub struct BuildingPromoted {
    pub entity: Entity,
    pub building: BuildingContentId,
}
