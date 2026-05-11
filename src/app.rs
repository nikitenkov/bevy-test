#[cfg(test)]
use bevy::log::LogPlugin;
use bevy::remote::RemotePlugin;
use bevy::remote::http::RemoteHttpPlugin;
#[cfg(test)]
use bevy::render::RenderPlugin;
#[cfg(test)]
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
#[cfg(test)]
use bevy::window::ExitCondition;
use bevy::window::WindowResolution;
use bevy::winit::WinitPlugin;

use crate::gameplay::GameplayPlugin;
use crate::gameplay::catalog::install_gameplay_catalogs;
use crate::gameplay::presentation::placeholder::PlaceholderConfigs;
use crate::gameplay::world::{
    ScenarioRegistry, SelectedStartVariant, SelectedStartVariantDiagnostics, StartVariantKind,
    StartVariantRegistry,
};
use crate::prelude::*;
use crate::remote::register_remote_methods;
use crate::schedule_diagnostics::configure_development_ambiguity_detection;

const WINDOW_TITLE: &str = "Gatherers 2";
const WINDOW_WIDTH: u32 = 1280;
const WINDOW_HEIGHT: u32 = 720;
const START_VARIANT_ENV: &str = "GATHERERS_START_VARIANT";
const STARTUP_SCREENSHOT_ENV: &str = "GATHERERS_STARTUP_SCREENSHOT";
const STARTUP_SCREENSHOT_DELAY_ENV: &str = "GATHERERS_STARTUP_SCREENSHOT_DELAY_FRAMES";
const ENABLE_REMOTE_ENV: &str = "GATHERERS_ENABLE_REMOTE";
const SEED_ENV: &str = "GATHERERS_SEED";
const START_POLICY_ENV: &str = "GATHERERS_START_POLICY";
pub const DEFAULT_SCREENSHOT_DELAY_FRAMES: u16 = 12;

#[derive(Debug, Clone, PartialEq, Eq)]
struct AppStartupConfig {
    start_variant: Option<SelectedStartVariant>,
    startup_screenshot: Option<StartupScreenshotConfig>,
    remote_enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppStartupConfigError {
    BootstrapRegistryUnavailable {
        message: String,
    },
    GameplayCatalogUnavailable {
        message: String,
    },
    PlaceholderConfigUnavailable {
        message: String,
    },
    UnknownStartVariantId {
        requested: String,
        source_env: &'static str,
        available_variant_ids: Vec<String>,
    },
    UnknownStartPolicyId {
        requested: String,
        source_env: &'static str,
        available_policy_ids: Vec<String>,
    },
    StartPolicyRequiresProceduralStart {
        requested: String,
        source_env: &'static str,
        start_variant: String,
    },
    InvalidSeed {
        raw_value: String,
        source_env: &'static str,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StartupScreenshotConfig {
    path: String,
    frames_until_capture: u16,
}

#[derive(Resource, Debug, Clone, PartialEq, Eq)]
struct StartupScreenshotCapture {
    path: String,
    frames_until_capture: u16,
}

pub fn new_app() -> Result<App, AppStartupConfigError> {
    let config = AppStartupConfig::from_env()?;
    new_app_with_startup_config_and_winit_mode(config, false)
}

pub fn format_startup_failure(error: &AppStartupConfigError) -> String {
    match startup_request_diagnostics() {
        Some(diagnostics) => format!("{error}; startup request: {diagnostics}"),
        None => error.to_string(),
    }
}

fn new_app_with_startup_config_and_winit_mode(
    config: AppStartupConfig,
    run_on_any_thread: bool,
) -> Result<App, AppStartupConfigError> {
    let (scenario_registry, start_variant_registry, selected_variant) =
        resolve_bootstrap_start_variant_resources(&config)?;
    let mut app = App::new();
    configure_base_app_with_winit_thread_mode(&mut app, run_on_any_thread);
    configure_startup_config(
        &mut app,
        &config,
        scenario_registry,
        start_variant_registry,
        selected_variant,
    );
    install_gameplay_catalogs(app.world_mut()).map_err(|error| {
        AppStartupConfigError::GameplayCatalogUnavailable {
            message: error.to_string(),
        }
    })?;
    let placeholder_configs = {
        let construction_catalog =
            app.world()
                .resource::<crate::gameplay::construction::prelude::ConstructionCatalog>();
        PlaceholderConfigs::load_from_assets(construction_catalog)
    }
    .map_err(
        |error| AppStartupConfigError::PlaceholderConfigUnavailable {
            message: error.to_string(),
        },
    )?;
    app.insert_resource(placeholder_configs);
    app.add_plugins(GameplayPlugin);
    Ok(app)
}

pub fn configure_base_app(app: &mut App) {
    configure_base_app_with_winit_thread_mode(app, false);
}

pub fn configure_base_app_on_any_thread(app: &mut App) {
    configure_base_app_with_winit_thread_mode(app, true);
}

fn configure_base_app_with_winit_thread_mode(app: &mut App, run_on_any_thread: bool) {
    configure_development_ambiguity_detection(app);

    let window_plugin = WindowPlugin {
        primary_window: Some(Window {
            title: WINDOW_TITLE.into(),
            resolution: WindowResolution::new(WINDOW_WIDTH, WINDOW_HEIGHT),
            resizable: true,
            ..default()
        }),
        ..default()
    };
    #[cfg(test)]
    let window_plugin = WindowPlugin {
        primary_window: None,
        exit_condition: ExitCondition::DontExit,
        ..window_plugin
    };

    let default_plugins = DefaultPlugins
        .set(window_plugin)
        .set(WinitPlugin { run_on_any_thread });
    #[cfg(test)]
    let default_plugins = default_plugins
        // Lib tests construct multiple full apps in one process, so avoid
        // reinstalling the global logger from DefaultPlugins.
        .disable::<LogPlugin>()
        .set(RenderPlugin {
            synchronous_pipeline_compilation: true,
            ..default()
        })
        .disable::<PipelinedRenderingPlugin>()
        .disable::<WinitPlugin>();

    app.insert_resource(ClearColor(Color::srgb(0.11, 0.13, 0.18)))
        .add_plugins(default_plugins)
        .add_plugins(MeshPickingPlugin);
}

impl AppStartupConfig {
    fn from_env() -> Result<Self, AppStartupConfigError> {
        Self::from_env_lookup(|key| std::env::var(key).ok())
    }

    fn from_env_lookup(
        mut lookup: impl FnMut(&str) -> Option<String>,
    ) -> Result<Self, AppStartupConfigError> {
        let start_variant = lookup(START_VARIANT_ENV);
        let raw_seed = lookup(SEED_ENV);
        let seed = match raw_seed {
            Some(value) => {
                let trimmed = value.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed.parse::<u64>().map_err(|_| {
                        AppStartupConfigError::InvalidSeed {
                            raw_value: value,
                            source_env: SEED_ENV,
                        }
                    })?)
                }
            }
            None => None,
        };

        Ok(Self {
            start_variant: parse_start_variant(
                start_variant.as_deref(),
                seed,
                lookup(START_POLICY_ENV).as_deref(),
            )?,
            startup_screenshot: resolve_startup_screenshot_config(&mut lookup),
            remote_enabled: lookup(ENABLE_REMOTE_ENV).as_deref() == Some("1"),
        })
    }
}

