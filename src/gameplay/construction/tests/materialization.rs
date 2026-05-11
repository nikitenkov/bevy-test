use super::test_fixtures::inventory_with;
use super::*;
use crate::gameplay::construction::components::RestQuality;

fn materialize_building_on_insert(
    world: &mut World,
    entity: Entity,
    kind: BuildingContentId,
    health: Option<Health>,
    inventory: Option<Inventory>,
    workstation_buffers: Option<WorkstationBuffers>,
) {
    install_building_materialization_test_runtime(world);
    install_workstation_buffer_test_runtime(world);

    let mut entity_mut = world.entity_mut(entity);
    if let Some(health) = health {
        entity_mut.insert(health);
    }
    if let Some(inventory) = inventory {
        entity_mut.insert(inventory);
    }
    if let Some(workstation_buffers) = workstation_buffers {
        entity_mut.insert(InitialWorkstationBuffers(workstation_buffers));
    }
    entity_mut.insert(Building::from(kind));
    world.flush();
}

fn materialize_building_on_replace(world: &mut World, entity: Entity, kind: BuildingContentId) {
    install_workstation_buffer_test_runtime(world);
    world.entity_mut(entity).insert(Building::from(kind));
    world.flush();
}

fn materialize_construction_site_on_insert(
    world: &mut World,
    entity: Entity,
    kind: BuildingContentId,
    health: Option<Health>,
    inventory: Option<Inventory>,
) {
    install_construction_site_materialization_test_runtime(world);

    let mut entity_mut = world.entity_mut(entity);
    if let Some(health) = health {
        entity_mut.insert(health);
    }
    if let Some(inventory) = inventory {
        entity_mut.insert(inventory);
    }
    entity_mut.insert((ConstructionSite, ConstructionTarget(kind)));
    world.flush();
}

fn materialize_construction_site_on_replace(
    world: &mut World,
    entity: Entity,
    kind: BuildingContentId,
) {
    world.entity_mut(entity).insert(ConstructionTarget(kind));
    world.flush();
}

fn assert_shelter_storage_building_materialization(
    kind: BuildingContentId,
    max_health: f32,
    shelter: ShelterCapacity,
    storage: PublicStorageCapacity,
) {
    let mut world = World::new();
    let stored_inventory = inventory_with(&[(test_id("sticks"), 3)]);
    let entity = world
        .spawn((
            WorkstationCapacity {
                worker_slots: 9,
                workbench_slots: 9,
                input_buffer_capacity: 9,
                output_buffer_capacity: 9,
            },
            ActiveWorkstationWorkers(2),
            AllowedWorkstationRoutes::new(vec![WorkstationRouteId::from("cooking")]),
        ))
        .id();
    install_workstation_buffer_entities(&mut world, entity, None, WorkstationBuffers::default());

    materialize_building_on_insert(
        &mut world,
        entity,
        kind,
        None,
        Some(stored_inventory.clone()),
        None,
    );

    let entity_ref = world.entity(entity);
    assert_eq!(entity_ref.get::<Health>(), Some(&Health::new(max_health)));
    assert_eq!(entity_ref.get::<ShelterCapacity>(), Some(&shelter));
    assert!(!entity_ref.contains::<RestQuality>());
    assert_eq!(entity_ref.get::<PublicStorageCapacity>(), Some(&storage));
    assert_eq!(entity_ref.get::<Inventory>(), Some(&stored_inventory));
    assert_eq!(
        entity_ref.get::<StorageAccess>(),
        Some(&StorageAccess::Public)
    );
    assert!(entity_ref.contains::<Enterable>());
    assert!(!entity_ref.contains::<WorkstationCapacity>());
    assert!(!entity_ref.contains::<ActiveWorkstationWorkers>());
    assert!(!entity_ref.contains::<AllowedWorkstationRoutes>());
}

#[test]
fn materializing_hut_building_applies_shelter_storage_entry_and_no_workstation() {
    assert_shelter_storage_building_materialization(
        BuildingContentId::from("hut"),
        80.0,
        ShelterCapacity {
            occupant_capacity: 4,
            household_capacity: 1,
        },
        PublicStorageCapacity(16),
    );
}

#[test]
fn materializing_tent_building_applies_shelter_storage_entry_and_no_workstation() {
    assert_shelter_storage_building_materialization(
        BuildingContentId::from("tent"),
        60.0,
        ShelterCapacity {
            occupant_capacity: 3,
            household_capacity: 1,
        },
        PublicStorageCapacity(8),
    );
}

