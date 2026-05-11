use super::*;
use crate::gameplay::ai::reservations::query::{
    available_completed_workbench_output_resource, available_work_order_output_capacity,
    available_workbench_input_demand, available_workbench_input_resource,
};

#[test]
fn harvest_source_availability_is_scoped_to_the_reserved_facet() {
    let mut world = World::new();
    world.init_resource::<crate::gameplay::world::WildlifeSpeciesRegistry>();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(1), "Founders"))
        .id();
    let owner = world
        .spawn((Name::new("Owner"), Citizen, BelongsToSettlement(settlement)))
        .id();
    let root = world
        .spawn((crate::gameplay::world::ResourceNodeRootBundle::new(
            GridPosition::new(2, 2),
            node_kinds::LOOSE_PILE,
        ),))
        .id();
    let facet_a = crate::gameplay::world::runtime::spawn_harvest_facet(
        &mut world,
        root,
        crate::gameplay::world::HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("sticks"), 1),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        },
    );
    let facet_b = world
        .spawn(crate::gameplay::world::runtime::HarvestFacetBundle::new(
            root,
            crate::gameplay::world::HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("sticks"), 1),
                access: crate::gameplay::economy::test_harvest_access_requirement(
                    "adjacent_walkable",
                ),
                renewal: None,
                authored_renewal_profile: None,
                seasonal_profile: None,
                seasonal_state: None,
                annual_restock: None,
                harvest_work: None,
            },
        ))
        .id();

    spawn_reservation(
        &mut world,
        settlement,
        owner,
        facet_a,
        ReservationSpawnSpec {
            resource: test_id("sticks"),
            amount: 1,
            kind: ReservationKind::Source,
            purpose: purpose("harvest_source"),
        },
    );

    assert_eq!(
        available_node_amount(&mut world, facet_a, test_id("sticks")),
        Some(0)
    );
    assert_eq!(
        available_node_amount(&mut world, facet_b, test_id("sticks")),
        Some(1)
    );
}

#[test]
fn undiscovered_harvest_source_availability_rejects_root_and_facet_entities() {
    let mut world = World::new();
    world.init_resource::<crate::gameplay::world::WildlifeSpeciesRegistry>();
    world.spawn((
        crate::gameplay::world::WorldMap,
        crate::gameplay::world::NavigationGrid::new(UVec2::new(8, 8), 1),
    ));
    let root = world
        .spawn((crate::gameplay::world::ResourceNodeRootBundle::new(
            GridPosition::new(4, 4),
            node_kinds::LOOSE_PILE,
        ),))
        .id();
    let facet = crate::gameplay::world::runtime::spawn_harvest_facet(
        &mut world,
        root,
        crate::gameplay::world::HarvestFacetSeed {
            stock: ResourceNodeStock::new(test_id("sticks"), 1),
            access: crate::gameplay::economy::test_harvest_access_requirement("adjacent_walkable"),
            renewal: None,
            authored_renewal_profile: None,
            seasonal_profile: None,
            seasonal_state: None,
            annual_restock: None,
            harvest_work: None,
        },
    );
    crate::gameplay::world::testing::exploration::discover_cells_for_tests(
        &mut world,
        [GridPosition::new(0, 0)],
    );

    assert_eq!(
        available_node_amount(&mut world, root, test_id("sticks")),
        None
    );
    assert_eq!(
        available_node_amount(&mut world, facet, test_id("sticks")),
        None
    );

    crate::gameplay::world::testing::exploration::discover_cells_for_tests(
        &mut world,
        [GridPosition::new(4, 4)],
    );

    assert_eq!(
        available_node_amount(&mut world, root, test_id("sticks")),
        Some(1)
    );
    assert_eq!(
        available_node_amount(&mut world, facet, test_id("sticks")),
        Some(1)
    );
}

