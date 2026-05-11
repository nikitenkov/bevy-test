use crate::prelude::*;

use super::carry::{
    FreshInventoryContext, add_worker_fresh_inventory_cmd, add_worker_inventory_stacks_cmd,
    clear_worker_carry_state_cmd, mark_worker_carry_recovery_cmd, stack_amount,
};

#[derive(Debug, Clone, PartialEq)]
pub enum TransferOutcome {
    Accepted {
        accepted: u32,
    },
    Partial {
        accepted: u32,
        leftovers: Vec<InventoryStack>,
    },
    Rejected {
        returned: Vec<InventoryStack>,
    },
}

pub fn classify_transfer_outcome(
    removed_stacks: Vec<InventoryStack>,
    accepted: Option<(u32, Vec<InventoryStack>)>,
) -> TransferOutcome {
    let Some((accepted, leftovers)) = accepted else {
        return TransferOutcome::Rejected {
            returned: removed_stacks,
        };
    };

    if accepted == 0 {
        return TransferOutcome::Rejected {
            returned: if leftovers.is_empty() {
                removed_stacks
            } else {
                leftovers
            },
        };
    }

    if leftovers.is_empty() {
        TransferOutcome::Accepted { accepted }
    } else {
        TransferOutcome::Partial {
            accepted,
            leftovers,
        }
    }
}

pub fn finalize_worker_delivery(
    commands: &mut Commands,
    worker: Entity,
    resource: ResourceId,
    removed_stacks: Vec<InventoryStack>,
    accepted: Option<(u32, Vec<InventoryStack>)>,
    citizen_inventories: &mut Query<&mut Inventory, With<Citizen>>,
) -> Result<TransferOutcome, ActivityFailureReason> {
    match classify_transfer_outcome(removed_stacks, accepted) {
        TransferOutcome::Accepted { accepted } => {
            let inventory = citizen_inventories.get(worker).ok();
            clear_worker_carry_state_cmd(commands, worker, inventory);
            Ok(TransferOutcome::Accepted { accepted })
        }
        TransferOutcome::Partial {
            accepted,
            leftovers,
        } => {
            let mut inventory = citizen_inventories.get_mut(worker).ok();
            add_worker_inventory_stacks_cmd(
                commands,
                worker,
                inventory.as_deref_mut(),
                resource,
                leftovers.clone(),
            );
            let inventory = citizen_inventories.get(worker).ok();
            mark_worker_carry_recovery_cmd(commands, worker, inventory);
            Ok(TransferOutcome::Partial {
                accepted,
                leftovers,
            })
        }
        TransferOutcome::Rejected { returned } => {
            let mut inventory = citizen_inventories.get_mut(worker).ok();
            add_worker_inventory_stacks_cmd(
                commands,
                worker,
                inventory.as_deref_mut(),
                resource,
                returned.clone(),
            );
            Err(ActivityFailureReason::InvalidDestination)
        }
    }
}

pub fn finalize_worker_pickup(
    commands: &mut Commands,
    worker: Entity,
    resource: ResourceId,
    removed_stacks: Vec<InventoryStack>,
    citizen_inventories: &mut Query<&mut Inventory, With<Citizen>>,
) -> Result<TransferOutcome, ActivityFailureReason> {
    let accepted = stack_amount(&removed_stacks);
    if accepted == 0 {
        return Err(ActivityFailureReason::MissingResource);
    }

    let mut inventory = citizen_inventories.get_mut(worker).ok();
    add_worker_inventory_stacks_cmd(
        commands,
        worker,
        inventory.as_deref_mut(),
        resource,
        removed_stacks,
    );
    Ok(TransferOutcome::Accepted { accepted })
}

pub fn finalize_fresh_worker_pickup(
    commands: &mut Commands,
    worker: Entity,
    resource: ResourceId,
    harvested: u32,
    freshness: FreshInventoryContext<'_>,
    citizen_inventories: &mut Query<&mut Inventory, With<Citizen>>,
) -> Result<TransferOutcome, ActivityFailureReason> {
    if harvested == 0 {
        return Err(ActivityFailureReason::MissingResource);
    }

    let mut inventory = citizen_inventories.get_mut(worker).ok();
    add_worker_fresh_inventory_cmd(
        commands,
        worker,
        inventory.as_deref_mut(),
        resource,
        harvested,
        freshness,
    );
    Ok(TransferOutcome::Accepted {
        accepted: harvested,
    })
}

pub fn finalize_capacity_limited_delivery(
    commands: &mut Commands,
    worker: Entity,
    resource: ResourceId,
    removed_stacks: Vec<InventoryStack>,
    remaining_capacity: u32,
    destination_inventory: &mut Inventory,
    citizen_inventories: &mut Query<&mut Inventory, With<Citizen>>,
) -> Result<TransferOutcome, ActivityFailureReason> {
    let accepted = accept_into_inventory(
        remaining_capacity,
        destination_inventory,
        resource,
        removed_stacks.clone(),
    );
    finalize_worker_delivery(
        commands,
        worker,
        resource,
        removed_stacks,
        Some(accepted),
        citizen_inventories,
    )
}

