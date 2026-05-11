use super::InventoryStack;
use crate::prelude::*;

#[derive(Debug, Clone, Copy)]
pub struct SpoilageClock<'a> {
    current_time: GameTime,
    catalog: &'a ResourceCatalog,
    tuning: &'a EconomyTuning,
}

impl<'a> SpoilageClock<'a> {
    pub fn new(
        current_time: GameTime,
        catalog: &'a ResourceCatalog,
        tuning: &'a EconomyTuning,
    ) -> Self {
        Self {
            current_time,
            catalog,
            tuning,
        }
    }

    pub fn deadline_for(&self, resource: ResourceId) -> Option<GameTime> {
        self.catalog
            .initial_spoilage_duration(resource)
            .map(|duration| {
                self.current_time.advance_by_duration(
                    duration.scaled_ratio(
                        1.0,
                        self.tuning
                            .seasonal_spoilage_multiplier(self.current_time.season()),
                    ),
                )
            })
    }

    pub fn rescale_duration(
        &self,
        remaining: GameTimeDuration,
        from_multiplier: f32,
        to_multiplier: f32,
        current_tick_delta: GameTimeDuration,
    ) -> GameTimeDuration {
        remaining
            .scaled_ratio(from_multiplier, to_multiplier)
            .saturating_sub(current_tick_delta)
    }

    pub fn rescale_stack(
        &self,
        stack: &mut InventoryStack,
        from_multiplier: f32,
        to_multiplier: f32,
        current_tick_delta: GameTimeDuration,
    ) -> bool {
        let Some(spoilage_time) = stack.spoilage_time else {
            return false;
        };

        if spoilage_time <= self.current_time {
            return true;
        }

        stack.spoilage_time = Some(self.current_time.advance_by_duration(self.rescale_duration(
            self.current_time.duration_until(spoilage_time),
            from_multiplier,
            to_multiplier,
            current_tick_delta,
        )));
        false
    }
}
