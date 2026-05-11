use std::cmp::Ordering;

use super::super::field_work_sessions::{
    FieldWorkSessionOrderCandidate, order_field_work_session_candidates,
};
use super::super::prelude::*;
use super::super::queries::{
    FieldQueries, InventoryQueries, JobBehaviorQueries, JobBehaviorSpec, JobContinuationAffinity,
    JobTargetLocation, JobWorkSessionCompatibility, ReservationQueries,
    job_behavior_key_or_kind_compat, job_target_location_distance_cost,
    resolve_job_endpoint_target_location,
};
use super::super::{
    AI_INTENTIONS_METRIC_GROUP, INVENTORY_SOURCE_RESERVATION_PURPOSES, WorkSessionCapPolicy,
    WorkSessionCost, ai_perf_scope, record_ai_perf_counter,
};
use super::{CitizenCtx, CitizenIntentionQueries, JobContinuationQuery, JobCtx, JobDecisionQuery};
use crate::gameplay::jobs::JobUrgency;
use crate::gameplay::testing::performance::{AppPerformanceCollector, PerformanceCollector};
use crate::gameplay::world::HarvestFacetOf;
use crate::prelude::*;

#[derive(Resource, Default)]
pub struct DirtyOpenJobCandidateSettlements {
    settlements: BTreeSet<Entity>,
}

impl DirtyOpenJobCandidateSettlements {
    pub fn replace<I>(&mut self, settlements: I)
    where
        I: IntoIterator<Item = Entity>,
    {
        self.settlements = settlements.into_iter().collect();
    }

    pub fn contains(&self, settlement: Entity) -> bool {
        self.settlements.contains(&settlement)
    }

    pub fn len(&self) -> usize {
        self.settlements.len()
    }
}

#[derive(Resource, Default)]
pub struct SettlementOpenJobCandidateIndex {
    settlements: BTreeMap<Entity, SettlementOpenJobCandidates>,
    jobs: BTreeMap<Entity, IndexedOpenJobCandidate>,
    total_candidates: usize,
}

impl SettlementOpenJobCandidateIndex {
    fn apply_job_change(
        &mut self,
        job: OpenJobRefreshCtx,
        behavior: Option<JobBehaviorSpec>,
    ) -> [Option<Entity>; 2] {
        let next = job
            .is_open_unclaimed()
            .then(|| IndexedOpenJobCandidate::from_job(&job, behavior));
        let existing = self.jobs.get(&job.job).copied();
        if existing == next {
            return [None, None];
        }

        let removed_settlement = self.remove_job(job.job);
        let inserted_settlement = next.map(|candidate| {
            let settlement = candidate.settlement;
            self.insert_indexed(candidate);
            settlement
        });

        [removed_settlement, inserted_settlement]
    }

    fn remove_job(&mut self, job: Entity) -> Option<Entity> {
        let existing = self.jobs.remove(&job)?;
        let remove_settlement_entry = {
            let settlement_candidates = self
                .settlements
                .get_mut(&existing.settlement)
                .expect("indexed settlement should exist");
            settlement_candidates.remove(existing.priority_key, job);
            settlement_candidates.is_empty()
        };
        if remove_settlement_entry {
            self.settlements.remove(&existing.settlement);
        }
        self.total_candidates = self.total_candidates.saturating_sub(1);
        Some(existing.settlement)
    }

    fn insert_indexed(&mut self, candidate: IndexedOpenJobCandidate) {
        self.total_candidates = self.total_candidates.saturating_add(1);
        self.settlements
            .entry(candidate.settlement)
            .or_default()
            .insert(candidate);
        self.jobs.insert(candidate.candidate.job, candidate);
    }

    fn settlement(&self, settlement: Entity) -> Option<&SettlementOpenJobCandidates> {
        self.settlements.get(&settlement)
    }

    pub fn settlement_count(&self) -> usize {
        self.settlements.len()
    }

    pub fn total_candidates(&self) -> usize {
        self.total_candidates
    }

    pub fn collect_field_work_session_candidates(
        &self,
        seed: FieldWorkSessionSeed,
        ctx: FieldWorkSessionCollectionCtx<'_, '_, '_>,
    ) -> Vec<FieldWorkSessionCandidate> {
        self.collect_field_work_session_candidates_with_diagnostics(seed, ctx)
            .candidates
    }

    pub fn collect_field_work_session_candidates_with_diagnostics(
        &self,
        seed: FieldWorkSessionSeed,
        ctx: FieldWorkSessionCollectionCtx<'_, '_, '_>,
    ) -> FieldWorkSessionCollectionReport {
        let _scope = ai_perf_scope(
            ctx.perf_collector,
            AI_INTENTIONS_METRIC_GROUP,
            "collect_field_work_session_candidates",
        );
        record_ai_perf_counter(
            ctx.perf_collector,
            AI_INTENTIONS_METRIC_GROUP,
            "field_session_collection_runs_total",
            1,
        );
        let seed_candidate = FieldWorkSessionCandidate::from_seed(seed);
        let mut diagnostics = FieldWorkSessionDiagnostics::new(
            seed,
            describe_named_entity(ctx.field_names, seed.field),
            ctx.work_session_cap_policy,
        );
        let mut collected = vec![seed_candidate];
        let Some(settlement_candidates) = self.settlement(seed.settlement) else {
            record_field_session_collection_metrics(ctx.perf_collector, &collected, &diagnostics);
            return FieldWorkSessionCollectionReport {
                candidates: collected,
                diagnostics,
            };
        };
        let Some(seed_required_tool) = ctx.field_queries.required_tool(seed.field, seed.step)
        else {
            record_field_session_collection_metrics(ctx.perf_collector, &collected, &diagnostics);
            return FieldWorkSessionCollectionReport {
                candidates: collected,
                diagnostics,
            };
        };
        let mut cost = seed_candidate.session_cost(None, ctx.game_time_config);
        let mut remaining_seed_units = match (seed.step, ctx.availability) {
            (FieldWorkStep::Sowing, Some(availability)) => total_available_public_storage_resource(
                availability.inventory_queries,
                availability.reservations,
                seed.settlement,
                seed_candidate
                    .resource_amount
                    .expect("sowing jobs should index their seed resource")
                    .resource,
            )
            .saturating_add(availability.inventory_queries.inventory(ctx.worker).map_or(
                0,
                |inventory| {
                    inventory.amount(
                        seed_candidate
                            .resource_amount
                            .expect("sowing jobs should index their seed resource")
                            .resource,
                    )
                },
            ))
            .saturating_sub(seed_candidate.carried_input_units()),
            (FieldWorkStep::Sowing, None) => 0,
            _ => 0,
        };
        let mut remaining_output_units = match (seed.step, ctx.availability) {
            (FieldWorkStep::Harvesting, Some(availability)) => {
                total_available_public_storage_capacity(
                    availability.inventory_queries,
                    availability.reservations,
                    seed.settlement,
                )
                .saturating_sub(seed_candidate.output_units())
            }
            (FieldWorkStep::Harvesting, None) => 0,
            _ => 0,
        };
        let mut previous_cell = seed_candidate.target_cell;

        let mut compatible_candidates = Vec::new();
        for candidate in settlement_candidates
            .priority_buckets
            .values()
            .flat_map(|bucket| bucket.values())
        {
            match field_work_session_compatible_candidate(
                *candidate,
                seed,
                seed_required_tool,
                ctx.worker,
                ctx.pending_claims,
                ctx.field_queries,
                ctx.field_names,
            ) {
                FieldWorkSessionCompatibility::Accept(candidate) => {
                    compatible_candidates.push(candidate);
                }
                FieldWorkSessionCompatibility::Reject(rejection) => {
                    diagnostics.record_rejection(rejection);
                }
                FieldWorkSessionCompatibility::Skip => {}
            }
        }
        record_ai_perf_counter(
            ctx.perf_collector,
            AI_INTENTIONS_METRIC_GROUP,
            "field_session_candidate_scans_total",
            compatible_candidates.len() as u64,
        );
        let compatible_by_job = compatible_candidates
            .iter()
            .copied()
            .map(|candidate| (candidate.job, candidate))
            .collect::<BTreeMap<_, _>>();
        let ordered_jobs = order_field_work_session_candidates(
            compatible_candidates
                .into_iter()
                .map(|candidate| FieldWorkSessionOrderCandidate {
                    job: candidate.job,
                    target_cell: candidate.target_cell,
                    reachable: true,
                }),
            None,
            Some(seed.target_cell),
            ctx.work_session_cap_policy,
        );

        for ordered in ordered_jobs {
            record_ai_perf_counter(
                ctx.perf_collector,
                AI_INTENTIONS_METRIC_GROUP,
                "field_session_candidate_comparisons_total",
                1,
            );
            let candidate = compatible_by_job
                .get(&ordered.job)
                .copied()
                .expect("ordered field-work session candidate should exist");
            if candidate.carried_input_units() > remaining_seed_units
                || candidate.output_units() > remaining_output_units
            {
                diagnostics.record_rejection(FieldWorkSessionRejectedCandidateDiagnostic {
                    job: candidate.job,
                    field: candidate.field,
                    field_label: diagnostics.seed_field_label.clone(),
                    target_cell: candidate.target_cell,
                    step: candidate.step,
                    resource: candidate.resource_amount.map(|amount| amount.resource),
                    reason: FieldWorkSessionCandidateRejectionKind::ResourceCap,
                    cap: None,
                });
                record_ai_perf_counter(
                    ctx.perf_collector,
                    AI_INTENTIONS_METRIC_GROUP,
                    "field_session_resource_rejections_total",
                    1,
                );
                continue;
            }

            let addition = candidate.session_cost(Some(previous_cell), ctx.game_time_config);
            let next_cost = match ctx.work_session_cap_policy.extend(cost, addition) {
                Ok(next_cost) => next_cost,
                Err(cap) => {
                    diagnostics.record_rejection(FieldWorkSessionRejectedCandidateDiagnostic {
                        job: candidate.job,
                        field: candidate.field,
                        field_label: diagnostics.seed_field_label.clone(),
                        target_cell: candidate.target_cell,
                        step: candidate.step,
                        resource: candidate.resource_amount.map(|amount| amount.resource),
                        reason: FieldWorkSessionCandidateRejectionKind::SessionCap,
                        cap: Some(cap),
                    });
                    record_ai_perf_counter(
                        ctx.perf_collector,
                        AI_INTENTIONS_METRIC_GROUP,
                        "field_session_cap_rejections_total",
                        1,
                    );
                    continue;
                }
            };

            remaining_seed_units =
                remaining_seed_units.saturating_sub(candidate.carried_input_units());
            remaining_output_units =
                remaining_output_units.saturating_sub(candidate.output_units());
            previous_cell = candidate.target_cell;
            cost = next_cost;
            collected.push(candidate);
        }

        record_field_session_collection_metrics(ctx.perf_collector, &collected, &diagnostics);

        FieldWorkSessionCollectionReport {
            candidates: collected,
            diagnostics,
        }
    }

