use super::super::support::bootstrap::bootstrapped_scenario_app;
use super::super::support::wildlife_reproduction::assert_wildlife_reproduction_readiness;
use super::fixtures::player_settlement;
use crate::gameplay::construction::components::ShelterCapacity;
use crate::gameplay::settlement::{
    Household, HouseholdGrowthState, HouseholdResidence, PopulationGrowthBlocker,
    PopulationGrowthStatus,
};
use crate::gameplay::world::FaunaHerdCapacity;
use crate::gameplay::world::scenario_ids;
use crate::prelude::*;

#[test]
fn sandbox_seeds_multiple_birth_eligible_households_with_documented_pressure() {
    let mut app = bootstrapped_scenario_app(scenario_ids::SANDBOX);
    let world = app.world_mut();
    let player_settlement = player_settlement(world);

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
        2,
        "sandbox should seed exactly two households with residences"
    );

    for (household_entity, couple, residence) in &households {
        assert!(
            couple.is_some(),
            "each household should have a birth-eligible couple, household {:?} missing couple",
            household_entity
        );

        let shelter_capacity = world
            .get::<ShelterCapacity>(residence.unwrap().residence())
            .copied()
            .expect("residence should have shelter capacity");

        assert_eq!(
            shelter_capacity.occupant_capacity, 4,
            "hut should support 4 occupants"
        );
    }

    let population = crate::gameplay::settlement::testing::settlement_population_counts(
        world,
        player_settlement,
    );
    assert_eq!(population.total, 8, "sandbox should start with 8 citizens");
    assert_eq!(
        population.adults, 8,
        "all initial citizens should be adults"
    );
    assert_eq!(population.children, 0, "no children at start");

    let growth_status = world
        .get::<PopulationGrowthStatus>(player_settlement)
        .copied()
        .unwrap_or(PopulationGrowthStatus::NoEligibleCouple);

    assert!(
        matches!(
            growth_status,
            PopulationGrowthStatus::Blocked {
                blocker: PopulationGrowthBlocker::Housing,
                ..
            }
        ),
        "sandbox should start with housing-blocked growth (4 adults per 4-capacity hut). actual: {:?}",
        growth_status
    );
}

#[test]
fn sandbox_seeds_reproduction_ready_wildlife_metadata() {
    let mut app = bootstrapped_scenario_app(scenario_ids::SANDBOX);
    let summary = assert_wildlife_reproduction_readiness(app.world_mut(), "sandbox wildlife");

    assert_eq!(summary.herd_count(), 3);
    assert_eq!(summary.active_adults(), 6);
    assert!(
        summary
            .herd_keys
            .iter()
            .all(|key| key.starts_with("authored:species-"))
    );

    let deer = summary
        .species
        .get("deer")
        .expect("sandbox should seed deer");
    assert_eq!(deer.active_adults(), 4);
    assert!(deer.adult_males > 0);
    assert!(deer.adult_females > 0);
    assert_eq!(deer.capacity, FaunaHerdCapacity::new(12, 18));

    let wild_pig = summary
        .species
        .get("wild_pig")
        .expect("sandbox should seed wild pigs");
    assert_eq!(wild_pig.active_adults(), 2);
    assert!(wild_pig.adult_males > 0);
    assert!(wild_pig.adult_females > 0);
    assert_eq!(wild_pig.capacity, FaunaHerdCapacity::new(8, 12));
}
