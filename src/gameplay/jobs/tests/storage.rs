use super::*;
use crate::gameplay::world::HarvestFacetSeed;

fn public_storage_haul_snapshots(app: &mut App, settlement: Entity) -> Vec<TestingJobSnapshot> {
    collect_settlement_job_snapshots(app.world_mut(), settlement)
        .into_iter()
        .filter(|job| job.kind == JobKind::HaulToPublicStorage)
        .collect()
}

fn public_storage_haul_job_records(
    app: &mut App,
    settlement: Entity,
) -> Vec<(
    JobSource,
    JobResourceAmount,
    JobPriorityInputs,
    Option<JobAssignedWorker>,
)> {
    let world = app.world_mut();
    world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &BelongsToSettlement,
            &JobSource,
            &JobResourceAmount,
            &JobPriorityInputs,
            Option<&JobAssignedWorker>,
        )>()
        .iter(world)
        .filter(|(kind, lifecycle, belongs_to, _, _, _, _)| {
            **kind == JobKind::HaulToPublicStorage
                && !lifecycle.is_terminal()
                && belongs_to.settlement() == settlement
        })
        .map(
            |(_kind, _lifecycle, _belongs_to, source, amount, priority, assigned_worker)| {
                (*source, *amount, *priority, assigned_worker.copied())
            },
        )
        .collect()
}

fn workstation_output_inventory_mut(world: &mut World, workstation: Entity) -> Mut<'_, Inventory> {
    let output = world
        .get::<crate::gameplay::construction::workstation::WorkstationBufferEntities>(workstation)
        .expect("workstation should expose buffer entities")
        .output();
    world.get_mut::<Inventory>(output).unwrap()
}

fn spawn_public_storage_reclaim_pile(
    world: &mut World,
    settlement: Entity,
    name: &'static str,
    position: GridPosition,
    resource: ResourceId,
    amount: u32,
) -> Entity {
    world
        .spawn((
            Name::new(name),
            BelongsToSettlement(settlement),
            position,
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(resource, amount);
                inventory
            },
            StorageAccess::CommittedDestination,
            NeedsPublicStorageHauling,
        ))
        .id()
}

fn spawn_test_apple_tree(world: &mut World, settlement: Entity, position: GridPosition) -> Entity {
    crate::gameplay::catalog::install_gameplay_catalogs(world).expect(
        "apple tree priority tests should install gameplay catalogs through the shared bootstrap",
    );
    let node_catalog = world.resource::<crate::gameplay::economy::NodeCatalog>();
    let whole_node_respawn = node_kinds::APPLE_TREE
        .definition(node_catalog)
        .whole_node_respawn_policy();
    let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
    fixture.resource_node_with_facets_and_respawn(
        position,
        node_kinds::APPLE_TREE,
        &[
            HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("apples"), 6),
                access: crate::gameplay::economy::test_harvest_access_requirement(
                    "adjacent_walkable",
                ),
                renewal: None,
                authored_renewal_profile: None,
                seasonal_profile: None,
                seasonal_state: None,
                annual_restock: None,
                harvest_work: None,
            },
            HarvestFacetSeed {
                stock: ResourceNodeStock::new(test_id("sticks"), 4),
                access: crate::gameplay::economy::test_harvest_access_requirement(
                    "adjacent_walkable",
                ),
                renewal: None,
                authored_renewal_profile: None,
                seasonal_profile: None,
                seasonal_state: None,
                annual_restock: None,
                harvest_work: None,
            },
        ],
        whole_node_respawn,
    )
}

fn active_job_priority_for_resource(
    app: &mut App,
    settlement: Entity,
    kind: JobKind,
    resource: ResourceId,
) -> Option<JobPriorityInputs> {
    let world = app.world_mut();
    world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &BelongsToSettlement,
            &JobResourceAmount,
            &JobPriorityInputs,
        )>()
        .iter(world)
        .find_map(|(job_kind, lifecycle, belongs_to, amount, priority)| {
            (*job_kind == kind
                && !lifecycle.is_terminal()
                && belongs_to.settlement() == settlement
                && amount.resource == resource)
                .then_some(*priority)
        })
}

