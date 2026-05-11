use super::super::NavigationGrid;
use super::super::{GridPosition, GridRect};
use crate::gameplay::ai::AiFixedSet;
use crate::gameplay::testing::performance::{
    AppPerformanceCollector, PerfTimingScope, PerformanceCollector, record_perf_counter,
};
use crate::prelude::*;

const WORLD_EXPLORATION_METRIC_GROUP: &str = "WorldExploration";

fn record_world_exploration_counter(
    perf_collector: Option<&PerformanceCollector>,
    counter: &str,
    amount: u64,
) {
    if let Some(perf_collector) = perf_collector {
        perf_collector.record_counter(WORLD_EXPLORATION_METRIC_GROUP, counter, amount);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrontierSelectionPolicy {
    pub nearby_undiscovered_radius: u32,
    pub max_candidate_cells: usize,
}

impl Default for FrontierSelectionPolicy {
    fn default() -> Self {
        Self {
            nearby_undiscovered_radius: 6,
            max_candidate_cells: 128,
        }
    }
}

#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldExplorationPolicy {
    pub citizen_reveal_radius: u32,
    pub frontier: FrontierSelectionPolicy,
}

impl Default for WorldExplorationPolicy {
    fn default() -> Self {
        Self {
            citizen_reveal_radius: 12,
            frontier: FrontierSelectionPolicy::default(),
        }
    }
}

/// Exploration refresh runs after AI recovery settles living-agent positions so
/// reveal systems read the final authoritative cells for that fixed step.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorldExplorationSet {
    Refresh,
}

pub struct WorldExplorationRuntimePlugin;

impl Plugin for WorldExplorationRuntimePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WorldExplorationPolicy>()
            .init_resource::<WorldExplorationState>()
            .add_systems(
                PostStartup,
                (
                    sync_world_exploration_map_dimensions,
                    refresh_world_exploration_from_citizens,
                )
                    .chain(),
            )
            .configure_sets(
                FixedUpdate,
                WorldExplorationSet::Refresh
                    .after(AiFixedSet::Recover)
                    .before(crate::gameplay::jobs::JobsFixedSet::PlanningCacheRefresh),
            )
            .add_systems(
                FixedUpdate,
                (
                    sync_world_exploration_map_dimensions,
                    refresh_world_exploration_from_citizens,
                )
                    .chain()
                    .in_set(WorldExplorationSet::Refresh),
            );
    }
}

#[derive(Resource, Debug, Clone, PartialEq, Eq, Default)]
pub struct WorldExplorationState {
    dimensions: UVec2,
    discovered_cells: Vec<u64>,
    visible_cells: Vec<u64>,
    discovered_revision: u64,
    visible_revision: u64,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct WorldExplorationRevealOutcome {
    pub newly_discovered: u32,
    pub newly_visible: u32,
}

impl WorldExplorationState {
    pub const fn dimensions(&self) -> UVec2 {
        self.dimensions
    }

    pub const fn discovered_revision(&self) -> u64 {
        self.discovered_revision
    }

    pub const fn visible_revision(&self) -> u64 {
        self.visible_revision
    }

    pub const fn total_cell_count(&self) -> u32 {
        self.dimensions.x.saturating_mul(self.dimensions.y)
    }

    pub fn discovered_cell_count(&self) -> u32 {
        count_cell_bits(&self.discovered_cells)
    }

    pub fn visible_cell_count(&self) -> u32 {
        count_cell_bits(&self.visible_cells)
    }

    pub fn initialize_map(&mut self, dimensions: UVec2) {
        if self.dimensions == dimensions {
            return;
        }

        self.dimensions = dimensions;
        self.discovered_cells = zeroed_cell_words(dimensions);
        self.visible_cells = zeroed_cell_words(dimensions);
        self.bump_discovered_revision();
        self.bump_visible_revision();
    }

    pub fn clear_visible_cells(&mut self) -> bool {
        if self.visible_cells.iter().all(|word| *word == 0) {
            return false;
        }

        self.visible_cells.fill(0);
        self.bump_visible_revision();
        true
    }

    pub fn reveal_radius(
        &mut self,
        center: GridPosition,
        radius: u32,
    ) -> WorldExplorationRevealOutcome {
        let mut outcome = WorldExplorationRevealOutcome::default();
        apply_reveal(
            self.dimensions,
            &mut self.discovered_cells,
            &mut self.visible_cells,
            center,
            radius,
            &mut outcome,
        );
        if outcome.newly_discovered > 0 {
            self.bump_discovered_revision();
        }
        if outcome.newly_visible > 0 {
            self.bump_visible_revision();
        }
        outcome
    }

