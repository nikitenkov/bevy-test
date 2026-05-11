use super::super::prelude::*;
use bevy::ecs::system::{Command, SystemParam};

use super::validation::{
    ReservationValidationDispatch, ReservationValidationQueryStates, reservation_request_validation,
};
use crate::gameplay::testing::performance::{
    AppPerformanceCollector, PerfTimingScope, increment_perf_counter, record_perf_counter,
};
use crate::gameplay::{GameplaySimulationSet, ai::AiFixedSet};

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AiReservationRuntimeSet {
    ReleaseRequests,
}

pub struct AiReservationRuntimePlugin;

impl Plugin for AiReservationRuntimePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AiPlanningRuntimeContext>()
            .add_message::<WorkerReservationReleaseRuntimeRequest>()
            .configure_sets(
                FixedUpdate,
                AiReservationRuntimeSet::ReleaseRequests
                    .after(AiFixedSet::Plan)
                    .before(AiFixedSet::Move)
                    .in_set(GameplaySimulationSet::Ai),
            )
            .add_systems(
                FixedUpdate,
                (
                    ApplyDeferred,
                    process_worker_reservation_release_runtime_requests,
                    ApplyDeferred,
                )
                    .chain()
                    .in_set(AiReservationRuntimeSet::ReleaseRequests),
            );
    }
}

