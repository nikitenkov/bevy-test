use super::super::placement::{
    BuildingPlacementPolicyError, BuildingPlacementValidationError,
    ConstructionSitePlacementCommitter, PlacementFailureReason, RuntimeBuildingPlacement,
    RuntimeBuildingPlacementError, RuntimeBuildingPlacementPlanCollector,
    ScriptedBuildingPlacement, build_runtime_building_placement_plan,
    prepare_regular_runtime_building_placement, prepare_scripted_runtime_building_placement,
};
use super::super::test_fixtures::drain_messages;
use super::*;
use crate::prelude::*;

#[test]
fn runtime_building_placement_plan_is_pure_and_captures_validation_and_displacement() {
    let mut app = scheduled_construction_app();

    run_update_steps(&mut app, 1);

    let settlement = app
        .world_mut()
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(app.world_mut())
        .unwrap();
    let anchor = GridPosition::new(14, 10);
    let navigation = app
        .world_mut()
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(app.world_mut())
        .unwrap()
        .clone();
    let construction_catalog = app.world().resource::<ConstructionCatalog>().clone();
    let storage_hut_id = BuildingContentId::from("storage_hut");
    let occupied_cell = GridPosition::new(14, 10);
    let citizen = app
        .world_mut()
        .spawn((CitizenBundle::new("Planner", settlement), occupied_cell))
        .id();
    let build_queue_len_before = app
        .world()
        .get::<SettlementBuildQueue>(settlement)
        .unwrap()
        .iter()
        .count();

    let placement = prepare_scripted_runtime_building_placement(
        &construction_catalog,
        &navigation,
        ScriptedBuildingPlacement {
            settlement,
            building: storage_hut_id.clone(),
            anchor,
        },
    )
    .unwrap();
    let plan =
        build_runtime_building_placement_plan(&navigation, placement, &[(citizen, occupied_cell)]);

    assert_eq!(plan.placement.request.anchor, anchor);
    assert_eq!(plan.placement.validated.footprint.cells().len(), 4);
    assert_eq!(plan.displaced_agents.len(), 1);
    assert_eq!(plan.displaced_agents[0].entity, citizen);
    assert!(
        plan.placement
            .validated
            .interaction_cells
            .contains(&plan.displaced_agents[0].target_cell)
    );
    assert_eq!(
        app.world()
            .get::<SettlementBuildQueue>(settlement)
            .unwrap()
            .iter()
            .count(),
        build_queue_len_before
    );
    let navigation_after = app
        .world_mut()
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(app.world_mut())
        .unwrap();
    assert_eq!(navigation_after.get(anchor), Some(TerrainCell::Walkable));
}

#[test]
fn runtime_building_placement_plan_collector_collects_only_footprint_occupants_for_displacement() {
    let mut app = scheduled_construction_app();

    run_update_steps(&mut app, 1);

    let settlement = app
        .world_mut()
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(app.world_mut())
        .unwrap();
    let anchor = GridPosition::new(14, 10);
    let navigation = app
        .world_mut()
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(app.world_mut())
        .unwrap()
        .clone();
    let footprint_a = GridPosition::new(14, 10);
    let footprint_b = GridPosition::new(15, 10);
    let outside = GridPosition::new(19, 10);
    let occupant_a = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Occupant A", settlement),
            PhysicalPosition(navigation.cell_center(footprint_a)),
            PreviousPhysicalPosition(navigation.cell_center(footprint_a)),
        ))
        .id();
    let occupant_b = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Occupant B", settlement),
            PhysicalPosition(navigation.cell_center(footprint_b)),
            PreviousPhysicalPosition(navigation.cell_center(footprint_b)),
        ))
        .id();
    let outside_agent = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Outside", settlement),
            PhysicalPosition(navigation.cell_center(outside)),
            PreviousPhysicalPosition(navigation.cell_center(outside)),
        ))
        .id();

    let mut system_state = SystemState::<(
        Query<&NavigationGrid, With<WorldMap>>,
        RuntimeBuildingPlacementPlanCollector,
    )>::new(app.world_mut());
    let plan = {
        let (navigation, collector) = system_state.get(app.world_mut());
        collector
            .plan_scripted_placement(
                navigation.single().unwrap(),
                ScriptedBuildingPlacement {
                    settlement,
                    building: BuildingContentId::from("storage_hut"),
                    anchor,
                },
            )
            .unwrap()
    };

    assert_eq!(plan.displaced_agents.len(), 2);
    assert_eq!(plan.displaced_agents[0].entity, occupant_a);
    assert_eq!(plan.displaced_agents[1].entity, occupant_b);
    assert!(
        plan.displaced_agents
            .iter()
            .all(|displacement| displacement.entity != outside_agent)
    );
    assert!(plan.displaced_agents.iter().all(|displacement| {
        plan.placement
            .validated
            .interaction_cells
            .contains(&displacement.target_cell)
    }));
}

