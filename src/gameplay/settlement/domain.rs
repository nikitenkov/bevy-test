use super::deterministic_citizen_name;
use crate::gameplay::settlement::bundles::{CitizenBundle, HouseholdBundle};
use crate::prelude::*;

// Approved World seams in this module are tightly-scoped settlement mutation helpers, not scheduled Bevy systems.
pub fn assign_citizen_to_household(world: &mut World, citizen: Entity, household: Entity) {
    world
        .entity_mut(citizen)
        .insert(BelongsToHousehold(household));
}

pub fn assign_household_residence(world: &mut World, household: Entity, residence: Entity) {
    world
        .entity_mut(household)
        .insert(HouseholdResidence(residence));
}

pub fn set_citizen_parents(world: &mut World, citizen: Entity, parents: [Option<Entity>; 2]) {
    if let Some(mut family) = world.get_mut::<CitizenFamily>(citizen) {
        family.set_parents(parents);
    } else {
        let mut family = CitizenFamily::default();
        family.set_parents(parents);
        world.entity_mut(citizen).insert(family);
    }
}

pub fn establish_household_couple(
    world: &mut World,
    household: Entity,
    first_parent: Entity,
    second_parent: Entity,
) {
    assign_citizen_to_household(world, first_parent, household);
    assign_citizen_to_household(world, second_parent, household);
    set_partner(world, first_parent, Some(second_parent));
    set_partner(world, second_parent, Some(first_parent));

    let couple = HouseholdCouple::new(first_parent, second_parent);
    if let Some(mut growth_state) = world.get_mut::<HouseholdGrowthState>(household) {
        growth_state.set_couple(Some(couple));
    } else {
        world
            .entity_mut(household)
            .insert(HouseholdGrowthState::default().with_couple(couple));
    }
}

pub fn dissolve_household_couple(world: &mut World, household: Entity) -> Option<HouseholdCouple> {
    let growth_state = world.get::<HouseholdGrowthState>(household).copied()?;
    let couple = growth_state.couple()?;

    let mut next_growth = growth_state;
    next_growth.set_couple(None);
    next_growth.reset_progress();
    world.entity_mut(household).insert(next_growth);

    set_partner(world, couple.first_parent, None);
    set_partner(world, couple.second_parent, None);

    Some(couple)
}

pub fn spawn_household_child(
    world: &mut World,
    household: Entity,
    sex: CitizenSex,
) -> Option<Entity> {
    let settlement = world.get::<BelongsToSettlement>(household)?.settlement();
    let residence = world.get::<HouseholdResidence>(household)?.residence();
    let couple = world.get::<HouseholdGrowthState>(household)?.couple()?;
    let child_index = world
        .get::<HouseholdMembers>(household)
        .map_or(1, |members| members.len().saturating_add(1));
    let spawn_position = world
        .get::<GridPosition>(residence)
        .copied()
        .or_else(|| world.get::<GridPosition>(settlement).copied())?;
    let residence_is_enterable = world.get::<Enterable>(residence).is_some();

    let child = world
        .spawn((
            CitizenBundle::new_with_details(
                deterministic_citizen_name(household, child_index),
                settlement,
                CitizenLifeStage::Child,
                sex,
            ),
            BelongsToHousehold(household),
            spawn_position,
            ChildMaturation::new(super::DEFAULT_CHILD_MATURATION_DURATION),
        ))
        .id();
    if residence_is_enterable {
        world.entity_mut(child).insert(InsideBuilding(residence));
    }
    set_citizen_parents(
        world,
        child,
        [Some(couple.first_parent), Some(couple.second_parent)],
    );

    Some(child)
}

pub fn establish_independent_household(
    world: &mut World,
    citizen: Entity,
    residence: Entity,
) -> Option<Entity> {
    let settlement = world.get::<BelongsToSettlement>(citizen)?.settlement();
    let new_household = world.spawn(HouseholdBundle::new(settlement)).id();

    assign_household_residence(world, new_household, residence);
    assign_citizen_to_household(world, citizen, new_household);
    set_partner(world, citizen, None);

    Some(new_household)
}

fn set_partner(world: &mut World, citizen: Entity, partner: Option<Entity>) {
    if let Some(mut family) = world.get_mut::<CitizenFamily>(citizen) {
        family.set_partner(partner);
    } else {
        let mut family = CitizenFamily::default();
        family.set_partner(partner);
        world.entity_mut(citizen).insert(family);
    }
}
