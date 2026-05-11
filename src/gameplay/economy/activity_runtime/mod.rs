use crate::prelude::*;

mod common;
mod deposit;
mod forestry;
mod harvest;
mod observers;
mod pickup;

pub struct EconomyActivityRuntimePlugin;

impl Plugin for EconomyActivityRuntimePlugin {
    fn build(&self, app: &mut App) {
        observers::register_activity_observers(app);
    }
}

#[cfg(test)]
pub use common::HarvestExecution;
pub use common::require_storage_role;
#[cfg(test)]
pub use common::{InventoryParams, WorkstationParams};
pub use deposit::{
    complete_deposit_primitive, execute_public_storage_deposit_primitive,
    execute_workstation_input_deposit_primitive,
};
pub use harvest::execute_harvest_primitive;
#[cfg(test)]
pub use harvest::request_harvest_reservation_release;
#[cfg(test)]
pub use pickup::{execute_inventory_pickup_primitive, execute_workstation_output_pickup_primitive};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::ai::ExecuteActivity;
    use crate::gameplay::construction::workstation::WorkstationBufferEntities;
    use crate::gameplay::economy::{authored_storage_access, storage_access_role_ids, test_id};

    fn observer_test_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<PlanAbandonment>()
            .add_message::<ReleaseWorkerReservationsRequest>()
            .insert_resource(test_resource_catalog())
            .add_plugins(EconomyActivityRuntimePlugin);
        app
    }

    fn flush_activity_effects(app: &mut App, worker: Entity) {
        app.world_mut().flush();
        common::apply_pending_carry_request(app.world_mut(), worker);
    }

    fn drain_release_requests(app: &mut App) -> Vec<ReleaseWorkerReservationsRequest> {
        app.world_mut()
            .resource_mut::<Messages<ReleaseWorkerReservationsRequest>>()
            .drain()
            .collect()
    }

    #[test]
    fn plugin_registers_all_activity_runtime_observers() {
        let mut app = observer_test_app();

        let pickup_worker = app.world_mut().spawn(Citizen).id();
        let public_storage = app
            .world_mut()
            .spawn((
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 2);
                    inventory
                },
                authored_storage_access(storage_access_role_ids::PUBLIC_STORAGE),
            ))
            .id();
        app.world_mut().trigger(ExecuteActivity {
            agent: pickup_worker,
            activity: PickUpFromInventory {
                source: public_storage,
                resource: test_id("sticks"),
                amount: 2,
            },
        });
        flush_activity_effects(&mut app, pickup_worker);
        assert_eq!(
            drain_release_requests(&mut app),
            vec![ReleaseWorkerReservationsRequest::new(
                pickup_worker,
                ReservationKind::Source,
                public_storage,
                &[
                    reservation_purposes::PUBLIC_STORAGE_SOURCE,
                    reservation_purposes::FOOD_SOURCE,
                    reservation_purposes::SEED_SOURCE,
                ],
                Some(test_id("sticks")),
            )]
        );

        let output_pickup_worker = app.world_mut().spawn(Citizen).id();
        let station_stock = app.world_mut().spawn_empty().id();
        let output_buffer = app
            .world_mut()
            .spawn((
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 2);
                    inventory
                },
                authored_storage_access(storage_access_role_ids::WORKSTATION_OUTPUT_BUFFER),
            ))
            .id();
        let output_workstation = app
            .world_mut()
            .spawn(WorkstationBufferEntities::new(station_stock, output_buffer))
            .id();
        app.world_mut().trigger(ExecuteActivity {
            agent: output_pickup_worker,
            activity: PickUpFromWorkstationOutput {
                workstation: output_workstation,
                resource: test_id("sticks"),
                amount: 2,
            },
        });
        flush_activity_effects(&mut app, output_pickup_worker);
        assert_eq!(
            drain_release_requests(&mut app),
            vec![ReleaseWorkerReservationsRequest::new(
                output_pickup_worker,
                ReservationKind::Source,
                output_workstation,
                &[reservation_purposes::WORKSTATION_OUTPUT_SOURCE],
                Some(test_id("sticks")),
            )]
        );

        let public_deposit_worker = app
            .world_mut()
            .spawn((
                Citizen,
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 2);
                    inventory
                },
                StorageAccess::InTransit,
            ))
            .id();
        let public_destination = app
            .world_mut()
            .spawn((
                Inventory::default(),
                authored_storage_access(storage_access_role_ids::PUBLIC_STORAGE),
                PublicStorageCapacity(4),
            ))
            .id();
        app.world_mut().trigger(ExecuteActivity {
            agent: public_deposit_worker,
            activity: DepositToPublicStorage {
                destination: public_destination,
                resource: test_id("sticks"),
                amount: 2,
            },
        });
        flush_activity_effects(&mut app, public_deposit_worker);
        assert_eq!(
            drain_release_requests(&mut app),
            vec![ReleaseWorkerReservationsRequest::new(
                public_deposit_worker,
                ReservationKind::Destination,
                public_destination,
                &[reservation_purposes::PUBLIC_STORAGE_CAPACITY],
                Some(test_id("sticks")),
            )]
        );

        let workstation_deposit_worker = app
            .world_mut()
            .spawn((
                Citizen,
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 2);
                    inventory
                },
                StorageAccess::InTransit,
            ))
            .id();
        let workstation_input = app
            .world_mut()
            .spawn((
                Inventory::default(),
                authored_storage_access(storage_access_role_ids::WORKSTATION_INPUT_BUFFER),
            ))
            .id();
        let workstation_output = app.world_mut().spawn_empty().id();
        let input_workstation = app
            .world_mut()
            .spawn((
                WorkstationBufferEntities::new(workstation_input, workstation_output),
                WorkstationCapacity {
                    worker_slots: 1,
                    workbench_slots: 1,
                    input_buffer_capacity: 4,
                    output_buffer_capacity: 4,
                },
            ))
            .id();
        app.world_mut().trigger(ExecuteActivity {
            agent: workstation_deposit_worker,
            activity: DepositToWorkstationInput {
                workstation: input_workstation,
                input_target: input_workstation,
                resource: test_id("sticks"),
                amount: 2,
            },
        });
        flush_activity_effects(&mut app, workstation_deposit_worker);
        assert_eq!(
            drain_release_requests(&mut app),
            vec![ReleaseWorkerReservationsRequest::new(
                workstation_deposit_worker,
                ReservationKind::Destination,
                input_workstation,
                &[reservation_purposes::WORKSTATION_INPUT_DEMAND],
                Some(test_id("sticks")),
            )]
        );

        let harvest_worker = app.world_mut().spawn(Citizen).id();
        let harvest_source = app
            .world_mut()
            .spawn((HarvestFacet, ResourceNodeStock::new(test_id("raw_fish"), 1)))
            .id();
        app.world_mut().trigger(ExecuteActivity {
            agent: harvest_worker,
            activity: HarvestFromNode {
                source: harvest_source,
                resource: test_id("raw_fish"),
                amount: 1,
            },
        });
        flush_activity_effects(&mut app, harvest_worker);
        assert_eq!(
            drain_release_requests(&mut app),
            vec![ReleaseWorkerReservationsRequest::new(
                harvest_worker,
                ReservationKind::Source,
                harvest_source,
                &[reservation_purposes::HARVEST_SOURCE],
                Some(test_id("raw_fish")),
            )]
        );
    }
}