#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct WorkerReservationReleaseRuntimeRequest {
    selector: WorkerReservationReleaseSelector,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum WorkerReservationReleaseSelector {
    Matching(OwnedWorkerReservationReleaseFilter),
    Reservations(Vec<Entity>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct OwnedWorkerReservationReleaseFilter {
    worker: Entity,
    kind: economy::ReservationKind,
    target: Entity,
    purposes: Vec<economy::ReservationPurposeId>,
    resource: Option<ResourceId>,
}

#[derive(Default)]
struct ReservationSpawnNamingCache {
    resource_keys: HashMap<ResourceId, String>,
    purpose_data: HashMap<ReservationPurposeId, ReservationPurposeRuntimeMetadata>,
}

#[derive(Clone)]
struct ReservationPurposeRuntimeMetadata {
    label: String,
    kind: ReservationKind,
    validation_dispatch: Option<ReservationValidationDispatch>,
}

#[derive(Default)]
struct ReservationEntityPool {
    parking_owner: Option<Entity>,
    parking_target: Option<Entity>,
    inactive_by_settlement: HashMap<Entity, Vec<Entity>>,
}

#[derive(Resource, Default)]
pub struct AiPlanningRuntimeContext {
    validation_queries: ReservationValidationQueryStates,
    naming_cache: ReservationSpawnNamingCache,
    reservation_pool: ReservationEntityPool,
}

#[derive(Clone, Copy)]
struct ReservationMaterializationBatch<'a> {
    source_requests: &'a [ReservationRequest],
    source_failure: ActivityFailureReason,
    destination_requests: &'a [ReservationRequest],
    destination_failure: ActivityFailureReason,
}

impl WorkerReservationReleaseRuntimeRequest {
    pub fn new(
        worker: Entity,
        kind: economy::ReservationKind,
        target: Entity,
        purposes: &[economy::ReservationPurposeId],
        resource: Option<ResourceId>,
    ) -> Self {
        Self {
            selector: WorkerReservationReleaseSelector::Matching(
                OwnedWorkerReservationReleaseFilter {
                    worker,
                    kind,
                    target,
                    purposes: purposes.to_vec(),
                    resource,
                },
            ),
        }
    }

    pub fn from_reservations(reservations: &[Entity]) -> Self {
        Self {
            selector: WorkerReservationReleaseSelector::Reservations(reservations.to_vec()),
        }
    }

    fn reservations_to_release(
        &self,
        queries: &WorkerReservationReleaseQueries<'_, '_>,
    ) -> Vec<Entity> {
        match &self.selector {
            WorkerReservationReleaseSelector::Matching(filter) => {
                queries.matching_reservations(filter.borrowed())
            }
            WorkerReservationReleaseSelector::Reservations(reservations) => reservations.clone(),
        }
    }
}

impl ReservationSpawnNamingCache {
    // Reservation requests are authored/runtime data with catalog-backed resource ids, so
    // warming the cache once per batch can safely hoist debug-name lookups out of the hot loop.
    fn populate(
        &mut self,
        resource_catalog: &ResourceCatalog,
        purpose_registry: &ReservationPurposeRegistry,
        rule_registry: &ReservationValidationRuleRegistry,
        requests: &[ReservationRequest],
    ) {
        for request in requests {
            self.resource_keys
                .entry(request.resource)
                .or_insert_with(|| {
                    increment_perf_counter(
                        AI_RESERVATIONS_METRIC_GROUP,
                        "reservation_spawn_resource_key_lookups_total",
                    );
                    resource_catalog.key(request.resource).to_string()
                });
            self.purpose_data.entry(request.purpose).or_insert_with(|| {
                increment_perf_counter(
                    AI_RESERVATIONS_METRIC_GROUP,
                    "reservation_spawn_purpose_label_lookups_total",
                );
                if let Some(descriptor) = purpose_registry.lookup(request.purpose) {
                    ReservationPurposeRuntimeMetadata {
                        label: descriptor.trace_label.clone(),
                        kind: descriptor.kind,
                        validation_dispatch: reservation_request_validation(
                            purpose_registry,
                            rule_registry,
                            *request,
                        ),
                    }
                } else {
                    ReservationPurposeRuntimeMetadata {
                        label: format!("{:?}", request.purpose),
                        kind: request.kind,
                        validation_dispatch: None,
                    }
                }
            });
        }
    }

    fn reservation_name(&self, request: ReservationRequest) -> String {
        let purpose_label = &self
            .purpose_data
            .get(&request.purpose)
            .expect("reservation purpose label should be cached")
            .label;
        let resource_key = self
            .resource_keys
            .get(&request.resource)
            .expect("reservation resource key should be cached");
        format!("{purpose_label} {resource_key} x{}", request.amount)
    }

    fn validation_dispatch(
        &self,
        request: ReservationRequest,
    ) -> Option<ReservationValidationDispatch> {
        let purpose = self
            .purpose_data
            .get(&request.purpose)
            .expect("reservation purpose metadata should be cached");
        (purpose.kind == request.kind)
            .then(|| purpose.validation_dispatch.clone())
            .flatten()
    }
}

impl ReservationEntityPool {
    fn activate_or_spawn(
        &mut self,
        world: &mut World,
        owner: Entity,
        settlement: Entity,
        request: ReservationRequest,
        name: String,
    ) -> Entity {
        while let Some(reservation) = self
            .inactive_by_settlement
            .get_mut(&settlement)
            .and_then(Vec::pop)
        {
            let Some(state) = world.get::<ReservationState>(reservation) else {
                continue;
            };
            if !state.is_active() {
                activate_materialized_reservation(
                    world,
                    reservation,
                    owner,
                    settlement,
                    request,
                    name,
                );
                increment_perf_counter(
                    AI_RESERVATIONS_METRIC_GROUP,
                    "reservation_pool_reuses_total",
                );
                return reservation;
            }
        }

        increment_perf_counter(
            AI_RESERVATIONS_METRIC_GROUP,
            "reservation_pool_spawns_total",
        );
        spawn_materialized_reservation(world, owner, settlement, request, name)
    }

    fn park(&mut self, world: &mut World, reservation: Entity) {
        if !world
            .get_entity(reservation)
            .is_ok_and(|entity| entity.contains::<ResourceReservation>())
        {
            let _ = world.try_despawn(reservation);
            return;
        }
        let Some(settlement) = world
            .get::<BelongsToSettlement>(reservation)
            .map(|belongs_to| belongs_to.settlement())
        else {
            let _ = world.try_despawn(reservation);
            return;
        };
        if world
            .get::<ReservationState>(reservation)
            .is_some_and(|state| !state.is_active())
        {
            return;
        }
        let (parking_owner, parking_target) = self.ensure_parking_entities(world);
        let Ok(mut entity) = world.get_entity_mut(reservation) else {
            return;
        };
        entity.insert((
            Name::new("Pooled Reservation"),
            HeldByReservationOwner(parking_owner),
            ReservesTarget(parking_target),
            ReservationState::Inactive,
        ));
        self.inactive_by_settlement
            .entry(settlement)
            .or_default()
            .push(reservation);
        increment_perf_counter(
            AI_RESERVATIONS_METRIC_GROUP,
            "reservation_pool_releases_total",
        );
    }

    fn ensure_parking_entities(&mut self, world: &mut World) -> (Entity, Entity) {
        let parking_owner = *self
            .parking_owner
            .get_or_insert_with(|| world.spawn(Name::new("Reservation Pool Owner")).id());
        let parking_target = *self
            .parking_target
            .get_or_insert_with(|| world.spawn(Name::new("Reservation Pool Target")).id());
        (parking_owner, parking_target)
    }
}

impl AiPlanningRuntimeContext {
    fn recycle_reservations(&mut self, world: &mut World, reservations: &[Entity]) {
        for reservation in reservations {
            self.reservation_pool.park(world, *reservation);
        }
    }

    fn reserve_plan_requests(
        &mut self,
        world: &mut World,
        owner: Entity,
        settlement: Entity,
        batch: ReservationMaterializationBatch<'_>,
    ) -> Result<Vec<Entity>, ActivityFailureReason> {
        let _scope = PerfTimingScope::start(AI_RESERVATIONS_METRIC_GROUP, "reserve_plan_requests");
        increment_perf_counter(
            AI_RESERVATIONS_METRIC_GROUP,
            "reserve_plan_request_batches_total",
        );
        record_perf_counter(
            AI_RESERVATIONS_METRIC_GROUP,
            "reserve_plan_source_requests_total",
            batch.source_requests.len() as u64,
        );
        record_perf_counter(
            AI_RESERVATIONS_METRIC_GROUP,
            "reserve_plan_destination_requests_total",
            batch.destination_requests.len() as u64,
        );
        record_perf_counter(
            AI_RESERVATIONS_METRIC_GROUP,
            "reserve_plan_requests_total",
            (batch.source_requests.len() + batch.destination_requests.len()) as u64,
        );

        let mut initialized_any = false;
        let mut reservations = self
            .try_create_reservations(
                world,
                owner,
                settlement,
                batch.source_requests,
                &mut initialized_any,
            )
            .ok_or_else(|| {
                increment_perf_counter(
                    AI_RESERVATIONS_METRIC_GROUP,
                    "reserve_plan_source_failures_total",
                );
                batch.source_failure
            })?;
        if let Some(destination_reservations) = self.try_create_reservations(
            world,
            owner,
            settlement,
            batch.destination_requests,
            &mut initialized_any,
        ) {
            reservations.extend(destination_reservations);
            increment_perf_counter(
                AI_RESERVATIONS_METRIC_GROUP,
                "reserve_plan_request_successes_total",
            );
            record_perf_counter(
                AI_RESERVATIONS_METRIC_GROUP,
                "reserve_plan_reservations_created_total",
                reservations.len() as u64,
            );
            Ok(reservations)
        } else {
            increment_perf_counter(
                AI_RESERVATIONS_METRIC_GROUP,
                "reserve_plan_destination_failures_total",
            );
            // Source reservations were spawned this call and are not yet committed
            // to any CurrentActivityPlan, so skip the plan-bookkeeping step.
            self.recycle_reservations(world, &reservations);
            Err(batch.destination_failure)
        }
    }

    #[allow(clippy::type_complexity)]
    fn try_create_reservations(
        &mut self,
        world: &mut World,
        owner: Entity,
        settlement: Entity,
        requests: &[ReservationRequest],
        initialized_any: &mut bool,
    ) -> Option<Vec<Entity>> {
        let _scope =
            PerfTimingScope::start(AI_RESERVATIONS_METRIC_GROUP, "try_create_reservations");
        increment_perf_counter(
            AI_RESERVATIONS_METRIC_GROUP,
            "try_create_reservations_calls_total",
        );
        record_perf_counter(
            AI_RESERVATIONS_METRIC_GROUP,
            "try_create_reservation_requests_total",
            requests.len() as u64,
        );
        if requests.is_empty() {
            record_perf_counter(
                AI_RESERVATIONS_METRIC_GROUP,
                "try_create_reservations_created_total",
                0,
            );
            return Some(Vec::new());
        }

        {
            let resource_catalog = world.resource::<ResourceCatalog>();
            let purpose_registry = world.resource::<ReservationPurposeRegistry>();
            let rule_registry = world.resource::<ReservationValidationRuleRegistry>();
            self.naming_cache
                .populate(resource_catalog, purpose_registry, rule_registry, requests);
        }
        let mut created = Vec::with_capacity(requests.len());

        for request in requests.iter().copied() {
            increment_perf_counter(
                AI_RESERVATIONS_METRIC_GROUP,
                "reservation_request_validations_total",
            );
            let request_is_available = match self.naming_cache.validation_dispatch(request) {
                Some(ReservationValidationDispatch::Harvest(handler)) => {
                    let queries = self.validation_queries.harvest(world, initialized_any);
                    handler(&queries, request)
                }
                Some(ReservationValidationDispatch::Fauna(handler)) => {
                    let queries = self.validation_queries.fauna(world, initialized_any);
                    handler(&queries, request)
                }
                Some(ReservationValidationDispatch::Inventory(handler)) => {
                    let queries = self.validation_queries.inventory(world, initialized_any);
                    handler(&queries, request)
                }
                Some(ReservationValidationDispatch::Construction(handler)) => {
                    let queries = self.validation_queries.construction(world, initialized_any);
                    handler(&queries, request)
                }
                None => false,
            };

            if !request_is_available {
                increment_perf_counter(
                    AI_RESERVATIONS_METRIC_GROUP,
                    "try_create_reservations_failures_total",
                );
                record_perf_counter(
                    AI_RESERVATIONS_METRIC_GROUP,
                    "try_create_reservations_created_before_failure_total",
                    created.len() as u64,
                );
                // Entities spawned so far in this call are not yet committed to any
                // CurrentActivityPlan, so skip the plan-bookkeeping step.
                self.recycle_reservations(world, &created);
                return None;
            }

            created.push(self.reservation_pool.activate_or_spawn(
                world,
                owner,
                settlement,
                request,
                self.naming_cache.reservation_name(request),
            ));
        }

        record_perf_counter(
            AI_RESERVATIONS_METRIC_GROUP,
            "try_create_reservations_created_total",
            created.len() as u64,
        );
        Some(created)
    }
}

struct RecycleReservationsCommand {
    reservations: Vec<Entity>,
}

impl Command for RecycleReservationsCommand {
    fn apply(self, world: &mut World) {
        recycle_reservations(world, &self.reservations);
    }
}

impl OwnedWorkerReservationReleaseFilter {
    fn borrowed(&self) -> WorkerReservationReleaseFilter<'_> {
        WorkerReservationReleaseFilter {
            worker: self.worker,
            kind: self.kind,
            target: self.target,
            purposes: &self.purposes,
            resource: self.resource,
        }
    }
}

