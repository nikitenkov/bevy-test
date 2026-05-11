# `reconcile` — Generic Job Reconciliation Engine

Given a `HashMap<Key, DesiredJob>` computed by a planning system and a Bevy query over existing
job entities, this module closes the gap:

- **Updates** stale fields on existing jobs whose identity is still desired.
- **Cancels** existing jobs that are no longer desired.
- **Spawns** newly desired jobs that have no existing counterpart.

No job planners call `commands.spawn` or `commands.entity(...).insert(...)` directly; they all
go through this module.

## Core function: `sync_job_family`

```rust
pub fn sync_job_family<K, D, I, R, O, S>(
    commands: &mut Commands,
    existing_jobs: I,
    desired_jobs: HashMap<K, D>,
    reconcile_existing_job: R,
    compare_desired_jobs: O,
    spawn_desired_job: S,
)
```

1. Iterates all `existing_jobs`. For each one, `reconcile_existing_job` looks it up in the
   `desired_jobs` map:
   - Found → update fields in-place (preserving the entity and any active claim).
   - Not found → cancel (via `cancel_job` or `cancel_unless_claimed`).
2. After all existing jobs are visited, any entries still remaining in `desired_jobs` are new.
   They are sorted by `compare_desired_jobs` for deterministic spawn ordering, then spawned via
   `spawn_desired_job`.

## Trait hierarchy

### `JobFamilyDescriptor` (base)

```rust
pub trait JobFamilyDescriptor {
    type Key: Eq + Hash;
    type Desired: DesiredJob<Identity = Self::Key>;
    const JOB_KIND: JobKind;
    fn job_name(desired, resource_catalog, node_catalog, recipe_catalog) -> String;
}
```

### `TransferJobFamilyDescriptor`

For jobs where a worker picks up a resource from a source and delivers it to a destination.

```rust
pub trait TransferJobFamilyDescriptor: JobFamilyDescriptor {
    type ExtraComponents: Bundle;
    fn extract_key(settlement, source, destination, resource_amount, recipe) -> Option<Self::Key>;
    fn transfer_spec(desired) -> TransferJobSpec;
    fn extra_components(desired) -> Self::ExtraComponents;
}
```

`extract_key` reconstructs the identity key from an existing ECS job's components. If it returns
`None` (key extraction fails) the job is cancelled with a warning.

### `NonTransferJobFamilyDescriptor`

For work-at-a-location jobs (harvesting, building, crafting).

```rust
pub trait NonTransferJobFamilyDescriptor: JobFamilyDescriptor {
    fn extract_key(settlement, source, payload: ExistingNonTransferJobPayloadRef) -> Option<Self::Key>;
    fn non_transfer_spec(desired) -> NonTransferJobSpec;
    fn apply_payload(entity_commands, payload: ExistingNonTransferJobPayloadMut, desired);
    fn spawn_payload(entity_commands, desired);
}
```

`apply_payload` updates optional payload components on an existing job entity.
`spawn_payload` inserts them when the job is freshly spawned.

## Key spec types

**`TransferJobSpec`** — all fields needed to spawn or update a transfer job:

```rust
pub struct TransferJobSpec {
    pub settlement: Entity,
    pub source: JobEndpoint,
    pub destination: JobEndpoint,
    pub resource: ResourceId,
    pub amount: u32,
    pub labor_priority: i32,
    pub target_deficit: u32,
}
```

**`NonTransferJobSpec`** — minimal spec for non-transfer jobs (no resource; payload handled
separately via `apply_payload` / `spawn_payload`):

```rust
pub struct NonTransferJobSpec {
    pub settlement: Entity,
    pub source: JobEndpoint,
    pub destination: JobEndpoint,
    pub labor_priority: i32,
    pub target_deficit: u32,
}
```

## Payload snapshot types

**`ExistingNonTransferJobPayloadRef`** — read-only snapshot of optional payload components:

```rust
pub struct ExistingNonTransferJobPayloadRef {
    pub resource_amount: Option<JobResourceAmount>,
    pub work_amount: Option<JobWorkAmount>,
    pub slot_index: Option<JobSlotIndex>,
    pub recipe: Option<JobRecipe>,
    pub execution_context: Option<JobRecipeExecutionContext>,
    pub field_work_step: Option<FieldWorkStep>,
    pub assigned_worker: Option<JobAssignedWorker>,
}
```

Obtained from `NonTransferJobPayloadQueryItem::as_ref()`.

**`ExistingNonTransferJobPayloadMut`** — mutable counterpart for in-place updates.

**`DesiredNonTransferPayload`** — target values (`Option<T>` fields); passed to
`apply_non_transfer_payload_components` which syncs each field individually (insert, update, or
remove).

## Lifecycle helpers

- `cancel_job(commands, entity, lifecycle)` — unconditional cancel.
- `cancel_unless_claimed(commands, entity, lifecycle, claimed_by)` — skips cancellation if a
  worker has already claimed the job (avoids yanking a job mid-execution).
- `reopen_job_if_reusable(commands, entity, lifecycle)` — transitions terminal/suspended jobs
  back to `Open` when they are still desired.

## Typed adapters

**`transfer.rs`** — `sync_transfer_job_family<F>` — thin wrapper around `sync_job_family` for
`TransferJobFamilyDescriptor` implementors.

**`non_transfer.rs`** — `sync_non_transfer_job_family<F>` — same for
`NonTransferJobFamilyDescriptor` implementors.

Both adapters are the only public entry points that sync systems need to call.

## `TransferIdentityEntity`

```rust
pub enum TransferIdentityEntity { Source, Destination }
```

Utility enum used by some family descriptors to state which endpoint is the "stable" entity
when extracting keys from existing jobs.

## Stability guarantee

Existing jobs that are still desired are **never despawned and re-spawned** — they are always
updated in place. This ensures that a worker who has claimed a job keeps a valid entity
reference for the full duration of its activity.

Terminal entities may still remain in the world as history when a desired identity disappears or a
job completes, and the same entity may later reopen if that identity becomes desired again. Probe
and diagnostics code should therefore treat `Completed` / `Cancelled` counts as historical context,
while `non_terminal_jobs`, blocked reasons, and current open/claimed job counts remain the live-work
view.
