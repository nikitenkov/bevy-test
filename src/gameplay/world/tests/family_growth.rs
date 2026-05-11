use std::time::Duration;

use super::support::bootstrap::bootstrapped_scenario_app;
use super::support::probes::{FamilyGrowthProbePreset, family_growth_probe};
use super::support::runtime::{run_gameplay_loop_steps, run_update_step};
use crate::gameplay::read_model::testing::collect_ui_frame_read_model_from_world;
use crate::gameplay::settlement::{
    BelongsToHousehold, BelongsToSettlement, CitizenCapabilities, CitizenLifeStage,
    HouseholdResidenceUsage, PlayerControlledSettlement, PopulationGrowthBlocker,
    PopulationGrowthStatus, SettlementPopulationCounts,
};
use crate::gameplay::testing::family_growth::collect_family_growth_snapshot;
use crate::gameplay::testing::fixtures::{
    CitizenFixture, CoupledHouseholdFixture, HouseholdFixtureBuilder,
    SettlementFamilyScenarioFixture, ShelterFixture,
};
use crate::gameplay::world::{GameTimeDuration, GridPosition, scenario_ids};
use crate::prelude::*;

fn game_hours(real_secs: u64) -> GameTimeDuration {
    GameTimeDuration::from_hours((real_secs * 4) as u32)
}

fn player_settlement(world: &mut World) -> Entity {
    world
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(world)
        .unwrap()
}

fn founding_couple_fixture(
    position: GridPosition,
    occupant_capacity: u8,
    birth_interval: GameTimeDuration,
    first_parent_name: &'static str,
    second_parent_name: &'static str,
) -> CoupledHouseholdFixture<'static> {
    CoupledHouseholdFixture {
        residence: ShelterFixture::authored("hut", position, occupant_capacity, 1),
        first_parent: CitizenFixture::adult(first_parent_name, CitizenSex::Female),
        second_parent: CitizenFixture::adult(second_parent_name, CitizenSex::Male),
        birth_interval,
    }
}

#[test]
fn family_growth_probe_births_one_child_when_food_and_housing_hold() {
    let mut probe = family_growth_probe(FamilyGrowthProbePreset::EligibleBirth);

    probe.run_birth_window();
    let snapshot = probe.snapshot();

    assert_eq!(
        snapshot.population,
        SettlementPopulationCounts {
            total: 3,
            adults: 2,
            children: 1,
            ..Default::default()
        }
    );
    assert_eq!(
        snapshot.residence_usage,
        Some(HouseholdResidenceUsage {
            occupant_count: 3,
            occupant_capacity: 4,
            household_count: 1,
            household_capacity: 1,
        })
    );
    assert_ne!(
        snapshot.growth_status,
        PopulationGrowthStatus::NoEligibleCouple
    );
    assert!(
        snapshot.citizens.iter().any(|citizen| {
            citizen.life_stage == CitizenLifeStage::Child
                && citizen.parents == vec!["Aster".to_string(), "Bram".to_string()]
        }),
        "expected a spawned child linked to both parents, got {:?}",
        snapshot.citizens
    );
}

#[test]
fn family_growth_probe_surfaces_housing_blocker_from_overcrowded_home() {
    let mut probe = family_growth_probe(FamilyGrowthProbePreset::HousingBlocked);

    let snapshot = probe.snapshot();

    assert_eq!(
        snapshot.population,
        SettlementPopulationCounts {
            total: 3,
            adults: 2,
            children: 1,
            ..Default::default()
        }
    );
    assert_eq!(
        snapshot.growth_status,
        PopulationGrowthStatus::Blocked {
            household: probe.household(),
            blocker: PopulationGrowthBlocker::Housing,
        }
    );
    assert_eq!(
        snapshot.residence_usage,
        Some(HouseholdResidenceUsage {
            occupant_count: 3,
            occupant_capacity: 2,
            household_count: 1,
            household_capacity: 1,
        })
    );
}

#[test]
fn family_growth_probe_surfaces_food_blocker_when_edible_reserves_are_missing() {
    let mut probe = family_growth_probe(FamilyGrowthProbePreset::FoodBlocked);

    let snapshot = probe.snapshot();

    assert_eq!(
        snapshot.population,
        SettlementPopulationCounts {
            total: 2,
            adults: 2,
            children: 0,
            ..Default::default()
        }
    );
    assert_eq!(
        snapshot.growth_status,
        PopulationGrowthStatus::Blocked {
            household: probe.household(),
            blocker: PopulationGrowthBlocker::Food,
        }
    );
}