#[derive(Clone, Copy)]
struct WorkerReservationReleaseFilter<'a> {
    worker: Entity,
    kind: economy::ReservationKind,
    target: Entity,
    purposes: &'a [economy::ReservationPurposeId],
    resource: Option<ResourceId>,
}

#[derive(SystemParam)]
pub struct WorkerReservationReleaseQueries<'w, 's> {
    reservations: Query<
        'w,
        's,
        (
            Entity,
            &'static economy::HeldByReservationOwner,
            &'static economy::ReservesTarget,
            &'static economy::Reservation,
            &'static economy::ReservationState,
        ),
        With<economy::ResourceReservation>,
    >,
    owners:
        Query<'w, 's, &'static economy::HeldByReservationOwner, With<economy::ResourceReservation>>,
}

impl WorkerReservationReleaseQueries<'_, '_> {
    fn matching_reservations(&self, filter: WorkerReservationReleaseFilter<'_>) -> Vec<Entity> {
        self.reservations
            .iter()
            .filter(
                |(_reservation, owner, reservation_target, reservation, state)| {
                    state.is_active()
                        && worker_reservation_matches(
                            owner,
                            reservation_target,
                            reservation,
                            filter,
                        )
                },
            )
            .map(|(reservation, ..)| reservation)
            .collect()
    }