#[test]
fn inventory_source_availability_sweep_counts_only_matching_source_reservations() {
    for stored in 0u32..=4 {
        for matching_reserved in 0u32..=6 {
            for unrelated_reserved in 0u32..=3 {
                let (mut world, settlement, owner, storage) = setup_storage_case(12);
                world
                    .get_mut::<Inventory>(storage)
                    .unwrap()
                    .add_stable(test_id("sticks"), stored);
                world
                    .get_mut::<Inventory>(storage)
                    .unwrap()
                    .add_stable(test_id("stone"), 2);

                let matching_split = matching_reserved / 2;
                spawn_reservation(
                    &mut world,
                    settlement,
                    owner,
                    storage,
                    ReservationSpawnSpec {
                        resource: test_id("sticks"),
                        amount: matching_split,
                        kind: ReservationKind::Source,
                        purpose: purpose("public_storage_source"),
                    },
                );
                spawn_reservation(
                    &mut world,
                    settlement,
                    owner,
                    storage,
                    ReservationSpawnSpec {
                        resource: test_id("sticks"),
                        amount: matching_reserved - matching_split,
                        kind: ReservationKind::Source,
                        purpose: purpose("public_storage_source"),
                    },
                );
                spawn_reservation(
                    &mut world,
                    settlement,
                    owner,
                    storage,
                    ReservationSpawnSpec {
                        resource: test_id("stone"),
                        amount: unrelated_reserved,
                        kind: ReservationKind::Source,
                        purpose: purpose("public_storage_source"),
                    },
                );
                spawn_reservation(
                    &mut world,
                    settlement,
                    owner,
                    storage,
                    ReservationSpawnSpec {
                        resource: test_id("sticks"),
                        amount: unrelated_reserved,
                        kind: ReservationKind::Source,
                        purpose: purpose("tool_source"),
                    },
                );
                spawn_reservation(
                    &mut world,
                    settlement,
                    owner,
                    storage,
                    ReservationSpawnSpec {
                        resource: test_id("sticks"),
                        amount: unrelated_reserved,
                        kind: ReservationKind::Destination,
                        purpose: purpose("public_storage_capacity"),
                    },
                );

                let available = available_inventory_amount(
                    &world,
                    storage,
                    test_id("sticks"),
                    &[purpose("public_storage_source")],
                );

                assert_eq!(
                    available,
                    Some(stored.saturating_sub(matching_reserved)),
                    "stored={stored} matching_reserved={matching_reserved} unrelated_reserved={unrelated_reserved}"
                );
            }
        }
    }
}

#[test]
fn inventory_source_availability_treats_seed_reservations_as_inventory_sources_but_not_recipe_inputs()
 {
    let (mut world, settlement, owner, storage) = setup_storage_case(12);
    let barley_grain = test_id("barley_grain");
    world
        .get_mut::<Inventory>(storage)
        .unwrap()
        .add_stable(barley_grain, 6);

    spawn_reservation(
        &mut world,
        settlement,
        owner,
        storage,
        ReservationSpawnSpec {
            resource: barley_grain,
            amount: 2,
            kind: ReservationKind::Source,
            purpose: purpose("seed_source"),
        },
    );
    spawn_reservation(
        &mut world,
        settlement,
        owner,
        storage,
        ReservationSpawnSpec {
            resource: barley_grain,
            amount: 1,
            kind: ReservationKind::Source,
            purpose: purpose("public_storage_source"),
        },
    );
    spawn_reservation(
        &mut world,
        settlement,
        owner,
        storage,
        ReservationSpawnSpec {
            resource: barley_grain,
            amount: 3,
            kind: ReservationKind::Source,
            purpose: purpose("recipe_input_source"),
        },
    );

    assert_eq!(
        available_inventory_amount(
            &world,
            storage,
            barley_grain,
            &INVENTORY_SOURCE_RESERVATION_PURPOSES,
        ),
        Some(3)
    );
    assert_eq!(
        available_inventory_amount(&world, storage, barley_grain, &[purpose("seed_source")]),
        Some(4)
    );
}

#[test]
fn public_storage_capacity_sweep_counts_total_inventory_and_destination_reservations() {
    for capacity in 0u32..=8 {
        for stored_food in 0u32..=3 {
            for stored_logs in 0u32..=2 {
                for reserved in 0u32..=7 {
                    let (mut world, settlement, owner, storage) = setup_storage_case(capacity);
                    world.get_mut::<Inventory>(storage).unwrap().add_at_time(
                        test_id("raw_fish"),
                        stored_food,
                        crate::gameplay::world::GameTime::default(),
                        &crate::gameplay::world::GameTimeConfig::default(),
                    );
                    world
                        .get_mut::<Inventory>(storage)
                        .unwrap()
                        .add_stable(test_id("wood_logs"), stored_logs);

                    let reserved_split = reserved / 2;
                    spawn_reservation(
                        &mut world,
                        settlement,
                        owner,
                        storage,
                        ReservationSpawnSpec {
                            resource: test_id("raw_fish"),
                            amount: reserved_split,
                            kind: ReservationKind::Destination,
                            purpose: purpose("public_storage_capacity"),
                        },
                    );
                    spawn_reservation(
                        &mut world,
                        settlement,
                        owner,
                        storage,
                        ReservationSpawnSpec {
                            resource: test_id("stone"),
                            amount: reserved - reserved_split,
                            kind: ReservationKind::Destination,
                            purpose: purpose("public_storage_capacity"),
                        },
                    );
                    spawn_reservation(
                        &mut world,
                        settlement,
                        owner,
                        storage,
                        ReservationSpawnSpec {
                            resource: test_id("raw_fish"),
                            amount: reserved,
                            kind: ReservationKind::Source,
                            purpose: purpose("public_storage_source"),
                        },
                    );

                    let available = available_public_storage_capacity(&world, storage);
                    let occupied: u32 = stored_food + stored_logs;

                    assert_eq!(
                        available,
                        Some(capacity.saturating_sub(occupied.saturating_add(reserved))),
                        "capacity={capacity} stored_food={stored_food} stored_logs={stored_logs} reserved={reserved}"
                    );
                }
            }
        }
    }
}

