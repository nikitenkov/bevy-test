use super::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldWorkSessionOrderCandidate {
    pub job: Entity,
    pub target_cell: FieldWorkCell,
    pub reachable: bool,
}

pub fn order_field_work_session_candidates(
    candidates: impl IntoIterator<Item = FieldWorkSessionOrderCandidate>,
    worker_position: Option<GridPosition>,
    current_field_cell: Option<FieldWorkCell>,
    work_session_cap_policy: WorkSessionCapPolicy,
) -> Vec<FieldWorkSessionOrderCandidate> {
    let mut remaining = candidates
        .into_iter()
        .filter(|candidate| candidate.reachable)
        .collect::<Vec<_>>();
    let mut ordered = Vec::new();
    let mut route_steps = 0u32;
    let mut current = current_field_cell.map(FieldWorkCell::grid_position);

    while ordered.len() < work_session_cap_policy.max_jobs as usize && !remaining.is_empty() {
        let Some(next_index) = remaining
            .iter()
            .enumerate()
            .filter(|(_, candidate)| {
                let route_addition = route_steps_from(
                    current.or(worker_position),
                    candidate.target_cell.grid_position(),
                );
                route_steps.saturating_add(route_addition)
                    <= work_session_cap_policy.max_route_steps
            })
            .min_by_key(|(_, candidate)| {
                order_key(
                    current.or(worker_position),
                    worker_position,
                    candidate.target_cell.grid_position(),
                    candidate.job,
                )
            })
            .map(|(index, _)| index)
        else {
            break;
        };

        let candidate = remaining.remove(next_index);
        route_steps = route_steps.saturating_add(route_steps_from(
            current.or(worker_position),
            candidate.target_cell.grid_position(),
        ));
        current = Some(candidate.target_cell.grid_position());
        ordered.push(candidate);
    }

    ordered
}

fn route_steps_from(from: Option<GridPosition>, to: GridPosition) -> u32 {
    from.map_or(0, |from| from.manhattan_distance(to))
}

fn order_key(
    from: Option<GridPosition>,
    worker_position: Option<GridPosition>,
    candidate: GridPosition,
    job: Entity,
) -> (bool, u32, u32, i32, i32, u64) {
    let local_distance = route_steps_from(from, candidate);
    (
        local_distance != 1,
        local_distance,
        worker_position.map_or(u32::MAX, |worker| worker.manhattan_distance(candidate)),
        candidate.0.y,
        candidate.0.x,
        job.to_bits(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(index: u64, x: i32, y: i32) -> FieldWorkSessionOrderCandidate {
        FieldWorkSessionOrderCandidate {
            job: Entity::from_bits(index),
            target_cell: FieldWorkCell::new(GridPosition::new(x, y)),
            reachable: true,
        }
    }

    fn ordered_cells(
        candidates: impl IntoIterator<Item = FieldWorkSessionOrderCandidate>,
        worker_position: Option<GridPosition>,
        current_field_cell: Option<FieldWorkCell>,
        work_session_cap_policy: WorkSessionCapPolicy,
    ) -> Vec<GridPosition> {
        order_field_work_session_candidates(
            candidates,
            worker_position,
            current_field_cell,
            work_session_cap_policy,
        )
        .into_iter()
        .map(|candidate| candidate.target_cell.grid_position())
        .collect()
    }

    #[test]
    fn orders_rows_from_the_worker_position() {
        let cells = ordered_cells(
            [candidate(1, 3, 0), candidate(2, 1, 0), candidate(3, 2, 0)],
            Some(GridPosition::new(0, 0)),
            None,
            WorkSessionCapPolicy::default(),
        );

        assert_eq!(
            cells,
            vec![
                GridPosition::new(1, 0),
                GridPosition::new(2, 0),
                GridPosition::new(3, 0),
            ]
        );
    }

    #[test]
    fn prefers_adjacency_from_the_current_field_cell() {
        let cells = ordered_cells(
            [candidate(1, 1, 0), candidate(2, 6, 0), candidate(3, 7, 0)],
            Some(GridPosition::new(0, 0)),
            Some(FieldWorkCell::new(GridPosition::new(5, 0))),
            WorkSessionCapPolicy::default(),
        );

        assert_eq!(
            cells,
            vec![
                GridPosition::new(6, 0),
                GridPosition::new(7, 0),
                GridPosition::new(1, 0),
            ]
        );
    }

    #[test]
    fn stops_when_route_steps_exceed_the_cap() {
        let mut policy = WorkSessionCapPolicy::default();
        policy.max_route_steps = 3;

        let cells = ordered_cells(
            [candidate(1, 1, 0), candidate(2, 2, 0), candidate(3, 8, 0)],
            Some(GridPosition::new(0, 0)),
            None,
            policy,
        );

        assert_eq!(
            cells,
            vec![GridPosition::new(1, 0), GridPosition::new(2, 0)]
        );
    }

    #[test]
    fn keeps_tie_breaks_stable_by_grid_coordinate() {
        let cells = ordered_cells(
            [candidate(1, 0, 1), candidate(2, 1, 0)],
            Some(GridPosition::new(0, 0)),
            None,
            WorkSessionCapPolicy::default(),
        );

        assert_eq!(
            cells,
            vec![GridPosition::new(1, 0), GridPosition::new(0, 1)]
        );
    }

    #[test]
    fn skips_unreachable_candidates_and_handles_disconnected_sets() {
        let mut unreachable = candidate(2, 4, 4);
        unreachable.reachable = false;

        let cells = ordered_cells(
            [candidate(1, 1, 0), unreachable, candidate(3, 10, 0)],
            Some(GridPosition::new(0, 0)),
            None,
            WorkSessionCapPolicy::default(),
        );

        assert_eq!(
            cells,
            vec![GridPosition::new(1, 0), GridPosition::new(10, 0)]
        );
    }
}