#[test]
fn demanded_dropped_apples_prioritize_public_storage_before_apple_harvest() {
    let mut app = jobs_test_app();
    let settlement;
    let apples = test_id("apples");
    {
        let world = app.world_mut();
        world.spawn((
            WorldMap,
            NavigationGridBuilder::new(UVec2::new(8, 4), 1).build(),
        ));
        {
            let mut fixture =
                SettlementFixtureBuilder::new(world, SettlementId::new(211), "Apple Priority Haul");
            settlement = fixture.settlement();
            let _ = fixture.citizen("Aster", GridPosition::new(0, 1));
            let _ = fixture.public_storage(GridPosition::new(1, 1), 80);
        }
        let _ = spawn_test_apple_tree(world, settlement, GridPosition::new(5, 1));
        spawn_public_storage_reclaim_pile(
            world,
            settlement,
            "Dropped Apples",
            GridPosition::new(3, 1),
            apples,
            1,
        );
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement fixture should include resource targets");
        *targets = SettlementResourceTargets::default();
        targets.set_reserve_days(2);
    }

    run_jobs_update(&mut app);

    let haul_priority = active_job_priority_for_resource(
        &mut app,
        settlement,
        JobKind::HaulToPublicStorage,
        apples,
    )
    .expect("demanded dropped apples should get a public-storage haul job");
    let harvest_priority =
        active_job_priority_for_resource(&mut app, settlement, JobKind::Harvest, apples)
            .expect("remaining fresh-food demand should still produce an apple harvest job");

    assert_eq!(
        haul_priority.labor_priority,
        harvest_priority.labor_priority
    );
    assert!(haul_priority.target_deficit > harvest_priority.target_deficit);
}

#[test]
fn surplus_dropped_apples_do_not_outrank_active_harvest_procurement() {
    let mut app = jobs_test_app();
    let settlement;
    let apples = test_id("apples");
    let sticks = test_id("sticks");
    {
        let world = app.world_mut();
        world.spawn((
            WorldMap,
            NavigationGridBuilder::new(UVec2::new(8, 4), 1).build(),
        ));
        {
            let mut fixture =
                SettlementFixtureBuilder::new(world, SettlementId::new(212), "Apple Cleanup Haul");
            settlement = fixture.settlement();
            let _ = fixture.citizen("Aster", GridPosition::new(0, 1));
            let _ = fixture.public_storage(GridPosition::new(1, 1), 80);
        }
        let _ = spawn_test_apple_tree(world, settlement, GridPosition::new(5, 1));
        spawn_public_storage_reclaim_pile(
            world,
            settlement,
            "Dropped Apples",
            GridPosition::new(3, 1),
            apples,
            4,
        );
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement fixture should include resource targets");
        *targets = SettlementResourceTargets::default();
        targets.set(sticks, 4);
        targets.set_reserve_days(0);
    }

    run_jobs_update(&mut app);

    let apple_cleanup_priority = active_job_priority_for_resource(
        &mut app,
        settlement,
        JobKind::HaulToPublicStorage,
        apples,
    )
    .expect("surplus dropped apples should still get a cleanup haul job");
    let stick_harvest_priority =
        active_job_priority_for_resource(&mut app, settlement, JobKind::Harvest, sticks)
            .expect("active stick demand should get a harvest job");

    assert!(
        active_job_priority_for_resource(&mut app, settlement, JobKind::Harvest, apples).is_none()
    );
    assert_eq!(apple_cleanup_priority.target_deficit, 0);
    assert!(apple_cleanup_priority.target_deficit < stick_harvest_priority.target_deficit);
}

#[test]
fn demanded_food_piles_receive_stronger_public_storage_priority_than_surplus() {
    let (mut app, settlement, _stash) = public_storage_haul_test_app();
    let berries = test_id("berries");
    let stone = test_id("stone");
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
        let _ = fixture.citizen("Aster", GridPosition::new(0, 1));
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement fixture should include resource targets");
        *targets = SettlementResourceTargets::default();
        targets.set_reserve_days(1);
        spawn_public_storage_reclaim_pile(
            world,
            settlement,
            "Dropped Berries",
            GridPosition::new(3, 1),
            berries,
            5,
        );
        spawn_public_storage_reclaim_pile(
            world,
            settlement,
            "Dropped Stone",
            GridPosition::new(4, 1),
            stone,
            5,
        );
    }

    run_jobs_update(&mut app);

    let records = public_storage_haul_job_records(&mut app, settlement);
    let berry_job = records
        .iter()
        .find(|(_, amount, _, _)| amount.resource == berries)
        .expect("dropped berries should get a public-storage haul job");
    let stone_job = records
        .iter()
        .find(|(_, amount, _, _)| amount.resource == stone)
        .expect("surplus stone should still get a cleanup haul job");

    assert!(berry_job.2.target_deficit > stone_job.2.target_deficit);
    assert_eq!(stone_job.2.target_deficit, 0);
}