fn resolve_startup_screenshot_config(
    lookup: &mut impl FnMut(&str) -> Option<String>,
) -> Option<StartupScreenshotConfig> {
    let path = lookup(STARTUP_SCREENSHOT_ENV)?;
    let path = path.trim();
    if path.is_empty() {
        return None;
    }

    Some(StartupScreenshotConfig {
        path: path.to_string(),
        frames_until_capture: parse_startup_screenshot_delay_frames(
            lookup(STARTUP_SCREENSHOT_DELAY_ENV).as_deref(),
        ),
    })
}

fn resolve_bootstrap_start_variant_resources(
    config: &AppStartupConfig,
) -> Result<(ScenarioRegistry, StartVariantRegistry, SelectedStartVariant), AppStartupConfigError> {
    let scenario_registry = ScenarioRegistry::try_shared()
        .map_err(
            |error| AppStartupConfigError::BootstrapRegistryUnavailable {
                message: error.to_string(),
            },
        )?
        .clone();
    let start_variant_registry = StartVariantRegistry::from_scenario_registry(&scenario_registry)
        .map_err(|error| {
        AppStartupConfigError::BootstrapRegistryUnavailable {
            message: error.to_string(),
        }
    })?;
    let selected_variant = config.start_variant.clone().unwrap_or_else(|| {
        SelectedStartVariant::authored_scenario(start_variant_registry.default_id())
    });

    match &selected_variant {
        SelectedStartVariant::AuthoredScenario(scenario_id) => {
            if !scenario_registry.contains(scenario_id.as_str()) {
                return Err(AppStartupConfigError::UnknownStartVariantId {
                    requested: scenario_id.as_str().to_string(),
                    source_env: START_VARIANT_ENV,
                    available_variant_ids: start_variant_registry
                        .ordered_ids()
                        .map(str::to_string)
                        .collect(),
                });
            }
        }
        SelectedStartVariant::ProceduralPreset { preset_id, .. } => {
            if !start_variant_registry.contains(preset_id.as_ref()) {
                return Err(AppStartupConfigError::UnknownStartVariantId {
                    requested: preset_id.to_string(),
                    source_env: START_VARIANT_ENV,
                    available_variant_ids: start_variant_registry
                        .ordered_ids()
                        .map(str::to_string)
                        .collect(),
                });
            }
        }
    }

    Ok((scenario_registry, start_variant_registry, selected_variant))
}

fn configure_startup_config(
    app: &mut App,
    config: &AppStartupConfig,
    scenario_registry: ScenarioRegistry,
    start_variant_registry: StartVariantRegistry,
    selected_variant: SelectedStartVariant,
) {
    let start_variant_diagnostics: SelectedStartVariantDiagnostics = selected_variant.diagnostics();
    app.insert_resource(scenario_registry)
        .insert_resource(start_variant_registry)
        .insert_resource(start_variant_diagnostics)
        .insert_resource(selected_variant);

    if let Some(capture) = &config.startup_screenshot {
        add_screenshot_capture(app, capture.path.clone(), capture.frames_until_capture);
    }

    register_remote_reflect_types(app);

    if config.remote_enabled {
        let remote_plugin = register_remote_methods(RemotePlugin::default());
        app.add_plugins(remote_plugin)
            .add_plugins(RemoteHttpPlugin::default());
    }
}

