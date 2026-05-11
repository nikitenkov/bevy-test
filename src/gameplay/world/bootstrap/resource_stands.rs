use crate::gameplay::world::bootstrap::spec::TerrainFeatureResourceStandLayoutKind;
use crate::gameplay::world::{GridPosition, GridRect, TerrainKind, TerrainRegistry};

pub fn expand_resource_stand_layout(
    footprint: GridRect,
    layout: TerrainFeatureResourceStandLayoutKind,
    terrain_features: &[(TerrainKind, GridRect)],
) -> Vec<GridPosition> {
    match layout {
        TerrainFeatureResourceStandLayoutKind::ForestClusterGrid3x3 => {
            let columns = footprint.size.x.div_ceil(3).max(1);
            let rows = footprint.size.y.div_ceil(3).max(1);
            let column_spacing = footprint.size.x as f32 / columns as f32;
            let row_spacing = footprint.size.y as f32 / rows as f32;
            let max_x = footprint.max_exclusive().x - 1;
            let max_y = footprint.max_exclusive().y - 1;
            let perimeter = accessible_perimeter_positions(footprint, terrain_features);
            let mut reserved = Vec::with_capacity((columns * rows) as usize);

            for row in 0..rows {
                for column in 0..columns {
                    let base_x = column as f32 * column_spacing + footprint.min.x as f32 - 0.5;
                    let base_y = row as f32 * row_spacing + footprint.min.y as f32 - 0.5;
                    let offset_x = if row % 2 == 0 { 0.30 } else { 0.65 };
                    let offset_y = if column % 2 == 0 { 0.38 } else { 0.70 };
                    let x = (base_x + column_spacing * offset_x)
                        .clamp(footprint.min.x as f32, max_x as f32)
                        .round() as i32;
                    let y = (base_y + row_spacing * offset_y)
                        .clamp(footprint.min.y as f32, max_y as f32)
                        .round() as i32;
                    let origin = GridPosition::new(x, y);
                    let position = perimeter
                        .iter()
                        .copied()
                        .filter(|candidate| !reserved.contains(candidate))
                        .min_by_key(|candidate| {
                            (
                                origin.manhattan_distance(*candidate),
                                candidate.0.y,
                                candidate.0.x,
                            )
                        })
                        .expect("forest stand perimeter should expose enough unique edge cells");
                    reserved.push(position);
                }
            }

            reserved
        }
    }
}

pub fn recovery_candidate_positions(
    footprint: GridRect,
    layout: TerrainFeatureResourceStandLayoutKind,
    terrain_features: &[(TerrainKind, GridRect)],
) -> Vec<GridPosition> {
    match layout {
        TerrainFeatureResourceStandLayoutKind::ForestClusterGrid3x3 => footprint
            .iter_cells()
            .filter(|position| has_walkable_adjacent_cell(*position, terrain_features))
            .collect(),
    }
}

fn footprint_perimeter_positions(footprint: GridRect) -> Vec<GridPosition> {
    let max = footprint.max_exclusive();
    let max_x = max.x - 1;
    let max_y = max.y - 1;
    let mut positions = Vec::new();

    for x in footprint.min.x..=max_x {
        positions.push(GridPosition::new(x, footprint.min.y));
    }
    for y in (footprint.min.y + 1)..=max_y {
        positions.push(GridPosition::new(max_x, y));
    }
    if max_y > footprint.min.y {
        for x in (footprint.min.x..max_x).rev() {
            positions.push(GridPosition::new(x, max_y));
        }
    }
    if max_x > footprint.min.x {
        for y in ((footprint.min.y + 1)..max_y).rev() {
            positions.push(GridPosition::new(footprint.min.x, y));
        }
    }

    positions
}

fn accessible_perimeter_positions(
    footprint: GridRect,
    terrain_features: &[(TerrainKind, GridRect)],
) -> Vec<GridPosition> {
    footprint_perimeter_positions(footprint)
        .into_iter()
        .filter(|position| has_walkable_adjacent_cell(*position, terrain_features))
        .collect()
}

fn has_walkable_adjacent_cell(
    position: GridPosition,
    terrain_features: &[(TerrainKind, GridRect)],
) -> bool {
    let terrain_registry = TerrainRegistry::shared();
    [
        GridPosition::new(position.0.x - 1, position.0.y),
        GridPosition::new(position.0.x + 1, position.0.y),
        GridPosition::new(position.0.x, position.0.y - 1),
        GridPosition::new(position.0.x, position.0.y + 1),
    ]
    .into_iter()
    .any(|neighbor| {
        authored_terrain_at(neighbor, terrain_features)
            .is_none_or(|terrain| terrain_registry.is_walkable(terrain))
    })
}

fn authored_terrain_at(
    position: GridPosition,
    terrain_features: &[(TerrainKind, GridRect)],
) -> Option<TerrainKind> {
    terrain_features
        .iter()
        .filter(|(_, footprint)| footprint.contains(position))
        .map(|(kind, _)| *kind)
        .next_back()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::world::TerrainRegistry;

    #[test]
    fn forest_cluster_grid_3x3_expands_expected_positions() {
        let terrain_registry = TerrainRegistry::shared();
        let terrain_features = [(terrain_registry.dense_forest(), GridRect::new(24, 11, 9, 8))];
        assert_eq!(
            expand_resource_stand_layout(
                GridRect::new(24, 11, 9, 8),
                TerrainFeatureResourceStandLayoutKind::ForestClusterGrid3x3,
                &terrain_features,
            ),
            vec![
                GridPosition::new(24, 12),
                GridPosition::new(27, 11),
                GridPosition::new(30, 11),
                GridPosition::new(24, 14),
                GridPosition::new(28, 18),
                GridPosition::new(32, 14),
                GridPosition::new(24, 17),
                GridPosition::new(27, 18),
                GridPosition::new(30, 18),
            ]
        );
    }

    #[test]
    fn forest_cluster_grid_3x3_exposes_full_recovery_candidate_area() {
        let terrain_registry = TerrainRegistry::shared();
        let terrain_features = [(terrain_registry.dense_forest(), GridRect::new(24, 11, 9, 8))];
        let candidates = recovery_candidate_positions(
            GridRect::new(24, 11, 9, 8),
            TerrainFeatureResourceStandLayoutKind::ForestClusterGrid3x3,
            &terrain_features,
        );

        assert_eq!(candidates.len(), 72);
        assert!(candidates.contains(&GridPosition::new(24, 11)));
        assert!(candidates.contains(&GridPosition::new(28, 14)));
        assert!(candidates.contains(&GridPosition::new(32, 18)));
    }
}
