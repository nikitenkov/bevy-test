use super::*;
use crate::gameplay::construction::workstation::UnattendedRecipeProcess;
use crate::gameplay::crafting::{CRAFT_STONE_AXE, DRY_FISH};

fn campfire_capacity() -> WorkstationCapacity {
    WorkstationCapacity {
        worker_slots: 1,
        workbench_slots: 1,
        input_buffer_capacity: 6,
        output_buffer_capacity: 4,
    }
}

#[test]
fn workstation_capacity_insertion_ensures_buffers_and_consumes_initial_payload_once() {
    let mut world = World::new();
    install_workstation_buffer_test_runtime(&mut world);
    let settlement = world.spawn_empty().id();
    let mut initial_buffers = WorkstationBuffers::default();
    initial_buffers.input_mut().add_stable(test_id("sticks"), 2);
    let building = world
        .spawn((
            Building::from(BuildingContentId::from("campfire")),
            BelongsToSettlement(settlement),
            InitialWorkstationBuffers(initial_buffers.clone()),
        ))
        .id();

    world.entity_mut(building).insert(campfire_capacity());
    world.flush();

    let buffer_entities = workstation_buffer_entities(&world, building).unwrap();
    assert_eq!(
        workstation_buffers_snapshot(&world, building),
        Some(initial_buffers.clone())
    );
    assert_eq!(
        world.get::<BelongsToSettlement>(buffer_entities.input()),
        Some(&BelongsToSettlement(settlement))
    );
    assert_eq!(
        world.get::<BelongsToSettlement>(buffer_entities.output()),
        Some(&BelongsToSettlement(settlement))
    );
    assert!(world.get::<InitialWorkstationBuffers>(building).is_none());

    {
        let mut input = world.entity_mut(buffer_entities.input());
        input
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(test_id("stone"), 1);
    }
    let preserved_buffers = workstation_buffers_snapshot(&world, building).unwrap();

    world.entity_mut(building).insert(WorkstationCapacity {
        worker_slots: 2,
        workbench_slots: 2,
        input_buffer_capacity: 8,
        output_buffer_capacity: 5,
    });
    world.flush();

    assert_eq!(
        workstation_buffers_snapshot(&world, building),
        Some(preserved_buffers)
    );
}

#[test]
fn workstation_capacity_insertion_materializes_workbenches_from_capacity_and_initial_state() {
    let mut world = World::new();
    install_workstation_buffer_test_runtime(&mut world);
    let settlement = world.spawn_empty().id();
    let building = world
        .spawn((
            Building::from(BuildingContentId::from("campfire")),
            BelongsToSettlement(settlement),
            InitialWorkstationWorkbenches::new(vec![WorkstationWorkbenchState {
                lifecycle: WorkstationWorkbenchLifecycle::Ready,
                assignment: Some(WorkstationWorkbenchAssignment {
                    recipe: CRAFT_STONE_AXE,
                }),
                inventory: {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 1);
                    inventory.add_stable(test_id("stone"), 1);
                    inventory
                },
                unattended_process: None,
            }]),
        ))
        .id();

    world.entity_mut(building).insert(WorkstationCapacity {
        worker_slots: 1,
        workbench_slots: 2,
        input_buffer_capacity: 6,
        output_buffer_capacity: 4,
    });
    world.flush();

    let workbenches = workstation_workbench_entities(&world, building).unwrap();
    assert_eq!(workbenches.len(), 2);
    let ready_workbench = workbenches.as_slice()[0];
    let default_workbench = workbenches.as_slice()[1];

    assert_eq!(
        world.get::<WorkstationWorkbenchOwner>(ready_workbench),
        Some(&WorkstationWorkbenchOwner(building))
    );
    assert_eq!(
        world.get::<WorkstationWorkbenchSlot>(ready_workbench),
        Some(&WorkstationWorkbenchSlot(0))
    );
    assert_eq!(
        world.get::<BelongsToSettlement>(ready_workbench),
        Some(&BelongsToSettlement(settlement))
    );
    assert_eq!(
        world.get::<StorageAccess>(ready_workbench),
        Some(&workstation_workbench_storage_access())
    );
    assert_eq!(
        world.get::<WorkstationWorkbenchLifecycle>(ready_workbench),
        Some(&WorkstationWorkbenchLifecycle::Ready)
    );
    assert_eq!(
        world.get::<WorkstationWorkbenchAssignment>(ready_workbench),
        Some(&WorkstationWorkbenchAssignment {
            recipe: CRAFT_STONE_AXE,
        })
    );
    assert_eq!(
        world
            .get::<Inventory>(ready_workbench)
            .map(|inventory| inventory.total_amount()),
        Some(2)
    );

    assert_eq!(
        world.get::<WorkstationWorkbenchOwner>(default_workbench),
        Some(&WorkstationWorkbenchOwner(building))
    );
    assert_eq!(
        world.get::<WorkstationWorkbenchSlot>(default_workbench),
        Some(&WorkstationWorkbenchSlot(1))
    );
    assert_eq!(
        world.get::<BelongsToSettlement>(default_workbench),
        Some(&BelongsToSettlement(settlement))
    );
    assert_eq!(
        world.get::<StorageAccess>(default_workbench),
        Some(&workstation_workbench_storage_access())
    );
    assert_eq!(
        world.get::<WorkstationWorkbenchLifecycle>(default_workbench),
        Some(&WorkstationWorkbenchLifecycle::Unassigned)
    );
    assert!(
        world
            .get::<WorkstationWorkbenchAssignment>(default_workbench)
            .is_none()
    );
    assert_eq!(
        world
            .get::<Inventory>(default_workbench)
            .map(Inventory::total_amount),
        Some(0)
    );
    assert!(
        world
            .get::<InitialWorkstationWorkbenches>(building)
            .is_none()
    );
}

