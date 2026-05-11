// Keep the shared AI test vocabulary local to the AI test family.

use bevy::ecs::system::{RunSystemOnce, SystemState};

use super::support::*;
use crate::gameplay::construction::catalog::{
    AuthoredBuildingCapabilityAsset, AuthoredConstructionDefinitionAsset,
};
use crate::gameplay::construction::components::{RestQuality, ShelterCapacity};
use crate::gameplay::construction::{
    AuthoredConstructionDefinitionBuilder, insert_authored_test_construction_catalog,
};
use crate::gameplay::economy::test_support::test_node_kind;
use crate::gameplay::testing::performance::{PerformanceCollector, install_performance_collection};
use crate::gameplay::world::{ForestLifecycleStage, HarvestFacetSeed};
use crate::prelude::*;

fn materialize_plan(
    app: &mut App,
    agent: Entity,
    plan: DeferredActivityPlan,
) -> CurrentActivityPlan {
    plan.materialize(app.world_mut(), agent).unwrap()
}

fn ai_intentions_metric_counter(collector: &PerformanceCollector, counter: &str) -> u64 {
    collector
        .snapshot()
        .into_iter()
        .find(|metric_group| metric_group.name == "AiIntentions")
        .and_then(|metric_group| metric_group.counters.get(counter).copied())
        .unwrap_or_default()
}

fn ai_planning_metric_counter(collector: &PerformanceCollector, counter: &str) -> u64 {
    collector
        .snapshot()
        .into_iter()
        .find(|metric_group| metric_group.name == "AiPlanning")
        .and_then(|metric_group| metric_group.counters.get(counter).copied())
        .unwrap_or_default()
}

fn set_sleep_slot_claims(app: &mut App, claims: &[(Entity, Entity)]) {
    let mut claims_by_shelter = HashMap::<Entity, BTreeSet<Entity>>::new();
    for (shelter, claimer) in claims {
        claims_by_shelter
            .entry(*shelter)
            .or_default()
            .insert(*claimer);
    }
    app.world_mut()
        .resource_mut::<ShelterSleepSlotClaims>()
        .replace(claims_by_shelter);
}

fn set_rest_spot_claims(app: &mut App, claims: &[(Entity, u8)]) {
    let mut claims_by_shelter = HashMap::<Entity, BTreeSet<u8>>::new();
    for (shelter, slot) in claims {
        claims_by_shelter.entry(*shelter).or_default().insert(*slot);
    }
    app.world_mut()
        .resource_mut::<ShelterRestSpotClaims>()
        .replace(claims_by_shelter);
}

fn run_decide_gate_schedule(schedule: &mut Schedule, app: &mut App) {
    schedule.run(app.world_mut());
}

