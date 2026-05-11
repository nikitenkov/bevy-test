use super::*;

pub fn spawn_scene_cameras(
    mut commands: Commands,
    ui_camera_tuning: Option<Res<UiCameraTuning>>,
    ambient_light: Option<ResMut<GlobalAmbientLight>>,
    existing_world_camera: Option<Single<Entity, With<WorldCamera>>>,
    existing_ui_camera: Option<Single<Entity, With<UiCameraMarker>>>,
    existing_light: Option<Single<Entity, With<WorldLight>>>,
) {
    if existing_world_camera.is_none() {
        let controller = ui_camera_tuning
            .map_or_else(RtsCameraController::bootstrap_placeholder, |tuning| {
                tuning.runtime.default_controller()
            });
        let mut transform = Transform::default();
        apply_camera_transform(&mut transform, &controller);
        commands.spawn((
            Name::new("WorldCamera"),
            Camera3d::default(),
            Projection::Perspective(PerspectiveProjection {
                fov: 54.0_f32.to_radians(),
                ..default()
            }),
            transform,
            WorldCamera,
            controller,
        ));
    }

    if existing_ui_camera.is_none() {
        commands.spawn((
            Name::new("UiCamera"),
            Camera2d,
            Camera {
                order: 1,
                clear_color: ClearColorConfig::None,
                ..default()
            },
            IsDefaultUiCamera,
            UiCameraMarker,
        ));
    }

    if let Some(mut ambient_light) = ambient_light {
        *ambient_light = GlobalAmbientLight {
            color: Color::srgb(0.74, 0.77, 0.70),
            brightness: 36.0,
            ..default()
        };
    }

    if existing_light.is_none() {
        commands.spawn((
            Name::new("Sun"),
            WorldLight,
            DirectionalLight {
                illuminance: 6_800.0,
                shadows_enabled: false,
                ..default()
            },
            Transform::from_rotation(Quat::from_euler(EulerRot::YXZ, 0.46, -1.08, 0.0)),
        ));
    }
}

#[derive(Component, Debug, Clone, PartialEq)]
pub struct CachedOpeningCameraTargets(pub OpeningCameraTargets);

pub fn world_camera_needs_initialization(
    camera: Option<Single<&RtsCameraController, With<WorldCamera>>>,
) -> bool {
    camera.is_some_and(|controller| !controller.initialized)
}

pub fn cache_opening_camera_targets(
    mut commands: Commands,
    frame: Res<UiFrameReadModel>,
    camera_world: OpeningCameraTargetSource,
    cameras: Option<
        Single<
            (
                Entity,
                &RtsCameraController,
                Option<&CachedOpeningCameraTargets>,
            ),
            With<WorldCamera>,
        >,
    >,
) {
    let Some((camera_entity, controller, cached_targets)) = cameras.map(Single::into_inner) else {
        return;
    };
    // The schedule run_if already blocks steady-state execution once initialized.
    // Keep the local guard so run_system_once-based tests can still exercise the
    // system directly without re-staging startup targets.
    if controller.initialized {
        return;
    }

    let targets = opening_camera_targets(&frame, camera_world);
    if cached_targets.is_some_and(|cache| cache.0 == targets) {
        return;
    }

    commands
        .entity(camera_entity)
        .insert(CachedOpeningCameraTargets(targets));
}

pub fn initialize_rts_camera(
    mut commands: Commands,
    play_viewport_geometry: Res<UiPlayViewportGeometry>,
    camera_tuning: Res<UiCameraTuning>,
    startup_camera_override: Option<Res<StartupCameraOverride>>,
    cameras: Option<
        Single<
            (
                Entity,
                &mut RtsCameraController,
                &CachedOpeningCameraTargets,
                &mut Transform,
            ),
            With<WorldCamera>,
        >,
    >,
) {
    let Some((camera_entity, mut controller, cached_targets, mut transform)) =
        cameras.map(Single::into_inner)
    else {
        return;
    };

    initialize_rts_camera_controller(
        &mut controller,
        startup_camera_override.as_deref(),
        &cached_targets.0,
        play_viewport_geometry.size(),
        camera_tuning.runtime,
        camera_tuning.opening,
    );

    if controller.initialized {
        // Apply the opening transform immediately so `update_rts_camera` does not need to run
        // on the initialization frame. Without this, gating `update_rts_camera` behind
        // `camera_input_active` would leave the camera at its bootstrap position until the
        // player first moves the camera.
        apply_camera_transform(&mut transform, &controller);
        commands
            .entity(camera_entity)
            .remove::<CachedOpeningCameraTargets>();
    }
}

pub fn timed_cache_opening_camera_targets(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    commands: Commands,
    frame: Res<UiFrameReadModel>,
    camera_world: OpeningCameraTargetSource,
    cameras: Option<
        Single<
            (
                Entity,
                &RtsCameraController,
                Option<&CachedOpeningCameraTargets>,
            ),
            With<WorldCamera>,
        >,
    >,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ui_camera_perf_scope(perf_collector, "cache_opening_camera_targets");
    cache_opening_camera_targets(commands, frame, camera_world, cameras);
}

pub fn timed_initialize_rts_camera(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    commands: Commands,
    play_viewport_geometry: Res<UiPlayViewportGeometry>,
    camera_tuning: Res<UiCameraTuning>,
    startup_camera_override: Option<Res<StartupCameraOverride>>,
    cameras: Option<
        Single<
            (
                Entity,
                &mut RtsCameraController,
                &CachedOpeningCameraTargets,
                &mut Transform,
            ),
            With<WorldCamera>,
        >,
    >,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ui_camera_perf_scope(perf_collector, "initialize_rts_camera");
    initialize_rts_camera(
        commands,
        play_viewport_geometry,
        camera_tuning,
        startup_camera_override,
        cameras,
    );
}

pub fn startup_camera_override_from_env() -> Option<StartupCameraOverride> {
    parse_startup_camera_override(std::env::var(STARTUP_CAMERA_OVERRIDE_ENV).ok().as_deref())
}

pub fn parse_startup_camera_override(value: Option<&str>) -> Option<StartupCameraOverride> {
    let value = value?.trim();
    if value.is_empty() {
        return None;
    }

    let mut parts = value.split(',').map(str::trim);
    let focus_x = parts.next()?.parse::<f32>().ok()?;
    let focus_y = parts.next()?.parse::<f32>().ok()?;
    let yaw_degrees = parts.next()?.parse::<f32>().ok()?;
    let pitch_degrees = parts.next()?.parse::<f32>().ok()?;
    let distance = parts.next()?.parse::<f32>().ok()?;

    if parts.next().is_some()
        || !focus_x.is_finite()
        || !focus_y.is_finite()
        || !yaw_degrees.is_finite()
        || !pitch_degrees.is_finite()
        || !distance.is_finite()
        || distance <= 0.0
    {
        return None;
    }

    Some(StartupCameraOverride {
        focus: Vec2::new(focus_x, focus_y),
        yaw: yaw_degrees.to_radians(),
        pitch: pitch_degrees.to_radians(),
        distance,
    })
}