    #[cfg(test)]
    pub fn settlement_candidate_count_for_test(&self, settlement: Entity) -> usize {
        self.settlement(settlement)
            .map_or(0, SettlementOpenJobCandidates::candidate_count)
    }

    #[cfg(test)]
    pub fn total_candidates_for_test(&self) -> usize {
        self.total_candidates()
    }

    #[cfg(test)]
    pub fn settlement_count_for_test(&self) -> usize {
        self.settlement_count()
    }

    #[cfg(test)]
    pub fn field_work_payload_for_test(
        &self,
        job: Entity,
    ) -> Option<OpenJobFieldWorkPayloadForTest> {
        self.jobs
            .get(&job)
            .and_then(|candidate| candidate.candidate.field_work)
            .map(Into::into)
    }
}

#[derive(QueryData)]
pub struct OpenJobRefreshComponents {
    entity: Entity,
    belongs_to: &'static BelongsToSettlement,
    kind: &'static JobKind,
    behavior_key: Option<&'static JobBehaviorKey>,
    lifecycle: &'static JobLifecycle,
    source: &'static JobSource,
    destination: &'static JobDestination,
    priority_inputs: &'static JobPriorityInputs,
    resource_amount: Option<&'static JobResourceAmount>,
    work_amount: Option<&'static JobWorkAmount>,
    field_work_step: Option<&'static FieldWorkStep>,
    field_work_cell: Option<&'static FieldWorkCell>,
    assigned_worker: Option<&'static JobAssignedWorker>,
    claimed_by: Option<&'static ClaimedByWorker>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OpenJobRefreshCtx {
    job: Entity,
    settlement: Entity,
    kind: JobKind,
    behavior_key: JobBehaviorKey,
    lifecycle: JobLifecycle,
    source: JobSource,
    destination: JobDestination,
    priority_inputs: JobPriorityInputs,
    resource_amount: Option<JobResourceAmount>,
    work_amount: Option<JobWorkAmount>,
    field_work_step: Option<FieldWorkStep>,
    field_work_cell: Option<FieldWorkCell>,
    assigned_worker: Option<Entity>,
    claimed_by: Option<Entity>,
}

impl OpenJobRefreshCtx {
    fn from_row(row: OpenJobRefreshComponentsItem<'_, '_>) -> Self {
        Self {
            job: row.entity,
            settlement: row.belongs_to.settlement(),
            kind: *row.kind,
            behavior_key: job_behavior_key_or_kind_compat(*row.kind, row.behavior_key),
            lifecycle: *row.lifecycle,
            source: *row.source,
            destination: *row.destination,
            priority_inputs: *row.priority_inputs,
            resource_amount: row.resource_amount.copied(),
            work_amount: row.work_amount.copied(),
            field_work_step: row.field_work_step.copied(),
            field_work_cell: row.field_work_cell.copied(),
            assigned_worker: row
                .assigned_worker
                .map(|worker: &JobAssignedWorker| worker.worker()),
            claimed_by: row
                .claimed_by
                .map(|worker: &ClaimedByWorker| worker.worker()),
        }
    }

    fn is_open_unclaimed(&self) -> bool {
        self.lifecycle == JobLifecycle::Open && self.claimed_by.is_none()
    }
}

#[derive(Default)]
struct SettlementOpenJobCandidates {
    priority_buckets: BTreeMap<OpenJobPriorityKey, BTreeMap<Entity, OpenJobCandidate>>,
    candidate_count: usize,
}

impl SettlementOpenJobCandidates {
    fn insert(&mut self, candidate: IndexedOpenJobCandidate) {
        self.candidate_count += 1;
        self.priority_buckets
            .entry(candidate.priority_key)
            .or_default()
            .insert(candidate.candidate.job, candidate.candidate);
    }

    fn remove(&mut self, key: OpenJobPriorityKey, job: Entity) {
        let remove_bucket = {
            let candidates = self
                .priority_buckets
                .get_mut(&key)
                .expect("indexed priority bucket should exist");
            let removed = candidates.remove(&job);
            assert!(
                removed.is_some(),
                "indexed job should exist in priority bucket"
            );
            candidates.is_empty()
        };
        if remove_bucket {
            self.priority_buckets.remove(&key);
        }
        self.candidate_count = self.candidate_count.saturating_sub(1);
    }

    fn candidate_count(&self) -> usize {
        self.candidate_count
    }

