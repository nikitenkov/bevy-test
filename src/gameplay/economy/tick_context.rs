use std::time::Duration;

use crate::gameplay::world::{GameTime, GameTimeConfig, GameTimeDuration, Season};
use crate::prelude::*;

#[derive(SystemParam)]
pub struct EconomyTickContext<'w> {
    time: Res<'w, Time<Fixed>>,
    game_time: Res<'w, GameTime>,
    game_time_config: Res<'w, GameTimeConfig>,
}

impl EconomyTickContext<'_> {
    pub fn fixed_delta(&self) -> Duration {
        self.time.delta()
    }

    pub fn game_time_delta(&self) -> GameTimeDuration {
        GameTimeDuration::from_real_duration(self.fixed_delta(), &self.game_time_config)
    }

    pub fn game_time_config(&self) -> &GameTimeConfig {
        &self.game_time_config
    }

    pub fn current_season(&self) -> Season {
        self.game_time.season()
    }

    pub fn current_time(&self) -> GameTime {
        *self.game_time
    }
}
