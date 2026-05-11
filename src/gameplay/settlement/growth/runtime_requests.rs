use crate::gameplay::ai::release_reservations;
use crate::gameplay::settlement::{
    dissolve_household_couple, establish_household_couple, establish_independent_household,
    spawn_household_child,
};
use crate::prelude::*;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettlementGrowthRuntimeRequestSet {
    AfterCoupleMaintenance,
    AfterBirths,
    AfterMaturation,
    AfterHouseholdFission,
    AfterPartnerFormation,
}

#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub enum SettlementGrowthRuntimeRequest {
    DissolveHouseholdCouple {
        household: Entity,
    },
    SpawnHouseholdChild {
        household: Entity,
        sex: CitizenSex,
    },
    MatureCitizen {
        citizen: Entity,
        held_reservations: Vec<Entity>,
    },
    RetryHouseholdFission {
        citizen: Entity,
    },
    EstablishIndependentHousehold {
        citizen: Entity,
        shelter: Entity,
    },
    ClearPartnerSeekingTimer {
        citizen: Entity,
    },
    EstablishHouseholdCouple {
        household: Entity,
        first_parent: Entity,
        second_parent: Entity,
    },
}

pub fn process_settlement_growth_runtime_requests(
    mut requests: ResMut<Messages<SettlementGrowthRuntimeRequest>>,
    mut commands: Commands,
) {
    let requests = requests.drain().collect::<Vec<_>>();
    if requests.is_empty() {
        return;
    }

    commands.queue(move |world: &mut World| {
        for request in requests {
            apply_settlement_growth_runtime_request(world, request);
        }
    });
}