    fn is_empty(&self) -> bool {
        self.candidate_count == 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct OpenJobPriorityKey {
    labor_priority: i32,
    urgency: JobUrgency,
    target_deficit: u32,
}

impl OpenJobPriorityKey {
    fn from_priority_inputs(priority_inputs: JobPriorityInputs) -> Self {
        Self {
            labor_priority: priority_inputs.labor_priority,
            urgency: priority_inputs.urgency,
            target_deficit: priority_inputs.target_deficit,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OpenJobCandidate {
    job: Entity,
    kind: JobKind,
    behavior_key: JobBehaviorKey,
    source: JobSource,
    destination: JobDestination,
    priority_inputs: JobPriorityInputs,
    assigned_worker: Option<Entity>,
    work_amount: Option<JobWorkAmount>,
    field_work: Option<OpenJobFieldWorkPayload>,
}

impl OpenJobCandidate {
    fn from_job(job: &OpenJobRefreshCtx, behavior: Option<JobBehaviorSpec>) -> Self {
        Self {
            job: job.job,
            kind: job.kind,
            behavior_key: job.behavior_key,
            source: job.source,
            destination: job.destination,
            priority_inputs: job.priority_inputs,
            assigned_worker: job.assigned_worker,
            work_amount: job.work_amount,
            field_work: OpenJobFieldWorkPayload::from_job(job, behavior),
        }
    }

    fn is_available_to(&self, citizen: Entity) -> bool {
        self.assigned_worker.is_none_or(|worker| worker == citizen)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OpenJobFieldWorkPayload {
    field: Entity,
    target_cell: FieldWorkCell,
    step: FieldWorkStep,
    resource_amount: Option<JobResourceAmount>,
    work_amount: JobWorkAmount,
}

impl OpenJobFieldWorkPayload {
    fn from_job(job: &OpenJobRefreshCtx, behavior: Option<JobBehaviorSpec>) -> Option<Self> {
        if !behavior_has_field_work_continuation(behavior) {
            return None;
        }

        let JobEndpoint::Entity(field) = job.source.0 else {
            debug_assert!(false, "field-work continuation job missing entity source");
            return None;
        };

        Some(Self {
            field,
            target_cell: job.field_work_cell?,
            step: job.field_work_step?,
            resource_amount: job.resource_amount,
            work_amount: job.work_amount?,
        })
    }
}

#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenJobFieldWorkPayloadForTest {
    pub field: Entity,
    pub target_cell: FieldWorkCell,
    pub step: FieldWorkStep,
    pub resource_amount: Option<JobResourceAmount>,
    pub work_amount: JobWorkAmount,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldWorkSessionCandidate {
    pub job: Entity,
    pub field: Entity,
    pub target_cell: FieldWorkCell,
    pub step: FieldWorkStep,
    pub resource_amount: Option<JobResourceAmount>,
    pub work_amount: JobWorkAmount,
}

impl FieldWorkSessionCandidate {
    fn from_seed(seed: FieldWorkSessionSeed) -> Self {
        Self {
            job: seed.job,
            field: seed.field,
            target_cell: seed.target_cell,
            step: seed.step,
            resource_amount: seed.resource_amount,
            work_amount: seed.work_amount,
        }
    }

    fn from_open_job(candidate: OpenJobCandidate) -> Self {
        let field_work = candidate
            .field_work
            .expect("field-work session candidates require field-work metadata");
        Self {
            job: candidate.job,
            field: field_work.field,
            target_cell: field_work.target_cell,
            step: field_work.step,
            resource_amount: field_work.resource_amount,
            work_amount: field_work.work_amount,
        }
    }

    fn carried_input_units(self) -> u32 {
        match self.step {
            FieldWorkStep::Sowing => self.resource_amount.map_or(0, |amount| amount.amount),
            _ => 0,
        }
    }

    fn output_units(self) -> u32 {
        match self.step {
            FieldWorkStep::Harvesting => self.resource_amount.map_or(0, |amount| amount.amount),
            _ => 0,
        }
    }

    fn session_cost(
        self,
        previous_cell: Option<FieldWorkCell>,
        game_time_config: GameTimeConfig,
    ) -> WorkSessionCost {
        WorkSessionCost {
            jobs: 1,
            field_cells: 1,
            carried_input_units: self.carried_input_units(),
            output_units: self.output_units(),
            route_steps: previous_cell.map_or(0, |previous| {
                previous
                    .grid_position()
                    .manhattan_distance(self.target_cell.grid_position())
            }),
            planned_duration: self.work_amount.as_game_duration(&game_time_config),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldWorkSessionSeed {
    pub job: Entity,
    pub settlement: Entity,
    pub field: Entity,
    pub target_cell: FieldWorkCell,
    pub step: FieldWorkStep,
    pub resource_amount: Option<JobResourceAmount>,
    pub work_amount: JobWorkAmount,
}

#[derive(Clone, Copy)]
pub struct FieldWorkSessionCollectionCtx<'a, 'w, 's> {
    pub worker: Entity,
    pub pending_claims: &'a PendingJobClaims,
    pub field_queries: &'a FieldQueries<'w, 's>,
    pub availability: Option<FieldWorkSessionAvailabilityCtx<'a, 'w, 's>>,
    pub field_names: Option<&'a Query<'w, 's, &'static Name>>,
    pub work_session_cap_policy: WorkSessionCapPolicy,
    pub game_time_config: GameTimeConfig,
    pub perf_collector: Option<&'a PerformanceCollector>,
}

#[derive(Clone, Copy)]
pub struct FieldWorkSessionAvailabilityCtx<'a, 'w, 's> {
    pub inventory_queries: &'a InventoryQueries<'w, 's>,
    pub reservations: &'a ReservationQueries<'w, 's>,
}

#[cfg(test)]
impl From<OpenJobFieldWorkPayload> for OpenJobFieldWorkPayloadForTest {
    fn from(value: OpenJobFieldWorkPayload) -> Self {
        Self {
            field: value.field,
            target_cell: value.target_cell,
            step: value.step,
            resource_amount: value.resource_amount,
            work_amount: value.work_amount,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct IndexedOpenJobCandidate {
    settlement: Entity,
    priority_key: OpenJobPriorityKey,
    candidate: OpenJobCandidate,
}

impl IndexedOpenJobCandidate {
    fn from_job(job: &OpenJobRefreshCtx, behavior: Option<JobBehaviorSpec>) -> Self {
        Self {
            settlement: job.settlement,
            priority_key: OpenJobPriorityKey::from_priority_inputs(job.priority_inputs),
            candidate: OpenJobCandidate::from_job(job, behavior),
        }
    }
}

fn behavior_has_field_work_continuation(behavior: Option<JobBehaviorSpec>) -> bool {
    let Some(continuation) = behavior.and_then(|behavior| behavior.continuation) else {
        return false;
    };

    continuation.affinity == Some(JobContinuationAffinity::FieldWork)
        || matches!(
            continuation.session_compatibility,
            Some(JobWorkSessionCompatibility::FieldWork)
        )
}

#[derive(Default)]
pub struct OpenJobSearchMetrics {
    pub candidates_total: u64,
    pub candidate_comparisons_total: u64,
    pub distance_evaluations_total: u64,
    pub settlement_bucket_candidates_total: u64,
    pub priority_buckets_scanned_total: u64,
    pub continuation: OpenJobContinuationSearchMetrics,
}

#[derive(Default)]
pub struct OpenJobContinuationSearchMetrics {
    pub candidates_considered_total: u64,
    pub affinity_wins_total: u64,
    pub affinity_losses_total: u64,
    pub skipped_pending_claim_total: u64,
    pub skipped_assigned_worker_total: u64,
    pub skipped_missing_capability_total: u64,
    pub skipped_higher_priority_bucket_total: u64,
    pub skipped_better_candidate_total: u64,
}

impl OpenJobContinuationSearchMetrics {
    fn record_skipped(&mut self, reason: OpenJobContinuationSkipReason) {
        match reason {
            OpenJobContinuationSkipReason::PendingClaim => {
                self.skipped_pending_claim_total += 1;
            }
            OpenJobContinuationSkipReason::AssignedWorker => {
                self.skipped_assigned_worker_total += 1;
            }
            OpenJobContinuationSkipReason::MissingCapability => {
                self.skipped_missing_capability_total += 1;
            }
            OpenJobContinuationSkipReason::HigherPriorityBucket => {
                self.skipped_higher_priority_bucket_total += 1;
            }
            OpenJobContinuationSkipReason::BetterCandidate => {
                self.skipped_better_candidate_total += 1;
            }
        }
    }
}

pub struct OpenJobSearchResult {
    pub job: Option<Entity>,
    pub claimed_jobs: Vec<Entity>,
    pub metrics: OpenJobSearchMetrics,
}

pub struct OpenJobSelectionQueries<'a, 'w, 's> {
    job_continuations: &'a JobContinuationQuery<'w, 's>,
    field_queries: &'a FieldQueries<'w, 's>,
    inventory_queries: &'a InventoryQueries<'w, 's>,
    reservations: &'a ReservationQueries<'w, 's>,
    positions: &'a Query<'w, 's, &'static GridPosition>,
    harvest_facet_owners: &'a Query<'w, 's, &'static HarvestFacetOf>,
    fatigue_performance_policy: FatiguePerformancePolicy,
    fatigue_job_choice_policy: FatigueJobChoicePolicy,
    work_session_cap_policy: WorkSessionCapPolicy,
    game_time_config: GameTimeConfig,
    perf_collector: Option<&'a PerformanceCollector>,
}

impl<'a, 'w, 's> OpenJobSelectionQueries<'a, 'w, 's> {
    pub fn from_intention_queries(intention_queries: &'a CitizenIntentionQueries<'w, 's>) -> Self {
        Self {
            job_continuations: &intention_queries.job_continuations,
            field_queries: &intention_queries.field_queries,
            inventory_queries: &intention_queries.inventory_queries,
            reservations: &intention_queries.reservations,
            positions: &intention_queries.positions,
            harvest_facet_owners: &intention_queries.harvest_facet_owners,
            fatigue_performance_policy: intention_queries.need_catalog.fatigue_performance_policy(),
            fatigue_job_choice_policy: intention_queries.need_catalog.fatigue_job_choice_policy(),
            work_session_cap_policy: *intention_queries.work_session_cap_policy,
            game_time_config: *intention_queries.game_time_config,
            perf_collector: intention_queries
                .perf_collector
                .as_deref()
                .map(|collector| &collector.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OpenJobFieldWorkContinuationContext {
    field: Entity,
    target_cell: FieldWorkCell,
    step: FieldWorkStep,
}

impl OpenJobFieldWorkContinuationContext {
    fn from_parts(
        source: JobSource,
        field_work_step: Option<FieldWorkStep>,
        field_work_cell: Option<FieldWorkCell>,
    ) -> Option<Self> {
        let JobEndpoint::Entity(field) = source.0 else {
            debug_assert!(false, "field-work job missing entity source");
            return None;
        };

        Some(Self {
            field,
            target_cell: field_work_cell?,
            step: field_work_step?,
        })
    }
}

#[derive(Debug, Clone, Copy)]
struct OpenJobCandidateEvaluation {
    candidate: OpenJobCandidate,
    priority_key: OpenJobPriorityKey,
    distance: f32,
    fatigue_distance_penalty: f32,
    adjusted_distance: f32,
    continuation: OpenJobContinuationEvaluation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldWorkSessionCollectionReport {
    pub candidates: Vec<FieldWorkSessionCandidate>,
    pub diagnostics: FieldWorkSessionDiagnostics,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldWorkSessionDiagnostics {
    pub seed_job: Entity,
    pub seed_field: Entity,
    pub seed_field_label: String,
    pub seed_target_cell: FieldWorkCell,
    pub seed_step: FieldWorkStep,
    pub seed_resource: Option<ResourceId>,
    pub work_session_cap_policy: WorkSessionCapPolicy,
    pub rejection_counts: BTreeMap<FieldWorkSessionCandidateRejectionKind, u32>,
    pub rejections: Vec<FieldWorkSessionRejectedCandidateDiagnostic>,
}

impl FieldWorkSessionDiagnostics {
    fn new(
        seed: FieldWorkSessionSeed,
        seed_field_label: String,
        work_session_cap_policy: WorkSessionCapPolicy,
    ) -> Self {
        Self {
            seed_job: seed.job,
            seed_field: seed.field,
            seed_field_label,
            seed_target_cell: seed.target_cell,
            seed_step: seed.step,
            seed_resource: seed.resource_amount.map(|amount| amount.resource),
            work_session_cap_policy,
            rejection_counts: BTreeMap::new(),
            rejections: Vec::new(),
        }
    }

    fn record_rejection(&mut self, rejection: FieldWorkSessionRejectedCandidateDiagnostic) {
        *self.rejection_counts.entry(rejection.reason).or_default() += 1;
        self.rejections.push(rejection);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FieldWorkSessionCandidateRejectionKind {
    WrongField,
    WrongStep,
    PendingClaim,
    AssignedWorker,
    MissingInteractionArea,
    ToolMismatch,
    ResourceMismatch,
    ResourceCap,
    SessionCap,
}

impl FieldWorkSessionCandidateRejectionKind {
    fn label(self) -> &'static str {
        match self {
            Self::WrongField => "wrong_field",
            Self::WrongStep => "wrong_step",
            Self::PendingClaim => "pending_claim",
            Self::AssignedWorker => "assigned_worker",
            Self::MissingInteractionArea => "missing_interaction_area",
            Self::ToolMismatch => "tool_mismatch",
            Self::ResourceMismatch => "resource_mismatch",
            Self::ResourceCap => "resource_cap",
            Self::SessionCap => "session_cap",
        }
    }

    fn perf_counter(self) -> String {
        format!("field_session_rejections_{}_total", self.label())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldWorkSessionRejectedCandidateDiagnostic {
    pub job: Entity,
    pub field: Entity,
    pub field_label: String,
    pub target_cell: FieldWorkCell,
    pub step: FieldWorkStep,
    pub resource: Option<ResourceId>,
    pub reason: FieldWorkSessionCandidateRejectionKind,
    pub cap: Option<WorkSessionCap>,
}

impl FieldWorkSessionRejectedCandidateDiagnostic {
    fn trace_line(&self, policy: WorkSessionCapPolicy) -> String {
        let mut line = format!(
            "candidate {:?} field {} cell {:?} step {:?} resource {:?} reason {}",
            self.job,
            self.field_label,
            self.target_cell.grid_position(),
            self.step,
            self.resource,
            self.reason.label()
        );
        if let Some(cap) = self.cap {
            line.push_str(&format!(
                " cap={} limit={}",
                work_session_cap_label(cap),
                work_session_cap_limit(policy, cap)
            ));
        }
        line
    }
}

enum FieldWorkSessionCompatibility {
    Skip,
    Accept(FieldWorkSessionCandidate),
    Reject(FieldWorkSessionRejectedCandidateDiagnostic),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct OpenJobContinuationEvaluation {
    score: u8,
    same_field: bool,
    adjacent_cell: bool,
    same_step: bool,
    useful_carried_seed: bool,
    retained_required_tool: bool,
}

impl OpenJobContinuationEvaluation {
    fn is_continuation_candidate(self) -> bool {
        self.score > 0
    }

    fn reason_label(self) -> String {
        if !self.is_continuation_candidate() {
            return String::from("none");
        }

        let mut reasons = Vec::with_capacity(5);
        if self.same_field {
            reasons.push("same_field");
        }
        if self.adjacent_cell {
            reasons.push("adjacent_cell");
        }
        if self.same_step {
            reasons.push("same_step");
        }
        if self.useful_carried_seed {
            reasons.push("useful_carried_seed");
        }
        if self.retained_required_tool {
            reasons.push("retained_required_tool");
        }
        reasons.join("+")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpenJobContinuationSkipReason {
    PendingClaim,
    AssignedWorker,
    MissingCapability,
    HigherPriorityBucket,
    BetterCandidate,
}

impl OpenJobContinuationSkipReason {
    const fn label(self) -> &'static str {
        match self {
            Self::PendingClaim => "pending_claim",
            Self::AssignedWorker => "assigned_worker",
            Self::MissingCapability => "missing_capability",
            Self::HigherPriorityBucket => "higher_priority_bucket",
            Self::BetterCandidate => "better_candidate",
        }
    }
}

fn field_work_session_compatible_candidate(
    candidate: OpenJobCandidate,
    seed: FieldWorkSessionSeed,
    seed_required_tool: Option<ResourceId>,
    worker: Entity,
    pending_claims: &PendingJobClaims,
    field_queries: &FieldQueries<'_, '_>,
    field_names: Option<&Query<'_, '_, &'static Name>>,
) -> FieldWorkSessionCompatibility {
    let Some(field_work) = candidate.field_work else {
        return FieldWorkSessionCompatibility::Skip;
    };
    if candidate.job == seed.job {
        return FieldWorkSessionCompatibility::Skip;
    }
    if field_work.field != seed.field
        || candidate.source != JobSource(JobEndpoint::Entity(seed.field))
    {
        return FieldWorkSessionCompatibility::Reject(field_work_session_rejection(
            candidate,
            field_work,
            field_names,
            FieldWorkSessionCandidateRejectionKind::WrongField,
            None,
        ));
    }
    if field_work.step != seed.step {
        return FieldWorkSessionCompatibility::Reject(field_work_session_rejection(
            candidate,
            field_work,
            field_names,
            FieldWorkSessionCandidateRejectionKind::WrongStep,
            None,
        ));
    }
    if pending_claims.is_reserved_by_other(worker, candidate.job) {
        return FieldWorkSessionCompatibility::Reject(field_work_session_rejection(
            candidate,
            field_work,
            field_names,
            FieldWorkSessionCandidateRejectionKind::PendingClaim,
            None,
        ));
    }
    if !candidate.is_available_to(worker) {
        return FieldWorkSessionCompatibility::Reject(field_work_session_rejection(
            candidate,
            field_work,
            field_names,
            FieldWorkSessionCandidateRejectionKind::AssignedWorker,
            None,
        ));
    }
    if field_queries
        .interaction_area(field_work.field, field_work.target_cell.grid_position())
        .is_none()
    {
        return FieldWorkSessionCompatibility::Reject(field_work_session_rejection(
            candidate,
            field_work,
            field_names,
            FieldWorkSessionCandidateRejectionKind::MissingInteractionArea,
            None,
        ));
    }

    let Some(candidate_required_tool) =
        field_queries.required_tool(field_work.field, field_work.step)
    else {
        return FieldWorkSessionCompatibility::Reject(field_work_session_rejection(
            candidate,
            field_work,
            field_names,
            FieldWorkSessionCandidateRejectionKind::ToolMismatch,
            None,
        ));
    };
    if candidate_required_tool != seed_required_tool
        || field_work.resource_amount.map(|amount| amount.resource)
            != seed.resource_amount.map(|amount| amount.resource)
    {
        let reason = if candidate_required_tool != seed_required_tool {
            FieldWorkSessionCandidateRejectionKind::ToolMismatch
        } else {
            FieldWorkSessionCandidateRejectionKind::ResourceMismatch
        };
        return FieldWorkSessionCompatibility::Reject(field_work_session_rejection(
            candidate,
            field_work,
            field_names,
            reason,
            None,
        ));
    }

    FieldWorkSessionCompatibility::Accept(FieldWorkSessionCandidate::from_open_job(candidate))
}

fn field_work_session_rejection(
    candidate: OpenJobCandidate,
    field_work: OpenJobFieldWorkPayload,
    field_names: Option<&Query<'_, '_, &'static Name>>,
    reason: FieldWorkSessionCandidateRejectionKind,
    cap: Option<WorkSessionCap>,
) -> FieldWorkSessionRejectedCandidateDiagnostic {
    FieldWorkSessionRejectedCandidateDiagnostic {
        job: candidate.job,
        field: field_work.field,
        field_label: describe_named_entity(field_names, field_work.field),
        target_cell: field_work.target_cell,
        step: field_work.step,
        resource: field_work.resource_amount.map(|amount| amount.resource),
        reason,
        cap,
    }
}

fn record_field_session_collection_metrics(
    perf_collector: Option<&PerformanceCollector>,
    collected: &[FieldWorkSessionCandidate],
    diagnostics: &FieldWorkSessionDiagnostics,
) {
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "field_session_selected_candidates_total",
        collected.len() as u64,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "field_session_rejections_total",
        diagnostics.rejections.len() as u64,
    );
    for (reason, count) in &diagnostics.rejection_counts {
        record_ai_perf_counter(
            perf_collector,
            AI_INTENTIONS_METRIC_GROUP,
            &reason.perf_counter(),
            *count as u64,
        );
    }
}

fn describe_named_entity(names: Option<&Query<'_, '_, &'static Name>>, entity: Entity) -> String {
    names
        .and_then(|names| names.get(entity).ok())
        .map_or_else(|| format!("{entity:?}"), |name| name.as_str().to_string())
}

fn work_session_cap_label(cap: WorkSessionCap) -> &'static str {
    match cap {
        WorkSessionCap::Jobs => "jobs",
        WorkSessionCap::FieldCells => "field_cells",
        WorkSessionCap::CarriedInputUnits => "carried_input_units",
        WorkSessionCap::OutputUnits => "output_units",
        WorkSessionCap::RouteSteps => "route_steps",
        WorkSessionCap::PlannedDuration => "planned_duration",
    }
}

fn work_session_cap_limit(policy: WorkSessionCapPolicy, cap: WorkSessionCap) -> String {
    match cap {
        WorkSessionCap::Jobs => policy.max_jobs.to_string(),
        WorkSessionCap::FieldCells => policy.max_field_cells.to_string(),
        WorkSessionCap::CarriedInputUnits => policy.max_carried_input_units.to_string(),
        WorkSessionCap::OutputUnits => policy.max_output_units.to_string(),
        WorkSessionCap::RouteSteps => policy.max_route_steps.to_string(),
        WorkSessionCap::PlannedDuration => format!("{:?}", policy.max_planned_duration),
    }
}

pub fn trace_field_work_session_collection_report(report: &FieldWorkSessionCollectionReport) {
    if !tracing::enabled!(tracing::Level::TRACE) {
        return;
    }

    let accepted_cells = report
        .candidates
        .iter()
        .map(|candidate| candidate.target_cell.grid_position())
        .collect::<Vec<_>>();
    let rejection_summary = report
        .diagnostics
        .rejection_counts
        .iter()
        .map(|(reason, count)| format!("{}={count}", reason.label()))
        .collect::<Vec<_>>()
        .join(", ");
    trace!(
        "field session seed {:?} field {} cell {:?} step {:?} resource {:?} accepted_cells {:?} rejections [{}]",
        report.diagnostics.seed_job,
        report.diagnostics.seed_field_label,
        report.diagnostics.seed_target_cell.grid_position(),
        report.diagnostics.seed_step,
        report.diagnostics.seed_resource,
        accepted_cells,
        rejection_summary,
    );
    for rejection in &report.diagnostics.rejections {
        trace!(
            "  rejected {}",
            rejection.trace_line(report.diagnostics.work_session_cap_policy)
        );
    }
}

fn total_available_public_storage_resource(
    inventory_queries: &InventoryQueries<'_, '_>,
    reservations: &ReservationQueries<'_, '_>,
    settlement: Entity,
    resource: ResourceId,
) -> u32 {
    inventory_queries
        .storages
        .iter()
        .filter_map(|(entity, belongs_to, access, _, _, _)| {
            (belongs_to.settlement() == settlement && access.is_public_fetchable())
                .then(|| {
                    inventory_queries.available_inventory_amount(
                        reservations,
                        entity,
                        resource,
                        &INVENTORY_SOURCE_RESERVATION_PURPOSES,
                    )
                })
                .flatten()
        })
        .fold(0, u32::saturating_add)
}

fn total_available_public_storage_capacity(
    inventory_queries: &InventoryQueries<'_, '_>,
    reservations: &ReservationQueries<'_, '_>,
    settlement: Entity,
) -> u32 {
    inventory_queries
        .storages
        .iter()
        .filter_map(|(entity, belongs_to, access, _, _, depletable)| {
            (belongs_to.settlement() == settlement && access.is_public_fetchable() && !depletable)
                .then(|| inventory_queries.available_public_storage_capacity(reservations, entity))
                .flatten()
        })
        .fold(0, u32::saturating_add)
}

const SAME_FIELD_CONTINUATION_SCORE: u8 = 2;
const SAME_STEP_CONTINUATION_SCORE: u8 = 1;
const ADJACENT_CELL_CONTINUATION_SCORE: u8 = 2;
const USEFUL_CARRIED_SEED_CONTINUATION_SCORE: u8 = 2;
const RETAINED_REQUIRED_TOOL_CONTINUATION_SCORE: u8 = 1;

pub fn refresh_open_job_candidate_index(
    perf_collector: Option<Res<AppPerformanceCollector>>,
    mut dirty_open_job_settlements: ResMut<DirtyOpenJobCandidateSettlements>,
    mut open_job_index: ResMut<SettlementOpenJobCandidateIndex>,
    behavior_queries: JobBehaviorQueries,
    changed_jobs: Query<
        OpenJobRefreshComponents,
        (
            With<SettlementJob>,
            Or<(
                Added<SettlementJob>,
                Changed<BelongsToSettlement>,
                Changed<JobKind>,
                Changed<JobLifecycle>,
                Changed<JobSource>,
                Changed<JobDestination>,
                Changed<JobPriorityInputs>,
                Changed<JobResourceAmount>,
                Changed<JobWorkAmount>,
                Changed<FieldWorkStep>,
                Changed<FieldWorkCell>,
                Changed<JobAssignedWorker>,
                Changed<ClaimedByWorker>,
            )>,
        ),
    >,
    mut removed_jobs: RemovedComponents<SettlementJob>,
) {
    let perf_collector = perf_collector.as_ref().map(|collector| &collector.0);
    let _scope = ai_perf_scope(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "refresh_open_job_candidate_index",
    );
    let mut touched_settlements = BTreeMap::new();
    let mut changed_jobs_total = 0u64;

    for row in changed_jobs.iter() {
        changed_jobs_total = changed_jobs_total.saturating_add(1);
        let job = OpenJobRefreshCtx::from_row(row);
        let behavior = behavior_queries.try_behavior_for_key(job.behavior_key);
        for settlement in open_job_index
            .apply_job_change(job, behavior)
            .into_iter()
            .flatten()
        {
            touched_settlements.insert(settlement, ());
        }
    }

    let mut removed_jobs_total = 0u64;
    for job in removed_jobs.read() {
        removed_jobs_total = removed_jobs_total.saturating_add(1);
        if let Some(settlement) = open_job_index.remove_job(job) {
            touched_settlements.insert(settlement, ());
        }
    }
    dirty_open_job_settlements.replace(touched_settlements.keys().copied());

    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "refreshed_open_job_index_jobs_total",
        changed_jobs_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "removed_open_job_index_jobs_total",
        removed_jobs_total,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "refreshed_open_job_index_settlements_total",
        touched_settlements.len() as u64,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "indexed_open_job_candidates_total",
        open_job_index.total_candidates() as u64,
    );
    record_ai_perf_counter(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "indexed_open_job_settlements_total",
        open_job_index.settlement_count() as u64,
    );
}

pub fn find_best_open_job(
    citizen: &CitizenCtx,
    open_job_index: &SettlementOpenJobCandidateIndex,
    pending_claims: &PendingJobClaims,
    selection_queries: &OpenJobSelectionQueries<'_, '_, '_>,
    behavior_queries: &JobBehaviorQueries,
    perf_collector: Option<&PerformanceCollector>,
) -> OpenJobSearchResult {
    let _scope = ai_perf_scope(
        perf_collector,
        AI_INTENTIONS_METRIC_GROUP,
        "find_best_open_job",
    );
    let mut metrics = OpenJobSearchMetrics::default();
    let Some(settlement_candidates) = open_job_index.settlement(citizen.settlement) else {
        return OpenJobSearchResult {
            job: None,
            claimed_jobs: Vec::new(),
            metrics,
        };
    };
    metrics.settlement_bucket_candidates_total = settlement_candidates.candidate_count() as u64;
    let recent_field_work = resolve_recent_field_work_context(
        citizen,
        selection_queries.job_continuations,
        behavior_queries,
    );
    let fatigue_band = selection_queries
        .fatigue_performance_policy
        .band_for_rest_state(*citizen.needs.get(need_ids::REST));

    for (&priority_key, candidates) in settlement_candidates.priority_buckets.iter().rev() {
        metrics.priority_buckets_scanned_total += 1;
        let mut best_job: Option<OpenJobCandidateEvaluation> = None;
        let mut distance_only_best: Option<OpenJobCandidateEvaluation> = None;
        let mut viable_continuation_candidates = Vec::new();

        for job in candidates.values() {
            let continuation = open_job_candidate_continuation_score(
                job,
                citizen,
                recent_field_work,
                selection_queries.field_queries,
            );
            let is_continuation_candidate = continuation.is_continuation_candidate();
            if is_continuation_candidate {
                metrics.continuation.candidates_considered_total += 1;
            }

            if let Some(skip_reason) =
                open_job_candidate_skip_reason(job, citizen, pending_claims, behavior_queries)
            {
                if is_continuation_candidate {
                    metrics.continuation.record_skipped(skip_reason);
                    trace_open_job_candidate_decision(
                        "skipped",
                        &evaluate_open_job_candidate(
                            job,
                            priority_key,
                            citizen.anchor,
                            fatigue_band,
                            selection_queries,
                            continuation,
                        ),
                        Some(skip_reason),
                    );
                }
                continue;
            }

            metrics.candidates_total += 1;
            metrics.distance_evaluations_total += 1;
            let evaluation = evaluate_open_job_candidate(
                job,
                priority_key,
                citizen.anchor,
                fatigue_band,
                selection_queries,
                continuation,
            );
            if is_continuation_candidate {
                viable_continuation_candidates.push(evaluation);
            }
            let Some(current_best) = best_job.as_ref() else {
                best_job = Some(evaluation);
                distance_only_best = Some(evaluation);
                continue;
            };

            metrics.candidate_comparisons_total += 1;
            let _comparison_scope = ai_perf_scope(
                perf_collector,
                AI_INTENTIONS_METRIC_GROUP,
                "compare_job_candidates",
            );
            if compare_open_job_candidate_evaluations(&evaluation, current_best) == Ordering::Less {
                best_job = Some(evaluation);
            }
            let current_distance_only_best = distance_only_best
                .as_ref()
                .expect("distance-only best should exist after first viable candidate");
            if compare_open_job_candidate_distances_only(&evaluation, current_distance_only_best)
                == Ordering::Less
            {
                distance_only_best = Some(evaluation);
            }
        }

        if let Some(best_job) = best_job {
            let affinity_win = distance_only_best.is_some_and(|distance_only_best| {
                best_job.candidate.job != distance_only_best.candidate.job
                    && best_job.continuation.score > distance_only_best.continuation.score
            });
            if affinity_win {
                metrics.continuation.affinity_wins_total += 1;
            }
            trace_open_job_candidate_decision(
                if affinity_win {
                    "selected_by_affinity"
                } else {
                    "selected"
                },
                &best_job,
                None,
            );
            for continuation_candidate in viable_continuation_candidates {
                if continuation_candidate.candidate.job == best_job.candidate.job {
                    continue;
                }
                metrics.continuation.affinity_losses_total += 1;
                metrics
                    .continuation
                    .record_skipped(OpenJobContinuationSkipReason::BetterCandidate);
                trace_open_job_candidate_decision(
                    "skipped",
                    &continuation_candidate,
                    Some(OpenJobContinuationSkipReason::BetterCandidate),
                );
            }
            record_lower_priority_continuation_telemetry(
                &mut metrics.continuation,
                settlement_candidates,
                priority_key,
                citizen,
                pending_claims,
                selection_queries,
                behavior_queries,
            );
            let claimed_jobs = selected_open_job_claims(
                &best_job.candidate,
                citizen,
                open_job_index,
                pending_claims,
                selection_queries,
            );
            return OpenJobSearchResult {
                job: Some(best_job.candidate.job),
                claimed_jobs,
                metrics,
            };
        }
    }

    OpenJobSearchResult {
        job: None,
        claimed_jobs: Vec::new(),
        metrics,
    }
}

fn selected_open_job_claims(
    candidate: &OpenJobCandidate,
    citizen: &CitizenCtx,
    open_job_index: &SettlementOpenJobCandidateIndex,
    pending_claims: &PendingJobClaims,
    selection_queries: &OpenJobSelectionQueries<'_, '_, '_>,
) -> Vec<Entity> {
    let Some(field_work) = candidate.field_work else {
        return vec![candidate.job];
    };

    open_job_index
        .collect_field_work_session_candidates(
            FieldWorkSessionSeed {
                job: candidate.job,
                settlement: citizen.settlement,
                field: field_work.field,
                target_cell: field_work.target_cell,
                step: field_work.step,
                resource_amount: field_work.resource_amount,
                work_amount: field_work.work_amount,
            },
            FieldWorkSessionCollectionCtx {
                worker: citizen.citizen,
                pending_claims,
                field_queries: selection_queries.field_queries,
                availability: Some(FieldWorkSessionAvailabilityCtx {
                    inventory_queries: selection_queries.inventory_queries,
                    reservations: selection_queries.reservations,
                }),
                field_names: None,
                work_session_cap_policy: selection_queries.work_session_cap_policy,
                game_time_config: selection_queries.game_time_config,
                perf_collector: selection_queries.perf_collector,
            },
        )
        .into_iter()
        .map(|session_candidate| session_candidate.job)
        .collect()
}

fn evaluate_open_job_candidate(
    candidate: &OpenJobCandidate,
    priority_key: OpenJobPriorityKey,
    citizen_anchor: Vec2,
    fatigue_band: FatigueBand,
    selection_queries: &OpenJobSelectionQueries<'_, '_, '_>,
    continuation: OpenJobContinuationEvaluation,
) -> OpenJobCandidateEvaluation {
    let distance = open_job_candidate_distance(candidate, citizen_anchor, selection_queries);
    let fatigue_distance_penalty = candidate.work_amount.map_or(0.0, |work_amount| {
        selection_queries
            .fatigue_job_choice_policy
            .distance_penalty(
                fatigue_band,
                work_amount.as_game_duration(&selection_queries.game_time_config),
            )
    });

    OpenJobCandidateEvaluation {
        candidate: *candidate,
        priority_key,
        distance,
        fatigue_distance_penalty,
        adjusted_distance: distance + fatigue_distance_penalty - f32::from(continuation.score),
        continuation,
    }
}

fn compare_open_job_candidate_evaluations(
    candidate: &OpenJobCandidateEvaluation,
    current_best: &OpenJobCandidateEvaluation,
) -> Ordering {
    candidate
        .adjusted_distance
        .total_cmp(&current_best.adjusted_distance)
        .then_with(|| candidate.distance.total_cmp(&current_best.distance))
        .then_with(|| {
            current_best
                .continuation
                .score
                .cmp(&candidate.continuation.score)
        })
        .then_with(|| {
            candidate
                .candidate
                .job
                .index()
                .cmp(&current_best.candidate.job.index())
        })
}

fn compare_open_job_candidate_distances_only(
    candidate: &OpenJobCandidateEvaluation,
    current_best: &OpenJobCandidateEvaluation,
) -> Ordering {
    candidate
        .distance
        .total_cmp(&current_best.distance)
        .then_with(|| {
            candidate
                .candidate
                .job
                .index()
                .cmp(&current_best.candidate.job.index())
        })
}

fn open_job_candidate_distance(
    candidate: &OpenJobCandidate,
    citizen_anchor: Vec2,
    selection_queries: &OpenJobSelectionQueries<'_, '_, '_>,
) -> f32 {
    job_target_location_distance_cost(
        citizen_anchor,
        resolve_open_job_candidate_target_location(candidate, selection_queries),
    )
}

fn resolve_open_job_candidate_target_location(
    candidate: &OpenJobCandidate,
    selection_queries: &OpenJobSelectionQueries<'_, '_, '_>,
) -> Option<JobTargetLocation> {
    candidate
        .field_work
        .and_then(|field_work| resolve_field_work_target_location(field_work, selection_queries))
        .or_else(|| {
            resolve_job_endpoint_target_location(
                candidate.source,
                candidate.destination,
                selection_queries.positions,
                selection_queries.harvest_facet_owners,
            )
        })
}

fn resolve_field_work_target_location(
    field_work: OpenJobFieldWorkPayload,
    selection_queries: &OpenJobSelectionQueries<'_, '_, '_>,
) -> Option<JobTargetLocation> {
    selection_queries
        .field_queries
        .interaction_area(field_work.field, field_work.target_cell.grid_position())
        .map(JobTargetLocation::InteractionArea)
}

fn resolve_recent_field_work_context(
    citizen: &CitizenCtx,
    job_continuations: &JobContinuationQuery<'_, '_>,
    behavior_queries: &JobBehaviorQueries<'_, '_>,
) -> Option<OpenJobFieldWorkContinuationContext> {
    let CurrentIntention::ExecuteSettlementJob(job) = citizen.current_intention else {
        return None;
    };

    let (kind, behavior_key, source, field_work_step, field_work_cell) =
        job_continuations.get(job).ok()?;
    let behavior = behavior_queries
        .try_behavior_for_key(job_behavior_key_or_kind_compat(*kind, behavior_key))?;
    if !behavior_has_field_work_continuation(Some(behavior)) {
        return None;
    }

    OpenJobFieldWorkContinuationContext::from_parts(
        *source,
        field_work_step.copied(),
        field_work_cell.copied(),
    )
}

fn open_job_candidate_continuation_score(
    candidate: &OpenJobCandidate,
    citizen: &CitizenCtx,
    recent_field_work: Option<OpenJobFieldWorkContinuationContext>,
    field_queries: &FieldQueries<'_, '_>,
) -> OpenJobContinuationEvaluation {
    let Some(field_work) = candidate.field_work else {
        return OpenJobContinuationEvaluation::default();
    };

    let mut continuation = OpenJobContinuationEvaluation::default();
    if let Some(recent_field_work) = recent_field_work {
        if recent_field_work.field == field_work.field {
            continuation.same_field = true;
            continuation.score += SAME_FIELD_CONTINUATION_SCORE;
            if recent_field_work
                .target_cell
                .grid_position()
                .manhattan_distance(field_work.target_cell.grid_position())
                == 1
            {
                continuation.adjacent_cell = true;
                continuation.score += ADJACENT_CELL_CONTINUATION_SCORE;
            }
        }
        if recent_field_work.step == field_work.step {
            continuation.same_step = true;
            continuation.score += SAME_STEP_CONTINUATION_SCORE;
        }
    }
    if field_work.resource_amount.is_some_and(|resource_amount| {
        citizen.carried_inventory.amount(resource_amount.resource) >= resource_amount.amount
    }) {
        continuation.useful_carried_seed = true;
        continuation.score += USEFUL_CARRIED_SEED_CONTINUATION_SCORE;
    }
    if matches!(
        field_queries.required_tool(field_work.field, field_work.step),
        Some(Some(tool)) if citizen.carried_inventory.amount(tool) > 0
    ) {
        continuation.retained_required_tool = true;
        continuation.score += RETAINED_REQUIRED_TOOL_CONTINUATION_SCORE;
    }

    continuation
}

fn open_job_candidate_skip_reason(
    candidate: &OpenJobCandidate,
    citizen: &CitizenCtx,
    pending_claims: &PendingJobClaims,
    behavior_queries: &JobBehaviorQueries,
) -> Option<OpenJobContinuationSkipReason> {
    if pending_claims.is_reserved_by_other(citizen.citizen, candidate.job) {
        return Some(OpenJobContinuationSkipReason::PendingClaim);
    }
    if !candidate.is_available_to(citizen.citizen) {
        return Some(OpenJobContinuationSkipReason::AssignedWorker);
    }
    if !behavior_queries.can_perform(citizen.capabilities, candidate.behavior_key) {
        return Some(OpenJobContinuationSkipReason::MissingCapability);
    }
    None
}

fn record_lower_priority_continuation_telemetry(
    metrics: &mut OpenJobContinuationSearchMetrics,
    settlement_candidates: &SettlementOpenJobCandidates,
    selected_priority_key: OpenJobPriorityKey,
    citizen: &CitizenCtx,
    pending_claims: &PendingJobClaims,
    selection_queries: &OpenJobSelectionQueries<'_, '_, '_>,
    behavior_queries: &JobBehaviorQueries,
) {
    let recent_field_work = resolve_recent_field_work_context(
        citizen,
        selection_queries.job_continuations,
        behavior_queries,
    );
    let fatigue_band = selection_queries
        .fatigue_performance_policy
        .band_for_rest_state(*citizen.needs.get(need_ids::REST));
    for (&priority_key, candidates) in settlement_candidates
        .priority_buckets
        .range(..selected_priority_key)
        .rev()
    {
        for candidate in candidates.values() {
            let continuation = open_job_candidate_continuation_score(
                candidate,
                citizen,
                recent_field_work,
                selection_queries.field_queries,
            );
            if !continuation.is_continuation_candidate() {
                continue;
            }
            metrics.candidates_considered_total += 1;
            let evaluation = evaluate_open_job_candidate(
                candidate,
                priority_key,
                citizen.anchor,
                fatigue_band,
                selection_queries,
                continuation,
            );
            if let Some(skip_reason) =
                open_job_candidate_skip_reason(candidate, citizen, pending_claims, behavior_queries)
            {
                metrics.record_skipped(skip_reason);
                trace_open_job_candidate_decision("skipped", &evaluation, Some(skip_reason));
                continue;
            }
            metrics.affinity_losses_total += 1;
            metrics.record_skipped(OpenJobContinuationSkipReason::HigherPriorityBucket);
            trace_open_job_candidate_decision(
                "skipped",
                &evaluation,
                Some(OpenJobContinuationSkipReason::HigherPriorityBucket),
            );
        }
    }
}

fn trace_open_job_candidate_decision(
    decision: &str,
    evaluation: &OpenJobCandidateEvaluation,
    skip_reason: Option<OpenJobContinuationSkipReason>,
) {
    if !tracing::enabled!(tracing::Level::TRACE) {
        return;
    }

    trace!(
        "    open job {:?}: decision={}, kind={}, field_cell={}, priority_key={}, distance={:.2}, fatigue_penalty={:.2}, adjusted_distance={:.2}, continuation_reason={}, skip_reason={}",
        evaluation.candidate.job,
        decision,
        evaluation.candidate.kind.diagnostic_label(),
        open_job_candidate_field_cell_label(&evaluation.candidate),
        open_job_priority_key_label(evaluation.priority_key),
        evaluation.distance,
        evaluation.fatigue_distance_penalty,
        evaluation.adjusted_distance,
        evaluation.continuation.reason_label(),
        skip_reason.map_or("none", OpenJobContinuationSkipReason::label),
    );
}

fn open_job_candidate_field_cell_label(candidate: &OpenJobCandidate) -> String {
    let Some(field_work) = candidate.field_work else {
        return String::from("none");
    };

    let cell = field_work.target_cell.grid_position().coords();
    format!(
        "field={:?},cell=({}, {}),step={}",
        field_work.field,
        cell.x,
        cell.y,
        field_work.step.diagnostic_label(),
    )
}

fn open_job_priority_key_label(priority_key: OpenJobPriorityKey) -> String {
    format!(
        "labor={},urgency={},deficit={}",
        priority_key.labor_priority, priority_key.urgency, priority_key.target_deficit
    )
}

pub fn trace_find_best_open_job_rejection(
    citizen: &CitizenCtx,
    open_job_index: &SettlementOpenJobCandidateIndex,
    pending_claims: &PendingJobClaims,
    behavior_queries: &JobBehaviorQueries,
    jobs: &JobDecisionQuery,
) {
    let settlement_candidates = open_job_index.settlement(citizen.settlement);
    let settlement_open_jobs =
        settlement_candidates.map_or(0, |candidates| candidates.candidate_count());
    let blocked_jobs = jobs
        .iter()
        .map(JobCtx::from_row)
        .filter(|job| {
            job.settlement == citizen.settlement && job.lifecycle == JobLifecycle::Blocked
        })
        .collect::<Vec<_>>();
    let other_settlement_open_jobs = open_job_index
        .total_candidates()
        .saturating_sub(settlement_open_jobs);
    trace!(
        "  citizen {:?} (settlement={:?}, caps={:?}, needs_haul={}, carry_empty={}, claimed_jobs={:?}, intention={:?}): \
         IDLE — no job found; {} open unclaimed jobs in settlement, {} blocked jobs in settlement, \
         {} in other settlements, {} pending_claims",
        citizen.citizen,
        citizen.settlement,
        citizen.capabilities,
        citizen.needs_public_storage_hauling,
        citizen.carried_inventory.is_empty(),
        citizen.claimed_jobs,
        citizen.current_intention,
        settlement_open_jobs,
        blocked_jobs.len(),
        other_settlement_open_jobs,
        pending_claims.len(),
    );
    let Some(settlement_candidates) = settlement_candidates else {
        return;
    };
    for bucket in settlement_candidates.priority_buckets.values().rev() {
        for job in bucket.values() {
            let rejected_reserved = pending_claims.is_reserved_by_other(citizen.citizen, job.job);
            let rejected_availability = !job.is_available_to(citizen.citizen);
            let rejected_capability =
                !behavior_queries.can_perform(citizen.capabilities, job.behavior_key);
            if rejected_reserved || rejected_availability || rejected_capability {
                trace!(
                    "    job {:?} ({:?}, lifecycle={:?}, assigned_worker={:?}): \
                     REJECTED reserved={}, not_available={}, no_capability={}",
                    job.job,
                    job.kind,
                    JobLifecycle::Open,
                    job.assigned_worker,
                    rejected_reserved,
                    rejected_availability,
                    rejected_capability,
                );
            } else {
                trace!(
                    "    job {:?} ({:?}, lifecycle={:?}): PASSED ALL FILTERS (should have been selected!)",
                    job.job,
                    job.kind,
                    JobLifecycle::Open,
                );
            }
        }
    }
    for job in blocked_jobs {
        trace!(
            "    job {:?} ({:?}, lifecycle={:?}, assigned_worker={:?}): \
             GLOBALLY BLOCKED blocker={:?}",
            job.job, job.kind, job.lifecycle, job.assigned_worker, job.blocked_by,
        );
    }
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenJobCandidateRejectionDiagnostic {
    pub job: Entity,
    pub kind: JobKind,
    pub behavior_key: JobBehaviorKey,
    pub priority_inputs: JobPriorityInputs,
    pub lifecycle: JobLifecycle,
    pub assigned_worker: Option<Entity>,
    pub skip_reason: Option<&'static str>,
    pub distance_bucket: Option<u32>,
    pub lower_priority_than_selected: bool,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockedLifecycleJobDiagnostic {
    pub job: Entity,
    pub kind: JobKind,
    pub assigned_worker: Option<Entity>,
    pub blocked_by: Option<JobBlocker>,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CitizenOpenJobRejectionDiagnostics {
    pub citizen: Entity,
    pub settlement_open_jobs: usize,
    pub other_settlement_open_jobs: usize,
    pub pending_claims: usize,
    pub skipped_pending_claim: usize,
    pub skipped_assigned_worker: usize,
    pub skipped_missing_capability: usize,
    pub skipped_lower_priority_bucket: usize,
    pub skipped_better_candidate: usize,
    pub passed_all_filters: usize,
    pub selected_job: Option<Entity>,
    pub candidates: Vec<OpenJobCandidateRejectionDiagnostic>,
    pub blocked_jobs: Vec<BlockedLifecycleJobDiagnostic>,
}

#[cfg(test)]
fn open_job_skip_reason_label(reason: OpenJobContinuationSkipReason) -> &'static str {
    match reason {
        OpenJobContinuationSkipReason::PendingClaim => "pending-claim",
        OpenJobContinuationSkipReason::AssignedWorker => "assigned-worker",
        OpenJobContinuationSkipReason::MissingCapability => "missing-capability",
        OpenJobContinuationSkipReason::HigherPriorityBucket => "higher-priority-bucket",
        OpenJobContinuationSkipReason::BetterCandidate => "better-candidate",
    }
}

#[cfg(test)]
pub fn collect_find_best_open_job_rejection_diagnostics(
    citizen: &CitizenCtx,
    open_job_index: &SettlementOpenJobCandidateIndex,
    pending_claims: &PendingJobClaims,
    selection_queries: &OpenJobSelectionQueries<'_, '_, '_>,
    behavior_queries: &JobBehaviorQueries,
    jobs: &JobDecisionQuery,
) -> CitizenOpenJobRejectionDiagnostics {
    let settlement_candidates = open_job_index.settlement(citizen.settlement);
    let settlement_open_jobs =
        settlement_candidates.map_or(0, |candidates| candidates.candidate_count());
    let other_settlement_open_jobs = open_job_index
        .total_candidates()
        .saturating_sub(settlement_open_jobs);
    let mut skipped_pending_claim = 0usize;
    let mut skipped_assigned_worker = 0usize;
    let mut skipped_missing_capability = 0usize;
    let mut skipped_lower_priority_bucket = 0usize;
    let mut skipped_better_candidate = 0usize;
    let mut passed_all_filters = 0usize;
    let mut candidates = Vec::new();
    let selected_job = find_best_open_job(
        citizen,
        open_job_index,
        pending_claims,
        selection_queries,
        behavior_queries,
        None,
    )
    .job;
    let selected_priority_key = selected_job.and_then(|job| {
        open_job_index
            .jobs
            .get(&job)
            .map(|indexed| indexed.priority_key)
    });
    let recent_field_work = resolve_recent_field_work_context(
        citizen,
        selection_queries.job_continuations,
        behavior_queries,
    );
    let fatigue_band = selection_queries
        .fatigue_performance_policy
        .band_for_rest_state(*citizen.needs.get(need_ids::REST));
    let selected_evaluation = selected_job.and_then(|job| {
        let indexed = open_job_index.jobs.get(&job)?;
        let continuation = open_job_candidate_continuation_score(
            &indexed.candidate,
            citizen,
            recent_field_work,
            selection_queries.field_queries,
        );
        Some(evaluate_open_job_candidate(
            &indexed.candidate,
            indexed.priority_key,
            citizen.anchor,
            fatigue_band,
            selection_queries,
            continuation,
        ))
    });

    if let Some(settlement_candidates) = settlement_candidates {
        for (&priority_key, bucket) in settlement_candidates.priority_buckets.iter().rev() {
            for candidate in bucket.values() {
                let filter_skip_reason = open_job_candidate_skip_reason(
                    candidate,
                    citizen,
                    pending_claims,
                    behavior_queries,
                );
                let lower_priority_than_selected =
                    selected_priority_key.is_some_and(|selected| priority_key < selected);
                let evaluated = (filter_skip_reason.is_none() && !lower_priority_than_selected)
                    .then(|| {
                        let continuation = open_job_candidate_continuation_score(
                            candidate,
                            citizen,
                            recent_field_work,
                            selection_queries.field_queries,
                        );
                        evaluate_open_job_candidate(
                            candidate,
                            priority_key,
                            citizen.anchor,
                            fatigue_band,
                            selection_queries,
                            continuation,
                        )
                    });
                let skip_reason = match filter_skip_reason {
                    Some(reason) => Some(open_job_skip_reason_label(reason)),
                    None if selected_job == Some(candidate.job) => None,
                    None if lower_priority_than_selected => Some("lower-priority-bucket"),
                    None if selected_evaluation.is_some() => Some("better-candidate"),
                    None => None,
                };
                match skip_reason {
                    Some("pending-claim") => skipped_pending_claim += 1,
                    Some("assigned-worker") => skipped_assigned_worker += 1,
                    Some("missing-capability") => skipped_missing_capability += 1,
                    Some("lower-priority-bucket") => skipped_lower_priority_bucket += 1,
                    Some("better-candidate") => skipped_better_candidate += 1,
                    Some(_) => {}
                    None => {
                        passed_all_filters += 1;
                    }
                }
                candidates.push(OpenJobCandidateRejectionDiagnostic {
                    job: candidate.job,
                    kind: candidate.kind,
                    behavior_key: candidate.behavior_key,
                    priority_inputs: candidate.priority_inputs,
                    lifecycle: JobLifecycle::Open,
                    assigned_worker: candidate.assigned_worker,
                    skip_reason,
                    distance_bucket: evaluated.map(|evaluation| evaluation.distance.floor() as u32),
                    lower_priority_than_selected,
                });
            }
        }
    }

    candidates.sort_by_key(|candidate| {
        (
            -candidate.priority_inputs.labor_priority,
            std::cmp::Reverse(candidate.priority_inputs.urgency),
            -(candidate.priority_inputs.target_deficit as i64),
            candidate.kind.diagnostic_label().to_string(),
            format!("{:?}", candidate.job),
        )
    });

    let mut blocked_jobs = jobs
        .iter()
        .map(JobCtx::from_row)
        .filter(|job| {
            job.settlement == citizen.settlement && job.lifecycle == JobLifecycle::Blocked
        })
        .map(|job| BlockedLifecycleJobDiagnostic {
            job: job.job,
            kind: job.kind,
            assigned_worker: job.assigned_worker,
            blocked_by: job.blocked_by,
        })
        .collect::<Vec<_>>();
    blocked_jobs.sort_by_key(|job| {
        (
            job.kind.diagnostic_label().to_string(),
            format!("{:?}", job.job),
        )
    });

    CitizenOpenJobRejectionDiagnostics {
        citizen: citizen.citizen,
        settlement_open_jobs,
        other_settlement_open_jobs,
        pending_claims: pending_claims.len(),
        skipped_pending_claim,
        skipped_assigned_worker,
        skipped_missing_capability,
        skipped_lower_priority_bucket,
        skipped_better_candidate,
        passed_all_filters,
        selected_job,
        candidates,
        blocked_jobs,
    }
}
