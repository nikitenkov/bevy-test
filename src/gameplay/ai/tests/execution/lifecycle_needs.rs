use bevy::ecs::system::RunSystemOnce;

use super::*;
use crate::gameplay::ai::execution::{
    advance_timed_activity_primitives, claim_sleep_slots_for_rest_plans,
    start_timed_activity_primitives, sync_rest_spot_claims, sync_sleep_slot_claims,
};
use crate::gameplay::construction::AuthoredConstructionDefinitionBuilder;
use crate::gameplay::construction::catalog::AuthoredBuildingCapabilityAsset;
use crate::gameplay::construction::insert_authored_test_construction_catalog;
use crate::gameplay::read_model::diagnostics::{
    FoodBlocker, FoodDiagnostics, ReadyMealAccessBlocker, SettlementFoodCoverageView,
    StorageConstraint,
};
use crate::gameplay::world::GameplayClockPolicy;

fn authored_capability_payload(id: &str, payload: &str) -> AuthoredBuildingCapabilityAsset {
    AuthoredBuildingCapabilityAsset {
        id: id.to_string(),
        payload: Some(ron::de::from_str(payload).expect("test capability payload should parse")),
    }
}

fn advance_until_inside_building(
    app: &mut App,
    citizen: Entity,
    building: Entity,
    max_steps: usize,
) -> usize {
    for step in 1..=max_steps {
        run_fixed_steps(app, 1, GameplayClockPolicy::FIXED_TIMESTEP);
        if app.world().entity(citizen).get::<InsideBuilding>() == Some(&InsideBuilding(building)) {
            return step;
        }
    }
    max_steps
}

fn workstation_output_source_reservation_count(
    app: &mut App,
    workstation: Entity,
    resource: ResourceId,
) -> usize {
    let world = app.world_mut();
    world
        .query::<(&economy::ReservesTarget, &economy::Reservation)>()
        .iter(world)
        .filter(|(target, reservation)| {
            target.target() == workstation
                && reservation.kind == economy::ReservationKind::Source
                && reservation.purpose == reservation_purposes::WORKSTATION_OUTPUT_SOURCE
                && reservation.resource == resource
        })
        .count()
}

fn workstation_output_source_reserved_amount(
    app: &mut App,
    workstation: Entity,
    resource: ResourceId,
) -> u32 {
    let world = app.world_mut();
    world
        .query::<(&economy::ReservesTarget, &economy::Reservation)>()
        .iter(world)
        .filter_map(|(target, reservation)| {
            (target.target() == workstation
                && reservation.kind == economy::ReservationKind::Source
                && reservation.purpose == reservation_purposes::WORKSTATION_OUTPUT_SOURCE
                && reservation.resource == resource)
                .then_some(reservation.amount)
        })
        .sum()
}

#[derive(Debug, Clone, PartialEq)]
struct OutputMealScenarioStep {
    second: u32,
    public_ready_owned: u32,
    stranded_output_ready_owned: u32,
    pending_ready_to_unload_owned: u32,
    reserved_output_ready_owned: u32,
    unreserved_output_ready_owned: u32,
    hunger: Vec<f32>,
    starvation_deaths: usize,
}

#[derive(Debug, Clone, PartialEq)]
struct OutputMealScenarioObservation {
    steps: Vec<OutputMealScenarioStep>,
    hunger_maxima: Vec<f32>,
    relieved_citizens: usize,
    peak_output_source_reserved_amount: u32,
    final_starvation_deaths: usize,
}

fn observe_output_meal_starvation_scenario(
    app: &mut App,
    settlement: Entity,
    citizens: &[Entity],
    workstation: Entity,
    resource: ResourceId,
    seconds: u32,
) -> OutputMealScenarioObservation {
    let mut observation = OutputMealScenarioObservation {
        steps: Vec::with_capacity(usize::try_from(seconds).unwrap_or_default() + 1),
        hunger_maxima: vec![0.0; citizens.len()],
        relieved_citizens: 0,
        peak_output_source_reserved_amount: 0,
        final_starvation_deaths: 0,
    };
    let mut relieved = vec![false; citizens.len()];

    for second in 0..=seconds {
        if second > 0 {
            crate::gameplay::testing::runtime::run_gameplay_loop_steps(
                app,
                1,
                Duration::from_secs(1),
            );
        }

        let snapshot =
            crate::gameplay::read_model::testing::collect_settlement_diagnostics_snapshot_from_world(
                app.world_mut(),
                Some(settlement),
            );
        let food = snapshot
            .economy
            .as_ref()
            .and_then(|economy| match &economy.food {
                SettlementFoodCoverageView::Coverage(food) => Some(food),
                SettlementFoodCoverageView::Unavailable => None,
            })
            .expect("scenario diagnostics should expose food coverage");
        let reserved_output_ready_owned =
            workstation_output_source_reserved_amount(app, workstation, resource);
        observation.peak_output_source_reserved_amount = observation
            .peak_output_source_reserved_amount
            .max(reserved_output_ready_owned);

        let mut hunger = Vec::with_capacity(citizens.len());
        let mut starvation_deaths = 0;
        {
            let world = app.world();
            for (index, citizen) in citizens.iter().enumerate() {
                let citizen_ref = world.entity(*citizen);
                if citizen_ref
                    .get::<DeathRecord>()
                    .is_some_and(|record| record.reason == death_reason_ids::STARVATION)
                {
                    starvation_deaths += 1;
                }

                let hunger_need = citizen_ref
                    .get::<Needs>()
                    .expect("scenario citizen should still expose needs")
                    .get(need_ids::HUNGER);
                hunger.push(hunger_need.current);
                observation.hunger_maxima[index] =
                    observation.hunger_maxima[index].max(hunger_need.current);
                if hunger_need.current < hunger_need.critical_threshold && !relieved[index] {
                    relieved[index] = true;
                    observation.relieved_citizens += 1;
                }
            }
        }

        observation.steps.push(OutputMealScenarioStep {
            second,
            public_ready_owned: food.fetchable_ready_owned,
            stranded_output_ready_owned: food.stranded_output_ready_owned,
            pending_ready_to_unload_owned: food.pending_ready_to_unload_owned,
            reserved_output_ready_owned,
            unreserved_output_ready_owned: food
                .stranded_output_ready_owned
                .saturating_sub(reserved_output_ready_owned),
            hunger,
            starvation_deaths,
        });
        observation.final_starvation_deaths = starvation_deaths;
    }

    observation
}

fn settlement_food_diagnostics(app: &mut App, settlement: Entity) -> FoodDiagnostics {
    crate::gameplay::read_model::testing::collect_settlement_diagnostics_snapshot_from_world(
        app.world_mut(),
        Some(settlement),
    )
    .economy
    .as_ref()
    .and_then(|economy| match &economy.food {
        SettlementFoodCoverageView::Coverage(food) => Some(food.clone()),
        SettlementFoodCoverageView::Unavailable => None,
    })
    .expect("scenario diagnostics should expose food coverage")
}

#[test]
fn living_agents_accumulate_hunger_and_rest_over_fixed_time() {
    let navigation = NavigationGrid::new(UVec2::new(4, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(16), "Needs"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Nia", settlement),
            GridPosition::new(1, 1),
        ))
        .id();

    run_update_step(&mut app);
    run_fixed_steps(&mut app, 10, Duration::from_secs(1));

    let needs = app.world().entity(citizen).get::<Needs>().unwrap();
    assert!(needs.get(need_ids::HUNGER).current > 0.0);
    assert!(needs.get(need_ids::REST).current > 0.0);
}