fn register_remote_reflect_types(app: &mut App) {
    use crate::gameplay::construction::components::{
        Building, BuildingPlaceholder, ConstructionSite, ConstructionState, ConstructionTarget,
        PublicStorageCapacity, ShelterCapacity,
    };
    use crate::gameplay::construction::workstation::{
        ActiveWorkstationWorkers, AllowedWorkstationRoutes, WorkstationBufferEntities,
        WorkstationBufferOwner, WorkstationCapacity, WorkstationOutputBuffer,
        WorkstationStationStock, WorkstationWorkbench, WorkstationWorkbenchAssignment,
        WorkstationWorkbenchCleanupRequested, WorkstationWorkbenchEntities,
        WorkstationWorkbenchLifecycle, WorkstationWorkbenchOwner, WorkstationWorkbenchSlot,
    };
    app.register_type::<Building>()
        .register_type::<BuildingPlaceholder>()
        .register_type::<ConstructionSite>()
        .register_type::<ConstructionState>()
        .register_type::<ConstructionTarget>()
        .register_type::<PublicStorageCapacity>()
        .register_type::<ShelterCapacity>()
        .register_type::<ActiveWorkstationWorkers>()
        .register_type::<AllowedWorkstationRoutes>()
        .register_type::<WorkstationBufferEntities>()
        .register_type::<WorkstationBufferOwner>()
        .register_type::<WorkstationCapacity>()
        .register_type::<WorkstationOutputBuffer>()
        .register_type::<WorkstationStationStock>()
        .register_type::<WorkstationWorkbench>()
        .register_type::<WorkstationWorkbenchAssignment>()
        .register_type::<WorkstationWorkbenchCleanupRequested>()
        .register_type::<WorkstationWorkbenchEntities>()
        .register_type::<WorkstationWorkbenchLifecycle>()
        .register_type::<WorkstationWorkbenchOwner>()
        .register_type::<WorkstationWorkbenchSlot>();
}

pub fn add_screenshot_capture(app: &mut App, path: String, frames_until_capture: u16) {
    app.insert_resource(StartupScreenshotCapture {
        path,
        frames_until_capture,
    })
    .add_systems(Last, capture_startup_screenshot);
}

pub fn advance_startup_screenshot_capture_frame(app: &mut App) {
    use bevy::ecs::system::RunSystemOnce;

    app.world_mut()
        .run_system_once(capture_startup_screenshot)
        .expect("startup screenshot capture system should run");
}

fn advance_startup_screenshot_capture(capture: &mut StartupScreenshotCapture) -> Option<String> {
    if capture.frames_until_capture > 0 {
        capture.frames_until_capture -= 1;
        return None;
    }

    Some(capture.path.clone())
}

fn spawn_startup_screenshot_request(commands: &mut Commands, path: String) {
    commands.spawn(Screenshot::primary_window()).observe(
        move |captured: On<ScreenshotCaptured>, mut app_exit_writer: MessageWriter<AppExit>| {
            save_to_disk(path.clone())(captured);
            app_exit_writer.write(AppExit::Success);
        },
    );
}

fn parse_startup_screenshot_delay_frames(value: Option<&str>) -> u16 {
    value
        .and_then(|value| value.parse::<u16>().ok())
        .filter(|frames| *frames > 0)
        .unwrap_or(DEFAULT_SCREENSHOT_DELAY_FRAMES)
}

