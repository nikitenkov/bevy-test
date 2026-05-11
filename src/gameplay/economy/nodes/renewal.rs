use super::seasonality::SeasonalRenewalModifier;
use crate::gameplay::world::{GameTime, GameTimeDuration};
use crate::prelude::*;

#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct ResourceNodeRenewal {
    max_ready: u32,
    regrow_amount: u32,
    regrow_interval: GameTimeDuration,
    next_regrow_time: Option<GameTime>,
}

impl ResourceNodeRenewal {
    pub const fn new(
        max_ready: u32,
        regrow_amount: u32,
        regrow_interval: GameTimeDuration,
    ) -> Self {
        Self {
            max_ready,
            regrow_amount,
            regrow_interval,
            next_regrow_time: None,
        }
    }

    pub const fn max_ready(self) -> u32 {
        self.max_ready
    }

    pub const fn regrow_amount(self) -> u32 {
        self.regrow_amount
    }

    pub const fn regrow_interval(self) -> GameTimeDuration {
        self.regrow_interval
    }

    pub const fn next_regrow_time(self) -> Option<GameTime> {
        self.next_regrow_time
    }

    const fn can_regrow(self) -> bool {
        self.max_ready > 0 && self.regrow_amount > 0 && !self.regrow_interval.is_zero()
    }

    pub const fn is_regrowing(self, remaining: u32) -> bool {
        remaining < self.max_ready && self.can_regrow()
    }

    pub fn game_time_until_next_regrow(self, current_time: GameTime) -> Option<GameTimeDuration> {
        self.next_regrow_time
            .map(|next_regrow_time| current_time.duration_until(next_regrow_time))
            .or_else(|| self.can_regrow().then_some(self.regrow_interval))
    }

    pub fn sync_with_stock(&mut self, current_time: GameTime, remaining: u32) {
        if !self.is_regrowing(remaining) {
            self.next_regrow_time = None;
            return;
        }

        self.next_regrow_time
            .get_or_insert_with(|| current_time.advance_by_duration(self.regrow_interval));
    }

    pub fn needs_reconfigure(self, updated_renewal: ResourceNodeRenewal) -> bool {
        self.max_ready != updated_renewal.max_ready
            || self.regrow_amount != updated_renewal.regrow_amount
            || self.regrow_interval != updated_renewal.regrow_interval
    }

    pub fn reconfigured(
        self,
        current_time: GameTime,
        current_tick_delta: GameTimeDuration,
        remaining: u32,
        updated_renewal: ResourceNodeRenewal,
    ) -> ResourceNodeRenewal {
        let previous_interval = self.regrow_interval;
        let previous_elapsed = self
            .next_regrow_time
            .map(|next_regrow_time| {
                previous_interval.saturating_sub(current_time.duration_until(next_regrow_time))
            })
            .unwrap_or_else(|| GameTimeDuration::from_hours(0));

        let mut reconfigured = updated_renewal;
        if !reconfigured.is_regrowing(remaining) {
            reconfigured.next_regrow_time = None;
            return reconfigured;
        }

        let regrow_interval = reconfigured.regrow_interval;
        let capped_elapsed = previous_elapsed
            .min(regrow_interval.saturating_sub(GameTimeDuration::from_game_microseconds(1)));
        reconfigured.next_regrow_time = Some(
            current_time.advance_by_duration(
                regrow_interval
                    .saturating_sub(capped_elapsed)
                    .saturating_sub(current_tick_delta),
            ),
        );
        reconfigured
    }

    pub fn reconfigure(
        &mut self,
        current_time: GameTime,
        current_tick_delta: GameTimeDuration,
        remaining: u32,
        updated_renewal: ResourceNodeRenewal,
    ) {
        *self = self.reconfigured(current_time, current_tick_delta, remaining, updated_renewal);
    }

