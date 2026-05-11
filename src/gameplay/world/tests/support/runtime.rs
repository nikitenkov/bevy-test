use crate::gameplay::testing::runtime::TestAppBuilder;
pub use crate::gameplay::testing::runtime::{
    GameplayStepDriver, run_gameplay_loop_steps, run_update_step,
};
use crate::prelude::*;

pub fn run_fixed_step_with_runtime_invariants(app: &mut App) {
    GameplayStepDriver::new(app)
        .run_authoritative_fixed_steps(1, TestAppBuilder::TEST_FIXED_TIMESTEP);
}
