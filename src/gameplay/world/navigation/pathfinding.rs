use std::cmp::Ordering;

use crate::gameplay::testing::performance::{PerfTimingScope, PerformanceCollector};
use crate::prelude::*;

#[cfg(test)]
use super::GridRect;
use super::{GridPosition, NavigationGrid};

const CARDINAL_COST: u32 = 10;
const DIAGONAL_COST: u32 = 14;
const PATHFINDING_METRIC_GROUP: &str = "Pathfinding";
const PATHFINDING_TIMING: &str = "find_path_to_any";
const NEIGHBOR_OFFSETS: [(i32, i32, u32); 8] = [
    (-1, 0, CARDINAL_COST),
    (1, 0, CARDINAL_COST),
    (0, -1, CARDINAL_COST),
    (0, 1, CARDINAL_COST),
    (-1, -1, DIAGONAL_COST),
    (1, -1, DIAGONAL_COST),
    (-1, 1, DIAGONAL_COST),
    (1, 1, DIAGONAL_COST),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavigationPath {
    cells: Vec<GridPosition>,
    pub total_cost: u32,
}

impl NavigationPath {
    pub fn from_cells(cells: Vec<GridPosition>, total_cost: u32) -> Self {
        Self { cells, total_cost }
    }

    pub fn cells(&self) -> &[GridPosition] {
        &self.cells
    }

    pub fn destination(&self) -> Option<GridPosition> {
        self.cells.last().copied()
    }

    #[allow(clippy::cast_precision_loss, clippy::suboptimal_flops)]
    pub fn world_waypoints(&self, cell_size: u16) -> Vec<Vec2> {
        let cell_size = f32::from(cell_size);

        self.cells
            .iter()
            .map(|cell| {
                Vec2::new(
                    cell.0.x as f32 * cell_size + cell_size / 2.0,
                    cell.0.y as f32 * cell_size + cell_size / 2.0,
                )
            })
            .collect()
    }
}

#[derive(Resource, Default)]
pub struct PathfindingRuntimeContext {
    workspace: PathfindingWorkspace,
}

#[derive(Debug, Default)]
struct PathfindingWorkspace {
    frontier: BinaryHeap<PathNode>,
    walkable_goals: Vec<GridPosition>,
    came_from: Vec<Option<GridPosition>>,
    g_score: Vec<u32>,
    touched_indices: Vec<usize>,
    goal_flags: Vec<bool>,
    touched_goal_indices: Vec<usize>,
}

#[derive(Debug, Clone, Copy)]
struct WalkableNeighbor {
    position: GridPosition,
    index: usize,
    cost: u32,
}

impl PathfindingWorkspace {
    fn prepare(&mut self, total_cells: usize) {
        self.reset_touched();
        self.frontier.clear();
        self.walkable_goals.clear();

        if self.came_from.len() < total_cells {
            self.came_from.resize(total_cells, None);
        }
        if self.g_score.len() < total_cells {
            self.g_score.resize(total_cells, u32::MAX);
        }
        if self.goal_flags.len() < total_cells {
            self.goal_flags.resize(total_cells, false);
        }
    }

    fn reset_touched(&mut self) {
        for index in self.touched_indices.drain(..) {
            self.came_from[index] = None;
            self.g_score[index] = u32::MAX;
        }
        for index in self.touched_goal_indices.drain(..) {
            self.goal_flags[index] = false;
        }
    }

    fn best_cost(&self, index: usize) -> Option<u32> {
        self.g_score
            .get(index)
            .copied()
            .filter(|cost| *cost != u32::MAX)
    }

    fn set_cost(&mut self, index: usize, previous: Option<GridPosition>, cost: u32) {
        if self.g_score.get(index).copied() == Some(u32::MAX) {
            self.touched_indices.push(index);
        }

        self.g_score[index] = cost;
        self.came_from[index] = previous;
    }

    fn previous(&self, index: usize) -> Option<GridPosition> {
        self.came_from.get(index).copied().flatten()
    }

    fn mark_goal(&mut self, index: usize) {
        if !self.goal_flags[index] {
            self.goal_flags[index] = true;
            self.touched_goal_indices.push(index);
        }
    }

    fn is_goal(&self, index: usize) -> bool {
        self.goal_flags.get(index).copied().unwrap_or_default()
    }
}

impl NavigationGrid {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    pub fn world_to_cell(&self, position: Vec2) -> Option<GridPosition> {
        if !position.is_finite() {
            return None;
        }

        let cell_size = f32::from(self.cell_size());
        let x = (position.x / cell_size).floor() as i32;
        let y = (position.y / cell_size).floor() as i32;
        let cell = GridPosition::new(x, y);

        self.get(cell).map(|_| cell)
    }

    #[allow(clippy::cast_precision_loss, clippy::suboptimal_flops)]
    pub fn cell_center(&self, cell: GridPosition) -> Vec2 {
        let cell_size = f32::from(self.cell_size());

        Vec2::new(
            cell.0.x as f32 * cell_size + cell_size / 2.0,
            cell.0.y as f32 * cell_size + cell_size / 2.0,
        )
    }

    pub fn find_path(&self, start: GridPosition, goal: GridPosition) -> Option<NavigationPath> {
        self.find_path_to_any(start, &[goal])
    }

    pub fn find_path_to_any(
        &self,
        start: GridPosition,
        goals: &[GridPosition],
    ) -> Option<NavigationPath> {
        self.find_path_to_any_with_collector(start, goals, None)
    }

    pub fn find_direct_path_to_any(
        &self,
        start: GridPosition,
        goals: &[GridPosition],
    ) -> Option<NavigationPath> {
        direct_path_to_any_goal(self, start, goals)
    }

    pub fn find_path_to_any_with_collector(
        &self,
        start: GridPosition,
        goals: &[GridPosition],
        perf_collector: Option<&PerformanceCollector>,
    ) -> Option<NavigationPath> {
        self.find_path_to_any_with_runtime_context(start, goals, perf_collector, None)
    }

    pub fn find_path_to_any_with_runtime_context(
        &self,
        start: GridPosition,
        goals: &[GridPosition],
        perf_collector: Option<&PerformanceCollector>,
        runtime_context: Option<&mut PathfindingRuntimeContext>,
    ) -> Option<NavigationPath> {
        let mut fallback_workspace = PathfindingWorkspace::default();
        let workspace =
            runtime_context.map_or(&mut fallback_workspace, |context| &mut context.workspace);
        self.find_path_to_any_in_workspace(start, goals, perf_collector, workspace)
    }

    fn find_path_to_any_in_workspace(
        &self,
        start: GridPosition,
        goals: &[GridPosition],
        perf_collector: Option<&PerformanceCollector>,
        workspace: &mut PathfindingWorkspace,
    ) -> Option<NavigationPath> {
        let mut metrics = PathfindingMetrics::new(perf_collector, goals.len());
        let dimensions = self.dimensions();
        if !self.is_walkable(start) || goals.is_empty() {
            if !self.is_walkable(start) {
                metrics.record_counter("invalid_start_calls");
            }
            if goals.is_empty() {
                metrics.record_counter("empty_goal_calls");
            }
            return None;
        }

        workspace.prepare(total_grid_cells(dimensions));
        for goal in goals.iter().copied().filter(|goal| self.is_walkable(*goal)) {
            let Some(goal_index) = grid_position_index(dimensions, goal) else {
                continue;
            };
            workspace.mark_goal(goal_index);
            workspace.walkable_goals.push(goal);
        }
        metrics.record_walkable_goals(workspace.walkable_goals.len());

        if workspace.walkable_goals.is_empty() {
            metrics.record_counter("all_goals_blocked_calls");
            return None;
        }

        let Some(start_index) = grid_position_index(dimensions, start) else {
            metrics.record_counter("invalid_start_calls");
            return None;
        };

        if workspace.is_goal(start_index) {
            metrics.record_counter("already_at_goal_calls");
            let path = NavigationPath::from_cells(vec![start], 0);
            metrics.record_success(&path);
            return Some(path);
        }

        let single_goal = match workspace.walkable_goals.as_slice() {
            [goal] => Some(*goal),
            _ => None,
        };
        if let Some(path) = direct_path_to_any_goal(self, start, &workspace.walkable_goals) {
            metrics.record_counter("direct_path_shortcuts");
            metrics.record_success(&path);
            return Some(path);
        }
        workspace.frontier.push(PathNode::new(
            start,
            0,
            goal_heuristic_cost(start, single_goal, &workspace.walkable_goals),
        ));
        metrics.record_frontier_push();
        workspace.set_cost(start_index, None, 0);
        let mut best_discovered_goal = None;

        while let Some(node) = workspace.frontier.pop() {
            metrics.record_frontier_pop();
            let Some(node_index) = grid_position_index(dimensions, node.position) else {
                continue;
            };
            if workspace
                .best_cost(node_index)
                .is_some_and(|best_cost| node.cost > best_cost)
            {
                continue;
            }

            if let Some((goal, goal_cost)) = best_discovered_goal
                && node.priority >= goal_cost
            {
                let path = reconstruct_path(self, goal, workspace, goal_cost);
                metrics.record_success(&path);
                return Some(path);
            }

            if workspace.is_goal(node_index) {
                let path = reconstruct_path(self, node.position, workspace, node.cost);
                metrics.record_success(&path);
                return Some(path);
            }

            metrics.record_expanded_node();
            for neighbor in self.walkable_neighbors_with_indices(dimensions, node.position) {
                let new_cost = node.cost.saturating_add(neighbor.cost);
                let is_better = workspace
                    .best_cost(neighbor.index)
                    .is_none_or(|existing| new_cost < existing);

                if is_better {
                    workspace.set_cost(neighbor.index, Some(node.position), new_cost);
                    if workspace.is_goal(neighbor.index)
                        && best_discovered_goal
                            .is_none_or(|(_goal, best_cost)| new_cost < best_cost)
                    {
                        best_discovered_goal = Some((neighbor.position, new_cost));
                    }
                    workspace.frontier.push(PathNode::new(
                        neighbor.position,
                        new_cost,
                        new_cost.saturating_add(goal_heuristic_cost(
                            neighbor.position,
                            single_goal,
                            &workspace.walkable_goals,
                        )),
                    ));
                    metrics.record_frontier_push();
                }
            }

            if let Some((goal, goal_cost)) = best_discovered_goal
                && workspace
                    .frontier
                    .peek()
                    .is_none_or(|next| next.priority >= goal_cost)
            {
                let path = reconstruct_path(self, goal, workspace, goal_cost);
                metrics.record_success(&path);
                return Some(path);
            }
        }

        metrics.record_counter("no_path_results");
        None
    }

    pub fn walkable_neighbors(
        &self,
        position: GridPosition,
    ) -> impl Iterator<Item = (GridPosition, u32)> + '_ {
        NEIGHBOR_OFFSETS
            .map(|(dx, dy, cost)| self.walkable_neighbor_step(position, dx, dy, cost))
            .into_iter()
            .flatten()
    }

    fn walkable_neighbors_with_indices(
        &self,
        dimensions: UVec2,
        position: GridPosition,
    ) -> impl Iterator<Item = WalkableNeighbor> + '_ {
        NEIGHBOR_OFFSETS
            .map(|(dx, dy, cost)| {
                self.walkable_neighbor_step_with_index(dimensions, position, dx, dy, cost)
            })
            .into_iter()
            .flatten()
    }

    fn walkable_neighbor_step(
        &self,
        position: GridPosition,
        dx: i32,
        dy: i32,
        cost: u32,
    ) -> Option<(GridPosition, u32)> {
        let neighbor = GridPosition::new(position.0.x + dx, position.0.y + dy);

        if !self.is_walkable(neighbor) {
            return None;
        }

        if dx != 0 && dy != 0 {
            let horizontal = GridPosition::new(position.0.x + dx, position.0.y);
            let vertical = GridPosition::new(position.0.x, position.0.y + dy);

            if !(self.is_walkable(horizontal) && self.is_walkable(vertical)) {
                return None;
            }
        }

        Some((neighbor, cost))
    }

    fn walkable_neighbor_step_with_index(
        &self,
        dimensions: UVec2,
        position: GridPosition,
        dx: i32,
        dy: i32,
        cost: u32,
    ) -> Option<WalkableNeighbor> {
        let (neighbor, cost) = self.walkable_neighbor_step(position, dx, dy, cost)?;
        let index = grid_position_index(dimensions, neighbor)?;

        Some(WalkableNeighbor {
            position: neighbor,
            index,
            cost,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PathNode {
    position: GridPosition,
    cost: u32,
    priority: u32,
}

impl PathNode {
    const fn new(position: GridPosition, cost: u32, priority: u32) -> Self {
        Self {
            position,
            cost,
            priority,
        }
    }
}

impl Ord for PathNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .priority
            .cmp(&self.priority)
            .then_with(|| other.cost.cmp(&self.cost))
    }
}

impl PartialOrd for PathNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

struct PathfindingMetrics {
    collector: Option<PerformanceCollector>,
    _timing_scope: PerfTimingScope,
    frontier_pushes: u64,
    frontier_pops: u64,
    expanded_nodes: u64,
}

impl PathfindingMetrics {
    fn new(perf_collector: Option<&PerformanceCollector>, requested_goal_count: usize) -> Self {
        let collector = perf_collector.cloned();
        if let Some(collector) = &collector {
            collector.increment_counter(PATHFINDING_METRIC_GROUP, "calls");
        }
        let metrics = Self {
            _timing_scope: PerfTimingScope::start_with_collector(
                collector.as_ref(),
                PATHFINDING_METRIC_GROUP,
                PATHFINDING_TIMING,
            ),
            collector,
            frontier_pushes: 0,
            frontier_pops: 0,
            expanded_nodes: 0,
        };
        metrics.seed_outcome_counters();
        metrics.record_total(
            "requested_goals_total",
            saturating_usize_to_u64(requested_goal_count),
        );
        metrics
    }

    fn seed_outcome_counters(&self) {
        for counter in [
            "invalid_start_calls",
            "empty_goal_calls",
            "all_goals_blocked_calls",
            "already_at_goal_calls",
            "no_path_results",
        ] {
            self.seed_counter(counter);
        }
    }

    fn seed_counter(&self, counter: &str) {
        if let Some(collector) = &self.collector {
            collector.record_counter(PATHFINDING_METRIC_GROUP, counter, 0);
        }
    }

    fn record_counter(&self, counter: &str) {
        if let Some(collector) = &self.collector {
            collector.increment_counter(PATHFINDING_METRIC_GROUP, counter);
        }
    }

    fn record_total(&self, counter: &str, value: u64) {
        if value == 0 {
            return;
        }

        if let Some(collector) = &self.collector {
            collector.record_counter(PATHFINDING_METRIC_GROUP, counter, value);
        }
    }

    fn record_walkable_goals(&self, walkable_goal_count: usize) {
        if self.collector.is_none() {
            return;
        }

        self.record_total(
            "walkable_goals_total",
            saturating_usize_to_u64(walkable_goal_count),
        );
        self.record_counter(walkable_goal_bucket(walkable_goal_count));
    }

    fn record_frontier_push(&mut self) {
        self.frontier_pushes = self.frontier_pushes.saturating_add(1);
    }

    fn record_frontier_pop(&mut self) {
        self.frontier_pops = self.frontier_pops.saturating_add(1);
    }

    fn record_expanded_node(&mut self) {
        self.expanded_nodes = self.expanded_nodes.saturating_add(1);
    }

    fn record_success(&self, path: &NavigationPath) {
        if self.collector.is_none() {
            return;
        }

        self.record_counter("successful_paths");
        self.record_total(
            "path_length_cells_total",
            saturating_usize_to_u64(path.cells().len()),
        );
        self.record_total("path_total_cost_total", u64::from(path.total_cost));
    }
}

impl Drop for PathfindingMetrics {
    fn drop(&mut self) {
        if self.collector.is_none() {
            return;
        }

        self.record_total("frontier_pushes_total", self.frontier_pushes);
        self.record_total("frontier_pops_total", self.frontier_pops);
        self.record_total("expanded_nodes_total", self.expanded_nodes);
    }
}

fn reconstruct_path(
    navigation: &NavigationGrid,
    goal: GridPosition,
    workspace: &PathfindingWorkspace,
    total_cost: u32,
) -> NavigationPath {
    let mut current = goal;
    let mut cells = vec![goal];

    let dimensions = navigation.dimensions();

    while let Some(previous) =
        grid_position_index(dimensions, current).and_then(|index| workspace.previous(index))
    {
        cells.push(previous);
        current = previous;
    }

    cells.reverse();

    NavigationPath::from_cells(cells, total_cost)
}

fn heuristic(from: GridPosition, to: GridPosition) -> u32 {
    let dx = from.0.x.abs_diff(to.0.x);
    let dy = from.0.y.abs_diff(to.0.y);
    let diagonal = dx.min(dy);
    let straight = dx.max(dy) - diagonal;

    diagonal * DIAGONAL_COST + straight * CARDINAL_COST
}

fn heuristic_to_any(from: GridPosition, goals: &[GridPosition]) -> u32 {
    goals
        .iter()
        .map(|goal| heuristic(from, *goal))
        .min()
        .unwrap_or_default()
}

fn goal_heuristic_cost(
    from: GridPosition,
    single_goal: Option<GridPosition>,
    goals: &[GridPosition],
) -> u32 {
    single_goal.map_or_else(
        || heuristic_to_any(from, goals),
        |goal| heuristic(from, goal),
    )
}

fn direct_path_to_goal(
    navigation: &NavigationGrid,
    start: GridPosition,
    goal: GridPosition,
) -> Option<NavigationPath> {
    let reserved_steps = usize::try_from(
        start
            .0
            .x
            .abs_diff(goal.0.x)
            .max(start.0.y.abs_diff(goal.0.y)),
    )
    .unwrap_or_default()
    .saturating_add(1);
    let mut cells = Vec::with_capacity(reserved_steps);
    let mut current = start;
    let mut total_cost = 0_u32;
    cells.push(start);

    while current != goal {
        let current_heuristic = heuristic(current, goal);
        let step_x = (goal.0.x - current.0.x).signum();
        let step_y = (goal.0.y - current.0.y).signum();

        let horizontal = (step_x != 0)
            .then(|| navigation.walkable_neighbor_step(current, step_x, 0, CARDINAL_COST))
            .flatten()
            .filter(|(neighbor, step_cost)| {
                current_heuristic == step_cost.saturating_add(heuristic(*neighbor, goal))
            });
        let vertical = (step_y != 0)
            .then(|| navigation.walkable_neighbor_step(current, 0, step_y, CARDINAL_COST))
            .flatten()
            .filter(|(neighbor, step_cost)| {
                current_heuristic == step_cost.saturating_add(heuristic(*neighbor, goal))
            });
        let diagonal = (step_x != 0 && step_y != 0)
            .then(|| navigation.walkable_neighbor_step(current, step_x, step_y, DIAGONAL_COST))
            .flatten()
            .filter(|(neighbor, step_cost)| {
                current_heuristic == step_cost.saturating_add(heuristic(*neighbor, goal))
            });

        let (next, step_cost) = horizontal.or(vertical).or(diagonal)?;

        current = next;
        total_cost = total_cost.saturating_add(step_cost);
        cells.push(current);
    }

    Some(NavigationPath::from_cells(cells, total_cost))
}

fn direct_path_to_any_goal(
    navigation: &NavigationGrid,
    start: GridPosition,
    goals: &[GridPosition],
) -> Option<NavigationPath> {
    let mut best_path: Option<NavigationPath> = None;

    for goal in goals.iter().copied() {
        let Some(path) = direct_path_to_goal(navigation, start, goal) else {
            continue;
        };

        let replace_best = match &best_path {
            Some(best) => path.total_cost < best.total_cost,
            None => true,
        };
        if replace_best {
            best_path = Some(path);
        }
    }

    best_path
}

fn walkable_goal_bucket(goal_count: usize) -> &'static str {
    match goal_count {
        0 => "walkable_goal_bucket_0",
        1 => "walkable_goal_bucket_1",
        2..=4 => "walkable_goal_bucket_2_to_4",
        5..=8 => "walkable_goal_bucket_5_to_8",
        9..=16 => "walkable_goal_bucket_9_to_16",
        _ => "walkable_goal_bucket_17_plus",
    }
}

