use super::*;

#[test]
fn enter_building_primitive_inserts_inside_building_component() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(200), "Test"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Resident", GridPosition::new(0, 1));
    let hut = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("hut")),
            GridPosition::new(3, 1),
            Enterable,
        ))
        .id();

    run_update_step(&mut app);

    // Execute the enter building primitive directly
    {
        let world = app.world_mut();
        let result = run_execute_enter_building(world, citizen, hut);
        assert!(result.is_ok());
    }

    // Verify the citizen has the InsideBuilding component
    let inside = app.world().entity(citizen).get::<InsideBuilding>().copied();
    assert_eq!(inside, Some(InsideBuilding(hut)));

    // Verify the building tracks the occupant via relationship
    let occupants = app
        .world()
        .entity(hut)
        .get::<BuildingOccupants>()
        .expect("building should have occupants");
    assert!(occupants.contains(citizen));
    assert_eq!(occupants.len(), 1);
}

#[test]
fn enter_building_primitive_fails_for_non_enterable_building() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(201), "Test"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Worker", GridPosition::new(0, 1));
    // Storage hut is NOT enterable (no Enterable component)
    let storage_hut = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("storage_hut")),
            GridPosition::new(3, 1),
        ))
        .id();

    run_update_step(&mut app);

    // Execute the enter building primitive - should fail
    {
        let world = app.world_mut();
        let result = run_execute_enter_building(world, citizen, storage_hut);
        assert_eq!(result, Err(ActivityFailureReason::InvalidDestination));
    }

    // Verify the citizen does NOT have the InsideBuilding component
    assert!(
        !app.world().entity(citizen).contains::<InsideBuilding>(),
        "citizen should not have InsideBuilding for non-enterable building"
    );
}

#[test]
fn enter_building_primitive_is_idempotent() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(202), "Test"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Resident", GridPosition::new(0, 1));
    let hut = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("hut")),
            GridPosition::new(3, 1),
            Enterable,
        ))
        .id();

    run_update_step(&mut app);

    // Enter the building first time
    {
        let world = app.world_mut();
        assert!(run_execute_enter_building(world, citizen, hut).is_ok());
    }

    // Enter again - should succeed without error (idempotent)
    {
        let world = app.world_mut();
        let result = run_execute_enter_building(world, citizen, hut);
        assert!(result.is_ok());
    }

    // Still inside the same building
    let inside = app.world().entity(citizen).get::<InsideBuilding>().copied();
    assert_eq!(inside, Some(InsideBuilding(hut)));
}

#[test]
fn exit_building_primitive_removes_inside_building_and_places_agent() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(203), "Test"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Resident", GridPosition::new(0, 1));
    let hut = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("hut")),
            GridPosition::new(3, 1),
            Enterable,
        ))
        .id();

    run_update_step(&mut app);

    // First enter the building
    {
        let world = app.world_mut();
        run_execute_enter_building(world, citizen, hut).unwrap();
    }

    // Verify citizen is inside
    assert!(app.world().entity(citizen).contains::<InsideBuilding>());

    // Execute exit building primitive
    let exit_result = {
        let world = app.world_mut();
        run_execute_exit_building(world, citizen, hut)
    };
    assert!(exit_result.is_ok());

    // Verify the citizen no longer has InsideBuilding
    assert!(
        !app.world().entity(citizen).contains::<InsideBuilding>(),
        "citizen should not have InsideBuilding after exit"
    );

    // Verify the citizen has been placed at a valid position near the building
    let grid_pos = app
        .world()
        .entity(citizen)
        .get::<GridPosition>()
        .copied()
        .expect("citizen should have GridPosition after exit");

    // The hut is at (3, 1) with size 2x2, so interaction cells should be nearby
    // The exact cell depends on the navigation grid, but it should be adjacent
    let hut_rect = GridRect::new(3, 1, 2, 2);
    let is_near_building = grid_pos.0.x >= hut_rect.min.x - 1
        && grid_pos.0.x <= hut_rect.max_exclusive().x
        && grid_pos.0.y >= hut_rect.min.y - 1
        && grid_pos.0.y <= hut_rect.max_exclusive().y;
    assert!(
        is_near_building,
        "citizen should be placed near the building, got {:?}",
        grid_pos
    );
}