    pub fn rebuild_visible_from_reveals(
        &mut self,
        reveals: impl IntoIterator<Item = (GridPosition, u32)>,
    ) -> WorldExplorationRevealOutcome {
        let mut next_visible_cells = zeroed_cell_words(self.dimensions);
        let mut outcome = WorldExplorationRevealOutcome::default();
        for (center, radius) in reveals {
            apply_reveal(
                self.dimensions,
                &mut self.discovered_cells,
                &mut next_visible_cells,
                center,
                radius,
                &mut outcome,
            );
        }

        if outcome.newly_discovered > 0 {
            self.bump_discovered_revision();
        }
        if self.visible_cells != next_visible_cells {
            self.visible_cells = next_visible_cells;
            self.bump_visible_revision();
        }
        outcome
    }

    pub fn rebuild_visible_from_cells(
        &mut self,
        cells: impl IntoIterator<Item = GridPosition>,
    ) -> bool {
        let mut next_visible_cells = zeroed_cell_words(self.dimensions);
        for cell in cells {
            set_cell_bit(self.dimensions, &mut next_visible_cells, cell);
        }

        if self.visible_cells == next_visible_cells {
            return false;
        }

        self.visible_cells = next_visible_cells;
        self.bump_visible_revision();
        true
    }

    pub fn set_cell_discovered(&mut self, position: GridPosition) -> bool {
        let inserted = insert_bit(&mut self.discovered_cells, self.dimensions, position);
        if inserted {
            self.bump_discovered_revision();
        }
        inserted
    }

    pub fn set_cell_visible(&mut self, position: GridPosition) -> bool {
        let inserted = insert_bit(&mut self.visible_cells, self.dimensions, position);
        if inserted {
            self.bump_visible_revision();
        }
        inserted
    }

    pub fn is_cell_discovered(&self, position: GridPosition) -> bool {
        contains_bit(&self.discovered_cells, self.dimensions, position)
    }

    pub fn is_cell_visible(&self, position: GridPosition) -> bool {
        contains_bit(&self.visible_cells, self.dimensions, position)
    }

    pub fn is_rect_discovered(&self, rect: GridRect) -> bool {
        if rect.size.x == 0 || rect.size.y == 0 || rect.clamped_to(self.dimensions) != Some(rect) {
            return false;
        }

        rect.iter_cells().all(|cell| self.is_cell_discovered(cell))
    }

    pub fn static_source_is_known(&self, position: GridPosition) -> bool {
        self.is_cell_discovered(position)
    }

    pub fn dynamic_entity_is_visible(&self, position: GridPosition) -> bool {
        self.is_cell_visible(position)
    }

    pub fn frontier_cells(&self) -> Vec<GridPosition> {
        let mut frontier = Vec::new();
        for y in 0..self.dimensions.y {
            for x in 0..self.dimensions.x {
                let position = GridPosition::new(
                    i32::try_from(x).unwrap_or_default(),
                    i32::try_from(y).unwrap_or_default(),
                );
                if !self.is_cell_discovered(position) {
                    continue;
                }
                if cardinal_neighbors(position)
                    .into_iter()
                    .filter(|neighbor| cell_index(self.dimensions, *neighbor).is_some())
                    .any(|neighbor| !self.is_cell_discovered(neighbor))
                {
                    frontier.push(position);
                }
            }
        }
        frontier
    }

    pub fn walkable_frontier_cells(&self, navigation: &NavigationGrid) -> Vec<GridPosition> {
        self.frontier_cells()
            .into_iter()
            .filter(|cell| navigation.is_walkable(*cell))
            .collect()
    }

    fn bump_discovered_revision(&mut self) {
        self.discovered_revision = self.discovered_revision.saturating_add(1);
    }

