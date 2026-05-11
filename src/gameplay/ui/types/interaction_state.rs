use crate::gameplay::construction::placement::{
    BuildingPlacementValidationError, ValidatedPlacement,
};
use crate::gameplay::construction::prelude::BuildingContentId;
use crate::gameplay::farming::{CropId, FieldPlacementFailureReason, ValidatedFieldPlacement};
use crate::gameplay::world::{GridPosition, GridRect};
use crate::prelude::*;

#[derive(Resource, Clone, Default)]
pub struct UiState {
    pub selected_entity: Option<Entity>,
    pub build_preview_hover: BuildPreviewHoverState,
    pub field_designation_preview: FieldDesignationPreviewState,
}

#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UiInputCapture {
    primary_click_consumed: bool,
}

impl UiInputCapture {
    pub const fn consume_primary_click(&mut self) {
        self.primary_click_consumed = true;
    }

    pub const fn primary_click_consumed(self) -> bool {
        self.primary_click_consumed
    }

    pub const fn clear(&mut self) {
        self.primary_click_consumed = false;
    }
}

pub fn clear_ui_input_capture(mut input_capture: ResMut<UiInputCapture>) {
    input_capture.clear();
}

pub fn build_placement_active(
    build_placement: Res<State<BuildPlacementState>>,
    field_designation: Res<State<FieldDesignationState>>,
) -> bool {
    build_placement.get().building().is_some() && field_designation.get().crop().is_none()
}

pub fn build_placement_inactive(
    build_placement: Res<State<BuildPlacementState>>,
    field_designation: Res<State<FieldDesignationState>>,
) -> bool {
    build_placement.get().building().is_none() || field_designation.get().crop().is_some()
}

pub fn field_designation_active(
    field_designation: Res<State<FieldDesignationState>>,
    build_placement: Res<State<BuildPlacementState>>,
) -> bool {
    field_designation.get().crop().is_some() && build_placement.get().building().is_none()
}