#[test]
fn stranded_workstation_output_does_not_satisfy_public_storage_food_haul_demand() {
    let (mut app, settlement, _stash, campfire, _crafters_hut) = workstation_job_test_app();
    let berries = test_id("berries");
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
        let _ = fixture.citizen("Aster", GridPosition::new(0, 1));
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement fixture should include resource targets");
        *targets = SettlementResourceTargets::default();
        targets.set_reserve_days(1);
        spawn_public_storage_reclaim_pile(
            world,
            settlement,
            "Dropped Berries",
            GridPosition::new(3, 1),
            berries,
            1,
        );
        workstation_output_inventory_mut(world, campfire).add_stable(test_id("cooked_fish"), 4);
    }

    run_jobs_update(&mut app);

    let berry_job = public_storage_haul_job_records(&mut app, settlement)
        .into_iter()
        .find(|(_, amount, _, _)| amount.resource == berries)
        .expect("dropped berries should still get demanded public-storage hauling");

    assert!(berry_job.2.target_deficit > 0);
}

#[test]
fn demanded_construction_material_piles_receive_public_storage_demand_priority() {
    let mut app = crafting_jobs_test_app();
    let settlement;
    let sticks = test_id("sticks");
    let raw_fish = test_id("raw_fish");
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::new(
            world,
            SettlementId::new(210),
            "Construction Demand Haul",
        );
        settlement = fixture.settlement();
        let _ = fixture.public_storage(GridPosition::new(1, 1), 80);
        let _ = fixture.construction_site(
            crate::gameplay::construction::prelude::BuildingContentId::from("tent"),
            GridPosition::new(3, 1),
        );
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement fixture should include resource targets");
        *targets = SettlementResourceTargets::default();
        targets.set_reserve_days(0);
        spawn_public_storage_reclaim_pile(
            world,
            settlement,
            "Dropped Sticks",
            GridPosition::new(4, 1),
            sticks,
            12,
        );
        spawn_public_storage_reclaim_pile(
            world,
            settlement,
            "Dropped Fish",
            GridPosition::new(5, 1),
            raw_fish,
            5,
        );
    }

    run_jobs_update(&mut app);

    let records = public_storage_haul_job_records(&mut app, settlement);
    let sticks_job = records
        .iter()
        .find(|(_, amount, _, _)| amount.resource == sticks)
        .expect("dropped construction sticks should get a public-storage haul job");
    let fish_job = records
        .iter()
        .find(|(_, amount, _, _)| amount.resource == raw_fish)
        .expect("surplus fish should still get a cleanup haul job");

    assert!(sticks_job.2.target_deficit > fish_job.2.target_deficit);
    assert_eq!(fish_job.2.target_deficit, 0);
}

#[test]
fn demanded_workstation_input_piles_receive_public_storage_demand_priority() {
    let (mut app, settlement, _stash, _campfire, _crafters_hut) = workstation_job_test_app();
    let sticks = test_id("sticks");
    let raw_fish = test_id("raw_fish");
    {
        let world = app.world_mut();
        let mut settlement_entity = world.entity_mut(settlement);
        let mut targets = settlement_entity
            .get_mut::<SettlementResourceTargets>()
            .expect("settlement fixture should include resource targets");
        *targets = SettlementResourceTargets::default();
        targets.set(test_id("primitive_knife"), 2);
        targets.set_reserve_days(0);
        let mut unlocks = settlement_entity
            .get_mut::<SettlementUnlockState>()
            .expect("settlement fixture should include unlock state");
        assert!(apply_unlock(&mut unlocks, PRIMITIVE_CRAFTING));
        spawn_public_storage_reclaim_pile(
            world,
            settlement,
            "Dropped Sticks",
            GridPosition::new(5, 0),
            sticks,
            2,
        );
        spawn_public_storage_reclaim_pile(
            world,
            settlement,
            "Dropped Fish",
            GridPosition::new(6, 0),
            raw_fish,
            4,
        );
    }

    run_jobs_update(&mut app);

    let records = public_storage_haul_job_records(&mut app, settlement);
    let sticks_job = records
        .iter()
        .find(|(_, amount, _, _)| amount.resource == sticks)
        .expect("dropped workstation input should get a public-storage haul job");
    let fish_job = records
        .iter()
        .find(|(_, amount, _, _)| amount.resource == raw_fish)
        .expect("surplus fish should still get a cleanup haul job");

    assert!(sticks_job.2.target_deficit > fish_job.2.target_deficit);
    assert_eq!(fish_job.2.target_deficit, 0);
}

