use std::time::Duration;

use bevy::app::ScheduleRunnerPlugin;
use bevy::camera::RenderTarget;

use bevy::render::RenderPlugin;
use bevy::render::render_resource::TextureFormat;
use bevy::render::settings::{RenderCreation, WgpuSettings};
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;

use super::super::placeholder::{
    PlaceholderAssets, PlaceholderConfigs, PlaceholderVisualResolver, PlaceholderVisualSpec,
    create_placeholder_stage_material, initialize_placeholder_assets,
};
use super::cli::resolve_visual_harness_config;
use super::manifest::write_harness_manifest;
use super::scenes::harness_scene_spec;
use super::{VisualHarnessCli, VisualHarnessConfig};
use crate::app::{add_screenshot_capture, configure_base_app_on_any_thread};
use crate::gameplay::catalog::{ResourceNodePresentationRegistry, install_gameplay_catalogs};
use crate::gameplay::construction::prelude::ConstructionCatalog;
use crate::gameplay::economy::{NodeCatalog, ResourceCatalog};
use crate::gameplay::presentation::support::terrain_surface_mesh_with_exploration;
use crate::gameplay::world::{TerrainRegistry, WildlifeSpeciesRegistry, WorldExplorationRead};
use crate::prelude::*;

const HARNESS_CAMERA_FOV_DEGREES: f32 = 42.0;
const HEADLESS_RENDER_WIDTH: u32 = 1280;
const HEADLESS_RENDER_HEIGHT: u32 = 720;

#[derive(Resource, Default)]
struct HarnessSceneState {
    spawned: bool,
}

#[derive(Resource, Clone)]
struct HeadlessRenderTarget(Handle<Image>);

#[derive(Resource)]
struct HeadlessScreenshotCapture {
    target: Handle<Image>,
    path: String,
    frames_until_capture: u16,
}

#[derive(Component, Debug, Clone, Copy)]
struct HarnessCameraRig {
    focus: Vec3,
    distance: f32,
    yaw: f32,
    pitch: f32,
    orbit_radians_per_frame: f32,
}

/// Build a Bevy app configured to render a single harness scene and exit after capture.
pub fn build_visual_harness_app(cli: VisualHarnessCli) -> Result<App, String> {
    let config = resolve_visual_harness_config(cli)?;

    let mut app = App::new();
    configure_base_app_on_any_thread(&mut app);
    app.insert_resource(ClearColor(Color::srgb(0.07, 0.08, 0.09)));
    app.insert_resource(config.clone());
    install_gameplay_catalogs(app.world_mut())
        .map_err(|error| format!("failed to install gameplay catalogs for harness: {error}"))?;
    let placeholder_configs = {
        let construction_catalog = app.world().resource::<ConstructionCatalog>();
        PlaceholderConfigs::load_from_assets(construction_catalog)
    }
    .map_err(|error| format!("failed to load placeholder configs for harness: {error}"))?;
    app.insert_resource(placeholder_configs);
    app.init_resource::<WildlifeSpeciesRegistry>()
        .init_resource::<HarnessSceneState>()
        .add_systems(
            Update,
            (initialize_placeholder_assets, spawn_harness_scene_once).chain(),
        )
        .add_systems(Update, animate_harness_camera);
    add_screenshot_capture(
        &mut app,
        config.output_path.display().to_string(),
        config.capture_delay_frames,
    );
    Ok(app)
}

