use crate::gameplay::world::{GameTime, GameTimeConfig, Season, WorldSeasonState};
use crate::prelude::*;

#[derive(Debug, Clone, Copy)]
pub(super) struct BootstrapClockContext {
    game_time_config: GameTimeConfig,
    game_time: GameTime,
}

impl BootstrapClockContext {
    pub(super) fn new(
        starting_season: Season,
        game_time_config: GameTimeConfig,
        game_time: Option<GameTime>,
    ) -> Self {
        Self {
            game_time_config,
            game_time: game_time.unwrap_or_else(|| GameTime::new(1, starting_season, 1, 0)),
        }
    }

    pub(super) fn insert_resources(self, commands: &mut Commands) {
        commands.insert_resource(self.game_time_config);
        commands.insert_resource(self.game_time);
        commands.insert_resource(WorldSeasonState::new(self.game_time.season()));
    }

    pub(super) const fn game_time(self) -> GameTime {
        self.game_time
    }

    pub(super) const fn game_time_config(self) -> GameTimeConfig {
        self.game_time_config
    }

    pub(super) const fn season(self) -> Season {
        self.game_time.season()
    }
}
