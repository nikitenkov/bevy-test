use bevy::time::Fixed;

use super::SettlementGrowthRuntimeRequest;
use super::support::{advance_timer_value, fixed_game_delta_for};
use crate::gameplay::world::GameTimeDuration;
use crate::prelude::*;

pub fn start_independence_timers(
    citizens: Query<(
        Entity,
        &CitizenLifeStage,
        &CitizenFamily,
        &BelongsToHousehold,
        &CitizenSex,
        &LifeState,
        Option<&IndependenceTimer>,
        Option<&IndependenceRetryTimer>,
    )>,
    household_growth_states: Query<&HouseholdGrowthState>,
    mut commands: Commands,
) {
    let candidates = citizens
        .iter()
        .filter_map(
            |(
                entity,
                life_stage,
                family,
                belongs_to_household,
                sex,
                life_state,
                independence_timer,
                independence_retry_timer,
            )| {
                if *life_stage != CitizenLifeStage::Adult
                    || *life_state != LifeState::Alive
                    || independence_timer.is_some()
                    || independence_retry_timer.is_some()
                    || !(family.parent_slots().iter().any(|parent| parent.is_some())
                        || (family.partner().is_none()
                            && family.parent_slots().iter().all(|parent| parent.is_none())))
                {
                    return None;
                }

                let growth_state = household_growth_states
                    .get(belongs_to_household.household())
                    .ok()?;
                let has_couple = growth_state.couple().is_some();
                let should_get_timer =
                    if family.parent_slots().iter().any(|parent| parent.is_some()) {
                        growth_state.couple().is_some_and(|couple| {
                            family
                                .parents()
                                .all(|parent| couple.parents().contains(&parent))
                        })
                    } else {
                        *sex == CitizenSex::Male && has_couple && family.partner().is_none()
                    };

                should_get_timer.then_some(entity)
            },
        )
        .collect::<Vec<_>>();

    for citizen in candidates {
        commands.entity(citizen).insert(IndependenceTimer::new(
            super::super::DEFAULT_INDEPENDENCE_DELAY,
        ));
    }
}

pub fn advance_independence(
    mut timers: Query<&mut IndependenceTimer>,
    fixed_time: Res<Time<Fixed>>,
    game_time_config: Res<GameTimeConfig>,
) {
    let delta = fixed_game_delta_for(&fixed_time, &game_time_config);

    for mut timer in &mut timers {
        *timer = advance_timer_value(*timer, delta);
    }
}

pub fn process_household_fission(
    citizens: Query<(Entity, &IndependenceTimer, &BelongsToSettlement)>,
    shelters: Query<(
        Entity,
        &BelongsToSettlement,
        Option<&ResidentHouseholds>,
        &ShelterCapacity,
    )>,
    mut growth_requests: MessageWriter<SettlementGrowthRuntimeRequest>,
) {
    let mut claimed_shelters = HashSet::new();

    for (citizen, timer, belongs_to_settlement) in &citizens {
        if !timer.is_complete() {
            continue;
        }

        let settlement = belongs_to_settlement.settlement();
        let empty_shelter = shelters
            .iter()
            .filter(|(shelter, belongs_to, households, capacity)| {
                belongs_to.settlement() == settlement
                    && capacity.household_capacity > 0
                    && households.is_none_or(ResidentHouseholds::is_empty)
                    && !claimed_shelters.contains(shelter)
            })
            .map(|(shelter, _, _, _)| shelter)
            .next();

        let Some(shelter) = empty_shelter else {
            growth_requests
                .write(SettlementGrowthRuntimeRequest::RetryHouseholdFission { citizen });
            continue;
        };

        claimed_shelters.insert(shelter);
        growth_requests.write(
            SettlementGrowthRuntimeRequest::EstablishIndependentHousehold { citizen, shelter },
        );
    }
}

pub fn start_independence_retry_timers(
    timers: Query<(Entity, &IndependenceRetryTimer)>,
    fixed_time: Res<Time<Fixed>>,
    game_time_config: Res<GameTimeConfig>,
    mut commands: Commands,
) {
    let delta = fixed_game_delta_for(&fixed_time, &game_time_config);

    for (citizen, timer) in &timers {
        let next_timer = advance_timer_value(*timer, delta);
        if !next_timer.is_complete() {
            commands.entity(citizen).insert(next_timer);
            continue;
        }

        commands
            .entity(citizen)
            .remove::<IndependenceRetryTimer>()
            .insert(IndependenceTimer::new(GameTimeDuration::from_hours(0)));
    }
}
