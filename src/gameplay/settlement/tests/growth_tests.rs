use std::time::Duration;

use super::super::testing::{derive_population_growth_status, settlement_population_counts};
use super::super::*;
use crate::gameplay::ai::AssignedRestSpot;
use crate::gameplay::construction::catalog::AuthoredBuildingCapabilityAsset;
use crate::gameplay::construction::workstation::{
    WorkstationBuffers, WorkstationWorkbenchAssignment, WorkstationWorkbenchLifecycle,
    WorkstationWorkbenchState,
};
use crate::gameplay::construction::{
    AuthoredConstructionDefinitionBuilder, insert_authored_test_construction_catalog,
    install_workstation_buffer_entities, install_workstation_storage_entities,
    workstation_buffer_entities,
};
use crate::gameplay::testing::family_growth::{
    FamilyGrowthHouseholdSpec, FamilyGrowthProbe, FamilyGrowthScenarioSpec,
    SingleCitizenHouseholdFixture,
};
use crate::gameplay::testing::fixtures::{
    CitizenFixture, CoupledHouseholdFixture, HouseholdFixtureBuilder,
    SettlementFamilyScenarioFixture, ShelterFixture,
};
use crate::gameplay::testing::harness::ScheduledAppBuilder;
use crate::gameplay::world::GameTimeDuration;
use crate::prelude::*;

fn game_hours(real_secs: u64) -> GameTimeDuration {
    GameTimeDuration::from_hours((real_secs * 4) as u32)
}

fn founding_couple_fixture(
    occupant_capacity: u8,
    birth_interval: GameTimeDuration,
) -> CoupledHouseholdFixture<'static> {
    CoupledHouseholdFixture {
        residence: ShelterFixture::authored("hut", GridPosition::new(3, 3), occupant_capacity, 1),
        first_parent: CitizenFixture::adult("Aster", CitizenSex::Female),
        second_parent: CitizenFixture::adult("Bram", CitizenSex::Male),
        birth_interval,
    }
}

fn single_adult_household(
    citizen_name: &'static str,
    sex: CitizenSex,
    position: GridPosition,
) -> FamilyGrowthHouseholdSpec<'static> {
    FamilyGrowthHouseholdSpec::SingleCitizen(SingleCitizenHouseholdFixture {
        residence: ShelterFixture::authored("hut", position, 4, 1),
        citizen: CitizenFixture::adult(citizen_name, sex),
    })
}

fn install_growth_food_projection_resources(world: &mut World) -> ResourceCatalog {
    crate::gameplay::economy::test_support::FoodSecurityTestContext::from_authored_assets()
        .install(world)
}

fn authored_capability_payload(id: &str, payload: &str) -> AuthoredBuildingCapabilityAsset {
    AuthoredBuildingCapabilityAsset {
        id: id.to_string(),
        payload: Some(ron::de::from_str(payload).expect("test capability payload should parse")),
    }
}

fn spawn_growth_food_workstation(
    world: &mut World,
    settlement: Entity,
    output_entries: &[(ResourceId, u32)],
    ready_to_unload_entries: &[&[(ResourceId, u32)]],
) -> Entity {
    let workstation = world
        .spawn((
            BuildingBundle::new(settlement, "campfire"),
            WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: ready_to_unload_entries.len().max(1) as u8,
                input_buffer_capacity: 4,
                output_buffer_capacity: 24,
            },
        ))
        .id();
    install_workstation_buffer_entities(
        world,
        workstation,
        Some(BelongsToSettlement(settlement)),
        WorkstationBuffers::default(),
    );
    {
        let output = workstation_buffer_entities(world, workstation)
            .expect("growth workstation should expose buffers")
            .output();
        let mut inventory = world
            .get_mut::<Inventory>(output)
            .expect("growth workstation output buffer should exist");
        for (resource, amount) in output_entries {
            inventory.add_stable(*resource, *amount);
        }
    }
    if !ready_to_unload_entries.is_empty() {
        let states = ready_to_unload_entries
            .iter()
            .map(|entries| {
                let mut inventory = Inventory::default();
                for (resource, amount) in *entries {
                    inventory.add_stable(*resource, *amount);
                }
                WorkstationWorkbenchState {
                    lifecycle: WorkstationWorkbenchLifecycle::ReadyToUnload,
                    assignment: Some(WorkstationWorkbenchAssignment {
                        recipe: crate::gameplay::crafting::COOK_FISH,
                    }),
                    inventory,
                    unattended_process: None,
                }
            })
            .collect::<Vec<_>>();
        let _ = install_workstation_storage_entities(
            world,
            workstation,
            Some(BelongsToSettlement(settlement)),
            WorkstationBuffers::default(),
            states,
        );
    }

    workstation
}

fn install_rest_spot_hut_catalog(world: &mut World, spot_qualities: &[f32]) {
    insert_authored_test_construction_catalog(
        world,
        [
            AuthoredConstructionDefinitionBuilder::new("rest_spot_hut", "Rest Spot Hut")
                .with_placeholder_family("rest_spot_hut")
                .with_enterable()
                .with_capability(authored_capability_payload(
                    "shelter",
                    "(occupant_capacity: 4, household_capacity: 1)",
                ))
                .with_rest_spots(spot_qualities)
                .with_material_cost("sticks", 12)
                .build(),
        ],
    );
}

#[test]
fn population_growth_status_reports_no_eligible_couple_when_family_links_are_missing() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(51), "Village"))
        .id();
    let parent_a = world.spawn(CitizenBundle::new("Aster", settlement)).id();
    let parent_b = world.spawn(CitizenBundle::new("Bram", settlement)).id();
    let home = world
        .spawn((
            BuildingBundle::new(settlement, "hut"),
            ShelterCapacity {
                occupant_capacity: 4,
                household_capacity: 1,
            },
            GridPosition::new(3, 3),
        ))
        .id();
    let household = world
        .spawn((HouseholdBundle::new(settlement), HouseholdResidence(home)))
        .id();
    world.entity_mut(household).insert(
        HouseholdGrowthState::default().with_couple(HouseholdCouple::new(parent_a, parent_b)),
    );
    world
        .entity_mut(parent_a)
        .insert(BelongsToHousehold(household));
    world
        .entity_mut(parent_b)
        .insert(BelongsToHousehold(household));

    let catalog = test_resource_catalog();
    assert_eq!(
        derive_population_growth_status(&mut world, settlement, &catalog),
        PopulationGrowthStatus::NoEligibleCouple
    );
}

fn population_growth_blocker_world(
    settlement_id: SettlementId,
    name: &str,
    occupant_capacity: u8,
    with_food: bool,
) -> (World, Entity, Entity) {
    let mut world = World::new();
    let settlement = world.spawn(SettlementBundle::new(settlement_id, name)).id();
    let household = {
        let mut fixtures = HouseholdFixtureBuilder::new(&mut world, settlement);
        let scenario = if with_food {
            SettlementFamilyScenarioFixture::new(founding_couple_fixture(
                occupant_capacity,
                GameTimeDuration::from_hours(0),
            ))
            .with_food_support("Supported Store", 15)
        } else {
            SettlementFamilyScenarioFixture::new(founding_couple_fixture(
                occupant_capacity,
                GameTimeDuration::from_hours(0),
            ))
        };
        fixtures.family_scenario(scenario).household
    };

    (world, settlement, household)
}