#[test]
fn demanded_carried_citizen_recovery_stays_public_storage_chunked_and_assigned() {
    let (mut app, settlement, _stash) = public_storage_haul_test_app();
    let sticks = test_id("sticks");
    let citizen;
    {
        let world = app.world_mut();
        let mut fixture = SettlementFixtureBuilder::existing(world, settlement);
        citizen = fixture.citizen("Aster", GridPosition::new(3, 1));
        let _ = fixture.construction_site(
            crate::gameplay::construction::prelude::BuildingContentId::from("tent"),
            GridPosition::new(5, 1),
        );
        let mut targets = world
            .get_mut::<SettlementResourceTargets>(settlement)
            .expect("settlement fixture should include resource targets");
        *targets = SettlementResourceTargets::default();
        targets.set(sticks, 1);
        world.entity_mut(citizen).insert((
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(sticks, 5);
                inventory
            },
            StorageAccess::InTransit,
        ));
    }

    run_jobs_update(&mut app);

    let records = public_storage_haul_job_records(&mut app, settlement);
    let carried_job = records
        .iter()
        .find(|(source, amount, _, _)| {
            *source == JobSource(JobEndpoint::Entity(citizen)) && amount.resource == sticks
        })
        .expect("carried public-stock sticks should keep a public-storage recovery job");

    assert_eq!(carried_job.1.amount, 1);
    assert!(carried_job.2.target_deficit > 0);
    assert_eq!(carried_job.3, Some(JobAssignedWorker(citizen)));
}

#[test]
fn haul_to_public_storage_jobs_spawn_for_in_transit_inventory() {
    let (mut app, settlement, _stash) = public_storage_haul_test_app();
    let carrier = app
        .world_mut()
        .spawn((
            Name::new("Carrier"),
            BelongsToSettlement(settlement),
            GridPosition::new(4, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 3);
                inventory
            },
            StorageAccess::InTransit,
        ))
        .id();

    run_update_step(&mut app);

    {
        let world = app.world_mut();
        let haul_jobs = world
            .query::<(&JobKind, &JobLifecycle)>()
            .iter(world)
            .filter(|(kind, lifecycle)| {
                **kind == JobKind::HaulToPublicStorage && **lifecycle == JobLifecycle::Open
            })
            .count();
        assert_eq!(haul_jobs, 0);
    }

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let world = app.world_mut();
    let jobs: Vec<_> = world
        .query::<(
            &JobKind,
            &JobLifecycle,
            &JobSource,
            &JobDestination,
            &JobResourceAmount,
        )>()
        .iter(world)
        .filter(|(kind, lifecycle, _, _, _)| {
            **kind == JobKind::HaulToPublicStorage && **lifecycle == JobLifecycle::Open
        })
        .map(|(kind, lifecycle, source, destination, resource_amount)| {
            (*kind, *lifecycle, *source, *destination, *resource_amount)
        })
        .collect();

    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].2, JobSource(JobEndpoint::Entity(carrier)));
    assert_eq!(jobs[0].3, JobDestination(JobEndpoint::AnyPublicStorage));
    assert_eq!(
        jobs[0].4,
        JobResourceAmount {
            resource: test_id("sticks"),
            amount: 3,
        }
    );
}

#[test]
fn haul_to_public_storage_jobs_spawn_for_explicit_reclaim_sources() {
    let (mut app, settlement, _stash) = public_storage_haul_test_app();
    let reclaim_pile = app
        .world_mut()
        .spawn((
            Name::new("Reclaim Pile"),
            BelongsToSettlement(settlement),
            GridPosition::new(5, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("stone"), 2);
                inventory
            },
            StorageAccess::CommittedDestination,
            NeedsPublicStorageHauling,
        ))
        .id();

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let jobs: Vec<_> = world
        .query::<(&JobKind, &JobSource, &JobResourceAmount)>()
        .iter(world)
        .filter(|(kind, _, _)| **kind == JobKind::HaulToPublicStorage)
        .map(|(kind, source, resource_amount)| (*kind, *source, *resource_amount))
        .collect();

    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].1, JobSource(JobEndpoint::Entity(reclaim_pile)));
    assert_eq!(
        jobs[0].2,
        JobResourceAmount {
            resource: test_id("stone"),
            amount: 2,
        }
    );
}

