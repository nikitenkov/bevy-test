use super::{
    JobSyncInstrumentation, NonTransferJobFamilyDescriptor, apply_non_transfer_job_spec,
    cancel_job, payload_matches_desired, report_job_key_extraction_failure, spawn_non_transfer_job,
};
use crate::gameplay::jobs::NonTransferJobQuery;
use crate::prelude::*;

#[allow(clippy::too_many_arguments)]
pub fn sync_non_transfer_job_family<F>(
    commands: &mut Commands,
    perf_collector: Option<&PerformanceCollector>,
    metric_group: &'static str,
    existing_jobs: &mut NonTransferJobQuery<'_, '_>,
    desired_jobs: HashMap<F::Key, F::Desired>,
    resource_catalog: &ResourceCatalog,
    node_catalog: &NodeCatalog,
    recipe_catalog: &RecipeCatalog,
    construction_catalog: &ConstructionCatalog,
) where
    F: NonTransferJobFamilyDescriptor,
{
    let instrumentation = JobSyncInstrumentation::new(perf_collector, metric_group);
    super::sync_job_family(
        commands,
        existing_jobs,
        desired_jobs,
        |commands,
         mut existing_job: <NonTransferJobQuery<'_, '_> as IntoIterator>::Item,
         desired_jobs| {
            if *existing_job.kind != F::JOB_KIND {
                return;
            }
            super::sync_job_behavior_key(
                &mut commands.entity(existing_job.entity),
                existing_job.behavior_key,
                F::JOB_KIND.behavior_key(),
            );

            let payload_ref = existing_job.payload.as_ref();
            let Some(key) = F::extract_key(
                existing_job.belongs_to.settlement(),
                &existing_job.source,
                payload_ref,
            ) else {
                report_job_key_extraction_failure(
                    existing_job.planner_managed,
                    existing_job.entity,
                    F::JOB_KIND,
                );
                instrumentation.increment("key_extraction_failures");
                instrumentation.increment("cancelled_jobs");
                cancel_job(commands, existing_job.entity, &mut existing_job.lifecycle);
                return;
            };

            super::reconcile_desired_job(
                commands,
                instrumentation,
                existing_job.entity,
                &mut existing_job.lifecycle,
                existing_job
                    .blocked_by
                    .copied()
                    .map(super::super::JobBlockedBy::blocker),
                existing_job.claimed_by,
                desired_jobs,
                &key,
                F::JOB_KIND,
                |entity_commands, desired: F::Desired| {
                    let desired_spec = F::non_transfer_spec(&desired);
                    let desired_payload = F::desired_payload(&desired);
                    let desired_priority_inputs = JobPriorityInputs::new_with_urgency(
                        F::JOB_KIND.work_category(),
                        desired_spec.labor_priority,
                        desired_spec.urgency,
                        desired_spec.target_deficit,
                    );
                    let updated = existing_job.source.0 != desired_spec.source
                        || existing_job.destination.0 != desired_spec.destination
                        || *existing_job.priority_inputs != desired_priority_inputs
                        || !payload_matches_desired(payload_ref, desired_payload);
                    apply_non_transfer_job_spec::<F>(
                        entity_commands,
                        &mut existing_job.source,
                        &mut existing_job.destination,
                        existing_job.payload.as_mut(),
                        &mut existing_job.priority_inputs,
                        F::JOB_KIND,
                        desired_spec,
                        &desired,
                    );
                    updated
                },
            );
        },
        |left, right| left.cmp(right),
        |commands, desired: F::Desired| {
            instrumentation.increment("created_jobs");
            let spec = F::non_transfer_spec(&desired);
            let actionability =
                <F::Desired as super::super::desired::DesiredJob>::actionability(&desired);
            if let Some(blocker) = actionability.blocker() {
                instrumentation.record_blocked_job(F::JOB_KIND, blocker);
            }
            spawn_non_transfer_job::<F>(
                commands,
                F::job_name(
                    &desired,
                    resource_catalog,
                    node_catalog,
                    recipe_catalog,
                    construction_catalog,
                ),
                F::JOB_KIND,
                spec,
                actionability,
                desired,
            );
        },
    );
}

