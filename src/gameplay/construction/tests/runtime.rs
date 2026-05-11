use super::*;
use crate::gameplay::construction::placement::ScriptedBuildingPlacement;
use crate::prelude::*;

#[test]
fn construction_plugin_applies_capability_components_to_buildings() {
    let mut app = isolated_construction_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(1), "Builders"))
        .id();
    let tent_id = BuildingContentId::from("tent");
    let hut_id = BuildingContentId::from("hut");
    let storage_hut_id = BuildingContentId::from("storage_hut");
    let campfire_id = BuildingContentId::from("campfire");

    let tent = app
        .world_mut()
        .spawn((BuildingBundle::new(settlement, tent_id),))
        .id();
    let hut = app
        .world_mut()
        .spawn((BuildingBundle::new(settlement, hut_id),))
        .id();
    let storage_hut = app
        .world_mut()
        .spawn((BuildingBundle::new(settlement, storage_hut_id),))
        .id();
    let campfire = app
        .world_mut()
        .spawn((BuildingBundle::new(settlement, campfire_id),))
        .id();

    run_update_steps(&mut app, 1);

    let tent_ref = app.world().entity(tent);
    assert!(tent_ref.contains::<Damageable>());
    assert_eq!(tent_ref.get::<Health>(), Some(&Health::new(60.0)));
    assert_eq!(
        tent_ref.get::<ShelterCapacity>(),
        Some(&ShelterCapacity {
            occupant_capacity: 3,
            household_capacity: 1,
        })
    );
    assert_eq!(
        tent_ref.get::<PublicStorageCapacity>(),
        Some(&PublicStorageCapacity(8))
    );
    assert_eq!(
        tent_ref.get::<StorageAccess>(),
        Some(&StorageAccess::Public)
    );
    assert_eq!(tent_ref.get::<Inventory>(), Some(&Inventory::default()));
    assert!(tent_ref.contains::<Enterable>());
    assert!(tent_ref.get::<WorkstationCapacity>().is_none());

    let hut_ref = app.world().entity(hut);
    assert!(hut_ref.contains::<Damageable>());
    assert_eq!(hut_ref.get::<Health>(), Some(&Health::new(80.0)));
    assert_eq!(
        hut_ref.get::<ShelterCapacity>(),
        Some(&ShelterCapacity {
            occupant_capacity: 4,
            household_capacity: 1,
        })
    );
    assert_eq!(
        hut_ref.get::<PublicStorageCapacity>(),
        Some(&PublicStorageCapacity(16))
    );
    assert!(hut_ref.get::<WorkstationCapacity>().is_none());
    assert!(
        tent_ref
            .get::<ShelterCapacity>()
            .expect("tent should materialize shelter capacity")
            .occupant_capacity
            < hut_ref
                .get::<ShelterCapacity>()
                .expect("hut should materialize shelter capacity")
                .occupant_capacity
    );
    assert!(
        tent_ref
            .get::<PublicStorageCapacity>()
            .expect("tent should materialize storage capacity")
            .0
            < hut_ref
                .get::<PublicStorageCapacity>()
                .expect("hut should materialize storage capacity")
                .0
    );

    let storage_ref = app.world().entity(storage_hut);
    assert!(storage_ref.contains::<Damageable>());
    assert_eq!(storage_ref.get::<Health>(), Some(&Health::new(120.0)));
    assert_eq!(
        storage_ref.get::<PublicStorageCapacity>(),
        Some(&PublicStorageCapacity(80))
    );
    assert!(storage_ref.get::<ShelterCapacity>().is_none());

    let campfire_ref = app.world().entity(campfire);
    assert!(campfire_ref.contains::<Damageable>());
    assert_eq!(campfire_ref.get::<Health>(), Some(&Health::new(60.0)));
    assert_eq!(
        campfire_ref.get::<WorkstationCapacity>(),
        Some(&WorkstationCapacity {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 6,
            output_buffer_capacity: 4,
        })
    );
    assert_eq!(
        campfire_ref.get::<ActiveWorkstationWorkers>(),
        Some(&ActiveWorkstationWorkers(0))
    );
    let recipe_routes = campfire_ref.get::<AllowedWorkstationRoutes>().unwrap();
    assert!(recipe_routes.contains(&WorkstationRouteId::from("cooking")));
    assert!(!recipe_routes.contains(&WorkstationRouteId::from("primitive_crafting")));
    assert_eq!(
        workstation_buffers_snapshot(app.world(), campfire),
        Some(WorkstationBuffers::default())
    );
}

