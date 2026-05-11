use super::inspectors::{
    TestingJobSnapshot, TestingStorageSnapshot, collect_job_snapshots, site_related_job_snapshots,
};
use crate::gameplay::construction::components::RemainingConstructionWork;
use crate::gameplay::construction::prelude::{
    BuildingContentId, ConstructionState, ConstructionTarget,
};
use crate::gameplay::economy::{Inventory, StorageAccess};
use crate::gameplay::settlement::{
    Building, ResourceId, ResourceSummary, SettlementStorageSummary,
};
use crate::gameplay::world::GridPosition;
use crate::prelude::*;

#[cfg(test)]
use crate::gameplay::jobs::{
    JobBlockedBy, JobBlocker, JobBlockerWakeups, JobDestination, JobEndpoint, JobKind,
    JobLifecycle, JobSource,
};
#[cfg(test)]
use crate::gameplay::settlement::{
    BelongsToSettlement, SettlementJob, StarterStash, StarterStashBundle,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TestingConstructionSnapshot {
    pub site: Option<Entity>,
    pub state: Option<ConstructionState>,
    pub remaining_work: Option<RemainingConstructionWork>,
    pub completed_building_present: bool,
}

pub fn collect_construction_snapshot(
    world: &mut World,
    building: impl Into<BuildingContentId>,
    anchor: GridPosition,
) -> TestingConstructionSnapshot {
    let building = building.into();
    let site = world
        .query_filtered::<(
            Entity,
            &GridPosition,
            &ConstructionTarget,
            &ConstructionState,
        ), With<crate::gameplay::settlement::ConstructionSite>>()
        .iter(world)
        .find_map(|(entity, position, target, state)| {
            (*position == anchor && *target == ConstructionTarget(building.clone()))
                .then_some((entity, *state))
        });

    TestingConstructionSnapshot {
        site: site.map(|(entity, _state)| entity),
        state: site.map(|(_entity, state)| state),
        remaining_work: site
            .and_then(|(entity, _state)| world.get::<RemainingConstructionWork>(entity).copied()),
        completed_building_present: world
            .query_filtered::<(&Building, &GridPosition), With<Building>>()
            .iter(world)
            .any(|(built, position)| built.content_id() == &building && *position == anchor),
    }
}

pub fn collect_settlement_job_snapshots(
    world: &mut World,
    settlement: Entity,
) -> Vec<TestingJobSnapshot> {
    collect_job_snapshots(world)
        .into_iter()
        .filter(|job| job.settlement == Some(settlement))
        .collect()
}

pub fn collect_site_job_snapshots(world: &mut World, site: Entity) -> Vec<TestingJobSnapshot> {
    let jobs = collect_job_snapshots(world);
    site_related_job_snapshots(&jobs, site)
}

pub fn collect_single_marked_storage_snapshot<M: Component>(
    world: &mut World,
    access: StorageAccess,
) -> Option<TestingStorageSnapshot> {
    world
        .query_filtered::<(&Inventory, &StorageAccess, Option<&GridPosition>), With<M>>()
        .iter(world)
        .find_map(|(inventory, storage_access, position)| {
            (*storage_access == access).then_some(TestingStorageSnapshot {
                access: *storage_access,
                position: position.copied(),
                contents: super::resource_snapshots::inventory_resource_amount_snapshots(inventory),
            })
        })
}

pub fn capture_entity_resource_amount(
    world: &World,
    entity: Entity,
    resource: ResourceId,
) -> Option<u32> {
    world
        .get::<Inventory>(entity)
        .map(|inventory| inventory.amount(resource))
}

pub fn capture_settlement_resource_summary(
    world: &World,
    settlement: Entity,
    resource: ResourceId,
) -> Option<ResourceSummary> {
    world
        .get::<SettlementStorageSummary>(settlement)
        .and_then(|summary| summary.get(resource))
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    #[test]
    fn collect_construction_snapshot_captures_site_and_completed_building_presence() {
        let mut world = World::new();
        let settlement = world.spawn_empty().id();
        let anchor = GridPosition::new(4, 7);
        let hut_id = crate::gameplay::construction::prelude::BuildingContentId::from("hut");
        let site = world
            .spawn((
                crate::gameplay::settlement::ConstructionSite,
                BelongsToSettlement(settlement),
                anchor,
                ConstructionTarget(hut_id.clone()),
                ConstructionState::UnderConstruction,
                RemainingConstructionWork(12),
            ))
            .id();

        let snapshot = collect_construction_snapshot(&mut world, &hut_id, anchor);
        assert_eq!(
            snapshot,
            TestingConstructionSnapshot {
                site: Some(site),
                state: Some(ConstructionState::UnderConstruction),
                remaining_work: Some(RemainingConstructionWork(12)),
                completed_building_present: false,
            }
        );

        world.spawn((
            crate::gameplay::construction::prelude::Building::from(hut_id.clone()),
            BelongsToSettlement(settlement),
            anchor,
        ));

        let completed = collect_construction_snapshot(&mut world, &hut_id, anchor);
        assert!(completed.completed_building_present);
        assert_eq!(completed.site, Some(site));
    }

    #[test]
    fn collect_settlement_job_snapshots_filters_to_requested_settlement() {
        let mut world = World::new();
        let alpha = world.spawn_empty().id();
        let beta = world.spawn_empty().id();
        let alpha_job = world
            .spawn((
                SettlementJob,
                BelongsToSettlement(alpha),
                JobKind::ConstructionWork,
                JobLifecycle::Blocked,
                JobSource(JobEndpoint::None),
                JobDestination(JobEndpoint::None),
                JobBlockedBy(JobBlocker::MissingTool {
                    tool: test_id("stone"),
                }),
                JobBlockerWakeups::for_blocker(JobBlocker::MissingTool {
                    tool: test_id("stone"),
                }),
            ))
            .id();
        world.spawn((
            SettlementJob,
            BelongsToSettlement(beta),
            JobKind::HaulToPublicStorage,
            JobLifecycle::Open,
            JobSource(JobEndpoint::None),
            JobDestination(JobEndpoint::None),
        ));

        assert_eq!(
            collect_settlement_job_snapshots(&mut world, alpha),
            vec![TestingJobSnapshot {
                entity: alpha_job,
                settlement: Some(alpha),
                kind: JobKind::ConstructionWork,
                lifecycle: JobLifecycle::Blocked,
                source: JobEndpoint::None,
                destination: JobEndpoint::None,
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
            }]
        );
    }

    #[test]
    fn collect_single_marked_storage_snapshot_filters_by_marker_and_access() {
        let mut world = World::new();
        let settlement = world.spawn_empty().id();
        let stash = world
            .spawn((
                StarterStashBundle::new(settlement),
                GridPosition::new(2, 3),
                StorageAccess::Public,
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("stone"), 5);
                    inventory
                },
            ))
            .id();
        world.spawn((GridPosition::new(9, 9), StorageAccess::Public, {
            let mut inventory = Inventory::default();
            inventory.add_stable(test_id("stone"), 2);
            inventory
        }));

        let snapshot = collect_single_marked_storage_snapshot::<StarterStash>(
            &mut world,
            StorageAccess::Public,
        )
        .expect("starter stash storage should be captured");

        assert_eq!(world.get::<StarterStash>(stash), Some(&StarterStash));
        assert_eq!(snapshot.access, StorageAccess::Public);
        assert_eq!(snapshot.position, Some(GridPosition::new(2, 3)));
        assert_eq!(
            capture_entity_resource_amount(&world, stash, test_id("stone")),
            Some(5)
        );
    }

    #[test]
    fn capture_settlement_resource_summary_returns_owned_summary_for_resource() {
        let mut world = World::new();
        let settlement = world.spawn_empty().id();
        let mut summary = SettlementStorageSummary::default();
        summary.set(
            test_id("sticks"),
            ResourceSummary {
                total_owned: 8,
                fetchable_public: 5,
                reserved_or_committed: 3,
            },
        );
        world.entity_mut(settlement).insert(summary);

        assert_eq!(
            capture_settlement_resource_summary(&world, settlement, test_id("sticks")),
            Some(ResourceSummary {
                total_owned: 8,
                fetchable_public: 5,
                reserved_or_committed: 3,
            })
        );
        assert_eq!(
            capture_settlement_resource_summary(&world, settlement, test_id("stone")),
            None
        );
    }
}