#[test]
fn public_storage_source_resolution_sweep_ignores_destination_reservations() {
    for stored in 0u32..=3 {
        for source_reserved in 0u32..=3 {
            for destination_reserved in 0u32..=3 {
                let (mut world, settlement, owner, near_storage, far_storage) =
                    setup_storage_selection_case(6);
                world
                    .get_mut::<Inventory>(near_storage)
                    .unwrap()
                    .add_stable(test_id("sticks"), stored);
                world
                    .get_mut::<Inventory>(far_storage)
                    .unwrap()
                    .add_stable(test_id("sticks"), 2);

                spawn_reservation(
                    &mut world,
                    settlement,
                    owner,
                    near_storage,
                    ReservationSpawnSpec {
                        resource: test_id("sticks"),
                        amount: source_reserved,
                        kind: ReservationKind::Source,
                        purpose: purpose("public_storage_source"),
                    },
                );
                spawn_reservation(
                    &mut world,
                    settlement,
                    owner,
                    near_storage,
                    ReservationSpawnSpec {
                        resource: test_id("stone"),
                        amount: destination_reserved,
                        kind: ReservationKind::Destination,
                        purpose: purpose("public_storage_capacity"),
                    },
                );

                let resolved = resolve_public_storage_source(
                    &world,
                    settlement,
                    Some(GridPosition::new(0, 0)),
                    test_id("sticks"),
                    2,
                );
                let expected = if stored.saturating_sub(source_reserved) >= 2 {
                    Some(near_storage)
                } else {
                    Some(far_storage)
                };

                assert_eq!(
                    resolved, expected,
                    "stored={stored} source_reserved={source_reserved} destination_reserved={destination_reserved}"
                );
            }
        }
    }
}

#[test]
fn public_storage_destination_resolution_sweep_ignores_source_reservations() {
    for stored in 0u32..=3 {
        for destination_reserved in 0u32..=5 {
            for source_reserved in 0u32..=3 {
                let (mut world, settlement, owner, near_storage, far_storage) =
                    setup_storage_selection_case(6);
                world
                    .get_mut::<Inventory>(near_storage)
                    .unwrap()
                    .add_stable(test_id("sticks"), stored);
                world
                    .get_mut::<Inventory>(far_storage)
                    .unwrap()
                    .add_stable(test_id("sticks"), 1);

                spawn_reservation(
                    &mut world,
                    settlement,
                    owner,
                    near_storage,
                    ReservationSpawnSpec {
                        resource: test_id("sticks"),
                        amount: destination_reserved,
                        kind: ReservationKind::Destination,
                        purpose: purpose("public_storage_capacity"),
                    },
                );
                spawn_reservation(
                    &mut world,
                    settlement,
                    owner,
                    near_storage,
                    ReservationSpawnSpec {
                        resource: test_id("sticks"),
                        amount: source_reserved,
                        kind: ReservationKind::Source,
                        purpose: purpose("public_storage_source"),
                    },
                );

                let resolved = resolve_public_storage_destination(
                    &world,
                    settlement,
                    Some(GridPosition::new(0, 0)),
                    2,
                );
                let expected =
                    if 6u32.saturating_sub(stored.saturating_add(destination_reserved)) >= 2 {
                        Some(near_storage)
                    } else {
                        Some(far_storage)
                    };

                assert_eq!(
                    resolved, expected,
                    "stored={stored} destination_reserved={destination_reserved} source_reserved={source_reserved}"
                );
            }
        }
    }
}

