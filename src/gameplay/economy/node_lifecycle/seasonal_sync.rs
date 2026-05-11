use super::super::{
    AnnualRestockState, AuthoredRenewalSpec, EconomyTickContext, ResourceNodeRenewal,
    ResourceNodeStock, SeasonalNodeProfile, SeasonalNodeState,
};
use super::regrowth::PendingWholeNodeRegrowthProgress;
use crate::gameplay::world::HarvestFacet;
use crate::prelude::*;

pub fn sync_seasonal_resource_nodes(
    tick: EconomyTickContext,
    mut nodes: Query<
        (
            &mut ResourceNodeStock,
            &mut ResourceNodeRenewal,
            &AuthoredRenewalSpec,
            &SeasonalNodeProfile,
            &mut SeasonalNodeState,
        ),
        With<HarvestFacet>,
    >,
) {
    let current_season = tick.current_season();
    let current_time = tick.current_time();
    let current_tick_delta = tick.game_time_delta();
    for (mut stock, mut renewal, authored, seasonal_profile, mut seasonal_state) in &mut nodes {
        let modifier = seasonal_profile.modifier_for(current_season);
        let seasonal_renewal = authored.with_seasonal_modifier(modifier);

        if renewal.needs_reconfigure(seasonal_renewal) {
            *renewal = renewal.reconfigured(
                current_time,
                current_tick_delta,
                stock.remaining(),
                seasonal_renewal,
            );
        }

        let remaining = stock.remaining();
        stock.set_remaining(seasonal_profile.remaining_after_sync(
            current_season,
            remaining,
            seasonal_renewal.max_ready(),
        ));
        *seasonal_state = seasonal_profile.state_for(current_season);
    }
}

pub fn sync_seasonal_fixed_stock_resource_nodes(
    tick: EconomyTickContext,
    mut nodes: Query<
        (
            &mut ResourceNodeStock,
            &SeasonalNodeProfile,
            Option<&AnnualRestockState>,
            &mut SeasonalNodeState,
        ),
        (With<HarvestFacet>, Without<ResourceNodeRenewal>),
    >,
) {
    let current_season = tick.current_season();
    for (mut stock, seasonal_profile, annual_restock, mut seasonal_state) in &mut nodes {
        let seasonal_max_ready = annual_restock.map_or_else(
            || stock.remaining(),
            |annual_restock| {
                seasonal_profile
                    .max_remaining_for_stock(current_season, annual_restock.full_stock())
            },
        );
        let remaining = stock.remaining();
        stock.set_remaining(seasonal_profile.remaining_after_sync(
            current_season,
            remaining,
            seasonal_max_ready,
        ));
        *seasonal_state = seasonal_profile.state_for(current_season);
    }
}

pub fn sync_seasonal_pending_whole_node_regrowth(
    tick: EconomyTickContext,
    mut pending_nodes: Query<
        (
            &mut crate::gameplay::world::PendingWholeNodeRespawn,
            &mut PendingWholeNodeRegrowthProgress,
            &mut ResourceNodeRenewal,
            &AuthoredRenewalSpec,
            &SeasonalNodeProfile,
            &mut SeasonalNodeState,
        ),
        Without<HarvestFacet>,
    >,
) {
    let current_season = tick.current_season();
    let current_time = tick.current_time();
    let current_tick_delta = tick.game_time_delta();
    for (mut pending, progress, mut renewal, authored, seasonal_profile, mut seasonal_state) in
        &mut pending_nodes
    {
        let modifier = seasonal_profile.modifier_for(current_season);
        let seasonal_renewal = authored.with_seasonal_modifier(modifier);

        if renewal.needs_reconfigure(seasonal_renewal) {
            *renewal = renewal.reconfigured(
                current_time,
                current_tick_delta,
                progress.ready(),
                seasonal_renewal,
            );
        }

        *seasonal_state = seasonal_profile.state_for(current_season);
        let due_time = renewal
            .game_time_until_next_regrow(current_time)
            .map(|duration| current_time.advance_by_duration(duration))
            .unwrap_or(current_time);
        pending.set_due_time(due_time);
    }
}
