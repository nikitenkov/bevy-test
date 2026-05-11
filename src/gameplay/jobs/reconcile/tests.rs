use super::*;
use crate::gameplay::economy::test_support::test_node_catalog;
use crate::gameplay::jobs::{
    DesiredHarvestJob, HarvestJobFamily, JobHarvestDeliverySink, NonTransferJobRow, ResourceSink,
    TransferJobRow,
};
use crate::gameplay::testing::performance::PerformanceCollector;
use crate::prelude::*;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
struct TestJob;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
struct TestJobKey(u8);

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
struct TestJobValue(u32);

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
struct SpawnedBySyncPipeline;

#[derive(Clone, Copy, Debug)]
struct DesiredTestJob {
    key: u8,
    value: u32,
    spawn_order: u8,
    actionability: super::super::JobActionability,
}

impl PartialEq for DesiredTestJob {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl Eq for DesiredTestJob {}

impl PartialOrd for DesiredTestJob {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for DesiredTestJob {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.key.cmp(&other.key)
    }
}

impl super::super::desired::DesiredJob for DesiredTestJob {
    type Identity = u8;

    fn actionability(&self) -> super::super::JobActionability {
        self.actionability
    }
}

fn run_test_sync_with_collector(
    world: &mut World,
    desired_jobs: HashMap<u8, DesiredTestJob>,
    perf_collector: Option<&PerformanceCollector>,
) {
    let mut system_state = SystemState::<(
        Commands,
        Query<
            (
                Entity,
                &TestJobKey,
                &mut TestJobValue,
                &mut JobLifecycle,
                Option<&JobBlockedBy>,
                Option<&ClaimedByWorker>,
            ),
            With<TestJob>,
        >,
    )>::new(world);
    let (mut commands, mut jobs) = system_state.get_mut(world);

    sync_job_family(
        &mut commands,
        &mut jobs,
        desired_jobs,
        |commands,
         (entity, key, mut value, mut lifecycle, blocked_by, claimed_by),
         desired_jobs| {
            reconcile_desired_job(
                commands,
                JobSyncInstrumentation::new(perf_collector, "TestJobSync"),
                entity,
                &mut lifecycle,
                blocked_by.copied().map(JobBlockedBy::blocker),
                claimed_by,
                desired_jobs,
                &key.0,
                JobKind::RecipeExecution,
                |_entity_commands, desired: DesiredTestJob| {
                    let updated = *value != TestJobValue(desired.value);
                    *value = TestJobValue(desired.value);
                    updated
                },
            );
        },
        |left, right| left.spawn_order.cmp(&right.spawn_order),
        |commands, desired| {
            let actionability =
                <DesiredTestJob as super::super::desired::DesiredJob>::actionability(&desired);
            let instrumentation = JobSyncInstrumentation::new(perf_collector, "TestJobSync");
            if let Some(blocker) = actionability.blocker() {
                instrumentation.record_blocked_job(JobKind::RecipeExecution, blocker);
            }
            let mut entity_commands = commands.spawn((
                TestJob,
                SpawnedBySyncPipeline,
                TestJobKey(desired.key),
                TestJobValue(desired.value),
                actionability.lifecycle(),
            ));
            if let Some(blocker) = actionability.blocker() {
                entity_commands.insert((
                    super::super::JobBlockedBy(blocker),
                    super::super::JobBlockerWakeups::for_blocker(blocker),
                ));
            }
        },
    );

    system_state.apply(world);
}

fn run_test_sync(world: &mut World, desired_jobs: HashMap<u8, DesiredTestJob>) {
    run_test_sync_with_collector(world, desired_jobs, None);
}

fn test_job_sync_counter(collector: &PerformanceCollector, counter: &str) -> u64 {
    collector
        .snapshot()
        .into_iter()
        .find(|metric_group| metric_group.name == "TestJobSync")
        .and_then(|metric_group| metric_group.counters.get(counter).copied())
        .unwrap_or_default()
}

fn setup_test_entities(world: &mut World, worker: Entity) -> TestEntities {
    TestEntities {
        matched_open: world
            .spawn((TestJob, TestJobKey(1), TestJobValue(10), JobLifecycle::Open))
            .id(),
        preserved_claim: world
            .spawn((
                TestJob,
                TestJobKey(2),
                TestJobValue(20),
                JobLifecycle::Claimed,
                ClaimedByWorker(worker),
            ))
            .id(),
        reopened_blocked: world
            .spawn((
                TestJob,
                TestJobKey(3),
                TestJobValue(30),
                JobLifecycle::Blocked,
                super::super::JobBlockedBy(super::super::JobBlocker::MissingTool {
                    tool: test_id("primitive_knife"),
                }),
            ))
            .id(),
        reopened_cancelled: world
            .spawn((
                TestJob,
                TestJobKey(4),
                TestJobValue(40),
                JobLifecycle::Cancelled,
            ))
            .id(),
        cancelled_open: world
            .spawn((TestJob, TestJobKey(5), TestJobValue(50), JobLifecycle::Open))
            .id(),
        dangling_claim: world
            .spawn((
                TestJob,
                TestJobKey(6),
                TestJobValue(60),
                JobLifecycle::Claimed,
            ))
            .id(),
        cancelled_blocked: world
            .spawn((
                TestJob,
                TestJobKey(7),
                TestJobValue(70),
                JobLifecycle::Blocked,
                super::super::JobBlockedBy(super::super::JobBlocker::RouteUnavailable {
                    source: super::super::JobEndpoint::Entity(Entity::from_bits(70)),
                    destination: super::super::JobEndpoint::AnyPublicStorage,
                }),
            ))
            .id(),
    }
}

struct TestEntities {
    matched_open: Entity,
    preserved_claim: Entity,
    reopened_blocked: Entity,
    reopened_cancelled: Entity,
    cancelled_open: Entity,
    dangling_claim: Entity,
    cancelled_blocked: Entity,
}

fn desired_jobs_for_sync_test() -> HashMap<u8, DesiredTestJob> {
    HashMap::from([
        (
            1,
            DesiredTestJob {
                key: 1,
                value: 101,
                spawn_order: 3,
                actionability: super::super::JobActionability::Actionable,
            },
        ),
        (
            3,
            DesiredTestJob {
                key: 3,
                value: 303,
                spawn_order: 2,
                actionability: super::super::JobActionability::Actionable,
            },
        ),
        (
            4,
            DesiredTestJob {
                key: 4,
                value: 404,
                spawn_order: 4,
                actionability: super::super::JobActionability::Actionable,
            },
        ),
        (
            9,
            DesiredTestJob {
                key: 9,
                value: 909,
                spawn_order: 1,
                actionability: super::super::JobActionability::Actionable,
            },
        ),
    ])
}

fn assert_matched_open_job(world: &mut World, entity: Entity) {
    assert_eq!(
        world.entity(entity).get::<TestJobValue>(),
        Some(&TestJobValue(101))
    );
    assert_eq!(
        world.entity(entity).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
    assert!(
        world
            .entity(entity)
            .get::<super::super::JobBlockedBy>()
            .is_none()
    );
    assert!(
        world
            .entity(entity)
            .get::<super::super::JobBlockerWakeups>()
            .is_none()
    );
}

fn assert_reopened_blocked_job(world: &mut World, entity: Entity) {
    assert_eq!(
        world.entity(entity).get::<TestJobValue>(),
        Some(&TestJobValue(303))
    );
    assert_eq!(
        world.entity(entity).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
    assert!(
        world
            .entity(entity)
            .get::<super::super::JobBlockedBy>()
            .is_none()
    );
    assert!(
        world
            .entity(entity)
            .get::<super::super::JobBlockerWakeups>()
            .is_none()
    );
}

fn assert_reopened_cancelled_job(world: &mut World, entity: Entity) {
    assert_eq!(
        world.entity(entity).get::<TestJobValue>(),
        Some(&TestJobValue(404))
    );
    assert_eq!(
        world.entity(entity).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
    assert!(
        world
            .entity(entity)
            .get::<super::super::JobBlockedBy>()
            .is_none()
    );
    assert!(
        world
            .entity(entity)
            .get::<super::super::JobBlockerWakeups>()
            .is_none()
    );
}

fn assert_preserved_claim(world: &mut World, entity: Entity, worker: Entity) {
    assert_eq!(
        world.entity(entity).get::<JobLifecycle>(),
        Some(&JobLifecycle::Claimed)
    );
    assert_eq!(
        world.entity(entity).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(worker))
    );
}

fn assert_cancelled_open_job(world: &mut World, entity: Entity) {
    assert_eq!(
        world.entity(entity).get::<JobLifecycle>(),
        Some(&JobLifecycle::Cancelled)
    );
    assert!(world.entity(entity).get::<ClaimedByWorker>().is_none());
    assert!(
        world
            .entity(entity)
            .get::<super::super::JobBlockedBy>()
            .is_none()
    );
    assert!(
        world
            .entity(entity)
            .get::<super::super::JobBlockerWakeups>()
            .is_none()
    );
}

fn assert_cancelled_dangling_claim(world: &mut World, entity: Entity) {
    assert_eq!(
        world.entity(entity).get::<JobLifecycle>(),
        Some(&JobLifecycle::Cancelled)
    );
}

fn assert_cancelled_blocked_job(world: &mut World, entity: Entity) {
    assert_eq!(
        world.entity(entity).get::<JobLifecycle>(),
        Some(&JobLifecycle::Cancelled)
    );
    assert!(
        world
            .entity(entity)
            .get::<super::super::JobBlockedBy>()
            .is_none()
    );
    assert!(
        world
            .entity(entity)
            .get::<super::super::JobBlockerWakeups>()
            .is_none()
    );
}

#[test]
fn apply_transfer_job_spec_updates_common_transfer_fields() {
    let spec = TransferJobSpec {
        settlement: Entity::from_bits(1),
        source: super::super::JobEndpoint::AnyPublicStorage,
        destination: super::super::JobEndpoint::Entity(Entity::from_bits(2)),
        resource: test_id("sticks"),
        amount: 7,
        labor_priority: 3,
        urgency: super::super::JobUrgency::Normal,
        target_deficit: 11,
        assigned_worker: None,
    };
    let mut source = JobSource(super::super::JobEndpoint::None);
    let mut destination = JobDestination(super::super::JobEndpoint::None);
    let mut resource_amount = JobResourceAmount {
        resource: test_id("stone"),
        amount: 1,
    };
    let mut priority_inputs = JobPriorityInputs::new(WorkCategory::Gathering, 1, 2);

    apply_transfer_job_spec(
        &mut source,
        &mut destination,
        &mut resource_amount,
        &mut priority_inputs,
        JobKind::HaulToConstruction,
        spec,
    );

    assert_eq!(
        source,
        JobSource(super::super::JobEndpoint::AnyPublicStorage)
    );
    assert_eq!(
        destination,
        JobDestination(super::super::JobEndpoint::Entity(Entity::from_bits(2)))
    );
    assert_eq!(
        resource_amount,
        JobResourceAmount {
            resource: test_id("sticks"),
            amount: 7,
        }
    );
    assert_eq!(
        priority_inputs,
        JobPriorityInputs::new(WorkCategory::Construction, 3, 11)
    );
    assert_eq!(priority_inputs.urgency, super::super::JobUrgency::Normal);
}

#[test]
fn job_priority_inputs_default_to_normal_urgency() {
    let priority_inputs = JobPriorityInputs::new(WorkCategory::Processing, 5, 9);

    assert_eq!(priority_inputs.urgency, super::super::JobUrgency::Normal);
}

#[test]
fn job_urgency_orders_from_reserve_to_survival() {
    assert!(super::super::JobUrgency::Reserve < super::super::JobUrgency::Normal);
    assert!(super::super::JobUrgency::Normal < super::super::JobUrgency::PipelineUnblocker);
    assert!(
        super::super::JobUrgency::PipelineUnblocker < super::super::JobUrgency::ImmediateFoodAccess
    );
    assert!(super::super::JobUrgency::ImmediateFoodAccess < super::super::JobUrgency::Survival);
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
struct TransferMarker(u8);

#[test]
fn spawn_transfer_job_creates_the_shared_transfer_bundle() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(1), "Builders"))
        .id();
    let mut system_state = SystemState::<Commands>::new(&mut world);
    let mut commands = system_state.get_mut(&mut world);

    spawn_transfer_job(
        &mut commands,
        "Move sticks",
        JobKind::HaulToPublicStorage,
        TransferJobSpec {
            settlement,
            source: super::super::JobEndpoint::Entity(Entity::from_bits(10)),
            destination: super::super::JobEndpoint::AnyPublicStorage,
            resource: test_id("sticks"),
            amount: 5,
            labor_priority: 4,
            urgency: super::super::JobUrgency::Normal,
            target_deficit: 5,
            assigned_worker: None,
        },
        super::super::JobActionability::Actionable,
        TransferMarker(9),
    );
    system_state.apply(&mut world);

    let entity = world
        .query_filtered::<Entity, With<TransferMarker>>()
        .single(&world)
        .unwrap();
    let entity_ref = world.entity(entity);
    assert_eq!(
        entity_ref.get::<JobKind>(),
        Some(&JobKind::HaulToPublicStorage)
    );
    assert_eq!(
        entity_ref.get::<JobBehaviorKey>(),
        Some(&JobKind::HaulToPublicStorage.behavior_key())
    );
    assert_eq!(entity_ref.get::<JobLifecycle>(), Some(&JobLifecycle::Open));
    assert_eq!(
        entity_ref.get::<JobSource>(),
        Some(&JobSource(super::super::JobEndpoint::Entity(
            Entity::from_bits(10)
        )))
    );
    assert_eq!(
        entity_ref.get::<JobDestination>(),
        Some(&JobDestination(super::super::JobEndpoint::AnyPublicStorage))
    );
    assert_eq!(
        entity_ref.get::<JobResourceAmount>(),
        Some(&JobResourceAmount {
            resource: test_id("sticks"),
            amount: 5,
        })
    );
    assert_eq!(
        entity_ref.get::<JobPriorityInputs>(),
        Some(&JobPriorityInputs::new(WorkCategory::Hauling, 4, 5))
    );
    assert_eq!(entity_ref.get::<TransferMarker>(), Some(&TransferMarker(9)));
    assert!(entity_ref.get::<super::super::JobBlockedBy>().is_none());
    assert!(
        entity_ref
            .get::<super::super::JobBlockerWakeups>()
            .is_none()
    );
}

#[test]
fn spawn_transfer_job_blocks_when_actionability_is_blocked() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(1), "Builders"))
        .id();
    let site = world.spawn_empty().id();
    let mut system_state = SystemState::<Commands>::new(&mut world);
    let mut commands = system_state.get_mut(&mut world);

    spawn_transfer_job(
        &mut commands,
        "Move sticks",
        JobKind::HaulToConstruction,
        TransferJobSpec {
            settlement,
            source: super::super::JobEndpoint::AnyPublicStorage,
            destination: super::super::JobEndpoint::Entity(site),
            resource: test_id("sticks"),
            amount: 5,
            labor_priority: 4,
            urgency: super::super::JobUrgency::Normal,
            target_deficit: 5,
            assigned_worker: None,
        },
        super::super::JobActionability::Blocked(super::super::JobBlocker::DestinationFull {
            destination: super::super::JobEndpoint::Entity(site),
        }),
        TransferMarker(7),
    );
    system_state.apply(&mut world);

    let entity = world
        .query_filtered::<Entity, With<TransferMarker>>()
        .single(&world)
        .unwrap();
    assert_eq!(
        world.entity(entity).get::<JobLifecycle>(),
        Some(&JobLifecycle::Blocked)
    );
    assert_eq!(
        world.entity(entity).get::<super::super::JobBlockedBy>(),
        Some(&super::super::JobBlockedBy(
            super::super::JobBlocker::DestinationFull {
                destination: super::super::JobEndpoint::Entity(site),
            }
        ))
    );
    assert_eq!(
        world
            .entity(entity)
            .get::<super::super::JobBlockerWakeups>(),
        Some(&super::super::JobBlockerWakeups::for_blocker(
            super::super::JobBlocker::DestinationFull {
                destination: super::super::JobEndpoint::Entity(site),
            }
        ))
    );
}