#[test]
fn reclaim_sources_block_without_public_storage_and_reopen_when_storage_appears() {
    let mut app = jobs_test_app();
    let settlement = app
        .world_mut()
        .spawn((
            SettlementBundle::new(SettlementId::new(11), "Reclaim Blocked"),
            GridPosition::new(1, 1),
        ))
        .id();
    let reclaim_pile = app
        .world_mut()
        .spawn((
            Name::new("Reclaim Pile"),
            BelongsToSettlement(settlement),
            GridPosition::new(4, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("stone"), 2);
                inventory
            },
            StorageAccess::CommittedDestination,
            NeedsPublicStorageHauling,
        ))
        .id();

    run_jobs_update(&mut app);

    let blocked_job = public_storage_haul_snapshots(&mut app, settlement)
        .into_iter()
        .find(|job| {
            job.is_blocked()
                && job.source == JobEndpoint::Entity(reclaim_pile)
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("stone"),
                        amount: 2,
                    })
                && job.blocker()
                    == Some(JobBlocker::DestinationFull {
                        destination: JobEndpoint::AnyPublicStorage,
                    })
        })
        .expect("reclaim haul jobs should stay blocked when no public destination exists");
    assert_eq!(
        blocked_job.blocker_wakeups,
        Some(JobBlockerWakeups::for_blocker(
            JobBlocker::DestinationFull {
                destination: JobEndpoint::AnyPublicStorage,
            }
        ))
    );

    SettlementFixtureBuilder::existing(app.world_mut(), settlement)
        .public_storage(GridPosition::new(2, 1), 16);

    run_jobs_update(&mut app);

    let reopened_job = public_storage_haul_snapshots(&mut app, settlement)
        .into_iter()
        .find(|job| {
            job.reopened_from(&blocked_job)
                && job.source == JobEndpoint::Entity(reclaim_pile)
                && job.resource_amount
                    == Some(JobResourceAmount {
                        resource: test_id("stone"),
                        amount: 2,
                    })
        })
        .expect("reclaim haul jobs should reopen when public storage appears");
    assert!(matches!(
        reopened_job.lifecycle,
        JobLifecycle::Open | JobLifecycle::Claimed
    ));
}

#[test]
fn in_transit_haul_jobs_block_without_delivery_targets_and_reopen_when_storage_appears() {
    let mut app = jobs_test_app();
    let settlement = app
        .world_mut()
        .spawn((
            SettlementBundle::new(SettlementId::new(12), "Carry Recovery Blocked"),
            GridPosition::new(1, 1),
        ))
        .id();
    let carrier = app
        .world_mut()
        .spawn((
            Name::new("Carrier"),
            BelongsToSettlement(settlement),
            GridPosition::new(4, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 3);
                inventory
            },
            StorageAccess::InTransit,
        ))
        .id();

    run_jobs_update(&mut app);

    let blocked_jobs = {
        let world = app.world_mut();
        world
            .query::<(
                &JobKind,
                &JobLifecycle,
                Option<&JobBlockedBy>,
                &JobSource,
                &JobResourceAmount,
            )>()
            .iter(world)
            .filter(|(kind, lifecycle, blocker, source, amount)| {
                **kind == JobKind::HaulToPublicStorage
                    && **lifecycle == JobLifecycle::Blocked
                    && **source == JobSource(JobEndpoint::Entity(carrier))
                    && *blocker
                        == Some(&JobBlockedBy(JobBlocker::DestinationFull {
                            destination: JobEndpoint::AnyPublicStorage,
                        }))
                    && amount.resource == test_id("sticks")
            })
            .count()
    };
    assert_eq!(blocked_jobs, 1);

    SettlementFixtureBuilder::existing(app.world_mut(), settlement)
        .public_storage(GridPosition::new(2, 1), 16);

    run_jobs_update(&mut app);

    let reopened_jobs = {
        let world = app.world_mut();
        world
            .query::<(&JobKind, &JobLifecycle, &JobSource, &JobResourceAmount)>()
            .iter(world)
            .filter(|(kind, lifecycle, source, amount)| {
                **kind == JobKind::HaulToPublicStorage
                    && **lifecycle == JobLifecycle::Open
                    && **source == JobSource(JobEndpoint::Entity(carrier))
                    && amount.resource == test_id("sticks")
            })
            .count()
    };
    assert_eq!(reopened_jobs, 1);
}

