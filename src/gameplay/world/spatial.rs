use super::GridPosition;
use crate::prelude::*;

/// A spatial index for entities based on their grid positions.
///
/// This resource provides efficient proximity queries by indexing entities into a
/// coarse grid (spatial hash).
#[derive(Resource, Debug)]
pub struct SpatialIndex {
    cells: HashMap<IVec2, Vec<Entity>>,
    cell_size: i32,
}

impl SpatialIndex {
    pub fn new(cell_size: i32) -> Self {
        Self {
            cells: HashMap::new(),
            cell_size,
        }
    }

    pub fn clear(&mut self) {
        self.cells.clear();
    }

    pub fn insert(&mut self, entity: Entity, position: IVec2) {
        let cell = self.to_cell(position);
        self.cells.entry(cell).or_default().push(entity);
    }

    fn to_cell(&self, position: IVec2) -> IVec2 {
        IVec2::new(
            position.x.div_euclid(self.cell_size),
            position.y.div_euclid(self.cell_size),
        )
    }

    /// Returns entities in cells that might contain entities within `radius` of `position`.
    /// Note: This is a coarse filter; caller must still check exact distances.
    pub fn query_range(&self, position: IVec2, radius: u32) -> impl Iterator<Item = Entity> + '_ {
        let radius = radius as i32;
        let min_cell = self.to_cell(position - IVec2::splat(radius));
        let max_cell = self.to_cell(position + IVec2::splat(radius));

        let mut cells_to_check = Vec::new();
        for y in min_cell.y..=max_cell.y {
            for x in min_cell.x..=max_cell.x {
                cells_to_check.push(IVec2::new(x, y));
            }
        }

        cells_to_check
            .into_iter()
            .filter_map(|cell| self.cells.get(&cell))
            .flatten()
            .copied()
    }
}

impl Default for SpatialIndex {
    fn default() -> Self {
        Self::new(5)
    }
}

/// Refreshes the `SpatialIndex` with all entities that have a `GridPosition`.
pub fn update_spatial_index(
    mut spatial: ResMut<SpatialIndex>,
    query: Query<(Entity, &GridPosition)>,
) {
    spatial.clear();
    for (entity, position) in &query {
        spatial.insert(entity, position.coords());
    }
}