#[test]
fn apply_non_transfer_job_spec_updates_shared_non_transfer_fields() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(1), "Test"))
        .id();
    let worker = world.spawn_empty().id();
    let job = world
        .spawn((
            SettlementJobBundle::new("Craft", settlement),
            JobKind::RecipeExecution,
            JobLifecycle::Open,
            JobSource(super::super::JobEndpoint::Entity(Entity::from_bits(2))),
            JobDestination(super::super::JobEndpoint::None),
            JobResourceAmount {
                resource: test_id("stone"),
                amount: 1,
            },
            JobPriorityInputs::new(WorkCategory::Processing, 1, 1),
        ))
        .id();
    let mut system_state = SystemState::<(
        Commands,
        Query<
            (
                &mut JobSource,
                &mut JobDestination,
                Option<&mut JobResourceAmount>,
                Option<&mut JobWorkAmount>,
                Option<&mut JobSlotIndex>,
                Option<&mut JobRecipe>,
                Option<&mut JobRecipeExecutionContext>,
                Option<&mut JobHarvestDeliverySink>,
                Option<&mut JobWorkbenchTarget>,
                Option<&mut FieldWorkStep>,
                Option<&mut FieldWorkCell>,
                Option<&mut JobAssignedWorker>,
                &mut JobPriorityInputs,
            ),
            With<SettlementJob>,
        >,
    )>::new(&mut world);
    let (mut commands, mut jobs) = system_state.get_mut(&mut world);
    let (
        mut source,
        mut destination,
        resource_amount,
        work_amount,
        slot_index,
        recipe,
        execution_context,
        harvest_delivery_sink,
        workbench_target,
        field_work_step,
        field_work_cell,
        assigned_worker,
        mut priority_inputs,
    ) = jobs.get_mut(job).unwrap();
    let mut entity_commands = commands.entity(job);

    apply_non_transfer_job_spec::<TestNonTransferFamily>(
        &mut entity_commands,
        &mut source,
        &mut destination,
        ExistingNonTransferJobPayloadMut {
            resource_amount,
            work_amount,
            slot_index,
            recipe,
            execution_context,
            execution_phase: None,
            harvest_delivery_sink,
            workbench_target,
            field_work_step,
            field_work_cell,
            assigned_worker,
        },
        &mut priority_inputs,
        JobKind::RecipeExecution,
        NonTransferJobSpec {
            settlement,
            source: super::super::JobEndpoint::AnyPublicStorage,
            destination: super::super::JobEndpoint::AnyPublicStorage,
            labor_priority: 5,
            urgency: super::super::JobUrgency::Normal,
            target_deficit: 9,
        },
        &DesiredTestNonTransfer {
            core: super::super::desired::DesiredJobCore::new(settlement, 5, 9),
            source: super::super::JobEndpoint::AnyPublicStorage,
            destination: super::super::JobEndpoint::AnyPublicStorage,
            workbench_target: None,
            work_amount: 12,
            slot: 3,
            recipe: CRAFT_PRIMITIVE_KNIFE,
            execution_context: RecipeExecutionContext::Portable,
            execution_phase: super::super::RecipeExecutionPhase::Attended,
            assigned_worker: Some(worker),
        },
    );
    system_state.apply(&mut world);

    let entity_ref = world.entity(job);
    assert_eq!(
        entity_ref.get::<JobSource>(),
        Some(&JobSource(super::super::JobEndpoint::AnyPublicStorage))
    );
    assert_eq!(
        entity_ref.get::<JobDestination>(),
        Some(&JobDestination(super::super::JobEndpoint::AnyPublicStorage))
    );
    assert!(entity_ref.get::<JobResourceAmount>().is_none());
    assert_eq!(entity_ref.get::<JobWorkAmount>(), Some(&JobWorkAmount(12)));
    assert_eq!(entity_ref.get::<JobSlotIndex>(), Some(&JobSlotIndex(3)));
    assert_eq!(
        entity_ref.get::<JobRecipe>(),
        Some(&JobRecipe(CRAFT_PRIMITIVE_KNIFE))
    );
    assert_eq!(
        entity_ref.get::<JobRecipeExecutionContext>(),
        Some(&JobRecipeExecutionContext(RecipeExecutionContext::Portable))
    );
    assert_eq!(
        entity_ref.get::<JobRecipeExecutionPhase>(),
        Some(&JobRecipeExecutionPhase(
            super::super::RecipeExecutionPhase::Attended
        ))
    );
    assert_eq!(
        entity_ref.get::<JobAssignedWorker>(),
        Some(&JobAssignedWorker(worker))
    );
    assert_eq!(
        entity_ref.get::<JobPriorityInputs>(),
        Some(&JobPriorityInputs::new(WorkCategory::Processing, 5, 9))
    );
}

