# `workstations` — Workstation Job Systems

Three systems manage the implemented workstation lifecycle: materializing committed work orders,
hauling exact or optional inputs, executing ready workbenches, and hauling finished outputs.
They all reconcile from the fixed dirty-settlement refresh chain: transfer dirtiness is derived in
`JobsFixedSet::TransferPlanningDirtying`, workstation inputs run in
`JobsFixedSet::WorkstationInputRefresh`, recipe execution runs in
`JobsFixedSet::RecipeExecutionRefresh`, and output recovery runs in
`JobsFixedSet::WorkstationOutputRefresh`.

## Target storage contract

This area now uses a split storage contract:

- `station stock`: bounded pre-staged restricted storage for useful materials,
- `workbench` / `work order`: committed exact-input storage for one recipe run,
- `ready workbench`: a work order with all inputs committed and output capacity reserved,
- `in-progress workbench`: a ready workbench currently claimed by recipe execution,
- `output buffer`: restricted storage for finished goods waiting for haul-out.

Station stock may help satisfy a work order, but it is not recipe ownership. Planner and reconcile
logic must not treat future recipe consumption as free generic input capacity unless a work order
already owns that capacity transition and the matching output capacity reservation.

## Systems

### `input.rs` — `sync_workstation_input_jobs`

Phase: `JobsFixedSet::WorkstationInputRefresh`

For each settlement's workstations:

1. Calls `collect_workstation_recipe_demands` to find recipes with positive target deficits.
2. Preserves any still-valid assigned workbenches so existing committed runs keep stable identities.
3. Calls `plan_workstation_work_orders` to allocate new work orders, consuming matching station
   stock, public inputs, free workbench slots, and output capacity.
4. Materializes the desired work orders with `reconcile_workstation_work_orders`, including moving
   committed station stock from the generic station buffer into the target workbench.
5. Emits direct-to-workbench `DesiredWorkstationInputJob`s for exact remaining recipe inputs with
   `JobWorkstationInputPurpose::WorkbenchInput`.
6. Separately calls `plan_station_stock_replenishment` for still-uncommitted demand and emits lower
   priority station-stock `DesiredWorkstationInputJob`s with
   `JobWorkstationInputPurpose::StationStock`.
7. Delegates to `sync_transfer_job_family::<WorkstationInputJobFamily>`.

Tracks a mutable `public_amounts` clone per settlement so that ingredients allocated to one
workstation or work order are not double-counted for another.

### `execution.rs` — `sync_recipe_execution_jobs`

Phase: `JobsFixedSet::RecipeExecutionRefresh`

For each settlement:

1. Builds a `WorkstationPlanningContext` (includes portable routing and target deficits).
2. **Workstation jobs** — for each workstation with available worker slots, opens one
   `DesiredRecipeExecutionJob` per ready workbench whose assigned recipe still matches current
   demand. When no ready workbench exists, the system may still emit a blocked workstation execution
   job so diagnostics can explain `MissingWorkbenchInputs`, `NoReadyWorkbench`,
   `NoExecutionSlots`, or `OutputBlocked`.
3. **Portable jobs** — if public storage exists, calls portable demand collection and
   `plan_portable_recipe_execution_batches` to assign batch runs to available workers; emits
   `DesiredRecipeExecutionJob` with `RecipeExecutionContext::Portable` and optionally an
   `assigned_worker`.
4. Delegates to `sync_non_transfer_job_family::<RecipeExecutionJobFamily>`.

### `output.rs` — `sync_workstation_output_jobs`

Phase: `JobsFixedSet::WorkstationOutputRefresh`

Scans every workstation's output buffer in the settlement. For each non-empty `(workstation,
resource)` pair, emits a `DesiredWorkstationOutputJob` (haul to any public storage). Skips
settlements without public storage entirely. Delegates to
`sync_transfer_job_family::<WorkstationOutputJobFamily>`.

The output buffer still stays restricted storage even when it holds directly edible food. Hunger may
claim already-unloaded edible meals from that buffer through a typed workstation-output reservation
path, but that does not make the buffer public storage and it does not remove the need for haul-out
jobs. Output hauling is still what makes those meals broadly fetchable, unblocks future recipe runs,
and resolves storage-full output deadlocks.

## `mod.rs`

Only re-exports the four sub-modules (`execution`, `input`, `output`, `planner`) as public. No
logic.

## Sub-modules

| Module                          | Role                                                                                        |
| ------------------------------- | ------------------------------------------------------------------------------------------- |
| [`planner/`](planner/README.md) | Pure, side-effect-free planning logic (demand collection, batch planning, portable routing) |

## Data flow diagram

```
JobsPlanningSnapshot
    └── SettlementWorkstationSnapshot
            └── SortedWorkstation (workstation entity, capacity, buffers)
                    │
                    ├── input.rs ──► Desired work orders ──► workbench materialization
                    │            └► DesiredWorkstationInputJob ──► reconcile ──► ECS job entity
                    │               (haul exact workbench inputs or optional station stock)
                    │
                    ├── execution.rs ► DesiredRecipeExecutionJob  ──► reconcile ──► ECS job entity
                    │                 (worker executes one ready workbench or portable run)
                    │
                    └── output.rs ──► DesiredWorkstationOutputJob ──► reconcile ──► ECS job entity
                                      (haul finished goods out)
```

## Expectations for calling code

- `JobsPlanningSnapshot` must be fully populated before any of these systems run. The ordering
  in `JobsPlugin` guarantees this via the fixed refresh chain.
- `RecipeCatalog` may be absent early in a game load; all three systems fall back to loading
  from asset files via `RecipeCatalog::load_from_assets` rather than panicking.
- Workstation capacity (`worker_slots`, `workbench_slots`, `input_buffer_capacity`,
  `output_buffer_capacity`) is sourced from the snapshot; it is not re-queried during the sync.
