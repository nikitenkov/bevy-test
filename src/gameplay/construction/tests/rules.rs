use super::super::placement::PlacementFailureReason;
use super::super::rules::{
    ConstructionDepositMutation, ConstructionDepositOutcome, ConstructionDepositSiteState,
    ConstructionWorkMutation, ConstructionWorkOutcome, ConstructionWorkSiteState,
    apply_construction_work, deliver_construction_material, execute_construction_deposit_operation,
    execute_construction_work_operation,
};
use super::*;

#[test]
fn placement_validation_rejects_out_of_bounds_and_static_overlap() {
    let terrain_registry = TerrainRegistry::shared();
    let grid = NavigationGridBuilder::new(UVec2::new(6, 6), 1)
        .terrain_rect(GridRect::new(3, 3, 1, 1), terrain_registry.water())
        .building_cells(&[GridPosition::new(1, 1)])
        .construction_cells(&[GridPosition::new(4, 1)])
        .build();

    let construction_catalog = test_construction_catalog();
    let hut_id = BuildingContentId::from("hut");
    let campfire_id = BuildingContentId::from("campfire");
    let out_of_bounds =
        building_footprint(&construction_catalog, &hut_id, GridPosition::new(5, 5), 1);
    let blocked_by_terrain = building_footprint(
        &construction_catalog,
        &campfire_id,
        GridPosition::new(3, 3),
        1,
    );
    let blocked_by_building = building_footprint(
        &construction_catalog,
        &campfire_id,
        GridPosition::new(1, 1),
        1,
    );
    let blocked_by_site = building_footprint(
        &construction_catalog,
        &campfire_id,
        GridPosition::new(4, 1),
        1,
    );
    let mut grid_with_node = grid.clone();
    grid_with_node.apply_dynamic_cells(&[GridPosition::new(2, 4)], DynamicBlocker::ResourceNode);
    let blocked_by_node = building_footprint(
        &construction_catalog,
        &campfire_id,
        GridPosition::new(2, 4),
        1,
    );

    assert_eq!(
        validate_building_placement(&grid, out_of_bounds),
        Err(PlacementFailureReason::OutOfBounds)
    );
    assert_eq!(
        validate_building_placement(&grid, blocked_by_terrain),
        Err(PlacementFailureReason::BlockedByTerrain(
            terrain_registry.water()
        ))
    );
    assert_eq!(
        validate_building_placement(&grid, blocked_by_building),
        Err(PlacementFailureReason::BlockedByBuilding)
    );
    assert_eq!(
        validate_building_placement(&grid, blocked_by_site),
        Err(PlacementFailureReason::BlockedByConstructionSite)
    );
    assert_eq!(
        validate_building_placement(&grid_with_node, blocked_by_node),
        Err(PlacementFailureReason::BlockedByResourceNode)
    );
}

#[test]
fn placement_validation_rejects_sites_without_a_walkable_interaction_fringe() {
    let terrain_registry = TerrainRegistry::shared();
    let grid = NavigationGridBuilder::new(UVec2::new(3, 3), 1)
        .terrain_rect(GridRect::new(0, 0, 3, 1), terrain_registry.boundary())
        .terrain_rect(GridRect::new(0, 2, 3, 1), terrain_registry.boundary())
        .terrain_rect(GridRect::new(0, 1, 1, 1), terrain_registry.boundary())
        .terrain_rect(GridRect::new(2, 1, 1, 1), terrain_registry.boundary())
        .build();

    let construction_catalog = test_construction_catalog();
    let sealed_campfire = building_footprint(
        &construction_catalog,
        &BuildingContentId::from("campfire"),
        GridPosition::new(1, 1),
        1,
    );

    assert_eq!(
        validate_building_placement(&grid, sealed_campfire),
        Err(PlacementFailureReason::NoReachableInteractionFringe)
    );
}