fn apply_settlement_growth_runtime_request(
    world: &mut World,
    request: SettlementGrowthRuntimeRequest,
) {
    match request {
        SettlementGrowthRuntimeRequest::DissolveHouseholdCouple { household } => {
            let _ = dissolve_household_couple(world, household);
        }
        SettlementGrowthRuntimeRequest::SpawnHouseholdChild { household, sex } => {
            let _ = spawn_household_child(world, household, sex);
        }
        SettlementGrowthRuntimeRequest::MatureCitizen {
            citizen,
            held_reservations,
        } => {
            release_reservations(world, &held_reservations);
            world.entity_mut(citizen).insert((
                CitizenLifeStage::Adult,
                LivingMaturityStage::Adult,
                CitizenCapabilities::for_life_stage(CitizenLifeStage::Adult),
                CurrentIntention::Idle,
            ));
            world
                .entity_mut(citizen)
                .remove::<ChildMaturation>()
                .remove::<CurrentActivityPlan>()
                .remove::<MoveToTarget>()
                .remove::<NavigationRoute>();
        }
        SettlementGrowthRuntimeRequest::RetryHouseholdFission { citizen } => {
            world
                .entity_mut(citizen)
                .remove::<IndependenceTimer>()
                .insert(IndependenceRetryTimer::new(
                    super::super::DEFAULT_INDEPENDENCE_RETRY_DELAY,
                ));
        }
        SettlementGrowthRuntimeRequest::EstablishIndependentHousehold { citizen, shelter } => {
            let _ = establish_independent_household(world, citizen, shelter);
            world.entity_mut(citizen).remove::<IndependenceTimer>();
        }
        SettlementGrowthRuntimeRequest::ClearPartnerSeekingTimer { citizen } => {
            world.entity_mut(citizen).remove::<PartnerSeekingTimer>();
        }
        SettlementGrowthRuntimeRequest::EstablishHouseholdCouple {
            household,
            first_parent,
            second_parent,
        } => {
            establish_household_couple(world, household, first_parent, second_parent);
            world
                .entity_mut(first_parent)
                .remove::<PartnerSeekingTimer>();
            world
                .entity_mut(second_parent)
                .remove::<PartnerSeekingTimer>();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::settlement::{
        BuildingBundle, CitizenBundle, DEFAULT_INDEPENDENCE_RETRY_DELAY,
        DEFAULT_PARTNER_SEEKING_DELAY, HouseholdBundle, SettlementBundle, SettlementId,
    };
    use crate::gameplay::world::GameTimeDuration;

    fn test_world() -> (World, Entity) {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(501), "Village"))
            .id();
        (world, settlement)
    }

    fn spawn_shelter(world: &mut World, settlement: Entity, position: GridPosition) -> Entity {
        world
            .spawn((
                BuildingBundle::new(settlement, "hut"),
                ShelterCapacity {
                    occupant_capacity: 4,
                    household_capacity: 1,
                },
                position,
            ))
            .id()
    }

    fn spawn_household(world: &mut World, settlement: Entity, residence: Entity) -> Entity {
        world
            .spawn((
                HouseholdBundle::new(settlement),
                HouseholdResidence(residence),
            ))
            .id()
    }

    fn spawn_adult(world: &mut World, settlement: Entity, name: &str, sex: CitizenSex) -> Entity {
        world
            .spawn(CitizenBundle::new_with_details(
                name,
                settlement,
                CitizenLifeStage::Adult,
                sex,
            ))
            .id()
    }

    #[test]
    fn dissolve_household_couple_request_clears_partner_links() {
        let (mut world, settlement) = test_world();
        let residence = spawn_shelter(&mut world, settlement, GridPosition::new(3, 3));
        let household = spawn_household(&mut world, settlement, residence);
        let first_parent = spawn_adult(&mut world, settlement, "Aster", CitizenSex::Female);
        let second_parent = spawn_adult(&mut world, settlement, "Bram", CitizenSex::Male);
        establish_household_couple(&mut world, household, first_parent, second_parent);

        apply_settlement_growth_runtime_request(
            &mut world,
            SettlementGrowthRuntimeRequest::DissolveHouseholdCouple { household },
        );

        assert!(
            world
                .get::<HouseholdGrowthState>(household)
                .copied()
                .and_then(HouseholdGrowthState::couple)
                .is_none()
        );
        assert_eq!(
            world
                .get::<CitizenFamily>(first_parent)
                .copied()
                .and_then(CitizenFamily::partner),
            None
        );
        assert_eq!(
            world
                .get::<CitizenFamily>(second_parent)
                .copied()
                .and_then(CitizenFamily::partner),
            None
        );
    }

    #[test]
    fn spawn_household_child_request_creates_a_child_for_the_couple() {
        let (mut world, settlement) = test_world();
        let residence = spawn_shelter(&mut world, settlement, GridPosition::new(4, 4));
        let household = spawn_household(&mut world, settlement, residence);
        let first_parent = spawn_adult(&mut world, settlement, "Aster", CitizenSex::Female);
        let second_parent = spawn_adult(&mut world, settlement, "Bram", CitizenSex::Male);
        establish_household_couple(&mut world, household, first_parent, second_parent);

        apply_settlement_growth_runtime_request(
            &mut world,
            SettlementGrowthRuntimeRequest::SpawnHouseholdChild {
                household,
                sex: CitizenSex::Female,
            },
        );

        let children = world
            .query::<(&BelongsToHousehold, &CitizenLifeStage, &CitizenFamily)>()
            .iter(&world)
            .filter(|(belongs_to, life_stage, _family)| {
                belongs_to.household() == household && **life_stage == CitizenLifeStage::Child
            })
            .map(|(_, _, family)| *family)
            .collect::<Vec<_>>();

        assert_eq!(children.len(), 1);
        assert_eq!(
            children[0].parents().collect::<Vec<_>>(),
            vec![first_parent, second_parent]
        );
    }

    #[test]
    fn mature_citizen_request_promotes_the_child_and_clears_maturation() {
        let (mut world, settlement) = test_world();
        let citizen = world
            .spawn((
                CitizenBundle::new_with_details(
                    "Child",
                    settlement,
                    CitizenLifeStage::Child,
                    CitizenSex::Female,
                ),
                ChildMaturation::new(GameTimeDuration::from_hours(1)),
            ))
            .id();

        apply_settlement_growth_runtime_request(
            &mut world,
            SettlementGrowthRuntimeRequest::MatureCitizen {
                citizen,
                held_reservations: Vec::new(),
            },
        );

        assert_eq!(
            world.get::<CitizenLifeStage>(citizen),
            Some(&CitizenLifeStage::Adult)
        );
        assert_eq!(
            world.get::<LivingMaturityStage>(citizen),
            Some(&LivingMaturityStage::Adult)
        );
        assert_eq!(
            world.get::<CitizenCapabilities>(citizen),
            Some(&CitizenCapabilities::for_life_stage(
                CitizenLifeStage::Adult
            ))
        );
        assert_eq!(
            world.get::<CurrentIntention>(citizen),
            Some(&CurrentIntention::Idle)
        );
        assert!(world.get::<ChildMaturation>(citizen).is_none());
    }

    #[test]
    fn retry_household_fission_request_swaps_to_the_retry_timer() {
        let (mut world, settlement) = test_world();
        let citizen = spawn_adult(&mut world, settlement, "Aster", CitizenSex::Female);
        world
            .entity_mut(citizen)
            .insert(IndependenceTimer::new(GameTimeDuration::from_hours(1)));

        apply_settlement_growth_runtime_request(
            &mut world,
            SettlementGrowthRuntimeRequest::RetryHouseholdFission { citizen },
        );

        assert!(world.get::<IndependenceTimer>(citizen).is_none());
        assert_eq!(
            world.get::<IndependenceRetryTimer>(citizen),
            Some(&IndependenceRetryTimer::new(
                DEFAULT_INDEPENDENCE_RETRY_DELAY
            ))
        );
    }

    #[test]
    fn establish_independent_household_request_creates_the_new_household() {
        let (mut world, settlement) = test_world();
        let residence = spawn_shelter(&mut world, settlement, GridPosition::new(8, 8));
        let original_household = spawn_household(&mut world, settlement, residence);
        let citizen = spawn_adult(&mut world, settlement, "Aster", CitizenSex::Female);
        world.entity_mut(citizen).insert((
            BelongsToHousehold(original_household),
            IndependenceTimer::new(GameTimeDuration::from_hours(1)),
        ));

        apply_settlement_growth_runtime_request(
            &mut world,
            SettlementGrowthRuntimeRequest::EstablishIndependentHousehold {
                citizen,
                shelter: residence,
            },
        );

        let new_household = world
            .get::<BelongsToHousehold>(citizen)
            .expect("citizen should belong to the newly-established household")
            .household();
        assert_ne!(new_household, original_household);
        assert_eq!(
            world
                .get::<HouseholdResidence>(new_household)
                .copied()
                .map(HouseholdResidence::residence),
            Some(residence)
        );
        assert!(world.get::<IndependenceTimer>(citizen).is_none());
    }

    #[test]
    fn establish_household_couple_request_links_the_two_adults() {
        let (mut world, settlement) = test_world();
        let residence = spawn_shelter(&mut world, settlement, GridPosition::new(6, 6));
        let household = spawn_household(&mut world, settlement, residence);
        let first_parent = spawn_adult(&mut world, settlement, "Aster", CitizenSex::Female);
        let second_parent = spawn_adult(&mut world, settlement, "Bram", CitizenSex::Male);
        world
            .entity_mut(first_parent)
            .insert(PartnerSeekingTimer::new(DEFAULT_PARTNER_SEEKING_DELAY));
        world
            .entity_mut(second_parent)
            .insert(PartnerSeekingTimer::new(DEFAULT_PARTNER_SEEKING_DELAY));

        apply_settlement_growth_runtime_request(
            &mut world,
            SettlementGrowthRuntimeRequest::EstablishHouseholdCouple {
                household,
                first_parent,
                second_parent,
            },
        );

        assert_eq!(
            world
                .get::<CitizenFamily>(first_parent)
                .copied()
                .and_then(CitizenFamily::partner),
            Some(second_parent)
        );
        assert_eq!(
            world
                .get::<CitizenFamily>(second_parent)
                .copied()
                .and_then(CitizenFamily::partner),
            Some(first_parent)
        );
        assert_eq!(
            world
                .get::<BelongsToHousehold>(first_parent)
                .copied()
                .map(BelongsToHousehold::household),
            Some(household)
        );
        assert_eq!(
            world
                .get::<BelongsToHousehold>(second_parent)
                .copied()
                .map(BelongsToHousehold::household),
            Some(household)
        );
        assert!(world.get::<PartnerSeekingTimer>(first_parent).is_none());
        assert!(world.get::<PartnerSeekingTimer>(second_parent).is_none());
    }

    #[test]
    fn clear_partner_seeking_timer_request_removes_the_timer() {
        let (mut world, settlement) = test_world();
        let citizen = spawn_adult(&mut world, settlement, "Aster", CitizenSex::Female);
        world
            .entity_mut(citizen)
            .insert(PartnerSeekingTimer::new(DEFAULT_PARTNER_SEEKING_DELAY));

        apply_settlement_growth_runtime_request(
            &mut world,
            SettlementGrowthRuntimeRequest::ClearPartnerSeekingTimer { citizen },
        );

        assert!(world.get::<PartnerSeekingTimer>(citizen).is_none());
    }
}