#[test]
fn construction_plugin_applies_site_requirements_and_builder_limits() {
    let mut app = isolated_construction_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(2), "Builders"))
        .id();
    let campfire_id = BuildingContentId::from("campfire");

    let site = app
        .world_mut()
        .spawn((
            ConstructionSiteBundle::new(settlement),
            ConstructionTarget(campfire_id.clone()),
        ))
        .id();

    run_update_steps(&mut app, 1);

    let site_ref = app.world().entity(site);
    assert!(site_ref.contains::<Damageable>());
    assert_eq!(site_ref.get::<Health>(), Some(&Health::new(60.0)));
    assert_eq!(
        site_ref.get::<RemainingConstructionWork>(),
        Some(&RemainingConstructionWork(35))
    );
    assert_eq!(
        site_ref.get::<ActiveBuilderLimit>(),
        Some(&ActiveBuilderLimit(1))
    );
    assert_eq!(site_ref.get::<ActiveBuilders>(), Some(&ActiveBuilders(0)));
    assert_eq!(
        site_ref.get::<StorageAccess>(),
        Some(&StorageAccess::CommittedDestination)
    );

    let requirements = site_ref.get::<ConstructionMaterialRequirements>().unwrap();
    let authored_requirements = app
        .world()
        .resource::<ConstructionCatalog>()
        .material_requirements_for_id(&campfire_id)
        .unwrap();
    assert_eq!(
        requirements.iter().collect::<Vec<_>>(),
        authored_requirements.iter().collect::<Vec<_>>()
    );
    assert_eq!(site_ref.get::<Inventory>(), Some(&Inventory::default()));
}

#[test]
fn tent_sites_materialize_runtime_requirements_and_promote_to_shelter_buildings() {
    let mut app = isolated_construction_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(22), "Builders"))
        .id();
    let tent_id = BuildingContentId::from("tent");

    let site = app
        .world_mut()
        .spawn((
            ConstructionSiteBundle::new(settlement),
            ConstructionTarget(tent_id.clone()),
        ))
        .id();

    run_update_steps(&mut app, 1);

    let site_ref = app.world().entity(site);
    assert!(site_ref.contains::<Damageable>());
    assert_eq!(site_ref.get::<Health>(), Some(&Health::new(60.0)));
    assert_eq!(
        site_ref.get::<RemainingConstructionWork>(),
        Some(&RemainingConstructionWork(45))
    );
    assert_eq!(
        site_ref.get::<ActiveBuilderLimit>(),
        Some(&ActiveBuilderLimit(2))
    );
    assert_eq!(site_ref.get::<ActiveBuilders>(), Some(&ActiveBuilders(0)));
    assert_eq!(
        site_ref.get::<StorageAccess>(),
        Some(&StorageAccess::CommittedDestination)
    );
    assert_eq!(site_ref.get::<Inventory>(), Some(&Inventory::default()));
    let requirements = site_ref.get::<ConstructionMaterialRequirements>().unwrap();
    let authored_requirements = app
        .world()
        .resource::<ConstructionCatalog>()
        .material_requirements_for_id(&tent_id)
        .unwrap();
    assert_eq!(
        requirements.iter().collect::<Vec<_>>(),
        authored_requirements.iter().collect::<Vec<_>>()
    );

    {
        let mut site_mut = app.world_mut().entity_mut(site);
        site_mut
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("sticks"), 12);
        site_mut.insert(RemainingConstructionWork(0));
    }

    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    let building_ref = app.world().entity(site);
    assert_eq!(
        building_ref.get::<Building>().map(Building::content_id),
        Some(&tent_id)
    );
    assert_eq!(
        building_ref.get::<ShelterCapacity>(),
        Some(&ShelterCapacity {
            occupant_capacity: 3,
            household_capacity: 1,
        })
    );
    assert_eq!(
        building_ref.get::<PublicStorageCapacity>(),
        Some(&PublicStorageCapacity(8))
    );
    assert_eq!(
        building_ref.get::<StorageAccess>(),
        Some(&StorageAccess::Public)
    );
    assert!(building_ref.contains::<Inventory>());
    assert!(building_ref.contains::<Enterable>());
    assert!(building_ref.get::<WorkstationCapacity>().is_none());
}