/// Build a Bevy app configured to render a single harness scene into an offscreen image and exit
/// after capture.
pub fn build_headless_visual_harness_app(cli: VisualHarnessCli) -> Result<App, String> {
    let config = resolve_visual_harness_config(cli)?;

    let mut app = App::new();
    configure_headless_harness_app(&mut app);
    app.insert_resource(ClearColor(Color::srgb(0.07, 0.08, 0.09)));
    let render_target = {
        let mut images = app.world_mut().resource_mut::<Assets<Image>>();
        images.add(Image::new_target_texture(
            HEADLESS_RENDER_WIDTH,
            HEADLESS_RENDER_HEIGHT,
            TextureFormat::bevy_default(),
            None,
        ))
    };
    app.insert_resource(HeadlessRenderTarget(render_target.clone()));
    app.insert_resource(config.clone());
    install_gameplay_catalogs(app.world_mut())
        .map_err(|error| format!("failed to install gameplay catalogs for harness: {error}"))?;
    let placeholder_configs = {
        let construction_catalog = app.world().resource::<ConstructionCatalog>();
        PlaceholderConfigs::load_from_assets(construction_catalog)
    }
    .map_err(|error| format!("failed to load placeholder configs for harness: {error}"))?;
    app.insert_resource(placeholder_configs);
    app.init_resource::<WildlifeSpeciesRegistry>()
        .init_resource::<HarnessSceneState>()
        .add_systems(
            Update,
            (initialize_placeholder_assets, spawn_harness_scene_once).chain(),
        )
        .add_systems(Update, animate_harness_camera);
    add_headless_screenshot_capture(
        &mut app,
        render_target,
        config.output_path.display().to_string(),
        config.capture_delay_frames,
    );
    Ok(app)
}

fn configure_headless_harness_app(app: &mut App) {
    app.add_plugins(
        DefaultPlugins
            .set(headless_render_plugin())
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .disable::<WinitPlugin>(),
    )
    .add_plugins(ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(
        1.0 / 60.0,
    )));
}

fn headless_render_plugin() -> RenderPlugin {
    RenderPlugin {
        render_creation: RenderCreation::Automatic(WgpuSettings {
            force_fallback_adapter: true,
            ..default()
        }),
        ..default()
    }
}

fn add_headless_screenshot_capture(
    app: &mut App,
    target: Handle<Image>,
    path: String,
    frames_until_capture: u16,
) {
    app.insert_resource(HeadlessScreenshotCapture {
        target,
        path,
        frames_until_capture,
    })
    .add_systems(Last, capture_headless_screenshot);
}

#[allow(clippy::too_many_arguments)]
fn spawn_harness_scene_once(
    mut commands: Commands,
    config: Res<VisualHarnessConfig>,
    mut state: ResMut<HarnessSceneState>,
    assets: Option<Res<PlaceholderAssets>>,
    configs: Option<Res<crate::gameplay::presentation::placeholder::configs::PlaceholderConfigs>>,
    construction_catalog: Res<ConstructionCatalog>,
    resource_catalog: Res<ResourceCatalog>,
    node_catalog: Res<NodeCatalog>,
    presentation_registry: Res<ResourceNodePresentationRegistry>,
    wildlife_registry: Res<WildlifeSpeciesRegistry>,
    mut meshes: ResMut<Assets<Mesh>>,
    materials: Option<ResMut<Assets<StandardMaterial>>>,
    render_target: Option<Res<HeadlessRenderTarget>>,
    existing_camera: Query<(), With<HarnessCameraRig>>,
) {
    if state.spawned {
        return;
    }

    let (Some(assets), Some(configs)) = (assets, configs) else {
        return;
    };
    let Some(mut materials) = materials else {
        return;
    };

    let scene = match harness_scene_spec(config.scene) {
        Ok(scene) => scene,
        Err(error) => {
            warn!("failed to resolve visual harness scene: {error}");
            state.spawned = true;
            return;
        }
    };
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.76, 0.78, 0.74),
        brightness: 34.0,
        ..default()
    });

    if let Some(ground_visual) = scene.ground_visual.as_ref() {
        let terrain_registry = TerrainRegistry::shared();
        commands.spawn((
            Name::new("HarnessStage"),
            Mesh3d(meshes.add(terrain_surface_mesh_with_exploration(
                &ground_visual.surface,
                terrain_registry,
                WorldExplorationRead::from_state(&ground_visual.exploration),
                ground_visual.mode,
            ))),
            MeshMaterial3d(assets.ground_surface_material(ground_visual.mode)),
            Transform::IDENTITY,
        ));
    } else {
        let stage_material = create_placeholder_stage_material(&mut materials);
        commands.spawn((
            Name::new("HarnessStage"),
            Mesh3d(assets.plane_mesh.clone()),
            MeshMaterial3d(stage_material),
            Transform::from_scale(Vec3::new(scene.stage_size, 1.0, scene.stage_size)),
        ));
    }

    commands.spawn((
        Name::new("HarnessSun"),
        DirectionalLight {
            illuminance: 7_200.0,
            shadows_enabled: false,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(EulerRot::YXZ, 0.42, -1.06, 0.0)),
    ));

    if existing_camera.is_empty() {
        let focus = Vec3::new(scene.focus.x, scene.extent * 0.22, scene.focus.y);
        let distance = scene.extent * config.camera.distance_multiplier();
        let rig = HarnessCameraRig {
            focus,
            distance,
            yaw: config.camera.yaw_radians(),
            pitch: config.camera.pitch_radians(),
            orbit_radians_per_frame: config.camera.orbit_radians_per_frame(),
        };
        let mut camera = commands.spawn((
            Name::new("HarnessCamera"),
            Camera3d::default(),
            Projection::Perspective(PerspectiveProjection {
                fov: HARNESS_CAMERA_FOV_DEGREES.to_radians(),
                ..default()
            }),
            camera_transform(rig),
            rig,
        ));
        if let Some(render_target) = render_target {
            camera.insert(RenderTarget::Image(render_target.0.clone().into()));
        }
    }

    let resolver = PlaceholderVisualResolver::new(
        &construction_catalog,
        &assets,
        configs.as_ref(),
        &resource_catalog,
        &node_catalog,
        &presentation_registry,
        &wildlife_registry,
    );

    for object in &scene.objects {
        if let Some(spec) = object.resolve(&resolver) {
            spawn_placeholder_visual(&mut commands, &object.label, &spec);
        }
    }

    if let Err(error) = write_harness_manifest(&config, &scene) {
        warn!("failed to write visual harness manifest: {error}");
    }

    state.spawned = true;
}