#[test]
fn population_growth_status_reports_housing_blocker() {
    let (mut world, settlement, household) =
        population_growth_blocker_world(SettlementId::new(52), "Housing", 2, true);

    let catalog = test_resource_catalog();
    assert_eq!(
        derive_population_growth_status(&mut world, settlement, &catalog),
        PopulationGrowthStatus::Blocked {
            household,
            blocker: PopulationGrowthBlocker::Housing,
        }
    );
}

#[test]
fn population_growth_status_reports_food_blocker() {
    let (mut world, settlement, household) =
        population_growth_blocker_world(SettlementId::new(53), "Food", 4, false);

    let catalog = test_resource_catalog();
    assert_eq!(
        derive_population_growth_status(&mut world, settlement, &catalog),
        PopulationGrowthStatus::Blocked {
            household,
            blocker: PopulationGrowthBlocker::Food,
        }
    );
}

#[test]
fn population_growth_status_uses_birth_reserve_days_for_food_gating() {
    let (mut world, settlement, household) =
        population_growth_blocker_world(SettlementId::new(54), "Birth Reserve Override", 4, false);
    let mut targets = world
        .get_mut::<SettlementResourceTargets>(settlement)
        .expect("settlement should have resource targets");
    targets.set_birth_reserve_days(0);
    assert_eq!(targets.reserve_days(), DEFAULT_SETTLEMENT_RESERVE_DAYS);

    let catalog = test_resource_catalog();
    assert!(
        matches!(
            derive_population_growth_status(&mut world, settlement, &catalog),
            PopulationGrowthStatus::Progressing {
                household: progressing_household,
                ..
            } if progressing_household == household
        ),
        "birth gating should honor birth_reserve_days independently from reserve_days"
    );
}

#[test]
fn population_growth_status_does_not_count_emergency_barley_as_birth_food_support() {
    let (mut world, settlement, household) =
        population_growth_blocker_world(SettlementId::new(541), "Emergency Only", 4, false);
    let mut barley_inventory = Inventory::default();
    barley_inventory.add_at_time(
        test_id("barley_sheaf"),
        15,
        GameTime::default(),
        &GameTimeConfig::default(),
    );
    world.spawn((
        BelongsToSettlement(settlement),
        barley_inventory,
        StorageAccess::Public,
    ));

    let catalog = test_resource_catalog();
    assert_eq!(
        derive_population_growth_status(&mut world, settlement, &catalog),
        PopulationGrowthStatus::Blocked {
            household,
            blocker: PopulationGrowthBlocker::Food,
        }
    );
}

#[test]
fn population_growth_status_allows_sufficient_dried_food_support() {
    let (mut world, settlement, household) =
        population_growth_blocker_world(SettlementId::new(542), "Dried Support", 4, false);
    let food_security =
        crate::gameplay::economy::test_support::FoodSecurityTestContext::from_authored_assets();
    food_security.seed_ready_food(&mut world, settlement, test_id("dried_fish"), 20);

    let catalog = test_resource_catalog();
    assert!(
        matches!(
            derive_population_growth_status(&mut world, settlement, &catalog),
            PopulationGrowthStatus::Progressing {
                household: progressing_household,
                ..
            } if progressing_household == household
        ),
        "dried fish should satisfy the shared birth-food gate"
    );
}

#[test]
fn population_growth_status_blocks_stranded_output_only_food_support() {
    let (mut world, settlement, household) =
        population_growth_blocker_world(SettlementId::new(5421), "Output Only", 4, false);
    let catalog = install_growth_food_projection_resources(&mut world);
    let _ =
        spawn_growth_food_workstation(&mut world, settlement, &[(test_id("cooked_fish"), 20)], &[]);

    assert_eq!(
        derive_population_growth_status(&mut world, settlement, &catalog),
        PopulationGrowthStatus::Blocked {
            household,
            blocker: PopulationGrowthBlocker::Food,
        }
    );
}

#[test]
fn population_growth_status_blocks_pending_ready_to_unload_food_support() {
    let (mut world, settlement, household) =
        population_growth_blocker_world(SettlementId::new(5422), "Pending Unload", 4, false);
    let catalog = install_growth_food_projection_resources(&mut world);
    let _ = spawn_growth_food_workstation(
        &mut world,
        settlement,
        &[],
        &[&[(test_id("dried_fish"), 20)]],
    );

    assert_eq!(
        derive_population_growth_status(&mut world, settlement, &catalog),
        PopulationGrowthStatus::Blocked {
            household,
            blocker: PopulationGrowthBlocker::Food,
        }
    );
}

#[test]
fn population_growth_status_allows_practical_grain_potential() {
    let (mut world, settlement, household) =
        population_growth_blocker_world(SettlementId::new(543), "Practical Grain", 4, false);
    let food_security =
        crate::gameplay::economy::test_support::FoodSecurityTestContext::from_authored_assets();
    let catalog = install_growth_food_projection_resources(&mut world);
    food_security.seed_stable_raw_food(&mut world, settlement, test_id("barley_grain"), 16);
    food_security.grant_unlock(&mut world, settlement, FOOD_PREPARATION);
    food_security.grant_unlock(&mut world, settlement, GRAIN_PREPARATION);
    food_security.build_workstation(&mut world, settlement, "campfire");

    assert!(
        matches!(
            derive_population_growth_status(&mut world, settlement, &catalog),
            PopulationGrowthStatus::Progressing {
                household: progressing_household,
                ..
            } if progressing_household == household
        ),
        "practical grain conversion should satisfy the shared birth-food gate"
    );
}

