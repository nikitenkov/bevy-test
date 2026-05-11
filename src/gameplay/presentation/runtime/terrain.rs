use super::*;
use crate::gameplay::presentation::placeholder::{
    PlaceholderConfigs, terrain_feature_visual_piece_specs_with_exploration,
};
use crate::gameplay::presentation::support::terrain_surface_mesh_with_exploration;
use crate::gameplay::testing::performance::{
    AppPerformanceCollector, PerfTimingScope, PerformanceCollector,
};
use crate::gameplay::world::{
    ExplorationPresentationMode, WorldExplorationRead, WorldExplorationState,
};

const PRESENTATION_TERRAIN_METRIC_GROUP: &str = "PresentationTerrain";

fn record_presentation_terrain_counter(
    perf_collector: Option<&PerformanceCollector>,
    counter: &str,
    amount: u64,
) {
    if let Some(perf_collector) = perf_collector {
        perf_collector.record_counter(PRESENTATION_TERRAIN_METRIC_GROUP, counter, amount);
    }
}

#[derive(SystemParam)]
pub struct TerrainVisualInputs<'w> {
    exploration: Option<Res<'w, WorldExplorationState>>,
    exploration_mode: Option<Res<'w, ExplorationPresentationMode>>,
    perf_collector: Option<Res<'w, AppPerformanceCollector>>,
}

impl TerrainVisualInputs<'_> {
    fn perf_collector(&self) -> Option<&PerformanceCollector> {
        self.perf_collector.as_ref().map(|collector| &collector.0)
    }
}

pub fn sync_ground_visual(
    mut commands: Commands,
    maps_query: Query<(Entity, Option<&Mesh3d>), With<WorldMap>>,
    mut meshes: ResMut<Assets<Mesh>>,
    terrain_inputs: TerrainVisualInputs,
    assets: Res<PlaceholderAssets>,
    surface: Option<Res<TerrainSurfaceDescriptor>>,
    terrain_registry: Res<TerrainRegistry>,
) {
    let perf_collector = terrain_inputs.perf_collector();
    let _scope = PerfTimingScope::start_with_collector(
        perf_collector,
        PRESENTATION_TERRAIN_METRIC_GROUP,
        "sync_ground_visual",
    );
    let Some(surface) = surface else {
        return;
    };
    let exploration = terrain_inputs
        .exploration
        .as_deref()
        .map(WorldExplorationRead::from_state)
        .unwrap_or_else(|| {
            WorldExplorationRead::legacy_full_visibility_for_tests(surface.dimensions())
        });
    let mode = terrain_inputs
        .exploration_mode
        .as_deref()
        .copied()
        .unwrap_or_default();
    let generated_mesh =
        terrain_surface_mesh_with_exploration(&surface, &terrain_registry, exploration, mode);
    let mut synced_maps = 0u64;
    for (entity, existing_mesh) in &maps_query {
        let mesh_handle = if let Some(mesh3d) = existing_mesh
            && mesh3d.0 != assets.cuboid_mesh
            && mesh3d.0 != assets.plane_mesh
        {
            if meshes.contains(&mesh3d.0) {
                let mesh = meshes
                    .get_mut(&mesh3d.0)
                    .expect("checked terrain surface mesh handle exists");
                *mesh = generated_mesh.clone();
                mesh3d.0.clone()
            } else {
                meshes.add(generated_mesh.clone())
            }
        } else {
            meshes.add(generated_mesh.clone())
        };

        commands.entity(entity).insert((
            GroundVisual,
            Mesh3d(mesh_handle),
            MeshMaterial3d(assets.ground_surface_material(mode)),
            Transform::IDENTITY,
            Visibility::Visible,
            Pickable::IGNORE,
        ));
        synced_maps += 1;
    }
    record_presentation_terrain_counter(perf_collector, "ground_visual_sync_runs_total", 1);
    record_presentation_terrain_counter(perf_collector, "ground_visual_maps_total", synced_maps);
}

pub fn sync_starter_clearing_visuals(
    mut commands: Commands,
    clearings_query: Query<Entity, With<StarterClearing>>,
) {
    for entity in &clearings_query {
        commands.entity(entity).insert(Visibility::Hidden);
    }
}

pub fn sync_terrain_visuals(
    mut commands: Commands,
    terrain_query: Query<(Entity, &TerrainKind, &GridRect)>,
    pieces_query: Query<(Entity, &LandmarkVisualPiece)>,
    terrain_inputs: TerrainVisualInputs,
    assets: Res<PlaceholderAssets>,
    configs: Res<PlaceholderConfigs>,
    terrain_registry: Res<TerrainRegistry>,
) {
    let perf_collector = terrain_inputs.perf_collector();
    let _scope = PerfTimingScope::start_with_collector(
        perf_collector,
        PRESENTATION_TERRAIN_METRIC_GROUP,
        "sync_terrain_visuals",
    );
    let exploration = terrain_inputs
        .exploration
        .as_deref()
        .map(WorldExplorationRead::from_state);
    let mode = terrain_inputs
        .exploration_mode
        .as_deref()
        .copied()
        .unwrap_or_default();
    let mut synced_features = 0u64;
    for (entity, kind, rect) in &terrain_query {
        let visual_key = terrain_registry.visual_key(*kind);
        let piece_specs = if configs
            .terrain_feature_placeholder_catalog()
            .has_visual(visual_key)
        {
            exploration.map_or_else(
                || terrain_feature_visual_piece_specs(visual_key, *rect, &assets, &configs),
                |exploration| {
                    terrain_feature_visual_piece_specs_with_exploration(
                        visual_key,
                        *rect,
                        &assets,
                        &configs,
                        exploration,
                        mode,
                    )
                },
            )
        } else {
            Vec::new()
        };
        commands
            .entity(entity)
            .insert((Transform::IDENTITY, Visibility::Hidden));
        sync_secondary_visual_pieces(
            &mut commands,
            &pieces_query,
            entity,
            VisualPieceSyncOptions {
                label_prefix: "TerrainFeature",
                selection_target: None,
            },
            piece_specs,
        );
        synced_features += 1;
    }
    record_presentation_terrain_counter(perf_collector, "terrain_visual_sync_runs_total", 1);
    record_presentation_terrain_counter(
        perf_collector,
        "terrain_feature_entities_total",
        synced_features,
    );
}
