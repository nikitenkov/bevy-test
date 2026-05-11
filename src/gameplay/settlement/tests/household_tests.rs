use bevy::ecs::system::RunSystemOnce;

use super::super::testing::{household_residence_usage, living_household_member_count};
use super::super::*;
use crate::gameplay::ai::AssignedRestSpot;
use crate::gameplay::construction::components::{RestSpotDefinition, RestSpotDefinitions};
use crate::prelude::*;

#[test]
fn household_membership_relationships_stay_explicit_and_synchronized() {
    let mut world = World::new();
    let (first_household, second_household, citizen) = {
        let mut graph = OwnershipGraphBuilder::new(&mut world, SettlementId::new(4), "Village");
        let first_household = graph.household();
        let second_household = graph.household();
        let citizen = graph.citizen("Aster");
        (first_household, second_household, citizen)
    };

    world
        .entity_mut(citizen)
        .insert(BelongsToHousehold(first_household));

    let first_members = world
        .entity(first_household)
        .get::<HouseholdMembers>()
        .unwrap();
    assert_eq!(first_members.len(), 1);
    assert!(first_members.contains(citizen));

    world
        .entity_mut(citizen)
        .insert(BelongsToHousehold(second_household));

    assert!(
        world
            .entity(first_household)
            .get::<HouseholdMembers>()
            .is_none_or(|members| !members.contains(citizen))
    );
    let second_members = world
        .entity(second_household)
        .get::<HouseholdMembers>()
        .unwrap();
    assert_eq!(second_members.iter().collect::<Vec<_>>(), vec![citizen]);
    assert_eq!(
        world.entity(citizen).get::<BelongsToHousehold>(),
        Some(&BelongsToHousehold(second_household))
    );
}

#[test]
fn household_residence_relationships_stay_explicit_and_synchronized() {
    let mut world = World::new();
    let (first_hut, second_hut, household) = {
        let mut graph = OwnershipGraphBuilder::new(&mut world, SettlementId::new(41), "Village");
        let first_hut = graph.building();
        let second_hut = graph.building();
        let household = graph.household();
        (first_hut, second_hut, household)
    };

    world.entity_mut(first_hut).insert(ShelterCapacity {
        occupant_capacity: 4,
        household_capacity: 1,
    });
    world.entity_mut(second_hut).insert(ShelterCapacity {
        occupant_capacity: 4,
        household_capacity: 1,
    });

    world
        .entity_mut(household)
        .insert(HouseholdResidence(first_hut));

    let first_residents = world.entity(first_hut).get::<ResidentHouseholds>().unwrap();
    assert_eq!(first_residents.iter().collect::<Vec<_>>(), vec![household]);

    world
        .entity_mut(household)
        .insert(HouseholdResidence(second_hut));

    assert!(
        world
            .entity(first_hut)
            .get::<ResidentHouseholds>()
            .is_none_or(|households| !households.contains(household))
    );
    let second_residents = world
        .entity(second_hut)
        .get::<ResidentHouseholds>()
        .unwrap();
    assert_eq!(second_residents.iter().collect::<Vec<_>>(), vec![household]);
    assert_eq!(
        world.entity(household).get::<HouseholdResidence>(),
        Some(&HouseholdResidence(second_hut))
    );
}

#[test]
fn household_residence_usage_counts_living_occupants_and_assigned_households() {
    let mut world = World::new();
    let (household, shelter, adult, child) = {
        let mut graph = OwnershipGraphBuilder::new(&mut world, SettlementId::new(42), "Village");
        let shelter = graph.building();
        let household = graph.household();
        let adult = graph.citizen("Aster");
        let child = graph.citizen("Mina");
        (household, shelter, adult, child)
    };

    world.entity_mut(shelter).insert(ShelterCapacity {
        occupant_capacity: 4,
        household_capacity: 1,
    });
    world
        .entity_mut(household)
        .insert(HouseholdResidence(shelter));
    world
        .entity_mut(adult)
        .insert(BelongsToHousehold(household));
    world.entity_mut(child).insert((
        BelongsToHousehold(household),
        CitizenLifeStage::Child,
        CitizenCapabilities::for_life_stage(CitizenLifeStage::Child),
        ChildMaturation::default(),
    ));

    assert_eq!(
        household_residence_usage(&mut world, household),
        Some(HouseholdResidenceUsage {
            occupant_count: 2,
            occupant_capacity: 4,
            household_count: 1,
            household_capacity: 1,
        })
    );

    world.entity_mut(child).insert(LifeState::Dead);

    assert_eq!(living_household_member_count(&mut world, household), 1);
}

