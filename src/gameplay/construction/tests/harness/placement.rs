use bevy::ecs::system::{RunSystemOnce, SystemState};

use super::super::*;
use crate::gameplay::construction::placement::{
    RuntimeBuildingPlacementError, ScriptedBuildingPlacement,
};
use crate::gameplay::settlement::QueuedBuildOrder;
use crate::gameplay::settlement::queue_placed_construction_sites;

pub fn run_spawn_test_construction_site(
    world: &mut World,
    settlement: Entity,
    building: BuildingContentId,
    anchor: GridPosition,
) -> Entity {
    let mut system_state = SystemState::<(Commands, Query<&mut SettlementBuildQueue>)>::new(world);
    let site = {
        let (mut commands, mut build_queues) = system_state.get_mut(world);
        let site = commands
            .spawn((
                ConstructionSiteBundle::new(settlement),
                anchor,
                ConstructionTarget(building.clone()),
                ConstructionState::Planned,
            ))
            .id();

        if let Ok(mut build_queue) = build_queues.get_mut(settlement) {
            build_queue.push(QueuedBuildOrder { building, site });
        }

        site
    };
    system_state.apply(world);
    site
}

pub fn run_place_scripted_building_order(
    world: &mut World,
    request: ScriptedBuildingPlacement,
) -> Result<Entity, RuntimeBuildingPlacementError> {
    super::ensure_construction_catalog_resource(world);
    let mut system_state = SystemState::<RuntimeBuildingPlacementContext>::new(world);
    let site = {
        let mut placement = system_state.get_mut(world);
        place_scripted_building_order(&mut placement, request)
    };
    system_state.apply(world);
    world
        .run_system_once(queue_placed_construction_sites)
        .expect("construction placement queue sync should run");
    site
}