#[test]
fn authored_content_only_building_flows_from_placement_to_promotion() {
    let mut app = scheduled_construction_app();
    let kiln_id = BuildingContentId::from("kiln");

    run_update_steps(&mut app, 1);
    insert_authored_test_construction_catalog(
        app.world_mut(),
        [authored_content_only_building("kiln")],
    );

    let settlement = app
        .world_mut()
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(app.world_mut())
        .unwrap();
    let site = run_place_scripted_building_order(
        app.world_mut(),
        ScriptedBuildingPlacement {
            settlement,
            building: kiln_id.clone(),
            anchor: GridPosition::new(14, 10),
        },
    )
    .expect("content-only authored buildings should place through scripted placement");

    let site_ref = app.world().entity(site);
    assert_eq!(
        site_ref.get::<ConstructionTarget>(),
        Some(&ConstructionTarget(kiln_id.clone()))
    );
    assert_eq!(site_ref.get::<Health>(), Some(&Health::new(110.0)));
    assert_eq!(
        site_ref.get::<ActiveBuilderLimit>(),
        Some(&ActiveBuilderLimit(2))
    );
    assert_eq!(
        site_ref.get::<RemainingConstructionWork>(),
        Some(&RemainingConstructionWork(75))
    );
    assert_eq!(
        site_ref.get::<ConstructionMaterialRequirements>(),
        Some(&ConstructionMaterialRequirements::new(vec![
            MaterialCost::new(sticks(), 22,)
        ]))
    );

    {
        let mut site_ref = app.world_mut().entity_mut(site);
        *site_ref.get_mut::<Inventory>().unwrap() = inventory_with(&[(sticks(), 22)]);
        *site_ref.get_mut::<RemainingConstructionWork>().unwrap() = RemainingConstructionWork(0);
    }
    insert_authored_test_construction_catalog(
        app.world_mut(),
        [authored_content_only_building("kiln")],
    );
    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    let building_ref = app.world().entity(site);
    assert_eq!(
        building_ref.get::<Building>().map(Building::content_id),
        Some(&kiln_id)
    );
    assert!(building_ref.contains::<Enterable>());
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
        workstation_buffers_snapshot(app.world(), site),
        Some(WorkstationBuffers::default())
    );
}

#[test]
fn structure_health_preserves_existing_damage_across_definition_changes() {
    let mut app = isolated_construction_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(3), "Builders"))
        .id();
    let hut_id = BuildingContentId::from("hut");
    let storage_hut_id = BuildingContentId::from("storage_hut");

    let building = app
        .world_mut()
        .spawn((BuildingBundle::new(settlement, hut_id),))
        .id();

    run_update_steps(&mut app, 1);

    app.world_mut().entity_mut(building).insert(Health {
        current: 30.0,
        max: 80.0,
    });
    app.world_mut().entity_mut(building).insert(
        crate::gameplay::construction::prelude::Building::from(storage_hut_id),
    );

    run_update_steps(&mut app, 1);

    assert_eq!(
        app.world().entity(building).get::<Health>(),
        Some(&Health {
            current: 70.0,
            max: 120.0,
        })
    );
}

#[test]
fn building_definition_changes_remove_stale_capabilities() {
    let mut app = isolated_construction_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(5), "Builders"))
        .id();
    let hut_id = BuildingContentId::from("hut");
    let campfire_id = BuildingContentId::from("campfire");

    let building = app
        .world_mut()
        .spawn((BuildingBundle::new(settlement, hut_id),))
        .id();

    run_update_steps(&mut app, 1);

    {
        let mut building_ref = app.world_mut().entity_mut(building);
        *building_ref.get_mut::<Inventory>().unwrap() = inventory_with(&[(sticks(), 5)]);
        building_ref.insert(crate::gameplay::construction::prelude::Building::from(
            campfire_id,
        ));
    }

    run_update_steps(&mut app, 1);

    let building_ref = app.world().entity(building);
    assert!(building_ref.get::<ShelterCapacity>().is_none());
    assert!(building_ref.get::<PublicStorageCapacity>().is_none());
    assert!(building_ref.get::<Inventory>().is_none());
    assert!(building_ref.get::<StorageAccess>().is_none());
    assert!(building_ref.get::<Enterable>().is_none());
    assert_eq!(
        building_ref.get::<WorkstationCapacity>(),
        Some(&WorkstationCapacity {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 6,
            output_buffer_capacity: 4,
        })
    );
}