#[test]
fn household_bed_assignments_follow_residence_capacity_and_reassignment() {
    let mut world = World::new();
    let (first_hut, second_hut, household, first_citizen, second_citizen) = {
        let mut graph = OwnershipGraphBuilder::new(&mut world, SettlementId::new(43), "Village");
        let first_hut = graph.building();
        let second_hut = graph.building();
        let household = graph.household();
        let first_citizen = graph.citizen("Aster");
        let second_citizen = graph.citizen("Mina");
        (
            first_hut,
            second_hut,
            household,
            first_citizen,
            second_citizen,
        )
    };

    world.entity_mut(first_hut).insert((
        ShelterCapacity {
            occupant_capacity: 4,
            household_capacity: 1,
        },
        RestSpotDefinitions::new([
            RestSpotDefinition {
                quality_multiplier: 1.1,
            },
            RestSpotDefinition {
                quality_multiplier: 1.25,
            },
        ]),
    ));
    world.entity_mut(second_hut).insert((
        ShelterCapacity {
            occupant_capacity: 4,
            household_capacity: 1,
        },
        RestSpotDefinitions::new([RestSpotDefinition {
            quality_multiplier: 1.2,
        }]),
    ));
    world
        .entity_mut(household)
        .insert(HouseholdResidence(first_hut));
    world
        .entity_mut(first_citizen)
        .insert(BelongsToHousehold(household));
    world
        .entity_mut(second_citizen)
        .insert(BelongsToHousehold(household));

    let _ = world.run_system_once(sync_household_bed_assignments);
    let (slot_zero_citizen, slot_one_citizen) =
        if first_citizen.to_bits() <= second_citizen.to_bits() {
            (first_citizen, second_citizen)
        } else {
            (second_citizen, first_citizen)
        };

    assert_eq!(
        world.get::<AssignedRestSpot>(slot_zero_citizen),
        Some(&AssignedRestSpot::new(first_hut, 0))
    );
    assert_eq!(
        world.get::<AssignedRestSpot>(slot_one_citizen),
        Some(&AssignedRestSpot::new(first_hut, 1))
    );

    world
        .entity_mut(household)
        .insert(HouseholdResidence(second_hut));
    let _ = world.run_system_once(sync_household_bed_assignments);

    assert_eq!(
        world.get::<AssignedRestSpot>(slot_zero_citizen),
        Some(&AssignedRestSpot::new(second_hut, 0))
    );
    assert!(
        world.get::<AssignedRestSpot>(slot_one_citizen).is_none(),
        "members without enough bed capacity should lose their stale assignment after reassignment"
    );

    world.entity_mut(second_hut).remove::<RestSpotDefinitions>();
    let _ = world.run_system_once(sync_household_bed_assignments);

    assert!(
        world.get::<AssignedRestSpot>(slot_zero_citizen).is_none(),
        "bed assignments should clear when the residence no longer exposes rest spots"
    );
}

#[test]
fn dissolving_household_couple_clears_partner_links_and_birth_progress() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(45), "Village"))
        .id();
    let household = world.spawn(HouseholdBundle::new(settlement)).id();
    let first_parent = world.spawn(CitizenBundle::new("Aster", settlement)).id();
    let second_parent = world.spawn(CitizenBundle::new("Bram", settlement)).id();

    super::super::establish_household_couple(&mut world, household, first_parent, second_parent);
    world.entity_mut(household).insert(
        HouseholdGrowthState::default()
            .with_couple(HouseholdCouple::new(first_parent, second_parent))
            .with_elapsed(GameTimeDuration::from_hours(24)),
    );

    let dissolved = super::super::dissolve_household_couple(&mut world, household);

    assert_eq!(
        dissolved,
        Some(HouseholdCouple::new(first_parent, second_parent))
    );
    assert_eq!(
        world
            .get::<CitizenFamily>(first_parent)
            .and_then(|family| family.partner()),
        None
    );
    assert_eq!(
        world
            .get::<CitizenFamily>(second_parent)
            .and_then(|family| family.partner()),
        None
    );
    let growth_state = world.get::<HouseholdGrowthState>(household).unwrap();
    assert_eq!(growth_state.couple(), None);
    assert!(growth_state.birth_progress().is_zero());
}

#[test]
fn spawning_household_child_assigns_parents_and_residence() {
    let mut world = World::new();
    let settlement = world
        .spawn((
            SettlementBundle::new(SettlementId::new(46), "Village"),
            GridPosition::new(1, 1),
        ))
        .id();
    let residence = world
        .spawn((
            BuildingBundle::new(settlement, "hut"),
            ShelterCapacity {
                occupant_capacity: 4,
                household_capacity: 1,
            },
            Enterable,
            GridPosition::new(3, 3),
        ))
        .id();
    let household = world.spawn(HouseholdBundle::new(settlement)).id();
    let first_parent = world.spawn(CitizenBundle::new("Aster", settlement)).id();
    let second_parent = world.spawn(CitizenBundle::new("Bram", settlement)).id();

    super::super::domain::assign_household_residence(&mut world, household, residence);
    super::super::establish_household_couple(&mut world, household, first_parent, second_parent);

    let child = super::super::spawn_household_child(&mut world, household, CitizenSex::Female)
        .expect("child should spawn");

    assert_eq!(
        world.get::<BelongsToHousehold>(child),
        Some(&BelongsToHousehold(household))
    );
    assert_eq!(
        world
            .get::<CitizenFamily>(child)
            .unwrap()
            .parents()
            .collect::<Vec<_>>(),
        vec![first_parent, second_parent]
    );
    assert_eq!(
        world.get::<InsideBuilding>(child),
        Some(&InsideBuilding(residence))
    );
}

#[test]
fn establishing_independent_household_moves_citizen_and_assigns_residence() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(47), "Village"))
        .id();
    let residence = world
        .spawn((
            BuildingBundle::new(settlement, "hut"),
            ShelterCapacity {
                occupant_capacity: 4,
                household_capacity: 1,
            },
        ))
        .id();
    let old_household = world.spawn(HouseholdBundle::new(settlement)).id();
    let citizen = world.spawn(CitizenBundle::new("Mina", settlement)).id();
    world
        .entity_mut(citizen)
        .insert(BelongsToHousehold(old_household));

    let new_household =
        super::super::establish_independent_household(&mut world, citizen, residence)
            .expect("household should be created");

    assert_eq!(
        world.get::<BelongsToHousehold>(citizen),
        Some(&BelongsToHousehold(new_household))
    );
    assert_eq!(
        world.get::<HouseholdResidence>(new_household),
        Some(&HouseholdResidence(residence))
    );
    assert_eq!(
        world
            .entity(residence)
            .get::<ResidentHouseholds>()
            .unwrap()
            .iter()
            .collect::<Vec<_>>(),
        vec![new_household]
    );
}