#[test]
fn workstation_capacity_insertion_materializes_unattended_process_only_on_workbenches() {
    let mut world = World::new();
    install_workstation_buffer_test_runtime(&mut world);
    let settlement = world.spawn_empty().id();
    let process = UnattendedRecipeProcess::from_duration(
        DRY_FISH,
        GameTimeDuration::from_hours(12),
        vec![ResourceAmount::new(test_id("dried_fish"), 1)],
    );
    let building = world
        .spawn((
            Building::from(BuildingContentId::from("drying_rack")),
            BelongsToSettlement(settlement),
            InitialWorkstationWorkbenches::new(vec![WorkstationWorkbenchState {
                lifecycle: WorkstationWorkbenchLifecycle::PassiveProcessing,
                assignment: Some(WorkstationWorkbenchAssignment { recipe: DRY_FISH }),
                inventory: {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("raw_fish"), 1);
                    inventory
                },
                unattended_process: Some(process.clone()),
            }]),
        ))
        .id();

    world.entity_mut(building).insert(WorkstationCapacity {
        worker_slots: 1,
        workbench_slots: 1,
        input_buffer_capacity: 6,
        output_buffer_capacity: 4,
    });
    world.flush();

    let buffers = workstation_buffer_entities(&world, building).unwrap();
    let workbench = workstation_workbench_entities(&world, building)
        .unwrap()
        .iter()
        .next()
        .unwrap();

    assert!(world.get::<UnattendedRecipeProcess>(building).is_none());
    assert!(
        world
            .get::<UnattendedRecipeProcess>(buffers.input())
            .is_none()
    );
    assert!(
        world
            .get::<UnattendedRecipeProcess>(buffers.output())
            .is_none()
    );
    assert_eq!(
        world.get::<UnattendedRecipeProcess>(workbench),
        Some(&process)
    );
}

