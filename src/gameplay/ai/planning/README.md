# AI Planning

This folder translates intentions into short, executable activity plans. Its job is to inspect world state through `PlanningParams`, choose concrete targets, reserve shared resources, and produce `DeferredActivityPlan` values that execution can consume safely.

See the parent overview in [../README.md](../README.md).

## Files And Folders

| Path                  | Role                                                                                    |
| --------------------- | --------------------------------------------------------------------------------------- |
| `mod.rs`              | Exposes the folder surface and routes work between citizen and fauna planning.          |
| `builders.rs`         | Fluent builders for step sequences and pending reservation batches.                     |
| `cleanup.rs`          | Removes invalid reservations and abandons stale or mismatched plans.                    |
| `dispatch.rs`         | Deferred plan and dispatch outcome data contracts.                                      |
| `dispatch_runtime.rs` | Batched command runtime that materializes deferred plans and applies dispatch outcomes. |
| `fauna.rs`            | Builds roam, danger-avoidance, and need plans for fauna.                                |
| `navigation.rs`       | Chooses roam anchors, flee targets, and related spatial helpers for fauna.              |
| `citizen/`            | Citizen-specific need and job planning.                                                 |

## External Interfaces

- `plan_citizen_activity_plans`
- `plan_fauna_activity_plans`
- `register_job_behaviors`
- `cleanup_invalid_reservations`
- `clear_invalid_activity_plans`
- `release_stale_worker_reservations`
- `queue_activity_plan_dispatch`
- `nearest_fauna_danger_source`
- `world_cell_from_components`

## Expectations

- Treat planning as read-mostly. Build `DeferredActivityPlan` values and let materialization apply reservations and mutations later.
- Prefer `ActivitySequenceBuilder` and `PlannedReservations` over assembling raw vectors by hand. They encode the expected plan shape and keep tests readable.
- If a plan needs to update state only after it is committed, use `DeferredPlanMutation` rather than mutating world state during planning.
- Cleanup should stay conservative: if a plan or reservation becomes invalid, abandon it and let the next planning pass rebuild from current truth.

## Important Internals

- `dispatch_runtime.rs` is the commit point for this folder. Every high-level planning system
  eventually funnels through `queue_activity_plan_dispatch`, which applies typed
  `ActivityPlanDispatchOutcome` values in one batched command.
- Fauna roam plans only advance `FaunaRoamState` after the deferred plan materializes, which avoids consuming roam anchors for plans that never commit.
- `cleanup_invalid_reservations` deliberately understands hunt-target semantics, not just entity existence, so stale hunt claims do not poison the system.

## Start Here

1. Read `builders.rs` to understand the canonical shape of a plan.
2. Read [citizen/README.md](citizen/README.md) or `fauna.rs` depending on the actor you are changing.
3. Read `cleanup.rs` before changing ownership or reservation semantics.
