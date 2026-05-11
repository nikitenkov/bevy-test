use super::*;
use bevy::ecs::world::CommandQueue;

#[test]
fn assignment_relationships_stay_synchronized_with_claimed_jobs() {
    let mut world = World::new();
    let (citizen, other_citizen, job) = {
        let mut graph = OwnershipGraphBuilder::new(&mut world, SettlementId::new(1), "Alpha");
        let citizen = graph.citizen("Cora");
        let other_citizen = graph.citizen("Dane");
        let job = graph.job("Harvest sticks");
        (citizen, other_citizen, job)
    };

    world.entity_mut(job).insert(ClaimedByWorker(citizen));

    let claimed_jobs = world
        .entity(citizen)
        .get::<ClaimedSettlementJobs>()
        .unwrap();
    assert!(claimed_jobs.contains(job));
    assert_eq!(claimed_jobs.iter().collect::<Vec<_>>(), vec![job]);

    world.entity_mut(job).insert(ClaimedByWorker(other_citizen));

    assert!(
        world
            .entity(citizen)
            .get::<ClaimedSettlementJobs>()
            .is_none_or(|claimed_jobs| !claimed_jobs.contains(job))
    );
    assert!(
        world
            .entity(other_citizen)
            .get::<ClaimedSettlementJobs>()
            .unwrap()
            .contains(job)
    );
}

#[test]
fn job_kind_diagnostic_labels_match_the_trace_artifact_strings() {
    let labels = [
        (JobKind::Harvest, "Harvest"),
        (JobKind::Hunt, "Hunt"),
        (JobKind::ForestryWork, "ForestryWork"),
        (JobKind::FieldWork, "FieldWork"),
        (JobKind::HaulToPublicStorage, "HaulToPublicStorage"),
        (JobKind::HaulToConstruction, "HaulToConstruction"),
        (JobKind::ConstructionWork, "ConstructionWork"),
        (JobKind::HaulToWorkstationInput, "HaulToWorkstationInput"),
        (JobKind::RecipeExecution, "RecipeExecution"),
        (
            JobKind::HaulWorkstationOutputToStorage,
            "HaulWorkstationOutputToStorage",
        ),
    ];

    for (kind, expected) in labels {
        assert_eq!(kind.diagnostic_label(), expected);
    }
}

#[test]
fn field_work_job_kind_has_stable_behavior_identity_and_category() {
    assert_eq!(JobKind::FieldWork.work_category(), WorkCategory::Farming);
    assert_eq!(JobKind::FieldWork.perf_counter_label(), "field_work");
    assert_eq!(
        JobKind::FieldWork.behavior_key(),
        job_behavior_keys::FIELD_WORK
    );
    assert_eq!(
        job_behavior_keys::FIELD_WORK,
        JobBehaviorKey::from_authored_key("field_work")
    );
}

#[test]
fn field_work_step_labels_are_stable() {
    let labels = [
        (FieldWorkStep::Plowing, "Plowing", "plowing"),
        (FieldWorkStep::Sowing, "Sowing", "sowing"),
        (FieldWorkStep::Tending, "Tending", "tending"),
        (FieldWorkStep::Harvesting, "Harvesting", "harvesting"),
    ];

    for (step, diagnostic, perf) in labels {
        assert_eq!(step.diagnostic_label(), diagnostic);
        assert_eq!(step.perf_counter_label(), perf);
    }
}

#[test]
fn job_lifecycle_transitions() {
    use JobLifecycle::*;

    // Valid transitions
    assert!(Open.transition(Claimed).is_ok());
    assert!(Open.transition(Blocked).is_ok());
    assert!(Open.transition(Cancelled).is_ok());
    assert!(Open.transition(Open).is_ok());

    assert!(Claimed.transition(Completed).is_ok());
    assert!(Claimed.transition(Blocked).is_ok());
    assert!(Claimed.transition(Suspended).is_ok());
    assert!(Claimed.transition(Cancelled).is_ok());
    assert!(Claimed.transition(Claimed).is_ok());

    assert!(Suspended.transition(Open).is_ok());
    assert!(Suspended.transition(Cancelled).is_ok());
    assert!(Suspended.transition(Suspended).is_ok());

    assert!(Blocked.transition(Open).is_ok());
    assert!(Blocked.transition(Cancelled).is_ok());
    assert!(Blocked.transition(Blocked).is_ok());

    assert!(Completed.transition(Open).is_ok());
    assert!(Completed.transition(Completed).is_ok());

    assert!(Cancelled.transition(Open).is_ok());
    assert!(Cancelled.transition(Cancelled).is_ok());

    // Invalid transitions
    assert!(Open.transition(Completed).is_err());
    assert!(Open.transition(Suspended).is_err());

    assert!(Claimed.transition(Open).is_err());

    assert!(Suspended.transition(Claimed).is_err());
    assert!(Suspended.transition(Completed).is_err());
    assert!(Suspended.transition(Blocked).is_err());

    assert!(Blocked.transition(Claimed).is_err());
    assert!(Blocked.transition(Completed).is_err());
    assert!(Blocked.transition(Suspended).is_err());

    assert!(Completed.transition(Claimed).is_err());
    assert!(Completed.transition(Blocked).is_err());
    assert!(Completed.transition(Suspended).is_err());
    assert!(Completed.transition(Cancelled).is_err());

    assert!(Cancelled.transition(Claimed).is_err());
    assert!(Cancelled.transition(Blocked).is_err());
    assert!(Cancelled.transition(Suspended).is_err());
    assert!(Cancelled.transition(Completed).is_err());
}

#[test]
fn release_job_claim_can_reopen_a_claimed_job() {
    let mut world = World::new();
    let worker = world.spawn_empty().id();
    let job = world
        .spawn((
            SettlementJob,
            JobLifecycle::Claimed,
            ClaimedByWorker(worker),
        ))
        .id();
    let mut lifecycle = JobLifecycle::Claimed;
    let mut queue = CommandQueue::default();
    {
        let mut commands = Commands::new(&mut queue, &mut world);
        assert!(release_job_claim(
            &mut commands,
            job,
            &mut lifecycle,
            JobLifecycle::Open,
            None,
        ));
    }
    queue.apply(&mut world);

    assert_eq!(lifecycle, JobLifecycle::Open);
    assert_eq!(world.get::<JobLifecycle>(job), Some(&JobLifecycle::Open));
    assert!(world.get::<ClaimedByWorker>(job).is_none());
}

#[test]
fn release_job_claim_can_revalidate_a_suspended_job_as_blocked() {
    let mut world = World::new();
    let job = world.spawn((SettlementJob, JobLifecycle::Suspended)).id();
    let mut lifecycle = JobLifecycle::Suspended;
    let mut queue = CommandQueue::default();
    {
        let mut commands = Commands::new(&mut queue, &mut world);
        assert!(release_job_claim(
            &mut commands,
            job,
            &mut lifecycle,
            JobLifecycle::Blocked,
            Some(JobBlocker::SourceDepleted {
                source: JobEndpoint::AnyPublicStorage,
            }),
        ));
    }
    queue.apply(&mut world);

    assert_eq!(lifecycle, JobLifecycle::Blocked);
    assert_eq!(world.get::<JobLifecycle>(job), Some(&JobLifecycle::Blocked));
    assert_eq!(
        world.get::<JobBlockedBy>(job),
        Some(&JobBlockedBy(JobBlocker::SourceDepleted {
            source: JobEndpoint::AnyPublicStorage,
        }))
    );
}
