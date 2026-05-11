mod dirty;
mod math;
mod state;
mod systems;

pub use dirty::{
    refresh_animation_sync_dirty, should_sync_citizen_animation_states,
    should_sync_citizen_presentation_states, should_sync_walker_animation_states,
};
pub use state::{
    CitizenAnimationContext, CitizenAnimationState, CitizenPresentationState, WalkerAnimationState,
    WalkerPresentation, walker_visual_motion_from_animation_state,
};
pub use systems::{
    on_insert_citizen_intention, timed_sync_citizen_animation_states,
    timed_sync_citizen_presentation_states, timed_sync_walker_animation_states,
};

// Items used by tests across modules.
#[cfg(test)]
pub use state::{
    CitizenAnimationIntent, WalkerLocomotionState, citizen_visual_motion_from_animation_states,
};
#[cfg(test)]
pub use systems::sync_citizen_presentation_states;
