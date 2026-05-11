use super::components::{GridPosition, GridRect, MapDimensions};
use super::util::{grid_index, paint_rect_cells};
use crate::gameplay::world::terrain::{TerrainKind, TerrainRegistry};
use crate::prelude::*;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum TerrainSurfaceKind {
    #[default]
    Ground,
    StarterClearing,
    Feature(TerrainKind),
}

#[derive(Debug, Clone, PartialEq, Eq, Resource)]
pub struct TerrainSurfaceDescriptor {
    dimensions: UVec2,
    starter_clearing: Option<GridRect>,
    terrain_features: Vec<(TerrainKind, GridRect)>,
    cells: Vec<TerrainSurfaceKind>,
}

impl TerrainSurfaceDescriptor {
    pub fn from_authored_regions(
        dimensions: MapDimensions,
        starter_clearing: Option<GridRect>,
        terrain_features: &[(TerrainKind, GridRect)],
        terrain_registry: &TerrainRegistry,
    ) -> Self {
        let width = usize::try_from(dimensions.cells.x).unwrap_or_default();
        let height = usize::try_from(dimensions.cells.y).unwrap_or_default();
        let mut descriptor = Self {
            dimensions: dimensions.cells,
            starter_clearing,
            terrain_features: terrain_features.to_vec(),
            cells: vec![TerrainSurfaceKind::Ground; width.saturating_mul(height)],
        };

        if let Some(starter_clearing) = descriptor.starter_clearing {
            descriptor.paint_rect(starter_clearing, TerrainSurfaceKind::StarterClearing);
        }

        for (feature, rect) in descriptor.terrain_features.clone() {
            if terrain_registry.paints_feature(feature) {
                descriptor.paint_rect(rect, TerrainSurfaceKind::Feature(feature));
            }
        }

        descriptor
    }

    pub const fn dimensions(&self) -> UVec2 {
        self.dimensions
    }

    pub const fn starter_clearing(&self) -> Option<GridRect> {
        self.starter_clearing
    }

    pub fn terrain_features(&self) -> &[(TerrainKind, GridRect)] {
        &self.terrain_features
    }

    pub fn kind_at(&self, position: GridPosition) -> Option<TerrainSurfaceKind> {
        let index = self.index(position.coords())?;
        self.cells.get(index).copied()
    }

    pub fn iter_cells(&self) -> impl Iterator<Item = (GridPosition, TerrainSurfaceKind)> + '_ {
        let width = self.dimensions.x;
        self.cells.iter().enumerate().map(move |(index, kind)| {
            let x = u32::try_from(index % usize::try_from(width).unwrap_or(1)).unwrap_or_default();
            let y = u32::try_from(index / usize::try_from(width).unwrap_or(1)).unwrap_or_default();
            (
                GridPosition::new(
                    i32::try_from(x).unwrap_or_default(),
                    i32::try_from(y).unwrap_or_default(),
                ),
                *kind,
            )
        })
    }

    fn paint_rect(&mut self, rect: GridRect, surface_kind: TerrainSurfaceKind) {
        paint_rect_cells(&mut self.cells, self.dimensions, rect, surface_kind);
    }

    fn index(&self, coords: IVec2) -> Option<usize> {
        grid_index(self.dimensions, coords)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terrain_surface_descriptor_applies_starter_clearing_before_authored_terrain() {
        let terrain_registry = TerrainRegistry::shared();
        let descriptor = TerrainSurfaceDescriptor::from_authored_regions(
            MapDimensions::new(8, 6, 1),
            Some(GridRect::new(1, 1, 4, 3)),
            &[
                (terrain_registry.water(), GridRect::new(0, 0, 2, 2)),
                (terrain_registry.boundary(), GridRect::new(0, 5, 8, 1)),
                (terrain_registry.dense_forest(), GridRect::new(3, 2, 2, 2)),
            ],
            terrain_registry,
        );

        assert_eq!(descriptor.dimensions(), UVec2::new(8, 6));
        assert_eq!(
            descriptor.kind_at(GridPosition::new(0, 0)),
            Some(TerrainSurfaceKind::Feature(terrain_registry.water()))
        );
        assert_eq!(
            descriptor.kind_at(GridPosition::new(2, 2)),
            Some(TerrainSurfaceKind::StarterClearing)
        );
        assert_eq!(
            descriptor.kind_at(GridPosition::new(3, 2)),
            Some(TerrainSurfaceKind::Feature(terrain_registry.dense_forest()))
        );
        assert_eq!(
            descriptor.kind_at(GridPosition::new(7, 5)),
            Some(TerrainSurfaceKind::Ground)
        );
    }

    #[test]
    fn terrain_surface_descriptor_ignores_out_of_bounds_cells_when_painting() {
        let terrain_registry = TerrainRegistry::shared();
        let descriptor = TerrainSurfaceDescriptor::from_authored_regions(
            MapDimensions::new(3, 2, 1),
            Some(GridRect::new(-1, -1, 3, 3)),
            &[(terrain_registry.stone_outcrop(), GridRect::new(2, 1, 3, 3))],
            terrain_registry,
        );

        assert_eq!(descriptor.iter_cells().count(), 6);
        assert_eq!(
            descriptor.kind_at(GridPosition::new(0, 0)),
            Some(TerrainSurfaceKind::StarterClearing)
        );
        assert_eq!(
            descriptor.kind_at(GridPosition::new(2, 1)),
            Some(TerrainSurfaceKind::Feature(
                terrain_registry.stone_outcrop()
            ))
        );
        assert_eq!(descriptor.kind_at(GridPosition::new(5, 5)), None);
    }
}
