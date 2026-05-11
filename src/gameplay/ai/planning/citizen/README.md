# Citizen Planning

This folder is the citizen-specific layer of AI planning. It maps a citizen's `CurrentIntention` either to a need planner or to a registered settlement job planner, then handles the success and failure callbacks around plan insertion.

See the parent overview in [../README.md](../README.md).

## Files And Folders

| Path       | Role                                                                                                       |
| ---------- | ---------------------------------------------------------------------------------------------------------- |
| `mod.rs`   | Dispatches citizens without a current plan to the correct planner and defines insertion/failure callbacks. |
| `needs.rs` | Implements hunger, rest, and thirst need planners.                                                         |
| `jobs/`    | Houses job-kind-specific `ActivityPlanner` implementations and job planner support helpers.                |

## External Interfaces

- `plan_citizen_activity_plans`
- `register_job_behaviors`
- `HungerPlanner`, `RestPlanner`, and `ThirstPlanner` for tests and targeted plan construction

## Expectations

- Citizens are only planned here when they have a non-idle intention and no existing `CurrentActivityPlan`.
- Job intentions must go through `JobBehaviorRegistry`; do not hard-code `JobKind` switching outside this folder.
- Successful plan insertion clears `NeedsPublicStorageHauling`, because the planner has committed to some other activity or recovery path.
- Failed job plans abandon the claimed job and may add `SuppressPublicStorageHaulJobs` when a carry-recovery haul keeps failing, preventing a claim-fail loop.
- `ThirstPlanner` currently returns `InvalidJob` for citizens. That is intentional and should be treated as an explicit gap rather than a silent fallback.

## Important Internals

- `build_citizen_activity_plan` is the core switch between need planning and job behavior dispatch.
- Need plans are deliberately small and reservation-backed. Hunger reserves food before pickup; rest prefers a household residence before falling back to shelters or direct rest.
- Failure callbacks live at this layer because they need both the intention and the citizen to choose the correct job lifecycle transition.

## Start Here

1. Read `mod.rs` to understand dispatch and failure behavior.
2. Read `needs.rs` for the simplest complete planner examples.
3. Continue into [jobs/README.md](jobs/README.md) for settlement job work.
