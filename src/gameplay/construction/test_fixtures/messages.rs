use crate::prelude::*;
use bevy::ecs::message::{Message, Messages};

pub fn drain_messages<T: Message>(app: &mut App) -> Vec<T> {
    app.world_mut()
        .resource_mut::<Messages<T>>()
        .drain()
        .collect()
}