#[test]
fn regular_runtime_building_placement_plan_rejects_locked_and_unknown_buildings() {
    let construction_catalog = test_construction_catalog();
    let campfire_id = building_kind("campfire");
    let mut unlocked = SettlementUnlockState::default();
    unlocked.unlock(
        construction_catalog
            .definition(&campfire_id)
            .and_then(|definition| definition.unlock.clone())
            .unwrap(),
    );
    let navigation = NavigationGridBuilder::new(UVec2::new(12, 12), 1).build();
    let unlocked_request = RuntimeBuildingPlacement {
        settlement: Entity::from_bits(1),
        building: campfire_id.clone(),
        anchor: GridPosition::new(5, 4),
    };

    assert!(
        prepare_regular_runtime_building_placement(
            &construction_catalog,
            &unlocked,
            &navigation,
            unlocked_request.clone(),
        )
        .is_ok()
    );
    assert_eq!(
        prepare_regular_runtime_building_placement(
            &construction_catalog,
            &SettlementUnlockState::default(),
            &navigation,
            unlocked_request,
        ),
        Err(BuildingPlacementValidationError::Policy(
            BuildingPlacementPolicyError::LockedForSettlement,
        ))
    );
    assert_eq!(
        prepare_regular_runtime_building_placement(
            &construction_catalog,
            &unlocked,
            &navigation,
            RuntimeBuildingPlacement {
                settlement: Entity::from_bits(1),
                building: BuildingContentId::from("bogus_building"),
                anchor: GridPosition::new(5, 4),
            },
        ),
        Err(BuildingPlacementValidationError::Content(
            ConstructionContentError::UnknownBuilding {
                content_id: BuildingContentId::from("bogus_building"),
            }
        ))
    );
}

#[test]
fn scripted_building_placement_bypasses_regular_unlock_policy() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_message::<ConstructionSitePlaced>();
    app.world_mut().insert_resource(test_construction_catalog());
    app.world_mut().spawn((
        WorldMap,
        NavigationGridBuilder::new(UVec2::new(12, 12), 1).build(),
    ));
    let settlement = app
        .world_mut()
        .spawn((
            SettlementBuildQueue::default(),
            SettlementUnlockState::default(),
        ))
        .id();
    let request = ScriptedBuildingPlacement {
        settlement,
        building: BuildingContentId::from("storage_hut"),
        anchor: GridPosition::new(5, 4),
    };
    let mut system_state = SystemState::<RuntimeBuildingPlacementContext>::new(app.world_mut());
    let regular = {
        let mut placement = system_state.get_mut(app.world_mut());
        place_regular_building_order(
            &mut placement,
            RuntimeBuildingPlacement {
                settlement,
                building: request.building.clone(),
                anchor: request.anchor,
            },
        )
    };
    system_state.apply(app.world_mut());
    assert_eq!(
        regular,
        Err(RuntimeBuildingPlacementError::InvalidPlacement(
            BuildingPlacementValidationError::Policy(
                BuildingPlacementPolicyError::LockedForSettlement,
            ),
        ))
    );

    let mut system_state = SystemState::<RuntimeBuildingPlacementContext>::new(app.world_mut());
    let scripted = {
        let mut placement = system_state.get_mut(app.world_mut());
        place_scripted_building_order(&mut placement, request)
    };
    system_state.apply(app.world_mut());

    assert!(
        scripted.is_ok(),
        "scripted placement should bypass unlock checks"
    );
    let mut system_state = SystemState::<RuntimeBuildingPlacementContext>::new(app.world_mut());
    let scripted_unknown = {
        let mut placement = system_state.get_mut(app.world_mut());
        place_scripted_building_order(
            &mut placement,
            ScriptedBuildingPlacement {
                settlement,
                building: BuildingContentId::from("bogus_building"),
                anchor: GridPosition::new(6, 4),
            },
        )
    };
    system_state.apply(app.world_mut());

    assert_eq!(
        scripted_unknown,
        Err(RuntimeBuildingPlacementError::InvalidPlacement(
            BuildingPlacementValidationError::Content(ConstructionContentError::UnknownBuilding {
                content_id: BuildingContentId::from("bogus_building"),
            }),
        ))
    );
}

