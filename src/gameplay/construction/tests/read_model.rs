use super::*;
use crate::gameplay::construction::lifecycle::{
    ConstructionMaterialProgress, ConstructionOutstandingMaterial,
};
use crate::gameplay::read_model::StructureStorageViewContext;
use crate::prelude::*;

#[test]
fn building_and_site_view_contexts_collect_shared_structure_state() {
    let mut app = isolated_construction_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(SettlementId::new(4), "Builders"))
        .id();
    let campfire_id = BuildingContentId::from("campfire");

    let building = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, campfire_id.clone()),
            GridPosition::new(8, 9),
        ))
        .id();
    let site = app
        .world_mut()
        .spawn((
            ConstructionSiteBundle::new(settlement),
            ConstructionTarget(campfire_id.clone()),
            GridPosition::new(11, 12),
        ))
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
    }
    {
        let mut site_ref = app.world_mut().entity_mut(site);
        *site_ref.get_mut::<Inventory>().unwrap() = inventory_with(&[(sticks(), 4), (stone(), 3)]);
        *site_ref.get_mut::<RemainingConstructionWork>().unwrap() = RemainingConstructionWork(20);
    }

    let building_context = collect_structure_view(app.world_mut(), building).unwrap();
    let expected_input_buffer = inventory_with(&[(sticks(), 2)]);
    let expected_output_buffer = inventory_with(&[(cooked_fish(), 1)]);
    let building_shared = building_context.shared();
    let building_variant = building_context.building().unwrap();
    assert_eq!(building_shared.anchor, GridPosition::new(8, 9));
    assert_eq!(building_shared.content_id, campfire_id);
    assert_eq!(building_shared.definition.construction.required_work, 35);
    assert!(building_variant.storage.is_none());
    assert_eq!(
        building_variant.workstation,
        Some(StructureWorkstationViewContext {
            capacity: WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: 6,
                output_buffer_capacity: 4,
            },
            active_workers: ActiveWorkstationWorkers(0),
            station_stock: expected_input_buffer,
            output_buffer: expected_output_buffer,
            workbenches: Vec::new(),
        })
    );

    let site_context = collect_structure_view(app.world_mut(), site).unwrap();
    let site_shared = site_context.shared();
    let site_variant = site_context.construction_site().unwrap();
    assert_eq!(site_shared.anchor, GridPosition::new(11, 12));
    assert_eq!(site_shared.content_id, campfire_id);
    assert_eq!(site_variant.state, ConstructionState::Planned);
    assert_eq!(site_variant.completed_work, 15);
    assert_eq!(site_variant.total_work, 35);
    assert_eq!(site_variant.remaining_work, 20);
    assert_eq!(site_variant.delivered.amount(sticks()), 4);
    assert_eq!(site_variant.delivered.amount(stone()), 3);
    assert_eq!(
        site_variant.material_progress,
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
        site_variant.outstanding,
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
fn content_only_authored_building_and_site_collect_structure_views() {
    let mut app = isolated_construction_app();
    let kiln_id = BuildingContentId::from("kiln");
    insert_authored_test_construction_catalog(
        app.world_mut(),
        [authored_content_only_building("kiln")],
    );
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(41),
            "Kiln Builders",
        ))
        .id();

    let building = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, kiln_id.clone()),
            GridPosition::new(6, 7),
        ))
        .id();
    let site = app
        .world_mut()
        .spawn((
            ConstructionSiteBundle::new(settlement),
            ConstructionTarget(kiln_id.clone()),
            GridPosition::new(9, 10),
        ))
        .id();

    run_update_steps(&mut app, 1);

    let building_context = collect_structure_view(app.world_mut(), building).unwrap();
    let building_shared = building_context.shared();
    let building_variant = building_context.building().unwrap();
    assert_eq!(building_shared.anchor, GridPosition::new(6, 7));
    assert_eq!(building_shared.content_id, kiln_id.clone());
    assert_eq!(building_shared.definition.construction.required_work, 75);
    assert_eq!(
        building_variant.workstation,
        Some(StructureWorkstationViewContext {
            capacity: WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: 6,
                output_buffer_capacity: 4,
            },
            active_workers: ActiveWorkstationWorkers(0),
            station_stock: Inventory::default(),
            output_buffer: Inventory::default(),
            workbenches: Vec::new(),
        })
    );

    let site_context = collect_structure_view(app.world_mut(), site).unwrap();
    let site_shared = site_context.shared();
    let site_variant = site_context.construction_site().unwrap();
    assert_eq!(site_shared.anchor, GridPosition::new(9, 10));
    assert_eq!(site_shared.content_id, kiln_id);
    assert_eq!(site_shared.definition.construction.required_work, 75);
    assert_eq!(site_variant.state, ConstructionState::Planned);
    assert_eq!(site_variant.total_work, 75);
    assert_eq!(site_variant.remaining_work, 75);
    assert_eq!(
        site_variant.material_progress,
        vec![ConstructionMaterialProgress {
            resource: sticks(),
            delivered: 0,
            required: 22,
        }]
    );
    assert_eq!(
        site_variant.outstanding,
        vec![ConstructionOutstandingMaterial {
            resource: sticks(),
            amount: 22,
        }]
    );
}

