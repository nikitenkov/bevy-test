use super::rules::{
    ConstructionDepositOutcome, ConstructionDepositSiteState, ConstructionWorkOutcome,
    ConstructionWorkSiteState, execute_construction_deposit_operation,
    execute_construction_work_operation,
};
use crate::gameplay::ai::{ExecuteActivity, finish_activity_execution};
use crate::gameplay::economy::{
    complete_deposit_primitive, require_storage_role, take_worker_inventory,
};
use crate::prelude::*;

#[derive(SystemParam)]
struct InventoryParams<'w, 's> {
    citizens: Query<'w, 's, &'static mut Inventory, With<Citizen>>,
    storages: Query<'w, 's, &'static mut Inventory, Without<Citizen>>,
    storage_accesses: Query<'w, 's, &'static StorageAccess, Without<Citizen>>,
}

#[derive(SystemParam)]
struct ConstructionParams<'w, 's> {
    requirements: Query<'w, 's, &'static ConstructionMaterialRequirements>,
    remaining_work: Query<'w, 's, &'static mut RemainingConstructionWork>,
}

pub fn register_activity_observers(app: &mut App) {
    app.add_observer(observe_construction_deposit)
        .add_observer(observe_construction_work);
}

fn observe_construction_deposit(
    trigger: On<ExecuteActivity<DepositToConstruction>>,
    mut commands: Commands,
    mut abandonment: MessageWriter<PlanAbandonment>,
    mut inventories: InventoryParams,
    construction: ConstructionParams,
) {
    let event = &trigger.activity;
    let result = execute_construction_deposit_primitive(
        &mut commands,
        trigger.agent,
        event,
        &mut inventories,
        &construction,
    );
    finish_activity_execution(&mut commands, &mut abandonment, trigger.agent, result);
}

fn observe_construction_work(
    trigger: On<ExecuteActivity<ApplyConstructionWork>>,
    mut commands: Commands,
    mut abandonment: MessageWriter<PlanAbandonment>,
    mut construction: ConstructionParams,
    inventories: InventoryParams,
) {
    let event = &trigger.activity;
    let result = execute_construction_work_primitive(
        event.site,
        event.amount,
        &construction.requirements,
        &inventories.storages,
        &inventories.storage_accesses,
        &mut construction.remaining_work,
    );
    finish_activity_execution(&mut commands, &mut abandonment, trigger.agent, result);
}

fn execute_construction_deposit_primitive(
    commands: &mut Commands,
    worker: Entity,
    activity: &DepositToConstruction,
    inventories: &mut InventoryParams,
    construction: &ConstructionParams,
) -> Result<(), ActivityFailureReason> {
    let removed = {
        let mut inventory = inventories.citizens.get_mut(worker).ok();
        take_worker_inventory(inventory.as_deref_mut(), activity.resource, activity.amount)
    };
    let destination_has_construction_buffer_role = require_storage_role(
        &inventories.storage_accesses,
        activity.site,
        storage_access_role_ids::CONSTRUCTION_BUFFER,
        ActivityFailureReason::InvalidDestination,
    )
    .is_ok();
    let requirements = construction.requirements.get(activity.site).ok();
    let mut site_inventory = inventories.storages.get_mut(activity.site).ok();
    let outcome = execute_construction_deposit_operation(
        activity.resource,
        removed,
        destination_has_construction_buffer_role,
        match (requirements, site_inventory.as_deref_mut()) {
            (Some(requirements), Some(inventory)) => Some(ConstructionDepositSiteState {
                requirements,
                inventory,
            }),
            _ => None,
        },
    );

    finalize_construction_deposit_outcome(
        commands,
        worker,
        activity.resource,
        outcome,
        &mut inventories.citizens,
    )
}

fn finalize_construction_deposit_outcome(
    commands: &mut Commands,
    worker: Entity,
    resource: ResourceId,
    outcome: ConstructionDepositOutcome,
    citizen_inventories: &mut Query<&mut Inventory, With<Citizen>>,
) -> Result<(), ActivityFailureReason> {
    // Preserve the existing AI contract: missing carry stays MissingResource,
    // while all destination-side construction deposit rejections remain
    // InvalidDestination with worker inventory restored by the shared
    // deposit finalizer.
    match outcome {
        ConstructionDepositOutcome::NothingRemovedFromWorker => {
            Err(ActivityFailureReason::MissingResource)
        }
        ConstructionDepositOutcome::InvalidDestinationRole { returned_stacks }
        | ConstructionDepositOutcome::MissingSiteState { returned_stacks } => {
            complete_deposit_primitive(
                commands,
                worker,
                resource,
                returned_stacks,
                None,
                citizen_inventories,
            )
        }
        ConstructionDepositOutcome::ZeroAcceptedMaterial { returned_stacks } => {
            complete_deposit_primitive(
                commands,
                worker,
                resource,
                returned_stacks,
                Some((0, Vec::new())),
                citizen_inventories,
            )
        }
        ConstructionDepositOutcome::Delivered(mutation) => complete_deposit_primitive(
            commands,
            worker,
            resource,
            Vec::new(),
            Some((mutation.accepted, mutation.leftover_stacks)),
            citizen_inventories,
        ),
    }
}

fn execute_construction_work_primitive(
    site: Entity,
    amount: u16,
    construction_requirements: &Query<&ConstructionMaterialRequirements>,
    storage_inventories: &Query<&mut Inventory, Without<Citizen>>,
    storage_accesses: &Query<&StorageAccess, Without<Citizen>>,
    remaining_work: &mut Query<&mut RemainingConstructionWork>,
) -> Result<(), ActivityFailureReason> {
    let destination_has_construction_buffer_role = require_storage_role(
        storage_accesses,
        site,
        storage_access_role_ids::CONSTRUCTION_BUFFER,
        ActivityFailureReason::InvalidDestination,
    )
    .is_ok();
    let requirements = construction_requirements.get(site).ok();
    let inventory = storage_inventories.get(site).ok();
    let mut work = remaining_work.get_mut(site).ok();
    let outcome = execute_construction_work_operation(
        amount,
        destination_has_construction_buffer_role,
        match (requirements, inventory, work.as_deref_mut()) {
            (Some(requirements), Some(inventory), Some(remaining_work)) => {
                Some(ConstructionWorkSiteState {
                    requirements,
                    inventory,
                    remaining_work,
                })
            }
            _ => None,
        },
    );

    map_construction_work_outcome(outcome)
}

fn map_construction_work_outcome(
    outcome: ConstructionWorkOutcome,
) -> Result<(), ActivityFailureReason> {
    // Construction work keeps the same outward AI failure contract as before:
    // any destination-side rejection still blocks the activity as
    // InvalidDestination even though the domain helper now distinguishes the
    // underlying cause for direct tests.
    match outcome {
        ConstructionWorkOutcome::Applied(_) => Ok(()),
        ConstructionWorkOutcome::InvalidDestinationRole
        | ConstructionWorkOutcome::MissingSiteState
        | ConstructionWorkOutcome::ZeroAcceptedWork => {
            Err(ActivityFailureReason::InvalidDestination)
        }
    }
}
