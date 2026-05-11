use super::super::prelude::*;
use crate::prelude::ResourceId;

pub fn available_inventory_amount(
    world: &World,
    entity: Entity,
    resource: impl Into<ResourceId>,
    reservation_purposes: &[ReservationPurposeId],
) -> Option<u32> {
    let resource = resource.into();
    let stored_amount = world.get::<Inventory>(entity)?.amount(resource);
    let reserved = reserved_amount(
        world,
        entity,
        Some(resource),
        ReservationKind::Source,
        reservation_purposes,
    );
    Some(stored_amount.saturating_sub(reserved))
}

pub fn available_public_storage_capacity(world: &World, entity: Entity) -> Option<u32> {
    let capacity = world.get::<PublicStorageCapacity>(entity)?.0;
    let stored_amount = world.get::<Inventory>(entity)?.total_amount();
    let reserved = reserved_amount(
        world,
        entity,
        None,
        ReservationKind::Destination,
        &[reservation_purposes::PUBLIC_STORAGE_CAPACITY],
    );
    Some(capacity.saturating_sub(stored_amount.saturating_add(reserved)))
}

#[cfg(test)]
pub fn available_node_amount(
    world: &mut World,
    entity: Entity,
    resource: impl Into<ResourceId>,
) -> Option<u32> {
    let resource = resource.into();
    let source = crate::gameplay::world::testing::harvest::with_harvest_source_resolver(
        world,
        |resolver| resolver.harvest_source_state_for_resource(entity, resource),
    )?;
    let source_is_known =
        crate::gameplay::world::testing::harvest::with_harvest_source_resolver(world, |resolver| {
            resolver
                .exploration_read()
                .is_none_or(|exploration| source.is_known(exploration))
        });
    if !source_is_known {
        return None;
    }
    let source_facet = source.primary_facet_entity();

    let reserved = reserved_amount(
        world,
        source_facet,
        Some(resource),
        ReservationKind::Source,
        &[reservation_purposes::HARVEST_SOURCE],
    );
    Some(source.remaining().saturating_sub(reserved))
}

pub fn available_hunt_target(world: &mut World, entity: Entity) -> Option<u32> {
    let has_wildlife = world.get::<Wildlife>(entity).is_some();
    let species = world.get::<WildlifeSpeciesId>(entity).copied();
    let maturity_stage = world.get::<LivingMaturityStage>(entity).copied();
    let life_state = world.get::<LifeState>(entity).copied();
    let grid_position = world.get::<world::GridPosition>(entity).copied();
    let wildlife_registry = world.resource::<world::WildlifeSpeciesRegistry>();

    if !has_wildlife
        || !species
            .is_some_and(|species| wildlife_registry.is_huntable_at_stage(species, maturity_stage))
        || !life_state.is_some_and(|s| s == LifeState::Alive)
    {
        return None;
    }

    let navigation = {
        let mut nav_query = world.query_filtered::<&world::NavigationGrid, With<world::WorldMap>>();
        nav_query.iter(world).next().cloned()
    };
    let physical_position = world.get::<PhysicalPosition>(entity).copied();
    let position = navigation
        .as_ref()
        .and_then(|navigation| {
            physical_position.and_then(|position| navigation.world_to_cell(position.0))
        })
        .or(grid_position);
    let visible = if let Some(exploration) = world.get_resource::<world::WorldExplorationState>() {
        position.is_some_and(|position| {
            world::WorldExplorationRead::from_state(exploration).dynamic_entity_is_visible(position)
        })
    } else {
        position.is_some()
    };
    if !visible {
        return None;
    }

    let reserved = reserved_amount(
        world,
        entity,
        None,
        ReservationKind::Source,
        &[reservation_purposes::HUNT_TARGET],
    );
    Some(1u32.saturating_sub(reserved))
}

#[cfg(test)]
pub fn available_construction_demand(
    world: &World,
    site: Entity,
    resource: impl Into<ResourceId>,
) -> Option<u32> {
    let resource = resource.into();
    let outstanding = outstanding_construction_demand(world, site, resource)?;
    let reserved = reserved_amount(
        world,
        site,
        Some(resource),
        ReservationKind::Destination,
        &[reservation_purposes::CONSTRUCTION_DEMAND],
    );
    Some(outstanding.saturating_sub(reserved))
}

