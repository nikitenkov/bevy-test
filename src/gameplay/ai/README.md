# AI Module

This module owns living-agent AI for both citizens and fauna. The root `AiPlugin` wires the entire runtime into a four-stage fixed-update loop:

1. `Decide`: update needs, health pressure, danger memory, job recovery, and `CurrentIntention`.
2. `Plan`: build `CurrentActivityPlan` values, materialize reservations, and kick off activity execution.
3. `Move`: translate movement primitives into navigation routes and advance world positions.
4. `Recover`: consume completion and failure signals, finalize plans, and repair invalid state.

The intended architecture is described in [docs/design/ai-intention-and-activity-architecture.md](../../../docs/design/ai-intention-and-activity-architecture.md) and complements [docs/design/job-and-ai-model.md](../../../docs/design/job-and-ai-model.md).

## Files And Folders

| Path                   | What it owns                                                                         |
| ---------------------- | ------------------------------------------------------------------------------------ |
| `activity_primitives/` | The action vocabulary planners emit and executors consume.                           |
| `core_types.rs`        | Shared living-agent identity, lifecycle, and species/profile components.             |
| `execution/`           | Systems that perform instant, timed, and movement plan steps.                        |
| `intention_types.rs`   | `CurrentIntention`, `CurrentActivityPlan`, `PlanRefreshState`, and timed-step state. |
| `planning/`            | Intention-to-plan conversion, deferred plan contracts, and plan dispatch runtime.    |
| `queries/`             | Read-only planning/query API plus typed planning inputs.                             |
| `reservations/`        | Atomic reservation creation, validation, resolution, and release.                    |
| `tests/`               | Focused AI tests and reusable test harness helpers.                                  |
| `intentions.rs`        | Decision systems that choose `CurrentIntention` for citizens and fauna.              |
| `lifecycle.rs`         | Need ticking, health pressure, position bootstrapping, and fauna danger refresh.     |
| `navigation.rs`        | Route planning, route advancement, stuck detection, and movement completion.         |
| `navigation_types.rs`  | Movement config, roam state, route components, and navigation messages.              |
| `needs_types.rs`       | Need catalogs, profiles, policies, health metadata, and death bookkeeping.           |
| `recovery.rs`          | Plan abandonment, job recovery, completion handling, and invalid-building recovery.  |
| `prelude.rs`           | Private feature-local import hub for the AI family.                                  |

## External Interfaces

- `AiPlugin` is the integration point for the rest of gameplay.
- `JobBehaviorAppExt::register_job_behavior` is how planners register a `JobKind` to an `ActivityPlanner`.
- The root `ai` module re-exports the component and message surface most other gameplay code touches, including the types defined in `core_types.rs`, `intention_types.rs`, `navigation_types.rs`, `needs_types.rs`, and `activity_primitives/`.
- `pub mod queries` is intentionally public so planners and tests can build against `PlanningParams`, `JobPlanContext`, and the query helpers.
- Discovery-aware planning should go through the existing query seam: `PlanningParams::spatial`
  exposes exploration reads, and `PlanningParams::world_exploration_policy` provides the frontier
  selection policy used by citizen roam fallback. Do not reintroduce omniscient source scans or let
  debug vision change those planning inputs.
- Plan dispatch types and runtime helpers live under `planning/` and are re-exported from `ai` for internal callers that need to build or queue deferred plans.
- Reservation helpers re-exported from here are the stable handoff for plan reservation work:
  `PendingReservationBatch`, `ReservationRequest`,
  `WorkerReservationReleaseRuntimeRequest`,
  `process_worker_reservation_release_runtime_requests`, `release_reservations`, and
  `INVENTORY_SOURCE_RESERVATION_PURPOSES`.

## Contributor Expectations

- Replacing `CurrentIntention` is a hard reset for derived execution state. The observer in `recovery.rs` removes `CurrentActivityPlan`, `ActiveTimedPrimitive`, `MoveToTarget`, and `NavigationRoute` automatically.
- Planning code should build short-horizon `DeferredActivityPlan` values. The default contract is still one claimed public job per plan, but opt-in families may build bounded work sessions for a small homogeneous set of compatible jobs when policy, route locality, reservations, needs, and fairness all allow it. Field-cell work is the first supported family. Do not bypass reservation materialization or mutate execution state directly from planners.
- Treat sessions as execution groupings, not replacement jobs. For field work that means plowing and tending may reuse one tool transit, sowing must reserve the total session seed up front without consuming food-protected grain, and harvesting must reserve destination capacity for the batched output before the run starts.
- Food-facing planners must keep the shared food-security vocabulary intact: fetchable ready meals
  answer what hunger can claim through ordinary public storage, stranded ready meals are already
  unloaded directly edible workstation outputs that still remain restricted storage, pending
  ready-to-unload meals stay non-claimable until unload, emergency food only covers last-resort
  survival, raw recipe inputs such as `raw_fish`, `raw_meat`, and raw grain are convertible
  potential rather than normal meals, and seed-protected dual-use stock stays unavailable until the
  owning reservation or demand is released.