pub fn field_designation_inactive(field_designation: Res<State<FieldDesignationState>>) -> bool {
    field_designation.get().crop().is_none()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum BuildPreviewHoverState {
    #[default]
    Inactive,
    WorldPoint,
    Anchored {
        anchor: GridPosition,
        validation: Result<ValidatedPlacement, BuildingPlacementValidationError>,
    },
}

impl BuildPreviewHoverState {
    pub const fn anchor(&self) -> Option<GridPosition> {
        match self {
            Self::Anchored { anchor, .. } => Some(*anchor),
            Self::Inactive | Self::WorldPoint => None,
        }
    }

    pub const fn validation(
        &self,
    ) -> Option<&Result<ValidatedPlacement, BuildingPlacementValidationError>> {
        match self {
            Self::Anchored { validation, .. } => Some(validation),
            Self::Inactive | Self::WorldPoint => None,
        }
    }

    pub const fn is_valid_anchor(&self) -> bool {
        matches!(
            self,
            Self::Anchored {
                validation: Ok(_),
                ..
            }
        )
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum FieldDesignationPreviewState {
    #[default]
    Inactive,
    WorldPoint,
    Rect {
        start: GridPosition,
        current: GridPosition,
        rect: GridRect,
        validation: Result<ValidatedFieldPlacement, FieldPlacementFailureReason>,
    },
}

impl FieldDesignationPreviewState {
    pub const fn start(&self) -> Option<GridPosition> {
        match self {
            Self::Rect { start, .. } => Some(*start),
            Self::Inactive | Self::WorldPoint => None,
        }
    }

    pub const fn current(&self) -> Option<GridPosition> {
        match self {
            Self::Rect { current, .. } => Some(*current),
            Self::Inactive | Self::WorldPoint => None,
        }
    }

    pub const fn rect(&self) -> Option<GridRect> {
        match self {
            Self::Rect { rect, .. } => Some(*rect),
            Self::Inactive | Self::WorldPoint => None,
        }
    }

    pub const fn validation(
        &self,
    ) -> Option<&Result<ValidatedFieldPlacement, FieldPlacementFailureReason>> {
        match self {
            Self::Rect { validation, .. } => Some(validation),
            Self::Inactive | Self::WorldPoint => None,
        }
    }

    pub const fn is_valid_rect(&self) -> bool {
        matches!(
            self,
            Self::Rect {
                validation: Ok(_),
                ..
            }
        )
    }
}

#[derive(States, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum BuildPlacementState {
    #[default]
    Inactive,
    Active(BuildingContentId),
}

impl BuildPlacementState {
    pub fn building(&self) -> Option<BuildingContentId> {
        match self {
            Self::Inactive => None,
            Self::Active(building) => Some(building.clone()),
        }
    }
}

#[derive(States, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum FieldDesignationState {
    #[default]
    Inactive,
    Active(CropId),
}

impl FieldDesignationState {
    pub fn crop(&self) -> Option<CropId> {
        match self {
            Self::Inactive => None,
            Self::Active(crop) => Some(*crop),
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;
    use crate::gameplay::construction::placement::PlacementFailureReason;

    #[test]
    fn build_preview_hover_state_only_exposes_anchor_and_validation_for_anchored_candidates() {
        let inactive = BuildPreviewHoverState::Inactive;
        let world_point = BuildPreviewHoverState::WorldPoint;
        let anchored = BuildPreviewHoverState::Anchored {
            anchor: GridPosition::new(4, 7),
            validation: Err(BuildingPlacementValidationError::Geometry(
                PlacementFailureReason::OutOfBounds,
            )),
        };

        assert_eq!(inactive.anchor(), None);
        assert_eq!(inactive.validation(), None);
        assert_eq!(world_point.anchor(), None);
        assert_eq!(world_point.validation(), None);
        assert_eq!(anchored.anchor(), Some(GridPosition::new(4, 7)));
        assert_eq!(
            anchored.validation(),
            Some(&Err(BuildingPlacementValidationError::Geometry(
                PlacementFailureReason::OutOfBounds,
            )))
        );
        assert!(!anchored.is_valid_anchor());
    }

    #[test]
    fn field_designation_preview_state_only_exposes_rect_data_for_rect_candidates() {
        let inactive = FieldDesignationPreviewState::Inactive;
        let world_point = FieldDesignationPreviewState::WorldPoint;
        let rect = FieldDesignationPreviewState::Rect {
            start: GridPosition::new(2, 2),
            current: GridPosition::new(4, 5),
            rect: GridRect::new(2, 2, 3, 4),
            validation: Err(FieldPlacementFailureReason::BlockedByBuilding),
        };

        assert_eq!(inactive.start(), None);
        assert_eq!(inactive.current(), None);
        assert_eq!(inactive.rect(), None);
        assert_eq!(inactive.validation(), None);
        assert_eq!(world_point.start(), None);
        assert_eq!(world_point.current(), None);
        assert_eq!(world_point.rect(), None);
        assert_eq!(world_point.validation(), None);
        assert_eq!(rect.start(), Some(GridPosition::new(2, 2)));
        assert_eq!(rect.current(), Some(GridPosition::new(4, 5)));
        assert_eq!(rect.rect(), Some(GridRect::new(2, 2, 3, 4)));
        assert_eq!(
            rect.validation(),
            Some(&Err(FieldPlacementFailureReason::BlockedByBuilding))
        );
        assert!(!rect.is_valid_rect());
    }

    #[test]
    fn world_designation_conditions_match_state_variants() {
        let mut world = World::new();
        world.insert_resource(State::new(BuildPlacementState::Inactive));
        world.insert_resource(State::new(FieldDesignationState::Inactive));

        let inactive = world.run_system_once(build_placement_inactive).unwrap();
        let active = world.run_system_once(build_placement_active).unwrap();
        let designation_inactive = world.run_system_once(field_designation_inactive).unwrap();
        let designation_active = world.run_system_once(field_designation_active).unwrap();
        assert!(inactive);
        assert!(!active);
        assert!(designation_inactive);
        assert!(!designation_active);

        world.insert_resource(State::new(BuildPlacementState::Active(
            crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
        )));

        let inactive = world.run_system_once(build_placement_inactive).unwrap();
        let active = world.run_system_once(build_placement_active).unwrap();
        assert!(!inactive);
        assert!(active);

        world.insert_resource(State::new(BuildPlacementState::Inactive));
        world.insert_resource(State::new(FieldDesignationState::Active(
            CropId::from_authored_key("barley"),
        )));

        let designation_inactive = world.run_system_once(field_designation_inactive).unwrap();
        let designation_active = world.run_system_once(field_designation_active).unwrap();
        let inactive = world.run_system_once(build_placement_inactive).unwrap();
        let active = world.run_system_once(build_placement_active).unwrap();
        assert!(!designation_inactive);
        assert!(designation_active);
        assert!(inactive);
        assert!(!active);
    }
}