pub fn outstanding_construction_demand(
    world: &World,
    site: Entity,
    resource: impl Into<ResourceId>,
) -> Option<u32> {
    let resource = resource.into();
    let requirements = world.get::<ConstructionMaterialRequirements>(site)?;
    if !requirements.iter().any(|cost| cost.resource == resource) {
        return None;
    }

    Some(requirements.outstanding_amount(world.get::<Inventory>(site)?, resource))
}

fn with_workstation_query_context<T>(
    world: &mut World,
    read: impl for<'w, 's> FnOnce(&ConstructionQueries<'w, 's>, &ReservationQueries<'w, 's>) -> T,
) -> T {
    let mut system_state = SystemState::<(ConstructionQueries, ReservationQueries)>::new(world);
    let (construction, reservations) = system_state.get(world);
    read(&construction, &reservations)
}

pub fn available_workstation_input_demand(
    world: &mut World,
    workstation: Entity,
    resource: impl Into<ResourceId>,
) -> Option<u32> {
    let resource = resource.into();
    with_workstation_query_context(world, |construction, reservations| {
        construction.available_workstation_input_demand(reservations, workstation, resource)
    })
}

pub fn available_workbench_input_demand(
    world: &mut World,
    workbench: Entity,
    resource: impl Into<ResourceId>,
) -> Option<u32> {
    let resource = resource.into();
    with_workstation_query_context(world, |construction, reservations| {
        construction.available_workbench_input_demand(reservations, workbench, resource)
    })
}

pub fn available_workstation_input_capacity(world: &mut World, workstation: Entity) -> Option<u32> {
    with_workstation_query_context(world, |construction, reservations| {
        construction.available_workstation_input_capacity(reservations, workstation)
    })
}

pub fn available_workstation_output_capacity(
    world: &mut World,
    workstation: Entity,
) -> Option<u32> {
    with_workstation_query_context(world, |construction, reservations| {
        construction.available_workstation_output_capacity(reservations, workstation)
    })
}

pub fn available_workstation_input_resource(
    world: &mut World,
    workstation: Entity,
    resource: impl Into<ResourceId>,
) -> Option<u32> {
    let resource = resource.into();
    with_workstation_query_context(world, |construction, reservations| {
        construction.available_workstation_input_resource(reservations, workstation, resource)
    })
}

pub fn available_workbench_input_resource(
    world: &mut World,
    workbench: Entity,
    resource: impl Into<ResourceId>,
) -> Option<u32> {
    let resource = resource.into();
    with_workstation_query_context(world, |construction, reservations| {
        construction.available_workbench_input_resource(reservations, workbench, resource)
    })
}

pub fn available_completed_workbench_output_resource(
    world: &mut World,
    workbench: Entity,
    resource: impl Into<ResourceId>,
) -> Option<u32> {
    let resource = resource.into();
    with_workstation_query_context(world, |construction, reservations| {
        construction.available_completed_workbench_output_resource(
            reservations,
            workbench,
            resource,
        )
    })
}

pub fn available_workstation_output_resource(
    world: &mut World,
    workstation: Entity,
    resource: impl Into<ResourceId>,
) -> Option<u32> {
    let resource = resource.into();
    with_workstation_query_context(world, |construction, reservations| {
        construction.available_workstation_output_resource(reservations, workstation, resource)
    })
}

pub fn available_work_order_output_capacity(world: &mut World, workbench: Entity) -> Option<u32> {
    with_workstation_query_context(world, |construction, reservations| {
        construction.available_work_order_output_capacity(reservations, workbench)
    })
}