#[test]
fn building_definition_changes_preserve_existing_public_storage_inventory() {
    let mut app = isolated_construction_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(17), "Builders"))
        .id();
    let hut_id = BuildingContentId::from("hut");
    let storage_hut_id = BuildingContentId::from("storage_hut");
    let preserved_inventory = inventory_with(&[(sticks(), 5)]);

    let building = app
        .world_mut()
        .spawn((BuildingBundle::new(settlement, hut_id),))
        .id();

    run_update_steps(&mut app, 1);

    {
        let mut building_ref = app.world_mut().entity_mut(building);
        *building_ref.get_mut::<Inventory>().unwrap() = preserved_inventory.clone();
        building_ref.insert(crate::gameplay::construction::prelude::Building::from(
            storage_hut_id,
        ));
    }

    run_update_steps(&mut app, 1);

    let building_ref = app.world().entity(building);
    assert_eq!(
        building_ref.get::<PublicStorageCapacity>(),
        Some(&PublicStorageCapacity(80))
    );
    assert_eq!(building_ref.get::<Inventory>(), Some(&preserved_inventory));
    assert_eq!(
        building_ref.get::<StorageAccess>(),
        Some(&StorageAccess::Public)
    );
    assert!(building_ref.get::<ShelterCapacity>().is_none());
}

#[test]
fn building_definition_changes_preserve_existing_workstation_state() {
    let mut app = isolated_construction_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(6), "Builders"))
        .id();
    let campfire_id = BuildingContentId::from("campfire");
    let crafters_hut_id = BuildingContentId::from("crafters_hut");

    let building = app
        .world_mut()
        .spawn((BuildingBundle::new(settlement, campfire_id),))
        .id();

    run_update_steps(&mut app, 1);

    {
        workstation_station_stock_inventory_mut(app.world_mut(), building).add_stable(sticks(), 2);
        workstation_output_inventory_mut(app.world_mut(), building).add_at_time(
            cooked_fish(),
            1,
            GameTime::default(),
            &GameTimeConfig::default(),
        );
        app.world_mut()
            .entity_mut(building)
            .insert(ActiveWorkstationWorkers(1));
        app.world_mut().entity_mut(building).insert(
            crate::gameplay::construction::prelude::Building::from(crafters_hut_id),
        );
    }

    run_update_steps(&mut app, 1);

    let building_ref = app.world().entity(building);
    assert_eq!(
        building_ref.get::<WorkstationCapacity>(),
        Some(&WorkstationCapacity {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 8,
            output_buffer_capacity: 4,
        })
    );
    assert_eq!(
        building_ref.get::<ActiveWorkstationWorkers>(),
        Some(&ActiveWorkstationWorkers(1))
    );
    assert_eq!(
        workstation_buffers_snapshot(app.world(), building),
        Some({
            let mut buffers = WorkstationBuffers::default();
            buffers.input_mut().add_stable(sticks(), 2);
            buffers.output_mut().add_at_time(
                cooked_fish(),
                1,
                crate::gameplay::world::GameTime::default(),
                &crate::gameplay::world::GameTimeConfig::default(),
            );
            buffers
        })
    );

    let recipe_routes = building_ref.get::<AllowedWorkstationRoutes>().unwrap();
    assert!(recipe_routes.contains(&WorkstationRouteId::from("primitive_crafting")));
    assert!(!recipe_routes.contains(&WorkstationRouteId::from("cooking")));
}

#[test]
fn building_definition_changes_route_workstation_buffer_cleanup_through_capacity_removal() {
    let mut app = isolated_construction_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(16), "Builders"))
        .id();
    let campfire_id = BuildingContentId::from("campfire");
    let hut_id = BuildingContentId::from("hut");

    let building = app
        .world_mut()
        .spawn((BuildingBundle::new(settlement, campfire_id),))
        .id();

    run_update_steps(&mut app, 1);

    let buffer_entities = workstation_buffer_entities(app.world(), building)
        .expect("campfire should materialize workstation buffers before demotion");
    let workbench_entities = workstation_workbench_entities(app.world(), building)
        .expect("campfire should materialize workbench entities before demotion");

    app.world_mut()
        .entity_mut(building)
        .insert(InitialWorkstationBuffers(WorkstationBuffers::default()));
    app.world_mut().entity_mut(building).insert(
        crate::gameplay::construction::prelude::Building::from(hut_id),
    );

    run_update_steps(&mut app, 1);

    let building_ref = app.world().entity(building);
    assert!(building_ref.get::<WorkstationCapacity>().is_none());
    assert!(building_ref.get::<AllowedWorkstationRoutes>().is_none());
    assert!(building_ref.get::<ActiveWorkstationWorkers>().is_none());
    assert!(building_ref.get::<InitialWorkstationBuffers>().is_none());
    assert!(building_ref.get::<WorkstationBufferEntities>().is_none());
    assert!(building_ref.get::<WorkstationWorkbenchEntities>().is_none());
    assert!(workstation_buffers_snapshot(app.world(), building).is_none());
    assert!(app.world().get_entity(buffer_entities.input()).is_err());
    assert!(app.world().get_entity(buffer_entities.output()).is_err());
    for workbench in workbench_entities.iter() {
        assert!(app.world().get_entity(workbench).is_err());
    }
}

