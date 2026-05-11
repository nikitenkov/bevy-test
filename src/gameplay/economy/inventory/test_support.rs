use super::Inventory;
use crate::gameplay::economy::test_support::{test_economy_tuning, test_resource_catalog};
use crate::prelude::*;

impl Inventory {
    pub fn add_at_time<R>(
        &mut self,
        resource: R,
        amount: u32,
        current_time: GameTime,
        config: &GameTimeConfig,
    ) where
        R: Into<ResourceId>,
    {
        self.add(
            resource,
            amount,
            current_time,
            config,
            &test_resource_catalog(),
            &test_economy_tuning(),
        );
    }
}
