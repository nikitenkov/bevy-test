use std::time::Duration;

use serde::{Deserialize, Serialize, Serializer};

use crate::gameplay::world::season::WORLD_CALENDAR;
use crate::prelude::*;

use super::clock::{GameTimeConfig, GameplayClockPolicy};

/// An in-game duration stored as fixed-point game microseconds.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Reflect)]
#[reflect(Component, Serialize, Deserialize)]
pub struct GameTimeDuration {
    game_microseconds: u64,
}

#[derive(Serialize)]
struct LegacyGameTimeDurationSerde {
    hours: f64,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum GameTimeDurationSerde {
    LegacyHours { hours: f64 },
    FixedPoint { game_microseconds: u64 },
}

impl Serialize for GameTimeDuration {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        LegacyGameTimeDurationSerde {
            hours: self.as_hours_f64(),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for GameTimeDuration {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        match GameTimeDurationSerde::deserialize(deserializer)? {
            GameTimeDurationSerde::LegacyHours { hours } => Ok(Self::from_hours_f64(hours)),
            GameTimeDurationSerde::FixedPoint { game_microseconds } => {
                Ok(Self::from_game_microseconds(game_microseconds))
            }
        }
    }
}

impl GameTimeDuration {
    pub const GAME_MICROSECONDS_PER_MINUTE: u64 = 60_000_000;
    pub const GAME_MICROSECONDS_PER_HOUR: u64 = 3_600_000_000;

    pub const fn from_hours(hours: u32) -> Self {
        Self::from_game_microseconds(hours as u64 * Self::GAME_MICROSECONDS_PER_HOUR)
    }

    pub fn from_hours_f32(hours: f32) -> Self {
        Self::from_hours_f64(f64::from(hours))
    }

    pub const fn from_days(days: u32) -> Self {
        Self::from_hours(days.saturating_mul(WORLD_CALENDAR.hours_per_day() as u32))
    }

    pub const fn from_seasons(seasons: u32) -> Self {
        Self::from_hours(seasons.saturating_mul(WORLD_CALENDAR.hours_per_season()))
    }

    pub const fn from_game_microseconds(game_microseconds: u64) -> Self {
        Self { game_microseconds }
    }

    pub fn from_hours_f64(hours: f64) -> Self {
        if !hours.is_finite() || hours <= 0.0 {
            debug_assert!(
                hours.is_finite() && hours >= 0.0,
                "game durations must be finite and non-negative"
            );
            return Self::default();
        }

        let micros = (hours * Self::GAME_MICROSECONDS_PER_HOUR as f64)
            .round()
            .clamp(0.0, u64::MAX as f64) as u64;
        Self::from_game_microseconds(micros)
    }

    /// Whole game hours (truncated). Use [`as_hours_f32`](Self::as_hours_f32)
    /// when sub-hour precision matters.
    pub const fn as_hours(&self) -> u32 {
        let whole_hours = self.whole_hours_u64();
        if whole_hours > u32::MAX as u64 {
            u32::MAX
        } else {
            whole_hours as u32
        }
    }

    /// Game hours as a fractional value, preserving sub-hour precision.
    pub fn as_hours_f32(&self) -> f32 {
        self.as_hours_f64() as f32
    }

    pub fn as_hours_f64(&self) -> f64 {
        self.game_microseconds as f64 / Self::GAME_MICROSECONDS_PER_HOUR as f64
    }

    pub const fn as_game_microseconds(&self) -> u64 {
        self.game_microseconds
    }

    pub const fn whole_hours_u64(&self) -> u64 {
        self.game_microseconds / Self::GAME_MICROSECONDS_PER_HOUR
    }

    pub const fn sub_hour_game_microseconds(&self) -> u64 {
        self.game_microseconds % Self::GAME_MICROSECONDS_PER_HOUR
    }

    pub const fn as_minutes_ceil(&self) -> u32 {
        if self.is_zero() {
            return 0;
        }

        let rounded_up_minutes = self
            .game_microseconds
            .saturating_add(Self::GAME_MICROSECONDS_PER_MINUTE - 1)
            / Self::GAME_MICROSECONDS_PER_MINUTE;
        if rounded_up_minutes > u32::MAX as u64 {
            u32::MAX
        } else {
            rounded_up_minutes as u32
        }
    }

