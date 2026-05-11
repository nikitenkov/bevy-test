use crate::gameplay::construction::components::{
    Enterable, PublicStorageCapacity, ShelterCapacity,
};
use crate::gameplay::construction::prelude::BuildingContentId;
use crate::gameplay::construction::runtime::capabilities::{
    enterable_capability_id, public_storage_capability_id, rest_spots_capability_id,
};
use crate::gameplay::economy::{
    Inventory, ResourceId, StorageAccess, authored_storage_access, storage_access_role_ids,
};
use crate::gameplay::settlement::{
    BelongsToHousehold, BelongsToSettlement, BuildingBundle, ChildMaturation, CitizenBundle,
    CitizenFamily, CitizenLifeStage, CitizenSex, HouseholdBundle, HouseholdCouple,
    HouseholdGrowthState, HouseholdResidence, ResidentHouseholds,
};
use crate::gameplay::world::GridPosition;
use crate::prelude::*;

#[cfg(test)]
use crate::gameplay::settlement::SettlementId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShelterFixture {
    content_id: BuildingContentId,
    position: GridPosition,
    occupant_capacity: u8,
    household_capacity: u8,
}

impl ShelterFixture {
    pub fn authored(
        content_id: impl Into<BuildingContentId>,
        position: GridPosition,
        occupant_capacity: u8,
        household_capacity: u8,
    ) -> Self {
        Self {
            content_id: content_id.into(),
            position,
            occupant_capacity,
            household_capacity,
        }
    }

    pub fn hut(position: GridPosition, occupant_capacity: u8, household_capacity: u8) -> Self {
        Self::authored("hut", position, occupant_capacity, household_capacity)
    }

    pub fn tent(position: GridPosition, occupant_capacity: u8, household_capacity: u8) -> Self {
        Self::authored("tent", position, occupant_capacity, household_capacity)
    }

    pub fn content_id(&self) -> &BuildingContentId {
        &self.content_id
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CitizenFixture<'a> {
    name: &'a str,
    life_stage: CitizenLifeStage,
    sex: CitizenSex,
    maturation: Option<GameTimeDuration>,
}

impl<'a> CitizenFixture<'a> {
    pub const fn adult(name: &'a str, sex: CitizenSex) -> Self {
        Self {
            name,
            life_stage: CitizenLifeStage::Adult,
            sex,
            maturation: None,
        }
    }

    pub const fn child(name: &'a str, sex: CitizenSex) -> Self {
        Self {
            name,
            life_stage: CitizenLifeStage::Child,
            sex,
            maturation: None,
        }
    }

