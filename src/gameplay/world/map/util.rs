use super::components::GridRect;
use crate::prelude::*;

pub fn grid_index(dimensions: UVec2, coords: IVec2) -> Option<usize> {
    let x = u32::try_from(coords.x).ok()?;
    let y = u32::try_from(coords.y).ok()?;

    if x >= dimensions.x || y >= dimensions.y {
        return None;
    }

    let width = usize::try_from(dimensions.x).ok()?;
    let x = usize::try_from(x).ok()?;
    let y = usize::try_from(y).ok()?;

    Some(y.saturating_mul(width).saturating_add(x))
}

pub fn paint_rect_cells<T: Copy>(cells: &mut [T], dimensions: UVec2, rect: GridRect, value: T) {
    let Some(rect) = rect.clamped_to(dimensions) else {
        return;
    };

    for cell in rect.iter_cells() {
        if let Some(index) = grid_index(dimensions, cell.coords()) {
            cells[index] = value;
        }
    }
}
