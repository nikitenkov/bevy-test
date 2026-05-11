use std::time::Duration;

use super::super::support::bootstrap::bootstrapped_scenario_app;
use super::super::support::bounds::assert_bootstrapped_world_authored_invariants;
use super::super::support::layout::assert_scenario_resource_layout;
use super::super::support::layout_fixtures::sandbox;
use crate::gameplay::economy::StorageAccess;
use crate::gameplay::settlement::{
    BelongsToSettlement, Citizen, CitizenLifeStage, PlayerControlledSettlement,
};
use crate::gameplay::testing::autonomy::player_controlled_settlement;
use crate::gameplay::testing::runtime::{LiveLoopCadenceConfig, run_live_loop_cadence_probe};
use crate::gameplay::world::scenario_ids;
use crate::gameplay::world::{GameTime, Season, WorldSeasonState};
use crate::prelude::*;

pub const SANDBOX_ACCEPTANCE_SECONDS: u32 = 120;
pub const SANDBOX_FIRST_WINTER_SECONDS: u32 = 240;
const RUNTIME_PROBE_FIXED_TIMESTEP: Duration = Duration::from_millis(125);
const RUNTIME_PROBE_FRAME_DURATION: Duration = Duration::from_millis(33);
const RUNTIME_PROBE_TARGET_VIRTUAL_DURATION: Duration = Duration::from_secs(210);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeSpeedSandboxSnapshot {
    pub frames: u32,
    pub fixed_steps: u32,
    pub max_fixed_steps_per_frame: u32,
    pub frames_with_multiple_fixed_steps: u64,
    pub jobs_planning_refresh_runs: u64,
    pub game_time: GameTime,
    pub season: Season,
    pub total_citizens: usize,
    pub alive_citizens: usize,
    pub children: usize,
    pub edible_food_in_public_storage: u32,
    pub death_reasons: Vec<String>,
}

pub fn runtime_speed_sandbox_snapshot(speed: f32) -> RuntimeSpeedSandboxSnapshot {
    let mut app = bootstrapped_scenario_app(scenario_ids::SANDBOX);
    let settlement = player_controlled_settlement(app.world_mut());
    runtime_speed_snapshot(
        app,
        settlement,
        speed,
        RUNTIME_PROBE_FRAME_DURATION,
        RUNTIME_PROBE_FIXED_TIMESTEP,
        RUNTIME_PROBE_TARGET_VIRTUAL_DURATION,
    )
}

fn runtime_speed_snapshot(
    mut app: App,
    settlement: Entity,
    speed: f32,
    frame_duration: Duration,
    fixed_timestep: Duration,
    target_virtual_duration: Duration,
) -> RuntimeSpeedSandboxSnapshot {
    let cadence = run_live_loop_cadence_probe(
        &mut app,
        LiveLoopCadenceConfig {
            speed,
            frame_duration,
            fixed_timestep,
            target_virtual_duration,
            max_frames: 20_000,
        },
    );

    collect_runtime_speed_snapshot(
        app.world_mut(),
        settlement,
        cadence.frames,
        cadence.fixed_steps,
        cadence.max_fixed_steps_per_frame,
        cadence.frames_with_multiple_fixed_steps,
        cadence.jobs_planning_refresh_runs,
    )
}

fn collect_runtime_speed_snapshot(
    world: &mut World,
    settlement: Entity,
    frames: u32,
    fixed_steps: u32,
    max_fixed_steps_per_frame: u32,
    frames_with_multiple_fixed_steps: u64,
    jobs_planning_refresh_runs: u64,
) -> RuntimeSpeedSandboxSnapshot {
    let season = world.resource::<WorldSeasonState>().current();
    let game_time = *world.resource::<GameTime>();
    let mut total_citizens = 0;
    let mut alive_citizens = 0;
    let mut children = 0;
    let mut edible_food_in_public_storage = 0;
    let mut death_reasons = Vec::new();

    for (belongs_to, _citizen, life_state, life_stage, death_record) in world
        .query::<(
            &BelongsToSettlement,
            &Citizen,
            &LifeState,
            &CitizenLifeStage,
            Option<&DeathRecord>,
        )>()
        .iter(world)
    {
        if belongs_to.settlement() != settlement {
            continue;
        }

        total_citizens += 1;
        if *life_state == LifeState::Alive {
            alive_citizens += 1;
        }
        if *life_stage == CitizenLifeStage::Child {
            children += 1;
        }
        if let Some(death_record) = death_record {
            death_reasons.push(format!("{:?}", death_record.reason));
        }
    }

    let edible_resources = [
        test_id("berries"),
        test_id("apples"),
        test_id("cooked_fish"),
        test_id("cooked_meat"),
        test_id("dried_fish"),
        test_id("dried_meat"),
    ];
    for (belongs_to, inventory, access) in world
        .query::<(
            &BelongsToSettlement,
            &crate::gameplay::economy::Inventory,
            &StorageAccess,
        )>()
        .iter(world)
    {
        if belongs_to.settlement() != settlement || *access != StorageAccess::Public {
            continue;
        }

        edible_food_in_public_storage += edible_resources
            .into_iter()
            .map(|resource| inventory.amount(resource))
            .sum::<u32>();
    }

    RuntimeSpeedSandboxSnapshot {
        frames,
        fixed_steps,
        max_fixed_steps_per_frame,
        frames_with_multiple_fixed_steps,
        jobs_planning_refresh_runs,
        game_time,
        season,
        total_citizens,
        alive_citizens,
        children,
        edible_food_in_public_storage,
        death_reasons,
    }
}

pub fn assert_sandbox_bootstrap_access_invariants(world: &mut World) {
    assert_bootstrapped_world_authored_invariants(world);
    assert_scenario_resource_layout(world, &sandbox::RESOURCE_LAYOUT);
}

pub fn player_settlement(world: &mut World) -> Entity {
    world
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(world)
        .unwrap()
}