#[test]
fn maxed_hunger_applies_health_pressure_and_causes_starvation() {
    let navigation = NavigationGrid::new(UVec2::new(4, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(19), "Doomed"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Orin", settlement),
            GridPosition::new(1, 1),
            Health {
                current: 5.0,
                max: 100.0,
            },
            Needs::default().with_current(need_ids::HUNGER, 100.0),
        ))
        .id();

    run_update_step(&mut app);
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(
        app.world().entity(citizen).get::<LifeState>(),
        Some(&LifeState::Dead)
    );
    assert_eq!(
        app.world().entity(citizen).get::<DeathRecord>(),
        Some(&DeathRecord {
            reason: death_reason_ids::STARVATION,
        })
    );
}

#[test]
fn critical_hunger_triggers_food_pickup_and_consumption() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(17), "Hungry"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Mira", settlement),
            GridPosition::new(0, 1),
            Needs::default().with_current(need_ids::HUNGER, 90.0),
        ))
        .id();
    let stash = app
        .world_mut()
        .spawn((
            Name::new("Shared Stash"),
            BelongsToSettlement(settlement),
            GridPosition::new(3, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("cooked_fish"),
                    2,
                    crate::gameplay::world::GameTime::default(),
                    &crate::gameplay::world::GameTimeConfig::default(),
                );
                inventory
            },
            StorageAccess::Public,
        ))
        .id();

    run_update_step(&mut app);
    run_fixed_steps(&mut app, 6, Duration::from_secs(1));

    let needs = app.world().entity(citizen).get::<Needs>().unwrap();
    assert!(needs.get(need_ids::HUNGER).current < needs.get(need_ids::HUNGER).critical_threshold);
    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
    assert_eq!(
        app.world()
            .entity(stash)
            .get::<Inventory>()
            .unwrap()
            .amount(test_id("cooked_fish")),
        1
    );
    assert!(app.world().entity(citizen).get::<Inventory>().is_none());
}

#[test]
fn critical_hunger_consumes_carried_cooked_fish_when_public_storage_is_empty() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(171), "CarriedMeal"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Mira", settlement),
            GridPosition::new(0, 1),
            Needs::default().with_current(need_ids::HUNGER, 90.0),
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("cooked_fish"),
                    1,
                    crate::gameplay::world::GameTime::default(),
                    &crate::gameplay::world::GameTimeConfig::default(),
                );
                inventory
            },
            StorageAccess::InTransit,
        ))
        .id();

    run_update_step(&mut app);
    run_fixed_steps(&mut app, 2, Duration::from_secs(1));

    let citizen_ref = app.world().entity(citizen);
    let hunger = citizen_ref
        .get::<Needs>()
        .expect("citizen should still have needs")
        .get(need_ids::HUNGER);
    assert!(hunger.current < hunger.critical_threshold);
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
    assert!(citizen_ref.get::<Inventory>().is_none());
}

