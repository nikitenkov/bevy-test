use bevy::time::Fixed;

use super::SettlementGrowthRuntimeRequest;
use super::status::{HouseholdGrowthEligibility, HouseholdGrowthEvaluationContext};
use super::support::fixed_game_delta_for;
use crate::gameplay::ai::AssignedRestSpot;
use crate::gameplay::construction::components::RestSpotDefinitions;
use crate::gameplay::construction::runtime::ConstructionRuntimeIssues;
use crate::prelude::*;

pub fn sync_household_bed_assignments(
    mut commands: Commands,
    shelters: Query<
        (
            Entity,
            Option<&ResidentHouseholds>,
            Option<&RestSpotDefinitions>,
        ),
        Without<ConstructionRuntimeIssues>,
    >,
    household_members: Query<&HouseholdMembers>,
    citizens: Query<(Entity, &LifeState, Option<&AssignedRestSpot>), With<Citizen>>,
) {
    let mut desired = HashMap::<Entity, AssignedRestSpot>::new();

    for (shelter, resident_households, rest_spots) in &shelters {
        let Some(rest_spots) = rest_spots.filter(|spots| !spots.is_empty()) else {
            continue;
        };
        let Some(resident_households) = resident_households else {
            continue;
        };

        let mut residents = resident_households
            .iter()
            .flat_map(|household| {
                household_members
                    .get(household)
                    .ok()
                    .into_iter()
                    .flat_map(HouseholdMembers::iter)
            })
            .filter(|citizen| {
                citizens
                    .get(*citizen)
                    .ok()
                    .is_some_and(|(_, life_state, _)| *life_state == LifeState::Alive)
            })
            .collect::<Vec<_>>();
        residents.sort_by_key(|citizen| citizen.to_bits());
        residents.dedup();

        for (citizen, (slot, _)) in residents.into_iter().zip(rest_spots.iter()) {
            desired.insert(citizen, AssignedRestSpot::new(shelter, slot));
        }
    }

    for (citizen, _, assigned_rest_spot) in &citizens {
        match (desired.get(&citizen).copied(), assigned_rest_spot.copied()) {
            (Some(desired_assignment), Some(current_assignment))
                if current_assignment == desired_assignment => {}
            (Some(desired_assignment), _) => {
                commands.entity(citizen).insert(desired_assignment);
            }
            (None, Some(_)) => {
                commands.entity(citizen).remove::<AssignedRestSpot>();
            }
            (None, None) => {}
        }
    }
}

pub fn handle_partner_death(
    households: Query<(Entity, &HouseholdGrowthState)>,
    life_states: Query<&LifeState>,
    mut growth_requests: MessageWriter<SettlementGrowthRuntimeRequest>,
) {
    let households_to_dissolve = households
        .iter()
        .filter_map(|(household, growth_state)| {
            let couple = growth_state.couple()?;
            let first_parent_dead = life_states
                .get(couple.first_parent)
                .ok()
                .is_none_or(|life_state| *life_state != LifeState::Alive);
            let second_parent_dead = life_states
                .get(couple.second_parent)
                .ok()
                .is_none_or(|life_state| *life_state != LifeState::Alive);

            (first_parent_dead || second_parent_dead).then_some(household)
        })
        .collect::<Vec<_>>();

    for household in households_to_dissolve {
        growth_requests
            .write(SettlementGrowthRuntimeRequest::DissolveHouseholdCouple { household });
    }
}

pub fn advance_household_growth(
    households: Query<(
        Entity,
        &BelongsToSettlement,
        &HouseholdGrowthState,
        Option<&HouseholdMembers>,
    )>,
    resource_catalog: Res<ResourceCatalog>,
    fixed_time: Res<Time<Fixed>>,
    game_time_config: Res<GameTimeConfig>,
    evaluations: HouseholdGrowthEvaluationContext,
    mut commands: Commands,
    mut growth_requests: MessageWriter<SettlementGrowthRuntimeRequest>,
) {
    let delta = fixed_game_delta_for(&fixed_time, &game_time_config);

    for (household, belongs_to, growth_state, household_members) in &households {
        match evaluations.household_growth_eligibility(
            belongs_to.settlement(),
            household,
            growth_state.couple(),
            &resource_catalog,
        ) {
            HouseholdGrowthEligibility::Eligible { .. } => {
                let mut next_growth = *growth_state;
                next_growth.advance_progress(delta);
                if next_growth.ready_for_birth() {
                    let child_index =
                        household_members.map_or(1, |members| members.len().saturating_add(1));
                    let sex = deterministic_sex(household, child_index);
                    next_growth.reset_progress();
                    growth_requests.write(SettlementGrowthRuntimeRequest::SpawnHouseholdChild {
                        household,
                        sex,
                    });
                }
                if next_growth != *growth_state {
                    commands.entity(household).insert(next_growth);
                }
            }
            HouseholdGrowthEligibility::Blocked(_) => {}
            HouseholdGrowthEligibility::NoEligibleCouple => {
                if !growth_state.birth_progress().is_zero() {
                    let mut next_growth = *growth_state;
                    next_growth.reset_progress();
                    commands.entity(household).insert(next_growth);
                }
            }
        }
    }
}

fn deterministic_sex(household: Entity, child_index: usize) -> CitizenSex {
    const HOUSEHOLD_CHILD_SEX_SALT: u64 = 0x686f_7573_6568_6f64;

    let mixed = splitmix64(
        household.to_bits()
            ^ HOUSEHOLD_CHILD_SEX_SALT
            ^ (child_index as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15),
    );

    if (mixed >> 63) == 0 {
        CitizenSex::Male
    } else {
        CitizenSex::Female
    }
}

fn splitmix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_sex_breaks_up_structured_entity_id_streaks() {
        for (start, child_index) in [(39, 1), (1009, 3)] {
            let births = (start..start + 10)
                .map(|raw| deterministic_sex(Entity::from_raw_u32(raw).unwrap(), child_index))
                .collect::<Vec<_>>();

            assert!(
                births.contains(&CitizenSex::Male),
                "expected structured household ids starting at {start} to produce at least one male birth"
            );
            assert!(
                births.contains(&CitizenSex::Female),
                "expected structured household ids starting at {start} to produce at least one female birth"
            );
        }
    }
}
