use super::super::lifecycle::{
    ConstructionMaterialProgress, ConstructionOutstandingMaterial, ConstructionSiteComponents,
    ConstructionSiteSnapshot,
};
use super::super::placement::validate_anchored_building_placement;
use super::super::runtime::capabilities::{
    enterable_capability_id, public_storage_capability_id, shelter_capability_id,
    workstation_capability_id,
};
use super::super::test_fixtures::drain_messages;
use super::*;
use crate::gameplay::ai::ExecuteActivity;
use crate::gameplay::settlement::QueuedBuildOrder;
use crate::gameplay::testing::inspectors::{
    TestingQueuedBuildSnapshot, collect_queued_build_snapshots,
};

fn lifecycle_test_app() -> App {
    let mut app = scheduled_construction_app();
    app.add_message::<PlanAbandonment>();
    app.insert_resource(SelectedStartVariant::authored_scenario(
        scenario_ids::SANDBOX,
    ));

    run_update_steps(&mut app, 2);

    let settlement = player_settlement(app.world_mut());
    for _ in 0..4 {
        let sites: Vec<_> = app
            .world_mut()
            .query_filtered::<Entity, With<ConstructionSite>>()
            .iter(app.world())
            .collect();
        for site in sites {
            app.world_mut().despawn(site);
        }
        app.world_mut()
            .get_mut::<SettlementBuildQueue>(settlement)
            .unwrap()
            .clear();

        run_update_steps(&mut app, 1);

        let remaining_sites = app
            .world_mut()
            .query_filtered::<Entity, With<ConstructionSite>>()
            .iter(app.world())
            .count();
        let remaining_queue = app
            .world()
            .get::<SettlementBuildQueue>(settlement)
            .unwrap()
            .iter()
            .count();
        if remaining_sites == 0 && remaining_queue == 0 {
            break;
        }
    }

    assert_eq!(
        app.world()
            .get::<SettlementBuildQueue>(settlement)
            .unwrap()
            .iter()
            .count(),
        0,
        "lifecycle tests should start from an empty build queue"
    );
    assert_eq!(
        app.world_mut()
            .query_filtered::<Entity, With<ConstructionSite>>()
            .iter(app.world())
            .count(),
        0,
        "lifecycle tests should start without preexisting construction sites"
    );

    let _ = drain_messages::<BuildingPlacementOutcome>(&mut app);
    let _ = drain_messages::<ConstructionStateChanged>(&mut app);
    let _ = drain_messages::<BuildingPromoted>(&mut app);
    let _ = drain_messages::<PlanAbandonment>(&mut app);

    app
}

fn player_settlement(world: &mut World) -> Entity {
    world
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(world)
        .unwrap()
}

fn construction_site_snapshot(world: &mut World, site: Entity) -> Option<ConstructionSiteSnapshot> {
    let mut system_state = SystemState::<ConstructionSiteSnapshotCollector>::new(world);
    system_state.get(world).snapshot(site)
}

fn find_valid_anchor(world: &mut World, building: BuildingContentId) -> GridPosition {
    let navigation = world
        .query_filtered::<&NavigationGrid, With<WorldMap>>()
        .single(world)
        .unwrap()
        .clone();
    let dimensions = navigation.dimensions();
    let construction_catalog = world.resource::<ConstructionCatalog>();

    for y in 0..dimensions.y {
        for x in 0..dimensions.x {
            let anchor = GridPosition::new(
                i32::try_from(x).unwrap_or_default(),
                i32::try_from(y).unwrap_or_default(),
            );
            if validate_anchored_building_placement(
                construction_catalog,
                &navigation,
                &building,
                anchor,
            )
            .is_ok()
            {
                return anchor;
            }
        }
    }

    panic!("no valid placement anchor found for {}", building.as_ref());
}

#[test]
fn lifecycle_try_from_components_returns_lookup_error_for_unknown_targets() {
    let catalog = test_construction_catalog();
    let requirements = ConstructionMaterialRequirements::new(Vec::<MaterialCost>::new());
    let inventory = Inventory::default();
    let missing = BuildingContentId::from("bogus_building");

    let error = ConstructionSiteLifecycle::try_from_components(
        &catalog,
        &missing,
        &requirements,
        &inventory,
        RemainingConstructionWork(0),
        None,
        None,
    )
    .unwrap_err();

    assert_eq!(
        error,
        ConstructionLookupError::MissingBuildingData {
            content_id: missing,
        }
    );
}