#[test]
fn spawn_non_transfer_job_creates_the_shared_non_transfer_bundle() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(1), "Makers"))
        .id();
    let worker = world.spawn_empty().id();
    let mut system_state = SystemState::<Commands>::new(&mut world);
    let mut commands = system_state.get_mut(&mut world);

    spawn_non_transfer_job::<TestNonTransferFamily>(
        &mut commands,
        "Handcraft knife",
        JobKind::RecipeExecution,
        NonTransferJobSpec {
            settlement,
            source: super::super::JobEndpoint::AnyPublicStorage,
            destination: super::super::JobEndpoint::AnyPublicStorage,
            labor_priority: 3,
            urgency: super::super::JobUrgency::Normal,
            target_deficit: 4,
        },
        super::super::JobActionability::Actionable,
        DesiredTestNonTransfer {
            core: super::super::desired::DesiredJobCore::new(settlement, 3, 4),
            source: super::super::JobEndpoint::AnyPublicStorage,
            destination: super::super::JobEndpoint::AnyPublicStorage,
            workbench_target: None,
            work_amount: 6,
            slot: 1,
            recipe: CRAFT_PRIMITIVE_KNIFE,
            execution_context: RecipeExecutionContext::Portable,
            execution_phase: super::super::RecipeExecutionPhase::Attended,
            assigned_worker: Some(worker),
        },
    );
    system_state.apply(&mut world);

    let entity = world
        .query_filtered::<Entity, With<JobAssignedWorker>>()
        .single(&world)
        .unwrap();
    let entity_ref = world.entity(entity);
    assert_eq!(entity_ref.get::<JobKind>(), Some(&JobKind::RecipeExecution));
    assert_eq!(
        entity_ref.get::<JobBehaviorKey>(),
        Some(&JobKind::RecipeExecution.behavior_key())
    );
    assert_eq!(entity_ref.get::<JobLifecycle>(), Some(&JobLifecycle::Open));
    assert_eq!(
        entity_ref.get::<JobSource>(),
        Some(&JobSource(super::super::JobEndpoint::AnyPublicStorage))
    );
    assert_eq!(entity_ref.get::<JobWorkAmount>(), Some(&JobWorkAmount(6)));
    assert_eq!(entity_ref.get::<JobSlotIndex>(), Some(&JobSlotIndex(1)));
    assert_eq!(
        entity_ref.get::<JobRecipe>(),
        Some(&JobRecipe(CRAFT_PRIMITIVE_KNIFE))
    );
    assert_eq!(
        entity_ref.get::<JobAssignedWorker>(),
        Some(&JobAssignedWorker(worker))
    );
    assert!(entity_ref.get::<super::super::JobBlockedBy>().is_none());
    assert!(
        entity_ref
            .get::<super::super::JobBlockerWakeups>()
            .is_none()
    );
}

#[test]
fn spawn_non_transfer_job_blocks_when_actionability_is_blocked() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(1), "Makers"))
        .id();
    let worker = world.spawn_empty().id();
    let workstation = world.spawn_empty().id();
    let mut system_state = SystemState::<Commands>::new(&mut world);
    let mut commands = system_state.get_mut(&mut world);

    spawn_non_transfer_job::<TestNonTransferFamily>(
        &mut commands,
        "Handcraft knife",
        JobKind::RecipeExecution,
        NonTransferJobSpec {
            settlement,
            source: super::super::JobEndpoint::Entity(workstation),
            destination: super::super::JobEndpoint::AnyPublicStorage,
            labor_priority: 3,
            urgency: super::super::JobUrgency::Normal,
            target_deficit: 4,
        },
        super::super::JobActionability::Blocked(super::super::JobBlocker::WorkstationInvalid {
            workstation,
            reason: super::super::WorkstationJobBlocker::InvalidState,
        }),
        DesiredTestNonTransfer {
            core: super::super::desired::DesiredJobCore::new(settlement, 3, 4),
            source: super::super::JobEndpoint::Entity(workstation),
            destination: super::super::JobEndpoint::AnyPublicStorage,
            workbench_target: None,
            work_amount: 6,
            slot: 1,
            recipe: CRAFT_PRIMITIVE_KNIFE,
            execution_context: RecipeExecutionContext::Portable,
            execution_phase: super::super::RecipeExecutionPhase::Attended,
            assigned_worker: Some(worker),
        },
    );
    system_state.apply(&mut world);

    let entity = world
        .query_filtered::<Entity, With<JobAssignedWorker>>()
        .single(&world)
        .unwrap();
    assert_eq!(
        world.entity(entity).get::<JobLifecycle>(),
        Some(&JobLifecycle::Blocked)
    );
    assert_eq!(
        world.entity(entity).get::<super::super::JobBlockedBy>(),
        Some(&super::super::JobBlockedBy(
            super::super::JobBlocker::WorkstationInvalid {
                workstation,
                reason: super::super::WorkstationJobBlocker::InvalidState,
            }
        ))
    );
    assert_eq!(
        world
            .entity(entity)
            .get::<super::super::JobBlockerWakeups>(),
        Some(&super::super::JobBlockerWakeups::for_blocker(
            super::super::JobBlocker::WorkstationInvalid {
                workstation,
                reason: super::super::WorkstationJobBlocker::InvalidState,
            }
        ))
    );
}

