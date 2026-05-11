use super::building_primitives::{run_execute_harvest, run_execute_public_storage_deposit};
use super::*;
use crate::gameplay::construction::workstation::{
    UnattendedRecipeProcess, WorkstationWorkbenchAssignment, WorkstationWorkbenchEntities,
    WorkstationWorkbenchLifecycle,
};

#[test]
fn claimed_harvest_jobs_move_goods_into_public_storage() {
    let navigation = NavigationGrid::new(UVec2::new(8, 3), 1);
    let mut app = citizen_job_recovery_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(11), "Harvesters"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Cora", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let stash = app
        .world_mut()
        .spawn((
            Name::new("Shared Stash"),
            BelongsToSettlement(settlement),
            GridPosition::new(5, 1),
            Inventory::default(),
            StorageAccess::Public,
        ))
        .id();
    let node = spawn_resource_node_with_facets(
        &mut app,
        "Sticks",
        GridPosition::new(2, 1),
        node_kinds::STICK_SCRUB,
        &[HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("sticks"), 5),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        }],
    );
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Harvest sticks", settlement),
            JobKind::Harvest,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(node)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobResourceAmount {
                resource: test_id("sticks"),
                amount: 3,
            },
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 1, 3),
            ClaimedByWorker(citizen),
        ))
        .id();

    run_update_step(&mut app);
    run_fixed_steps(&mut app, 6, Duration::from_secs(1));

    let node_facet = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
        app.world_mut(),
        |resolver| resolver.harvest_source_primary_facet_entity(node),
    )
    .expect("harvest source should expose a primary facet");
    assert_eq!(
        app.world().entity(node_facet).get::<ResourceNodeStock>(),
        Some(&ResourceNodeStock::new(test_id("sticks"), 2))
    );
    assert_eq!(
        app.world()
            .entity(stash)
            .get::<Inventory>()
            .unwrap()
            .amount(test_id("sticks")),
        3
    );
    assert!(app.world().entity(citizen).get::<Inventory>().is_none());
    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
}

#[test]
fn fishing_harvest_plans_pick_up_and_return_harpoons_when_available() {
    let navigation = NavigationGrid::new(UVec2::new(8, 3), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(111), "Fishers"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Cora", GridPosition::new(0, 1));
    let stash = spawn_public_tool_stash(
        &mut app,
        settlement,
        "Shared Stash",
        GridPosition::new(5, 1),
        1,
    );
    let node = spawn_fishing_node(&mut app, "Fishing Spot", GridPosition::new(2, 1), 1, 30, 12);
    let job = spawn_claimed_harvest_job(
        &mut app,
        settlement,
        "Catch fish",
        node,
        citizen,
        test_id("raw_fish"),
        1,
    );

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };
    let node_facet = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
        app.world_mut(),
        |resolver| resolver.resource_node_primary_harvest_facet(node),
    )
    .expect("fishing nodes should expose a primary harvest facet");

    assert_eq!(
        plan.steps(),
        &[
            ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(stash)),
            ActivityPrimitive::instant(PickUpFromInventory {
                source: stash,
                resource: test_id("wooden_harpoon"),
                amount: 1,
            }),
            ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(node)),
            ActivityPrimitive::timed(HarvestWork {
                source: node_facet,
                resource: test_id("raw_fish"),
                amount: 1,
                using_tool: true,
                duration: fixed_steps_duration(12),
            }),
            ActivityPrimitive::instant(HarvestFromNode {
                source: node_facet,
                resource: test_id("raw_fish"),
                amount: 1,
            }),
            ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(stash)),
            ActivityPrimitive::instant(DepositToPublicStorage {
                destination: stash,
                resource: test_id("raw_fish"),
                amount: 1,
            }),
            ActivityPrimitive::instant(DepositToPublicStorage {
                destination: stash,
                resource: test_id("wooden_harpoon"),
                amount: 1,
            }),
        ]
    );
}

#[test]
fn fishing_harvest_plans_fall_back_when_the_only_harpoon_is_reserved() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(112), "Fishers"))
        .id();
    let citizen_a = spawn_citizen_at(&mut app, settlement, "Aster", GridPosition::new(0, 1));
    let citizen_b = spawn_citizen_at(&mut app, settlement, "Bryn", GridPosition::new(0, 2));
    let stash = spawn_public_tool_stash(
        &mut app,
        settlement,
        "Shared Stash",
        GridPosition::new(6, 1),
        1,
    );
    let node_a = spawn_fishing_node(
        &mut app,
        "North Fishing Spot",
        GridPosition::new(2, 1),
        1,
        30,
        12,
    );
    let node_b = spawn_fishing_node(
        &mut app,
        "South Fishing Spot",
        GridPosition::new(2, 2),
        1,
        30,
        12,
    );
    let job_a = spawn_claimed_harvest_job(
        &mut app,
        settlement,
        "Catch north fish",
        node_a,
        citizen_a,
        test_id("raw_fish"),
        1,
    );
    let job_b = spawn_claimed_harvest_job(
        &mut app,
        settlement,
        "Catch south fish",
        node_b,
        citizen_b,
        test_id("raw_fish"),
        1,
    );

    let plan_a = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen_a, job_a).unwrap()
    };
    let plan_a = materialize_plan(&mut app, citizen_a, plan_a);
    app.world_mut().entity_mut(citizen_a).insert(plan_a);

    let plan_b = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen_b, job_b).unwrap()
    };
    let node_b_facet = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
        app.world_mut(),
        |resolver| resolver.resource_node_primary_harvest_facet(node_b),
    )
    .expect("fishing nodes should expose a primary harvest facet");

    assert!(!plan_b.steps().iter().any(|step| {
        step == &ActivityPrimitive::instant(PickUpFromInventory {
            source: stash,
            resource: test_id("wooden_harpoon"),
            amount: 1,
        })
    }));
    assert!(plan_b.steps().iter().any(|step| {
        step.as_timed::<HarvestWork>().is_some_and(|h| {
            h.source == node_b_facet
                && h.resource == test_id("raw_fish")
                && h.amount == 1
                && !h.using_tool
                && h.duration == fixed_steps_duration(30)
        })
    }));
    assert!(!plan_b.steps().iter().any(|step| {
        step.as_instant::<DepositToPublicStorage>()
            .is_some_and(|i| i.resource == test_id("wooden_harpoon"))
    }));
}

#[test]
fn claimed_fishing_jobs_remain_valid_after_current_visibility_clears() {
    let navigation = NavigationGrid::new(UVec2::new(8, 3), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(112_001), "Fishers"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Cora", GridPosition::new(0, 1));
    let _stash = spawn_public_tool_stash(
        &mut app,
        settlement,
        "Shared Stash",
        GridPosition::new(5, 1),
        1,
    );
    let node = spawn_fishing_node(&mut app, "Fishing Spot", GridPosition::new(2, 1), 1, 30, 12);
    let job = spawn_claimed_harvest_job(
        &mut app,
        settlement,
        "Catch fish",
        node,
        citizen,
        test_id("raw_fish"),
        1,
    );
    crate::gameplay::world::testing::exploration::reveal_cells_for_tests(
        app.world_mut(),
        [GridPosition::new(2, 1)],
    );
    crate::gameplay::world::testing::exploration::set_currently_visible_cells_for_tests(
        app.world_mut(),
        [],
    );

    let result = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job)
    };

    assert!(result.is_ok());
}

#[test]
fn claimed_fishing_jobs_return_harpoons_to_public_storage_after_work() {
    let navigation = NavigationGrid::new(UVec2::new(8, 3), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(113), "Fishers"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Cora", GridPosition::new(0, 1));
    let stash = spawn_public_tool_stash(
        &mut app,
        settlement,
        "Shared Stash",
        GridPosition::new(1, 1),
        1,
    );
    let node = spawn_fishing_node(&mut app, "Fishing Spot", GridPosition::new(2, 1), 1, 3, 1);
    let job = spawn_claimed_harvest_job(
        &mut app,
        settlement,
        "Catch fish",
        node,
        citizen,
        test_id("raw_fish"),
        1,
    );

    run_update_step(&mut app);
    run_fixed_steps(&mut app, 10, Duration::from_secs(1));

    let node_facet = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
        app.world_mut(),
        |resolver| resolver.harvest_source_primary_facet_entity(node),
    )
    .expect("fishing node should expose a primary facet");
    assert_eq!(
        app.world().entity(node_facet).get::<ResourceNodeStock>(),
        Some(&ResourceNodeStock::new(test_id("raw_fish"), 0))
    );
    let stash_inventory = app.world().entity(stash).get::<Inventory>().unwrap();
    assert_eq!(stash_inventory.amount(test_id("raw_fish")), 1);
    assert_eq!(stash_inventory.amount(test_id("wooden_harpoon")), 1);
    assert!(app.world().entity(citizen).get::<Inventory>().is_none());
    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
}