#[test]
fn construction_site_definition_changes_refresh_requirements_and_preserve_damage() {
    let mut app = isolated_construction_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(7), "Builders"))
        .id();
    let campfire_id = BuildingContentId::from("campfire");
    let storage_hut_id = BuildingContentId::from("storage_hut");

    let site = app
        .world_mut()
        .spawn((
            ConstructionSiteBundle::new(settlement),
            ConstructionTarget(campfire_id.clone()),
        ))
        .id();

    run_update_steps(&mut app, 1);

    {
        let mut site_ref = app.world_mut().entity_mut(site);
        site_ref.insert(Health {
            current: 25.0,
            max: 60.0,
        });
        *site_ref.get_mut::<Inventory>().unwrap() = inventory_with(&[(sticks(), 6)]);
        *site_ref.get_mut::<RemainingConstructionWork>().unwrap() = RemainingConstructionWork(8);
        *site_ref.get_mut::<ActiveBuilders>().unwrap() = ActiveBuilders(1);
        *site_ref.get_mut::<ConstructionState>().unwrap() = ConstructionState::UnderConstruction;
        site_ref.insert(ConstructionTarget(storage_hut_id.clone()));
    }

    run_update_steps(&mut app, 1);

    let site_ref = app.world().entity(site);
    assert_eq!(
        site_ref.get::<Health>(),
        Some(&Health {
            current: 85.0,
            max: 120.0,
        })
    );
    assert_eq!(
        site_ref.get::<RemainingConstructionWork>(),
        Some(&RemainingConstructionWork(70))
    );
    assert_eq!(
        site_ref.get::<ActiveBuilderLimit>(),
        Some(&ActiveBuilderLimit(2))
    );
    assert_eq!(site_ref.get::<ActiveBuilders>(), Some(&ActiveBuilders(0)));
    assert_eq!(
        site_ref.get::<ConstructionState>(),
        Some(&ConstructionState::Planned)
    );
    assert_eq!(site_ref.get::<Inventory>(), Some(&Inventory::default()));

    let requirements = site_ref.get::<ConstructionMaterialRequirements>().unwrap();
    assert_eq!(
        requirements.iter().collect::<Vec<_>>(),
        test_construction_catalog()
            .material_requirements_for_id(&storage_hut_id)
            .unwrap()
            .costs()
            .to_vec()
    );
}

#[test]
fn completed_construction_sites_promote_to_active_buildings() {
    let mut app = isolated_construction_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(4), "Builders"))
        .id();
    let campfire_id = BuildingContentId::from("campfire");

    let site = app
        .world_mut()
        .spawn((
            ConstructionSiteBundle::new(settlement),
            ConstructionTarget(campfire_id.clone()),
        ))
        .id();

    run_update_steps(&mut app, 1);

    {
        let world = app.world_mut();
        let mut site_ref = world.entity_mut(site);
        *site_ref.get_mut::<Inventory>().unwrap() = building_inventory_supplied(&campfire_id);
        *site_ref.get_mut::<RemainingConstructionWork>().unwrap() = RemainingConstructionWork(0);
    }

    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    let site_ref = app.world().entity(site);
    assert!(site_ref.contains::<Building>());
    assert_eq!(
        site_ref.get::<Building>().map(Building::content_id),
        Some(&campfire_id)
    );
    assert!(site_ref.get::<Name>().is_none());
    assert!(!site_ref.contains::<ConstructionSite>());
    assert!(!site_ref.contains::<ConstructionState>());
    assert!(site_ref.get::<Inventory>().is_none());
    assert!(site_ref.get::<StorageAccess>().is_none());
    assert_eq!(
        site_ref.get::<BelongsToSettlement>(),
        Some(&BelongsToSettlement(settlement))
    );
    assert_eq!(
        site_ref.get::<WorkstationCapacity>(),
        Some(&WorkstationCapacity {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 6,
            output_buffer_capacity: 4,
        })
    );
    assert_eq!(
        site_ref.get::<ActiveWorkstationWorkers>(),
        Some(&ActiveWorkstationWorkers(0))
    );
    assert_eq!(
        workstation_buffers_snapshot(app.world(), site),
        Some(WorkstationBuffers::default())
    );
}

