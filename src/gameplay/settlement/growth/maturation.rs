use bevy::time::Fixed;

use super::SettlementGrowthRuntimeRequest;
use super::support::{advance_timer_value, fixed_game_delta_for};
use crate::prelude::*;

pub fn advance_child_maturation(
    maturations: Query<(
        Entity,
        &ChildMaturation,
        &CitizenLifeStage,
        &LifeState,
        Option<&HeldReservations>,
    )>,
    fixed_time: Res<Time<Fixed>>,
    game_time_config: Res<GameTimeConfig>,
    mut commands: Commands,
    mut growth_requests: MessageWriter<SettlementGrowthRuntimeRequest>,
) {
    let delta = fixed_game_delta_for(&fixed_time, &game_time_config);

    for (citizen, maturation, life_stage, life_state, held_reservations) in &maturations {
        if *life_stage != CitizenLifeStage::Child || *life_state != LifeState::Alive {
            continue;
        }

        let next_maturation = advance_timer_value(*maturation, delta);
        if next_maturation.is_complete() {
            growth_requests.write(SettlementGrowthRuntimeRequest::MatureCitizen {
                citizen,
                held_reservations: held_reservations
                    .map(|reservations| reservations.iter().collect::<Vec<_>>())
                    .unwrap_or_default(),
            });
        } else {
            commands.entity(citizen).insert(next_maturation);
        }
    }
}