#[test]
fn hunt_job_activity_plans_pick_up_and_return_spears() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(114), "Hunters"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Cora", GridPosition::new(0, 1));
    let stash = spawn_public_named_tool_stash(
        &mut app,
        settlement,
        "Shared Stash",
        GridPosition::new(1, 1),
        test_id("wooden_spear"),
        1,
    );
    app.world_mut()
        .entity_mut(stash)
        .insert(PublicStorageCapacity(16));
    let prey = spawn_fauna_at(
        &mut app,
        "Habitat Deer",
        GridPosition::new(3, 1),
        GridRect::new(2, 0, 3, 3),
        0.0,
    );
    app.world_mut().entity_mut(prey).insert((
        Wildlife,
        WildlifeSpeciesId::from_authored_key("deer"),
        CarcassDrop::for_species(WildlifeSpeciesId::from_authored_key("deer")).unwrap(),
    ));
    let job = spawn_claimed_hunt_job(&mut app, settlement, "Hunt deer", prey, citizen, 36);

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    assert_eq!(
        plan.steps(),
        &[
            ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(stash)),
            ActivityPrimitive::instant(PickUpFromInventory {
                source: stash,
                resource: test_id("wooden_spear"),
                amount: 1,
            }),
            ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(prey)),
            ActivityPrimitive::timed(HuntWork {
                target: prey,
                duration: fixed_steps_duration(36),
            }),
            ActivityPrimitive::instant(HuntTarget { target: prey }),
            ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(stash)),
            ActivityPrimitive::instant(DepositToPublicStorage {
                destination: stash,
                resource: test_id("wooden_spear"),
                amount: 1,
            }),
        ]
    );
}

#[test]
fn claimed_hunt_jobs_kill_prey_and_return_spears_after_work() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(115), "Hunters"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Cora", GridPosition::new(0, 1));
    let stash = spawn_public_named_tool_stash(
        &mut app,
        settlement,
        "Shared Stash",
        GridPosition::new(1, 1),
        test_id("wooden_spear"),
        1,
    );
    app.world_mut()
        .entity_mut(stash)
        .insert(PublicStorageCapacity(16));
    let prey = spawn_fauna_at(
        &mut app,
        "Habitat Deer",
        GridPosition::new(3, 1),
        GridRect::new(2, 0, 3, 3),
        0.0,
    );
    app.world_mut().entity_mut(prey).insert((
        Wildlife,
        WildlifeSpeciesId::from_authored_key("deer"),
        CarcassDrop::for_species(WildlifeSpeciesId::from_authored_key("deer")).unwrap(),
    ));
    let job = spawn_claimed_hunt_job(&mut app, settlement, "Hunt deer", prey, citizen, 2);

    run_update_step(&mut app);
    let mut hunt_steps = 0;
    while hunt_steps < 8
        && (app.world().get_entity(prey).is_ok()
            || app
                .world()
                .entity(stash)
                .get::<Inventory>()
                .is_none_or(|inventory| inventory.amount(test_id("wooden_spear")) == 0))
    {
        run_fixed_steps(&mut app, 1, Duration::from_secs(1));
        hunt_steps += 1;
    }

    assert!(app.world().get_entity(prey).is_err());
    let carcass = app
        .world_mut()
        .query_filtered::<Entity, With<Carcass>>()
        .single(app.world_mut())
        .unwrap();
    let stash_inventory = app.world().entity(stash).get::<Inventory>().unwrap();
    assert_eq!(stash_inventory.amount(test_id("wooden_spear")), 1);
    assert_eq!(
        app.world()
            .entity(citizen)
            .get::<Inventory>()
            .map_or(0, |inventory| inventory.amount(test_id("wooden_spear"))),
        0
    );
    assert!(app.world().entity(carcass).contains::<Carcass>());
    assert!(app.world().entity(carcass).contains::<ResourceNode>());
    assert_eq!(
        app.world().entity(carcass).get::<ResourceNodeKind>(),
        Some(&node_kinds::DEER_CARCASS)
    );
    let carcass_facet = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
        app.world_mut(),
        |resolver| resolver.harvest_source_primary_facet_entity(carcass),
    )
    .expect("converted carcass should expose a primary facet");
    assert!(
        app.world()
            .entity(carcass_facet)
            .get::<ResourceNodeStock>()
            .is_some_and(|stock| {
                stock.resource() == test_id("raw_meat")
                    && stock.remaining() > 0
                    && stock.remaining() <= 10
            }),
        "the hunt should leave a harvestable raw meat carcass facet"
    );
    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
}

#[test]
fn claimed_hunt_jobs_complete_against_mobile_prey() {
    let navigation = NavigationGrid::new(UVec2::new(10, 6), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(126), "Hunters"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Cora", GridPosition::new(0, 2));
    let stash = spawn_public_named_tool_stash(
        &mut app,
        settlement,
        "Shared Stash",
        GridPosition::new(1, 2),
        test_id("wooden_spear"),
        1,
    );
    app.world_mut()
        .entity_mut(stash)
        .insert(PublicStorageCapacity(16));
    let prey = spawn_fauna_at_with_water_access(
        &mut app,
        "Mobile Deer",
        GridPosition::new(4, 2),
        GridRect::new(3, 1, 4, 3),
        GridRect::new(3, 1, 4, 3),
        2.2,
    );
    app.world_mut().entity_mut(prey).insert((
        Wildlife,
        WildlifeSpeciesId::from_authored_key("deer"),
        CarcassDrop::for_species(WildlifeSpeciesId::from_authored_key("deer")).unwrap(),
    ));
    let job = spawn_claimed_hunt_job(&mut app, settlement, "Hunt deer", prey, citizen, 6);

    run_update_step(&mut app);
    run_fixed_steps(&mut app, 24, Duration::from_secs(1));

    assert!(app.world().get_entity(prey).is_err());
    let carcass = app
        .world_mut()
        .query_filtered::<Entity, With<Carcass>>()
        .single(app.world_mut())
        .unwrap();
    let stash_inventory = app.world().entity(stash).get::<Inventory>().unwrap();
    assert_eq!(stash_inventory.amount(test_id("wooden_spear")), 1);
    assert!(app.world().entity(carcass).contains::<Carcass>());
    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
}

#[test]
fn ordinary_workers_can_harvest_carcasses_into_public_storage() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(117), "Hunters"))
        .id();
    let hunter = spawn_citizen_at(&mut app, settlement, "Cora", GridPosition::new(0, 1));
    let gatherer = spawn_citizen_at(&mut app, settlement, "Mara", GridPosition::new(0, 2));
    let stash = spawn_public_named_tool_stash(
        &mut app,
        settlement,
        "Shared Stash",
        GridPosition::new(1, 1),
        test_id("wooden_spear"),
        1,
    );
    app.world_mut()
        .entity_mut(stash)
        .insert(PublicStorageCapacity(16));
    let prey = spawn_fauna_at(
        &mut app,
        "Habitat Deer",
        GridPosition::new(3, 1),
        GridRect::new(2, 0, 3, 3),
        0.0,
    );
    app.world_mut().entity_mut(prey).insert((
        Wildlife,
        WildlifeSpeciesId::from_authored_key("deer"),
        CarcassDrop::for_species(WildlifeSpeciesId::from_authored_key("deer")).unwrap(),
    ));
    let hunt_job = spawn_claimed_hunt_job(&mut app, settlement, "Hunt deer", prey, hunter, 2);

    run_update_step(&mut app);
    run_fixed_steps(&mut app, 8, Duration::from_secs(1));

    assert!(app.world().get_entity(prey).is_err());
    let carcass = app
        .world_mut()
        .query_filtered::<Entity, With<Carcass>>()
        .single(app.world_mut())
        .unwrap();
    let harvest_job = spawn_claimed_harvest_job(
        &mut app,
        settlement,
        "Harvest carcass",
        carcass,
        gatherer,
        test_id("raw_meat"),
        10,
    );

    {
        let world = app.world_mut();
        run_execute_harvest(world, gatherer, carcass, test_id("raw_meat"), 10).unwrap();
        run_execute_public_storage_deposit(world, gatherer, stash, test_id("raw_meat"), 10)
            .unwrap();
    }
    {
        let mut job = app.world_mut().entity_mut(harvest_job);
        let next = job
            .get::<JobLifecycle>()
            .unwrap()
            .transition(JobLifecycle::Completed)
            .unwrap();
        job.insert(next);
    }

    let stash_inventory = app.world().entity(stash).get::<Inventory>().unwrap();
    assert_eq!(stash_inventory.amount(test_id("wooden_spear")), 1);
    assert_eq!(stash_inventory.amount(test_id("raw_meat")), 10);
    assert!(app.world().entity(hunter).get::<Inventory>().is_none());
    assert!(app.world().entity(gatherer).get::<Inventory>().is_none());
    let carcass_facet = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
        app.world_mut(),
        |resolver| resolver.harvest_source_primary_facet_entity(carcass),
    )
    .expect("carcass should expose a primary facet");
    assert_eq!(
        app.world().entity(carcass_facet).get::<ResourceNodeStock>(),
        Some(&ResourceNodeStock::new(test_id("raw_meat"), 0))
    );
    assert_eq!(
        app.world().entity(hunt_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
    assert_eq!(
        app.world().entity(harvest_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
}

#[test]
fn hunt_job_planning_rejects_dead_prey_targets() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(116), "Hunters"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Cora", GridPosition::new(0, 1));
    let _stash = spawn_public_named_tool_stash(
        &mut app,
        settlement,
        "Shared Stash",
        GridPosition::new(1, 1),
        test_id("wooden_spear"),
        1,
    );
    let prey = spawn_fauna_at(
        &mut app,
        "Habitat Deer",
        GridPosition::new(3, 1),
        GridRect::new(2, 0, 3, 3),
        0.0,
    );
    app.world_mut().entity_mut(prey).insert((
        Wildlife,
        WildlifeSpeciesId::from_authored_key("deer"),
        CarcassDrop::for_species(WildlifeSpeciesId::from_authored_key("deer")).unwrap(),
        LifeState::Dead,
    ));
    let job = spawn_claimed_hunt_job(&mut app, settlement, "Hunt deer", prey, citizen, 2);

    let result = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job)
    };

    assert_eq!(result, Err(ActivityFailureReason::InvalidSource));
}