#[test]
fn apply_non_transfer_job_spec_simple_payload_removes_stale_recipe_components() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(1), "Test"))
        .id();
    let worker = world.spawn_empty().id();
    let job = world
        .spawn((
            SettlementJobBundle::new("Craft", settlement),
            JobKind::Harvest,
            JobLifecycle::Open,
            JobSource(super::super::JobEndpoint::AnyPublicStorage),
            JobDestination(super::super::JobEndpoint::None),
            JobWorkAmount(7),
            JobSlotIndex(2),
            JobRecipe(CRAFT_PRIMITIVE_KNIFE),
            JobRecipeExecutionContext(RecipeExecutionContext::Portable),
            JobAssignedWorker(worker),
            JobPriorityInputs::new(WorkCategory::Gathering, 1, 1),
        ))
        .id();
    let mut system_state = SystemState::<(
        Commands,
        Query<
            (
                &mut JobSource,
                &mut JobDestination,
                Option<&mut JobResourceAmount>,
                Option<&mut JobWorkAmount>,
                Option<&mut JobSlotIndex>,
                Option<&mut JobRecipe>,
                Option<&mut JobRecipeExecutionContext>,
                Option<&mut JobHarvestDeliverySink>,
                Option<&mut JobWorkbenchTarget>,
                Option<&mut FieldWorkStep>,
                Option<&mut FieldWorkCell>,
                Option<&mut JobAssignedWorker>,
                &mut JobPriorityInputs,
            ),
            With<SettlementJob>,
        >,
    )>::new(&mut world);
    let (mut commands, mut jobs) = system_state.get_mut(&mut world);
    let (
        mut source,
        mut destination,
        resource_amount,
        work_amount,
        slot_index,
        recipe,
        execution_context,
        harvest_delivery_sink,
        workbench_target,
        field_work_step,
        field_work_cell,
        assigned_worker,
        mut priority_inputs,
    ) = jobs.get_mut(job).unwrap();
    let mut entity_commands = commands.entity(job);

    apply_non_transfer_job_spec::<HarvestJobFamily>(
        &mut entity_commands,
        &mut source,
        &mut destination,
        ExistingNonTransferJobPayloadMut {
            resource_amount,
            work_amount,
            slot_index,
            recipe,
            execution_context,
            execution_phase: None,
            harvest_delivery_sink,
            workbench_target,
            field_work_step,
            field_work_cell,
            assigned_worker,
        },
        &mut priority_inputs,
        JobKind::Harvest,
        NonTransferJobSpec {
            settlement,
            source: super::super::JobEndpoint::Entity(Entity::from_bits(5)),
            destination: super::super::JobEndpoint::AnyPublicStorage,
            labor_priority: 4,
            urgency: super::super::JobUrgency::Normal,
            target_deficit: 12,
        },
        &DesiredHarvestJob {
            core: super::super::desired::DesiredJobCore::new(settlement, 4, 12),
            source: Entity::from_bits(5),
            source_position: GridPosition::new(5, 0),
            source_name: "Oak".into(),
            resource: test_id("sticks"),
            delivery_sink: ResourceSink::PublicStock,
            amount: 12,
            urgency: super::super::JobUrgency::Normal,
            actionability: super::super::JobActionability::Actionable,
        },
    );
    system_state.apply(&mut world);

    let entity_ref = world.entity(job);
    assert_eq!(
        entity_ref.get::<JobResourceAmount>(),
        Some(&JobResourceAmount {
            resource: test_id("sticks"),
            amount: 12,
        })
    );
    assert!(entity_ref.get::<JobWorkAmount>().is_none());
    assert!(entity_ref.get::<JobSlotIndex>().is_none());
    assert!(entity_ref.get::<JobRecipe>().is_none());
    assert!(entity_ref.get::<JobRecipeExecutionContext>().is_none());
    assert_eq!(
        entity_ref.get::<JobHarvestDeliverySink>(),
        Some(&JobHarvestDeliverySink(ResourceSink::PublicStock))
    );
    assert!(entity_ref.get::<JobAssignedWorker>().is_none());
}

#[test]
fn sync_pipeline_reopens_matches_preserves_claims_and_cancels_unmatched_jobs() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();
    let mut world = World::new();
    let worker = world.spawn_empty().id();
    let entities = setup_test_entities(&mut world, worker);

    run_test_sync_with_collector(&mut world, desired_jobs_for_sync_test(), Some(&collector));

    assert_matched_open_job(&mut world, entities.matched_open);
    assert_reopened_blocked_job(&mut world, entities.reopened_blocked);
    assert_reopened_cancelled_job(&mut world, entities.reopened_cancelled);
    assert_preserved_claim(&mut world, entities.preserved_claim, worker);
    assert_cancelled_open_job(&mut world, entities.cancelled_open);
    assert_cancelled_dangling_claim(&mut world, entities.dangling_claim);
    assert_cancelled_blocked_job(&mut world, entities.cancelled_blocked);
    assert_eq!(test_job_sync_counter(&collector, "reopened_jobs"), 2);
    assert_eq!(
        test_job_sync_counter(&collector, "reopened_jobs_family_recipe_execution_total"),
        2
    );
    assert_eq!(
        test_job_sync_counter(&collector, "reopened_jobs_reason_missing_tool_total"),
        1
    );
}