#[test]
fn critical_hunger_consumes_cooked_workstation_output_when_public_storage_only_has_raw_fish() {
    let navigation = NavigationGrid::new(UVec2::new(12, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement;
    let citizen;
    let stash;
    let campfire;
    {
        let world = app.world_mut();
        let mut fixture = crate::gameplay::testing::fixtures::SettlementFixtureBuilder::new(
            world,
            SettlementId::new(181),
            "StrandedOutputStarvation",
        );
        settlement = fixture.settlement();
        citizen = fixture.citizen("Mira", GridPosition::new(0, 1));
        stash = fixture.public_storage(GridPosition::new(2, 1), 80);
        campfire = fixture.building(building_kind("campfire"), GridPosition::new(4, 1));
    }

    app.world_mut().entity_mut(citizen).insert((
        Needs::default().with_current(need_ids::HUNGER, 100.0),
        Health {
            current: 20.0,
            max: 100.0,
        },
    ));

    run_update_step(&mut app);

    {
        let world = app.world_mut();
        world
            .get_mut::<Inventory>(stash)
            .unwrap()
            .add_stable(test_id("raw_fish"), 2);
        workstation_output_inventory_mut(world, campfire).add_stable(test_id("cooked_fish"), 1);
    }

    run_update_step(&mut app);
    assert_eq!(
        workstation_output_source_reservation_count(&mut app, campfire, test_id("cooked_fish")),
        0,
        "the default policy should avoid reserving workstation output while a public ready meal exists"
    );
    run_fixed_steps(&mut app, 5, Duration::from_secs(1));
    crate::gameplay::economy::test_support::run_storage_summary_runtime(app.world_mut());

    let citizen_ref = app.world().entity(citizen);
    let hunger = citizen_ref
        .get::<Needs>()
        .expect("citizen should still have needs")
        .get(need_ids::HUNGER);
    assert!(
        hunger.current < hunger.critical_threshold,
        "critical hunger should be relieved when an edible workstation output meal is reachable"
    );
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
    assert!(
        citizen_ref.get::<Inventory>().is_none(),
        "citizen should finish consuming the carried meal and clear inventory again"
    );
    assert_eq!(
        app.world()
            .entity(stash)
            .get::<Inventory>()
            .expect("public storage should exist")
            .amount(test_id("raw_fish")),
        2
    );
    assert_eq!(
        workstation_output_inventory(app.world(), campfire)
            .expect("campfire output should exist")
            .amount(test_id("cooked_fish")),
        0,
        "eating from the workstation output buffer should remove the selected meal"
    );
    assert_eq!(
        workstation_output_source_reservation_count(&mut app, campfire, test_id("cooked_fish")),
        0,
        "successful hunger pickup should release the workstation output reservation"
    );
    assert_eq!(
        app.world()
            .entity(settlement)
            .get::<SettlementStorageSummary>()
            .and_then(|summary| summary.get(test_id("cooked_fish")))
            .map_or(0, |summary| summary.total_owned),
        0,
        "consuming the workstation meal should remove it from settlement storage summary totals"
    );
}

#[test]
fn hungry_citizens_do_not_starve_while_reachable_workstation_output_meals_exist() {
    let navigation = NavigationGrid::new(UVec2::new(16, 6), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement;
    let citizens;
    let stash;
    let campfire;
    {
        let world = app.world_mut();
        let mut fixture = crate::gameplay::testing::fixtures::SettlementFixtureBuilder::new(
            world,
            SettlementId::new(183),
            "OutputFoodStarvationScenario",
        );
        settlement = fixture.settlement();
        citizens = [
            fixture.citizen("Mira", GridPosition::new(1, 1)),
            fixture.citizen("Toma", GridPosition::new(1, 2)),
        ];
        stash = fixture.public_storage(GridPosition::new(0, 1), 80);
        campfire = fixture.building(building_kind("campfire"), GridPosition::new(3, 1));
    }

    for ((citizen, health), hunger) in citizens.into_iter().zip([20.0, 40.0]).zip([100.0, 50.0]) {
        app.world_mut().entity_mut(citizen).insert((
            Needs::default().with_current(need_ids::HUNGER, hunger),
            Health {
                current: health,
                max: 100.0,
            },
        ));
    }

    run_update_step(&mut app);

    {
        let world = app.world_mut();
        world
            .get_mut::<Inventory>(stash)
            .expect("public storage should exist")
            .add_stable(test_id("raw_fish"), 4);
        workstation_output_inventory_mut(world, campfire).add_stable(test_id("cooked_fish"), 1);
    }

    run_update_step(&mut app);

    let observation = observe_output_meal_starvation_scenario(
        &mut app,
        settlement,
        &citizens,
        campfire,
        test_id("cooked_fish"),
        12,
    );

    assert_eq!(
        observation
            .steps
            .first()
            .expect("scenario should include an initial sample")
            .public_ready_owned,
        0,
        "{observation:#?}"
    );
    assert_eq!(
        observation
            .steps
            .first()
            .expect("scenario should include an initial sample")
            .stranded_output_ready_owned,
        1,
        "{observation:#?}"
    );
    assert_eq!(
        observation
            .steps
            .first()
            .expect("scenario should include an initial sample")
            .pending_ready_to_unload_owned,
        0,
        "{observation:#?}"
    );
    assert!(
        observation.peak_output_source_reserved_amount > 0,
        "hungry citizens should reserve workstation output meals during the scenario: {observation:#?}"
    );
    assert!(
        observation.relieved_citizens >= 1,
        "at least one citizen should relieve hunger by consuming reachable output food: {observation:#?}"
    );
    assert_eq!(
        observation.final_starvation_deaths, 0,
        "no citizen should die from starvation while the scenario still exposes reachable output meals: {observation:#?}"
    );
    assert!(
        observation
            .steps
            .iter()
            .all(|step| step.starvation_deaths == 0 || step.unreserved_output_ready_owned == 0),
        "starvation should never happen while unreserved output meals remain reachable: {observation:#?}"
    );
    assert!(
        observation
            .steps
            .iter()
            .any(|step| step.stranded_output_ready_owned < 1),
        "the scenario should consume or otherwise clear workstation output meals over time: {observation:#?}"
    );
}

#[test]
fn public_ready_meals_suppress_direct_output_eating_by_default() {
    let navigation = NavigationGrid::new(UVec2::new(14, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let citizen;
    let stash;
    let campfire;
    {
        let world = app.world_mut();
        let mut fixture = crate::gameplay::testing::fixtures::SettlementFixtureBuilder::new(
            world,
            SettlementId::new(185),
            "PublicReadySuppressesOutputEating",
        );
        citizen = fixture.citizen("Mira", GridPosition::new(0, 1));
        stash = fixture.public_storage(GridPosition::new(1, 1), 80);
        campfire = fixture.building(building_kind("campfire"), GridPosition::new(4, 1));
    }

    app.world_mut()
        .entity_mut(citizen)
        .insert(Needs::default().with_current(need_ids::HUNGER, 100.0));

    run_update_step(&mut app);

    {
        let world = app.world_mut();
        world
            .get_mut::<Inventory>(stash)
            .expect("public storage should exist")
            .add_stable(test_id("dried_fish"), 3);
        workstation_output_inventory_mut(world, campfire).add_stable(test_id("cooked_fish"), 1);
    }

    run_update_step(&mut app);
    assert_eq!(
        workstation_output_source_reservation_count(&mut app, campfire, test_id("cooked_fish")),
        0,
        "the default policy should avoid reserving workstation output while a public ready meal exists"
    );
    for _ in 0..5 {
        run_fixed_steps(&mut app, 1, Duration::from_secs(1));
        if app
            .world()
            .entity(stash)
            .get::<Inventory>()
            .expect("public storage should still exist")
            .amount(test_id("dried_fish"))
            == 2
        {
            break;
        }
    }

    assert_eq!(
        app.world()
            .entity(stash)
            .get::<Inventory>()
            .expect("public storage should still exist")
            .amount(test_id("dried_fish")),
        2,
        "the citizen should consume a public ready meal without draining the available public supply"
    );
    assert_eq!(
        app.world()
            .entity(stash)
            .get::<Inventory>()
            .expect("public storage should still exist")
            .amount(test_id("cooked_fish"))
            + workstation_output_inventory(app.world(), campfire)
                .expect("campfire output should exist")
                .amount(test_id("cooked_fish")),
        1,
        "the higher-preference output meal should remain in owned stock instead of being eaten while public ready meals exist"
    );
}

#[test]
fn critical_hunger_consumes_edible_output_even_when_public_storage_is_full() {
    let navigation = NavigationGrid::new(UVec2::new(14, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement;
    let citizen;
    let stash;
    let campfire;
    {
        let world = app.world_mut();
        let mut fixture = crate::gameplay::testing::fixtures::SettlementFixtureBuilder::new(
            world,
            SettlementId::new(184),
            "FullStorageOutputEating",
        );
        settlement = fixture.settlement();
        citizen = fixture.citizen("Mira", GridPosition::new(0, 1));
        stash = fixture.public_storage(GridPosition::new(1, 1), 80);
        campfire = fixture.building(building_kind("campfire"), GridPosition::new(4, 1));
    }

    app.world_mut().entity_mut(citizen).insert((
        Needs::default().with_current(need_ids::HUNGER, 100.0),
        Health {
            current: 20.0,
            max: 100.0,
        },
    ));

    run_update_step(&mut app);

    {
        let world = app.world_mut();
        world
            .get_mut::<Inventory>(stash)
            .expect("public storage should exist")
            .add_stable(test_id("raw_fish"), 80);
        workstation_output_inventory_mut(world, campfire).add_stable(test_id("cooked_fish"), 1);
    }

    run_update_step(&mut app);

    let initial_food = settlement_food_diagnostics(&mut app, settlement);
    assert_eq!(initial_food.fetchable_ready_owned, 0);
    assert_eq!(initial_food.stranded_output_ready_owned, 1);
    assert_eq!(initial_food.pending_ready_to_unload_owned, 0);
    assert_eq!(
        initial_food.blocker,
        Some(FoodBlocker::ReadyMealsBlocked(ReadyMealAccessBlocker {
            stranded_output_owned: 1,
            pending_ready_to_unload_owned: 0,
            storage: Some(StorageConstraint::PublicStorageFull),
        })),
    );

    crate::gameplay::testing::runtime::run_gameplay_loop_steps(&mut app, 5, Duration::from_secs(1));
    crate::gameplay::economy::test_support::run_storage_summary_runtime(app.world_mut());
    let hunger = app
        .world()
        .entity(citizen)
        .get::<Needs>()
        .expect("citizen should still expose needs")
        .get(need_ids::HUNGER);
    assert!(
        hunger.current < hunger.critical_threshold,
        "critical hunger should still be relieved from output food while storage remains full"
    );
    assert_eq!(
        app.world().entity(citizen).get::<DeathRecord>(),
        None,
        "the citizen should survive the storage-full output-eating path"
    );
    assert_eq!(
        workstation_output_inventory(app.world(), campfire)
            .expect("campfire output should exist")
            .amount(test_id("cooked_fish")),
        0,
        "direct output eating should clear the blocked campfire meal even while public storage stays full"
    );
    assert_eq!(
        app.world()
            .entity(stash)
            .get::<Inventory>()
            .expect("public storage should still exist")
            .amount(test_id("raw_fish")),
        80,
        "eating from output should not require draining the full raw-fish storage"
    );
    assert_eq!(
        workstation_output_source_reservation_count(&mut app, campfire, test_id("cooked_fish")),
        0,
        "the direct output hunger reservation should release after the citizen eats"
    );
}

#[test]
fn two_hungry_citizens_cannot_both_claim_a_single_workstation_output_meal() {
    let navigation = NavigationGrid::new(UVec2::new(12, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let first_citizen;
    let second_citizen;
    let campfire;
    {
        let world = app.world_mut();
        let mut fixture = crate::gameplay::testing::fixtures::SettlementFixtureBuilder::new(
            world,
            SettlementId::new(182),
            "SingleOutputMeal",
        );
        first_citizen = fixture.citizen("Mira", GridPosition::new(0, 1));
        second_citizen = fixture.citizen("Toma", GridPosition::new(0, 2));
        campfire = fixture.building(building_kind("campfire"), GridPosition::new(4, 1));
    }

    for citizen in [first_citizen, second_citizen] {
        app.world_mut()
            .entity_mut(citizen)
            .insert(Needs::default().with_current(need_ids::HUNGER, 100.0));
    }

    run_update_step(&mut app);

    {
        let world = app.world_mut();
        workstation_output_inventory_mut(world, campfire).add_stable(test_id("cooked_fish"), 1);
    }

    run_update_step(&mut app);
    run_fixed_steps(&mut app, 5, Duration::from_secs(1));

    let relieved_count = [first_citizen, second_citizen]
        .into_iter()
        .filter(|citizen| {
            let hunger = app
                .world()
                .entity(*citizen)
                .get::<Needs>()
                .expect("citizen should still have needs")
                .get(need_ids::HUNGER);
            hunger.current < hunger.critical_threshold
        })
        .count();
    assert_eq!(relieved_count, 1);
    assert_eq!(
        workstation_output_inventory(app.world(), campfire)
            .expect("campfire output should exist")
            .amount(test_id("cooked_fish")),
        0
    );
    assert_eq!(
        workstation_output_source_reservation_count(&mut app, campfire, test_id("cooked_fish")),
        0
    );
}

#[test]
fn abandoning_workstation_output_hunger_plan_releases_reservation_and_keeps_food_available() {
    let navigation = NavigationGrid::new(UVec2::new(12, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let citizen;
    let campfire;
    {
        let world = app.world_mut();
        let mut fixture = crate::gameplay::testing::fixtures::SettlementFixtureBuilder::new(
            world,
            SettlementId::new(183),
            "AbandonOutputMeal",
        );
        citizen = fixture.citizen("Mira", GridPosition::new(0, 1));
        campfire = fixture.building(building_kind("campfire"), GridPosition::new(4, 1));
    }

    app.world_mut()
        .entity_mut(citizen)
        .insert(Needs::default().with_current(need_ids::HUNGER, 100.0));

    run_update_step(&mut app);

    {
        let world = app.world_mut();
        workstation_output_inventory_mut(world, campfire).add_stable(test_id("cooked_fish"), 1);
    }

    run_update_step(&mut app);
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));
    assert_eq!(
        workstation_output_source_reservation_count(&mut app, campfire, test_id("cooked_fish")),
        1,
        "the hunger plan should reserve the workstation meal before execution"
    );

    app.world_mut()
        .resource_mut::<Messages<PlanAbandonment>>()
        .write(PlanAbandonment {
            agent: citizen,
            reason: ActivityFailureReason::InvalidDestination,
            lifecycle: JobLifecycle::Blocked,
        });
    app.world_mut()
        .entity_mut(citizen)
        .insert(Needs::default().with_current(need_ids::HUNGER, 0.0));
    run_fixed_steps(&mut app, 2, Duration::from_secs(1));

    assert_eq!(
        workstation_output_source_reservation_count(&mut app, campfire, test_id("cooked_fish")),
        0,
        "abandoning the plan should release the reserved workstation meal"
    );
    assert_eq!(
        workstation_output_inventory(app.world(), campfire)
            .expect("campfire output should exist")
            .amount(test_id("cooked_fish")),
        1,
        "abandoning before pickup should leave the workstation meal available"
    );
}

#[test]
fn timed_consume_work_completes_without_consuming_food_or_relieving_hunger() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(18), "Chewing"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Mira", settlement),
            GridPosition::new(0, 1),
            Needs::default().with_current(need_ids::HUNGER, 50.0),
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("barley_sheaf"),
                    1,
                    crate::gameplay::world::GameTime::default(),
                    &crate::gameplay::world::GameTimeConfig::default(),
                );
                inventory
            },
            StorageAccess::InTransit,
            CurrentIntention::SatisfyNeed(need_ids::HUNGER),
            CurrentActivityPlan::new(
                ActivityPlanOwner::Need(need_ids::HUNGER),
                vec![ActivityPrimitive::timed(ConsumeCarriedResourceWork {
                    resource: test_id("barley_sheaf"),
                    amount: 1,
                    duration: fixed_steps_duration(2),
                })],
            ),
        ))
        .id();

    run_update_step(&mut app);
    run_fixed_steps(&mut app, 3, Duration::from_secs(1));

    let citizen_ref = app.world().entity(citizen);
    let needs = citizen_ref
        .get::<Needs>()
        .expect("citizen should still have needs");
    assert!(
        needs.get(need_ids::HUNGER).current > 50.0,
        "timed chew work should not relieve hunger on its own"
    );
    assert_eq!(
        citizen_ref
            .get::<Inventory>()
            .expect("carried food should remain present")
            .amount(test_id("barley_sheaf")),
        1
    );
    assert!(
        !citizen_ref.contains::<ActiveTimedPrimitive>(),
        "timed primitive should complete through the normal step completion flow"
    );
    assert!(
        !citizen_ref.contains::<CurrentActivityPlan>(),
        "single-step timed chew work should finish the plan"
    );
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
}

#[test]
fn timed_chewing_completion_advances_to_final_consume_step() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(180),
            "ChewingCompletion",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Mira", settlement),
            GridPosition::new(0, 1),
            Needs::default().with_current(need_ids::HUNGER, 90.0),
            {
                let mut inventory = Inventory::default();
                inventory.add_at_time(
                    test_id("barley_sheaf"),
                    1,
                    crate::gameplay::world::GameTime::default(),
                    &crate::gameplay::world::GameTimeConfig::default(),
                );
                inventory
            },
            StorageAccess::InTransit,
            CurrentIntention::SatisfyNeed(need_ids::HUNGER),
            CurrentActivityPlan::new(
                ActivityPlanOwner::Need(need_ids::HUNGER),
                vec![
                    ActivityPrimitive::timed(ConsumeCarriedResourceWork {
                        resource: test_id("barley_sheaf"),
                        amount: 1,
                        duration: fixed_steps_duration(12),
                    }),
                    ActivityPrimitive::instant(ConsumeCarriedResource {
                        resource: test_id("barley_sheaf"),
                        amount: 1,
                        need: need_ids::HUNGER,
                        relief: 70.0,
                    }),
                ],
            ),
        ))
        .id();

    run_update_step(&mut app);
    app.world_mut().trigger(ActivityStepCompleted {
        entity: citizen,
        completed_job: None,
    });
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let citizen_ref = app.world().entity(citizen);
    assert_eq!(
        citizen_ref
            .get::<Inventory>()
            .expect("inventory component may remain but barley should be gone")
            .amount(test_id("barley_sheaf")),
        0
    );
    assert!(
        citizen_ref
            .get::<Needs>()
            .expect("needs should remain present")
            .get(need_ids::HUNGER)
            .current
            < 90.0,
        "final consume should apply hunger relief once chewing completes"
    );
    assert!(!citizen_ref.contains::<CurrentActivityPlan>());
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
}

#[test]
fn timed_rest_work_relieves_rest_need_before_completion() {
    let mut app = App::new();
    app.insert_resource(GameTimeConfig::default());
    let citizen = app
        .world_mut()
        .spawn((
            LivingAgent,
            Needs::default().with_current(need_ids::REST, 60.0),
            CurrentActivityPlan::new(
                ActivityPlanOwner::Roam,
                vec![ActivityPrimitive::timed(RestWork {
                    need: need_ids::REST,
                    target_exhaustion: 0.0,
                    recovery_per_hour: 12.0,
                    duration: fixed_steps_duration(3),
                })],
            ),
        ))
        .id();

    let _ = app
        .world_mut()
        .run_system_once(start_timed_activity_primitives);

    let before_relief = app
        .world()
        .entity(citizen)
        .get::<Needs>()
        .expect("needs should remain present")
        .get(need_ids::REST)
        .current;
    assert!(
        app.world()
            .entity(citizen)
            .contains::<ActiveTimedPrimitive>(),
        "timed rest should materialize an active timed primitive"
    );

    let _ = app
        .world_mut()
        .run_system_once(advance_timed_activity_primitives);

    let after_one_step = app
        .world()
        .entity(citizen)
        .get::<Needs>()
        .expect("needs should remain present")
        .get(need_ids::REST)
        .current;
    assert!(
        after_one_step < before_relief,
        "timed rest should apply partial relief before the timer completes"
    );

    let _ = app
        .world_mut()
        .run_system_once(advance_timed_activity_primitives);

    let after_two_steps = app
        .world()
        .entity(citizen)
        .get::<Needs>()
        .expect("needs should remain present")
        .get(need_ids::REST)
        .current;
    assert!(
        after_two_steps < after_one_step,
        "timed rest should continue relieving exhaustion each fixed step"
    );
    assert!(
        app.world()
            .entity(citizen)
            .contains::<ActiveTimedPrimitive>(),
        "timed rest should still be active before the final tick"
    );

    let _ = app
        .world_mut()
        .run_system_once(advance_timed_activity_primitives);

    let citizen_ref = app.world().entity(citizen);
    assert!(
        citizen_ref.contains::<ActiveTimedPrimitive>(),
        "timed rest should stay active when the original safety timer expires before the live target is reached"
    );
}

#[test]
fn timed_rest_work_extends_past_the_original_safety_timer() {
    let mut app = App::new();
    app.insert_resource(GameTimeConfig::default());
    let citizen = app
        .world_mut()
        .spawn((
            LivingAgent,
            Needs::default().with_current(need_ids::REST, 100.0),
            CurrentActivityPlan::new(
                ActivityPlanOwner::Roam,
                vec![ActivityPrimitive::timed(RestWork {
                    need: need_ids::REST,
                    target_exhaustion: 0.0,
                    recovery_per_hour: 12.0,
                    duration: fixed_steps_duration(1),
                })],
            ),
        ))
        .id();

    let _ = app
        .world_mut()
        .run_system_once(start_timed_activity_primitives);
    let _ = app
        .world_mut()
        .run_system_once(advance_timed_activity_primitives);

    let citizen_ref = app.world().entity(citizen);
    let needs = citizen_ref
        .get::<Needs>()
        .expect("needs should remain present");
    assert!(
        needs.get(need_ids::REST).current < 100.0,
        "rest work should still make bounded progress when the original timer was too short"
    );
    let active = citizen_ref
        .get::<ActiveTimedPrimitive>()
        .expect("rest work should stay active until the target exhaustion is reached");
    assert!(
        active.timer.required() > fixed_steps_duration(1),
        "the safety timer should refresh when more recovery is required"
    );
}

#[test]
fn timed_rest_work_with_zero_rest_completes_on_first_advance() {
    let mut app = App::new();
    app.insert_resource(GameTimeConfig::default());
    let citizen = app
        .world_mut()
        .spawn((
            LivingAgent,
            Needs::default().with_current(need_ids::REST, 0.0),
            CurrentActivityPlan::new(
                ActivityPlanOwner::Roam,
                vec![ActivityPrimitive::timed(RestWork {
                    need: need_ids::REST,
                    target_exhaustion: 0.0,
                    recovery_per_hour: 12.0,
                    duration: fixed_steps_duration(3),
                })],
            ),
        ))
        .id();

    let _ = app
        .world_mut()
        .run_system_once(start_timed_activity_primitives);
    let _ = app
        .world_mut()
        .run_system_once(advance_timed_activity_primitives);

    let citizen_ref = app.world().entity(citizen);
    assert!(
        !citizen_ref.contains::<ActiveTimedPrimitive>(),
        "a citizen who is already fully rested should finish promptly"
    );
}

#[test]
fn timed_rest_work_completion_advances_the_plan_through_normal_recovery_path() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(183), "Rest Done"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Mira", settlement),
            GridPosition::new(0, 1),
            Needs::default().with_current(need_ids::REST, 0.0),
        ))
        .id();
    run_update_step(&mut app);

    let rest_work = RestWork {
        need: need_ids::REST,
        target_exhaustion: 1.0,
        recovery_per_hour: 12.0,
        duration: fixed_steps_duration(3),
    };
    app.world_mut().entity_mut(citizen).insert((
        CurrentIntention::Roam,
        CurrentActivityPlan::new(
            ActivityPlanOwner::Roam,
            vec![ActivityPrimitive::timed(rest_work.clone())],
        ),
        ActiveTimedPrimitive {
            activity: Box::new(rest_work),
            timer: fixed_steps_timer(3),
        },
    ));

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let citizen_ref = app.world().entity(citizen);
    assert!(
        !citizen_ref.contains::<ActiveTimedPrimitive>(),
        "rest work should complete promptly once the live target is satisfied"
    );
    assert!(
        !citizen_ref.contains::<CurrentActivityPlan>(),
        "completion should advance the plan through the normal observer path"
    );
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
}

