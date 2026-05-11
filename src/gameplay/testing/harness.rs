use std::time::Duration;

use crate::gameplay::configure_gameplay_schedule;
use crate::gameplay::testing::runtime::{
    RuntimeInvariantPolicy, TestAppBuilder, TestAppRuntimeConfig, step_driver_with_policy,
};
use crate::gameplay::world::NavigationGrid;
use crate::prelude::*;

/// Runtime-style gameplay test builder.
///
/// `ScheduledAppBuilder` always installs the shared gameplay update and
/// fixed-update ordering on top of the common test runtime defaults. Use
/// `TestAppBuilder` directly when a test is intentionally schedule-less.
pub struct ScheduledAppBuilder {
    builder: TestAppBuilder,
}

pub struct GameplayScheduleHarness {
    app: App,
    invariant_policy: RuntimeInvariantPolicy,
}

impl ScheduledAppBuilder {
    pub fn new() -> Self {
        Self {
            builder: TestAppBuilder::new()
                .with_minimal_plugins()
                .configure_app(configure_gameplay_schedule)
                .with_runtime_config(Self::default_runtime_config()),
        }
    }

    pub fn default_runtime_config() -> TestAppRuntimeConfig {
        TestAppRuntimeConfig::new()
            .with_default_test_fixed_timestep()
            .with_default_test_game_time()
    }

    pub fn configure_app(mut self, configure: impl FnOnce(&mut App)) -> Self {
        self.builder = self.builder.configure_app(configure);
        self
    }

    pub fn with_navigation(mut self, navigation: NavigationGrid) -> Self {
        self.builder = self.builder.with_navigation(navigation);
        self
    }

    pub fn with_plugins<M>(mut self, plugins: impl bevy::app::Plugins<M>) -> Self {
        self.builder = self.builder.with_plugins(plugins);
        self
    }

    pub fn without_runtime_invariants(mut self) -> Self {
        self.builder = self.builder.without_runtime_invariants();
        self
    }

    pub fn with_runtime_invariant_policy(mut self, policy: RuntimeInvariantPolicy) -> Self {
        self.builder = self.builder.with_runtime_invariant_policy(policy);
        self
    }

    pub fn build_gameplay_loop_harness(self) -> GameplayScheduleHarness {
        let (app, runtime_invariant_policy) = self.builder.build_with_runtime_invariant_policy();
        GameplayScheduleHarness {
            app,
            invariant_policy: runtime_invariant_policy,
        }
    }

    /// Alias for `build_gameplay_loop_harness` kept for narrow compatibility during migration.
    pub fn build_harness(self) -> GameplayScheduleHarness {
        self.build_gameplay_loop_harness()
    }

    pub fn build(self) -> App {
        self.builder.build()
    }
}

