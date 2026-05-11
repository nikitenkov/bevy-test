use super::*;

pub fn collect_household_and_family_invariant_violations(
    world: &mut World,
    violations: &mut Vec<String>,
) {
    collect_citizen_family_invariant_violations(world, violations);
    collect_household_membership_invariant_violations(world, violations);
    collect_household_residence_invariant_violations(world, violations);
}

fn collect_citizen_family_invariant_violations(world: &mut World, violations: &mut Vec<String>) {
    let citizens = {
        let mut query = world.query_filtered::<(
            Entity,
            &CitizenLifeStage,
            &CitizenCapabilities,
            Option<&CitizenFamily>,
        ), With<Citizen>>();
        query
            .iter(world)
            .map(|(entity, life_stage, capabilities, family)| {
                (entity, *life_stage, *capabilities, family.copied())
            })
            .collect::<Vec<_>>()
    };

    for (citizen, life_stage, capabilities, family) in citizens {
        if life_stage == CitizenLifeStage::Child
            && capabilities != CitizenCapabilities::for_life_stage(CitizenLifeStage::Child)
        {
            violations.push(format!(
                "child citizen {} retained adult-only capabilities {:?}",
                describe_entity(world, citizen),
                capabilities
            ));
        }

        let Some(family) = family else {
            continue;
        };

        if let Some(partner) = family.partner() {
            let Some(partner_family) = world.get::<CitizenFamily>(partner).copied() else {
                violations.push(format!(
                    "citizen {} references missing or non-citizen partner {partner:?}",
                    describe_entity(world, citizen)
                ));
                continue;
            };

            if partner_family.partner() != Some(citizen) {
                violations.push(format!(
                    "citizen {} has non-reciprocal partner link with {}",
                    describe_entity(world, citizen),
                    describe_entity(world, partner)
                ));
            }
        }

        if life_stage != CitizenLifeStage::Child {
            continue;
        }

        let parent_slots = family.parent_slots();
        if let [Some(first_parent), Some(second_parent)] = parent_slots
            && first_parent == second_parent
        {
            violations.push(format!(
                "child citizen {} duplicates parent slot {}",
                describe_entity(world, citizen),
                describe_entity(world, first_parent)
            ));
        }

        for parent in family.parents() {
            let Some(parent_stage) = world.get::<CitizenLifeStage>(parent).copied() else {
                violations.push(format!(
                    "child citizen {} references missing parent {parent:?}",
                    describe_entity(world, citizen)
                ));
                continue;
            };

            if parent_stage != CitizenLifeStage::Adult {
                violations.push(format!(
                    "child citizen {} references non-adult parent {}",
                    describe_entity(world, citizen),
                    describe_entity(world, parent)
                ));
            }
        }
    }
}

fn collect_household_membership_invariant_violations(
    world: &mut World,
    violations: &mut Vec<String>,
) {
    let citizens = {
        let mut query = world.query_filtered::<(Entity, &BelongsToHousehold), With<Citizen>>();
        query
            .iter(world)
            .map(|(entity, belongs_to)| (entity, belongs_to.household()))
            .collect::<Vec<_>>()
    };
    for (citizen, household) in citizens {
        let Some(members) = world.get::<HouseholdMembers>(household) else {
            violations.push(format!(
                "citizen {} belongs to household {} without HouseholdMembers",
                describe_entity(world, citizen),
                describe_entity(world, household)
            ));
            continue;
        };

        if !members.contains(citizen) {
            violations.push(format!(
                "citizen {} is missing from HouseholdMembers on {}",
                describe_entity(world, citizen),
                describe_entity(world, household)
            ));
        }
    }

    let households = {
        let mut query = world.query_filtered::<(Entity, &HouseholdMembers), With<Household>>();
        query
            .iter(world)
            .map(|(household, members)| (household, members.iter().collect::<Vec<_>>()))
            .collect::<Vec<_>>()
    };
    for (household, members) in households {
        for member in members {
            if world
                .get::<BelongsToHousehold>(member)
                .is_none_or(|belongs_to| belongs_to.household() != household)
            {
                violations.push(format!(
                    "household {} tracks member {} without matching BelongsToHousehold",
                    describe_entity(world, household),
                    describe_entity(world, member)
                ));
            }
        }
    }
}

fn collect_household_residence_invariant_violations(
    world: &mut World,
    violations: &mut Vec<String>,
) {
    let households = {
        let mut query = world.query_filtered::<(Entity, &HouseholdResidence), With<Household>>();
        query
            .iter(world)
            .map(|(household, residence)| (household, residence.residence()))
            .collect::<Vec<_>>()
    };
    for (household, residence) in households {
        let Some(resident_households) = world.get::<ResidentHouseholds>(residence) else {
            violations.push(format!(
                "household {} references residence {} without ResidentHouseholds",
                describe_entity(world, household),
                describe_entity(world, residence)
            ));
            continue;
        };

        if !resident_households.contains(household) {
            violations.push(format!(
                "household {} is missing from ResidentHouseholds on {}",
                describe_entity(world, household),
                describe_entity(world, residence)
            ));
        }
    }

    let residences = {
        let mut query = world.query_filtered::<(Entity, &ResidentHouseholds), With<Building>>();
        query
            .iter(world)
            .map(|(residence, households)| (residence, households.iter().collect::<Vec<_>>()))
            .collect::<Vec<_>>()
    };
    for (residence, households) in residences {
        for household in households {
            if world
                .get::<HouseholdResidence>(household)
                .is_none_or(|assigned| assigned.residence() != residence)
            {
                violations.push(format!(
                    "residence {} tracks household {} without matching HouseholdResidence",
                    describe_entity(world, residence),
                    describe_entity(world, household)
                ));
            }
        }
    }
}