#[test]
fn timed_rest_work_without_needs_completes_without_panicking() {
    let mut app = App::new();
    app.insert_resource(GameTimeConfig::default());
    let citizen = app
        .world_mut()
        .spawn((
            LivingAgent,
            CurrentActivityPlan::new(
                ActivityPlanOwner::Roam,
                vec![ActivityPrimitive::timed(RestWork {
                    need: need_ids::REST,
                    target_exhaustion: 0.0,
                    recovery_per_hour: 12.0,
                    duration: fixed_steps_duration(2),
                })],
            ),
        ))
        .id();
    app.world_mut().entity_mut(citizen).remove::<Needs>();

    let _ = app
        .world_mut()
        .run_system_once(start_timed_activity_primitives);
    let _ = app
        .world_mut()
        .run_system_once(advance_timed_activity_primitives);
    let _ = app
        .world_mut()
        .run_system_once(advance_timed_activity_primitives);

    let citizen_ref = app.world().entity(citizen);
    assert!(!citizen_ref.contains::<Needs>());
    assert!(!citizen_ref.contains::<ActiveTimedPrimitive>());
}

#[test]
fn dead_workers_release_reservations_and_free_the_job_for_replanning() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(22),
            "Reservation Recovery",
        ))
        .id();
    let citizen_a = spawn_citizen_at(&mut app, settlement, "Ivo", GridPosition::new(0, 1));
    let citizen_b = spawn_citizen_at(&mut app, settlement, "Jae", GridPosition::new(0, 2));
    spawn_public_stash(&mut app, settlement, GridPosition::new(2, 1), 4);
    let site = spawn_construction_site_with_inventory(
        &mut app,
        settlement,
        "Campfire Site",
        GridPosition::new(5, 1),
        building_kind("campfire"),
        10,
    );

    let job_a = spawn_claimed_construction_delivery_job(
        &mut app,
        settlement,
        "Deliver A",
        site,
        citizen_a,
        2,
    );
    let job_b = spawn_claimed_construction_delivery_job(
        &mut app,
        settlement,
        "Deliver B",
        site,
        citizen_b,
        2,
    );

    let plan_a = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen_a, job_a).unwrap()
    };
    let plan_a = materialize_plan(&mut app, citizen_a, plan_a);
    app.world_mut()
        .entity_mut(citizen_a)
        .insert(CurrentIntention::ExecuteSettlementJob(job_a));
    app.world_mut().entity_mut(citizen_a).insert(plan_a);

    let plan_b = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen_b, job_b).unwrap()
    };
    let plan_b = materialize_plan(&mut app, citizen_b, plan_b);
    app.world_mut()
        .entity_mut(citizen_b)
        .insert(CurrentIntention::ExecuteSettlementJob(job_b));
    app.world_mut().entity_mut(citizen_b).insert(plan_b);

    let reservation_count_before = {
        let world = app.world_mut();
        world
            .query_filtered::<
                &crate::gameplay::economy::ReservationState,
                With<ResourceReservation>,
            >()
            .iter(world)
            .filter(|state| state.is_active())
            .count()
    };
    assert_eq!(reservation_count_before, 4);

    app.world_mut()
        .entity_mut(citizen_a)
        .insert(LifeState::Dead);
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let reservation_count_after = {
        let world = app.world_mut();
        world
            .query_filtered::<
                &crate::gameplay::economy::ReservationState,
                With<ResourceReservation>,
            >()
            .iter(world)
            .filter(|state| state.is_active())
            .count()
    };
    assert_eq!(reservation_count_after, 2);
}

