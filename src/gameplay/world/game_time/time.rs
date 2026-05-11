use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::gameplay::world::season::{Season, WORLD_CALENDAR};
use crate::prelude::*;

use super::clock::GameTimeConfig;
use super::duration::GameTimeDuration;

/// Current game date and time.
#[derive(
    Resource,
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Reflect,
    Serialize,
    Deserialize,
)]
#[reflect(Resource, Serialize, Deserialize)]
pub struct GameTime {
    year: u32,
    season: Season,
    day_of_season: u8,
    hour_of_day: u8,
    fractional_hour_microseconds: u64,
}

impl GameTime {
    pub const fn new(year: u32, season: Season, day_of_season: u8, hour_of_day: u8) -> Self {
        Self {
            year,
            season,
            day_of_season,
            hour_of_day,
            fractional_hour_microseconds: 0,
        }
    }

    pub fn with_fractional_hour(mut self, fractional: f32) -> Self {
        let fractional = if !fractional.is_finite() || fractional <= 0.0 {
            0.0
        } else {
            fractional.fract()
        };
        self.fractional_hour_microseconds =
            GameTimeDuration::from_hours_f32(fractional).as_game_microseconds();
        self
    }
}

impl Default for GameTime {
    fn default() -> Self {
        Self::new(1, WORLD_CALENDAR.default_start_season(), 1, 0)
    }
}

impl GameTime {
    pub const fn year(&self) -> u32 {
        self.year
    }

    pub const fn season(&self) -> Season {
        self.season
    }

    pub const fn day_of_season(&self) -> u8 {
        self.day_of_season
    }

    pub const fn hour_of_day(&self) -> u8 {
        self.hour_of_day
    }

    fn total_game_microseconds(&self) -> u128 {
        self.total_whole_hours() * u128::from(GameTimeDuration::GAME_MICROSECONDS_PER_HOUR)
            + u128::from(self.fractional_hour_microseconds)
    }

    fn total_whole_hours(&self) -> u128 {
        let hours_per_day = u128::from(WORLD_CALENDAR.hours_per_day());
        let hours_per_season = u128::from(WORLD_CALENDAR.hours_per_season());
        let hours_per_year = u128::from(WORLD_CALENDAR.hours_per_year());

        (u128::from(self.year.saturating_sub(1)) * hours_per_year)
            + (self.season.index() as u128 * hours_per_season)
            + (u128::from(self.day_of_season.saturating_sub(1)) * hours_per_day)
            + u128::from(self.hour_of_day)
    }

    /// Returns the current day of the year (1-based).
    pub const fn day_of_year(&self) -> u16 {
        let days_before_season =
            self.season.index() as u16 * WORLD_CALENDAR.days_per_season() as u16;
        days_before_season + self.day_of_season as u16
    }

    /// Format the current date as "Day 15 of Winter, Year 1".
    pub fn format_date(&self) -> String {
        let season = self.season.display_name();
        format!(
            "Day {} of {}, Year {}",
            self.day_of_season, season, self.year
        )
    }

    /// Format the current date and time as "Day 15 of Winter, Year 1 - Hour 12".
    pub fn format_date_time(&self) -> String {
        let season = self.season.display_name();
        format!(
            "Day {} of {}, Year {} - Hour {}",
            self.day_of_season, season, self.year, self.hour_of_day
        )
    }

    pub fn advance_by_duration(&self, duration: GameTimeDuration) -> Self {
        let mut advanced = *self;
        advanced.advance_game_duration(duration);
        advanced
    }

    pub fn duration_since(&self, earlier: GameTime) -> GameTimeDuration {
        let elapsed = self
            .total_game_microseconds()
            .saturating_sub(earlier.total_game_microseconds());
        GameTimeDuration::from_game_microseconds(elapsed.min(u128::from(u64::MAX)) as u64)
    }

    pub fn duration_until(&self, later: GameTime) -> GameTimeDuration {
        later.duration_since(*self)
    }

    /// Advance time by a real duration.
    pub fn advance(&mut self, real_delta: Duration, config: &GameTimeConfig) {
        self.advance_game_duration(GameTimeDuration::from_real_duration(real_delta, config));
    }

