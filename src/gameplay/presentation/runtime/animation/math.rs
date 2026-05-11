use std::f32::consts::TAU;

use crate::gameplay::ai::LifeState;
use crate::prelude::*;

use super::super::blend::{
    advance_angle, advance_phase, blend_towards, smooth_towards, wrap_angle,
};
use super::state::{
    CitizenAnimationInputs, CitizenAnimationIntent, CitizenAnimationState, DEFAULT_WALKER_FACING,
    WalkerAnimationInputs, WalkerAnimationState, WalkerLocomotionState,
};

const MOVEMENT_EPSILON_SQUARED: f32 = 0.0001;
const WALKER_STRIDE_DISTANCE: f32 = 0.80;
const WALKER_TURN_SPEED: f32 = TAU * 1.75;
const WALKER_GAIT_SETTLE_SPEED: f32 = TAU * 8.0;
const LOCOMOTION_BLEND_IN_PER_SECOND: f32 = 8.0;
const LOCOMOTION_BLEND_OUT_PER_SECOND: f32 = 10.0;
const ACTIVITY_BLEND_IN_PER_SECOND: f32 = 9.0;
const ACTIVITY_BLEND_OUT_PER_SECOND: f32 = 7.0;
const DEATH_BLEND_IN_PER_SECOND: f32 = 6.0;
const DEATH_BLEND_OUT_PER_SECOND: f32 = 12.0;
const WORK_LOOP_SPEED: f32 = TAU * 1.20;

pub fn derive_walker_animation_state(
    previous: Option<WalkerAnimationState>,
    inputs: WalkerAnimationInputs,
    delta_secs: f32,
) -> WalkerAnimationState {
    let had_previous = previous.is_some();
    let previous = previous.unwrap_or_default();

    if inputs.life_state == LifeState::Dead {
        return WalkerAnimationState {
            facing: stable_facing(previous.facing),
            root_yaw: previous.root_yaw,
            locomotion: WalkerLocomotionState::Idle,
            gait_phase: 0.0,
            locomotion_blend: 0.0,
        };
    }

    let displacement = inputs.current_position - inputs.previous_position;
    let moved = displacement.length_squared() > MOVEMENT_EPSILON_SQUARED;
    let facing = if moved {
        displacement.normalize()
    } else {
        stable_facing(previous.facing)
    };
    let locomotion = classify_locomotion(inputs, moved);
    let desired_yaw = facing_to_yaw(facing);
    let previous = if had_previous {
        previous
    } else {
        WalkerAnimationState {
            facing,
            root_yaw: desired_yaw,
            locomotion,
            gait_phase: 0.0,
            locomotion_blend: locomotion_blend_target(locomotion),
        }
    };
    let gait_phase = if moved {
        advance_gait_phase(previous.gait_phase, displacement.length())
    } else {
        settle_gait_phase(previous.gait_phase, locomotion, delta_secs)
    };

    WalkerAnimationState {
        facing,
        root_yaw: smooth_root_yaw(previous.root_yaw, desired_yaw, delta_secs),
        locomotion,
        gait_phase,
        locomotion_blend: advance_locomotion_blend(
            previous.locomotion_blend,
            locomotion,
            delta_secs,
        ),
    }
}

pub fn derive_citizen_animation_state(
    previous: Option<CitizenAnimationState>,
    inputs: CitizenAnimationInputs,
    locomotion: WalkerLocomotionState,
    delta_secs: f32,
) -> CitizenAnimationState {
    let had_previous = previous.is_some();
    let previous = previous.unwrap_or_default();

    if inputs.life_state == LifeState::Dead {
        return CitizenAnimationState {
            activity: CitizenAnimationIntent::Dead,
            activity_phase: previous.activity_phase,
            carry_blend: advance_activity_blend(previous.carry_blend, 0.0, delta_secs),
            work_blend: advance_activity_blend(previous.work_blend, 0.0, delta_secs),
            death_blend: advance_death_blend(previous.death_blend, true, delta_secs),
        };
    }

    let activity = classify_activity(previous.activity, inputs, locomotion);
    let (carry_blend_target, work_blend_target) = activity_blend_targets(activity);
    let previous = if had_previous {
        previous
    } else {
        CitizenAnimationState {
            activity,
            activity_phase: 0.0,
            carry_blend: carry_blend_target,
            work_blend: work_blend_target,
            death_blend: 0.0,
        }
    };
    let carry_blend = advance_activity_blend(previous.carry_blend, carry_blend_target, delta_secs);
    let work_blend = advance_activity_blend(previous.work_blend, work_blend_target, delta_secs);

    CitizenAnimationState {
        activity,
        activity_phase: advance_activity_phase(previous.activity_phase, work_blend, delta_secs),
        carry_blend,
        work_blend,
        death_blend: advance_death_blend(previous.death_blend, false, delta_secs),
    }
}