impl Default for ScheduledAppBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl GameplayScheduleHarness {
    pub fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }

    pub fn world(&self) -> &World {
        self.app.world()
    }

    pub fn world_mut(&mut self) -> &mut World {
        self.app.world_mut()
    }

    pub fn run_isolated_update_step(&mut self) {
        self.run_isolated_update_steps(1);
    }

    pub fn run_isolated_update_steps(&mut self, steps: usize) {
        step_driver_with_policy(&mut self.app, self.invariant_policy)
            .run_isolated_update_steps(steps);
    }

    pub fn run_authoritative_fixed_step(&mut self, delta: Duration) {
        self.run_authoritative_fixed_steps(1, delta);
    }

    pub fn run_authoritative_fixed_steps(&mut self, steps: usize, delta: Duration) {
        step_driver_with_policy(&mut self.app, self.invariant_policy)
            .run_authoritative_fixed_steps(steps, delta);
    }

    pub fn run_gameplay_loop_step(&mut self, delta: Duration) {
        self.run_gameplay_loop_steps(1, delta);
    }

    pub fn run_gameplay_loop_steps(&mut self, steps: usize, delta: Duration) {
        step_driver_with_policy(&mut self.app, self.invariant_policy)
            .run_gameplay_loop_steps(steps, delta);
    }

    pub fn run_update(&mut self) {
        self.run_isolated_update_step();
    }

    pub fn run_updates(&mut self, steps: usize) {
        self.run_isolated_update_steps(steps);
    }

    pub fn run_fixed_step(&mut self, delta: Duration) {
        self.run_authoritative_fixed_step(delta);
    }

    pub fn run_fixed_steps(&mut self, steps: usize, delta: Duration) {
        self.run_authoritative_fixed_steps(steps, delta);
    }

    pub fn run_gameplay_step(&mut self, delta: Duration) {
        self.run_gameplay_loop_step(delta);
    }

    pub fn run_gameplay_steps(&mut self, steps: usize, delta: Duration) {
        self.run_gameplay_loop_steps(steps, delta);
    }

    pub fn into_app(self) -> App {
        self.app
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{GameplayFrameSet, GameplaySimulationSet};

    #[derive(Resource, Debug, Default, PartialEq, Eq)]
    struct ScheduleHarnessTrace {
        update_runs: u8,
        fixed_runs: u8,
    }

    fn record_update(mut trace: ResMut<ScheduleHarnessTrace>) {
        trace.update_runs += 1;
    }

    fn record_fixed(mut trace: ResMut<ScheduleHarnessTrace>) {
        trace.fixed_runs += 1;
    }

    #[derive(Resource, Debug, Default, PartialEq, Eq)]
    struct ScheduledOrderTrace(Vec<&'static str>);

    fn record_scheduled_input(mut trace: ResMut<ScheduledOrderTrace>) {
        trace.0.push("input");
    }

    fn record_scheduled_presentation(mut trace: ResMut<ScheduledOrderTrace>) {
        trace.0.push("presentation");
    }

    fn record_scheduled_ingress(mut trace: ResMut<ScheduledOrderTrace>) {
        trace.0.push("ingress");
    }

    fn record_scheduled_world(mut trace: ResMut<ScheduledOrderTrace>) {
        trace.0.push("world");
    }

    fn record_scheduled_fixed_ai(mut trace: ResMut<ScheduledOrderTrace>) {
        trace.0.push("fixed_ai");
    }

    #[test]
    fn scheduled_app_builder_installs_shared_gameplay_schedule_by_default() {
        let mut harness = ScheduledAppBuilder::new().build_gameplay_loop_harness();
        harness
            .app_mut()
            .init_resource::<ScheduledOrderTrace>()
            .add_systems(
                Update,
                record_scheduled_presentation.in_set(GameplayFrameSet::Presentation),
            )
            .add_systems(
                Update,
                record_scheduled_input.in_set(GameplayFrameSet::InputCapture),
            )
            .add_systems(
                Update,
                record_scheduled_ingress.in_set(GameplayFrameSet::SimulationIngress),
            )
            .add_systems(
                FixedUpdate,
                record_scheduled_fixed_ai.in_set(GameplaySimulationSet::Ai),
            )
            .add_systems(
                FixedUpdate,
                record_scheduled_world.in_set(GameplaySimulationSet::World),
            );

        harness.run_isolated_update_step();
        harness.run_authoritative_fixed_step(Duration::from_millis(250));

        assert_eq!(
            harness.world().resource::<ScheduledOrderTrace>(),
            &ScheduledOrderTrace(vec![
                "input",
                "presentation",
                "ingress",
                "world",
                "fixed_ai"
            ])
        );
    }

    #[test]
    fn gameplay_schedule_harness_steps_update_and_fixed_phases_separately() {
        let mut harness = ScheduledAppBuilder::new().build_gameplay_loop_harness();
        harness
            .app_mut()
            .init_resource::<ScheduleHarnessTrace>()
            .add_systems(Update, record_update)
            .add_systems(FixedUpdate, record_fixed);

        harness.run_isolated_update_steps(1);
        harness.run_authoritative_fixed_steps(2, Duration::from_millis(250));

        assert_eq!(
            harness.world().resource::<ScheduleHarnessTrace>(),
            &ScheduleHarnessTrace {
                update_runs: 1,
                fixed_runs: 2,
            }
        );
    }

    #[test]
    fn gameplay_schedule_harness_exposes_plural_gameplay_steps() {
        let mut harness = ScheduledAppBuilder::new().build_gameplay_loop_harness();
        harness
            .app_mut()
            .init_resource::<ScheduleHarnessTrace>()
            .add_systems(Update, record_update)
            .add_systems(FixedUpdate, record_fixed);

        harness.run_gameplay_loop_steps(2, Duration::from_millis(250));

        assert_eq!(
            harness.world().resource::<ScheduleHarnessTrace>(),
            &ScheduleHarnessTrace {
                update_runs: 4,
                fixed_runs: 2,
            }
        );
    }

    #[test]
    #[should_panic(expected = "runtime invariant violations")]
    fn gameplay_schedule_harness_panics_on_invariant_violation_by_default() {
        let mut harness = ScheduledAppBuilder::new().build_gameplay_loop_harness();
        harness
            .world_mut()
            .spawn(crate::gameplay::settlement::Citizen);

        harness.run_isolated_update_step();
    }

    #[test]
    fn gameplay_schedule_harness_escape_hatch_skips_runtime_invariants() {
        let mut harness = ScheduledAppBuilder::new()
            .without_runtime_invariants()
            .build_gameplay_loop_harness();
        harness
            .world_mut()
            .spawn(crate::gameplay::settlement::Citizen);

        harness.run_isolated_update_step();
    }

    #[test]
    fn scheduled_app_builder_reuses_shared_runtime_config_defaults() {
        assert_eq!(
            ScheduledAppBuilder::default_runtime_config(),
            TestAppRuntimeConfig::new()
                .with_default_test_fixed_timestep()
                .with_default_test_game_time()
        );
    }
}
