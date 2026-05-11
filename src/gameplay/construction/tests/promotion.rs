use super::test_fixtures::inventory_with;
use super::*;
use crate::gameplay::construction::components::RestSpotDefinitions;

fn run_site_promotion(
    app: &mut App,
    entity: Entity,
    kind: BuildingContentId,
    health: Option<Health>,
    inventory: Inventory,
) -> Result<(), ConstructionRuntimeError> {
    let construction_catalog = app.world().resource::<ConstructionCatalog>().clone();
    let capability_registry = BuildingCapabilityRegistry::with_builtin_handlers();
    let mut system_state = SystemState::<Commands>::new(app.world_mut());
    let mut commands = system_state.get_mut(app.world_mut());
    let result = promote_construction_site(
        &mut commands,
        &construction_catalog,
        &capability_registry,
        entity,
        kind,
        health,
        &inventory,
    );
    system_state.apply(app.world_mut());
    app.world_mut().flush();
    result
}

fn completed_site_components(kind: BuildingContentId, inventory: Inventory) -> impl Bundle {
    (
        ConstructionSite,
        ConstructionTarget(kind),
        ConstructionState::Completed,
        ConstructionMaterialRequirements::new(Vec::<MaterialCost>::new()),
        RemainingConstructionWork(0),
        ActiveBuilderLimit(1),
        ActiveBuilders(0),
        inventory,
        StorageAccess::CommittedDestination,
    )
}

#[test]
fn promotion_to_public_storage_building_clears_construction_materials_from_inventory() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(ConstructionPlugin);
    let settlement = app.world_mut().spawn_empty().id();
    let site_inventory = inventory_with(&[(test_id("sticks"), 12)]);
    let entity = app
        .world_mut()
        .spawn((
            completed_site_components(BuildingContentId::from("tent"), site_inventory.clone()),
            BelongsToSettlement(settlement),
        ))
        .id();

    run_site_promotion(
        &mut app,
        entity,
        BuildingContentId::from("tent"),
        None,
        site_inventory,
    )
    .expect("known construction targets should promote successfully");

    let entity_ref = app.world().entity(entity);
    assert!(entity_ref.contains::<Building>());
    assert_eq!(
        entity_ref.get::<Inventory>(),
        Some(&Inventory::default()),
        "construction materials must not carry over into the finished building's inventory"
    );
}

#[test]
fn promotion_to_public_storage_building_preserves_health_and_membership() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(ConstructionPlugin);
    let settlement = app.world_mut().spawn_empty().id();
    let site_inventory = inventory_with(&[(test_id("sticks"), 9)]);
    let entity = app
        .world_mut()
        .spawn((
            completed_site_components(
                BuildingContentId::from("storage_hut"),
                site_inventory.clone(),
            ),
            BelongsToSettlement(settlement),
            Health {
                current: 85.0,
                max: 120.0,
            },
        ))
        .id();

    run_site_promotion(
        &mut app,
        entity,
        BuildingContentId::from("storage_hut"),
        Some(Health {
            current: 85.0,
            max: 120.0,
        }),
        site_inventory,
    )
    .expect("known construction targets should promote successfully");

    let entity_ref = app.world().entity(entity);
    assert!(entity_ref.contains::<Building>());
    assert_eq!(
        entity_ref.get::<Building>().map(Building::content_id),
        Some(&BuildingContentId::from("storage_hut"))
    );
    assert!(!entity_ref.contains::<ConstructionSite>());
    assert!(!entity_ref.contains::<ConstructionState>());
    assert_eq!(
        entity_ref.get::<Health>(),
        Some(&Health {
            current: 85.0,
            max: 120.0,
        })
    );
    assert_eq!(entity_ref.get::<Inventory>(), Some(&Inventory::default()));
    assert_eq!(
        entity_ref.get::<StorageAccess>(),
        Some(&StorageAccess::Public)
    );
    assert_eq!(
        entity_ref.get::<PublicStorageCapacity>(),
        Some(&PublicStorageCapacity(80))
    );
    assert_eq!(
        entity_ref.get::<BelongsToSettlement>(),
        Some(&BelongsToSettlement(settlement))
    );
}