fn parse_start_variant(
    start_variant: Option<&str>,
    seed: Option<u64>,
    start_policy: Option<&str>,
) -> Result<Option<SelectedStartVariant>, AppStartupConfigError> {
    let explicit_start_policy = selected_start_policy_value(start_policy);
    let Some((value, source_env)) = selected_start_variant_value(start_variant) else {
        if let Some((policy_id, policy_source_env)) = explicit_start_policy {
            return Err(AppStartupConfigError::StartPolicyRequiresProceduralStart {
                requested: policy_id.to_string(),
                source_env: policy_source_env,
                start_variant: String::from("<default>"),
            });
        }
        return Ok(None);
    };
    let registry = StartVariantRegistry::try_shared().map_err(|error| {
        AppStartupConfigError::BootstrapRegistryUnavailable {
            message: error.to_string(),
        }
    })?;

    let (lookup_id, require_authored) = match value.strip_prefix("authored:") {
        Some(stripped) => (stripped, true),
        None => (value, false),
    };

    match registry.entry(lookup_id) {
        Some(entry) if !require_authored || entry.is_authored_scenario() => match entry.kind() {
            StartVariantKind::AuthoredScenario => explicit_start_policy.map_or_else(
                || Ok(Some(SelectedStartVariant::authored_scenario(lookup_id))),
                |(policy_id, policy_source_env)| {
                    Err(AppStartupConfigError::StartPolicyRequiresProceduralStart {
                        requested: policy_id.to_string(),
                        source_env: policy_source_env,
                        start_variant: lookup_id.to_string(),
                    })
                },
            ),
            StartVariantKind::ProceduralPreset => {
                let preset_registry = crate::gameplay::world::bootstrap::presets::ProceduralStartPresetRegistry::try_shared().map_err(|error| {
                    AppStartupConfigError::BootstrapRegistryUnavailable {
                        message: error.to_string(),
                    }
                })?;
                let preset = preset_registry
                    .preset(lookup_id)
                    .expect("procedural preset must exist if in StartVariantRegistry");
                let seed = seed.unwrap_or_else(|| preset.default_seed_policy.seed(lookup_id));
                explicit_start_policy.map_or_else(
                    || Ok(Some(SelectedStartVariant::procedural_preset(lookup_id, seed))),
                    |(policy_id, policy_source_env)| {
                        let start_policy_registry = crate::gameplay::world::bootstrap::ProceduralStartPolicyRegistry::try_shared().map_err(|error| {
                            AppStartupConfigError::BootstrapRegistryUnavailable {
                                message: error.to_string(),
                            }
                        })?;
                        if !start_policy_registry.contains(policy_id) {
                            return Err(AppStartupConfigError::UnknownStartPolicyId {
                                requested: policy_id.to_string(),
                                source_env: policy_source_env,
                                available_policy_ids: start_policy_registry
                                    .ordered_ids()
                                    .map(str::to_string)
                                    .collect(),
                            });
                        }
                        Ok(Some(SelectedStartVariant::procedural_preset_with_start_policy(
                            lookup_id, seed, policy_id,
                        )))
                    },
                )
            }
        },
        _ => Err(AppStartupConfigError::UnknownStartVariantId {
            requested: value.to_string(),
            source_env,
            available_variant_ids: registry.ordered_ids().map(str::to_string).collect(),
        }),
    }
}

fn selected_start_variant_value(start_variant: Option<&str>) -> Option<(&str, &'static str)> {
    let value = start_variant?;
    let value = value.trim();
    (!value.is_empty()).then_some((value, START_VARIANT_ENV))
}

fn selected_start_policy_value(start_policy: Option<&str>) -> Option<(&str, &'static str)> {
    let value = start_policy?;
    let value = value.trim();
    (!value.is_empty()).then_some((value, START_POLICY_ENV))
}

impl std::fmt::Display for AppStartupConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BootstrapRegistryUnavailable { message } => {
                write!(f, "failed to load world-start registries: {message}")
            }
            Self::GameplayCatalogUnavailable { message } => {
                write!(f, "failed to load gameplay catalogs: {message}")
            }
            Self::PlaceholderConfigUnavailable { message } => {
                write!(f, "failed to load placeholder configs: {message}")
            }
            Self::UnknownStartVariantId {
                requested,
                source_env,
                available_variant_ids,
            } => write!(
                f,
                "unknown start variant `{requested}` from {source_env}; available variant ids: {}",
                available_variant_ids.join(", ")
            ),
            Self::UnknownStartPolicyId {
                requested,
                source_env,
                available_policy_ids,
            } => write!(
                f,
                "unknown start policy `{requested}` from {source_env}; available start policy ids: {}",
                available_policy_ids.join(", ")
            ),
            Self::StartPolicyRequiresProceduralStart {
                requested,
                source_env,
                start_variant,
            } => write!(
                f,
                "start policy `{requested}` from {source_env} requires a procedural start variant, but startup is selecting `{start_variant}`"
            ),
            Self::InvalidSeed {
                raw_value,
                source_env,
            } => write!(f, "invalid seed `{raw_value}` from {source_env}"),
        }
    }
}

impl std::error::Error for AppStartupConfigError {}

fn startup_request_diagnostics() -> Option<String> {
    let mut parts = Vec::new();
    if let Some(start_variant) = current_trimmed_env(START_VARIANT_ENV) {
        parts.push(format!("start_variant={start_variant}"));
    }
    if let Some(seed) = current_trimmed_env(SEED_ENV) {
        parts.push(format!("seed={seed}"));
    }
    if let Some(start_policy) = current_trimmed_env(START_POLICY_ENV) {
        parts.push(format!("start_policy={start_policy}"));
    }

    (!parts.is_empty()).then(|| parts.join(", "))
}

