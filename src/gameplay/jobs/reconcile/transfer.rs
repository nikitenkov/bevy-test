use super::{
    JobSyncInstrumentation, TransferJobFamilyDescriptor, apply_transfer_job_spec, cancel_job,
    report_job_key_extraction_failure, spawn_transfer_job,
};
use crate::gameplay::jobs::TransferJobQuery;
use crate::prelude::*;

#[allow(clippy::too_many_arguments)]
pub fn sync_transfer_job_family<F>(
    commands: &mut Commands,
    perf_collector: Option<&PerformanceCollector>,
    metric_group: &'static str,
    existing_jobs: &mut TransferJobQuery<'_, '_>,
    desired_jobs: HashMap<F::Key, F::Desired>,
    resource_catalog: &ResourceCatalog,
    node_catalog: &NodeCatalog,
    recipe_catalog: &RecipeCatalog,
    construction_catalog: &ConstructionCatalog,
) where
    F: TransferJobFamilyDescriptor,
{
    let instrumentation = JobSyncInstrumentation::new(perf_collector, metric_group);
    super::sync_job_family(
        commands,
        existing_jobs,
        desired_jobs,
        |commands,
         mut existing_job: <TransferJobQuery<'_, '_> as IntoIterator>::Item,
         desired_jobs| {
            if *existing_job.kind != F::JOB_KIND {
                return;
            }
            super::sync_job_behavior_key(
                &mut commands.entity(existing_job.entity),
                existing_job.behavior_key,
                F::JOB_KIND.behavior_key(),
            );

            let Some(key) = F::extract_key(
                existing_job.belongs_to.settlement(),
                &existing_job.source,
                &existing_job.destination,
                &existing_job.resource_amount,
                existing_job.recipe,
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
                |_entity_commands, desired: F::Desired| {
                    let desired_spec = F::transfer_spec(&desired);
                    let desired_priority_inputs = JobPriorityInputs::new_with_urgency(
                        F::JOB_KIND.work_category(),
                        desired_spec.labor_priority,
                        desired_spec.urgency,
                        desired_spec.target_deficit,
                    );
                    let updated = existing_job.source.0 != desired_spec.source
                        || existing_job.destination.0 != desired_spec.destination
                        || *existing_job.resource_amount
                            != JobResourceAmount {
                                resource: desired_spec.resource,
                                amount: desired_spec.amount,
                            }
                        || *existing_job.priority_inputs != desired_priority_inputs
                        || existing_job.assigned_worker.as_deref().copied()
                            != desired_spec.assigned_worker;
                    apply_transfer_job_spec(
                        &mut existing_job.source,
                        &mut existing_job.destination,
                        &mut existing_job.resource_amount,
                        &mut existing_job.priority_inputs,
                        F::JOB_KIND,
                        desired_spec,
                    );
                    super::sync_optional_component(
                        _entity_commands,
                        existing_job.assigned_worker,
                        desired_spec.assigned_worker,
                    );
                    updated
                },
            );
        },
        |left, right| left.cmp(right),
        |commands, desired: F::Desired| {
            instrumentation.increment("created_jobs");
            let actionability =
                <F::Desired as super::super::desired::DesiredJob>::actionability(&desired);
            if let Some(blocker) = actionability.blocker() {
                instrumentation.record_blocked_job(F::JOB_KIND, blocker);
            }
            spawn_transfer_job(
                commands,
                F::job_name(
                    &desired,
                    resource_catalog,
                    node_catalog,
                    recipe_catalog,
                    construction_catalog,
                ),
                F::JOB_KIND,
                F::transfer_spec(&desired),
                actionability,
                F::extra_components(desired),
            );
        },
    );
}

#[allow(clippy::too_many_arguments)]
pub fn sync_transfer_job_family_for_settlements<F>(
    commands: &mut Commands,
    perf_collector: Option<&PerformanceCollector>,
    metric_group: &'static str,
    existing_jobs: &mut TransferJobQuery<'_, '_>,
    desired_jobs: HashMap<F::Key, F::Desired>,
    settlements: &BTreeSet<Entity>,
    resource_catalog: &ResourceCatalog,
    node_catalog: &NodeCatalog,
    recipe_catalog: &RecipeCatalog,
    construction_catalog: &ConstructionCatalog,
) where
    F: TransferJobFamilyDescriptor,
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
         mut existing_job: <TransferJobQuery<'_, '_> as IntoIterator>::Item,
         desired_jobs| {
            if *existing_job.kind != F::JOB_KIND
                || !settlements.contains(&existing_job.belongs_to.settlement())
            {
                return;
            }
            super::sync_job_behavior_key(
                &mut commands.entity(existing_job.entity),
                existing_job.behavior_key,
                F::JOB_KIND.behavior_key(),
            );

            let Some(key) = F::extract_key(
                existing_job.belongs_to.settlement(),
                &existing_job.source,
                &existing_job.destination,
                &existing_job.resource_amount,
                existing_job.recipe,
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
                |_entity_commands, desired: F::Desired| {
                    let desired_spec = F::transfer_spec(&desired);
                    let desired_priority_inputs = JobPriorityInputs::new_with_urgency(
                        F::JOB_KIND.work_category(),
                        desired_spec.labor_priority,
                        desired_spec.urgency,
                        desired_spec.target_deficit,
                    );
                    let updated = existing_job.source.0 != desired_spec.source
                        || existing_job.destination.0 != desired_spec.destination
                        || *existing_job.resource_amount
                            != JobResourceAmount {
                                resource: desired_spec.resource,
                                amount: desired_spec.amount,
                            }
                        || *existing_job.priority_inputs != desired_priority_inputs
                        || existing_job.assigned_worker.as_deref().copied()
                            != desired_spec.assigned_worker;
                    apply_transfer_job_spec(
                        &mut existing_job.source,
                        &mut existing_job.destination,
                        &mut existing_job.resource_amount,
                        &mut existing_job.priority_inputs,
                        F::JOB_KIND,
                        desired_spec,
                    );
                    super::sync_optional_component(
                        _entity_commands,
                        existing_job.assigned_worker,
                        desired_spec.assigned_worker,
                    );
                    updated
                },
            );
        },
        |left, right| left.cmp(right),
        |commands, desired: F::Desired| {
            instrumentation.increment("created_jobs");
            let actionability =
                <F::Desired as super::super::desired::DesiredJob>::actionability(&desired);
            if let Some(blocker) = actionability.blocker() {
                instrumentation.record_blocked_job(F::JOB_KIND, blocker);
            }
            spawn_transfer_job(
                commands,
                F::job_name(
                    &desired,
                    resource_catalog,
                    node_catalog,
                    recipe_catalog,
                    construction_catalog,
                ),
                F::JOB_KIND,
                F::transfer_spec(&desired),
                actionability,
                F::extra_components(desired),
            );
        },
    );
}