    /// Returns `true` if this duration is exactly zero.
    pub const fn is_zero(&self) -> bool {
        self.game_microseconds == 0
    }

    /// Convert to real duration based on config.
    pub fn to_real_duration(&self, config: &GameTimeConfig) -> Duration {
        if self.is_zero() {
            return Duration::ZERO;
        }

        let seconds_per_game_hour = f64::from(config.seconds_per_game_hour);
        debug_assert!(
            seconds_per_game_hour.is_finite() && seconds_per_game_hour > 0.0,
            "seconds_per_game_hour must be finite and positive"
        );
        if !seconds_per_game_hour.is_finite() || seconds_per_game_hour <= 0.0 {
            return Duration::ZERO;
        }

        Duration::from_secs_f64(self.as_hours_f64() * seconds_per_game_hour)
    }

    /// Create from real duration, preserving fractional hours.
    pub fn from_real_duration(duration: Duration, config: &GameTimeConfig) -> Self {
        let seconds_per_game_hour = f64::from(config.seconds_per_game_hour);
        debug_assert!(
            seconds_per_game_hour.is_finite() && seconds_per_game_hour > 0.0,
            "seconds_per_game_hour must be finite and positive"
        );
        if duration.is_zero() || !seconds_per_game_hour.is_finite() || seconds_per_game_hour <= 0.0
        {
            return Self::default();
        }

        Self::from_hours_f64(duration.as_secs_f64() / seconds_per_game_hour)
    }

    /// Convert a number of fixed simulation steps into gameplay duration.
    pub fn from_fixed_steps(steps: u16, config: &GameTimeConfig) -> Self {
        if steps == 0 {
            return Self::default();
        }

        let fixed_step = Self::fixed_step_duration(config);
        Self::from_game_microseconds(
            fixed_step
                .game_microseconds
                .saturating_mul(u64::from(steps)),
        )
    }

    /// Convert a gameplay duration into fixed simulation steps using the active clock policy.
    ///
    /// Non-zero durations clamp to at least one step to avoid generating stalled work jobs.
    pub fn to_fixed_steps(self, config: &GameTimeConfig) -> u16 {
        if self.is_zero() {
            return 0;
        }

        let fixed_step_microseconds = Self::fixed_step_duration(config).game_microseconds.max(1);
        let rounded_up_steps = self
            .game_microseconds
            .saturating_add(fixed_step_microseconds - 1)
            / fixed_step_microseconds;
        rounded_up_steps.min(u64::from(u16::MAX)) as u16
    }

    pub fn saturating_add(&self, other: Self) -> Self {
        Self::from_game_microseconds(
            self.game_microseconds
                .saturating_add(other.game_microseconds),
        )
    }

    pub fn saturating_sub(&self, other: Self) -> Self {
        Self::from_game_microseconds(
            self.game_microseconds
                .saturating_sub(other.game_microseconds),
        )
    }

    pub fn min(&self, other: Self) -> Self {
        if self.game_microseconds < other.game_microseconds {
            *self
        } else {
            other
        }
    }

    /// Scale this duration by a percentage (e.g., 100 = 100%, 50 = 50%, 150 = 150%).
    ///
    /// Returns a non-zero duration for any non-zero input to avoid stuck timers.
    pub fn scaled(&self, percent: u16) -> Self {
        if percent == 0 || self.is_zero() {
            return Self::default();
        }

        let scaled_microseconds = self
            .game_microseconds
            .saturating_mul(u64::from(percent))
            .saturating_add(50)
            / 100;
        Self::from_game_microseconds(scaled_microseconds.max(1))
    }

    pub fn scaled_f32(&self, factor: f32) -> Self {
        self.scaled_f64(f64::from(factor))
    }

    fn scaled_f64(&self, factor: f64) -> Self {
        if !factor.is_finite() || factor <= 0.0 || self.is_zero() {
            debug_assert!(
                factor.is_finite() && factor >= 0.0,
                "duration scale factors must be finite and non-negative"
            );
            return Self::default();
        }

        let scaled_microseconds = (self.game_microseconds as f64 * factor)
            .round()
            .clamp(0.0, u64::MAX as f64) as u64;
        Self::from_game_microseconds(scaled_microseconds.max(1))
    }

