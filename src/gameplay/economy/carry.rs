use crate::prelude::*;

use super::prelude::{
    EconomyTuning, ResourceCatalog, ResourceId, StorageAccessPolicyRegistry,
    authored_storage_access, default_storage_access_policy_registry, storage_access_role_ids,
};
use super::runtime_requests::UpdateWorkerCarryStateRequest;

#[derive(Clone, Copy)]
pub struct FreshInventoryContext<'a> {
    pub current_time: GameTime,
    pub config: &'a GameTimeConfig,
    pub catalog: &'a ResourceCatalog,
    pub tuning: &'a EconomyTuning,
}

impl<'a> FreshInventoryContext<'a> {
    pub const fn new(
        current_time: GameTime,
        config: &'a GameTimeConfig,
        catalog: &'a ResourceCatalog,
        tuning: &'a EconomyTuning,
    ) -> Self {
        Self {
            current_time,
            config,
            catalog,
            tuning,
        }
    }
}

fn queue_worker_carry_state_update(
    commands: &mut Commands,
    worker: Entity,
    requested_access: Option<StorageAccess>,
    suppress_public_storage_haul_jobs: bool,
    needs_public_storage_hauling: bool,
    clear_inventory: bool,
) {
    let request = UpdateWorkerCarryStateRequest::new(
        worker,
        requested_access,
        suppress_public_storage_haul_jobs,
        needs_public_storage_hauling,
        clear_inventory,
    );
    commands.entity(worker).insert(request);
}

pub fn try_apply_worker_carry_state_request(
    world: &mut World,
    request: UpdateWorkerCarryStateRequest,
) -> Result<(), InvalidStorageAccessTransition> {
    let current = world.get::<StorageAccess>(request.worker).copied();
    let next = if let Some(policy) = world.get_resource::<StorageAccessPolicyRegistry>() {
        policy.transition(
            current,
            request.requested_access,
            storage_access_role_ids::WORKER_CARRY,
        )?
    } else {
        default_storage_access_policy_registry().transition(
            current,
            request.requested_access,
            storage_access_role_ids::WORKER_CARRY,
        )?
    };
    {
        let mut entity = world.entity_mut(request.worker);
        match next {
            Some(access) => {
                entity.insert(access);
            }
            None => {
                entity.remove::<StorageAccess>();
            }
        }
        if request.clear_inventory {
            entity.remove::<Inventory>();
        }
        if request.suppress_public_storage_haul_jobs {
            entity.insert(SuppressPublicStorageHaulJobs);
        } else {
            entity.remove::<SuppressPublicStorageHaulJobs>();
        }
        if request.needs_public_storage_hauling {
            entity.insert(NeedsPublicStorageHauling);
        } else {
            entity.remove::<NeedsPublicStorageHauling>();
        }
    }
    Ok(())
}

pub fn apply_worker_carry_state_request(world: &mut World, request: UpdateWorkerCarryStateRequest) {
    try_apply_worker_carry_state_request(world, request).unwrap_or_else(|error| {
        panic!(
            "invalid storage access transition for {:?}: {error}",
            request.worker
        )
    });
}

fn ensure_worker_carrying_cmd(commands: &mut Commands, worker: Entity) {
    queue_worker_carry_state_update(
        commands,
        worker,
        Some(authored_storage_access(
            storage_access_role_ids::WORKER_CARRY,
        )),
        true,
        false,
        false,
    );
}

pub fn add_worker_fresh_inventory_cmd(
    commands: &mut Commands,
    worker: Entity,
    worker_inventory: Option<&mut Inventory>,
    resource: ResourceId,
    amount: u32,
    freshness: FreshInventoryContext<'_>,
) {
    match worker_inventory {
        Some(inv) => {
            inv.add(
                resource,
                amount,
                freshness.current_time,
                freshness.config,
                freshness.catalog,
                freshness.tuning,
            );
        }
        None => {
            let mut inv = Inventory::default();
            inv.add(
                resource,
                amount,
                freshness.current_time,
                freshness.config,
                freshness.catalog,
                freshness.tuning,
            );
            commands.entity(worker).insert(inv);
        }
    }
    crate::gameplay::settlement::queue_jobs_planning_inputs_dirty_entities(commands, [worker]);
    ensure_worker_carrying_cmd(commands, worker);
}

