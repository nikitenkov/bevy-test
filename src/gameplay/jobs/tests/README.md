# `tests` — Job Pipeline Integration Tests

Integration tests for the full jobs planning pipeline. Each test runs real Bevy systems inside
a minimal app and asserts on the resulting ECS job entities.

## App builders (`mod.rs`)

| Builder                    | Plugins included                                                    |
| -------------------------- | ------------------------------------------------------------------- |
| `jobs_test_app()`          | `SettlementPlugin`, `EconomyPlugin`, `JobsPlugin`                   |
| `crafting_jobs_test_app()` | above + `ConstructionPlugin`, `CraftingPlugin`, `ProgressionPlugin` |

Convenience scenario builders:

| Function                         | Returns                                            | Pre-wired state                               |
| -------------------------------- | -------------------------------------------------- | --------------------------------------------- |
| `public_storage_haul_test_app()` | `(App, settlement, storage)`                       | One settlement + one public storage           |
| `workstation_job_test_app()`     | `(App, settlement, stash, campfire, crafters_hut)` | Settlement + starter stash + two workstations |

**Running one planning refresh:** call `run_jobs_update(&mut app)`, which seeds the fixed-owned
planning runtimes used by jobs tests and then runs one `Update` tick for any frame-bridge work.

**Helper:** `add_inventory_resource(inventory, resource, amount)` — adds resources to an
inventory with default game-time metadata.

## Test modules

### `basics.rs`

Core lifecycle invariants:

- Jobs are spawned when demand appears.
- Jobs are cancelled when demand disappears.
- Claimed jobs are not cancelled mid-frame.
- `JobLifecycle` transitions (`Open → Claimed → Completed → Open`) behave correctly.

### `harvest.rs`

Harvest job sync:

- Jobs are created for each reachable node with a resource deficit.
- Blocked nodes are excluded.
- Node capacity caps job amounts.
- Jobs disappear when the deficit is satisfied.

### `hunting.rs`

Hunt job sync:

- Jobs are created for each huntable, alive, reachable prey animal.
- Non-huntable species are excluded.
- Jobs disappear when food demand is met.

### `storage.rs`

Public-storage haul job sync:

- Jobs are created for in-transit inventory at non-storage entities.
- `SuppressPublicStorageHaulJobs` prevents job creation.
- No jobs are created when public storage is absent.

### `construction.rs`

Construction supply and work jobs:

- Supply jobs appear exactly when a site has outstanding material needs and public stock is
  available.
- Supply jobs account for available stock and don't over-allocate.
- Work jobs appear once a site transitions to `Supplied`/`UnderConstruction`.
- Work jobs respect the `active_builder_limit`.

### `crafting_inputs.rs`

Workstation input batch planning integration:

- Input haul jobs appear for unlocked recipes with deficits.
- Already-buffered inputs reduce haul amounts.
- Jobs disappear once buffers are full.
- Multiple workstations do not over-allocate from the same public stock.

### `crafting_execution.rs`

Recipe execution job planning:

- Execution jobs appear for unlocked recipes with deficits and staged inputs.
- One job per available worker slot.
- Jobs disappear once deficits are satisfied.
- Locked recipes produce no jobs.

### `portable.rs`

Portable recipe routing and execution:

- Recipes route as fully portable when no workstation exists or deficit is small.
- Citizens with sufficient carried inventory get opportunistic portable execution jobs assigned.
- Portable jobs respect `has_public_storage` gate.

## Fixture utilities

The tests use helpers from `gameplay::testing::fixtures`:

- `SettlementFixtureBuilder` — ergonomic builder for settlements, storage, workstations,
  citizens, and resource nodes.
- `NavigationGridBuilder` — constructs a `NavigationGrid` for reachability checks.
- `OwnershipGraphBuilder` — wires up building ownership for workstation association.

And from `gameplay::testing::runtime`:

- `GameplayStepDriver` — drives `Update` schedule steps.
- `bootstrapped_gameplay_app` — full-stack app including map bootstrap.
- `ScheduledAppBuilder` — lower-level builder used by the job-specific app factories here.

## Adding a new test

1. Pick or create the appropriate scenario app (`jobs_test_app`, `crafting_jobs_test_app`, or a
   new scenario builder in `mod.rs`).
2. Spawn or configure the entities that drive the demand (node, construction site, workstation,
   inventory, etc.).
3. Call `run_jobs_update(&mut app)` or explicitly drive `run_update_step` plus `run_fixed_steps`
   when the test needs to prove fixed-owned cadence.
4. Query the world for job entities with the expected `JobKind` and components, and assert on
   their count, amounts, or lifecycle state.
