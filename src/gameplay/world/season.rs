use bevy::time::Fixed;
use serde::{Deserialize, Serialize};
use strum::{EnumCount, EnumIter, IntoStaticStr};

use crate::gameplay::world::game_time::{GameTime, GameTimeConfig};
use crate::prelude::*;

pub const WORLD_CALENDAR: WorldCalendar = WorldCalendar;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct WorldCalendar;

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    IntoStaticStr,
    EnumCount,
    EnumIter,
    Reflect,
    Serialize,
    Deserialize,
)]
#[reflect(Serialize, Deserialize)]
#[repr(u8)]
pub enum Season {
    Spring,
    Summer,
    Autumn,
    Winter,
}

impl Season {
    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Spring => Self::Summer,
            Self::Summer => Self::Autumn,
            Self::Autumn => Self::Winter,
            Self::Winter => Self::Spring,
        }
    }

    pub fn display_name(self) -> &'static str {
        self.into()
    }
}

impl WorldCalendar {
    const HOURS_PER_DAY: u8 = 24;
    const DAYS_PER_SEASON: u8 = 30;
    const YEAR_START_SEASON: Season = Season::Spring;
    // Fresh game-time resources start from the authored opening calendar, not
    // from an arbitrary Season::default() fallback.
    const DEFAULT_START_SEASON: Season = Season::Autumn;

    pub const fn hours_per_day(self) -> u8 {
        Self::HOURS_PER_DAY
    }

    pub const fn days_per_season(self) -> u8 {
        Self::DAYS_PER_SEASON
    }

    pub const fn seasons_per_year(self) -> u8 {
        Season::COUNT as u8
    }

    pub const fn days_per_year(self) -> u16 {
        self.days_per_season() as u16 * self.seasons_per_year() as u16
    }

    pub const fn hours_per_season(self) -> u32 {
        self.hours_per_day() as u32 * self.days_per_season() as u32
    }

    pub const fn hours_per_year(self) -> u32 {
        self.hours_per_season() * self.seasons_per_year() as u32
    }

    pub const fn year_start_season(self) -> Season {
        Self::YEAR_START_SEASON
    }

    pub const fn default_start_season(self) -> Season {
        Self::DEFAULT_START_SEASON
    }

    pub const fn next_season(self, current: Season) -> Season {
        current.next()
    }
}

/// A view/cache of season information derived from [`GameTime`].
///
/// This resource provides a convenient snapshot for systems that only need
/// season info without querying the full [`GameTime`] resource. All data is
/// derived from [`GameTime`] each frame.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldSeasonState {
    current: Season,
}

impl Default for WorldSeasonState {
    fn default() -> Self {
        Self {
            current: WORLD_CALENDAR.default_start_season(),
        }
    }
}

impl WorldSeasonState {
    pub const fn new(current: Season) -> Self {
        Self { current }
    }

    pub const fn current(self) -> Season {
        self.current
    }

    pub const fn next_season(self) -> Season {
        WORLD_CALENDAR.next_season(self.current)
    }

    /// Update the cached season from the current [`GameTime`] state.
    pub fn sync_from_game_time(&mut self, game_time: &GameTime) {
        self.current = game_time.season();
    }
}

/// Advances [`GameTime`] by the fixed timestep delta.
///
/// [`WorldSeasonState`] is automatically updated as a derived view each frame
/// by [`sync_season_from_game_time`], which runs after this system.
pub fn advance_world_season(
    time: Res<Time<Fixed>>,
    config: Res<GameTimeConfig>,
    mut game_time: ResMut<GameTime>,
) {
    game_time.advance(time.delta(), &config);
}

/// Syncs [`WorldSeasonState`] from [`GameTime`] each frame.
///
/// This system runs after [`advance_world_season`] to ensure the season view
/// is always consistent with the current game time.
pub fn sync_season_from_game_time(
    game_time: Res<GameTime>,
    mut season_state: ResMut<WorldSeasonState>,
) {
    if game_time.is_changed() {
        season_state.sync_from_game_time(&game_time);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn test_config() -> GameTimeConfig {
        GameTimeConfig {
            seconds_per_game_hour: 1.0, // 1 real second = 1 game hour for easy testing
        }
    }

    #[test]
    fn seasons_iterate_in_the_expected_order() {
        assert_eq!(Season::Spring.next(), Season::Summer);
        assert_eq!(Season::Summer.next(), Season::Autumn);
        assert_eq!(Season::Autumn.next(), Season::Winter);
        assert_eq!(Season::Winter.next(), Season::Spring);
    }

    #[test]
    fn world_calendar_exposes_fixed_structure() {
        assert_eq!(WORLD_CALENDAR.hours_per_day(), 24);
        assert_eq!(WORLD_CALENDAR.days_per_season(), 30);
        assert_eq!(WORLD_CALENDAR.seasons_per_year(), 4);
        assert_eq!(WORLD_CALENDAR.days_per_year(), 120);
        assert_eq!(WORLD_CALENDAR.hours_per_season(), 720);
        assert_eq!(WORLD_CALENDAR.hours_per_year(), 2880);
        assert_eq!(WORLD_CALENDAR.year_start_season(), Season::Spring);
        assert_eq!(WORLD_CALENDAR.default_start_season(), Season::Autumn);
    }

    #[test]
    fn world_season_state_syncs_from_game_time() {
        let mut state = WorldSeasonState::new(Season::Autumn);

        // Start of Autumn
        let game_time = GameTime::default();
        state.sync_from_game_time(&game_time);
        assert_eq!(state.current(), Season::Autumn);
        assert_eq!(state.next_season(), Season::Winter);
    }

    #[test]
    fn world_season_state_updates_when_game_time_changes() {
        let mut state = WorldSeasonState::new(Season::Autumn);
        let config = test_config();

        // Start in Autumn
        let mut game_time = GameTime::default();
        state.sync_from_game_time(&game_time);
        assert_eq!(state.current(), Season::Autumn);

        // Advance to Winter (30 days = 720 hours)
        game_time.advance(Duration::from_secs(720), &config);
        state.sync_from_game_time(&game_time);
        assert_eq!(state.current(), Season::Winter);
        assert_eq!(state.next_season(), Season::Spring);

        // Advance to Spring
        game_time.advance(Duration::from_secs(720), &config);
        state.sync_from_game_time(&game_time);
        assert_eq!(state.current(), Season::Spring);
    }

    #[test]
    fn world_season_state_follows_game_time_across_year_boundary() {
        let mut state = WorldSeasonState::new(Season::Spring);
        let config = test_config();

        // Start in Spring
        let mut game_time = GameTime::new(1, Season::Spring, 1, 0);

        // Advance through all seasons back to Spring, Year 2
        // 4 seasons * 720 hours = 2880 hours
        game_time.advance(Duration::from_secs(2880), &config);
        state.sync_from_game_time(&game_time);

        assert_eq!(state.current(), Season::Spring);
        assert_eq!(game_time.year(), 2);
    }
}