#[test]
fn critical_rest_uses_shelter_when_one_is_available() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(18), "Sleepy"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Sera", settlement),
            GridPosition::new(0, 1),
            Needs::default().with_current(need_ids::REST, 90.0),
        ))
        .id();
    let hut = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("hut")),
            GridPosition::new(3, 1),
        ))
        .id();

    run_update_step(&mut app);
    let inside_steps = advance_until_inside_building(&mut app, citizen, hut, 512);
    run_fixed_steps(&mut app, 1, GameplayClockPolicy::FIXED_TIMESTEP);

    let citizen_ref = app.world().entity(citizen);
    assert!(
        inside_steps <= 512,
        "critical rest should reach the shelter and start resting within the probe window"
    );
    let active_rest = citizen_ref
        .get::<ActiveTimedPrimitive>()
        .expect("critical rest should be active inside the shelter")
        .activity
        .as_any()
        .downcast_ref::<RestWork>();
    assert_eq!(
        citizen_ref.get::<InsideBuilding>(),
        Some(&InsideBuilding(hut))
    );
    assert!(
        active_rest.is_some(),
        "critical rest should progress through the timed rest primitive once the citizen enters shelter"
    );
    assert!(
        citizen_ref
            .get::<CurrentActivityPlan>()
            .and_then(CurrentActivityPlan::current)
            .and_then(|step| step.as_timed::<RestWork>())
            .is_some(),
        "the active plan should be on the timed rest step while shelter rest is underway"
    );
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::SatisfyNeed(need_ids::REST))
    );
    assert_eq!(
        app.world()
            .resource::<ShelterSleepOccupancy>()
            .active_sleepers(hut),
        1
    );
    assert_eq!(
        app.world()
            .resource::<ShelterSleepSlotClaims>()
            .claimed_slots(hut),
        1
    );
    assert_eq!(
        citizen_ref
            .get::<ClaimedSleepSlot>()
            .map(|claim| claim.shelter()),
        Some(hut)
    );
}