#[test]
fn promoted_workstation_buildings_keep_one_buffer_pair_with_expected_roles_and_membership() {
    let mut app = isolated_construction_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(8), "Builders"))
        .id();
    let campfire_id = BuildingContentId::from("campfire");

    let site = app
        .world_mut()
        .spawn((
            ConstructionSiteBundle::new(settlement),
            ConstructionTarget(campfire_id.clone()),
        ))
        .id();

    run_update_steps(&mut app, 1);

    {
        let mut site_ref = app.world_mut().entity_mut(site);
        *site_ref.get_mut::<Inventory>().unwrap() = building_inventory_supplied(&campfire_id);
        *site_ref.get_mut::<RemainingConstructionWork>().unwrap() = RemainingConstructionWork(0);
    }

    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    let buffer_entities = workstation_buffer_entities(app.world(), site)
        .expect("promoted workstation buildings should expose buffer entities");
    assert_eq!(
        app.world()
            .get::<WorkstationBufferOwner>(buffer_entities.input()),
        Some(&WorkstationBufferOwner(site))
    );
    assert_eq!(
        app.world()
            .get::<WorkstationBufferOwner>(buffer_entities.output()),
        Some(&WorkstationBufferOwner(site))
    );
    assert_eq!(
        app.world()
            .get::<BelongsToSettlement>(buffer_entities.input()),
        Some(&BelongsToSettlement(settlement))
    );
    assert_eq!(
        app.world()
            .get::<BelongsToSettlement>(buffer_entities.output()),
        Some(&BelongsToSettlement(settlement))
    );
    assert_eq!(
        app.world().get::<StorageAccess>(buffer_entities.input()),
        Some(&authored_storage_access(
            storage_access_role_ids::WORKSTATION_INPUT_BUFFER
        ))
    );
    assert_eq!(
        app.world().get::<StorageAccess>(buffer_entities.output()),
        Some(&authored_storage_access(
            storage_access_role_ids::WORKSTATION_OUTPUT_BUFFER
        ))
    );
    assert_eq!(
        app.world().get::<Inventory>(buffer_entities.input()),
        Some(&Inventory::default())
    );
    assert_eq!(
        app.world().get::<Inventory>(buffer_entities.output()),
        Some(&Inventory::default())
    );
    let input_buffer_count = {
        let world = app.world_mut();
        let mut query = world.query::<&WorkstationStationStock>();
        query.iter(world).count()
    };
    let output_buffer_count = {
        let world = app.world_mut();
        let mut query = world.query::<&WorkstationOutputBuffer>();
        query.iter(world).count()
    };
    assert_eq!(input_buffer_count, 1);
    assert_eq!(output_buffer_count, 1);

    run_update_steps(&mut app, 2);

    assert_eq!(
        workstation_buffer_entities(app.world(), site),
        Some(buffer_entities)
    );
    let input_buffer_count = {
        let world = app.world_mut();
        let mut query = world.query::<&WorkstationStationStock>();
        query.iter(world).count()
    };
    let output_buffer_count = {
        let world = app.world_mut();
        let mut query = world.query::<&WorkstationOutputBuffer>();
        query.iter(world).count()
    };
    assert_eq!(input_buffer_count, 1);
    assert_eq!(output_buffer_count, 1);
}

