use strum::{Display, EnumIter, EnumString};

use super::catalog::{CropId, CropWorkKind};
use crate::gameplay::world::{GameTimeDuration, GridPosition, GridRect, Season, WORLD_CALENDAR};
use crate::prelude::*;

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq, Reflect)]
#[reflect(Component)]
pub struct CultivatedField;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect)]
#[reflect(Component)]
pub struct FieldCrop(pub CropId);

#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct FieldFootprint {
    kind: FieldFootprintKind,
}

impl FieldFootprint {
    pub fn rectangle(rect: GridRect) -> Self {
        Self {
            kind: FieldFootprintKind::Rect(rect),
        }
    }

    pub fn from_cells(cells: impl IntoIterator<Item = GridPosition>) -> Self {
        let mut ordered = cells.into_iter().collect::<Vec<_>>();
        ordered.sort_by_key(|cell| (cell.0.y, cell.0.x));
        ordered.dedup();
        Self {
            kind: FieldFootprintKind::Cells(ordered),
        }
    }

    pub fn kind(&self) -> &FieldFootprintKind {
        &self.kind
    }

    pub fn is_empty(&self) -> bool {
        match &self.kind {
            FieldFootprintKind::Rect(rect) => rect.size.x == 0 || rect.size.y == 0,
            FieldFootprintKind::Cells(cells) => cells.is_empty(),
        }
    }

    pub fn area(&self) -> u32 {
        match &self.kind {
            FieldFootprintKind::Rect(rect) => rect.size.x.saturating_mul(rect.size.y),
            FieldFootprintKind::Cells(cells) => u32::try_from(cells.len()).unwrap_or(u32::MAX),
        }
    }

    pub fn anchor(&self) -> Option<GridPosition> {
        match &self.kind {
            FieldFootprintKind::Rect(rect) if rect.size.x > 0 && rect.size.y > 0 => {
                Some(GridPosition(rect.min))
            }
            FieldFootprintKind::Rect(_) => None,
            FieldFootprintKind::Cells(cells) => cells.first().copied(),
        }
    }

    pub fn bounds(&self) -> Option<GridRect> {
        match &self.kind {
            FieldFootprintKind::Rect(rect) if rect.size.x > 0 && rect.size.y > 0 => Some(*rect),
            FieldFootprintKind::Rect(_) => None,
            FieldFootprintKind::Cells(cells) => field_cell_bounds(cells),
        }
    }

    pub fn cells_iter(&self) -> impl Iterator<Item = GridPosition> + '_ {
        self.cells().into_iter()
    }

    pub fn cells(&self) -> Vec<GridPosition> {
        match &self.kind {
            FieldFootprintKind::Rect(rect) => rect.iter_cells().collect(),
            FieldFootprintKind::Cells(cells) => cells.clone(),
        }
    }

    pub fn interaction_fringe(&self) -> Vec<GridPosition> {
        if self.is_empty() {
            return Vec::new();
        }

        let occupied = self.cells();
        let mut fringe = Vec::new();

        for cell in &occupied {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }

                    let candidate = GridPosition::new(cell.0.x + dx, cell.0.y + dy);
                    if occupied.contains(&candidate) || fringe.contains(&candidate) {
                        continue;
                    }

                    fringe.push(candidate);
                }
            }
        }

        fringe.sort_by_key(|cell| (cell.0.y, cell.0.x));
        fringe
    }

    pub fn interaction_area_for_cell(&self, target_cell: GridPosition) -> Option<GridRect> {
        self.contains(target_cell)
            .then_some(GridRect::new(target_cell.0.x, target_cell.0.y, 1, 1))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldFootprintKind {
    Rect(GridRect),
    Cells(Vec<GridPosition>),
}

impl FieldFootprint {
    pub fn contains(&self, position: GridPosition) -> bool {
        match &self.kind {
            FieldFootprintKind::Rect(rect) => rect.iter_cells().any(|cell| cell == position),
            FieldFootprintKind::Cells(cells) => cells.contains(&position),
        }
    }
}

#[derive(
    Component, Debug, Default, Clone, Copy, PartialEq, Eq, EnumIter, Display, EnumString, Reflect,
)]
#[reflect(Component)]
/// Aggregate compatibility projection derived from `FieldCellStates` for field-level summaries.
pub enum FieldLifecycleStage {
    #[default]
    #[strum(to_string = "Fallow")]
    Fallow,
    #[strum(to_string = "Prepared")]
    Prepared,
    #[strum(to_string = "Sown")]
    Sown,
    #[strum(to_string = "Growing")]
    Growing,
    #[strum(to_string = "Harvestable")]
    Harvestable,
    #[strum(to_string = "Harvested")]
    Harvested,
}