#[test]
fn placement_failure_reasons_have_human_readable_display_messages() {
    let terrain_registry = TerrainRegistry::shared();
    assert_eq!(
        PlacementFailureReason::BlockedByBuilding.to_string(),
        "placement blocked by existing building"
    );
    assert_eq!(
        PlacementFailureReason::BlockedByConstructionSite.to_string(),
        "placement blocked by construction site"
    );
    assert_eq!(
        PlacementFailureReason::BlockedByResourceNode.to_string(),
        "placement blocked by resource node"
    );
    assert_eq!(
        PlacementFailureReason::OutOfBounds.to_string(),
        "placement is out of bounds"
    );
    assert_eq!(
        PlacementFailureReason::BlockedByTerrain(terrain_registry.water()).to_string(),
        "placement blocked by terrain: water"
    );
    assert_eq!(
        PlacementFailureReason::NoReachableInteractionFringe.to_string(),
        "no reachable interaction fringe around placement"
    );
}

#[test]
fn placement_validation_accepts_a_clear_starter_expansion_space() {
    let mut app = bootstrapped_construction_app();

    let world = app.world_mut();
    let navigation = world
        .query_filtered::<&NavigationGrid, With<crate::gameplay::world::WorldMap>>()
        .single(world)
        .unwrap()
        .clone();
    let construction_catalog = world.resource::<ConstructionCatalog>();

    let placement = validate_building_placement(
        &navigation,
        building_footprint(
            construction_catalog,
            &BuildingContentId::from("storage_hut"),
            GridPosition::new(14, 10),
            navigation.cell_size(),
        ),
    )
    .unwrap();

    assert_eq!(placement.footprint.cells().len(), 4);
    assert!(!placement.interaction_cells.is_empty());
}

#[test]
fn construction_material_delivery_only_accepts_required_resources() {
    let campfire_id = BuildingContentId::from("campfire");
    let requirements = building_requirements(&campfire_id);
    let mut delivered = Inventory::default();

    assert_eq!(
        deliver_construction_material(
            &requirements,
            &mut delivered,
            sticks(),
            vec![InventoryStack::new_stable(20)],
        )
        .0,
        12
    );
    assert_eq!(
        deliver_construction_material(
            &requirements,
            &mut delivered,
            stone(),
            vec![InventoryStack::new_stable(4)],
        )
        .0,
        4
    );
    assert_eq!(
        deliver_construction_material(
            &requirements,
            &mut delivered,
            wood_logs(),
            vec![InventoryStack::new_stable(5)],
        )
        .0,
        0
    );

    assert_eq!(delivered.amount(sticks()), 12);
    assert_eq!(delivered.amount(stone()), 4);
    assert_eq!(delivered.amount(wood_logs()), 0);
    assert_eq!(requirements.outstanding_amount(&delivered, sticks()), 0);
    assert_eq!(requirements.outstanding_amount(&delivered, stone()), 4);
}

#[test]
fn construction_deposit_operation_reports_explicit_rejection_causes() {
    let returned_stacks = vec![InventoryStack::new_stable(4)];

    assert_eq!(
        execute_construction_deposit_operation(sticks(), Vec::new(), true, None),
        ConstructionDepositOutcome::NothingRemovedFromWorker
    );
    assert_eq!(
        execute_construction_deposit_operation(sticks(), returned_stacks.clone(), false, None),
        ConstructionDepositOutcome::InvalidDestinationRole {
            returned_stacks: returned_stacks.clone(),
        }
    );
    assert_eq!(
        execute_construction_deposit_operation(sticks(), returned_stacks.clone(), true, None),
        ConstructionDepositOutcome::MissingSiteState {
            returned_stacks: returned_stacks.clone(),
        }
    );
}