    pub fn regrow_outcome(
        self,
        current_time: GameTime,
        current_tick_delta: GameTimeDuration,
        remaining: u32,
    ) -> (ResourceNodeRenewal, u32) {
        let mut renewal = self;
        let mut updated_remaining = remaining;
        if !renewal.is_regrowing(updated_remaining) {
            renewal.next_regrow_time = None;
            return (renewal, updated_remaining);
        }

        if renewal.next_regrow_time.is_none() {
            renewal.next_regrow_time =
                Some(current_time.advance_by_duration(
                    renewal.regrow_interval.saturating_sub(current_tick_delta),
                ));
        }
        let Some(mut next_regrow_time) = renewal.next_regrow_time else {
            return (renewal, updated_remaining);
        };

        while current_time >= next_regrow_time && updated_remaining < renewal.max_ready {
            updated_remaining = updated_remaining
                .saturating_add(renewal.regrow_amount)
                .min(renewal.max_ready);
            next_regrow_time = next_regrow_time.advance_by_duration(renewal.regrow_interval);
        }

        if updated_remaining >= renewal.max_ready {
            renewal.next_regrow_time = None;
        } else {
            renewal.next_regrow_time = Some(next_regrow_time);
        }

        (renewal, updated_remaining)
    }

    pub fn regrow_ready_stock(
        &mut self,
        current_time: GameTime,
        current_tick_delta: GameTimeDuration,
        remaining: &mut u32,
    ) {
        (*self, *remaining) = self.regrow_outcome(current_time, current_tick_delta, *remaining);
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthoredRenewalSpec {
    max_ready: u32,
    regrow_amount: u32,
    regrow_interval: GameTimeDuration,
}

impl AuthoredRenewalSpec {
    pub const fn new(
        max_ready: u32,
        regrow_amount: u32,
        regrow_interval: GameTimeDuration,
    ) -> Self {
        Self {
            max_ready,
            regrow_amount,
            regrow_interval,
        }
    }

    pub const fn max_ready(self) -> u32 {
        self.max_ready
    }

    pub const fn regrow_amount(self) -> u32 {
        self.regrow_amount
    }

    pub const fn regrow_interval(self) -> GameTimeDuration {
        self.regrow_interval
    }

    pub const fn build(self, _initial_stock: u32) -> ResourceNodeRenewal {
        ResourceNodeRenewal::new(self.max_ready, self.regrow_amount, self.regrow_interval)
    }

    pub fn with_seasonal_modifier(self, modifier: SeasonalRenewalModifier) -> ResourceNodeRenewal {
        let max_ready = modifier.scale_ready_cap(self.max_ready);
        let regrow_amount = modifier.scale_regrow_units(self.regrow_amount);
        let regrow_interval = self.regrow_interval.scaled(modifier.regrow_delay());
        ResourceNodeRenewal::new(max_ready, regrow_amount, regrow_interval)
    }

    pub fn is_dormant_for_season(modifier: SeasonalRenewalModifier) -> bool {
        modifier.is_dormant()
    }
}

#[cfg(test)]
mod tests {
    use super::super::seasonality::SeasonalRenewalModifier;
    use super::*;
    use crate::gameplay::economy::test_support::{berry_bush, fishing_spot};
    use crate::gameplay::world::Season;

    fn base_time() -> GameTime {
        GameTime::new(1, Season::Autumn, 1, 0)
    }

    #[test]
    fn authored_renewal_spec_preserves_values() {
        let spec = AuthoredRenewalSpec::new(6, 2, GameTimeDuration::from_hours(12));
        assert_eq!(spec.max_ready(), 6);
        assert_eq!(spec.regrow_amount(), 2);
        assert_eq!(spec.regrow_interval(), GameTimeDuration::from_hours(12));
    }

    #[test]
    fn authored_renewal_spec_with_seasonal_modifier_scales_correctly() {
        let authored = AuthoredRenewalSpec::new(10, 2, GameTimeDuration::from_hours(12));
        let modifier = SeasonalRenewalModifier::new(50, 75, 200);

        let renewal = authored.with_seasonal_modifier(modifier);

        assert_eq!(renewal.max_ready(), 5);
        assert_eq!(renewal.regrow_amount(), 1);
        assert_eq!(renewal.regrow_interval().as_hours(), 24);
    }

    #[test]
    fn authored_renewal_spec_dormancy_detected_before_scaling() {
        let authored = AuthoredRenewalSpec::new(10, 2, GameTimeDuration::from_hours(12));
        let dormant_modifier = SeasonalRenewalModifier::new(0, 0, 100);

        assert!(AuthoredRenewalSpec::is_dormant_for_season(dormant_modifier));

        let renewal = authored.with_seasonal_modifier(dormant_modifier);
        assert_eq!(renewal.max_ready(), 0);
        assert_eq!(renewal.regrow_amount(), 0);
    }

    #[test]
    fn authored_renewal_spec_with_peak_modifier() {
        let authored = AuthoredRenewalSpec::new(10, 2, GameTimeDuration::from_hours(12));
        let peak_modifier = SeasonalRenewalModifier::new(125, 125, 80);

        let renewal = authored.with_seasonal_modifier(peak_modifier);

        assert_eq!(renewal.max_ready(), 12);
        assert_eq!(renewal.regrow_amount(), 2);
        assert_eq!(renewal.regrow_interval().as_hours(), 9);
        assert!(!AuthoredRenewalSpec::is_dormant_for_season(peak_modifier));
    }

    #[test]
    fn authored_renewal_spec_with_berry_bush_seasonal_profile() {
        let berry_bush = berry_bush();
        let authored = AuthoredRenewalSpec::new(6, 2, GameTimeDuration::from_hours(16));

        let spring = authored.with_seasonal_modifier(berry_bush.modifier_for(Season::Spring));
        assert_eq!(spring.max_ready(), 6);
        assert_eq!(spring.regrow_amount(), 2);
        assert_eq!(spring.regrow_interval().as_hours(), 19);

        let summer = authored.with_seasonal_modifier(berry_bush.modifier_for(Season::Summer));
        assert_eq!(summer.max_ready(), 7);
        assert_eq!(summer.regrow_amount(), 2);
        assert_eq!(summer.regrow_interval().as_hours(), 14);

        let winter_modifier = berry_bush.modifier_for(Season::Winter);
        let winter = authored.with_seasonal_modifier(winter_modifier);
        assert_eq!(winter.max_ready(), 0);
        assert_eq!(winter.regrow_amount(), 0);
        assert!(AuthoredRenewalSpec::is_dormant_for_season(winter_modifier));
    }

    #[test]
    fn authored_renewal_spec_with_fishing_spot_seasonal_profile() {
        let fishing_spot = fishing_spot();
        let authored = AuthoredRenewalSpec::new(4, 1, GameTimeDuration::from_hours(16));

        let spring = authored.with_seasonal_modifier(fishing_spot.modifier_for(Season::Spring));
        assert_eq!(spring.max_ready(), 4);
        assert_eq!(spring.regrow_amount(), 1);
        assert_eq!(spring.regrow_interval().as_hours(), 16);

        let summer = authored.with_seasonal_modifier(fishing_spot.modifier_for(Season::Summer));
        assert_eq!(summer.max_ready(), 4);
        assert_eq!(summer.regrow_amount(), 1);
        assert_eq!(summer.regrow_interval().as_hours(), 14);

        let winter_modifier = fishing_spot.modifier_for(Season::Winter);
        let winter = authored.with_seasonal_modifier(winter_modifier);
        assert_eq!(winter.max_ready(), 2);
        assert_eq!(winter.regrow_amount(), 1);
        assert_eq!(winter.regrow_interval().as_hours(), 24);
        assert!(!AuthoredRenewalSpec::is_dormant_for_season(winter_modifier));
    }

    #[test]
    fn authored_renewal_spec_season_transitions() {
        let authored = AuthoredRenewalSpec::new(10, 2, GameTimeDuration::from_hours(12));
        let reduced_modifier = SeasonalRenewalModifier::new(60, 100, 150);

        let reduced = authored.with_seasonal_modifier(reduced_modifier);
        assert_eq!(reduced.max_ready(), 6);
        assert_eq!(reduced.regrow_amount(), 2);
        assert_eq!(reduced.regrow_interval().as_hours(), 18);
        assert!(!AuthoredRenewalSpec::is_dormant_for_season(
            reduced_modifier
        ));

        let normal_modifier = SeasonalRenewalModifier::new(100, 100, 100);
        let normal = authored.with_seasonal_modifier(normal_modifier);
        assert_eq!(normal.max_ready(), 10);
        assert_eq!(normal.regrow_amount(), 2);
        assert_eq!(normal.regrow_interval().as_hours(), 12);
    }

    #[test]
    fn resource_node_renewal_detects_reconfiguration_changes() {
        let current = ResourceNodeRenewal::new(6, 2, GameTimeDuration::from_hours(4));
        assert!(!current.needs_reconfigure(ResourceNodeRenewal::new(
            6,
            2,
            GameTimeDuration::from_hours(4),
        )));
        assert!(current.needs_reconfigure(ResourceNodeRenewal::new(
            6,
            2,
            GameTimeDuration::from_hours(2),
        )));
    }

    #[test]
    fn resource_node_renewal_tracks_absolute_next_regrow_times() {
        let mut renewal = ResourceNodeRenewal::new(6, 2, GameTimeDuration::from_hours(4));
        let mut remaining = 1;

        renewal.sync_with_stock(base_time(), remaining);
        assert_eq!(
            renewal.next_regrow_time(),
            Some(base_time().advance_by_duration(GameTimeDuration::from_hours(4)))
        );

        (renewal, remaining) = renewal.regrow_outcome(
            base_time().advance_by_duration(GameTimeDuration::from_hours(3)),
            GameTimeDuration::from_hours(0),
            remaining,
        );
        assert_eq!(remaining, 1);
        assert_eq!(
            renewal.game_time_until_next_regrow(
                base_time().advance_by_duration(GameTimeDuration::from_hours(3)),
            ),
            Some(GameTimeDuration::from_hours(1))
        );

        (renewal, remaining) = renewal.regrow_outcome(
            base_time().advance_by_duration(GameTimeDuration::from_hours(8)),
            GameTimeDuration::from_hours(0),
            remaining,
        );
        assert_eq!(remaining, 5);
        assert_eq!(
            renewal.next_regrow_time(),
            Some(base_time().advance_by_duration(GameTimeDuration::from_hours(12)))
        );

        (renewal, remaining) = renewal.regrow_outcome(
            base_time().advance_by_duration(GameTimeDuration::from_hours(20)),
            GameTimeDuration::from_hours(0),
            remaining,
        );
        assert_eq!(remaining, 6);
        assert_eq!(renewal.next_regrow_time(), None);
        assert!(!renewal.is_regrowing(remaining));
    }

    #[test]
    fn resource_node_renewal_reconfigure_clears_or_clamps_progress() {
        let mut renewal = ResourceNodeRenewal::new(6, 2, GameTimeDuration::from_hours(4));
        let remaining = 1;
        let current_time = base_time().advance_by_duration(GameTimeDuration::from_hours(3));

        renewal.sync_with_stock(base_time(), remaining);
        renewal = renewal.reconfigured(
            current_time,
            GameTimeDuration::from_hours(0),
            remaining,
            ResourceNodeRenewal::new(6, 2, GameTimeDuration::from_hours(2)),
        );
        assert!(
            renewal
                .game_time_until_next_regrow(current_time)
                .is_some_and(|duration| duration.as_hours_f32() < 0.01)
        );

        renewal = renewal.reconfigured(
            current_time,
            GameTimeDuration::from_hours(0),
            remaining,
            ResourceNodeRenewal::new(0, 2, GameTimeDuration::from_hours(2)),
        );
        assert_eq!(renewal.next_regrow_time(), None);
    }
}