#[test]
fn in_transit_haul_jobs_stay_actionable_when_construction_can_accept_goods() {
    let mut app = bootstrapped_gameplay_app();
    let settlement = app
        .world_mut()
        .query_filtered::<Entity, With<PlayerControlledSettlement>>()
        .single(app.world_mut())
        .expect("bootstrapped app should have a player settlement");
    {
        let world = app.world_mut();
        let storage_entities = world
            .query::<(Entity, &BelongsToSettlement, &StorageAccess)>()
            .iter(world)
            .filter_map(|(entity, belongs_to, access)| {
                (belongs_to.settlement() == settlement && *access == StorageAccess::Public)
                    .then_some(entity)
            })
            .collect::<Vec<_>>();
        for storage in storage_entities {
            world.entity_mut(storage).insert(StorageAccess::Restricted);
        }
    }
    let carrier = app
        .world_mut()
        .spawn((
            Name::new("Carrier"),
            BelongsToSettlement(settlement),
            GridPosition::new(4, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 3);
                inventory
            },
            StorageAccess::InTransit,
        ))
        .id();

    run_jobs_update(&mut app);

    let actionable_jobs = {
        let world = app.world_mut();
        world
            .query::<(&JobKind, &JobLifecycle, &JobSource, &JobResourceAmount)>()
            .iter(world)
            .filter(|(kind, lifecycle, source, amount)| {
                **kind == JobKind::HaulToPublicStorage
                    && **lifecycle == JobLifecycle::Open
                    && **source == JobSource(JobEndpoint::Entity(carrier))
                    && amount.resource == test_id("sticks")
            })
            .count()
    };

    assert_eq!(actionable_jobs, 1);
}

#[test]
fn haul_to_public_storage_jobs_cancel_when_the_source_is_cleared() {
    let (mut app, settlement, _stash) = public_storage_haul_test_app();
    let carrier = app
        .world_mut()
        .spawn((
            Name::new("Carrier"),
            BelongsToSettlement(settlement),
            GridPosition::new(4, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 3);
                inventory
            },
            StorageAccess::InTransit,
        ))
        .id();

    run_jobs_update(&mut app);

    {
        let world = app.world_mut();
        let mut carrier_entity = world.entity_mut(carrier);
        let _ = carrier_entity
            .get_mut::<Inventory>()
            .unwrap()
            .remove(test_id("sticks"), 3);
    }

    run_jobs_update(&mut app);

    let world = app.world_mut();
    let cancelled_jobs = world
        .query::<(&JobKind, &JobLifecycle)>()
        .iter(world)
        .filter(|(kind, lifecycle)| {
            **kind == JobKind::HaulToPublicStorage && **lifecycle == JobLifecycle::Cancelled
        })
        .count();

    assert_eq!(cancelled_jobs, 1);
}

#[test]
fn haul_to_public_storage_jobs_converge_when_in_transit_inventory_oscillates() {
    let (mut app, settlement, _stash) = public_storage_haul_test_app();
    let carrier = app
        .world_mut()
        .spawn((
            Name::new("Carrier"),
            BelongsToSettlement(settlement),
            GridPosition::new(4, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 3);
                inventory
            },
            StorageAccess::InTransit,
        ))
        .id();

    run_jobs_update(&mut app);

    let haul_job = {
        let world = app.world_mut();
        world
            .query::<(
                Entity,
                &JobKind,
                &JobLifecycle,
                &JobSource,
                &JobResourceAmount,
            )>()
            .iter(world)
            .find_map(|(entity, kind, lifecycle, source, resource_amount)| {
                (*kind == JobKind::HaulToPublicStorage
                    && *lifecycle == JobLifecycle::Open
                    && *source == JobSource(JobEndpoint::Entity(carrier)))
                .then_some((entity, *resource_amount))
            })
            .expect("haul job should exist for in-transit inventory")
    };
    assert_eq!(
        haul_job.1,
        JobResourceAmount {
            resource: test_id("sticks"),
            amount: 3,
        }
    );

    {
        let world = app.world_mut();
        let _ = world
            .get_mut::<Inventory>(carrier)
            .unwrap()
            .remove(test_id("sticks"), 3);
    }

    run_jobs_update(&mut app);
    assert_eq!(
        app.world().get::<JobLifecycle>(haul_job.0),
        Some(&JobLifecycle::Cancelled)
    );

    {
        let world = app.world_mut();
        let inventory = world.get_mut::<Inventory>(carrier).unwrap();
        add_inventory_resource(inventory.into_inner(), test_id("sticks"), 5);
    }

    run_jobs_update(&mut app);

    let reopened_job = app.world().entity(haul_job.0);
    assert_eq!(
        reopened_job.get::<JobLifecycle>(),
        Some(&JobLifecycle::Open)
    );
    assert_eq!(
        reopened_job.get::<JobResourceAmount>(),
        Some(&JobResourceAmount {
            resource: test_id("sticks"),
            amount: 5,
        })
    );

    {
        let world = app.world_mut();
        let _ = world
            .get_mut::<Inventory>(carrier)
            .unwrap()
            .remove(test_id("sticks"), 5);
    }

    run_jobs_update(&mut app);
    assert_eq!(
        app.world().get::<JobLifecycle>(haul_job.0),
        Some(&JobLifecycle::Cancelled)
    );
}

