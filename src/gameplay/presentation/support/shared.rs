use crate::gameplay::world::GridPosition;
use crate::prelude::*;

#[allow(clippy::cast_precision_loss)]
pub const fn u32_to_f32(value: u32) -> f32 {
    value as f32
}

pub const fn grid_to_vec2(position: GridPosition) -> Vec2 {
    Vec2::new(
        i32_to_f32(position.0.x) + 0.5,
        i32_to_f32(position.0.y) + 0.5,
    )
}

#[allow(clippy::cast_precision_loss)]
pub const fn i32_to_f32(value: i32) -> f32 {
    value as f32
}