    fn reservation_owner(&self, reservation: Entity) -> Option<Entity> {
        self.owners.get(reservation).ok().map(|owner| owner.owner())
    }
}

pub fn reserve_plan_requests(
    world: &mut World,
    owner: Entity,
    settlement: Entity,
    source_requests: &[ReservationRequest],
    source_failure: ActivityFailureReason,
    destination_requests: &[ReservationRequest],
    destination_failure: ActivityFailureReason,
) -> Result<Vec<Entity>, ActivityFailureReason> {
    if !world.contains_resource::<AiPlanningRuntimeContext>() {
        world.init_resource::<AiPlanningRuntimeContext>();
    }
    world.resource_scope(|world, mut runtime: Mut<AiPlanningRuntimeContext>| {
        runtime.reserve_plan_requests(
            world,
            owner,
            settlement,
            ReservationMaterializationBatch {
                source_requests,
                source_failure,
                destination_requests,
                destination_failure,
            },
        )
    })
}

/// Materializes a pending reservation batch against an already-scoped [`AiPlanningRuntimeContext`],
/// bypassing the per-call `resource_scope` used by [`reserve_plan_requests`].
///
/// Call this from inside a `world.resource_scope::<AiPlanningRuntimeContext>` closure to amortise
/// the scope overhead when materializing multiple plans in a single batched apply.
pub fn materialize_pending_batch_with_context(
    context: &mut AiPlanningRuntimeContext,
    world: &mut World,
    owner: Entity,
    settlement: Entity,
    batch: &PendingReservationBatch,
) -> Result<Vec<Entity>, ActivityFailureReason> {
    context.reserve_plan_requests(
        world,
        owner,
        settlement,
        ReservationMaterializationBatch {
            source_requests: &batch.source_requests,
            source_failure: batch.source_failure,
            destination_requests: &batch.destination_requests,
            destination_failure: batch.destination_failure,
        },
    )
}

