# `desired` — Desired-State Job Definitions

This module defines the _desired state_ for every job family: the pure data structures that
describe what jobs _should_ exist this frame. No ECS mutations happen here. These types are
consumed by the sync systems in sibling modules and passed to [`reconcile/`](../reconcile/README.md)
to produce actual ECS changes.

## Core traits and macros (`mod.rs`)

### `DesiredJob` trait

```rust
pub trait DesiredJob: Ord + Eq + Clone {
    type Identity: Ord + Hash + Eq;
}
```

Every job family has a `Desired*Job` struct and an `*Identity` key type. `Ord + Eq` on the
desired struct is derived via the identity (two desired jobs with the same identity are considered
the same job). The identity is used as the `HashMap` key in reconciliation.

### `define_desired_job!` macro

Eliminates boilerplate for every job family. A single invocation generates:

- The `Desired*Job` struct with `#[derive(Clone)]`.
- The `*Identity` struct with the specified fields + auto-generated `Ord`/`PartialOrd`.
- An `identity(&self) -> *Identity` method on the desired struct.
- `DesiredJob` impl, `Ord`/`PartialOrd`/`Eq`/`PartialEq` impls comparing through identity.

Field kinds in the identity block (`entity`, `resource`, `recipe`, `ord`) control how the
`impl_identity_ord!` macro generates comparison logic (using `.index()` for entities, `.0` for
resources, etc.).

### `DesiredJobCore`

Shared fields present on every desired job:

```rust
pub struct DesiredJobCore {
    pub settlement: Entity,
    pub labor_priority: i32,
    pub priority_deficit: u32,   // used to compute job queue priority
}
```

Construct with `DesiredJobCore::new(settlement, labor_priority, deficit)`.

## Job families

### Gathering (`gathering.rs`)

**`DesiredHarvestJob`** — harvest a resource from a specific node.

| Identity field | Meaning             |
| -------------- | ------------------- |
| `settlement`   | owning settlement   |
| `source`       | harvest-node entity |
| `resource`     | what to collect     |

Family: `HarvestJobFamily` implements `NonTransferJobFamilyDescriptor`.  
Payload: `JobResourceAmount { resource, amount }` attached to the job entity.

---

**`DesiredHuntJob`** — assign a worker to hunt a specific prey animal.

| Identity field | Meaning              |
| -------------- | -------------------- |
| `settlement`   | owning settlement    |
| `prey`         | fauna entity to hunt |

Family: `HuntJobFamily` implements `NonTransferJobFamilyDescriptor`.  
Payload: `JobWorkAmount` (ticks to complete the kill) + `JobResourceAmount`.

### Farming (`field.rs`)

**`DesiredFieldWorkJob`** — work one cultivated field cell through one seasonal step.

| Identity field | Meaning                                 |
| -------------- | --------------------------------------- |
| `settlement`   | owning settlement                       |
| `field`        | cultivated field entity                 |
| `cell`         | target cell within the field            |
| `step`         | plowing, sowing, tending, or harvesting |

Family: `FieldWorkJobFamily` implements `NonTransferJobFamilyDescriptor`.
Payload: `JobWorkAmount` + `FieldWorkStep` + `FieldWorkCell`, so reconciliation keeps distinct
field cells and steps from collapsing into one public job. Session planners may still claim
multiple compatible field-work jobs into one bounded activity plan.

### Storage (`storage.rs`)

**`DesiredPublicStorageHaulJob`** — move resources from an in-transit or tagged entity to public
storage.

| Identity field | Meaning                      |
| -------------- | ---------------------------- |
| `settlement`   | owning settlement            |
| `source`       | entity holding the resources |
| `resource`     | which resource to haul       |

Family: `PublicStorageHaulJobFamily` implements `TransferJobFamilyDescriptor`.  
Extra components: none.

### Construction (`construction.rs`)

**`DesiredConstructionSupplyJob`** — haul a material from public storage to a construction site.

| Identity field | Meaning                  |
| -------------- | ------------------------ |
| `settlement`   | owning settlement        |
| `destination`  | construction-site entity |
| `resource`     | material to deliver      |

Family: `ConstructionSupplyJobFamily` implements `TransferJobFamilyDescriptor`.

