use bevy::ecs::system::RunSystemOnce;

use super::super::interaction::process_place_building_requests;
use super::super::test_fixtures::drain_messages;
use super::*;
use crate::gameplay::ai::ExecuteActivity;
use crate::gameplay::settlement::queue_placed_construction_sites;
use crate::gameplay::testing::runtime::{TestAppBuilder, run_fixed_steps};

#[test]
fn isolated_workstation_building_flows_from_placement_request_to_promoted_building() {
    let workstation_id = BuildingContentId::from("integration_kiln");
    let expected_routes = vec![WorkstationRouteId::from("primitive_crafting")];
    let mut app = isolated_construction_app();
    app.add_message::<PlaceBuildingRequest>()
        .add_message::<BuildingPlacementOutcome>()
        .add_message::<PlanAbandonment>();

    insert_authored_test_construction_catalog(
        app.world_mut(),
        [
            AuthoredConstructionDefinitionBuilder::new(workstation_id.as_ref(), "Integration Kiln")
                .with_enterable()
                .with_workstation_routes(&["primitive_crafting"])
                .with_material_cost("sticks", 4)
                .with_material_cost("stone", 2)
                .build(),
        ],
    );
    app.world_mut().spawn((
        WorldMap,
        NavigationGridBuilder::new(UVec2::new(12, 12), 1).build(),
    ));

    let settlement = app
        .world_mut()
        .spawn((
            SettlementBundle::new(SettlementId::new(41), "Builders"),
            SettlementBuildQueue::default(),
            SettlementUnlockState::default(),
        ))
        .id();
    let worker = app
        .world_mut()
        .spawn((
            CitizenBundle::new("Integration Builder", settlement),
            Inventory::default(),
        ))
        .id();

    let request = PlaceBuildingRequest {
        settlement,
        building: workstation_id.clone(),
        anchor: GridPosition::new(4, 4),
    };
    app.world_mut().write_message(request.clone());
    app.world_mut()
        .run_system_once(process_place_building_requests)
        .expect("placement requests should process in the isolated construction app");
    app.world_mut()
        .run_system_once(queue_placed_construction_sites)
        .expect("placed construction sites should queue against the settlement");

    let outcomes = drain_messages::<BuildingPlacementOutcome>(&mut app);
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

    let queue_entries: Vec<_> = app
        .world()
        .get::<SettlementBuildQueue>(settlement)
        .unwrap()
        .iter()
        .collect();
    assert_eq!(
        queue_entries,
        vec![QueuedBuildOrder {
            building: workstation_id.clone(),
            site,
        }]
    );

    let site_ref = app.world().entity(site);
    assert!(site_ref.contains::<ConstructionSite>());
    assert_eq!(
        site_ref.get::<ConstructionTarget>(),
        Some(&ConstructionTarget(workstation_id.clone()))
    );
    assert_eq!(
        site_ref.get::<ConstructionState>(),
        Some(&ConstructionState::Planned)
    );
    assert_eq!(
        site_ref.get::<ConstructionMaterialRequirements>(),
        Some(&ConstructionMaterialRequirements::new(vec![
            MaterialCost::new(sticks(), 4),
            MaterialCost::new(stone(), 2),
        ]))
    );

    {
        let mut inventory = app
            .world_mut()
            .get_mut::<Inventory>(worker)
            .expect("worker should expose an inventory");
        inventory.add_stable(sticks(), 4);
        inventory.add_stable(stone(), 2);
    }
    app.world_mut().trigger(ExecuteActivity {
        agent: worker,
        activity: DepositToConstruction {
            site,
            resource: sticks(),
            amount: 4,
        },
    });
    app.world_mut().trigger(ExecuteActivity {
        agent: worker,
        activity: DepositToConstruction {
            site,
            resource: stone(),
            amount: 2,
        },
    });
    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    assert!(
        drain_messages::<PlanAbandonment>(&mut app).is_empty(),
        "supplying the authored workstation site should not abandon the worker plan"
    );
    let state_messages = drain_messages::<ConstructionStateChanged>(&mut app);
    assert_eq!(state_messages.len(), 1);
    assert_eq!(state_messages[0].entity, site);
    assert_eq!(state_messages[0].previous, ConstructionState::Planned);
    assert_eq!(state_messages[0].current, ConstructionState::Supplied);
    assert_eq!(
        app.world().get::<ConstructionState>(site),
        Some(&ConstructionState::Supplied)
    );

    {
        let site_inventory = app.world().get::<Inventory>(site).unwrap();
        assert_eq!(site_inventory.amount(sticks()), 4);
        assert_eq!(site_inventory.amount(stone()), 2);
    }

    app.world_mut().entity_mut(site).insert(ActiveBuilders(1));
    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    let state_messages = drain_messages::<ConstructionStateChanged>(&mut app);
    assert_eq!(state_messages.len(), 1);
    assert_eq!(state_messages[0].entity, site);
    assert_eq!(state_messages[0].previous, ConstructionState::Supplied);
    assert_eq!(
        state_messages[0].current,
        ConstructionState::UnderConstruction
    );
    assert_eq!(
        app.world().get::<ConstructionState>(site),
        Some(&ConstructionState::UnderConstruction)
    );

    app.world_mut().trigger(ExecuteActivity {
        agent: worker,
        activity: ApplyConstructionWork { site, amount: 30 },
    });
    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    assert!(
        drain_messages::<PlanAbandonment>(&mut app).is_empty(),
        "construction work should succeed while the site is active and fully supplied"
    );
    assert!(
        drain_messages::<ConstructionStateChanged>(&mut app).is_empty(),
        "partial work should keep the site under construction"
    );
    assert_eq!(
        app.world().get::<RemainingConstructionWork>(site),
        Some(&RemainingConstructionWork(45))
    );

    app.world_mut().trigger(ExecuteActivity {
        agent: worker,
        activity: ApplyConstructionWork { site, amount: 45 },
    });
    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    assert!(
        drain_messages::<PlanAbandonment>(&mut app).is_empty(),
        "finishing construction should not abandon the worker plan"
    );
    let state_messages = drain_messages::<ConstructionStateChanged>(&mut app);
    assert_eq!(state_messages.len(), 1);
    assert_eq!(state_messages[0].entity, site);
    assert_eq!(
        state_messages[0].previous,
        ConstructionState::UnderConstruction
    );
    assert_eq!(state_messages[0].current, ConstructionState::Completed);

    let promoted_messages = drain_messages::<BuildingPromoted>(&mut app);
    assert_eq!(promoted_messages.len(), 1);
    assert_eq!(promoted_messages[0].entity, site);
    assert_eq!(promoted_messages[0].building, workstation_id);

    let building_ref = app.world().entity(site);
    assert!(building_ref.contains::<Building>());
    assert_eq!(
        building_ref.get::<Building>().map(Building::content_id),
        Some(&BuildingContentId::from("integration_kiln"))
    );
    assert!(!building_ref.contains::<ConstructionSite>());
    assert!(building_ref.get::<ConstructionTarget>().is_none());
    assert!(building_ref.get::<ConstructionState>().is_none());
    assert!(
        building_ref
            .get::<ConstructionMaterialRequirements>()
            .is_none()
    );
    assert!(building_ref.get::<RemainingConstructionWork>().is_none());
    assert_eq!(
        building_ref.get::<WorkstationCapacity>(),
        Some(&WorkstationCapacity {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 6,
            output_buffer_capacity: 4,
        })
    );
    assert_eq!(
        building_ref.get::<ActiveWorkstationWorkers>(),
        Some(&ActiveWorkstationWorkers(0))
    );
    assert_eq!(
        building_ref
            .get::<AllowedWorkstationRoutes>()
            .map(|routes| routes.iter().collect::<Vec<_>>()),
        Some(expected_routes.iter().collect())
    );
    assert!(building_ref.contains::<Enterable>());
    assert_eq!(
        building_ref.get::<BelongsToSettlement>(),
        Some(&BelongsToSettlement(settlement))
    );

    let buffers = workstation_buffer_entities(app.world(), site)
        .expect("promoted workstation should own input and output buffers");
    assert_eq!(
        app.world().get::<WorkstationBufferOwner>(buffers.input()),
        Some(&WorkstationBufferOwner(site))
    );
    assert_eq!(
        app.world().get::<WorkstationBufferOwner>(buffers.output()),
        Some(&WorkstationBufferOwner(site))
    );
    assert!(
        app.world()
            .get::<WorkstationStationStock>(buffers.input())
            .is_some()
    );
    assert!(
        app.world()
            .get::<WorkstationOutputBuffer>(buffers.output())
            .is_some()
    );
    assert_eq!(
        app.world().get::<StorageAccess>(buffers.input()),
        Some(&StorageAccess::CommittedDestination)
    );
    assert_eq!(
        app.world().get::<StorageAccess>(buffers.output()),
        Some(&StorageAccess::Restricted)
    );
    assert_eq!(
        app.world().get::<BelongsToSettlement>(buffers.input()),
        Some(&BelongsToSettlement(settlement))
    );
    assert_eq!(
        app.world().get::<BelongsToSettlement>(buffers.output()),
        Some(&BelongsToSettlement(settlement))
    );
    assert_eq!(
        app.world().get::<Inventory>(buffers.input()),
        Some(&Inventory::default())
    );
    assert_eq!(
        app.world().get::<Inventory>(buffers.output()),
        Some(&Inventory::default())
    );
}
