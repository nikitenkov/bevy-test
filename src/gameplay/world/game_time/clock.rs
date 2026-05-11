use std::time::Duration;

use bevy::time::Virtual;
use serde::{Deserialize, Serialize};

use crate::gameplay::world::season::WORLD_CALENDAR;
use crate::prelude::*;

use super::duration::GameTimeDuration;

/// Configuration for how real time maps to game-time pacing.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Reflect, Serialize, Deserialize)]
#[reflect(Resource, Serialize, Deserialize)]
pub struct GameTimeConfig {
    /// How many real seconds equals one game hour.
    pub seconds_per_game_hour: f32,
}

impl Default for GameTimeConfig {
    fn default() -> Self {
        Self {
            // 0.25s * 24 hours = 6s per game day
            // 6s * 30 days = 180s (3 minutes) per season
            seconds_per_game_hour: 0.25,
        }
    }
}

impl GameTimeConfig {
    pub const fn seconds_per_day(&self) -> f32 {
        self.seconds_per_game_hour * WORLD_CALENDAR.hours_per_day() as f32
    }

    pub const fn seconds_per_season(&self) -> f32 {
        self.seconds_per_game_hour * WORLD_CALENDAR.hours_per_season() as f32
    }

    pub const fn seconds_per_year(&self) -> f32 {
        self.seconds_per_game_hour * WORLD_CALENDAR.hours_per_year() as f32
    }

    /// Convert a real duration to game hours.
    pub fn real_to_game_hours(&self, real_duration: Duration) -> f32 {
        real_duration.as_secs_f32() / self.seconds_per_game_hour
    }

    /// Convert game hours to a real duration.
    pub fn game_hours_to_real(&self, game_hours: f32) -> Duration {
        Duration::from_secs_f32(game_hours * self.seconds_per_game_hour)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameplayClockPolicy;

impl GameplayClockPolicy {
    /// Keep gameplay simulation on a constant 64 Hz fixed timestep.
    pub const FIXED_TIMESTEP: Duration = Duration::from_micros(15_625);
    /// Cap catch-up bursts to a quarter second of virtual time per frame.
    pub const VIRTUAL_MAX_DELTA: Duration = Duration::from_millis(250);

    pub fn configure_runtime(app: &mut App) {
        app.init_resource::<Time<Fixed>>();
        app.init_resource::<Time<Virtual>>();

        app.world_mut()
            .resource_mut::<Time<Fixed>>()
            .set_timestep(Self::FIXED_TIMESTEP);
        app.world_mut()
            .resource_mut::<Time<Virtual>>()
            .set_max_delta(Self::VIRTUAL_MAX_DELTA);
    }

    /// UI speed presets scale the virtual clock only; the authoritative fixed
    /// timestep remains constant so faster speeds mean more fixed steps, not
    /// larger ones.
    pub fn apply_simulation_speed(time: &mut Time<Virtual>, relative_speed: f32) {
        if relative_speed == 0.0 {
            time.pause();
            return;
        }

        time.unpause();
        time.set_relative_speed(relative_speed);
    }
}

/// A standard SystemParam for simulation systems that need access to game time deltas.
///
/// Use this instead of manually calculating `config.real_to_game_hours(time.delta())`
/// in multiple places to ensure consistent time calculation across the simulation.
#[derive(SystemParam)]
pub struct GameTickContext<'w> {
    time: Res<'w, Time<Fixed>>,
    config: Res<'w, GameTimeConfig>,
}

impl GameTickContext<'_> {
    /// The number of game hours that have elapsed in this tick.
    pub fn game_hours(&self) -> f32 {
        GameTimeDuration::from_real_duration(self.time.delta(), &self.config).as_hours_f32()
    }

    /// Access the underlying configuration.
    pub fn config(&self) -> &GameTimeConfig {
        &self.config
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gameplay_clock_policy_sets_explicit_fixed_and_virtual_limits() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);

        GameplayClockPolicy::configure_runtime(&mut app);

        assert_eq!(
            app.world().resource::<Time<Fixed>>().timestep(),
            GameplayClockPolicy::FIXED_TIMESTEP
        );
        assert_eq!(
            app.world().resource::<Time<Virtual>>().max_delta(),
            GameplayClockPolicy::VIRTUAL_MAX_DELTA
        );
    }

    #[test]
    fn gameplay_clock_policy_scales_virtual_time_without_mutating_fixed_timestep() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);

        GameplayClockPolicy::configure_runtime(&mut app);

        let fixed_timestep = app.world().resource::<Time<Fixed>>().timestep();
        {
            let mut virtual_time = app.world_mut().resource_mut::<Time<Virtual>>();
            GameplayClockPolicy::apply_simulation_speed(&mut virtual_time, 32.0);
            assert!(!virtual_time.is_paused());
            assert_eq!(virtual_time.relative_speed(), 32.0);

            GameplayClockPolicy::apply_simulation_speed(&mut virtual_time, 0.0);
            assert!(virtual_time.is_paused());
        }

        assert_eq!(fixed_timestep, GameplayClockPolicy::FIXED_TIMESTEP);
        assert_eq!(
            app.world().resource::<Time<Fixed>>().timestep(),
            fixed_timestep
        );
    }

    #[test]
    fn game_time_config_conversions() {
        let config = GameTimeConfig::default();

        // At 0.25s per game hour
        assert!((config.seconds_per_day() - 6.0).abs() < 0.001); // 24 * 0.25 = 6s
        assert!((config.seconds_per_season() - 180.0).abs() < 0.001); // 30 * 6 = 180s
        assert!((config.seconds_per_year() - 720.0).abs() < 0.001); // 4 * 180 = 720s

        let two_hours = config.game_hours_to_real(2.0);
        assert_eq!(two_hours, Duration::from_millis(500)); // 2 * 0.25 = 0.5s

        let five_secs = config.real_to_game_hours(Duration::from_secs(5));
        assert!((five_secs - 20.0).abs() < 0.001); // 5 / 0.25 = 20 game hours
    }
}