#[test]
fn population_growth_status_blocks_theoretical_or_protected_grain_potential() {
    let (mut theoretical_world, theoretical_settlement, theoretical_household) =
        population_growth_blocker_world(SettlementId::new(544), "Locked Grain", 4, false);
    let food_security =
        crate::gameplay::economy::test_support::FoodSecurityTestContext::from_authored_assets();
    let theoretical_catalog = install_growth_food_projection_resources(&mut theoretical_world);
    food_security.seed_stable_raw_food(
        &mut theoretical_world,
        theoretical_settlement,
        test_id("barley_grain"),
        16,
    );
    food_security.grant_unlock(
        &mut theoretical_world,
        theoretical_settlement,
        FOOD_PREPARATION,
    );
    food_security.build_workstation(&mut theoretical_world, theoretical_settlement, "campfire");

    assert_eq!(
        derive_population_growth_status(
            &mut theoretical_world,
            theoretical_settlement,
            &theoretical_catalog,
        ),
        PopulationGrowthStatus::Blocked {
            household: theoretical_household,
            blocker: PopulationGrowthBlocker::Food,
        }
    );

    let (mut protected_world, protected_settlement, protected_household) =
        population_growth_blocker_world(SettlementId::new(545), "Protected Grain", 4, false);
    let protected_catalog = install_growth_food_projection_resources(&mut protected_world);
    food_security.grant_unlock(&mut protected_world, protected_settlement, FOOD_PREPARATION);
    food_security.grant_unlock(
        &mut protected_world,
        protected_settlement,
        GRAIN_PREPARATION,
    );
    food_security.build_workstation(&mut protected_world, protected_settlement, "campfire");
    food_security.protect_barley_seed_stock(
        &mut protected_world,
        protected_settlement,
        20,
        GridPosition::new(2, 2),
        5,
    );

    assert_eq!(
        derive_population_growth_status(
            &mut protected_world,
            protected_settlement,
            &protected_catalog
        ),
        PopulationGrowthStatus::Blocked {
            household: protected_household,
            blocker: PopulationGrowthBlocker::Food,
        }
    );
}

#[test]
fn eligible_household_birth_progress_spawns_one_child_in_the_parents_household() {
    let mut harness = ScheduledAppBuilder::new()
        .with_plugins(SettlementPlugin)
        .build_harness();

    let (settlement, household, parent_a, parent_b) = {
        let world = harness.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(54), "Village"))
            .id();
        let scenario = HouseholdFixtureBuilder::new(world, settlement).family_scenario(
            SettlementFamilyScenarioFixture::new(founding_couple_fixture(4, game_hours(2)))
                .with_food_support("Supported Store", 15),
        );
        (
            settlement,
            scenario.household,
            scenario.first_parent,
            scenario.second_parent,
        )
    };

    harness.run_fixed_steps(2, Duration::from_secs(1));

    let world = harness.world_mut();
    let children = world
        .query::<(
            Entity,
            &BelongsToHousehold,
            &CitizenLifeStage,
            &CitizenFamily,
        )>()
        .iter(world)
        .filter(|(_entity, belongs_to, life_stage, _family)| {
            belongs_to.household() == household && **life_stage == CitizenLifeStage::Child
        })
        .map(|(entity, _belongs_to, _life_stage, family)| (entity, *family))
        .collect::<Vec<_>>();
    assert_eq!(children.len(), 1);
    assert_eq!(
        children[0].1.parents().collect::<Vec<_>>(),
        vec![parent_a, parent_b]
    );
    assert_eq!(
        settlement_population_counts(world, settlement),
        SettlementPopulationCounts {
            total: 3,
            adults: 2,
            children: 1,
            ..Default::default()
        }
    );
    assert_eq!(
        world
            .get::<HouseholdGrowthState>(household)
            .unwrap()
            .birth_progress()
            .as_hours(),
        0
    );
}

#[test]
fn newborn_child_spawns_inside_enterable_residence() {
    use crate::gameplay::ai::InsideBuilding;
    use crate::gameplay::construction::ConstructionPlugin;

    let mut harness = ScheduledAppBuilder::new()
        .with_plugins((SettlementPlugin, ConstructionPlugin))
        .build_harness();

    let (_settlement, household, home) = {
        let world = harness.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(56), "Village"))
            .id();
        let scenario = HouseholdFixtureBuilder::new(world, settlement).family_scenario(
            SettlementFamilyScenarioFixture::new(founding_couple_fixture(4, game_hours(2)))
                .with_food_support("Supported Store", 15),
        );
        (settlement, scenario.household, scenario.residence)
    };

    // Run an update to allow building definition sync to add Enterable
    harness.run_updates(1);

    // Verify Enterable was added
    {
        let world = harness.world_mut();
        assert!(
            world.get::<Enterable>(home).is_some(),
            "home should be enterable"
        );
    }

    harness.run_fixed_steps(2, Duration::from_secs(1));

    let world = harness.world_mut();
    let children: Vec<Entity> = world
        .query::<(Entity, &BelongsToHousehold, &CitizenLifeStage)>()
        .iter(world)
        .filter(|(_entity, belongs_to, life_stage)| {
            belongs_to.household() == household && **life_stage == CitizenLifeStage::Child
        })
        .map(|(entity, _, _)| entity)
        .collect();
    assert_eq!(children.len(), 1);

    let child = children[0];
    // Child should be inside the residence building
    let inside = world.get::<InsideBuilding>(child);
    assert!(
        inside.is_some(),
        "child should have InsideBuilding component"
    );
    assert_eq!(
        inside.unwrap().building(),
        home,
        "child should be inside the residence"
    );
}

#[test]
fn newborn_child_spawns_outside_non_enterable_residence() {
    use crate::gameplay::ai::InsideBuilding;
    use crate::gameplay::construction::ConstructionPlugin;
    use crate::gameplay::construction::components::Enterable;

    let mut harness = ScheduledAppBuilder::new()
        .with_plugins((SettlementPlugin, ConstructionPlugin))
        .build_harness();

    let (_settlement, household, _non_enterable_home) = {
        let world = harness.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(57), "Village"))
            .id();
        let scenario = HouseholdFixtureBuilder::new(world, settlement).family_scenario(
            SettlementFamilyScenarioFixture::new(founding_couple_fixture(4, game_hours(2)))
                .with_food_support("Supported Store", 15),
        );
        let home = scenario.residence;

        // Manually remove Enterable to simulate non-enterable residence
        world.entity_mut(home).remove::<Enterable>();

        (settlement, scenario.household, home)
    };

    harness.run_fixed_steps(2, Duration::from_secs(1));

    let world = harness.world_mut();
    let children: Vec<Entity> = world
        .query::<(Entity, &BelongsToHousehold, &CitizenLifeStage)>()
        .iter(world)
        .filter(|(_entity, belongs_to, life_stage)| {
            belongs_to.household() == household && **life_stage == CitizenLifeStage::Child
        })
        .map(|(entity, _, _)| entity)
        .collect();
    assert_eq!(children.len(), 1);

    let child = children[0];
    // Child should NOT be inside a building since residence is not enterable
    let inside = world.get::<InsideBuilding>(child);
    assert!(
        inside.is_none(),
        "child should NOT have InsideBuilding when residence is not enterable"
    );
}

