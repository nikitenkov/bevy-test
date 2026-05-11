use bevy::ecs::relationship::RelatedSpawnerCommands;

use super::super::loaded::LoadedScenarioManifest;
use super::super::resource_stands::recovery_candidate_positions;
use crate::gameplay::world::{
    ForestStandRecoveryProfile, ForestStandRecoverySchedule, ForestStandRecoveryState, SpawnRegion,
    StarterClearing, TerrainFixture, TerrainRegistry, WholeNodeRespawnTemplate, WorldMap,
};
use crate::prelude::*;

pub(super) struct WorldBootstrapMapPlugin;

impl Plugin for WorldBootstrapMapPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Startup,
            build_bootstrap_map.in_set(super::WorldBootstrapStartupSet::Map),
        );
    }
}

fn build_bootstrap_map(
    mut commands: Commands,
    construction_catalog: Res<crate::gameplay::construction::prelude::ConstructionCatalog>,
    node_catalog: Res<crate::gameplay::economy::NodeCatalog>,
    terrain_registry: Res<TerrainRegistry>,
    mut bootstrap_state: Option<ResMut<super::WorldBootstrapRuntimeResource>>,
) {
    let Some(bootstrap_state) =
        super::world_bootstrap_state_mut(bootstrap_state.as_deref_mut(), "build bootstrap map")
    else {
        return;
    };
    let map_entity = {
        let loaded_manifest = bootstrap_state.loaded_manifest();
        let map_entity = spawn_map_root(
            &mut commands,
            loaded_manifest,
            &construction_catalog,
            &terrain_registry,
        );
        commands
            .entity(map_entity)
            .with_related_entities::<ChildOf>(|map_children| {
                spawn_terrain_features(
                    map_children,
                    loaded_manifest,
                    &node_catalog,
                    bootstrap_state.bootstrap_clock().game_time(),
                );
                spawn_starter_clearing(map_children, loaded_manifest);
                spawn_spawn_regions(map_children, loaded_manifest);
            });
        map_entity
    };

    bootstrap_state.set_map_entity(map_entity);
}

pub(super) fn spawn_map_root(
    commands: &mut Commands,
    definition: &LoadedScenarioManifest,
    construction_catalog: &crate::gameplay::construction::prelude::ConstructionCatalog,
    terrain_registry: &TerrainRegistry,
) -> Entity {
    let navigation_grid = super::super::navigation_grid::build_bootstrap_navigation_grid(
        definition,
        construction_catalog,
        terrain_registry,
    );
    commands
        .spawn((
            Name::new(definition.map_name.to_string()),
            WorldMap,
            definition.dimensions,
            navigation_grid,
        ))
        .id()
}

pub(super) fn spawn_terrain_features(
    map_children: &mut RelatedSpawnerCommands<ChildOf>,
    definition: &LoadedScenarioManifest,
    node_catalog: &crate::gameplay::economy::NodeCatalog,
    current_time: crate::gameplay::world::GameTime,
) {
    let terrain_layers = definition
        .terrain_features
        .iter()
        .map(|feature| (feature.kind, feature.footprint))
        .collect::<Vec<_>>();
    for feature in definition.terrain_features.iter() {
        let mut entity_commands = map_children.spawn((
            Name::new(feature.name.to_string()),
            TerrainFixture,
            feature.kind,
            feature.footprint,
        ));
        if let Some((profile, state)) = forest_stand_recovery_components(
            feature,
            definition,
            node_catalog,
            current_time,
            &terrain_layers,
        ) {
            entity_commands.insert((profile, state));
        }
    }
}

fn forest_stand_recovery_components(
    feature: &super::super::loaded::LoadedTerrainFeature,
    definition: &LoadedScenarioManifest,
    node_catalog: &crate::gameplay::economy::NodeCatalog,
    current_time: crate::gameplay::world::GameTime,
    terrain_layers: &[(
        crate::gameplay::world::TerrainKind,
        crate::gameplay::world::GridRect,
    )],
) -> Option<(ForestStandRecoveryProfile, ForestStandRecoveryState)> {
    let stand = feature.resource_stand.as_ref()?;
    let recovery = stand.recovery.as_ref()?;
    let kind = node_catalog
        .resolve(stand.node_id.as_ref())
        .unwrap_or_else(|_| {
            panic!(
                "forest stand `{}` references unknown node id `{}`",
                feature.name, stand.node_id
            )
        });
    let seed_node = definition
        .resource_nodes
        .iter()
        .find(|node| node.kind == kind && feature.footprint.contains(node.position))
        .unwrap_or_else(|| {
            panic!(
                "forest stand `{}` is missing a matching seeded runtime node inside {:?}",
                feature.name, feature.footprint
            )
        });
    let lifecycle = kind
        .definition(node_catalog)
        .forest_lifecycle_policy()
        .unwrap_or_else(|| {
            panic!(
                "forest stand `{}` uses node `{}` without a forest lifecycle policy",
                feature.name, stand.node_id
            )
        });
    let respawn_policy = seed_node.whole_node_respawn.unwrap_or_else(|| {
        panic!(
            "forest stand `{}` uses node `{}` without whole-node respawn policy",
            feature.name, stand.node_id
        )
    });
    let candidate_cells =
        recovery_candidate_positions(feature.footprint, stand.layout, terrain_layers)
            .into_boxed_slice();
    assert!(
        !candidate_cells.is_empty(),
        "forest stand `{}` should expose at least one live recovery candidate",
        feature.name
    );

    Some((
        ForestStandRecoveryProfile::new(
            kind,
            recovery.stand_family_id.clone(),
            recovery.target_density_per_100_cells,
            recovery.regeneration_bias,
            ForestStandRecoverySchedule::new(
                lifecycle.stump_duration(),
                lifecycle.sapling_duration(),
            ),
            candidate_cells,
            WholeNodeRespawnTemplate::new(respawn_policy, seed_node.facet_templates.clone()),
        ),
        ForestStandRecoveryState::new(current_time.advance_by_duration(lifecycle.stump_duration())),
    ))
}

pub(super) fn spawn_starter_clearing(
    map_children: &mut RelatedSpawnerCommands<ChildOf>,
    definition: &LoadedScenarioManifest,
) {
    map_children.spawn((
        Name::new("Starter Clearing"),
        StarterClearing,
        definition.starter_clearing_area,
    ));
}

pub(super) fn spawn_spawn_regions(
    map_children: &mut RelatedSpawnerCommands<ChildOf>,
    definition: &LoadedScenarioManifest,
) {
    for region in definition.spawn_regions.iter() {
        let mut entity_commands = map_children.spawn((
            Name::new(region.name.to_string()),
            SpawnRegion,
            region.kind,
            region.area,
        ));

        if let Some(slot) = region.slot {
            entity_commands.insert(slot);
        }
    }
}