pub fn reserved_amount(
    world: &World,
    target: Entity,
    resource: Option<ResourceId>,
    kind: ReservationKind,
    purposes: &[ReservationPurposeId],
) -> u32 {
    world
        .get::<TargetedByReservations>(target)
        .map_or_else(Vec::new, |tracked| tracked.iter().collect())
        .into_iter()
        .filter_map(|reservation_entity| {
            let reservation = world.get::<Reservation>(reservation_entity)?;
            let state = world.get::<ReservationState>(reservation_entity)?;
            if !state.is_active() {
                return None;
            }

            if resource.is_none_or(|resource| reservation.resource == resource)
                && reservation.kind == kind
                && purposes.contains(&reservation.purpose)
            {
                Some(reservation.amount)
            } else {
                None
            }
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::construction::workstation::{
        WorkstationBuffers, WorkstationWorkbenchAssignment, WorkstationWorkbenchLifecycle,
        WorkstationWorkbenchState,
    };
    use crate::prelude::*;

    #[test]
    fn workstation_input_demand_uses_loaded_catalog_for_workstation_only_recipe_inputs() {
        let mut world = World::default();
        world.insert_resource(crate::prelude::test_recipe_catalog());
        world.insert_resource(crate::gameplay::construction::test_construction_catalog());

        let workstation = world
            .spawn((
                crate::gameplay::construction::prelude::Building::from(
                    crate::gameplay::construction::prelude::BuildingContentId::from("campfire"),
                ),
                crate::gameplay::construction::components::AllowedWorkstationRoutes::new(vec![
                    crate::gameplay::construction::catalog::WorkstationRouteId::from("cooking"),
                ]),
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 6,
                    output_buffer_capacity: 6,
                },
            ))
            .id();
        crate::gameplay::construction::install_workstation_buffer_entities(
            &mut world,
            workstation,
            None,
            WorkstationBuffers::default(),
        );
        let primitive_workstation = world
            .spawn((
                crate::gameplay::construction::prelude::Building::from(
                    crate::gameplay::construction::prelude::BuildingContentId::from(
                        "crafting_station",
                    ),
                ),
                crate::gameplay::construction::components::AllowedWorkstationRoutes::new(vec![
                    crate::gameplay::construction::catalog::WorkstationRouteId::from(
                        "primitive_crafting",
                    ),
                ]),
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 6,
                    output_buffer_capacity: 6,
                },
            ))
            .id();
        crate::gameplay::construction::install_workstation_buffer_entities(
            &mut world,
            primitive_workstation,
            None,
            WorkstationBuffers::default(),
        );

        assert_eq!(
            available_workstation_input_demand(&mut world, workstation, test_id("raw_fish"),),
            Some(1)
        );
        assert_eq!(
            available_workstation_input_demand(&mut world, workstation, test_id("sticks"),),
            None
        );
        assert_eq!(
            available_workstation_input_demand(
                &mut world,
                primitive_workstation,
                test_id("sticks"),
            ),
            Some(3)
        );
    }

    #[test]
    fn workbench_queries_track_matching_reservations_on_assigned_workbenches() {
        let mut world = World::default();
        world.insert_resource(crate::prelude::test_recipe_catalog());
        let settlement = world.spawn_empty().id();
        let owner = world.spawn_empty().id();
        let workstation = world
            .spawn((
                settlement::BelongsToSettlement(settlement),
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 2,
                    input_buffer_capacity: 6,
                    output_buffer_capacity: 5,
                },
            ))
            .id();
        let (_, workbenches) = crate::gameplay::construction::install_workstation_storage_entities(
            &mut world,
            workstation,
            Some(settlement::BelongsToSettlement(settlement)),
            WorkstationBuffers::new(Inventory::default(), {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("stone"), 2);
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
                        inventory.add_stable(test_id("sticks"), 1);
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
                        inventory.add_stable(test_id("sticks"), 1);
                        inventory.add_stable(test_id("stone"), 1);
                        inventory
                    },
                    unattended_process: None,
                },
            ],
        );
        let bench_a = workbenches.as_slice()[0];
        let bench_b = workbenches.as_slice()[1];
        world.spawn((
            ReservationState::Active,
            economy::ResourceReservation,
            economy::HeldByReservationOwner(owner),
            economy::ReservesTarget(bench_a),
            Reservation {
                resource: test_id("stone"),
                amount: 1,
                kind: ReservationKind::Destination,
                purpose: reservation_purposes::WORKBENCH_INPUT_DEMAND,
            },
        ));
        world.spawn((
            ReservationState::Active,
            economy::ResourceReservation,
            economy::HeldByReservationOwner(owner),
            economy::ReservesTarget(bench_b),
            Reservation {
                resource: test_id("sticks"),
                amount: 1,
                kind: ReservationKind::Source,
                purpose: reservation_purposes::WORKBENCH_INPUT_SOURCE,
            },
        ));
        world.spawn((
            ReservationState::Active,
            economy::ResourceReservation,
            economy::HeldByReservationOwner(owner),
            economy::ReservesTarget(workstation),
            Reservation {
                resource: test_id("stone"),
                amount: 1,
                kind: ReservationKind::Destination,
                purpose: reservation_purposes::RECIPE_OUTPUT_CAPACITY,
            },
        ));
        world.spawn((
            ReservationState::Active,
            economy::ResourceReservation,
            economy::HeldByReservationOwner(owner),
            economy::ReservesTarget(bench_b),
            Reservation {
                resource: test_id("stone"),
                amount: 1,
                kind: ReservationKind::Destination,
                purpose: reservation_purposes::WORK_ORDER_OUTPUT_CAPACITY,
            },
        ));

        assert_eq!(
            available_workbench_input_demand(&mut world, bench_a, test_id("stone")),
            Some(0)
        );
        assert_eq!(
            available_workbench_input_resource(&mut world, bench_a, test_id("sticks")),
            None
        );
        assert_eq!(
            available_workbench_input_resource(&mut world, bench_b, test_id("sticks")),
            Some(0)
        );
        assert_eq!(
            available_work_order_output_capacity(&mut world, bench_a),
            None
        );
        assert_eq!(
            available_work_order_output_capacity(&mut world, bench_b),
            Some(1)
        );
    }

    #[test]
    fn completed_workbench_output_availability_tracks_matching_reservations() {
        let mut world = World::default();
        world.insert_resource(crate::prelude::test_recipe_catalog());
        let settlement = world.spawn_empty().id();
        let owner = world.spawn_empty().id();
        let workstation = world
            .spawn((
                settlement::BelongsToSettlement(settlement),
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 4,
                    output_buffer_capacity: 5,
                },
            ))
            .id();
        let duration = GameTimeDuration::from_hours(12);
        let (_, workbenches) = crate::gameplay::construction::install_workstation_storage_entities(
            &mut world,
            workstation,
            Some(settlement::BelongsToSettlement(settlement)),
            WorkstationBuffers::default(),
            vec![WorkstationWorkbenchState {
                lifecycle: WorkstationWorkbenchLifecycle::ReadyToUnload,
                assignment: Some(WorkstationWorkbenchAssignment {
                    recipe: crate::gameplay::crafting::DRY_FISH,
                }),
                inventory: {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("dried_fish"), 2);
                    inventory
                },
                unattended_process: Some(
                    crate::gameplay::construction::workstation::UnattendedRecipeProcess::from_duration(
                        crate::gameplay::crafting::DRY_FISH,
                        duration,
                        vec![ResourceAmount::new(test_id("dried_fish"), 2)],
                    ),
                ),
            }],
        );
        let workbench = workbenches.as_slice()[0];
        world.spawn((
            ReservationState::Active,
            economy::ResourceReservation,
            economy::HeldByReservationOwner(owner),
            economy::ReservesTarget(workbench),
            Reservation {
                resource: test_id("dried_fish"),
                amount: 1,
                kind: ReservationKind::Source,
                purpose: reservation_purposes::COMPLETED_WORKBENCH_OUTPUT_SOURCE,
            },
        ));

        assert_eq!(
            available_completed_workbench_output_resource(
                &mut world,
                workbench,
                test_id("dried_fish"),
            ),
            Some(1)
        );
        assert_eq!(
            available_completed_workbench_output_resource(
                &mut world,
                workbench,
                test_id("raw_fish"),
            ),
            Some(0)
        );
    }
}