    /// Advance time by an exact gameplay duration.
    fn advance_game_duration(&mut self, duration: GameTimeDuration) {
        let mut whole_hours = duration.whole_hours_u64();
        self.fractional_hour_microseconds = self
            .fractional_hour_microseconds
            .saturating_add(duration.sub_hour_game_microseconds());

        if self.fractional_hour_microseconds >= GameTimeDuration::GAME_MICROSECONDS_PER_HOUR {
            whole_hours = whole_hours.saturating_add(
                self.fractional_hour_microseconds / GameTimeDuration::GAME_MICROSECONDS_PER_HOUR,
            );
            self.fractional_hour_microseconds %= GameTimeDuration::GAME_MICROSECONDS_PER_HOUR;
        }

        if whole_hours > 0 {
            self.add_hours(whole_hours);
        }
    }

    /// Add whole hours, handling all boundary crossings.
    fn add_hours(&mut self, hours: u64) {
        let hours_per_day = u128::from(WORLD_CALENDAR.hours_per_day());
        let hours_per_season = u128::from(WORLD_CALENDAR.hours_per_season());
        let hours_per_year = u128::from(WORLD_CALENDAR.hours_per_year());
        let total_hours = self.total_whole_hours() + u128::from(hours);
        let year_index = total_hours / hours_per_year;
        let year_hours = total_hours % hours_per_year;
        let season_index = year_hours / hours_per_season;
        let season_hours = year_hours % hours_per_season;
        let day_index = season_hours / hours_per_day;
        let hour_of_day = season_hours % hours_per_day;

        self.year = u32::try_from(year_index + 1).expect("game years should remain within u32");
        self.season = match season_index {
            0 => Season::Spring,
            1 => Season::Summer,
            2 => Season::Autumn,
            3 => Season::Winter,
            _ => unreachable!("season index should stay within the calendar"),
        };
        self.day_of_season =
            u8::try_from(day_index + 1).expect("day of season should remain within u8");
        self.hour_of_day = u8::try_from(hour_of_day).expect("hour of day should remain within u8");
    }