#[test]
fn construction_site_placement_committer_spawns_site_emits_queue_message_and_blocks_navigation() {
    let mut app = scheduled_construction_app();

    run_update_steps(&mut app, 1);

    let settlement = app
        .world_mut()
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(app.world_mut())
        .unwrap();
    let anchor = GridPosition::new(14, 10);
    let navigation = app
        .world_mut()
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(app.world_mut())
        .unwrap()
        .clone();
    let construction_catalog = app.world().resource::<ConstructionCatalog>().clone();
    let storage_hut_id = BuildingContentId::from("storage_hut");
    let placement = prepare_scripted_runtime_building_placement(
        &construction_catalog,
        &navigation,
        ScriptedBuildingPlacement {
            settlement,
            building: storage_hut_id.clone(),
            anchor,
        },
    )
    .unwrap();
    let plan = build_runtime_building_placement_plan(&navigation, placement, &[]);

    let mut system_state = SystemState::<(
        Query<&mut NavigationGrid, With<WorldMap>>,
        ConstructionSitePlacementCommitter,
    )>::new(app.world_mut());
    let site = {
        let (mut navigation, mut committer) = system_state.get_mut(app.world_mut());
        let mut navigation = navigation.single_mut().unwrap();
        committer.place_construction_site(&mut navigation, &plan)
    };
    system_state.apply(app.world_mut());

    {
        let world = app.world_mut();
        assert_eq!(world.get::<GridPosition>(site), Some(&anchor));
        assert_eq!(
            world.get::<ConstructionTarget>(site),
            Some(&ConstructionTarget(storage_hut_id.clone()))
        );
        assert_eq!(
            world.get::<ConstructionState>(site),
            Some(&ConstructionState::Planned)
        );
    }
    let placed_messages = drain_messages::<ConstructionSitePlaced>(&mut app);
    assert_eq!(placed_messages.len(), 1);
    let message = &placed_messages[0];
    assert_eq!(message.entity, site);
    assert_eq!(message.settlement, settlement);
    assert_eq!(message.building, storage_hut_id);

    {
        let world = app.world_mut();
        let navigation = world
            .query_filtered::<&NavigationGrid, With<WorldMap>>()
            .single(world)
            .unwrap();
        assert_eq!(
            navigation.get(anchor),
            Some(TerrainCell::Blocked(NavigationBlocker::ConstructionSite))
        );
    }
}

#[test]
fn runtime_placed_site_lifecycle_keeps_navigation_and_sync_state_consistent() {
    let mut app = scheduled_construction_app();

    run_update_steps(&mut app, 1);

    let settlement = app
        .world_mut()
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(app.world_mut())
        .unwrap();
    let anchor = GridPosition::new(14, 10);
    let storage_hut = BuildingContentId::from("storage_hut");
    let site = run_place_scripted_building_order(
        app.world_mut(),
        ScriptedBuildingPlacement {
            settlement,
            building: storage_hut.clone(),
            anchor,
        },
    )
    .unwrap();

    assert_eq!(
        app.world()
            .get::<PendingDynamicNavigationBlocker>(site)
            .copied(),
        Some(PendingDynamicNavigationBlocker::new(
            DynamicBlocker::ConstructionSite,
        ))
    );

    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    assert!(
        app.world()
            .get::<PendingDynamicNavigationBlocker>(site)
            .is_none(),
        "fixed navigation sync should consume the pending blocker marker"
    );

    let navigation = app
        .world_mut()
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(app.world_mut())
        .unwrap();
    assert_eq!(
        navigation.get(anchor),
        Some(TerrainCell::Blocked(NavigationBlocker::ConstructionSite))
    );
    assert_eq!(
        navigation.get(GridPosition::new(15, 11)),
        Some(TerrainCell::Blocked(NavigationBlocker::ConstructionSite))
    );

    app.world_mut()
        .entity_mut(site)
        .remove::<(ConstructionSite, ConstructionTarget)>()
        .insert(Building::new(storage_hut.clone()));
    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    assert!(
        app.world()
            .get::<PendingDynamicNavigationBlocker>(site)
            .is_none(),
        "completed buildings should not keep pending blocker state"
    );

    let navigation = app
        .world_mut()
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(app.world_mut())
        .unwrap();
    assert_eq!(
        navigation.get(anchor),
        Some(TerrainCell::Blocked(NavigationBlocker::Building))
    );
    assert_eq!(
        navigation.get(GridPosition::new(15, 11)),
        Some(TerrainCell::Blocked(NavigationBlocker::Building))
    );

    app.world_mut().despawn(site);
    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    let navigation = app
        .world_mut()
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(app.world_mut())
        .unwrap();
    assert_eq!(navigation.get(anchor), Some(TerrainCell::Walkable));
    assert_eq!(
        navigation.get(GridPosition::new(15, 11)),
        Some(TerrainCell::Walkable)
    );
}