#[test]
fn matched_desired_actionable_job_reopens_released_claim() {
    let mut world = World::new();
    let entity = world
        .spawn((
            TestJob,
            TestJobKey(1),
            TestJobValue(10),
            JobLifecycle::Claimed,
        ))
        .id();

    run_test_sync(
        &mut world,
        HashMap::from([(
            1,
            DesiredTestJob {
                key: 1,
                value: 101,
                spawn_order: 1,
                actionability: JobActionability::Actionable,
            },
        )]),
    );

    assert_eq!(
        world.entity(entity).get::<TestJobValue>(),
        Some(&TestJobValue(101))
    );
    assert_eq!(
        world.entity(entity).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
    assert!(world.entity(entity).get::<ClaimedByWorker>().is_none());
    assert!(world.entity(entity).get::<JobBlockedBy>().is_none());
}

#[test]
fn matched_desired_blocked_job_reblocks_released_claim_with_blocker() {
    let mut world = World::new();
    let entity = world
        .spawn((
            TestJob,
            TestJobKey(1),
            TestJobValue(10),
            JobLifecycle::Claimed,
        ))
        .id();
    let blocker = JobBlocker::MissingTool {
        tool: test_id("primitive_knife"),
    };

    run_test_sync(
        &mut world,
        HashMap::from([(
            1,
            DesiredTestJob {
                key: 1,
                value: 101,
                spawn_order: 1,
                actionability: JobActionability::Blocked(blocker),
            },
        )]),
    );

    assert_eq!(
        world.entity(entity).get::<TestJobValue>(),
        Some(&TestJobValue(101))
    );
    assert_eq!(
        world.entity(entity).get::<JobLifecycle>(),
        Some(&JobLifecycle::Blocked)
    );
    assert!(world.entity(entity).get::<ClaimedByWorker>().is_none());
    assert_eq!(
        world.entity(entity).get::<JobBlockedBy>(),
        Some(&JobBlockedBy(blocker))
    );
    assert_eq!(
        world.entity(entity).get::<JobBlockerWakeups>(),
        Some(&JobBlockerWakeups::for_blocker(blocker))
    );
}

#[test]
fn matched_desired_suspended_jobs_revalidate_to_open_or_blocked() {
    let blocker = JobBlocker::DestinationFull {
        destination: JobEndpoint::AnyPublicStorage,
    };

    let mut open_world = World::new();
    let open_job = open_world
        .spawn((
            TestJob,
            TestJobKey(1),
            TestJobValue(10),
            JobLifecycle::Suspended,
        ))
        .id();
    run_test_sync(
        &mut open_world,
        HashMap::from([(
            1,
            DesiredTestJob {
                key: 1,
                value: 101,
                spawn_order: 1,
                actionability: JobActionability::Actionable,
            },
        )]),
    );
    assert_eq!(
        open_world.entity(open_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
    assert!(open_world.entity(open_job).get::<JobBlockedBy>().is_none());

    let mut blocked_world = World::new();
    let blocked_job = blocked_world
        .spawn((
            TestJob,
            TestJobKey(1),
            TestJobValue(10),
            JobLifecycle::Suspended,
        ))
        .id();
    run_test_sync(
        &mut blocked_world,
        HashMap::from([(
            1,
            DesiredTestJob {
                key: 1,
                value: 101,
                spawn_order: 1,
                actionability: JobActionability::Blocked(blocker),
            },
        )]),
    );
    assert_eq!(
        blocked_world.entity(blocked_job).get::<JobLifecycle>(),
        Some(&JobLifecycle::Blocked)
    );
    assert_eq!(
        blocked_world.entity(blocked_job).get::<JobBlockedBy>(),
        Some(&JobBlockedBy(blocker))
    );
    assert_eq!(
        blocked_world.entity(blocked_job).get::<JobBlockerWakeups>(),
        Some(&JobBlockerWakeups::for_blocker(blocker))
    );
}

#[test]
fn matched_desired_claimed_job_with_active_claimant_stays_claimed() {
    let mut world = World::new();
    let worker = world.spawn_empty().id();
    let entity = world
        .spawn((
            TestJob,
            TestJobKey(1),
            TestJobValue(10),
            JobLifecycle::Claimed,
            ClaimedByWorker(worker),
        ))
        .id();
    let blocker = JobBlocker::MissingTool {
        tool: test_id("primitive_knife"),
    };

    run_test_sync(
        &mut world,
        HashMap::from([(
            1,
            DesiredTestJob {
                key: 1,
                value: 101,
                spawn_order: 1,
                actionability: JobActionability::Blocked(blocker),
            },
        )]),
    );

    assert_eq!(
        world.entity(entity).get::<TestJobValue>(),
        Some(&TestJobValue(101))
    );
    assert_eq!(
        world.entity(entity).get::<JobLifecycle>(),
        Some(&JobLifecycle::Claimed)
    );
    assert_eq!(
        world.entity(entity).get::<ClaimedByWorker>(),
        Some(&ClaimedByWorker(worker))
    );
    assert!(world.entity(entity).get::<JobBlockedBy>().is_none());
}

#[test]
fn sync_pipeline_spawns_missing_desired_jobs_in_sorted_order() {
    let mut world = World::new();

    run_test_sync(
        &mut world,
        HashMap::from([
            (
                2,
                DesiredTestJob {
                    key: 2,
                    value: 200,
                    spawn_order: 2,
                    actionability: super::super::JobActionability::Actionable,
                },
            ),
            (
                3,
                DesiredTestJob {
                    key: 3,
                    value: 300,
                    spawn_order: 0,
                    actionability: super::super::JobActionability::Actionable,
                },
            ),
            (
                1,
                DesiredTestJob {
                    key: 1,
                    value: 100,
                    spawn_order: 1,
                    actionability: super::super::JobActionability::Actionable,
                },
            ),
        ]),
    );

    let mut spawned_jobs: Vec<_> = world
        .query::<(Entity, &TestJobKey, &TestJobValue)>()
        .iter(&world)
        .map(|(entity, key, value)| (entity, key.0, value.0))
        .collect();
    spawned_jobs.sort_by_key(|(entity, _, _)| entity.index());

    assert_eq!(
        spawned_jobs
            .into_iter()
            .map(|(_entity, key, value)| (key, value))
            .collect::<Vec<_>>(),
        vec![(3, 300), (1, 100), (2, 200)]
    );
    assert_eq!(
        world
            .query_filtered::<Entity, With<SpawnedBySyncPipeline>>()
            .iter(&world)
            .count(),
        3
    );
}

#[test]
fn sync_pipeline_marks_blocked_desired_jobs_as_blocked() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();
    let mut world = World::new();
    let worker = world.spawn_empty().id();
    let entities = setup_test_entities(&mut world, worker);
    let spawned_key = 9;

    run_test_sync_with_collector(
        &mut world,
        HashMap::from([
            (
                1,
                DesiredTestJob {
                    key: 1,
                    value: 101,
                    spawn_order: 0,
                    actionability: super::super::JobActionability::Blocked(
                        super::super::JobBlocker::MissingTool {
                            tool: test_id("primitive_knife"),
                        },
                    ),
                },
            ),
            (
                spawned_key,
                DesiredTestJob {
                    key: spawned_key,
                    value: 909,
                    spawn_order: 1,
                    actionability: super::super::JobActionability::Blocked(
                        super::super::JobBlocker::RouteUnavailable {
                            source: super::super::JobEndpoint::Entity(Entity::from_bits(91)),
                            destination: super::super::JobEndpoint::AnyPublicStorage,
                        },
                    ),
                },
            ),
        ]),
        Some(&collector),
    );

    assert_eq!(
        world.entity(entities.matched_open).get::<JobLifecycle>(),
        Some(&JobLifecycle::Blocked)
    );
    assert_eq!(
        world
            .entity(entities.matched_open)
            .get::<super::super::JobBlockedBy>(),
        Some(&super::super::JobBlockedBy(
            super::super::JobBlocker::MissingTool {
                tool: test_id("primitive_knife"),
            }
        ))
    );
    assert_eq!(
        world
            .entity(entities.matched_open)
            .get::<super::super::JobBlockerWakeups>(),
        Some(&super::super::JobBlockerWakeups::for_blocker(
            super::super::JobBlocker::MissingTool {
                tool: test_id("primitive_knife"),
            }
        ))
    );

    let spawned = world
        .query::<(
            &TestJobKey,
            &JobLifecycle,
            Option<&super::super::JobBlockedBy>,
        )>()
        .iter(&world)
        .find(|(key, _, _)| key.0 == spawned_key)
        .map(|(_, lifecycle, blocker)| (*lifecycle, blocker.copied()));
    assert_eq!(
        spawned,
        Some((
            JobLifecycle::Blocked,
            Some(super::super::JobBlockedBy(
                super::super::JobBlocker::RouteUnavailable {
                    source: super::super::JobEndpoint::Entity(Entity::from_bits(91)),
                    destination: super::super::JobEndpoint::AnyPublicStorage,
                }
            ))
        ))
    );
    let spawned_wakeups = world
        .query::<(&TestJobKey, Option<&super::super::JobBlockerWakeups>)>()
        .iter(&world)
        .find(|(key, _)| key.0 == spawned_key)
        .and_then(|(_, wakeups)| wakeups.cloned());
    assert_eq!(
        spawned_wakeups,
        Some(super::super::JobBlockerWakeups::for_blocker(
            super::super::JobBlocker::RouteUnavailable {
                source: super::super::JobEndpoint::Entity(Entity::from_bits(91)),
                destination: super::super::JobEndpoint::AnyPublicStorage,
            }
        ))
    );
    assert_eq!(test_job_sync_counter(&collector, "blocked_jobs"), 2);
    assert_eq!(
        test_job_sync_counter(&collector, "blocked_jobs_family_recipe_execution_total"),
        2
    );
    assert_eq!(
        test_job_sync_counter(&collector, "blocked_jobs_reason_missing_tool_total"),
        1
    );
    assert_eq!(
        test_job_sync_counter(&collector, "blocked_jobs_reason_route_unavailable_total"),
        1
    );
    assert_eq!(
        test_job_sync_counter(
            &collector,
            "blocked_wakeup_reason_missing_tool_settlement_storage_resource_total"
        ),
        1
    );
    assert_eq!(
        test_job_sync_counter(
            &collector,
            "blocked_wakeup_reason_route_unavailable_navigation_changed_total"
        ),
        1
    );
    assert_eq!(
        test_job_sync_counter(
            &collector,
            "blocked_wakeup_reason_route_unavailable_source_endpoint_total"
        ),
        1
    );
    assert_eq!(
        test_job_sync_counter(
            &collector,
            "blocked_wakeup_reason_route_unavailable_destination_endpoint_total"
        ),
        1
    );
}

#[test]
fn sync_pipeline_preserves_blocked_jobs_until_they_become_actionable_again() {
    let collector = PerformanceCollector::default();
    let _collector_session = collector.activate();
    let mut world = World::new();
    let worker = world.spawn_empty().id();
    let entities = setup_test_entities(&mut world, worker);

    run_test_sync_with_collector(
        &mut world,
        HashMap::from([(
            3,
            DesiredTestJob {
                key: 3,
                value: 303,
                spawn_order: 0,
                actionability: super::super::JobActionability::Blocked(
                    super::super::JobBlocker::RouteUnavailable {
                        source: super::super::JobEndpoint::Entity(Entity::from_bits(31)),
                        destination: super::super::JobEndpoint::AnyPublicStorage,
                    },
                ),
            },
        )]),
        Some(&collector),
    );

    assert_eq!(
        world
            .entity(entities.reopened_blocked)
            .get::<TestJobValue>(),
        Some(&TestJobValue(303))
    );
    assert_eq!(
        world
            .entity(entities.reopened_blocked)
            .get::<JobLifecycle>(),
        Some(&JobLifecycle::Blocked)
    );
    assert_eq!(
        world
            .entity(entities.reopened_blocked)
            .get::<super::super::JobBlockedBy>(),
        Some(&super::super::JobBlockedBy(
            super::super::JobBlocker::RouteUnavailable {
                source: super::super::JobEndpoint::Entity(Entity::from_bits(31)),
                destination: super::super::JobEndpoint::AnyPublicStorage,
            }
        ))
    );
    assert_eq!(
        world
            .entity(entities.reopened_blocked)
            .get::<super::super::JobBlockerWakeups>(),
        Some(&super::super::JobBlockerWakeups::for_blocker(
            super::super::JobBlocker::RouteUnavailable {
                source: super::super::JobEndpoint::Entity(Entity::from_bits(31)),
                destination: super::super::JobEndpoint::AnyPublicStorage,
            }
        ))
    );
    assert_eq!(test_job_sync_counter(&collector, "blocker_transitions"), 1);
    assert_eq!(
        test_job_sync_counter(
            &collector,
            "blocker_transitions_family_recipe_execution_total"
        ),
        1
    );
    assert_eq!(
        test_job_sync_counter(
            &collector,
            "blocker_transitions_from_missing_tool_route_unavailable_total",
        ),
        1
    );
    assert_eq!(
        test_job_sync_counter(
            &collector,
            "blocked_wakeup_reason_route_unavailable_navigation_changed_total"
        ),
        1
    );
}

#[test]
fn sorted_desired_jobs_respects_the_requested_ordering_rule() {
    let sorted = sorted_desired_jobs(
        HashMap::from([
            (
                2,
                DesiredTestJob {
                    key: 2,
                    value: 200,
                    spawn_order: 2,
                    actionability: super::super::JobActionability::Actionable,
                },
            ),
            (
                3,
                DesiredTestJob {
                    key: 3,
                    value: 300,
                    spawn_order: 0,
                    actionability: super::super::JobActionability::Actionable,
                },
            ),
            (
                1,
                DesiredTestJob {
                    key: 1,
                    value: 100,
                    spawn_order: 0,
                    actionability: super::super::JobActionability::Actionable,
                },
            ),
        ]),
        |left, right| {
            left.spawn_order
                .cmp(&right.spawn_order)
                .then(left.key.cmp(&right.key))
        },
    );

    assert_eq!(
        sorted
            .into_iter()
            .map(|job| (job.key, job.value, job.spawn_order))
            .collect::<Vec<_>>(),
        vec![(1, 100, 0), (3, 300, 0), (2, 200, 2)]
    );
}

#[derive(Clone, Debug)]
struct DesiredTestNonTransfer {
    core: super::super::desired::DesiredJobCore,
    source: super::super::JobEndpoint,
    destination: super::super::JobEndpoint,
    workbench_target: Option<Entity>,
    work_amount: u16,
    slot: u8,
    recipe: RecipeId,
    execution_context: RecipeExecutionContext,
    execution_phase: super::super::RecipeExecutionPhase,
    assigned_worker: Option<Entity>,
}

impl PartialEq for DesiredTestNonTransfer {
    fn eq(&self, other: &Self) -> bool {
        self.core.settlement == other.core.settlement
            && self.source == other.source
            && self.recipe == other.recipe
            && self.slot == other.slot
    }
}
impl Eq for DesiredTestNonTransfer {}
impl PartialOrd for DesiredTestNonTransfer {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for DesiredTestNonTransfer {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.slot.cmp(&other.slot)
    }
}

impl super::super::desired::DesiredJob for DesiredTestNonTransfer {
    type Identity = super::super::desired::RecipeExecutionJobKeyIdentity;
}

fn desired_test_non_transfer_spec(desired: &DesiredTestNonTransfer) -> NonTransferJobSpec {
    NonTransferJobSpec {
        settlement: desired.core.settlement,
        source: desired.source,
        destination: desired.destination,
        labor_priority: desired.core.labor_priority,
        urgency: super::super::JobUrgency::Normal,
        target_deficit: desired.core.priority_deficit,
    }
}

struct TestNonTransferFamily;

impl JobFamilyDescriptor for TestNonTransferFamily {
    type Key = TestNonTransferKey;
    type Desired = DesiredTestNonTransfer;

    const JOB_KIND: JobKind = JobKind::RecipeExecution;

    fn job_name(
        _desired: &Self::Desired,
        _resource_catalog: &ResourceCatalog,
        _node_catalog: &NodeCatalog,
        _recipe_catalog: &RecipeCatalog,
        _construction_catalog: &ConstructionCatalog,
    ) -> String {
        "Test Job".to_string()
    }
}

impl NonTransferJobFamilyDescriptor for TestNonTransferFamily {
    fn extract_key(
        settlement: Entity,
        source: &JobSource,
        payload: ExistingNonTransferJobPayloadRef,
    ) -> Option<Self::Key> {
        let current_context = payload
            .execution_context
            .map_or(RecipeExecutionContext::Workstation, |value| value.0);

        Some(TestNonTransferKey {
            settlement,
            execution: test_recipe_execution_identity(
                current_context,
                source.0,
                payload.workbench_target.map(|target| target.0),
                payload.assigned_worker.map(JobAssignedWorker::worker),
            )?,
            phase: payload
                .execution_phase
                .map_or(super::super::RecipeExecutionPhase::Attended, |phase| {
                    phase.0
                }),
            recipe: payload.recipe?.0,
            slot: payload.slot_index?.0,
        })
    }

    fn non_transfer_spec(desired: &Self::Desired) -> NonTransferJobSpec {
        desired_test_non_transfer_spec(desired)
    }

    fn desired_payload(desired: &Self::Desired) -> DesiredNonTransferPayload {
        DesiredNonTransferPayload {
            work_amount: Some(JobWorkAmount(desired.work_amount)),
            slot_index: Some(JobSlotIndex(desired.slot)),
            recipe: Some(JobRecipe(desired.recipe)),
            execution_context: Some(JobRecipeExecutionContext(desired.execution_context)),
            execution_phase: Some(JobRecipeExecutionPhase(desired.execution_phase)),
            workbench_target: desired.workbench_target.map(JobWorkbenchTarget),
            assigned_worker: desired.assigned_worker.map(JobAssignedWorker),
            ..Default::default()
        }
    }

    fn apply_payload(
        entity_commands: &mut EntityCommands,
        payload: ExistingNonTransferJobPayloadMut<'_>,
        desired: &Self::Desired,
    ) {
        apply_non_transfer_payload_components(
            entity_commands,
            payload,
            Self::desired_payload(desired),
        );
    }

    fn spawn_payload(entity_commands: &mut EntityCommands, desired: Self::Desired) {
        entity_commands.insert((
            JobWorkAmount(desired.work_amount),
            JobSlotIndex(desired.slot),
            JobRecipe(desired.recipe),
            JobRecipeExecutionContext(desired.execution_context),
            JobRecipeExecutionPhase(desired.execution_phase),
        ));
        if let Some(workbench_target) = desired.workbench_target {
            entity_commands.insert(JobWorkbenchTarget(workbench_target));
        }
        if let Some(worker) = desired.assigned_worker {
            entity_commands.insert(JobAssignedWorker(worker));
        }
    }
}

fn test_recipe_execution_identity(
    execution_context: RecipeExecutionContext,
    source: super::super::JobEndpoint,
    workbench_target: Option<Entity>,
    assigned_worker: Option<Entity>,
) -> Option<super::super::desired::workstation::RecipeExecutionJobIdentity> {
    match execution_context {
        RecipeExecutionContext::Workstation => workbench_target
            .map(super::super::desired::workstation::RecipeExecutionJobIdentity::Workstation)
            .or_else(|| match source {
                super::super::JobEndpoint::Entity(workstation) => Some(
                    super::super::desired::workstation::RecipeExecutionJobIdentity::Workstation(
                        workstation,
                    ),
                ),
                _ => None,
            }),
        RecipeExecutionContext::Portable => Some(
            super::super::desired::workstation::RecipeExecutionJobIdentity::Portable(
                assigned_worker,
            ),
        ),
    }
}

type TestNonTransferKey = super::super::desired::RecipeExecutionJobKeyIdentity;

struct ExistingNonTransferJobParams {
    settlement: Entity,
    kind: JobKind,
    source: super::super::JobEndpoint,
    destination: super::super::JobEndpoint,
    workbench_target: Option<Entity>,
    work_amount: u16,
    slot: u8,
    recipe: RecipeId,
    execution_context: RecipeExecutionContext,
    execution_phase: Option<super::super::RecipeExecutionPhase>,
    assigned_worker: Option<Entity>,
    lifecycle: JobLifecycle,
}

fn spawn_existing_non_transfer_job(
    world: &mut World,
    params: ExistingNonTransferJobParams,
) -> Entity {
    let mut entity = world.spawn((
        SettlementJobBundle::new("test", params.settlement),
        params.kind,
        params.lifecycle,
        JobSource(params.source),
        JobDestination(params.destination),
        JobWorkAmount(params.work_amount),
        JobSlotIndex(params.slot),
        JobRecipe(params.recipe),
        JobRecipeExecutionContext(params.execution_context),
        JobPriorityInputs::new(
            params.kind.work_category(),
            1,
            u32::from(params.work_amount),
        ),
    ));
    if let Some(execution_phase) = params.execution_phase {
        entity.insert(JobRecipeExecutionPhase(execution_phase));
    }
    if let Some(workbench_target) = params.workbench_target {
        entity.insert(JobWorkbenchTarget(workbench_target));
    }
    if let Some(worker) = params.assigned_worker {
        entity.insert(JobAssignedWorker(worker));
    }
    entity.id()
}

#[test]
fn non_transfer_family_reconciles_matched_and_spawns_missing() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(1), "Test"))
        .id();
    let workstation = world.spawn_empty().id();
    let workbench = world.spawn_empty().id();
    let worker = world.spawn_empty().id();

    let existing = spawn_existing_non_transfer_job(
        &mut world,
        ExistingNonTransferJobParams {
            settlement,
            kind: JobKind::RecipeExecution,
            source: super::super::JobEndpoint::Entity(workstation),
            destination: super::super::JobEndpoint::None,
            workbench_target: Some(workbench),
            work_amount: 5,
            slot: 0,
            recipe: CRAFT_PRIMITIVE_KNIFE,
            execution_context: RecipeExecutionContext::Workstation,
            execution_phase: None,
            assigned_worker: Some(worker),
            lifecycle: JobLifecycle::Blocked,
        },
    );

    let desired = HashMap::from([
        (
            TestNonTransferKey {
                settlement,
                execution:
                    super::super::desired::workstation::RecipeExecutionJobIdentity::Workstation(
                        workbench,
                    ),
                phase: super::super::RecipeExecutionPhase::Attended,
                recipe: CRAFT_PRIMITIVE_KNIFE,
                slot: 0,
            },
            DesiredTestNonTransfer {
                core: super::super::desired::DesiredJobCore::new(settlement, 3, 8),
                source: super::super::JobEndpoint::Entity(workstation),
                destination: super::super::JobEndpoint::None,
                workbench_target: Some(workbench),
                work_amount: 9,
                slot: 0,
                recipe: CRAFT_PRIMITIVE_KNIFE,
                execution_context: RecipeExecutionContext::Workstation,
                execution_phase: super::super::RecipeExecutionPhase::Attended,
                assigned_worker: None,
            },
        ),
        (
            TestNonTransferKey {
                settlement,
                execution: super::super::desired::workstation::RecipeExecutionJobIdentity::Portable(
                    None,
                ),
                phase: super::super::RecipeExecutionPhase::Attended,
                recipe: CRAFT_WOODEN_HARPOON,
                slot: 1,
            },
            DesiredTestNonTransfer {
                core: super::super::desired::DesiredJobCore::new(settlement, 2, 4),
                source: super::super::JobEndpoint::AnyPublicStorage,
                destination: super::super::JobEndpoint::AnyPublicStorage,
                workbench_target: None,
                work_amount: 4,
                slot: 1,
                recipe: CRAFT_WOODEN_HARPOON,
                execution_context: RecipeExecutionContext::Portable,
                execution_phase: super::super::RecipeExecutionPhase::Attended,
                assigned_worker: None,
            },
        ),
    ]);

    run_non_transfer_sync(&mut world, desired);

    let existing_ref = world.entity(existing);
    assert_eq!(
        existing_ref.get::<JobBehaviorKey>(),
        Some(&JobKind::RecipeExecution.behavior_key())
    );
    assert_eq!(existing_ref.get::<JobWorkAmount>(), Some(&JobWorkAmount(9)));
    assert_eq!(
        existing_ref.get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
    assert_eq!(
        existing_ref.get::<JobSource>(),
        Some(&JobSource(super::super::JobEndpoint::Entity(workstation)))
    );
    assert_eq!(
        existing_ref.get::<JobDestination>(),
        Some(&JobDestination(super::super::JobEndpoint::None))
    );
    assert_eq!(
        existing_ref.get::<JobWorkbenchTarget>(),
        Some(&JobWorkbenchTarget(workbench))
    );
    assert_eq!(
        existing_ref.get::<JobRecipeExecutionPhase>(),
        Some(&JobRecipeExecutionPhase(
            super::super::RecipeExecutionPhase::Attended
        ))
    );

    let spawned: Vec<_> = world
        .query::<(
            &JobKind,
            &JobRecipe,
            &JobSlotIndex,
            &JobRecipeExecutionContext,
            &JobRecipeExecutionPhase,
            &JobBehaviorKey,
            Has<super::super::PlannerManagedJob>,
        )>()
        .iter(&world)
        .filter(
            |(
                _kind,
                recipe,
                slot,
                execution_context,
                execution_phase,
                _behavior_key,
                _planner_managed,
            )| {
                recipe.0 == CRAFT_WOODEN_HARPOON
                    && slot.0 == 1
                    && execution_context.0 == RecipeExecutionContext::Portable
                    && execution_phase.0 == super::super::RecipeExecutionPhase::Attended
            },
        )
        .collect();
    assert_eq!(spawned.len(), 1);
    assert_eq!(spawned[0].0, &JobKind::RecipeExecution);
    assert_eq!(spawned[0].5, &JobKind::RecipeExecution.behavior_key());
    assert!(spawned[0].6);
}