#[test]
fn construction_demand_sweep_counts_outstanding_materials_and_destination_reservations() {
    let sticks = test_id("sticks");
    let stone = test_id("stone");
    let construction_demand = purpose("construction_demand");
    let workstation_input_demand = purpose("workstation_input_demand");
    let required_sticks = test_construction_catalog()
        .material_requirements_for_id(
            &crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
        )
        .unwrap()
        .costs()
        .iter()
        .find(|cost| cost.resource == sticks)
        .unwrap()
        .amount;

    for delivered in 0..=required_sticks + 2 {
        for matching_reserved in 0..=required_sticks + 2 {
            for unrelated_reserved in 0..=3 {
                let (mut world, settlement, owner, site) = setup_construction_case();
                world
                    .get_mut::<Inventory>(site)
                    .unwrap()
                    .add_stable(sticks, delivered);
                world
                    .get_mut::<Inventory>(site)
                    .unwrap()
                    .add_stable(stone, 2);

                let matching_split = matching_reserved / 2;
                spawn_reservation(
                    &mut world,
                    settlement,
                    owner,
                    site,
                    ReservationSpawnSpec {
                        resource: sticks,
                        amount: matching_split,
                        kind: ReservationKind::Destination,
                        purpose: construction_demand,
                    },
                );
                spawn_reservation(
                    &mut world,
                    settlement,
                    owner,
                    site,
                    ReservationSpawnSpec {
                        resource: sticks,
                        amount: matching_reserved - matching_split,
                        kind: ReservationKind::Destination,
                        purpose: construction_demand,
                    },
                );
                spawn_reservation(
                    &mut world,
                    settlement,
                    owner,
                    site,
                    ReservationSpawnSpec {
                        resource: stone,
                        amount: unrelated_reserved,
                        kind: ReservationKind::Destination,
                        purpose: construction_demand,
                    },
                );
                spawn_reservation(
                    &mut world,
                    settlement,
                    owner,
                    site,
                    ReservationSpawnSpec {
                        resource: sticks,
                        amount: unrelated_reserved,
                        kind: ReservationKind::Source,
                        purpose: construction_demand,
                    },
                );
                spawn_reservation(
                    &mut world,
                    settlement,
                    owner,
                    site,
                    ReservationSpawnSpec {
                        resource: sticks,
                        amount: unrelated_reserved,
                        kind: ReservationKind::Destination,
                        purpose: workstation_input_demand,
                    },
                );

                let available = available_construction_demand(&world, site, sticks);
                let outstanding = required_sticks.saturating_sub(delivered);

                assert_eq!(
                    available,
                    Some(outstanding.saturating_sub(matching_reserved)),
                    "delivered={delivered} matching_reserved={matching_reserved} unrelated_reserved={unrelated_reserved}"
                );
            }
        }
    }
}

#[test]
fn workstation_input_capacity_sweep_counts_total_buffer_load_and_matching_reservations() {
    let sticks = test_id("sticks");
    let stone = test_id("stone");
    let wood_logs = test_id("wood_logs");
    let workstation_input_demand = purpose("workstation_input_demand");
    let recipe_input_source = purpose("recipe_input_source");
    for capacity in 0u32..=8 {
        for stored_sticks in 0u32..=3 {
            for stored_stone in 0u32..=3 {
                for reserved in 0u32..=7 {
                    let (mut world, settlement, owner, workstation) =
                        setup_workstation_query_case(capacity, 6);
                    workstation_station_stock_inventory_mut(&mut world, workstation)
                        .add_stable(sticks, stored_sticks);
                    workstation_station_stock_inventory_mut(&mut world, workstation)
                        .add_stable(stone, stored_stone);

                    let reserved_split = reserved / 2;
                    spawn_reservation(
                        &mut world,
                        settlement,
                        owner,
                        workstation,
                        ReservationSpawnSpec {
                            resource: sticks,
                            amount: reserved_split,
                            kind: ReservationKind::Destination,
                            purpose: workstation_input_demand,
                        },
                    );
                    spawn_reservation(
                        &mut world,
                        settlement,
                        owner,
                        workstation,
                        ReservationSpawnSpec {
                            resource: wood_logs,
                            amount: reserved - reserved_split,
                            kind: ReservationKind::Destination,
                            purpose: workstation_input_demand,
                        },
                    );
                    spawn_reservation(
                        &mut world,
                        settlement,
                        owner,
                        workstation,
                        ReservationSpawnSpec {
                            resource: sticks,
                            amount: reserved,
                            kind: ReservationKind::Source,
                            purpose: recipe_input_source,
                        },
                    );

                    let available = available_workstation_input_capacity(&mut world, workstation);
                    let occupied: u32 = stored_sticks + stored_stone;

                    assert_eq!(
                        available,
                        Some(capacity.saturating_sub(occupied.saturating_add(reserved))),
                        "capacity={capacity} stored_sticks={stored_sticks} stored_stone={stored_stone} reserved={reserved}"
                    );
                }
            }
        }
    }
}