fn accept_into_inventory(
    remaining_capacity: u32,
    inventory: &mut Inventory,
    resource: ResourceId,
    stacks: Vec<InventoryStack>,
) -> (u32, Vec<InventoryStack>) {
    let amount = stack_amount(&stacks);
    let accepted = amount.min(remaining_capacity);
    if accepted == 0 {
        return (accepted, stacks);
    }

    let (accepted_stacks, leftover_stacks) = split_inventory_stacks(stacks, accepted);
    inventory.add_stacks(resource, accepted_stacks);
    (accepted, leftover_stacks)
}

fn split_inventory_stacks(
    stacks: Vec<InventoryStack>,
    accepted_amount: u32,
) -> (Vec<InventoryStack>, Vec<InventoryStack>) {
    let mut remaining = accepted_amount;
    let mut accepted = Vec::new();
    let mut leftovers = Vec::new();

    for stack in stacks {
        if remaining == 0 {
            leftovers.push(stack);
            continue;
        }

        let accepted_from_stack = stack.amount.min(remaining);
        if accepted_from_stack > 0 {
            accepted.push(InventoryStack::with_spoilage_time(
                accepted_from_stack,
                stack.spoilage_time,
            ));
            remaining -= accepted_from_stack;
        }

        let leftover = stack.amount.saturating_sub(accepted_from_stack);
        if leftover > 0 {
            leftovers.push(InventoryStack::with_spoilage_time(
                leftover,
                stack.spoilage_time,
            ));
        }
    }

    (accepted, leftovers)
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::gameplay::economy::{
        apply_worker_carry_state_request, authored_storage_access, storage_access_role_ids, test_id,
    };

    fn apply_pending_carry_request(world: &mut World, worker: Entity) {
        let Some(request) = world.get::<UpdateWorkerCarryStateRequest>(worker).copied() else {
            return;
        };
        apply_worker_carry_state_request(world, request);
        world
            .entity_mut(worker)
            .remove::<UpdateWorkerCarryStateRequest>();
    }

    #[test]
    fn classify_transfer_outcome_reports_partial_leftovers_with_spoilage_metadata() {
        let spoilage = Some(GameTime::new(
            1,
            crate::gameplay::world::Season::Autumn,
            2,
            4,
        ));
        let outcome = classify_transfer_outcome(
            vec![
                InventoryStack::with_spoilage_time(5, spoilage),
                InventoryStack::with_spoilage_time(3, None),
            ],
            Some((6, vec![InventoryStack::with_spoilage_time(2, spoilage)])),
        );

        assert_eq!(
            outcome,
            TransferOutcome::Partial {
                accepted: 6,
                leftovers: vec![InventoryStack::with_spoilage_time(2, spoilage)],
            }
        );
    }

    #[test]
    fn finalize_worker_delivery_rolls_back_rejected_spoilage_stacks() {
        let mut world = World::new();
        let worker = world.spawn(Citizen).id();
        let spoilage = Some(GameTime::new(
            1,
            crate::gameplay::world::Season::Autumn,
            2,
            4,
        ));
        let removed = vec![
            InventoryStack::with_spoilage_time(2, spoilage),
            InventoryStack::with_spoilage_time(1, None),
        ];

        let mut state: SystemState<(Commands, Query<&mut Inventory, With<Citizen>>)> =
            SystemState::new(&mut world);
        let result = {
            let (mut commands, mut citizen_invs) = state.get_mut(&mut world);
            finalize_worker_delivery(
                &mut commands,
                worker,
                test_id("sticks"),
                removed.clone(),
                None,
                &mut citizen_invs,
            )
        };
        state.apply(&mut world);
        apply_pending_carry_request(&mut world, worker);

        let mut expected = Inventory::default();
        expected.add_stacks(test_id("sticks"), removed.clone());
        assert_eq!(result, Err(ActivityFailureReason::InvalidDestination));
        assert_eq!(world.entity(worker).get::<Inventory>().unwrap(), &expected);
    }

    #[test]
    fn finalize_worker_delivery_marks_partial_leftovers_for_recovery() {
        let mut world = World::new();
        let worker = world
            .spawn((
                Citizen,
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 4);
                    inventory
                },
                StorageAccess::InTransit,
                SuppressPublicStorageHaulJobs,
            ))
            .id();
        let spoilage = Some(GameTime::new(
            1,
            crate::gameplay::world::Season::Winter,
            3,
            6,
        ));
        let leftovers = vec![InventoryStack::with_spoilage_time(1, spoilage)];

        let mut state: SystemState<(Commands, Query<&mut Inventory, With<Citizen>>)> =
            SystemState::new(&mut world);
        let result = {
            let (mut commands, mut citizen_invs) = state.get_mut(&mut world);
            finalize_worker_delivery(
                &mut commands,
                worker,
                test_id("sticks"),
                vec![InventoryStack::with_spoilage_time(4, None)],
                Some((3, leftovers.clone())),
                &mut citizen_invs,
            )
        };
        state.apply(&mut world);
        apply_pending_carry_request(&mut world, worker);

        assert_eq!(
            result,
            Ok(TransferOutcome::Partial {
                accepted: 3,
                leftovers: leftovers.clone(),
            })
        );
        let worker_ref = world.entity(worker);
        assert!(worker_ref.contains::<NeedsPublicStorageHauling>());
        assert!(!worker_ref.contains::<SuppressPublicStorageHaulJobs>());
        assert_eq!(
            worker_ref
                .get::<Inventory>()
                .unwrap()
                .amount(test_id("sticks")),
            5
        );
        assert_eq!(worker_ref.get::<Inventory>().unwrap(), &{
            let mut inventory = Inventory::default();
            inventory.add_stacks(
                test_id("sticks"),
                [
                    InventoryStack::with_spoilage_time(4, None),
                    InventoryStack::with_spoilage_time(1, spoilage),
                ],
            );
            inventory
        });
    }

    #[test]
    fn finalize_capacity_limited_delivery_rolls_back_full_destinations_and_keeps_worker_carry_active()
     {
        let mut world = World::new();
        let worker = world.spawn((Citizen, StorageAccess::InTransit)).id();
        let spoilage = Some(GameTime::new(
            2,
            crate::gameplay::world::Season::Spring,
            4,
            3,
        ));
        let removed = vec![
            InventoryStack::with_spoilage_time(2, spoilage),
            InventoryStack::with_spoilage_time(1, None),
        ];
        let mut destination = Inventory::default();
        destination.add_stable(test_id("berries"), 4);

        let mut state: SystemState<(Commands, Query<&mut Inventory, With<Citizen>>)> =
            SystemState::new(&mut world);
        let result = {
            let (mut commands, mut citizen_invs) = state.get_mut(&mut world);
            finalize_capacity_limited_delivery(
                &mut commands,
                worker,
                test_id("sticks"),
                removed.clone(),
                0,
                &mut destination,
                &mut citizen_invs,
            )
        };
        state.apply(&mut world);
        apply_pending_carry_request(&mut world, worker);

        assert_eq!(result, Err(ActivityFailureReason::InvalidDestination));
        assert_eq!(destination.amount(test_id("sticks")), 0);
        let worker_ref = world.entity(worker);
        let mut expected = Inventory::default();
        expected.add_stacks(test_id("sticks"), removed);
        assert_eq!(worker_ref.get::<Inventory>().unwrap(), &expected);
        assert_eq!(
            worker_ref.get::<StorageAccess>(),
            Some(&authored_storage_access(
                storage_access_role_ids::WORKER_CARRY
            ))
        );
        assert!(worker_ref.contains::<SuppressPublicStorageHaulJobs>());
        assert!(!worker_ref.contains::<NeedsPublicStorageHauling>());
    }

    #[test]
    fn finalize_capacity_limited_delivery_preserves_partial_spoilage_and_marks_recovery() {
        let mut world = World::new();
        let worker = world
            .spawn((
                Citizen,
                Inventory::default(),
                StorageAccess::InTransit,
                SuppressPublicStorageHaulJobs,
            ))
            .id();
        let spoilage = Some(GameTime::new(
            2,
            crate::gameplay::world::Season::Summer,
            1,
            6,
        ));
        let removed = vec![
            InventoryStack::with_spoilage_time(2, spoilage),
            InventoryStack::with_spoilage_time(2, None),
        ];
        let mut destination = Inventory::default();
        destination.add_stable(test_id("berries"), 1);

        let mut state: SystemState<(Commands, Query<&mut Inventory, With<Citizen>>)> =
            SystemState::new(&mut world);
        let result = {
            let (mut commands, mut citizen_invs) = state.get_mut(&mut world);
            finalize_capacity_limited_delivery(
                &mut commands,
                worker,
                test_id("sticks"),
                removed,
                3,
                &mut destination,
                &mut citizen_invs,
            )
        };
        state.apply(&mut world);
        apply_pending_carry_request(&mut world, worker);

        let leftovers = vec![InventoryStack::with_spoilage_time(1, None)];
        assert_eq!(
            result,
            Ok(TransferOutcome::Partial {
                accepted: 3,
                leftovers: leftovers.clone(),
            })
        );
        assert_eq!(destination, {
            let mut expected = Inventory::default();
            expected.add_stable(test_id("berries"), 1);
            expected.add_stacks(
                test_id("sticks"),
                [
                    InventoryStack::with_spoilage_time(2, spoilage),
                    InventoryStack::with_spoilage_time(1, None),
                ],
            );
            expected
        });
        let worker_ref = world.entity(worker);
        assert_eq!(worker_ref.get::<Inventory>().unwrap(), &{
            let mut inventory = Inventory::default();
            inventory.add_stacks(test_id("sticks"), leftovers);
            inventory
        });
        assert_eq!(
            worker_ref.get::<StorageAccess>(),
            Some(&authored_storage_access(
                storage_access_role_ids::WORKER_CARRY
            ))
        );
        assert!(!worker_ref.contains::<SuppressPublicStorageHaulJobs>());
        assert!(worker_ref.contains::<NeedsPublicStorageHauling>());
    }
}