#[test]
fn haul_to_public_storage_perf_metrics_report_churn_and_fallback_loads() {
    let (mut app, settlement, _stash) = public_storage_haul_test_app();
    let carrier = app
        .world_mut()
        .spawn((
            Name::new("Carrier"),
            BelongsToSettlement(settlement),
            GridPosition::new(4, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 3);
                inventory
            },
            StorageAccess::InTransit,
        ))
        .id();

    run_update_step(&mut app);
    app.world_mut()
        .resource_mut::<JobsPlanningSnapshot>()
        .settlements
        .clear();
    app.world_mut().remove_resource::<RecipeCatalog>();

    let collector = PerformanceCollector::default();
    install_jobs_perf_collection(&mut app, &collector);

    run_transfer_jobs_runtime_step(&mut app);

    {
        let world = app.world_mut();
        let _ = world
            .get_mut::<Inventory>(carrier)
            .unwrap()
            .remove(test_id("sticks"), 3);
    }

    run_transfer_jobs_runtime_step(&mut app);

    {
        let world = app.world_mut();
        let inventory = world.get_mut::<Inventory>(carrier).unwrap();
        add_inventory_resource(inventory.into_inner(), test_id("sticks"), 5);
    }

    run_transfer_jobs_runtime_step(&mut app);

    assert_eq!(
        jobs_metric_counter(&collector, "JobsPublicStorageHaulSync", "runs"),
        3
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPublicStorageHaulSync",
            "dirty_settlements_total"
        ),
        3
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPublicStorageHaulSync",
            "desired_jobs_total"
        ),
        2
    );
    assert_eq!(
        jobs_metric_counter(
            &collector,
            "JobsPublicStorageHaulSync",
            "recipe_catalog_fallback_loads"
        ),
        3
    );
    assert_eq!(
        jobs_metric_counter(&collector, "JobsPublicStorageHaulSync", "created_jobs"),
        1
    );
    assert_eq!(
        jobs_metric_counter(&collector, "JobsPublicStorageHaulSync", "removed_jobs"),
        1
    );
    assert_eq!(
        jobs_metric_counter(&collector, "JobsPublicStorageHaulSync", "reopened_jobs"),
        1
    );
    assert_eq!(
        jobs_metric_counter(&collector, "JobsPublicStorageHaulSync", "updated_jobs"),
        1
    );
    assert_eq!(
        jobs_metric_timing_count(
            &collector,
            "JobsPublicStorageHaulSync",
            "sync_public_storage_haul_jobs"
        ),
        3
    );
}

#[test]
fn haul_to_public_storage_jobs_cancel_when_the_source_despawns() {
    let (mut app, settlement, _stash) = public_storage_haul_test_app();
    let carrier = app
        .world_mut()
        .spawn((
            Name::new("Carrier"),
            BelongsToSettlement(settlement),
            GridPosition::new(4, 1),
            {
                let mut inventory = Inventory::default();
                inventory.add_stable(test_id("sticks"), 3);
                inventory
            },
            StorageAccess::InTransit,
        ))
        .id();

    run_jobs_update(&mut app);

    let haul_job = {
        let world = app.world_mut();
        world
            .query::<(Entity, &JobKind, &JobLifecycle, &JobSource)>()
            .iter(world)
            .find_map(|(entity, kind, lifecycle, source)| {
                (*kind == JobKind::HaulToPublicStorage
                    && *lifecycle == JobLifecycle::Open
                    && *source == JobSource(JobEndpoint::Entity(carrier)))
                .then_some(entity)
            })
            .expect("haul job should exist for the in-transit carrier")
    };

    app.world_mut().despawn(carrier);
    run_update_step(&mut app);

    assert_eq!(
        app.world().get::<JobLifecycle>(haul_job),
        Some(&JobLifecycle::Open)
    );

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    assert_eq!(
        app.world().get::<JobLifecycle>(haul_job),
        Some(&JobLifecycle::Cancelled)
    );
}