fn spawn_materialized_reservation(
    world: &mut World,
    owner: Entity,
    settlement: Entity,
    request: ReservationRequest,
    name: String,
) -> Entity {
    world
        .spawn((
            Name::new(name),
            ResourceReservation,
            ReservationState::Active,
            BelongsToSettlement(settlement),
            HeldByReservationOwner(owner),
            ReservesTarget(request.target),
            Reservation {
                resource: request.resource,
                amount: request.amount,
                kind: request.kind,
                purpose: request.purpose,
            },
        ))
        .id()
}

fn activate_materialized_reservation(
    world: &mut World,
    reservation: Entity,
    owner: Entity,
    settlement: Entity,
    request: ReservationRequest,
    name: String,
) {
    let Ok(mut entity) = world.get_entity_mut(reservation) else {
        return;
    };
    entity.insert((
        Name::new(name),
        ReservationState::Active,
        BelongsToSettlement(settlement),
        HeldByReservationOwner(owner),
        ReservesTarget(request.target),
        Reservation {
            resource: request.resource,
            amount: request.amount,
            kind: request.kind,
            purpose: request.purpose,
        },
    ));
}

fn collect_reservation_release_owners(
    reservations: &[Entity],
    mut owner_for_reservation: impl FnMut(Entity) -> Option<Entity>,
) -> Vec<Entity> {
    let mut owners: Vec<Entity> = reservations
        .iter()
        .filter_map(|reservation| owner_for_reservation(*reservation))
        .collect();
    owners.sort_unstable();
    owners.dedup();
    owners
}