#[test]
fn family_growth_probe_matures_near_ready_children_into_adults() {
    let mut probe = family_growth_probe(FamilyGrowthProbePreset::NearMaturityChild);

    probe.run_maturation_window();
    let snapshot = probe.snapshot();

    assert_eq!(
        snapshot.population,
        SettlementPopulationCounts {
            total: 3,
            adults: 3,
            children: 0,
            ..Default::default()
        }
    );
    assert!(
        snapshot.citizens.iter().any(|citizen| {
            citizen.name == "Mina"
                && citizen.life_stage == CitizenLifeStage::Adult
                && citizen.capabilities
                    == CitizenCapabilities::for_life_stage(CitizenLifeStage::Adult)
                && citizen.parents == vec!["Aster".to_string(), "Bram".to_string()]
        }),
        "expected Mina to mature into an adult worker, got {:?}",
        snapshot.citizens
    );
}

#[test]
fn bootstrapped_birth_updates_population_food_pressure_and_ui_frame() {
    let mut app = bootstrapped_scenario_app(scenario_ids::GUIDED_OPENING);
    let baseline_food = collect_ui_frame_read_model_from_world(app.world_mut())
        .diagnostics
        .alert_context
        .map(|context| context.fetchable_food)
        .unwrap_or(0);

    let (settlement, household, spacious_hut) = {
        let world = app.world_mut();
        let settlement = player_settlement(world);
        let initial_status = world
            .get::<PopulationGrowthStatus>(settlement)
            .copied()
            .unwrap_or(PopulationGrowthStatus::NoEligibleCouple);
        let PopulationGrowthStatus::Blocked { household, blocker } = initial_status else {
            panic!("guided opening should start with a blocked household");
        };
        assert_eq!(blocker, PopulationGrowthBlocker::Housing);

        let spacious_hut = world
            .spawn((
                crate::gameplay::settlement::BuildingPlaceholderBundle::new(settlement),
                GridPosition::new(20, 20),
                ShelterCapacity {
                    occupant_capacity: 6,
                    household_capacity: 1,
                },
            ))
            .id();
        world
            .entity_mut(household)
            .insert(HouseholdResidence(spacious_hut));
        HouseholdFixtureBuilder::new(world, settlement).public_food_store("Supported Store", 50);
        (settlement, household, spacious_hut)
    };

    run_gameplay_loop_steps(&mut app, 2, Duration::from_secs(1));

    let before = collect_family_growth_snapshot(app.world_mut(), settlement, household);
    assert!(
        matches!(
            before.growth_status,
            PopulationGrowthStatus::Progressing { household: progressing, .. }
                if progressing == household
        ),
        "starter household should be progressing once housing and food are relieved, got {:?}",
        before.growth_status
    );
    let household_bits = before
        .citizens
        .iter()
        .find(|citizen| citizen.life_stage == CitizenLifeStage::Adult)
        .map(|citizen| citizen.household_bits)
        .expect("starter household should include adults");

    {
        let world = app.world_mut();
        let ready_growth_state = world
            .get::<HouseholdGrowthState>(household)
            .copied()
            .expect("spawned household should expose growth state")
            .with_elapsed(
                world
                    .get::<HouseholdGrowthState>(household)
                    .expect("starter household should expose growth state")
                    .birth_interval(),
            );
        world.entity_mut(household).insert(ready_growth_state);
    }

    run_gameplay_loop_steps(&mut app, 2, Duration::from_secs(1));

    let after = collect_family_growth_snapshot(app.world_mut(), settlement, household);
    let frame = collect_ui_frame_read_model_from_world(app.world_mut());

    assert_eq!(after.population.total, before.population.total + 1);
    assert_eq!(after.population.children, before.population.children + 1);
    assert_eq!(
        after.residence_usage.map(|usage| usage.occupant_count),
        before
            .residence_usage
            .map(|usage| usage.occupant_count.saturating_add(1))
    );
    assert!(
        after.citizens.iter().any(|citizen| {
            citizen.life_stage == CitizenLifeStage::Child
                && citizen.parents.len() == 2
                && citizen.household_bits == household_bits
        }),
        "expected a newborn child in the relieved starter household, got {:?}",
        after.citizens
    );
    assert_eq!(
        app.world()
            .get::<HouseholdResidence>(household)
            .map(|residence| residence.residence()),
        Some(spacious_hut)
    );
    assert_eq!(frame.diagnostics.population.total, after.population.total);
    assert_eq!(frame.diagnostics.population.adults, after.population.adults);
    assert_eq!(
        frame.diagnostics.population.children,
        after.population.children
    );
    assert_eq!(frame.diagnostics.growth_status, Some(after.growth_status));
    assert!(
        frame
            .diagnostics
            .stock
            .iter()
            .any(|entry| { entry.resource == test_id("dried_fish") && entry.fetchable_public > 0 }),
        "expected live food stock to remain visible in diagnostics, got {:?}",
        frame.diagnostics.stock
    );
    assert!(
        frame
            .diagnostics
            .alert_context
            .is_some_and(|context| context.fetchable_food > baseline_food)
    );
}