#[test]
fn workstation_input_resource_sweep_tracks_matching_source_reservations() {
    let sticks = test_id("sticks");
    let stone = test_id("stone");
    let recipe_input_source = purpose("recipe_input_source");
    let workstation_input_demand = purpose("workstation_input_demand");
    for stored_input in 0u32..=4 {
        for input_reserved in 0u32..=6 {
            let (mut world, settlement, owner, workstation) = setup_workstation_query_case(8, 8);
            workstation_station_stock_inventory_mut(&mut world, workstation)
                .add_stable(sticks, stored_input);
            workstation_station_stock_inventory_mut(&mut world, workstation).add_stable(stone, 2);

            spawn_reservation(
                &mut world,
                settlement,
                owner,
                workstation,
                ReservationSpawnSpec {
                    resource: sticks,
                    amount: input_reserved,
                    kind: ReservationKind::Source,
                    purpose: recipe_input_source,
                },
            );
            spawn_reservation(
                &mut world,
                settlement,
                owner,
                workstation,
                ReservationSpawnSpec {
                    resource: sticks,
                    amount: input_reserved,
                    kind: ReservationKind::Destination,
                    purpose: workstation_input_demand,
                },
            );
            spawn_reservation(
                &mut world,
                settlement,
                owner,
                workstation,
                ReservationSpawnSpec {
                    resource: stone,
                    amount: input_reserved,
                    kind: ReservationKind::Source,
                    purpose: recipe_input_source,
                },
            );

            assert_eq!(
                available_workstation_input_resource(&mut world, workstation, sticks),
                Some(stored_input.saturating_sub(input_reserved)),
                "stored_input={stored_input} input_reserved={input_reserved}"
            );
        }
    }
}

#[test]
fn workstation_output_resource_and_capacity_sweeps_track_matching_reservations() {
    let wood_logs = test_id("wood_logs");
    let raw_fish = test_id("raw_fish");
    let workstation_output_source = purpose("workstation_output_source");
    let recipe_output_capacity = purpose("recipe_output_capacity");
    for stored_output in 0u32..=4 {
        for source_reserved in 0u32..=6 {
            for destination_reserved in 0u32..=6 {
                for output_capacity in 0u32..=8 {
                    let (mut world, settlement, owner, workstation) =
                        setup_workstation_query_case(8, output_capacity);
                    workstation_output_inventory_mut(&mut world, workstation)
                        .add_stable(wood_logs, stored_output);
                    workstation_output_inventory_mut(&mut world, workstation)
                        .add_stable(raw_fish, 1);

                    spawn_reservation(
                        &mut world,
                        settlement,
                        owner,
                        workstation,
                        ReservationSpawnSpec {
                            resource: wood_logs,
                            amount: source_reserved,
                            kind: ReservationKind::Source,
                            purpose: workstation_output_source,
                        },
                    );
                    spawn_reservation(
                        &mut world,
                        settlement,
                        owner,
                        workstation,
                        ReservationSpawnSpec {
                            resource: wood_logs,
                            amount: destination_reserved,
                            kind: ReservationKind::Destination,
                            purpose: recipe_output_capacity,
                        },
                    );
                    spawn_reservation(
                        &mut world,
                        settlement,
                        owner,
                        workstation,
                        ReservationSpawnSpec {
                            resource: raw_fish,
                            amount: source_reserved,
                            kind: ReservationKind::Source,
                            purpose: workstation_output_source,
                        },
                    );

                    assert_eq!(
                        available_workstation_output_resource(&mut world, workstation, wood_logs),
                        Some(stored_output.saturating_sub(source_reserved)),
                        "stored_output={stored_output} source_reserved={source_reserved}"
                    );
                    assert_eq!(
                        available_workstation_output_capacity(&mut world, workstation),
                        Some(output_capacity.saturating_sub(
                            (stored_output + 1).saturating_add(destination_reserved)
                        )),
                        "output_capacity={output_capacity} stored_output={stored_output} destination_reserved={destination_reserved}"
                    );
                }
            }
        }
    }
}

