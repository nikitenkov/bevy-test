use super::super::*;

pub fn workstation_buffer_entities(
    world: &World,
    workstation: Entity,
) -> Option<WorkstationBufferEntities> {
    world.get::<WorkstationBufferEntities>(workstation).copied()
}

pub fn workstation_workbench_entities(
    world: &World,
    workstation: Entity,
) -> Option<WorkstationWorkbenchEntities> {
    world
        .get::<WorkstationWorkbenchEntities>(workstation)
        .cloned()
}

pub fn workstation_station_stock_inventory_mut(
    world: &mut World,
    workstation: Entity,
) -> Mut<'_, Inventory> {
    let input = workstation_buffer_entities(&*world, workstation)
        .expect("workstation should expose buffer entities")
        .input();
    world.get_mut::<Inventory>(input).unwrap()
}

pub fn workstation_output_inventory_mut(
    world: &mut World,
    workstation: Entity,
) -> Mut<'_, Inventory> {
    let output = workstation_buffer_entities(&*world, workstation)
        .expect("workstation should expose buffer entities")
        .output();
    world.get_mut::<Inventory>(output).unwrap()
}