#[cfg(test)]
fn collect_unhoused_citizen_violations(world: &mut World, violations: &mut Vec<String>) {
    let citizens = {
        let mut query = world.query_filtered::<(Entity, &BelongsToHousehold), With<Citizen>>();
        query
            .iter(world)
            .map(|(entity, belongs_to)| (entity, belongs_to.household()))
            .collect::<Vec<_>>()
    };

    for (citizen, household) in citizens {
        // Check if the household has a residence assignment
        if world.get::<HouseholdResidence>(household).is_none() {
            violations.push(format!(
                "citizen {} belongs to household {} with no assigned residence (unhoused)",
                describe_entity(world, citizen),
                describe_entity(world, household)
            ));
        }
    }
}

#[cfg(test)]
fn collect_overcrowded_household_violations(world: &mut World, violations: &mut Vec<String>) {
    let households_with_residence = {
        let mut query = world
            .query_filtered::<(Entity, &HouseholdResidence, &HouseholdMembers), With<Household>>();
        query
            .iter(world)
            .map(|(entity, residence, members)| {
                let member_count = members.iter().count();
                (entity, residence.residence(), member_count)
            })
            .collect::<Vec<_>>()
    };

    for (household, residence, member_count) in households_with_residence {
        // Get the shelter capacity of the residence
        if let Some(shelter_capacity) =
            world.get::<crate::gameplay::construction::components::ShelterCapacity>(residence)
        {
            let occupant_capacity = usize::from(shelter_capacity.occupant_capacity);

            if member_count > occupant_capacity {
                violations.push(format!(
                    "household {} is overcrowded: {} members in residence {} with capacity {}",
                    describe_entity(world, household),
                    member_count,
                    describe_entity(world, residence),
                    occupant_capacity
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::construction::components::ShelterCapacity;
    use crate::gameplay::settlement::{
        BuildingBundle, CitizenBundle, HouseholdBundle, SettlementBundle, SettlementId,
    };

    #[test]
    fn detects_unhoused_citizens() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(1), "UnhousedTest"))
            .id();
        let household = world.spawn(HouseholdBundle::new(settlement)).id();
        let citizen = world.spawn(CitizenBundle::new("Aster", settlement)).id();
        world
            .entity_mut(citizen)
            .insert(BelongsToHousehold(household));

        let mut violations = Vec::new();
        collect_unhoused_citizen_violations(&mut world, &mut violations);

        assert!(
            violations
                .iter()
                .any(|v| v.contains("unhoused") && v.contains("Aster")),
            "expected unhoused citizen violation, got {violations:?}"
        );
    }

    #[test]
    fn detects_overcrowded_households() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(2), "CrowdedTest"))
            .id();
        let residence = world
            .spawn((
                BuildingBundle::new(settlement, "hut"),
                ShelterCapacity {
                    occupant_capacity: 2,
                    household_capacity: 1,
                },
            ))
            .id();
        let household = world
            .spawn((
                HouseholdBundle::new(settlement),
                HouseholdResidence(residence),
            ))
            .id();

        // Add 4 citizens to the household (exceeding capacity of 2)
        for name in ["Aster", "Bram", "Cora", "Dane"] {
            let citizen = world.spawn(CitizenBundle::new(name, settlement)).id();
            world
                .entity_mut(citizen)
                .insert(BelongsToHousehold(household));
        }

        let mut violations = Vec::new();
        collect_overcrowded_household_violations(&mut world, &mut violations);

        assert!(
            violations.iter().any(|v| v.contains("overcrowded")
                && v.contains("4 members")
                && v.contains("capacity 2")),
            "expected overcrowded household violation, got {violations:?}"
        );
    }

    #[test]
    fn does_not_flag_properly_housed_citizens() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(3), "HousedTest"))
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
        let household = world
            .spawn((
                HouseholdBundle::new(settlement),
                HouseholdResidence(residence),
            ))
            .id();
        let citizen = world.spawn(CitizenBundle::new("Aster", settlement)).id();
        world
            .entity_mut(citizen)
            .insert(BelongsToHousehold(household));

        let mut violations = Vec::new();
        collect_unhoused_citizen_violations(&mut world, &mut violations);
        collect_overcrowded_household_violations(&mut world, &mut violations);

        assert!(
            violations.is_empty(),
            "expected no violations for properly housed citizen, got {violations:?}"
        );
    }
}