#[test]
fn exit_building_primitive_is_idempotent_when_not_inside() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(204), "Test"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Resident", GridPosition::new(0, 1));
    let hut = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("hut")),
            GridPosition::new(3, 1),
            Enterable,
        ))
        .id();

    run_update_step(&mut app);

    // Try to exit when not inside - should succeed without error
    let result = {
        let world = app.world_mut();
        run_execute_exit_building(world, citizen, hut)
    };
    assert!(
        result.is_ok(),
        "exiting when not inside should be idempotent success"
    );
}

#[test]
fn exit_building_primitive_succeeds_when_inside_different_building() {
    let navigation = NavigationGrid::new(UVec2::new(10, 6), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(205), "Test"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Resident", GridPosition::new(0, 1));
    let hut1 = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("hut")),
            GridPosition::new(3, 1),
            Enterable,
        ))
        .id();
    let hut2 = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("hut")),
            GridPosition::new(6, 1),
            Enterable,
        ))
        .id();

    run_update_step(&mut app);

    // Enter hut1
    {
        let world = app.world_mut();
        run_execute_enter_building(world, citizen, hut1).unwrap();
    }

    // Try to exit hut2 when inside hut1 - should succeed
    let result = {
        let world = app.world_mut();
        run_execute_exit_building(world, citizen, hut2)
    };
    assert!(
        result.is_ok(),
        "exiting a building you're not in should succeed when inside a different building"
    );
}