#[test]
fn citizen_roam_plans_move_to_frontier_area() {
    let navigation = NavigationGrid::new(UVec2::new(4, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(57), "Roam"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Scout", GridPosition::new(0, 0));
    crate::gameplay::world::testing::exploration::discover_cells_for_tests(
        app.world_mut(),
        [GridPosition::new(0, 0), GridPosition::new(1, 0)],
    );

    let plan =
        build_citizen_activity_plan_for_test(app.world_mut(), citizen, CurrentIntention::Roam)
            .expect("roam intention should materialize a frontier move");
    let plan = materialize_plan(&mut app, citizen, plan);

    assert_eq!(plan.owner(), ActivityPlanOwner::Roam);
    assert_eq!(
        plan.current(),
        Some(&ActivityPrimitive::Movement(MovementPrimitive::MoveToArea(
            GridRect::new(1, 0, 1, 1),
        )))
    );
}

#[test]
fn citizen_roam_plan_fails_cleanly_when_no_frontier_exists() {
    let navigation = NavigationGrid::new(UVec2::new(4, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(58), "No Frontier"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Scout", GridPosition::new(0, 0));
    crate::gameplay::world::testing::exploration::reveal_entire_world_for_tests(app.world_mut());

    let plan =
        build_citizen_activity_plan_for_test(app.world_mut(), citizen, CurrentIntention::Roam);

    assert_eq!(plan, Err(ActivityFailureReason::InvalidDestination));
}

fn authored_capability_payload(id: &str, payload: &str) -> AuthoredBuildingCapabilityAsset {
    AuthoredBuildingCapabilityAsset {
        id: id.to_string(),
        payload: Some(ron::de::from_str(payload).expect("test capability payload should parse")),
    }
}

fn authored_rest_test_shelter(
    id: &str,
    rest_quality: Option<f32>,
) -> AuthoredConstructionDefinitionAsset {
    let builder = AuthoredConstructionDefinitionBuilder::new(id, id)
        .with_placeholder_family(id)
        .with_enterable()
        .with_capability(authored_capability_payload(
            "shelter",
            "(occupant_capacity: 4, household_capacity: 1)",
        ))
        .with_material_cost("sticks", 4);
    let builder = if let Some(multiplier) = rest_quality {
        builder.with_capability(authored_capability_payload(
            "rest_quality",
            &format!("(multiplier: {multiplier})"),
        ))
    } else {
        builder
    };
    builder.build()
}

fn authored_rest_spot_test_shelter(
    id: &str,
    rest_quality: Option<f32>,
    rest_spot_qualities: &[f32],
) -> AuthoredConstructionDefinitionAsset {
    let builder = AuthoredConstructionDefinitionBuilder::new(id, id)
        .with_placeholder_family(id)
        .with_enterable()
        .with_capability(authored_capability_payload(
            "shelter",
            "(occupant_capacity: 4, household_capacity: 1)",
        ))
        .with_rest_spots(rest_spot_qualities)
        .with_material_cost("sticks", 4);
    let builder = if let Some(multiplier) = rest_quality {
        builder.with_capability(authored_capability_payload(
            "rest_quality",
            &format!("(multiplier: {multiplier})"),
        ))
    } else {
        builder
    };
    builder.build()
}

#[test]
fn hunger_planning_reserves_food_and_blocks_a_second_hungry_citizen() {
    let navigation = NavigationGrid::new(UVec2::new(6, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(20), "Food Claims"))
        .id();
    let citizen_a = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Ari", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let citizen_b = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Bea", settlement),
            GridPosition::new(0, 2),
        ))
        .id();
    app.world_mut().spawn((
        Name::new("Food Stash"),
        BelongsToSettlement(settlement),
        GridPosition::new(3, 1),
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
        StorageAccess::Public,
    ));

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen_a, need_ids::HUNGER).unwrap()
    };
    assert_eq!(plan.owner(), ActivityPlanOwner::Need(need_ids::HUNGER));
    let plan = materialize_plan(&mut app, citizen_a, plan);
    assert_eq!(plan.reservations().len(), 1);
    app.world_mut().entity_mut(citizen_a).insert(plan);

    let second_result = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen_b, need_ids::HUNGER)
    };

    assert_eq!(second_result, Err(ActivityFailureReason::MissingResource));
}

#[test]
#[allow(clippy::too_many_lines)]
fn finite_public_storage_capacity_reservations_block_competing_harvest_plans() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(21),
            "Capacity Claims",
        ))
        .id();
    let citizen_a = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Cora", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let citizen_b = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Dane", settlement),
            GridPosition::new(0, 2),
        ))
        .id();
    app.world_mut().spawn((
        Name::new("Storage Hut"),
        BelongsToSettlement(settlement),
        GridPosition::new(6, 1),
        Inventory::default(),
        StorageAccess::Public,
        PublicStorageCapacity(1),
    ));
    let node_a = app
        .world_mut()
        .spawn((
            Name::new("North Sticks"),
            ResourceNode,
            GridPosition::new(2, 1),
            ResourceNodeStock::new(test_id("sticks"), 1),
        ))
        .id();
    let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
        app.world_mut(),
        node_a,
        crate::gameplay::world::HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("sticks"), 1),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        },
    );
    let node_b = app
        .world_mut()
        .spawn((
            Name::new("South Sticks"),
            ResourceNode,
            GridPosition::new(2, 2),
            ResourceNodeStock::new(test_id("sticks"), 1),
        ))
        .id();
    let _ = crate::gameplay::world::runtime::spawn_harvest_facet(
        app.world_mut(),
        node_b,
        crate::gameplay::world::HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("sticks"), 1),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        },
    );
    reveal_cells_for_tests(
        app.world_mut(),
        [
            GridPosition::new(0, 1),
            GridPosition::new(0, 2),
            GridPosition::new(2, 1),
            GridPosition::new(2, 2),
            GridPosition::new(6, 1),
        ],
    );
    let job_a = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Harvest north", settlement),
            JobKind::Harvest,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(node_a)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobResourceAmount {
                resource: test_id("sticks"),
                amount: 1,
            },
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 1, 1),
            ClaimedByWorker(citizen_a),
        ))
        .id();
    let job_b = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Harvest south", settlement),
            JobKind::Harvest,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(node_b)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobResourceAmount {
                resource: test_id("sticks"),
                amount: 1,
            },
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 1, 1),
            ClaimedByWorker(citizen_b),
        ))
        .id();

    let plan_a = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen_a, job_a).unwrap()
    };
    let plan_a = materialize_plan(&mut app, citizen_a, plan_a);
    assert_eq!(plan_a.reservations().len(), 2);
    app.world_mut().entity_mut(citizen_a).insert(plan_a);

    let plan_b = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen_b, job_b)
    };

    assert_eq!(plan_b, Err(ActivityFailureReason::NoUsablePublicStorage));
}

