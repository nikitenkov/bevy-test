use super::super::support::bootstrap::bootstrapped_scenario_app;
use super::super::support::runtime::GameplayStepDriver;
use super::super::support::wildlife_reproduction::assert_wildlife_reproduction_readiness;
use crate::gameplay::construction::components::ShelterCapacity;
use crate::gameplay::settlement::{
    Household, HouseholdGrowthState, HouseholdResidence, PlayerControlledSettlement,
    PopulationGrowthBlocker, PopulationGrowthStatus,
};
use crate::gameplay::world::scenario_ids;
use crate::gameplay::world::{FaunaHerdCapacity, GridPosition};
use crate::prelude::*;
use std::time::Duration;

#[test]
fn guided_opening_seeds_birth_eligible_household_with_documented_pressure() {
    let mut app = bootstrapped_scenario_app(scenario_ids::GUIDED_OPENING);
    let world = app.world_mut();
    let player_settlement = world
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(world)
        .unwrap();

    let households: Vec<_> = world
        .query::<(
            Entity,
            &Household,
            &HouseholdGrowthState,
            Option<&HouseholdResidence>,
        )>()
        .iter(world)
        .filter(|(_, _, _, residence)| residence.is_some())
        .map(|(entity, _, growth_state, residence)| {
            (entity, growth_state.couple(), residence.copied())
        })
        .collect();

    assert_eq!(
        households.len(),
        1,
        "guided opening should seed exactly one household with residence"
    );

    let (household_entity, couple, residence) = households[0];
    assert!(
        couple.is_some(),
        "starter household should have a birth-eligible couple"
    );

    let shelter_capacity = world
        .get::<ShelterCapacity>(residence.unwrap().residence())
        .copied()
        .expect("residence should have shelter capacity");

    assert_eq!(
        shelter_capacity.occupant_capacity, 4,
        "starter hut should support 4 occupants"
    );
    assert_eq!(
        shelter_capacity.household_capacity, 1,
        "starter hut should support 1 household"
    );

    let growth_status = world
        .get::<PopulationGrowthStatus>(player_settlement)
        .copied()
        .unwrap_or(PopulationGrowthStatus::NoEligibleCouple);

    assert_eq!(
        growth_status,
        PopulationGrowthStatus::Blocked {
            household: household_entity,
            blocker: PopulationGrowthBlocker::Housing,
        },
        "guided opening should start with housing-blocked growth (4 adults at 4-capacity hut)"
    );
}

#[test]
fn guided_opening_housing_pressure_eases_when_additional_shelter_built() {
    let mut app = bootstrapped_scenario_app(scenario_ids::GUIDED_OPENING);
    let world = app.world_mut();
    let player_settlement = world
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(world)
        .unwrap();

    let initial_status = world
        .get::<PopulationGrowthStatus>(player_settlement)
        .copied()
        .unwrap_or(PopulationGrowthStatus::NoEligibleCouple);

    let PopulationGrowthStatus::Blocked {
        household: household_entity,
        ..
    } = initial_status
    else {
        panic!("initial state should be housing-blocked");
    };

    let spacious_hut = world
        .spawn((
            crate::gameplay::settlement::BuildingPlaceholderBundle::new(player_settlement),
            GridPosition::new(20, 20),
            ShelterCapacity {
                occupant_capacity: 6,
                household_capacity: 1,
            },
        ))
        .id();

    app.world_mut()
        .entity_mut(household_entity)
        .insert(HouseholdResidence(spacious_hut));

    GameplayStepDriver::new(&mut app).run_gameplay_loop_steps(2, Duration::from_secs(1));

    let updated_status = app
        .world()
        .get::<PopulationGrowthStatus>(player_settlement)
        .copied()
        .unwrap_or(PopulationGrowthStatus::NoEligibleCouple);

    assert!(
        !matches!(
            updated_status,
            PopulationGrowthStatus::Blocked {
                blocker: PopulationGrowthBlocker::Housing,
                ..
            }
        ),
        "growth should no longer be housing-blocked after adding shelter capacity, got {:?}",
        updated_status
    );
}

#[test]
fn guided_opening_seeds_reproduction_ready_wildlife_metadata() {
    let mut app = bootstrapped_scenario_app(scenario_ids::GUIDED_OPENING);
    let summary =
        assert_wildlife_reproduction_readiness(app.world_mut(), "guided_opening wildlife");

    assert_eq!(summary.herd_count(), 6);
    assert_eq!(summary.active_adults(), 12);
    assert!(
        summary
            .herd_keys
            .iter()
            .all(|key| key.starts_with("authored:species-"))
    );

    let deer = summary
        .species
        .get("deer")
        .expect("guided opening should seed deer");
    assert_eq!(deer.active_adults(), 6);
    assert!(deer.adult_males > 0);
    assert!(deer.adult_females > 0);
    assert_eq!(deer.capacity, FaunaHerdCapacity::new(12, 18));

    let wild_pig = summary
        .species
        .get("wild_pig")
        .expect("guided opening should seed wild pigs");
    assert_eq!(wild_pig.active_adults(), 6);
    assert!(wild_pig.adult_males > 0);
    assert!(wild_pig.adult_females > 0);
    assert_eq!(wild_pig.capacity, FaunaHerdCapacity::new(8, 12));
}