#[test]
fn workstation_storage_installation_removes_cleared_unattended_processes() {
    let mut world = World::new();
    install_workstation_buffer_test_runtime(&mut world);
    let settlement = world.spawn_empty().id();
    let building = world
        .spawn((
            Building::from(BuildingContentId::from("drying_rack")),
            BelongsToSettlement(settlement),
            WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: 6,
                output_buffer_capacity: 4,
            },
        ))
        .id();
    let process = UnattendedRecipeProcess::from_duration(
        DRY_FISH,
        GameTimeDuration::from_hours(12),
        vec![ResourceAmount::new(test_id("dried_fish"), 1)],
    );
    let (_, workbenches) = install_workstation_storage_entities(
        &mut world,
        building,
        Some(BelongsToSettlement(settlement)),
        WorkstationBuffers::default(),
        vec![WorkstationWorkbenchState {
            lifecycle: WorkstationWorkbenchLifecycle::PassiveProcessing,
            assignment: Some(WorkstationWorkbenchAssignment { recipe: DRY_FISH }),
            inventory: {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("raw_fish"), 1);
                inventory
            },
            unattended_process: Some(process),
        }],
    );
    let workbench = workbenches.iter().next().unwrap();

    install_workstation_storage_entities(
        &mut world,
        building,
        Some(BelongsToSettlement(settlement)),
        WorkstationBuffers::default(),
        vec![WorkstationWorkbenchState {
            lifecycle: WorkstationWorkbenchLifecycle::Unassigned,
            assignment: None,
            inventory: Inventory::default(),
            unattended_process: None,
        }],
    );

    assert!(world.get::<UnattendedRecipeProcess>(workbench).is_none());
}

#[test]
fn settlement_membership_insert_replace_and_remove_are_mirrored_to_buffers() {
    let mut world = World::new();
    install_workstation_buffer_test_runtime(&mut world);
    let settlement_a = world.spawn_empty().id();
    let settlement_b = world.spawn_empty().id();
    let building = world
        .spawn((
            Building::from(BuildingContentId::from("campfire")),
            campfire_capacity(),
        ))
        .id();
    world.flush();

    let buffer_entities = workstation_buffer_entities(&world, building).unwrap();

    world
        .entity_mut(building)
        .insert(BelongsToSettlement(settlement_a));
    world.flush();
    assert_eq!(
        world.get::<BelongsToSettlement>(buffer_entities.input()),
        Some(&BelongsToSettlement(settlement_a))
    );
    assert_eq!(
        world.get::<BelongsToSettlement>(buffer_entities.output()),
        Some(&BelongsToSettlement(settlement_a))
    );

    world
        .entity_mut(building)
        .insert(BelongsToSettlement(settlement_b));
    world.flush();
    assert_eq!(
        world.get::<BelongsToSettlement>(buffer_entities.input()),
        Some(&BelongsToSettlement(settlement_b))
    );
    assert_eq!(
        world.get::<BelongsToSettlement>(buffer_entities.output()),
        Some(&BelongsToSettlement(settlement_b))
    );

    world.entity_mut(building).remove::<BelongsToSettlement>();
    world.flush();
    assert!(
        world
            .get::<BelongsToSettlement>(buffer_entities.input())
            .is_none()
    );
    assert!(
        world
            .get::<BelongsToSettlement>(buffer_entities.output())
            .is_none()
    );
}

#[test]
fn direct_buffer_membership_drift_is_reconciled_back_to_the_workstation() {
    let mut world = World::new();
    install_workstation_buffer_test_runtime(&mut world);
    let settlement = world.spawn_empty().id();
    let building = world
        .spawn((
            Building::from(BuildingContentId::from("campfire")),
            BelongsToSettlement(settlement),
            campfire_capacity(),
        ))
        .id();
    world.flush();

    let buffer_entities = workstation_buffer_entities(&world, building).unwrap();
    world
        .entity_mut(buffer_entities.input())
        .remove::<BelongsToSettlement>();
    world.flush();

    assert_eq!(
        world.get::<BelongsToSettlement>(buffer_entities.input()),
        Some(&BelongsToSettlement(settlement))
    );
    assert_eq!(
        world.get::<BelongsToSettlement>(buffer_entities.output()),
        Some(&BelongsToSettlement(settlement))
    );
}

