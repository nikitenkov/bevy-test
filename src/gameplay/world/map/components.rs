use crate::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct WorldMap;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapDimensions {
    pub cells: UVec2,
    pub cell_size: u16,
}

impl MapDimensions {
    pub const fn new(width: u32, height: u32, cell_size: u16) -> Self {
        Self {
            cells: UVec2::new(width, height),
            cell_size,
        }
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct GridPosition(pub IVec2);

impl GridPosition {
    pub const fn new(x: i32, y: i32) -> Self {
        Self(IVec2::new(x, y))
    }

    pub const fn coords(self) -> IVec2 {
        self.0
    }

    pub const fn manhattan_distance(self, other: Self) -> u32 {
        self.0.x.abs_diff(other.0.x) + self.0.y.abs_diff(other.0.y)
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridRect {
    pub min: IVec2,
    pub size: UVec2,
}

impl GridRect {
    pub const fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self {
            min: IVec2::new(x, y),
            size: UVec2::new(width, height),
        }
    }

    pub fn from_min_max_exclusive(min: IVec2, max_exclusive: IVec2) -> Self {
        let width = u32::try_from((max_exclusive.x - min.x).max(0)).unwrap_or_default();
        let height = u32::try_from((max_exclusive.y - min.y).max(0)).unwrap_or_default();
        Self::new(min.x, min.y, width, height)
    }

    pub fn max_exclusive(self) -> IVec2 {
        self.min
            + IVec2::new(
                i32::try_from(self.size.x).unwrap_or(i32::MAX),
                i32::try_from(self.size.y).unwrap_or(i32::MAX),
            )
    }

    pub fn iter_cells(self) -> impl Iterator<Item = GridPosition> {
        let max = self.max_exclusive();
        (self.min.y..max.y)
            .flat_map(move |y| (self.min.x..max.x).map(move |x| GridPosition::new(x, y)))
    }

    pub fn clamped_to(self, dimensions: UVec2) -> Option<Self> {
        let min = IVec2::new(self.min.x.max(0), self.min.y.max(0));
        let max = self.max_exclusive();
        let clamped_max = IVec2::new(
            max.x.min(i32::try_from(dimensions.x).unwrap_or_default()),
            max.y.min(i32::try_from(dimensions.y).unwrap_or_default()),
        );
        (clamped_max.x > min.x && clamped_max.y > min.y)
            .then_some(Self::from_min_max_exclusive(min, clamped_max))
    }

    pub fn contains(self, position: GridPosition) -> bool {
        let max = self.max_exclusive();

        position.0.x >= self.min.x
            && position.0.x < max.x
            && position.0.y >= self.min.y
            && position.0.y < max.y
    }

    pub fn contains_rect(self, other: Self) -> bool {
        let max = self.max_exclusive();
        let other_max = other.max_exclusive();

        other.min.x >= self.min.x
            && other_max.x <= max.x
            && other.min.y >= self.min.y
            && other_max.y <= max.y
    }

    pub fn overlaps(self, other: Self) -> bool {
        let max = self.max_exclusive();
        let other_max = other.max_exclusive();

        self.min.x < other_max.x
            && max.x > other.min.x
            && self.min.y < other_max.y
            && max.y > other.min.y
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettlementSpawnSlot(pub u8);