#[allow(clippy::too_many_arguments)]
pub fn sync_non_transfer_job_family_for_settlements<F>(
    commands: &mut Commands,
    perf_collector: Option<&PerformanceCollector>,
    metric_group: &'static str,
    existing_jobs: &mut NonTransferJobQuery<'_, '_>,
    desired_jobs: HashMap<F::Key, F::Desired>,
    settlements: &BTreeSet<Entity>,
    reuse_terminal_jobs: bool,
    resource_catalog: &ResourceCatalog,
    node_catalog: &NodeCatalog,
    recipe_catalog: &RecipeCatalog,
    construction_catalog: &ConstructionCatalog,
) where
    F: NonTransferJobFamilyDescriptor,
{
    if settlements.is_empty() {
        return;
    }
    let instrumentation = JobSyncInstrumentation::new(perf_collector, metric_group);

    super::sync_job_family(
        commands,
        existing_jobs,
        desired_jobs,
        |commands,
         mut existing_job: <NonTransferJobQuery<'_, '_> as IntoIterator>::Item,
         desired_jobs| {
            if *existing_job.kind != F::JOB_KIND
                || !settlements.contains(&existing_job.belongs_to.settlement())
            {
                return;
            }
            if !reuse_terminal_jobs && existing_job.lifecycle.is_terminal() {
                return;
            }
            super::sync_job_behavior_key(
                &mut commands.entity(existing_job.entity),
                existing_job.behavior_key,
                F::JOB_KIND.behavior_key(),
            );

            let payload_ref = existing_job.payload.as_ref();
            let Some(key) = F::extract_key(
                existing_job.belongs_to.settlement(),
                &existing_job.source,
                payload_ref,
            ) else {
                report_job_key_extraction_failure(
                    existing_job.planner_managed,
                    existing_job.entity,
                    F::JOB_KIND,
                );
                instrumentation.increment("key_extraction_failures");
                instrumentation.increment("cancelled_jobs");
                cancel_job(commands, existing_job.entity, &mut existing_job.lifecycle);
                return;
            };

            super::reconcile_desired_job(
                commands,
                instrumentation,
                existing_job.entity,
                &mut existing_job.lifecycle,
                existing_job
                    .blocked_by
                    .copied()
                    .map(super::super::JobBlockedBy::blocker),
                existing_job.claimed_by,
                desired_jobs,
                &key,
                F::JOB_KIND,
                |entity_commands, desired: F::Desired| {
                    let desired_spec = F::non_transfer_spec(&desired);
                    let desired_payload = F::desired_payload(&desired);
                    let desired_priority_inputs = JobPriorityInputs::new_with_urgency(
                        F::JOB_KIND.work_category(),
                        desired_spec.labor_priority,
                        desired_spec.urgency,
                        desired_spec.target_deficit,
                    );
                    let updated = existing_job.source.0 != desired_spec.source
                        || existing_job.destination.0 != desired_spec.destination
                        || *existing_job.priority_inputs != desired_priority_inputs
                        || !payload_matches_desired(payload_ref, desired_payload);
                    apply_non_transfer_job_spec::<F>(
                        entity_commands,
                        &mut existing_job.source,
                        &mut existing_job.destination,
                        existing_job.payload.as_mut(),
                        &mut existing_job.priority_inputs,
                        F::JOB_KIND,
                        desired_spec,
                        &desired,
                    );
                    updated
                },
            );
        },
        |left, right| left.cmp(right),
        |commands, desired: F::Desired| {
            instrumentation.increment("created_jobs");
            let spec = F::non_transfer_spec(&desired);
            let actionability =
                <F::Desired as super::super::desired::DesiredJob>::actionability(&desired);
            if let Some(blocker) = actionability.blocker() {
                instrumentation.record_blocked_job(F::JOB_KIND, blocker);
            }
            spawn_non_transfer_job::<F>(
                commands,
                F::job_name(
                    &desired,
                    resource_catalog,
                    node_catalog,
                    recipe_catalog,
                    construction_catalog,
                ),
                F::JOB_KIND,
                spec,
                actionability,
                desired,
            );
        },
    );
}
