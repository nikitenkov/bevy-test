use super::{FatigueBand, FatiguePerformancePolicy, NeedState};
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DailyHourWindow {
    pub start_hour: u8,
    pub end_hour: u8,
}

impl DailyHourWindow {
    pub const fn new(start_hour: u8, end_hour: u8) -> Self {
        Self {
            start_hour,
            end_hour,
        }
    }

    pub fn contains(self, time: GameTime) -> bool {
        self.contains_hour(time.hour_of_day())
    }

    pub fn contains_hour(self, hour: u8) -> bool {
        let hours_per_day = crate::gameplay::world::WORLD_CALENDAR.hours_per_day();
        let start = self.start_hour % hours_per_day;
        let end = self.end_hour % hours_per_day;
        let hour = hour % hours_per_day;

        if start == end {
            return true;
        }
        if start < end {
            return hour >= start && hour < end;
        }
        hour >= start || hour < end
    }
}

#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct DailyRestRhythmPolicy {
    pub preferred_sleep_window: DailyHourWindow,
    pub soft_wake_window: DailyHourWindow,
    pub scheduled_sleep_threshold_ratio: f32,
    pub emergency_override_band: FatigueBand,
}

impl DailyRestRhythmPolicy {
    pub const fn new(
        preferred_sleep_window: DailyHourWindow,
        soft_wake_window: DailyHourWindow,
        scheduled_sleep_threshold_ratio: f32,
        emergency_override_band: FatigueBand,
    ) -> Self {
        Self {
            preferred_sleep_window,
            soft_wake_window,
            scheduled_sleep_threshold_ratio,
            emergency_override_band,
        }
    }

    pub fn is_preferred_sleep_time(self, time: GameTime) -> bool {
        self.preferred_sleep_window.contains(time)
    }

    pub fn is_soft_wake_time(self, time: GameTime) -> bool {
        self.soft_wake_window.contains(time)
    }

    pub fn scheduled_sleep_threshold(self, rest: NeedState) -> f32 {
        rest.critical_threshold.max(0.0) * self.scheduled_sleep_threshold_ratio.clamp(0.0, 1.0)
    }

    pub fn should_seek_scheduled_sleep(self, time: GameTime, rest: NeedState) -> bool {
        self.is_preferred_sleep_time(time)
            && !rest.is_critical()
            && rest.current.max(0.0) >= self.scheduled_sleep_threshold(rest)
    }

    pub fn allows_emergency_override(
        self,
        rest: NeedState,
        fatigue_policy: FatiguePerformancePolicy,
    ) -> bool {
        fatigue_policy.band_for_rest_state(rest) >= self.emergency_override_band
    }
}

impl Default for DailyRestRhythmPolicy {
    fn default() -> Self {
        Self::new(
            DailyHourWindow::new(20, 6),
            DailyHourWindow::new(6, 8),
            0.625,
            FatigueBand::Exhausted,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferred_sleep_window_wraps_across_midnight() {
        let policy = DailyRestRhythmPolicy::default();

        assert!(policy.is_preferred_sleep_time(GameTime::new(1, Season::Spring, 1, 22)));
        assert!(policy.is_preferred_sleep_time(GameTime::new(1, Season::Spring, 2, 3)));
        assert!(!policy.is_preferred_sleep_time(GameTime::new(1, Season::Spring, 2, 12)));
    }

    #[test]
    fn soft_wake_window_matches_only_the_morning_band() {
        let policy = DailyRestRhythmPolicy::default();

        assert!(policy.is_soft_wake_time(GameTime::new(1, Season::Spring, 1, 6)));
        assert!(policy.is_soft_wake_time(GameTime::new(1, Season::Spring, 1, 7)));
        assert!(!policy.is_soft_wake_time(GameTime::new(1, Season::Spring, 1, 5)));
        assert!(!policy.is_soft_wake_time(GameTime::new(1, Season::Spring, 1, 8)));
    }

    #[test]
    fn emergency_override_uses_the_configured_fatigue_band() {
        let policy = DailyRestRhythmPolicy::default();
        let fatigue_policy = FatiguePerformancePolicy::new(0.5, 0.5, 0.85, 0.65, 0.4, 1.0);
        let rest_state = |current| NeedState {
            current,
            ..NeedState::new(100.0, 80.0)
        };

        assert!(!policy.allows_emergency_override(rest_state(79.9), fatigue_policy));
        assert!(policy.allows_emergency_override(rest_state(80.0), fatigue_policy));
    }

    #[test]
    fn scheduled_sleep_only_triggers_at_night_once_rest_pressure_is_high_enough() {
        let policy = DailyRestRhythmPolicy::default();
        let rest_state = |current| NeedState {
            current,
            ..NeedState::new(100.0, 80.0)
        };

        assert_eq!(policy.scheduled_sleep_threshold(rest_state(0.0)), 50.0);
        assert!(!policy.should_seek_scheduled_sleep(
            GameTime::new(1, Season::Spring, 1, 12),
            rest_state(70.0)
        ));
        assert!(!policy.should_seek_scheduled_sleep(
            GameTime::new(1, Season::Spring, 1, 22),
            rest_state(49.9)
        ));
        assert!(policy.should_seek_scheduled_sleep(
            GameTime::new(1, Season::Spring, 1, 22),
            rest_state(50.0)
        ));
    }
}
