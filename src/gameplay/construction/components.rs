use serde::{Deserialize, Serialize};
use strum::{Display, EnumIter, EnumString};

pub use super::workstation::{
    ActiveWorkstationWorkers, AllowedWorkstationRoutes, InitialWorkstationWorkbenches,
    UnattendedRecipeProcess, WorkstationCapacity, WorkstationStationStockPolicy,
    WorkstationWorkbench, WorkstationWorkbenchAssignment, WorkstationWorkbenchEntities,
    WorkstationWorkbenchLifecycle, WorkstationWorkbenchOwner, WorkstationWorkbenchSlot,
    WorkstationWorkbenchSnapshot, WorkstationWorkbenchState,
};

use crate::prelude::*;

#[derive(Component, Debug, Clone, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
#[require(Damageable)]
/// Resolved authored building identity. This should always point at real catalog content.
pub struct Building {
    pub content: BuildingContentId,
}

impl Building {
    pub fn new(content_id: impl Into<BuildingContentId>) -> Self {
        Self {
            content: content_id.into(),
        }
    }

    pub fn content_id(&self) -> &BuildingContentId {
        &self.content
    }
}

impl From<BuildingContentId> for Building {
    fn from(value: BuildingContentId) -> Self {
        Self::new(value)
    }
}

#[derive(
    Component, Debug, Default, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize,
)]
#[reflect(Component, Serialize, Deserialize)]
#[require(Damageable)]
/// Explicit stand-in for building-like entities that should not opt into authored building payloads.
pub struct BuildingPlaceholder;

#[derive(
    Component, Debug, Default, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize,
)]
#[reflect(Component, Serialize, Deserialize)]
#[require(
    Damageable,
    ConstructionState,
    ActiveBuilders,
    Inventory,
    StorageAccess = StorageAccess::CommittedDestination
)]
pub struct ConstructionSite;

#[derive(Component, Debug, Clone, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
#[require(ConstructionSite)]
pub struct ConstructionTarget(pub BuildingContentId);

#[derive(
    Component,
    Debug,
    Default,
    Clone,
    Copy,
    PartialEq,
    Eq,
    EnumIter,
    Display,
    EnumString,
    Reflect,
    Serialize,
    Deserialize,
)]
#[reflect(Component, Serialize, Deserialize)]
pub enum ConstructionState {
    #[default]
    #[strum(to_string = "Planned")]
    Planned,
    #[strum(to_string = "Supplied")]
    Supplied,
    #[strum(to_string = "Under Construction")]
    #[strum(serialize = "UnderConstruction")]
    UnderConstruction,
    #[strum(to_string = "Completed")]
    Completed,
}

impl AsRef<str> for ConstructionState {
    fn as_ref(&self) -> &str {
        <&'static str>::from(*self)
    }
}

impl From<ConstructionState> for &'static str {
    fn from(state: ConstructionState) -> Self {
        match state {
            ConstructionState::Planned => "planned",
            ConstructionState::Supplied => "supplied",
            ConstructionState::UnderConstruction => "under_construction",
            ConstructionState::Completed => "completed",
        }
    }
}

impl ConstructionState {
    const VALID_TRANSITIONS: &[(Self, Self)] = &[
        (Self::Planned, Self::Supplied),
        (Self::Planned, Self::Completed),
        (Self::Supplied, Self::UnderConstruction),
        (Self::Supplied, Self::Completed),
        (Self::UnderConstruction, Self::Supplied),
        (Self::UnderConstruction, Self::Completed),
    ];