pub fn add_worker_inventory_stacks_cmd(
    commands: &mut Commands,
    worker: Entity,
    worker_inventory: Option<&mut Inventory>,
    resource: ResourceId,
    stacks: Vec<InventoryStack>,
) {
    if stacks.is_empty() {
        return;
    }
    match worker_inventory {
        Some(inv) => {
            inv.add_stacks(resource, stacks);
        }
        None => {
            let mut inv = Inventory::default();
            inv.add_stacks(resource, stacks);
            commands.entity(worker).insert(inv);
        }
    }
    crate::gameplay::settlement::queue_jobs_planning_inputs_dirty_entities(commands, [worker]);
    ensure_worker_carrying_cmd(commands, worker);
}

pub fn clear_worker_carry_state_cmd(
    commands: &mut Commands,
    worker: Entity,
    inventory: Option<&Inventory>,
) {
    if inventory.is_some_and(|inv| !inv.is_empty()) {
        return;
    }
    crate::gameplay::settlement::queue_jobs_planning_inputs_dirty_entities(commands, [worker]);
    commands.entity(worker).remove::<CarryRecoveryTarget>();
    queue_worker_carry_state_update(commands, worker, None, false, false, true);
}

pub fn mark_worker_carry_recovery_cmd(
    commands: &mut Commands,
    worker: Entity,
    inventory: Option<&Inventory>,
) {
    if !has_carried_inventory(inventory) {
        clear_worker_carry_state_cmd(commands, worker, inventory);
        return;
    }
    queue_worker_carry_state_update(
        commands,
        worker,
        Some(authored_storage_access(
            storage_access_role_ids::WORKER_CARRY,
        )),
        false,
        true,
        false,
    );
}

fn has_carried_inventory(inventory: Option<&Inventory>) -> bool {
    inventory.is_some_and(|inventory| !inventory.is_empty())
}

pub fn mark_worker_carrying(commands: &mut Commands, worker: Entity) {
    ensure_worker_carrying_cmd(commands, worker);
}

pub fn take_inventory_resource(
    inventory: &mut Inventory,
    resource: ResourceId,
    amount: u32,
) -> Vec<InventoryStack> {
    inventory.take(resource, amount)
}

pub fn take_workstation_output_resource(
    output_inventory: &mut Inventory,
    resource: ResourceId,
    amount: u32,
) -> Vec<InventoryStack> {
    output_inventory.take(resource, amount)
}

pub fn take_worker_inventory(
    inventory: Option<&mut Inventory>,
    resource: ResourceId,
    amount: u32,
) -> Vec<InventoryStack> {
    inventory.map_or_else(Vec::new, |inventory| inventory.take(resource, amount))
}