#[test]
fn child_maturation_promotes_workers_without_stranding_ai_state() {
    let mut harness = ScheduledAppBuilder::new()
        .with_plugins(SettlementPlugin)
        .build_harness();

    let (settlement, household, child, reservation) = {
        let world = harness.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(55), "Village"))
            .id();
        let scenario = HouseholdFixtureBuilder::new(world, settlement).family_scenario(
            SettlementFamilyScenarioFixture::new(founding_couple_fixture(4, game_hours(8)))
                .with_child(
                    CitizenFixture::child("Mina", CitizenSex::Female)
                        .with_maturation(game_hours(1)),
                ),
        );
        let household = scenario.household;
        let child = scenario.child.expect("fixture should spawn child");
        world.entity_mut(child).insert((
            CurrentActivityPlan::new(
                ActivityPlanOwner::Need(need_ids::THIRST),
                vec![ActivityPrimitive::instant(Drink {
                    need: need_ids::THIRST,
                    relief: 70.0,
                })],
            ),
            MoveToTarget::new(GridRect::new(1, 1, 1, 1)),
        ));
        let reservation = world
            .spawn((
                Name::new("Held food"),
                HeldByReservationOwner(child),
                BelongsToSettlement(settlement),
            ))
            .id();
        (settlement, household, child, reservation)
    };

    harness.run_fixed_step(Duration::from_secs(1));

    let world = harness.world_mut();
    let child_ref = world.entity(child);
    assert_eq!(
        child_ref.get::<CitizenLifeStage>(),
        Some(&CitizenLifeStage::Adult)
    );
    assert_eq!(
        child_ref.get::<CitizenCapabilities>(),
        Some(&CitizenCapabilities::for_life_stage(
            CitizenLifeStage::Adult
        ))
    );
    assert!(child_ref.get::<ChildMaturation>().is_none());
    assert!(child_ref.get::<CurrentActivityPlan>().is_none());
    assert!(child_ref.get::<MoveToTarget>().is_none());
    assert_eq!(
        child_ref.get::<BelongsToHousehold>(),
        Some(&BelongsToHousehold(household))
    );
    assert_eq!(
        settlement_population_counts(world, settlement),
        SettlementPopulationCounts {
            total: 3,
            adults: 3,
            children: 0,
            ..Default::default()
        }
    );
    assert!(world.get_entity(reservation).is_err());
}

#[test]
fn partner_seeking_timer_forms_household_couple_when_candidate_is_available() {
    let mut harness = ScheduledAppBuilder::new()
        .with_plugins(SettlementPlugin)
        .build_harness();

    let (seeker, partner, seeker_household) = {
        let world = harness.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(561), "Village"))
            .id();
        let seeker_home = HouseholdFixtureBuilder::new(world, settlement)
            .shelter(ShelterFixture::hut(GridPosition::new(3, 3), 4, 1));
        let seeker_household = world
            .spawn((
                HouseholdBundle::new(settlement),
                HouseholdResidence(seeker_home),
            ))
            .id();

        let partner_home = HouseholdFixtureBuilder::new(world, settlement)
            .shelter(ShelterFixture::hut(GridPosition::new(5, 5), 4, 1));
        let partner_household = world
            .spawn((
                HouseholdBundle::new(settlement),
                HouseholdResidence(partner_home),
            ))
            .id();

        let seeker = world
            .spawn((
                CitizenBundle::new_with_details(
                    "Bram",
                    settlement,
                    CitizenLifeStage::Adult,
                    CitizenSex::Male,
                ),
                BelongsToHousehold(seeker_household),
                PartnerSeekingTimer::new(game_hours(1)),
            ))
            .id();
        let partner = world
            .spawn((
                CitizenBundle::new_with_details(
                    "Aster",
                    settlement,
                    CitizenLifeStage::Adult,
                    CitizenSex::Female,
                ),
                BelongsToHousehold(partner_household),
                PartnerSeekingTimer::new(game_hours(4)),
            ))
            .id();

        (seeker, partner, seeker_household)
    };

    harness.run_fixed_step(Duration::from_secs(1));

    let world = harness.world();
    let seeker_family = world
        .get::<CitizenFamily>(seeker)
        .expect("seeker should have family links");
    let partner_family = world
        .get::<CitizenFamily>(partner)
        .expect("partner should have family links");
    assert_eq!(seeker_family.partner(), Some(partner));
    assert_eq!(partner_family.partner(), Some(seeker));
    assert_eq!(
        world
            .get::<BelongsToHousehold>(partner)
            .map(|belongs_to_household| belongs_to_household.household()),
        Some(seeker_household)
    );
    assert!(
        world.get::<PartnerSeekingTimer>(seeker).is_none(),
        "Seeker timer should be removed after couple formation"
    );
    assert!(
        world.get::<PartnerSeekingTimer>(partner).is_none(),
        "Partner timer should be removed after couple formation"
    );
    assert_eq!(
        world
            .get::<HouseholdGrowthState>(seeker_household)
            .and_then(|growth_state| growth_state.couple()),
        Some(HouseholdCouple::new(seeker, partner))
    );
}

#[test]
fn adult_child_gets_independence_timer_when_parents_are_couple() {
    let mut harness = ScheduledAppBuilder::new()
        .with_plugins(SettlementPlugin)
        .build_harness();

    let (_settlement, _household, child) = {
        let world = harness.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(56), "Village"))
            .id();
        let scenario = HouseholdFixtureBuilder::new(world, settlement).family_scenario(
            SettlementFamilyScenarioFixture::new(founding_couple_fixture(4, game_hours(8)))
                .with_child(
                    CitizenFixture::child("Mina", CitizenSex::Female)
                        .with_maturation(game_hours(1)),
                ),
        );
        (
            settlement,
            scenario.household,
            scenario.child.expect("fixture should spawn child"),
        )
    };

    harness.run_fixed_step(Duration::from_secs(1));

    let world = harness.world();
    let child_ref = world.entity(child);
    assert_eq!(
        child_ref.get::<CitizenLifeStage>(),
        Some(&CitizenLifeStage::Adult)
    );
    assert!(
        child_ref.get::<IndependenceTimer>().is_some(),
        "Child should have IndependenceTimer after maturing"
    );
}

#[test]
fn independence_timer_advances_and_completes() {
    let mut harness = ScheduledAppBuilder::new()
        .with_plugins(SettlementPlugin)
        .build_harness();

    let (child, household) = {
        let world = harness.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(57), "Village"))
            .id();
        let household = world.spawn(HouseholdBundle::new(settlement)).id();

        let child = world
            .spawn((
                CitizenBundle::new_with_life_stage("Mina", settlement, CitizenLifeStage::Child),
                BelongsToHousehold(household),
                ChildMaturation::new(game_hours(1)),
                IndependenceTimer::new(game_hours(2)),
            ))
            .id();

        (child, household)
    };

    harness.run_fixed_step(Duration::from_secs(1));

    let world = harness.world();
    let timer = world.get::<IndependenceTimer>(child).unwrap();
    assert!(
        timer.accumulated() >= game_hours(1),
        "Timer should have advanced"
    );
    assert!(!timer.is_complete(), "Timer should not be complete yet");

    harness.run_fixed_step(Duration::from_secs(1));

    // Timer completed but no shelter exists, so fission failed and retry timer was added
    let world = harness.world();
    assert!(
        world.get::<IndependenceTimer>(child).is_none(),
        "IndependenceTimer should be consumed when it completes"
    );
    assert!(
        world.get::<IndependenceRetryTimer>(child).is_some(),
        "RetryTimer should be added when fission fails (no shelter)"
    );
    assert_eq!(
        world.get::<BelongsToHousehold>(child),
        Some(&BelongsToHousehold(household)),
        "Citizen should remain in original household when no shelter available"
    );
}