#[test]
#[allow(clippy::too_many_lines)]
fn repeated_capacity_retries_do_not_leak_reservations_for_three_harvesters() {
    let navigation = NavigationGrid::new(UVec2::new(8, 5), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(22),
            "Capacity Retries",
        ))
        .id();
    let citizens = spawn_citizen_squad_at(
        &mut app,
        settlement,
        &[
            ("Ari", GridPosition::new(0, 1)),
            ("Bea", GridPosition::new(0, 2)),
            ("Cora", GridPosition::new(0, 3)),
        ],
    );
    app.world_mut().spawn((
        Name::new("Storage Hut"),
        BelongsToSettlement(settlement),
        GridPosition::new(6, 2),
        Inventory::default(),
        StorageAccess::Public,
        PublicStorageCapacity(2),
    ));

    let jobs: Vec<_> = ["North Sticks", "Middle Sticks", "South Sticks"]
        .into_iter()
        .zip([1_i32, 2, 3])
        .zip(citizens.iter().copied())
        .map(|((name, y), citizen)| {
            let node = spawn_resource_node_with_facets(
                &mut app,
                name,
                GridPosition::new(2, y),
                node_kinds::STICK_SCRUB,
                &[HarvestFacetSeed {
                    stock: ResourceNodeStock::new(test_id("sticks"), 1),
                    access: crate::gameplay::economy::test_harvest_access_requirement(
                        "adjacent_walkable",
                    ),
                    renewal: None,
                    authored_renewal_profile: None,
                    seasonal_profile: None,
                    seasonal_state: None,
                    annual_restock: None,
                    harvest_work: None,
                }],
            );
            spawn_claimed_harvest_job(
                &mut app,
                settlement,
                name,
                node,
                citizen,
                test_id("sticks"),
                1,
            )
        })
        .collect();

    let plan_a = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizens[0], jobs[0]).unwrap()
    };
    let plan_a = materialize_plan(&mut app, citizens[0], plan_a);
    app.world_mut().entity_mut(citizens[0]).insert(plan_a);

    let plan_b = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizens[1], jobs[1]).unwrap()
    };
    let plan_b = materialize_plan(&mut app, citizens[1], plan_b);
    app.world_mut().entity_mut(citizens[1]).insert(plan_b);

    for _ in 0..3 {
        let result = {
            let world = app.world_mut();
            build_job_activity_plan_for_test(world, citizens[2], jobs[2])
        };
        assert_eq!(result, Err(ActivityFailureReason::NoUsablePublicStorage));

        let reservation_count = {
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
        assert_eq!(
            reservation_count, 4,
            "two successful plans should keep exactly four reservations while the third retries"
        );
    }
}

#[test]
fn claimed_harvest_job_without_public_storage_fails_with_no_usable_public_storage() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(115),
            "HarvestNoStorage",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Harvester", GridPosition::new(0, 1));
    let node = spawn_resource_node_with_facets(
        &mut app,
        "Loose Sticks",
        GridPosition::new(2, 1),
        node_kinds::STICK_SCRUB,
        &[HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("sticks"), 2),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        }],
    );
    let job = spawn_claimed_harvest_job(
        &mut app,
        settlement,
        "Harvest sticks",
        node,
        citizen,
        test_id("sticks"),
        1,
    );

    let result = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job)
    };

    assert_eq!(result, Err(ActivityFailureReason::NoUsablePublicStorage));
}

