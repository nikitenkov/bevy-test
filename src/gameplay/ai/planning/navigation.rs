use super::*;

pub fn select_fauna_anchor_area(
    navigation: &NavigationGrid,
    habitat: GridRect,
    current: Option<GridPosition>,
    start_index: u8,
    anchor_count: u8,
) -> Option<(GridRect, u8, u8)> {
    select_fauna_anchor_area_for_navigation(navigation, habitat, current, start_index, anchor_count)
}

pub fn select_fauna_flee_area(
    navigation: &NavigationGrid,
    habitat: GridRect,
    current: Option<GridPosition>,
    danger_source: GridPosition,
) -> Option<GridRect> {
    select_fauna_flee_area_for_navigation(navigation, habitat, current, danger_source)
}

fn select_fauna_anchor_area_for_navigation(
    navigation: &NavigationGrid,
    habitat: GridRect,
    current: Option<GridPosition>,
    start_index: u8,
    anchor_count: u8,
) -> Option<(GridRect, u8, u8)> {
    let candidates = preferred_fauna_anchor_cells(habitat, anchor_count);
    let start = usize::from(start_index) % candidates.len();

    for require_movement in [true, false] {
        for offset in 0..candidates.len() {
            let index = (start + offset) % candidates.len();
            let cell = candidates[index];
            let area = GridRect::new(cell.0.x, cell.0.y, 1, 1);
            let interaction = navigation.interaction_fringe(area);

            if interaction.is_empty() {
                continue;
            }
            if require_movement
                && current
                    .is_some_and(|current| area.contains(current) || interaction.contains(current))
            {
                continue;
            }

            let next_index = u8::try_from((index + 1) % candidates.len()).unwrap_or_default();
            return Some((area, next_index, anchor_count));
        }
    }

    None
}

fn select_fauna_flee_area_for_navigation(
    navigation: &NavigationGrid,
    habitat: GridRect,
    current: Option<GridPosition>,
    danger_source: GridPosition,
) -> Option<GridRect> {
    let current_distance = current.map(|current| current.manhattan_distance(danger_source));
    let mut candidates: Vec<_> = preferred_fauna_anchor_cells(habitat, 5)
        .into_iter()
        .filter_map(|cell| {
            let area = GridRect::new(cell.0.x, cell.0.y, 1, 1);
            let interaction = navigation.interaction_fringe(area);
            let safety = interaction
                .iter()
                .map(|interaction| interaction.manhattan_distance(danger_source))
                .min()?;
            Some((area, interaction, safety))
        })
        .collect();
    candidates.sort_by(|left, right| {
        right
            .2
            .cmp(&left.2)
            .then_with(|| left.0.min.y.cmp(&right.0.min.y))
            .then_with(|| left.0.min.x.cmp(&right.0.min.x))
    });

    for (require_safer, require_movement) in [(true, true), (false, true), (false, false)] {
        for (area, interaction, safety) in &candidates {
            if require_movement
                && current
                    .is_some_and(|current| area.contains(current) || interaction.contains(current))
            {
                continue;
            }
            if require_safer
                && current_distance.is_some_and(|current_distance| *safety <= current_distance)
            {
                continue;
            }
            return Some(*area);
        }
    }

    None
}

fn preferred_fauna_anchor_cells(habitat: GridRect, anchor_count: u8) -> Vec<GridPosition> {
    let max = habitat.max_exclusive() - IVec2::ONE;
    let inset_min = IVec2::new(
        if habitat.size.x > 2 {
            habitat.min.x + 1
        } else {
            habitat.min.x
        },
        if habitat.size.y > 2 {
            habitat.min.y + 1
        } else {
            habitat.min.y
        },
    );
    let inset_max = IVec2::new(
        if habitat.size.x > 2 { max.x - 1 } else { max.x },
        if habitat.size.y > 2 { max.y - 1 } else { max.y },
    );
    let center = GridPosition::new(
        habitat.min.x + i32::try_from(habitat.size.x / 2).unwrap_or_default(),
        habitat.min.y + i32::try_from(habitat.size.y / 2).unwrap_or_default(),
    );

    let mut cells = Vec::with_capacity(usize::from(anchor_count));
    cells.push(center);
    if cells.len() < usize::from(anchor_count) {
        cells.push(GridPosition(inset_min));
    }
    if cells.len() < usize::from(anchor_count) {
        cells.push(GridPosition(inset_max));
    }
    if cells.len() < usize::from(anchor_count) {
        cells.push(GridPosition::new(inset_max.x, inset_min.y));
    }
    if cells.len() < usize::from(anchor_count) {
        cells.push(GridPosition::new(inset_min.x, inset_max.y));
    }
    if cells.len() < usize::from(anchor_count) {
        let mid_x = (inset_min.x + inset_max.x) / 2;
        let _mid_y = (inset_min.y + inset_max.y) / 2;
        cells.push(GridPosition::new(mid_x, inset_min.y));
    }
    if cells.len() < usize::from(anchor_count) {
        let mid_x = (inset_min.x + inset_max.x) / 2;
        let mid_y = (inset_min.y + inset_max.y) / 2;
        cells.push(GridPosition::new(mid_x, mid_y));
    }
    if cells.len() < usize::from(anchor_count) {
        let _mid_x = (inset_min.x + inset_max.x) / 2;
        let mid_y = (inset_min.y + inset_max.y) / 2;
        cells.push(GridPosition::new(inset_min.x, mid_y));
    }
    cells
}

pub fn calculate_fauna_roam_anchor_count(habitat: GridRect) -> u8 {
    let area = habitat.size.x * habitat.size.y;
    if area < 25 {
        3
    } else if area <= 100 {
        5
    } else {
        8
    }
}

pub fn nearest_fauna_danger_source(
    current: GridPosition,
    armed_hunters: impl Iterator<Item = GridPosition>,
    hunter_radius: u32,
    fresh_carcasses: impl Iterator<Item = GridPosition>,
    carcass_radius: u32,
) -> Option<GridPosition> {
    armed_hunters
        .filter(|hunter| current.manhattan_distance(*hunter) <= hunter_radius)
        .chain(
            fresh_carcasses
                .filter(|carcass| current.manhattan_distance(*carcass) <= carcass_radius),
        )
        .min_by_key(|source| current.manhattan_distance(*source))
}

pub fn living_agent_grid_cell(spatial: &SpatialQueries, agent: Entity) -> Option<GridPosition> {
    spatial.living_agent_grid_cell(agent)
}

pub fn select_citizen_frontier_area(
    spatial: &SpatialQueries,
    citizen: Entity,
    policy: crate::gameplay::world::WorldExplorationPolicy,
) -> Option<GridRect> {
    let navigation = spatial.navigation_grid()?;
    let exploration = spatial.exploration_read()?;
    let current = living_agent_grid_cell(spatial, citizen);
    exploration.select_frontier_target_area(navigation, current, policy.frontier)
}

pub fn world_cell_from_components(
    navigation: &NavigationGrid,
    physical: Option<PhysicalPosition>,
    grid: Option<GridPosition>,
) -> Option<GridPosition> {
    physical
        .and_then(|physical| navigation.world_to_cell(physical.0))
        .or(grid)
}