#[test]
fn materializing_storage_hut_building_keeps_storage_and_removes_shelter_workstation_and_entry() {
    let mut world = World::new();
    let stored_inventory = inventory_with(&[(test_id("stone"), 5)]);
    let entity = world
        .spawn((
            ShelterCapacity {
                occupant_capacity: 4,
                household_capacity: 1,
            },
            RestQuality { multiplier: 2.0 },
            WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: 6,
                output_buffer_capacity: 4,
            },
            ActiveWorkstationWorkers(1),
            AllowedWorkstationRoutes::new(vec![WorkstationRouteId::from("cooking")]),
            Enterable,
        ))
        .id();
    install_workstation_buffer_entities(&mut world, entity, None, WorkstationBuffers::default());

    materialize_building_on_insert(
        &mut world,
        entity,
        BuildingContentId::from("storage_hut"),
        Some(Health {
            current: 90.0,
            max: 100.0,
        }),
        Some(stored_inventory.clone()),
        None,
    );

    let entity_ref = world.entity(entity);
    assert_eq!(
        entity_ref.get::<Health>(),
        Some(&Health {
            current: 110.0,
            max: 120.0,
        })
    );
    assert_eq!(
        entity_ref.get::<PublicStorageCapacity>(),
        Some(&PublicStorageCapacity(80))
    );
    assert_eq!(entity_ref.get::<Inventory>(), Some(&stored_inventory));
    assert_eq!(
        entity_ref.get::<StorageAccess>(),
        Some(&StorageAccess::Public)
    );
    assert!(!entity_ref.contains::<ShelterCapacity>());
    assert!(!entity_ref.contains::<RestQuality>());
    assert!(!entity_ref.contains::<WorkstationCapacity>());
    assert!(!entity_ref.contains::<ActiveWorkstationWorkers>());
    assert!(!entity_ref.contains::<AllowedWorkstationRoutes>());
    assert!(!entity_ref.contains::<Enterable>());
}

fn assert_workstation_building_materialization(
    kind: BuildingContentId,
    max_health: f32,
    capacity: WorkstationCapacity,
    route: &str,
    enterable: bool,
) {
    let mut world = World::new();
    let mut workstation_buffers = WorkstationBuffers::default();
    workstation_buffers
        .input_mut()
        .add_stable(test_id("sticks"), 2);
    let entity = world
        .spawn((
            ShelterCapacity {
                occupant_capacity: 4,
                household_capacity: 1,
            },
            RestQuality { multiplier: 2.0 },
            PublicStorageCapacity(16),
            Inventory::default(),
            StorageAccess::Public,
            Enterable,
        ))
        .id();

    materialize_building_on_insert(
        &mut world,
        entity,
        kind,
        None,
        None,
        Some(workstation_buffers),
    );

    let entity_ref = world.entity(entity);
    assert_eq!(entity_ref.get::<Health>(), Some(&Health::new(max_health)));
    assert_eq!(entity_ref.get::<WorkstationCapacity>(), Some(&capacity));
    assert_eq!(
        entity_ref.get::<ActiveWorkstationWorkers>(),
        Some(&ActiveWorkstationWorkers(0))
    );
    let recipe_routes = entity_ref.get::<AllowedWorkstationRoutes>().unwrap();
    assert!(recipe_routes.contains(&WorkstationRouteId::from(route)));
    assert!(!entity_ref.contains::<ShelterCapacity>());
    assert!(!entity_ref.contains::<RestQuality>());
    assert!(!entity_ref.contains::<PublicStorageCapacity>());
    assert!(!entity_ref.contains::<Inventory>());
    assert!(!entity_ref.contains::<StorageAccess>());
    assert_eq!(entity_ref.contains::<Enterable>(), enterable);

    let workbench_entities = workstation_workbench_entities(&world, entity)
        .expect("workstation should materialize workbenches");
    assert_eq!(
        workbench_entities.len(),
        usize::from(capacity.workbench_slots)
    );
    for (slot, workbench) in workbench_entities.iter().enumerate() {
        assert_eq!(
            world.get::<WorkstationWorkbenchOwner>(workbench),
            Some(&WorkstationWorkbenchOwner(entity))
        );
        assert_eq!(
            world.get::<WorkstationWorkbenchSlot>(workbench),
            Some(&WorkstationWorkbenchSlot(slot as u8))
        );
        assert_eq!(
            world.get::<StorageAccess>(workbench),
            Some(&workstation_workbench_storage_access())
        );
        assert_eq!(
            world
                .get::<Inventory>(workbench)
                .map(Inventory::total_amount),
            Some(0)
        );
        assert!(
            world
                .get::<crate::gameplay::construction::workstation::UnattendedRecipeProcess>(
                    workbench
                )
                .is_none()
        );
    }
}