#[test]
fn shelter_rest_claims_block_overclaiming_the_last_sleep_slot() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    insert_authored_test_construction_catalog(
        app.world_mut(),
        [
            AuthoredConstructionDefinitionBuilder::new("rest_spot_hut", "Rest Spot Hut")
                .with_placeholder_family("rest_spot_hut")
                .with_enterable()
                .with_capability(authored_capability_payload(
                    "shelter",
                    "(occupant_capacity: 4, household_capacity: 1)",
                ))
                .with_rest_spots(&[1.25])
                .with_material_cost("sticks", 12)
                .build(),
        ],
    );
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(191), "Crowded"))
        .id();
    let household = app.world_mut().spawn(HouseholdBundle::new(settlement)).id();
    let first = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Sera", settlement),
            BelongsToHousehold(household),
            GridPosition::new(0, 1),
            Needs::default().with_current(need_ids::REST, 90.0),
        ))
        .id();
    let second = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Tala", settlement),
            BelongsToHousehold(household),
            GridPosition::new(0, 2),
            Needs::default().with_current(need_ids::REST, 90.0),
        ))
        .id();
    let shelter = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("rest_spot_hut")),
            GridPosition::new(3, 1),
        ))
        .id();

    app.world_mut().entity_mut(shelter).insert(ShelterCapacity {
        occupant_capacity: 1,
        household_capacity: 1,
    });
    app.world_mut()
        .entity_mut(household)
        .insert(HouseholdResidence(shelter));
    let plan = CurrentActivityPlan::new(
        ActivityPlanOwner::Need(need_ids::REST),
        vec![
            ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(shelter)),
            ActivityPrimitive::instant(EnterBuilding { building: shelter }),
            ActivityPrimitive::timed(RestWork {
                need: need_ids::REST,
                target_exhaustion: 0.0,
                recovery_per_hour: 8.0,
                duration: GameTimeDuration::from_fixed_steps(8, &GameTimeConfig::default()),
            }),
            ActivityPrimitive::instant(ExitBuilding { building: shelter }),
        ],
    );
    app.world_mut().entity_mut(first).insert(plan.clone());
    app.world_mut().entity_mut(second).insert(plan);
    let _ = app
        .world_mut()
        .run_system_once(claim_sleep_slots_for_rest_plans);
    app.world_mut().flush();
    let _ = app.world_mut().run_system_once(sync_sleep_slot_claims);

    let first_ref = app.world().entity(first);
    let second_ref = app.world().entity(second);
    let first_claim = first_ref.get::<ClaimedSleepSlot>().copied();
    let second_claim = second_ref.get::<ClaimedSleepSlot>().copied();
    assert_eq!(
        usize::from(first_claim.is_some()) + usize::from(second_claim.is_some()),
        1,
        "exactly one citizen should claim the only shelter slot"
    );
    assert!(
        first_claim.map(ClaimedSleepSlot::shelter) == Some(shelter)
            || second_claim.map(ClaimedSleepSlot::shelter) == Some(shelter),
        "the surviving claim should point at the contested shelter"
    );
    assert!(
        first_claim.and_then(ClaimedSleepSlot::rest_spot_slot) == Some(0)
            || second_claim.and_then(ClaimedSleepSlot::rest_spot_slot) == Some(0),
        "the surviving claimant should also reserve the authored rest spot"
    );
    assert_eq!(
        app.world()
            .resource::<ShelterSleepSlotClaims>()
            .claimed_slots(shelter),
        1
    );
    let _ = app.world_mut().run_system_once(sync_rest_spot_claims);
    assert!(
        app.world()
            .resource::<ShelterRestSpotClaims>()
            .is_claimed(shelter, 0),
        "sync should expose the claimed authored rest spot"
    );
}

#[test]
fn stale_sleep_slot_claims_are_cleaned_from_idle_citizens() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    insert_authored_test_construction_catalog(
        app.world_mut(),
        [
            AuthoredConstructionDefinitionBuilder::new("rest_spot_hut", "Rest Spot Hut")
                .with_placeholder_family("rest_spot_hut")
                .with_enterable()
                .with_capability(authored_capability_payload(
                    "shelter",
                    "(occupant_capacity: 4, household_capacity: 1)",
                ))
                .with_rest_spots(&[1.25])
                .with_material_cost("sticks", 12)
                .build(),
        ],
    );
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(192), "Claims"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Lio", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let shelter = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("rest_spot_hut")),
            GridPosition::new(3, 1),
        ))
        .id();

    app.world_mut()
        .entity_mut(citizen)
        .insert(ClaimedSleepSlot::new(shelter).with_rest_spot_slot(0));
    run_fixed_steps(&mut app, 1, GameplayClockPolicy::FIXED_TIMESTEP);

    let citizen_ref = app.world().entity(citizen);
    assert!(
        !citizen_ref.contains::<ClaimedSleepSlot>(),
        "idle citizens should not retain stale sleep-slot claims"
    );
    assert_eq!(
        app.world()
            .resource::<ShelterSleepSlotClaims>()
            .claimed_slots(shelter),
        0
    );
    assert!(
        !app.world()
            .resource::<ShelterRestSpotClaims>()
            .is_claimed(shelter, 0),
        "idle cleanup should also release rest-spot claims"
    );
}

