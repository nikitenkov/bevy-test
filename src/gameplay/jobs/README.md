# `jobs` — Job Planning Pipeline

This module maintains a live set of ECS job entities that workers can claim. The shared planning
cache and every authoritative job-family reconciliation step now run on fixed simulation cadence.
`Update` only keeps a small bootstrap boundary so the planning cache exists before the first fixed
step. Nothing in this module executes work — it only declares and reconciles the desired job set.

The default contract remains one explicit public job claim per worker. The accepted narrow
exception is a bounded work session for opt-in job families: one worker activity plan may
temporarily own a small homogeneous set of compatible job entities when policy, route locality,
reservations, needs, and fairness allow it. Field-cell work is the first supported family, and
each session member still completes as its own job after its authoritative mutation succeeds.

For the first field-work family:

- plowing and tending sessions batch a short local run behind one tool round trip,
- sowing sessions reserve the total session seed up front, may use carried seed first, and may
  split the remainder across multiple public storages without touching food-protected grain,
- harvest sessions batch only the cells whose output and follow-up tool return fit within reserved
  public-storage capacity.

## Plugin: `JobsPlugin`

Registers the fixed-owned refresh pipeline for planning-cache, demand, transfer, and work-facing
job reconciliation, plus a small `Update` bootstrap boundary for first-frame cache initialization.

### Execution order

Planning-cache ownership:

| Schedule      | Set                                            | Systems                                                                                                                                                    | What it does                                                                           |
| ------------- | ---------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| `FixedUpdate` | `JobsFixedSet::ClaimConsistencyRepair`         | `repair_job_claim_consistency`                                                                                                                             | Repairs claimant-free or stale claims after settlement simulation and before AI decide |
| `Update`      | `JobsPhase::PlanningSnapshot`                  | `initialize_jobs_planning_snapshot_if_empty`                                                                                                               | Bootstraps the cache on the first jobs planning boundary                               |
| `FixedUpdate` | `JobsFixedSet::PlanningCacheRefresh`           | `sync_dirty_jobs_planning_input_cache`, `refresh_dirty_jobs_planning_snapshot`                                                                             | Syncs dirty settlement planning inputs, then refreshes only changed snapshots          |
| `FixedUpdate` | `JobsFixedSet::GatheringDemandDirtying`        | `mark_dirty_gathering_demand_from_world_changes`                                                                                                           | Propagates authored/simulation changes into gathering-family dirtiness                 |
| `FixedUpdate` | `JobsFixedSet::HarvestRefresh`                 | `sync_harvest_jobs`                                                                                                                                        | Reconciles harvest jobs for dirty settlements                                          |
| `FixedUpdate` | `JobsFixedSet::HuntRefresh`                    | `sync_hunt_jobs`                                                                                                                                           | Reconciles hunt jobs for dirty settlements                                             |
| `FixedUpdate` | `JobsFixedSet::ForestryRefresh`                | `sync_forestry_jobs`                                                                                                                                       | Reconciles forestry jobs for dirty settlements                                         |
| `FixedUpdate` | `JobsFixedSet::FieldWorkRefresh`               | `mark_dirty_field_work_settlements_from_live_job_divergence`, `cancel_stale_field_work_jobs`, `sync_field_work_jobs`, `clear_dirty_field_work_settlements` | Backstops live-job drift, reconciles per-cell field-work jobs, then clears the lane    |
| `FixedUpdate` | `JobsFixedSet::TransferPlanningDirtying`       | `mark_dirty_transfer_planning_from_haul_source_changes`                                                                                                    | Propagates haul-source changes into transfer-family dirtiness                          |
| `FixedUpdate` | `JobsFixedSet::PublicStorageHaulRefresh`       | `sync_public_storage_haul_jobs`                                                                                                                            | Reconciles public-storage haul jobs for dirty settlements                              |
| `FixedUpdate` | `JobsFixedSet::ConstructionSupplyRefresh`      | `sync_construction_supply_jobs`                                                                                                                            | Reconciles construction-supply jobs for dirty settlements                              |
| `FixedUpdate` | `JobsFixedSet::WorkstationInputRefresh`        | `sync_workstation_input_jobs`                                                                                                                              | Reconciles workstation-input jobs for dirty settlements                                |
| `FixedUpdate` | `JobsFixedSet::ConstructionWorkRefresh`        | `cancel_promoted_site_construction_jobs`, `sync_construction_work_jobs`                                                                                    | Reconciles construction work jobs for dirty settlements                                |
| `FixedUpdate` | `JobsFixedSet::RecipeExecutionRefresh`         | `sync_recipe_execution_jobs`                                                                                                                               | Reconciles recipe-execution jobs for dirty settlements                                 |
| `FixedUpdate` | `JobsFixedSet::WorkstationOutputRefresh`       | `sync_workstation_output_jobs`                                                                                                                             | Reconciles workstation-output jobs for dirty settlements                               |
| `FixedUpdate` | `JobsFixedSet::ClaimConsistencyRepairFollowup` | `repair_job_claim_consistency`                                                                                                                             | Re-runs claim repair after the jobs refresh chain so late drift cannot survive         |