#[test]
fn materializing_campfire_building_applies_workstation_bits() {
    assert_workstation_building_materialization(
        BuildingContentId::from("campfire"),
        60.0,
        WorkstationCapacity {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 6,
            output_buffer_capacity: 4,
        },
        "cooking",
        false,
    );
}

#[test]
fn materializing_drying_rack_building_applies_workstation_bits() {
    assert_workstation_building_materialization(
        BuildingContentId::from("drying_rack"),
        70.0,
        WorkstationCapacity {
            worker_slots: 1,
            workbench_slots: 6,
            input_buffer_capacity: 6,
            output_buffer_capacity: 4,
        },
        "food_preservation",
        false,
    );
}

#[test]
fn materializing_content_only_authored_building_applies_data_defined_capabilities() {
    let mut world = World::new();
    let kiln_id = BuildingContentId::from("kiln");
    insert_authored_test_construction_catalog(&mut world, [authored_content_only_building("kiln")]);
    let entity = world.spawn_empty().id();

    materialize_building_on_insert(&mut world, entity, kiln_id.clone(), None, None, None);

    let entity_ref = world.entity(entity);
    assert_eq!(
        entity_ref.get::<Building>().map(Building::content_id),
        Some(&kiln_id)
    );
    assert_eq!(entity_ref.get::<Health>(), Some(&Health::new(110.0)));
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
        entity_ref.get::<ActiveWorkstationWorkers>(),
        Some(&ActiveWorkstationWorkers(0))
    );
    assert!(entity_ref.contains::<Enterable>());
    let routes = entity_ref.get::<AllowedWorkstationRoutes>().unwrap();
    assert!(routes.contains(&WorkstationRouteId::from("primitive_crafting")));
}

#[test]
fn materializing_authored_building_applies_explicit_workbench_slots() {
    let mut world = World::new();
    insert_authored_test_construction_catalog(
        &mut world,
        [
            AuthoredConstructionDefinitionBuilder::new("bench_forge", "Bench Forge")
                .with_placeholder_family("bench_forge")
                .with_capability(authored_workstation_capability_with_workbench_slots(
                    &["primitive_crafting"],
                    3,
                ))
                .build(),
        ],
    );
    let entity = world.spawn_empty().id();

    materialize_building_on_insert(
        &mut world,
        entity,
        BuildingContentId::from("bench_forge"),
        None,
        None,
        None,
    );

    assert_eq!(
        world.entity(entity).get::<WorkstationCapacity>(),
        Some(&WorkstationCapacity {
            worker_slots: 1,
            workbench_slots: 3,
            input_buffer_capacity: 6,
            output_buffer_capacity: 4,
        })
    );
}

#[test]
fn materializing_crafters_hut_building_applies_workstation_bits_and_entry() {
    assert_workstation_building_materialization(
        BuildingContentId::from("crafters_hut"),
        140.0,
        WorkstationCapacity {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 8,
            output_buffer_capacity: 4,
        },
        "primitive_crafting",
        true,
    );
}

#[test]
fn replacing_building_kind_re_materializes_definition_and_cleans_up_old_capabilities() {
    let mut world = World::new();
    let stored_inventory = inventory_with(&[(test_id("sticks"), 3)]);
    let entity = world.spawn_empty().id();

    materialize_building_on_insert(
        &mut world,
        entity,
        BuildingContentId::from("hut"),
        Some(Health {
            current: 55.0,
            max: 80.0,
        }),
        Some(stored_inventory),
        None,
    );

    materialize_building_on_replace(&mut world, entity, BuildingContentId::from("campfire"));

    let entity_ref = world.entity(entity);
    assert_eq!(
        entity_ref.get::<Health>(),
        Some(&Health {
            current: 35.0,
            max: 60.0,
        })
    );
    assert!(!entity_ref.contains::<ShelterCapacity>());
    assert!(!entity_ref.contains::<PublicStorageCapacity>());
    assert!(!entity_ref.contains::<Inventory>());
    assert!(!entity_ref.contains::<StorageAccess>());
    assert!(!entity_ref.contains::<Enterable>());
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
        entity_ref.get::<ActiveWorkstationWorkers>(),
        Some(&ActiveWorkstationWorkers(0))
    );
    let recipe_routes = entity_ref.get::<AllowedWorkstationRoutes>().unwrap();
    assert!(recipe_routes.contains(&WorkstationRouteId::from("cooking")));
}

