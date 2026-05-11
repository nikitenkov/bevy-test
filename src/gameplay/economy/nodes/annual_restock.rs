use crate::gameplay::world::{GameTime, Season};
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnnualRestockSpec {
    season: Season,
    day_of_season: u8,
}

impl AnnualRestockSpec {
    pub const fn new(season: Season, day_of_season: u8) -> Self {
        Self {
            season,
            day_of_season,
        }
    }

    pub const fn season(self) -> Season {
        self.season
    }

    pub const fn day_of_season(self) -> u8 {
        self.day_of_season
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnnualRestockState {
    spec: AnnualRestockSpec,
    full_stock: u32,
    last_restock_year: Option<u32>,
}

impl AnnualRestockState {
    pub const fn new(spec: AnnualRestockSpec, full_stock: u32) -> Self {
        Self {
            spec,
            full_stock,
            last_restock_year: None,
        }
    }

    pub const fn spec(self) -> AnnualRestockSpec {
        self.spec
    }

    pub const fn season(self) -> Season {
        self.spec.season()
    }

    pub const fn day_of_season(self) -> u8 {
        self.spec.day_of_season()
    }

    pub const fn full_stock(self) -> u32 {
        self.full_stock
    }

    pub const fn last_restock_year(self) -> Option<u32> {
        self.last_restock_year
    }

    pub fn is_trigger_date(self, time: GameTime) -> bool {
        time.season() == self.season() && time.day_of_season() == self.day_of_season()
    }

    pub fn should_apply(self, time: GameTime) -> bool {
        self.is_trigger_date(time) && self.last_restock_year != Some(time.year())
    }

    pub fn mark_applied(&mut self, year: u32) {
        self.last_restock_year = Some(year);
    }

    pub fn initialize_for_spawn(self, time: GameTime, current_stock: u32) -> Self {
        let mut initialized = self;
        if initialized.is_trigger_date(time) && current_stock >= initialized.full_stock() {
            initialized.mark_applied(time.year());
        }
        initialized
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annual_restock_state_only_applies_once_per_matching_year() {
        let mut state = AnnualRestockState::new(AnnualRestockSpec::new(Season::Autumn, 1), 8);
        let trigger = GameTime::new(3, Season::Autumn, 1, 0);

        assert!(state.should_apply(trigger));
        state.mark_applied(trigger.year());
        assert!(!state.should_apply(trigger));
        assert!(state.should_apply(GameTime::new(4, Season::Autumn, 1, 0)));
    }

    #[test]
    fn annual_restock_state_records_spawned_trigger_day_when_stock_is_already_full() {
        let trigger = GameTime::new(2, Season::Autumn, 1, 0);
        let state = AnnualRestockState::new(AnnualRestockSpec::new(Season::Autumn, 1), 6)
            .initialize_for_spawn(trigger, 6);

        assert_eq!(state.last_restock_year(), Some(2));
    }
}