#[test]
fn construction_deposit_operation_reports_zero_acceptance_and_delivery_details() {
    let requirements = building_requirements(&BuildingContentId::from("campfire"));
    let mut rejected_inventory = Inventory::default();

    assert_eq!(
        execute_construction_deposit_operation(
            wood_logs(),
            vec![InventoryStack::new_stable(5)],
            true,
            Some(ConstructionDepositSiteState {
                requirements: &requirements,
                inventory: &mut rejected_inventory,
            }),
        ),
        ConstructionDepositOutcome::ZeroAcceptedMaterial {
            returned_stacks: vec![InventoryStack::new_stable(5)],
        }
    );
    assert_eq!(rejected_inventory.total_amount(), 0);

    let mut accepted_inventory = Inventory::default();
    assert_eq!(
        execute_construction_deposit_operation(
            sticks(),
            vec![InventoryStack::new_stable(20)],
            true,
            Some(ConstructionDepositSiteState {
                requirements: &requirements,
                inventory: &mut accepted_inventory,
            }),
        ),
        ConstructionDepositOutcome::Delivered(ConstructionDepositMutation {
            accepted: 12,
            leftover_stacks: vec![InventoryStack::new_stable(8)],
        })
    );
    assert_eq!(accepted_inventory.amount(sticks()), 12);
}

#[test]
fn construction_work_requires_a_fully_supplied_site_and_reclaims_delivered_goods() {
    let campfire_id = BuildingContentId::from("campfire");
    let requirements = building_requirements(&campfire_id);
    let mut delivered = Inventory::default();
    let mut remaining_work = RemainingConstructionWork(35);

    assert_eq!(
        apply_construction_work(&requirements, &delivered, &mut remaining_work, 10),
        0
    );
    assert_eq!(remaining_work, RemainingConstructionWork(35));

    let _ = deliver_construction_material(
        &requirements,
        &mut delivered,
        sticks(),
        vec![InventoryStack::new_stable(12)],
    );
    let _ = deliver_construction_material(
        &requirements,
        &mut delivered,
        stone(),
        vec![InventoryStack::new_stable(8)],
    );

    assert_eq!(
        apply_construction_work(&requirements, &delivered, &mut remaining_work, 10),
        10
    );
    assert_eq!(remaining_work, RemainingConstructionWork(25));

    let reclaimed = reclaim_delivered_materials(&mut delivered);
    assert!(delivered.is_empty());
    assert_eq!(reclaimed.amount(sticks()), 12);
    assert_eq!(reclaimed.amount(stone()), 8);
}

#[test]
fn construction_work_operation_reports_explicit_rejection_causes() {
    let requirements = building_requirements(&BuildingContentId::from("campfire"));
    let delivered = Inventory::default();
    let mut remaining_work = RemainingConstructionWork(35);

    assert_eq!(
        execute_construction_work_operation(5, false, None),
        ConstructionWorkOutcome::InvalidDestinationRole
    );
    assert_eq!(
        execute_construction_work_operation(5, true, None),
        ConstructionWorkOutcome::MissingSiteState
    );
    assert_eq!(
        execute_construction_work_operation(
            5,
            true,
            Some(ConstructionWorkSiteState {
                requirements: &requirements,
                inventory: &delivered,
                remaining_work: &mut remaining_work,
            }),
        ),
        ConstructionWorkOutcome::ZeroAcceptedWork
    );
    assert_eq!(remaining_work, RemainingConstructionWork(35));
}

#[test]
fn construction_work_operation_reports_applied_work_details() {
    let requirements = building_requirements(&BuildingContentId::from("campfire"));
    let delivered = building_inventory_supplied(&BuildingContentId::from("campfire"));
    let mut remaining_work = RemainingConstructionWork(35);

    assert_eq!(
        execute_construction_work_operation(
            10,
            true,
            Some(ConstructionWorkSiteState {
                requirements: &requirements,
                inventory: &delivered,
                remaining_work: &mut remaining_work,
            }),
        ),
        ConstructionWorkOutcome::Applied(ConstructionWorkMutation {
            applied: 10,
            remaining_work: RemainingConstructionWork(25),
        })
    );
    assert_eq!(remaining_work, RemainingConstructionWork(25));
}

