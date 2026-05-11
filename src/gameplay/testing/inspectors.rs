use super::resource_snapshots::{
    TestingResourceAmountSnapshot, inventory_resource_amount_snapshots,
};
use crate::gameplay::ai::{
    ActivityPlanOwner, ActivityPrimitive, CurrentActivityPlan, CurrentIntention, LifeState,
    MoveToTarget,
};
use crate::gameplay::construction::prelude::ConstructionState;
use crate::gameplay::economy::{Inventory, StorageAccess};
use crate::gameplay::jobs::{
    ClaimedByWorker, JobAssignedWorker, JobBlockedBy, JobBlocker, JobBlockerWakeups,
    JobDestination, JobEndpoint, JobKind, JobLifecycle, JobRecipe, JobResourceAmount, JobSource,
    JobWorkAmount, NeedsPublicStorageHauling, SuppressPublicStorageHaulJobs,
};
use crate::gameplay::settlement::{
    BelongsToSettlement, Citizen, CitizenCapabilities, SettlementBuildQueue, SettlementJob,
};
use crate::gameplay::world::{GridPosition, GridRect};
use crate::prelude::*;

#[cfg(test)]
use crate::gameplay::settlement::ConstructionSite;

#[cfg(test)]
fn named_entity_label(world: &World, entity: Entity) -> String {
    world
        .get::<Name>(entity)
        .map(|name| name.as_str().to_string())
        .unwrap_or_else(|| format!("{entity:?}"))
}

#[cfg(test)]
fn reservation_source_family(
    _world: &World,
    purpose: crate::gameplay::economy::ReservationPurposeId,
) -> &'static str {
    if purpose == crate::gameplay::catalog::vanilla_ids::reservation_purposes::FOOD_SOURCE {
        "public-meal"
    } else if purpose
        == crate::gameplay::catalog::vanilla_ids::reservation_purposes::PUBLIC_STORAGE_SOURCE
    {
        "public-storage"
    } else if purpose
        == crate::gameplay::catalog::vanilla_ids::reservation_purposes::WORKSTATION_OUTPUT_SOURCE
    {
        "workstation-output"
    } else {
        "other"
    }
}