fn stable_facing(facing: Vec2) -> Vec2 {
    if facing.length_squared() <= f32::EPSILON {
        DEFAULT_WALKER_FACING
    } else {
        facing.normalize()
    }
}

const fn classify_locomotion(inputs: WalkerAnimationInputs, moved: bool) -> WalkerLocomotionState {
    if moved {
        WalkerLocomotionState::Moving
    } else if inputs.has_move_target || inputs.has_navigation_route {
        WalkerLocomotionState::Blocked
    } else {
        WalkerLocomotionState::Idle
    }
}

fn classify_activity(
    previous_activity: CitizenAnimationIntent,
    inputs: CitizenAnimationInputs,
    locomotion: WalkerLocomotionState,
) -> CitizenAnimationIntent {
    if inputs.carrying_inventory {
        return CitizenAnimationIntent::CarryWalk;
    }

    match locomotion {
        WalkerLocomotionState::Moving => CitizenAnimationIntent::Walk,
        WalkerLocomotionState::Blocked => {
            if inputs.working_context && previous_activity == CitizenAnimationIntent::Work {
                CitizenAnimationIntent::Work
            } else {
                match previous_activity {
                    CitizenAnimationIntent::CarryWalk | CitizenAnimationIntent::Walk => {
                        previous_activity
                    }
                    _ => CitizenAnimationIntent::Walk,
                }
            }
        }
        WalkerLocomotionState::Idle => {
            if inputs.working_context {
                CitizenAnimationIntent::Work
            } else {
                CitizenAnimationIntent::Idle
            }
        }
    }
}

fn advance_gait_phase(previous_phase: f32, distance_traveled: f32) -> f32 {
    let speed = distance_traveled * TAU / WALKER_STRIDE_DISTANCE;
    advance_phase(previous_phase, speed, 1.0)
}

fn settle_gait_phase(
    previous_phase: f32,
    locomotion: WalkerLocomotionState,
    delta_secs: f32,
) -> f32 {
    if locomotion == WalkerLocomotionState::Moving {
        return previous_phase;
    }

    let target_phase = nearest_planted_gait_phase(previous_phase);
    if delta_secs <= f32::EPSILON {
        return target_phase;
    }

    advance_angle(
        previous_phase,
        target_phase,
        WALKER_GAIT_SETTLE_SPEED * delta_secs,
    )
}

fn nearest_planted_gait_phase(phase: f32) -> f32 {
    let wrapped = phase.rem_euclid(TAU);
    let lower = (wrapped / std::f32::consts::PI).floor() * std::f32::consts::PI;
    let upper = (lower + std::f32::consts::PI).rem_euclid(TAU);

    if wrap_angle(wrapped - lower).abs() <= wrap_angle(upper - wrapped).abs() {
        lower
    } else {
        upper
    }
}

fn facing_to_yaw(facing: Vec2) -> f32 {
    facing.x.atan2(facing.y)
}

fn smooth_root_yaw(previous_yaw: f32, desired_yaw: f32, delta_secs: f32) -> f32 {
    smooth_towards(previous_yaw, desired_yaw, WALKER_TURN_SPEED, delta_secs)
}

const fn locomotion_blend_target(locomotion: WalkerLocomotionState) -> f32 {
    match locomotion {
        WalkerLocomotionState::Moving => 1.0,
        WalkerLocomotionState::Idle | WalkerLocomotionState::Blocked => 0.0,
    }
}

pub const fn activity_blend_targets(activity: CitizenAnimationIntent) -> (f32, f32) {
    match activity {
        CitizenAnimationIntent::CarryWalk => (1.0, 0.0),
        CitizenAnimationIntent::Work => (0.0, 1.0),
        CitizenAnimationIntent::Dead
        | CitizenAnimationIntent::Idle
        | CitizenAnimationIntent::Walk => (0.0, 0.0),
    }
}

