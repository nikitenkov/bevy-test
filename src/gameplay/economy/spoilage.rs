use super::EconomyFixedRuntimeSet;
use super::EconomyTickContext;
use super::EconomyTuning;
use super::inventory::SpoilageClock;
use super::settlement_aggregation::SettlementStorageContext;
use crate::prelude::*;

pub struct EconomySpoilagePlugin;

impl Plugin for EconomySpoilagePlugin {
    fn build(&self, app: &mut App) {
        super::configure_economy_fixed_runtime_schedule(app);
        app.add_systems(
            FixedUpdate,
            advance_inventory_spoilage.in_set(EconomyFixedRuntimeSet::Spoilage),
        );
    }
}

#[derive(SystemParam)]
pub struct SpoilageTimeParams<'w, 's> {
    tick: EconomyTickContext<'w>,
    tuning: Res<'w, EconomyTuning>,
    economy_policy: Res<'w, EconomyPolicy>,
    resource_catalog: Res<'w, ResourceCatalog>,
    previous_season: Local<'s, Option<crate::gameplay::world::Season>>,
}

#[derive(SystemParam)]
pub struct SpoilageTargets<'w, 's> {
    storage: SettlementStorageContext<'w, 's>,
    settlements: Query<'w, 's, &'static mut SettlementSpoilageLossTracker, With<Settlement>>,
}

pub fn advance_inventory_spoilage(mut timing: SpoilageTimeParams, mut targets: SpoilageTargets) {
    for mut tracker in &mut targets.settlements {
        tracker.advance_window();
    }

    let mut spoiled_by_settlement =
        BTreeMap::<Entity, BTreeMap<SettlementSpoilageLossCategoryId, u32>>::new();
    let current_season = timing.tick.current_season();
    let current_time = timing.tick.current_time();
    let current_tick_delta = timing.tick.game_time_delta();

    if let Some(previous_season) = *timing.previous_season
        && previous_season != current_season
    {
        let previous_multiplier = timing.tuning.seasonal_spoilage_multiplier(previous_season);
        let current_multiplier = timing.tuning.seasonal_spoilage_multiplier(current_season);
        let spoilage_clock =
            SpoilageClock::new(current_time, &timing.resource_catalog, &timing.tuning);

        targets.storage.accumulate_losses_into(
            &mut spoiled_by_settlement,
            &|resource| timing.economy_policy.spoilage_loss_category(resource),
            |inventory| {
                inventory.rescale_spoilage_times_by_resource(
                    spoilage_clock,
                    previous_multiplier,
                    current_multiplier,
                    current_tick_delta,
                )
            },
        );
    }

    *timing.previous_season = Some(current_season);

    targets.storage.accumulate_losses_into(
        &mut spoiled_by_settlement,
        &|resource| timing.economy_policy.spoilage_loss_category(resource),
        |inventory| inventory.remove_spoiled_by_resource(current_time),
    );

    for (settlement, spoiled_by_category) in spoiled_by_settlement {
        if let Ok(mut tracker) = targets.settlements.get_mut(settlement) {
            for (category, spoiled) in spoiled_by_category {
                tracker.record_loss(category, spoiled, timing.tuning.recent_loss_window_ticks());
            }
        }
    }
}