#[test]
fn hunt_job_planning_rejects_prey_that_becomes_unseen_after_claim() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(117), "Hunters"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Cora", GridPosition::new(0, 1));
    let _stash = spawn_public_named_tool_stash(
        &mut app,
        settlement,
        "Shared Stash",
        GridPosition::new(1, 1),
        test_id("wooden_spear"),
        1,
    );
    let prey = spawn_fauna_at(
        &mut app,
        "Habitat Deer",
        GridPosition::new(3, 1),
        GridRect::new(2, 0, 3, 3),
        0.0,
    );
    app.world_mut().entity_mut(prey).insert((
        Wildlife,
        WildlifeSpeciesId::from_authored_key("deer"),
        CarcassDrop::for_species(WildlifeSpeciesId::from_authored_key("deer")).unwrap(),
        LifeState::Alive,
    ));
    crate::gameplay::world::testing::exploration::reveal_cells_for_tests(
        app.world_mut(),
        [GridPosition::new(3, 1)],
    );
    let job = spawn_claimed_hunt_job(&mut app, settlement, "Hunt deer", prey, citizen, 2);
    crate::gameplay::world::testing::exploration::set_currently_visible_cells_for_tests(
        app.world_mut(),
        [],
    );

    let result = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job)
    };

    assert_eq!(result, Err(ActivityFailureReason::InvalidSource));
}

#[test]
fn debug_full_vision_does_not_make_unseen_prey_valid_for_hunt_plans() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(118),
            "Debug Hunters",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Cora", GridPosition::new(0, 1));
    let _stash = spawn_public_named_tool_stash(
        &mut app,
        settlement,
        "Shared Stash",
        GridPosition::new(1, 1),
        test_id("wooden_spear"),
        1,
    );
    let prey = spawn_fauna_at(
        &mut app,
        "Habitat Deer",
        GridPosition::new(3, 1),
        GridRect::new(2, 0, 3, 3),
        0.0,
    );
    app.world_mut().entity_mut(prey).insert((
        Wildlife,
        WildlifeSpeciesId::from_authored_key("deer"),
        CarcassDrop::for_species(WildlifeSpeciesId::from_authored_key("deer")).unwrap(),
        LifeState::Alive,
    ));
    crate::gameplay::world::testing::exploration::reveal_cells_for_tests(
        app.world_mut(),
        [GridPosition::new(3, 1)],
    );
    let job = spawn_claimed_hunt_job(&mut app, settlement, "Hunt deer", prey, citizen, 2);
    crate::gameplay::world::testing::exploration::set_currently_visible_cells_for_tests(
        app.world_mut(),
        [],
    );
    app.world_mut()
        .insert_resource(crate::gameplay::world::ExplorationPresentationMode::DebugFullVision);

    let result = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job)
    };

    assert_eq!(result, Err(ActivityFailureReason::InvalidSource));
}

#[test]
fn claimed_harvest_jobs_reject_undiscovered_root_and_facet_sources_before_plan_build() {
    let navigation = NavigationGrid::new(UVec2::new(8, 3), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(12_001),
            "Harvesters",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Cora", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let stash = app
        .world_mut()
        .spawn((
            Name::new("Shared Stash"),
            BelongsToSettlement(settlement),
            GridPosition::new(5, 1),
            Inventory::default(),
            StorageAccess::Public,
        ))
        .id();
    let node = spawn_resource_node_with_facets(
        &mut app,
        "Hidden Sticks",
        GridPosition::new(2, 1),
        node_kinds::STICK_SCRUB,
        &[HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("sticks"), 5),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        }],
    );
    let node_facet = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
        app.world_mut(),
        |resolver| resolver.harvest_source_primary_facet_entity(node),
    )
    .expect("harvest source should expose a primary facet");
    crate::gameplay::world::testing::exploration::discover_cells_for_tests(
        app.world_mut(),
        [GridPosition::new(0, 1), GridPosition::new(5, 1)],
    );

    for (label, source) in [("root", node), ("facet", node_facet)] {
        let job = app
            .world_mut()
            .spawn((
                SettlementJobBundle::new(format!("Harvest {label}"), settlement),
                JobKind::Harvest,
                JobLifecycle::Claimed,
                JobSource(JobEndpoint::Entity(source)),
                JobDestination(JobEndpoint::Entity(stash)),
                JobResourceAmount {
                    resource: test_id("sticks"),
                    amount: 3,
                },
                JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Gathering, 1, 3),
                ClaimedByWorker(citizen),
            ))
            .id();

        let result = {
            let world = app.world_mut();
            build_job_activity_plan_for_test(world, citizen, job)
        };

        assert_eq!(result, Err(ActivityFailureReason::InvalidSource));
        app.world_mut().entity_mut(job).despawn();
    }
}

#[test]
fn claimed_construction_supply_jobs_deliver_materials_to_sites() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_recovery_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(12), "Builders"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Aster", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let stash = app
        .world_mut()
        .spawn((
            Name::new("Shared Stash"),
            BelongsToSettlement(settlement),
            GridPosition::new(2, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 6);
                inventory
            },
            StorageAccess::Public,
        ))
        .id();
    let site = app
        .world_mut()
        .spawn((
            ConstructionSiteBundle::new(settlement),
            GridPosition::new(5, 1),
            ConstructionTarget(building_content_id("campfire")),
        ))
        .id();

    run_update_step(&mut app);

    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Deliver sticks", settlement),
            JobKind::HaulToConstruction,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::AnyPublicStorage),
            JobDestination(JobEndpoint::Entity(site)),
            JobResourceAmount {
                resource: test_id("sticks"),
                amount: 4,
            },
            JobPriorityInputs::new(
                crate::gameplay::settlement::WorkCategory::Construction,
                1,
                4,
            ),
            ClaimedByWorker(citizen),
        ))
        .id();

    run_fixed_steps(&mut app, 6, Duration::from_secs(1));

    assert_eq!(
        app.world()
            .entity(stash)
            .get::<Inventory>()
            .unwrap()
            .amount(test_id("sticks")),
        2
    );
    assert_eq!(
        app.world()
            .entity(site)
            .get::<Inventory>()
            .unwrap()
            .amount(test_id("sticks")),
        4
    );
    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
}