#[test]
fn runtime_building_placement_displaces_agents_on_the_new_footprint() {
    let mut app = scheduled_construction_app();

    run_update_steps(&mut app, 1);

    let settlement = app
        .world_mut()
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(app.world_mut())
        .unwrap();
    let anchor = GridPosition::new(14, 10);
    let displaced_from = GridPosition::new(14, 10);
    let navigation = app
        .world_mut()
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(app.world_mut())
        .unwrap()
        .clone();
    let original_world_pos = navigation.cell_center(displaced_from);
    let route = NavigationRoute::from_path(
        &navigation
            .find_path(displaced_from, GridPosition::new(16, 10))
            .unwrap(),
        navigation.cell_size(),
    );

    let worker = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Builder", settlement),
            PhysicalPosition(original_world_pos),
            PreviousPhysicalPosition(original_world_pos),
            route,
            MoveToTarget::new(GridRect::new(16, 10, 1, 1)),
        ))
        .id();
    let storage_hut = BuildingContentId::from("storage_hut");

    let site = run_place_scripted_building_order(
        app.world_mut(),
        ScriptedBuildingPlacement {
            settlement,
            building: storage_hut,
            anchor,
        },
    )
    .unwrap();

    assert!(app.world().get::<ConstructionTarget>(site).is_some());
    let worker_ref = app.world().entity(worker);
    assert_ne!(
        worker_ref.get::<PhysicalPosition>(),
        Some(&PhysicalPosition(original_world_pos))
    );
    assert_eq!(
        worker_ref
            .get::<PreviousPhysicalPosition>()
            .map(|position| position.0),
        worker_ref
            .get::<PhysicalPosition>()
            .map(|position| position.0)
    );
    assert!(worker_ref.get::<NavigationRoute>().is_none());
    assert!(worker_ref.get::<MoveToTarget>().is_none());
}

#[test]
fn runtime_building_placement_enqueues_multiple_sites_in_order() {
    let mut app = scheduled_construction_app();

    run_update_steps(&mut app, 1);

    let settlement = app
        .world_mut()
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(app.world_mut())
        .unwrap();
    let existing_entries: Vec<_> = app
        .world()
        .get::<SettlementBuildQueue>(settlement)
        .unwrap()
        .iter()
        .collect();

    let site_a = run_place_scripted_building_order(
        app.world_mut(),
        ScriptedBuildingPlacement {
            settlement,
            building: building_kind("campfire"),
            anchor: GridPosition::new(14, 10),
        },
    )
    .unwrap();
    let site_b = run_place_scripted_building_order(
        app.world_mut(),
        ScriptedBuildingPlacement {
            settlement,
            building: building_kind("hut"),
            anchor: GridPosition::new(17, 10),
        },
    )
    .unwrap();

    let queue = app.world().get::<SettlementBuildQueue>(settlement).unwrap();
    let entries: Vec<_> = queue.iter().collect();
    assert_eq!(entries.len(), existing_entries.len() + 2);
    assert_eq!(
        &entries[..existing_entries.len()],
        existing_entries.as_slice()
    );
    assert_eq!(
        entries[existing_entries.len()].building,
        building_kind("campfire")
    );
    assert_eq!(entries[existing_entries.len()].site, site_a);
    assert_eq!(
        entries[existing_entries.len() + 1].building,
        building_kind("hut")
    );
    assert_eq!(entries[existing_entries.len() + 1].site, site_b);
}

