use crate::prelude::*;

use super::{deposit, forestry, harvest, pickup};

pub fn register_activity_observers(app: &mut App) {
    app.add_observer(harvest::observe_harvest)
        .add_observer(forestry::observe_forestry_work)
        .add_observer(pickup::observe_inventory_pickup)
        .add_observer(pickup::observe_workstation_output_pickup)
        .add_observer(deposit::observe_public_storage_deposit)
        .add_observer(deposit::observe_workstation_input_deposit);
}