## Key shared types (defined in `mod.rs`)

### `JobKind` (Component)

Enum tag on every job entity. Values map to a `WorkCategory` for labour-priority lookups:

| `JobKind`                                                                     | `WorkCategory` |
| ----------------------------------------------------------------------------- | -------------- |
| `Harvest`, `Hunt`                                                             | `Gathering`    |
| `ForestryWork`                                                                | `Forestry`     |
| `FieldWork`                                                                   | `Farming`      |
| `HaulToPublicStorage`                                                         | `Hauling`      |
| `HaulToConstruction`, `ConstructionWork`                                      | `Construction` |
| `HaulToWorkstationInput`, `RecipeExecution`, `HaulWorkstationOutputToStorage` | `Processing`   |

### `JobLifecycle` (Component)

State machine on every job entity:

```
Open → Claimed → Completed / Cancelled
           ↓         ↑
        Blocked → Open
        Suspended → Open / Cancelled
```

Terminal states (`Completed`, `Cancelled`) reopen or expire on the next planning frame.

An active public claim exists exactly when `JobLifecycle == Claimed` and the job carries
`ClaimedByWorker`. `Blocked`, `Suspended`, `Completed`, and `Cancelled` jobs must not retain
`ClaimedByWorker`, and `JobAssignedWorker` remains a separate job-family assignment constraint.
Use `claim_job_with_worker` to create active public claims and `release_job_claim` / `cancel_job` to
clear them so production code updates lifecycle, `ClaimedByWorker`, blockers, and planner-family
dirtying through one shared mutation path.

### `JobEndpoint`

```rust
enum JobEndpoint {
    None,
    Entity(Entity),
    AnyPublicStorage,
}
```

Used in `JobSource` and `JobDestination` components. `AnyPublicStorage` lets the AI pick any
eligible storage in the settlement rather than a pinned entity.

### `JobsPlanningSnapshot` / `SettlementJobsPlanningSnapshot` (Resource)

A simulation-owned snapshot consumed by all sync systems. The cache is bootstrapped once on the
first planning boundary and then refreshed in fixed simulation time for dirty settlements so render
cadence no longer controls planning-input freshness. Contains:

- `SettlementStorageSummary`, `SettlementResourceTargets`, `FoodDemandSnapshot`
- `SettlementLaborPriorities`, `SettlementUnlockState`
- `public_amounts`, `outstanding_construction`, `construction_sites`
- `SeedDemandSnapshot`, `SettlementFieldWorkSnapshot`
- `SettlementWorkstationSnapshot` (sorted workstations with capacity and buffer state)

Call `planning.for_settlement(entity)` to get a `SettlementPlanningInput<'_>` view.

The runtime path first syncs a `JobsPlanningInputCache` entry per dirty settlement from
`SettlementMembers`, `SettlementStorageMembers`, and settlement-local ECS queries. When a dirty
settlement can provably reuse its construction or workstation fragments, the cache refresh keeps
those rows in place instead of recollecting and cloning them through a throwaway entry rebuild. It
then rebuilds the derived `SettlementJobsPlanningSnapshot` for dirty settlements and skips snapshot
writes and downstream job-family invalidation when the rebuilt entry is identical to the previous
one.

### Field-work planning contract

Field-work planning is authoritative from per-cell farming state through live job reconciliation:

1. `sync_dirty_jobs_planning_input_cache` collects `SettlementFieldSeedPlanningData`, including one
   cached work row per field cell sorted by `(field, target_cell)`.