// Rest baseline for the timed-rest epic:
// - Preserve target selection priority from these characterization tests:
//   assigned household residence in the current settlement, then nearest shelter, then rest in place.
// - Preserve shelter wrapping shape for enterable vs non-enterable shelters.
// - Keep asserting the timed `RestWork` plan shape so future changes do not reintroduce a hidden
//   instant-rest compatibility path.
#[test]
fn critical_rest_prefers_assigned_household_residence_over_a_nearer_shelter() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(81), "Sleepy"))
        .id();
    let household = app.world_mut().spawn(HouseholdBundle::new(settlement)).id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Sera", settlement),
            BelongsToHousehold(household),
            GridPosition::new(0, 1),
            Needs::default().with_current(need_ids::REST, 90.0),
        ))
        .id();
    let nearer_hut = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("hut")),
            GridPosition::new(1, 1),
        ))
        .id();
    let home_hut = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("hut")),
            GridPosition::new(4, 1),
        ))
        .id();
    app.world_mut()
        .entity_mut(household)
        .insert(HouseholdResidence(home_hut));

    run_update_step(&mut app);
    let home_quality = planned_shelter_rest_quality_for_test(&mut app, citizen, home_hut);

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::REST).unwrap()
    };

    assert_eq!(
        plan.current(),
        Some(ActivityPrimitive::Movement(
            MovementPrimitive::MoveToEntity(home_hut)
        ))
    );
    assert_ne!(nearer_hut, home_hut);
    let rest = plan
        .steps()
        .iter()
        .find_map(|step| step.as_timed::<RestWork>())
        .expect("rest plan should include timed rest work");
    assert_eq!(
        rest,
        &expected_citizen_rest_work(
            90.0,
            RestRecoveryContext::Shelter {
                quality: home_quality,
                residence: true,
                crowding_multiplier: 1.0,
            },
        )
    );
}

#[test]
fn critical_rest_uses_available_shelter_when_assigned_residence_is_full() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(193), "Sleepy"))
        .id();
    let household = app.world_mut().spawn(HouseholdBundle::new(settlement)).id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Sera", settlement),
            BelongsToHousehold(household),
            GridPosition::new(0, 1),
            Needs::default().with_current(need_ids::REST, 90.0),
        ))
        .id();
    let fallback_hut = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("hut")),
            GridPosition::new(2, 1),
        ))
        .id();
    let home_hut = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("hut")),
            GridPosition::new(4, 1),
        ))
        .id();
    let blocker = app.world_mut().spawn_empty().id();
    app.world_mut()
        .entity_mut(household)
        .insert(HouseholdResidence(home_hut));
    app.world_mut()
        .entity_mut(home_hut)
        .insert(ShelterCapacity {
            occupant_capacity: 1,
            household_capacity: 1,
        });

    run_update_step(&mut app);
    set_sleep_slot_claims(&mut app, &[(home_hut, blocker)]);

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::REST).unwrap()
    };

    assert_eq!(
        plan.current(),
        Some(ActivityPrimitive::Movement(
            MovementPrimitive::MoveToEntity(fallback_hut)
        ))
    );
}

#[test]
fn critical_rest_slows_when_planned_into_a_crowded_shelter() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(196), "Sleepy"))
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
            ShelterCapacity {
                occupant_capacity: 2,
                household_capacity: 1,
            },
        ))
        .id();
    let blocker = app.world_mut().spawn_empty().id();

    run_update_step(&mut app);
    let hut_quality = planned_shelter_rest_quality_for_test(&mut app, citizen, hut);
    set_sleep_slot_claims(&mut app, &[(hut, blocker)]);

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::REST).unwrap()
    };
    let rest = plan
        .steps()
        .iter()
        .find_map(|step| step.as_timed::<RestWork>())
        .expect("rest plan should include timed rest work");

    assert_eq!(
        rest,
        &expected_citizen_rest_work(
            90.0,
            RestRecoveryContext::Shelter {
                quality: hut_quality,
                residence: false,
                crowding_multiplier: default_need_catalog()
                    .rest_recovery_policy()
                    .shelter_crowding_multiplier(2),
            },
        )
    );
    assert!(
        rest.recovery_per_hour
            < expected_citizen_rest_work(
                90.0,
                RestRecoveryContext::Shelter {
                    quality: hut_quality,
                    residence: false,
                    crowding_multiplier: 1.0,
                },
            )
            .recovery_per_hour,
        "crowded shelter rest should recover more slowly than the same shelter when empty"
    );
}