#[test]
fn non_transfer_family_cancels_legacy_workstation_recipe_jobs_when_workbench_identity_changes() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(1), "Test"))
        .id();
    let workstation = world.spawn_empty().id();
    let workbench = world.spawn_empty().id();

    let legacy = spawn_existing_non_transfer_job(
        &mut world,
        ExistingNonTransferJobParams {
            settlement,
            kind: JobKind::RecipeExecution,
            source: super::super::JobEndpoint::Entity(workstation),
            destination: super::super::JobEndpoint::None,
            workbench_target: None,
            work_amount: 5,
            slot: 0,
            recipe: CRAFT_PRIMITIVE_KNIFE,
            execution_context: RecipeExecutionContext::Workstation,
            execution_phase: None,
            assigned_worker: None,
            lifecycle: JobLifecycle::Open,
        },
    );

    let desired = HashMap::from([(
        TestNonTransferKey {
            settlement,
            execution: super::super::desired::workstation::RecipeExecutionJobIdentity::Workstation(
                workbench,
            ),
            phase: super::super::RecipeExecutionPhase::Attended,
            recipe: CRAFT_PRIMITIVE_KNIFE,
            slot: 0,
        },
        DesiredTestNonTransfer {
            core: super::super::desired::DesiredJobCore::new(settlement, 3, 8),
            source: super::super::JobEndpoint::Entity(workstation),
            destination: super::super::JobEndpoint::None,
            workbench_target: Some(workbench),
            work_amount: 9,
            slot: 0,
            recipe: CRAFT_PRIMITIVE_KNIFE,
            execution_context: RecipeExecutionContext::Workstation,
            execution_phase: super::super::RecipeExecutionPhase::Attended,
            assigned_worker: None,
        },
    )]);

    run_non_transfer_sync(&mut world, desired);

    assert_eq!(
        world.entity(legacy).get::<JobLifecycle>(),
        Some(&JobLifecycle::Cancelled)
    );
    let replacement: Vec<_> = world
        .query::<(
            Entity,
            &JobSource,
            &JobDestination,
            &JobRecipe,
            &JobSlotIndex,
        )>()
        .iter(&world)
        .filter(|(entity, source, destination, recipe, slot)| {
            *entity != legacy
                && source.0 == super::super::JobEndpoint::Entity(workstation)
                && destination.0 == super::super::JobEndpoint::None
                && recipe.0 == CRAFT_PRIMITIVE_KNIFE
                && slot.0 == 0
        })
        .collect();
    assert_eq!(replacement.len(), 1);
}

