# `planner` — Pure Workstation Planning Logic

All planning logic in this directory is **pure and side-effect-free**: no ECS queries, no
`Commands`, no resource mutations. Functions take context structs and return plain data. This
makes them straightforwardly unit-testable.

## Context types (`mod.rs`)

### `SettlementPlanningInput<'a>`

The top-level view into `JobsPlanningSnapshot` for a single settlement. Passed into all three
workstation systems. Key fields:

| Field              | Type                             | Purpose                                     |
| ------------------ | -------------------------------- | ------------------------------------------- |
| `settlement`       | `Entity`                         | settlement identity                         |
| `summary`          | `&SettlementStorageSummary`      | current owned/fetchable amounts             |
| `resource_targets` | `&SettlementResourceTargets`     | desired stock levels                        |
| `food_demand`      | `&FoodDemandSnapshot`            | food-specific demand breakdown              |
| `labor_priorities` | `&SettlementLaborPriorities`     | per-category priority weights               |
| `unlock_state`     | `&SettlementUnlockState`         | which recipes/features are unlocked         |
| `workstation`      | `&SettlementWorkstationSnapshot` | sorted workstations with capacity + buffers |

Call `input.labor_priority_for(category)` to get the relevant weight.

### `WorkstationPlanningContext<'a>`

Derived from `SettlementPlanningInput` via `WorkstationPlanningContext::build(...)`. Adds:

- `target_deficits: BTreeMap<ResourceId, u32>` — pre-computed per-resource positive deficits.
- `portable_routing: PortableRecipeRouting` — which recipes go portable and how many
  "opportunistic" runs are possible from citizens' current inventories.
- `labor_priority: i32` — resolved for the relevant work category.

### `RecipeDemandContext<'a>` / `PortableRoutingContext<'a>`

Narrower read-only slices used within demand collection and routing functions to limit what state
they can access.

### `WorkstationSnapshotContext<'a>`

Used by `SettlementWorkstationSnapshot::as_context` during snapshot preparation (outside this
directory).

## `demand.rs` — Recipe demand collection

### `collect_workstation_recipe_demands(recipe_catalog, building_kind, context) → Vec<WorkstationRecipeDemand>`

Returns unlocked, non-portable recipes for a workstation type that have a positive target
deficit. Sorted by coverage ratio (most deficient relative to target goes first) so the greedy
batch planner fills the biggest gaps first.

Integrates with `FoodDemandSnapshot` for food recipes: uses `recipe_coverage(recipe)` and
`recipe_runs(recipe)` to drive processing from output deficits that restore ready meals or
winter-stable stores. Owned raw inputs cap how many runs can happen now; idle processor capacity or
missing raw inputs do not create food recipe demand by themselves. Barley porridge follows the same
output-deficit path and still depends on the grain-preparation recipe unlock.

### `collect_portable_recipe_demands(...)` / `collect_opportunistic_carried_portable_demands(...)`

- **Fully portable** — recipes routed as portable-only (no workstation needed this frame).
- **Opportunistic carried** — recipes that could run at a workstation but a citizen already
  carries enough inputs to run them in the field. These reduce workstation recipe demand.

### `derive_target_deficits` (re-exported from `jobs::demand`)

```rust
pub fn derive_target_deficits(
    summary: &SettlementStorageSummary,
    resource_targets: &SettlementResourceTargets,
) -> BTreeMap<ResourceId, u32>
```

## `assignment.rs` — Greedy batch planning and work-order allocation

### Generic `greedy_batch_plan<S, P, Stop, Feasible, Consume>`

The engine behind all three batch planners. Round-robins across demands (rather than draining
one recipe before moving to the next) to spread utilisation. Stops when the state says
"no more capacity" or all demands are exhausted.

### `plan_workstation_work_orders(recipe_catalog, demands, capacity, buffers, workbenches, perf_collector, public_amounts) → WorkOrderAllocationPlan`

Allocates committed workstation runs onto free workbenches. Respects:

- matching station stock already buffered at the workstation,
- `workbench_slots` and actual free bench entities,
- `output_buffer_capacity` plus output reservations already held by existing workbenches,
- available `public_amounts` (consumed from the mutable map to avoid double allocation across
  workstations),
- stable per-recipe blocker reporting when a run cannot be committed.