#[test]
fn rejected_place_building_requests_leave_queue_and_navigation_unchanged() {
    let mut app = scheduled_construction_app();

    run_update_steps(&mut app, 1);

    let settlement = app
        .world_mut()
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(app.world_mut())
        .unwrap();
    let anchor = GridPosition::new(14, 10);
    let site = run_place_scripted_building_order(
        app.world_mut(),
        ScriptedBuildingPlacement {
            settlement,
            building: building_kind("storage_hut"),
            anchor,
        },
    )
    .unwrap();
    let queue_before: Vec<_> = app
        .world()
        .get::<SettlementBuildQueue>(settlement)
        .unwrap()
        .iter()
        .collect();
    let hut_id = building_kind("hut");
    let hut_unlock = app
        .world()
        .resource::<ConstructionCatalog>()
        .definition(&hut_id)
        .and_then(|definition| definition.unlock.clone())
        .unwrap();
    app.world_mut()
        .get_mut::<SettlementUnlockState>(settlement)
        .unwrap()
        .unlock(hut_unlock);

    app.world_mut().write_message(PlaceBuildingRequest {
        settlement,
        building: hut_id.clone(),
        anchor,
    });
    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    let outcomes = drain_messages::<BuildingPlacementOutcome>(&mut app);
    assert_eq!(outcomes.len(), 1);
    match &outcomes[0] {
        BuildingPlacementOutcome::Rejected { request, error } => {
            assert_eq!(
                request,
                &PlaceBuildingRequest {
                    settlement,
                    building: hut_id.clone(),
                    anchor,
                }
            );
            assert_eq!(
                error,
                &RuntimeBuildingPlacementError::InvalidPlacement(
                    BuildingPlacementValidationError::Geometry(
                        PlacementFailureReason::BlockedByConstructionSite,
                    ),
                )
            );
        }
        BuildingPlacementOutcome::Queued { .. } => {
            panic!("expected the overlapping placement request to be rejected");
        }
    }

    let queue_after: Vec<_> = app
        .world()
        .get::<SettlementBuildQueue>(settlement)
        .unwrap()
        .iter()
        .collect();
    assert_eq!(queue_after, queue_before);

    let construction_sites_at_anchor: Vec<_> = app
        .world_mut()
        .query_filtered::<(Entity, &GridPosition), With<ConstructionSite>>()
        .iter(app.world())
        .filter_map(|(entity, position)| (*position == anchor).then_some(entity))
        .collect();
    assert_eq!(construction_sites_at_anchor, vec![site]);

    let navigation = app
        .world_mut()
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(app.world_mut())
        .unwrap();
    assert_eq!(
        navigation.get(anchor),
        Some(TerrainCell::Blocked(NavigationBlocker::ConstructionSite))
    );
}

#[test]
fn sandbox_expansion_applies_navigation_blocking_via_unified_placement() {
    let mut app = scheduled_construction_app();
    app.insert_resource(SelectedStartVariant::authored_scenario(
        scenario_ids::SANDBOX,
    ));

    run_update_steps(&mut app, 1);

    let initial_sites: Vec<Entity> = app
        .world_mut()
        .query_filtered::<Entity, With<ConstructionSite>>()
        .iter(app.world())
        .collect();
    for site in &initial_sites {
        app.world_mut().despawn(*site);
    }

    let settlement = app
        .world_mut()
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(app.world_mut())
        .unwrap();
    app.world_mut()
        .get_mut::<SettlementBuildQueue>(settlement)
        .unwrap()
        .clear();

    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    let navigation = app
        .world_mut()
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(app.world_mut())
        .unwrap()
        .clone();

    assert_eq!(
        navigation.get(GridPosition::new(30, 14)),
        Some(TerrainCell::Blocked(NavigationBlocker::ConstructionSite)),
        "Expansion site should block navigation grid"
    );
}
