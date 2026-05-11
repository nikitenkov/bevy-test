use strum::EnumIter;

use crate::gameplay::ai::LifeState;
use crate::gameplay::presentation::placeholder::{
    ActivityMotion, CitizenVisualMotion, LocomotionMotion, WalkerVisualMotion,
};
use crate::prelude::*;

pub const DEFAULT_WALKER_FACING: Vec2 = Vec2::Y;

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct WalkerPresentation;

/// Reactive animation context for citizens, kept current by observers instead of per-frame
/// polling. Downstream animation systems read this instead of querying `CurrentIntention` or
/// `CurrentActivityPlan` every frame.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CitizenAnimationContext {
    /// True while the citizen is executing a settlement job.
    pub working: bool,
}

#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct WalkerAnimationState {
    pub facing: Vec2,
    pub root_yaw: f32,
    pub locomotion: WalkerLocomotionState,
    pub gait_phase: f32,
    pub locomotion_blend: f32,
}

impl Default for WalkerAnimationState {
    fn default() -> Self {
        Self {
            facing: DEFAULT_WALKER_FACING,
            root_yaw: 0.0,
            locomotion: WalkerLocomotionState::Idle,
            gait_phase: 0.0,
            locomotion_blend: 0.0,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, EnumIter)]
pub enum WalkerLocomotionState {
    #[default]
    Idle,
    Moving,
    Blocked,
}

#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct CitizenAnimationState {
    pub activity: CitizenAnimationIntent,
    pub activity_phase: f32,
    pub carry_blend: f32,
    pub work_blend: f32,
    pub death_blend: f32,
}

impl Default for CitizenAnimationState {
    fn default() -> Self {
        Self {
            activity: CitizenAnimationIntent::Idle,
            activity_phase: 0.0,
            carry_blend: 0.0,
            work_blend: 0.0,
            death_blend: 0.0,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, EnumIter)]
pub enum CitizenAnimationIntent {
    Dead,
    #[default]
    Idle,
    Walk,
    CarryWalk,
    Work,
}

/// Combined presentation state for citizen entities, derived from walker and citizen animation
/// states. Downstream consumers query this single component instead of two.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq)]
pub struct CitizenPresentationState {
    pub motion: CitizenVisualMotion,
}

pub const fn walker_visual_motion_from_animation_state(
    state: WalkerAnimationState,
) -> WalkerVisualMotion {
    WalkerVisualMotion {
        root_yaw: state.root_yaw,
        locomotion_blend: state.locomotion_blend,
        gait_phase: state.gait_phase,
    }
}

pub const fn citizen_visual_motion_from_animation_states(
    walker: WalkerAnimationState,
    citizen: CitizenAnimationState,
) -> CitizenVisualMotion {
    CitizenVisualMotion {
        locomotion: LocomotionMotion {
            root_yaw: walker.root_yaw,
            locomotion_blend: walker.locomotion_blend,
            gait_phase: walker.gait_phase,
        },
        activity: ActivityMotion {
            activity_phase: citizen.activity_phase,
            carry_blend: citizen.carry_blend,
            work_blend: citizen.work_blend,
            death_blend: citizen.death_blend,
        },
    }
}

/// Internal inputs consumed by walker animation math.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WalkerAnimationInputs {
    pub current_position: Vec2,
    pub previous_position: Vec2,
    pub life_state: LifeState,
    pub has_move_target: bool,
    pub has_navigation_route: bool,
}

/// Internal inputs consumed by citizen animation math.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CitizenAnimationInputs {
    pub life_state: LifeState,
    pub working_context: bool,
    pub carrying_inventory: bool,
}