    pub fn is_valid_transition_to(self, to: Self) -> bool {
        Self::VALID_TRANSITIONS.contains(&(self, to))
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct ShelterCapacity {
    pub occupant_capacity: u8,
    pub household_capacity: u8,
}

impl ShelterCapacity {
    pub const fn sleep_slot_capacity(self) -> u8 {
        self.occupant_capacity
    }

    pub const fn available_sleep_slots(self, active_sleepers: u8) -> u8 {
        self.sleep_slot_capacity().saturating_sub(active_sleepers)
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Deserialize)]
#[component(storage = "SparseSet")]
pub struct RestQuality {
    pub multiplier: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct RestSpotDefinition {
    pub quality_multiplier: f32,
}

#[derive(Component, Debug, Default, Clone, PartialEq, Deserialize)]
pub struct RestSpotDefinitions {
    pub spots: Vec<RestSpotDefinition>,
}

impl RestSpotDefinitions {
    pub fn new(spots: impl Into<Vec<RestSpotDefinition>>) -> Self {
        Self {
            spots: spots.into(),
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (u8, RestSpotDefinition)> + '_ {
        self.spots
            .iter()
            .copied()
            .enumerate()
            .map(|(slot, definition)| (slot as u8, definition))
    }

    pub fn get(&self, slot: u8) -> Option<RestSpotDefinition> {
        self.spots.get(slot as usize).copied()
    }

    pub fn len(&self) -> usize {
        self.spots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.spots.is_empty()
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
#[require(Inventory, StorageAccess = StorageAccess::Public)]
pub struct PublicStorageCapacity(pub u32);

#[derive(Component, Debug, Default, Clone, PartialEq, Eq)]
pub struct ConstructionMaterialRequirements(pub Arc<[MaterialCost]>);

impl ConstructionMaterialRequirements {
    pub fn new(requirements: impl Into<Arc<[MaterialCost]>>) -> Self {
        Self(requirements.into())
    }

    pub fn costs(&self) -> &[MaterialCost] {
        &self.0
    }

    pub fn iter(&self) -> impl Iterator<Item = MaterialCost> + '_ {
        self.0.iter().copied()
    }

    pub fn required_amount(&self, resource: ResourceId) -> u32 {
        self.0
            .iter()
            .find(|cost| cost.resource == resource)
            .map(|cost| cost.amount)
            .unwrap_or_default()
    }

    pub fn is_satisfied_by(&self, inventory: &Inventory) -> bool {
        self.iter()
            .all(|cost| inventory.amount(cost.resource) >= cost.amount)
    }

    pub fn outstanding_amount(&self, inventory: &Inventory, resource: ResourceId) -> u32 {
        let required = self.required_amount(resource);
        let delivered = inventory.amount(resource);

        required.saturating_sub(delivered)
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemainingConstructionWork(pub u16);

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveBuilderLimit(pub u8);

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Enterable;

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ActiveBuilders(pub u8);

#[cfg(test)]
mod tests {
    use super::ConstructionState;
    use strum::IntoEnumIterator;

    #[test]
    fn is_valid_transition_matches_the_documented_transition_table_for_every_pair() {
        let expected = [
            (ConstructionState::Planned, ConstructionState::Supplied),
            (ConstructionState::Planned, ConstructionState::Completed),
            (
                ConstructionState::Supplied,
                ConstructionState::UnderConstruction,
            ),
            (ConstructionState::Supplied, ConstructionState::Completed),
            (
                ConstructionState::UnderConstruction,
                ConstructionState::Supplied,
            ),
            (
                ConstructionState::UnderConstruction,
                ConstructionState::Completed,
            ),
        ];

        for from in ConstructionState::iter() {
            for to in ConstructionState::iter() {
                assert_eq!(
                    from.is_valid_transition_to(to),
                    expected.contains(&(from, to)),
                    "unexpected transition validity for {from:?} -> {to:?}"
                );
            }
        }
    }

    #[test]
    fn display_is_human_readable_while_as_ref_stays_snake_case() {
        assert_eq!(ConstructionState::Planned.to_string(), "Planned");
        assert_eq!(ConstructionState::Supplied.to_string(), "Supplied");
        assert_eq!(
            ConstructionState::UnderConstruction.to_string(),
            "Under Construction"
        );
        assert_eq!(ConstructionState::Completed.to_string(), "Completed");

        assert_eq!(ConstructionState::Planned.as_ref(), "planned");
        assert_eq!(ConstructionState::Supplied.as_ref(), "supplied");
        assert_eq!(
            ConstructionState::UnderConstruction.as_ref(),
            "under_construction"
        );
        assert_eq!(ConstructionState::Completed.as_ref(), "completed");
    }
}
