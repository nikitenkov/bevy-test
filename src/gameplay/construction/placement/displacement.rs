use crate::prelude::*;

/// For each agent standing on a footprint cell, assign the nearest available interaction-fringe
/// cell as a displacement target. Agents not on the footprint are excluded from the result.
///
/// Callers may pass either all agent cells or an already filtered occupant list. Footprint
/// membership is re-checked here so the cell-based displacement rules stay authoritative.
///
/// When multiple agents compete for the same fringe cell, each agent gets the nearest unclaimed
/// cell. If all fringe cells are claimed, the closest fringe cell is reused (stacking beats
/// trapping). Tie-breaking is deterministic for both agent order and equally near fringe cells.
pub fn compute_displacement_targets(
    footprint_cells: &[GridPosition],
    interaction_cells: &[GridPosition],
    agent_positions: &[(Entity, GridPosition)],
) -> Vec<(Entity, GridPosition)> {
    if interaction_cells.is_empty() {
        return Vec::new();
    }

    let footprint: HashSet<GridPosition> = footprint_cells.iter().copied().collect();
    let mut affected: Vec<(Entity, GridPosition)> = agent_positions
        .iter()
        .filter(|(_, pos)| footprint.contains(pos))
        .copied()
        .collect();

    if affected.is_empty() {
        return Vec::new();
    }

    affected.sort_by_key(|(entity, cell)| displacement_agent_sort_key(*cell, *entity));

    let mut available: Vec<GridPosition> = interaction_cells.to_vec();
    let mut result = Vec::with_capacity(affected.len());

    for (entity, agent_cell) in &affected {
        let target = if available.is_empty() {
            // All fringe cells claimed — fall back to the nearest interaction cell overall.
            nearest_cell(interaction_cells, *agent_cell).1
        } else {
            let (i, cell) = nearest_cell(&available, *agent_cell);
            available.swap_remove(i);
            cell
        };

        result.push((*entity, target));
    }

    result
}

fn nearest_cell(candidates: &[GridPosition], from: GridPosition) -> (usize, GridPosition) {
    candidates
        .iter()
        .enumerate()
        .min_by_key(|(_, cell)| displacement_cell_sort_key(from, **cell))
        .map(|(i, cell)| (i, *cell))
        .expect("candidates must not be empty")
}

fn displacement_agent_sort_key(cell: GridPosition, entity: Entity) -> (i32, i32, u64) {
    let coords = cell.coords();
    (coords.y, coords.x, entity.to_bits())
}

fn displacement_cell_sort_key(from: GridPosition, cell: GridPosition) -> (u32, i32, i32) {
    let coords = cell.coords();
    (cell.manhattan_distance(from), coords.y, coords.x)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(index: u32) -> Entity {
        Entity::from_raw_u32(index).unwrap()
    }

    fn gp(x: i32, y: i32) -> GridPosition {
        GridPosition::new(x, y)
    }

    #[test]
    fn no_agents_yields_empty_result() {
        let result = compute_displacement_targets(&[gp(1, 1)], &[gp(0, 1), gp(2, 1)], &[]);
        assert!(result.is_empty());
    }

    #[test]
    fn agents_outside_footprint_are_excluded() {
        let result =
            compute_displacement_targets(&[gp(1, 1)], &[gp(0, 1), gp(2, 1)], &[(e(1), gp(5, 5))]);
        assert!(result.is_empty());
    }

    #[test]
    fn single_agent_on_footprint_gets_nearest_fringe_cell() {
        let result = compute_displacement_targets(
            &[gp(2, 2), gp(3, 2)],
            &[gp(1, 2), gp(4, 2)],
            &[(e(1), gp(2, 2))],
        );
        assert_eq!(result, vec![(e(1), gp(1, 2))]);
    }

    #[test]
    fn multiple_agents_get_distinct_fringe_cells() {
        let footprint = &[gp(2, 2), gp(3, 2)];
        let fringe = &[gp(1, 2), gp(4, 2)];
        let agents = &[(e(1), gp(2, 2)), (e(2), gp(3, 2))];

        let result = compute_displacement_targets(footprint, fringe, agents);
        assert_eq!(result.len(), 2);
        assert_eq!(result[0], (e(1), gp(1, 2)));
        assert_eq!(result[1], (e(2), gp(4, 2)));
    }

    #[test]
    fn more_agents_than_fringe_cells_reuses_nearest() {
        let footprint = &[gp(2, 2), gp(3, 2), gp(4, 2)];
        let fringe = &[gp(1, 2)];
        let agents = &[(e(1), gp(2, 2)), (e(2), gp(3, 2))];

        let result = compute_displacement_targets(footprint, fringe, agents);
        assert_eq!(result.len(), 2);
        // Both agents get the only available fringe cell.
        assert_eq!(result[0], (e(1), gp(1, 2)));
        assert_eq!(result[1], (e(2), gp(1, 2)));
    }

    #[test]
    fn agent_iteration_order_does_not_change_assignments() {
        let footprint = &[gp(2, 2), gp(3, 2)];
        let fringe = &[gp(1, 2), gp(4, 2)];
        let forward = &[(e(2), gp(3, 2)), (e(1), gp(2, 2))];
        let reversed = &[(e(1), gp(2, 2)), (e(2), gp(3, 2))];

        assert_eq!(
            compute_displacement_targets(footprint, fringe, forward),
            compute_displacement_targets(footprint, fringe, reversed)
        );
    }

    #[test]
    fn equally_near_fringe_cells_use_deterministic_grid_tie_breaking() {
        let result = compute_displacement_targets(
            &[gp(2, 2)],
            &[gp(2, 3), gp(3, 2), gp(1, 2), gp(2, 1)],
            &[(e(1), gp(2, 2))],
        );

        assert_eq!(result, vec![(e(1), gp(2, 1))]);
    }

    #[test]
    fn mixed_agents_on_and_off_footprint() {
        let footprint = &[gp(2, 2)];
        let fringe = &[gp(1, 2), gp(3, 2)];
        let agents = &[(e(1), gp(2, 2)), (e(2), gp(5, 5)), (e(3), gp(2, 2))];

        let result = compute_displacement_targets(footprint, fringe, agents);
        assert_eq!(result.len(), 2);
        // e(1) and e(3) are on the footprint; e(2) is not.
        assert!(result.iter().all(|(ent, _)| *ent != e(2)));
    }
}