fn advance_locomotion_blend(
    previous_blend: f32,
    locomotion: WalkerLocomotionState,
    delta_secs: f32,
) -> f32 {
    if locomotion != WalkerLocomotionState::Moving {
        return 0.0;
    }

    let target = locomotion_blend_target(locomotion);
    let rate = if target > previous_blend {
        LOCOMOTION_BLEND_IN_PER_SECOND
    } else {
        LOCOMOTION_BLEND_OUT_PER_SECOND
    };

    blend_towards(previous_blend, target, rate, delta_secs)
}

fn advance_activity_blend(previous_blend: f32, target: f32, delta_secs: f32) -> f32 {
    let rate = if target > previous_blend {
        ACTIVITY_BLEND_IN_PER_SECOND
    } else {
        ACTIVITY_BLEND_OUT_PER_SECOND
    };

    blend_towards(previous_blend, target, rate, delta_secs)
}

fn advance_death_blend(previous_blend: f32, dead: bool, delta_secs: f32) -> f32 {
    let target = if dead { 1.0 } else { 0.0 };
    let rate = if dead {
        DEATH_BLEND_IN_PER_SECOND
    } else {
        DEATH_BLEND_OUT_PER_SECOND
    };

    blend_towards(previous_blend, target, rate, delta_secs)
}