#[test]
fn bootstrapped_maturation_promotes_worker_capabilities_and_updates_ui_frame() {
    let mut app = bootstrapped_scenario_app(scenario_ids::GUIDED_OPENING);

    let (settlement, household) = {
        let world = app.world_mut();
        let settlement = player_settlement(world);
        let scenario = HouseholdFixtureBuilder::new(world, settlement).family_scenario(
            SettlementFamilyScenarioFixture::new(founding_couple_fixture(
                GridPosition::new(20, 20),
                4,
                game_hours(8),
                "Lyra",
                "Orin",
            ))
            .with_child(
                CitizenFixture::child("Mina", CitizenSex::Female).with_maturation(game_hours(1)),
            )
            .with_food_support("Supported Store", 15),
        );
        (settlement, scenario.household)
    };

    run_update_step(&mut app);

    let before = collect_family_growth_snapshot(app.world_mut(), settlement, household);

    run_gameplay_loop_steps(&mut app, 1, Duration::from_secs(1));

    let after = collect_family_growth_snapshot(app.world_mut(), settlement, household);
    let frame = collect_ui_frame_read_model_from_world(app.world_mut());
    let mina = after
        .citizens
        .iter()
        .find(|citizen| citizen.name == "Mina")
        .expect("Mina should still exist after maturation");

    assert_eq!(mina.life_stage, CitizenLifeStage::Adult);
    assert_eq!(
        mina.capabilities,
        CitizenCapabilities::for_life_stage(CitizenLifeStage::Adult)
    );
    assert_eq!(mina.parents, vec!["Lyra".to_string(), "Orin".to_string()]);
    assert_eq!(after.population.adults, before.population.adults + 1);
    assert_eq!(after.population.children + 1, before.population.children);
    assert_eq!(frame.diagnostics.population.total, after.population.total);
    assert_eq!(frame.diagnostics.population.adults, after.population.adults);
    assert_eq!(
        frame.diagnostics.population.children,
        after.population.children
    );
}

#[test]
fn bootstrapped_housing_relief_updates_growth_status_residence_usage_and_read_model() {
    let mut app = bootstrapped_scenario_app(scenario_ids::GUIDED_OPENING);

    let (settlement, household, spacious_hut) = {
        let world = app.world_mut();
        let settlement = player_settlement(world);
        let initial_status = world
            .get::<PopulationGrowthStatus>(settlement)
            .copied()
            .unwrap_or(PopulationGrowthStatus::NoEligibleCouple);
        let PopulationGrowthStatus::Blocked { household, blocker } = initial_status else {
            panic!("guided opening should start with a blocked household");
        };
        assert_eq!(blocker, PopulationGrowthBlocker::Housing);

        let spacious_hut = world
            .spawn((
                crate::gameplay::settlement::BuildingPlaceholderBundle::new(settlement),
                GridPosition::new(20, 20),
                ShelterCapacity {
                    occupant_capacity: 6,
                    household_capacity: 1,
                },
            ))
            .id();
        world
            .entity_mut(household)
            .insert(HouseholdResidence(spacious_hut));
        (settlement, household, spacious_hut)
    };

    run_gameplay_loop_steps(&mut app, 2, Duration::from_secs(1));

    let snapshot = collect_family_growth_snapshot(app.world_mut(), settlement, household);
    let frame = collect_ui_frame_read_model_from_world(app.world_mut());
    let updated_status = app
        .world()
        .get::<PopulationGrowthStatus>(settlement)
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
        "housing relief should clear the housing blocker, got {:?}",
        updated_status
    );
    assert_eq!(
        snapshot.residence_usage,
        Some(HouseholdResidenceUsage {
            occupant_count: 4,
            occupant_capacity: 6,
            household_count: 1,
            household_capacity: 1,
        })
    );
    assert_eq!(
        app.world()
            .get::<HouseholdResidence>(household)
            .map(|residence| residence.residence()),
        Some(spacious_hut)
    );
    let residents_in_household = app
        .world_mut()
        .query::<(&BelongsToSettlement, &BelongsToHousehold, &CitizenLifeStage)>()
        .iter(app.world())
        .filter(|(belongs_to, household_membership, life_stage)| {
            belongs_to.settlement() == settlement
                && household_membership.household() == household
                && **life_stage == CitizenLifeStage::Adult
        })
        .count();
    assert_eq!(residents_in_household, 4);
    assert_eq!(frame.diagnostics.growth_status, Some(updated_status));
    assert_eq!(
        frame.diagnostics.population.total,
        snapshot.population.total
    );
    assert_eq!(
        frame.diagnostics.population.adults,
        snapshot.population.adults
    );
    assert_eq!(
        frame.diagnostics.population.children,
        snapshot.population.children
    );
}