#[test]
fn promotion_to_workstation_building_drops_site_inventory_and_starts_empty_buffers() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(ConstructionPlugin);
    let settlement = app.world_mut().spawn_empty().id();
    let carried_inventory = inventory_with(&[(test_id("sticks"), 4)]);
    let entity = app
        .world_mut()
        .spawn((
            completed_site_components(
                BuildingContentId::from("campfire"),
                carried_inventory.clone(),
            ),
            BelongsToSettlement(settlement),
            Health {
                current: 50.0,
                max: 60.0,
            },
        ))
        .id();

    run_site_promotion(
        &mut app,
        entity,
        BuildingContentId::from("campfire"),
        Some(Health {
            current: 50.0,
            max: 60.0,
        }),
        carried_inventory,
    )
    .expect("known construction targets should promote successfully");

    let entity_ref = app.world().entity(entity);
    assert!(entity_ref.contains::<Building>());
    assert_eq!(
        entity_ref.get::<Building>().map(Building::content_id),
        Some(&BuildingContentId::from("campfire"))
    );
    assert!(!entity_ref.contains::<ConstructionSite>());
    assert!(!entity_ref.contains::<ConstructionState>());
    assert_eq!(
        entity_ref.get::<Health>(),
        Some(&Health {
            current: 50.0,
            max: 60.0,
        })
    );
    assert!(entity_ref.get::<Inventory>().is_none());
    assert!(entity_ref.get::<StorageAccess>().is_none());
    assert_eq!(
        entity_ref.get::<BelongsToSettlement>(),
        Some(&BelongsToSettlement(settlement))
    );
    assert_eq!(
        entity_ref.get::<WorkstationCapacity>(),
        Some(&WorkstationCapacity {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 6,
            output_buffer_capacity: 4,
        })
    );
    assert_eq!(
        workstation_buffers_snapshot(app.world(), entity),
        Some(WorkstationBuffers::default())
    );
    let buffer_entities = workstation_buffer_entities(app.world(), entity).unwrap();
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
    let workbench_entities = workstation_workbench_entities(app.world(), entity)
        .expect("promoted workstation should own workbench entities");
    assert_eq!(workbench_entities.len(), 1);
    let workbench = workbench_entities.as_slice()[0];
    assert_eq!(
        app.world().get::<WorkstationWorkbenchOwner>(workbench),
        Some(&WorkstationWorkbenchOwner(entity))
    );
    assert_eq!(
        app.world().get::<BelongsToSettlement>(workbench),
        Some(&BelongsToSettlement(settlement))
    );
}

#[test]
fn promotion_returns_lookup_error_for_unknown_building_ids() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    let entity = app.world_mut().spawn_empty().id();
    let construction_catalog = test_construction_catalog();
    let capability_registry = BuildingCapabilityRegistry::with_builtin_handlers();
    let missing = BuildingContentId::from("bogus_building");
    let inventory = Inventory::default();
    let mut system_state = SystemState::<Commands>::new(app.world_mut());
    let mut commands = system_state.get_mut(app.world_mut());

    let error = promote_construction_site(
        &mut commands,
        &construction_catalog,
        &capability_registry,
        entity,
        missing.clone(),
        None,
        &inventory,
    )
    .unwrap_err();

    assert_eq!(
        error,
        ConstructionRuntimeError::Lookup(ConstructionLookupError::MissingBuildingData {
            content_id: missing,
        })
    );
}

#[test]
fn promotion_materializes_authored_rest_spot_definitions_for_shelters() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(ConstructionPlugin);
    insert_authored_test_construction_catalog(
        app.world_mut(),
        [
            AuthoredConstructionDefinitionBuilder::new("rest_spot_hut", "Rest Spot Hut")
                .with_placeholder_family("rest_spot_hut")
                .with_enterable()
                .with_capability(authored_capability_with_payload(
                    "shelter",
                    "(occupant_capacity: 4, household_capacity: 1)",
                ))
                .with_rest_spots(&[1.25])
                .with_material_cost("sticks", 12)
                .build(),
        ],
    );
    let settlement = app.world_mut().spawn_empty().id();
    let site_inventory = inventory_with(&[(test_id("sticks"), 12)]);
    let entity = app
        .world_mut()
        .spawn((
            completed_site_components(
                BuildingContentId::from("rest_spot_hut"),
                site_inventory.clone(),
            ),
            BelongsToSettlement(settlement),
        ))
        .id();

    run_site_promotion(
        &mut app,
        entity,
        BuildingContentId::from("rest_spot_hut"),
        None,
        site_inventory,
    )
    .expect("known construction targets should promote successfully");

    let entity_ref = app.world().entity(entity);
    let rest_spots = entity_ref
        .get::<RestSpotDefinitions>()
        .expect("promotion should materialize authored rest spots");
    assert_eq!(rest_spots.len(), 1);
    assert_eq!(
        rest_spots.get(0).map(|spot| spot.quality_multiplier),
        Some(1.25)
    );
}