#[test]
fn exit_building_primitive_fails_if_building_does_not_exist() {
    let navigation = NavigationGrid::new(UVec2::new(8, 4), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(206), "Test"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Resident", GridPosition::new(0, 1));

    // Simulate citizen being "inside" a building with no spatial data (unresolvable grid rect)
    let unresolvable_building = app.world_mut().spawn_empty().id();
    app.world_mut()
        .entity_mut(citizen)
        .insert(InsideBuilding(unresolvable_building));

    let result = {
        let world = app.world_mut();
        run_execute_exit_building(world, citizen, unresolvable_building)
    };
    assert_eq!(
        result,
        Err(ActivityFailureReason::InvalidDestination),
        "exiting a building with no spatial data should fail"
    );
}

// Import the functions for testing
use crate::gameplay::ai::execution::{
    execute_enter_building_primitive, execute_exit_building_primitive, execute_harvest_primitive,
    execute_public_storage_deposit_primitive, start_activity_movements,
};
use crate::gameplay::construction::components::Enterable;

// ---------------------------------------------------------------------------
// Helper wrappers: extract SystemState boilerplate from individual tests
// ---------------------------------------------------------------------------

fn run_execute_enter_building(
    world: &mut World,
    agent: Entity,
    building: Entity,
) -> Result<(), ActivityFailureReason> {
    let mut state = SystemState::<(
        Commands,
        Query<(), (With<Enterable>, Without<ConstructionRuntimeIssues>)>,
        Query<&InsideBuilding>,
    )>::new(world);
    let result = {
        let (mut commands, enterables, inside_buildings) = state.get_mut(world);
        execute_enter_building_primitive(
            &mut commands,
            agent,
            building,
            &enterables,
            &inside_buildings,
        )
    };
    state.apply(world);
    result
}

fn run_execute_exit_building(
    world: &mut World,
    agent: Entity,
    building: Entity,
) -> Result<(), ActivityFailureReason> {
    let mut state: SystemState<(
        Commands,
        Query<&NavigationGrid, With<WorldMap>>,
        Query<&InsideBuilding>,
        Query<SpatialEntityQuery>,
    )> = SystemState::new(world);
    let result = {
        let (mut commands, navigation_q, inside_buildings, spatial_entities) = state.get_mut(world);
        let Ok(navigation) = navigation_q.single() else {
            return Err(ActivityFailureReason::InvalidDestination);
        };
        let construction_catalog = crate::gameplay::construction::test_construction_catalog();
        execute_exit_building_primitive(
            &mut commands,
            agent,
            building,
            &construction_catalog,
            navigation,
            &inside_buildings,
            &spatial_entities,
        )
    };
    state.apply(world);
    result
}

pub fn run_execute_harvest(
    world: &mut World,
    worker: Entity,
    source: Entity,
    resource: ResourceId,
    amount: u32,
) -> Result<(), ActivityFailureReason> {
    let current_time = world
        .get_resource::<crate::gameplay::world::GameTime>()
        .copied()
        .unwrap_or_default();
    let game_time_config = world
        .get_resource::<crate::gameplay::world::GameTimeConfig>()
        .copied()
        .unwrap_or_default();
    let mut state: SystemState<(
        Commands,
        Query<&mut Inventory, With<Citizen>>,
        Query<&mut ResourceNodeStock>,
        Query<(), With<HarvestFacet>>,
        Query<&HarvestFacets>,
        Query<(), With<ResourceNode>>,
        Query<SpatialEntityQuery>,
    )> = SystemState::new(world);
    let result = {
        let (
            mut commands,
            mut citizen_invs,
            mut stocks,
            facet_markers,
            facets_list,
            node_markers,
            spatial,
        ) = state.get_mut(world);
        execute_harvest_primitive(
            &mut commands,
            worker,
            source,
            resource,
            amount,
            current_time,
            &game_time_config,
            &crate::prelude::test_resource_catalog(),
            &crate::gameplay::economy::test_economy_tuning(),
            &mut citizen_invs,
            &mut stocks,
            &facet_markers,
            &facets_list,
            &node_markers,
            &spatial,
        )
        .map(|_| ())
    };
    state.apply(world);
    if let Some(request) = world
        .get::<crate::gameplay::economy::UpdateWorkerCarryStateRequest>(worker)
        .copied()
    {
        crate::gameplay::economy::apply_worker_carry_state_request(world, request);
        world
            .entity_mut(worker)
            .remove::<crate::gameplay::economy::UpdateWorkerCarryStateRequest>();
    }
    result
}

pub fn run_execute_public_storage_deposit(
    world: &mut World,
    worker: Entity,
    destination: Entity,
    resource: ResourceId,
    amount: u32,
) -> Result<(), ActivityFailureReason> {
    let mut state: SystemState<(
        Commands,
        Query<&mut Inventory, With<Citizen>>,
        Query<&mut Inventory, Without<Citizen>>,
        Query<&StorageAccess, Without<Citizen>>,
        Query<&PublicStorageCapacity>,
    )> = SystemState::new(world);
    let result = {
        let (mut commands, mut citizen_invs, mut storage_invs, storage_accesses, capacities) =
            state.get_mut(world);
        execute_public_storage_deposit_primitive(
            &mut commands,
            worker,
            destination,
            resource,
            amount,
            &mut citizen_invs,
            &mut storage_invs,
            &storage_accesses,
            &capacities,
        )
    };
    state.apply(world);
    if let Some(request) = world
        .get::<crate::gameplay::economy::UpdateWorkerCarryStateRequest>(worker)
        .copied()
    {
        crate::gameplay::economy::apply_worker_carry_state_request(world, request);
        world
            .entity_mut(worker)
            .remove::<crate::gameplay::economy::UpdateWorkerCarryStateRequest>();
    }
    result
}

#[test]
fn public_storage_deposit_rejects_non_public_destinations() {
    let mut app = citizen_job_execution_test_app(NavigationGrid::new(UVec2::new(4, 4), 1));
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(901), "Test"))
        .id();
    let worker = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Cora", settlement),
            {
                let mut inventory = Inventory::default();
                add_inventory_resource(&mut inventory, test_id("sticks"), 4);
                inventory
            },
            StorageAccess::InTransit,
        ))
        .id();
    let destination = app
        .world_mut()
        .spawn((
            BelongsToSettlement(settlement),
            Inventory::default(),
            StorageAccess::Restricted,
            PublicStorageCapacity(16),
        ))
        .id();

    let result = run_execute_public_storage_deposit(
        app.world_mut(),
        worker,
        destination,
        test_id("sticks"),
        4,
    );

    assert_eq!(result, Err(ActivityFailureReason::InvalidDestination));
    assert_eq!(
        app.world()
            .entity(worker)
            .get::<Inventory>()
            .unwrap()
            .amount(test_id("sticks")),
        4
    );
    assert_eq!(
        app.world().entity(worker).get::<StorageAccess>(),
        Some(&StorageAccess::InTransit)
    );
    assert_eq!(
        app.world()
            .entity(destination)
            .get::<Inventory>()
            .unwrap()
            .total_amount(),
        0
    );
}

