use std::time::Duration;

use bevy::app::{MainScheduleOrder, RunFixedMainLoop};
use bevy::ecs::schedule::ScheduleLabel;

use bevy::time::Fixed;

use super::app_builder::RuntimeInvariantPolicy;
use crate::gameplay::testing::invariants::assert_runtime_step_invariants_with_context;
use crate::gameplay::testing::performance::profiling_trace_features_enabled;
use crate::prelude::*;

pub fn fixed_time_world() -> World {
    let mut world = World::new();
    world.init_resource::<Time<Fixed>>();
    world
}

pub fn advance_fixed_time(world: &mut World, delta: Duration) {
    world.resource_mut::<Time<Fixed>>().advance_by(delta);
}

pub struct GameplayStepDriver<'a> {
    app: &'a mut App,
    runtime_invariant_policy: RuntimeInvariantPolicy,
}

impl<'a> GameplayStepDriver<'a> {
    pub fn new(app: &'a mut App) -> Self {
        Self {
            app,
            runtime_invariant_policy: RuntimeInvariantPolicy::Strict,
        }
    }

    pub const fn with_runtime_invariant_policy(mut self, policy: RuntimeInvariantPolicy) -> Self {
        self.runtime_invariant_policy = policy;
        self
    }

    pub const fn without_runtime_invariants(mut self) -> Self {
        self.runtime_invariant_policy = RuntimeInvariantPolicy::Ignore;
        self
    }

    pub fn run_isolated_update_step(&mut self) {
        self.run_isolated_update_steps(1);
    }

    pub fn run_isolated_update_steps(&mut self, steps: usize) {
        let _trace_span = profiling_trace_features_enabled()
            .then(|| tracing::info_span!("runtime.step_driver.isolated_update_steps").entered());
        for step in 1..=steps {
            run_main_update_without_fixed_loop(self.app);
            self.assert_runtime_invariants(&format!("isolated update step {step}"));
        }
    }

    pub fn run_authoritative_fixed_step(&mut self, delta: Duration) {
        self.run_authoritative_fixed_steps(1, delta);
    }

    pub fn run_authoritative_fixed_steps(&mut self, steps: usize, delta: Duration) {
        let _trace_span = profiling_trace_features_enabled().then(|| {
            tracing::info_span!("runtime.step_driver.authoritative_fixed_steps").entered()
        });
        for step in 1..=steps {
            advance_fixed_time(self.app.world_mut(), delta);
            self.app.world_mut().run_schedule(RunFixedMainLoop);
            self.app.world_mut().run_schedule(FixedUpdate);
            self.assert_runtime_invariants(&format!("authoritative fixed step {step}"));
        }
    }

    pub fn run_gameplay_loop_step(&mut self, delta: Duration) {
        self.run_gameplay_loop_steps(1, delta);
    }

    pub fn run_gameplay_loop_steps(&mut self, steps: usize, delta: Duration) {
        let _trace_span = profiling_trace_features_enabled()
            .then(|| tracing::info_span!("runtime.step_driver.gameplay_loop_steps").entered());
        for step in 1..=steps {
            run_main_update_without_fixed_loop(self.app);
            self.assert_runtime_invariants(&format!(
                "gameplay-loop update before fixed step {step}"
            ));
            advance_fixed_time(self.app.world_mut(), delta);
            self.app.world_mut().run_schedule(FixedUpdate);
            self.assert_runtime_invariants(&format!("gameplay-loop fixed step {step}"));
            run_main_update_without_fixed_loop(self.app);
            self.assert_runtime_invariants(&format!(
                "gameplay-loop update after fixed step {step}"
            ));
        }
    }

    pub fn run_update(&mut self) {
        self.run_isolated_update_step();
    }

    pub fn run_update_steps(&mut self, steps: usize) {
        self.run_isolated_update_steps(steps);
    }

    pub fn run_fixed_steps(&mut self, steps: usize, delta: Duration) {
        self.run_authoritative_fixed_steps(steps, delta);
    }

    pub fn run_gameplay_steps(&mut self, steps: usize, delta: Duration) {
        self.run_gameplay_loop_steps(steps, delta);
    }

    fn assert_runtime_invariants(&mut self, context: &str) {
        if self.runtime_invariant_policy == RuntimeInvariantPolicy::Strict {
            assert_runtime_step_invariants_with_context(self.app.world_mut(), context);
        }
    }
}

fn run_main_update_without_fixed_loop(app: &mut App) {
    let original_labels = {
        let mut order = app.world_mut().resource_mut::<MainScheduleOrder>();
        let original_labels = order.labels.clone();

        // Isolated update steps intentionally preserve Bevy's normal frame flow
        // while preventing fixed-timestep debt from executing mid-test.
        order
            .labels
            .retain(|label| *label != RunFixedMainLoop.intern());

        original_labels
    };

    app.update();
    app.world_mut().resource_mut::<MainScheduleOrder>().labels = original_labels;
}

pub fn step_driver_with_policy<'a>(
    app: &'a mut App,
    policy: RuntimeInvariantPolicy,
) -> GameplayStepDriver<'a> {
    GameplayStepDriver::new(app).with_runtime_invariant_policy(policy)
}

pub fn run_update_step(app: &mut App) {
    run_isolated_update_step(app);
}

pub fn run_isolated_update_step(app: &mut App) {
    step_driver_with_policy(app, RuntimeInvariantPolicy::Strict).run_isolated_update_step();
}

pub fn run_update_steps(app: &mut App, steps: usize) {
    run_isolated_update_steps(app, steps);
}

pub fn run_isolated_update_steps(app: &mut App, steps: usize) {
    step_driver_with_policy(app, RuntimeInvariantPolicy::Strict).run_isolated_update_steps(steps);
}