    pub const fn with_maturation(mut self, maturation: GameTimeDuration) -> Self {
        self.maturation = Some(maturation);
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpawnedHouseholdFixture {
    pub residence: Entity,
    pub household: Entity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpawnedCitizenHousehold {
    pub residence: Entity,
    pub household: Entity,
    pub citizen: Entity,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoupledHouseholdFixture<'a> {
    pub residence: ShelterFixture,
    pub first_parent: CitizenFixture<'a>,
    pub second_parent: CitizenFixture<'a>,
    pub birth_interval: GameTimeDuration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpawnedCoupledHousehold {
    pub residence: Entity,
    pub household: Entity,
    pub first_parent: Entity,
    pub second_parent: Entity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoodStoreFixture<'a> {
    pub name: &'a str,
    pub edible_food: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettlementFamilyScenarioFixture<'a> {
    pub household: CoupledHouseholdFixture<'a>,
    pub child: Option<CitizenFixture<'a>>,
    pub food_store: Option<FoodStoreFixture<'a>>,
    pub empty_shelter: Option<ShelterFixture>,
}

impl<'a> SettlementFamilyScenarioFixture<'a> {
    pub fn new(household: CoupledHouseholdFixture<'a>) -> Self {
        Self {
            household,
            child: None,
            food_store: None,
            empty_shelter: None,
        }
    }

    pub fn with_child(mut self, child: CitizenFixture<'a>) -> Self {
        self.child = Some(child);
        self
    }

    pub fn with_food_support(mut self, name: &'a str, edible_food: u32) -> Self {
        self.food_store = Some(FoodStoreFixture { name, edible_food });
        self
    }

    pub fn with_empty_shelter(mut self, empty_shelter: ShelterFixture) -> Self {
        self.empty_shelter = Some(empty_shelter);
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpawnedSettlementFamilyScenario {
    pub residence: Entity,
    pub household: Entity,
    pub first_parent: Entity,
    pub second_parent: Entity,
    pub child: Option<Entity>,
    pub food_store: Option<Entity>,
    pub empty_shelter: Option<Entity>,
}

pub struct HouseholdFixtureBuilder<'w> {
    world: &'w mut World,
    settlement: Entity,
}

impl<'w> HouseholdFixtureBuilder<'w> {
    pub const fn new(world: &'w mut World, settlement: Entity) -> Self {
        Self { world, settlement }
    }

    pub fn shelter(&mut self, shelter: ShelterFixture) -> Entity {
        crate::gameplay::catalog::install_gameplay_catalogs(self.world)
            .expect("household shelter fixtures should install gameplay catalogs");
        let construction_catalog =
            self.world
                .resource::<crate::gameplay::construction::prelude::ConstructionCatalog>();
        let content_id = shelter.content_id().clone();
        let (public_storage, rest_spots, is_enterable) = {
            let shelter_definition =
                construction_catalog
                    .definition(&content_id)
                    .unwrap_or_else(|| {
                        panic!(
                            "household shelter fixtures should resolve the `{}` definition",
                            content_id.as_str()
                        )
                    });
            (
                shelter_definition
                    .try_capability(&public_storage_capability_id())
                    .unwrap_or_else(|_| {
                        panic!(
                            "household shelter fixtures should read `{}` public storage",
                            content_id.as_str()
                        )
                    })
                    .map(|storage| PublicStorageCapacity(storage.capacity)),
                shelter_definition
                    .try_capability(&rest_spots_capability_id())
                    .unwrap_or_else(|_| {
                        panic!(
                            "household shelter fixtures should read `{}` rest spots",
                            content_id.as_str()
                        )
                    })
                    .cloned(),
                shelter_definition.has_capability(&enterable_capability_id()),
            )
        };

        let mut shelter_entity = self.world.spawn((
            BuildingBundle::new(self.settlement, content_id),
            ShelterCapacity {
                occupant_capacity: shelter.occupant_capacity,
                household_capacity: shelter.household_capacity,
            },
            ResidentHouseholds::default(),
            shelter.position,
        ));
        if let Some(public_storage) = public_storage {
            shelter_entity.insert((
                public_storage,
                Inventory::default(),
                authored_storage_access(storage_access_role_ids::PUBLIC_STORAGE),
            ));
        }
        if let Some(rest_spots) = rest_spots {
            shelter_entity.insert(rest_spots);
        }
        if is_enterable {
            shelter_entity.insert(Enterable);
        }

        shelter_entity.id()
    }

    pub fn housed_household(&mut self, residence: ShelterFixture) -> SpawnedHouseholdFixture {
        let residence = self.shelter(residence);
        let household = self
            .world
            .spawn((
                HouseholdBundle::new(self.settlement),
                HouseholdResidence(residence),
            ))
            .id();

        SpawnedHouseholdFixture {
            residence,
            household,
        }
    }

    pub fn citizen(&mut self, citizen: CitizenFixture<'_>) -> Entity {
        let citizen_entity = self
            .world
            .spawn(CitizenBundle::new_with_details(
                citizen.name,
                self.settlement,
                citizen.life_stage,
                citizen.sex,
            ))
            .id();
        if let Some(maturation) = citizen.maturation {
            self.world
                .entity_mut(citizen_entity)
                .insert(ChildMaturation::new(maturation));
        }
        citizen_entity
    }

    pub fn single_citizen_household(
        &mut self,
        residence: ShelterFixture,
        citizen: CitizenFixture<'_>,
    ) -> SpawnedCitizenHousehold {
        let household = self.housed_household(residence);
        let citizen = self.citizen(citizen);
        self.world
            .entity_mut(citizen)
            .insert(BelongsToHousehold(household.household));

        SpawnedCitizenHousehold {
            residence: household.residence,
            household: household.household,
            citizen,
        }
    }

    pub fn coupled_household(
        &mut self,
        fixture: CoupledHouseholdFixture<'_>,
    ) -> SpawnedCoupledHousehold {
        let household = self.housed_household(fixture.residence);
        let first_parent = self.citizen(fixture.first_parent);
        let second_parent = self.citizen(fixture.second_parent);

        wire_household_couple(self.world, household.household, first_parent, second_parent);
        self.world.entity_mut(household.household).insert(
            HouseholdGrowthState::default()
                .with_couple(HouseholdCouple::new(first_parent, second_parent))
                .with_birth_interval(fixture.birth_interval),
        );

        SpawnedCoupledHousehold {
            residence: household.residence,
            household: household.household,
            first_parent,
            second_parent,
        }
    }

    pub fn child(
        &mut self,
        household: Entity,
        parents: [Entity; 2],
        child: CitizenFixture<'_>,
    ) -> Entity {
        let child = self.citizen(child);
        wire_household_child(self.world, household, child, parents);
        child
    }

    pub fn public_food_store(&mut self, name: &str, edible_food: u32) -> Entity {
        let mut inventory = Inventory::default();
        if edible_food > 0 {
            inventory.add_stable(ResourceId::from_authored_key("dried_fish"), edible_food);
        }

        self.world
            .spawn((
                Name::new(name.to_string()),
                BelongsToSettlement(self.settlement),
                inventory,
                StorageAccess::Public,
            ))
            .id()
    }

    pub fn family_scenario(
        &mut self,
        fixture: SettlementFamilyScenarioFixture<'_>,
    ) -> SpawnedSettlementFamilyScenario {
        let household = self.coupled_household(fixture.household);
        let child = fixture.child.map(|child| {
            self.child(
                household.household,
                [household.first_parent, household.second_parent],
                child,
            )
        });
        let food_store = fixture
            .food_store
            .map(|food_store| self.public_food_store(food_store.name, food_store.edible_food));
        let empty_shelter = fixture.empty_shelter.map(|shelter| self.shelter(shelter));

        SpawnedSettlementFamilyScenario {
            residence: household.residence,
            household: household.household,
            first_parent: household.first_parent,
            second_parent: household.second_parent,
            child,
            food_store,
            empty_shelter,
        }
    }
}

pub fn wire_household_couple(
    world: &mut World,
    household: Entity,
    parent_a: Entity,
    parent_b: Entity,
) {
    let mut first_parent_family = CitizenFamily::default();
    first_parent_family.set_partner(Some(parent_b));
    let mut second_parent_family = CitizenFamily::default();
    second_parent_family.set_partner(Some(parent_a));
    world
        .entity_mut(parent_a)
        .insert((BelongsToHousehold(household), first_parent_family));
    world
        .entity_mut(parent_b)
        .insert((BelongsToHousehold(household), second_parent_family));
}

pub fn wire_household_child(
    world: &mut World,
    household: Entity,
    child: Entity,
    parents: [Entity; 2],
) {
    let mut child_family = CitizenFamily::default();
    child_family.set_parents([Some(parents[0]), Some(parents[1])]);
    world
        .entity_mut(child)
        .insert((BelongsToHousehold(household), child_family));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::settlement::{
        ChildMaturation, HouseholdGrowthState, HouseholdResidence, ResidentHouseholds,
        SettlementBundle,
    };

    #[test]
    fn household_fixture_builder_spawns_family_scenario_with_child_food_and_empty_shelter() {
        let mut world = World::new();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(101), "Scenario"))
            .id();

        let scenario =
            {
                let mut fixtures = HouseholdFixtureBuilder::new(&mut world, settlement);
                fixtures.family_scenario(
                    SettlementFamilyScenarioFixture::new(CoupledHouseholdFixture {
                        residence: ShelterFixture::authored("hut", GridPosition::new(3, 3), 4, 1),
                        first_parent: CitizenFixture::adult("Aster", CitizenSex::Female),
                        second_parent: CitizenFixture::adult("Bram", CitizenSex::Male),
                        birth_interval: GameTimeDuration::from_hours(8),
                    })
                    .with_child(
                        CitizenFixture::child("Mina", CitizenSex::Female)
                            .with_maturation(GameTimeDuration::from_hours(4)),
                    )
                    .with_food_support("Supported Store", 50)
                    .with_empty_shelter(ShelterFixture::tent(GridPosition::new(7, 7), 3, 1)),
                )
            };

        let growth = world
            .get::<HouseholdGrowthState>(scenario.household)
            .expect("fixture should create household growth state");
        assert_eq!(
            growth.couple(),
            Some(HouseholdCouple::new(
                scenario.first_parent,
                scenario.second_parent
            ))
        );

        let child = scenario.child.expect("fixture should spawn child");
        assert_eq!(
            world.get::<BelongsToHousehold>(child),
            Some(&BelongsToHousehold(scenario.household))
        );
        assert_eq!(
            world
                .get::<CitizenFamily>(child)
                .expect("child should have family links")
                .parents()
                .collect::<Vec<_>>(),
            vec![scenario.first_parent, scenario.second_parent]
        );
        assert!(
            world.get::<ChildMaturation>(child).is_some(),
            "child fixture should carry maturation timer"
        );

        let food_store = scenario
            .food_store
            .expect("fixture should spawn food store");
        assert_eq!(
            world.get::<BelongsToSettlement>(food_store),
            Some(&BelongsToSettlement(settlement))
        );
        assert_eq!(
            world.get::<StorageAccess>(food_store),
            Some(&StorageAccess::Public)
        );

        let empty_shelter = scenario
            .empty_shelter
            .expect("fixture should spawn empty shelter");
        assert!(
            world
                .get::<ResidentHouseholds>(empty_shelter)
                .expect("fixture shelter should track resident households")
                .is_empty()
        );
        assert_eq!(
            world
                .get::<crate::gameplay::construction::components::Building>(empty_shelter)
                .expect("fixture shelter should carry authored building identity")
                .content_id(),
            &BuildingContentId::from("tent")
        );
        assert_eq!(
            world.get::<PublicStorageCapacity>(empty_shelter),
            Some(&PublicStorageCapacity(8))
        );
        assert!(world.get::<Enterable>(empty_shelter).is_some());
        assert_eq!(
            world.get::<HouseholdResidence>(scenario.household),
            Some(&HouseholdResidence(scenario.residence))
        );
    }
}