#[test]
fn critical_rest_prefers_assigned_rest_spot_over_other_available_spots() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    insert_authored_test_construction_catalog(
        app.world_mut(),
        [authored_rest_spot_test_shelter(
            "bed_hut",
            Some(1.1),
            &[1.15, 1.6],
        )],
    );
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(197),
            "Assigned Bed",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Sera", settlement),
            GridPosition::new(0, 1),
            Needs::default().with_current(need_ids::REST, 90.0),
        ))
        .id();
    let shelter = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("bed_hut")),
            GridPosition::new(3, 1),
        ))
        .id();
    app.world_mut()
        .entity_mut(citizen)
        .insert(AssignedRestSpot::new(shelter, 0));

    run_update_step(&mut app);

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::REST).unwrap()
    };
    let rest = plan
        .steps()
        .iter()
        .find_map(|step| step.as_timed::<RestWork>())
        .expect("rest plan should include timed rest work");

    assert_eq!(
        rest,
        &expected_citizen_rest_work(
            90.0,
            RestRecoveryContext::Shelter {
                quality: Some(1.15),
                residence: false,
                crowding_multiplier: 1.0,
            },
        )
    );
}

#[test]
fn critical_rest_uses_household_assigned_rest_spot_from_residence_sync() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    insert_authored_test_construction_catalog(
        app.world_mut(),
        [authored_rest_spot_test_shelter(
            "bed_hut",
            Some(1.1),
            &[1.15, 1.6],
        )],
    );
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(297),
            "Household Beds",
        ))
        .id();
    let household = app.world_mut().spawn(HouseholdBundle::new(settlement)).id();
    let first_citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Aster", settlement),
            BelongsToHousehold(household),
            GridPosition::new(0, 1),
            Needs::default().with_current(need_ids::REST, 90.0),
        ))
        .id();
    let second_citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Mina", settlement),
            BelongsToHousehold(household),
            GridPosition::new(0, 2),
            Needs::default().with_current(need_ids::REST, 90.0),
        ))
        .id();
    let shelter = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("bed_hut")),
            GridPosition::new(3, 1),
        ))
        .id();
    app.world_mut()
        .entity_mut(household)
        .insert(HouseholdResidence(shelter));

    run_update_step(&mut app);
    let _ = app
        .world_mut()
        .run_system_once(crate::gameplay::settlement::sync_household_bed_assignments);

    let slot_zero_citizen = [first_citizen, second_citizen]
        .into_iter()
        .find(|citizen| {
            app.world()
                .get::<AssignedRestSpot>(*citizen)
                .is_some_and(|spot| spot == &AssignedRestSpot::new(shelter, 0))
        })
        .expect("one household member should receive slot 0");
    let slot_one_citizen = [first_citizen, second_citizen]
        .into_iter()
        .find(|citizen| {
            app.world()
                .get::<AssignedRestSpot>(*citizen)
                .is_some_and(|spot| spot == &AssignedRestSpot::new(shelter, 1))
        })
        .expect("one household member should receive slot 1");

    assert_eq!(
        app.world().get::<AssignedRestSpot>(slot_zero_citizen),
        Some(&AssignedRestSpot::new(shelter, 0))
    );
    assert_eq!(
        app.world().get::<AssignedRestSpot>(slot_one_citizen),
        Some(&AssignedRestSpot::new(shelter, 1))
    );

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, slot_one_citizen, need_ids::REST).unwrap()
    };
    let rest = plan
        .steps()
        .iter()
        .find_map(|step| step.as_timed::<RestWork>())
        .expect("rest plan should include timed rest work");

    assert_eq!(
        rest,
        &expected_citizen_rest_work(
            90.0,
            RestRecoveryContext::Shelter {
                quality: Some(1.6),
                residence: true,
                crowding_multiplier: 1.0,
            },
        )
    );
}