#[test]
fn household_fission_creates_new_household_when_shelter_available() {
    let mut harness = ScheduledAppBuilder::new()
        .with_plugins(SettlementPlugin)
        .build_harness();

    let (_settlement, _old_household, child, empty_hut) = {
        let world = harness.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(58), "Village"))
            .id();
        let scenario = HouseholdFixtureBuilder::new(world, settlement).family_scenario(
            SettlementFamilyScenarioFixture::new(founding_couple_fixture(4, game_hours(8)))
                .with_child(
                    CitizenFixture::child("Mina", CitizenSex::Female)
                        .with_maturation(game_hours(1)),
                )
                .with_empty_shelter(ShelterFixture::hut(GridPosition::new(5, 5), 4, 1)),
        );
        (
            settlement,
            scenario.household,
            scenario.child.expect("fixture should spawn child"),
            scenario
                .empty_shelter
                .expect("fixture should spawn empty shelter"),
        )
    };

    harness.run_fixed_step(Duration::from_secs(1));

    let world = harness.world();
    let child_ref = world.entity(child);
    assert_eq!(
        child_ref.get::<CitizenLifeStage>(),
        Some(&CitizenLifeStage::Adult)
    );

    harness.run_fixed_step(Duration::from_secs(60));

    let world = harness.world();
    let child_ref = world.entity(child);
    let new_household = child_ref
        .get::<BelongsToHousehold>()
        .expect("Child should belong to a household")
        .household();

    let residence = world
        .get::<HouseholdResidence>(new_household)
        .expect("New household should have residence")
        .residence();
    assert_eq!(
        residence, empty_hut,
        "New household should be in the empty hut"
    );

    let empty_hut_ref = world.entity(empty_hut);
    assert!(
        empty_hut_ref
            .get::<ResidentHouseholds>()
            .expect("Empty hut should have ResidentHouseholds")
            .contains(new_household),
        "Empty hut should contain the new household"
    );

    let child_family = world
        .get::<CitizenFamily>(child)
        .expect("Child should have family");
    assert_eq!(
        child_family.parents().count(),
        2,
        "Child should still have parent links"
    );
    assert_eq!(
        child_family.partner(),
        None,
        "Child should have no partner after fission"
    );
}

#[test]
fn household_fission_rebuilds_bed_assignments_for_the_new_household() {
    let mut harness = ScheduledAppBuilder::new()
        .with_plugins(SettlementPlugin)
        .build_harness();

    let (first_parent, second_parent, child, empty_hut) = {
        let world = harness.world_mut();
        install_rest_spot_hut_catalog(world, &[1.1, 1.25]);
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(158), "Village"))
            .id();
        let scenario = HouseholdFixtureBuilder::new(world, settlement).family_scenario(
            SettlementFamilyScenarioFixture::new(CoupledHouseholdFixture {
                residence: ShelterFixture::authored("rest_spot_hut", GridPosition::new(3, 3), 4, 1),
                first_parent: CitizenFixture::adult("Aster", CitizenSex::Female),
                second_parent: CitizenFixture::adult("Bram", CitizenSex::Male),
                birth_interval: game_hours(8),
            })
            .with_child(
                CitizenFixture::child("Mina", CitizenSex::Female).with_maturation(game_hours(1)),
            )
            .with_empty_shelter(ShelterFixture::authored(
                "rest_spot_hut",
                GridPosition::new(5, 5),
                4,
                1,
            )),
        );
        (
            scenario.first_parent,
            scenario.second_parent,
            scenario.child.expect("fixture should spawn child"),
            scenario
                .empty_shelter
                .expect("fixture should spawn empty shelter"),
        )
    };

    harness.run_fixed_step(Duration::from_secs(1));
    harness.run_fixed_step(Duration::from_secs(60));

    let world = harness.world();
    let new_household = world
        .get::<BelongsToHousehold>(child)
        .expect("child should belong to a household")
        .household();
    let parent_residence = world
        .get::<HouseholdResidence>(
            world
                .get::<BelongsToHousehold>(first_parent)
                .expect("parent should still belong to a household")
                .household(),
        )
        .expect("parent household should retain a residence")
        .residence();
    let (slot_zero_parent, slot_one_parent) = if first_parent.to_bits() <= second_parent.to_bits() {
        (first_parent, second_parent)
    } else {
        (second_parent, first_parent)
    };

    assert_eq!(
        world.get::<AssignedRestSpot>(slot_zero_parent),
        Some(&AssignedRestSpot::new(parent_residence, 0))
    );
    assert_eq!(
        world.get::<AssignedRestSpot>(slot_one_parent),
        Some(&AssignedRestSpot::new(parent_residence, 1))
    );
    assert_eq!(
        world.get::<AssignedRestSpot>(child),
        Some(&AssignedRestSpot::new(empty_hut, 0))
    );
    assert_eq!(
        world
            .get::<HouseholdResidence>(new_household)
            .expect("new household should have residence")
            .residence(),
        empty_hut
    );
}

#[test]
fn household_fission_waits_when_no_empty_shelter() {
    let mut harness = ScheduledAppBuilder::new()
        .with_plugins(SettlementPlugin)
        .build_harness();

    let (child, old_household) = {
        let world = harness.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(59), "Village"))
            .id();
        let scenario = HouseholdFixtureBuilder::new(world, settlement).family_scenario(
            SettlementFamilyScenarioFixture::new(founding_couple_fixture(4, game_hours(8)))
                .with_child(
                    CitizenFixture::child("Mina", CitizenSex::Female)
                        .with_maturation(game_hours(1)),
                ),
        );
        (
            scenario.child.expect("fixture should spawn child"),
            scenario.household,
        )
    };

    harness.run_fixed_step(Duration::from_secs(1));

    harness.run_fixed_step(Duration::from_secs(60));

    let world = harness.world();
    let child_ref = world.entity(child);
    assert_eq!(
        child_ref.get::<BelongsToHousehold>(),
        Some(&BelongsToHousehold(old_household)),
        "Child should still be in old household"
    );
    assert!(
        child_ref.get::<IndependenceTimer>().is_none(),
        "IndependenceTimer should be removed when fission fails"
    );
    assert!(
        child_ref.get::<IndependenceRetryTimer>().is_some(),
        "IndependenceRetryTimer should be added when fission fails"
    );

    let timer = world.get::<IndependenceRetryTimer>(child).unwrap();
    assert!(
        !timer.is_complete(),
        "Retry timer should not be complete yet"
    );
}