#[test]
fn claimed_construction_work_jobs_apply_progress() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_recovery_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(13), "Masons"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Bram", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let site = app
        .world_mut()
        .spawn((
            ConstructionSiteBundle::new(settlement),
            GridPosition::new(3, 1),
            ConstructionTarget(building_content_id("campfire")),
        ))
        .id();

    run_update_step(&mut app);
    {
        let world = app.world_mut();
        let mut site_entity = world.entity_mut(site);
        let mut inventory = site_entity.get_mut::<Inventory>().unwrap();
        inventory.add_stable(test_id("sticks"), 12);
        inventory.add_stable(test_id("stone"), 8);
    }

    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Build campfire", settlement),
            JobKind::ConstructionWork,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(site)),
            JobDestination(JobEndpoint::None),
            JobWorkAmount(10),
            JobPriorityInputs::new(
                crate::gameplay::settlement::WorkCategory::Construction,
                1,
                10,
            ),
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };
    assert!(
        plan.steps()
            .get(1)
            .and_then(ActivityPrimitive::as_timed::<ConstructionWork>)
            .is_some_and(|work| {
                work.site == site && work.amount == 10 && work.duration == fixed_steps_duration(20)
            }),
        "construction job should spend two fixed steps per work unit"
    );

    run_fixed_steps(
        &mut app,
        4,
        crate::gameplay::world::GameplayClockPolicy::FIXED_TIMESTEP,
    );

    assert_eq!(
        app.world().entity(site).get::<RemainingConstructionWork>(),
        Some(&RemainingConstructionWork(35))
    );
    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Claimed)
    );

    let mut completion_steps = 0;
    while app.world().entity(job).get::<JobLifecycle>() != Some(&JobLifecycle::Completed)
        && completion_steps < 64
    {
        run_fixed_steps(
            &mut app,
            1,
            crate::gameplay::world::GameplayClockPolicy::FIXED_TIMESTEP,
        );
        completion_steps += 1;
    }

    assert_eq!(
        app.world().entity(site).get::<RemainingConstructionWork>(),
        Some(&RemainingConstructionWork(25))
    );
    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
    assert!(
        completion_steps < 64,
        "construction work should finish within a bounded number of authoritative fixed steps"
    );
}

#[test]
fn claimed_recipe_execution_jobs_transform_inputs_into_outputs() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_recovery_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(14), "Cooks"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Dane", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let campfire = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("campfire")),
            GridPosition::new(3, 1),
        ))
        .id();

    run_update_step(&mut app);
    {
        workstation_station_stock_inventory_mut(app.world_mut(), campfire).add_at_time(
            test_id("raw_fish"),
            1,
            crate::gameplay::world::GameTime::default(),
            &crate::gameplay::world::GameTimeConfig::default(),
        );
    }

    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Cook food", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(campfire)),
            JobDestination(JobEndpoint::None),
            JobWorkAmount(20),
            JobRecipe(COOK_FISH),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Processing, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();

    run_fixed_steps(&mut app, 4, Duration::from_secs(1));

    let buffers = workstation_buffers_snapshot(app.world(), campfire).unwrap();
    assert_eq!(buffers.input().amount(test_id("raw_fish")), 0);
    assert_eq!(buffers.output().amount(test_id("cooked_fish")), 1);
    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
}

#[test]
fn claimed_forestry_jobs_promote_saplings_into_mature_trees() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(140), "Foresters"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Elm", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let map = {
        let world = app.world_mut();
        let mut query = world.query_filtered::<Entity, With<WorldMap>>();
        query
            .single(world)
            .expect("test app should spawn a world map")
    };
    let sapling = crate::gameplay::world::runtime::spawn_forest_sapling(
        app.world_mut(),
        GridPosition::new(4, 1),
        test_node_kind("timber_tree"),
        Some(map),
    );
    let pending = app
        .world_mut()
        .spawn(PendingWholeNodeRespawn::new(
            GridPosition::new(4, 1),
            test_node_kind("timber_tree"),
            GameTime::default().advance_by_duration(GameTimeDuration::from_days(4)),
            WholeNodeRespawnTemplate::new(
                WholeNodeRespawnPolicy::new(GameTimeDuration::default()),
                [HarvestFacetSeed {
                    stock: ResourceNodeStock::new(test_id("wood_logs"), 4),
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
            ),
            Some(sapling),
            Some(ForestLifecycleStage::Mature),
        ))
        .id();
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Tend timber sapling", settlement),
            JobKind::ForestryWork,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(sapling)),
            JobDestination(JobEndpoint::None),
            JobWorkAmount(8),
            JobPriorityInputs::new(WorkCategory::Forestry, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();

    run_fixed_steps(&mut app, 20, Duration::from_secs(1));

    assert!(
        app.world().get_entity(pending).is_err(),
        "forestry work should consume the pending sapling transition"
    );
    assert!(
        app.world().get_entity(sapling).is_err(),
        "forestry work should replace the sapling placeholder"
    );
    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
    let mature_count = {
        let world = app.world_mut();
        let mut query = world.query::<(&GridPosition, &ForestLifecycleStage)>();
        query
            .iter(world)
            .filter(|(position, stage)| {
                **position == GridPosition::new(4, 1) && **stage == ForestLifecycleStage::Mature
            })
            .count()
    };
    assert_eq!(mature_count, 1);
}

#[test]
fn recipe_execution_plan_includes_enter_and_exit_for_enterable_workstation() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(115), "Crafters"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Cora", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let crafters_hut = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("crafters_hut")),
            GridPosition::new(3, 1),
            Enterable,
        ))
        .id();

    run_update_step(&mut app);
    {
        workstation_station_stock_inventory_mut(app.world_mut(), crafters_hut)
            .add_stable(test_id("sticks"), 2);
    }

    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Craft knife", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(crafters_hut)),
            JobDestination(JobEndpoint::None),
            JobWorkAmount(20),
            JobRecipe(CRAFT_WOODEN_HARPOON),
            JobRecipeExecutionContext(RecipeExecutionContext::Workstation),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Processing, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    // Plan should be: Move -> Enter -> PerformRecipeWork -> Exit
    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(steps.len(), 4);
    assert!(matches!(
        steps[0],
        ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(_))
    ));
    assert_eq!(
        steps[1],
        &ActivityPrimitive::instant(EnterBuilding {
            building: crafters_hut
        })
    );
    assert!(steps[2].is_instant::<PerformRecipeWork>());
    assert_eq!(
        steps[3],
        &ActivityPrimitive::instant(ExitBuilding {
            building: crafters_hut
        })
    );
}

#[test]
fn recipe_execution_plan_omits_enter_exit_for_non_enterable_workstation() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(116), "Cooks"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Cora", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    // Campfire is NOT enterable
    let campfire = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("campfire")),
            GridPosition::new(3, 1),
        ))
        .id();

    run_update_step(&mut app);
    {
        workstation_station_stock_inventory_mut(app.world_mut(), campfire).add_at_time(
            test_id("raw_fish"),
            1,
            crate::gameplay::world::GameTime::default(),
            &crate::gameplay::world::GameTimeConfig::default(),
        );
    }

    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Cook food", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(campfire)),
            JobDestination(JobEndpoint::None),
            JobWorkAmount(20),
            JobRecipe(COOK_FISH),
            JobRecipeExecutionContext(RecipeExecutionContext::Workstation),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Processing, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    // Plan should be: Move -> PerformRecipeWork (no enter/exit)
    let steps: Vec<_> = plan.steps().iter().collect();
    assert_eq!(steps.len(), 2);
    assert_eq!(
        steps[0],
        &ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(campfire))
    );
    assert!(steps[1].is_instant::<PerformRecipeWork>());
}

#[test]
fn claimed_portable_recipe_execution_jobs_pick_up_inputs_and_store_outputs() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_recovery_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(114),
            "Handcrafters",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Pax", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let stash = app
        .world_mut()
        .spawn((
            BelongsToSettlement(settlement),
            GridPosition::new(2, 1),
            Inventory::default(),
            StorageAccess::Public,
            PublicStorageCapacity(8),
        ))
        .id();

    app.world_mut()
        .entity_mut(stash)
        .get_mut::<Inventory>()
        .unwrap()
        .add_stable(test_id("sticks"), 2);

    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Handcraft harpoon", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::AnyPublicStorage),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobWorkAmount(60),
            JobRecipe(CRAFT_WOODEN_HARPOON),
            JobRecipeExecutionContext(RecipeExecutionContext::Portable),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Processing, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();

    run_fixed_steps(&mut app, 6, Duration::from_secs(1));

    let stash_inventory = app.world().entity(stash).get::<Inventory>().unwrap();
    assert_eq!(stash_inventory.amount(test_id("sticks")), 0);
    assert_eq!(stash_inventory.amount(test_id("wooden_harpoon")), 1);
    assert!(
        app.world()
            .entity(citizen)
            .get::<Inventory>()
            .is_none_or(Inventory::is_empty)
    );
    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
}