#[test]
fn non_transfer_family_cancels_invalid_and_skips_wrong_kind() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(1), "Test"))
        .id();
    let workstation = world.spawn_empty().id();

    let invalid = spawn_existing_non_transfer_job(
        &mut world,
        ExistingNonTransferJobParams {
            settlement,
            kind: JobKind::RecipeExecution,
            source: super::super::JobEndpoint::Entity(workstation),
            destination: super::super::JobEndpoint::None,
            workbench_target: None,
            work_amount: 5,
            slot: 0,
            recipe: CRAFT_PRIMITIVE_KNIFE,
            execution_context: RecipeExecutionContext::Portable,
            execution_phase: None,
            assigned_worker: None,
            lifecycle: JobLifecycle::Open,
        },
    );
    let wrong_kind = spawn_existing_non_transfer_job(
        &mut world,
        ExistingNonTransferJobParams {
            settlement,
            kind: JobKind::ConstructionWork,
            source: super::super::JobEndpoint::Entity(workstation),
            destination: super::super::JobEndpoint::None,
            workbench_target: None,
            work_amount: 5,
            slot: 0,
            recipe: CRAFT_PRIMITIVE_KNIFE,
            execution_context: RecipeExecutionContext::Workstation,
            execution_phase: None,
            assigned_worker: None,
            lifecycle: JobLifecycle::Open,
        },
    );

    run_non_transfer_sync(&mut world, HashMap::new());

    assert_eq!(
        world.entity(invalid).get::<JobLifecycle>(),
        Some(&JobLifecycle::Cancelled)
    );
    assert_eq!(
        world.entity(wrong_kind).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
}

fn run_non_transfer_sync(
    world: &mut World,
    desired: HashMap<TestNonTransferKey, DesiredTestNonTransfer>,
) {
    let mut system_state =
        SystemState::<(Commands, Query<NonTransferJobRow, With<SettlementJob>>)>::new(world);
    let (mut commands, mut jobs) = system_state.get_mut(world);

    sync_non_transfer_job_family::<TestNonTransferFamily>(
        &mut commands,
        None,
        "TestNonTransferSync",
        &mut jobs,
        desired,
        &test_resource_catalog(),
        &test_node_catalog(),
        &test_recipe_catalog(),
        &crate::gameplay::construction::test_construction_catalog(),
    );

    system_state.apply(world);
}

