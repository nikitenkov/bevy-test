use std::time::Duration;

use crate::gameplay::ai::AiReservationRuntimePlugin;
use crate::gameplay::testing::harness::{GameplayScheduleHarness, ScheduledAppBuilder};
use crate::gameplay::testing::runtime::RuntimeInvariantPolicy;
use crate::gameplay::{economy::EconomyPlugin, settlement::SettlementPlugin};
use crate::prelude::*;

pub struct EconomyRuntimeHarnessBuilder {
    builder: ScheduledAppBuilder,
}

impl EconomyRuntimeHarnessBuilder {
    pub fn new() -> Self {
        Self {
            builder: ScheduledAppBuilder::new().with_plugins((
                EconomyPlugin,
                SettlementPlugin,
                AiReservationRuntimePlugin,
            )),
        }
    }

    pub fn configure_app(mut self, configure: impl FnOnce(&mut App)) -> Self {
        self.builder = self.builder.configure_app(configure);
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

    pub fn build_harness(self) -> EconomyRuntimeHarness {
        EconomyRuntimeHarness {
            inner: self.builder.build_harness(),
        }
    }
}

impl Default for EconomyRuntimeHarnessBuilder {
    fn default() -> Self {
        Self::new()
    }
}

pub struct EconomyRuntimeHarness {
    inner: GameplayScheduleHarness,
}

impl EconomyRuntimeHarness {
    pub fn app_mut(&mut self) -> &mut App {
        self.inner.app_mut()
    }

    pub fn world(&self) -> &World {
        self.inner.world()
    }

    pub fn world_mut(&mut self) -> &mut World {
        self.inner.world_mut()
    }

    pub fn submit_request<Request: Message>(&mut self, request: Request) {
        self.world_mut().write_message(request);
    }

    pub fn run_update(&mut self) {
        self.inner.run_update();
    }

    pub fn run_updates(&mut self, steps: usize) {
        self.inner.run_updates(steps);
    }

    pub fn run_fixed_step(&mut self, delta: Duration) {
        self.inner.run_fixed_step(delta);
    }

    pub fn run_fixed_steps(&mut self, steps: usize, delta: Duration) {
        self.inner.run_fixed_steps(steps, delta);
    }

    pub fn run_gameplay_step(&mut self, delta: Duration) {
        self.inner.run_gameplay_step(delta);
    }

    pub fn run_gameplay_steps(&mut self, steps: usize, delta: Duration) {
        self.inner.run_gameplay_steps(steps, delta);
    }
}
