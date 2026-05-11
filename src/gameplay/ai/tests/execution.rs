// Keep the shared AI test vocabulary local to the AI test family.

use super::support::*;
use crate::gameplay::ai::queries::SpatialEntityQuery;
use crate::gameplay::economy::test_support::test_node_kind;
use crate::gameplay::world::{
    ForestLifecycleStage, GameTime, GameTimeDuration, PendingWholeNodeRespawn,
    WholeNodeRespawnTemplate,
};
use crate::prelude::*;

fn materialize_plan(
    app: &mut App,
    agent: Entity,
    plan: DeferredActivityPlan,
) -> CurrentActivityPlan {
    plan.materialize(app.world_mut(), agent).unwrap()
}

fn workstation_station_stock_inventory_mut(
    world: &mut World,
    workstation: Entity,
) -> Mut<'_, Inventory> {
    let input = workstation_buffer_entities(&*world, workstation)
        .expect("workstation should expose buffer entities")
        .input();
    world.get_mut::<Inventory>(input).unwrap()
}

fn workstation_output_inventory_mut(world: &mut World, workstation: Entity) -> Mut<'_, Inventory> {
    let output = workstation_buffer_entities(&*world, workstation)
        .expect("workstation should expose buffer entities")
        .output();
    world.get_mut::<Inventory>(output).unwrap()
}

mod building_primitives;
mod claimed_jobs;
mod lifecycle_needs;
mod plan_progression;