#[test]
fn household_fission_preserves_birth_progress_in_old_household() {
    let mut harness = ScheduledAppBuilder::new()
        .with_plugins(SettlementPlugin)
        .build_harness();

    let (settlement, old_household, child, _parent_a, _parent_b) = {
        let world = harness.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(60), "Village"))
            .id();
        let scenario = HouseholdFixtureBuilder::new(world, settlement).family_scenario(
            SettlementFamilyScenarioFixture::new(founding_couple_fixture(4, game_hours(8)))
                .with_child(
                    CitizenFixture::child("Mina", CitizenSex::Female)
                        .with_maturation(game_hours(1)),
                )
                .with_food_support("Food Store", 50)
                .with_empty_shelter(ShelterFixture::hut(GridPosition::new(5, 5), 4, 1)),
        );
        world.entity_mut(scenario.household).insert(
            HouseholdGrowthState::default()
                .with_couple(HouseholdCouple::new(
                    scenario.first_parent,
                    scenario.second_parent,
                ))
                .with_elapsed(game_hours(30)),
        );
        (
            settlement,
            scenario.household,
            scenario.child.expect("fixture should spawn child"),
            scenario.first_parent,
            scenario.second_parent,
        )
    };

    // Verify initial state - birth progress should be 120 game hours (= 30 real seconds)
    {
        let world = harness.world();
        let growth_state = world
            .get::<HouseholdGrowthState>(old_household)
            .expect("Old household should have growth state");
        assert_eq!(
            growth_state.birth_progress(),
            game_hours(30),
            "Initial birth progress should be game_hours(30)"
        );
        assert!(
            growth_state.couple().is_some(),
            "Old household should have a couple"
        );
    }

    // Run until child matures
    harness.run_fixed_step(Duration::from_secs(1));

    let world = harness.world();
    assert_eq!(
        world.get::<CitizenLifeStage>(child),
        Some(&CitizenLifeStage::Adult),
        "Child should have matured"
    );

    // Run until independence timer completes (60 seconds)
    harness.run_fixed_step(Duration::from_secs(60));

    // Verify fission occurred
    let world = harness.world();
    let child_belongs_to = world
        .get::<BelongsToHousehold>(child)
        .expect("Child should belong to a household");
    let new_household = child_belongs_to.household();
    assert_ne!(
        new_household, old_household,
        "Child should have moved to a new household"
    );

    // Verify the OLD household's birth progress is preserved
    let old_growth_state = world
        .get::<HouseholdGrowthState>(old_household)
        .expect("Old household should still have growth state");
    assert!(
        old_growth_state.couple().is_some(),
        "Old household should still have a couple after fission"
    );
    // The birth progress should be >= game_hours(30) (it may have advanced further)
    assert!(
        old_growth_state.birth_progress() >= game_hours(30),
        "Old household birth progress should be preserved or advanced, got {:?}",
        old_growth_state.birth_progress()
    );

    // Also verify that the old household's growth status shows it's still progressing
    let world_mut = harness.world_mut();
    let catalog = test_resource_catalog();
    let status = derive_population_growth_status(world_mut, settlement, &catalog);
    assert!(
        matches!(status, PopulationGrowthStatus::Progressing { household, .. } if household == old_household),
        "Old household should still be progressing after fission, got {:?}",
        status
    );
}

#[test]
fn multi_household_growth_scenario_advances_parallel_birth_and_multi_generation_chains() {
    let mut probe = FamilyGrowthProbe::from_spec(
        FamilyGrowthScenarioSpec::coupled_settlement(
            61,
            "Settlement Scale",
            SettlementFamilyScenarioFixture::new(founding_couple_fixture(
                3,
                GameTimeDuration::from_hours(1000),
            ))
            .with_child(
                CitizenFixture::child("Dane", CitizenSex::Male).with_maturation(game_hours(1)),
            )
            .with_empty_shelter(ShelterFixture::hut(GridPosition::new(7, 7), 4, 1)),
        )
        .with_household(FamilyGrowthHouseholdSpec::Coupled(
            SettlementFamilyScenarioFixture::new(CoupledHouseholdFixture {
                residence: ShelterFixture::hut(GridPosition::new(10, 3), 3, 1),
                first_parent: CitizenFixture::adult("Edda", CitizenSex::Female),
                second_parent: CitizenFixture::adult("Fenn", CitizenSex::Male),
                birth_interval: GameTimeDuration::from_hours(8),
            }),
        ))
        .with_household(single_adult_household(
            "Cora",
            CitizenSex::Female,
            GridPosition::new(14, 3),
        ))
        .with_public_food_store("Supported Store", 80),
    );

    probe.run_birth_window();

    let snap = probe.snapshot();
    let dane = snap
        .citizens
        .iter()
        .find(|citizen| citizen.name == "Dane")
        .expect("Dane should be present");
    assert_eq!(dane.life_stage, CitizenLifeStage::Adult);
    assert_eq!(
        snap.population,
        SettlementPopulationCounts {
            total: 7,
            adults: 6,
            children: 1,
            ..Default::default()
        }
    );
    assert!(
        snap.population.children >= 1,
        "settlement should have at least one child"
    );
    let edda = probe.citizen_by_name("Edda").expect("Edda should exist");
    let parallel_household = probe
        .world()
        .get::<BelongsToHousehold>(edda)
        .expect("Edda should belong to a household")
        .household();
    let parallel_child_count = probe
        .world_mut()
        .query::<(&BelongsToHousehold, &CitizenLifeStage)>()
        .iter(probe.world_mut())
        .filter(|(belongs_to, life_stage)| {
            belongs_to.household() == parallel_household && **life_stage == CitizenLifeStage::Child
        })
        .count();
    assert_eq!(
        parallel_child_count, 1,
        "parallel household should have produced its first child"
    );

    probe.run_independence_window();

    let dane_entity = probe.citizen_by_name("Dane").expect("Dane should exist");
    let dane_household = probe
        .world()
        .get::<BelongsToHousehold>(dane_entity)
        .expect("Dane should belong to a household")
        .household();
    assert_eq!(probe.household_count(), 4);
    let snap = probe.snapshot();
    let dane = snap
        .citizens
        .iter()
        .find(|citizen| citizen.name == "Dane")
        .expect("Dane should be present");
    let cora = snap
        .citizens
        .iter()
        .find(|citizen| citizen.name == "Cora")
        .expect("Cora should be present");
    assert_eq!(dane.partner.as_deref(), Some("Cora"));
    assert_eq!(cora.partner.as_deref(), Some("Dane"));
    assert_eq!(
        dane.household_bits, cora.household_bits,
        "the new couple should already share one household after the long independence window"
    );

    let mut growth = *probe
        .world()
        .get::<HouseholdGrowthState>(dane_household)
        .expect("Dane household should keep a growth state");
    growth.set_birth_interval(GameTimeDuration::from_hours(8));
    growth.reset_progress();
    probe.world_mut().entity_mut(dane_household).insert(growth);

    probe.run_birth_window();

    let snap = probe.snapshot();
    assert_eq!(
        snap.population,
        SettlementPopulationCounts {
            total: 8,
            adults: 6,
            children: 2,
            ..Default::default()
        }
    );
    assert!(
        probe
            .world_mut()
            .query::<(&BelongsToHousehold, &CitizenLifeStage)>()
            .iter(probe.world_mut())
            .filter(|(belongs_to, life_stage)| {
                belongs_to.household() == parallel_household
                    && **life_stage == CitizenLifeStage::Child
            })
            .count()
            == 1,
        "the parallel household child should remain visible"
    );
    let total_children = probe
        .world_mut()
        .query::<&CitizenLifeStage>()
        .iter(probe.world_mut())
        .filter(|life_stage| **life_stage == CitizenLifeStage::Child)
        .count();
    assert_eq!(
        total_children, 2,
        "both households should have produced a child (found {total_children} children)"
    );
    assert!(
        probe
            .world_mut()
            .query::<(&BelongsToHousehold, &CitizenLifeStage)>()
            .iter(probe.world_mut())
            .any(|(belongs_to, life_stage)| {
                belongs_to.household() == dane_household && *life_stage == CitizenLifeStage::Child
            }),
        "the second generation household should produce its own child"
    );
}