#[test]
fn workstation_buffer_membership_churn_preserves_the_existing_buffer_pair() {
    let mut app = isolated_construction_app();
    let settlement_a = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(17), "Builders"))
        .id();
    let settlement_b = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(18), "Crafters"))
        .id();

    let building = app
        .world_mut()
        .spawn((BuildingBundle::new(settlement_a, building_kind("campfire")),))
        .id();

    run_update_steps(&mut app, 1);

    let buffer_entities = workstation_buffer_entities(app.world(), building)
        .expect("campfire should materialize workstation buffers before membership churn");
    workstation_station_stock_inventory_mut(app.world_mut(), building).add_stable(sticks(), 2);
    workstation_output_inventory_mut(app.world_mut(), building).add_at_time(
        cooked_fish(),
        1,
        crate::gameplay::world::GameTime::default(),
        &crate::gameplay::world::GameTimeConfig::default(),
    );
    let expected_buffers = workstation_buffers_snapshot(app.world(), building).unwrap();

    app.world_mut()
        .entity_mut(building)
        .insert(BelongsToSettlement(settlement_b));
    run_update_steps(&mut app, 1);

    assert_eq!(
        workstation_buffer_entities(app.world(), building),
        Some(buffer_entities)
    );
    assert_eq!(
        app.world()
            .get::<BelongsToSettlement>(buffer_entities.input()),
        Some(&BelongsToSettlement(settlement_b))
    );
    assert_eq!(
        app.world()
            .get::<BelongsToSettlement>(buffer_entities.output()),
        Some(&BelongsToSettlement(settlement_b))
    );
    assert_eq!(
        workstation_buffers_snapshot(app.world(), building),
        Some(expected_buffers.clone())
    );

    app.world_mut()
        .entity_mut(building)
        .insert(BelongsToSettlement(settlement_a));
    run_update_steps(&mut app, 1);

    assert_eq!(
        workstation_buffer_entities(app.world(), building),
        Some(buffer_entities)
    );
    assert_eq!(
        app.world()
            .get::<BelongsToSettlement>(buffer_entities.input()),
        Some(&BelongsToSettlement(settlement_a))
    );
    assert_eq!(
        app.world()
            .get::<BelongsToSettlement>(buffer_entities.output()),
        Some(&BelongsToSettlement(settlement_a))
    );
    assert_eq!(
        workstation_buffers_snapshot(app.world(), building),
        Some(expected_buffers)
    );
}

#[test]
fn workstation_buffer_materialization_without_settlement_is_strict_handler_safe() {
    let mut app = isolated_construction_app();
    let building = app
        .world_mut()
        .spawn((Building::from(building_kind("campfire")),))
        .id();

    // This focused regression intentionally exercises the no-settlement buffer
    // materialization path; the broader construction runtime invariants reject
    // unsettled buildings, so use a raw update while keeping the strict ECS
    // handler active.
    app.update();

    let buffer_entities = workstation_buffer_entities(app.world(), building).expect(
        "workstation buildings without settlement membership should still materialize buffers",
    );

    assert!(
        app.world()
            .get::<BelongsToSettlement>(buffer_entities.input())
            .is_none()
    );
    assert!(
        app.world()
            .get::<BelongsToSettlement>(buffer_entities.output())
            .is_none()
    );
    assert_eq!(
        app.world()
            .get::<WorkstationBufferOwner>(buffer_entities.input()),
        Some(&WorkstationBufferOwner(building))
    );
    assert_eq!(
        app.world()
            .get::<WorkstationBufferOwner>(buffer_entities.output()),
        Some(&WorkstationBufferOwner(building))
    );
}

#[test]
fn removing_settlement_from_workstation_building_clears_buffer_membership_without_despawning_buffers()
 {
    let mut app = isolated_construction_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(21), "Builders"))
        .id();
    let building = app
        .world_mut()
        .spawn((BuildingBundle::new(settlement, building_kind("campfire")),))
        .id();

    run_update_steps(&mut app, 1);

    let buffer_entities = workstation_buffer_entities(app.world(), building)
        .expect("settled workstation buildings should materialize buffer entities");
    assert!(
        app.world()
            .get::<BelongsToSettlement>(buffer_entities.input())
            .is_some()
    );
    assert!(
        app.world()
            .get::<BelongsToSettlement>(buffer_entities.output())
            .is_some()
    );

    app.world_mut()
        .entity_mut(building)
        .remove::<BelongsToSettlement>();

    // This focused regression intentionally exercises the membership-removal
    // observer in isolation; broader construction runtime invariants reject
    // unsettled buildings, so use a raw update while keeping the strict ECS
    // handler active.
    app.update();

    assert!(
        app.world()
            .get::<BelongsToSettlement>(buffer_entities.input())
            .is_none()
    );
    assert!(
        app.world()
            .get::<BelongsToSettlement>(buffer_entities.output())
            .is_none()
    );
    assert!(app.world().get_entity(buffer_entities.input()).is_ok());
    assert!(app.world().get_entity(buffer_entities.output()).is_ok());
}

