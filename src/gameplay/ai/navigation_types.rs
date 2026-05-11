use crate::gameplay::world;
use crate::prelude::*;

#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct AiMovementConfig {
    pub max_replans: u8,
    pub stuck_threshold_ticks: u8,
    pub default_locomotion_speed: f32,
    pub fauna_roam_anchor_count: u8,
}

impl Default for AiMovementConfig {
    fn default() -> Self {
        Self {
            max_replans: 3,
            stuck_threshold_ticks: 8,
            default_locomotion_speed: 2.5,
            fauna_roam_anchor_count: 5,
        }
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaunaRoamState {
    next_anchor_index: u8,
    anchor_count: u8,
}

impl Default for FaunaRoamState {
    fn default() -> Self {
        Self {
            next_anchor_index: 0,
            anchor_count: AiMovementConfig::default().fauna_roam_anchor_count,
        }
    }
}

impl FaunaRoamState {
    pub const fn with_start_index(next_anchor_index: u8, anchor_count: u8) -> Self {
        let safe_count = if anchor_count == 0 { 1 } else { anchor_count };
        Self {
            next_anchor_index: next_anchor_index % safe_count,
            anchor_count: safe_count,
        }
    }

    pub const fn next_anchor_index(self) -> u8 {
        self.next_anchor_index
    }

    pub const fn anchor_count(self) -> u8 {
        self.anchor_count
    }

    pub const fn advance_to(&mut self, next_anchor_index: u8) {
        self.next_anchor_index = next_anchor_index % self.anchor_count;
    }

    pub fn advance_to_with_count(&mut self, next_anchor_index: u8, anchor_count: u8) {
        let safe_count = if anchor_count == 0 { 1 } else { anchor_count };
        self.anchor_count = safe_count;
        self.next_anchor_index = next_anchor_index % safe_count;
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaunaDangerMemory {
    source: world::GridPosition,
    remaining_ticks: u16,
}

impl FaunaDangerMemory {
    const DEFAULT_TICKS: u16 = 8;

    pub const fn refreshed(source: world::GridPosition) -> Self {
        Self {
            source,
            remaining_ticks: Self::DEFAULT_TICKS,
        }
    }

    pub const fn source(self) -> world::GridPosition {
        self.source
    }

    pub const fn tick(self) -> Option<Self> {
        if self.remaining_ticks <= 1 {
            None
        } else {
            Some(Self {
                source: self.source,
                remaining_ticks: self.remaining_ticks - 1,
            })
        }
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct MovementIntent {
    pub destination: Option<Vec3>,
    pub desired_speed: f32,
}

impl Default for MovementIntent {
    fn default() -> Self {
        Self {
            destination: None,
            desired_speed: 0.0,
        }
    }
}

#[derive(Component, Debug, Default, Clone, Copy, PartialEq)]
pub struct PhysicalPosition(pub Vec2);

#[derive(Component, Debug, Default, Clone, Copy, PartialEq)]
pub struct PreviousPhysicalPosition(pub Vec2);

#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct NavigationLocomotion {
    pub speed: f32,
}

impl Default for NavigationLocomotion {
    fn default() -> Self {
        Self {
            speed: AiMovementConfig::default().default_locomotion_speed,
        }
    }
}

#[derive(Component, Debug, Clone, PartialEq)]
pub struct NavigationRoute {
    cells: Vec<world::GridPosition>,
    waypoints: Vec<Vec2>,
    next_waypoint: usize,
}

impl NavigationRoute {
    pub fn from_path(path: &world::NavigationPath, cell_size: u16) -> Self {
        let cells = path.cells().to_vec();
        let waypoints = path.world_waypoints(cell_size);
        let next_waypoint = usize::from(waypoints.len() > 1);

        Self {
            cells,
            waypoints,
            next_waypoint,
        }
    }

    pub const fn is_complete(&self) -> bool {
        self.next_waypoint >= self.waypoints.len()
    }

    pub fn remaining_waypoints(&self) -> &[Vec2] {
        let next = self.next_waypoint.min(self.waypoints.len());
        &self.waypoints[next..]
    }

    pub fn remaining_cells(&self) -> &[world::GridPosition] {
        let next = self.next_waypoint.min(self.cells.len());
        &self.cells[next..]
    }

    pub fn destination_cell(&self) -> Option<world::GridPosition> {
        self.cells.last().copied()
    }

    pub fn current_waypoint(&self) -> Option<Vec2> {
        self.waypoints.get(self.next_waypoint).copied()
    }

    pub const fn advance_waypoint(&mut self) {
        self.next_waypoint = self.next_waypoint.saturating_add(1);
    }
}

#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct MoveToTarget {
    destination: world::GridRect,
    enter_walkable_cells: bool,
    selected_approach: Option<world::GridPosition>,
    replan_attempts: u8,
    max_replans: u8,
    stalled_ticks: u8,
    stuck_threshold_ticks: u8,
}

impl Default for MoveToTarget {
    fn default() -> Self {
        let config = AiMovementConfig::default();
        Self {
            destination: world::GridRect::new(0, 0, 0, 0),
            enter_walkable_cells: false,
            selected_approach: None,
            replan_attempts: 0,
            max_replans: config.max_replans,
            stalled_ticks: 0,
            stuck_threshold_ticks: config.stuck_threshold_ticks,
        }
    }
}

impl MoveToTarget {
    const DEFAULT_MAX_REPLANS: u8 = 3;
    const DEFAULT_STUCK_THRESHOLD_TICKS: u8 = 8;

    pub const fn new(destination: world::GridRect) -> Self {
        Self {
            destination,
            enter_walkable_cells: false,
            selected_approach: None,
            replan_attempts: 0,
            max_replans: Self::DEFAULT_MAX_REPLANS,
            stalled_ticks: 0,
            stuck_threshold_ticks: Self::DEFAULT_STUCK_THRESHOLD_TICKS,
        }
    }

    pub const fn for_area(destination: world::GridRect) -> Self {
        let mut target = Self::new(destination);
        target.enter_walkable_cells = true;
        target
    }

    pub const fn with_limits(mut self, max_replans: u8, stuck_threshold_ticks: u8) -> Self {
        self.max_replans = max_replans;
        self.stuck_threshold_ticks = if stuck_threshold_ticks == 0 {
            1
        } else {
            stuck_threshold_ticks
        };
        self
    }

    pub const fn destination(&self) -> world::GridRect {
        self.destination
    }

    pub const fn selected_approach(&self) -> Option<world::GridPosition> {
        self.selected_approach
    }

    pub const fn enter_walkable_cells(&self) -> bool {
        self.enter_walkable_cells
    }

    pub const fn can_replan(&self) -> bool {
        self.replan_attempts < self.max_replans
    }

    pub const fn max_replans(&self) -> u8 {
        self.max_replans
    }

    pub const fn stuck_threshold_ticks(&self) -> u8 {
        self.stuck_threshold_ticks
    }

    pub const fn mark_route_plan(&mut self, approach: world::GridPosition, is_replan: bool) {
        if is_replan {
            self.replan_attempts = self.replan_attempts.saturating_add(1);
        }

        self.selected_approach = Some(approach);
        self.stalled_ticks = 0;
    }

    pub const fn note_progress(&mut self, moved: bool) -> bool {
        if moved {
            self.stalled_ticks = 0;
            return false;
        }

        self.stalled_ticks = self.stalled_ticks.saturating_add(1);
        self.stalled_ticks >= self.stuck_threshold_ticks
    }
}

#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MovementPrimitiveCompleted {
    pub agent: Entity,
    pub approach_cell: world::GridPosition,
}