    fn bump_visible_revision(&mut self) {
        self.visible_revision = self.visible_revision.saturating_add(1);
    }
}

#[derive(Debug, Clone, Copy)]
pub enum WorldExplorationRead<'a> {
    State(&'a WorldExplorationState),
    LegacyFullVisibilityForTests { dimensions: UVec2 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FrontierCandidate {
    cell: GridPosition,
    distance: u32,
    score: u32,
}

impl<'a> WorldExplorationRead<'a> {
    pub const fn from_state(state: &'a WorldExplorationState) -> Self {
        Self::State(state)
    }

    pub const fn legacy_full_visibility_for_tests(dimensions: UVec2) -> Self {
        Self::LegacyFullVisibilityForTests { dimensions }
    }

    pub fn is_cell_discovered(self, position: GridPosition) -> bool {
        match self {
            Self::State(state) => state.is_cell_discovered(position),
            Self::LegacyFullVisibilityForTests { dimensions } => {
                cell_index(dimensions, position).is_some()
            }
        }
    }

    pub fn is_cell_visible(self, position: GridPosition) -> bool {
        match self {
            Self::State(state) => state.is_cell_visible(position),
            Self::LegacyFullVisibilityForTests { dimensions } => {
                cell_index(dimensions, position).is_some()
            }
        }
    }

    pub fn is_rect_discovered(self, rect: GridRect) -> bool {
        match self {
            Self::State(state) => state.is_rect_discovered(rect),
            Self::LegacyFullVisibilityForTests { dimensions } => {
                rect.size.x > 0 && rect.size.y > 0 && rect.clamped_to(dimensions) == Some(rect)
            }
        }
    }

    pub fn is_rect_visible(self, rect: GridRect) -> bool {
        rect.iter_cells().all(|cell| self.is_cell_visible(cell))
    }

    pub fn total_cell_count(self) -> u32 {
        let dimensions = self.dimensions();
        dimensions.x.saturating_mul(dimensions.y)
    }

    pub fn discovered_cell_count(self) -> u32 {
        match self {
            Self::State(state) => state.discovered_cell_count(),
            Self::LegacyFullVisibilityForTests { dimensions } => {
                dimensions.x.saturating_mul(dimensions.y)
            }
        }
    }

    pub fn visible_cell_count(self) -> u32 {
        match self {
            Self::State(state) => state.visible_cell_count(),
            Self::LegacyFullVisibilityForTests { dimensions } => {
                dimensions.x.saturating_mul(dimensions.y)
            }
        }
    }

    pub fn static_source_is_known(self, position: GridPosition) -> bool {
        self.is_cell_discovered(position)
    }

    pub fn dynamic_entity_is_visible(self, position: GridPosition) -> bool {
        self.is_cell_visible(position)
    }

    pub fn select_frontier_target_area(
        self,
        navigation: &NavigationGrid,
        current: Option<GridPosition>,
        policy: FrontierSelectionPolicy,
    ) -> Option<GridRect> {
        let _scope = PerfTimingScope::start(
            WORLD_EXPLORATION_METRIC_GROUP,
            "select_frontier_target_area",
        );
        let candidates = frontier_candidates(self, navigation, current, policy);
        record_perf_counter(
            WORLD_EXPLORATION_METRIC_GROUP,
            "frontier_selection_runs_total",
            1,
        );
        record_perf_counter(
            WORLD_EXPLORATION_METRIC_GROUP,
            "frontier_candidates_total",
            candidates.len() as u64,
        );

        for require_movement in [true, false] {
            for candidate in &candidates {
                if require_movement && current.is_some_and(|current| current == candidate.cell) {
                    continue;
                }
                record_perf_counter(WORLD_EXPLORATION_METRIC_GROUP, "frontier_selected_total", 1);
                return Some(GridRect::new(candidate.cell.0.x, candidate.cell.0.y, 1, 1));
            }
        }

        record_perf_counter(
            WORLD_EXPLORATION_METRIC_GROUP,
            "frontier_selection_misses_total",
            1,
        );
        None
    }

    const fn dimensions(self) -> UVec2 {
        match self {
            Self::State(state) => state.dimensions(),
            Self::LegacyFullVisibilityForTests { dimensions } => dimensions,
        }
    }
}

fn zeroed_cell_words(dimensions: UVec2) -> Vec<u64> {
    let total_cells = u64::from(dimensions.x).saturating_mul(u64::from(dimensions.y));
    let word_count = usize::try_from(total_cells.saturating_add(63) / 64).unwrap_or_default();
    vec![0; word_count]
}

fn count_cell_bits(words: &[u64]) -> u32 {
    words
        .iter()
        .map(|word| word.count_ones())
        .fold(0u32, u32::saturating_add)
}

fn sync_world_exploration_map_dimensions(
    navigation: Query<&NavigationGrid, With<super::super::WorldMap>>,
    mut exploration: ResMut<WorldExplorationState>,
) {
    let Ok(navigation) = navigation.single() else {
        return;
    };
    exploration.initialize_map(navigation.dimensions());
}

fn refresh_world_exploration_from_citizens(
    navigation: Query<&NavigationGrid, With<super::super::WorldMap>>,
    perf_collector: Option<Res<AppPerformanceCollector>>,
    policy: Res<WorldExplorationPolicy>,
    mut exploration: ResMut<WorldExplorationState>,
    citizens: Query<
        (
            &crate::gameplay::ai::LifeState,
            Option<&crate::gameplay::ai::PhysicalPosition>,
            Option<&GridPosition>,
        ),
        With<crate::gameplay::settlement::Citizen>,
    >,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = PerfTimingScope::start_with_collector(
        perf_collector,
        WORLD_EXPLORATION_METRIC_GROUP,
        "refresh_from_citizens",
    );
    let Ok(navigation) = navigation.single() else {
        return;
    };

    let reveal_sources = living_citizen_reveal_sources(navigation, &policy, citizens.iter());
    let discovered_revision_before = exploration.discovered_revision();
    let visible_revision_before = exploration.visible_revision();
    let outcome = exploration.rebuild_visible_from_reveals(reveal_sources.iter().copied());

    record_world_exploration_counter(perf_collector, "refresh_runs_total", 1);
    record_world_exploration_counter(
        perf_collector,
        "reveal_sources_total",
        reveal_sources.len() as u64,
    );
    record_world_exploration_counter(
        perf_collector,
        "newly_discovered_cells_total",
        u64::from(outcome.newly_discovered),
    );
    record_world_exploration_counter(
        perf_collector,
        "newly_visible_cells_total",
        u64::from(outcome.newly_visible),
    );
    if exploration.discovered_revision() != discovered_revision_before {
        record_world_exploration_counter(perf_collector, "discovered_revision_updates_total", 1);
    }
    if exploration.visible_revision() != visible_revision_before {
        record_world_exploration_counter(perf_collector, "visible_revision_updates_total", 1);
    }
}

pub fn living_citizen_reveal_sources<'a>(
    navigation: &NavigationGrid,
    policy: &WorldExplorationPolicy,
    citizens: impl IntoIterator<
        Item = (
            &'a crate::gameplay::ai::LifeState,
            Option<&'a crate::gameplay::ai::PhysicalPosition>,
            Option<&'a GridPosition>,
        ),
    >,
) -> Vec<(GridPosition, u32)> {
    citizens
        .into_iter()
        .filter(|(life_state, _, _)| **life_state == crate::gameplay::ai::LifeState::Alive)
        .filter_map(|(_, physical_position, grid_position)| {
            physical_position
                .and_then(|position| navigation.world_to_cell(position.0))
                .or_else(|| grid_position.copied())
                .map(|cell| (cell, policy.citizen_reveal_radius))
        })
        .collect()
}

fn apply_reveal(
    dimensions: UVec2,
    discovered_cells: &mut [u64],
    visible_cells: &mut [u64],
    center: GridPosition,
    radius: u32,
    outcome: &mut WorldExplorationRevealOutcome,
) {
    let Some(rect) = reveal_rect(dimensions, center, radius) else {
        return;
    };
    for cell in rect.iter_cells() {
        if insert_bit(discovered_cells, dimensions, cell) {
            outcome.newly_discovered = outcome.newly_discovered.saturating_add(1);
        }
        if insert_bit(visible_cells, dimensions, cell) {
            outcome.newly_visible = outcome.newly_visible.saturating_add(1);
        }
    }
}

fn frontier_candidates(
    exploration: WorldExplorationRead<'_>,
    navigation: &NavigationGrid,
    current: Option<GridPosition>,
    policy: FrontierSelectionPolicy,
) -> Vec<FrontierCandidate> {
    let dimensions = exploration.dimensions();
    let mut candidates = Vec::new();

    for y in 0..dimensions.y {
        for x in 0..dimensions.x {
            let cell = GridPosition::new(
                i32::try_from(x).unwrap_or_default(),
                i32::try_from(y).unwrap_or_default(),
            );
            if !exploration.is_cell_discovered(cell) || !navigation.is_walkable(cell) {
                continue;
            }
            let Some(score) = frontier_score(exploration, cell, policy.nearby_undiscovered_radius)
            else {
                continue;
            };
            candidates.push(FrontierCandidate {
                cell,
                distance: current.map_or(0, |current| current.manhattan_distance(cell)),
                score,
            });
        }
    }

    candidates.sort_by(|left, right| {
        left.distance
            .cmp(&right.distance)
            .then_with(|| right.score.cmp(&left.score))
            .then_with(|| left.cell.0.y.cmp(&right.cell.0.y))
            .then_with(|| left.cell.0.x.cmp(&right.cell.0.x))
    });
    candidates.truncate(policy.max_candidate_cells);
    candidates
}

fn frontier_score(
    exploration: WorldExplorationRead<'_>,
    cell: GridPosition,
    nearby_undiscovered_radius: u32,
) -> Option<u32> {
    let radius = i32::try_from(nearby_undiscovered_radius).unwrap_or(i32::MAX);
    let mut adjacent_undiscovered = 0u32;
    let mut nearby_undiscovered = 0u32;

    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let candidate = GridPosition::new(cell.0.x + dx, cell.0.y + dy);
            if cell_index(exploration.dimensions(), candidate).is_none()
                || exploration.is_cell_discovered(candidate)
            {
                continue;
            }
            nearby_undiscovered = nearby_undiscovered.saturating_add(1);
            if dx.abs() + dy.abs() == 1 {
                adjacent_undiscovered = adjacent_undiscovered.saturating_add(1);
            }
        }
    }