#[test]
fn tent_building_and_site_collect_structure_views_with_authored_storage_and_progress() {
    let mut app = isolated_construction_app();
    let settlement = app
        .world_mut()
        .spawn(SettlementBundle::new(
            SettlementId::new(42),
            "Tent Builders",
        ))
        .id();
    let tent_id = BuildingContentId::from("tent");

    let building = app
        .world_mut()
        .spawn((
            BuildingBundle::new(settlement, tent_id.clone()),
            GridPosition::new(4, 5),
        ))
        .id();
    let site = app
        .world_mut()
        .spawn((
            ConstructionSiteBundle::new(settlement),
            ConstructionTarget(tent_id.clone()),
            GridPosition::new(7, 8),
        ))
        .id();

    run_update_steps(&mut app, 1);

    {
        let mut building_ref = app.world_mut().entity_mut(building);
        building_ref
            .get_mut::<Inventory>()
            .unwrap()
            .add_stable(sticks(), 3);
    }
    {
        let mut site_ref = app.world_mut().entity_mut(site);
        *site_ref.get_mut::<Inventory>().unwrap() = inventory_with(&[(sticks(), 5)]);
        *site_ref.get_mut::<RemainingConstructionWork>().unwrap() = RemainingConstructionWork(15);
    }

    let building_context = collect_structure_view(app.world_mut(), building).unwrap();
    let building_shared = building_context.shared();
    let building_variant = building_context.building().unwrap();
    assert_eq!(building_shared.anchor, GridPosition::new(4, 5));
    assert_eq!(building_shared.content_id, tent_id.clone());
    assert_eq!(building_shared.definition.label.as_ref(), "Tent");
    assert_eq!(building_shared.definition.construction.required_work, 45);
    assert_eq!(
        building_variant.storage,
        Some(StructureStorageViewContext {
            access: StorageAccess::Public,
            capacity: 8,
            stored: inventory_with(&[(sticks(), 3)]),
        })
    );
    assert!(building_variant.workstation.is_none());

    let site_context = collect_structure_view(app.world_mut(), site).unwrap();
    let site_shared = site_context.shared();
    let site_variant = site_context.construction_site().unwrap();
    assert_eq!(site_shared.anchor, GridPosition::new(7, 8));
    assert_eq!(site_shared.content_id, tent_id);
    assert_eq!(site_shared.definition.label.as_ref(), "Tent");
    assert_eq!(site_variant.state, ConstructionState::Planned);
    assert_eq!(site_variant.completed_work, 30);
    assert_eq!(site_variant.total_work, 45);
    assert_eq!(site_variant.remaining_work, 15);
    assert_eq!(site_variant.delivered.amount(sticks()), 5);
    assert_eq!(
        site_variant.material_progress,
        vec![ConstructionMaterialProgress {
            resource: sticks(),
            delivered: 5,
            required: 12,
        }]
    );
    assert_eq!(
        site_variant.outstanding,
        vec![ConstructionOutstandingMaterial {
            resource: sticks(),
            amount: 7,
        }]
    );
}