fn current_trimmed_env(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn capture_startup_screenshot(
    mut commands: Commands,
    capture: Option<ResMut<StartupScreenshotCapture>>,
) {
    let Some(mut capture) = capture else {
        return;
    };

    let Some(path) = advance_startup_screenshot_capture(&mut capture) else {
        return;
    };
    commands.remove_resource::<StartupScreenshotCapture>();
    spawn_startup_screenshot_request(&mut commands, path);
}

#[cfg(test)]
mod tests {
    use bevy::ecs::schedule::{LogLevel, ScheduleBuildError, ScheduleBuildWarning, ScheduleLabel};
    use bevy::time::{Fixed, Virtual};

    use super::*;
    use crate::gameplay::testing::fixtures::drain_messages;
    use crate::gameplay::ui::UiPlugin;
    use crate::gameplay::world::WorldPlugin;
    use crate::gameplay::world::bootstrap::{preset_ids, scenario_ids};

    fn new_startup_app_for_test(config: AppStartupConfig) -> App {
        new_app_with_startup_config_and_winit_mode(config, true)
            .expect("startup config should build a gameplay app")
    }

    fn full_app_test_lock() -> &'static Mutex<()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
    }

    fn prepare_full_app_schedules(app: &mut App) {
        app.finish();
        app.cleanup();
    }

    fn project_origin_schedule_ambiguities(
        app: &mut App,
    ) -> BTreeMap<&'static str, BTreeSet<String>> {
        BTreeMap::from([
            (
                "Update",
                project_origin_ambiguities_for_schedule(app, "Update", Update),
            ),
            (
                "FixedUpdate",
                project_origin_ambiguities_for_schedule(app, "FixedUpdate", FixedUpdate),
            ),
        ])
    }

    fn project_origin_ambiguities_for_schedule<L>(
        app: &mut App,
        schedule_name: &'static str,
        label: L,
    ) -> BTreeSet<String>
    where
        L: ScheduleLabel,
    {
        let label = label.intern();
        app.edit_schedule(label, |schedule| {
            let mut settings = schedule.get_build_settings();
            settings.ambiguity_detection = LogLevel::Error;
            settings.use_shortnames = false;
            schedule.set_build_settings(settings);
        });

        let ambiguity_report = app.world_mut().schedule_scope(label, |world, schedule| {
            match schedule.initialize(world) {
                Ok(()) => None,
                Err(error @ ScheduleBuildError::Elevated(ScheduleBuildWarning::Ambiguity(_))) => {
                    Some(error.to_string(schedule.graph(), world))
                }
                Err(error) => panic!(
                    "unexpected schedule build error for {schedule_name}: {}",
                    error.to_string(schedule.graph(), world)
                ),
            }
        });

        ambiguity_report.map_or_else(BTreeSet::new, |report| {
            parse_project_origin_ambiguity_pairs(&report)
        })
    }

    fn parse_project_origin_ambiguity_pairs(report: &str) -> BTreeSet<String> {
        report
            .lines()
            .filter_map(|line| line.strip_prefix(" -- "))
            .filter_map(|line| line.split_once(" and "))
            .filter_map(|(system_a, system_b)| project_origin_conflict_pair(system_a, system_b))
            .collect()
    }

    fn project_origin_conflict_pair(system_a: &str, system_b: &str) -> Option<String> {
        let system_a = normalize_schedule_system_name(system_a);
        let system_b = normalize_schedule_system_name(system_b);
        if !system_a.starts_with("gatherers2::") && !system_b.starts_with("gatherers2::") {
            return None;
        }

        let mut systems = [system_a.to_string(), system_b.to_string()];
        systems.sort();
        Some(format!("{} <> {}", systems[0], systems[1]))
    }

    fn normalize_schedule_system_name(name: &str) -> &str {
        name.split(" (in ").next().unwrap_or(name)
    }

    fn expected_full_app_project_origin_ambiguities() -> BTreeMap<&'static str, BTreeSet<String>> {
        BTreeMap::from([
            ("FixedUpdate", BTreeSet::new()),
            ("Update", BTreeSet::new()),
        ])
    }

    #[test]
    fn startup_config_lookup_resolves_representative_env_overrides() {
        let config = AppStartupConfig::from_env_lookup(|key| match key {
            START_VARIANT_ENV => Some(String::from("sandbox")),
            STARTUP_SCREENSHOT_ENV => Some(String::from("/tmp/startup.png")),
            STARTUP_SCREENSHOT_DELAY_ENV => Some(String::from("48")),
            ENABLE_REMOTE_ENV => Some(String::from("1")),
            _ => None,
        })
        .expect("startup config should accept registered scenario ids");

        assert_eq!(
            config,
            AppStartupConfig {
                start_variant: Some(SelectedStartVariant::from(scenario_ids::SANDBOX)),
                startup_screenshot: Some(StartupScreenshotConfig {
                    path: String::from("/tmp/startup.png"),
                    frames_until_capture: 48,
                }),
                remote_enabled: true,
            }
        );
    }

    #[test]
    fn default_startup_app_composes_base_and_gameplay_plugins_without_optional_features() {
        let _lock = full_app_test_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let app = new_startup_app_for_test(AppStartupConfig {
            start_variant: None,
            startup_screenshot: None,
            remote_enabled: false,
        });

        assert!(app.world().contains_resource::<ClearColor>());
        assert!(!app.is_plugin_added::<WinitPlugin>());
        assert!(app.is_plugin_added::<MeshPickingPlugin>());
        assert!(app.is_plugin_added::<GameplayPlugin>());
        assert!(app.is_plugin_added::<WorldPlugin>());
        assert!(app.is_plugin_added::<UiPlugin>());
        assert!(
            !app.world()
                .contains_resource::<crate::gameplay::world::SelectedScenarioId>(),
            "startup should select the world through SelectedStartVariant without a parallel scenario resource"
        );
        assert_eq!(
            app.world().get_resource::<SelectedStartVariant>(),
            Some(&SelectedStartVariant::from(scenario_ids::GUIDED_OPENING))
        );
        assert!(app.world().contains_resource::<StartVariantRegistry>());
        assert_eq!(
            app.world().resource::<Time<Fixed>>().timestep(),
            crate::gameplay::world::GameplayClockPolicy::FIXED_TIMESTEP
        );
        assert_eq!(
            app.world().resource::<Time<Virtual>>().max_delta(),
            crate::gameplay::world::GameplayClockPolicy::VIRTUAL_MAX_DELTA
        );
        assert!(!app.world().contains_resource::<StartupScreenshotCapture>());
        assert!(!app.is_plugin_added::<RemotePlugin>());
        assert!(!app.is_plugin_added::<RemoteHttpPlugin>());
        assert!(app.world().contains_resource::<PlaceholderConfigs>());
    }

    #[test]
    fn full_app_test_builder_disables_log_plugin_for_repeatable_startup_coverage() {
        let _lock = full_app_test_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let app = new_startup_app_for_test(AppStartupConfig {
            start_variant: None,
            startup_screenshot: None,
            remote_enabled: false,
        });

        assert!(!app.is_plugin_added::<LogPlugin>());
    }

    #[test]
    fn full_app_schedules_match_known_project_origin_ambiguities() {
        let _lock = full_app_test_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut app = new_startup_app_for_test(AppStartupConfig {
            start_variant: None,
            startup_screenshot: None,
            remote_enabled: false,
        });

        prepare_full_app_schedules(&mut app);

        let actual = project_origin_schedule_ambiguities(&mut app);
        let expected = expected_full_app_project_origin_ambiguities();

        assert_eq!(
            actual, expected,
            "full-app project-origin schedule ambiguity inventory changed: {actual:#?}"
        );
    }

    #[test]
    fn startup_config_applies_scenario_remote_and_screenshot_overrides_together() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        let (scenario_registry, start_variant_registry, selected_variant) =
            resolve_bootstrap_start_variant_resources(&AppStartupConfig {
                start_variant: Some(SelectedStartVariant::from(scenario_ids::SANDBOX)),
                startup_screenshot: Some(StartupScreenshotConfig {
                    path: String::from("/tmp/late-frame.png"),
                    frames_until_capture: 24,
                }),
                remote_enabled: true,
            })
            .expect("startup resources should resolve");
        configure_startup_config(
            &mut app,
            &AppStartupConfig {
                start_variant: Some(SelectedStartVariant::from(scenario_ids::SANDBOX)),
                startup_screenshot: Some(StartupScreenshotConfig {
                    path: String::from("/tmp/late-frame.png"),
                    frames_until_capture: 24,
                }),
                remote_enabled: true,
            },
            scenario_registry,
            start_variant_registry,
            selected_variant,
        );
        app.add_plugins(GameplayPlugin);

        assert!(
            !app.world()
                .contains_resource::<crate::gameplay::world::SelectedScenarioId>(),
            "startup overrides should not reintroduce the legacy scenario resource"
        );
        assert_eq!(
            app.world().get_resource::<SelectedStartVariant>(),
            Some(&SelectedStartVariant::from(scenario_ids::SANDBOX))
        );
        assert_eq!(
            app.world().get_resource::<StartupScreenshotCapture>(),
            Some(&StartupScreenshotCapture {
                path: String::from("/tmp/late-frame.png"),
                frames_until_capture: 24,
            })
        );
        assert!(app.is_plugin_added::<GameplayPlugin>());
        assert!(app.is_plugin_added::<RemotePlugin>());
        assert!(app.is_plugin_added::<RemoteHttpPlugin>());
    }

    #[test]
    fn startup_screenshot_delay_parser_accepts_positive_values() {
        assert_eq!(parse_startup_screenshot_delay_frames(Some("48")), 48);
        assert_eq!(parse_startup_screenshot_delay_frames(Some("240")), 240);
    }

    #[test]
    fn startup_screenshot_capture_countdown_waits_until_zero_before_requesting_capture() {
        let mut capture = StartupScreenshotCapture {
            path: String::from("/tmp/startup.png"),
            frames_until_capture: DEFAULT_SCREENSHOT_DELAY_FRAMES,
        };

        assert_eq!(advance_startup_screenshot_capture(&mut capture), None);
        assert_eq!(
            capture.frames_until_capture,
            DEFAULT_SCREENSHOT_DELAY_FRAMES - 1
        );

        capture.frames_until_capture = 0;
        assert_eq!(
            advance_startup_screenshot_capture(&mut capture),
            Some(String::from("/tmp/startup.png"))
        );
    }

    #[test]
    fn startup_screenshot_capture_zero_delay_schedules_once_and_removes_resource() {
        let mut app = App::new();
        add_screenshot_capture(&mut app, String::from("/tmp/startup.png"), 0);

        app.update();
        assert!(!app.world().contains_resource::<StartupScreenshotCapture>());

        let screenshot_count_after_first_update = app
            .world_mut()
            .query_filtered::<Entity, With<Screenshot>>()
            .iter(app.world())
            .count();
        assert_eq!(screenshot_count_after_first_update, 1);

        app.update();
        let screenshot_count_after_second_update = app
            .world_mut()
            .query_filtered::<Entity, With<Screenshot>>()
            .iter(app.world())
            .count();
        assert_eq!(screenshot_count_after_second_update, 1);
    }

    #[test]
    fn startup_screenshot_capture_requests_app_exit_after_capture_event() {
        let mut app = App::new();
        app.add_message::<AppExit>();
        add_screenshot_capture(&mut app, String::from("/tmp/startup-capture.png"), 0);

        app.update();

        let screenshot_entity = app
            .world_mut()
            .query_filtered::<Entity, With<Screenshot>>()
            .single(app.world())
            .unwrap();
        app.world_mut().trigger(ScreenshotCaptured {
            entity: screenshot_entity,
            image: Image::default(),
        });

        let app_exit_messages = drain_messages::<AppExit>(&mut app);
        assert!(matches!(app_exit_messages.as_slice(), [AppExit::Success]));

        let _ = std::fs::remove_file("/tmp/startup-capture.png");
    }

    #[test]
    fn startup_screenshot_delay_parser_falls_back_to_default() {
        assert_eq!(
            parse_startup_screenshot_delay_frames(None),
            DEFAULT_SCREENSHOT_DELAY_FRAMES
        );
        assert_eq!(
            parse_startup_screenshot_delay_frames(Some("0")),
            DEFAULT_SCREENSHOT_DELAY_FRAMES
        );
        assert_eq!(
            parse_startup_screenshot_delay_frames(Some("not-a-number")),
            DEFAULT_SCREENSHOT_DELAY_FRAMES
        );
    }

    fn expected_available_start_variant_ids() -> Vec<String> {
        vec![
            String::from(scenario_ids::GUIDED_OPENING),
            String::from(scenario_ids::SANDBOX),
            String::from(preset_ids::BOUNDED_V1),
            String::from(preset_ids::FORAGER_SHORE_V1),
            String::from(preset_ids::RIDGE_PUSH_V1),
        ]
    }

    fn expected_available_start_policy_ids() -> Vec<String> {
        crate::gameplay::world::bootstrap::ProceduralStartPolicyRegistry::shared()
            .ordered_ids()
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn start_variant_parser_accepts_registered_authored_ids() {
        assert_eq!(
            parse_start_variant(Some("guided_opening"), None, None),
            Ok(Some(SelectedStartVariant::from(
                scenario_ids::GUIDED_OPENING
            )))
        );
        assert_eq!(
            parse_start_variant(Some("sandbox"), None, None),
            Ok(Some(SelectedStartVariant::from(scenario_ids::SANDBOX)))
        );
        assert_eq!(
            parse_start_variant(Some("authored:sandbox"), None, None),
            Ok(Some(SelectedStartVariant::from(scenario_ids::SANDBOX)))
        );
    }

    #[test]
    fn start_variant_parser_rejects_authored_prefix_with_procedural_preset_id() {
        // `authored:bounded_v1` must be rejected: the `authored:` prefix asserts an authored
        // scenario, but `bounded_v1` is a procedural preset.
        let error = parse_start_variant(Some("authored:bounded_v1"), None, None)
            .expect_err("authored: prefix with a procedural preset id should be rejected");
        assert!(matches!(
            error,
            AppStartupConfigError::UnknownStartVariantId { ref requested, .. }
                if requested == "authored:bounded_v1"
        ));

        // `authored:` with an empty suffix should also be rejected.
        let error = parse_start_variant(Some("authored:"), None, None)
            .expect_err("authored: with empty suffix should be rejected");
        assert!(matches!(
            error,
            AppStartupConfigError::UnknownStartVariantId { ref requested, .. }
                if requested == "authored:"
        ));
    }

    #[test]
    fn start_variant_parser_accepts_procedural_preset_id() {
        assert_eq!(
            parse_start_variant(Some(preset_ids::BOUNDED_V1), Some(42), None),
            Ok(Some(SelectedStartVariant::procedural_preset(
                preset_ids::BOUNDED_V1,
                42
            )))
        );
        assert_eq!(
            parse_start_variant(Some(preset_ids::FORAGER_SHORE_V1), Some(7), None),
            Ok(Some(SelectedStartVariant::procedural_preset(
                preset_ids::FORAGER_SHORE_V1,
                7
            )))
        );
    }

    #[test]
    fn start_variant_parser_accepts_explicit_start_policy_for_procedural_preset() {
        assert_eq!(
            parse_start_variant(
                Some(preset_ids::BOUNDED_V1),
                Some(42),
                Some("sparse_camp_v1"),
            ),
            Ok(Some(
                SelectedStartVariant::procedural_preset_with_start_policy(
                    preset_ids::BOUNDED_V1,
                    42,
                    "sparse_camp_v1",
                )
            ))
        );
    }

    #[test]
    fn start_variant_parser_rejects_unknown_start_policy_with_available_ids() {
        let error = parse_start_variant(
            Some(preset_ids::BOUNDED_V1),
            Some(42),
            Some("missing_policy"),
        )
        .expect_err("unknown start policies should surface an explicit diagnostic");
        assert_eq!(
            error,
            AppStartupConfigError::UnknownStartPolicyId {
                requested: String::from("missing_policy"),
                source_env: START_POLICY_ENV,
                available_policy_ids: expected_available_start_policy_ids(),
            }
        );
    }

    #[test]
    fn start_variant_parser_rejects_start_policy_without_procedural_start() {
        let error = parse_start_variant(None, None, Some("seeded_camp_v1"))
            .expect_err("start policies require an explicit procedural start");
        assert_eq!(
            error,
            AppStartupConfigError::StartPolicyRequiresProceduralStart {
                requested: String::from("seeded_camp_v1"),
                source_env: START_POLICY_ENV,
                start_variant: String::from("<default>"),
            }
        );

        let error = parse_start_variant(Some("guided_opening"), None, Some("seeded_camp_v1"))
            .expect_err("authored starts cannot accept procedural start policies");
        assert_eq!(
            error,
            AppStartupConfigError::StartPolicyRequiresProceduralStart {
                requested: String::from("seeded_camp_v1"),
                source_env: START_POLICY_ENV,
                start_variant: String::from("guided_opening"),
            }
        );
    }

    #[test]
    fn start_variant_parser_rejects_unknown_values_with_available_ids() {
        let error = parse_start_variant(Some("guided"), None, None)
            .expect_err("legacy aliases should surface an explicit diagnostic");
        assert_eq!(
            error,
            AppStartupConfigError::UnknownStartVariantId {
                requested: String::from("guided"),
                source_env: START_VARIANT_ENV,
                available_variant_ids: expected_available_start_variant_ids(),
            }
        );

        let error = parse_start_variant(Some("late_game"), None, None)
            .expect_err("unknown ids should surface an explicit diagnostic");
        assert_eq!(
            error,
            AppStartupConfigError::UnknownStartVariantId {
                requested: String::from("late_game"),
                source_env: START_VARIANT_ENV,
                available_variant_ids: expected_available_start_variant_ids(),
            }
        );

        assert_eq!(parse_start_variant(None, None, None), Ok(None));
        assert_eq!(parse_start_variant(Some(""), None, None), Ok(None));
    }

    #[test]
    fn scenario_registry_exposes_stable_ids_and_metadata() {
        let registry = ScenarioRegistry::load_from_assets().expect("scenario assets should load");
        assert_eq!(
            registry.ordered_ids().collect::<Vec<_>>(),
            vec![scenario_ids::GUIDED_OPENING, scenario_ids::SANDBOX]
        );
        let guided = registry
            .metadata(scenario_ids::GUIDED_OPENING)
            .expect("guided scenario metadata");
        assert_eq!(guided.label(), "Guided opening");
        let sandbox = registry
            .metadata(scenario_ids::SANDBOX)
            .expect("sandbox scenario metadata");
        assert_eq!(sandbox.label(), "Sandbox");
    }

    #[test]
    fn start_variant_parser_rejects_unknown_values() {
        assert!(matches!(
            parse_start_variant(Some("opening"), None, None),
            Err(AppStartupConfigError::UnknownStartVariantId { requested, .. }) if requested == "opening"
        ));
        assert!(matches!(
            parse_start_variant(Some("guided-opening"), None, None),
            Err(AppStartupConfigError::UnknownStartVariantId { requested, .. }) if requested == "guided-opening"
        ));
    }

    #[test]
    fn startup_config_ignores_blank_start_variant_values() {
        let config = AppStartupConfig::from_env_lookup(|key| match key {
            START_VARIANT_ENV => Some(String::from("   ")),
            _ => None,
        })
        .expect("blank start-variant env should be ignored");

        assert_eq!(config.start_variant, None);
    }

    #[test]
    fn startup_app_builder_rejects_unknown_selected_start_variants_before_bootstrap() {
        let error = new_app_with_startup_config_and_winit_mode(
            AppStartupConfig {
                start_variant: Some(SelectedStartVariant::authored_scenario("missing_scenario")),
                startup_screenshot: None,
                remote_enabled: false,
            },
            true,
        )
        .expect_err("unknown scenario ids should fail before gameplay bootstrap");

        assert_eq!(
            error,
            AppStartupConfigError::UnknownStartVariantId {
                requested: String::from("missing_scenario"),
                source_env: START_VARIANT_ENV,
                available_variant_ids: expected_available_start_variant_ids(),
            }
        );
    }

    #[test]
    fn bootstrap_resource_resolution_keeps_non_authored_variants_available() {
        let (scenario_registry, start_variant_registry, selected_variant) =
            resolve_bootstrap_start_variant_resources(&AppStartupConfig {
                start_variant: Some(SelectedStartVariant::procedural_preset(
                    preset_ids::BOUNDED_V1,
                    42,
                )),
                startup_screenshot: None,
                remote_enabled: false,
            })
            .expect("procedural placeholders should stay selectable at the app seam");

        assert!(scenario_registry.contains(scenario_ids::GUIDED_OPENING));
        assert!(start_variant_registry.contains(preset_ids::BOUNDED_V1));
        assert!(start_variant_registry.contains(preset_ids::FORAGER_SHORE_V1));
        assert!(start_variant_registry.contains(preset_ids::RIDGE_PUSH_V1));
        assert_eq!(
            selected_variant,
            SelectedStartVariant::procedural_preset(preset_ids::BOUNDED_V1, 42)
        );
    }
}