impl AsRef<str> for FieldLifecycleStage {
    fn as_ref(&self) -> &str {
        <&'static str>::from(*self)
    }
}

impl From<FieldLifecycleStage> for &'static str {
    fn from(stage: FieldLifecycleStage) -> Self {
        match stage {
            FieldLifecycleStage::Fallow => "fallow",
            FieldLifecycleStage::Prepared => "prepared",
            FieldLifecycleStage::Sown => "sown",
            FieldLifecycleStage::Growing => "growing",
            FieldLifecycleStage::Harvestable => "harvestable",
            FieldLifecycleStage::Harvested => "harvested",
        }
    }
}

impl FieldLifecycleStage {
    const VALID_TRANSITIONS: &[(Self, Self)] = &[
        (Self::Fallow, Self::Prepared),
        (Self::Prepared, Self::Sown),
        (Self::Sown, Self::Growing),
        (Self::Growing, Self::Harvestable),
        (Self::Harvestable, Self::Harvested),
        (Self::Harvested, Self::Fallow),
    ];

    pub fn is_valid_transition_to(self, to: Self) -> bool {
        Self::VALID_TRANSITIONS.contains(&(self, to))
    }

    pub const fn is_harvestable(self) -> bool {
        matches!(self, Self::Harvestable)
    }
}

#[derive(Component, Debug, Clone, PartialEq, Eq, Reflect)]
#[reflect(Component)]
/// Aggregate compatibility projection derived from `FieldCellStates` for field-level summaries.
pub struct FieldSeasonalWorkState {
    season: Season,
    active_step: Option<CropWorkKind>,
    active_progress: GameTimeDuration,
    completed_steps: Vec<CropWorkKind>,
}

impl Default for FieldSeasonalWorkState {
    fn default() -> Self {
        Self::new(WORLD_CALENDAR.default_start_season())
    }
}

impl FieldSeasonalWorkState {
    pub fn new(season: Season) -> Self {
        Self {
            season,
            active_step: None,
            active_progress: GameTimeDuration::default(),
            completed_steps: Vec::new(),
        }
    }

    pub const fn season(&self) -> Season {
        self.season
    }

    pub const fn active_step(&self) -> Option<CropWorkKind> {
        self.active_step
    }

    pub const fn active_progress(&self) -> GameTimeDuration {
        self.active_progress
    }

    pub fn completed_steps(&self) -> &[CropWorkKind] {
        &self.completed_steps
    }

    pub fn is_step_complete(&self, step: CropWorkKind) -> bool {
        self.completed_steps.contains(&step)
    }

    pub fn begin_step(&mut self, step: CropWorkKind) {
        self.active_step = Some(step);
        self.active_progress = GameTimeDuration::default();
    }

    pub fn record_progress(&mut self, progress: GameTimeDuration) {
        self.active_progress = progress;
    }

    pub fn complete_active_step(&mut self) {
        if let Some(step) = self.active_step.take()
            && !self.completed_steps.contains(&step)
        {
            self.completed_steps.push(step);
            self.completed_steps
                .sort_by_key(|step| crop_work_sort_key(*step));
        }
        self.active_progress = GameTimeDuration::default();
    }

    pub fn reset_for_season(&mut self, season: Season) {
        self.season = season;
        self.active_step = None;
        self.active_progress = GameTimeDuration::default();
        self.completed_steps.clear();
    }
}

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq, Reflect)]
#[reflect(Component)]
/// Aggregate compatibility projection derived from `FieldCellStates` for field-level summaries.
pub struct FieldHarvestState {
    pub expected_units: u16,
    pub harvested_units: u16,
}

impl FieldHarvestState {
    pub const fn remaining_units(self) -> u16 {
        self.expected_units.saturating_sub(self.harvested_units)
    }

    pub const fn is_exhausted(self) -> bool {
        self.remaining_units() == 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Reflect)]
pub struct FieldCellState {
    position: GridPosition,
    lifecycle_stage: FieldLifecycleStage,
    seasonal_work_state: FieldSeasonalWorkState,
    harvest_state: FieldHarvestState,
}

impl FieldCellState {
    pub fn new(position: GridPosition, season: Season) -> Self {
        Self {
            position,
            lifecycle_stage: FieldLifecycleStage::Fallow,
            seasonal_work_state: FieldSeasonalWorkState::new(season),
            harvest_state: FieldHarvestState::default(),
        }
    }

