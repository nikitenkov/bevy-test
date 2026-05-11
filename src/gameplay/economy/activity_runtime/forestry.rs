use crate::gameplay::ai::ApplyForestryWork;
use crate::gameplay::ai::{ExecuteActivity, finish_activity_execution};
use crate::gameplay::world::{
    ForestLifecycleStage, GameTime, PendingWholeNodeRespawn, WorldMap,
    runtime::{ResourceNodeSpawnOptions, spawn_resource_node_with_stage},
};
use crate::prelude::*;

pub fn observe_forestry_work(
    trigger: On<ExecuteActivity<ApplyForestryWork>>,
    mut commands: Commands,
    mut abandonment: MessageWriter<PlanAbandonment>,
    current_time: Option<Res<GameTime>>,
    map_entities: Query<Entity, With<WorldMap>>,
    pending_nodes: Query<(Entity, &PendingWholeNodeRespawn)>,
) {
    let result = execute_forestry_work_primitive(
        &mut commands,
        trigger.activity.sapling,
        current_time.map_or_else(GameTime::default, |time| *time),
        map_entities.iter().next(),
        &pending_nodes,
    );
    finish_activity_execution(&mut commands, &mut abandonment, trigger.agent, result);
}

fn execute_forestry_work_primitive(
    commands: &mut Commands,
    sapling: Entity,
    current_time: GameTime,
    map_entity: Option<Entity>,
    pending_nodes: &Query<(Entity, &PendingWholeNodeRespawn)>,
) -> Result<(), ActivityFailureReason> {
    let Some((pending_entity, pending)) = pending_nodes.iter().find(|(_, pending)| {
        pending.respawn_forest_stage() == Some(ForestLifecycleStage::Mature)
            && pending.predecessor_entity() == Some(sapling)
    }) else {
        return Err(ActivityFailureReason::InvalidSource);
    };
    let position = pending.position();
    let kind = pending.kind();
    let respawn_template = pending.respawn_template().clone();

    commands.queue(move |world: &mut World| {
        if world.get_entity(pending_entity).is_ok() {
            world.despawn(pending_entity);
        }
        if world.get_entity(sapling).is_ok() {
            world.despawn(sapling);
        }
        let _ = spawn_resource_node_with_stage(
            world,
            position,
            kind,
            respawn_template.facet_templates(),
            current_time.season(),
            ResourceNodeSpawnOptions {
                parent: map_entity,
                whole_node_respawn: Some(respawn_template.policy()),
                forest_stage: Some(ForestLifecycleStage::Mature),
            },
        );
    });

    Ok(())
}