/// Canonical destructive teardown path for reservation entities released outside
/// of owner-driven despawn. Separates the three concerns the task calls out:
///
/// 1. **Invalidation** (deciding which reservations to release) happens at call
///    sites before reaching this helper — each caller supplies the already-
///    decided list of reservation entities to release.
/// 2. **Bookkeeping** — for every owner referenced by the batch, matching
///    reservation ids are pruned from `CurrentActivityPlan` so plan-local
///    reservation lists cannot drift out of sync with the ECS world.
/// 3. **Destruction** — the idempotent despawn semantics live here and are
///    reused by the typed runtime processor below, so owner-independent
///    teardown cannot fan out into divergent cleanup behavior across modules.
///
/// Owner-driven teardown still flows through the `HeldByReservationOwner`
/// relationship's `linked_spawn` machinery and intentionally does not go through
/// this helper.
///
/// # Idempotency
///
/// This helper is explicitly idempotent with respect to reservation ids that
/// have already been torn down (e.g. because the owner was despawned earlier in
/// the same frame and `linked_spawn` already cleared the relationship). The
/// bookkeeping step uses `world.get_mut` which silently no-ops when the owner
/// is gone, and the destruction step uses `World::try_despawn` and discards the
pub fn release_reservations(world: &mut World, reservations: &[Entity]) {
    if reservations.is_empty() {
        return;
    }

    let owners = collect_reservation_release_owners(reservations, |reservation| {
        world
            .get::<economy::HeldByReservationOwner>(reservation)
            .map(|owner| owner.owner())
    });

    for owner in owners {
        let Some(mut plan) = world.get_mut::<CurrentActivityPlan>(owner) else {
            continue;
        };
        plan.remove_reservations(reservations);
    }

    recycle_reservations(world, reservations);
}

pub fn process_worker_reservation_release_runtime_requests(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut requests: ResMut<Messages<WorkerReservationReleaseRuntimeRequest>>,
    queries: WorkerReservationReleaseQueries,
    mut plans: Query<&mut CurrentActivityPlan>,
    mut commands: Commands,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ai_perf_scope(
        perf_collector,
        AI_RESERVATIONS_METRIC_GROUP,
        "process_worker_reservation_release_runtime_requests",
    );
    let requests = requests.drain().collect::<Vec<_>>();
    let release_requests_total = requests.len() as u64;
    let mut reservations_to_release = Vec::new();

    for request in requests {
        reservations_to_release.extend(request.reservations_to_release(&queries));
    }

    reservations_to_release.sort_unstable();
    reservations_to_release.dedup();
    record_ai_perf_counter(
        perf_collector,
        AI_RESERVATIONS_METRIC_GROUP,
        "release_requests_total",
        release_requests_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_RESERVATIONS_METRIC_GROUP,
        "released_reservations_total",
        reservations_to_release.len() as u64,
    );
    if reservations_to_release.is_empty() {
        return;
    }

    let owners = collect_reservation_release_owners(&reservations_to_release, |reservation| {
        queries.reservation_owner(reservation)
    });
    record_ai_perf_counter(
        perf_collector,
        AI_RESERVATIONS_METRIC_GROUP,
        "updated_owner_plans_total",
        owners.len() as u64,
    );
    for owner in owners {
        let Ok(mut plan) = plans.get_mut(owner) else {
            continue;
        };
        plan.remove_reservations(&reservations_to_release);
    }
    commands.queue(RecycleReservationsCommand {
        reservations: reservations_to_release,
    });
}

fn recycle_reservations(world: &mut World, reservations: &[Entity]) {
    if reservations.is_empty() {
        return;
    }
    if !world.contains_resource::<AiPlanningRuntimeContext>() {
        world.init_resource::<AiPlanningRuntimeContext>();
    }
    world.resource_scope(|world, mut runtime: Mut<AiPlanningRuntimeContext>| {
        for reservation in reservations {
            runtime.reservation_pool.park(world, *reservation);
        }
    });
}

fn worker_reservation_matches(
    owner: &economy::HeldByReservationOwner,
    reservation_target: &economy::ReservesTarget,
    reservation: &economy::Reservation,
    filter: WorkerReservationReleaseFilter<'_>,
) -> bool {
    owner.owner() == filter.worker
        && reservation_target.target() == filter.target
        && reservation.kind == filter.kind
        && filter.purposes.contains(&reservation.purpose)
        && filter
            .resource
            .is_none_or(|resource| reservation.resource == resource)
}