    pub const fn position(&self) -> GridPosition {
        self.position
    }

    pub const fn lifecycle_stage(&self) -> FieldLifecycleStage {
        self.lifecycle_stage
    }

    pub fn lifecycle_stage_mut(&mut self) -> &mut FieldLifecycleStage {
        &mut self.lifecycle_stage
    }

    pub fn seasonal_work_state(&self) -> &FieldSeasonalWorkState {
        &self.seasonal_work_state
    }

    pub fn seasonal_work_state_mut(&mut self) -> &mut FieldSeasonalWorkState {
        &mut self.seasonal_work_state
    }

    pub const fn harvest_state(&self) -> FieldHarvestState {
        self.harvest_state
    }

    pub fn harvest_state_mut(&mut self) -> &mut FieldHarvestState {
        &mut self.harvest_state
    }
}

#[derive(Component, Debug, Default, Clone, PartialEq, Eq, Reflect)]
#[reflect(Component)]
pub struct FieldCellStates {
    cells: Vec<FieldCellState>,
}

impl FieldCellStates {
    pub fn from_footprint(footprint: &FieldFootprint, season: Season) -> Self {
        Self {
            cells: footprint
                .cells_iter()
                .map(|position| FieldCellState::new(position, season))
                .collect(),
        }
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &FieldCellState> + '_ {
        self.cells.iter()
    }

    pub fn iter_mut(&mut self) -> impl ExactSizeIterator<Item = &mut FieldCellState> + '_ {
        self.cells.iter_mut()
    }

    pub fn get(&self, position: GridPosition) -> Option<&FieldCellState> {
        self.cells.iter().find(|cell| cell.position() == position)
    }

    pub fn get_mut(&mut self, position: GridPosition) -> Option<&mut FieldCellState> {
        self.cells
            .iter_mut()
            .find(|cell| cell.position() == position)
    }

    pub fn contains(&self, position: GridPosition) -> bool {
        self.get(position).is_some()
    }

    pub fn count_cells_in_stage(&self, stage: FieldLifecycleStage) -> u32 {
        u32::try_from(
            self.cells
                .iter()
                .filter(|cell| cell.lifecycle_stage() == stage)
                .count(),
        )
        .unwrap_or(u32::MAX)
    }

    pub fn count_cells_with_active_work_step(&self, step: CropWorkKind) -> u32 {
        u32::try_from(
            self.cells
                .iter()
                .filter(|cell| cell.seasonal_work_state().active_step() == Some(step))
                .count(),
        )
        .unwrap_or(u32::MAX)
    }

    pub fn count_cells_with_completed_work_step(&self, step: CropWorkKind) -> u32 {
        u32::try_from(
            self.cells
                .iter()
                .filter(|cell| cell.seasonal_work_state().is_step_complete(step))
                .count(),
        )
        .unwrap_or(u32::MAX)
    }

    pub fn stale_positions_outside<'a>(
        &'a self,
        footprint: &'a FieldFootprint,
    ) -> impl Iterator<Item = GridPosition> + 'a {
        self.cells
            .iter()
            .map(FieldCellState::position)
            .filter(move |position| !footprint.contains(*position))
    }
}

fn field_cell_bounds(cells: &[GridPosition]) -> Option<GridRect> {
    let first = *cells.first()?;
    let mut min = first.0;
    let mut max = first.0;

    for cell in cells.iter().copied().skip(1) {
        min.x = min.x.min(cell.0.x);
        min.y = min.y.min(cell.0.y);
        max.x = max.x.max(cell.0.x);
        max.y = max.y.max(cell.0.y);
    }

    Some(GridRect::from_min_max_exclusive(min, max + IVec2::ONE))
}

