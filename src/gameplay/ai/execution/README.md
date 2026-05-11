# AI Execution

This folder performs activity plans. Planning decides what an agent should do; execution turns the current primitive into concrete world mutations, runtime components, and completion/failure signals.

See the parent overview in [../README.md](../README.md).

## Files

| File          | Role                                                                                                      |
| ------------- | --------------------------------------------------------------------------------------------------------- |
| `mod.rs`      | Re-exports the execution systems plus test-only primitive helpers.                                        |
| `instant.rs`  | Executes one-frame activities through reusable helper functions and typed `ExecuteActivity<T>` observers. |
| `movement.rs` | Converts movement plan steps into `MoveToTarget`, then consumes navigation results into plan completion.  |
| `timed.rs`    | Starts and advances `ActiveTimedPrimitive` work until it emits completion.                                |

## External Interfaces

- `execute_instant_activity_primitives`
- `start_activity_movements`
- `consume_navigation_activity_results`
- `start_timed_activity_primitives`
- `advance_timed_activity_primitives`
- `InstantActivityExecutionContext` for instant primitive implementations

These systems are called from the root `AiPlugin` schedule. Tests also use the lower-level helper functions in `instant.rs` directly.

## Expectations

- Execution owns side effects. Planners should not mutate inventories, workstation buffers, construction progress, or building occupancy directly.
- Instant actions should succeed or fail atomically in a single frame.
- Timed actions should only store countdown state in `ActiveTimedPrimitive`; once they complete, they must emit `ActivityStepCompleted` so recovery can advance the plan.
- `RestWork` is the main typed timed side-effect path today. `timed.rs` reduces live REST exhaustion directly from `Needs`, extends the safety timer when needed, and completes from the current need state rather than an authored instant-relief amount.
- Interrupting timed rest keeps whatever exhaustion relief has already been applied. Recovery clears stale execution state, while `recovery.rs` handles building egress if the rest step ends while the agent is hidden inside a shelter.
- When you add a new instant action type, extend both the trait and the default executor so all activity implementations keep using the same query bundle.

## Important Internals

- `instant.rs` uses dense `SystemParam` bundles to stay within Bevy parameter limits while still centralizing all mutation entry points.
- Worker carry-state helpers live in `crate::gameplay::economy`. Pickup, deposit, crafting, and harvesting all rely on those commands to keep inventory and carry-state markers consistent.
- `movement.rs` does not pathfind itself. It only turns a plan step into `MoveToTarget` and reacts to the navigation layer in `../navigation.rs`.
- Building entry and exit are treated as instant primitives so occupancy state stays explicit and testable.

## Start Here

1. Read `instant.rs` if you are changing resource mutation or primitive semantics.
2. Read `movement.rs` if the issue looks like route creation, arrival, or movement failure.
3. Read `timed.rs` if the issue spans multiple ticks of work, especially `RestWork`.