#[test]
fn critical_rest_uses_other_available_rest_spot_when_assigned_one_is_taken() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    insert_authored_test_construction_catalog(
        app.world_mut(),
        [authored_rest_spot_test_shelter(
            "bed_hut",
            Some(1.1),
            &[1.2, 1.6],
        )],
    );
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(198),
            "Fallback Bed",
        ))
        .id();
    let household = app.world_mut().spawn(HouseholdBundle::new(settlement)).id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Sera", settlement),
            BelongsToHousehold(household),
            GridPosition::new(0, 1),
            Needs::default().with_current(need_ids::REST, 90.0),
        ))
        .id();
    let shelter = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("bed_hut")),
            GridPosition::new(3, 1),
        ))
        .id();
    app.world_mut()
        .entity_mut(household)
        .insert(HouseholdResidence(shelter));
    app.world_mut()
        .entity_mut(citizen)
        .insert(AssignedRestSpot::new(shelter, 1));

    run_update_step(&mut app);
    set_rest_spot_claims(&mut app, &[(shelter, 1)]);

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::REST).unwrap()
    };
    let rest = plan
        .steps()
        .iter()
        .find_map(|step| step.as_timed::<RestWork>())
        .expect("rest plan should include timed rest work");

    assert_eq!(
        rest,
        &expected_citizen_rest_work(
            90.0,
            RestRecoveryContext::Shelter {
                quality: Some(1.2),
                residence: true,
                crowding_multiplier: 1.0,
            },
        )
    );
}

#[test]
fn critical_rest_falls_back_to_shelter_quality_when_rest_spots_are_unavailable() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    insert_authored_test_construction_catalog(
        app.world_mut(),
        [authored_rest_spot_test_shelter(
            "bed_hut",
            Some(1.05),
            &[1.4],
        )],
    );
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(199), "No Bed"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Sera", settlement),
            GridPosition::new(0, 1),
            Needs::default().with_current(need_ids::REST, 90.0),
        ))
        .id();
    let shelter = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("bed_hut")),
            GridPosition::new(3, 1),
        ))
        .id();
    app.world_mut()
        .entity_mut(citizen)
        .insert(AssignedRestSpot::new(shelter, 0));

    run_update_step(&mut app);
    set_rest_spot_claims(&mut app, &[(shelter, 0)]);

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::REST).unwrap()
    };
    let rest = plan
        .steps()
        .iter()
        .find_map(|step| step.as_timed::<RestWork>())
        .expect("rest plan should include timed rest work");

    assert_eq!(
        rest,
        &expected_citizen_rest_work(
            90.0,
            RestRecoveryContext::Shelter {
                quality: Some(1.05),
                residence: false,
                crowding_multiplier: 1.0,
            },
        )
    );
}

#[test]
fn critical_rest_skips_full_nearest_shelter_for_next_available_shelter() {
    let navigation = NavigationGrid::new(UVec2::new(12, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(194), "Sleepy"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Sera", settlement),
            GridPosition::new(0, 1),
            Needs::default().with_current(need_ids::REST, 90.0),
        ))
        .id();
    let full_near_hut = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("hut")),
            GridPosition::new(2, 1),
        ))
        .id();
    let available_far_hut = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("hut")),
            GridPosition::new(6, 1),
        ))
        .id();
    let blocker = app.world_mut().spawn_empty().id();
    app.world_mut()
        .entity_mut(full_near_hut)
        .insert(ShelterCapacity {
            occupant_capacity: 1,
            household_capacity: 1,
        });

    run_update_step(&mut app);
    set_sleep_slot_claims(&mut app, &[(full_near_hut, blocker)]);

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::REST).unwrap()
    };

    assert_eq!(
        plan.current(),
        Some(ActivityPrimitive::Movement(
            MovementPrimitive::MoveToEntity(available_far_hut)
        ))
    );
}

#[test]
fn critical_rest_falls_back_to_in_place_when_all_shelters_are_full() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(195), "Sleepy"))
        .id();
    let household = app.world_mut().spawn(HouseholdBundle::new(settlement)).id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Sera", settlement),
            BelongsToHousehold(household),
            GridPosition::new(0, 1),
            Needs::default().with_current(need_ids::REST, 90.0),
        ))
        .id();
    let home_hut = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("hut")),
            GridPosition::new(3, 1),
        ))
        .id();
    let other_hut = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("hut")),
            GridPosition::new(5, 1),
        ))
        .id();
    let home_blocker = app.world_mut().spawn_empty().id();
    let other_blocker = app.world_mut().spawn_empty().id();
    app.world_mut()
        .entity_mut(household)
        .insert(HouseholdResidence(home_hut));
    app.world_mut()
        .entity_mut(home_hut)
        .insert(ShelterCapacity {
            occupant_capacity: 1,
            household_capacity: 1,
        });
    app.world_mut()
        .entity_mut(other_hut)
        .insert(ShelterCapacity {
            occupant_capacity: 1,
            household_capacity: 1,
        });

    run_update_step(&mut app);
    set_sleep_slot_claims(
        &mut app,
        &[(home_hut, home_blocker), (other_hut, other_blocker)],
    );

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::REST).unwrap()
    };

    assert!(
        plan.current()
            .is_some_and(|step| step.is_timed::<RestWork>())
    );
    assert!(plan.steps()[0].as_timed::<RestWork>().is_some());
    assert_eq!(plan.steps().len(), 1);
}

