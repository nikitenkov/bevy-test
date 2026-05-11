# AI Queries

This folder is the read-side API for AI planning. It wraps raw ECS queries into focused `SystemParam` types, subtracts active reservations from availability checks, and bundles the full planning surface into `PlanningParams`.

See the parent overview in [../README.md](../README.md).

## Files

| File              | Role                                                                                         |
| ----------------- | -------------------------------------------------------------------------------------------- |
| `mod.rs`          | Defines `PlanningParams` and re-exports the submodules into one planning-facing surface.     |
| `construction.rs` | Queries construction sites, workstations, shelters, and crafting helpers.                    |
| `fauna.rs`        | Queries fauna species, habitat, roam state, danger memory, and water access.                 |
| `harvest.rs`      | Queries harvest roots/facets, remaining stock, and harvest work profiles.                    |
| `inventory.rs`    | Queries inventories and public storage resolution, including food/source/destination lookup. |
| `jobs.rs`         | Owns `JobPlanContext`, `JobBehaviorRegistry`, and `ActivityPlanner` job-planning inputs.     |
| `reservations.rs` | Read-only reservation totals and hunt-target checks.                                         |
| `spatial.rs`      | Grid position, grid-rect, navigation, and distance helpers.                                  |

## External Interfaces

- `PlanningParams`
- `SpatialQueries`, `InventoryQueries`, `JobQueries`, `ConstructionQueries`, `FaunaQueries`, `HarvestQueries`, and `ReservationQueries`
- `JobPlanContext`
- `JobBehaviorRegistry`, `JobBehaviorSpec`, `JobBehaviorQueries`, and `ActivityPlanner`
- Domain helpers such as `apply_work_to_construction_site`, `perform_recipe_at_workstation`, `perform_recipe_portably`, `citizen_anchor`, and `job_distance_cost`

## Expectations

- Prefer `PlanningParams` inside planners instead of pulling raw queries into every system.
- Availability helpers must account for reservations; otherwise competing plans will over-claim the same resources or capacity.
- Missing data should surface as `Option` or `Result<ActivityFailureReason>` rather than panics, except for genuinely invalid bootstrapping such as an unregistered job behavior.
- Keep this layer read-oriented. Mutation helpers belong in execution, recovery, or dedicated runtime modules such as `planning/dispatch_runtime.rs`.

## Important Internals

- `jobs.rs` is the job-planning input surface. It houses the planner trait and job behavior
  registry; deferred plan contracts and dispatch mutation live in `planning/`.
- `spatial.rs` resolves `HarvestFacetOf` back to the owning node when calculating grid rects, which keeps harvest planning agnostic to whether it was given a node or a facet.
- `inventory.rs` prefers nearby public storage and also ranks food by spoilage/preservation characteristics, not just raw distance.
- `construction.rs` contains the helper functions execution uses to apply construction work and recipe work without re-encoding domain rules in AI systems.
- `construction.rs` is also the mode-aware workstation seam for workbench input loading, unattended passive progress, and ready-to-unload output checks.

## Start Here

1. Read `mod.rs` for the overall surface.
2. Read `jobs.rs` to understand the plan contract and registration model.
3. Then read the specific query module your planner needs most.
