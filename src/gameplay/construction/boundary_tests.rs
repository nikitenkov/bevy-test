use super::*;
use crate::gameplay::testing::runtime::TestAppBuilder;

#[test]
fn construction_site_promotes_to_building_with_all_functional_components() {
    let mut app = isolated_construction_app();

    let settlement = app
        .world_mut()
        .spawn((SettlementBundle::new(
            SettlementId::new(1),
            "Test Settlement",
        ),))
        .id();
    let hut_id = BuildingContentId::from("hut");

    // 1. Spawn a bare ConstructionSite WITHOUT pre-seeding Inventory.
    // Use spawn_empty() and then insert only what's needed for the site logic,
    // but we'll include ConstructionSite which has requirements.
    // The goal is to see if it works when we don't MANUALLY add Inventory,
    // or if we remove it.
    let site = app
        .world_mut()
        .spawn((
            ConstructionSite,
            ConstructionTarget(hut_id.clone()),
            BelongsToSettlement(settlement),
        ))
        .id();

    // Initial sync to apply the capability set (including default Inventory)
    app.update();

    {
        let site_ref = app.world().entity(site);
        assert!(
            site_ref.contains::<Inventory>(),
            "Inventory should be auto-inserted by requirements or apply_construction_site_capability_set"
        );
        assert_eq!(
            site_ref.get::<ConstructionState>(),
            Some(&ConstructionState::Planned)
        );
    }

    // 2. Supply it.
    {
        let mut site_mut = app.world_mut().entity_mut(site);
        let mut inventory = site_mut.get_mut::<Inventory>().unwrap();
        inventory.add_stable(test_id("wood_logs"), 10);
    }

    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    {
        let site_ref = app.world().entity(site);
        assert_eq!(
            site_ref.get::<ConstructionState>(),
            Some(&ConstructionState::Supplied)
        );
    }

    // 3. Complete work.
    {
        let mut site_mut = app.world_mut().entity_mut(site);
        site_mut.insert(RemainingConstructionWork(0));
    }

    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    // 4. Assert full functional payload.
    let building_ref = app.world().entity(site);

    // Core markers
    assert!(
        building_ref.contains::<Building>(),
        "Should have Building marker"
    );
    assert_eq!(
        building_ref.get::<Building>().map(Building::content_id),
        Some(&hut_id)
    );
    assert!(
        !building_ref.contains::<ConstructionSite>(),
        "Should NOT have ConstructionSite marker"
    );

    // Functional capabilities matching HUT_DEFINITION
    // Hut has shelter and public storage, but no workstation.
    assert!(
        building_ref.contains::<ShelterCapacity>(),
        "Hut should have ShelterCapacity"
    );
    assert!(
        building_ref.contains::<PublicStorageCapacity>(),
        "Hut should have PublicStorageCapacity"
    );
    assert!(
        building_ref.contains::<Inventory>(),
        "Hut should have Inventory"
    );
    assert_eq!(
        building_ref.get::<StorageAccess>(),
        Some(&StorageAccess::Public)
    );
    assert!(
        building_ref.contains::<Enterable>(),
        "Hut should be Enterable"
    );

    // Negative assertions for workstation
    assert!(
        !building_ref.contains::<WorkstationCapacity>(),
        "Hut should NOT have WorkstationCapacity"
    );
    assert!(
        !building_ref.contains::<ActiveWorkstationWorkers>(),
        "Hut should NOT have ActiveWorkstationWorkers"
    );
    assert!(
        workstation_buffer_entities(app.world(), site).is_none(),
        "Hut should NOT have workstation buffer entities"
    );
}