fn crop_work_sort_key(step: CropWorkKind) -> u8 {
    match step {
        CropWorkKind::Plowing => 0,
        CropWorkKind::Sowing => 1,
        CropWorkKind::Tending => 2,
        CropWorkKind::Harvesting => 3,
        CropWorkKind::Inactive => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::farming::CropId;
    use crate::gameplay::settlement::BelongsToSettlement;
    use strum::IntoEnumIterator;

    #[test]
    fn rectangular_footprint_reports_area_anchor_cells_and_fringe() {
        let footprint = FieldFootprint::rectangle(GridRect::new(3, 4, 2, 3));

        assert_eq!(footprint.area(), 6);
        assert_eq!(footprint.anchor(), Some(GridPosition::new(3, 4)));
        assert_eq!(
            footprint.cells(),
            vec![
                GridPosition::new(3, 4),
                GridPosition::new(4, 4),
                GridPosition::new(3, 5),
                GridPosition::new(4, 5),
                GridPosition::new(3, 6),
                GridPosition::new(4, 6),
            ]
        );
        assert_eq!(
            footprint.interaction_fringe(),
            vec![
                GridPosition::new(2, 3),
                GridPosition::new(3, 3),
                GridPosition::new(4, 3),
                GridPosition::new(5, 3),
                GridPosition::new(2, 4),
                GridPosition::new(5, 4),
                GridPosition::new(2, 5),
                GridPosition::new(5, 5),
                GridPosition::new(2, 6),
                GridPosition::new(5, 6),
                GridPosition::new(2, 7),
                GridPosition::new(3, 7),
                GridPosition::new(4, 7),
                GridPosition::new(5, 7),
            ]
        );
    }

    #[test]
    fn cell_set_footprint_deduplicates_and_sorts_cells() {
        let footprint = FieldFootprint::from_cells([
            GridPosition::new(2, 2),
            GridPosition::new(1, 1),
            GridPosition::new(2, 2),
            GridPosition::new(1, 2),
        ]);

        assert_eq!(footprint.area(), 3);
        assert_eq!(footprint.anchor(), Some(GridPosition::new(1, 1)));
        assert_eq!(
            footprint.cells(),
            vec![
                GridPosition::new(1, 1),
                GridPosition::new(1, 2),
                GridPosition::new(2, 2),
            ]
        );
        assert_eq!(footprint.bounds(), Some(GridRect::new(1, 1, 2, 2)));
    }

    #[test]
    fn field_cell_states_follow_rectangular_footprint_order_and_default_state() {
        let footprint = FieldFootprint::rectangle(GridRect::new(3, 4, 2, 2));
        let cells = FieldCellStates::from_footprint(&footprint, Season::Summer);

        assert_eq!(
            cells
                .iter()
                .map(FieldCellState::position)
                .collect::<Vec<_>>(),
            vec![
                GridPosition::new(3, 4),
                GridPosition::new(4, 4),
                GridPosition::new(3, 5),
                GridPosition::new(4, 5),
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
        assert!(
            cells
                .iter()
                .all(|cell| cell.harvest_state() == FieldHarvestState::default())
        );
        assert_eq!(cells.count_cells_in_stage(FieldLifecycleStage::Fallow), 4);
    }

    #[test]
    fn field_cell_states_follow_deduped_explicit_cell_ordering() {
        let footprint = FieldFootprint::from_cells([
            GridPosition::new(2, 2),
            GridPosition::new(1, 1),
            GridPosition::new(2, 2),
            GridPosition::new(1, 2),
        ]);
        let cells = FieldCellStates::from_footprint(&footprint, Season::Autumn);

        assert_eq!(
            cells
                .iter()
                .map(FieldCellState::position)
                .collect::<Vec<_>>(),
            vec![
                GridPosition::new(1, 1),
                GridPosition::new(1, 2),
                GridPosition::new(2, 2),
            ]
        );
        assert!(cells.contains(GridPosition::new(1, 2)));
        assert!(!cells.contains(GridPosition::new(2, 1)));
    }

    #[test]
    fn field_cell_states_return_none_for_missing_cell_lookups() {
        let footprint = FieldFootprint::rectangle(GridRect::new(7, 8, 1, 2));
        let mut cells = FieldCellStates::from_footprint(&footprint, Season::Spring);

        assert!(cells.get(GridPosition::new(8, 8)).is_none());
        assert!(cells.get_mut(GridPosition::new(8, 8)).is_none());
    }

    #[test]
    fn mutating_one_field_cell_does_not_change_neighbors() {
        let footprint = FieldFootprint::rectangle(GridRect::new(10, 20, 2, 2));
        let mut cells = FieldCellStates::from_footprint(&footprint, Season::Spring);
        let target = GridPosition::new(11, 20);
        let untouched_neighbor = GridPosition::new(10, 21);

        let target_cell = cells
            .get_mut(target)
            .expect("target cell should exist in the footprint");
        *target_cell.lifecycle_stage_mut() = FieldLifecycleStage::Prepared;
        target_cell
            .seasonal_work_state_mut()
            .begin_step(CropWorkKind::Sowing);
        *target_cell.harvest_state_mut() = FieldHarvestState {
            expected_units: 6,
            harvested_units: 1,
        };

        assert_eq!(
            cells.get(target).map(FieldCellState::lifecycle_stage),
            Some(FieldLifecycleStage::Prepared)
        );
        assert_eq!(
            cells
                .get(target)
                .and_then(|cell| cell.seasonal_work_state().active_step()),
            Some(CropWorkKind::Sowing)
        );
        assert_eq!(
            cells.get(target).map(FieldCellState::harvest_state),
            Some(FieldHarvestState {
                expected_units: 6,
                harvested_units: 1,
            })
        );
        assert_eq!(cells.count_cells_in_stage(FieldLifecycleStage::Prepared), 1);
        assert_eq!(
            cells.count_cells_with_active_work_step(CropWorkKind::Sowing),
            1
        );
        assert_eq!(
            cells.count_cells_with_completed_work_step(CropWorkKind::Sowing),
            0
        );
        assert_eq!(
            cells
                .get(untouched_neighbor)
                .map(FieldCellState::lifecycle_stage),
            Some(FieldLifecycleStage::Fallow)
        );
        assert_eq!(
            cells
                .get(untouched_neighbor)
                .map(FieldCellState::seasonal_work_state)
                .map(FieldSeasonalWorkState::active_step),
            Some(None)
        );
        assert_eq!(
            cells
                .get(untouched_neighbor)
                .map(FieldCellState::harvest_state),
            Some(FieldHarvestState::default())
        );
    }

    #[test]
    fn field_cell_states_detect_stale_positions_outside_the_footprint() {
        let original = FieldCellStates::from_footprint(
            &FieldFootprint::rectangle(GridRect::new(3, 4, 2, 2)),
            Season::Winter,
        );
        let updated_footprint =
            FieldFootprint::from_cells([GridPosition::new(3, 4), GridPosition::new(4, 5)]);

        assert_eq!(
            original
                .stale_positions_outside(&updated_footprint)
                .collect::<Vec<_>>(),
            vec![GridPosition::new(4, 4), GridPosition::new(3, 5)]
        );
    }

    #[test]
    fn lifecycle_stage_transitions_match_the_documented_table() {
        let expected = [
            (FieldLifecycleStage::Fallow, FieldLifecycleStage::Prepared),
            (FieldLifecycleStage::Prepared, FieldLifecycleStage::Sown),
            (FieldLifecycleStage::Sown, FieldLifecycleStage::Growing),
            (
                FieldLifecycleStage::Growing,
                FieldLifecycleStage::Harvestable,
            ),
            (
                FieldLifecycleStage::Harvestable,
                FieldLifecycleStage::Harvested,
            ),
            (FieldLifecycleStage::Harvested, FieldLifecycleStage::Fallow),
        ];

        for from in FieldLifecycleStage::iter() {
            for to in FieldLifecycleStage::iter() {
                assert_eq!(
                    from.is_valid_transition_to(to),
                    expected.contains(&(from, to)),
                    "unexpected transition validity for {from:?} -> {to:?}"
                );
            }
        }
    }

    #[test]
    fn harvestable_helper_matches_the_harvestable_stage_only() {
        assert!(FieldLifecycleStage::Harvestable.is_harvestable());
        assert!(!FieldLifecycleStage::Fallow.is_harvestable());
        assert!(!FieldLifecycleStage::Harvested.is_harvestable());
    }

    #[test]
    fn field_components_preserve_ownership_basics() {
        let mut world = World::new();
        let settlement = world.spawn_empty().id();
        let field = world
            .spawn((
                CultivatedField,
                BelongsToSettlement(settlement),
                FieldCrop(CropId::from_authored_key("barley")),
                FieldFootprint::rectangle(GridRect::new(8, 9, 2, 2)),
                FieldCellStates::from_footprint(
                    &FieldFootprint::rectangle(GridRect::new(8, 9, 2, 2)),
                    Season::Spring,
                ),
                FieldLifecycleStage::Fallow,
                FieldSeasonalWorkState::new(Season::Spring),
                FieldHarvestState {
                    expected_units: 12,
                    harvested_units: 0,
                },
            ))
            .id();

        let entity = world.entity(field);
        assert_eq!(
            entity.get::<BelongsToSettlement>(),
            Some(&BelongsToSettlement(settlement))
        );
        assert_eq!(
            entity.get::<FieldCrop>(),
            Some(&FieldCrop(CropId::from_authored_key("barley")))
        );
        assert_eq!(
            entity.get::<FieldFootprint>().map(FieldFootprint::area),
            Some(4)
        );
        assert_eq!(
            entity
                .get::<FieldCellStates>()
                .map(|cells| cells.count_cells_in_stage(FieldLifecycleStage::Fallow)),
            Some(4)
        );
    }
}
