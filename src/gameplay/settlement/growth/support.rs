use std::ops::DerefMut;

use bevy::time::Fixed;

use crate::gameplay::world::{GameTimeConfig, GameTimeDuration, GameTimer};
use crate::prelude::*;

pub fn fixed_game_delta_for(fixed_time: &Time<Fixed>, config: &GameTimeConfig) -> GameTimeDuration {
    GameTimeDuration::from_real_duration(fixed_time.delta(), config)
}

pub fn advance_timer_value<T>(timer: T, delta: GameTimeDuration) -> T
where
    T: Copy + DerefMut<Target = GameTimer>,
{
    let mut next_timer = timer;
    if !next_timer.is_complete() {
        next_timer.advance(delta);
    }
    next_timer
}