    pub fn scaled_ratio(&self, numerator: f32, denominator: f32) -> Self {
        let denominator = f64::from(denominator);
        if !denominator.is_finite() || denominator <= 0.0 {
            debug_assert!(
                denominator.is_finite() && denominator > 0.0,
                "duration ratio denominators must be finite and positive"
            );
            return Self::default();
        }

        self.scaled_f64(f64::from(numerator) / denominator)
    }

    pub fn format_hours_trimmed(&self) -> String {
        let hours = format!("{:.4}", self.as_hours_f64());
        hours
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    }

    pub fn format_hours_with_unit(&self) -> String {
        let unit = if *self == Self::from_hours(1) {
            "hour"
        } else {
            "hours"
        };
        format!("{} {unit}", self.format_hours_trimmed())
    }

    fn fixed_step_duration(config: &GameTimeConfig) -> Self {
        Self::from_real_duration(GameplayClockPolicy::FIXED_TIMESTEP, config)
    }
}

/// A timer that tracks progress using game time semantics.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Component, Serialize, Deserialize)]
pub struct GameTimer {
    required: GameTimeDuration,
    accumulated: GameTimeDuration,
}

impl GameTimer {
    pub const fn new(required: GameTimeDuration) -> Self {
        Self {
            required,
            accumulated: GameTimeDuration::from_hours(0),
        }
    }

    pub const fn with_elapsed(mut self, elapsed: GameTimeDuration) -> Self {
        self.accumulated = elapsed;
        self
    }

    pub fn advance(&mut self, delta: GameTimeDuration) {
        self.accumulated = self.accumulated.saturating_add(delta).min(self.required);
    }

    pub fn is_complete(&self) -> bool {
        self.accumulated >= self.required
    }

    pub fn progress_fraction(&self) -> f32 {
        if self.required.is_zero() {
            return 1.0;
        }
        (self.accumulated.as_hours_f64() / self.required.as_hours_f64()).clamp(0.0, 1.0) as f32
    }

    pub fn remaining(&self) -> GameTimeDuration {
        self.required.saturating_sub(self.accumulated)
    }

    pub const fn required(&self) -> GameTimeDuration {
        self.required
    }