#[test]
fn construction_queries_surface_authored_rest_quality_for_shelters() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    insert_authored_test_construction_catalog(
        app.world_mut(),
        [authored_rest_test_shelter("rest_mat", Some(1.4))],
    );
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(181), "Sleepy"))
        .id();
    let shelter = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("rest_mat")),
            GridPosition::new(3, 1),
        ))
        .id();

    run_update_step(&mut app);

    let quality = {
        let world = app.world_mut();
        let mut system_state = SystemState::<PlanningParams>::new(world);
        let planning = system_state.get(world);
        planning.construction.shelter_rest_quality(shelter)
    };

    assert_eq!(quality, Some(RestQuality { multiplier: 1.4 }));
}

#[test]
fn construction_queries_return_none_for_missing_and_placeholder_rest_quality() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    insert_authored_test_construction_catalog(
        app.world_mut(),
        [authored_rest_test_shelter("rough_shelter", None)],
    );
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(182), "Sleepy"))
        .id();
    let authored_shelter = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("rough_shelter")),
            GridPosition::new(3, 1),
        ))
        .id();
    let placeholder_shelter = app
        .world_mut()
        .spawn((
            BelongsToSettlement(settlement),
            GridPosition::new(5, 1),
            ShelterCapacity {
                occupant_capacity: 2,
                household_capacity: 1,
            },
        ))
        .id();

    run_update_step(&mut app);

    let (authored_quality, placeholder_quality) = {
        let world = app.world_mut();
        let mut system_state = SystemState::<PlanningParams>::new(world);
        let planning = system_state.get(world);
        (
            planning.construction.shelter_rest_quality(authored_shelter),
            planning
                .construction
                .shelter_rest_quality(placeholder_shelter),
        )
    };

    assert_eq!(authored_quality, None);
    assert_eq!(placeholder_quality, None);
}

#[test]
fn rest_plan_prefers_assigned_residence_even_when_generic_shelter_is_more_comfortable() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    insert_authored_test_construction_catalog(
        app.world_mut(),
        [
            authored_rest_test_shelter("cozy_home", Some(1.4)),
            authored_rest_test_shelter("luxury_shelter", Some(2.0)),
        ],
    );
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(183), "Sleepy"))
        .id();
    let household = app.world_mut().spawn(HouseholdBundle::new(settlement)).id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Sera", settlement),
            BelongsToHousehold(household),
            GridPosition::new(0, 1),
            Needs::default().with_current(need_ids::REST, 90.0),
        ))
        .id();
    let luxury_shelter = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("luxury_shelter")),
            GridPosition::new(1, 1),
        ))
        .id();
    let cozy_home = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("cozy_home")),
            GridPosition::new(4, 1),
        ))
        .id();
    app.world_mut()
        .entity_mut(household)
        .insert(HouseholdResidence(cozy_home));

    run_update_step(&mut app);
    let cozy_home_quality = planned_shelter_rest_quality_for_test(&mut app, citizen, cozy_home);

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::REST).unwrap()
    };

    assert_eq!(
        plan.current(),
        Some(ActivityPrimitive::Movement(
            MovementPrimitive::MoveToEntity(cozy_home)
        ))
    );
    assert_ne!(luxury_shelter, cozy_home);
    let rest = plan
        .steps()
        .iter()
        .find_map(|step| step.as_timed::<RestWork>())
        .expect("rest plan should include timed rest work");
    assert_eq!(
        rest,
        &expected_citizen_rest_work(
            90.0,
            RestRecoveryContext::Shelter {
                quality: cozy_home_quality,
                residence: true,
                crowding_multiplier: 1.0,
            },
        )
    );
}