#[test]
fn removing_workstation_buffer_entities_recreates_owned_buffers_and_cleans_the_old_pair() {
    let mut world = World::new();
    install_workstation_buffer_test_runtime(&mut world);
    let settlement = world.spawn_empty().id();
    let building = world
        .spawn((
            Building::from(BuildingContentId::from("campfire")),
            BelongsToSettlement(settlement),
            campfire_capacity(),
        ))
        .id();
    world.flush();

    let original_buffers = workstation_buffer_entities(&world, building).unwrap();
    world
        .entity_mut(building)
        .remove::<WorkstationBufferEntities>();
    world.flush();

    let recreated_buffers = workstation_buffer_entities(&world, building).unwrap();
    assert_ne!(recreated_buffers, original_buffers);
    assert!(world.get_entity(original_buffers.input()).is_err());
    assert!(world.get_entity(original_buffers.output()).is_err());
    assert_eq!(
        world.get::<WorkstationBufferOwner>(recreated_buffers.input()),
        Some(&WorkstationBufferOwner(building))
    );
    assert_eq!(
        world.get::<WorkstationBufferOwner>(recreated_buffers.output()),
        Some(&WorkstationBufferOwner(building))
    );
    assert_eq!(
        world.get::<BelongsToSettlement>(recreated_buffers.input()),
        Some(&BelongsToSettlement(settlement))
    );
    assert_eq!(
        world.get::<BelongsToSettlement>(recreated_buffers.output()),
        Some(&BelongsToSettlement(settlement))
    );
}

#[test]
fn removing_workstation_workbench_entities_recreates_owned_workbenches_and_cleans_the_old_set() {
    let mut world = World::new();
    install_workstation_buffer_test_runtime(&mut world);
    let settlement = world.spawn_empty().id();
    let building = world
        .spawn((
            Building::from(BuildingContentId::from("campfire")),
            BelongsToSettlement(settlement),
            campfire_capacity(),
        ))
        .id();
    world.flush();

    let original_workbenches = workstation_workbench_entities(&world, building).unwrap();
    world
        .entity_mut(building)
        .remove::<WorkstationWorkbenchEntities>();
    world.flush();

    let recreated_workbenches = workstation_workbench_entities(&world, building).unwrap();
    assert_ne!(recreated_workbenches, original_workbenches);
    for workbench in original_workbenches.iter() {
        assert!(world.get_entity(workbench).is_err());
    }
    assert_eq!(recreated_workbenches.len(), 1);
    let workbench = recreated_workbenches.as_slice()[0];
    assert_eq!(
        world.get::<WorkstationWorkbenchOwner>(workbench),
        Some(&WorkstationWorkbenchOwner(building))
    );
    assert_eq!(
        world.get::<WorkstationWorkbenchSlot>(workbench),
        Some(&WorkstationWorkbenchSlot(0))
    );
    assert_eq!(
        world.get::<BelongsToSettlement>(workbench),
        Some(&BelongsToSettlement(settlement))
    );
    assert_eq!(
        world.get::<StorageAccess>(workbench),
        Some(&workstation_workbench_storage_access())
    );
}

#[test]
fn despawning_a_recorded_buffer_recreates_a_valid_pair() {
    let mut world = World::new();
    install_workstation_buffer_test_runtime(&mut world);
    let settlement = world.spawn_empty().id();
    let building = world
        .spawn((
            Building::from(BuildingContentId::from("campfire")),
            BelongsToSettlement(settlement),
            campfire_capacity(),
        ))
        .id();
    world.flush();

    let original_buffers = workstation_buffer_entities(&world, building).unwrap();
    let _ = world.despawn(original_buffers.input());
    world.flush();

    let recreated_buffers = workstation_buffer_entities(&world, building).unwrap();
    assert_ne!(recreated_buffers, original_buffers);
    assert!(world.get_entity(original_buffers.input()).is_err());
    assert!(world.get_entity(original_buffers.output()).is_err());
    assert_eq!(
        world.get::<WorkstationBufferOwner>(recreated_buffers.input()),
        Some(&WorkstationBufferOwner(building))
    );
    assert_eq!(
        world.get::<WorkstationBufferOwner>(recreated_buffers.output()),
        Some(&WorkstationBufferOwner(building))
    );
    assert_eq!(
        world.get::<BelongsToSettlement>(recreated_buffers.input()),
        Some(&BelongsToSettlement(settlement))
    );
    assert_eq!(
        world.get::<BelongsToSettlement>(recreated_buffers.output()),
        Some(&BelongsToSettlement(settlement))
    );
}

