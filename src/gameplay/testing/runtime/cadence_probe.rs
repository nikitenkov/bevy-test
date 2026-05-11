use std::time::Duration;

use bevy::time::{Fixed, TimeUpdateStrategy, Virtual};
use serde::{Deserialize, Serialize};

use crate::gameplay::SimulationCadenceDiagnostics;
use crate::gameplay::testing::performance::{
    callgrind_runtime_collection_active, profiling_trace_features_enabled,
    take_callgrind_live_loop_warmup_frames,
};
use crate::gameplay::world::{GameTime, Season, WorldSeasonState};
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiveLoopCadenceConfig {
    pub speed: f32,
    pub frame_duration: Duration,
    pub fixed_timestep: Duration,
    pub target_virtual_duration: Duration,
    pub max_frames: u32,
}

impl LiveLoopCadenceConfig {}

impl Default for LiveLoopCadenceConfig {
    fn default() -> Self {
        Self {
            speed: 1.0,
            frame_duration: Duration::from_millis(33),
            fixed_timestep: Duration::from_millis(125),
            target_virtual_duration: Duration::from_secs(120),
            max_frames: 20_000,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveLoopCadenceSnapshot {
    pub frames: u32,
    pub fixed_steps: u32,
    pub max_fixed_steps_per_frame: u32,
    pub frames_with_multiple_fixed_steps: u64,
    pub jobs_planning_refresh_runs: u64,
    pub max_jobs_planning_dirty_settlements: u32,
    pub game_time: Option<GameTime>,
    pub season: Option<Season>,
}

#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
struct LiveLoopCadenceCounters {
    fixed_steps: u32,
}

fn record_runtime_fixed(mut counters: ResMut<LiveLoopCadenceCounters>) {
    counters.fixed_steps += 1;
}

pub fn run_live_loop_cadence_probe(
    app: &mut App,
    config: LiveLoopCadenceConfig,
) -> LiveLoopCadenceSnapshot {
    app.init_resource::<LiveLoopCadenceCounters>()
        .add_systems(FixedUpdate, record_runtime_fixed);

    {
        let world = app.world_mut();
        *world.resource_mut::<Time<Virtual>>() = Time::<Virtual>::default();
        world
            .resource_mut::<Time<Virtual>>()
            .set_relative_speed(config.speed);
        *world.resource_mut::<Time<Fixed>>() = Time::<Fixed>::default();
        world
            .resource_mut::<Time<Fixed>>()
            .set_timestep(config.fixed_timestep);
        *world.resource_mut::<Time>() = world.resource::<Time<Virtual>>().as_generic();
        world.insert_resource(TimeUpdateStrategy::ManualDuration(config.frame_duration));
    }

    let mut frames = 0;
    if callgrind_runtime_collection_active() {
        let warmup_frames = take_callgrind_live_loop_warmup_frames(config.max_frames);
        {
            let _warmup_span = (warmup_frames > 0 && profiling_trace_features_enabled())
                .then(|| tracing::info_span!("perf_probe.runtime_warmup").entered());
            run_live_loop_updates(
                app,
                Some(warmup_frames),
                config.target_virtual_duration,
                config.max_frames,
                config.speed,
                &mut frames,
            );
        }
        {
            let _measured_span = profiling_trace_features_enabled()
                .then(|| tracing::info_span!("perf_probe.runtime_measured").entered());
            run_profiled_live_loop_updates_until_target(
                app,
                config.target_virtual_duration,
                config.max_frames,
                config.speed,
                &mut frames,
            );
        }
    } else {
        let _measured_span = profiling_trace_features_enabled()
            .then(|| tracing::info_span!("perf_probe.runtime_measured").entered());
        run_live_loop_updates(
            app,
            None,
            config.target_virtual_duration,
            config.max_frames,
            config.speed,
            &mut frames,
        );
    }

    let world = app.world();
    let counters = *world.resource::<LiveLoopCadenceCounters>();
    snapshot_cadence(world, frames, counters.fixed_steps)
}

fn run_live_loop_updates(
    app: &mut App,
    frame_budget: Option<u32>,
    target_virtual_duration: Duration,
    max_frames: u32,
    speed: f32,
    frames: &mut u32,
) {
    let mut frame_budget = frame_budget.unwrap_or(u32::MAX);
    while frame_budget > 0
        && app.world().resource::<Time<Virtual>>().elapsed() < target_virtual_duration
    {
        app.update();
        *frames += 1;
        frame_budget -= 1;
        assert!(
            *frames < max_frames,
            "runtime cadence probe did not reach {:?} at speed {}",
            target_virtual_duration,
            speed
        );
    }
}

#[inline(never)]
pub fn run_profiled_live_loop_updates_until_target(
    app: &mut App,
    target_virtual_duration: Duration,
    max_frames: u32,
    speed: f32,
    frames: &mut u32,
) {
    run_live_loop_updates(
        app,
        None,
        target_virtual_duration,
        max_frames,
        speed,
        frames,
    );
}

pub fn snapshot_simulation_cadence(world: &World) -> LiveLoopCadenceSnapshot {
    let cadence = world.get_resource::<SimulationCadenceDiagnostics>();
    snapshot_cadence(
        world,
        saturating_u64_to_u32(cadence.map_or(0, |cadence| cadence.update_passes)),
        saturating_u64_to_u32(cadence.map_or(0, |cadence| cadence.total_fixed_steps)),
    )
}

fn snapshot_cadence(world: &World, frames: u32, fixed_steps: u32) -> LiveLoopCadenceSnapshot {
    let cadence = world.get_resource::<SimulationCadenceDiagnostics>();
    LiveLoopCadenceSnapshot {
        frames,
        fixed_steps,
        max_fixed_steps_per_frame: cadence.map_or(0, |cadence| cadence.max_fixed_steps_per_update),
        frames_with_multiple_fixed_steps: cadence
            .map_or(0, |cadence| cadence.update_passes_with_multiple_fixed_steps),
        jobs_planning_refresh_runs: cadence.map_or(0, |cadence| cadence.jobs_planning_refresh_runs),
        max_jobs_planning_dirty_settlements: cadence
            .map_or(0, |cadence| cadence.max_jobs_planning_dirty_settlements),
        game_time: world.get_resource::<GameTime>().copied(),
        season: world
            .get_resource::<WorldSeasonState>()
            .map(|season_state| season_state.current()),
    }
}

fn saturating_u64_to_u32(value: u64) -> u32 {
    value.min(u64::from(u32::MAX)) as u32
}
