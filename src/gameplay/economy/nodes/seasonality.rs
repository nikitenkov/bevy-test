use strum::EnumCount;

use crate::gameplay::economy::Seasonal;
use crate::gameplay::world;
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeasonalRenewalModifier {
    ready_cap: u16,
    regrow_units: u16,
    regrow_delay: u16,
}

impl SeasonalRenewalModifier {
    pub const fn new(ready_cap: u16, regrow_units: u16, regrow_delay: u16) -> Self {
        Self {
            ready_cap,
            regrow_units,
            regrow_delay,
        }
    }

    pub const fn ready_cap(self) -> u16 {
        self.ready_cap
    }

    pub const fn regrow_units(self) -> u16 {
        self.regrow_units
    }

    pub const fn regrow_delay(self) -> u16 {
        self.regrow_delay
    }

    pub const fn is_dormant(self) -> bool {
        self.ready_cap == 0 || self.regrow_units == 0
    }

    pub fn scale_ready_cap(&self, base: u32) -> u32 {
        Self::scale_u32(base, self.ready_cap)
    }

    pub fn scale_regrow_units(&self, base: u32) -> u32 {
        Self::scale_u32(base, self.regrow_units)
    }

    pub fn scale_u32(base: u32, percent: u16) -> u32 {
        if base == 0 || percent == 0 {
            return 0;
        }

        let scaled = (u64::from(base) * u64::from(percent)) / 100;
        u32::try_from(scaled.max(1)).unwrap_or(u32::MAX)
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeasonalNodeProfile {
    modifiers: Seasonal<SeasonalRenewalModifier>,
}

impl SeasonalNodeProfile {
    pub const fn new(modifiers: Seasonal<SeasonalRenewalModifier>) -> Self {
        Self { modifiers }
    }

    pub fn modifier_for(self, season: world::Season) -> SeasonalRenewalModifier {
        *self.modifiers.get(season)
    }

    pub fn status_for(self, season: world::Season) -> SeasonalNodeStatus {
        let modifier = self.modifier_for(season);
        if modifier.is_dormant() {
            SeasonalNodeStatus::Dormant
        } else if modifier.ready_cap == self.peak_ready_cap() {
            SeasonalNodeStatus::Peak
        } else {
            SeasonalNodeStatus::Reduced
        }
    }

    pub fn peak_ready_cap(self) -> u16 {
        self.modifiers
            .iter()
            .map(|(_, modifier)| modifier.ready_cap)
            .max()
            .unwrap_or_default()
    }

    pub fn next_active_season_after(self, season: world::Season) -> Option<world::Season> {
        let mut candidate = season.next();
        for _ in 0..world::Season::COUNT {
            if !self.modifier_for(candidate).is_dormant() {
                return Some(candidate);
            }
            candidate = candidate.next();
        }
        None
    }

    pub fn state_for(self, season: world::Season) -> SeasonalNodeState {
        SeasonalNodeState::new(
            self.status_for(season),
            self.next_active_season_after(season),
        )
    }

    pub fn remaining_after_sync(
        self,
        season: world::Season,
        remaining: u32,
        seasonal_max_ready: u32,
    ) -> u32 {
        if self.modifier_for(season).is_dormant() {
            0
        } else {
            remaining.min(seasonal_max_ready)
        }
    }

    pub fn max_remaining_for_stock(self, season: world::Season, authored_full_stock: u32) -> u32 {
        self.modifier_for(season)
            .scale_ready_cap(authored_full_stock)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeasonalNodeStatus {
    Peak,
    Reduced,
    Dormant,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeasonalNodeState {
    status: SeasonalNodeStatus,
    next_active_season: Option<world::Season>,
}

impl SeasonalNodeState {
    pub const fn status(&self) -> SeasonalNodeStatus {
        self.status
    }

    pub const fn next_active_season(&self) -> Option<world::Season> {
        self.next_active_season
    }

    pub const fn new(
        status: SeasonalNodeStatus,
        next_active_season: Option<world::Season>,
    ) -> Self {
        Self {
            status,
            next_active_season,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::economy::test_support::{berry_bush, fishing_spot};

    #[test]
    fn seasonal_profiles_report_status_and_next_active_seasons() {
        let berry_bush = berry_bush();
        assert_eq!(
            berry_bush.status_for(world::Season::Summer),
            SeasonalNodeStatus::Peak
        );
        assert_eq!(
            berry_bush.status_for(world::Season::Spring),
            SeasonalNodeStatus::Reduced
        );
        assert_eq!(
            berry_bush.status_for(world::Season::Winter),
            SeasonalNodeStatus::Dormant
        );
        assert_eq!(
            berry_bush.next_active_season_after(world::Season::Autumn),
            Some(world::Season::Spring)
        );

        let fishing_spot = fishing_spot();
        assert_eq!(
            fishing_spot.status_for(world::Season::Summer),
            SeasonalNodeStatus::Peak
        );
        assert_eq!(
            fishing_spot.status_for(world::Season::Winter),
            SeasonalNodeStatus::Reduced
        );
        assert_eq!(
            fishing_spot.next_active_season_after(world::Season::Winter),
            Some(world::Season::Spring)
        );
    }

    #[test]
    fn scaled_helpers_preserve_nonzero_values_for_small_modifiers() {
        assert_eq!(SeasonalRenewalModifier::scale_u32(0, 100), 0);
        assert_eq!(SeasonalRenewalModifier::scale_u32(7, 0), 0);
        assert_eq!(SeasonalRenewalModifier::scale_u32(1, 1), 1);
        assert_eq!(SeasonalRenewalModifier::scale_u32(10, 60), 6);
    }

    #[test]
    fn seasonal_profiles_build_state_and_adjust_remaining_for_sync() {
        let berry_bush = berry_bush();

        assert_eq!(
            berry_bush.state_for(world::Season::Winter),
            SeasonalNodeState::new(SeasonalNodeStatus::Dormant, Some(world::Season::Spring))
        );
        assert_eq!(
            berry_bush.remaining_after_sync(world::Season::Winter, 6, 0),
            0
        );
        assert_eq!(
            berry_bush.remaining_after_sync(world::Season::Summer, 9, 7),
            7
        );
    }
}