#[test]
fn partner_selection_across_larger_candidate_pools_is_deterministic() {
    let mut probe = FamilyGrowthProbe::from_spec(
        FamilyGrowthScenarioSpec::new(
            62,
            "Candidate Pool",
            single_adult_household("Bram", CitizenSex::Male, GridPosition::new(3, 3)),
        )
        .with_household(single_adult_household(
            "Dane",
            CitizenSex::Male,
            GridPosition::new(7, 3),
        ))
        .with_household(single_adult_household(
            "Cora",
            CitizenSex::Female,
            GridPosition::new(11, 3),
        ))
        .with_household(single_adult_household(
            "Edda",
            CitizenSex::Female,
            GridPosition::new(15, 3),
        ))
        .with_household(single_adult_household(
            "Freya",
            CitizenSex::Female,
            GridPosition::new(19, 3),
        )),
    );

    probe.run_courtship_window();

    let snap = probe.snapshot();
    let bram = snap
        .citizens
        .iter()
        .find(|citizen| citizen.name == "Bram")
        .expect("Bram should be present");
    let dane = snap
        .citizens
        .iter()
        .find(|citizen| citizen.name == "Dane")
        .expect("Dane should be present");
    let cora = snap
        .citizens
        .iter()
        .find(|citizen| citizen.name == "Cora")
        .expect("Cora should be present");
    let edda = snap
        .citizens
        .iter()
        .find(|citizen| citizen.name == "Edda")
        .expect("Edda should be present");
    let freya = snap
        .citizens
        .iter()
        .find(|citizen| citizen.name == "Freya")
        .expect("Freya should be present");

    assert_eq!(bram.partner.as_deref(), Some("Cora"));
    assert_eq!(cora.partner.as_deref(), Some("Bram"));
    assert_eq!(
        bram.household_bits, cora.household_bits,
        "Bram and Cora should share a household"
    );

    assert_eq!(dane.partner.as_deref(), Some("Freya"));
    assert_eq!(freya.partner.as_deref(), Some("Dane"));
    assert_eq!(
        dane.household_bits, freya.household_bits,
        "Dane and Freya should share a household"
    );
    assert_ne!(
        bram.household_bits, dane.household_bits,
        "The two couples should be in different households"
    );

    assert!(
        edda.partner.is_none(),
        "the remaining unmatched candidate should stay single"
    );
    assert!(
        edda.has_partner_seeking_timer,
        "the unmatched candidate should continue seeking a partner"
    );
}

#[test]
fn partner_death_clears_growth_progress_and_keeps_surviving_household_state_coherent() {
    let mut harness = ScheduledAppBuilder::new()
        .with_plugins(SettlementPlugin)
        .build_harness();

    let (settlement, household, deceased_parent, surviving_parent, child) = {
        let world = harness.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(63), "Bereaved"))
            .id();
        let scenario = HouseholdFixtureBuilder::new(world, settlement).family_scenario(
            SettlementFamilyScenarioFixture::new(founding_couple_fixture(4, game_hours(2)))
                .with_child(CitizenFixture::child("Mina", CitizenSex::Female))
                .with_food_support("Supported Store", 50),
        );
        world.entity_mut(scenario.household).insert(
            HouseholdGrowthState::default()
                .with_couple(HouseholdCouple::new(
                    scenario.first_parent,
                    scenario.second_parent,
                ))
                .with_elapsed(game_hours(1)),
        );
        (
            settlement,
            scenario.household,
            scenario.first_parent,
            scenario.second_parent,
            scenario.child.expect("fixture should spawn child"),
        )
    };

    harness
        .world_mut()
        .entity_mut(deceased_parent)
        .insert(LifeState::Dead);

    harness.run_fixed_step(Duration::from_secs(1));

    let world = harness.world_mut();
    let growth_state = world
        .get::<HouseholdGrowthState>(household)
        .expect("household should retain growth state");
    assert!(growth_state.couple().is_none());
    assert!(
        growth_state.birth_progress().is_zero(),
        "partner death should clear partially accumulated birth progress"
    );
    assert_eq!(
        world
            .get::<CitizenFamily>(surviving_parent)
            .and_then(|family| family.partner()),
        None
    );
    assert_eq!(
        world.get::<BelongsToHousehold>(child),
        Some(&BelongsToHousehold(household))
    );
    let catalog = test_resource_catalog();
    assert_eq!(
        derive_population_growth_status(world, settlement, &catalog),
        PopulationGrowthStatus::NoEligibleCouple
    );
    assert_eq!(
        settlement_population_counts(world, settlement),
        SettlementPopulationCounts {
            total: 2,
            adults: 1,
            children: 1,
            ..Default::default()
        }
    );
}

