use super::super::testing::with_job_claim_state_query;
use super::*;
use crate::gameplay::settlement::SettlementJobBundle;

fn test_citizen_ctx(citizen: Entity, settlement: Entity, claimed_jobs: Vec<Entity>) -> CitizenCtx {
    CitizenCtx {
        citizen,
        ai_profile_identity: AiProfileIdentity::citizen(),
        settlement,
        capabilities: CitizenCapabilities {
            can_claim_jobs: true,
            can_haul_resources: true,
            can_build: true,
            can_execute_recipes: true,
        },
        needs: Needs::default(),
        needs_public_storage_hauling: false,
        suppress_public_storage_haul_jobs: false,
        carried_inventory: Inventory::default(),
        anchor: Vec2::ZERO,
        claimed_jobs,
        has_current_plan: false,
        current_intention: CurrentIntention::Idle,
    }
}

fn spawn_test_job(
    world: &mut World,
    settlement: Entity,
    worker: Entity,
    lifecycle: JobLifecycle,
    claimant: Option<Entity>,
) -> Entity {
    let mut entity = world.spawn((
        SettlementJobBundle::new("test job", settlement),
        JobKind::HaulToPublicStorage,
        lifecycle,
        JobSource(JobEndpoint::Entity(worker)),
        JobDestination(JobEndpoint::AnyPublicStorage),
        JobPriorityInputs::new(crate::gameplay::settlement::WorkCategory::Hauling, 1, 1),
    ));
    if let Some(claimant) = claimant {
        entity.insert(ClaimedByWorker(claimant));
    }
    entity.id()
}

#[test]
fn claimed_recovery_job_lookup_requires_an_authoritative_claim() {
    let mut world = World::new();
    let settlement = world.spawn_empty().id();
    let citizen = world.spawn_empty().id();
    let other = world.spawn_empty().id();

    let open_recovery_job =
        spawn_test_job(&mut world, settlement, citizen, JobLifecycle::Open, None);
    let foreign_claim_recovery_job = spawn_test_job(
        &mut world,
        settlement,
        citizen,
        JobLifecycle::Claimed,
        Some(other),
    );
    let authoritative_recovery_job = spawn_test_job(
        &mut world,
        settlement,
        citizen,
        JobLifecycle::Claimed,
        Some(citizen),
    );

    let citizen_ctx = test_citizen_ctx(
        citizen,
        settlement,
        vec![
            open_recovery_job,
            foreign_claim_recovery_job,
            authoritative_recovery_job,
        ],
    );

    with_job_claim_state_query(&mut world, |jobs| {
        assert_eq!(
            find_claimed_recovery_job(&citizen_ctx, jobs),
            Some(authoritative_recovery_job)
        );
    });
}

#[test]
fn claimed_job_lookup_skips_non_authoritative_entries() {
    let mut world = World::new();
    let settlement = world.spawn_empty().id();
    let citizen = world.spawn_empty().id();
    let other = world.spawn_empty().id();
    let unrelated_worker = world.spawn_empty().id();

    let open_job = spawn_test_job(
        &mut world,
        settlement,
        unrelated_worker,
        JobLifecycle::Open,
        None,
    );
    let foreign_claim_job = spawn_test_job(
        &mut world,
        settlement,
        unrelated_worker,
        JobLifecycle::Claimed,
        Some(other),
    );
    let authoritative_claim_job = spawn_test_job(
        &mut world,
        settlement,
        unrelated_worker,
        JobLifecycle::Claimed,
        Some(citizen),
    );

    let citizen_ctx = test_citizen_ctx(
        citizen,
        settlement,
        vec![open_job, foreign_claim_job, authoritative_claim_job],
    );

    with_job_claim_state_query(&mut world, |jobs| {
        assert_eq!(
            find_claimed_job(&citizen_ctx, jobs),
            Some(authoritative_claim_job)
        );
    });
}

#[test]
fn ordered_citizen_batch_queued_filter_preserves_batch_order() {
    let mut world = World::new();
    let citizen_a = world.spawn_empty().id();
    let citizen_b = world.spawn(CitizenDecisionStage::Recovery).id();
    let citizen_c = world.spawn(CitizenDecisionStage::Recovery).id();
    let outsider = world.spawn(CitizenDecisionStage::Recovery).id();

    let mut batch = OrderedCitizenIntentionBatch::default();
    batch.set_for_test([citizen_b, citizen_a, citizen_c]);

    let mut system_state = SystemState::<Query<&CitizenDecisionStage>>::new(&mut world);
    let stages = system_state.get(&mut world);
    let ordered: Vec<_> = batch
        .queued_for_stage(&stages, CitizenDecisionStage::Recovery)
        .collect();

    assert_eq!(ordered, vec![citizen_b, citizen_c]);
    assert!(!ordered.contains(&outsider));
}