    pub const fn accumulated(&self) -> GameTimeDuration {
        self.accumulated
    }
}

impl Default for GameTimer {
    fn default() -> Self {
        Self::new(GameTimeDuration::from_hours(24))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    use proptest::prelude::*;

    use super::*;

    #[test]
    fn game_time_duration_construction() {
        let from_hours = GameTimeDuration::from_hours(12);
        assert_eq!(from_hours.as_hours(), 12);

        let from_days = GameTimeDuration::from_days(2);
        assert_eq!(from_days.as_hours(), 48); // 2 * 24

        let from_seasons = GameTimeDuration::from_seasons(1);
        assert_eq!(from_seasons.as_hours(), 720); // 30 * 24
    }

    #[test]
    fn game_time_duration_from_fixed_steps_uses_gameplay_clock_policy() {
        let config = GameTimeConfig::default();
        let duration = GameTimeDuration::from_fixed_steps(16, &config);

        assert_eq!(duration, GameTimeDuration::from_hours(1));
    }

    #[test]
    fn game_time_duration_to_fixed_steps_round_trips_with_from_fixed_steps() {
        let config = GameTimeConfig::default();
        let steps = 60;
        let duration = GameTimeDuration::from_fixed_steps(steps, &config);

        assert_eq!(duration.to_fixed_steps(&config), steps);
    }

    #[test]
    fn game_time_duration_to_fixed_steps_clamps_non_zero_duration_to_at_least_one_step() {
        let config = GameTimeConfig::default();
        let sub_step_duration = GameTimeDuration::from_hours_f32(0.01);

        assert_eq!(sub_step_duration.to_fixed_steps(&config), 1);
    }

    #[test]
    fn game_time_duration_arithmetic() {
        let a = GameTimeDuration::from_hours(10);
        let b = GameTimeDuration::from_hours(5);

        assert_eq!(a.saturating_add(b).as_hours(), 15);
        assert_eq!(a.saturating_sub(b).as_hours(), 5);
        assert_eq!(b.saturating_sub(a).as_hours(), 0); // Saturating
    }

    #[test]
    fn game_timer_advancement() {
        let mut timer = GameTimer::new(GameTimeDuration::from_hours(10));

        assert!(!timer.is_complete());
        assert_eq!(timer.progress_fraction(), 0.0);

        timer.advance(GameTimeDuration::from_hours(3));
        assert!(!timer.is_complete());
        assert_eq!(timer.progress_fraction(), 0.3);

        timer.advance(GameTimeDuration::from_hours(10));
        assert!(timer.is_complete());
        assert_eq!(timer.progress_fraction(), 1.0);
    }

    #[test]
    fn game_time_duration_scaled() {
        let base = GameTimeDuration::from_hours(10);

        // 100% = same
        assert_eq!(base.scaled(100).as_hours(), 10);

        // 50% = half
        assert_eq!(base.scaled(50).as_hours(), 5);

        // 150% = 1.5x
        assert_eq!(base.scaled(150).as_hours(), 15);

        // 0% = zero
        assert_eq!(base.scaled(0).as_hours(), 0);

        // Small base with small percent now preserves sub-hour precision.
        let small = GameTimeDuration::from_hours(1);
        assert_eq!(small.scaled(50), GameTimeDuration::from_hours_f32(0.5));

        // Zero base stays zero
        let zero = GameTimeDuration::from_hours(0);
        assert_eq!(zero.scaled(100).as_hours(), 0);
        assert_eq!(zero.scaled(0).as_hours(), 0);
    }

    #[test]
    fn game_time_duration_format_helpers_cover_fractional_units() {
        let duration = GameTimeDuration::from_hours_f32(1.875);

        assert_eq!(duration.as_minutes_ceil(), 113);
        assert_eq!(duration.format_hours_trimmed(), "1.875");
        assert_eq!(duration.format_hours_with_unit(), "1.875 hours");
        assert_eq!(
            GameTimeDuration::from_hours(1).format_hours_with_unit(),
            "1 hour"
        );
    }

    proptest! {
        #[test]
        fn game_time_duration_saturating_add_matches_integer_storage(
            left in any::<u64>(),
            right in any::<u64>(),
        ) {
            let left_duration = GameTimeDuration::from_game_microseconds(left);
            let right_duration = GameTimeDuration::from_game_microseconds(right);

            prop_assert_eq!(
                left_duration.saturating_add(right_duration),
                GameTimeDuration::from_game_microseconds(left.saturating_add(right)),
            );
        }

        #[test]
        fn game_time_duration_saturating_sub_matches_integer_storage(
            left in any::<u64>(),
            right in any::<u64>(),
        ) {
            let left_duration = GameTimeDuration::from_game_microseconds(left);
            let right_duration = GameTimeDuration::from_game_microseconds(right);

            prop_assert_eq!(
                left_duration.saturating_sub(right_duration),
                GameTimeDuration::from_game_microseconds(left.saturating_sub(right)),
            );
        }

        #[test]
        fn game_time_duration_ordering_matches_integer_storage(
            left in any::<u64>(),
            right in any::<u64>(),
        ) {
            let left_duration = GameTimeDuration::from_game_microseconds(left);
            let right_duration = GameTimeDuration::from_game_microseconds(right);

            prop_assert_eq!(left_duration.cmp(&right_duration), left.cmp(&right));
        }

        #[test]
        fn game_time_duration_hashing_matches_integer_storage(value in any::<u64>()) {
            let duration = GameTimeDuration::from_game_microseconds(value);

            let mut duration_hasher = DefaultHasher::new();
            duration.hash(&mut duration_hasher);

            let mut integer_hasher = DefaultHasher::new();
            value.hash(&mut integer_hasher);

            prop_assert_eq!(duration_hasher.finish(), integer_hasher.finish());
        }

        #[test]
        fn game_time_duration_fixed_steps_round_trip_for_all_u16_values(steps in any::<u16>()) {
            let config = GameTimeConfig::default();
            let duration = GameTimeDuration::from_fixed_steps(steps, &config);

            prop_assert_eq!(duration.to_fixed_steps(&config), steps);
        }
    }
}