#[test]
fn birth_progress_pauses_under_food_pressure_and_resumes_after_food_returns() {
    let mut harness = ScheduledAppBuilder::new()
        .with_plugins(SettlementPlugin)
        .build_harness();

    let (settlement, household, food_store) = {
        let world = harness.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(
                SettlementId::new(64),
                "Food Pressure",
            ))
            .id();
        let scenario = HouseholdFixtureBuilder::new(world, settlement).family_scenario(
            SettlementFamilyScenarioFixture::new(founding_couple_fixture(4, game_hours(2)))
                .with_food_support("Supported Store", 15),
        );
        (
            settlement,
            scenario.household,
            scenario.food_store.expect("fixture should spawn food"),
        )
    };

    harness.run_fixed_step(Duration::from_secs(1));

    {
        let world = harness.world_mut();
        let growth_state = world
            .get::<HouseholdGrowthState>(household)
            .expect("household should keep growth state");
        assert_eq!(growth_state.birth_progress(), game_hours(1));
        let removed = world
            .get_mut::<Inventory>(food_store)
            .expect("food store should have inventory")
            .remove(test_id("dried_fish"), 15);
        assert_eq!(removed, 15);
    }

    harness.run_fixed_step(Duration::from_secs(1));

    {
        let world = harness.world_mut();
        let growth_state = world
            .get::<HouseholdGrowthState>(household)
            .expect("household should keep growth state");
        assert_eq!(
            growth_state.birth_progress(),
            game_hours(1),
            "birth progress should pause instead of resetting while food is unavailable"
        );
        assert_eq!(
            settlement_population_counts(world, settlement),
            SettlementPopulationCounts {
                total: 2,
                adults: 2,
                children: 0,
                ..Default::default()
            }
        );
        world
            .get_mut::<Inventory>(food_store)
            .expect("food store should have inventory")
            .add_stable(test_id("dried_fish"), 15);
    }

    harness.run_fixed_step(Duration::from_secs(1));

    let world = harness.world_mut();
    assert_eq!(
        settlement_population_counts(world, settlement),
        SettlementPopulationCounts {
            total: 3,
            adults: 2,
            children: 1,
            ..Default::default()
        }
    );
    assert!(
        world
            .query::<(&BelongsToHousehold, &CitizenLifeStage)>()
            .iter(world)
            .filter(|(belongs_to, life_stage)| {
                belongs_to.household() == household && **life_stage == CitizenLifeStage::Child
            })
            .count()
            == 1,
        "the resumed household should spawn exactly one child"
    );
}

#[test]
fn sibling_independence_contention_uses_retry_timers_until_another_shelter_opens() {
    let mut harness = ScheduledAppBuilder::new()
        .with_plugins(SettlementPlugin)
        .build_harness();

    let (settlement, household, first_sibling, second_sibling) = {
        let world = harness.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(65), "Siblings"))
            .id();
        let scenario = HouseholdFixtureBuilder::new(world, settlement).family_scenario(
            SettlementFamilyScenarioFixture::new(founding_couple_fixture(6, game_hours(8)))
                .with_child(CitizenFixture::adult("Dane", CitizenSex::Male))
                .with_empty_shelter(ShelterFixture::hut(GridPosition::new(7, 7), 4, 1)),
        );
        let second_sibling = HouseholdFixtureBuilder::new(world, settlement).child(
            scenario.household,
            [scenario.first_parent, scenario.second_parent],
            CitizenFixture::adult("Finn", CitizenSex::Male),
        );
        (
            settlement,
            scenario.household,
            scenario.child.expect("fixture should spawn first sibling"),
            second_sibling,
        )
    };

    harness.run_fixed_step(Duration::from_secs(60));

    let waiting_sibling = {
        let world = harness.world();
        let siblings = [first_sibling, second_sibling];
        let relocated = siblings
            .iter()
            .filter(|sibling| {
                world
                    .get::<BelongsToHousehold>(**sibling)
                    .is_some_and(|belongs_to| belongs_to.household() != household)
            })
            .count();
        assert_eq!(
            relocated, 1,
            "only one sibling should claim the lone empty shelter"
        );

        let waiting = siblings
            .into_iter()
            .find(|sibling| {
                world
                    .get::<BelongsToHousehold>(*sibling)
                    .is_some_and(|belongs_to| belongs_to.household() == household)
            })
            .expect("one sibling should still be waiting in the founding household");
        assert!(
            world.get::<IndependenceRetryTimer>(waiting).is_some(),
            "the waiting sibling should switch to a retry timer"
        );
        waiting
    };

    HouseholdFixtureBuilder::new(harness.world_mut(), settlement).shelter(ShelterFixture::hut(
        GridPosition::new(11, 7),
        4,
        1,
    ));

    harness.run_fixed_step(Duration::from_secs(60));

    let world = harness.world_mut();
    for sibling in [first_sibling, second_sibling] {
        assert_ne!(
            world
                .get::<BelongsToHousehold>(sibling)
                .expect("siblings should belong to households")
                .household(),
            household,
            "both siblings should have left the founding household after relief"
        );
    }
    assert!(
        world
            .get::<IndependenceRetryTimer>(waiting_sibling)
            .is_none(),
        "the retried sibling should consume its retry timer once a shelter opens"
    );
    let new_household_count = {
        let mut households = world.query::<(&BelongsToSettlement, &Household)>();
        households
            .iter(world)
            .filter(|(belongs_to, _)| belongs_to.settlement() == settlement)
            .count()
    };
    assert_eq!(new_household_count, 3);
}

#[test]
fn simultaneous_birth_and_maturation_keep_population_counts_coherent() {
    let mut harness = ScheduledAppBuilder::new()
        .with_plugins(SettlementPlugin)
        .build_harness();

    let settlement = {
        let world = harness.world_mut();
        let settlement = world
            .spawn(SettlementBundle::new(SettlementId::new(66), "Simultaneous"))
            .id();
        let _founders = HouseholdFixtureBuilder::new(world, settlement).family_scenario(
            SettlementFamilyScenarioFixture::new(founding_couple_fixture(
                4,
                GameTimeDuration::from_hours(1000),
            ))
            .with_child(
                CitizenFixture::child("Mina", CitizenSex::Female).with_maturation(game_hours(1)),
            )
            .with_food_support("Supported Store", 50),
        );
        let _harvesters = HouseholdFixtureBuilder::new(world, settlement).family_scenario(
            SettlementFamilyScenarioFixture::new(CoupledHouseholdFixture {
                residence: ShelterFixture::hut(GridPosition::new(9, 3), 4, 1),
                first_parent: CitizenFixture::adult("Edda", CitizenSex::Female),
                second_parent: CitizenFixture::adult("Fenn", CitizenSex::Male),
                birth_interval: game_hours(1),
            })
            .with_food_support("Overflow Store", 50),
        );
        settlement
    };

    harness.run_fixed_step(Duration::from_secs(1));

    let world = harness.world_mut();
    assert_eq!(
        settlement_population_counts(world, settlement),
        SettlementPopulationCounts {
            total: 6,
            adults: 5,
            children: 1,
            ..Default::default()
        }
    );
    let mina = {
        let mut citizens = world.query::<(Entity, &Name)>();
        citizens
            .iter(world)
            .find(|(_, name)| name.as_str() == "Mina")
            .expect("Mina should exist")
            .0
    };
    assert_eq!(
        world.get::<CitizenLifeStage>(mina),
        Some(&CitizenLifeStage::Adult)
    );
    let edda = {
        let mut citizens = world.query::<(Entity, &Name)>();
        citizens
            .iter(world)
            .find(|(_, name)| name.as_str() == "Edda")
            .expect("Edda should exist")
            .0
    };
    let second_household = world
        .get::<BelongsToHousehold>(edda)
        .expect("Edda should belong to a household")
        .household();
    assert!(
        world
            .query::<(&BelongsToHousehold, &CitizenLifeStage)>()
            .iter(world)
            .any(|(belongs_to, life_stage)| {
                belongs_to.household() == second_household && *life_stage == CitizenLifeStage::Child
            }),
        "the second household should still produce its newborn while another child matures"
    );
}