fn saturating_usize_to_u64(value: usize) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

fn total_grid_cells(dimensions: UVec2) -> usize {
    let width = usize::try_from(dimensions.x).unwrap_or_default();
    let height = usize::try_from(dimensions.y).unwrap_or_default();
    width.saturating_mul(height)
}

fn grid_position_index(dimensions: UVec2, position: GridPosition) -> Option<usize> {
    let x = usize::try_from(position.0.x).ok()?;
    let y = usize::try_from(position.0.y).ok()?;
    let width = usize::try_from(dimensions.x).ok()?;
    let height = usize::try_from(dimensions.y).ok()?;

    if x >= width || y >= height {
        return None;
    }

    Some(y.saturating_mul(width).saturating_add(x))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::testing::performance::PerformanceCollector;
    use crate::gameplay::world::TerrainRegistry;

    fn metric_counter(collector: &PerformanceCollector, group: &str, counter: &str) -> u64 {
        collector
            .snapshot()
            .into_iter()
            .find(|metric_group| metric_group.name == group)
            .and_then(|metric_group| metric_group.counters.get(counter).copied())
            .unwrap_or_default()
    }

    fn metric_present(collector: &PerformanceCollector, group: &str, counter: &str) -> bool {
        collector
            .snapshot()
            .into_iter()
            .find(|metric_group| metric_group.name == group)
            .is_some_and(|metric_group| metric_group.counters.contains_key(counter))
    }

    #[test]
    fn a_star_prefers_diagonals_when_space_is_open() {
        let grid = NavigationGrid::new(UVec2::new(5, 5), 1);
        let path = grid
            .find_path(GridPosition::new(0, 0), GridPosition::new(2, 2))
            .unwrap();

        assert_eq!(
            path.cells(),
            &[
                GridPosition::new(0, 0),
                GridPosition::new(1, 1),
                GridPosition::new(2, 2),
            ]
        );
        assert_eq!(path.total_cost, 28);
        assert_eq!(
            path.world_waypoints(1),
            vec![
                Vec2::new(0.5, 0.5),
                Vec2::new(1.5, 1.5),
                Vec2::new(2.5, 2.5)
            ]
        );
    }

    #[test]
    fn a_star_disallows_corner_cutting_through_blocked_geometry() {
        let terrain_registry = TerrainRegistry::shared();
        let mut grid = NavigationGrid::new(UVec2::new(3, 3), 1);
        grid.set_terrain_rect(
            GridRect::new(1, 0, 1, 1),
            terrain_registry.boundary(),
            terrain_registry,
        );
        grid.set_terrain_rect(
            GridRect::new(0, 1, 1, 1),
            terrain_registry.boundary(),
            terrain_registry,
        );

        assert_eq!(
            grid.find_path(GridPosition::new(0, 0), GridPosition::new(1, 1)),
            None
        );
    }

    #[test]
    fn a_star_records_success_metrics_when_perf_collection_is_bound() {
        let grid = NavigationGrid::new(UVec2::new(5, 5), 1);
        let collector = PerformanceCollector::default();

        let path = grid.find_path_to_any_with_collector(
            GridPosition::new(0, 0),
            &[GridPosition::new(2, 2)],
            Some(&collector),
        );

        assert!(path.is_some());
        assert_eq!(
            metric_counter(&collector, PATHFINDING_METRIC_GROUP, "calls"),
            1
        );
        assert_eq!(
            metric_counter(&collector, PATHFINDING_METRIC_GROUP, "successful_paths"),
            1
        );
        assert_eq!(
            metric_counter(
                &collector,
                PATHFINDING_METRIC_GROUP,
                "path_length_cells_total"
            ),
            3
        );
        assert_eq!(
            metric_counter(
                &collector,
                PATHFINDING_METRIC_GROUP,
                "walkable_goal_bucket_1"
            ),
            1
        );
        assert!(metric_present(
            &collector,
            PATHFINDING_METRIC_GROUP,
            "invalid_start_calls"
        ));
        assert_eq!(
            metric_counter(&collector, PATHFINDING_METRIC_GROUP, "invalid_start_calls"),
            0
        );
        assert!(
            collector
                .snapshot()
                .into_iter()
                .find(|metric_group| metric_group.name == PATHFINDING_METRIC_GROUP)
                .and_then(|metric_group| metric_group.timings.get(PATHFINDING_TIMING).cloned())
                .is_some()
        );
    }

    #[test]
    fn a_star_records_no_path_outcomes_when_search_exhausts_the_frontier() {
        let terrain_registry = TerrainRegistry::shared();
        let mut grid = NavigationGrid::new(UVec2::new(5, 5), 1);
        grid.set_terrain_rect(
            GridRect::new(2, 0, 1, 5),
            terrain_registry.boundary(),
            terrain_registry,
        );
        let collector = PerformanceCollector::default();

        let path = grid.find_path_to_any_with_collector(
            GridPosition::new(0, 2),
            &[GridPosition::new(4, 2)],
            Some(&collector),
        );

        assert_eq!(path, None);
        assert_eq!(
            metric_counter(&collector, PATHFINDING_METRIC_GROUP, "no_path_results"),
            1
        );
        assert!(metric_counter(&collector, PATHFINDING_METRIC_GROUP, "frontier_pops_total") > 0);
        assert!(metric_counter(&collector, PATHFINDING_METRIC_GROUP, "expanded_nodes_total") > 0);
    }

    #[test]
    fn a_star_omits_zero_valued_metric_totals_for_early_returns() {
        let grid = NavigationGrid::new(UVec2::new(5, 5), 1);
        let collector = PerformanceCollector::default();

        let path =
            grid.find_path_to_any_with_collector(GridPosition::new(0, 0), &[], Some(&collector));

        assert_eq!(path, None);
        assert_eq!(
            metric_counter(&collector, PATHFINDING_METRIC_GROUP, "empty_goal_calls"),
            1
        );
        assert!(!metric_present(
            &collector,
            PATHFINDING_METRIC_GROUP,
            "requested_goals_total"
        ));
        assert!(!metric_present(
            &collector,
            PATHFINDING_METRIC_GROUP,
            "frontier_pushes_total"
        ));
        assert!(!metric_present(
            &collector,
            PATHFINDING_METRIC_GROUP,
            "frontier_pops_total"
        ));
        assert!(!metric_present(
            &collector,
            PATHFINDING_METRIC_GROUP,
            "expanded_nodes_total"
        ));
    }

    #[test]
    fn runtime_context_reuses_flat_buffers_across_searches() {
        let grid = NavigationGrid::new(UVec2::new(8, 8), 1);
        let mut runtime_context = PathfindingRuntimeContext::default();

        let first_path = grid.find_path_to_any_with_runtime_context(
            GridPosition::new(0, 0),
            &[GridPosition::new(7, 7)],
            None,
            Some(&mut runtime_context),
        );

        assert!(first_path.is_some());
        let came_from_ptr = runtime_context.workspace.came_from.as_ptr();
        let g_score_ptr = runtime_context.workspace.g_score.as_ptr();

        let second_path = grid.find_path_to_any_with_runtime_context(
            GridPosition::new(0, 7),
            &[GridPosition::new(7, 0)],
            None,
            Some(&mut runtime_context),
        );

        assert!(second_path.is_some());
        assert_eq!(came_from_ptr, runtime_context.workspace.came_from.as_ptr());
        assert_eq!(g_score_ptr, runtime_context.workspace.g_score.as_ptr());
    }

    #[test]
    fn direct_path_shortcut_avoids_frontier_work_for_unobstructed_paths() {
        let grid = NavigationGrid::new(UVec2::new(6, 4), 1);
        let collector = PerformanceCollector::default();

        let path = grid
            .find_path_to_any_with_collector(
                GridPosition::new(0, 0),
                &[GridPosition::new(4, 2)],
                Some(&collector),
            )
            .unwrap();

        assert_eq!(
            path.cells(),
            &[
                GridPosition::new(0, 0),
                GridPosition::new(1, 0),
                GridPosition::new(2, 0),
                GridPosition::new(3, 1),
                GridPosition::new(4, 2),
            ]
        );
        assert_eq!(
            metric_counter(
                &collector,
                PATHFINDING_METRIC_GROUP,
                "direct_path_shortcuts"
            ),
            1
        );
        assert_eq!(
            metric_counter(
                &collector,
                PATHFINDING_METRIC_GROUP,
                "frontier_pushes_total"
            ),
            0
        );
        assert_eq!(
            metric_counter(&collector, PATHFINDING_METRIC_GROUP, "frontier_pops_total"),
            0
        );
        assert_eq!(
            metric_counter(&collector, PATHFINDING_METRIC_GROUP, "expanded_nodes_total"),
            0
        );
    }

    #[test]
    fn blocked_direct_paths_fall_back_to_a_star_without_losing_routes() {
        let terrain_registry = TerrainRegistry::shared();
        let mut grid = NavigationGrid::new(UVec2::new(5, 4), 1);
        grid.set_terrain_rect(
            GridRect::new(2, 1, 1, 1),
            terrain_registry.boundary(),
            terrain_registry,
        );
        let collector = PerformanceCollector::default();

        let path = grid
            .find_path_to_any_with_collector(
                GridPosition::new(0, 0),
                &[GridPosition::new(4, 2)],
                Some(&collector),
            )
            .unwrap();

        assert_eq!(path.destination(), Some(GridPosition::new(4, 2)));
        assert_eq!(
            metric_counter(
                &collector,
                PATHFINDING_METRIC_GROUP,
                "direct_path_shortcuts"
            ),
            0
        );
        assert!(metric_counter(&collector, PATHFINDING_METRIC_GROUP, "expanded_nodes_total") > 0);
    }

    #[test]
    fn multi_goal_direct_path_shortcut_picks_the_lowest_cost_goal_without_frontier_work() {
        let grid = NavigationGrid::new(UVec2::new(6, 3), 1);
        let collector = PerformanceCollector::default();

        let path = grid
            .find_path_to_any_with_collector(
                GridPosition::new(0, 1),
                &[GridPosition::new(4, 0), GridPosition::new(3, 1)],
                Some(&collector),
            )
            .unwrap();

        assert_eq!(path.destination(), Some(GridPosition::new(3, 1)));
        assert_eq!(
            metric_counter(
                &collector,
                PATHFINDING_METRIC_GROUP,
                "direct_path_shortcuts"
            ),
            1
        );
        assert_eq!(
            metric_counter(
                &collector,
                PATHFINDING_METRIC_GROUP,
                "frontier_pushes_total"
            ),
            0
        );
        assert_eq!(
            metric_counter(&collector, PATHFINDING_METRIC_GROUP, "frontier_pops_total"),
            0
        );
        assert_eq!(
            metric_counter(&collector, PATHFINDING_METRIC_GROUP, "expanded_nodes_total"),
            0
        );
    }
}
