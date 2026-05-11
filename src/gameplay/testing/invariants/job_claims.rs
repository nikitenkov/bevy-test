use super::*;

pub fn collect_job_invariant_violations(world: &mut World, violations: &mut Vec<String>) {
    let jobs = {
        let mut query = world.query_filtered::<(
            Entity,
            &BelongsToSettlement,
            &JobLifecycle,
            Option<&ClaimedByWorker>,
        ), With<SettlementJob>>();
        query
            .iter(world)
            .map(|(entity, belongs_to, lifecycle, claimed_by)| {
                (
                    entity,
                    belongs_to.settlement(),
                    *lifecycle,
                    claimed_by.map(|claimed_by| claimed_by.worker()),
                )
            })
            .collect::<Vec<_>>()
    };

    for (job, settlement, lifecycle, claimed_by) in jobs {
        if lifecycle == JobLifecycle::Claimed && claimed_by.is_none() {
            violations.push(format!(
                "claimed settlement job {} has no active ClaimedByWorker",
                describe_entity(world, job)
            ));
            continue;
        }

        let Some(worker) = claimed_by else {
            continue;
        };

        if lifecycle != JobLifecycle::Claimed {
            violations.push(format!(
                "settlement job {} has lifecycle {:?} but still carries ClaimedByWorker for {}",
                describe_entity(world, job),
                lifecycle,
                describe_entity(world, worker)
            ));
        }

        let Ok(_worker_ref) = world.get_entity(worker) else {
            violations.push(format!(
                "claimed settlement job {} references missing worker {worker:?}",
                describe_entity(world, job)
            ));
            continue;
        };

        let Some(worker_settlement) = world
            .get::<BelongsToSettlement>(worker)
            .map(|belongs_to| belongs_to.settlement())
        else {
            violations.push(format!(
                "claimed settlement job {} references worker {} without BelongsToSettlement",
                describe_entity(world, job),
                describe_entity(world, worker)
            ));
            continue;
        };

        if worker_settlement != settlement {
            violations.push(format!(
                "claimed settlement job {} crosses settlement boundary: job belongs to {}, worker {} belongs to {}",
                describe_entity(world, job),
                describe_entity(world, settlement),
                describe_entity(world, worker),
                describe_entity(world, worker_settlement)
            ));
        }

        if world
            .get::<ClaimedSettlementJobs>(worker)
            .is_none_or(|claimed_jobs| !claimed_jobs.contains(job))
        {
            violations.push(format!(
                "claimed settlement job {} is missing reverse ClaimedSettlementJobs on {}",
                describe_entity(world, job),
                describe_entity(world, worker)
            ));
        }
    }
}