#[derive(Clone, Debug)]
struct DesiredTestTransfer {
    core: super::super::desired::DesiredJobCore,
    source: super::super::JobEndpoint,
    destination: super::super::JobEndpoint,
    resource: ResourceId,
    amount: u32,
}

impl PartialEq for DesiredTestTransfer {
    fn eq(&self, other: &Self) -> bool {
        self.core.settlement == other.core.settlement
            && self.destination == other.destination
            && self.resource == other.resource
    }
}
impl Eq for DesiredTestTransfer {}
impl PartialOrd for DesiredTestTransfer {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for DesiredTestTransfer {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.resource.raw().cmp(&other.resource.raw())
    }
}

impl super::super::desired::DesiredJob for DesiredTestTransfer {
    type Identity = super::super::desired::ConstructionSupplyJobIdentity;
}

struct TestTransferFamily;

impl JobFamilyDescriptor for TestTransferFamily {
    type Key = TestTransferKey;
    type Desired = DesiredTestTransfer;

    const JOB_KIND: JobKind = JobKind::HaulToConstruction;

    fn job_name(
        _desired: &Self::Desired,
        _resource_catalog: &ResourceCatalog,
        _node_catalog: &NodeCatalog,
        _recipe_catalog: &RecipeCatalog,
        _construction_catalog: &ConstructionCatalog,
    ) -> String {
        "Test Job".to_string()
    }
}

impl TransferJobFamilyDescriptor for TestTransferFamily {
    type ExtraComponents = ();

    fn extract_key(
        settlement: Entity,
        _source: &JobSource,
        destination: &JobDestination,
        resource_amount: &JobResourceAmount,
        _recipe: Option<&JobRecipe>,
    ) -> Option<Self::Key> {
        let super::super::JobEndpoint::Entity(destination) = destination.0 else {
            return None;
        };

        Some(TestTransferKey {
            settlement,
            destination,
            resource: resource_amount.resource,
        })
    }

    fn transfer_spec(desired: &Self::Desired) -> TransferJobSpec {
        TransferJobSpec {
            settlement: desired.core.settlement,
            source: desired.source,
            destination: desired.destination,
            resource: desired.resource,
            amount: desired.amount,
            labor_priority: desired.core.labor_priority,
            urgency: super::super::JobUrgency::Normal,
            target_deficit: desired.core.priority_deficit,
            assigned_worker: None,
        }
    }

    fn extra_components(_desired: Self::Desired) -> Self::ExtraComponents {}
}

type TestTransferKey = super::super::desired::ConstructionSupplyJobIdentity;

struct ExistingTransferJobParams {
    settlement: Entity,
    kind: JobKind,
    source: super::super::JobEndpoint,
    destination: super::super::JobEndpoint,
    resource: ResourceId,
    amount: u32,
    lifecycle: JobLifecycle,
}

fn spawn_existing_transfer_job(world: &mut World, params: ExistingTransferJobParams) -> Entity {
    world
        .spawn((
            SettlementJobBundle::new("test", params.settlement),
            params.kind,
            params.lifecycle,
            JobSource(params.source),
            JobDestination(params.destination),
            JobResourceAmount {
                resource: params.resource,
                amount: params.amount,
            },
            JobPriorityInputs::new(params.kind.work_category(), 1, params.amount),
        ))
        .id()
}

fn run_transfer_sync(world: &mut World, desired: HashMap<TestTransferKey, DesiredTestTransfer>) {
    let mut system_state =
        SystemState::<(Commands, Query<TransferJobRow, With<SettlementJob>>)>::new(world);
    let (mut commands, mut jobs) = system_state.get_mut(world);

    sync_transfer_job_family::<TestTransferFamily>(
        &mut commands,
        None,
        "TestTransferSync",
        &mut jobs,
        desired,
        &test_resource_catalog(),
        &test_node_catalog(),
        &test_recipe_catalog(),
        &crate::gameplay::construction::test_construction_catalog(),
    );

    system_state.apply(world);
}

#[test]
fn transfer_family_reconciles_matched_and_spawns_missing() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(1), "Test"))
        .id();
    let site_a = world.spawn_empty().id();
    let site_b = world.spawn_empty().id();

    let existing = spawn_existing_transfer_job(
        &mut world,
        ExistingTransferJobParams {
            settlement,
            kind: JobKind::HaulToConstruction,
            source: super::super::JobEndpoint::AnyPublicStorage,
            destination: super::super::JobEndpoint::Entity(site_a),
            resource: test_id("sticks"),
            amount: 5,
            lifecycle: JobLifecycle::Open,
        },
    );

    let desired = HashMap::from([
        (
            super::super::desired::ConstructionSupplyJobIdentity {
                settlement,
                destination: site_a,
                resource: test_id("sticks"),
            },
            DesiredTestTransfer {
                core: super::super::desired::DesiredJobCore::new(settlement, 2, 10),
                source: super::super::JobEndpoint::AnyPublicStorage,
                destination: super::super::JobEndpoint::Entity(site_a),
                resource: test_id("sticks"),
                amount: 8,
            },
        ),
        (
            super::super::desired::ConstructionSupplyJobIdentity {
                settlement,
                destination: site_b,
                resource: test_id("stone"),
            },
            DesiredTestTransfer {
                core: super::super::desired::DesiredJobCore::new(settlement, 2, 4),
                source: super::super::JobEndpoint::AnyPublicStorage,
                destination: super::super::JobEndpoint::Entity(site_b),
                resource: test_id("stone"),
                amount: 4,
            },
        ),
    ]);

    run_transfer_sync(&mut world, desired);

    let existing_ref = world.entity(existing);
    assert_eq!(
        existing_ref.get::<JobBehaviorKey>(),
        Some(&JobKind::HaulToConstruction.behavior_key())
    );
    assert_eq!(
        existing_ref.get::<JobResourceAmount>(),
        Some(&JobResourceAmount {
            resource: test_id("sticks"),
            amount: 8,
        })
    );
    assert_eq!(
        existing_ref.get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );

    let spawned: Vec<_> = world
        .query::<(
            &JobDestination,
            &JobResourceAmount,
            &JobKind,
            &JobBehaviorKey,
            Has<super::super::PlannerManagedJob>,
        )>()
        .iter(&world)
        .filter(|(dest, res, _kind, _behavior_key, _planner_managed)| {
            dest.0 == super::super::JobEndpoint::Entity(site_b) && res.resource == test_id("stone")
        })
        .collect();
    assert_eq!(spawned.len(), 1);
    assert_eq!(spawned[0].2, &JobKind::HaulToConstruction);
    assert_eq!(spawned[0].3, &JobKind::HaulToConstruction.behavior_key());
    assert_eq!(spawned[0].1.amount, 4);
    assert!(spawned[0].4);
}

#[test]
fn transfer_family_cancels_unmatched_and_skips_wrong_kind() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(1), "Test"))
        .id();
    let site = world.spawn_empty().id();

    let unmatched = spawn_existing_transfer_job(
        &mut world,
        ExistingTransferJobParams {
            settlement,
            kind: JobKind::HaulToConstruction,
            source: super::super::JobEndpoint::AnyPublicStorage,
            destination: super::super::JobEndpoint::Entity(site),
            resource: test_id("sticks"),
            amount: 5,
            lifecycle: JobLifecycle::Open,
        },
    );

    let wrong_kind = spawn_existing_transfer_job(
        &mut world,
        ExistingTransferJobParams {
            settlement,
            kind: JobKind::HaulToPublicStorage,
            source: super::super::JobEndpoint::Entity(site),
            destination: super::super::JobEndpoint::AnyPublicStorage,
            resource: test_id("sticks"),
            amount: 3,
            lifecycle: JobLifecycle::Open,
        },
    );

    run_transfer_sync(&mut world, HashMap::new());

    assert_eq!(
        world.entity(unmatched).get::<JobLifecycle>(),
        Some(&JobLifecycle::Cancelled)
    );
    assert_eq!(
        world.entity(wrong_kind).get::<JobLifecycle>(),
        Some(&JobLifecycle::Open),
        "wrong-kind job should not be touched"
    );
}

#[test]
fn transfer_family_cancels_jobs_with_invalid_endpoint() {
    let mut world = World::new();
    let settlement = world
        .spawn(SettlementBundle::new(SettlementId::new(1), "Test"))
        .id();

    let invalid = spawn_existing_transfer_job(
        &mut world,
        ExistingTransferJobParams {
            settlement,
            kind: JobKind::HaulToConstruction,
            source: super::super::JobEndpoint::AnyPublicStorage,
            destination: super::super::JobEndpoint::AnyPublicStorage,
            resource: test_id("sticks"),
            amount: 5,
            lifecycle: JobLifecycle::Open,
        },
    );

    run_transfer_sync(&mut world, HashMap::new());

    assert_eq!(
        world.entity(invalid).get::<JobLifecycle>(),
        Some(&JobLifecycle::Cancelled)
    );
}
