use crate::gameplay::world::runtime::spawn_resource_node;
use crate::prelude::*;

pub(super) struct WorldBootstrapResourceNodesPlugin;

impl Plugin for WorldBootstrapResourceNodesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Startup,
            build_bootstrap_resource_nodes.in_set(super::WorldBootstrapStartupSet::ResourceNodes),
        );
    }
}

fn build_bootstrap_resource_nodes(
    mut commands: Commands,
    bootstrap_state: Option<Res<super::WorldBootstrapRuntimeResource>>,
) {
    let Some(bootstrap_state) =
        super::world_bootstrap_state(bootstrap_state.as_deref(), "build bootstrap resource nodes")
    else {
        return;
    };
    let Some(map_entity) =
        super::world_bootstrap_map_entity(bootstrap_state, "build bootstrap resource nodes")
    else {
        return;
    };
    let loaded_manifest = bootstrap_state.loaded_manifest();
    let season = bootstrap_state.bootstrap_clock().season();
    spawn_resource_nodes(
        &mut commands,
        map_entity,
        loaded_manifest.resource_nodes.clone(),
        season,
    );
}

fn spawn_resource_nodes(
    commands: &mut Commands,
    map_entity: Entity,
    resource_nodes: Arc<[super::super::loaded::LoadedScenarioResourceNode]>,
    season: crate::gameplay::world::Season,
) {
    commands.queue(move |world: &mut World| {
        for node in resource_nodes.iter() {
            let _ = spawn_resource_node(
                world,
                node.position,
                node.kind,
                &node.facet_templates,
                season,
                Some(map_entity),
                node.whole_node_respawn,
            );
        }
    });
}