#[test]
fn claimed_workstation_output_jobs_store_finished_goods_in_public_storage() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(15), "Stores"))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Lina", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let stash = app
        .world_mut()
        .spawn((
            Name::new("Shared Stash"),
            BelongsToSettlement(settlement),
            GridPosition::new(5, 1),
            Inventory::default(),
            StorageAccess::Public,
        ))
        .id();
    let campfire = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("campfire")),
            GridPosition::new(2, 1),
        ))
        .id();

    run_update_step(&mut app);
    {
        workstation_output_inventory_mut(app.world_mut(), campfire).add_at_time(
            test_id("cooked_fish"),
            2,
            crate::gameplay::world::GameTime::default(),
            &crate::gameplay::world::GameTimeConfig::default(),
        );
    }

    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Store food", settlement),
            JobKind::HaulWorkstationOutputToStorage,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(campfire)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobResourceAmount {
                resource: test_id("cooked_fish"),
                amount: 2,
            },
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Processing, 1, 2),
            ClaimedByWorker(citizen),
        ))
        .id();

    run_fixed_steps(&mut app, 6, Duration::from_secs(1));

    assert_eq!(
        app.world()
            .entity(stash)
            .get::<Inventory>()
            .unwrap()
            .amount(test_id("cooked_fish")),
        2
    );
    assert_eq!(
        workstation_buffers_snapshot(app.world(), campfire)
            .unwrap()
            .output()
            .amount(test_id("cooked_fish")),
        0
    );
    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
}

#[test]
fn claimed_workstation_output_jobs_recover_batched_food_when_storage_disappears() {
    let navigation = NavigationGrid::new(UVec2::new(12, 4), 1);
    let mut app = citizen_job_recovery_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(151),
            "Output Recovery",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Lina", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    let primary_stash = app
        .world_mut()
        .spawn((
            Name::new("Shared Stash"),
            BelongsToSettlement(settlement),
            GridPosition::new(5, 1),
            Inventory::default(),
            StorageAccess::Public,
            PublicStorageCapacity(8),
        ))
        .id();
    let backup_stash = app
        .world_mut()
        .spawn((
            Name::new("Backup Stash"),
            BelongsToSettlement(settlement),
            GridPosition::new(10, 1),
            Inventory::default(),
            StorageAccess::Public,
            PublicStorageCapacity(8),
        ))
        .id();
    let campfire = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("campfire")),
            GridPosition::new(2, 1),
        ))
        .id();

    run_update_step(&mut app);
    workstation_output_inventory_mut(app.world_mut(), campfire).add_at_time(
        test_id("cooked_fish"),
        2,
        crate::gameplay::world::GameTime::default(),
        &crate::gameplay::world::GameTimeConfig::default(),
    );

    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Store food", settlement),
            JobKind::HaulWorkstationOutputToStorage,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(campfire)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobResourceAmount {
                resource: test_id("cooked_fish"),
                amount: 2,
            },
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Processing, 1, 2),
            ClaimedByWorker(citizen),
        ))
        .id();

    for _ in 0..8 {
        run_fixed_steps(&mut app, 1, Duration::from_secs(1));
        if app
            .world()
            .entity(citizen)
            .get::<Inventory>()
            .is_some_and(|inventory| inventory.amount(test_id("cooked_fish")) == 2)
        {
            break;
        }
    }

    assert_eq!(
        app.world()
            .entity(citizen)
            .get::<Inventory>()
            .map_or(0, |inventory| inventory.amount(test_id("cooked_fish"))),
        2,
        "the worker should be carrying the full batched output before the destination disappears"
    );
    assert_eq!(
        workstation_buffers_snapshot(app.world(), campfire)
            .unwrap()
            .output()
            .amount(test_id("cooked_fish")),
        0,
        "pickup should remove the full batch from workstation output exactly once"
    );

    app.world_mut().despawn(primary_stash);

    let mut saw_recovery = false;
    for _ in 0..12 {
        run_fixed_steps(&mut app, 1, Duration::from_secs(1));
        saw_recovery |= app
            .world()
            .entity(citizen)
            .contains::<NeedsPublicStorageHauling>();
        if saw_recovery {
            break;
        }
    }
    assert!(
        saw_recovery,
        "the worker should enter public-storage recovery after the haul destination disappears"
    );

    for _ in 0..24 {
        run_ai_steps(&mut app, 1);
        if app
            .world()
            .entity(backup_stash)
            .get::<Inventory>()
            .is_some_and(|inventory| inventory.amount(test_id("cooked_fish")) == 2)
        {
            break;
        }
    }

    assert_eq!(
        app.world()
            .entity(backup_stash)
            .get::<Inventory>()
            .map_or(0, |inventory| inventory.amount(test_id("cooked_fish")))
            + app
                .world()
                .entity(citizen)
                .get::<Inventory>()
                .map_or(0, |inventory| inventory.amount(test_id("cooked_fish"))),
        2,
        "abandoning a batched output haul should preserve the carried food without duplication or loss"
    );
    let lifecycle = app.world().entity(job).get::<JobLifecycle>().copied();
    assert!(
        matches!(
            lifecycle,
            Some(JobLifecycle::Blocked | JobLifecycle::Open | JobLifecycle::Cancelled)
        ),
        "batched output haul jobs should not complete after the destination disappears, got {lifecycle:?}"
    );
    assert!(
        app.world().entity(job).get::<ClaimedByWorker>().is_none(),
        "batched output haul jobs should release their claimant after abandonment"
    );
}

#[test]
fn claimed_harvest_jobs_deposit_directly_to_nearby_construction_site() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_recovery_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(60), "Direct"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Ari", GridPosition::new(0, 1));
    // Construction site close to source; public storage far away.
    let site = spawn_construction_site_with_inventory(
        &mut app,
        settlement,
        "Campfire Site",
        GridPosition::new(3, 1),
        building_kind("campfire"),
        0,
    );
    let stash = app
        .world_mut()
        .spawn((
            Name::new("Far Stash"),
            BelongsToSettlement(settlement),
            GridPosition::new(8, 1),
            Inventory::default(),
            StorageAccess::Public,
            PublicStorageCapacity(16),
        ))
        .id();
    let node = spawn_resource_node_with_facets(
        &mut app,
        "Stick Scrub",
        GridPosition::new(1, 1),
        node_kinds::STICK_SCRUB,
        &[HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("sticks"), 5),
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
        "Harvest",
        node,
        citizen,
        test_id("sticks"),
        3,
    );

    run_update_step(&mut app);
    run_fixed_steps(&mut app, 8, Duration::from_secs(1));

    // Sticks should have been deposited to the construction site, not to distant storage.
    assert_eq!(
        app.world()
            .entity(site)
            .get::<Inventory>()
            .unwrap()
            .amount(test_id("sticks")),
        3
    );
    assert_eq!(
        app.world()
            .entity(stash)
            .get::<Inventory>()
            .unwrap()
            .amount(test_id("sticks")),
        0
    );
    assert!(app.world().entity(citizen).get::<Inventory>().is_none());
    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
}

