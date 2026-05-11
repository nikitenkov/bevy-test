use std::cell::RefCell;

thread_local! {
    static ACTIVE_CALLGRIND_RUNTIME_COLLECTION: RefCell<Option<CallgrindRuntimeCollectionState>> =
        const { RefCell::new(None) };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CallgrindRuntimeCollectionConfig {
    pub gameplay_step_warmup_steps: usize,
    pub live_loop_warmup_frames: u32,
}

impl Default for CallgrindRuntimeCollectionConfig {
    fn default() -> Self {
        Self {
            gameplay_step_warmup_steps: 5,
            live_loop_warmup_frames: 30,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CallgrindRuntimeCollectionState {
    gameplay_step_warmup_steps_remaining: usize,
    live_loop_warmup_frames_remaining: u32,
}

impl From<CallgrindRuntimeCollectionConfig> for CallgrindRuntimeCollectionState {
    fn from(config: CallgrindRuntimeCollectionConfig) -> Self {
        Self {
            gameplay_step_warmup_steps_remaining: config.gameplay_step_warmup_steps,
            live_loop_warmup_frames_remaining: config.live_loop_warmup_frames,
        }
    }
}

pub struct ActiveCallgrindRuntimeCollection {
    previous: Option<CallgrindRuntimeCollectionState>,
}

impl Drop for ActiveCallgrindRuntimeCollection {
    fn drop(&mut self) {
        let previous = self.previous.take();
        ACTIVE_CALLGRIND_RUNTIME_COLLECTION.with(|active| {
            *active.borrow_mut() = previous;
        });
    }
}

pub fn activate_callgrind_runtime_collection(
    config: CallgrindRuntimeCollectionConfig,
) -> ActiveCallgrindRuntimeCollection {
    let previous = ACTIVE_CALLGRIND_RUNTIME_COLLECTION
        .with(|active| active.borrow_mut().replace(config.into()));
    ActiveCallgrindRuntimeCollection { previous }
}

pub fn callgrind_runtime_collection_active() -> bool {
    ACTIVE_CALLGRIND_RUNTIME_COLLECTION.with(|active| active.borrow().is_some())
}

pub fn take_callgrind_gameplay_step_warmup_steps(requested_steps: usize) -> usize {
    ACTIVE_CALLGRIND_RUNTIME_COLLECTION.with(|active| {
        let mut active = active.borrow_mut();
        let Some(state) = active.as_mut() else {
            return 0;
        };
        let warmup_steps = requested_steps.min(state.gameplay_step_warmup_steps_remaining);
        state.gameplay_step_warmup_steps_remaining -= warmup_steps;
        warmup_steps
    })
}

pub fn take_callgrind_live_loop_warmup_frames(requested_frames: u32) -> u32 {
    ACTIVE_CALLGRIND_RUNTIME_COLLECTION.with(|active| {
        let mut active = active.borrow_mut();
        let Some(state) = active.as_mut() else {
            return 0;
        };
        let warmup_frames = requested_frames.min(state.live_loop_warmup_frames_remaining);
        state.live_loop_warmup_frames_remaining -= warmup_frames;
        warmup_frames
    })
}

#[cfg(test)]
mod tests {
    use super::{
        CallgrindRuntimeCollectionConfig, activate_callgrind_runtime_collection,
        callgrind_runtime_collection_active, take_callgrind_gameplay_step_warmup_steps,
        take_callgrind_live_loop_warmup_frames,
    };

    #[test]
    fn gameplay_step_warmup_budget_is_consumed_incrementally() {
        let _active = activate_callgrind_runtime_collection(CallgrindRuntimeCollectionConfig {
            gameplay_step_warmup_steps: 3,
            live_loop_warmup_frames: 0,
        });

        assert_eq!(take_callgrind_gameplay_step_warmup_steps(2), 2);
        assert_eq!(take_callgrind_gameplay_step_warmup_steps(2), 1);
        assert_eq!(take_callgrind_gameplay_step_warmup_steps(1), 0);
    }

    #[test]
    fn live_loop_warmup_budget_is_capped_by_requested_frames() {
        let _active = activate_callgrind_runtime_collection(CallgrindRuntimeCollectionConfig {
            gameplay_step_warmup_steps: 0,
            live_loop_warmup_frames: 4,
        });

        assert_eq!(take_callgrind_live_loop_warmup_frames(2), 2);
        assert_eq!(take_callgrind_live_loop_warmup_frames(8), 2);
        assert_eq!(take_callgrind_live_loop_warmup_frames(1), 0);
    }

    #[test]
    fn callgrind_runtime_collection_guard_restores_previous_state() {
        assert!(!callgrind_runtime_collection_active());
        let outer = activate_callgrind_runtime_collection(CallgrindRuntimeCollectionConfig {
            gameplay_step_warmup_steps: 1,
            live_loop_warmup_frames: 0,
        });
        assert!(callgrind_runtime_collection_active());
        {
            let _inner = activate_callgrind_runtime_collection(CallgrindRuntimeCollectionConfig {
                gameplay_step_warmup_steps: 2,
                live_loop_warmup_frames: 0,
            });
            assert_eq!(take_callgrind_gameplay_step_warmup_steps(3), 2);
        }

        assert!(callgrind_runtime_collection_active());
        assert_eq!(take_callgrind_gameplay_step_warmup_steps(1), 1);
        drop(outer);
        assert!(!callgrind_runtime_collection_active());
    }
}