2. `refresh_dirty_jobs_planning_snapshot` derives `SettlementFieldWorkSnapshot.rows` from those
   cached rows with the same per-cell identity and order. `source_cell_count` records the full
   source cell set before actionability filtering so diagnostics can detect dropped or corrupted
   rows.
3. Planning deltas fan into `DirtySettlementJobFamilies::FieldWork`.
4. `JobsFixedSet::FieldWorkRefresh` first marks settlements dirty when live field-work jobs drift
   from the snapshot, then cancels stale jobs, syncs desired jobs, and clears the family once live
   jobs match the authoritative snapshot again.

The snapshot row identity is the field cell. `next_step` is derived payload for that cell and must
update in place when farming advances from plowing to sowing or tending. Live `FieldWork` job
identity is stronger: `(settlement, field, cell, step)`, because the reconcile layer owns one job
entity per actionable cell-step pair.

Noop skips are an optimization only. They are safe only when both the authoritative snapshot and
the live field-work jobs already match the latest cached per-cell state. If either the stored
snapshot or the live jobs drift, the next fixed refresh repairs them without waiting for unrelated
settlement changes.

For debugging missing farming work, start with the farming HUD summary line
(`Planning: <source cells>, <ready>, <blocked>, <dirty/clean>, live jobs <aligned/drifted>`) from
`read_model::hud`, then inspect the field view planning rows (`Snapshot Rows`, `Settlement Dirty`,
`Live Jobs Match`) from `read_model::inspection`.

### Optional payload components

Attached to specific job kinds as needed:

| Component                   | Used by                                                 |
| --------------------------- | ------------------------------------------------------- |
| `JobResourceAmount`         | Harvest, Hunt, all haul jobs                            |
| `JobWorkAmount`             | Hunt, ConstructionWork, RecipeExecution                 |
| `JobSlotIndex`              | ConstructionWork, RecipeExecution (builder/worker slot) |
| `JobRecipe`                 | WorkstationInput, RecipeExecution                       |
| `JobRecipeExecutionContext` | RecipeExecution                                         |
| `FieldWorkStep`             | FieldWork                                               |
| `JobAssignedWorker`         | Portable RecipeExecution                                |

### Worker relationship

- `ClaimedByWorker(Entity)` — relationship component on a job pointing to its active worker claim.
- `ClaimedSettlementJobs` — relationship-target on a worker listing its claimed jobs; Bevy
  maintains it from `ClaimedByWorker`, so runtime code must not mutate it directly.

Single-job claiming remains the fallback for every family that does not opt into sessions.

Sessions are execution groupings, not hidden aggregate jobs. Recovery still reasons per member:
completed jobs stay completed, the current failing member may block or suspend, and untouched later
members reopen once the worker releases its session claims.

## Sub-module layout

| Path                                      | Role                                                                      |
| ----------------------------------------- | ------------------------------------------------------------------------- |
| [`desired/`](desired/README.md)           | Pure data: desired-state structs and job-family trait definitions         |
| [`gathering/`](gathering/README.md)       | Systems + demand logic for harvest and hunt jobs                          |
| [`reconcile/`](reconcile/README.md)       | Generic ECS reconciliation engine (create/update/cancel jobs)             |
| [`workstations/`](workstations/README.md) | Systems for workstation input, execution, and output jobs                 |
| `demand.rs`                               | Shared demand types, `FoodDemandSnapshot`, and target deficit utilities   |
| `storage.rs`                              | `sync_public_storage_haul_jobs` system                                    |
| `construction.rs`                         | `sync_construction_supply_jobs` and `sync_construction_work_jobs` systems |
| [`tests/`](tests/README.md)               | Integration tests for the full pipeline                                   |

## `demand.rs`

Provides `FoodDemandSnapshot` — the planning seam that is migrating from the legacy
fresh/preserved/emergency buckets toward the shared food-security contract:

- fetchable ready meals answer "what can citizens eat now through public storage?",
- stranded ready meals answer "what directly edible meals already exist in workstation output
  buffers but still need an explicit output-source path?",
- pending ready-to-unload meals answer "what edible output is finished but still behind the unload
  boundary?",
