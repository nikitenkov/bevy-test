# AI Tests

This folder contains the AI-focused test suite. The tests are organized by concern so contributors can validate a single planning rule, execution primitive, navigation behavior, or multi-system workflow without booting the full game.

See the parent overview in [../README.md](../README.md).

## Files

| File                            | Role                                                                                                                                         |
| ------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| `mod.rs`                        | Declares the AI test families.                                                                                                               |
| `support.rs`                    | Shared fixtures, app builders, spawn helpers, and direct plan-building helpers.                                                              |
| `execution.rs` and `execution/` | Execution tests split between claimed-job flows, building primitives, plan progression, and lifecycle or need behavior.                      |
| `fauna.rs`                      | Tests fauna roam, danger, and need-planning behavior.                                                                                        |
| `foundation.rs`                 | Tests shared foundations such as needs, reservations, and low-level AI state.                                                                |
| `integration.rs`                | End-to-end behavior tests across multiple AI phases.                                                                                         |
| `job_behavior.rs`               | Tests concrete job planners in isolation.                                                                                                    |
| `navigation.rs`                 | Tests path planning, route advancement, replans, and movement failure conditions.                                                            |
| `planning.rs` and `planning/`   | Planning tests split between open-job selection, decision flow, deferred plan construction, reservation contention, and plan-shape coverage. |

## External Interfaces

These modules are internal, but `support.rs` is the entry point for most new AI tests. It exports helpers such as:

- app builders like `citizen_job_execution_test_app` and `citizen_job_recovery_test_app`
- direct planner helpers like `build_job_activity_plan_for_test` and `build_need_activity_plan_for_test`
- spawn helpers for citizens, fauna, storage, jobs, and navigation fixtures

## Expectations

- Prefer narrow tests first. If the change is about plan shape or reservation math, test it without running the full schedule.
- Use the scheduled app builders in `support.rs` when the behavior crosses decision, planning, movement, or recovery boundaries.
- Many planner tests explicitly materialize `DeferredActivityPlan` before insertion. Keep doing that when the important assertion is about reservations or exact step sequences.
- Avoid rendering or unrelated plugin setup. This test family is meant to validate gameplay logic in isolation.

## Important Internals

- `support.rs` installs gameplay catalogs and the minimum plugin set needed for AI behavior, so tests can stay short and still use production data definitions.
- Several tests intentionally assert the exact `ActivityPrimitive` sequence. Those are a good guide for the intended plan vocabulary and extension style.
- Navigation and execution tests use focused helper apps so failures stay local to the subsystem under test.

## Start Here

1. Read `support.rs` before adding a new test.
2. Pick the smallest existing test file that matches your change.
3. If you are unsure where a behavior belongs, start with `planning.rs` and the matching file under `planning/` for plan-shape or dispatch behavior, or use `integration.rs` for cross-phase behavior.