#[test]
fn haul_to_public_storage_refresh_preserves_other_settlement_jobs_when_only_one_settlement_is_dirty()
 {
    let mut app = jobs_test_app();
    let (alpha, alpha_carrier, beta, beta_carrier) = {
        let world = app.world_mut();
        world.spawn((
            WorldMap,
            NavigationGridBuilder::new(UVec2::new(12, 4), 1).build(),
        ));

        let mut alpha_fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(97), "Alpha Haul");
        let alpha = alpha_fixture.settlement();
        let _ = alpha_fixture.public_storage(GridPosition::new(1, 1), 16);

        let mut beta_fixture =
            SettlementFixtureBuilder::new(world, SettlementId::new(98), "Beta Haul");
        let beta = beta_fixture.settlement();
        let _ = beta_fixture.public_storage(GridPosition::new(7, 1), 16);

        let alpha_carrier = world
            .spawn((
                Name::new("Alpha Carrier"),
                BelongsToSettlement(alpha),
                GridPosition::new(3, 1),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("sticks"), 3);
                    inventory
                },
                StorageAccess::InTransit,
            ))
            .id();
        let beta_carrier = world
            .spawn((
                Name::new("Beta Carrier"),
                BelongsToSettlement(beta),
                GridPosition::new(9, 1),
                {
                    let mut inventory = Inventory::default();
                    inventory.add_stable(test_id("stone"), 2);
                    inventory
                },
                StorageAccess::InTransit,
            ))
            .id();

        (alpha, alpha_carrier, beta, beta_carrier)
    };

    run_jobs_update(&mut app);

    let baseline_beta_jobs = {
        let world = app.world_mut();
        let mut jobs = world
            .query::<(
                &JobKind,
                &JobLifecycle,
                &BelongsToSettlement,
                &JobSource,
                &JobResourceAmount,
            )>()
            .iter(world)
            .filter(|(kind, lifecycle, belongs_to, _, _)| {
                **kind == JobKind::HaulToPublicStorage
                    && **lifecycle == JobLifecycle::Open
                    && belongs_to.settlement() == beta
            })
            .map(|(_kind, _lifecycle, _belongs_to, source, amount)| (*source, *amount))
            .collect::<Vec<_>>();
        jobs.sort_by_key(|(source, amount)| {
            let entity = match source.0 {
                JobEndpoint::Entity(entity) => entity.to_bits(),
                JobEndpoint::None => u64::MAX - 1,
                JobEndpoint::AnyPublicStorage => u64::MAX,
            };
            (entity, amount.resource, amount.amount)
        });
        jobs
    };
    assert_eq!(baseline_beta_jobs.len(), 1);
    assert_eq!(
        baseline_beta_jobs[0],
        (
            JobSource(JobEndpoint::Entity(beta_carrier)),
            JobResourceAmount {
                resource: test_id("stone"),
                amount: 2,
            },
        )
    );

    {
        let world = app.world_mut();
        let inventory = world.get_mut::<Inventory>(alpha_carrier).unwrap();
        add_inventory_resource(inventory.into_inner(), test_id("sticks"), 2);
    }

    run_fixed_steps(&mut app, 1, Duration::from_secs(1));

    let alpha_jobs = {
        let world = app.world_mut();
        world
            .query::<(
                &JobKind,
                &JobLifecycle,
                &BelongsToSettlement,
                &JobResourceAmount,
            )>()
            .iter(world)
            .filter(|(kind, lifecycle, belongs_to, amount)| {
                **kind == JobKind::HaulToPublicStorage
                    && **lifecycle == JobLifecycle::Open
                    && belongs_to.settlement() == alpha
                    && amount.resource == test_id("sticks")
                    && amount.amount == 5
            })
            .count()
    };
    assert_eq!(alpha_jobs, 1);

    let beta_jobs_after_refresh = {
        let world = app.world_mut();
        let mut jobs = world
            .query::<(
                &JobKind,
                &JobLifecycle,
                &BelongsToSettlement,
                &JobSource,
                &JobResourceAmount,
            )>()
            .iter(world)
            .filter(|(kind, lifecycle, belongs_to, _, _)| {
                **kind == JobKind::HaulToPublicStorage
                    && **lifecycle == JobLifecycle::Open
                    && belongs_to.settlement() == beta
            })
            .map(|(_kind, _lifecycle, _belongs_to, source, amount)| (*source, *amount))
            .collect::<Vec<_>>();
        jobs.sort_by_key(|(source, amount)| {
            let entity = match source.0 {
                JobEndpoint::Entity(entity) => entity.to_bits(),
                JobEndpoint::None => u64::MAX - 1,
                JobEndpoint::AnyPublicStorage => u64::MAX,
            };
            (entity, amount.resource, amount.amount)
        });
        jobs
    };
    assert_eq!(beta_jobs_after_refresh, baseline_beta_jobs);
}