#[test]
fn despawning_workstation_buildings_cleans_up_their_buffer_pair_under_strict_handler() {
    let mut app = isolated_construction_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(19), "Builders"))
        .id();

    let building = app
        .world_mut()
        .spawn((BuildingBundle::new(settlement, building_kind("campfire")),))
        .id();

    run_update_steps(&mut app, 1);

    let buffer_entities = workstation_buffer_entities(app.world(), building)
        .expect("campfire should materialize workstation buffers before owner despawn");

    app.world_mut().despawn(building);

    run_update_steps(&mut app, 1);

    assert!(app.world().get_entity(building).is_err());
    assert!(app.world().get_entity(buffer_entities.input()).is_err());
    assert!(app.world().get_entity(buffer_entities.output()).is_err());
}

#[test]
fn workstation_building_kind_churn_recreates_exactly_one_buffer_pair() {
    let mut app = isolated_construction_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(20), "Builders"))
        .id();

    let building = app
        .world_mut()
        .spawn((BuildingBundle::new(settlement, building_kind("hut")),))
        .id();

    run_update_steps(&mut app, 1);
    assert!(workstation_buffer_entities(app.world(), building).is_none());

    app.world_mut().entity_mut(building).insert(
        crate::gameplay::construction::prelude::Building::from(building_kind("campfire")),
    );
    run_update_steps(&mut app, 1);

    let first_pair = workstation_buffer_entities(app.world(), building)
        .expect("campfire should materialize workstation buffers after promotion from hut");
    assert_eq!(
        app.world().get::<Inventory>(first_pair.input()),
        Some(&Inventory::default())
    );
    assert_eq!(
        app.world().get::<Inventory>(first_pair.output()),
        Some(&Inventory::default())
    );

    app.world_mut().entity_mut(building).insert(
        crate::gameplay::construction::prelude::Building::from(building_kind("hut")),
    );
    run_update_steps(&mut app, 1);

    assert!(workstation_buffer_entities(app.world(), building).is_none());
    assert!(app.world().get_entity(first_pair.input()).is_err());
    assert!(app.world().get_entity(first_pair.output()).is_err());

    app.world_mut().entity_mut(building).insert(
        crate::gameplay::construction::prelude::Building::from(building_kind("campfire")),
    );
    run_update_steps(&mut app, 1);

    let second_pair = workstation_buffer_entities(app.world(), building)
        .expect("campfire should re-materialize exactly one workstation buffer pair");
    assert_ne!(second_pair, first_pair);
    assert_eq!(
        app.world()
            .get::<WorkstationBufferOwner>(second_pair.input()),
        Some(&WorkstationBufferOwner(building))
    );
    assert_eq!(
        app.world()
            .get::<WorkstationBufferOwner>(second_pair.output()),
        Some(&WorkstationBufferOwner(building))
    );

    let input_buffer_count = {
        let world = app.world_mut();
        let mut query = world.query::<&WorkstationStationStock>();
        query.iter(world).count()
    };
    let output_buffer_count = {
        let world = app.world_mut();
        let mut query = world.query::<&WorkstationOutputBuffer>();
        query.iter(world).count()
    };
    assert_eq!(input_buffer_count, 1);
    assert_eq!(output_buffer_count, 1);

    run_update_steps(&mut app, 2);

    assert_eq!(
        workstation_buffer_entities(app.world(), building),
        Some(second_pair)
    );
}

#[test]
fn construction_plugin_composes_runtime_subplugins() {
    let mut app = App::new();
    app.add_plugins(ConstructionPlugin);

    assert!(app.is_plugin_added::<ConstructionPlacementRuntimePlugin>());
    assert!(app.is_plugin_added::<ConstructionDefinitionMaterializationPlugin>());
    assert!(app.is_plugin_added::<ConstructionWorkstationBufferRuntimePlugin>());
    assert!(app.is_plugin_added::<ConstructionSiteRuntimePlugin>());
}

#[test]
fn isolated_construction_plugin_skips_placement_request_runtime() {
    let mut app = App::new();
    app.add_plugins(IsolatedConstructionPlugin);

    assert!(!app.is_plugin_added::<ConstructionPlacementRuntimePlugin>());
    assert!(app.is_plugin_added::<ConstructionDefinitionMaterializationPlugin>());
    assert!(app.is_plugin_added::<ConstructionWorkstationBufferRuntimePlugin>());
    assert!(app.is_plugin_added::<ConstructionSiteRuntimePlugin>());
}