fn capture_headless_screenshot(
    mut commands: Commands,
    capture: Option<ResMut<HeadlessScreenshotCapture>>,
) {
    let Some(mut capture) = capture else {
        return;
    };

    if capture.frames_until_capture > 0 {
        capture.frames_until_capture -= 1;
        return;
    }

    let path = capture.path.clone();
    let target = capture.target.clone();
    commands.remove_resource::<HeadlessScreenshotCapture>();
    commands.spawn(Screenshot::image(target)).observe(
        move |captured: On<ScreenshotCaptured>, mut app_exit_writer: MessageWriter<AppExit>| {
            save_to_disk(path.clone())(captured);
            app_exit_writer.write(AppExit::Success);
        },
    );
}

fn animate_harness_camera(mut cameras: Query<(&mut Transform, &mut HarnessCameraRig)>) {
    for (mut transform, mut rig) in &mut cameras {
        if rig.orbit_radians_per_frame != 0.0 {
            rig.yaw += rig.orbit_radians_per_frame;
        }
        *transform = camera_transform(*rig);
    }
}

fn camera_transform(rig: HarnessCameraRig) -> Transform {
    let rotation = Quat::from_euler(EulerRot::YXZ, rig.yaw, rig.pitch, 0.0);
    let offset = rotation * Vec3::new(0.0, 0.0, -rig.distance);
    Transform::from_translation(rig.focus + offset).looking_at(rig.focus, Vec3::Y)
}

fn spawn_placeholder_visual(
    commands: &mut Commands,
    name: &str,
    spec: &PlaceholderVisualSpec,
) -> Entity {
    let entity_name = format!("{name} {}", spec.root_label);
    #[allow(clippy::needless_collect)]
    let piece_bundles = spec
        .pieces
        .iter()
        .filter(|piece| piece.label != "Marker")
        .map(|piece| {
            (
                Name::new(format!("{name} {}", piece.label)),
                Mesh3d(piece.mesh.clone()),
                MeshMaterial3d(piece.material.clone()),
                piece.transform,
            )
        })
        .collect::<Vec<_>>();
    commands
        .spawn((
            Name::new(entity_name),
            Mesh3d(spec.mesh.clone()),
            MeshMaterial3d(spec.material.clone()),
            spec.transform,
            Children::spawn(SpawnIter(piece_bundles.into_iter())),
        ))
        .id()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headless_render_plugin_forces_the_fallback_adapter_for_stable_goldens() {
        let plugin = headless_render_plugin();
        let RenderCreation::Automatic(settings) = plugin.render_creation else {
            panic!("headless harness should let Bevy create the renderer");
        };

        assert!(settings.force_fallback_adapter);
    }
}