#[test]
fn construction_site_states_follow_material_and_work_progress() {
    let campfire_id = BuildingContentId::from("campfire");
    let requirements = building_requirements(&campfire_id);
    let mut inventory = Inventory::default();
    let active_limit = ActiveBuilderLimit(1);
    let mut remaining_work = RemainingConstructionWork(35);

    assert_eq!(
        ConstructionSiteLifecycle::new(
            35,
            &requirements,
            &inventory,
            remaining_work,
            active_limit,
            ActiveBuilders(0),
        )
        .state(),
        ConstructionState::Planned
    );

    let _ = deliver_construction_material(
        &requirements,
        &mut inventory,
        sticks(),
        vec![InventoryStack::new_stable(12)],
    );
    let _ = deliver_construction_material(
        &requirements,
        &mut inventory,
        stone(),
        vec![InventoryStack::new_stable(8)],
    );

    assert_eq!(
        ConstructionSiteLifecycle::new(
            35,
            &requirements,
            &inventory,
            remaining_work,
            active_limit,
            ActiveBuilders(0),
        )
        .state(),
        ConstructionState::Supplied
    );
    assert_eq!(
        ConstructionSiteLifecycle::new(
            35,
            &requirements,
            &inventory,
            remaining_work,
            active_limit,
            ActiveBuilders(1),
        )
        .state(),
        ConstructionState::UnderConstruction
    );

    apply_construction_work(&requirements, &inventory, &mut remaining_work, 35);

    assert_eq!(
        ConstructionSiteLifecycle::new(
            35,
            &requirements,
            &inventory,
            remaining_work,
            active_limit,
            ActiveBuilders(1),
        )
        .state(),
        ConstructionState::Completed
    );
}

#[test]
fn repeated_material_deliveries_stop_at_outstanding_demand() {
    let requirements = building_requirements(&BuildingContentId::from("campfire"));
    let mut delivered = Inventory::default();

    assert_eq!(
        deliver_construction_material(
            &requirements,
            &mut delivered,
            sticks(),
            vec![InventoryStack::new_stable(7)],
        )
        .0,
        7
    );
    assert_eq!(
        deliver_construction_material(
            &requirements,
            &mut delivered,
            sticks(),
            vec![InventoryStack::new_stable(9)],
        )
        .0,
        5
    );
    assert_eq!(
        deliver_construction_material(
            &requirements,
            &mut delivered,
            sticks(),
            vec![InventoryStack::new_stable(1)],
        )
        .0,
        0
    );
    assert_eq!(
        deliver_construction_material(
            &requirements,
            &mut delivered,
            stone(),
            vec![InventoryStack::new_stable(20)],
        )
        .0,
        8
    );
    assert_eq!(
        deliver_construction_material(
            &requirements,
            &mut delivered,
            wood_logs(),
            vec![InventoryStack::new_stable(6)],
        )
        .0,
        0
    );

    assert_eq!(delivered.amount(sticks()), 12);
    assert_eq!(delivered.amount(stone()), 8);
    assert_eq!(delivered.amount(wood_logs()), 0);
}

#[test]
fn construction_state_clamps_active_builders_to_the_site_limit() {
    let requirements = building_requirements(&BuildingContentId::from("campfire"));
    let delivered = building_inventory_supplied(&BuildingContentId::from("campfire"));

    assert_eq!(
        ConstructionSiteLifecycle::new(
            35,
            &requirements,
            &delivered,
            RemainingConstructionWork(35),
            ActiveBuilderLimit(0),
            ActiveBuilders(3),
        )
        .state(),
        ConstructionState::Supplied
    );
    assert_eq!(
        ConstructionSiteLifecycle::new(
            35,
            &requirements,
            &delivered,
            RemainingConstructionWork(35),
            ActiveBuilderLimit(1),
            ActiveBuilders(3),
        )
        .state(),
        ConstructionState::UnderConstruction
    );
}