#[test]
fn timed_rest_completion_inside_shelter_executes_exit_building() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(188), "Rest Done"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Tala", settlement),
            GridPosition::new(0, 1),
            Needs::default().with_current(need_ids::REST, 90.0),
        ))
        .id();
    let hut = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("hut")),
            GridPosition::new(3, 1),
        ))
        .id();

    run_update_step(&mut app);
    let inside_steps = advance_until_inside_building(&mut app, citizen, hut, 512);
    run_fixed_steps(&mut app, 1, GameplayClockPolicy::FIXED_TIMESTEP);

    let citizen_ref = app.world().entity(citizen);
    assert!(
        inside_steps <= 512,
        "the citizen should reach active shelter rest before the completion probe continues"
    );
    assert_eq!(
        citizen_ref.get::<InsideBuilding>(),
        Some(&InsideBuilding(hut)),
        "the citizen should reach active rest inside the shelter before completion"
    );
    assert!(
        citizen_ref.contains::<ActiveTimedPrimitive>(),
        "timed rest should still be active after the initial shelter approach"
    );

    let mut completion_steps = 0;
    while app.world().entity(citizen).contains::<InsideBuilding>() && completion_steps < 64 {
        run_fixed_steps(&mut app, 1, Duration::from_secs(1));
        completion_steps += 1;
    }

    let citizen_ref = app.world().entity(citizen);
    assert!(
        completion_steps < 64,
        "shelter rest should eventually complete and exit the building"
    );
    assert!(
        !citizen_ref.contains::<InsideBuilding>(),
        "completed shelter rest should clear the hidden-inside state"
    );
    assert!(
        !citizen_ref.contains::<CurrentActivityPlan>(),
        "completed shelter rest should not leave a stale plan behind"
    );
    assert!(
        !citizen_ref.contains::<ActiveTimedPrimitive>(),
        "completed shelter rest should not leave a stale timed primitive behind"
    );
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let citizen_ref = app.world().entity(citizen);
    let grid_pos = citizen_ref
        .get::<GridPosition>()
        .copied()
        .expect("completing rest inside a shelter should place the citizen on a walkable cell");
    let hut_rect = GridRect::new(3, 1, 2, 2);
    let is_adjacent_to_hut = grid_pos.0.x >= hut_rect.min.x - 1
        && grid_pos.0.x <= hut_rect.max_exclusive().x
        && grid_pos.0.y >= hut_rect.min.y - 1
        && grid_pos.0.y <= hut_rect.max_exclusive().y;
    assert!(
        is_adjacent_to_hut,
        "rest completion should exit the citizen near the hut, got {:?}",
        grid_pos
    );
    assert_eq!(
        app.world()
            .resource::<ShelterSleepOccupancy>()
            .active_sleepers(hut),
        0
    );
    assert_eq!(
        app.world()
            .resource::<ShelterSleepSlotClaims>()
            .claimed_slots(hut),
        0
    );
    assert!(
        !citizen_ref.contains::<ClaimedSleepSlot>(),
        "finishing rest should release the shelter sleep-slot claim"
    );
}

#[test]
fn destroying_rest_shelter_ejects_citizen_and_abandons_rest_plan() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(189), "Collapse"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Rhea", settlement),
            GridPosition::new(0, 1),
            Needs::default().with_current(need_ids::REST, 90.0),
        ))
        .id();
    let hut = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("hut")),
            GridPosition::new(3, 1),
        ))
        .id();

    run_update_step(&mut app);
    let inside_steps = advance_until_inside_building(&mut app, citizen, hut, 512);
    run_fixed_steps(&mut app, 1, GameplayClockPolicy::FIXED_TIMESTEP);

    let citizen_ref = app.world().entity(citizen);
    assert!(
        inside_steps <= 512,
        "the citizen should already be resting inside the shelter before destruction"
    );
    assert_eq!(
        citizen_ref.get::<InsideBuilding>(),
        Some(&InsideBuilding(hut)),
        "the citizen should already be resting inside the shelter before destruction"
    );
    assert!(
        citizen_ref.contains::<ActiveTimedPrimitive>(),
        "timed rest should be active while the citizen is hidden inside the shelter"
    );
    app.world_mut().entity_mut(hut).insert(Health {
        current: 0.0,
        max: 100.0,
    });
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let citizen_ref = app.world().entity(citizen);
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
    assert!(
        !citizen_ref.contains::<CurrentActivityPlan>(),
        "invalid building recovery should abandon the active rest plan"
    );
    assert!(
        !citizen_ref.contains::<ActiveTimedPrimitive>(),
        "abandoning shelter rest should clear the active timed primitive"
    );
    assert!(
        !citizen_ref.contains::<InsideBuilding>(),
        "invalid building recovery should eject the citizen from the shelter"
    );
    assert!(
        citizen_ref.contains::<GridPosition>(),
        "ejected citizens should still have a world position after shelter destruction"
    );
    assert_eq!(
        app.world()
            .resource::<ShelterSleepOccupancy>()
            .active_sleepers(hut),
        0
    );
    assert_eq!(
        app.world()
            .resource::<ShelterSleepSlotClaims>()
            .claimed_slots(hut),
        0
    );
    assert!(
        !citizen_ref.contains::<ClaimedSleepSlot>(),
        "invalid building recovery should release the shelter sleep-slot claim"
    );
}

#[test]
fn death_during_shelter_rest_clears_hidden_inside_state() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(190), "Last Sleep"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ivo", settlement),
            GridPosition::new(0, 1),
            Needs::default().with_current(need_ids::REST, 90.0),
        ))
        .id();
    let hut = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("hut")),
            GridPosition::new(3, 1),
        ))
        .id();

    run_update_step(&mut app);
    let inside_steps = advance_until_inside_building(&mut app, citizen, hut, 512);
    run_fixed_steps(&mut app, 1, GameplayClockPolicy::FIXED_TIMESTEP);

    let citizen_ref = app.world().entity(citizen);
    assert!(
        inside_steps <= 512,
        "the citizen should already be resting inside the shelter before death"
    );
    assert_eq!(
        citizen_ref.get::<InsideBuilding>(),
        Some(&InsideBuilding(hut)),
        "the citizen should already be resting inside the shelter before death"
    );
    app.world_mut().entity_mut(citizen).insert(Health {
        current: 0.0,
        max: 100.0,
    });
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let citizen_ref = app.world().entity(citizen);
    assert_eq!(citizen_ref.get::<LifeState>(), Some(&LifeState::Dead));
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
    assert!(
        !citizen_ref.contains::<CurrentActivityPlan>(),
        "death should clear the active rest plan"
    );
    assert!(
        !citizen_ref.contains::<ActiveTimedPrimitive>(),
        "death should clear the active rest timer"
    );
    assert!(
        !citizen_ref.contains::<InsideBuilding>(),
        "dead citizens should not remain hidden inside the shelter"
    );
    assert!(
        citizen_ref.contains::<GridPosition>(),
        "dead citizens should remain locatable in world space"
    );
    assert_eq!(
        app.world()
            .resource::<ShelterSleepOccupancy>()
            .active_sleepers(hut),
        0
    );
    assert_eq!(
        app.world()
            .resource::<ShelterSleepSlotClaims>()
            .claimed_slots(hut),
        0
    );
    assert!(
        !citizen_ref.contains::<ClaimedSleepSlot>(),
        "death should release the shelter sleep-slot claim"
    );
}

