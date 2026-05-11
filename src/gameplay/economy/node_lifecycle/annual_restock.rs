use super::super::EconomyTickContext;
use crate::gameplay::economy::{AnnualRestockState, ResourceNodeStock};
use crate::gameplay::world::HarvestFacet;
use crate::prelude::*;

pub fn restock_annual_resource_nodes(
    tick: EconomyTickContext,
    mut nodes: Query<(&mut ResourceNodeStock, &mut AnnualRestockState), With<HarvestFacet>>,
) {
    let current_time = tick.current_time();
    for (mut stock, mut annual_restock) in &mut nodes {
        if annual_restock.should_apply(current_time) {
            stock.set_remaining(annual_restock.full_stock());
            annual_restock.mark_applied(current_time.year());
        }
    }
}