#[test]
fn harvest_delivery_to_despawned_construction_site_triggers_carry_recovery() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_recovery_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(61), "Recovery"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Bex", GridPosition::new(0, 1));
    let site = spawn_construction_site_with_inventory(
        &mut app,
        settlement,
        "Campfire Site",
        GridPosition::new(3, 1),
        building_kind("campfire"),
        0,
    );
    app.world_mut().spawn((
        Name::new("Backup Stash"),
        BelongsToSettlement(settlement),
        GridPosition::new(8, 1),
        Inventory::default(),
        StorageAccess::Public,
        PublicStorageCapacity(16),
    ));
    let node = spawn_resource_node_with_facets(
        &mut app,
        "Stick Scrub",
        GridPosition::new(1, 1),
        node_kinds::STICK_SCRUB,
        &[HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("sticks"), 5),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        }],
    );
    let _job = spawn_claimed_harvest_job(
        &mut app,
        settlement,
        "Harvest",
        node,
        citizen,
        test_id("sticks"),
        2,
    );

    // Build the plan (which will target the construction site) and install it.
    run_update_step(&mut app);
    // Let the worker pick up sticks from the node.
    run_fixed_steps(&mut app, 3, Duration::from_secs(1));

    // Verify worker has sticks before we despawn the site.
    assert!(
        app.world()
            .entity(citizen)
            .get::<Inventory>()
            .is_some_and(|inv| inv.amount(test_id("sticks")) > 0),
        "worker should be carrying sticks after harvest"
    );

    // Despawn the construction site while the worker is carrying goods toward it.
    app.world_mut().despawn(site);

    // Let the worker try to deposit and fail.
    run_fixed_steps(&mut app, 6, Duration::from_secs(1));

    // Worker should be marked for public storage recovery.
    let citizen_ref = app.world().entity(citizen);
    assert!(
        citizen_ref.contains::<NeedsPublicStorageHauling>(),
        "worker should be marked for public-storage recovery after destination disappears"
    );
    assert_eq!(
        citizen_ref.get::<StorageAccess>(),
        Some(&StorageAccess::InTransit)
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn three_haulers_recover_carried_goods_when_construction_site_despawns() {
    let navigation = NavigationGrid::new(UVec2::new(12, 5), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(611),
            "Haul Recovery",
        ))
        .id();
    let citizens = spawn_citizen_squad_at(
        &mut app,
        settlement,
        &[
            ("Aster", GridPosition::new(0, 1)),
            ("Bryn", GridPosition::new(0, 2)),
            ("Caro", GridPosition::new(0, 3)),
        ],
    );
    let source_stash = app
        .world_mut()
        .spawn((
            Name::new("Source Stash"),
            BelongsToSettlement(settlement),
            GridPosition::new(2, 2),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 9);
                inventory
            },
            StorageAccess::Public,
            PublicStorageCapacity(16),
        ))
        .id();
    let backup_stash = app
        .world_mut()
        .spawn((
            Name::new("Backup Stash"),
            BelongsToSettlement(settlement),
            GridPosition::new(10, 2),
            Inventory::default(),
            StorageAccess::Public,
            PublicStorageCapacity(16),
        ))
        .id();
    let site = spawn_construction_site_with_inventory(
        &mut app,
        settlement,
        "Campfire Site",
        GridPosition::new(7, 2),
        building_kind("campfire"),
        0,
    );
    let jobs: Vec<_> = ["Deliver A", "Deliver B", "Deliver C"]
        .into_iter()
        .zip(citizens.iter().copied())
        .map(|(name, citizen)| {
            spawn_claimed_construction_delivery_job(&mut app, settlement, name, site, citizen, 3)
        })
        .collect();

    for (citizen, job) in citizens.iter().copied().zip(jobs.iter().copied()) {
        let plan = {
            let world = app.world_mut();
            build_job_activity_plan_for_test(world, citizen, job).unwrap()
        };
        let plan = materialize_plan(&mut app, citizen, plan);
        app.world_mut()
            .entity_mut(citizen)
            .insert(CurrentIntention::ExecuteSettlementJob(job));
        app.world_mut().entity_mut(citizen).insert(plan);
    }

    for _ in 0..12 {
        run_fixed_steps(&mut app, 1, Duration::from_secs(1));
        if citizens.iter().all(|citizen| {
            app.world()
                .entity(*citizen)
                .get::<Inventory>()
                .is_some_and(|inventory| inventory.amount(test_id("sticks")) == 3)
        }) {
            break;
        }
    }

    for citizen in &citizens {
        assert_eq!(
            app.world()
                .entity(*citizen)
                .get::<Inventory>()
                .map_or(0, |inventory| inventory.amount(test_id("sticks"))),
            3,
            "each worker should be carrying sticks before the construction site disappears"
        );
    }

    app.world_mut().despawn(site);
    app.world_mut().despawn(source_stash);

    let mut saw_recovery = vec![false; citizens.len()];
    for _ in 0..12 {
        run_fixed_steps(&mut app, 1, Duration::from_secs(1));
        for (index, citizen) in citizens.iter().enumerate() {
            saw_recovery[index] |= app
                .world()
                .entity(*citizen)
                .contains::<NeedsPublicStorageHauling>();
        }
        if saw_recovery.iter().all(|observed| *observed) {
            break;
        }
    }

    assert!(
        saw_recovery.iter().all(|observed| *observed),
        "every worker should enter public-storage recovery after the destination disappears"
    );

    for _ in 0..24 {
        run_ai_steps(&mut app, 1);
        if app
            .world()
            .entity(backup_stash)
            .get::<Inventory>()
            .is_some_and(|inventory| inventory.amount(test_id("sticks")) == 9)
        {
            break;
        }
    }

    assert_eq!(
        app.world()
            .entity(backup_stash)
            .get::<Inventory>()
            .unwrap()
            .amount(test_id("sticks")),
        9
    );
    for citizen in &citizens {
        assert!(
            app.world()
                .entity(*citizen)
                .get::<Inventory>()
                .is_none_or(Inventory::is_empty),
            "workers should deposit recovered sticks into the backup stash"
        );
    }
    for job in &jobs {
        let lifecycle = app.world().entity(*job).get::<JobLifecycle>().copied();
        assert!(
            matches!(
                lifecycle,
                Some(JobLifecycle::Blocked | JobLifecycle::Open | JobLifecycle::Cancelled)
            ),
            "abandoned haul jobs should not complete after the site disappears, got {:?}",
            lifecycle
        );
        assert!(
            app.world().entity(*job).get::<ClaimedByWorker>().is_none(),
            "abandoned haul jobs should release their claimant"
        );
    }
}

fn first_workbench(app: &App, workstation: Entity) -> Entity {
    app.world()
        .entity(workstation)
        .get::<WorkstationWorkbenchEntities>()
        .and_then(|workbenches| workbenches.iter().next())
        .expect("workstation should materialize at least one workbench")
}

#[test]
fn carry_recovery_prefers_exact_unattended_workbench_demand_for_raw_fish() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement;
    let stash;
    let drying_rack;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(612), "Workbench Recovery");
        settlement = fixture.settlement();
        stash = fixture.public_storage(GridPosition::new(8, 1), 8);
        drying_rack = fixture.building(
            BuildingContentId::from("drying_rack"),
            GridPosition::new(4, 1),
        );
    }
    run_update_step(&mut app);

    let workbench = first_workbench(&app, drying_rack);
    let citizen = spawn_citizen_at(&mut app, settlement, "Ari", GridPosition::new(0, 1));
    {
        let world = app.world_mut();
        world.entity_mut(workbench).insert((
            WorkstationWorkbenchLifecycle::AwaitingInputs,
            WorkstationWorkbenchAssignment { recipe: DRY_FISH },
        ));
        world.entity_mut(citizen).insert((
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("raw_fish"), 1);
                inventory
            },
            StorageAccess::InTransit,
            NeedsPublicStorageHauling,
            CarryRecoveryTarget {
                resource: test_id("raw_fish"),
                input_target: workbench,
            },
        ));
    }
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Recover raw fish", settlement),
            JobKind::HaulToPublicStorage,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(citizen)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobResourceAmount {
                resource: test_id("raw_fish"),
                amount: 1,
            },
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Hauling, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };
    assert_eq!(
        plan.steps(),
        &[
            ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(drying_rack)),
            ActivityPrimitive::instant(DepositToWorkstationInput {
                workstation: drying_rack,
                input_target: workbench,
                resource: test_id("raw_fish"),
                amount: 1,
            }),
        ]
    );

    assert_eq!(
        workstation_station_stock_inventory(app.world(), drying_rack)
            .unwrap()
            .amount(test_id("raw_fish")),
        0
    );
    assert_eq!(
        app.world()
            .entity(stash)
            .get::<Inventory>()
            .unwrap()
            .amount(test_id("raw_fish")),
        0
    );
}