Returns a `WorkOrderAllocationPlan` containing committed allocations and final blocked runs. The
main workstation input sync uses that plan to materialize workbench entities before any direct
haul-to-workbench jobs are emitted. When an `AppPerformanceCollector` is active, the planner also
records `JobsWorkstationAllocation` timing and counters for attempts, committed work orders,
blocked work orders, requested runs, and blocker categories.

### `plan_workstation_input_batches(demands, capacity, buffers, public_amounts) → WorkstationInputBatchPlan`

Determines how many units of each recipe input would need to be hauled into workstation station
stock if the runtime were still limited to station-stock-owned execution. Respects:

- What is already in the workstation's station stock.
- Remaining `input_buffer_capacity`.
- Remaining `output_buffer_capacity` (don't stage inputs if output buffer is full).
- Available `public_amounts` (consumed from the mutable map to avoid double allocation across
  workstations).

Returns a `WorkstationInputBatchPlan` queried via `plan.amount_for(recipe, resource)`.
The main workstation input sync no longer uses this to materialize live jobs; it survives as a pure
helper for public-storage demand projection (`storage.rs`) and focused tests that still need the
generic-buffer feasibility model.

### `plan_recipe_execution_batches(demands, capacity, buffers, available_slots) → RecipeExecutionBatchPlan`

Determines how many worker slots to open per recipe. Respects:

- Buffered inputs (how many full runs are already staged).
- `output_buffer_capacity` (don't start runs that would overflow outputs).
- `available_slots` (remaining free worker slots on the workstation).

Returns a `RecipeExecutionBatchPlan` queried via `plan.runs_for(recipe)`.
The live workstation execution sync now opens jobs directly from ready workbenches instead of
deriving execution slots from buffered inputs alone, so this planner is mainly useful for tests and
legacy demand-pressure checks.

### `plan_portable_recipe_execution_batches(demands, portable_workers)`

Simpler planner for portable recipes: assigns batch runs to the count of available portable
workers, capped by `remaining_runs` on each demand.

## `routing.rs` — Portable recipe routing

### `portable_recipe_routing(recipe_catalog, citizens, context) → PortableRecipeRouting`

Classifies every unlocked portable recipe as one of:

- **Fully portable** — either the settlement has no workstation for this recipe, or the target
  deficit is small enough (`PORTABLE_RECIPE_SMALL_DEFICIT_THRESHOLD`) that it is not worth
  occupying a workstation slot.
- **Opportunistic carried** — the recipe needs a workstation for large deficits but some
  citizens currently carry enough inputs to run it en route.

Scans `citizens: &[CitizenPortableRow]` (alive, recipe-capable, belonging to the settlement);
for each, walks recipe demands and greedily consumes their carried inventory using
`portable_recipe_runs_supported_by_inventory`.

Returns `PortableRecipeRouting` which exposes:

```rust
routing.is_fully_portable(recipe)           // → bool
routing.opportunistic_carried_runs(recipe)  // → u32
```

These are consumed by demand collection to subtract already-covered runs from workstation demand.

## `test_harness.rs`

Test-only helpers (compiled only under `#[cfg(test)]`):

| Helper                                   | Returns                     | Purpose                           |
| ---------------------------------------- | --------------------------- | --------------------------------- |
| `recipe_demand(recipe, deficit, runs)`   | `WorkstationRecipeDemand`   | quick demand stub                 |
| `summary_with(entries)`                  | `SettlementStorageSummary`  | build summary from slice          |
| `pooled_amounts_with(entries)`           | `BTreeMap<ResourceId, u32>` | build pooled amounts              |
| `targets_with(reserve_days, entries)`    | `SettlementResourceTargets` | build targets with defaults       |
| `primitive_crafting_unlocks()`           | `SettlementUnlockState`     | apply `PRIMITIVE_CRAFTING` unlock |
| `capacity(slots, input_cap, output_cap)` | `WorkstationCapacity`       | build capacity struct             |

Also exported: `TestSettlementPlanningInputBuilder` for constructing full `SettlementPlanningInput`
values in tests without an ECS world.

## Testing guidance

- All functions in `demand.rs`, `assignment.rs`, and `routing.rs` can be tested directly by
  passing plain structs — no app or world needed.
- Use `test_harness.rs` helpers to avoid hand-constructing large context structs.
- See `../tests/crafting_inputs.rs`, `crafting_execution.rs`, and `portable.rs` for higher-level
  integration tests that run the full sync systems.