pub fn run_authoritative_fixed_step(app: &mut App, delta: Duration) {
    step_driver_with_policy(app, RuntimeInvariantPolicy::Strict)
        .run_authoritative_fixed_step(delta);
}

pub fn run_fixed_steps(app: &mut App, steps: usize, delta: Duration) {
    run_authoritative_fixed_steps(app, steps, delta);
}

pub fn run_authoritative_fixed_steps(app: &mut App, steps: usize, delta: Duration) {
    step_driver_with_policy(app, RuntimeInvariantPolicy::Strict)
        .run_authoritative_fixed_steps(steps, delta);
}

pub fn run_gameplay_loop_step(app: &mut App, delta: Duration) {
    step_driver_with_policy(app, RuntimeInvariantPolicy::Strict).run_gameplay_loop_step(delta);
}

pub fn run_gameplay_steps(app: &mut App, steps: usize, delta: Duration) {
    run_gameplay_loop_steps(app, steps, delta);
}

pub fn run_gameplay_loop_steps(app: &mut App, steps: usize, delta: Duration) {
    step_driver_with_policy(app, RuntimeInvariantPolicy::Strict)
        .run_gameplay_loop_steps(steps, delta);
}

#[inline(never)]
pub fn run_profiled_gameplay_loop_steps(
    app: &mut App,
    policy: RuntimeInvariantPolicy,
    steps: usize,
    delta: Duration,
) {
    step_driver_with_policy(app, policy).run_gameplay_loop_steps(steps, delta);
}

pub fn describe_entity(world: &World, entity: Entity) -> String {
    world.get::<Name>(entity).map_or_else(
        || format!("{entity:?}"),
        |name| format!("{name} ({entity:?})"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{
        GameplayFixedLoopSet, GameplaySimulationSet, configure_gameplay_schedule,
    };

    #[derive(Resource, Default, Debug, PartialEq, Eq)]
    struct ExecutionTrace(Vec<&'static str>);

    fn record_update(mut trace: ResMut<ExecutionTrace>) {
        trace.0.push("update");
    }

    fn record_fixed_loop_ingress(mut trace: ResMut<ExecutionTrace>) {
        trace.0.push("fixed_loop_ingress");
    }

    fn record_fixed_update(mut trace: ResMut<ExecutionTrace>) {
        trace.0.push("fixed_update");
    }

    #[test]
    fn fixed_time_helpers_advance_the_fixed_clock_deterministically() {
        let mut world = fixed_time_world();

        advance_fixed_time(&mut world, Duration::from_millis(250));
        assert!((world.resource::<Time<Fixed>>().delta_secs() - 0.25).abs() < f32::EPSILON);
    }

    #[test]
    fn run_fixed_steps_executes_fixed_loop_ingress_before_fixed_update() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        configure_gameplay_schedule(&mut app);
        app.init_resource::<ExecutionTrace>()
            .add_systems(
                RunFixedMainLoop,
                record_fixed_loop_ingress.in_set(GameplayFixedLoopSet::SimulationIngress),
            )
            .add_systems(
                FixedUpdate,
                record_fixed_update.in_set(GameplaySimulationSet::World),
            );

        run_authoritative_fixed_steps(&mut app, 1, Duration::from_millis(250));

        assert_eq!(
            app.world().resource::<ExecutionTrace>().0,
            vec!["fixed_loop_ingress", "fixed_update"]
        );
    }

    #[test]
    fn gameplay_loop_steps_wrap_fixed_update_with_update_phases() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<ExecutionTrace>()
            .add_systems(Update, record_update)
            .add_systems(FixedUpdate, record_fixed_update);

        run_gameplay_loop_steps(&mut app, 1, Duration::from_millis(250));

        assert_eq!(
            app.world().resource::<ExecutionTrace>().0,
            vec!["update", "fixed_update", "update"]
        );
    }

    #[test]
    fn gameplay_loop_steps_do_not_consume_existing_fixed_overstep_during_update_phases() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<ExecutionTrace>()
            .add_systems(Update, record_update)
            .add_systems(FixedUpdate, record_fixed_update);

        let fixed_timestep = app.world().resource::<Time<Fixed>>().timestep();
        app.world_mut()
            .resource_mut::<Time<Fixed>>()
            .accumulate_overstep(fixed_timestep);

        run_gameplay_loop_step(&mut app, Duration::from_millis(250));

        assert_eq!(
            app.world().resource::<ExecutionTrace>().0,
            vec!["update", "fixed_update", "update"]
        );
        assert_eq!(
            app.world().resource::<Time<Fixed>>().overstep(),
            fixed_timestep
        );
    }

    #[test]
    fn isolated_update_steps_only_drive_update_schedule() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<ExecutionTrace>()
            .add_systems(Update, record_update)
            .add_systems(FixedUpdate, record_fixed_update);

        run_isolated_update_steps(&mut app, 2);

        assert_eq!(
            app.world().resource::<ExecutionTrace>().0,
            vec!["update", "update"]
        );
    }

    #[test]
    fn isolated_update_steps_do_not_consume_existing_fixed_overstep() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<ExecutionTrace>()
            .add_systems(Update, record_update)
            .add_systems(FixedUpdate, record_fixed_update);

        let fixed_timestep = app.world().resource::<Time<Fixed>>().timestep();
        app.world_mut()
            .resource_mut::<Time<Fixed>>()
            .accumulate_overstep(fixed_timestep);

        run_isolated_update_step(&mut app);

        assert_eq!(app.world().resource::<ExecutionTrace>().0, vec!["update"]);
        assert_eq!(
            app.world().resource::<Time<Fixed>>().overstep(),
            fixed_timestep
        );
    }
}
