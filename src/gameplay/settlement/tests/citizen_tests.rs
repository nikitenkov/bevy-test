use super::super::testing::settlement_population_counts;
use super::super::*;
use crate::prelude::*;

#[test]
fn citizens_reuse_the_shared_living_agent_foundation() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(3), "Outpost"))
        .id();
    let citizen = world.spawn(CitizenBundle::new("Settler", settlement)).id();
    let entity_ref = world.entity(citizen);

    assert_eq!(
        entity_ref.get::<BelongsToSettlement>(),
        Some(&BelongsToSettlement(settlement))
    );
    assert!(entity_ref.contains::<Citizen>());
    assert!(entity_ref.contains::<LivingAgent>());
    assert_eq!(
        entity_ref.get::<LivingMaturityStage>(),
        Some(&LivingMaturityStage::Adult)
    );
    assert!(entity_ref.contains::<Damageable>());
    assert!(entity_ref.contains::<Health>());
    assert!(entity_ref.contains::<Needs>());
    assert_eq!(
        entity_ref.get::<CitizenCapabilities>(),
        Some(&CitizenCapabilities::default())
    );
    assert_eq!(
        entity_ref.get::<CitizenFamily>(),
        Some(&CitizenFamily::default())
    );
}

#[test]
fn child_citizens_keep_living_agent_state_without_worker_capabilities() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(31), "Families"))
        .id();
    let child = world
        .spawn((
            CitizenBundle::new_with_life_stage("Mina", settlement, CitizenLifeStage::Child),
            ChildMaturation::default(),
        ))
        .id();

    let entity_ref = world.entity(child);

    assert!(entity_ref.contains::<LivingAgent>());
    assert_eq!(
        entity_ref.get::<LivingMaturityStage>(),
        Some(&LivingMaturityStage::Juvenile)
    );
    assert_eq!(
        entity_ref.get::<CitizenCapabilities>(),
        Some(&CitizenCapabilities::for_life_stage(
            CitizenLifeStage::Child
        ))
    );
    assert_eq!(
        entity_ref.get::<CitizenLifeStage>(),
        Some(&CitizenLifeStage::Child)
    );
    assert!(entity_ref.contains::<ChildMaturation>());
}

#[test]
fn child_maturation_uses_the_shared_living_maturation_timer() {
    let timer: ChildMaturation = LivingMaturationTimer::new(GameTimeDuration::from_hours(45))
        .with_elapsed(GameTimeDuration::from_hours(9));

    assert_eq!(timer.required(), GameTimeDuration::from_hours(45));
    assert_eq!(timer.accumulated(), GameTimeDuration::from_hours(9));
}

#[test]
fn settlement_population_counts_split_living_adults_and_children() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(32), "Counts"))
        .id();
    let adult = world.spawn(CitizenBundle::new("Aster", settlement)).id();
    let child = world
        .spawn((
            CitizenBundle::new_with_life_stage("Mina", settlement, CitizenLifeStage::Child),
            ChildMaturation::default(),
        ))
        .id();
    world.entity_mut(child).insert(LifeState::Alive);
    world.entity_mut(adult).insert(LifeState::Alive);
    let dead_child = world
        .spawn((
            CitizenBundle::new_with_life_stage("Tarn", settlement, CitizenLifeStage::Child),
            LifeState::Dead,
            ChildMaturation::default(),
        ))
        .id();
    assert!(world.entity(dead_child).contains::<Citizen>());

    assert_eq!(
        settlement_population_counts(&mut world, settlement),
        SettlementPopulationCounts {
            total: 2,
            adults: 1,
            children: 1,
            ..Default::default()
        }
    );
}

#[test]
fn citizen_family_tracks_partner_and_parent_links() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(43), "Families"))
        .id();
    let first_parent = world.spawn(CitizenBundle::new("Aster", settlement)).id();
    let second_parent = world.spawn(CitizenBundle::new("Bram", settlement)).id();
    let child = world
        .spawn((
            CitizenBundle::new_with_life_stage("Mina", settlement, CitizenLifeStage::Child),
            ChildMaturation::default(),
        ))
        .id();

    let mut first_parent_family = CitizenFamily::default();
    first_parent_family.set_partner(Some(second_parent));
    world.entity_mut(first_parent).insert(first_parent_family);

    let mut second_parent_family = CitizenFamily::default();
    second_parent_family.set_partner(Some(first_parent));
    world.entity_mut(second_parent).insert(second_parent_family);

    let mut child_family = CitizenFamily::default();
    child_family.set_parents([Some(first_parent), Some(second_parent)]);
    world.entity_mut(child).insert(child_family);

    assert_eq!(
        world
            .entity(first_parent)
            .get::<CitizenFamily>()
            .unwrap()
            .partner(),
        Some(second_parent)
    );
    assert_eq!(
        world
            .entity(child)
            .get::<CitizenFamily>()
            .unwrap()
            .parents()
            .collect::<Vec<_>>(),
        vec![first_parent, second_parent]
    );
}

#[test]
fn establishing_household_couple_syncs_household_membership_and_family_links() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(44), "Families"))
        .id();
    let first_household = world.spawn(HouseholdBundle::new(settlement)).id();
    let second_household = world.spawn(HouseholdBundle::new(settlement)).id();
    let first_parent = world.spawn(CitizenBundle::new("Aster", settlement)).id();
    let second_parent = world.spawn(CitizenBundle::new("Bram", settlement)).id();

    world
        .entity_mut(first_parent)
        .insert(BelongsToHousehold(first_household));
    world
        .entity_mut(second_parent)
        .insert(BelongsToHousehold(second_household));

    super::super::establish_household_couple(
        &mut world,
        first_household,
        first_parent,
        second_parent,
    );

    assert_eq!(
        world.get::<BelongsToHousehold>(second_parent),
        Some(&BelongsToHousehold(first_household))
    );
    assert_eq!(
        world
            .get::<CitizenFamily>(first_parent)
            .and_then(|family| family.partner()),
        Some(second_parent)
    );
    assert_eq!(
        world
            .get::<CitizenFamily>(second_parent)
            .and_then(|family| family.partner()),
        Some(first_parent)
    );
    assert_eq!(
        world
            .get::<HouseholdGrowthState>(first_household)
            .and_then(|growth| growth.couple()),
        Some(HouseholdCouple::new(first_parent, second_parent))
    );
}