#[test]
fn workbench_input_and_output_capacity_sweeps_track_matching_reservations() {
    let sticks = test_id("sticks");
    let stone = test_id("stone");
    let workbench_input_demand = purpose("workbench_input_demand");
    let workbench_input_source = purpose("workbench_input_source");
    let work_order_output_capacity = purpose("work_order_output_capacity");
    let recipe_output_capacity = purpose("recipe_output_capacity");
    for stored_sticks in 0u32..=1 {
        for demand_reserved in 0u32..=2 {
            for source_reserved in 0u32..=2 {
                for output_reserved in 0u32..=2 {
                    let (mut world, settlement, owner, workstation) =
                        setup_workstation_query_case(8, 4);
                    world.insert_resource(crate::prelude::test_recipe_catalog());
                    world
                        .get_mut::<WorkstationCapacity>(workstation)
                        .unwrap()
                        .workbench_slots = 2;
                    if let Some(existing) = world
                        .get::<crate::gameplay::construction::workstation::WorkstationWorkbenchEntities>(
                            workstation,
                        )
                        .cloned()
                    {
                        world
                            .entity_mut(workstation)
                            .remove::<crate::gameplay::construction::workstation::WorkstationWorkbenchEntities>(
                            );
                        for workbench in existing.iter() {
                            world.despawn(workbench);
                        }
                    }
                    let (_, workbenches) = install_workstation_storage_entities(
                        &mut world,
                        workstation,
                        Some(BelongsToSettlement(settlement)),
                        WorkstationBuffers::new(Inventory::default(), {
                            let mut inventory = Inventory::default();
                            inventory.add_stable(stone, 1);
                            inventory
                        }),
                        vec![
                            WorkstationWorkbenchState {
                                lifecycle: WorkstationWorkbenchLifecycle::AwaitingInputs,
                                assignment: Some(WorkstationWorkbenchAssignment {
                                    recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
                                }),
                                inventory: {
                                    let mut inventory = Inventory::default();
                                    inventory.add_stable(sticks, stored_sticks);
                                    inventory
                                },
                                unattended_process: None,
                            },
                            WorkstationWorkbenchState {
                                lifecycle: WorkstationWorkbenchLifecycle::Ready,
                                assignment: Some(WorkstationWorkbenchAssignment {
                                    recipe: crate::gameplay::crafting::CRAFT_STONE_AXE,
                                }),
                                inventory: {
                                    let mut inventory = Inventory::default();
                                    inventory.add_stable(sticks, 1);
                                    inventory.add_stable(stone, 1);
                                    inventory
                                },
                                unattended_process: None,
                            },
                        ],
                    );
                    let bench_a = workbenches.as_slice()[0];
                    let bench_b = workbenches.as_slice()[1];

                    spawn_reservation(
                        &mut world,
                        settlement,
                        owner,
                        bench_a,
                        ReservationSpawnSpec {
                            resource: stone,
                            amount: demand_reserved,
                            kind: ReservationKind::Destination,
                            purpose: workbench_input_demand,
                        },
                    );
                    spawn_reservation(
                        &mut world,
                        settlement,
                        owner,
                        bench_b,
                        ReservationSpawnSpec {
                            resource: sticks,
                            amount: source_reserved,
                            kind: ReservationKind::Source,
                            purpose: workbench_input_source,
                        },
                    );
                    spawn_reservation(
                        &mut world,
                        settlement,
                        owner,
                        workstation,
                        ReservationSpawnSpec {
                            resource: stone,
                            amount: 1,
                            kind: ReservationKind::Destination,
                            purpose: recipe_output_capacity,
                        },
                    );
                    spawn_reservation(
                        &mut world,
                        settlement,
                        owner,
                        bench_b,
                        ReservationSpawnSpec {
                            resource: stone,
                            amount: output_reserved,
                            kind: ReservationKind::Destination,
                            purpose: work_order_output_capacity,
                        },
                    );

                    assert_eq!(
                        available_workbench_input_demand(&mut world, bench_a, stone),
                        Some(1u32.saturating_sub(demand_reserved)),
                        "stored_sticks={stored_sticks} demand_reserved={demand_reserved}"
                    );
                    assert_eq!(
                        available_workbench_input_resource(&mut world, bench_a, sticks),
                        None,
                        "stored_sticks={stored_sticks} source_reserved={source_reserved}"
                    );
                    assert_eq!(
                        available_workbench_input_resource(&mut world, bench_b, sticks),
                        Some(1u32.saturating_sub(source_reserved)),
                        "source_reserved={source_reserved}"
                    );
                    assert_eq!(
                        available_work_order_output_capacity(&mut world, bench_a),
                        None,
                        "output_reserved={output_reserved}"
                    );
                    assert_eq!(
                        available_work_order_output_capacity(&mut world, bench_b),
                        Some(2u32.saturating_sub(output_reserved)),
                        "output_reserved={output_reserved}"
                    );
                }
            }
        }
    }
}