#[test]
fn snapshot_try_from_components_returns_lookup_error_for_unknown_targets() {
    let catalog = test_construction_catalog();
    let requirements = ConstructionMaterialRequirements::new(Vec::<MaterialCost>::new());
    let inventory = Inventory::default();
    let missing = BuildingContentId::from("bogus_building");
    let mut world = World::new();
    let site = world.spawn_empty().id();
    let settlement = world.spawn_empty().id();

    let error = ConstructionSiteSnapshot::try_from_components(
        &catalog,
        ConstructionSiteComponents {
            site,
            settlement,
            position: None,
            target: missing.clone(),
            requirements: &requirements,
            inventory: &inventory,
            remaining_work: RemainingConstructionWork(0),
            active_builder_limit: None,
            active_builders: None,
            name: None,
        },
    )
    .unwrap_err();

    assert_eq!(
        error,
        ConstructionLookupError::MissingBuildingData {
            content_id: missing,
        }
    );
}

fn queue_building_request(
    app: &mut App,
    settlement: Entity,
    building: BuildingContentId,
    anchor: GridPosition,
) -> Entity {
    let request = PlaceBuildingRequest {
        settlement,
        building,
        anchor,
    };
    app.world_mut().write_message(request.clone());

    run_fixed_steps(app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    let outcomes = drain_messages::<BuildingPlacementOutcome>(app);
    assert_eq!(outcomes.len(), 1);

    let site = match &outcomes[0] {
        BuildingPlacementOutcome::Queued {
            request: queued,
            site,
        } => {
            assert_eq!(queued, &request);
            *site
        }
        BuildingPlacementOutcome::Rejected { error, .. } => {
            panic!("expected queued placement, got {error:?}");
        }
    };

    run_update_steps(app, 1);
    site
}

fn spawn_worker(world: &mut World, settlement: Entity, name: &str) -> Entity {
    world
        .spawn((CitizenBundle::new(name, settlement), Inventory::default()))
        .id()
}

fn seed_worker_inventory(
    world: &mut World,
    worker: Entity,
    requirements: &ConstructionMaterialRequirements,
) {
    let mut inventory = world
        .get_mut::<Inventory>(worker)
        .expect("construction worker should expose inventory");
    for cost in requirements.iter() {
        inventory.add_stable(cost.resource, cost.amount);
    }
}

fn deliver_site_materials(
    app: &mut App,
    worker: Entity,
    site: Entity,
    requirements: &ConstructionMaterialRequirements,
) {
    seed_worker_inventory(app.world_mut(), worker, requirements);

    for cost in requirements.iter() {
        app.world_mut().trigger(ExecuteActivity {
            agent: worker,
            activity: DepositToConstruction {
                site,
                resource: cost.resource,
                amount: cost.amount,
            },
        });
    }

    assert!(
        drain_messages::<PlanAbandonment>(app).is_empty(),
        "supplying a valid site should not abandon the worker plan"
    );

    run_fixed_steps(app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);
}

fn apply_remaining_construction_work(app: &mut App, worker: Entity, site: Entity) {
    let remaining_work = app
        .world()
        .get::<RemainingConstructionWork>(site)
        .copied()
        .expect("construction site should expose remaining work")
        .0;
    app.world_mut().trigger(ExecuteActivity {
        agent: worker,
        activity: ApplyConstructionWork {
            site,
            amount: remaining_work,
        },
    });

    assert!(
        drain_messages::<PlanAbandonment>(app).is_empty(),
        "applying valid construction work should not abandon the worker plan"
    );

    run_fixed_steps(app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);
}

fn assert_promoted_building_matches_authored_definition(
    world: &World,
    settlement: Entity,
    building: Entity,
    kind: BuildingContentId,
) {
    let definition = world
        .resource::<ConstructionCatalog>()
        .definition(&kind)
        .unwrap();
    let entity = world.entity(building);

    assert!(entity.contains::<Building>());
    assert_eq!(
        entity.get::<Building>().map(Building::content_id),
        Some(&kind)
    );

    assert_eq!(
        entity.get::<BelongsToSettlement>(),
        Some(&BelongsToSettlement(settlement))
    );
    assert!(!entity.contains::<ConstructionSite>());
    assert!(entity.get::<ConstructionTarget>().is_none());
    assert!(entity.get::<ConstructionState>().is_none());
    assert!(entity.get::<ConstructionMaterialRequirements>().is_none());
    assert!(entity.get::<RemainingConstructionWork>().is_none());
    assert!(entity.get::<ActiveBuilderLimit>().is_none());
    assert!(entity.get::<ActiveBuilders>().is_none());
    assert_eq!(
        entity.get::<Health>(),
        Some(&Health::new(f32::from(definition.max_health)))
    );

    assert_eq!(
        entity.get::<ShelterCapacity>().copied(),
        definition
            .try_capability(&shelter_capability_id())
            .unwrap()
            .map(|shelter| ShelterCapacity {
                occupant_capacity: shelter.occupant_capacity,
                household_capacity: shelter.household_capacity,
            })
    );
    assert_eq!(
        entity.get::<PublicStorageCapacity>().copied(),
        definition
            .try_capability(&public_storage_capability_id())
            .unwrap()
            .map(|storage| PublicStorageCapacity(storage.capacity))
    );
    if definition.has_capability(&public_storage_capability_id().into_id()) {
        assert_eq!(entity.get::<StorageAccess>(), Some(&StorageAccess::Public));
    } else {
        assert!(entity.get::<Inventory>().is_none());
        assert!(entity.get::<StorageAccess>().is_none());
    }

    if let Some(workstation) = definition
        .try_capability(&workstation_capability_id())
        .unwrap()
    {
        assert_eq!(
            entity.get::<WorkstationCapacity>(),
            Some(&WorkstationCapacity {
                worker_slots: workstation.worker_slots,
                workbench_slots: workstation.workbench_slots,
                input_buffer_capacity: workstation.input_buffer_capacity,
                output_buffer_capacity: workstation.output_buffer_capacity,
            })
        );
        assert_eq!(
            entity.get::<ActiveWorkstationWorkers>(),
            Some(&ActiveWorkstationWorkers(0))
        );
        let actual_routes = entity
            .get::<AllowedWorkstationRoutes>()
            .expect("workstation buildings should expose allowed routes")
            .iter()
            .collect::<Vec<_>>();
        let expected_routes = workstation.allowed_routes.iter().collect::<Vec<_>>();
        assert_eq!(actual_routes, expected_routes);
        assert!(
            workstation_buffer_entities(world, building).is_some(),
            "workstation buildings should expose input and output buffers"
        );
    } else {
        assert!(entity.get::<WorkstationCapacity>().is_none());
        assert!(entity.get::<ActiveWorkstationWorkers>().is_none());
        assert!(entity.get::<AllowedWorkstationRoutes>().is_none());
        assert!(
            workstation_buffer_entities(world, building).is_none(),
            "non-workstation buildings should not expose workstation buffers"
        );
    }

    if definition.has_capability(&enterable_capability_id()) {
        assert!(entity.contains::<Enterable>());
    } else {
        assert!(!entity.contains::<Enterable>());
    }
}

#[test]
fn placement_requests_drive_the_authored_building_roster_from_site_to_promoted_building() {
    let mut app = lifecycle_test_app();
    let settlement = player_settlement(app.world_mut());
    let worker = spawn_worker(app.world_mut(), settlement, "Lifecycle Builder");
    {
        let mut unlocks = app
            .world_mut()
            .get_mut::<SettlementUnlockState>(settlement)
            .expect("player settlement should expose unlock state");
        for unlock in all_unlock_ids() {
            let _ = apply_unlock(&mut unlocks, unlock);
        }
    }

    for kind in building_kinds().into_iter() {
        let anchor = find_valid_anchor(app.world_mut(), kind.clone());
        let site = queue_building_request(&mut app, settlement, kind.clone(), anchor);

        let expected_requirements = app
            .world()
            .resource::<ConstructionCatalog>()
            .material_requirements_for_id(&kind)
            .unwrap();
        let requirements = {
            let planned = construction_site_snapshot(app.world_mut(), site)
                .expect("queued placement should materialize a construction site snapshot");
            assert_eq!(planned.target, kind);
            assert_eq!(planned.position, Some(anchor));
            assert_eq!(planned.requirements, expected_requirements);
            assert_eq!(planned.state(), ConstructionState::Planned);
            assert_eq!(planned.completed_work(), 0);
            assert!(!planned.lifecycle().is_fully_supplied());
            planned.requirements.clone()
        };

        deliver_site_materials(&mut app, worker, site, &requirements);

        {
            let supplied = construction_site_snapshot(app.world_mut(), site)
                .expect("supplied site should remain available before promotion");
            assert_eq!(supplied.state(), ConstructionState::Supplied);
            assert!(supplied.lifecycle().is_fully_supplied());
        }
        let state_messages = drain_messages::<ConstructionStateChanged>(&mut app);
        assert_eq!(state_messages.len(), 1);
        assert_eq!(state_messages[0].entity, site);
        assert_eq!(state_messages[0].previous, ConstructionState::Planned);
        assert_eq!(state_messages[0].current, ConstructionState::Supplied);

        apply_remaining_construction_work(&mut app, worker, site);

        let state_messages = drain_messages::<ConstructionStateChanged>(&mut app);
        assert_eq!(state_messages.len(), 1);
        assert_eq!(state_messages[0].entity, site);
        assert_eq!(state_messages[0].previous, ConstructionState::Supplied);
        assert_eq!(state_messages[0].current, ConstructionState::Completed);

        let promoted_messages = drain_messages::<BuildingPromoted>(&mut app);
        assert_eq!(promoted_messages.len(), 1);
        assert_eq!(promoted_messages[0].entity, site);
        assert_eq!(promoted_messages[0].building, kind);
        assert!(
            construction_site_snapshot(app.world_mut(), site).is_none(),
            "promoted construction sites should no longer appear as sites"
        );
        assert_promoted_building_matches_authored_definition(
            app.world(),
            settlement,
            site,
            kind.clone(),
        );
    }
}

#[test]
fn settlement_build_queue_preserves_request_order_and_drops_promoted_sites() {
    let mut app = lifecycle_test_app();
    let settlement = player_settlement(app.world_mut());
    let worker = spawn_worker(app.world_mut(), settlement, "Queue Builder");

    let first_kind = building_kind("storage_hut");
    let second_kind = building_kind("campfire");
    let first_anchor = find_valid_anchor(app.world_mut(), first_kind.clone());
    let first_site = queue_building_request(&mut app, settlement, first_kind.clone(), first_anchor);
    let second_anchor = find_valid_anchor(app.world_mut(), second_kind.clone());
    let second_site =
        queue_building_request(&mut app, settlement, second_kind.clone(), second_anchor);

    let initial_queue: Vec<_> = app
        .world()
        .get::<SettlementBuildQueue>(settlement)
        .unwrap()
        .iter()
        .collect();
    assert_eq!(
        initial_queue,
        vec![
            QueuedBuildOrder {
                building: first_kind.clone(),
                site: first_site,
            },
            QueuedBuildOrder {
                building: second_kind.clone(),
                site: second_site,
            },
        ]
    );

    let first_requirements = app
        .world()
        .get::<ConstructionMaterialRequirements>(first_site)
        .cloned()
        .expect("first site should expose requirements");
    deliver_site_materials(&mut app, worker, first_site, &first_requirements);
    let _ = drain_messages::<ConstructionStateChanged>(&mut app);
    apply_remaining_construction_work(&mut app, worker, first_site);
    let _ = drain_messages::<ConstructionStateChanged>(&mut app);
    let _ = drain_messages::<BuildingPromoted>(&mut app);

    let remaining_queue: Vec<_> = app
        .world()
        .get::<SettlementBuildQueue>(settlement)
        .unwrap()
        .iter()
        .collect();
    assert_eq!(
        remaining_queue,
        vec![QueuedBuildOrder {
            building: second_kind.clone(),
            site: second_site,
        }]
    );
    assert_eq!(
        collect_queued_build_snapshots(app.world(), settlement),
        vec![TestingQueuedBuildSnapshot {
            site: second_site,
            building: second_kind.clone(),
            position: second_anchor,
            state: ConstructionState::Planned,
        }]
    );
}

#[test]
fn lifecycle_derives_state_progress_and_outstanding_materials() {
    let inventory = inventory_with(&[(sticks(), 4), (stone(), 3)]);
    let requirements = building_requirements(&BuildingContentId::from("campfire"));
    let lifecycle = ConstructionSiteLifecycle::from_total_work(
        35,
        &requirements,
        &inventory,
        RemainingConstructionWork(20),
        ActiveBuilderLimit(1),
        ActiveBuilders(0),
    );

    assert_eq!(lifecycle.state(), ConstructionState::Planned);
    assert_eq!(lifecycle.total_work(), 35);
    assert_eq!(lifecycle.completed_work(), 15);
    assert_eq!(
        lifecycle.material_progress().collect::<Vec<_>>(),
        vec![
            ConstructionMaterialProgress {
                resource: sticks(),
                delivered: 4,
                required: 12,
            },
            ConstructionMaterialProgress {
                resource: stone(),
                delivered: 3,
                required: 8,
            },
        ]
    );
    assert_eq!(
        lifecycle.outstanding_materials().collect::<Vec<_>>(),
        vec![
            ConstructionOutstandingMaterial {
                resource: sticks(),
                amount: 8,
            },
            ConstructionOutstandingMaterial {
                resource: stone(),
                amount: 5,
            },
        ]
    );
}

#[test]
fn site_snapshot_shares_lifecycle_state_progress_and_capacity_logic() {
    let settlement = Entity::from_bits(11);
    let site = Entity::from_bits(17);
    let inventory = inventory_with(&[(sticks(), 4), (stone(), 3)]);
    let requirements = building_requirements(&BuildingContentId::from("campfire"));
    let name = Name::new("North Campfire");
    let construction_catalog = test_construction_catalog();
    let snapshot = ConstructionSiteSnapshot::from_components(
        &construction_catalog,
        ConstructionSiteComponents {
            site,
            settlement,
            position: Some(GridPosition::new(3, 5)),
            target: BuildingContentId::from("campfire"),
            requirements: &requirements,
            inventory: &inventory,
            remaining_work: RemainingConstructionWork(20),
            active_builder_limit: Some(ActiveBuilderLimit(2)),
            active_builders: Some(ActiveBuilders(1)),
            name: Some(&name),
        },
    );

    assert_eq!(snapshot.site, site);
    assert_eq!(snapshot.settlement, settlement);
    assert_eq!(snapshot.position, Some(GridPosition::new(3, 5)));
    assert_eq!(snapshot.state(), ConstructionState::Planned);
    assert_eq!(snapshot.total_work(), 35);
    assert_eq!(snapshot.completed_work(), 15);
    assert_eq!(snapshot.available_builder_slots(), 1);
    assert_eq!(snapshot.outstanding_amount(sticks()), Some(8));
    assert_eq!(snapshot.outstanding_amount(stone()), Some(5));
    assert_eq!(
        snapshot.material_progress().collect::<Vec<_>>(),
        vec![
            ConstructionMaterialProgress {
                resource: sticks(),
                delivered: 4,
                required: 12,
            },
            ConstructionMaterialProgress {
                resource: stone(),
                delivered: 3,
                required: 8,
            },
        ]
    );
    assert_eq!(
        snapshot.outstanding_materials().collect::<Vec<_>>(),
        vec![
            ConstructionOutstandingMaterial {
                resource: sticks(),
                amount: 8,
            },
            ConstructionOutstandingMaterial {
                resource: stone(),
                amount: 5,
            },
        ]
    );

    assert_eq!(
        snapshot.name.as_ref().map(Name::as_str),
        Some("North Campfire")
    );
    assert_eq!(snapshot.state(), ConstructionState::Planned);
    assert_eq!(snapshot.completed_work(), 15);
    assert_eq!(snapshot.available_builder_slots(), 1);
    assert_eq!(snapshot.outstanding_amount(sticks()), Some(8));
    assert_eq!(
        snapshot.material_progress().collect::<Vec<_>>(),
        vec![
            ConstructionMaterialProgress {
                resource: sticks(),
                delivered: 4,
                required: 12,
            },
            ConstructionMaterialProgress {
                resource: stone(),
                delivered: 3,
                required: 8,
            },
        ]
    );
}

#[test]
fn lifecycle_clamps_material_and_work_acceptance() {
    let inventory = inventory_with(&[(sticks(), 15), (stone(), 8)]);
    let requirements = building_requirements(&BuildingContentId::from("campfire"));
    let lifecycle = ConstructionSiteLifecycle::from_total_work(
        35,
        &requirements,
        &inventory,
        RemainingConstructionWork(11),
        ActiveBuilderLimit(1),
        ActiveBuilders(3),
    );

    assert_eq!(lifecycle.delivered_amount(sticks()), 12);
    assert_eq!(lifecycle.outstanding_amount(sticks()), 0);
    assert_eq!(lifecycle.accepted_material(sticks(), 4), 0);
    assert_eq!(lifecycle.accepted_material(stone(), 7), 0);
    assert_eq!(lifecycle.accepted_work(20), 11);
    assert_eq!(lifecycle.state(), ConstructionState::UnderConstruction);
}

#[test]
fn lifecycle_only_promotes_completed_sites_without_buildings() {
    let inventory = building_inventory_supplied(&BuildingContentId::from("campfire"));
    let requirements = building_requirements(&BuildingContentId::from("campfire"));
    let lifecycle = ConstructionSiteLifecycle::from_total_work(
        35,
        &requirements,
        &inventory,
        RemainingConstructionWork(0),
        ActiveBuilderLimit(1),
        ActiveBuilders(1),
    );

    assert!(lifecycle.should_promote(false));
    assert!(!lifecycle.should_promote(true));
}