- stable winter stores answer "what is already a reliable reserve?",
- convertible food potential answers "what stable stock could become meals if the chain is valid?",
- emergency food answers "what prevents starvation after normal meals run out?",
- protected dual-use stock answers "what food-capable stock is withheld for sowing or other claims?"

Current snapshot fields still expose compatibility-era fresh/preserved/emergency numbers plus
recipe coverage maps, but new work should preserve the distinct access and food-security questions
above instead of reusing one bucket for several meanings.

The canonical aggregate input for those counters is
`src/gameplay/settlement/resources.rs::food_availability_projection`. Job demand, growth, read-model
diagnostics, HUD/inspection views, and autonomy reporting should share that projection instead of
reconstructing "owned food" separately in each layer.

### Food priority contract

When this module turns planning demand into public jobs, keep the ordering contract explicit:

- labor priority is the player's broad category preference,
- urgency is the current food-work state such as immediate access, pipeline unblocker, normal work,
  or reserve/backlog work,
- target deficit compares jobs only inside one comparable category/urgency bucket,
- distance is only a local tie-breaker after that bucket is chosen.

For food specifically, raw ingredients such as `raw_fish`, `raw_meat`, and `barley_grain` are not
ready food. If the settlement has no ready meals but does own viable convertible ingredients, this
module should describe urgent pipeline work before asking for more raw procurement for the same
pressure. Edible output stranded in workstation output is likewise immediate-access work. Demand-
directed direct delivery remains a later routing optimization and should not be baked into this base
priority contract.

The intended food-stage ordering is:

1. unload or haul already-produced ready meals so hunger can claim them,
2. haul inputs and execute viable recipe steps from already-owned stock,
3. only then expand fresh raw procurement for any uncovered remaining pressure.

Examples should stay explicit in this module:

- `raw_fish` in storage with no ready meals means urgent campfire input/execution work, not "hunger is solved",
- `barley_sheaf` first creates portable threshing pressure, then campfire porridge pressure once grain exists,
- full output buffers or full public storage are blocker states to surface, not reasons to open misleading extra input work.

Also owns the shared sink-aware resource demand vocabulary: `ResourceSink`, `SinkAwareDemand`, and
`SinkAwareDemandMap`. The map preserves destination identity for each resource deficit so job
families can decide how to satisfy public-stock and construction needs without depending on the
harvest module.

Also exports `derive_target_deficits(summary, resource_targets) → BTreeMap<ResourceId, u32>`,
which is re-exported into `workstations::planner` and used everywhere deficits are needed.

## `storage.rs`

Single system: `sync_public_storage_haul_jobs`.

Scans all entities with `StorageAccess` belonging to settlements that have a public-storage
building. For any entity whose inventory should be centralised (in-transit or explicitly marked
with `NeedsPublicStorageHauling`), classifies each `(settlement, source, resource)` row through the
shared demand layer before emitting `DesiredPublicStorageHaulJob` entries. Demanded piles get the
stronger priority path; surplus recovery still falls back to lower-priority cleanup work. The
`SuppressPublicStorageHaulJobs` marker component opts an entity out. For food, this remains the path
that makes restricted or carried stock broadly fetchable even though hunger can directly consume a
smaller source set such as carried meals or eligible workstation-output meals.

## `construction.rs`

Two systems for construction sites:

**`sync_construction_supply_jobs`** — checks each site's outstanding material shortfall against
the settlement's pooled public amounts, emits `DesiredConstructionSupplyJob` (one per resource
per site). Allocates greedily from `public_amounts` so the same stock is not double-counted
across sites.

**`sync_construction_work_jobs`** — uses `ConstructionSiteLifecycle` to determine available
builder slots at each `Supplied` or `UnderConstruction` site, emits `DesiredConstructionWorkJob`
(one per slot). Work jobs are only created once materials are fully staged.

## How to add a new job type

1. Add a variant to `JobKind` and map it to a `WorkCategory` in `work_category()`.
2. Define `Desired*Job` + `*Identity` in `desired/` using the `define_desired_job!` macro.
3. Implement `JobFamilyDescriptor` + either `TransferJobFamilyDescriptor` or `NonTransferJobFamilyDescriptor`.
4. Write a sync system that builds the desired-jobs map and calls the appropriate
   `sync_*_job_family` function from `reconcile/`.
5. Register the system in `JobsPlugin::build` at the correct `JobsPhase`.
6. Add integration tests under `tests/`.