fn deliver_into_inventory(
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

pub fn deliver_to_public_storage(
    capacity: Option<PublicStorageCapacity>,
    inventory: &mut Inventory,
    resource: ResourceId,
    stacks: Vec<InventoryStack>,
) -> (u32, Vec<InventoryStack>) {
    let remaining_capacity = capacity.map_or(u32::MAX, |capacity| {
        capacity.0.saturating_sub(inventory.total_amount())
    });
    deliver_into_inventory(remaining_capacity, inventory, resource, stacks)
}

pub fn deliver_to_workstation_input(
    capacity: WorkstationCapacity,
    input_inventory: &mut Inventory,
    resource: ResourceId,
    stacks: Vec<InventoryStack>,
) -> (u32, Vec<InventoryStack>) {
    let remaining_capacity = capacity
        .input_buffer_capacity
        .saturating_sub(input_inventory.total_amount());
    deliver_into_inventory(remaining_capacity, input_inventory, resource, stacks)
}

pub fn stack_amount(stacks: &[InventoryStack]) -> u32 {
    stacks.iter().map(|stack| stack.amount).sum()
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
    use crate::gameplay::crafting::CRAFT_WOODEN_HARPOON;

    fn apply_pending_carry_request(world: &mut World, worker: Entity) {
        let Some(request) = world.get::<UpdateWorkerCarryStateRequest>(worker).copied() else {
            return;
        };
        super::try_apply_worker_carry_state_request(world, request)
            .expect("test carry requests should apply successfully");
        world
            .entity_mut(worker)
            .remove::<UpdateWorkerCarryStateRequest>();
    }

    #[test]
    fn portable_crafting_switches_carried_goods_into_suppressed_active_state() {
        let mut world = World::new();
        let resource_catalog = crate::gameplay::economy::test_resource_catalog();
        let economy_tuning = crate::gameplay::economy::test_economy_tuning();
        let recipe_catalog = crate::gameplay::crafting::test_recipe_catalog();
        let worker = world
            .spawn((
                Citizen,
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 2);
                    inventory
                },
                StorageAccess::InTransit,
                NeedsPublicStorageHauling,
                CarryRecoveryTarget {
                    resource: test_id("sticks"),
                    input_target: Entity::from_raw_u32(77).unwrap(),
                },
            ))
            .id();

        let mut state: SystemState<(Commands, Query<&mut Inventory, With<Citizen>>)> =
            SystemState::new(&mut world);
        let result = {
            let (mut commands, mut citizen_invs) = state.get_mut(&mut world);
            let mut inv = citizen_invs.get_mut(worker).ok();
            crate::gameplay::crafting::perform_recipe_portably(
                &mut commands,
                worker,
                inv.as_deref_mut(),
                CRAFT_WOODEN_HARPOON,
                &recipe_catalog,
                FreshInventoryContext::new(
                    GameTime::default(),
                    &GameTimeConfig::default(),
                    &resource_catalog,
                    &economy_tuning,
                ),
            )
        };
        state.apply(&mut world);
        apply_pending_carry_request(&mut world, worker);
        result.unwrap();

        let worker_ref = world.entity(worker);
        assert_eq!(
            worker_ref.get::<StorageAccess>(),
            Some(&StorageAccess::InTransit)
        );
        assert!(worker_ref.contains::<SuppressPublicStorageHaulJobs>());
        assert!(!worker_ref.contains::<NeedsPublicStorageHauling>());
        assert!(
            worker_ref
                .get::<Inventory>()
                .is_some_and(|inventory| !inventory.is_empty())
        );
    }

    #[test]
    fn public_storage_deposit_clears_carry_state_when_inventory_is_empty() {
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
                NeedsPublicStorageHauling,
            ))
            .id();
        let storage = world
            .spawn((Inventory::default(), StorageAccess::Public))
            .id();

        let mut state: SystemState<(
            Commands,
            Query<&mut Inventory, With<Citizen>>,
            Query<&mut Inventory, Without<Citizen>>,
            Query<&StorageAccess, Without<Citizen>>,
            Query<&PublicStorageCapacity>,
        )> = SystemState::new(&mut world);
        let result = {
            let (mut commands, mut citizen_invs, mut storage_invs, storage_accesses, capacities) =
                state.get_mut(&mut world);
            super::super::activity_observers::execute_public_storage_deposit_primitive(
                &mut commands,
                worker,
                storage,
                test_id("sticks"),
                4,
                &mut citizen_invs,
                &mut storage_invs,
                &storage_accesses,
                &capacities,
            )
        };
        state.apply(&mut world);
        apply_pending_carry_request(&mut world, worker);
        result.unwrap();

        let worker_ref = world.entity(worker);
        assert!(!worker_ref.contains::<Inventory>());
        assert!(!worker_ref.contains::<StorageAccess>());
        assert!(!worker_ref.contains::<SuppressPublicStorageHaulJobs>());
        assert!(!worker_ref.contains::<NeedsPublicStorageHauling>());
        assert!(!worker_ref.contains::<CarryRecoveryTarget>());
    }

    #[test]
    fn mark_worker_carrying_rejects_non_carry_access_states() {
        let mut world = World::new();
        let worker = world.spawn((Citizen, StorageAccess::Public)).id();

        let mut state: SystemState<Commands> = SystemState::new(&mut world);
        {
            let mut commands = state.get_mut(&mut world);
            mark_worker_carrying(&mut commands, worker);
        }
        state.apply(&mut world);
        let request = world
            .get::<UpdateWorkerCarryStateRequest>(worker)
            .copied()
            .expect("worker should have a pending carry request");
        let error = try_apply_worker_carry_state_request(&mut world, request)
            .expect_err("non-carry access states should return an explicit error");

        assert_eq!(
            error.to_string(),
            "invalid storage access transition for worker carry inventory: Some(Public) -> Some(InTransit)"
        );
    }

    #[test]
    fn carry_recovery_marks_worker_for_public_storage_hauling_without_suppression() {
        let mut world = World::new();
        let worker = world
            .spawn((
                Citizen,
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 2);
                    inventory
                },
                StorageAccess::InTransit,
                SuppressPublicStorageHaulJobs,
            ))
            .id();

        let mut state: SystemState<(Commands, Query<&Inventory, With<Citizen>>)> =
            SystemState::new(&mut world);
        {
            let (mut commands, inventories) = state.get_mut(&mut world);
            mark_worker_carry_recovery_cmd(&mut commands, worker, inventories.get(worker).ok());
        }
        state.apply(&mut world);
        apply_pending_carry_request(&mut world, worker);

        let worker_ref = world.entity(worker);
        assert_eq!(
            worker_ref.get::<StorageAccess>(),
            Some(&StorageAccess::InTransit)
        );
        assert!(!worker_ref.contains::<SuppressPublicStorageHaulJobs>());
        assert!(worker_ref.contains::<NeedsPublicStorageHauling>());
    }

    #[test]
    fn perform_recipe_portably_fails_fast_without_partial_consumption() {
        let mut world = World::new();
        let resource_catalog = crate::gameplay::economy::test_resource_catalog();
        let economy_tuning = crate::gameplay::economy::test_economy_tuning();
        let recipe_catalog = crate::gameplay::crafting::test_recipe_catalog();
        let worker = world
            .spawn((Citizen, {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 1);
                inventory
            }))
            .id();

        let mut state: SystemState<(Commands, Query<&mut Inventory, With<Citizen>>)> =
            SystemState::new(&mut world);
        let result = {
            let (mut commands, mut citizen_invs) = state.get_mut(&mut world);
            let mut inv = citizen_invs.get_mut(worker).ok();
            crate::gameplay::crafting::perform_recipe_portably(
                &mut commands,
                worker,
                inv.as_deref_mut(),
                CRAFT_WOODEN_HARPOON,
                &recipe_catalog,
                FreshInventoryContext::new(
                    GameTime::default(),
                    &GameTimeConfig::default(),
                    &resource_catalog,
                    &economy_tuning,
                ),
            )
        };
        state.apply(&mut world);

        assert!(result.is_err());
        let worker_ref = world.entity(worker);
        let inventory_after = worker_ref.get::<Inventory>();
        assert!(
            inventory_after.is_some_and(|inv| inv.amount(test_id("sticks")) == 1),
            "Inventory should be unchanged after failed recipe"
        );
    }

    #[test]
    fn deliver_to_public_storage_preserves_partial_spoilage_leftovers() {
        let mut inventory = Inventory::default();
        inventory.add_stable(test_id("berries"), 4);
        let spoilage = Some(GameTime::new(
            3,
            crate::gameplay::world::Season::Autumn,
            2,
            1,
        ));
        let stacks = vec![
            InventoryStack::with_spoilage_time(3, spoilage),
            InventoryStack::with_spoilage_time(1, None),
        ];

        let delivered = deliver_to_public_storage(
            Some(PublicStorageCapacity(6)),
            &mut inventory,
            test_id("sticks"),
            stacks,
        );

        assert_eq!(
            delivered,
            (
                2,
                vec![
                    InventoryStack::with_spoilage_time(1, spoilage),
                    InventoryStack::with_spoilage_time(1, None),
                ],
            )
        );
        assert_eq!(inventory, {
            let mut expected = Inventory::default();
            expected.add_stable(test_id("berries"), 4);
            expected.add_stacks(
                test_id("sticks"),
                [InventoryStack::with_spoilage_time(2, spoilage)],
            );
            expected
        });
    }

    #[test]
    fn deliver_to_workstation_input_preserves_path_specific_capacity_and_leftovers() {
        let mut input_inventory = Inventory::default();
        input_inventory.add_stable(test_id("berries"), 3);
        let spoilage = Some(GameTime::new(
            3,
            crate::gameplay::world::Season::Winter,
            1,
            5,
        ));
        let stacks = vec![
            InventoryStack::with_spoilage_time(1, None),
            InventoryStack::with_spoilage_time(2, spoilage),
        ];

        let delivered = deliver_to_workstation_input(
            WorkstationCapacity {
                worker_slots: 1,
                workbench_slots: 1,
                input_buffer_capacity: 5,
                output_buffer_capacity: 4,
            },
            &mut input_inventory,
            test_id("sticks"),
            stacks,
        );

        assert_eq!(
            delivered,
            (2, vec![InventoryStack::with_spoilage_time(1, spoilage)])
        );
        assert_eq!(input_inventory, {
            let mut expected = Inventory::default();
            expected.add_stable(test_id("berries"), 3);
            expected.add_stacks(
                test_id("sticks"),
                [
                    InventoryStack::with_spoilage_time(1, None),
                    InventoryStack::with_spoilage_time(1, spoilage),
                ],
            );
            expected
        });
    }
}