    if adjacent_undiscovered == 0 && nearby_undiscovered == 0 {
        return None;
    }

    Some(
        adjacent_undiscovered
            .saturating_mul(1_000)
            .saturating_add(nearby_undiscovered),
    )
}

fn set_cell_bit(dimensions: UVec2, cells: &mut [u64], position: GridPosition) {
    let Some(index) = cell_index(dimensions, position) else {
        return;
    };
    let word_index = index / u64::BITS as usize;
    let bit_mask = 1u64 << (index % u64::BITS as usize);
    cells[word_index] |= bit_mask;
}

fn reveal_rect(dimensions: UVec2, center: GridPosition, radius: u32) -> Option<GridRect> {
    let radius = i32::try_from(radius).unwrap_or(i32::MAX);
    GridRect::new(
        center.0.x.saturating_sub(radius),
        center.0.y.saturating_sub(radius),
        u32::try_from(radius.saturating_mul(2).saturating_add(1)).unwrap_or(u32::MAX),
        u32::try_from(radius.saturating_mul(2).saturating_add(1)).unwrap_or(u32::MAX),
    )
    .clamped_to(dimensions)
}

fn cardinal_neighbors(position: GridPosition) -> [GridPosition; 4] {
    [
        GridPosition::new(position.0.x - 1, position.0.y),
        GridPosition::new(position.0.x + 1, position.0.y),
        GridPosition::new(position.0.x, position.0.y - 1),
        GridPosition::new(position.0.x, position.0.y + 1),
    ]
}