#[test]
fn materializing_construction_site_applies_runtime_components_and_clears_workstation_bits() {
    let mut world = World::new();
    let entity = world.spawn_empty().id();
    world.entity_mut(entity).insert((
        WorkstationCapacity {
            worker_slots: 1,
            workbench_slots: 1,
            input_buffer_capacity: 6,
            output_buffer_capacity: 4,
        },
        ActiveWorkstationWorkers(1),
        AllowedWorkstationRoutes::new(vec![WorkstationRouteId::from("cooking")]),
        Enterable,
    ));

    materialize_construction_site_on_insert(
        &mut world,
        entity,
        BuildingContentId::from("campfire"),
        Some(Health {
            current: 45.0,
            max: 50.0,
        }),
        None,
    );

    let entity_ref = world.entity(entity);
    assert_eq!(
        entity_ref.get::<Health>(),
        Some(&Health {
            current: 55.0,
            max: 60.0,
        })
    );
    assert_eq!(
        entity_ref.get::<ConstructionState>(),
        Some(&ConstructionState::Planned)
    );
    assert_eq!(
        entity_ref.get::<ConstructionMaterialRequirements>(),
        Some(&building_requirements(&BuildingContentId::from("campfire")))
    );
    assert_eq!(
        entity_ref.get::<RemainingConstructionWork>(),
        Some(&RemainingConstructionWork(35))
    );
    assert_eq!(
        entity_ref.get::<ActiveBuilderLimit>(),
        Some(&ActiveBuilderLimit(1))
    );
    assert_eq!(entity_ref.get::<ActiveBuilders>(), Some(&ActiveBuilders(0)));
    assert_eq!(entity_ref.get::<Inventory>(), Some(&Inventory::default()));
    assert_eq!(
        entity_ref.get::<StorageAccess>(),
        Some(&StorageAccess::CommittedDestination)
    );
    assert!(!entity_ref.contains::<WorkstationCapacity>());
    assert!(!entity_ref.contains::<ActiveWorkstationWorkers>());
    assert!(!entity_ref.contains::<AllowedWorkstationRoutes>());
    assert!(!entity_ref.contains::<Enterable>());
}

#[test]
fn materializing_tent_construction_site_applies_runtime_components_for_authored_shelter_work() {
    let mut world = World::new();
    let entity = world.spawn_empty().id();
    world.entity_mut(entity).insert((
        ShelterCapacity {
            occupant_capacity: 9,
            household_capacity: 2,
        },
        PublicStorageCapacity(99),
        Inventory::default(),
        StorageAccess::Public,
        Enterable,
    ));

    materialize_construction_site_on_insert(
        &mut world,
        entity,
        BuildingContentId::from("tent"),
        Some(Health {
            current: 30.0,
            max: 40.0,
        }),
        Some(inventory_with(&[(test_id("sticks"), 4)])),
    );

    let entity_ref = world.entity(entity);
    assert_eq!(
        entity_ref.get::<Health>(),
        Some(&Health {
            current: 50.0,
            max: 60.0,
        })
    );
    assert_eq!(
        entity_ref.get::<ConstructionState>(),
        Some(&ConstructionState::Planned)
    );
    assert_eq!(
        entity_ref.get::<ConstructionMaterialRequirements>(),
        Some(&building_requirements(&BuildingContentId::from("tent")))
    );
    assert_eq!(
        entity_ref.get::<RemainingConstructionWork>(),
        Some(&RemainingConstructionWork(45))
    );
    assert_eq!(
        entity_ref.get::<ActiveBuilderLimit>(),
        Some(&ActiveBuilderLimit(2))
    );
    assert_eq!(entity_ref.get::<ActiveBuilders>(), Some(&ActiveBuilders(0)));
    assert_eq!(entity_ref.get::<Inventory>(), Some(&Inventory::default()));
    assert_eq!(
        entity_ref.get::<StorageAccess>(),
        Some(&StorageAccess::CommittedDestination)
    );
    assert!(!entity_ref.contains::<ShelterCapacity>());
    assert!(!entity_ref.contains::<PublicStorageCapacity>());
    assert!(!entity_ref.contains::<Enterable>());
    assert!(!entity_ref.contains::<WorkstationCapacity>());
}