fn advance_activity_phase(previous_phase: f32, work_blend: f32, delta_secs: f32) -> f32 {
    if delta_secs <= f32::EPSILON || work_blend <= f32::EPSILON {
        return previous_phase;
    }

    let speed = WORK_LOOP_SPEED * work_blend.max(0.35);
    advance_phase(previous_phase, speed, delta_secs)
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use super::*;

    use crate::gameplay::presentation::placeholder::{
        ActivityMotion, CitizenVisualMotion, LocomotionMotion,
    };
    use crate::gameplay::presentation::runtime::animation::state::{
        DEFAULT_WALKER_FACING, citizen_visual_motion_from_animation_states,
    };

    fn idle_walker_inputs() -> WalkerAnimationInputs {
        WalkerAnimationInputs {
            current_position: Vec2::new(4.0, 4.0),
            previous_position: Vec2::new(4.0, 4.0),
            life_state: LifeState::Alive,
            has_move_target: false,
            has_navigation_route: false,
        }
    }

    fn idle_citizen_inputs() -> CitizenAnimationInputs {
        CitizenAnimationInputs {
            life_state: LifeState::Alive,
            working_context: false,
            carrying_inventory: false,
        }
    }

    #[test]
    fn walker_animation_state_preserves_last_nonzero_facing_when_stationary() {
        let previous = WalkerAnimationState {
            facing: Vec2::X,
            root_yaw: FRAC_PI_2,
            locomotion: WalkerLocomotionState::Moving,
            gait_phase: 1.75,
            locomotion_blend: 1.0,
        };

        let state = derive_walker_animation_state(Some(previous), idle_walker_inputs(), 0.1);

        assert_eq!(state.facing, Vec2::X);
        assert!((state.root_yaw - previous.root_yaw).abs() <= f32::EPSILON);
        assert_eq!(state.locomotion, WalkerLocomotionState::Idle);
        assert!((state.gait_phase - previous.gait_phase).abs() > f32::EPSILON);
        assert!(state.gait_phase.sin().abs() < previous.gait_phase.sin().abs());
        assert!(state.locomotion_blend.abs() <= f32::EPSILON);
    }

    #[test]
    fn walker_animation_state_marks_pending_moves_without_routes_as_blocked() {
        let mut inputs = idle_walker_inputs();
        inputs.has_move_target = true;

        let state = derive_walker_animation_state(None, inputs, 0.1);

        assert_eq!(state.locomotion, WalkerLocomotionState::Blocked);
        assert_eq!(state.facing, DEFAULT_WALKER_FACING);
        assert!(state.root_yaw.abs() <= f32::EPSILON);
        assert!(state.locomotion_blend.abs() <= f32::EPSILON);
    }

    #[test]
    fn walker_animation_state_marks_stationary_routes_as_blocked_without_step_blend() {
        let mut inputs = idle_walker_inputs();
        inputs.has_navigation_route = true;

        let state = derive_walker_animation_state(None, inputs, 0.1);

        assert_eq!(state.locomotion, WalkerLocomotionState::Blocked);
        assert!(state.locomotion_blend.abs() <= f32::EPSILON);
    }

    #[test]
    fn walker_animation_state_advances_gait_phase_and_smooths_root_yaw_from_travel() {
        let previous = WalkerAnimationState {
            facing: DEFAULT_WALKER_FACING,
            root_yaw: 0.0,
            locomotion: WalkerLocomotionState::Idle,
            gait_phase: 0.25,
            locomotion_blend: 0.0,
        };
        let mut inputs = idle_walker_inputs();
        inputs.current_position = Vec2::new(5.0, 4.0);
        inputs.previous_position = Vec2::new(4.0, 4.0);
        inputs.has_navigation_route = true;

        let state = derive_walker_animation_state(Some(previous), inputs, 0.1);

        assert_eq!(state.facing, Vec2::X);
        assert_eq!(state.locomotion, WalkerLocomotionState::Moving);
        assert!(state.gait_phase > previous.gait_phase);
        assert!(state.root_yaw > 0.0);
        assert!(state.root_yaw < FRAC_PI_2);
        assert!(state.locomotion_blend > previous.locomotion_blend);
    }

    #[test]
    fn walker_animation_state_preserves_yaw_memory_after_death() {
        let previous = WalkerAnimationState {
            facing: Vec2::X,
            root_yaw: FRAC_PI_2,
            locomotion: WalkerLocomotionState::Moving,
            gait_phase: 1.2,
            locomotion_blend: 1.0,
        };
        let mut inputs = idle_walker_inputs();
        inputs.life_state = LifeState::Dead;

        let state = derive_walker_animation_state(Some(previous), inputs, 0.05);

        assert_eq!(state.facing, Vec2::X);
        assert!((state.root_yaw - FRAC_PI_2).abs() <= f32::EPSILON);
        assert_eq!(state.locomotion, WalkerLocomotionState::Idle);
        assert!(state.gait_phase.abs() <= f32::EPSILON);
        assert!(state.locomotion_blend.abs() <= f32::EPSILON);
    }

    #[test]
    fn citizen_animation_state_uses_carry_walk_when_inventory_is_nonempty() {
        let previous = CitizenAnimationState::default();
        let mut inputs = idle_citizen_inputs();
        inputs.carrying_inventory = true;

        let state = derive_citizen_animation_state(
            Some(previous),
            inputs,
            WalkerLocomotionState::Moving,
            0.1,
        );

        assert_eq!(state.activity, CitizenAnimationIntent::CarryWalk);
        assert!(state.carry_blend > previous.carry_blend);
        assert!(state.work_blend.abs() <= f32::EPSILON);
    }

    #[test]
    fn citizen_animation_state_marks_stationary_job_execution_as_work() {
        let mut inputs = idle_citizen_inputs();
        inputs.working_context = true;

        let state = derive_citizen_animation_state(None, inputs, WalkerLocomotionState::Idle, 0.1);

        assert_eq!(state.activity, CitizenAnimationIntent::Work);
        assert!(state.work_blend > 0.99);
        assert!(state.activity_phase > 0.0);
    }

    #[test]
    fn citizen_animation_state_decays_carry_bias_instead_of_popping_to_idle() {
        let previous = CitizenAnimationState {
            activity: CitizenAnimationIntent::CarryWalk,
            activity_phase: 0.0,
            carry_blend: 1.0,
            work_blend: 0.0,
            death_blend: 0.0,
        };

        let state = derive_citizen_animation_state(
            Some(previous),
            idle_citizen_inputs(),
            WalkerLocomotionState::Idle,
            0.05,
        );

        assert_eq!(state.activity, CitizenAnimationIntent::Idle);
        assert!(state.carry_blend > 0.0);
        assert!(state.carry_blend < previous.carry_blend);
    }

    #[test]
    fn citizen_animation_state_advances_a_restrained_work_loop_and_decays_after_interruptions() {
        let previous = CitizenAnimationState {
            activity: CitizenAnimationIntent::Work,
            activity_phase: 0.4,
            carry_blend: 0.0,
            work_blend: 1.0,
            death_blend: 0.0,
        };

        let state = derive_citizen_animation_state(
            Some(previous),
            idle_citizen_inputs(),
            WalkerLocomotionState::Idle,
            0.05,
        );

        assert_eq!(state.activity, CitizenAnimationIntent::Idle);
        assert!(state.work_blend > 0.0);
        assert!(state.work_blend < previous.work_blend);
        assert!(state.activity_phase > previous.activity_phase);
    }

    #[test]
    fn citizen_animation_state_advances_death_blend_and_releases_other_overlays() {
        let previous = CitizenAnimationState {
            activity: CitizenAnimationIntent::Work,
            activity_phase: 0.7,
            carry_blend: 0.2,
            work_blend: 0.8,
            death_blend: 0.0,
        };
        let mut inputs = idle_citizen_inputs();
        inputs.life_state = LifeState::Dead;

        let state = derive_citizen_animation_state(
            Some(previous),
            inputs,
            WalkerLocomotionState::Idle,
            0.05,
        );

        assert_eq!(state.activity, CitizenAnimationIntent::Dead);
        assert!(state.death_blend > 0.0);
        assert!(state.work_blend < previous.work_blend);
        assert!(state.carry_blend < previous.carry_blend);
    }

    #[test]
    fn citizen_visual_motion_tracks_shared_walker_yaw_and_overlay_blends() {
        let walker = WalkerAnimationState {
            facing: Vec2::X,
            root_yaw: 1.25,
            locomotion: WalkerLocomotionState::Moving,
            gait_phase: 2.5,
            locomotion_blend: 0.6,
        };
        let citizen = CitizenAnimationState {
            activity: CitizenAnimationIntent::Walk,
            activity_phase: 0.75,
            carry_blend: 0.3,
            work_blend: 0.1,
            death_blend: 0.0,
        };

        assert_eq!(
            citizen_visual_motion_from_animation_states(walker, citizen),
            CitizenVisualMotion {
                locomotion: LocomotionMotion {
                    root_yaw: 1.25,
                    locomotion_blend: 0.6,
                    gait_phase: 2.5,
                },
                activity: ActivityMotion {
                    activity_phase: 0.75,
                    carry_blend: 0.3,
                    work_blend: 0.1,
                    death_blend: 0.0,
                },
            }
        );
    }

    #[test]
    fn walker_locomotion_blend_converges_to_target_after_many_frames() {
        let previous = WalkerAnimationState {
            facing: DEFAULT_WALKER_FACING,
            root_yaw: 0.0,
            locomotion: WalkerLocomotionState::Idle,
            gait_phase: 0.0,
            locomotion_blend: 0.0,
        };
        let mut inputs = idle_walker_inputs();
        inputs.current_position = Vec2::new(10.0, 4.0);
        inputs.previous_position = Vec2::new(4.0, 4.0);
        inputs.has_navigation_route = true;

        let mut state = previous;
        let delta = 0.1;
        for _ in 0..50 {
            state = derive_walker_animation_state(Some(state), inputs, delta);
        }

        assert_eq!(state.locomotion, WalkerLocomotionState::Moving);
        assert!((state.locomotion_blend - 1.0).abs() < 0.001);
    }

    #[test]
    fn citizen_activity_blend_converges_to_target_after_many_frames() {
        let previous = CitizenAnimationState::default();
        let mut inputs = idle_citizen_inputs();
        inputs.carrying_inventory = true;

        let mut state = previous;
        let delta = 0.1;
        for _ in 0..50 {
            state = derive_citizen_animation_state(
                Some(state),
                inputs,
                WalkerLocomotionState::Moving,
                delta,
            );
        }

        assert_eq!(state.activity, CitizenAnimationIntent::CarryWalk);
        assert!((state.carry_blend - 1.0).abs() < 0.001);
    }

    #[test]
    fn citizen_work_blend_converges_and_phase_advances() {
        let previous = CitizenAnimationState::default();
        let mut inputs = idle_citizen_inputs();
        inputs.working_context = true;

        let mut state = previous;
        let delta = 0.1;
        for _ in 0..30 {
            state = derive_citizen_animation_state(
                Some(state),
                inputs,
                WalkerLocomotionState::Idle,
                delta,
            );
        }

        assert_eq!(state.activity, CitizenAnimationIntent::Work);
        assert!((state.work_blend - 1.0).abs() < 0.001);
        assert!(state.activity_phase > 0.0);
    }
}
