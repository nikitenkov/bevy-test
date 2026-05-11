use std::time::Duration;

use crate::gameplay::construction::components::RemainingConstructionWork;
use crate::gameplay::construction::prelude::{BuildingContentId, ConstructionState};
use crate::gameplay::jobs::{JobEndpoint, JobKind, JobLifecycle, JobWorkAmount};
use crate::gameplay::settlement::{ResourceId, ResourceSummary, SettlementBuildQueue};
use crate::gameplay::testing::{
    capture::{
        capture_entity_resource_amount, capture_settlement_resource_summary,
        collect_construction_snapshot, collect_settlement_job_snapshots,
        collect_site_job_snapshots,
    },
    inspectors::{
        TestingJobSnapshot, TestingWorkerSnapshot, collect_worker_snapshots, format_worker_snapshot,
    },
    runtime::GameplayStepDriver,
};
use crate::gameplay::world::GridPosition;
use crate::prelude::*;

use super::progression::GuidedProbeWindow;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioBuildCompletionSpec {
    pub building: BuildingContentId,
    pub anchor: GridPosition,
    pub tracked_resource: ResourceId,
    pub seconds: usize,
    pub context: String,
}

impl ScenarioBuildCompletionSpec {
    pub fn new(
        building: BuildingContentId,
        anchor: GridPosition,
        tracked_resource: ResourceId,
        seconds: usize,
        context: impl Into<String>,
    ) -> Self {
        Self {
            building,
            anchor,
            tracked_resource,
            seconds,
            context: context.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioBuildPlacementSnapshot {
    pub site: ScenarioBuildSitePresence,
    pub build_queue: ScenarioBuildQueueState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScenarioBuildSitePresence {
    Missing,
    Present,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScenarioBuildQueueState {
    MissingBuilding,
    ContainsBuilding,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioBuildJobSnapshot(pub TestingJobSnapshot);

#[derive(Debug, Clone, PartialEq)]
pub struct ScenarioBuildCompletionSnapshot {
    pub tracked_storage_summary: Option<ResourceSummary>,
    pub delivered_tracked_resource: Option<u32>,
    pub remaining_work: Option<RemainingConstructionWork>,
    pub related_jobs: Vec<ScenarioBuildJobSnapshot>,
    pub all_settlement_jobs: Vec<ScenarioBuildJobSnapshot>,
    pub workers: Vec<TestingWorkerSnapshot>,
    pub status: ScenarioBuildStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScenarioBuildStatus {
    Missing,
    Site(ConstructionState),
    Completed,
    CompletedWithLingeringSite(ConstructionState),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ScenarioBuildProgressSnapshot {
    delivered_tracked_resource: Option<u32>,
    remaining_work: Option<RemainingConstructionWork>,
    related_jobs: Vec<ScenarioBuildJobSnapshot>,
    status: ScenarioBuildStatus,
}

impl ScenarioBuildCompletionSnapshot {
    fn progress_snapshot(&self) -> ScenarioBuildProgressSnapshot {
        ScenarioBuildProgressSnapshot {
            delivered_tracked_resource: self.delivered_tracked_resource,
            remaining_work: self.remaining_work,
            related_jobs: self.related_jobs.clone(),
            status: self.status,
        }
    }
}

pub fn collect_build_placement_snapshot(
    world: &mut World,
    settlement: Entity,
    building: BuildingContentId,
    anchor: GridPosition,
) -> ScenarioBuildPlacementSnapshot {
    let construction = collect_construction_snapshot(world, building.clone(), anchor);
    ScenarioBuildPlacementSnapshot {
        site: if construction.site.is_some() {
            ScenarioBuildSitePresence::Present
        } else {
            ScenarioBuildSitePresence::Missing
        },
        build_queue: if world
            .entity(settlement)
            .get::<SettlementBuildQueue>()
            .is_some_and(|queue| queue.iter().any(|entry| entry.building == building))
        {
            ScenarioBuildQueueState::ContainsBuilding
        } else {
            ScenarioBuildQueueState::MissingBuilding
        },
    }
}

pub fn collect_build_completion_snapshot(
    world: &mut World,
    settlement: Entity,
    building: BuildingContentId,
    anchor: GridPosition,
    tracked_resource: ResourceId,
) -> ScenarioBuildCompletionSnapshot {
    let construction = collect_construction_snapshot(world, building, anchor);
    let all_settlement_jobs = collect_settlement_job_snapshots(world, settlement)
        .into_iter()
        .map(ScenarioBuildJobSnapshot)
        .collect();
    let workers = collect_worker_snapshots(world, settlement);

    ScenarioBuildCompletionSnapshot {
        tracked_storage_summary: capture_settlement_resource_summary(
            world,
            settlement,
            tracked_resource,
        ),
        delivered_tracked_resource: construction
            .site
            .and_then(|site| capture_entity_resource_amount(world, site, tracked_resource)),
        remaining_work: construction.remaining_work,
        related_jobs: construction
            .site
            .map_or_else(Vec::new, |site| collect_site_job_snapshots(world, site))
            .into_iter()
            .map(ScenarioBuildJobSnapshot)
            .collect(),
        all_settlement_jobs,
        workers,
        status: match (construction.state, construction.completed_building_present) {
            (None, false) => ScenarioBuildStatus::Missing,
            (Some(state), false) => ScenarioBuildStatus::Site(state),
            (None, true) => ScenarioBuildStatus::Completed,
            (Some(state), true) => ScenarioBuildStatus::CompletedWithLingeringSite(state),
        },
    }
}

pub fn assert_runtime_placed_building_completes(
    app: &mut App,
    settlement: Entity,
    building: BuildingContentId,
    anchor: GridPosition,
    tracked_resource: ResourceId,
    seconds: usize,
    context: &str,
) {
    assert_runtime_placed_building_completes_with_spec(
        app,
        settlement,
        ScenarioBuildCompletionSpec::new(building, anchor, tracked_resource, seconds, context),
    );
}

pub fn assert_runtime_placed_building_completes_with_spec(
    app: &mut App,
    settlement: Entity,
    spec: ScenarioBuildCompletionSpec,
) {
    let mut diagnostics = collect_build_completion_snapshot(
        app.world_mut(),
        settlement,
        spec.building.clone(),
        spec.anchor,
        spec.tracked_resource,
    );
    if diagnostics.status == ScenarioBuildStatus::Completed {
        return;
    }

    let mut last_progress_step = 0;
    let mut last_progress = diagnostics.progress_snapshot();
    let grace_seconds = GuidedProbeWindow::BuildCompletionGrace.steps();
    let maximum_steps = spec.seconds + grace_seconds;

    for step in 1..=maximum_steps {
        GameplayStepDriver::new(app).run_gameplay_loop_step(Duration::from_secs(1));
        diagnostics = collect_build_completion_snapshot(
            app.world_mut(),
            settlement,
            spec.building.clone(),
            spec.anchor,
            spec.tracked_resource,
        );
        if diagnostics.status == ScenarioBuildStatus::Completed {
            return;
        }

        let progress = diagnostics.progress_snapshot();
        if progress != last_progress {
            last_progress = progress;
            last_progress_step = step;
            continue;
        }

        let stalled_after_budget = step >= spec.seconds
            && step.saturating_sub(last_progress_step)
                >= GuidedProbeWindow::BuildCompletionStall.steps();
        assert!(
            !stalled_after_budget,
            "{}",
            format_build_completion_failure(
                &diagnostics,
                &spec.context,
                step,
                spec.seconds,
                grace_seconds,
                last_progress_step
            ),
        );
    }

    panic!(
        "{}",
        format_build_completion_timeout(
            &diagnostics,
            &spec.context,
            maximum_steps,
            spec.seconds,
            grace_seconds
        ),
    );
}

fn format_build_completion_failure(
    diagnostics: &ScenarioBuildCompletionSnapshot,
    context: &str,
    step: usize,
    seconds: usize,
    grace_seconds: usize,
    last_progress_step: usize,
) -> String {
    format!(
        "{context}; build stalled after {step}s (initial budget: {seconds}s, grace: \
         {grace_seconds}s, last progress: {last_progress_step}s); diagnostics: {}",
        format_build_completion_snapshot(diagnostics)
    )
}

fn format_build_completion_timeout(
    diagnostics: &ScenarioBuildCompletionSnapshot,
    context: &str,
    maximum_steps: usize,
    seconds: usize,
    grace_seconds: usize,
) -> String {
    format!(
        "{context}; build did not complete within {maximum_steps}s (initial budget: {seconds}s, \
         grace: {grace_seconds}s); diagnostics: {}",
        format_build_completion_snapshot(diagnostics)
    )
}

fn format_build_completion_snapshot(diagnostics: &ScenarioBuildCompletionSnapshot) -> String {
    let worker_states = diagnostics
        .workers
        .iter()
        .map(format_worker_snapshot)
        .collect::<Vec<_>>();
    format!(
        "status={:?}, tracked_storage_summary={:?}, delivered_tracked_resource={:?}, \
         remaining_work={:?}, related_jobs={:?}, all_settlement_jobs={:?}, workers={worker_states:?}",
        diagnostics.status,
        diagnostics.tracked_storage_summary,
        diagnostics.delivered_tracked_resource,
        diagnostics.remaining_work,
        diagnostics.related_jobs,
        diagnostics.all_settlement_jobs,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_completion_progress_snapshot_ignores_storage_summary_churn() {
        let base = ScenarioBuildCompletionSnapshot {
            tracked_storage_summary: Some(ResourceSummary {
                total_owned: 12,
                fetchable_public: 8,
                reserved_or_committed: 4,
            }),
            delivered_tracked_resource: Some(6),
            remaining_work: Some(RemainingConstructionWork(20)),
            related_jobs: vec![ScenarioBuildJobSnapshot(TestingJobSnapshot {
                entity: Entity::from_bits(10),
                settlement: None,
                kind: JobKind::ConstructionWork,
                lifecycle: JobLifecycle::Open,
                source: JobEndpoint::Entity(Entity::from_bits(11)),
                destination: JobEndpoint::None,
                recipe: None,
                resource_amount: None,
                work_amount: Some(JobWorkAmount(20)),
                claimed_by: None,
                assigned_worker: None,
                blocked_by: None,
                blocker_wakeups: None,
            })],
            all_settlement_jobs: vec![],
            workers: vec![],
            status: ScenarioBuildStatus::Site(ConstructionState::Supplied),
        };
        let mut storage_churn = base.clone();
        storage_churn.tracked_storage_summary = Some(ResourceSummary {
            total_owned: 30,
            fetchable_public: 4,
            reserved_or_committed: 26,
        });

        assert_eq!(base.progress_snapshot(), storage_churn.progress_snapshot());
    }
}