- When changing hunger planning, preserve the implemented source order: consume already carried
  edible food first, then fetchable public ready meals, then eligible workstation-output meals via
  typed hunger-source resolution. Do not turn output buffers or `ReadyToUnload` slots into generic
  public storage just to make a test pass.
- Recovery must preserve partial session progress. Completed members stay terminal, the current failing member may block or suspend, untouched future members reopen, and carried seed, tools, or harvest output move through the normal carry-recovery path.
- Adult exploration is intentionally subordinate work. Only fall back to `CurrentIntention::Roam`
  after needs, danger, recovery, claimed work, scheduled sleep, and valid open-job search all fail;
  the roam plan should select a reachable frontier cell and then return the citizen to the normal
  decision loop once discovery changes land.
- Rest is now a timed workflow. Citizen and fauna planners emit `RestWork`, timed execution mutates live REST exhaustion from `Needs`, and completion is driven by current need state rather than a one-frame relief primitive.
- Partial rest relief is intentional. If sleep is interrupted, the exhaustion already relieved stays relieved; recovery only clears stale plan, movement, and building-wrapper state.
- Query code should stay read-oriented. World mutation belongs in execution helpers, recovery helpers, or domain modules such as construction/crafting/economy.
- Movement is special-cased on purpose. Planners emit `MovementPrimitive`; pathfinding, replanning, and stuck handling all belong to navigation/execution.
- Use precise `ActivityFailureReason` values. Recovery and job lifecycle transitions depend on those distinctions.

### Open-job ordering contract

Citizen job choice should consume one shared ordering model from the jobs layer:

- labor priority picks the broad work category the player favors,
- urgency narrows the current work state inside that category,
- target deficit compares jobs only after category and urgency are already comparable,
- distance breaks ties locally inside that chosen bucket.

For food-work decisions, `raw_fish`, `raw_meat`, and `barley_grain` remain convertible inputs rather
than ready meals. When no ready food is accessible, urgent pipeline-unblocker work such as input
hauling, threshing, recipe execution, or unloading edible output should beat more raw procurement
for the same unmet pressure. Once owned inputs are exhausted or no viable chain exists, raw
procurement becomes valid again. Demand-directed direct delivery is still future work, not part of
the current AI ordering contract.

## Important Internals

- The shared runtime data model is split across `core_types.rs`, `intention_types.rs`, `navigation_types.rs`, and `needs_types.rs`. If you need to understand why a plan behaves the way it does, start with those files before diving into any individual system.
- `PendingJobClaims` prevents multiple citizens from selecting the same open job during a single decision frame before `ClaimedByWorker` is committed.
- `planning/dispatch.rs` defines deferred plan and dispatch outcome contracts, while
  `planning/dispatch_runtime.rs` materializes those plans through batched `Commands`.
  Callers describe post-insert and failure behavior through typed `ActivityPlanDispatchOutcome`
  values instead of ad hoc `Fn(&mut World, ...)` callbacks.
- Exploration fallback and its perf budget are covered by the focused sandbox probes plus the
  `sandbox-world-exploration-pressure` workload in `testing/performance/workload.rs`. Keep those
  lanes representative when changing roam planning or exploration-aware plan selection.
- Carry-state commands live in `crate::gameplay::economy`, while `execution/` and `recovery.rs` cooperate to keep carried inventory, `NeedsPublicStorageHauling`, and `SuppressPublicStorageHaulJobs` in sync.
- `planning/citizen/needs.rs` and `planning/fauna.rs` are the entry points for rest plan construction. `execution/timed.rs` owns the live REST mutation, and `recovery.rs` owns interruption cleanup plus shelter egress repair.

## Start Here

1. Read `mod.rs` to see the system ordering and where each folder participates.
2. Read `core_types.rs`, `intention_types.rs`, `navigation_types.rs`, and `needs_types.rs` to learn the runtime state model and messages.
3. Continue with [planning/README.md](planning/README.md) and [execution/README.md](execution/README.md) depending on whether you are changing plan construction or world mutation.
4. Use [tests/README.md](tests/README.md) to find the narrowest existing test family before changing behavior.