#[cfg(test)]
pub fn reservation_trace_summary(world: &World, reservation_entity: Entity) -> String {
    let reservation = world
        .get::<crate::gameplay::economy::Reservation>(reservation_entity)
        .expect("reservation trace summaries require a Reservation component");
    let target = world
        .get::<crate::gameplay::economy::ReservesTarget>(reservation_entity)
        .map(|target| target.target())
        .expect("reservation trace summaries require a ReservesTarget component");
    let owner = world
        .get::<crate::gameplay::economy::HeldByReservationOwner>(reservation_entity)
        .map(|owner| owner.owner())
        .expect("reservation trace summaries require a HeldByReservationOwner component");
    let purpose_key = world
        .get_resource::<crate::gameplay::economy::ReservationPurposeRegistry>()
        .and_then(|registry| registry.lookup(reservation.purpose))
        .map(|descriptor| descriptor.key.as_str())
        .unwrap_or("<unknown-purpose>");
    let resource_key = world
        .get_resource::<crate::prelude::ResourceCatalog>()
        .map(|catalog| catalog.key(reservation.resource))
        .unwrap_or("<unknown-resource>");
    let family = reservation_source_family(world, reservation.purpose);

    format!(
        "owner={} family={family} target={} resource={resource_key} amount={} purpose={purpose_key}",
        named_entity_label(world, owner),
        named_entity_label(world, target),
        reservation.amount,
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestingStorageSnapshot {
    pub access: StorageAccess,
    pub position: Option<GridPosition>,
    pub contents: Vec<TestingResourceAmountSnapshot>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestingJobSnapshot {
    pub entity: Entity,
    pub settlement: Option<Entity>,
    pub kind: JobKind,
    pub lifecycle: JobLifecycle,
    pub source: JobEndpoint,
    pub destination: JobEndpoint,
    pub recipe: Option<JobRecipe>,
    pub resource_amount: Option<JobResourceAmount>,
    pub work_amount: Option<JobWorkAmount>,
    pub claimed_by: Option<Entity>,
    pub assigned_worker: Option<Entity>,
    pub blocked_by: Option<JobBlocker>,
    pub blocker_wakeups: Option<JobBlockerWakeups>,
}

impl TestingJobSnapshot {
    pub fn blocker(&self) -> Option<JobBlocker> {
        self.blocked_by
    }

    pub fn is_open_actionable(&self) -> bool {
        self.lifecycle == JobLifecycle::Open && self.blocked_by.is_none()
    }

    pub fn is_blocked(&self) -> bool {
        self.lifecycle == JobLifecycle::Blocked && self.blocked_by.is_some()
    }

    pub fn reopened_from(&self, previous: &Self) -> bool {
        self.entity == previous.entity
            && previous.is_blocked()
            && !self.lifecycle.is_terminal()
            && self.blocked_by.is_none()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TestingCitizenSnapshot {
    pub entity: Entity,
    pub settlement: Option<Entity>,
    pub name: Option<String>,
    pub intention: CurrentIntention,
    pub plan_owner: Option<ActivityPlanOwner>,
    pub current_activity: Option<ActivityPrimitive>,
    pub move_target: Option<GridRect>,
    pub carried_resources: Vec<TestingResourceAmountSnapshot>,
    pub storage_access: Option<StorageAccess>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestingQueuedBuildSnapshot {
    pub site: Entity,
    pub building: crate::gameplay::construction::prelude::BuildingContentId,
    pub position: GridPosition,
    pub state: ConstructionState,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TestingWorkerSnapshot {
    pub entity: Entity,
    pub name: Option<String>,
    pub carried_resources: Vec<TestingResourceAmountSnapshot>,
    pub storage_access: Option<StorageAccess>,
    pub needs_public_storage_hauling: bool,
    pub suppress_public_storage_haul_jobs: bool,
    pub intention: Option<CurrentIntention>,
    pub claimed_jobs: Vec<Entity>,
    pub capabilities: Option<CitizenCapabilities>,
    pub life_state: Option<LifeState>,
    pub plan_owner: Option<ActivityPlanOwner>,
    pub current_activity: Option<ActivityPrimitive>,
}

pub fn collect_storage_snapshots(
    world: &mut World,
    include: impl Fn(Entity, &StorageAccess) -> bool,
) -> Vec<TestingStorageSnapshot> {
    let mut snapshots = world
        .query::<(Entity, &Inventory, &StorageAccess, Option<&GridPosition>)>()
        .iter(world)
        .filter(|(entity, _inventory, access, _position)| include(*entity, access))
        .map(
            |(_entity, inventory, access, position)| TestingStorageSnapshot {
                access: *access,
                position: position.copied(),
                contents: inventory_resource_amount_snapshots(inventory),
            },
        )
        .collect::<Vec<_>>();
    snapshots.sort_unstable_by_key(|snapshot| {
        snapshot.position.map_or((i32::MIN, i32::MIN), |position| {
            (position.0.y, position.0.x)
        })
    });
    snapshots
}

pub fn collect_job_snapshots(world: &mut World) -> Vec<TestingJobSnapshot> {
    let mut snapshots = world
        .query_filtered::<(
            Entity,
            Option<&BelongsToSettlement>,
            &JobKind,
            &JobLifecycle,
            &JobSource,
            &JobDestination,
            Option<&JobRecipe>,
            Option<&JobResourceAmount>,
            Option<&JobWorkAmount>,
            Option<&ClaimedByWorker>,
            Option<&JobAssignedWorker>,
            Option<&JobBlockedBy>,
            Option<&JobBlockerWakeups>,
        ), With<SettlementJob>>()
        .iter(world)
        .map(
            |(
                entity,
                belongs_to,
                kind,
                lifecycle,
                source,
                destination,
                recipe,
                resource_amount,
                work_amount,
                claimed_by,
                assigned_worker,
                blocked_by,
                blocker_wakeups,
            )| TestingJobSnapshot {
                entity,
                settlement: belongs_to.map(|belongs_to| belongs_to.settlement()),
                kind: *kind,
                lifecycle: *lifecycle,
                source: source.0,
                destination: destination.0,
                recipe: recipe.copied(),
                resource_amount: resource_amount.copied(),
                work_amount: work_amount.copied(),
                claimed_by: claimed_by.map(|claimed_by| claimed_by.worker()),
                assigned_worker: assigned_worker.map(|assigned_worker| assigned_worker.worker()),
                blocked_by: blocked_by.map(|blocked_by| blocked_by.blocker()),
                blocker_wakeups: blocker_wakeups.cloned(),
            },
        )
        .collect::<Vec<_>>();
    snapshots.sort_unstable_by_key(|snapshot| snapshot.entity.to_bits());
    snapshots
}

pub fn collect_citizen_snapshots(world: &mut World) -> Vec<TestingCitizenSnapshot> {
    let mut snapshots = world
        .query_filtered::<(
            Entity,
            Option<&BelongsToSettlement>,
            Option<&Name>,
            &CurrentIntention,
            Option<&CurrentActivityPlan>,
            Option<&MoveToTarget>,
            Option<&Inventory>,
            Option<&StorageAccess>,
        ), With<Citizen>>()
        .iter(world)
        .map(
            |(entity, belongs_to, name, intention, plan, move_target, inventory, access)| {
                TestingCitizenSnapshot {
                    entity,
                    settlement: belongs_to.map(|belongs_to| belongs_to.settlement()),
                    name: name.map(|name| name.as_str().to_string()),
                    intention: *intention,
                    plan_owner: plan.map(CurrentActivityPlan::owner),
                    current_activity: plan.and_then(CurrentActivityPlan::current).cloned(),
                    move_target: move_target.map(MoveToTarget::destination),
                    carried_resources: inventory
                        .map(inventory_resource_amount_snapshots)
                        .unwrap_or_default(),
                    storage_access: access.copied(),
                }
            },
        )
        .collect::<Vec<_>>();
    snapshots.sort_unstable_by_key(|snapshot| snapshot.entity.to_bits());
    snapshots
}

pub fn collect_worker_snapshots(
    world: &mut World,
    settlement: Entity,
) -> Vec<TestingWorkerSnapshot> {
    let mut snapshots = world
        .query_filtered::<(
            Entity,
            &BelongsToSettlement,
            Option<&Name>,
            Option<&Inventory>,
            Option<&StorageAccess>,
            Has<NeedsPublicStorageHauling>,
            Has<SuppressPublicStorageHaulJobs>,
            Option<&CurrentIntention>,
            Option<&crate::gameplay::jobs::ClaimedSettlementJobs>,
            Option<&CitizenCapabilities>,
            Option<&LifeState>,
            Option<&CurrentActivityPlan>,
        ), With<Citizen>>()
        .iter(world)
        .filter(|(_entity, belongs_to, ..)| belongs_to.settlement() == settlement)
        .map(
            |(
                entity,
                _belongs_to,
                name,
                inventory,
                access,
                needs_public_storage_hauling,
                suppress_public_storage_haul_jobs,
                intention,
                claimed_jobs,
                capabilities,
                life_state,
                plan,
            )| TestingWorkerSnapshot {
                entity,
                name: name.map(|name| name.as_str().to_string()),
                carried_resources: inventory
                    .map(inventory_resource_amount_snapshots)
                    .unwrap_or_default(),
                storage_access: access.copied(),
                needs_public_storage_hauling,
                suppress_public_storage_haul_jobs,
                intention: intention.copied(),
                claimed_jobs: claimed_jobs
                    .map(|jobs| jobs.iter().collect())
                    .unwrap_or_default(),
                capabilities: capabilities.cloned(),
                life_state: life_state.copied(),
                plan_owner: plan.map(CurrentActivityPlan::owner),
                current_activity: plan.and_then(CurrentActivityPlan::current).cloned(),
            },
        )
        .collect::<Vec<_>>();
    snapshots.sort_unstable_by_key(|snapshot| snapshot.entity.to_bits());
    snapshots
}

pub fn collect_queued_build_snapshots(
    world: &World,
    settlement: Entity,
) -> Vec<TestingQueuedBuildSnapshot> {
    let Some(build_queue) = world.get::<SettlementBuildQueue>(settlement) else {
        return Vec::new();
    };

    let mut snapshots = build_queue
        .iter()
        .map(|entry| {
            let position = *world
                .get::<GridPosition>(entry.site)
                .expect("queued build site should expose a position");
            let target = world
                .get::<crate::gameplay::construction::prelude::ConstructionTarget>(entry.site)
                .expect("queued build site should expose a construction target");
            let state = *world
                .get::<ConstructionState>(entry.site)
                .expect("queued build site should expose a construction state");
            assert_eq!(
                target.0, entry.building,
                "queued build site target should match the queued building"
            );

            TestingQueuedBuildSnapshot {
                site: entry.site,
                building: entry.building,
                position,
                state,
            }
        })
        .collect::<Vec<_>>();
    snapshots.sort_unstable_by_key(|snapshot| {
        (
            snapshot.building.clone(),
            snapshot.position.0.y,
            snapshot.position.0.x,
            snapshot.site.to_bits(),
        )
    });
    snapshots
}

pub fn format_worker_snapshot(snapshot: &TestingWorkerSnapshot) -> String {
    let name = snapshot.name.as_deref().unwrap_or("?");
    format!(
        "{entity:?} {name}: carry={carry:?}, access={access:?}, needs_haul={needs_haul}, \
         suppress={suppress}, intention={intention:?}, claimed_jobs={claimed_jobs:?}, \
         capabilities={capabilities:?}, life_state={life_state:?}, plan={plan:?}/{activity:?}",
        entity = snapshot.entity,
        carry = snapshot.carried_resources,
        access = snapshot.storage_access,
        needs_haul = snapshot.needs_public_storage_hauling,
        suppress = snapshot.suppress_public_storage_haul_jobs,
        intention = snapshot.intention,
        claimed_jobs = snapshot.claimed_jobs,
        capabilities = snapshot.capabilities,
        life_state = snapshot.life_state,
        plan = snapshot.plan_owner,
        activity = snapshot.current_activity,
    )
}

pub fn site_related_job_snapshots(
    jobs: &[TestingJobSnapshot],
    site: Entity,
) -> Vec<TestingJobSnapshot> {
    jobs.iter()
        .filter(|job| matches_site_endpoint(site, job.source, job.destination))
        .cloned()
        .collect()
}

fn matches_site_endpoint(site: Entity, source: JobEndpoint, destination: JobEndpoint) -> bool {
    matches!(
        (source, destination),
        (JobEndpoint::Entity(entity), _) | (_, JobEndpoint::Entity(entity)) if entity == site
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::crafting::CRAFT_WOODEN_HARPOON;
    use crate::gameplay::settlement::QueuedBuildOrder;
    use crate::prelude::*;

    #[test]
    fn collect_job_snapshots_orders_by_entity_and_keeps_optional_fields() {
        let mut world = World::new();
        let settlement = world.spawn_empty().id();
        let worker = world.spawn_empty().id();
        let blocked_workstation = world.spawn_empty().id();
        let first_job = world
            .spawn((
                SettlementJob,
                BelongsToSettlement(settlement),
                JobKind::ConstructionWork,
                JobLifecycle::Claimed,
                JobSource(JobEndpoint::Entity(worker)),
                JobDestination(JobEndpoint::AnyPublicStorage),
                JobRecipe(CRAFT_WOODEN_HARPOON),
                JobResourceAmount {
                    resource: test_id("stone"),
                    amount: 2,
                },
                JobWorkAmount(5),
                ClaimedByWorker(worker),
                JobAssignedWorker(worker),
            ))
            .id();
        let second_job = world
            .spawn((
                SettlementJob,
                BelongsToSettlement(settlement),
                JobKind::HaulToPublicStorage,
                JobLifecycle::Blocked,
                JobSource(JobEndpoint::None),
                JobDestination(JobEndpoint::Entity(blocked_workstation)),
                JobBlockedBy(JobBlocker::WorkstationInvalid {
                    workstation: blocked_workstation,
                    reason: crate::gameplay::jobs::WorkstationJobBlocker::OutputBlocked,
                }),
                JobBlockerWakeups::for_blocker(JobBlocker::WorkstationInvalid {
                    workstation: blocked_workstation,
                    reason: crate::gameplay::jobs::WorkstationJobBlocker::OutputBlocked,
                }),
            ))
            .id();

        let snapshots = collect_job_snapshots(&mut world);

        assert_eq!(snapshots.len(), 2);
        assert!(snapshots[0].entity.to_bits() < snapshots[1].entity.to_bits());
        let ordered_entities = snapshots
            .iter()
            .map(|snapshot| snapshot.entity)
            .collect::<Vec<_>>();
        assert!(ordered_entities.contains(&first_job));
        assert!(ordered_entities.contains(&second_job));
        assert!(snapshots.iter().any(|snapshot| {
            snapshot.entity == first_job
                && snapshot.settlement == Some(settlement)
                && snapshot.recipe == Some(JobRecipe(CRAFT_WOODEN_HARPOON))
                && snapshot.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("stone"),
                        amount: 2,
                    })
                && snapshot.work_amount == Some(JobWorkAmount(5))
                && snapshot.claimed_by == Some(worker)
                && snapshot.assigned_worker == Some(worker)
                && snapshot.blocked_by.is_none()
                && snapshot.blocker_wakeups.is_none()
        }));
        assert!(snapshots.iter().any(|snapshot| {
            snapshot.entity == second_job
                && snapshot.lifecycle == JobLifecycle::Blocked
                && snapshot.blocked_by
                    == Some(JobBlocker::WorkstationInvalid {
                        workstation: blocked_workstation,
                        reason: crate::gameplay::jobs::WorkstationJobBlocker::OutputBlocked,
                    })
                && snapshot.blocker_wakeups
                    == Some(JobBlockerWakeups::for_blocker(
                        JobBlocker::WorkstationInvalid {
                            workstation: blocked_workstation,
                            reason: crate::gameplay::jobs::WorkstationJobBlocker::OutputBlocked,
                        },
                    ))
        }));
    }

    #[test]
    fn testing_job_snapshot_helpers_distinguish_actionable_blocked_and_reopened_work() {
        let entity = Entity::from_bits(41);
        let blocked = TestingJobSnapshot {
            entity,
            settlement: None,
            kind: JobKind::Harvest,
            lifecycle: JobLifecycle::Blocked,
            source: JobEndpoint::Entity(Entity::from_bits(42)),
            destination: JobEndpoint::AnyPublicStorage,
            recipe: None,
            resource_amount: None,
            work_amount: None,
            claimed_by: None,
            assigned_worker: None,
            blocked_by: Some(JobBlocker::MissingTool {
                tool: test_id("stone"),
            }),
            blocker_wakeups: Some(JobBlockerWakeups::for_blocker(JobBlocker::MissingTool {
                tool: test_id("stone"),
            })),
        };
        let reopened = TestingJobSnapshot {
            lifecycle: JobLifecycle::Open,
            blocked_by: None,
            blocker_wakeups: None,
            ..blocked.clone()
        };

        assert!(blocked.is_blocked());
        assert!(!blocked.is_open_actionable());
        assert_eq!(
            blocked.blocker(),
            Some(JobBlocker::MissingTool {
                tool: test_id("stone"),
            })
        );
        assert!(reopened.is_open_actionable());
        assert!(!reopened.is_blocked());
        assert!(reopened.reopened_from(&blocked));
    }

    #[test]
    fn collect_queued_build_snapshots_orders_by_building_then_position() {
        let mut world = World::new();
        let settlement = world.spawn_empty().id();
        let hut_id = crate::gameplay::construction::prelude::BuildingContentId::from("hut");
        let site_b = world
            .spawn((
                ConstructionSite,
                GridPosition::new(3, 1),
                ConstructionTarget(hut_id.clone()),
                ConstructionState::Planned,
            ))
            .id();
        let site_a = world
            .spawn((
                ConstructionSite,
                GridPosition::new(1, 1),
                ConstructionTarget(hut_id.clone()),
                ConstructionState::Supplied,
            ))
            .id();
        let mut queue = SettlementBuildQueue::default();
        queue.push(QueuedBuildOrder {
            building: hut_id.clone(),
            site: site_b,
        });
        queue.push(QueuedBuildOrder {
            building: hut_id.clone(),
            site: site_a,
        });
        world.entity_mut(settlement).insert(queue);

        let snapshots = collect_queued_build_snapshots(&world, settlement);

        assert_eq!(snapshots.len(), 2);
        assert_eq!(snapshots[0].site, site_a);
        assert_eq!(snapshots[1].site, site_b);
    }
}