#[test]
fn nonfatal_damage_interrupts_shelter_rest_and_allows_rest_to_resume_later() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(1901),
            "Painful Wake",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Mira", settlement),
            GridPosition::new(0, 1),
            Needs::default().with_current(need_ids::REST, 95.0),
        ))
        .id();
    let hut = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("hut")),
            GridPosition::new(3, 1),
        ))
        .id();

    run_update_step(&mut app);
    let inside_steps = advance_until_inside_building(&mut app, citizen, hut, 512);

    let rest_before_damage = app
        .world()
        .entity(citizen)
        .get::<Needs>()
        .expect("citizen should still have needs")
        .get(need_ids::REST)
        .current;
    assert!(
        inside_steps < 512,
        "the citizen should already be resting inside the shelter before taking damage"
    );
    assert!(
        rest_before_damage > 80.0,
        "the interruption probe should happen while the citizen still wants more rest"
    );
    assert_eq!(
        app.world().entity(citizen).get::<InsideBuilding>(),
        Some(&InsideBuilding(hut))
    );

    app.world_mut().entity_mut(citizen).insert(Health {
        current: 60.0,
        max: 100.0,
    });
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let citizen_ref = app.world().entity(citizen);
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::Idle)
    );
    assert!(
        !citizen_ref.contains::<CurrentActivityPlan>(),
        "damage should abandon the active rest plan"
    );
    assert!(
        !citizen_ref.contains::<ActiveTimedPrimitive>(),
        "damage should clear the active timed rest primitive"
    );
    assert!(
        !citizen_ref.contains::<InsideBuilding>(),
        "damage should wake the citizen out of the shelter"
    );
    assert!(
        !citizen_ref.contains::<ClaimedSleepSlot>(),
        "damage should release the claimed sleep slot"
    );
    assert_eq!(
        app.world()
            .resource::<ShelterSleepSlotClaims>()
            .claimed_slots(hut),
        0
    );
    assert!(
        citizen_ref
            .get::<Needs>()
            .expect("citizen should still have needs")
            .get(need_ids::REST)
            .current
            <= rest_before_damage,
        "damage should preserve the rest relief already gained before the interruption"
    );

    *app.world_mut().resource_mut::<GameTime>() = GameTime::new(1, Season::Spring, 2, 22);
    app.world_mut()
        .get_mut::<Needs>(citizen)
        .expect("citizen should still have needs")
        .get_mut(need_ids::REST)
        .current = 90.0;

    let resumed_steps = advance_until_inside_building(&mut app, citizen, hut, 512);
    assert!(
        resumed_steps < 512,
        "after waking from damage, the citizen should still be able to seek rest again later"
    );
    assert_eq!(
        app.world().entity(citizen).get::<InsideBuilding>(),
        Some(&InsideBuilding(hut)),
        "after waking from damage, the citizen should be able to re-enter the shelter for rest"
    );
    assert!(
        app.world().entity(citizen).contains::<ClaimedSleepSlot>(),
        "resumed rest should reacquire a shelter sleep-slot claim"
    );
}

#[test]
fn in_place_rest_stays_active_after_falling_below_critical() {
    let navigation = NavigationGrid::new(UVec2::new(4, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(186), "Sleepy"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Nia", settlement),
            GridPosition::new(1, 1),
            Needs::default().with_current(need_ids::REST, 90.0),
        ))
        .id();

    run_update_step(&mut app);
    run_fixed_steps(&mut app, 2, Duration::from_secs(1));
    {
        let world = app.world_mut();
        let mut citizen_entity = world.entity_mut(citizen);
        let mut needs = citizen_entity.get_mut::<Needs>().unwrap();
        needs.get_mut(need_ids::REST).current = 79.0;
    }
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let citizen_ref = app.world().entity(citizen);
    let rest = citizen_ref
        .get::<Needs>()
        .expect("citizen should still have needs")
        .get(need_ids::REST);
    assert!(
        rest.current < rest.critical_threshold,
        "timed rest should continue past the critical threshold"
    );
    assert!(
        citizen_ref
            .get::<CurrentActivityPlan>()
            .and_then(CurrentActivityPlan::current)
            .and_then(|step| step.as_timed::<RestWork>())
            .is_some(),
        "the timed rest plan should remain active after the citizen is no longer critical"
    );
    assert!(
        citizen_ref.contains::<ActiveTimedPrimitive>(),
        "rest execution should keep its active timed primitive while finishing the sleep"
    );
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::SatisfyNeed(need_ids::REST))
    );
}

#[test]
fn critical_hunger_can_interrupt_an_active_rest_plan() {
    let navigation = NavigationGrid::new(UVec2::new(4, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(187), "Interrupted"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(1, 1),
            Needs::default()
                .with_current(need_ids::REST, 79.0)
                .with_current(need_ids::HUNGER, 90.0),
            CurrentIntention::SatisfyNeed(need_ids::REST),
            CurrentActivityPlan::new(
                ActivityPlanOwner::Need(need_ids::REST),
                vec![ActivityPrimitive::timed(expected_citizen_rest_work(
                    79.0,
                    RestRecoveryContext::InPlace,
                ))],
            ),
        ))
        .id();

    run_update_step(&mut app);
    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let citizen_ref = app.world().entity(citizen);
    assert_eq!(
        citizen_ref.get::<CurrentIntention>(),
        Some(&CurrentIntention::SatisfyNeed(need_ids::HUNGER))
    );
    assert!(
        !citizen_ref.contains::<CurrentActivityPlan>(),
        "a higher-priority critical need should clear the active rest plan"
    );
    assert!(
        !citizen_ref.contains::<ActiveTimedPrimitive>(),
        "interrupting rest for hunger should also clear the timed rest primitive"
    );
}

#[test]
fn claimed_jobs_reopen_when_the_worker_dies() {
    let mut app = citizen_job_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(4), "Delta"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((CitizenBundle::new("Dane", settlement), LifeState::Dead))
        .id();
    let source = app.world_mut().spawn(GridPosition::new(2, 2)).id();
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Dead claim", settlement),
            JobKind::Harvest,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(source)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 1, 5),
            ClaimedByWorker(citizen),
        ))
        .id();

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert!(app.world().entity(job).get::<ClaimedByWorker>().is_none());
    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
}

#[test]
fn critical_hunger_preempts_claimed_jobs_and_reopens_them_next_tick() {
    let mut app = citizen_job_test_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(3), "Gamma"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Aster", settlement),
            PhysicalPosition(Vec2::new(0.5, 0.5)),
            PreviousPhysicalPosition(Vec2::new(0.5, 0.5)),
            Needs::default().with_current(need_ids::HUNGER, 90.0),
        ))
        .id();
    let source = app.world_mut().spawn(GridPosition::new(2, 0)).id();
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Claimed harvest", settlement),
            JobKind::Harvest,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(source)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 1, 5),
            ClaimedByWorker(citizen),
        ))
        .id();

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::SatisfyNeed(need_ids::HUNGER))
    );
    assert!(app.world().entity(job).get::<ClaimedByWorker>().is_none());
    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Suspended)
    );

    {
        let world = app.world_mut();
        let mut citizen_entity = world.entity_mut(citizen);
        let mut needs = citizen_entity.get_mut::<Needs>().unwrap();
        needs.get_mut(need_ids::HUNGER).current = 0.0;
    }

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Claimed)
    );
    assert_eq!(
        app.world().entity(job).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(citizen))
    );
    assert_eq!(
        app.world().entity(citizen).get::<CurrentIntention>(),
        Some(&CurrentIntention::ExecuteSettlementJob(job))
    );
}