#[test]
fn completed_workbench_output_and_unload_capacity_sweeps_track_matching_reservations() {
    let dried_fish = test_id("dried_fish");
    let recipe_output_capacity = purpose("recipe_output_capacity");
    let completed_workbench_output_source = purpose("completed_workbench_output_source");
    let workbench_unload_output_capacity = purpose("workbench_unload_output_capacity");
    for stored_output in 0u32..=3 {
        for source_reserved in 0u32..=4 {
            for unload_reserved in 0u32..=4 {
                for attended_reserved in 0u32..=2 {
                    for output_capacity in 0u32..=6 {
                        let (mut world, settlement, owner, workstation) =
                            setup_workstation_query_case(4, output_capacity);
                        let (_, workbenches) = install_workstation_storage_entities(
                            &mut world,
                            workstation,
                            Some(BelongsToSettlement(settlement)),
                            WorkstationBuffers::default(),
                            vec![WorkstationWorkbenchState {
                                lifecycle: WorkstationWorkbenchLifecycle::ReadyToUnload,
                                assignment: Some(WorkstationWorkbenchAssignment {
                                    recipe: crate::gameplay::crafting::DRY_FISH,
                                }),
                                inventory: {
                                    let mut inventory = Inventory::default();
                                    inventory.add_stable(dried_fish, stored_output);
                                    inventory
                                },
                                unattended_process: None,
                            }],
                        );
                        let workbench = workbenches.as_slice()[0];

                        spawn_reservation(
                            &mut world,
                            settlement,
                            owner,
                            workbench,
                            ReservationSpawnSpec {
                                resource: dried_fish,
                                amount: source_reserved,
                                kind: ReservationKind::Source,
                                purpose: completed_workbench_output_source,
                            },
                        );
                        spawn_reservation(
                            &mut world,
                            settlement,
                            owner,
                            workstation,
                            ReservationSpawnSpec {
                                resource: dried_fish,
                                amount: unload_reserved,
                                kind: ReservationKind::Destination,
                                purpose: workbench_unload_output_capacity,
                            },
                        );
                        spawn_reservation(
                            &mut world,
                            settlement,
                            owner,
                            workstation,
                            ReservationSpawnSpec {
                                resource: dried_fish,
                                amount: attended_reserved,
                                kind: ReservationKind::Destination,
                                purpose: recipe_output_capacity,
                            },
                        );

                        assert_eq!(
                            available_completed_workbench_output_resource(
                                &mut world, workbench, dried_fish,
                            ),
                            Some(stored_output.saturating_sub(source_reserved)),
                            "stored_output={stored_output} source_reserved={source_reserved}"
                        );
                        assert_eq!(
                            available_workstation_output_capacity(&mut world, workstation),
                            Some(
                                output_capacity.saturating_sub(
                                    unload_reserved.saturating_add(attended_reserved)
                                )
                            ),
                            "output_capacity={output_capacity} unload_reserved={unload_reserved} attended_reserved={attended_reserved}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn hunt_target_availability_sweep_requires_live_unreserved_prey() {
    for life_state in [LifeState::Alive, LifeState::Dead] {
        for reserved in 0u32..=2 {
            let mut world = World::new();
            world.init_resource::<crate::gameplay::world::WildlifeSpeciesRegistry>();
            let settlement = world
                .spawn(SettlementBundle::new(SettlementId::new(1), "Hunters"))
                .id();
            let owner = world
                .spawn((
                    Name::new("Hunter"),
                    Citizen,
                    BelongsToSettlement(settlement),
                ))
                .id();
            let prey = world
                .spawn((
                    Name::new("Deer"),
                    Wildlife,
                    WildlifeSpeciesId::from_authored_key("deer"),
                    CarcassDrop::for_species(WildlifeSpeciesId::from_authored_key("deer")).unwrap(),
                    life_state,
                    GridPosition::new(3, 3),
                ))
                .id();

            let reserved_split = reserved / 2;
            spawn_reservation(
                &mut world,
                settlement,
                owner,
                prey,
                ReservationSpawnSpec {
                    resource: test_id("raw_fish"),
                    amount: reserved_split,
                    kind: ReservationKind::Source,
                    purpose: purpose("hunt_target"),
                },
            );
            spawn_reservation(
                &mut world,
                settlement,
                owner,
                prey,
                ReservationSpawnSpec {
                    resource: test_id("raw_fish"),
                    amount: reserved - reserved_split,
                    kind: ReservationKind::Source,
                    purpose: purpose("hunt_target"),
                },
            );

            assert_eq!(
                available_hunt_target(&mut world, prey),
                (life_state == LifeState::Alive).then_some(1u32.saturating_sub(reserved)),
                "life_state={life_state:?} reserved={reserved}"
            );
        }
    }
}

#[test]
fn unseen_hunt_target_availability_requires_current_visibility() {
    let mut world = World::new();
    world.init_resource::<crate::gameplay::world::WildlifeSpeciesRegistry>();
    world.spawn((
        crate::gameplay::world::WorldMap,
        crate::gameplay::world::NavigationGrid::new(UVec2::new(8, 8), 1),
    ));
    let prey = world
        .spawn((
            Name::new("Deer"),
            Wildlife,
            WildlifeSpeciesId::from_authored_key("deer"),
            CarcassDrop::for_species(WildlifeSpeciesId::from_authored_key("deer")).unwrap(),
            LifeState::Alive,
            GridPosition::new(3, 3),
            crate::prelude::PhysicalPosition(Vec2::new(3.5, 3.5)),
        ))
        .id();

    crate::gameplay::world::testing::exploration::discover_cells_for_tests(
        &mut world,
        [GridPosition::new(3, 3)],
    );
    assert_eq!(available_hunt_target(&mut world, prey), None);

    crate::gameplay::world::testing::exploration::reveal_cells_for_tests(
        &mut world,
        [GridPosition::new(3, 3)],
    );
    assert_eq!(available_hunt_target(&mut world, prey), Some(1));
}

#[test]
fn reservation_retargeting_sweep_keeps_reverse_relationship_indexes_in_sync() {
    let mut world = World::new();
    world.init_resource::<crate::gameplay::world::WildlifeSpeciesRegistry>();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(1), "Founders"))
        .id();
    let owner_a = world
        .spawn((
            Name::new("Owner A"),
            Citizen,
            BelongsToSettlement(settlement),
        ))
        .id();
    let owner_b = world
        .spawn((
            Name::new("Owner B"),
            Citizen,
            BelongsToSettlement(settlement),
        ))
        .id();
    let target_a = world
        .spawn((
            Name::new("Target A"),
            BelongsToSettlement(settlement),
            StorageAccess::Public,
        ))
        .id();
    let target_b = world
        .spawn((
            Name::new("Target B"),
            BelongsToSettlement(settlement),
            StorageAccess::Public,
        ))
        .id();
    let reservation = world
        .spawn((
            Name::new("Retargeted reservation"),
            ResourceReservation,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(owner_a),
            ReservesTarget(target_a),
            Reservation {
                resource: test_id("raw_fish"),
                amount: 1,
                kind: ReservationKind::Source,
                purpose: purpose("food_source"),
            },
        ))
        .id();

    assert!(owner_holds(&world, owner_a, reservation));
    assert!(!owner_holds(&world, owner_b, reservation));
    assert!(target_tracks(&world, target_a, reservation));
    assert!(!target_tracks(&world, target_b, reservation));

    for (owner, target, previous_owner, previous_target) in [
        (owner_a, target_b, owner_a, target_a),
        (owner_b, target_a, owner_a, target_b),
        (owner_b, target_b, owner_b, target_a),
    ] {
        world
            .entity_mut(reservation)
            .insert((HeldByReservationOwner(owner), ReservesTarget(target)));

        assert!(
            owner_holds(&world, owner, reservation),
            "new owner {owner:?} should hold {reservation:?}"
        );
        assert!(
            !owner_holds(&world, previous_owner, reservation) || previous_owner == owner,
            "previous owner {previous_owner:?} should no longer hold {reservation:?}"
        );
        assert!(
            target_tracks(&world, target, reservation),
            "new target {target:?} should track {reservation:?}"
        );
        assert!(
            !target_tracks(&world, previous_target, reservation) || previous_target == target,
            "previous target {previous_target:?} should no longer track {reservation:?}"
        );
    }
}

#[test]
fn reserved_amount_sweep_filters_by_target_resource_kind_and_purpose() {
    let sticks = test_id("sticks");
    let stone = test_id("stone");
    let public_storage_source = purpose("public_storage_source");
    let tool_source = purpose("tool_source");
    for matching in 0u32..=4 {
        for wrong_target in 0u32..=3 {
            for wrong_resource in 0u32..=3 {
                for wrong_kind in 0u32..=3 {
                    for wrong_purpose in 0u32..=3 {
                        let (mut world, settlement, owner, storage) =
                            setup_reservation_target_case();
                        let other_storage = world
                            .spawn((Name::new("Other Target"), BelongsToSettlement(settlement)))
                            .id();

                        spawn_reservation(
                            &mut world,
                            settlement,
                            owner,
                            storage,
                            ReservationSpawnSpec {
                                resource: sticks,
                                amount: matching,
                                kind: ReservationKind::Source,
                                purpose: public_storage_source,
                            },
                        );
                        spawn_reservation(
                            &mut world,
                            settlement,
                            owner,
                            other_storage,
                            ReservationSpawnSpec {
                                resource: sticks,
                                amount: wrong_target,
                                kind: ReservationKind::Source,
                                purpose: public_storage_source,
                            },
                        );
                        spawn_reservation(
                            &mut world,
                            settlement,
                            owner,
                            storage,
                            ReservationSpawnSpec {
                                resource: stone,
                                amount: wrong_resource,
                                kind: ReservationKind::Source,
                                purpose: public_storage_source,
                            },
                        );
                        spawn_reservation(
                            &mut world,
                            settlement,
                            owner,
                            storage,
                            ReservationSpawnSpec {
                                resource: sticks,
                                amount: wrong_kind,
                                kind: ReservationKind::Destination,
                                purpose: public_storage_source,
                            },
                        );
                        spawn_reservation(
                            &mut world,
                            settlement,
                            owner,
                            storage,
                            ReservationSpawnSpec {
                                resource: sticks,
                                amount: wrong_purpose,
                                kind: ReservationKind::Source,
                                purpose: tool_source,
                            },
                        );

                        assert_eq!(
                            reserved_amount(
                                &world,
                                storage,
                                Some(sticks),
                                ReservationKind::Source,
                                &[public_storage_source],
                            ),
                            matching,
                            "matching={matching} wrong_target={wrong_target} wrong_resource={wrong_resource} wrong_kind={wrong_kind} wrong_purpose={wrong_purpose}"
                        );
                    }
                }
            }
        }
    }
}