fn cell_index(dimensions: UVec2, position: GridPosition) -> Option<usize> {
    let x = u32::try_from(position.0.x).ok()?;
    let y = u32::try_from(position.0.y).ok()?;
    if x >= dimensions.x || y >= dimensions.y {
        return None;
    }

    let width = usize::try_from(dimensions.x).ok()?;
    let x = usize::try_from(x).ok()?;
    let y = usize::try_from(y).ok()?;
    Some(y.saturating_mul(width).saturating_add(x))
}

fn contains_bit(cells: &[u64], dimensions: UVec2, position: GridPosition) -> bool {
    let Some(index) = cell_index(dimensions, position) else {
        return false;
    };
    let word = index / 64;
    let bit = index % 64;
    cells
        .get(word)
        .is_some_and(|value| (*value & (1_u64 << bit)) != 0)
}

fn insert_bit(cells: &mut [u64], dimensions: UVec2, position: GridPosition) -> bool {
    let Some(index) = cell_index(dimensions, position) else {
        return false;
    };
    let word = index / 64;
    let bit = index % 64;
    let mask = 1_u64 << bit;
    let Some(value) = cells.get_mut(word) else {
        return false;
    };
    if (*value & mask) != 0 {
        return false;
    }

    *value |= mask;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cell_indexing_spans_rows_and_word_boundaries() {
        let mut state = WorldExplorationState::default();
        state.initialize_map(UVec2::new(9, 8));

        assert!(state.set_cell_discovered(GridPosition::new(0, 0)));
        assert!(state.set_cell_discovered(GridPosition::new(8, 0)));
        assert!(state.set_cell_discovered(GridPosition::new(0, 7)));
        assert!(state.set_cell_discovered(GridPosition::new(8, 7)));

        assert!(state.is_cell_discovered(GridPosition::new(0, 0)));
        assert!(state.is_cell_discovered(GridPosition::new(8, 0)));
        assert!(state.is_cell_discovered(GridPosition::new(0, 7)));
        assert!(state.is_cell_discovered(GridPosition::new(8, 7)));
        assert!(!state.is_cell_discovered(GridPosition::new(4, 4)));
    }

    #[test]
    fn initialize_map_resets_discovery_and_visibility_when_dimensions_change() {
        let mut state = WorldExplorationState::default();

        state.initialize_map(UVec2::new(4, 4));
        assert!(state.set_cell_discovered(GridPosition::new(1, 1)));
        assert!(state.set_cell_visible(GridPosition::new(2, 2)));

        let discovered_revision = state.discovered_revision();
        let visible_revision = state.visible_revision();
        state.initialize_map(UVec2::new(6, 3));

        assert_eq!(state.dimensions(), UVec2::new(6, 3));
        assert!(state.discovered_revision() > discovered_revision);
        assert!(state.visible_revision() > visible_revision);
        assert!(!state.is_cell_discovered(GridPosition::new(1, 1)));
        assert!(!state.is_cell_visible(GridPosition::new(2, 2)));
    }

    #[test]
    fn initialize_map_is_stable_when_dimensions_do_not_change() {
        let mut state = WorldExplorationState::default();
        state.initialize_map(UVec2::new(3, 3));
        assert!(state.set_cell_discovered(GridPosition::new(1, 1)));
        assert!(state.set_cell_visible(GridPosition::new(1, 1)));

        let discovered_revision = state.discovered_revision();
        let visible_revision = state.visible_revision();
        state.initialize_map(UVec2::new(3, 3));

        assert_eq!(state.discovered_revision(), discovered_revision);
        assert_eq!(state.visible_revision(), visible_revision);
        assert!(state.is_cell_discovered(GridPosition::new(1, 1)));
        assert!(state.is_cell_visible(GridPosition::new(1, 1)));
    }

    #[test]
    fn out_of_bounds_positions_do_not_mutate_state() {
        let mut state = WorldExplorationState::default();
        state.initialize_map(UVec2::new(3, 2));
        let discovered_revision = state.discovered_revision();
        let visible_revision = state.visible_revision();

        for position in [
            GridPosition::new(-1, 0),
            GridPosition::new(0, -1),
            GridPosition::new(3, 0),
            GridPosition::new(0, 2),
        ] {
            assert!(!state.set_cell_discovered(position));
            assert!(!state.set_cell_visible(position));
            assert!(!state.is_cell_discovered(position));
            assert!(!state.is_cell_visible(position));
        }

        assert_eq!(state.discovered_revision(), discovered_revision);
        assert_eq!(state.visible_revision(), visible_revision);
    }

    #[test]
    fn revisions_only_advance_when_state_changes() {
        let mut state = WorldExplorationState::default();
        state.initialize_map(UVec2::new(4, 4));

        let initial_discovered_revision = state.discovered_revision();
        let initial_visible_revision = state.visible_revision();

        assert!(state.set_cell_discovered(GridPosition::new(1, 1)));
        assert!(state.discovered_revision() > initial_discovered_revision);
        let after_discovered_revision = state.discovered_revision();
        assert!(!state.set_cell_discovered(GridPosition::new(1, 1)));
        assert_eq!(state.discovered_revision(), after_discovered_revision);

        assert!(state.set_cell_visible(GridPosition::new(1, 1)));
        assert!(state.visible_revision() > initial_visible_revision);
        let after_visible_revision = state.visible_revision();
        assert!(!state.set_cell_visible(GridPosition::new(1, 1)));
        assert_eq!(state.visible_revision(), after_visible_revision);

        assert!(state.clear_visible_cells());
        let after_clear_revision = state.visible_revision();
        assert!(!state.clear_visible_cells());
        assert_eq!(state.visible_revision(), after_clear_revision);
    }

    #[test]
    fn rect_and_source_queries_use_discovery_and_visibility_contracts() {
        let mut state = WorldExplorationState::default();
        state.initialize_map(UVec2::new(5, 5));
        for cell in GridRect::new(1, 1, 2, 2).iter_cells() {
            assert!(state.set_cell_discovered(cell));
        }
        assert!(state.set_cell_visible(GridPosition::new(2, 2)));

        assert!(state.is_rect_discovered(GridRect::new(1, 1, 2, 2)));
        assert!(!state.is_rect_discovered(GridRect::new(1, 1, 3, 2)));
        assert!(state.static_source_is_known(GridPosition::new(2, 1)));
        assert!(state.dynamic_entity_is_visible(GridPosition::new(2, 2)));
        assert!(!state.dynamic_entity_is_visible(GridPosition::new(2, 1)));
    }

    #[test]
    fn legacy_full_visibility_helper_is_explicit_and_in_bounds_only() {
        let exploration = WorldExplorationRead::legacy_full_visibility_for_tests(UVec2::new(4, 3));

        assert!(exploration.is_cell_discovered(GridPosition::new(3, 2)));
        assert!(exploration.is_cell_visible(GridPosition::new(0, 0)));
        assert!(exploration.static_source_is_known(GridPosition::new(1, 1)));
        assert!(exploration.dynamic_entity_is_visible(GridPosition::new(2, 2)));
        assert!(exploration.is_rect_discovered(GridRect::new(1, 1, 2, 2)));
        assert!(!exploration.is_cell_discovered(GridPosition::new(4, 0)));
        assert!(!exploration.is_rect_discovered(GridRect::new(3, 2, 2, 1)));
    }

    #[test]
    fn reveal_radius_clamps_to_map_edges_and_discovers_monotonically() {
        let mut state = WorldExplorationState::default();
        state.initialize_map(UVec2::new(4, 4));

        let first = state.reveal_radius(GridPosition::new(0, 0), 1);
        assert_eq!(first.newly_discovered, 4);
        assert_eq!(first.newly_visible, 4);
        assert!(state.is_cell_discovered(GridPosition::new(0, 0)));
        assert!(state.is_cell_discovered(GridPosition::new(1, 1)));
        assert!(!state.is_cell_discovered(GridPosition::new(2, 2)));

        let second = state.reveal_radius(GridPosition::new(0, 0), 1);
        assert_eq!(second.newly_discovered, 0);
        assert_eq!(second.newly_visible, 0);
        assert_eq!(state.discovered_revision(), 2);
        assert_eq!(state.visible_revision(), 2);
    }

    #[test]
    fn rebuild_visible_from_reveals_preserves_discovery_and_refreshes_transient_visibility() {
        let mut state = WorldExplorationState::default();
        state.initialize_map(UVec2::new(6, 6));

        let first = state.rebuild_visible_from_reveals([
            (GridPosition::new(1, 1), 1),
            (GridPosition::new(4, 4), 0),
        ]);
        assert_eq!(first.newly_discovered, 10);
        assert_eq!(first.newly_visible, 10);
        assert!(state.is_cell_visible(GridPosition::new(1, 1)));
        assert!(state.is_cell_visible(GridPosition::new(4, 4)));

        let discovered_revision = state.discovered_revision();
        let visible_revision = state.visible_revision();
        let second = state.rebuild_visible_from_reveals([(GridPosition::new(4, 4), 0)]);
        assert_eq!(second.newly_discovered, 0);
        assert_eq!(second.newly_visible, 1);
        assert_eq!(state.discovered_revision(), discovered_revision);
        assert!(state.visible_revision() > visible_revision);
        assert!(!state.is_cell_visible(GridPosition::new(1, 1)));
        assert!(state.is_cell_visible(GridPosition::new(4, 4)));
        assert!(state.is_cell_discovered(GridPosition::new(1, 1)));
    }

    #[test]
    fn frontier_queries_are_deterministic_and_can_filter_walkability() {
        let mut state = WorldExplorationState::default();
        state.initialize_map(UVec2::new(4, 4));
        for cell in [
            GridPosition::new(0, 0),
            GridPosition::new(1, 0),
            GridPosition::new(0, 1),
            GridPosition::new(1, 1),
            GridPosition::new(2, 1),
        ] {
            assert!(state.set_cell_discovered(cell));
        }

        assert_eq!(
            state.frontier_cells(),
            vec![
                GridPosition::new(1, 0),
                GridPosition::new(0, 1),
                GridPosition::new(1, 1),
                GridPosition::new(2, 1),
            ]
        );

        let mut navigation = NavigationGrid::new(UVec2::new(4, 4), 1);
        navigation.apply_dynamic_cells(
            &[GridPosition::new(1, 1)],
            super::super::DynamicBlocker::Building,
        );
        assert_eq!(
            state.walkable_frontier_cells(&navigation),
            vec![
                GridPosition::new(1, 0),
                GridPosition::new(0, 1),
                GridPosition::new(2, 1),
            ]
        );
    }

    #[test]
    fn frontier_target_selection_returns_none_when_no_frontier_exists() {
        let mut state = WorldExplorationState::default();
        state.initialize_map(UVec2::new(3, 3));
        for y in 0..3 {
            for x in 0..3 {
                assert!(state.set_cell_discovered(GridPosition::new(x, y)));
            }
        }

        let navigation = NavigationGrid::new(UVec2::new(3, 3), 1);

        assert_eq!(
            WorldExplorationRead::from_state(&state).select_frontier_target_area(
                &navigation,
                Some(GridPosition::new(1, 1)),
                FrontierSelectionPolicy::default(),
            ),
            None
        );
    }

    #[test]
    fn frontier_target_selection_skips_blocked_frontiers() {
        let mut state = WorldExplorationState::default();
        state.initialize_map(UVec2::new(4, 4));
        for cell in [
            GridPosition::new(0, 0),
            GridPosition::new(1, 0),
            GridPosition::new(0, 1),
            GridPosition::new(1, 1),
        ] {
            assert!(state.set_cell_discovered(cell));
        }

        let mut navigation = NavigationGrid::new(UVec2::new(4, 4), 1);
        navigation.apply_dynamic_cells(
            &[GridPosition::new(1, 0)],
            super::super::DynamicBlocker::Building,
        );

        assert_eq!(
            WorldExplorationRead::from_state(&state).select_frontier_target_area(
                &navigation,
                Some(GridPosition::new(0, 0)),
                FrontierSelectionPolicy {
                    nearby_undiscovered_radius: 1,
                    max_candidate_cells: 16,
                },
            ),
            Some(GridRect::new(0, 1, 1, 1))
        );
    }

    #[test]
    fn frontier_target_selection_prefers_nearest_walkable_frontier() {
        let mut state = WorldExplorationState::default();
        state.initialize_map(UVec2::new(5, 5));
        for cell in [
            GridPosition::new(0, 0),
            GridPosition::new(0, 1),
            GridPosition::new(3, 2),
        ] {
            assert!(state.set_cell_discovered(cell));
        }

        let navigation = NavigationGrid::new(UVec2::new(5, 5), 1);

        assert_eq!(
            WorldExplorationRead::from_state(&state).select_frontier_target_area(
                &navigation,
                Some(GridPosition::new(0, 0)),
                FrontierSelectionPolicy {
                    nearby_undiscovered_radius: 1,
                    max_candidate_cells: 16,
                },
            ),
            Some(GridRect::new(0, 1, 1, 1))
        );
    }

    #[test]
    fn frontier_target_selection_breaks_ties_by_coordinates() {
        let mut state = WorldExplorationState::default();
        state.initialize_map(UVec2::new(4, 4));
        for cell in [
            GridPosition::new(0, 0),
            GridPosition::new(1, 0),
            GridPosition::new(0, 1),
            GridPosition::new(1, 1),
        ] {
            assert!(state.set_cell_discovered(cell));
        }

        let navigation = NavigationGrid::new(UVec2::new(4, 4), 1);

        assert_eq!(
            WorldExplorationRead::from_state(&state).select_frontier_target_area(
                &navigation,
                Some(GridPosition::new(0, 0)),
                FrontierSelectionPolicy {
                    nearby_undiscovered_radius: 1,
                    max_candidate_cells: 16,
                },
            ),
            Some(GridRect::new(1, 0, 1, 1))
        );
    }

    fn exploration_runtime_test_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(WorldExplorationRuntimePlugin);
        app.world_mut().spawn((
            super::super::WorldMap,
            NavigationGrid::new(UVec2::new(12, 12), 1),
        ));
        app.world_mut()
            .resource_mut::<WorldExplorationPolicy>()
            .citizen_reveal_radius = 1;
        app
    }

    #[test]
    fn exploration_refresh_reveals_from_living_citizens_and_tracks_movement() {
        let mut app = exploration_runtime_test_app();
        let citizen = app
            .world_mut()
            .spawn((
                crate::gameplay::settlement::Citizen,
                crate::gameplay::ai::LifeState::Alive,
                crate::gameplay::ai::PhysicalPosition(Vec2::new(2.5, 2.5)),
            ))
            .id();

        app.world_mut().run_schedule(FixedUpdate);
        {
            let state = app.world().resource::<WorldExplorationState>();
            assert!(state.is_cell_discovered(GridPosition::new(2, 2)));
            assert!(state.is_cell_visible(GridPosition::new(2, 2)));
            assert!(!state.is_cell_discovered(GridPosition::new(6, 6)));
        }

        app.world_mut()
            .entity_mut(citizen)
            .insert(crate::gameplay::ai::PhysicalPosition(Vec2::new(6.5, 6.5)));
        app.world_mut().run_schedule(FixedUpdate);

        let state = app.world().resource::<WorldExplorationState>();
        assert!(state.is_cell_discovered(GridPosition::new(2, 2)));
        assert!(state.is_cell_discovered(GridPosition::new(6, 6)));
        assert!(!state.is_cell_visible(GridPosition::new(2, 2)));
        assert!(state.is_cell_visible(GridPosition::new(6, 6)));
    }

    #[test]
    fn exploration_refresh_ignores_dead_noncitizen_and_invalid_sources() {
        let mut app = exploration_runtime_test_app();
        app.world_mut().spawn((
            crate::gameplay::settlement::Citizen,
            crate::gameplay::ai::LifeState::Dead,
            crate::gameplay::ai::PhysicalPosition(Vec2::new(3.5, 3.5)),
        ));
        app.world_mut().spawn((
            crate::gameplay::ai::LifeState::Alive,
            crate::gameplay::ai::PhysicalPosition(Vec2::new(8.5, 8.5)),
        ));
        app.world_mut().spawn((
            crate::gameplay::settlement::Citizen,
            crate::gameplay::ai::LifeState::Alive,
            crate::gameplay::ai::PhysicalPosition(Vec2::new(-1.0, -1.0)),
            GridPosition::new(4, 4),
        ));
        app.world_mut().spawn((
            crate::gameplay::settlement::Citizen,
            crate::gameplay::ai::LifeState::Alive,
            crate::gameplay::ai::PhysicalPosition(Vec2::new(-5.0, -5.0)),
        ));

        app.world_mut().run_schedule(FixedUpdate);

        let state = app.world().resource::<WorldExplorationState>();
        assert!(state.is_cell_discovered(GridPosition::new(4, 4)));
        assert!(state.is_cell_visible(GridPosition::new(4, 4)));
        assert!(!state.is_cell_discovered(GridPosition::new(2, 2)));
        assert!(!state.is_cell_discovered(GridPosition::new(8, 8)));
        assert!(!state.is_cell_discovered(GridPosition::new(0, 0)));
    }

    #[test]
    fn startup_refresh_reveals_citizens_before_first_fixed_step() {
        let mut app = exploration_runtime_test_app();
        app.world_mut().spawn((
            crate::gameplay::settlement::Citizen,
            crate::gameplay::ai::LifeState::Alive,
            crate::gameplay::ai::PhysicalPosition(Vec2::new(2.5, 2.5)),
        ));

        app.update();

        let state = app.world().resource::<WorldExplorationState>();
        assert!(state.is_cell_discovered(GridPosition::new(2, 2)));
        assert!(state.is_cell_visible(GridPosition::new(2, 2)));
    }

    #[test]
    fn startup_refresh_does_not_reveal_from_camera_positions() {
        let mut app = exploration_runtime_test_app();
        app.world_mut().spawn((
            Camera3d::default(),
            Transform::default(),
            GlobalTransform::default(),
            GridPosition::new(10, 10),
        ));

        app.update();

        let state = app.world().resource::<WorldExplorationState>();
        assert_eq!(state.dimensions(), UVec2::new(12, 12));
        assert!(!state.is_cell_discovered(GridPosition::new(10, 10)));
        assert!(!state.is_cell_visible(GridPosition::new(10, 10)));
    }

    #[test]
    fn visible_cells_can_be_rebuilt_without_mutating_discovery() {
        let mut state = WorldExplorationState::default();
        state.initialize_map(UVec2::new(5, 5));
        state.reveal_radius(GridPosition::new(1, 1), 0);
        let discovered_revision = state.discovered_revision();
        let visible_revision = state.visible_revision();

        assert!(state.rebuild_visible_from_cells([GridPosition::new(4, 4)]));

        assert_eq!(state.discovered_revision(), discovered_revision);
        assert!(state.visible_revision() > visible_revision);
        assert!(state.is_cell_discovered(GridPosition::new(1, 1)));
        assert!(!state.is_cell_discovered(GridPosition::new(4, 4)));
        assert!(!state.is_cell_visible(GridPosition::new(1, 1)));
        assert!(state.is_cell_visible(GridPosition::new(4, 4)));
    }
}
