# Citizen Job Planning

This folder contains the planner library for settlement work. Each job behavior implements `ActivityPlanner`, validates a claimed `JobPlanContext`, builds a short activity sequence, and describes the reservations required to execute that work safely.

See the parent overview in [../README.md](../README.md).

## Files

| File           | Role                                                                                                                |
| -------------- | ------------------------------------------------------------------------------------------------------------------- |
| `mod.rs`       | Registers job planners and exposes test-only helpers for direct plan construction.                                  |
| `execution.rs` | Recipe-execution planning for workstation and portable crafting jobs, including unattended start and unload phases. |
| `gathering.rs` | Harvest and hunt planning, including optional or required tool transit.                                             |
| `haul.rs`      | Hauling, construction supply, construction work, workstation input, and output haul planning.                       |
| `support.rs`   | Shared helpers for endpoint resolution, reservation requests, and tool pickup/return behavior.                      |

## External Interfaces

- `register_job_behaviors`
- `build_job_activity_plan` and `build_harvest_job_activity_plan` under `#[cfg(test)]`

Planner registration currently maps:

- `gathering.rs`: `Harvest`, `Hunt`
- `haul.rs`: `HaulToPublicStorage`, `HaulToConstruction`, `ConstructionWork`, `HaulToWorkstationInput`, `HaulWorkstationOutputToStorage`
- `execution.rs`: `RecipeExecution`

## Expectations

- Every `JobKind` added to gameplay must register a `JobBehaviorSpec` or planning will panic when that job is dispatched.
- Planner implementations should load and validate context through `planning.jobs.load_job_plan_context(...)` before using job data.
- Use the helpers in `support.rs` for endpoint resolution, request construction, and tool transit instead of open-coding reservation details.
- Route deliveries through the shared delivery-target resolver when possible. Several planners intentionally allow construction or workstation demand to win over public storage.
- Keep workstation storage ownership explicit: station stock is bounded staging supply, while a
  workbench/work order owns exact committed recipe inputs and output capacity for one run.
- When a workstation input or carry-recovery planner can satisfy explicit workbench demand, prefer
  that committed workbench target over generic station stock. This keeps missing inputs flowing
  directly to the owning run instead of reintroducing the old “full station stock, missing exact
  input” deadlock.
- Treat `JobRecipeExecutionPhase` as part of the committed workstation contract: attended ready work,
  unattended start work, and unattended unload work are different plan shapes even when they share
  the same recipe and workstation.
- `HaulWorkstationOutputToStorage` starts only after outputs reach the workstation output buffer. A
  completed unattended slot must first be handled by the unload execution planner.
- Keep the hunger/workstation boundary explicit: raw `raw_fish`, `raw_meat`, grain, and similar
  recipe inputs are not normal meals; already-unloaded directly edible output may later be claimed
  only through a reservation-backed hunger source path; `ReadyToUnload` workbench inventory stays
  non-claimable until unload moves it into the restricted output buffer.
- Direct hunger claims do not replace output hauling. `HaulWorkstationOutputToStorage` remains the
  public-stock path that makes finished meals fetchable to the whole settlement after the immediate
  starvation edge case is handled.

## Important Internals

- `gathering.rs` models tool pickup and tool return as explicit plan steps. The reservation side is coordinated through `PlannedToolTransit`.
- `haul.rs` is where carry-recovery fallback lives. If public storage is full and the source is the citizen's own carried inventory, the planner can redirect to construction or workstation demand instead of deadlocking. For workstation work, recovery should prefer exact workbench demand first, then optional station-stock demand, and only fall back to public storage when no committed or requested target exists.
- `execution.rs` splits workstation and portable recipe execution because the reservation model differs: workstation recipes reserve workbench-owned committed inputs plus output capacity, while portable recipes may need public-storage pickups and resolved delivery targets for outputs. Workstation execution plans should treat `JobWorkbenchTarget` as the authoritative committed run and should not assume the parent workstation station stock is the recipe-owned source. For unattended workstation recipes, start plans must move the slot from `Ready` into passive processing, and unload plans must move a `ReadyToUnload` slot into the output buffer without bypassing that restricted-storage step.

## Start Here

1. Read `support.rs` to learn the common helper vocabulary.
2. Read one concrete planner close to your change, usually `gathering.rs` or `haul.rs`.
3. Use [../../../tests/README.md](../../../tests/README.md) to find planner-focused tests before editing behavior.
