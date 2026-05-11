use strum::{EnumCount, IntoEnumIterator};

use super::components::{GridPosition, GridRect};
use super::util::{grid_index, paint_rect_cells};
use crate::gameplay::world::runtime::DynamicBlocker;
use crate::gameplay::world::terrain::{TerrainKind, TerrainRegistry};
use crate::prelude::*;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum TerrainCell {
    #[default]
    Walkable,
    Blocked(NavigationBlocker),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavigationBlocker {
    Terrain(TerrainKind),
    Building,
    ConstructionSite,
    ResourceNode,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct DynamicBlockerCell {
    counts: [u16; DynamicBlocker::COUNT],
}

impl DynamicBlockerCell {
    fn apply(&mut self, blocker: DynamicBlocker) {
        let count = &mut self.counts[blocker.index()];
        *count = count.saturating_add(1);
    }

    fn clear(&mut self, blocker: DynamicBlocker) {
        let count = &mut self.counts[blocker.index()];
        *count = count.saturating_sub(1);
    }

    fn blocker(self) -> Option<NavigationBlocker> {
        DynamicBlocker::iter()
            .find(|blocker| self.count(*blocker) > 0)
            .map(DynamicBlocker::navigation_blocker)
    }

    fn count(self, blocker: DynamicBlocker) -> u16 {
        self.counts[blocker.index()]
    }
}

#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct NavigationGrid {
    dimensions: UVec2,
    cell_size: u16,
    terrain_blockers: Vec<Option<TerrainKind>>,
    dynamic_blockers: Vec<DynamicBlockerCell>,
}

impl NavigationGrid {
    pub fn new(dimensions: UVec2, cell_size: u16) -> Self {
        let width = usize::try_from(dimensions.x).unwrap_or_default();
        let height = usize::try_from(dimensions.y).unwrap_or_default();
        let total_cells = width.saturating_mul(height);

        Self {
            dimensions,
            cell_size,
            terrain_blockers: vec![None; total_cells],
            dynamic_blockers: vec![DynamicBlockerCell::default(); total_cells],
        }
    }

    pub const fn dimensions(&self) -> UVec2 {
        self.dimensions
    }

    pub const fn cell_size(&self) -> u16 {
        self.cell_size
    }

    pub fn set_terrain_rect(
        &mut self,
        area: GridRect,
        terrain: TerrainKind,
        terrain_registry: &TerrainRegistry,
    ) {
        if terrain_registry.is_walkable(terrain) {
            return;
        }
        paint_rect_cells(
            &mut self.terrain_blockers,
            self.dimensions,
            area,
            Some(terrain),
        );
    }

    pub fn apply_dynamic_cells(&mut self, cells: &[GridPosition], blocker: DynamicBlocker) {
        for cell in cells {
            if let Some(index) = self.index(cell.coords()) {
                self.dynamic_blockers[index].apply(blocker);
            }
        }
    }

    pub fn clear_dynamic_cells(&mut self, cells: &[GridPosition], blocker: DynamicBlocker) {
        for cell in cells {
            if let Some(index) = self.index(cell.coords()) {
                self.dynamic_blockers[index].clear(blocker);
            }
        }
    }

    pub fn clear_dynamic_blockers(&mut self) {
        self.dynamic_blockers.fill(DynamicBlockerCell::default());
    }

    pub fn get(&self, position: GridPosition) -> Option<TerrainCell> {
        let index = self.index(position.coords())?;

        if let Some(blocker) = self.terrain_blockers.get(index).copied().flatten() {
            return Some(TerrainCell::Blocked(NavigationBlocker::Terrain(blocker)));
        }

        if let Some(blocker) = self
            .dynamic_blockers
            .get(index)
            .copied()
            .and_then(DynamicBlockerCell::blocker)
        {
            return Some(TerrainCell::Blocked(blocker));
        }

        Some(TerrainCell::Walkable)
    }

    pub fn is_walkable(&self, position: GridPosition) -> bool {
        matches!(self.get(position), Some(TerrainCell::Walkable))
    }

    fn index(&self, position: IVec2) -> Option<usize> {
        grid_index(self.dimensions, position)
    }
}