---

**`DesiredConstructionWorkJob`** — a builder occupies one slot at a construction site.

| Identity field | Meaning                           |
| -------------- | --------------------------------- |
| `settlement`   | owning settlement                 |
| `site`         | construction-site entity          |
| `slot`         | u8 slot index (gates concurrency) |

Family: `ConstructionWorkJobFamily` implements `NonTransferJobFamilyDescriptor`.  
Payload: `JobWorkAmount` (remaining construction ticks) + `JobSlotIndex`.

### Workstations (`workstation.rs`)

**`DesiredWorkstationInputJob`** — haul either committed workbench inputs or optional station-stock
replenishment from public storage into workstation-owned storage.

| Identity field | Meaning                                                        |
| -------------- | -------------------------------------------------------------- |
| `settlement`   | owning settlement                                              |
| `input_target` | destination entity: workstation for station stock or workbench |
| `recipe`       | recipe label anchor for the haul                               |
| `resource`     | specific ingredient                                            |

Family: `WorkstationInputJobFamily` implements `TransferJobFamilyDescriptor`.  
`JobWorkstationInputPurpose` distinguishes direct workbench input hauling from lower-priority
station-stock replenishment.  
Identity invariant: direct workbench jobs key `workstation` and `input_target` to the workbench
entity so reconcile can update one committed run without collapsing it into another workbench or
into generic station-stock hauling. Station-stock jobs use the parent workstation entity for both.

---

**`DesiredRecipeExecutionJob`** — a worker slot running a recipe, either at a workstation or
portably.

| Identity field | Meaning                                                                    |
| -------------- | -------------------------------------------------------------------------- |
| `settlement`   | owning settlement                                                          |
| `execution`    | `RecipeExecutionJobIdentity::Workstation(entity)` or `Portable(Option<e>)` |
| `recipe`       | recipe to execute                                                          |
| `slot`         | slot index                                                                 |

Constructed via `DesiredRecipeExecutionJob::workstation(...)` or `::portable(...)`.  
Workstation execution jobs keep the parent workstation as their runtime source while persisting the
committed workbench in payload so reconciliation can track the exact work order across refreshes.
Blocked workstation execution jobs may temporarily fall back to the parent workstation identity when
no ready workbench exists yet, which lets the HUD keep one stable blocker row for that workstation
and recipe until a committed workbench appears.  
Optional metadata set via `.with_workstation_metadata(name, kind)`.  
Family: `RecipeExecutionJobFamily` implements `NonTransferJobFamilyDescriptor`.  
Payload: `JobWorkAmount`, `JobSlotIndex`, `JobRecipe`, `JobRecipeExecutionContext`,
`JobWorkbenchTarget` for workstation runs,
optionally `JobAssignedWorker` for portable.

For workstation runs, `JobRecipeExecutionPhase` carries the concrete execution phase:

- `Attended` — the worker claims a `Ready` attended workbench for the full recipe duration.
- `UnattendedStart` — the worker performs short load/start labor on a `Ready` unattended workbench,
  consumes committed inputs, and leaves once the slot enters passive processing.
- `UnattendedUnload` — the worker returns to a `ReadyToUnload` unattended workbench and unloads the
  completed slot outputs into the workstation output buffer.

---

**`DesiredWorkstationOutputJob`** — haul finished goods from a workstation output buffer to
public storage.

| Identity field | Meaning                   |
| -------------- | ------------------------- |
| `settlement`   | owning settlement         |
| `workstation`  | source workstation entity |
| `resource`     | finished good             |

Family: `WorkstationOutputJobFamily` implements `TransferJobFamilyDescriptor`.

This family only covers restricted output-buffer haul-out. Unattended completed-slot outputs stay on
the workbench itself until `DesiredRecipeExecutionJob` with phase `UnattendedUnload` transfers them
into that output buffer.

## Important invariant

Identity-based equality is intentional: if two frames produce a desired job with the same
identity but different amounts or names, reconciliation updates the existing ECS entity in place
rather than replacing it. This keeps worker assignments stable and is especially important for
workbench-targeted hauling and execution jobs, where one workstation may host multiple concurrent
committed runs.