#[test]
fn implicit_exit_before_movement_removes_inside_building_and_places_agent() {
    let navigation = NavigationGrid::new(UVec2::new(10, 6), 1);
    let mut app = citizen_job_execution_test_app(navigation);
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(300), "Test"))
        .id();
    let citizen = spawn_citizen_at(&mut app, settlement, "Resident", GridPosition::new(0, 1));
    let hut = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, building_kind("hut")),
            GridPosition::new(5, 1),
            Enterable,
        ))
        .id();
    let target = app
        .world_mut()
        .spawn((
            Name::new("Target"),
            BelongsToSettlement(settlement),
            GridPosition::new(8, 1),
            Inventory::default(),
            StorageAccess::Public,
        ))
        .id();

    run_update_step(&mut app);

    // First put the citizen inside the building
    {
        let world = app.world_mut();
        run_execute_enter_building(world, citizen, hut).unwrap();
    }

    // Verify citizen is inside
    assert!(
        app.world().entity(citizen).contains::<InsideBuilding>(),
        "citizen should be inside the building before movement"
    );

    // Create an activity plan with a MoveToEntity step
    let plan = CurrentActivityPlan::new(
        ActivityPlanOwner::Need(need_ids::HUNGER),
        vec![ActivityPrimitive::Movement(
            MovementPrimitive::MoveToEntity(target),
        )],
    );
    app.world_mut().entity_mut(citizen).insert(plan);

    // Store citizen's position before movement processing
    let position_before = app
        .world()
        .entity(citizen)
        .get::<PhysicalPosition>()
        .copied();

    // Run the movement start system which should trigger implicit exit
    {
        let mut system_state = SystemState::<(
            Option<Res<crate::gameplay::construction::prelude::ConstructionCatalog>>,
            Commands,
            Query<&NavigationGrid, With<WorldMap>>,
            MessageWriter<PlanAbandonment>,
            Query<
                (
                    Entity,
                    &CurrentActivityPlan,
                    Option<&ClaimedSleepSlot>,
                    Has<MoveToTarget>,
                    Option<&InsideBuilding>,
                ),
                With<LivingAgent>,
            >,
            Query<SpatialEntityQuery>,
        )>::new(app.world_mut());
        let (construction_catalog, commands, navigation, abandonment, agents, spatial_entities) =
            system_state.get_mut(app.world_mut());
        start_activity_movements(
            None,
            construction_catalog,
            navigation,
            commands,
            abandonment,
            agents,
            spatial_entities,
        );
        system_state.apply(app.world_mut());
    }

    // Verify the citizen is no longer inside the building
    assert!(
        !app.world().entity(citizen).contains::<InsideBuilding>(),
        "citizen should no longer have InsideBuilding after implicit exit"
    );

    // Verify the citizen has been placed at a valid position near the building
    let grid_pos = app
        .world()
        .entity(citizen)
        .get::<GridPosition>()
        .copied()
        .expect("citizen should have GridPosition after implicit exit");

    // The hut is at (5, 1) with size 2x2, so interaction cells should be nearby
    let hut_rect = GridRect::new(5, 1, 2, 2);
    let is_near_building = grid_pos.0.x >= hut_rect.min.x - 1
        && grid_pos.0.x <= hut_rect.max_exclusive().x
        && grid_pos.0.y >= hut_rect.min.y - 1
        && grid_pos.0.y <= hut_rect.max_exclusive().y;
    assert!(
        is_near_building,
        "citizen should be placed near the building after implicit exit, got {:?}",
        grid_pos
    );

    // Verify position changed (citizen was moved out of building)
    let position_after = app
        .world()
        .entity(citizen)
        .get::<PhysicalPosition>()
        .copied();
    assert_ne!(
        position_before, position_after,
        "citizen's position should change after implicit exit"
    );

    // Verify MoveToTarget was inserted
    assert!(
        app.world().entity(citizen).contains::<MoveToTarget>(),
        "citizen should have MoveToTarget after start_activity_movements"
    );
}

// ============================================================================
// Plan Advance Parity Tests
// ============================================================================