    /// Get progress through the current season as a fraction (0.0 to 1.0).
    pub fn season_progress(&self) -> f32 {
        let day_progress = (self.hour_of_day as f32
            + self.fractional_hour_microseconds as f32
                / GameTimeDuration::GAME_MICROSECONDS_PER_HOUR as f32)
            / WORLD_CALENDAR.hours_per_day() as f32;
        let total_days = (self.day_of_season as f32 - 1.0) + day_progress;
        (total_days / WORLD_CALENDAR.days_per_season() as f32).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use proptest::prelude::*;

    use super::*;

    fn test_config() -> GameTimeConfig {
        GameTimeConfig {
            seconds_per_game_hour: 1.0, // 1 real second = 1 game hour for easy testing
        }
    }

    fn season_strategy() -> impl Strategy<Value = Season> {
        prop_oneof![
            Just(Season::Spring),
            Just(Season::Summer),
            Just(Season::Autumn),
            Just(Season::Winter),
        ]
    }

    fn game_time_strategy() -> impl Strategy<Value = GameTime> {
        (
            1u32..1024,
            season_strategy(),
            1u8..=WORLD_CALENDAR.days_per_season(),
            0u8..WORLD_CALENDAR.hours_per_day(),
            0u64..GameTimeDuration::GAME_MICROSECONDS_PER_HOUR,
        )
            .prop_map(
                |(year, season, day_of_season, hour_of_day, fractional_hour_microseconds)| {
                    GameTime {
                        year,
                        season,
                        day_of_season,
                        hour_of_day,
                        fractional_hour_microseconds,
                    }
                },
            )
    }

    fn add_hours_with_loop(time: &mut GameTime, hours: u64) {
        let mut remaining = hours;
        let hours_per_day = u64::from(WORLD_CALENDAR.hours_per_day());

        while remaining > 0 {
            let hours_in_current_day = hours_per_day - u64::from(time.hour_of_day);
            let hours_to_next_day = remaining.min(hours_in_current_day);

            time.hour_of_day = (u64::from(time.hour_of_day) + hours_to_next_day) as u8;
            remaining -= hours_to_next_day;

            if u64::from(time.hour_of_day) >= hours_per_day {
                time.hour_of_day = 0;
                advance_day_with_loop(time);
            }
        }
    }

    fn advance_day_with_loop(time: &mut GameTime) {
        time.day_of_season += 1;

        if time.day_of_season > WORLD_CALENDAR.days_per_season() {
            time.day_of_season = 1;
            advance_season_with_loop(time);
        }
    }

    fn advance_season_with_loop(time: &mut GameTime) {
        time.season = time.season.next();

        if matches!(time.season, season if season == WORLD_CALENDAR.year_start_season()) {
            time.year += 1;
        }
    }

    fn advance_game_duration_with_loop(time: GameTime, duration: GameTimeDuration) -> GameTime {
        let mut advanced = time;
        let mut whole_hours = duration.whole_hours_u64();
        advanced.fractional_hour_microseconds = advanced
            .fractional_hour_microseconds
            .saturating_add(duration.sub_hour_game_microseconds());

        if advanced.fractional_hour_microseconds >= GameTimeDuration::GAME_MICROSECONDS_PER_HOUR {
            whole_hours = whole_hours.saturating_add(
                advanced.fractional_hour_microseconds
                    / GameTimeDuration::GAME_MICROSECONDS_PER_HOUR,
            );
            advanced.fractional_hour_microseconds %= GameTimeDuration::GAME_MICROSECONDS_PER_HOUR;
        }

        if whole_hours > 0 {
            add_hours_with_loop(&mut advanced, whole_hours);
        }

        advanced
    }

    #[test]
    fn game_time_advances_hours() {
        let config = test_config();
        let mut time = GameTime::default();

        time.advance(Duration::from_secs(5), &config);

        assert_eq!(time.hour_of_day(), 5);
        assert_eq!(time.day_of_season(), 1);
    }

    #[test]
    fn game_time_crosses_day_boundary() {
        let config = test_config();
        let mut time = GameTime::default();

        // Advance 26 hours
        time.advance(Duration::from_secs(26), &config);

        assert_eq!(time.hour_of_day(), 2);
        assert_eq!(time.day_of_season(), 2);
    }

    #[test]
    fn game_time_crosses_season_boundary() {
        let config = test_config();
        let mut time = GameTime::default();

        // Advance 30 days = 720 hours to reach day 1 of next season
        time.advance(Duration::from_secs(720), &config);

        assert_eq!(time.season(), Season::Winter);
        assert_eq!(time.day_of_season(), 1);
    }

    #[test]
    fn game_time_crosses_year_boundary() {
        let config = test_config();
        let mut time = GameTime::default();

        // Advance 120 days = 4 seasons = back to Autumn, Year 2
        time.advance(Duration::from_secs(2880), &config);

        assert_eq!(time.year(), 2);
        assert_eq!(time.season(), Season::Autumn);
    }

    #[test]
    fn game_time_season_progress() {
        let mut time = GameTime::default();

        // Start of season
        assert!((time.season_progress() - 0.0).abs() < f32::EPSILON);

        // Halfway through day 15
        time = GameTime {
            season: Season::Autumn,
            day_of_season: 15,
            hour_of_day: 12,
            ..Default::default()
        };
        let progress = time.season_progress();
        // (14 + 0.5) / 30 = 0.4833...
        assert!(progress > 0.48 && progress < 0.49);
    }

    #[test]
    fn game_time_formatting() {
        let time = GameTime {
            year: 3,
            season: Season::Winter,
            day_of_season: 15,
            hour_of_day: 12,
            fractional_hour_microseconds: 0,
        };

        assert_eq!(time.format_date(), "Day 15 of Winter, Year 3");
        assert_eq!(
            time.format_date_time(),
            "Day 15 of Winter, Year 3 - Hour 12"
        );
    }

    proptest! {
        #[test]
        fn advance_game_duration_matches_the_previous_hour_loop(
            start in game_time_strategy(),
            whole_hours in 0u32..(WORLD_CALENDAR.hours_per_year() * 6 + 97),
            sub_hour_game_microseconds in 0u64..GameTimeDuration::GAME_MICROSECONDS_PER_HOUR,
        ) {
            let duration = GameTimeDuration::from_hours(whole_hours).saturating_add(
                GameTimeDuration::from_game_microseconds(sub_hour_game_microseconds),
            );
            let mut advanced = start;
            advanced.advance_game_duration(duration);

            prop_assert_eq!(advanced, advance_game_duration_with_loop(start, duration));
        }
    }
}