#[test]
fn tent_construction_site_promotes_to_shelter_building_with_authored_payloads() {
    let mut app = isolated_construction_app();

    let settlement = app
        .world_mut()
        .spawn((SettlementBundle::new(
            SettlementId::new(21),
            "Test Settlement",
        ),))
        .id();
    let tent_id = BuildingContentId::from("tent");

    let site = app
        .world_mut()
        .spawn((
            ConstructionSite,
            ConstructionTarget(tent_id.clone()),
            BelongsToSettlement(settlement),
        ))
        .id();

    app.update();

    {
        let site_ref = app.world().entity(site);
        assert!(
            site_ref.contains::<Inventory>(),
            "Tent site should auto-materialize inventory"
        );
        assert_eq!(
            site_ref.get::<ConstructionState>(),
            Some(&ConstructionState::Planned)
        );
    }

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
    assert!(building_ref.contains::<Building>());
    assert_eq!(
        building_ref.get::<Building>().map(Building::content_id),
        Some(&tent_id)
    );
    assert!(!building_ref.contains::<ConstructionSite>());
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
    assert!(building_ref.contains::<Inventory>());
    assert_eq!(
        building_ref.get::<StorageAccess>(),
        Some(&StorageAccess::Public)
    );
    assert!(building_ref.contains::<Enterable>());
    assert!(!building_ref.contains::<WorkstationCapacity>());
    assert!(!building_ref.contains::<ActiveWorkstationWorkers>());
    assert!(workstation_buffer_entities(app.world(), site).is_none());
}

#[test]
fn construction_promotion_handles_missing_inventory_gracefully_via_fallback() {
    let mut app = isolated_construction_app();
    let storage_hut_id = BuildingContentId::from("storage_hut");

    // We test the observer fallback directly by spawning a Building with a resolved content id
    // but without an explicit Inventory. Bevy's requirement system will add an Inventory,
    // but we want to ensure our observers don't crash and correctly use what's available
    // (or the default) when they run.
    let building = app
        .world_mut()
        .spawn((Building::from(storage_hut_id.clone()),))
        .id();

    app.update();

    let building_ref = app.world().entity(building);
    assert_eq!(
        building_ref.get::<Building>().map(Building::content_id),
        Some(&storage_hut_id)
    );
    assert!(
        building_ref.contains::<Inventory>(),
        "Inventory should be present (via requirements or fallback)"
    );
    assert_eq!(
        building_ref.get::<PublicStorageCapacity>(),
        Some(&PublicStorageCapacity(80))
    );
    assert_eq!(
        building_ref.get::<StorageAccess>(),
        Some(&StorageAccess::Public)
    );
}

#[test]
fn campfire_promotion_payload_verification() {
    let mut app = isolated_construction_app();

    let settlement = app
        .world_mut()
        .spawn((SettlementBundle::new(
            SettlementId::new(3),
            "Test Settlement",
        ),))
        .id();
    let campfire_id = BuildingContentId::from("campfire");

    let site = app
        .world_mut()
        .spawn((
            ConstructionSite,
            ConstructionTarget(campfire_id.clone()),
            BelongsToSettlement(settlement),
        ))
        .id();

    app.update();

    {
        let mut site_mut = app.world_mut().entity_mut(site);
        site_mut
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("sticks"), 12);
        site_mut
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("stone"), 8);
        site_mut.insert(RemainingConstructionWork(0));
    }

    run_fixed_steps(&mut app, 1, TestAppBuilder::TEST_FIXED_TIMESTEP);

    let building_ref = app.world().entity(site);
    assert_eq!(
        building_ref.get::<Building>().map(Building::content_id),
        Some(&campfire_id)
    );
    // Campfire has workstation, but no shelter or public storage.
    assert!(
        building_ref.contains::<WorkstationCapacity>(),
        "Campfire should have WorkstationCapacity"
    );
    assert!(building_ref.contains::<ActiveWorkstationWorkers>());
    assert!(workstation_buffer_entities(app.world(), site).is_some());
    assert!(building_ref.get::<AllowedWorkstationRoutes>().is_some());

    assert!(!building_ref.contains::<ShelterCapacity>());
    assert!(!building_ref.contains::<PublicStorageCapacity>());
    assert!(!building_ref.contains::<Enterable>());
}