#[test]
fn carry_recovery_falls_back_to_station_stock_when_exact_workbench_is_processing() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement;
    let stash;
    let drying_rack;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(613), "Station Recovery");
        settlement = fixture.settlement();
        stash = fixture.public_storage(GridPosition::new(8, 1), 8);
        drying_rack = fixture.building(
            BuildingContentId::from("drying_rack"),
            GridPosition::new(4, 1),
        );
    }
    run_update_step(&mut app);

    let workbench = first_workbench(&app, drying_rack);
    let citizen = spawn_citizen_at(&mut app, settlement, "Bex", GridPosition::new(0, 1));
    {
        let world = app.world_mut();
        world.entity_mut(workbench).insert((
            WorkstationWorkbenchLifecycle::PassiveProcessing,
            WorkstationWorkbenchAssignment { recipe: DRY_FISH },
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("raw_fish"), 1);
                inventory
            },
            UnattendedRecipeProcess::from_duration(
                DRY_FISH,
                GameTimeDuration::from_hours(12),
                vec![ResourceAmount::new(test_id("dried_fish"), 1)],
            ),
        ));
        world.entity_mut(citizen).insert((
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("raw_fish"), 1);
                inventory
            },
            StorageAccess::InTransit,
            NeedsPublicStorageHauling,
            CarryRecoveryTarget {
                resource: test_id("raw_fish"),
                input_target: workbench,
            },
        ));
    }
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Recover raw fish", settlement),
            JobKind::HaulToPublicStorage,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(citizen)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobResourceAmount {
                resource: test_id("raw_fish"),
                amount: 1,
            },
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Hauling, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };
    assert_eq!(
        plan.steps(),
        &[
            ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(drying_rack)),
            ActivityPrimitive::instant(DepositToWorkstationInput {
                workstation: drying_rack,
                input_target: drying_rack,
                resource: test_id("raw_fish"),
                amount: 1,
            }),
        ]
    );

    let plan = materialize_plan(&mut app, citizen, plan);
    app.world_mut()
        .entity_mut(citizen)
        .insert((CurrentIntention::ExecuteSettlementJob(job), plan));
    for _ in 0..8 {
        run_fixed_steps(&mut app, 1, Duration::from_secs(1));
        if app.world().entity(job).get::<JobLifecycle>() == Some(&JobLifecycle::Completed) {
            break;
        }
    }

    assert_eq!(
        app.world()
            .entity(workbench)
            .get::<Inventory>()
            .unwrap()
            .amount(test_id("raw_fish")),
        1
    );
    assert_eq!(
        workstation_station_stock_inventory(app.world(), drying_rack)
            .unwrap()
            .amount(test_id("raw_fish")),
        1
    );
    assert_eq!(
        app.world()
            .entity(stash)
            .get::<Inventory>()
            .unwrap()
            .amount(test_id("raw_fish")),
        0
    );
    assert!(
        app.world()
            .entity(citizen)
            .get::<Inventory>()
            .is_none_or(Inventory::is_empty)
    );
    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
}

#[test]
fn carry_recovery_falls_back_to_public_storage_when_workstation_has_no_safe_capacity() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement;
    let stash;
    let drying_rack;
    {
        let world = app.world_mut();
        let mut fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(614), "Public Recovery");
        settlement = fixture.settlement();
        stash = fixture.public_storage(GridPosition::new(8, 1), 8);
        drying_rack = fixture.building(
            BuildingContentId::from("drying_rack"),
            GridPosition::new(4, 1),
        );
    }
    run_update_step(&mut app);

    let workbench = first_workbench(&app, drying_rack);
    let citizen = spawn_citizen_at(&mut app, settlement, "Caro", GridPosition::new(0, 1));
    {
        let world = app.world_mut();
        world.entity_mut(workbench).insert((
            WorkstationWorkbenchLifecycle::PassiveProcessing,
            WorkstationWorkbenchAssignment { recipe: DRY_FISH },
            UnattendedRecipeProcess::from_duration(
                DRY_FISH,
                GameTimeDuration::from_hours(12),
                vec![ResourceAmount::new(test_id("dried_fish"), 1)],
            ),
        ));
        let input_capacity = world
            .get::<WorkstationCapacity>(drying_rack)
            .expect("drying rack should expose capacity")
            .input_buffer_capacity;
        let mut station_stock = workstation_station_stock_inventory_mut(world, drying_rack);
        station_stock.add_stable(test_id("berries"), input_capacity);
        world.entity_mut(citizen).insert((
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("raw_fish"), 1);
                inventory
            },
            StorageAccess::InTransit,
            NeedsPublicStorageHauling,
            CarryRecoveryTarget {
                resource: test_id("raw_fish"),
                input_target: workbench,
            },
        ));
    }
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Recover raw fish", settlement),
            JobKind::HaulToPublicStorage,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::Entity(citizen)),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobResourceAmount {
                resource: test_id("raw_fish"),
                amount: 1,
            },
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Hauling, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };
    assert_eq!(
        plan.steps(),
        &[
            ActivityPrimitive::Movement(MovementPrimitive::MoveToEntity(stash)),
            ActivityPrimitive::instant(DepositToPublicStorage {
                destination: stash,
                resource: test_id("raw_fish"),
                amount: 1,
            }),
        ]
    );

    let plan = materialize_plan(&mut app, citizen, plan);
    app.world_mut()
        .entity_mut(citizen)
        .insert((CurrentIntention::ExecuteSettlementJob(job), plan));
    for _ in 0..10 {
        run_fixed_steps(&mut app, 1, Duration::from_secs(1));
        if app.world().entity(job).get::<JobLifecycle>() == Some(&JobLifecycle::Completed) {
            break;
        }
    }

    assert_eq!(
        app.world()
            .entity(stash)
            .get::<Inventory>()
            .unwrap()
            .amount(test_id("raw_fish")),
        1
    );
    assert_eq!(
        workstation_station_stock_inventory(app.world(), drying_rack)
            .unwrap()
            .amount(test_id("raw_fish")),
        0
    );
    assert!(
        app.world()
            .entity(citizen)
            .get::<Inventory>()
            .is_none_or(Inventory::is_empty)
    );
    assert_eq!(
        app.world().entity(job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Completed)
    );
}

#[test]
fn two_harvesters_competing_for_same_construction_demand_both_deliver_to_site() {
    let navigation = NavigationGrid::new(UVec2::new(12, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(62), "Conflict"))
        .id();
    let citizen_a = spawn_citizen_at(&mut app, settlement, "Aster", GridPosition::new(0, 1));
    let citizen_b = spawn_citizen_at(&mut app, settlement, "Bryn", GridPosition::new(0, 2));
    // Construction site needs 12 sticks total; each harvest yields 10 sticks.
    let _site = spawn_construction_site_with_inventory(
        &mut app,
        settlement,
        "Campfire Site",
        GridPosition::new(3, 1),
        building_kind("campfire"),
        0,
    );
    let _stash = app
        .world_mut()
        .spawn((
            Name::new("Stash"),
            BelongsToSettlement(settlement),
            GridPosition::new(10, 1),
            Inventory::default(),
            StorageAccess::Public,
            PublicStorageCapacity(32),
        ))
        .id();
    let node_a = spawn_resource_node_with_facets(
        &mut app,
        "Scrub A",
        GridPosition::new(1, 1),
        node_kinds::STICK_SCRUB,
        &[HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("sticks"), 10),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        }],
    );
    let node_b = spawn_resource_node_with_facets(
        &mut app,
        "Scrub B",
        GridPosition::new(1, 2),
        node_kinds::STICK_SCRUB,
        &[HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("sticks"), 10),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        }],
    );
    // First worker plans 10 sticks — reserves 10 of the 12 construction demand.
    let job_a = spawn_claimed_harvest_job(
        &mut app,
        settlement,
        "Harvest A",
        node_a,
        citizen_a,
        test_id("sticks"),
        10,
    );
    let plan_a = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen_a, job_a).unwrap()
    };
    let plan_a = materialize_plan(&mut app, citizen_a, plan_a);
    app.world_mut().entity_mut(citizen_a).insert(plan_a);

    // Second worker plans 10 sticks — construction uses outstanding demand (ignoring
    // reservations) so both workers can deliver to the site concurrently. This prevents
    // deadlocks when reservation slots are saturated but deliveries stall.
    let job_b = spawn_claimed_harvest_job(
        &mut app,
        settlement,
        "Harvest B",
        node_b,
        citizen_b,
        test_id("sticks"),
        10,
    );
    let plan_b = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen_b, job_b).unwrap()
    };

    let has_construction_deposit = plan_b.steps().iter().any(|step| {
        step.as_instant::<DepositToConstruction>()
            .is_some_and(|i| i.resource == test_id("sticks"))
    });
    assert!(
        has_construction_deposit,
        "second worker should also deliver to construction site, got: {:?}",
        plan_b.steps()
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn three_haulers_competing_for_same_construction_demand_complete_without_starvation() {
    let navigation = NavigationGrid::new(UVec2::new(12, 5), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(612),
            "Construction Demand",
        ))
        .id();
    let citizens = spawn_citizen_squad_at(
        &mut app,
        settlement,
        &[
            ("Aster", GridPosition::new(0, 1)),
            ("Bryn", GridPosition::new(0, 2)),
            ("Caro", GridPosition::new(0, 3)),
        ],
    );
    let stash = app
        .world_mut()
        .spawn((
            Name::new("Shared Stash"),
            BelongsToSettlement(settlement),
            GridPosition::new(2, 2),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 9);
                inventory
            },
            StorageAccess::Public,
            PublicStorageCapacity(16),
        ))
        .id();
    let site = spawn_construction_site_with_inventory(
        &mut app,
        settlement,
        "Campfire Site",
        GridPosition::new(7, 2),
        building_kind("campfire"),
        0,
    );
    let jobs: Vec<_> = ["Deliver A", "Deliver B", "Deliver C"]
        .into_iter()
        .zip(citizens.iter().copied())
        .map(|(name, citizen)| {
            spawn_claimed_construction_delivery_job(&mut app, settlement, name, site, citizen, 3)
        })
        .collect();
    let plans: Vec<_> = citizens
        .iter()
        .copied()
        .zip(jobs.iter().copied())
        .map(|(citizen, job)| {
            let world = app.world_mut();
            build_job_activity_plan_for_test(world, citizen, job).unwrap()
        })
        .collect();

    for plan in &plans {
        assert!(
            plan.steps()
                .iter()
                .any(|step| step.is_instant::<DepositToConstruction>()),
            "every hauler should keep a construction deposit in its plan"
        );
    }

    for ((citizen, job), plan) in citizens
        .iter()
        .copied()
        .zip(jobs.iter().copied())
        .zip(plans.into_iter())
    {
        let plan = materialize_plan(&mut app, citizen, plan);
        app.world_mut()
            .entity_mut(citizen)
            .insert(CurrentIntention::ExecuteSettlementJob(job));
        app.world_mut().entity_mut(citizen).insert(plan);
    }

    for _ in 0..24 {
        run_fixed_steps(&mut app, 1, Duration::from_secs(1));
        if jobs
            .iter()
            .all(|job| app.world().entity(*job).get::<ClaimedByWorker>().is_none())
        {
            break;
        }
    }

    assert_eq!(
        app.world()
            .entity(stash)
            .get::<Inventory>()
            .unwrap()
            .amount(test_id("sticks")),
        0
    );
    assert_eq!(
        app.world()
            .entity(site)
            .get::<Inventory>()
            .unwrap()
            .amount(test_id("sticks")),
        9
    );
    assert!(
        jobs.iter()
            .all(|job| { app.world().entity(*job).get::<ClaimedByWorker>().is_none() }),
        "shared construction demand should not leave any hauler stuck claiming the shared site"
    );
    for citizen in &citizens {
        assert!(
            app.world()
                .entity(*citizen)
                .get::<Inventory>()
                .is_none_or(Inventory::is_empty),
            "workers should not keep leftover goods after completing construction deliveries"
        );
    }
}

