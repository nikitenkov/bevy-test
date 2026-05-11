use crate::prelude::*;

pub use crate::gameplay::testing::perturbation::{
    GameplayPerturbationHarness as ScenarioPerturbationHarness,
    GameplayPerturbationSnapshot as ScenarioPerturbationSnapshot, PerturbationNavigationBlocker,
};
use crate::gameplay::world::{GridPosition, NavigationGrid, WorldMap};

pub fn walkable_empty_cells(world: &mut World) -> Vec<GridPosition> {
    let occupied = world
        .query::<&GridPosition>()
        .iter(world)
        .copied()
        .collect::<HashSet<_>>();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap();
    let dimensions = navigation.dimensions();
    let mut candidates = Vec::new();
    for y in 0..dimensions.y as i32 {
        for x in 0..dimensions.x as i32 {
            let position = GridPosition::new(x, y);
            if navigation.is_walkable(position) && !occupied.contains(&position) {
                candidates.push(position);
            }
        }
    }
    candidates
}

pub fn orthogonal_neighbors(anchor: GridPosition) -> [GridPosition; 4] {
    [
        GridPosition::new(anchor.0.x - 1, anchor.0.y),
        GridPosition::new(anchor.0.x + 1, anchor.0.y),
        GridPosition::new(anchor.0.x, anchor.0.y - 1),
        GridPosition::new(anchor.0.x, anchor.0.y + 1),
    ]
}

pub fn find_walkable_anchor_with_open_neighbors(world: &mut World) -> GridPosition {
    let occupied = world
        .query::<&GridPosition>()
        .iter(world)
        .copied()
        .collect::<HashSet<_>>();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap();
    let dimensions = navigation.dimensions();
    for y in 1..dimensions.y as i32 - 1 {
        for x in 1..dimensions.x as i32 - 1 {
            let anchor = GridPosition::new(x, y);
            if !navigation.is_walkable(anchor) || occupied.contains(&anchor) {
                continue;
            }
            if orthogonal_neighbors(anchor)
                .iter()
                .all(|neighbor| navigation.is_walkable(*neighbor) && !occupied.contains(neighbor))
            {
                return anchor;
            }
        }
    }
    panic!("expected at least one walkable anchor with open neighbors in the perturbation map");
}

pub fn nearby_walkable_empty_cells(world: &mut World, anchor: GridPosition) -> Vec<GridPosition> {
    let mut cells = walkable_empty_cells(world);
    cells.retain(|position| *position != anchor);
    cells.sort_unstable_by_key(|position| {
        (
            (position.0.x - anchor.0.x).abs() + (position.0.y - anchor.0.y).abs(),
            position.0.y,
            position.0.x,
        )
    });
    cells
}
