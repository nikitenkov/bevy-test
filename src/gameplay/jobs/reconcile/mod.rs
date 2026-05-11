use std::cmp::Ordering;

use std::hash::Hash;

use super::{
    ClaimedByWorker, DesiredJob, FieldWorkStep, JobActionability, JobAssignedWorker,
    JobBehaviorKey, JobBlocker, JobBlockerWakeups, JobDestination, JobHarvestDeliverySink, JobKind,
    JobLifecycle, JobPriorityInputs, JobRecipe, JobRecipeExecutionContext, JobRecipeExecutionPhase,
    JobResourceAmount, JobSlotIndex, JobSource, JobUrgency, JobWorkAmount, JobWorkbenchTarget,
    NonTransferJobPayloadQueryItem, PlannerManagedJob, SettlementJobBundle, cancel_job,
    cancel_unless_claimed, normalize_released_claim_lifecycle, sync_job_blocker_component,
    sync_job_blocker_component_with_wakeups, sync_reusable_job_lifecycle_for_actionability,
};
use crate::gameplay::testing::performance::PerformanceCollector;
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransferJobSpec {
    pub settlement: Entity,
    pub source: super::JobEndpoint,
    pub destination: super::JobEndpoint,
    pub resource: ResourceId,
    pub amount: u32,
    pub labor_priority: i32,
    pub urgency: JobUrgency,
    pub target_deficit: u32,
    pub assigned_worker: Option<JobAssignedWorker>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NonTransferJobSpec {
    pub settlement: Entity,
    pub source: super::JobEndpoint,
    pub destination: super::JobEndpoint,
    pub labor_priority: i32,
    pub urgency: JobUrgency,
    pub target_deficit: u32,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ExistingNonTransferJobPayloadRef {
    pub resource_amount: Option<JobResourceAmount>,
    pub work_amount: Option<JobWorkAmount>,
    pub slot_index: Option<JobSlotIndex>,
    pub recipe: Option<JobRecipe>,
    pub execution_context: Option<JobRecipeExecutionContext>,
    pub execution_phase: Option<JobRecipeExecutionPhase>,
    pub harvest_delivery_sink: Option<JobHarvestDeliverySink>,
    pub workbench_target: Option<JobWorkbenchTarget>,
    pub field_work_step: Option<FieldWorkStep>,
    pub field_work_cell: Option<FieldWorkCell>,
    pub assigned_worker: Option<JobAssignedWorker>,
}

pub struct ExistingNonTransferJobPayloadMut<'a> {
    pub resource_amount: Option<Mut<'a, JobResourceAmount>>,
    pub work_amount: Option<Mut<'a, JobWorkAmount>>,
    pub slot_index: Option<Mut<'a, JobSlotIndex>>,
    pub recipe: Option<Mut<'a, JobRecipe>>,
    pub execution_context: Option<Mut<'a, JobRecipeExecutionContext>>,
    pub execution_phase: Option<Mut<'a, JobRecipeExecutionPhase>>,
    pub harvest_delivery_sink: Option<Mut<'a, JobHarvestDeliverySink>>,
    pub workbench_target: Option<Mut<'a, JobWorkbenchTarget>>,
    pub field_work_step: Option<Mut<'a, FieldWorkStep>>,
    pub field_work_cell: Option<Mut<'a, FieldWorkCell>>,
    pub assigned_worker: Option<Mut<'a, JobAssignedWorker>>,
}

impl<'w, 's> NonTransferJobPayloadQueryItem<'w, 's> {
    pub fn as_ref(&self) -> ExistingNonTransferJobPayloadRef {
        ExistingNonTransferJobPayloadRef {
            resource_amount: self.resource_amount.as_deref().copied(),
            work_amount: self.work_amount.as_deref().copied(),
            slot_index: self.slot_index.as_deref().copied(),
            recipe: self.recipe.as_deref().copied(),
            execution_context: self.execution_context.as_deref().copied(),
            execution_phase: self.execution_phase.as_deref().copied(),
            harvest_delivery_sink: self.harvest_delivery_sink.as_deref().copied(),
            workbench_target: self.workbench_target.as_deref().copied(),
            field_work_step: self.field_work_step.as_deref().copied(),
            field_work_cell: self.field_work_cell.as_deref().copied(),
            assigned_worker: self.assigned_worker.as_deref().copied(),
        }
    }

    pub fn as_mut(self) -> ExistingNonTransferJobPayloadMut<'w> {
        ExistingNonTransferJobPayloadMut {
            resource_amount: self.resource_amount,
            work_amount: self.work_amount,
            slot_index: self.slot_index,
            recipe: self.recipe,
            execution_context: self.execution_context,
            execution_phase: self.execution_phase,
            harvest_delivery_sink: self.harvest_delivery_sink,
            workbench_target: self.workbench_target,
            field_work_step: self.field_work_step,
            field_work_cell: self.field_work_cell,
            assigned_worker: self.assigned_worker,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DesiredNonTransferPayload {
    pub resource_amount: Option<JobResourceAmount>,
    pub work_amount: Option<JobWorkAmount>,
    pub slot_index: Option<JobSlotIndex>,
    pub recipe: Option<JobRecipe>,
    pub execution_context: Option<JobRecipeExecutionContext>,
    pub execution_phase: Option<JobRecipeExecutionPhase>,
    pub harvest_delivery_sink: Option<JobHarvestDeliverySink>,
    pub workbench_target: Option<JobWorkbenchTarget>,
    pub field_work_step: Option<FieldWorkStep>,
    pub field_work_cell: Option<FieldWorkCell>,
    pub assigned_worker: Option<JobAssignedWorker>,
}

#[derive(Clone, Copy)]
pub struct JobSyncInstrumentation<'a> {
    perf_collector: Option<&'a PerformanceCollector>,
    metric_group: &'static str,
}

impl<'a> JobSyncInstrumentation<'a> {
    pub const fn new(
        perf_collector: Option<&'a PerformanceCollector>,
        metric_group: &'static str,
    ) -> Self {
        Self {
            perf_collector,
            metric_group,
        }
    }

    pub fn increment(self, counter: &str) {
        if let Some(perf_collector) = self.perf_collector {
            perf_collector.increment_counter(self.metric_group, counter);
        }
    }

    fn increment_labelled(self, prefix: &str, label: &str) {
        if let Some(perf_collector) = self.perf_collector {
            perf_collector.increment_counter(self.metric_group, &format!("{prefix}_{label}_total"));
        }
    }

    pub fn record_blocked_job(self, kind: JobKind, blocker: JobBlocker) {
        self.increment("blocked_jobs");
        self.increment_labelled("blocked_jobs_family", kind.perf_counter_label());
        self.increment_labelled("blocked_jobs_reason", blocker.perf_counter_label());
        for wakeup in JobBlockerWakeups::for_blocker(blocker).iter().copied() {
            self.increment_labelled("blocked_wakeup_causes", wakeup.perf_counter_label());
            self.increment_labelled(
                &format!("blocked_wakeup_reason_{}", blocker.perf_counter_label()),
                wakeup.perf_counter_label(),
            );
        }
    }

    pub fn record_blocker_transition(
        self,
        kind: JobKind,
        previous_blocker: JobBlocker,
        next_blocker: JobBlocker,
    ) {
        self.increment("blocker_transitions");
        self.increment_labelled("blocker_transitions_family", kind.perf_counter_label());
        self.increment_labelled(
            &format!(
                "blocker_transitions_from_{}",
                previous_blocker.perf_counter_label()
            ),
            next_blocker.perf_counter_label(),
        );
        for wakeup in JobBlockerWakeups::for_blocker(next_blocker).iter().copied() {
            self.increment_labelled("blocked_wakeup_causes", wakeup.perf_counter_label());
            self.increment_labelled(
                &format!(
                    "blocked_wakeup_reason_{}",
                    next_blocker.perf_counter_label()
                ),
                wakeup.perf_counter_label(),
            );
        }
    }

    pub fn record_reopened_job(self, kind: JobKind, blocker: Option<JobBlocker>) {
        self.increment("reopened_jobs");
        self.increment_labelled("reopened_jobs_family", kind.perf_counter_label());
        if let Some(blocker) = blocker {
            self.increment_labelled("reopened_jobs_reason", blocker.perf_counter_label());
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferIdentityEntity {
    Source,
    Destination,
}

pub trait JobFamilyDescriptor {
    type Key: Eq + Hash;
    type Desired: DesiredJob<Identity = Self::Key>;

    const JOB_KIND: JobKind;
    fn job_name(
        desired: &Self::Desired,
        resource_catalog: &ResourceCatalog,
        node_catalog: &NodeCatalog,
        recipe_catalog: &RecipeCatalog,
        construction_catalog: &ConstructionCatalog,
    ) -> String;
}

pub trait TransferJobFamilyDescriptor: JobFamilyDescriptor {
    type ExtraComponents: Bundle;

    fn extract_key(
        settlement: Entity,
        source: &JobSource,
        destination: &JobDestination,
        resource_amount: &JobResourceAmount,
        recipe: Option<&JobRecipe>,
    ) -> Option<Self::Key>;

    fn transfer_spec(desired: &Self::Desired) -> TransferJobSpec;

    fn extra_components(desired: Self::Desired) -> Self::ExtraComponents;
}

pub trait NonTransferJobFamilyDescriptor: JobFamilyDescriptor {
    fn extract_key(
        settlement: Entity,
        source: &JobSource,
        payload: ExistingNonTransferJobPayloadRef,
    ) -> Option<Self::Key>;

    fn non_transfer_spec(desired: &Self::Desired) -> NonTransferJobSpec;

    fn desired_payload(desired: &Self::Desired) -> DesiredNonTransferPayload;

    fn apply_payload(
        entity_commands: &mut EntityCommands,
        payload: ExistingNonTransferJobPayloadMut<'_>,
        desired: &Self::Desired,
    );

    fn spawn_payload(entity_commands: &mut EntityCommands, desired: Self::Desired);
}

pub fn apply_transfer_job_spec(
    source: &mut JobSource,
    destination: &mut JobDestination,
    resource_amount: &mut JobResourceAmount,
    priority_inputs: &mut JobPriorityInputs,
    job_kind: JobKind,
    spec: TransferJobSpec,
) {
    *source = JobSource(spec.source);
    *destination = JobDestination(spec.destination);
    *resource_amount = JobResourceAmount {
        resource: spec.resource,
        amount: spec.amount,
    };
    *priority_inputs = JobPriorityInputs::new_with_urgency(
        job_kind.work_category(),
        spec.labor_priority,
        spec.urgency,
        spec.target_deficit,
    );
}

pub fn spawn_transfer_job<B: Bundle>(
    commands: &mut Commands,
    job_name: impl Into<String>,
    job_kind: JobKind,
    spec: TransferJobSpec,
    actionability: JobActionability,
    extra_components: B,
) {
    let settlement = spec.settlement;
    let assigned_worker = spec.assigned_worker;
    let mut entity_commands = commands.spawn((
        SettlementJobBundle::new(job_name, settlement),
        PlannerManagedJob,
        job_kind,
        job_kind.behavior_key(),
        actionability.lifecycle(),
        JobSource(spec.source),
        JobDestination(spec.destination),
        JobResourceAmount {
            resource: spec.resource,
            amount: spec.amount,
        },
        JobPriorityInputs::new_with_urgency(
            job_kind.work_category(),
            spec.labor_priority,
            spec.urgency,
            spec.target_deficit,
        ),
        extra_components,
    ));
    sync_optional_component(&mut entity_commands, None, assigned_worker);
    sync_job_blocker_component(&mut entity_commands, actionability.blocker());
    debug!(target: "jobs", kind = ?job_kind, settlement = ?settlement, "job spawned");
}

pub fn report_job_key_extraction_failure(planner_managed: bool, entity: Entity, job_kind: JobKind) {
    if planner_managed {
        warn!(target: "jobs", entity = ?entity, kind = ?job_kind, "job key extraction failed");
    } else {
        debug!(
            target: "jobs",
            entity = ?entity,
            kind = ?job_kind,
            "job key extraction failed for unmanaged job"
        );
    }
}

pub fn sync_optional_component<T: Component>(
    entity_commands: &mut EntityCommands,
    existing: Option<Mut<T>>,
    desired: Option<T>,
) {
    match (existing, desired) {
        (Some(mut existing), Some(desired)) => *existing = desired,
        (Some(_), None) => {
            entity_commands.remove::<T>();
        }
        (None, Some(desired)) => {
            entity_commands.insert(desired);
        }
        (None, None) => {}
    }
}

pub fn sync_job_behavior_key(
    entity_commands: &mut EntityCommands,
    existing: Option<Mut<JobBehaviorKey>>,
    desired: JobBehaviorKey,
) -> bool {
    match existing {
        Some(mut existing) if *existing != desired => {
            *existing = desired;
            true
        }
        Some(_) => false,
        None => {
            entity_commands.insert(desired);
            true
        }
    }
}

pub fn apply_non_transfer_payload_components(
    entity_commands: &mut EntityCommands,
    payload: ExistingNonTransferJobPayloadMut<'_>,
    desired: DesiredNonTransferPayload,
) {
    sync_optional_component(
        entity_commands,
        payload.resource_amount,
        desired.resource_amount,
    );
    sync_optional_component(entity_commands, payload.work_amount, desired.work_amount);
    sync_optional_component(entity_commands, payload.slot_index, desired.slot_index);
    sync_optional_component(entity_commands, payload.recipe, desired.recipe);
    sync_optional_component(
        entity_commands,
        payload.execution_context,
        desired.execution_context,
    );
    sync_optional_component(
        entity_commands,
        payload.execution_phase,
        desired.execution_phase,
    );
    sync_optional_component(
        entity_commands,
        payload.harvest_delivery_sink,
        desired.harvest_delivery_sink,
    );
    sync_optional_component(
        entity_commands,
        payload.workbench_target,
        desired.workbench_target,
    );
    sync_optional_component(
        entity_commands,
        payload.field_work_step,
        desired.field_work_step,
    );
    sync_optional_component(
        entity_commands,
        payload.field_work_cell,
        desired.field_work_cell,
    );
    sync_optional_component(
        entity_commands,
        payload.assigned_worker,
        desired.assigned_worker,
    );
}

pub fn payload_matches_desired(
    existing: ExistingNonTransferJobPayloadRef,
    desired: DesiredNonTransferPayload,
) -> bool {
    existing.resource_amount == desired.resource_amount
        && existing.work_amount == desired.work_amount
        && existing.slot_index == desired.slot_index
        && existing.recipe == desired.recipe
        && existing.execution_context == desired.execution_context
        && existing.execution_phase == desired.execution_phase
        && existing.harvest_delivery_sink == desired.harvest_delivery_sink
        && existing.workbench_target == desired.workbench_target
        && existing.field_work_step == desired.field_work_step
        && existing.field_work_cell == desired.field_work_cell
        && existing.assigned_worker == desired.assigned_worker
}

#[allow(clippy::too_many_arguments)]
pub fn apply_non_transfer_job_spec<F: NonTransferJobFamilyDescriptor>(
    entity_commands: &mut EntityCommands,
    source: &mut JobSource,
    destination: &mut JobDestination,
    payload: ExistingNonTransferJobPayloadMut<'_>,
    priority_inputs: &mut JobPriorityInputs,
    job_kind: JobKind,
    spec: NonTransferJobSpec,
    desired: &F::Desired,
) {
    *source = JobSource(spec.source);
    *destination = JobDestination(spec.destination);
    F::apply_payload(entity_commands, payload, desired);
    *priority_inputs = JobPriorityInputs::new_with_urgency(
        job_kind.work_category(),
        spec.labor_priority,
        spec.urgency,
        spec.target_deficit,
    );
}

pub fn spawn_non_transfer_job<F: NonTransferJobFamilyDescriptor>(
    commands: &mut Commands,
    job_name: impl Into<String>,
    job_kind: JobKind,
    spec: NonTransferJobSpec,
    actionability: JobActionability,
    desired: F::Desired,
) {
    let settlement = spec.settlement;
    let blocker_wakeups = <F::Desired as super::desired::DesiredJob>::blocker_wakeups(&desired);
    let mut entity_commands = commands.spawn((
        SettlementJobBundle::new(job_name, settlement),
        PlannerManagedJob,
        job_kind,
        job_kind.behavior_key(),
        actionability.lifecycle(),
        JobSource(spec.source),
        JobDestination(spec.destination),
        JobPriorityInputs::new_with_urgency(
            job_kind.work_category(),
            spec.labor_priority,
            spec.urgency,
            spec.target_deficit,
        ),
    ));

    sync_job_blocker_component_with_wakeups(
        &mut entity_commands,
        actionability.blocker(),
        blocker_wakeups,
    );
    F::spawn_payload(&mut entity_commands, desired);
    debug!(target: "jobs", kind = ?job_kind, settlement = ?settlement, "job spawned");
}

pub fn sync_job_family<K, D, I, R, O, S>(
    commands: &mut Commands,
    existing_jobs: I,
    desired_jobs: HashMap<K, D>,
    mut reconcile_existing_job: R,
    compare_desired_jobs: O,
    mut spawn_desired_job: S,
) where
    K: Eq + Hash,
    I: IntoIterator,
    R: FnMut(&mut Commands, I::Item, &mut HashMap<K, D>),
    O: FnMut(&D, &D) -> Ordering,
    S: FnMut(&mut Commands, D),
{
    let mut desired_jobs = desired_jobs;
    for existing_job in existing_jobs {
        reconcile_existing_job(commands, existing_job, &mut desired_jobs);
    }

    for desired_job in sorted_desired_jobs(desired_jobs, compare_desired_jobs) {
        spawn_desired_job(commands, desired_job);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn reconcile_desired_job<K, D>(
    commands: &mut Commands,
    instrumentation: JobSyncInstrumentation<'_>,
    entity: Entity,
    lifecycle: &mut JobLifecycle,
    blocked_by: Option<JobBlocker>,
    claimed_by: Option<&ClaimedByWorker>,
    desired_jobs: &mut HashMap<K, D>,
    key: &K,
    kind: JobKind,
    apply: impl FnOnce(&mut EntityCommands, D) -> bool,
) where
    K: Eq + Hash,
    D: super::desired::DesiredJob,
{
    if let Some(desired) = desired_jobs.remove(key) {
        let actionability = <D as super::desired::DesiredJob>::actionability(&desired);
        let blocker_wakeups = <D as super::desired::DesiredJob>::blocker_wakeups(&desired);
        let mut entity_commands = commands.entity(entity);
        let updated = apply(&mut entity_commands, desired);
        let previous_lifecycle = *lifecycle;
        if updated {
            instrumentation.increment("updated_jobs");
        }
        let _released_claim = normalize_released_claim_lifecycle(lifecycle, claimed_by);
        let transition =
            sync_reusable_job_lifecycle_for_actionability(lifecycle, kind, actionability);
        let blocker = actionability
            .blocker()
            .filter(|_| *lifecycle == JobLifecycle::Blocked);
        match transition {
            Some(JobLifecycle::Open) => instrumentation.record_reopened_job(kind, blocked_by),
            Some(JobLifecycle::Blocked) => {
                if let Some(blocker) = blocker {
                    instrumentation.record_blocked_job(kind, blocker);
                }
            }
            _ => {
                if previous_lifecycle == JobLifecycle::Blocked
                    && let (Some(previous_blocker), Some(next_blocker)) = (blocked_by, blocker)
                    && previous_blocker != next_blocker
                {
                    instrumentation.record_blocker_transition(kind, previous_blocker, next_blocker);
                }
            }
        }
        sync_job_blocker_component_with_wakeups(&mut entity_commands, blocker, blocker_wakeups);
    } else {
        let preserved = cancel_unless_claimed(commands, entity, lifecycle, claimed_by);
        if preserved {
            instrumentation.increment("preserved_claimed_jobs");
        } else {
            instrumentation.increment("removed_jobs");
            debug!(target: "jobs", entity = ?entity, "job cancelled: not in desired set");
        }
    }
}

pub fn sorted_desired_jobs<K, D>(
    desired_jobs: HashMap<K, D>,
    mut compare: impl FnMut(&D, &D) -> Ordering,
) -> Vec<D> {
    let mut desired_jobs: Vec<_> = desired_jobs.into_values().collect();
    desired_jobs.sort_by(|left, right| compare(left, right));
    desired_jobs
}

mod non_transfer;
mod transfer;

pub use non_transfer::{
    sync_non_transfer_job_family, sync_non_transfer_job_family_for_settlements,
};
pub use transfer::{sync_transfer_job_family, sync_transfer_job_family_for_settlements};

#[cfg(test)]
mod tests;