#[test]
fn replacing_construction_target_re_materializes_site_definition_and_resets_inventory() {
    let mut world = World::new();
    let previous_inventory = inventory_with(&[(test_id("sticks"), 7)]);
    let entity = world.spawn_empty().id();

    materialize_construction_site_on_insert(
        &mut world,
        entity,
        BuildingContentId::from("campfire"),
        Some(Health {
            current: 50.0,
            max: 60.0,
        }),
        Some(previous_inventory),
    );
    world
        .entity_mut(entity)
        .insert(ActiveBuilders(1))
        .insert(RemainingConstructionWork(0));
    world.flush();

    materialize_construction_site_on_replace(&mut world, entity, BuildingContentId::from("hut"));

    let entity_ref = world.entity(entity);
    let construction_catalog = test_construction_catalog();
    let expected_requirements = construction_catalog
        .material_requirements_for_id(&BuildingContentId::from("hut"))
        .unwrap();
    assert_eq!(
        entity_ref.get::<Health>(),
        Some(&Health {
            current: 70.0,
            max: 80.0,
        })
    );
    assert_eq!(
        entity_ref.get::<ConstructionState>(),
        Some(&ConstructionState::Planned)
    );
    assert_eq!(
        entity_ref.get::<ConstructionMaterialRequirements>(),
        Some(&expected_requirements)
    );
    assert_eq!(
        entity_ref.get::<RemainingConstructionWork>(),
        Some(&RemainingConstructionWork(60))
    );
    assert_eq!(
        entity_ref.get::<ActiveBuilderLimit>(),
        Some(&ActiveBuilderLimit(2))
    );
    assert_eq!(entity_ref.get::<ActiveBuilders>(), Some(&ActiveBuilders(0)));
    assert_eq!(entity_ref.get::<Inventory>(), Some(&Inventory::default()));
    assert_eq!(
        entity_ref.get::<StorageAccess>(),
        Some(&StorageAccess::CommittedDestination)
    );
}

#[test]
fn replacing_building_kind_with_unknown_content_records_issue_and_clears_managed_components() {
    let mut world = World::new();
    let entity = world.spawn_empty().id();

    materialize_building_on_insert(
        &mut world,
        entity,
        BuildingContentId::from("storage_hut"),
        None,
        Some(inventory_with(&[(test_id("stone"), 5)])),
        None,
    );
    materialize_building_on_replace(
        &mut world,
        entity,
        BuildingContentId::from("bogus_building"),
    );

    let entity_ref = world.entity(entity);
    assert_eq!(
        entity_ref
            .get::<ConstructionRuntimeIssues>()
            .and_then(|issues| {
                issues.get(ConstructionRuntimeIssuePhase::BuildingMaterialization)
            }),
        Some(&ConstructionRuntimeError::Lookup(
            ConstructionLookupError::MissingBuildingData {
                content_id: BuildingContentId::from("bogus_building"),
            },
        ))
    );
    assert!(!entity_ref.contains::<ShelterCapacity>());
    assert!(!entity_ref.contains::<PublicStorageCapacity>());
    assert!(!entity_ref.contains::<Inventory>());
    assert!(!entity_ref.contains::<StorageAccess>());
    assert!(!entity_ref.contains::<WorkstationCapacity>());
    assert!(!entity_ref.contains::<ActiveWorkstationWorkers>());
    assert!(!entity_ref.contains::<AllowedWorkstationRoutes>());
    assert!(!entity_ref.contains::<Enterable>());
}

#[test]
fn replacing_construction_target_with_unknown_content_records_issue_and_clears_site_state() {
    let mut world = World::new();
    let entity = world.spawn_empty().id();

    materialize_construction_site_on_insert(
        &mut world,
        entity,
        BuildingContentId::from("campfire"),
        None,
        None,
    );
    materialize_construction_site_on_replace(
        &mut world,
        entity,
        BuildingContentId::from("bogus_building"),
    );

    let entity_ref = world.entity(entity);
    assert_eq!(
        entity_ref
            .get::<ConstructionRuntimeIssues>()
            .and_then(|issues| issues.get(ConstructionRuntimeIssuePhase::SiteMaterialization)),
        Some(&ConstructionRuntimeError::Lookup(
            ConstructionLookupError::MissingBuildingData {
                content_id: BuildingContentId::from("bogus_building"),
            },
        ))
    );
    assert!(!entity_ref.contains::<ConstructionState>());
    assert!(!entity_ref.contains::<ConstructionMaterialRequirements>());
    assert!(!entity_ref.contains::<RemainingConstructionWork>());
    assert!(!entity_ref.contains::<ActiveBuilderLimit>());
    assert!(!entity_ref.contains::<ActiveBuilders>());
    assert!(!entity_ref.contains::<Inventory>());
    assert!(!entity_ref.contains::<StorageAccess>());
    assert!(!entity_ref.contains::<WorkstationCapacity>());
    assert!(!entity_ref.contains::<ActiveWorkstationWorkers>());
    assert!(!entity_ref.contains::<AllowedWorkstationRoutes>());
    assert!(!entity_ref.contains::<InitialWorkstationBuffers>());
}
