# AI Reservations

This folder owns reservation-backed planning. It validates whether a source or destination can be claimed, creates reservation entities atomically, resolves delivery/storage targets, and provides the release path that keeps plans from leaking claims.

See the parent overview in [../README.md](../README.md).

## Files

| File            | Role                                                                                              |
| --------------- | ------------------------------------------------------------------------------------------------- |
| `mod.rs`        | Re-exports the reservation surface used by the rest of AI.                                        |
| `lifecycle.rs`  | Atomic creation plus runtime-request-driven release processing for reservation entities.          |
| `query.rs`      | Test-only world-based availability calculations for validation helpers.                           |
| `resolution.rs` | Delivery target resolution across public storage, construction, shelters, and workstation demand. |
| `types.rs`      | `ReservationRequest` and `PendingReservationBatch`.                                               |
| `validation.rs` | Purpose-aware availability checks before materialization.                                         |
| `tests.rs`      | Shared reservation-test harnesses and root module declarations.                                   |
| `tests/`        | Focused suites for materialization, release runtime behavior, and reservation sweeps.             |

## External Interfaces

- `ReservationRequest`
- `PendingReservationBatch`
- `WorkerReservationReleaseRuntimeRequest`
- `process_worker_reservation_release_runtime_requests`
- `reserve_plan_requests`
- `release_reservations`
- `DeliveryTargetClass` and `ResolvedDeliveryTarget`
- `INVENTORY_SOURCE_RESERVATION_PURPOSES`

## Expectations

- Reservations are all-or-nothing at the batch level. If destination reservations fail, source reservations created earlier in the batch must be torn down.
- Purpose and kind must match. `validation.rs` checks the `ReservationPurposeDescriptor`, so callers should use the correct purpose instead of overloading a nearby one.
- Plans that need both a source and a sink should reserve both up front rather than hoping the destination is still free later.
- Owners matter. Reservation entities are tied to the planning owner, and release helpers also prune those IDs from `CurrentActivityPlan`.

## Important Internals

- `resolution.rs` is more than a storage helper. It is where delivery routing can prefer construction or workstation demand over public storage when that prevents deadlocks.
- Some destination calculations intentionally look at outstanding demand rather than fully reservation-adjusted demand so stalled in-flight workers do not permanently block delivery.
- `release_reservations` is the single canonical destructive path for non-owner-driven reservation teardown. It groups the input by owner, prunes the reservation ids from each owner's `CurrentActivityPlan`, and then despawns the entities. Owner-driven teardown still flows through the `HeldByReservationOwner` relationship's `linked_spawn` machinery and does not pass through this helper.
- `WorkerReservationReleaseRuntimeRequest` is the runtime handoff for worker-scoped teardown. Callers enqueue the request and let `process_worker_reservation_release_runtime_requests` resolve, prune, and despawn reservations in one place instead of open-coding world scans at each call site.

## Start Here

1. Read `types.rs` to learn the request model.
2. Read `lifecycle.rs` to see atomic creation and release.
3. Read `resolution.rs` when changing how planners choose delivery targets.
