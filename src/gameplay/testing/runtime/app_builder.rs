use std::time::Duration;

use bevy::app::Plugins;

use bevy::time::{Fixed, TimePlugin};

use super::step_driver::step_driver_with_policy;
#[cfg(test)]
use crate::gameplay::ai;
use crate::gameplay::testing::performance::{PerfTimingScope, install_performance_collection};
use crate::gameplay::world::{GameTime, GameTimeConfig, WorldSeasonState};
use crate::gameplay::{GameplayPlugin, world};
use crate::prelude::*;
use crate::schedule_diagnostics::configure_development_ambiguity_detection;

const MAX_UI_AUTHORED_DATA_BOOTSTRAP_UPDATES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RuntimeInvariantPolicy {
    #[default]
    Strict,
    Ignore,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TestAppRuntimeConfig {
    fixed_timestep: Option<Duration>,
    game_time_config: Option<GameTimeConfig>,
    bootstrap_updates: usize,
    runtime_invariant_policy: RuntimeInvariantPolicy,
}

impl TestAppRuntimeConfig {
    pub const fn new() -> Self {
        Self {
            fixed_timestep: None,
            game_time_config: None,
            bootstrap_updates: 0,
            runtime_invariant_policy: RuntimeInvariantPolicy::Strict,
        }
    }

    pub const fn with_fixed_timestep(mut self, timestep: Duration) -> Self {
        self.fixed_timestep = Some(timestep);
        self
    }

    pub const fn with_default_test_fixed_timestep(self) -> Self {
        self.with_fixed_timestep(TestAppBuilder::TEST_FIXED_TIMESTEP)
    }

    pub const fn with_game_time_config(mut self, config: GameTimeConfig) -> Self {
        self.game_time_config = Some(config);
        self
    }

    pub fn with_default_test_game_time(self) -> Self {
        self.with_game_time_config(TestAppBuilder::default_test_game_time_config())
    }

    pub const fn with_bootstrap_updates(mut self, steps: usize) -> Self {
        self.bootstrap_updates = steps;
        self
    }

    pub const fn bootstrapped(self) -> Self {
        self.with_bootstrap_updates(1)
    }

    pub const fn with_runtime_invariant_policy(mut self, policy: RuntimeInvariantPolicy) -> Self {
        self.runtime_invariant_policy = policy;
        self
    }

    pub const fn without_runtime_invariants(self) -> Self {
        self.with_runtime_invariant_policy(RuntimeInvariantPolicy::Ignore)
    }

    pub const fn runtime_invariant_policy(&self) -> RuntimeInvariantPolicy {
        self.runtime_invariant_policy
    }
}

impl Default for TestAppRuntimeConfig {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TestAppWorldSetup {
    navigation: Option<world::NavigationGrid>,
    start_variant: Option<world::SelectedStartVariant>,
}

impl TestAppWorldSetup {
    pub const fn new() -> Self {
        Self {
            navigation: None,
            start_variant: None,
        }
    }

    pub fn with_navigation(mut self, navigation: world::NavigationGrid) -> Self {
        self.navigation = Some(navigation);
        self
    }

    pub fn with_authored_start<S>(mut self, scenario: S) -> Self
    where
        S: Into<world::SelectedScenarioId>,
    {
        self.start_variant = Some(world::SelectedStartVariant::AuthoredScenario(
            scenario.into(),
        ));
        self
    }

    pub fn with_start_variant(mut self, variant: world::SelectedStartVariant) -> Self {
        self.start_variant = Some(variant);
        self
    }
}

/// Ambiguity-enabled primitive test app builder.
///
/// This builder intentionally does not install gameplay set ordering. Use it for
/// narrow subsystem or unit-style tests, and prefer `ScheduledAppBuilder` when a
/// test composes gameplay plugins that step update or fixed-update loops.
pub struct TestAppBuilder {
    app: App,
    runtime_config: TestAppRuntimeConfig,
    world_setup: TestAppWorldSetup,
}

impl TestAppBuilder {
    pub const TEST_FIXED_TIMESTEP: Duration = Duration::from_secs(3600);
    pub const TEST_SECONDS_PER_GAME_HOUR: f32 = 0.25;

    /// Creates a schedule-less test app with ambiguity detection enabled.
    pub fn new() -> Self {
        let mut app = App::new();
        configure_development_ambiguity_detection(&mut app);

        Self {
            app,
            runtime_config: TestAppRuntimeConfig::new(),
            world_setup: TestAppWorldSetup::new(),
        }
    }

    pub fn with_runtime_config(mut self, config: TestAppRuntimeConfig) -> Self {
        self.runtime_config = config;
        self
    }

    pub fn with_world_setup(mut self, setup: TestAppWorldSetup) -> Self {
        self.world_setup = setup;
        self
    }

    pub fn with_minimal_plugins(mut self) -> Self {
        self.app.add_plugins(MinimalPlugins);
        self
    }

    pub fn with_time_plugin(mut self) -> Self {
        self.app.add_plugins(TimePlugin);
        self
    }

    pub fn with_plugins<M>(mut self, plugins: impl Plugins<M>) -> Self {
        self.app.add_plugins(plugins);
        self
    }

    pub fn configure_app(mut self, configure: impl FnOnce(&mut App)) -> Self {
        configure(&mut self.app);
        self
    }

    pub const fn with_fixed_timestep(mut self, timestep: Duration) -> Self {
        self.runtime_config = self.runtime_config.with_fixed_timestep(timestep);
        self
    }

    pub const fn with_default_test_fixed_timestep(mut self) -> Self {
        self.runtime_config = self.runtime_config.with_default_test_fixed_timestep();
        self
    }

    pub const fn with_game_time_config(mut self, config: GameTimeConfig) -> Self {
        self.runtime_config = self.runtime_config.with_game_time_config(config);
        self
    }

    pub fn with_default_test_game_time(mut self) -> Self {
        self.runtime_config = self.runtime_config.with_default_test_game_time();
        self
    }

    pub fn with_navigation(mut self, navigation: world::NavigationGrid) -> Self {
        self.world_setup = self.world_setup.with_navigation(navigation);
        self
    }

    pub fn with_authored_start<S>(mut self, scenario: S) -> Self
    where
        S: Into<world::SelectedScenarioId>,
    {
        self.world_setup = self.world_setup.with_authored_start(scenario);
        self
    }

    pub fn with_start_variant(mut self, variant: world::SelectedStartVariant) -> Self {
        self.world_setup = self.world_setup.with_start_variant(variant);
        self
    }

    pub const fn with_bootstrap_updates(mut self, steps: usize) -> Self {
        self.runtime_config = self.runtime_config.with_bootstrap_updates(steps);
        self
    }

    pub const fn bootstrapped(mut self) -> Self {
        self.runtime_config = self.runtime_config.bootstrapped();
        self
    }

    pub const fn with_runtime_invariant_policy(mut self, policy: RuntimeInvariantPolicy) -> Self {
        self.runtime_config = self.runtime_config.with_runtime_invariant_policy(policy);
        self
    }

    pub const fn without_runtime_invariants(mut self) -> Self {
        self.runtime_config = self.runtime_config.without_runtime_invariants();
        self
    }

    pub const fn runtime_invariant_policy(&self) -> RuntimeInvariantPolicy {
        self.runtime_config.runtime_invariant_policy()
    }

    pub fn build(self) -> App {
        self.build_with_runtime_invariant_policy().0
    }

    pub fn build_with_runtime_invariant_policy(mut self) -> (App, RuntimeInvariantPolicy) {
        self.app.init_resource::<world::WildlifeSpeciesRegistry>();
        if let Some(timestep) = self.runtime_config.fixed_timestep {
            self.app
                .world_mut()
                .resource_mut::<Time<Fixed>>()
                .set_timestep(timestep);
        }
        if let Some(config) = self.runtime_config.game_time_config {
            self.app.insert_resource(config);
            let bootstrap_seeds_clock = self.world_setup.start_variant.is_some();
            if !bootstrap_seeds_clock && !self.app.world().contains_resource::<GameTime>() {
                self.app.insert_resource(GameTime::default());
            }
            if !bootstrap_seeds_clock && !self.app.world().contains_resource::<WorldSeasonState>() {
                let current_season = self.app.world().resource::<GameTime>().season();
                self.app
                    .insert_resource(WorldSeasonState::new(current_season));
            }
        }
        if let Some(variant) = self.world_setup.start_variant {
            let diagnostics = {
                let _scope =
                    PerfTimingScope::start("StartupBootstrap", "resolve_start_variant_diagnostics");
                variant.diagnostics()
            };
            self.app
                .insert_resource(diagnostics)
                .insert_resource(variant);
        }
        if let Some(navigation) = self.world_setup.navigation {
            self.app.world_mut().spawn((world::WorldMap, navigation));
        }
        if self.runtime_config.bootstrap_updates > 0 {
            {
                let _scope = PerfTimingScope::start("StartupBootstrap", "bootstrap_updates");
                step_driver_with_policy(
                    &mut self.app,
                    self.runtime_config.runtime_invariant_policy,
                )
                .run_isolated_update_steps(self.runtime_config.bootstrap_updates);
            }
            {
                let _scope =
                    PerfTimingScope::start("StartupBootstrap", "ui_authored_data_bootstrap");
                complete_ui_authored_data_bootstrap(
                    &mut self.app,
                    self.runtime_config.runtime_invariant_policy,
                );
            }
        }
        (self.app, self.runtime_config.runtime_invariant_policy)
    }

    pub fn default_test_game_time_config() -> GameTimeConfig {
        GameTimeConfig {
            seconds_per_game_hour: Self::TEST_SECONDS_PER_GAME_HOUR,
        }
    }
}

impl Default for TestAppBuilder {
    fn default() -> Self {
        Self::new()
    }
}

fn complete_ui_authored_data_bootstrap(app: &mut App, policy: RuntimeInvariantPolicy) {
    use crate::gameplay::ui::UiAuthoredDataBootstrapStatus;

    if !matches!(
        app.world().get_resource::<UiAuthoredDataBootstrapStatus>(),
        Some(UiAuthoredDataBootstrapStatus::Loading)
    ) {
        return;
    }

    for _ in 0..MAX_UI_AUTHORED_DATA_BOOTSTRAP_UPDATES {
        step_driver_with_policy(app, policy).run_isolated_update_steps(1);

        match app.world().get_resource::<UiAuthoredDataBootstrapStatus>() {
            Some(UiAuthoredDataBootstrapStatus::Loading) => continue,
            Some(UiAuthoredDataBootstrapStatus::Ready) => {
                step_driver_with_policy(app, policy).run_isolated_update_steps(1);
                return;
            }
            Some(UiAuthoredDataBootstrapStatus::Failed(_)) | None => return,
        }
    }

    panic!("UI authored data bootstrap did not leave the loading state");
}

pub fn enable_strict_ecs_error_handler(app: &mut App) {
    app.set_error_handler(bevy::ecs::error::panic);
}

pub fn gameplay_test_app() -> App {
    TestAppBuilder::new()
        .with_minimal_plugins()
        .with_plugins(GameplayPlugin)
        .with_default_test_fixed_timestep()
        .build()
}

pub fn bootstrapped_gameplay_app() -> App {
    let mut app = TestAppBuilder::new()
        .with_minimal_plugins()
        .with_plugins(GameplayPlugin)
        .with_default_test_fixed_timestep()
        .bootstrapped()
        .build();
    seed_bootstrapped_ui_frame_read_model(&mut app);
    app
}

pub fn procedural_test_start_variant(
    preset_id: impl Into<Box<str>>,
    seed: Option<u64>,
) -> world::SelectedStartVariant {
    procedural_test_start_variant_with_start_policy(preset_id, seed, None)
}

pub fn procedural_test_start_variant_with_start_policy(
    preset_id: impl Into<Box<str>>,
    seed: Option<u64>,
    start_policy_id: Option<&str>,
) -> world::SelectedStartVariant {
    let preset_id = preset_id.into();
    let seed = seed.unwrap_or_else(|| {
        let preset_registry = world::bootstrap::presets::ProceduralStartPresetRegistry::shared();
        let preset = preset_registry
            .preset(preset_id.as_ref())
            .unwrap_or_else(|| panic!("unknown procedural preset id `{}`", preset_id.as_ref()));
        preset.default_seed()
    });

    match start_policy_id {
        Some(start_policy_id) => world::SelectedStartVariant::procedural_preset_with_start_policy(
            preset_id,
            seed,
            start_policy_id,
        ),
        None => world::SelectedStartVariant::procedural_preset(preset_id, seed),
    }
}

pub fn bootstrapped_gameplay_app_with_start_variant<V>(start_variant: V) -> App
where
    V: Into<world::SelectedStartVariant>,
{
    let mut app = TestAppBuilder::new()
        .with_minimal_plugins()
        .with_plugins(GameplayPlugin)
        .with_default_test_fixed_timestep()
        .with_start_variant(start_variant.into())
        .bootstrapped()
        .build();
    seed_bootstrapped_ui_frame_read_model(&mut app);
    app
}

pub fn performance_bootstrapped_gameplay_app_with_start_variant<V>(start_variant: V) -> App
where
    V: Into<world::SelectedStartVariant>,
{
    let mut app = TestAppBuilder::new()
        .with_minimal_plugins()
        .with_plugins(GameplayPlugin)
        .configure_app(install_performance_collection)
        .with_default_test_fixed_timestep()
        .with_start_variant(start_variant.into())
        .bootstrapped()
        .build();
    seed_bootstrapped_ui_frame_read_model(&mut app);
    app
}

pub fn performance_bootstrapped_gameplay_app_with_procedural_preset(
    preset_id: impl Into<Box<str>>,
    seed: Option<u64>,
) -> App {
    performance_bootstrapped_gameplay_app_with_start_variant(procedural_test_start_variant(
        preset_id, seed,
    ))
}

pub fn performance_bootstrapped_gameplay_app_with_procedural_start_policy(
    preset_id: impl Into<Box<str>>,
    seed: Option<u64>,
    start_policy_id: &str,
) -> App {
    performance_bootstrapped_gameplay_app_with_start_variant(
        procedural_test_start_variant_with_start_policy(preset_id, seed, Some(start_policy_id)),
    )
}

pub fn bootstrapped_gameplay_app_with_procedural_preset(
    preset_id: impl Into<Box<str>>,
    seed: Option<u64>,
) -> App {
    bootstrapped_gameplay_app_with_start_variant(procedural_test_start_variant(preset_id, seed))
}

pub fn bootstrapped_gameplay_app_with_procedural_start_policy(
    preset_id: impl Into<Box<str>>,
    seed: Option<u64>,
    start_policy_id: &str,
) -> App {
    bootstrapped_gameplay_app_with_start_variant(procedural_test_start_variant_with_start_policy(
        preset_id,
        seed,
        Some(start_policy_id),
    ))
}

pub fn bootstrapped_gameplay_app_with_authored_start<S>(scenario: S) -> App
where
    S: Into<world::SelectedScenarioId>,
{
    let scenario = scenario.into();
    bootstrapped_gameplay_app_with_start_variant(world::SelectedStartVariant::from(scenario))
}

pub fn run_starting_world_exploration_refresh(app: &mut App) {
    let world = app.world_mut();
    let mut system_state = SystemState::<(
        Query<&world::NavigationGrid, With<world::WorldMap>>,
        Res<world::WorldExplorationPolicy>,
        ResMut<world::WorldExplorationState>,
        Query<
            (
                &crate::gameplay::ai::LifeState,
                Option<&crate::gameplay::ai::PhysicalPosition>,
                Option<&world::GridPosition>,
            ),
            With<crate::gameplay::settlement::Citizen>,
        >,
    )>::new(world);
    let (navigation, policy, mut exploration, citizens) = system_state.get_mut(world);
    let Ok(navigation) = navigation.single() else {
        return;
    };

    exploration.initialize_map(navigation.dimensions());
    exploration.rebuild_visible_from_reveals(world::runtime::living_citizen_reveal_sources(
        navigation,
        &policy,
        citizens.iter(),
    ));
}

fn seed_bootstrapped_ui_frame_read_model(app: &mut App) {
    let _scope = PerfTimingScope::start("StartupBootstrap", "seed_ui_frame_read_model");
    if !app
        .world()
        .contains_resource::<crate::gameplay::read_model::UiFrameReadModel>()
        || !app
            .world()
            .contains_resource::<crate::gameplay::construction::prelude::ConstructionCatalog>()
        || !app
            .world()
            .contains_resource::<crate::gameplay::crafting::RecipeCatalog>()
        || !app
            .world()
            .contains_resource::<crate::gameplay::economy::ResourceCatalog>()
    {
        return;
    }

    let frame = {
        let world = app.world_mut();
        let mut system_state =
            SystemState::<crate::gameplay::read_model::UiFrameReadModelQueries>::new(world);
        let queries = system_state.get(world);
        crate::gameplay::read_model::collect_ui_frame_read_model(&queries)
    };
    app.world_mut().insert_resource(frame);
}

#[cfg(test)]
pub fn install_spatial_index_test_runtime(app: &mut App) {
    app.init_resource::<world::SpatialIndex>().add_systems(
        FixedUpdate,
        world::spatial::update_spatial_index.in_set(crate::gameplay::GameplaySimulationSet::World),
    );
}

#[cfg(test)]
/// Builds a scheduled AI-plus-economy runtime test app with seeded navigation.
pub fn ai_test_app_with_navigation(navigation: world::NavigationGrid) -> App {
    crate::gameplay::testing::harness::ScheduledAppBuilder::new()
        .configure_app(|app| {
            install_spatial_index_test_runtime(app);
        })
        .with_plugins((crate::gameplay::economy::EconomyPlugin, ai::AiPlugin))
        .with_navigation(navigation)
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::schedule::{LogLevel, ScheduleLabel};

    #[derive(Resource, Default)]
    struct BootstrapRuns(u8);

    fn record_bootstrap_run(mut runs: ResMut<BootstrapRuns>) {
        runs.0 += 1;
    }

    fn require_unambiguous_schedule(app: &mut App, label: impl ScheduleLabel) {
        app.edit_schedule(label, |schedule| {
            let mut settings = schedule.get_build_settings();
            settings.ambiguity_detection = LogLevel::Error;
            schedule.set_build_settings(settings);
        });
    }

    #[test]
    fn bootstrapped_helpers_can_select_a_non_default_authored_start() {
        let app =
            bootstrapped_gameplay_app_with_authored_start(world::bootstrap::scenario_ids::SANDBOX);

        assert_eq!(
            app.world().resource::<world::SelectedStartVariant>(),
            &world::SelectedStartVariant::from(world::bootstrap::scenario_ids::SANDBOX)
        );
        assert!(
            !app.world().contains_resource::<world::SelectedScenarioId>(),
            "authored test starts should flow through SelectedStartVariant without a duplicate scenario resource"
        );
    }

    #[test]
    fn bootstrapped_helpers_can_select_procedural_presets_with_default_seeds() {
        let app =
            bootstrapped_gameplay_app_with_procedural_preset(world::preset_ids::BOUNDED_V1, None);
        let default_seed = world::bootstrap::presets::ProceduralStartPresetRegistry::shared()
            .preset(world::preset_ids::BOUNDED_V1)
            .expect("bounded_v1 preset should exist")
            .default_seed();

        assert_eq!(
            app.world().resource::<world::SelectedStartVariant>(),
            &world::SelectedStartVariant::procedural_preset(
                world::preset_ids::BOUNDED_V1,
                default_seed
            )
        );
        assert!(
            !app.world().contains_resource::<world::SelectedScenarioId>(),
            "procedural test starts should not materialize a legacy authored-scenario resource"
        );
    }

    #[test]
    fn bootstrapped_helpers_can_select_procedural_start_policies_explicitly() {
        let app = bootstrapped_gameplay_app_with_procedural_start_policy(
            world::preset_ids::BOUNDED_V1,
            Some(42),
            "blank_start_v1",
        );

        assert_eq!(
            app.world().resource::<world::SelectedStartVariant>(),
            &world::SelectedStartVariant::procedural_preset_with_start_policy(
                world::preset_ids::BOUNDED_V1,
                42,
                "blank_start_v1",
            )
        );
    }

    #[test]
    fn explicit_starting_discovery_refresh_helper_reveals_living_citizens() {
        let mut app = TestAppBuilder::new()
            .with_minimal_plugins()
            .with_plugins(GameplayPlugin)
            .with_default_test_fixed_timestep()
            .with_default_test_game_time()
            .with_navigation(world::NavigationGrid::new(UVec2::new(12, 12), 1))
            .build();
        let settlement = app
            .world_mut()
            .spawn(crate::gameplay::settlement::SettlementBundle::new(
                crate::gameplay::settlement::SettlementId::new(1),
                "Exploration Test",
            ))
            .id();
        app.world_mut()
            .spawn(crate::gameplay::settlement::CitizenBundle::new(
                "Explorer", settlement,
            ))
            .insert(crate::gameplay::ai::PhysicalPosition(Vec2::new(3.5, 3.5)));
        run_starting_world_exploration_refresh(&mut app);
        let exploration = app.world().resource::<world::WorldExplorationState>();

        assert!(exploration.is_cell_discovered(world::GridPosition::new(3, 3)));
        assert!(exploration.is_cell_visible(world::GridPosition::new(3, 3)));
    }

    #[test]
    fn ai_navigation_test_app_has_no_unresolved_schedule_ambiguities() {
        let mut app = ai_test_app_with_navigation(world::NavigationGrid::new(UVec2::new(4, 4), 1));

        require_unambiguous_schedule(&mut app, Update);
        require_unambiguous_schedule(&mut app, FixedUpdate);

        crate::gameplay::testing::runtime::run_update_step(&mut app);
        crate::gameplay::testing::runtime::run_fixed_steps(
            &mut app,
            1,
            TestAppBuilder::TEST_FIXED_TIMESTEP,
        );
    }

    #[test]
    fn shared_test_app_builder_applies_test_time_navigation_authored_start_and_bootstrap() {
        let navigation = world::NavigationGrid::new(UVec2::new(5, 4), 2);
        let mut app = TestAppBuilder::new()
            .with_minimal_plugins()
            .configure_app(|app| {
                app.init_resource::<BootstrapRuns>()
                    .add_systems(Update, record_bootstrap_run);
            })
            .with_default_test_fixed_timestep()
            .with_default_test_game_time()
            .with_navigation(navigation)
            .with_authored_start(world::bootstrap::scenario_ids::SANDBOX)
            .bootstrapped()
            .build();

        assert_eq!(
            app.world().resource::<Time<Fixed>>().timestep(),
            TestAppBuilder::TEST_FIXED_TIMESTEP
        );
        assert_eq!(
            app.world()
                .resource::<GameTimeConfig>()
                .seconds_per_game_hour,
            TestAppBuilder::TEST_SECONDS_PER_GAME_HOUR
        );
        assert_eq!(
            app.world().resource::<world::SelectedStartVariant>(),
            &world::SelectedStartVariant::from(world::bootstrap::scenario_ids::SANDBOX)
        );
        assert!(
            !app.world().contains_resource::<world::SelectedScenarioId>(),
            "shared builder bootstrap should not keep a duplicate selected-scenario resource"
        );
        let stored_dimensions = {
            let world = app.world_mut();
            let mut query = world.query_filtered::<&world::NavigationGrid, With<world::WorldMap>>();
            query
                .single(world)
                .expect("world navigation grid")
                .dimensions()
        };
        assert_eq!(stored_dimensions, UVec2::new(5, 4));
        assert_eq!(app.world().resource::<BootstrapRuns>().0, 1);
    }

    #[test]
    fn runtime_config_centralizes_test_defaults_and_invariant_policy() {
        let config = TestAppRuntimeConfig::new()
            .with_default_test_fixed_timestep()
            .with_default_test_game_time()
            .bootstrapped()
            .without_runtime_invariants();

        assert_eq!(
            config.fixed_timestep,
            Some(TestAppBuilder::TEST_FIXED_TIMESTEP)
        );
        assert_eq!(
            config
                .game_time_config
                .expect("game time config")
                .seconds_per_game_hour,
            TestAppBuilder::TEST_SECONDS_PER_GAME_HOUR
        );
        assert_eq!(config.bootstrap_updates, 1);
        assert_eq!(
            config.runtime_invariant_policy(),
            RuntimeInvariantPolicy::Ignore
        );
    }

    #[test]
    fn test_app_builder_enables_dev_ambiguity_detection() {
        let app = TestAppBuilder::new().build();

        let update_settings = app.get_schedule(Update).unwrap().get_build_settings();
        assert_eq!(update_settings.ambiguity_detection, LogLevel::Warn);
        assert!(!update_settings.use_shortnames);

        let fixed_update_settings = app.get_schedule(FixedUpdate).unwrap().get_build_settings();
        assert_eq!(fixed_update_settings.ambiguity_detection, LogLevel::Warn);
        assert!(!fixed_update_settings.use_shortnames);
    }

    #[test]
    fn test_app_builder_accepts_shared_runtime_config_and_world_setup() {
        let mut app = TestAppBuilder::new()
            .with_minimal_plugins()
            .with_runtime_config(
                TestAppRuntimeConfig::new()
                    .with_default_test_fixed_timestep()
                    .with_default_test_game_time()
                    .bootstrapped(),
            )
            .with_world_setup(
                TestAppWorldSetup::new()
                    .with_navigation(world::NavigationGrid::new(UVec2::new(3, 2), 1))
                    .with_authored_start(world::bootstrap::scenario_ids::SANDBOX),
            )
            .configure_app(|app| {
                app.init_resource::<BootstrapRuns>()
                    .add_systems(Update, record_bootstrap_run);
            })
            .build();

        assert_eq!(
            app.world().resource::<Time<Fixed>>().timestep(),
            TestAppBuilder::TEST_FIXED_TIMESTEP
        );
        assert_eq!(
            app.world()
                .resource::<GameTimeConfig>()
                .seconds_per_game_hour,
            TestAppBuilder::TEST_SECONDS_PER_GAME_HOUR
        );
        assert_eq!(
            app.world().resource::<world::SelectedStartVariant>(),
            &world::SelectedStartVariant::from(world::bootstrap::scenario_ids::SANDBOX)
        );
        assert!(
            !app.world().contains_resource::<world::SelectedScenarioId>(),
            "world setup should not install a duplicate selected-scenario resource"
        );
        let stored_dimensions = {
            let world = app.world_mut();
            let mut query = world.query_filtered::<&world::NavigationGrid, With<world::WorldMap>>();
            query
                .single(world)
                .expect("world navigation grid")
                .dimensions()
        };
        assert_eq!(stored_dimensions, UVec2::new(3, 2));
        assert_eq!(app.world().resource::<BootstrapRuns>().0, 1);
    }

    #[test]
    fn bootstrapped_scenario_helpers_preserve_preconfigured_clock_resources() {
        let custom_config = GameTimeConfig {
            seconds_per_game_hour: 1.5,
        };
        let custom_time = GameTime::new(3, world::Season::Winter, 7, 5);
        let app = TestAppBuilder::new()
            .with_minimal_plugins()
            .with_plugins(GameplayPlugin)
            .with_default_test_fixed_timestep()
            .with_authored_start(world::bootstrap::scenario_ids::GUIDED_OPENING)
            .configure_app(|app| {
                app.insert_resource(custom_config);
                app.insert_resource(custom_time);
                app.insert_resource(WorldSeasonState::new(world::Season::Summer));
            })
            .bootstrapped()
            .build();

        assert_eq!(app.world().resource::<GameTimeConfig>(), &custom_config);
        assert_eq!(app.world().resource::<GameTime>(), &custom_time);
        assert_eq!(
            app.world().resource::<WorldSeasonState>().current(),
            custom_time.season()
        );
    }

    #[test]
    fn gameplay_test_builder_can_override_runtime_fixed_timestep_after_policy_install() {
        let custom_timestep = Duration::from_secs(7);
        let app = TestAppBuilder::new()
            .with_minimal_plugins()
            .with_plugins(GameplayPlugin)
            .with_fixed_timestep(custom_timestep)
            .build();

        assert_eq!(
            app.world().resource::<Time<Fixed>>().timestep(),
            custom_timestep
        );
        assert_eq!(
            app.world().resource::<Time<Virtual>>().max_delta(),
            world::GameplayClockPolicy::VIRTUAL_MAX_DELTA
        );
    }

    #[test]
    fn bootstrapped_test_apps_do_not_keep_selected_scenario_resource_for_procedural_variants() {
        let app = TestAppBuilder::new()
            .with_minimal_plugins()
            .with_plugins(GameplayPlugin)
            .with_default_test_fixed_timestep()
            .with_start_variant(world::SelectedStartVariant::procedural_preset(
                world::preset_ids::BOUNDED_V1,
                42,
            ))
            .bootstrapped()
            .build();

        assert_eq!(
            app.world().resource::<world::SelectedStartVariant>(),
            &world::SelectedStartVariant::procedural_preset(world::preset_ids::BOUNDED_V1, 42)
        );
        assert!(
            !app.world().contains_resource::<world::SelectedScenarioId>(),
            "procedural variants should no longer keep a parallel selected-scenario resource"
        );
    }
}