#[test]
fn claimed_portable_recipe_deposits_output_directly_to_nearby_construction_site() {
    let navigation = NavigationGrid::new(UVec2::new(10, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(63),
            "PortableDirect",
        ))
        .id();
    let citizen = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Cal", settlement),
            GridPosition::new(0, 1),
        ))
        .id();
    // Storage hut near worker has input sticks.
    let _stash = app
        .world_mut()
        .spawn((
            BelongsToSettlement(settlement),
            GridPosition::new(1, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 4);
                inventory
            },
            StorageAccess::Public,
            PublicStorageCapacity(16),
        ))
        .id();
    // Construction site close to crafting location.
    let _site = spawn_construction_site_with_inventory(
        &mut app,
        settlement,
        "Campfire Site",
        GridPosition::new(3, 1),
        building_kind("campfire"),
        0,
    );
    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Handcraft harpoon", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::AnyPublicStorage),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobWorkAmount(60),
            JobRecipe(CRAFT_WOODEN_HARPOON),
            JobRecipeExecutionContext(RecipeExecutionContext::Portable),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Processing, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };

    // Harpoon is not a construction material, so the output should go to public storage,
    // not to the construction site.
    let has_public_storage_deposit = plan.steps().iter().any(|step| {
        step.as_instant::<DepositToPublicStorage>()
            .is_some_and(|i| i.resource == test_id("wooden_harpoon") && i.amount == 1)
    });
    let has_construction_deposit = plan
        .steps()
        .iter()
        .any(|step| step.is_instant::<DepositToConstruction>());
    assert!(
        has_public_storage_deposit,
        "portable recipe output (harpoon) should go to public storage since construction doesn't need it, got: {:?}",
        plan.steps()
    );
    assert!(
        !has_construction_deposit,
        "should not deposit non-construction materials to construction site"
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn portable_recipe_output_recovers_when_planned_storage_despawns_mid_plan() {
    let navigation = NavigationGrid::new(UVec2::new(12, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(613),
            "Portable Recovery",
        ))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Pax", GridPosition::new(0, 1));
    let source_stash = spawn_public_named_tool_stash(
        &mut app,
        settlement,
        "Input Stash",
        GridPosition::new(2, 1),
        test_id("sticks"),
        5,
    );
    let backup_stash = spawn_public_stash(&mut app, settlement, GridPosition::new(8, 1), 0);
    {
        let world = app.world_mut();
        let mut settlement_entity = world.entity_mut(settlement);
        settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .unwrap()
            .set(test_id("wooden_harpoon"), 1);
        assert!(apply_unlock(
            &mut settlement_entity
                .get_mut::<crate::gameplay::settlement::SettlementUnlockState>()
                .unwrap(),
            PRIMITIVE_CRAFTING,
        ));
    }
    run_update_step(&mut app);

    let job = app
        .world_mut()
        .spawn((
            SettlementJobBundle::new("Handcraft harpoon", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Claimed,
            JobSource(JobEndpoint::AnyPublicStorage),
            JobDestination(JobEndpoint::AnyPublicStorage),
            JobWorkAmount(60),
            JobRecipe(CRAFT_WOODEN_HARPOON),
            JobRecipeExecutionContext(RecipeExecutionContext::Portable),
            JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Processing, 1, 1),
            ClaimedByWorker(citizen),
        ))
        .id();

    let plan = {
        let world = app.world_mut();
        build_job_activity_plan_for_test(world, citizen, job).unwrap()
    };
    assert!(
        plan.steps()
            .iter()
            .any(|step| step.is_instant::<PerformPortableRecipeWork>()),
        "portable recipe plan should include the recipe work step"
    );
    assert!(
        plan.steps().iter().any(|step| {
            step.as_instant::<PickUpFromInventory>()
                .is_some_and(|pickup| pickup.resource == test_id("sticks") && pickup.amount == 2)
        }),
        "portable recipe plan should pick up stick inputs from public storage"
    );
    let planned_output_storage = plan
        .steps()
        .iter()
        .find_map(|step| {
            step.as_instant::<DepositToPublicStorage>()
                .and_then(|deposit| {
                    (deposit.resource == test_id("wooden_harpoon")).then_some(deposit.destination)
                })
        })
        .expect("portable recipe plan should include an output deposit");
    let recovery_storage = if planned_output_storage == source_stash {
        backup_stash
    } else {
        source_stash
    };
    let plan = materialize_plan(&mut app, citizen, plan);
    app.world_mut()
        .entity_mut(citizen)
        .insert(CurrentIntention::ExecuteSettlementJob(job));
    app.world_mut().entity_mut(citizen).insert(plan);

    for _ in 0..12 {
        run_fixed_steps(&mut app, 1, Duration::from_secs(1));
        if app
            .world()
            .entity(citizen)
            .get::<Inventory>()
            .is_some_and(|inventory| inventory.amount(test_id("sticks")) == 2)
        {
            break;
        }
    }

    assert_eq!(
        app.world()
            .entity(citizen)
            .get::<Inventory>()
            .map_or(0, |inventory| inventory.amount(test_id("sticks"))),
        2,
        "worker should be carrying recipe inputs before the planned output storage disappears"
    );

    app.world_mut().despawn(planned_output_storage);

    let mut saw_recovery = false;
    for _ in 0..24 {
        run_fixed_steps(&mut app, 1, Duration::from_secs(1));
        saw_recovery |= app
            .world()
            .entity(citizen)
            .contains::<NeedsPublicStorageHauling>();
        if saw_recovery {
            break;
        }
    }

    assert!(
        saw_recovery,
        "losing the planned output storage should trigger public-storage recovery for the crafted output"
    );
    for _ in 0..24 {
        run_ai_steps(&mut app, 1);
        if app
            .world()
            .entity(recovery_storage)
            .get::<Inventory>()
            .is_some_and(|inventory| inventory.amount(test_id("wooden_harpoon")) == 1)
        {
            break;
        }
    }
    assert_eq!(
        app.world()
            .entity(recovery_storage)
            .get::<Inventory>()
            .unwrap()
            .amount(test_id("wooden_harpoon")),
        1
    );
    assert!(
        app.world()
            .entity(citizen)
            .get::<Inventory>()
            .is_none_or(Inventory::is_empty),
        "worker should not keep the crafted output after recovery finishes"
    );
    let lifecycle = app.world().entity(job).get::<JobLifecycle>().copied();
    assert!(
        matches!(
            lifecycle,
            Some(JobLifecycle::Blocked | JobLifecycle::Open | JobLifecycle::Cancelled)
        ),
        "recipe job should abandon instead of completing after its deposit destination disappears, got {:?}",
        lifecycle
    );
}