#[test]
fn higher_quality_shelter_recovers_faster_than_rest_in_place() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    insert_authored_test_construction_catalog(
        app.world_mut(),
        [authored_rest_test_shelter("rest_mat", Some(1.6))],
    );
    let sheltered_settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(184), "Sheltered"))
        .id();
    let open_settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(185), "Open"))
        .id();
    let sheltered_citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Sera", sheltered_settlement),
            GridPosition::new(0, 1),
            Needs::default().with_current(need_ids::REST, 90.0),
        ))
        .id();
    let open_citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Nia", open_settlement),
            GridPosition::new(0, 2),
            Needs::default().with_current(need_ids::REST, 90.0),
        ))
        .id();
    app.world_mut().spawn((
        BuildingBundle::new(sheltered_settlement, building_kind("rest_mat")),
        GridPosition::new(3, 1),
    ));

    run_update_step(&mut app);

    let sheltered_plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, sheltered_citizen, need_ids::REST).unwrap()
    };
    let in_place_plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, open_citizen, need_ids::REST).unwrap()
    };
    let sheltered_rest = sheltered_plan
        .steps()
        .iter()
        .find_map(|step| step.as_timed::<RestWork>())
        .expect("shelter rest plan should include timed rest work");
    let in_place_rest = in_place_plan
        .steps()
        .iter()
        .find_map(|step| step.as_timed::<RestWork>())
        .expect("in-place rest plan should include timed rest work");

    assert_eq!(
        sheltered_rest,
        &expected_citizen_rest_work(
            90.0,
            RestRecoveryContext::Shelter {
                quality: Some(1.6),
                residence: false,
                crowding_multiplier: 1.0,
            },
        )
    );
    assert_eq!(
        in_place_rest,
        &expected_citizen_rest_work(90.0, RestRecoveryContext::InPlace)
    );
    assert!(
        sheltered_rest.recovery_per_hour > in_place_rest.recovery_per_hour,
        "better shelter comfort should improve timed rest recovery"
    );
    assert!(
        sheltered_rest.duration < in_place_rest.duration,
        "better shelter comfort should reduce the conservative rest duration"
    );
}

#[test]
fn rest_plan_includes_enter_and_exit_for_enterable_shelter() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(82), "Sleepy"))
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
            Enterable,
        ))
        .id();

    run_update_step(&mut app);
    let hut_quality = planned_shelter_rest_quality_for_test(&mut app, citizen, hut);

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::REST).unwrap()
    };

    // Plan should be: Move -> Enter -> Rest -> Exit
    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(steps.len(), 4);
    assert!(matches!(
        steps[0],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));
    assert_eq!(
        steps[1],
        &ActivityPrimitive::instant(EnterBuilding { building: hut })
    );
    assert_eq!(
        steps[2].as_timed::<RestWork>(),
        Some(&expected_citizen_rest_work(
            90.0,
            RestRecoveryContext::Shelter {
                quality: hut_quality,
                residence: false,
                crowding_multiplier: 1.0,
            },
        ))
    );
    assert_eq!(
        steps[3],
        &ActivityPrimitive::instant(ExitBuilding { building: hut })
    );
}

#[test]
fn rest_plan_omits_enter_exit_for_non_enterable_shelter() {
    // Test that a shelter without Enterable doesn't get enter/exit steps.
    // Since building_kind("hut") is defined as enterable in the catalog, we need to manually remove Enterable
    // after the building definition sync system runs.
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(83), "Sleepy"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Sera", settlement),
            GridPosition::new(0, 1),
            Needs::default().with_current(need_ids::REST, 90.0),
        ))
        .id();
    // Create a shelter - building_kind("hut") is enterable by default, but we'll remove it
    let non_enterable_shelter = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("hut")),
            GridPosition::new(3, 1),
        ))
        .id();

    run_update_step(&mut app);
    let non_enterable_quality =
        planned_shelter_rest_quality_for_test(&mut app, citizen, non_enterable_shelter);

    // Remove Enterable that was auto-added by the building definition sync
    app.world_mut()
        .entity_mut(non_enterable_shelter)
        .remove::<Enterable>();

    let plan = {
        let world = app.world_mut();
        build_need_activity_plan_for_test(world, citizen, need_ids::REST).unwrap()
    };

    // Plan should be: Move -> Rest (no enter/exit since shelter is not enterable)
    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(steps.len(), 2);
    assert_eq!(
        steps[0],
        &ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(non_enterable_shelter))
    );
    assert_eq!(
        steps[1].as_timed::<RestWork>(),
        Some(&expected_citizen_rest_work(
            90.0,
            RestRecoveryContext::Shelter {
                quality: non_enterable_quality,
                residence: false,
                crowding_multiplier: 1.0,
            },
        ))
    );
}

mod decision_flow;
mod open_jobs;
mod plan_shapes;