#[test]
fn initial_buffer_payload_reuses_existing_pair_and_reconfigures_inventories_once() {
    let mut world = World::new();
    install_workstation_buffer_test_runtime(&mut world);
    let settlement = world.spawn_empty().id();
    let building = world
        .spawn((
            Building::from(BuildingContentId::from("campfire")),
            BelongsToSettlement(settlement),
            campfire_capacity(),
        ))
        .id();
    world.flush();

    let buffer_entities = workstation_buffer_entities(&world, building).unwrap();
    let mut replacement_buffers = WorkstationBuffers::default();
    replacement_buffers
        .input_mut()
        .add_stable(test_id("sticks"), 4);
    replacement_buffers
        .output_mut()
        .add_stable(test_id("stone"), 2);

    world
        .entity_mut(building)
        .insert(InitialWorkstationBuffers(replacement_buffers.clone()));
    world.flush();

    assert_eq!(
        workstation_buffer_entities(&world, building),
        Some(buffer_entities)
    );
    assert_eq!(
        workstation_buffers_snapshot(&world, building),
        Some(replacement_buffers)
    );
    assert!(world.get::<InitialWorkstationBuffers>(building).is_none());
    assert_eq!(
        world.get::<BelongsToSettlement>(buffer_entities.input()),
        Some(&BelongsToSettlement(settlement))
    );
    assert_eq!(
        world.get::<BelongsToSettlement>(buffer_entities.output()),
        Some(&BelongsToSettlement(settlement))
    );
}

#[test]
fn removing_workstation_capacity_cleans_up_buffers_and_pending_initial_payloads() {
    let mut world = World::new();
    install_workstation_buffer_test_runtime(&mut world);
    let building = world
        .spawn((
            Building::from(BuildingContentId::from("campfire")),
            campfire_capacity(),
        ))
        .id();
    world.flush();

    let buffer_entities = workstation_buffer_entities(&world, building).unwrap();
    let workbench_entities = workstation_workbench_entities(&world, building).unwrap();
    world
        .entity_mut(building)
        .insert(InitialWorkstationBuffers(WorkstationBuffers::default()));
    world
        .entity_mut(building)
        .insert(InitialWorkstationWorkbenches::new(vec![
            WorkstationWorkbenchState::default(),
        ]));
    world.entity_mut(building).remove::<WorkstationCapacity>();
    world.flush();

    assert!(workstation_buffer_entities(&world, building).is_none());
    assert!(workstation_workbench_entities(&world, building).is_none());
    assert!(world.get_entity(buffer_entities.input()).is_err());
    assert!(world.get_entity(buffer_entities.output()).is_err());
    for workbench in workbench_entities.iter() {
        assert!(world.get_entity(workbench).is_err());
    }
    assert!(world.get::<InitialWorkstationBuffers>(building).is_none());
    assert!(
        world
            .get::<InitialWorkstationWorkbenches>(building)
            .is_none()
    );
}

#[test]
fn despawning_workstation_building_cleans_up_buffers() {
    let mut world = World::new();
    install_workstation_buffer_test_runtime(&mut world);
    let building = world
        .spawn((
            Building::from(BuildingContentId::from("campfire")),
            campfire_capacity(),
        ))
        .id();
    world.flush();

    let buffer_entities = workstation_buffer_entities(&world, building).unwrap();
    let workbench_entities = workstation_workbench_entities(&world, building).unwrap();
    let _ = world.despawn(building);
    world.flush();

    assert!(world.get_entity(buffer_entities.input()).is_err());
    assert!(world.get_entity(buffer_entities.output()).is_err());
    for workbench in workbench_entities.iter() {
        assert!(world.get_entity(workbench).is_err());
    }
}
